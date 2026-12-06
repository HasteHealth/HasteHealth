use std::{borrow::Cow, sync::Arc};

use haste_fhir_client::{
    request::SearchRequest,
    url::{Parameter, ParsedParameter, ParsedParameters},
};
use haste_fhir_model::r4::generated::{resources::ResourceType, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use sqlx::{AssertSqlSafe, Pool, Postgres, Row, postgres::PgRow};

use crate::{
    AnyOf, MAX_COUNT, ParameterLevel, ResolvedParameter, SearchEntry, SearchOptions,
    SearchParameterResolve, SearchReturn,
    memory::R4_SEARCH_PARAMETERS_INDEX,
    pg_search::{
        R4_SCHEMA_REGISTRY, keys,
        schema::{
            ParamColumns, ResourceTypeSchema, SchemaRegistry, resource_table_name,
            shared_table_for, shared_table_name,
        },
    },
    query::{QueryBuildError, max_count, parse_u64, type_filter, value::Values},
};

use clauses::{
    ANCHOR_TABLE_ALIAS, ClauseTarget, RESOURCE_TABLE_ALIAS, SqlClause, SqlParam, bind,
    rebase_placeholders, resolve_param_identity,
};

mod chained;
pub(crate) mod clauses;

/// Postgres' `query_canceled`, raised by `statement_timeout`.
const QUERY_CANCELED: &str = "57014";

/// How far a total is counted exactly before the planner's estimate answers.
#[derive(Clone, Copy)]
struct CountLimit {
    max_rows: u64,
    timeout_ms: u64,
}

/// `_total=estimate`: exact for small results, where the planner is least
/// reliable.
const ESTIMATE_COUNT: CountLimit = CountLimit {
    max_rows: 10_000,
    timeout_ms: 100,
};

/// `_total=accurate`.
const ACCURATE_COUNT: CountLimit = CountLimit {
    max_rows: 50_000,
    timeout_ms: 500,
};

/// Paging, total and sort settings from the result parameters.
struct QueryState {
    max_count: u64,
    offset: u64,
    /// `None` when `_total` is absent or `none`.
    total: Option<CountLimit>,
    sort: Vec<SortEntry>,
}

struct SortEntry {
    target: ClauseTarget,
    param_type: String,
    direction: &'static str,
}

/// What a search's parameters resolve against.
struct SearchScope<'a, ParameterResolver> {
    parameter_resolver: &'a Arc<ParameterResolver>,
    registry: &'a SchemaRegistry,
    /// The resource type's table; `None` for a system-level search.
    schema: Option<&'a ResourceTypeSchema>,
    tenant: &'a TenantId,
    project: &'a ProjectId,
    resource_type: Option<&'a ResourceType>,
    /// Refuse a parameter without an expression, which nothing is indexed for.
    /// A search lets one match nothing; a filter checked before it is kept
    /// must not.
    indexed_only: bool,
}

/// The statements one search runs, sharing one bind list.
struct FinalQuery {
    /// The ordered, limited page.
    page_sql: String,
    /// `FROM ... WHERE ...`: the page unordered and unlimited, for totals.
    filter_sql: String,
    /// Totals bind only the first `filter_param_count`, so sort and limit
    /// binds come last.
    params: Vec<SqlParam>,
    filter_param_count: usize,
}

impl FinalQuery {
    fn filter_params(&self) -> &[SqlParam] {
        &self.params[..self.filter_param_count]
    }
}

/// What a bounded count proved.
enum Count {
    Exact(i64),
    /// Stopped at the limit or timeout.
    AtLeast(i64),
}

type PgQuery<'q> = sqlx::query::Query<'q, Postgres, sqlx::postgres::PgArguments>;

pub async fn execute_search<ParameterResolver: SearchParameterResolve>(
    pool: &Pool<Postgres>,
    parameter_resolver: Arc<ParameterResolver>,
    schema_registry: &SchemaRegistry,
    tenant: &TenantId,
    project: &ProjectId,
    search_request: &SearchRequest,
    options: Option<&SearchOptions>,
) -> Result<SearchReturn, OperationOutcomeError> {
    let (resource_type, parameters) = request_parts(search_request);
    // A system-level search has no type table and reads the shared tables.
    let schema = resource_type.and_then(|rt| schema_registry.schemas.get(rt.as_ref()));

    let scope = SearchScope {
        parameter_resolver: &parameter_resolver,
        registry: schema_registry,
        schema,
        tenant,
        project,
        resource_type,
        indexed_only: false,
    };

    let mut where_clauses = Vec::new();
    let mut state = QueryState {
        max_count: max_count(options)?,
        offset: 0,
        total: None,
        sort: Vec::new(),
    };
    for parameter in parameters.parameters() {
        match parameter {
            ParsedParameter::Resource(param) => {
                where_clauses.push(resource_clause(&scope, param).await?);
            }
            ParsedParameter::Result(param) => {
                state = apply_result_parameter(&scope, param, state).await?;
            }
        }
    }

    if let Some(types) = type_filter(search_request)? {
        where_clauses.push(type_clause(&types));
    }

    // `ANDed` with the client's parameters like any other clause, so nothing in
    // the URL can widen them.
    for any_of in options
        .map(|options| options.filters.as_slice())
        .unwrap_or_default()
    {
        where_clauses.push(any_of_clause(&scope, any_of).await?);
    }

    // `_count=0` asks only for the total.
    if state.max_count == 0 {
        state.total = state.total.or(Some(ACCURATE_COUNT));
    }

    let query = build_final_query(
        &where_clauses,
        schema_registry,
        tenant,
        project,
        resource_type,
        schema,
        &state,
    );

    let rows = fetch_page(pool, &query.page_sql, &query.params).await?;
    let total = match state.total {
        Some(count_limit) => {
            Some(search_total(pool, &query, count_limit, rows.len(), &state).await?)
        }
        None => None,
    };

    Ok(SearchReturn {
        total,
        entries: rows.iter().map(search_entry).collect(),
    })
}

/// The page's total if the page proves it, else a bounded count, else the
/// planner's estimate.
async fn search_total(
    pool: &Pool<Postgres>,
    query: &FinalQuery,
    count_limit: CountLimit,
    returned: usize,
    state: &QueryState,
) -> Result<i64, OperationOutcomeError> {
    if let Some(total) = page_total(returned, state.offset, state.max_count) {
        return Ok(total);
    }

    match count_rows(pool, query, count_limit).await? {
        Count::Exact(count) => Ok(count),
        Count::AtLeast(seen) => {
            let estimate = estimate_rows(pool, query).await?;
            Ok(refine_estimate(
                estimate.max(seen),
                returned,
                state.offset,
                state.max_count,
            ))
        }
    }
}

fn request_parts(request: &SearchRequest) -> (Option<&ResourceType>, &ParsedParameters) {
    match request {
        SearchRequest::Type(r) => (Some(&r.resource_type), &r.parameters),
        SearchRequest::System(r) => (None, &r.parameters),
    }
}

/// A short page that is not past the end stops at the last match.
fn page_total(returned: usize, offset: u64, limit: u64) -> Option<i64> {
    let returned = i64::try_from(returned).unwrap_or(i64::MAX);
    let offset = offset.cast_signed();

    (returned < limit.cast_signed() && (returned > 0 || offset == 0))
        .then(|| offset.saturating_add(returned))
}

/// Corrects an estimate with the page: a short page is exact, a full page is a
/// lower bound, an empty page past the start is an upper bound.
fn refine_estimate(estimate: i64, returned: usize, offset: u64, limit: u64) -> i64 {
    if let Some(total) = page_total(returned, offset, limit) {
        return total;
    }

    let offset = offset.cast_signed();
    let returned = i64::try_from(returned).unwrap_or(i64::MAX);
    if returned == 0 && offset > 0 {
        estimate.min(offset)
    } else {
        estimate.max(offset.saturating_add(returned))
    }
}

async fn resolve_parameter<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    resource_type: Option<&ResourceType>,
    name: &str,
) -> Result<ResolvedParameter, OperationOutcomeError> {
    let parameter = scope
        .parameter_resolver
        .by_name(scope.tenant, scope.project, resource_type, name)
        .await?
        .ok_or_else(|| QueryBuildError::MissingParameter(name.to_string()))?;
    if scope.indexed_only
        && parameter
            .search_parameter
            .expression
            .as_ref()
            .and_then(|expression| expression.value.as_deref())
            .is_none()
    {
        return Err(QueryBuildError::UnsupportedParameter(format!(
            "'{name}' has no expression, so nothing is indexed for it"
        ))
        .into());
    }
    Ok(parameter)
}

/// The condition a filter adds to a search, built but not run.
#[derive(Debug)]
pub struct PlannedFilter {
    /// The SQL condition, its values bound as `$1`, `$2`, ...
    pub sql: String,
    /// How many values it binds.
    pub binds: usize,
}

/// The condition `filter` adds to a search of `resource_type`, built as a
/// search builds it over the system's own search parameters, but not run: no
/// database is needed. A constraint compiles to such a filter, so
/// planning one is how a constraint is checked before it is kept.
///
/// Stricter than a search in one way: a parameter without an expression is
/// refused, since nothing is indexed for it and it would match no row.
///
/// # Errors
///
/// A parameter is not one of the system's for the type, it has no
/// expression, or its modifier, value or chain is one the planner does not
/// search.
pub async fn plan_filter(
    resource_type: &ResourceType,
    filter: &AnyOf,
) -> Result<PlannedFilter, OperationOutcomeError> {
    let registry: &SchemaRegistry = &R4_SCHEMA_REGISTRY;
    let scope = SearchScope {
        parameter_resolver: &R4_SEARCH_PARAMETERS_INDEX,
        registry,
        schema: registry.schemas.get(resource_type.as_ref()),
        tenant: &TenantId::System,
        project: &ProjectId::System,
        resource_type: Some(resource_type),
        indexed_only: true,
    };
    let clause = any_of_clause(&scope, filter).await?;
    Ok(PlannedFilter {
        sql: clause.sql,
        binds: clause.params.len(),
    })
}

async fn resource_clause<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    param: &Parameter,
) -> Result<SqlClause, OperationOutcomeError> {
    if param.is_chained() {
        return chained::chained_clause(scope, param).await;
    }
    if param.name == "_list" {
        return list_clause(scope, param).await;
    }

    let parameter = resolve_parameter(scope, scope.resource_type, &param.name).await?;
    let target = clause_target(scope, &scope.root_row(), &parameter);
    Ok(parameter_to_sql_clause(&parameter, &target, param)?)
}

/// `_list=id[,id]`: rows named by an `entry.item` of one of the `List`s, as
/// `EXISTS (SELECT 1 FROM anchor l WHERE l.id IN (...) AND <item is this row>)`.
async fn list_clause<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    param: &Parameter,
) -> Result<SqlClause, OperationOutcomeError> {
    if param.modifier.is_some() {
        return Err(QueryBuildError::unsupported_modifier(
            param.modifier.as_deref().unwrap_or_default(),
        )
        .into());
    }
    // Functional lists (`$current-allergies`, ...) are not supported.
    let ids = param
        .values()
        .iter()
        .filter(|id| !id.is_empty())
        .map(|id| {
            if id.starts_with('$') {
                Err(QueryBuildError::UnsupportedParameterValue(format!(
                    "_list={id}"
                )))
            } else {
                Ok(SqlParam::Text(id.clone()))
            }
        })
        .collect::<Result<Vec<_>, _>>()?;
    if ids.is_empty() {
        return Ok(SqlClause {
            sql: "FALSE".to_string(),
            params: Vec::new(),
        });
    }

    let item = resolve_parameter(scope, Some(&ResourceType::List), "item").await?;
    let list_row = ClauseRow {
        anchor: Cow::Borrowed("l"),
        type_table: None,
    };
    let target = clause_target(scope, &list_row, &item);
    let (type_column, id_column) = clauses::reference_exprs(&target)?;
    let is_item = clauses::wrap_predicate(
        &target,
        false,
        &format!(
            "{id_column} = {ANCHOR_TABLE_ALIAS}.resource_id \
             AND {type_column} = {ANCHOR_TABLE_ALIAS}.resource_type"
        ),
        clauses::target_params(&target),
    );

    let placeholders = (1..=ids.len())
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let is_item_sql = rebase_placeholders(&is_item.sql, is_item.params.len(), ids.len());
    let mut params = ids;
    params.extend(is_item.params);

    let anchor_table = resource_table_name(&scope.registry.version);
    Ok(SqlClause {
        sql: format!(
            "EXISTS (SELECT 1 FROM {anchor_table} l \
             WHERE l.tenant = {ANCHOR_TABLE_ALIAS}.tenant \
             AND l.project = {ANCHOR_TABLE_ALIAS}.project \
             AND l.resource_type = 'List' AND l.resource_id IN ({placeholders}) \
             AND {is_item_sql})"
        ),
        params,
    })
}

/// `sr.resource_type IN (...)`; empty (`_type=`) is `FALSE`.
fn type_clause(types: &[ResourceType]) -> SqlClause {
    if types.is_empty() {
        return SqlClause {
            sql: "FALSE".to_string(),
            params: Vec::new(),
        };
    }

    let placeholders = (1..=types.len())
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(", ");
    SqlClause {
        sql: format!("sr.resource_type IN ({placeholders})"),
        params: types
            .iter()
            .map(|t| SqlParam::Text(t.as_ref().to_string()))
            .collect(),
    }
}

/// `(a AND b) OR (c) OR ...` over `any_of`'s branches, each parameter built
/// as it would be on its own. Empty is `FALSE`: a filter with no branch must
/// fail closed. A branch with no parameter is `TRUE`: nothing to match.
async fn any_of_clause<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    any_of: &AnyOf,
) -> Result<SqlClause, OperationOutcomeError> {
    let mut branches = Vec::with_capacity(any_of.0.len());
    let mut params = Vec::new();
    for branch in &any_of.0 {
        let mut conjuncts = Vec::with_capacity(branch.0.len());
        for param in &branch.0 {
            let clause = resource_clause(scope, param).await?;
            conjuncts.push(rebase_placeholders(
                &clause.sql,
                clause.params.len(),
                params.len(),
            ));
            params.extend(clause.params);
        }
        branches.push(match conjuncts.as_slice() {
            [] => "TRUE".to_string(),
            [only] => only.clone(),
            _ => format!("({})", conjuncts.join(" AND ")),
        });
    }

    let sql = if branches.is_empty() {
        "FALSE".to_string()
    } else {
        format!("({})", branches.join(" OR "))
    };
    Ok(SqlClause { sql, params })
}

/// A resource row clauses are read against: its anchor row, and its type
/// table when one is joined.
struct ClauseRow<'a> {
    anchor: Cow<'static, str>,
    type_table: Option<(Cow<'static, str>, &'a ResourceTypeSchema)>,
}

impl<ParameterResolver> SearchScope<'_, ParameterResolver> {
    /// The row being searched.
    fn root_row(&self) -> ClauseRow<'_> {
        ClauseRow {
            anchor: Cow::Borrowed(ANCHOR_TABLE_ALIAS),
            type_table: self
                .schema
                .map(|schema| (Cow::Borrowed(RESOURCE_TABLE_ALIAS), schema)),
        }
    }
}

/// Where a parameter's values are read from on `row`: an anchor column, a
/// type table column, or otherwise the shared table for its type.
fn clause_target<ParameterResolver>(
    scope: &SearchScope<'_, ParameterResolver>,
    row: &ClauseRow<'_>,
    parameter: &ResolvedParameter,
) -> ClauseTarget {
    let search_param = parameter.search_parameter.as_ref();

    let column = search_param
        .code
        .value
        .as_deref()
        .filter(|_| matches!(parameter.level, ParameterLevel::System))
        .and_then(|code| {
            scope
                .registry
                .anchor
                .parameters
                .get(code)
                .map(|columns| (&row.anchor, columns))
                .or_else(|| {
                    let (alias, schema) = row.type_table.as_ref()?;
                    schema.parameters.get(code).map(|columns| (alias, columns))
                })
        });

    match column {
        Some((alias, columns)) => ClauseTarget::DirectColumn {
            alias: alias.clone(),
            columns: columns.clone(),
        },
        // An unmapped type gets an empty table name and is rejected by
        // `parameter_to_sql_clause`.
        None => ClauseTarget::Dynamic {
            table: shared_table_for(&search_param.type_)
                .map(|table| shared_table_name(&scope.registry.version, table))
                .unwrap_or_default(),
            param_identity: resolve_param_identity(
                search_param,
                scope.tenant.as_ref(),
                scope.project.as_ref(),
            ),
            correlate: row.anchor.clone(),
        },
    }
}

fn parameter_to_sql_clause(
    parameter: &ResolvedParameter,
    target: &ClauseTarget,
    param: &Parameter,
) -> Result<SqlClause, QueryBuildError> {
    // Parsed as every backend parses them; the type chooses the clause.
    match &Values::parse(param, &parameter.search_parameter.type_)? {
        // `:missing` works the same for every stored type.
        Values::Missing(missing) => Ok(clauses::missing_clause(target, *missing)),
        Values::String(values) => clauses::string_clause(values, target),
        Values::Token(values) => clauses::token_clause(values, target),
        Values::Uri(values) => clauses::uri_clause(values, target),
        Values::Reference(values) => clauses::reference_clause(values, target),
        Values::Date(values) => clauses::date_clause(values, target),
        Values::Number(values) => clauses::number_clause(values, target),
        Values::Quantity(values) => clauses::quantity_clause(values, target),
    }
}

/// Returns `state` updated by one result parameter (`_count`, `_sort`, ...).
async fn apply_result_parameter<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    param: &Parameter,
    state: QueryState,
) -> Result<QueryState, OperationOutcomeError> {
    Ok(match param.name.as_str() {
        "_count" => QueryState {
            max_count: parse_u64(param)?.min(MAX_COUNT),
            ..state
        },
        // Bound to what Postgres accepts as an OFFSET: a value past i64::MAX
        // wrapped negative on the way to the bind and failed the query.
        "_offset" => QueryState {
            offset: parse_u64(param)?.min(i64::MAX.cast_unsigned()),
            ..state
        },
        "_total" => QueryState {
            total: match param.value.iter().map(String::as_str).collect::<Vec<_>>()[..] {
                ["none"] => None,
                ["estimate"] => Some(ESTIMATE_COUNT),
                ["accurate"] => Some(ACCURATE_COUNT),
                _ => return Err(QueryBuildError::InvalidParameterValue(param.name.clone()).into()),
            },
            ..state
        },
        "_sort" => {
            let mut sort = state.sort;
            for value in &param.value {
                sort.push(sort_entry(scope, value).await?);
            }
            QueryState { sort, ..state }
        }
        // Handled in middleware. `_include` and `_revinclude` add entries to
        // the Bundle beside this page of matches; neither filters, sorts or
        // pages, so there is nothing for the query to do with them.
        // `_type` is applied as a filter in `execute_search`.
        "_summary" | "_elements" | "_include" | "_revinclude" | "_type" | "_format" | "_pretty" => {
            state
        }
        _ => return Err(QueryBuildError::UnsupportedParameter(param.name.clone()).into()),
    })
}

/// One `_sort` value: `name` ascending, `-name` descending.
async fn sort_entry<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    value: &str,
) -> Result<SortEntry, OperationOutcomeError> {
    let (name, direction) = match value.strip_prefix('-') {
        Some(name) => (name, "DESC"),
        None => (value, "ASC"),
    };

    let parameter = resolve_parameter(scope, scope.resource_type, name).await?;
    let param_type = parameter
        .search_parameter
        .type_
        .as_str()
        .unwrap_or("string")
        .to_string();

    // Same sortable types as Elasticsearch.
    if !matches!(
        param_type.as_str(),
        "date" | "string" | "token" | "number" | "quantity" | "uri"
    ) {
        return Err(QueryBuildError::UnsupportedSortParameter(name.to_string()).into());
    }

    Ok(SortEntry {
        target: clause_target(scope, &scope.root_row(), &parameter),
        param_type,
        direction,
    })
}

/// Combines the scope filter and parameter clauses into the page statement and
/// the filter totals reuse.
fn build_final_query(
    where_clauses: &[SqlClause],
    registry: &SchemaRegistry,
    tenant: &TenantId,
    project: &ProjectId,
    resource_type: Option<&ResourceType>,
    schema: Option<&ResourceTypeSchema>,
    state: &QueryState,
) -> FinalQuery {
    let text = |value: &str| SqlParam::Text(value.to_string());

    // Scope binds come first.
    let (scope_filter, scope_params) = match resource_type {
        Some(rt) => (
            "sr.tenant = $1 AND sr.project = $2 AND sr.resource_type = $3",
            vec![
                text(tenant.as_ref()),
                text(project.as_ref()),
                text(rt.as_ref()),
            ],
        ),
        None => (
            "sr.tenant = $1 AND sr.project = $2",
            vec![text(tenant.as_ref()), text(project.as_ref())],
        ),
    };

    let (fragments, params) = where_clauses.iter().fold(
        (Vec::with_capacity(where_clauses.len()), scope_params),
        |(mut fragments, mut params), clause| {
            fragments.push(rebase_placeholders(
                &clause.sql,
                clause.params.len(),
                params.len(),
            ));
            params.extend(clause.params.iter().cloned());
            (fragments, params)
        },
    );

    let where_sql = std::iter::once(scope_filter)
        .chain(fragments.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" AND ");

    // Join the type table only if a clause or sort reads it. Checked on the sort
    // entries, not the ORDER BY, so the join's bind precedes the sort's.
    let reads_type_table = fragments
        .iter()
        .any(|fragment| fragment.contains(RESOURCE_TABLE_ALIAS))
        || state.sort.iter().any(|entry| {
            matches!(
                &entry.target,
                ClauseTarget::DirectColumn { alias, .. } if alias == RESOURCE_TABLE_ALIAS
            )
        });

    // `scope` repeats the anchor's tenant and project, but it leads every type
    // table index, so the predicate there can use the index before the join.
    let (join_sql, params) = match schema {
        Some(schema) if reads_type_table => {
            let scope_key = keys::scope_key(tenant.as_ref(), project.as_ref());
            let (params, i) = bind(params, [SqlParam::Int64(scope_key)]);
            let join = format!(
                "JOIN {table} {RESOURCE_TABLE_ALIAS} \
                 ON {RESOURCE_TABLE_ALIAS}.res_key = sr.res_key \
                 AND {RESOURCE_TABLE_ALIAS}.scope = ${i} ",
                table = schema.table_name,
            );
            (join, params)
        }
        _ => (String::new(), params),
    };

    // Everything the filter reads is bound by now.
    let filter_param_count = params.len();

    let (order_by, params) = build_order_by(&state.sort, params);
    let (params, limit_idx) = bind(
        params,
        [
            SqlParam::Int64(state.max_count.cast_signed()),
            SqlParam::Int64(state.offset.cast_signed()),
        ],
    );
    let offset_idx = limit_idx + 1;

    let resource_table = resource_table_name(&registry.version);
    let filter_sql = format!("FROM {resource_table} sr {join_sql}WHERE {where_sql}");

    FinalQuery {
        page_sql: format!(
            "SELECT sr.resource_id, sr.resource_type, sr.version_id, sr.project \
             {filter_sql}{order_by} \
             LIMIT ${limit_idx} OFFSET ${offset_idx}",
        ),
        filter_sql,
        params,
        filter_param_count,
    }
}

/// ` ORDER BY ...`, or empty when nothing is sortable.
fn build_order_by(sort_entries: &[SortEntry], params: Vec<SqlParam>) -> (String, Vec<SqlParam>) {
    let (parts, params) = sort_entries.iter().fold(
        (Vec::with_capacity(sort_entries.len()), params),
        |(mut parts, params), entry| {
            let (expression, params) = sort_expression(entry, params);
            parts.extend(expression.map(|e| format!("{e} {} NULLS LAST", entry.direction)));
            (parts, params)
        },
    );

    if parts.is_empty() {
        (String::new(), params)
    } else {
        (format!(" ORDER BY {}", parts.join(", ")), params)
    }
}

/// The expression one sort entry orders by, or `None` if its type isn't
/// sortable. A column sorts directly (so a B-tree can supply the order); a
/// shared table sorts by the resource's lowest value via a `MIN` subquery.
fn sort_expression(entry: &SortEntry, params: Vec<SqlParam>) -> (Option<String>, Vec<SqlParam>) {
    let ascending = entry.direction == "ASC";

    match &entry.target {
        ClauseTarget::DirectColumn { alias, columns } => {
            let column = match (entry.param_type.as_str(), columns) {
                // Ascending reads the range's start, descending its end.
                ("date", ParamColumns::Date { start, end })
                | ("quantity", ParamColumns::Quantity { start, end, .. }) => {
                    Some(if ascending { start } else { end })
                }
                ("string", ParamColumns::String { value })
                | ("uri", ParamColumns::Uri { value })
                | ("number", ParamColumns::Number { value }) => Some(value),
                (
                    "token",
                    ParamColumns::Token { code, .. } | ParamColumns::Quantity { code, .. },
                ) => Some(code),
                _ => None,
            };
            (column.map(|column| format!("{alias}.\"{column}\"")), params)
        }
        ClauseTarget::Dynamic {
            table,
            param_identity,
            ..
        } => {
            let column = match entry.param_type.as_str() {
                "date" if ascending => "start_ms",
                "date" => "end_ms",
                "string" | "uri" | "number" => "value",
                "quantity" if ascending => "start_value",
                "quantity" => "end_value",
                "token" => "code",
                _ => return (None, params),
            };
            // Bound only once the subquery is known to use it.
            let (params, i) = bind(params, [SqlParam::Int64(*param_identity)]);
            let subquery = format!(
                "(SELECT MIN(v.{column}) FROM {table} v \
                 WHERE v.res_key = sr.res_key AND v.param_identity = ${i})"
            );
            (Some(subquery), params)
        }
    }
}

fn bind_params<'q>(sql: &'q str, params: &'q [SqlParam]) -> PgQuery<'q> {
    params.iter().fold(
        sqlx::query(AssertSqlSafe(sql)),
        |query, param| match param {
            SqlParam::Text(v) => query.bind(v.as_str()),
            SqlParam::Int64(v) => query.bind(*v),
            SqlParam::Float64(v) => query.bind(*v),
        },
    )
}

async fn fetch_page(
    pool: &Pool<Postgres>,
    sql: &str,
    params: &[SqlParam],
) -> Result<Vec<PgRow>, OperationOutcomeError> {
    bind_params(sql, params).fetch_all(pool).await.map_err(|e| {
        tracing::error!(error = %e, "PG search query failed");
        OperationOutcomeError::fatal(IssueType::exception(), "Search query failed.".to_string())
    })
}

/// The planner's row estimate for the filter. Plans only, so it costs the same
/// at any size.
async fn estimate_rows(
    pool: &Pool<Postgres>,
    query: &FinalQuery,
) -> Result<i64, OperationOutcomeError> {
    let sql = format!("EXPLAIN SELECT 1 {}", query.filter_sql);
    let top: String = bind_params(&sql, query.filter_params())
        .fetch_one(pool)
        .await
        .map_err(|e| {
            tracing::error!(error = %e, "PG search estimate failed");
            OperationOutcomeError::fatal(
                IssueType::exception(),
                "Search estimate failed.".to_string(),
            )
        })?
        .get(0);

    parse_plan_rows(&top).ok_or_else(|| {
        OperationOutcomeError::fatal(
            IssueType::exception(),
            format!("PG search estimate has no row count: '{top}'"),
        )
    })
}

/// Counts matches up to one past `limit.max_rows`; the `LIMIT` stops the scan
/// there. The transaction only scopes the timeout and rolls back on drop.
async fn count_rows(
    pool: &Pool<Postgres>,
    query: &FinalQuery,
    limit: CountLimit,
) -> Result<Count, OperationOutcomeError> {
    let count_failed = |e: sqlx::Error| {
        tracing::error!(error = %e, "PG search count failed");
        OperationOutcomeError::fatal(IssueType::exception(), "Search count failed.".to_string())
    };

    let mut tx = pool.begin().await.map_err(count_failed)?;
    let timeout = format!("SET LOCAL statement_timeout = {}", limit.timeout_ms);
    sqlx::query(AssertSqlSafe(timeout))
        .execute(&mut *tx)
        .await
        .map_err(count_failed)?;

    let sql = format!(
        "SELECT count(*) FROM (SELECT 1 {} LIMIT {}) matches",
        query.filter_sql,
        limit.max_rows + 1
    );
    match bind_params(&sql, query.filter_params())
        .fetch_one(&mut *tx)
        .await
    {
        Ok(row) => {
            let count: i64 = row.get(0);
            Ok(if count > limit.max_rows.cast_signed() {
                Count::AtLeast(count)
            } else {
                Count::Exact(count)
            })
        }
        Err(sqlx::Error::Database(e)) if e.code().as_deref() == Some(QUERY_CANCELED) => {
            Ok(Count::AtLeast(0))
        }
        Err(e) => Err(count_failed(e)),
    }
}

/// Reads `rows=N` from a plan line like
/// `... (cost=0.42..3522.78 rows=133596 width=4)`.
fn parse_plan_rows(plan_line: &str) -> Option<i64> {
    let rest = &plan_line[plan_line.find(" rows=")? + " rows=".len()..];
    rest.split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()
}

fn search_entry(row: &PgRow) -> SearchEntry {
    let resource_type: String = row.get("resource_type");

    SearchEntry {
        id: haste_jwt::ResourceId::new(row.get("resource_id")),
        resource_type: resource_type
            .as_str()
            .try_into()
            .expect("Invalid resource type in search index"),
        version_id: haste_jwt::VersionId::new(row.get("version_id")),
        project: ProjectId::new(row.get("project")).expect("Invalid project id in search index"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pg_search::schema::{SharedTable, generate_schemas};
    use haste_repository::types::SupportedFHIRVersions;

    /// The highest `$n` in `sql`: how many binds Postgres expects.
    fn highest_placeholder(sql: &str) -> usize {
        sql.split('$')
            .skip(1)
            .filter_map(|rest| {
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                digits.parse().ok()
            })
            .max()
            .unwrap_or(0)
    }

    async fn registry() -> SchemaRegistry {
        let parameters = crate::memory::R4_SEARCH_PARAMETERS_INDEX
            .all(&TenantId::System, &ProjectId::System)
            .await
            .expect("system parameters resolve");
        generate_schemas(SupportedFHIRVersions::R4, &parameters)
    }

    fn sort(target: ClauseTarget, param_type: &str) -> SortEntry {
        SortEntry {
            target,
            param_type: param_type.to_string(),
            direction: "DESC",
        }
    }

    /// Totals drop ORDER BY and LIMIT, so the filter must bind exactly its own
    /// placeholders or Postgres rejects it.
    #[tokio::test]
    async fn each_statement_binds_exactly_its_placeholders() {
        let registry = registry().await;
        let patient = registry.schemas.get("Patient").expect("Patient schema");
        let last_updated = registry
            .anchor
            .parameters
            .get("_lastUpdated")
            .expect("_lastUpdated column")
            .clone();
        let birthdate = patient
            .parameters
            .get("birthdate")
            .expect("birthdate column")
            .clone();

        let dynamic = || ClauseTarget::Dynamic {
            table: shared_table_name(&registry.version, SharedTable::String),
            param_identity: 7,
            correlate: Cow::Borrowed(ANCHOR_TABLE_ALIAS),
        };

        // Without, then with, the type table join (whose bind the estimate
        // does read).
        for sorts in [
            vec![
                sort(
                    ClauseTarget::DirectColumn {
                        alias: Cow::Borrowed(ANCHOR_TABLE_ALIAS),
                        columns: last_updated.clone(),
                    },
                    "date",
                ),
                sort(dynamic(), "string"),
            ],
            vec![
                sort(
                    ClauseTarget::DirectColumn {
                        alias: Cow::Borrowed(RESOURCE_TABLE_ALIAS),
                        columns: birthdate.clone(),
                    },
                    "date",
                ),
                sort(dynamic(), "string"),
            ],
        ] {
            let state = QueryState {
                max_count: 20,
                offset: 0,
                total: Some(ACCURATE_COUNT),
                sort: sorts,
            };
            let query = build_final_query(
                &[SqlClause {
                    sql: format!("{ANCHOR_TABLE_ALIAS}.\"resource_id\" = $1"),
                    params: vec![SqlParam::Text("a".to_string())],
                }],
                &registry,
                &TenantId::new("t".to_string()).unwrap(),
                &ProjectId::new("p".to_string()).unwrap(),
                Some(&ResourceType::Patient),
                Some(patient),
                &state,
            );

            assert_eq!(
                highest_placeholder(&query.page_sql),
                query.params.len(),
                "{}",
                query.page_sql
            );
            assert_eq!(
                highest_placeholder(&query.filter_sql),
                query.filter_param_count,
                "{}",
                query.filter_sql
            );
        }
    }

    #[test]
    fn type_clause_binds_each_type() {
        let clause = type_clause(&[ResourceType::Patient, ResourceType::Observation]);
        assert_eq!(clause.sql, "sr.resource_type IN ($1, $2)");
        assert_eq!(clause.params.len(), 2);
        assert_eq!(type_clause(&[]).sql, "FALSE");
    }

    #[test]
    fn plan_rows_are_read_from_the_top_node() {
        assert_eq!(
            parse_plan_rows(
                "Index Only Scan using idx on r4_resource_idx sr  \
                 (cost=0.42..3522.78 rows=133596 width=4)"
            ),
            Some(133_596)
        );
        assert_eq!(
            parse_plan_rows("Result  (cost=0.00..0.01 rows=1 width=4)"),
            Some(1)
        );
        assert_eq!(parse_plan_rows("no estimate here"), None);
    }

    #[test]
    fn a_short_page_is_exact() {
        assert_eq!(refine_estimate(5_000, 7, 0, 20), 7);
        assert_eq!(refine_estimate(5_000, 7, 40, 20), 47);
        assert_eq!(refine_estimate(5_000, 0, 0, 20), 0);
    }

    #[test]
    fn a_full_page_raises_a_low_estimate() {
        assert_eq!(refine_estimate(10, 20, 100, 20), 120);
        assert_eq!(refine_estimate(133_596, 20, 0, 20), 133_596);
    }

    #[test]
    fn a_page_past_the_end_caps_the_estimate() {
        assert_eq!(refine_estimate(5_000, 0, 200, 20), 200);
        assert_eq!(refine_estimate(150, 0, 200, 20), 150);
    }

    /// `query`'s parameters as one branch.
    fn filter(query: &str) -> AnyOf {
        let parameters = ParsedParameters::try_from(query)
            .expect("parses")
            .owned_parameters()
            .into_iter()
            .map(|parameter| match parameter {
                ParsedParameter::Resource(parameter) | ParsedParameter::Result(parameter) => {
                    parameter
                }
            })
            .collect();
        AnyOf(vec![crate::AllOf(parameters)])
    }

    async fn planned(resource_type: ResourceType, query: &str) -> PlannedFilter {
        plan_filter(&resource_type, &filter(query))
            .await
            .unwrap_or_else(|error| panic!("{query} plans: {error}"))
    }

    #[tokio::test]
    async fn a_filter_plans_to_the_clauses_a_search_uses() {
        // A chain is a correlated EXISTS on the referenced row's type table;
        // :not excludes the rows holding the token.
        let restricted = planned(
            ResourceType::Observation,
            "patient:Patient.organization=Organization/o-1&_security:not=R",
        )
        .await;
        assert!(
            restricted
                .sql
                .starts_with("((EXISTS (SELECT 1 FROM r4_resource_idx c0 JOIN r4_patient_idx ct0")
        );
        assert!(
            restricted
                .sql
                .contains(r#"ct0."organization_type" = $2 AND ct0."organization_id" = $3"#)
        );
        assert!(
            restricted
                .sql
                .contains(" AND NOT EXISTS (SELECT 1 FROM r4_param_token_idx v")
        );
        assert_eq!(highest_placeholder(&restricted.sql), restricted.binds);

        let encounters = planned(ResourceType::Encounter, "participant=Practitioner/p-1").await;
        assert_eq!(
            encounters.sql,
            "(EXISTS (SELECT 1 FROM r4_param_reference_idx v WHERE v.res_key = sr.res_key \
             AND v.param_identity = $1 AND ((v.target_resource_type = $2 AND v.target_id = $3))))"
        );

        let members = planned(ResourceType::Patient, "_id=a,b").await;
        assert_eq!(
            members.sql,
            r#"((sr."resource_id" = $1 OR sr."resource_id" = $2))"#
        );
        assert_eq!(members.binds, 2);

        let listed = planned(ResourceType::Patient, "_list=l-1").await;
        assert!(
            listed
                .sql
                .starts_with("(EXISTS (SELECT 1 FROM r4_resource_idx l")
        );
    }

    #[tokio::test]
    async fn a_filter_the_planner_cannot_index_is_refused() {
        for (resource_type, query) in [
            // Not a parameter of the type.
            (ResourceType::Patient, "nope=1"),
            // No expression, so nothing is indexed.
            (ResourceType::Patient, "_text=x"),
            (ResourceType::Patient, "_content=x"),
            // Modifiers the planner does not search.
            (ResourceType::Observation, "code:in=http://example.org/vs"),
            (ResourceType::Observation, "code:below=http://loinc.org|1"),
            (ResourceType::Patient, "name:text=x"),
            (ResourceType::Patient, "general-practitioner:identifier=x|1"),
            // Chains over a non-reference, or past the depth limit.
            (ResourceType::Patient, "name.family=x"),
            (
                ResourceType::Observation,
                "subject:Patient.organization.partof.partof.name=x",
            ),
            // Types with no table.
            (ResourceType::Location, "near=1|2|3|km"),
            (ResourceType::Observation, "code-value-quantity=x$1"),
            // A value the planner cannot read.
            (ResourceType::Patient, "_list=$current-allergies"),
        ] {
            assert!(
                plan_filter(&resource_type, &filter(query)).await.is_err(),
                "{query} on {} is refused",
                resource_type.as_ref()
            );
        }
    }

    #[tokio::test]
    async fn a_search_still_reads_a_parameter_without_an_expression() {
        let registry = registry().await;
        let scope = SearchScope {
            parameter_resolver: &crate::memory::R4_SEARCH_PARAMETERS_INDEX,
            registry: &registry,
            schema: registry.schemas.get("Patient"),
            tenant: &TenantId::System,
            project: &ProjectId::System,
            resource_type: Some(&ResourceType::Patient),
            indexed_only: false,
        };
        assert!(
            resolve_parameter(&scope, Some(&ResourceType::Patient), "_text")
                .await
                .is_ok()
        );
    }
}
