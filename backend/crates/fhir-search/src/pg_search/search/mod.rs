use std::{borrow::Cow, sync::Arc};

use haste_fhir_client::{
    request::SearchRequest,
    url::{Parameter, ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use sqlx::{AssertSqlSafe, Pool, Postgres, Row, postgres::PgRow};

use crate::{
    AccessFilter, AnyOf, MAX_COUNT, MAX_SORT_KEYS, ParameterLevel, ResolvedParameter, SearchEntry,
    SearchOptions, SearchParameterResolve, SearchReturn,
    pg_search::{
        PARALLEL_WORKERS, keys,
        schema::{
            ParamColumns, ResourceTypeSchema, SchemaRegistry, is_indexed, resource_table_name,
            shared_table_for, shared_table_name,
        },
    },
    query::{
        QueryBuildError, max_count, parse_u64, require_expression, type_filter, unapplied_filter,
        value::Values,
    },
};

use clauses::{
    ANCHOR_TABLE_ALIAS, ClauseTarget, RESOURCE_TABLE_ALIAS, RESOURCE_TABLE_COLUMN,
    SHARED_TABLE_ALIAS, SqlClause, SqlParam, bind, rebase_placeholders, resolve_param_identity,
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
    /// The parameter, as `_sort` names it without its direction.
    name: String,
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
    resource_type: Option<&'a AnyResourceType>,
    /// The FHIR release of the registry's tables: a type name in the query
    /// is one of its.
    release: FHIRRelease,
    /// Refuse a parameter without an expression, which nothing is indexed for.
    /// A search lets one match nothing; a filter checked before it is kept
    /// must not.
    indexed_only: bool,
    /// What the caller may read of each type, for the rows the search's own
    /// parameters read through ([`SearchOptions::access_filters`]). Empty for
    /// what the server adds: a filter or a constraint reads what it was
    /// written to.
    access_filters: &'a [AccessFilter],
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
        release: schema_registry.release,
        indexed_only: false,
        access_filters: options
            .map(|options| &*options.access_filters)
            .unwrap_or_default(),
    };
    let row = scope.root_row();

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
                where_clauses.push(resource_clause(&scope, &row, param).await?);
            }
            ParsedParameter::Result(param) => {
                state = apply_result_parameter(&scope, param, state).await?;
            }
        }
    }

    if let Some(types) = type_filter(scope.release, search_request)? {
        where_clauses.push(type_clause(&types));
    }

    // `ANDed` with the client's parameters like any other clause, so nothing in
    // the URL can widen them; in the same WHERE, so totals and paging count only
    // the rows they leave.
    where_clauses.extend(
        added_clauses(&scope, options)
            .await
            .map_err(|error| unapplied_filter(&error))?,
    );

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

fn request_parts(request: &SearchRequest) -> (Option<&AnyResourceType>, &ParsedParameters) {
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
    resource_type: Option<&AnyResourceType>,
    name: &str,
) -> Result<ResolvedParameter, OperationOutcomeError> {
    let parameter = scope
        .parameter_resolver
        .by_name(
            scope.release,
            scope.tenant,
            scope.project,
            resource_type,
            name,
        )
        .await?
        .ok_or_else(|| QueryBuildError::MissingParameter(name.to_string()))?;
    if scope.indexed_only {
        require_expression(name, &parameter)?;
    }
    Ok(parameter)
}

/// The condition `filter` adds to a search of `resource_type`, built as a
/// search builds it but not run. [`SearchEngine::check_filter`] plans a filter
/// this way to check it.
///
/// Stricter than a search in one way: a parameter without an expression is
/// refused, since nothing is indexed for it and it would match no row.
///
/// [`SearchEngine::check_filter`]: crate::SearchEngine::check_filter
pub(super) async fn plan_filter<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    registry: &SchemaRegistry,
    tenant: &TenantId,
    project: &ProjectId,
    resource_type: &AnyResourceType,
    filter: &AnyOf,
) -> Result<SqlClause, OperationOutcomeError> {
    let scope = SearchScope {
        parameter_resolver,
        registry,
        schema: registry.schemas.get(resource_type.as_ref()),
        tenant,
        project,
        resource_type: Some(resource_type),
        release: registry.release,
        indexed_only: true,
        access_filters: &[],
    };
    any_of_clause(&scope, &scope.root_row(), filter).await
}

/// The resource types a search of `resource_type` by `parameters` reads
/// besides the rows it returns ([`SearchEngine::read_through`]): the type
/// each link of a chained parameter is followed into, and `List` for `_list`.
/// Resolved as a search resolves them and not run; a type is listed once.
///
/// [`SearchEngine::read_through`]: crate::SearchEngine::read_through
pub(super) async fn read_through<ParameterResolver: SearchParameterResolve>(
    parameter_resolver: &Arc<ParameterResolver>,
    registry: &SchemaRegistry,
    tenant: &TenantId,
    project: &ProjectId,
    resource_type: Option<&AnyResourceType>,
    parameters: &ParsedParameters,
) -> Result<Vec<AnyResourceType>, OperationOutcomeError> {
    let scope = SearchScope {
        parameter_resolver,
        registry,
        schema: resource_type
            .and_then(|resource_type| registry.schemas.get(resource_type.as_ref())),
        tenant,
        project,
        resource_type,
        release: registry.release,
        indexed_only: false,
        access_filters: &[],
    };

    let mut read: Vec<AnyResourceType> = Vec::new();
    for parameter in parameters.parameters() {
        let ParsedParameter::Resource(parameter) = parameter else {
            continue;
        };
        if parameter.is_chained() {
            for target_type in chained::chain_types(&scope, parameter).await? {
                if !read.contains(&target_type) {
                    read.push(target_type);
                }
            }
        } else if parameter.name == "_list" && !read.contains(&AnyResourceType::List) {
            read.push(AnyResourceType::List);
        }
    }
    Ok(read)
}

/// The clause `param` is for `row`, a row of the scope's type: the searched
/// row, or one a search reads through.
async fn resource_clause<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    row: &ClauseRow<'_>,
    param: &Parameter,
) -> Result<SqlClause, OperationOutcomeError> {
    if param.is_chained() {
        return chained::chained_clause(scope, row, param).await;
    }
    if param.name == "_list" {
        return list_clause(scope, row, param).await;
    }

    let parameter = resolve_parameter(scope, scope.resource_type, &param.name).await?;
    let target = clause_target(scope, row, &parameter);
    Ok(parameter_to_sql_clause(
        scope.release,
        &parameter,
        &target,
        param,
    )?)
}

/// `_list=id[,id]`: rows named by an `entry.item` of one of the `List`s, as
/// `EXISTS (SELECT 1 FROM anchor l JOIN items v ON ... WHERE l.id IN (...) AND
/// <item is this row>)`. A `List` counts only if it is one of the caller's
/// rows of the type ([`read_through_sql`]).
async fn list_clause<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    row: &ClauseRow<'_>,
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

    let item = resolve_parameter(scope, Some(&AnyResourceType::List), "item").await?;
    let within = row.alias_suffix();
    let list = format!("l{within}");
    let list_row = ClauseRow {
        anchor: Cow::Owned(list.clone()),
        type_table: None,
    };
    let target = clause_target(scope, &list_row, &item);
    let (type_column, id_column) = clauses::reference_exprs(&target)?;
    let is_item = format!(
        "{id_column} = {item}.resource_id AND {type_column} = {item}.resource_type",
        item = row.anchor,
    );

    let placeholders = (1..=ids.len())
        .map(|i| format!("${i}"))
        .collect::<Vec<_>>()
        .join(", ");
    let mut params = ids;
    // The items are joined to their List. An `EXISTS` of their own would read
    // two rows outside it, the List and the searched row, and would not be
    // planned as a join: every List's items would be read to answer for one.
    let (items_join, is_item_sql) = match &target {
        ClauseTarget::Dynamic {
            table,
            param_identity,
            correlate,
        } => {
            params.push(SqlParam::Int64(*param_identity));
            (
                format!(
                    " JOIN {table} {SHARED_TABLE_ALIAS} \
                     ON {SHARED_TABLE_ALIAS}.res_key = {correlate}.res_key"
                ),
                format!(
                    "{SHARED_TABLE_ALIAS}.param_identity = ${bind} AND {is_item}",
                    bind = params.len(),
                ),
            )
        }
        ClauseTarget::DirectColumn { .. } => (String::new(), format!("({is_item})")),
    };

    // Only a List that is one of the caller's rows of the type is read.
    let list_row = ClauseRow {
        type_table: scope
            .registry
            .schemas
            .get(AnyResourceType::List.as_ref())
            .map(|schema| (Cow::Owned(format!("lt{within}")), schema)),
        ..list_row
    };
    let (type_join, narrowed) =
        read_through_sql(scope, &list_row, &AnyResourceType::List, false, &mut params).await?;

    let anchor_table = resource_table_name(scope.registry.release);
    Ok(SqlClause {
        sql: format!(
            "EXISTS (SELECT 1 FROM {anchor_table} {list}{items_join}{type_join} \
             WHERE {list}.tenant = {ANCHOR_TABLE_ALIAS}.tenant \
             AND {list}.project = {ANCHOR_TABLE_ALIAS}.project \
             AND {list}.resource_type = 'List' AND {list}.resource_id IN ({placeholders}) \
             AND {indexed} AND {is_item_sql}{narrowed})",
            indexed = is_indexed(&list),
        ),
        params,
    })
}

/// `sr.resource_type IN (...)`; empty (`_type=`) is `FALSE`.
fn type_clause(types: &[AnyResourceType]) -> SqlClause {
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
    row: &ClauseRow<'_>,
    any_of: &AnyOf,
) -> Result<SqlClause, OperationOutcomeError> {
    let mut branches = Vec::with_capacity(any_of.0.len());
    let mut params = Vec::new();
    for branch in &any_of.0 {
        let mut conjuncts = Vec::with_capacity(branch.0.len());
        for param in &branch.0 {
            let clause = resource_clause(scope, row, param).await?;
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

/// The clauses of what the server added to the search in `scope` on the
/// caller's behalf: the rows of each type the caller may see. Their
/// parameters are resolved as [`plan_filter`] checks a constraint, so one a
/// policy could not have been kept with (a parameter nothing is indexed for)
/// is refused here too, rather than matching nothing, which would hide
/// nothing for a deny.
async fn added_clauses<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    options: Option<&SearchOptions>,
) -> Result<Vec<SqlClause>, OperationOutcomeError> {
    // Not the caller's parameters, so what they read through is not narrowed.
    let strict = SearchScope {
        access_filters: &[],
        indexed_only: true,
        ..*scope
    };
    let row = scope.root_row();
    let mut clauses = Vec::new();
    for filter in options
        .map(|options| &*options.access_filters)
        .unwrap_or_default()
    {
        match strict.resource_type {
            Some(searched) if *searched != filter.resource_type => {}
            Some(_) => clauses.extend(access_filter_clauses(&strict, &row, filter).await?),
            None => clauses.push(typed_access_filter_clause(&strict, filter).await?),
        }
    }
    Ok(clauses)
}

/// What `filter` requires of `row`, a row of its type, read in `scope`, a scope
/// of that type: one of the permit branches, and none of the deny branches. A
/// deny clause that is unknown for a row (a comparison with no value) does not
/// hide it: only a match does.
async fn access_filter_clauses<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    row: &ClauseRow<'_>,
    filter: &AccessFilter,
) -> Result<Vec<SqlClause>, OperationOutcomeError> {
    let mut clauses = Vec::with_capacity(2);
    if let Some(permit) = &filter.permit {
        clauses.push(any_of_clause(scope, row, permit).await?);
    }
    if !filter.deny.0.is_empty() {
        let deny = any_of_clause(scope, row, &filter.deny).await?;
        clauses.push(SqlClause {
            sql: format!("{} IS NOT TRUE", deny.sql),
            params: deny.params,
        });
    }
    Ok(clauses)
}

/// [`access_filter_clauses`] in a search across types, where `filter`'s type is one of
/// several: a row of another type passes, and one of this type must meet them.
/// Its type table is not joined there, so a clause that reads it does so for
/// the row's own entry in it.
async fn typed_access_filter_clause<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    filter: &AccessFilter,
) -> Result<SqlClause, OperationOutcomeError> {
    let schema = scope.registry.schemas.get(filter.resource_type.as_ref());
    let typed = SearchScope {
        resource_type: Some(&filter.resource_type),
        schema,
        ..*scope
    };

    let mut params = vec![SqlParam::Text(filter.resource_type.as_ref().to_string())];
    let mut conjuncts = Vec::new();
    for clause in access_filter_clauses(&typed, &typed.root_row(), filter).await? {
        conjuncts.push(rebase_placeholders(
            &clause.sql,
            clause.params.len(),
            params.len(),
        ));
        params.extend(clause.params);
    }
    let met = if conjuncts.is_empty() {
        "TRUE".to_string()
    } else {
        conjuncts.join(" AND ")
    };

    let reads_type_table = met.contains(RESOURCE_TABLE_COLUMN);
    let met = match schema {
        Some(schema) if reads_type_table => {
            let scope_key = keys::scope_key(scope.tenant.as_ref(), scope.project.as_ref());
            let (bound, i) = bind(params, [SqlParam::Int64(scope_key)]);
            params = bound;
            format!(
                "EXISTS (SELECT 1 FROM {table} {RESOURCE_TABLE_ALIAS} \
                 WHERE {RESOURCE_TABLE_ALIAS}.res_key = {ANCHOR_TABLE_ALIAS}.res_key \
                 AND {RESOURCE_TABLE_ALIAS}.scope = ${i} AND {met})",
                table = schema.table_name,
            )
        }
        _ => format!("({met})"),
    };
    Ok(SqlClause {
        sql: format!("({ANCHOR_TABLE_ALIAS}.resource_type <> $1 OR {met})"),
        params,
    })
}

/// What a subquery adds for `row`, a row of `resource_type` that the search
/// reads through (one a chained parameter is followed into, or a `_list`'s
/// `List`): the join of the row's type table, and ` AND` what every access
/// filter of the type ([`SearchOptions::access_filters`]) requires of the
/// row, which is nothing for a type they do not narrow. Binds are added to
/// `params`.
///
/// The type table is joined when `reads_type_table`, or for a column a
/// constraint reads: the join filters nothing, so it is left out otherwise.
///
/// The constraints are built as a search of the type builds them
/// ([`access_filter_clauses`]), against the row the subquery already reads. What a
/// constraint reads through in turn is not narrowed: its policy wrote it.
async fn read_through_sql<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    row: &ClauseRow<'_>,
    resource_type: &AnyResourceType,
    reads_type_table: bool,
    params: &mut Vec<SqlParam>,
) -> Result<(String, String), OperationOutcomeError> {
    let mut required = Vec::new();
    for filter in AccessFilter::of(scope.access_filters, resource_type) {
        let typed = SearchScope {
            resource_type: Some(resource_type),
            schema: scope.registry.schemas.get(resource_type.as_ref()),
            indexed_only: true,
            access_filters: &[],
            ..*scope
        };
        // Boxed: a constraint may itself hold a chained parameter or `_list`.
        required.extend(
            Box::pin(access_filter_clauses(&typed, row, filter))
                .await
                .map_err(|error| unapplied_filter(&error))?,
        );
    }

    let type_join = match &row.type_table {
        // A clause writes a column of the table as `alias."column"`.
        Some((alias, schema))
            if reads_type_table
                || required
                    .iter()
                    .any(|clause| clause.sql.contains(&format!("{alias}.\""))) =>
        {
            params.push(SqlParam::Int64(keys::scope_key(
                scope.tenant.as_ref(),
                scope.project.as_ref(),
            )));
            format!(
                " JOIN {table} {alias} ON {alias}.res_key = {anchor}.res_key \
                 AND {alias}.scope = ${bind}",
                table = schema.table_name,
                anchor = row.anchor,
                bind = params.len(),
            )
        }
        _ => String::new(),
    };
    let narrowed = required.into_iter().fold(String::new(), |mut sql, clause| {
        sql.push_str(" AND ");
        sql.push_str(&bound_after(params, clause));
        sql
    });
    Ok((type_join, narrowed))
}

/// `clause`'s SQL once its binds follow `params`, which they are added to.
fn bound_after(params: &mut Vec<SqlParam>, clause: SqlClause) -> String {
    let sql = rebase_placeholders(&clause.sql, clause.params.len(), params.len());
    params.extend(clause.params);
    sql
}

/// A resource row clauses are read against: its anchor row, and its type
/// table when one is joined.
#[derive(Clone)]
struct ClauseRow<'a> {
    anchor: Cow<'static, str>,
    type_table: Option<(Cow<'static, str>, &'a ResourceTypeSchema)>,
}

impl ClauseRow<'_> {
    /// What a subquery that reads from this row ends its aliases with, so
    /// they are not those of a subquery it is written inside: nothing for the
    /// searched row, this row's alias for one read through.
    fn alias_suffix(&self) -> String {
        if self.anchor == ANCHOR_TABLE_ALIAS {
            String::new()
        } else {
            format!("_{}", self.anchor)
        }
    }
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
                .map(|table| shared_table_name(scope.registry.release, table))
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
    release: FHIRRelease,
    parameter: &ResolvedParameter,
    target: &ClauseTarget,
    param: &Parameter,
) -> Result<SqlClause, QueryBuildError> {
    // Parsed as every backend parses them; the type chooses the clause.
    match &Values::parse(release, param, &parameter.search_parameter.type_)? {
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
                let entry = sort_entry(scope, value).await?;
                // A parameter sorts once: where it is named first decides the
                // order, and naming it again changes nothing.
                if sort.iter().any(|earlier| earlier.name == entry.name) {
                    continue;
                }
                if sort.len() == MAX_SORT_KEYS {
                    return Err(QueryBuildError::TooManySortParameters(MAX_SORT_KEYS).into());
                }
                sort.push(entry);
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
        name: name.to_string(),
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
    resource_type: Option<&AnyResourceType>,
    schema: Option<&ResourceTypeSchema>,
    state: &QueryState,
) -> FinalQuery {
    let text = |value: &str| SqlParam::Text(value.to_string());

    // Scope binds come first. The scope is the project's resources: an
    // anchor row that remembers a delete is not one.
    let indexed = is_indexed(ANCHOR_TABLE_ALIAS);
    let (scope_filter, scope_params) = match resource_type {
        Some(rt) => (
            format!("sr.tenant = $1 AND sr.project = $2 AND sr.resource_type = $3 AND {indexed}"),
            vec![
                text(tenant.as_ref()),
                text(project.as_ref()),
                text(rt.as_ref()),
            ],
        ),
        None => (
            format!("sr.tenant = $1 AND sr.project = $2 AND {indexed}"),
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

    let where_sql = std::iter::once(scope_filter.as_str())
        .chain(fragments.iter().map(String::as_str))
        .collect::<Vec<_>>()
        .join(" AND ");

    // Join the type table only if a clause or sort reads it. A clause reads it
    // through one of its columns, not wherever the alias's letters occur
    // (`sr."_lastupdated_start"` and `v.start_ms` hold them too). Checked on the
    // sort entries, not the ORDER BY, so the join's bind precedes the sort's.
    let reads_type_table = fragments
        .iter()
        .any(|fragment| fragment.contains(RESOURCE_TABLE_COLUMN))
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

    let resource_table = resource_table_name(registry.release);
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
            SqlParam::TextArray(v) => query.bind(v.as_slice()),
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

/// The workers a count's scan may start: Postgres' own default. A count reads
/// every match up to its limit, so workers pay back there as they do not on a
/// page.
const COUNT_PARALLEL_WORKERS: &str = "2";

/// Counts matches up to one past `limit.max_rows`; the `LIMIT` stops the scan
/// there. The transaction only scopes the timeout and the workers, and rolls
/// back on drop.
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
    sqlx::query("SELECT set_config('statement_timeout', $1, true), set_config($2, $3, true)")
        .bind(limit.timeout_ms.to_string())
        .bind(PARALLEL_WORKERS)
        .bind(COUNT_PARALLEL_WORKERS)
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
    // The index holds the type a row was written as, of whichever release.
    let resource_type: &str = row.get("resource_type");

    SearchEntry {
        id: haste_jwt::ResourceId::new(row.get("resource_id")),
        resource_type: AnyResourceType::parse_any_release(resource_type)
            .expect("Invalid resource type in search index"),
        version_id: haste_jwt::VersionId::new(row.get("version_id")),
        project: ProjectId::new(row.get("project")).expect("Invalid project id in search index"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pg_search::schema::{SharedTable, generate_schemas};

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
        let parameters = crate::memory::system_parameters(FHIRRelease::R4).all_parameters();
        generate_schemas(FHIRRelease::R4, &parameters)
    }

    /// A chain level joins its type table only when the next link or the
    /// final parameter is one of that table's columns.
    #[tokio::test]
    async fn a_chain_level_joins_its_type_table_only_when_it_is_read() {
        let registry = registry().await;
        let resolver = crate::memory::system_parameters(FHIRRelease::R4).clone();
        let tenant = TenantId::new("t".to_string()).unwrap();
        let project = ProjectId::new("p".to_string()).unwrap();
        let scope = SearchScope {
            parameter_resolver: &resolver,
            registry: &registry,
            schema: registry.schemas.get("Observation"),
            tenant: &tenant,
            project: &project,
            resource_type: Some(&AnyResourceType::Observation),
            release: FHIRRelease::R4,
            indexed_only: false,
            access_filters: &[],
        };

        for (query, joined, not_joined) in [
            // `name` and `identifier` repeat, so they are in the shared tables.
            ("subject:Patient.name=Smith", vec![], vec!["r4_patient_idx"]),
            (
                "subject:Patient.identifier=http://example.org/mrn|1",
                vec![],
                vec!["r4_patient_idx"],
            ),
            // `gender` is a column of the Patient table.
            (
                "subject:Patient.gender=male",
                vec!["JOIN r4_patient_idx ct0"],
                vec![],
            ),
            // The second link is read from a Patient column; the final
            // parameter from a shared table.
            (
                "subject:Patient.organization.name=Clinic",
                vec!["JOIN r4_patient_idx ct0"],
                vec!["r4_organization_idx"],
            ),
        ] {
            let parameters = ParsedParameters::try_from(query)
                .ok()
                .expect("a query parses");
            let Some(ParsedParameter::Resource(param)) = parameters.parameters().first() else {
                panic!("'{query}' is a resource parameter");
            };
            let clause = chained::chained_clause(&scope, &scope.root_row(), param)
                .await
                .ok()
                .expect("a chain builds");

            for table in joined {
                assert!(clause.sql.contains(table), "{query}: {}", clause.sql);
            }
            for table in not_joined {
                assert!(!clause.sql.contains(table), "{query}: {}", clause.sql);
            }
            assert_eq!(
                highest_placeholder(&clause.sql),
                clause.params.len(),
                "{query}: {}",
                clause.sql
            );
        }
    }

    /// The clause of the one parameter in `query`, in a search of
    /// `resource_type`.
    async fn clause(resource_type: AnyResourceType, query: &str) -> SqlClause {
        clause_reading(resource_type, query, &[])
            .await
            .ok()
            .expect("the parameter is searchable")
    }

    /// [`clause`] for a caller who may read of each type what
    /// `access_filters` let through.
    async fn clause_reading(
        resource_type: AnyResourceType,
        query: &str,
        access_filters: &[AccessFilter],
    ) -> Result<SqlClause, OperationOutcomeError> {
        let scope = SearchScope {
            access_filters,
            ..scope(Some(&resource_type))
        };
        let parameters = ParsedParameters::try_from(query)
            .ok()
            .expect("a query parses");
        let [ParsedParameter::Resource(parameter)] = &parameters.parameters()[..] else {
            panic!("'{query}' is not one search parameter");
        };

        let clause = resource_clause(&scope, &scope.root_row(), parameter).await?;
        assert_binds(&clause);
        Ok(clause)
    }

    /// The caller's rows of `resource_type`: those `permit` matches, when
    /// given, less those `deny` matches.
    fn access_filter(
        resource_type: AnyResourceType,
        permit: Option<&str>,
        deny: Option<&str>,
    ) -> AccessFilter {
        AccessFilter {
            resource_type,
            permit: permit.map(filter),
            deny: deny.map_or_else(|| AnyOf(vec![]), filter),
        }
    }

    fn sort(target: ClauseTarget, param_type: &str) -> SortEntry {
        SortEntry {
            name: param_type.to_string(),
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
            table: shared_table_name(registry.release, SharedTable::String),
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
                Some(&AnyResourceType::Patient),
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

    /// A subquery is planned as a join only if it reads no row but the one
    /// outside it, so a repeating reference's rows are in the `FROM` of the
    /// link that follows it, not in an `EXISTS` of their own inside it.
    #[tokio::test]
    async fn a_chain_joins_a_repeating_reference_to_the_row_it_names() {
        let first = clause(AnyResourceType::Observation, "performer:Practitioner._id=a").await;
        assert_eq!(
            first.sql,
            "EXISTS (SELECT 1 FROM r4_param_reference_idx r0 \
             JOIN r4_resource_idx c0 ON c0.resource_id = r0.target_id \
             WHERE c0.tenant = sr.tenant AND c0.project = sr.project \
             AND c0.resource_type = 'Practitioner' AND c0.deleted_at IS NULL \
             AND r0.res_key = sr.res_key AND r0.param_identity = $1 \
             AND r0.target_resource_type = 'Practitioner' \
             AND ((c0.\"resource_id\" = $2)))"
        );

        // A later link's reference is held by the row of the link before it.
        let later = clause(
            AnyResourceType::Observation,
            "patient:Patient.general-practitioner:Practitioner._id=a",
        )
        .await;
        assert!(
            later.sql.contains(
                "AND (EXISTS (SELECT 1 FROM r4_param_reference_idx r1 \
                 JOIN r4_resource_idx c1 ON c1.resource_id = r1.target_id "
            ),
            "{}",
            later.sql
        );
        assert!(
            later.sql.contains(
                "AND r1.res_key = c0.res_key AND r1.param_identity = $1 \
                 AND r1.target_resource_type = 'Practitioner' AND ("
            ),
            "{}",
            later.sql
        );
    }

    #[tokio::test]
    async fn a_chain_reads_a_reference_column_on_the_row_holding_it() {
        let clause = clause(AnyResourceType::Observation, "subject:Patient._id=a").await;
        assert_eq!(
            clause.sql,
            "EXISTS (SELECT 1 FROM r4_resource_idx c0 \
             WHERE c0.tenant = sr.tenant AND c0.project = sr.project \
             AND c0.resource_type = 'Patient' AND c0.deleted_at IS NULL \
             AND (rt.\"subject_id\" = c0.resource_id AND rt.\"subject_type\" = 'Patient') \
             AND ((c0.\"resource_id\" = $1)))"
        );
    }

    /// The types a search of `resource_type` by `query` reads besides the
    /// rows it returns.
    async fn read(
        resource_type: AnyResourceType,
        query: &str,
    ) -> Result<Vec<AnyResourceType>, OperationOutcomeError> {
        read_through(
            crate::memory::system_parameters(FHIRRelease::R4),
            crate::pg_search::schema_registry(FHIRRelease::R4),
            &TenantId::System,
            &ProjectId::System,
            Some(&resource_type),
            &ParsedParameters::try_from(query)
                .ok()
                .expect("a query parses"),
        )
        .await
    }

    #[tokio::test]
    async fn a_search_reads_the_types_its_chains_follow_and_list() {
        use AnyResourceType::{List, Observation, Organization, Patient};

        assert_eq!(
            read(Observation, "code=a&status:not=final&_count=5&_sort=-date")
                .await
                .unwrap(),
            []
        );
        assert_eq!(
            read(Observation, "subject:Patient.family:exact=a")
                .await
                .unwrap(),
            [Patient]
        );
        // Every link's type, outermost first, each once.
        assert_eq!(
            read(
                Observation,
                "subject:Patient.organization.name=a&patient:Patient.family=b&_list=l-1&_list=l-2"
            )
            .await
            .unwrap(),
            [Patient, Organization, List]
        );
    }

    /// A chain a search would refuse is refused before anything is read.
    #[tokio::test]
    async fn a_chain_that_does_not_resolve_reads_nothing() {
        for query in [
            // Several targets, none named.
            "subject.family=a",
            // Not a reference.
            "code.family=a",
            // Not a parameter of the type followed into.
            "subject:Patient.no-such-parameter=a",
            "subject:Patient.organization.partof.partof.name=a",
        ] {
            assert!(
                read(AnyResourceType::Observation, query).await.is_err(),
                "{query}"
            );
        }
    }

    #[tokio::test]
    async fn a_list_is_joined_to_its_items() {
        let clause = clause(AnyResourceType::Patient, "_list=a,b").await;
        assert_eq!(
            clause.sql,
            "EXISTS (SELECT 1 FROM r4_resource_idx l \
             JOIN r4_param_reference_idx v ON v.res_key = l.res_key \
             WHERE l.tenant = sr.tenant AND l.project = sr.project \
             AND l.resource_type = 'List' AND l.resource_id IN ($1, $2) \
             AND l.deleted_at IS NULL \
             AND v.param_identity = $3 AND v.target_id = sr.resource_id \
             AND v.target_resource_type = sr.resource_type)"
        );
    }

    /// A level's row must be one of the caller's rows of its type, tested on
    /// the row the level already reads.
    #[tokio::test]
    async fn a_chain_follows_only_the_callers_rows_of_a_type() {
        use AnyResourceType::{Observation, Organization, Patient};

        // An anchor column: nothing is joined for it.
        let own = [access_filter(Patient, Some("_id=p-1,p-2"), Some("_id=p-2"))];
        let narrowed = clause_reading(Observation, "subject:Patient._id=a", &own)
            .await
            .unwrap();
        assert_eq!(
            narrowed.sql,
            "EXISTS (SELECT 1 FROM r4_resource_idx c0 \
             WHERE c0.tenant = sr.tenant AND c0.project = sr.project \
             AND c0.resource_type = 'Patient' AND c0.deleted_at IS NULL \
             AND (rt.\"subject_id\" = c0.resource_id AND rt.\"subject_type\" = 'Patient') \
             AND ((c0.\"resource_id\" = ANY($1::text[]))) \
             AND ((c0.\"resource_id\" = $2)) IS NOT TRUE \
             AND ((c0.\"resource_id\" = $3)))"
        );

        // A column of the type's table: joined for the constraint alone.
        let women = [access_filter(Patient, Some("gender=female"), None)];
        let unnarrowed = clause(Observation, "subject:Patient.name=Smith").await;
        assert!(!unnarrowed.sql.contains("r4_patient_idx"));
        let narrowed = clause_reading(Observation, "subject:Patient.name=Smith", &women)
            .await
            .unwrap();
        assert!(
            narrowed
                .sql
                .contains("JOIN r4_patient_idx ct0 ON ct0.res_key = c0.res_key AND ct0.scope = $1"),
            "{}",
            narrowed.sql
        );
        assert!(
            narrowed.sql.contains("AND ((ct0.\"gender"),
            "{}",
            narrowed.sql
        );

        // Each level by the rows of its own type; a type not listed, in full.
        let both = [
            access_filter(Organization, Some("_id=o-1"), None),
            access_filter(Patient, None, Some("_id=p-2")),
        ];
        let chain = "subject:Patient.organization.name=Clinic";
        let narrowed = clause_reading(Observation, chain, &both).await.unwrap();
        assert!(
            narrowed
                .sql
                .contains("AND ((c0.\"resource_id\" = $2)) IS NOT TRUE AND (EXISTS"),
            "{}",
            narrowed.sql
        );
        assert!(
            narrowed
                .sql
                .contains("AND ((c1.\"resource_id\" = $3)) AND ("),
            "{}",
            narrowed.sql
        );
        let patients_only = clause_reading(Observation, chain, &both[1..])
            .await
            .unwrap();
        assert!(!patients_only.sql.contains("c1.\"resource_id\""));

        // AccessFilter that let none through: the level matches nothing.
        let none = [AccessFilter {
            resource_type: Patient,
            permit: Some(AnyOf(vec![])),
            deny: AnyOf(vec![]),
        }];
        let narrowed = clause_reading(Observation, "subject:Patient._id=a", &none)
            .await
            .unwrap();
        assert!(
            narrowed.sql.contains(" AND FALSE AND ("),
            "{}",
            narrowed.sql
        );
    }

    /// `_list` reads a `List` only if it is one of the caller's.
    #[tokio::test]
    async fn a_list_is_read_only_if_it_is_one_of_the_callers_rows() {
        use AnyResourceType::{List, Patient};

        let own = [access_filter(List, Some("_id=l-1"), None)];
        let narrowed = clause_reading(Patient, "_list=a,b", &own).await.unwrap();
        assert_eq!(
            narrowed.sql,
            "EXISTS (SELECT 1 FROM r4_resource_idx l \
             JOIN r4_param_reference_idx v ON v.res_key = l.res_key \
             WHERE l.tenant = sr.tenant AND l.project = sr.project \
             AND l.resource_type = 'List' AND l.resource_id IN ($1, $2) \
             AND l.deleted_at IS NULL \
             AND v.param_identity = $3 AND v.target_id = sr.resource_id \
             AND v.target_resource_type = sr.resource_type \
             AND ((l.\"resource_id\" = $4)))"
        );

        // A column of the List table is joined for.
        let current = [access_filter(List, Some("status=current"), None)];
        let narrowed = clause_reading(Patient, "_list=a", &current).await.unwrap();
        assert!(
            narrowed
                .sql
                .contains("JOIN r4_list_idx lt ON lt.res_key = l.res_key AND lt.scope = $3"),
            "{}",
            narrowed.sql
        );
        assert!(
            narrowed.sql.contains("lt.\"status_code\" = $4"),
            "{}",
            narrowed.sql
        );
    }

    /// A constraint that itself follows a chain or reads a `List` is written
    /// inside the level it narrows, under aliases of its own, and reads what
    /// its policy wrote: the caller's rows do not narrow it in turn.
    #[tokio::test]
    async fn a_constraint_reads_through_under_its_own_aliases() {
        use AnyResourceType::{List, Observation, Organization, Patient};

        let own = [
            access_filter(
                Patient,
                Some("organization.name=Clinic"),
                Some("_list=hidden"),
            ),
            access_filter(Organization, Some("_id=o-1"), None),
            access_filter(List, Some("_id=l-1"), None),
        ];
        let narrowed = clause_reading(Observation, "subject:Patient.name=Smith", &own)
            .await
            .unwrap();
        // The constraint's chain reads the reference on the level's row.
        assert!(
            narrowed.sql.contains(
                "FROM r4_resource_idx c0_c0 WHERE c0_c0.tenant = sr.tenant \
                 AND c0_c0.project = sr.project AND c0_c0.resource_type = 'Organization' \
                 AND c0_c0.deleted_at IS NULL \
                 AND (ct0.\"organization_id\" = c0_c0.resource_id \
                 AND ct0.\"organization_type\" = 'Organization')"
            ),
            "{}",
            narrowed.sql
        );
        // So the level joins the Patient table, which nothing else reads.
        assert!(narrowed.sql.contains("JOIN r4_patient_idx ct0 "));
        // Its `_list` names the level's row, not the searched one.
        assert!(
            narrowed.sql.contains(
                "FROM r4_resource_idx l_c0 JOIN r4_param_reference_idx v \
                 ON v.res_key = l_c0.res_key"
            ),
            "{}",
            narrowed.sql
        );
        assert!(
            narrowed.sql.contains(
                "v.target_id = c0.resource_id AND v.target_resource_type = c0.resource_type"
            ),
            "{}",
            narrowed.sql
        );
        // Neither is narrowed by the caller's Organizations or Lists.
        assert!(!narrowed.sql.contains("c0_c0.\"resource_id\""));
        assert!(!narrowed.sql.contains("l_c0.\"resource_id\" ="));
    }

    /// What the server adds reads what it was written to: only the caller's
    /// own parameters are narrowed.
    #[tokio::test]
    async fn what_the_server_adds_is_not_narrowed() {
        use AnyResourceType::{Observation, Patient};

        let options = SearchOptions {
            access_filters: vec![
                access_filter(Observation, Some("subject:Patient.name=Smith"), None),
                access_filter(Observation, Some("patient:Patient.gender=female"), None),
                access_filter(Patient, Some("_id=p-1"), None),
            ]
            .into(),
            ..Default::default()
        };
        let searched = SearchScope {
            access_filters: &options.access_filters,
            ..scope(Some(&Observation))
        };
        // The searched type's entries; another type's entry is for what the
        // caller's own parameters read of it.
        let added = added_clauses(&searched, Some(&options)).await.unwrap();
        assert_eq!(added.len(), 2);
        for clause in &added {
            assert!(clause.sql.contains("c0.resource_type = 'Patient'"));
            assert!(!clause.sql.contains("c0.\"resource_id\""), "{}", clause.sql);
        }
    }

    /// A scope's filter, an entry with no deny, adds the clause of its permit
    /// and nothing more: a compartment's one branch per parameter, a granular
    /// scope's one branch of every parameter.
    #[tokio::test]
    async fn an_entry_with_no_deny_adds_its_permit_alone() {
        use AnyResourceType::Observation;

        let compartment = AnyOf(
            ["patient", "subject", "performer"]
                .into_iter()
                .flat_map(|name| filter(&format!("{name}=Patient/p-1")).0)
                .collect(),
        );
        let granular = filter("category=laboratory&status=final");
        let searched = scope(Some(&Observation));
        let row = searched.root_row();

        let options = SearchOptions {
            access_filters: vec![
                AccessFilter::permitting(Observation, compartment.clone()),
                AccessFilter::permitting(Observation, granular.clone()),
            ]
            .into(),
            ..Default::default()
        };
        let added = added_clauses(&searched, Some(&options)).await.unwrap();

        assert_eq!(added.len(), 2);
        for (added, permit) in added.iter().zip([&compartment, &granular]) {
            let permit = any_of_clause(&searched, &row, permit).await.unwrap();
            assert_eq!(added.sql, permit.sql);
            assert_eq!(
                format!("{:?}", added.params),
                format!("{:?}", permit.params)
            );
        }
    }

    /// A type listed more than once is held to every entry, and the searched
    /// type's own entry holds where a parameter is followed back into it.
    #[tokio::test]
    async fn every_access_filter_of_a_type_is_applied() {
        use AnyResourceType::{Observation, Patient};

        let twice = [
            access_filter(Patient, Some("_id=p-1,p-2"), None),
            access_filter(Patient, None, Some("_id=p-2")),
        ];
        let narrowed = clause_reading(Observation, "subject:Patient._id=a", &twice)
            .await
            .unwrap();
        assert!(
            narrowed.sql.contains(
                "AND ((c0.\"resource_id\" = ANY($1::text[]))) \
                 AND ((c0.\"resource_id\" = $2)) IS NOT TRUE \
                 AND ((c0.\"resource_id\" = $3)))"
            ),
            "{}",
            narrowed.sql
        );

        let own = [access_filter(Patient, Some("_id=p-1"), None)];
        let narrowed = clause_reading(Patient, "link:Patient._id=a", &own)
            .await
            .unwrap();
        assert!(
            narrowed
                .sql
                .contains("AND ((c0.\"resource_id\" = $2)) AND ((c0.\"resource_id\" = $3)))"),
            "{}",
            narrowed.sql
        );
    }

    /// A constraint this backend cannot apply refuses the search, as one on
    /// the searched type does: it is not read through without it.
    #[tokio::test]
    async fn rows_that_cannot_be_applied_refuse_the_chain() {
        use AnyResourceType::{Observation, Patient};

        let unindexed = [access_filter(Patient, None, Some("_text=secret"))];
        let error = clause_reading(Observation, "subject:Patient.name=Smith", &unindexed)
            .await
            .expect_err("nothing is indexed for _text");
        assert_eq!(error.http_status(), 403);
        assert!(!error.to_string().contains("_text"), "{error}");
    }

    #[test]
    fn type_clause_binds_each_type() {
        let clause = type_clause(&[AnyResourceType::Patient, AnyResourceType::Observation]);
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

    /// `query` planned as a filter on `resource_type`, over the system's own
    /// search parameters.
    async fn plan(
        resource_type: AnyResourceType,
        query: &str,
    ) -> Result<SqlClause, OperationOutcomeError> {
        plan_filter(
            crate::memory::system_parameters(FHIRRelease::R4),
            crate::pg_search::schema_registry(FHIRRelease::R4),
            &TenantId::System,
            &ProjectId::System,
            &resource_type,
            &filter(query),
        )
        .await
    }

    async fn planned(resource_type: AnyResourceType, query: &str) -> SqlClause {
        plan(resource_type, query)
            .await
            .unwrap_or_else(|error| panic!("{query} plans: {error}"))
    }

    #[tokio::test]
    async fn a_filter_plans_to_the_clauses_a_search_uses() {
        // A chain is a correlated EXISTS on the referenced row's type table;
        // :not excludes the rows holding the token.
        let restricted = planned(
            AnyResourceType::Observation,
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
        assert_eq!(
            highest_placeholder(&restricted.sql),
            restricted.params.len()
        );

        let encounters = planned(AnyResourceType::Encounter, "participant=Practitioner/p-1").await;
        assert_eq!(
            encounters.sql,
            "(EXISTS (SELECT 1 FROM r4_param_reference_idx v WHERE v.res_key = sr.res_key \
             AND v.param_identity = $1 AND ((v.target_resource_type = $2 AND v.target_id = $3))))"
        );

        // Several values are one array bind.
        let members = planned(AnyResourceType::Patient, "_id=a,b").await;
        assert_eq!(members.sql, r#"((sr."resource_id" = ANY($1::text[])))"#);
        assert_eq!(members.params.len(), 1);

        let listed = planned(AnyResourceType::Patient, "_list=l-1").await;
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
            (AnyResourceType::Patient, "nope=1"),
            // No expression, so nothing is indexed.
            (AnyResourceType::Patient, "_text=x"),
            (AnyResourceType::Patient, "_content=x"),
            // Modifiers the planner does not search.
            (
                AnyResourceType::Observation,
                "code:in=http://example.org/vs",
            ),
            (
                AnyResourceType::Observation,
                "code:below=http://loinc.org|1",
            ),
            (AnyResourceType::Patient, "name:text=x"),
            (
                AnyResourceType::Patient,
                "general-practitioner:identifier=x|1",
            ),
            // Chains over a non-reference, or past the depth limit.
            (AnyResourceType::Patient, "name.family=x"),
            (
                AnyResourceType::Observation,
                "subject:Patient.organization.partof.partof.name=x",
            ),
            // Types with no table.
            (AnyResourceType::Location, "near=1|2|3|km"),
            (AnyResourceType::Observation, "code-value-quantity=x$1"),
            // A value the planner cannot read.
            (AnyResourceType::Patient, "_list=$current-allergies"),
        ] {
            assert!(
                plan(resource_type, query).await.is_err(),
                "{query} is refused"
            );
        }
    }

    #[tokio::test]
    async fn a_search_still_reads_a_parameter_without_an_expression() {
        let registry = registry().await;
        let scope = SearchScope {
            parameter_resolver: crate::memory::system_parameters(FHIRRelease::R4),
            registry: &registry,
            schema: registry.schemas.get("Patient"),
            tenant: &TenantId::System,
            project: &ProjectId::System,
            resource_type: Some(&AnyResourceType::Patient),
            release: FHIRRelease::R4,
            indexed_only: false,
            access_filters: &[],
        };
        assert!(
            resolve_parameter(&scope, Some(&AnyResourceType::Patient), "_text")
                .await
                .is_ok()
        );
    }

    /// The scope of a search of `resource_type`, or of every type.
    fn scope(
        resource_type: Option<&AnyResourceType>,
    ) -> SearchScope<'_, crate::memory::SearchParametersIndex> {
        SearchScope {
            parameter_resolver: crate::memory::system_parameters(FHIRRelease::R4),
            registry: crate::pg_search::schema_registry(FHIRRelease::R4),
            schema: resource_type.and_then(|resource_type| {
                crate::pg_search::schema_registry(FHIRRelease::R4)
                    .schemas
                    .get(resource_type.as_ref())
            }),
            tenant: &TenantId::System,
            project: &ProjectId::System,
            resource_type,
            release: FHIRRelease::R4,
            indexed_only: false,
            access_filters: &[],
        }
    }

    /// The sort a search of Observations has after its `_sort` parameters, each a
    /// list of keys.
    async fn sorted_by(sorts: &[&[&str]]) -> Result<Vec<(String, &'static str)>, String> {
        let observation = AnyResourceType::Observation;
        let scope = scope(Some(&observation));
        let mut state = QueryState {
            max_count: 20,
            offset: 0,
            total: None,
            sort: Vec::new(),
        };
        for keys in sorts {
            let param = Parameter {
                name: "_sort".to_string(),
                value: keys.iter().map(ToString::to_string).collect(),
                modifier: None,
                chains: Vec::new(),
            };
            state = apply_result_parameter(&scope, &param, state)
                .await
                .map_err(|error| error.to_string())?;
        }
        Ok(state
            .sort
            .into_iter()
            .map(|entry| (entry.name, entry.direction))
            .collect())
    }

    #[tokio::test]
    async fn a_parameter_sorts_once_however_often_it_is_named() {
        // Regression test: every key was a term of the ORDER BY, repeats included.
        let repeated = ["date", "-code", "category"].repeat(8);
        let expected = vec![
            ("date".to_string(), "ASC"),
            ("code".to_string(), "DESC"),
            ("category".to_string(), "ASC"),
        ];
        assert_eq!(sorted_by(&[&repeated]).await.unwrap(), expected);

        // Also across `_sort` parameters, and whatever its direction the second time.
        assert_eq!(
            sorted_by(&[&["date", "-code"], &["-date", "category", "code"]])
                .await
                .unwrap(),
            expected
        );
    }

    #[tokio::test]
    async fn a_search_sorts_by_a_few_parameters_at_most() {
        let keys = [
            "date",
            "code",
            "category",
            "status",
            "identifier",
            "value-quantity",
        ];
        assert!(keys.len() > MAX_SORT_KEYS);

        let allowed = sorted_by(&[&keys[..MAX_SORT_KEYS]]).await.unwrap();
        assert_eq!(allowed.len(), MAX_SORT_KEYS);

        let refused = sorted_by(&[&keys]).await.unwrap_err();
        assert!(
            refused.contains(&format!("at most {MAX_SORT_KEYS} parameters")),
            "{refused}"
        );
        // One more in a second `_sort` is refused as well.
        assert!(
            sorted_by(&[&keys[..MAX_SORT_KEYS], &keys[MAX_SORT_KEYS..]])
                .await
                .is_err()
        );
    }

    /// Patient A's Observations, not patient B's.
    fn a_not_b() -> AccessFilter {
        AccessFilter {
            resource_type: AnyResourceType::Observation,
            permit: Some(filter("patient=Patient/A")),
            deny: filter("patient=Patient/B"),
        }
    }

    /// The `$n` placeholders `sql` uses, which must be exactly `1..=params`.
    fn assert_binds(clause: &SqlClause) {
        let used: std::collections::BTreeSet<usize> = clause
            .sql
            .split('$')
            .skip(1)
            .filter_map(|rest| {
                rest.split(|c: char| !c.is_ascii_digit())
                    .next()
                    .and_then(|digits| digits.parse().ok())
            })
            .collect();
        assert_eq!(used, (1..=clause.params.len()).collect(), "{}", clause.sql);
    }

    #[tokio::test]
    async fn a_search_of_the_type_gets_its_rows_in_the_query() {
        let observations = AnyResourceType::Observation;
        let searched = scope(Some(&observations));
        let row = searched.root_row();
        let clauses = access_filter_clauses(&searched, &row, &a_not_b())
            .await
            .unwrap();
        let [permit, deny] = clauses.as_slice() else {
            panic!("a permit and a deny clause: {clauses:?}");
        };
        assert!(!permit.sql.contains("IS NOT TRUE"));
        // Only a match hides a row, not a comparison with no value.
        assert!(deny.sql.ends_with(" IS NOT TRUE"), "{}", deny.sql);
        assert_binds(permit);
        assert_binds(deny);

        // No permit side lets every row through; no deny side hides none.
        let everything = AccessFilter {
            permit: None,
            deny: AnyOf(vec![]),
            ..a_not_b()
        };
        assert!(
            access_filter_clauses(&searched, &row, &everything)
                .await
                .unwrap()
                .is_empty()
        );
        // An empty permit side lets none through.
        let nothing = AccessFilter {
            permit: Some(AnyOf(vec![])),
            deny: AnyOf(vec![]),
            ..a_not_b()
        };
        assert!(nothing.matches_nothing());
        let clauses = access_filter_clauses(&searched, &row, &nothing)
            .await
            .unwrap();
        assert_eq!(clauses.len(), 1);
        assert_eq!(clauses[0].sql, "FALSE");
    }

    #[tokio::test]
    async fn a_search_across_types_narrows_only_the_rows_of_the_type() {
        let clause = typed_access_filter_clause(&scope(None), &a_not_b())
            .await
            .unwrap();
        assert!(
            clause.sql.starts_with(
                "(sr.resource_type <> $1 OR EXISTS (SELECT 1 FROM r4_observation_idx rt "
            ),
            "{}",
            clause.sql
        );
        assert!(clause.sql.contains(" IS NOT TRUE"), "{}", clause.sql);
        assert!(matches!(&clause.params[0], SqlParam::Text(t) if t == "Observation"));
        // The scope key that keys the type table comes last.
        assert!(matches!(clause.params.last(), Some(SqlParam::Int64(_))));
        assert_binds(&clause);

        // One whose clauses read only the shared rows joins no type table.
        let tagged = AccessFilter {
            resource_type: AnyResourceType::Observation,
            permit: Some(filter("_tag=a")),
            deny: AnyOf(vec![]),
        };
        let clause = typed_access_filter_clause(&scope(None), &tagged)
            .await
            .unwrap();
        assert!(!clause.sql.contains("r4_observation_idx"), "{}", clause.sql);
        assert_binds(&clause);
    }

    /// What a policy could not have been kept with is refused when it narrows a
    /// search: a parameter nothing is indexed for would match nothing, so a deny
    /// on it would hide nothing. A chain, which this backend follows, is applied.
    #[tokio::test]
    async fn a_constraint_is_applied_as_strictly_as_it_was_checked() {
        let observations = AnyResourceType::Observation;
        let options = |deny: &str| SearchOptions {
            access_filters: vec![AccessFilter {
                deny: filter(deny),
                ..a_not_b()
            }]
            .into(),
            ..Default::default()
        };
        let added = async |deny: &str| {
            added_clauses(&scope(Some(&observations)), Some(&options(deny))).await
        };

        let error = added("_text=secret").await.expect_err("_text").to_string();
        assert!(error.contains("nothing is indexed"), "{error}");
        assert!(
            added("patient:Patient.organization=Organization/o-1")
                .await
                .is_ok()
        );
    }

    /// A large set of values (a constraint over a principal's thousands of
    /// patients) is one array bind per type, not one bind per value.
    #[tokio::test]
    async fn a_large_set_of_values_is_one_array_bind_per_type() {
        let mixed = planned(
            AnyResourceType::Observation,
            "subject=Patient/a,Patient/b,Group/g,c,d",
        )
        .await;
        assert_eq!(mixed.sql.matches("ANY(").count(), 2, "{}", mixed.sql);
        assert_eq!(highest_placeholder(&mixed.sql), mixed.params.len());
        assert!(
            mixed
                .params
                .iter()
                .any(|param| matches!(param, SqlParam::TextArray(ids) if ids == &["a", "b"]))
        );

        let patients = (0..10_000)
            .map(|n| format!("Patient/p-{n}"))
            .collect::<Vec<_>>()
            .join(",");
        let large = planned(AnyResourceType::Observation, &format!("subject={patients}")).await;
        assert!(large.params.len() <= 4, "{} binds", large.params.len());
        assert_eq!(highest_placeholder(&large.sql), large.params.len());

        let codes = planned(
            AnyResourceType::Observation,
            "code=http://loinc.org|1,http://loinc.org|2,http://snomed.info/sct|3,4",
        )
        .await;
        assert_eq!(codes.sql.matches("ANY(").count(), 1, "{}", codes.sql);
        assert_eq!(highest_placeholder(&codes.sql), codes.params.len());
    }

    /// `rt` also occurs inside `_lastupdated_start` and `start_ms`; only a
    /// type table column needs the join.
    #[tokio::test]
    async fn the_type_table_is_joined_only_for_its_own_columns() {
        let registry = registry().await;
        let patient = registry.schemas.get("Patient").expect("Patient schema");
        let page_sql = |sql: &str| {
            let state = QueryState {
                max_count: 20,
                offset: 0,
                total: None,
                sort: Vec::new(),
            };
            build_final_query(
                &[SqlClause {
                    sql: sql.to_string(),
                    params: vec![SqlParam::Int64(1)],
                }],
                &registry,
                &TenantId::new("t".to_string()).unwrap(),
                &ProjectId::new("p".to_string()).unwrap(),
                Some(&AnyResourceType::Patient),
                Some(patient),
                &state,
            )
            .page_sql
        };

        for anchor_or_shared in [
            r#"(sr."_lastupdated_start" >= $1)"#,
            "EXISTS (SELECT 1 FROM r4_param_date_idx v WHERE v.res_key = sr.res_key \
             AND v.param_identity = $1 AND (v.start_ms >= $1))",
            "EXISTS (SELECT 1 FROM r4_param_quantity_idx v WHERE v.res_key = sr.res_key \
             AND v.param_identity = $1 AND (v.start_value >= $1))",
        ] {
            let sql = page_sql(anchor_or_shared);
            assert!(!sql.contains("JOIN"), "{sql}");
        }

        let sql = page_sql(r#"(rt."birthdate_start" >= $1)"#);
        assert!(sql.contains("JOIN r4_patient_idx rt"), "{sql}");
    }

    /// A search of one type and a search of every type read the anchor rows
    /// that are resources, not the ones that remember a delete, in the page
    /// and in the total alike.
    #[tokio::test]
    async fn a_search_leaves_out_the_rows_that_remember_a_delete() {
        let registry = registry().await;
        let state = QueryState {
            max_count: 20,
            offset: 0,
            total: Some(ACCURATE_COUNT),
            sort: Vec::new(),
        };
        for (resource_type, scope) in [
            (
                Some(AnyResourceType::Patient),
                "FROM r4_resource_idx sr WHERE sr.tenant = $1 AND sr.project = $2 \
                 AND sr.resource_type = $3 AND sr.deleted_at IS NULL",
            ),
            (
                None,
                "FROM r4_resource_idx sr WHERE sr.tenant = $1 AND sr.project = $2 \
                 AND sr.deleted_at IS NULL",
            ),
        ] {
            let query = build_final_query(
                &[],
                &registry,
                &TenantId::new("t".to_string()).unwrap(),
                &ProjectId::new("p".to_string()).unwrap(),
                resource_type.as_ref(),
                None,
                &state,
            );
            assert_eq!(query.filter_sql, scope);
            assert!(query.page_sql.contains(scope), "{}", query.page_sql);
        }
    }
}
