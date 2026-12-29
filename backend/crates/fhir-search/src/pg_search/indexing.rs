//! Batch indexing into the PG search tables, in two phases:
//!
//! 1. **Convert**: evaluate every resource's `FHIRPath` expressions into rows,
//!    on the extraction threads ([`extraction`]) and without the database.
//!    Per-resource failures are caught here and reported against that
//!    resource.
//! 2. **Write**: one set-based statement per table for the whole batch, in a
//!    single transaction (~15 statements for 1000 resources). Every statement
//!    binds an array a column, so its text is the same whatever the batch
//!    holds: Postgres parses it once a connection, and a batch has no limit
//!    of rows. Postgres aborts the transaction on any error, so a failure
//!    here fails the batch and the worker retries it.
//!
//! A resource's anchor row holds the sequence it was last written at, and is
//! only written at that sequence or a later one. A delete keeps the row and
//! marks it ([`DELETED_AT`]), so the same holds once the resource is deleted:
//! a version written before the delete and arriving after it is not indexed.
//! Nothing else orders writers, so any number write a project at once.
//! [`forget_deletes`] removes the marked rows once they are old.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::Arc;

use haste_fhir_model::{FHIRRelease, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::FPEngine;
use haste_repository::types::{FHIRMethod, SupportedFHIRVersions};
use sqlx::{AssertSqlSafe, Pool, Postgres, Row, postgres::PgRow};

use super::{
    PgSearchError, keys, resource_to_search_index,
    schema::{
        ColumnDef, ColumnType, DELETED_AT, ParamColumns, ResourceTypeSchema, SHARED_TABLES,
        SchemaRegistry, SharedTable, column_index, resource_table_name, shared_table_name,
        shared_value_columns,
    },
};
use crate::{
    IndexFailure, IndexOutcome, IndexResource, ParameterLevel, ResolvedParameter,
    expression_branches, extraction,
    indexing_conversion::{
        DateRange, DynamicParameterEntry, InsertableIndex, QuantityRange, ReferenceIndex,
        TokenIndex,
    },
    memory::SearchParametersIndex,
    project_parameters::indexed_with,
};

/// `res_key, scope`, before a type table's generated columns.
const TYPE_TABLE_FIXED_COLUMNS: [&str; 2] = ["res_key", "scope"];

/// The anchor's fixed columns, before its generated ones, each with the type
/// of the array its values are bound as. `res_key` is allocated by the
/// table, and [`DELETED_AT`] is set by a delete alone.
const ANCHOR_FIXED_COLUMNS: [(&str, &str); 6] = [
    ("tenant", "text"),
    ("project", "text"),
    ("resource_type", "text"),
    ("resource_id", "text"),
    ("version_id", "text"),
    ("sequence", "int8"),
];

/// Whether a row of the anchor's upsert is a delete: bound after the fixed
/// columns, and what [`DELETED_AT`] is set from.
const ANCHOR_IS_DELETE: &str = "is_delete";

/// Leading columns of every shared-table insert, bound as `$1`, `$2`.
const SHARED_KEY_COLUMNS: [&str; 2] = ["res_key", "param_identity"];

type PgQuery<'a> = sqlx::query::Query<'a, Postgres, sqlx::postgres::PgArguments>;

pub async fn index_resources(
    pool: &Pool<Postgres>,
    own_parameters: Option<&SearchParametersIndex>,
    schema_registry: &Arc<SchemaRegistry>,
    fp_engine: Arc<FPEngine>,
    resources: Vec<IndexResource>,
) -> Result<IndexOutcome, OperationOutcomeError> {
    let total = resources.len();
    tracing::trace!("PG search: indexing {} resources", total);

    if resources.is_empty() {
        return Ok(IndexOutcome {
            succeeded: 0,
            failed: Vec::new(),
        });
    }

    // A batch may hold several versions of one resource; only the last is
    // indexed, and the earlier ones share its outcome.
    let (resources, superseded) = dedupe_keep_last(resources);

    let release = schema_registry.release;
    let parameter_sets = parameter_sets(release, own_parameters, &resources)?;

    let (converted, mut failed) = convert_batch(
        fp_engine,
        schema_registry.clone(),
        parameter_sets,
        resources,
        superseded,
    )
    .await?;

    if !failed.is_empty() {
        tracing::error!(
            "PG search: {} failed item(s) out of {}.",
            failed.len(),
            total
        );
    }

    failed.extend(write_converted(pool, schema_registry, converted).await?);

    Ok(IndexOutcome {
        succeeded: total - failed.len(),
        failed,
    })
}

// ---------------------------------------------------------------------------
// Identity
// ---------------------------------------------------------------------------

/// The anchor's primary key.
#[derive(Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct ResourceKey {
    tenant: String,
    project: String,
    resource_type: String,
    resource_id: String,
}

fn resource_key(resource: &IndexResource) -> ResourceKey {
    ResourceKey {
        tenant: resource.tenant.as_ref().to_string(),
        project: resource.project.as_ref().to_string(),
        resource_type: resource.resource_type.as_ref().to_string(),
        resource_id: resource.id.as_ref().to_string(),
    }
}

/// Keeps each resource's last occurrence (in its first position) and returns
/// the earlier versions it displaced.
fn dedupe_keep_last(
    resources: Vec<IndexResource>,
) -> (Vec<IndexResource>, HashMap<ResourceKey, Vec<IndexResource>>) {
    let capacity = resources.len();
    let (_, kept, superseded) = resources.into_iter().fold(
        (
            HashMap::<ResourceKey, usize>::new(),
            Vec::with_capacity(capacity),
            HashMap::<ResourceKey, Vec<IndexResource>>::new(),
        ),
        |(mut position, mut kept, mut superseded), resource| {
            let key = resource_key(&resource);
            if let Some(&index) = position.get(&key) {
                let previous = std::mem::replace(&mut kept[index], resource);
                superseded.entry(key).or_default().push(previous);
            } else {
                position.insert(key, kept.len());
                kept.push(resource);
            }
            (position, kept, superseded)
        },
    );

    (kept, superseded)
}

// ---------------------------------------------------------------------------
// Phase 1: convert
// ---------------------------------------------------------------------------

/// One resource's rows, ready to bind.
struct Converted {
    /// Reported with the error if the write rejects this resource.
    resource: IndexResource,
    key: ResourceKey,
    version_id: String,
    sequence: i64,
    /// `None` for a delete.
    write: Option<ConvertedWrite>,
}

struct ConvertedWrite {
    /// One slot per type table column; `None` if the type has no table.
    type_row: Option<Vec<Option<ColumnValue>>>,
    /// One slot per anchor column.
    anchor_row: Vec<Option<ColumnValue>>,
    /// Shared-table values, keyed by parameter identity.
    dynamic: Vec<(i64, InsertableIndex)>,
}

/// A column's single value.
enum ColumnValue {
    Text(String),
    BigInt(i64),
    Double(f64),
}

/// (tenant, project, resource type): what a parameter set is resolved for.
type GroupKey = (String, String, String);

fn group_key(resource: &IndexResource) -> GroupKey {
    (
        resource.tenant.as_ref().to_string(),
        resource.project.as_ref().to_string(),
        resource.resource_type.as_ref().to_string(),
    )
}

/// The parameters for one group, plus `code` → URL for routing column-less
/// values to the shared tables.
struct ParameterSet {
    parameters: Vec<ResolvedParameter>,
    /// Aligned with `parameters`: the expression to evaluate for the group's
    /// type, `None` when it selects nothing.
    expressions: Vec<Option<Arc<str>>>,
    url_by_code: HashMap<String, String>,
    /// URL → shared-table identity, hashed once per set.
    identity_by_url: HashMap<String, i64>,
}

/// The parameters of each distinct group: the release's, and the project's
/// `own`. Deletes evaluate nothing and are skipped.
fn parameter_sets(
    release: FHIRRelease,
    own: Option<&SearchParametersIndex>,
    resources: &[IndexResource],
) -> Result<HashMap<GroupKey, Arc<ParameterSet>>, OperationOutcomeError> {
    let mut sets = HashMap::new();

    for resource in resources {
        let group = group_key(resource);
        if matches!(resource.fhir_method, FHIRMethod::Delete) || sets.contains_key(&group) {
            continue;
        }

        let parameters = indexed_with(release, own, resource.resource_type);
        let set = parameter_set(release, resource, parameters)?;
        sets.insert(group, Arc::new(set));
    }

    Ok(sets)
}

/// Fails if two parameters share an identity, since each would answer the
/// other's searches.
fn parameter_set(
    release: FHIRRelease,
    resource: &IndexResource,
    parameters: Vec<ResolvedParameter>,
) -> Result<ParameterSet, OperationOutcomeError> {
    keys::check_identities(
        resource.tenant.as_ref(),
        resource.project.as_ref(),
        parameters
            .iter()
            .filter_map(|p| p.search_parameter.url.value.as_deref()),
    )
    .map_err(|(first, second)| {
        OperationOutcomeError::fatal(
            IssueType::exception(),
            format!(
                "Search parameters '{first}' and '{second}' share a PG search identity; \
                 neither can be indexed until one is renamed."
            ),
        )
    })?;

    let url_by_code = parameters
        .iter()
        .filter_map(|p| {
            let code = p.search_parameter.code.value.as_deref()?;
            let url = p.search_parameter.url.value.as_deref()?;
            Some((code.to_string(), url.to_string()))
        })
        .collect();

    let identity_by_url = parameters
        .iter()
        .filter_map(|p| {
            let url = p.search_parameter.url.value.as_deref()?;
            let identity =
                keys::param_identity(resource.tenant.as_ref(), resource.project.as_ref(), url);
            Some((url.to_string(), identity))
        })
        .collect();

    let resource_type = resource.resource_type.as_ref();
    let expressions = parameters
        .iter()
        .map(|p| {
            let expression = p.search_parameter.expression.as_ref()?.value.as_ref()?;
            // Only a system parameter is pruned, and its pruned expression is
            // kept for the life of the process.
            match p.level {
                ParameterLevel::System => {
                    expression_branches::for_system_parameter(release, expression, resource_type)
                }
                ParameterLevel::Project => Some(Arc::from(expression.as_str())),
            }
        })
        .collect();

    Ok(ParameterSet {
        parameters,
        expressions,
        url_by_code,
        identity_by_url,
    })
}

/// Converts every resource on the extraction threads. A resource's own
/// failure is reported against it (and its superseded versions); a chunk
/// that panics fails the batch.
async fn convert_batch(
    fp_engine: Arc<FPEngine>,
    schema_registry: Arc<SchemaRegistry>,
    parameter_sets: HashMap<GroupKey, Arc<ParameterSet>>,
    resources: Vec<IndexResource>,
    mut superseded: HashMap<ResourceKey, Vec<IndexResource>>,
) -> Result<(Vec<Converted>, Vec<IndexFailure>), OperationOutcomeError> {
    let parameter_sets = Arc::new(parameter_sets);
    let results = extraction::in_chunks(resources, |chunk| {
        let fp_engine = fp_engine.clone();
        let schema_registry = schema_registry.clone();
        let parameter_sets = parameter_sets.clone();

        async move {
            let mut results = Vec::with_capacity(chunk.len());
            for resource in chunk {
                let parameters = parameter_sets.get(&group_key(&resource));
                let result = convert_resource(
                    &fp_engine,
                    &schema_registry,
                    parameters.map(Arc::as_ref),
                    &resource,
                )
                .await;
                results.push((resource, result));
            }
            results
        }
    })
    .await?;

    let mut converted = Vec::with_capacity(results.len());
    let mut failed = Vec::new();

    for (resource, result) in results {
        let displaced = superseded
            .remove(&resource_key(&resource))
            .unwrap_or_default();

        match result {
            // The final version is indexed, so the displaced ones are handled.
            Ok(write) => converted.push(Converted {
                key: resource_key(&resource),
                version_id: resource.version_id.as_ref().to_string(),
                sequence: resource.sequence,
                write,
                resource,
            }),
            Err(error) => {
                failed.extend(displaced.into_iter().map(superseded_failure));
                failed.push(IndexFailure { resource, error });
            }
        }
    }

    Ok((converted, failed))
}

fn superseded_failure(resource: IndexResource) -> IndexFailure {
    IndexFailure {
        resource,
        error: OperationOutcomeError::fatal(
            IssueType::exception(),
            "Superseded by a later version in the same batch that failed to index.".to_string(),
        ),
    }
}

async fn convert_resource(
    fp_engine: &Arc<FPEngine>,
    schema_registry: &SchemaRegistry,
    parameter_set: Option<&ParameterSet>,
    resource: &IndexResource,
) -> Result<Option<ConvertedWrite>, OperationOutcomeError> {
    Ok(match &resource.fhir_method {
        FHIRMethod::Create | FHIRMethod::Update => {
            let set = parameter_set.ok_or_else(|| {
                OperationOutcomeError::fatal(
                    IssueType::exception(),
                    format!(
                        "No search parameters resolved for resource type '{}'.",
                        resource.resource_type.as_ref()
                    ),
                )
            })?;
            Some(convert_write(fp_engine, schema_registry, set, resource).await?)
        }
        FHIRMethod::Delete => None,
        method @ FHIRMethod::Read => {
            return Err(PgSearchError::UnsupportedFHIRMethod((*method).clone()).into());
        }
    })
}

async fn convert_write(
    fp_engine: &Arc<FPEngine>,
    schema_registry: &SchemaRegistry,
    set: &ParameterSet,
    resource: &IndexResource,
) -> Result<ConvertedWrite, OperationOutcomeError> {
    let index = resource_to_search_index(
        fp_engine.clone(),
        // A reference in the resource names a type of the release the
        // registry's tables are of.
        schema_registry.release,
        &set.parameters,
        &set.expressions,
        &resource.resource,
        resource.resource_type.as_ref(),
    )
    .await?;

    let anchor = &schema_registry.anchor;
    let schema = schema_registry.schemas.get(resource.resource_type.as_ref());
    let type_row = schema.map(|schema| column_slots(schema, &index.system_entries));
    let anchor_row = column_slots(anchor, &index.system_entries);

    // A singular value with no column (a composite or special parameter, or a
    // type with no table) goes to the shared tables, keyed by URL.
    let has_column = |code: &str| {
        anchor.parameters.contains_key(code)
            || schema.is_some_and(|schema| schema.parameters.contains_key(code))
    };
    let column_less = index
        .system_entries
        .into_iter()
        .filter(|(code, _)| !has_column(code))
        .filter_map(|(code, insertable)| {
            let url = set.url_by_code.get(&code)?;
            Some((*set.identity_by_url.get(url)?, insertable))
        });
    // A URL outside the set is hashed as before.
    let dynamic_entries = index.dynamic_entries.into_iter().map(|(url, insertable)| {
        let identity = set.identity_by_url.get(&url).copied().unwrap_or_else(|| {
            keys::param_identity(resource.tenant.as_ref(), resource.project.as_ref(), &url)
        });
        (identity, insertable)
    });

    Ok(ConvertedWrite {
        type_row,
        anchor_row,
        dynamic: dynamic_entries.chain(column_less).collect(),
    })
}

/// Lays a resource's values out by column position, so the batch can bind one
/// fixed column list.
fn column_slots(
    schema: &ResourceTypeSchema,
    entries: &[(String, InsertableIndex)],
) -> Vec<Option<ColumnValue>> {
    entries
        .iter()
        .filter_map(|(code, insertable)| {
            Some(column_values(schema.parameters.get(code)?, insertable))
        })
        .flatten()
        .flatten()
        .fold(
            (0..schema.columns.len()).map(|_| None).collect(),
            |mut slots: Vec<Option<ColumnValue>>, (name, value)| {
                if let Some(index) = column_index(schema, name) {
                    slots[index] = Some(value);
                }
                slots
            },
        )
}

/// Each column's value for one parameter (at most four columns). Returns
/// nothing if the value's type doesn't match the columns.
fn column_values<'a>(
    columns: &'a ParamColumns,
    insertable: &InsertableIndex,
) -> [Option<(&'a str, ColumnValue)>; 4] {
    let at = |name: &'a String, value: Option<ColumnValue>| value.map(|v| (name.as_str(), v));

    match (columns, insertable) {
        (ParamColumns::String { value }, InsertableIndex::String(values))
        | (ParamColumns::Uri { value }, InsertableIndex::URI(values)) => [
            at(value, first_text(values.iter().map(|v| Some(v.as_str())))),
            None,
            None,
            None,
        ],
        (ParamColumns::Number { value }, InsertableIndex::Number(numbers)) => [
            at(value, first_double(numbers.iter().copied())),
            None,
            None,
            None,
        ],
        (ParamColumns::Token { system, code }, InsertableIndex::Token(tokens)) => [
            // `_id` has no system column.
            system
                .as_ref()
                .and_then(|system| at(system, first_text(tokens.iter().map(TokenIndex::system)))),
            at(code, first_text(tokens.iter().map(TokenIndex::code))),
            None,
            None,
        ],
        (ParamColumns::Date { start, end }, InsertableIndex::Date(ranges)) => [
            at(start, first_bigint(ranges.iter().map(|d| d.start))),
            at(end, first_bigint(ranges.iter().map(|d| d.end))),
            None,
            None,
        ],
        (
            ParamColumns::Reference {
                target_type,
                target_id,
                target_uri,
            },
            InsertableIndex::Reference(references),
        ) => [
            at(
                target_type,
                first_text(references.iter().map(ReferenceIndex::resource_type)),
            ),
            at(
                target_id,
                first_text(references.iter().map(ReferenceIndex::id)),
            ),
            at(
                target_uri,
                first_text(references.iter().map(ReferenceIndex::uri)),
            ),
            None,
        ],
        (
            ParamColumns::Quantity {
                start,
                end,
                system,
                code,
            },
            InsertableIndex::Quantity(quantities),
        ) => [
            at(
                start,
                first_double(quantities.iter().map(QuantityRange::start_value)),
            ),
            at(
                end,
                first_double(quantities.iter().map(QuantityRange::end_value)),
            ),
            at(
                system,
                first_text(quantities.iter().map(QuantityRange::start_system)),
            ),
            at(
                code,
                first_text(quantities.iter().map(QuantityRange::start_code)),
            ),
        ],
        _ => [None, None, None, None],
    }
}

// A column only exists where a second value is impossible, so the first value
// is the only one.

fn first_text<'a>(mut values: impl Iterator<Item = Option<&'a str>>) -> Option<ColumnValue> {
    values
        .next()
        .flatten()
        .map(|value| ColumnValue::Text(value.to_string()))
}

fn first_bigint(mut values: impl Iterator<Item = i64>) -> Option<ColumnValue> {
    values.next().map(ColumnValue::BigInt)
}

fn first_double(mut values: impl Iterator<Item = f64>) -> Option<ColumnValue> {
    values.next().map(ColumnValue::Double)
}

// ---------------------------------------------------------------------------
// Shared-table rows
// ---------------------------------------------------------------------------
//
// Rows are held column-wise, one `Vec` per column, which is the shape the
// `unnest` insert binds.

/// A shared-table row's key: its resource and parameter.
#[derive(Clone, Copy)]
struct RowKey {
    res_key: i64,
    param_identity: i64,
}

#[derive(Default)]
struct KeyColumns {
    res_key: Vec<i64>,
    param_identity: Vec<i64>,
}

/// Rows for the string or uri table.
#[derive(Default)]
struct TextRows {
    keys: KeyColumns,
    value: Vec<String>,
}

#[derive(Default)]
struct NumberRows {
    keys: KeyColumns,
    value: Vec<f64>,
}

#[derive(Default)]
struct TokenRows {
    keys: KeyColumns,
    system: Vec<Option<String>>,
    code: Vec<Option<String>>,
}

#[derive(Default)]
struct DateRows {
    keys: KeyColumns,
    start_ms: Vec<i64>,
    end_ms: Vec<i64>,
}

#[derive(Default)]
struct ReferenceRows {
    keys: KeyColumns,
    target_resource_type: Vec<Option<String>>,
    target_id: Vec<Option<String>>,
}

#[derive(Default)]
struct QuantityRows {
    keys: KeyColumns,
    start_value: Vec<f64>,
    end_value: Vec<f64>,
    start_system: Vec<Option<String>>,
    start_code: Vec<Option<String>>,
}

/// The batch's rows for every shared table.
#[derive(Default)]
struct SharedRows {
    string: TextRows,
    uri: TextRows,
    number: NumberRows,
    token: TokenRows,
    date: DateRows,
    reference: ReferenceRows,
    quantity: QuantityRows,
}

/// A borrowed value column, bound as one array.
enum ValueColumn<'a> {
    Text(&'a [String]),
    OptionalText(&'a [Option<String>]),
    BigInt(&'a [i64]),
    Double(&'a [f64]),
}

fn row_key(res_key: i64, resource: &ResourceKey, param_url: &str) -> RowKey {
    RowKey {
        res_key,
        param_identity: keys::param_identity(&resource.tenant, &resource.project, param_url),
    }
}

/// Adds one parameter's values to the table for their type.
fn add_parameter_rows(
    rows: &mut SharedRows,
    res_key: i64,
    resource: &ResourceKey,
    param_identity: i64,
    insertable: &InsertableIndex,
) {
    let key = || RowKey {
        res_key,
        param_identity,
    };

    match insertable {
        InsertableIndex::String(values) => extend_text(&mut rows.string, key(), values),
        InsertableIndex::URI(values) => extend_text(&mut rows.uri, key(), values),
        InsertableIndex::Number(values) => extend_numbers(&mut rows.number, key(), values),
        InsertableIndex::Token(values) => extend_tokens(&mut rows.token, key(), values),
        InsertableIndex::Date(values) => extend_dates(&mut rows.date, key(), values),
        InsertableIndex::Reference(values) => {
            extend_references(&mut rows.reference, key(), values);
        }
        InsertableIndex::Quantity(values) => extend_quantities(&mut rows.quantity, key(), values),
        // Project-level parameters: each entry carries its own URL and values.
        InsertableIndex::DynamicParameters(entries) => entries
            .iter()
            .for_each(|entry| add_dynamic_entry_rows(rows, res_key, resource, entry)),
        // No PG representation; `Meta` is Elasticsearch-only.
        InsertableIndex::Composite(_) | InsertableIndex::Special(_) | InsertableIndex::Meta(_) => {}
    }
}

fn add_dynamic_entry_rows(
    rows: &mut SharedRows,
    res_key: i64,
    resource: &ResourceKey,
    entry: &DynamicParameterEntry,
) {
    let key = row_key(res_key, resource, &entry.url);
    let value = &entry.value;

    extend_text(
        &mut rows.string,
        key,
        value.string.as_deref().unwrap_or_default(),
    );
    extend_text(&mut rows.uri, key, value.uri.as_deref().unwrap_or_default());
    extend_numbers(
        &mut rows.number,
        key,
        value.number.as_deref().unwrap_or_default(),
    );
    extend_tokens(
        &mut rows.token,
        key,
        value.token.as_deref().unwrap_or_default(),
    );
    extend_dates(
        &mut rows.date,
        key,
        value.date.as_deref().unwrap_or_default(),
    );
    extend_references(
        &mut rows.reference,
        key,
        value.reference.as_deref().unwrap_or_default(),
    );
    extend_quantities(
        &mut rows.quantity,
        key,
        value.quantity.as_deref().unwrap_or_default(),
    );
}

fn extend_keys(keys: &mut KeyColumns, key: RowKey, count: usize) {
    keys.res_key.extend(std::iter::repeat_n(key.res_key, count));
    keys.param_identity
        .extend(std::iter::repeat_n(key.param_identity, count));
}

fn extend_text(rows: &mut TextRows, key: RowKey, values: &[String]) {
    extend_keys(&mut rows.keys, key, values.len());
    rows.value.extend(values.iter().cloned());
}

fn extend_numbers(rows: &mut NumberRows, key: RowKey, values: &[f64]) {
    extend_keys(&mut rows.keys, key, values.len());
    rows.value.extend_from_slice(values);
}

fn extend_tokens(rows: &mut TokenRows, key: RowKey, tokens: &[TokenIndex]) {
    extend_keys(&mut rows.keys, key, tokens.len());
    rows.system
        .extend(tokens.iter().map(|t| t.system().map(str::to_string)));
    rows.code
        .extend(tokens.iter().map(|t| t.code().map(str::to_string)));
}

fn extend_dates(rows: &mut DateRows, key: RowKey, ranges: &[DateRange]) {
    extend_keys(&mut rows.keys, key, ranges.len());
    rows.start_ms.extend(ranges.iter().map(|r| r.start));
    rows.end_ms.extend(ranges.iter().map(|r| r.end));
}

fn extend_references(rows: &mut ReferenceRows, key: RowKey, references: &[ReferenceIndex]) {
    extend_keys(&mut rows.keys, key, references.len());
    rows.target_resource_type.extend(
        references
            .iter()
            .map(|r| r.resource_type().map(str::to_string)),
    );
    rows.target_id
        .extend(references.iter().map(|r| r.id().map(str::to_string)));
}

fn extend_quantities(rows: &mut QuantityRows, key: RowKey, quantities: &[QuantityRange]) {
    extend_keys(&mut rows.keys, key, quantities.len());
    rows.start_value
        .extend(quantities.iter().map(QuantityRange::start_value));
    rows.end_value
        .extend(quantities.iter().map(QuantityRange::end_value));
    rows.start_system.extend(
        quantities
            .iter()
            .map(|q| q.start_system().map(str::to_string)),
    );
    rows.start_code.extend(
        quantities
            .iter()
            .map(|q| q.start_code().map(str::to_string)),
    );
}

/// `INSERT INTO <table> (<keys>, <values>) SELECT * FROM unnest($1, ..., $n)`.
/// Every array is cast to its type, since an all-NULL array gives Postgres
/// nothing to infer from.
fn dynamic_insert_sql(table: &str, shared_table: SharedTable) -> String {
    let value_columns = shared_value_columns(shared_table);

    let columns = SHARED_KEY_COLUMNS
        .into_iter()
        .chain(value_columns.iter().map(|column| column.name))
        .collect::<Vec<_>>()
        .join(", ");

    let arrays = ["$1::int8[]".to_string(), "$2::int8[]".to_string()]
        .into_iter()
        .chain(value_columns.iter().enumerate().map(|(offset, column)| {
            format!(
                "${}::{}[]",
                offset + SHARED_KEY_COLUMNS.len() + 1,
                column.sql_type
            )
        }))
        .collect::<Vec<_>>()
        .join(", ");

    format!("INSERT INTO {table} ({columns}) SELECT * FROM unnest({arrays})")
}

/// One statement per non-empty shared table.
async fn insert_shared_rows(
    conn: &mut sqlx::PgConnection,
    registry: &SchemaRegistry,
    rows: &SharedRows,
) -> Result<(), OperationOutcomeError> {
    let tables: [(SharedTable, &KeyColumns, &[ValueColumn<'_>]); 7] = [
        (
            SharedTable::String,
            &rows.string.keys,
            &[ValueColumn::Text(&rows.string.value)],
        ),
        (
            SharedTable::Uri,
            &rows.uri.keys,
            &[ValueColumn::Text(&rows.uri.value)],
        ),
        (
            SharedTable::Number,
            &rows.number.keys,
            &[ValueColumn::Double(&rows.number.value)],
        ),
        (
            SharedTable::Token,
            &rows.token.keys,
            &[
                ValueColumn::OptionalText(&rows.token.system),
                ValueColumn::OptionalText(&rows.token.code),
            ],
        ),
        (
            SharedTable::Date,
            &rows.date.keys,
            &[
                ValueColumn::BigInt(&rows.date.start_ms),
                ValueColumn::BigInt(&rows.date.end_ms),
            ],
        ),
        (
            SharedTable::Reference,
            &rows.reference.keys,
            &[
                ValueColumn::OptionalText(&rows.reference.target_resource_type),
                ValueColumn::OptionalText(&rows.reference.target_id),
            ],
        ),
        (
            SharedTable::Quantity,
            &rows.quantity.keys,
            &[
                ValueColumn::Double(&rows.quantity.start_value),
                ValueColumn::Double(&rows.quantity.end_value),
                ValueColumn::OptionalText(&rows.quantity.start_system),
                ValueColumn::OptionalText(&rows.quantity.start_code),
            ],
        ),
    ];

    for (table, keys, values) in tables {
        if !keys.res_key.is_empty() {
            insert_shared_table(&mut *conn, registry, table, keys, values).await?;
        }
    }
    Ok(())
}

/// Binds the key arrays, then `values` in [`shared_value_columns`] order.
async fn insert_shared_table(
    conn: &mut sqlx::PgConnection,
    registry: &SchemaRegistry,
    table: SharedTable,
    keys: &KeyColumns,
    values: &[ValueColumn<'_>],
) -> Result<(), OperationOutcomeError> {
    debug_assert_eq!(values.len(), shared_value_columns(table).len());

    let sql = dynamic_insert_sql(&shared_table_name(registry.release, table), table);
    let query = sqlx::query(AssertSqlSafe(sql))
        .bind(keys.res_key.as_slice())
        .bind(keys.param_identity.as_slice());

    values
        .iter()
        .fold(query, |query, column| match column {
            ValueColumn::Text(values) => query.bind(*values),
            ValueColumn::OptionalText(values) => query.bind(*values),
            ValueColumn::BigInt(values) => query.bind(*values),
            ValueColumn::Double(values) => query.bind(*values),
        })
        .execute(conn)
        .await
        .map_err(|e| write_error("Failed to insert shared search rows", e))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Phase 2: write
// ---------------------------------------------------------------------------

/// One resource's row on its type table.
struct TypeRow<'a> {
    res_key: i64,
    key: &'a ResourceKey,
    slots: &'a [Option<ColumnValue>],
}

/// A resource's anchor row after the upsert.
struct AnchorKey {
    res_key: i64,
    resource_type: String,
    /// Indexed before this batch, so its old rows must be cleared.
    existed: bool,
}

/// Lays the batch out as shared-table rows and per-type rows.
fn assemble_rows<'a>(
    converted: &'a [Converted],
    anchors: &HashMap<ResourceKey, AnchorKey>,
) -> (SharedRows, HashMap<&'a str, Vec<TypeRow<'a>>>) {
    converted
        .iter()
        .filter_map(|entry| Some((entry, entry.write.as_ref()?, anchors.get(&entry.key)?)))
        .fold(
            (
                SharedRows::default(),
                HashMap::<&str, Vec<TypeRow<'_>>>::new(),
            ),
            |(mut shared_rows, mut type_rows), (entry, write, anchor)| {
                for (param_identity, insertable) in &write.dynamic {
                    add_parameter_rows(
                        &mut shared_rows,
                        anchor.res_key,
                        &entry.key,
                        *param_identity,
                        insertable,
                    );
                }
                if let Some(slots) = &write.type_row {
                    type_rows
                        .entry(entry.key.resource_type.as_str())
                        .or_default()
                        .push(TypeRow {
                            res_key: anchor.res_key,
                            key: &entry.key,
                            slots,
                        });
                }
                (shared_rows, type_rows)
            },
        )
}

/// Writes the batch in one transaction.
///
/// The anchor goes first: its upsert allocates or keeps each `res_key` and
/// reports which resources were already there. Only those have old rows to
/// clear. Any failure aborts the transaction.
///
/// `converted` is sorted by key, and the anchor rows are the first rows a
/// writer locks: one lock order for every writer, so overlapping batches
/// queue instead of deadlocking.
async fn write_batch(
    pool: &Pool<Postgres>,
    schema_registry: &SchemaRegistry,
    converted: &[Converted],
) -> Result<(), OperationOutcomeError> {
    let mut tx = pool
        .begin()
        .await
        .map_err(|e| write_error("Failed to begin PG search transaction", e))?;

    let anchors = upsert_anchors(tx.as_mut(), schema_registry, converted).await?;

    // Deleted resources' rows, plus re-indexed ones' previous rows.
    let stale: Vec<(i64, String)> = anchors
        .values()
        .filter(|anchor| anchor.existed)
        .map(|anchor| (anchor.res_key, anchor.resource_type.clone()))
        .collect();
    clear_rows(tx.as_mut(), schema_registry, &stale).await?;

    // A resource missing from `anchors` has a newer version, or a newer
    // delete, already indexed and keeps its rows. A delete has no rows.
    let (shared_rows, type_rows) = assemble_rows(converted, &anchors);

    for (resource_type, rows) in &type_rows {
        if let Some(schema) = schema_registry.schemas.get(*resource_type) {
            insert_type_rows(tx.as_mut(), schema, rows).await?;
        }
    }

    insert_shared_rows(tx.as_mut(), schema_registry, &shared_rows).await?;

    tx.commit()
        .await
        .map_err(|e| write_error("Failed to commit PG search transaction", e))
}

/// Writes the batch in one transaction. When Postgres rejects the rows
/// themselves, each resource is written on its own: the ones at fault come
/// back as failures, for the worker to park, and the rest still land. Any
/// other error fails the batch, and the worker retries it.
async fn write_converted(
    pool: &Pool<Postgres>,
    schema_registry: &SchemaRegistry,
    mut converted: Vec<Converted>,
) -> Result<Vec<IndexFailure>, OperationOutcomeError> {
    if converted.is_empty() {
        return Ok(Vec::new());
    }
    converted.sort_by(|a, b| a.key.cmp(&b.key));

    match write_batch(pool, schema_registry, &converted).await {
        Ok(()) => Ok(Vec::new()),
        Err(error) if rejects_the_rows(&error) => {
            tracing::warn!(
                error = %error,
                "PG search: a batch of {} was rejected; writing its resources one at a time.",
                converted.len()
            );
            write_each(pool, schema_registry, converted).await
        }
        Err(error) => Err(error),
    }
}

/// Writes each resource in its own transaction and returns the ones Postgres
/// rejected. Any other error is returned as it is.
async fn write_each(
    pool: &Pool<Postgres>,
    schema_registry: &SchemaRegistry,
    converted: Vec<Converted>,
) -> Result<Vec<IndexFailure>, OperationOutcomeError> {
    let mut failed = Vec::new();

    for entry in converted {
        match write_batch(pool, schema_registry, std::slice::from_ref(&entry)).await {
            Ok(()) => {}
            Err(error) if rejects_the_rows(&error) => failed.push(IndexFailure {
                resource: entry.resource,
                error,
            }),
            Err(error) => return Err(error),
        }
    }

    Ok(failed)
}

/// Whether Postgres rejected the rows themselves, so the same batch can never
/// succeed on a retry: a data exception (SQLSTATE class 22), an integrity
/// constraint (23) or a program limit, such as an index entry larger than a
/// third of a page (54). Everything else (a lost connection, a deadlock, a
/// table the migration has not created yet) clears up on its own or with an
/// operator's help, and retrying loses nothing.
fn rejects_the_rows(error: &OperationOutcomeError) -> bool {
    error
        .causes()
        .filter_map(|cause| cause.downcast_ref::<sqlx::Error>())
        .filter_map(|error| error.as_database_error()?.code())
        .any(|code| matches!(code.get(..2), Some("22" | "23" | "54")))
}

/// A failed statement of the write, with the `sqlx` error kept as the source
/// so [`rejects_the_rows`] can read its SQLSTATE.
#[track_caller]
fn write_error(step: &str, error: sqlx::Error) -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::exception(), format!("{step}: {error}"))
        .with_source(error)
}

/// How many marked rows one statement of [`forget_deletes`] removes: few
/// enough that it holds its locks and writes for a moment only.
const FORGOTTEN_AT_ONCE: u64 = 10_000;

/// Removes the anchor rows marked deleted for longer than `remembered_for`,
/// in every release's anchor, and returns how many. A marked row has no
/// other rows: they were cleared when it was marked.
///
/// Oldest first, [`FORGOTTEN_AT_ONCE`] a statement. The statement locks the
/// rows it removes and skips a locked one. That is a row another call is
/// removing, so any number of workers may call this at once, or a row a
/// writer is making a resource again: waiting for it could deadlock with a
/// batch that writes several, and the row is no longer one to remove.
pub async fn forget_deletes(
    pool: &Pool<Postgres>,
    remembered_for: std::time::Duration,
) -> Result<u64, OperationOutcomeError> {
    let mut forgotten = 0;
    for version in SupportedFHIRVersions::ALL {
        // The rows are named by an array so that they are looked up by
        // `res_key`, however many the planner expects.
        let sql = format!(
            "DELETE FROM {table} WHERE res_key = ANY(ARRAY(\
                 SELECT res_key FROM {table} \
                 WHERE {DELETED_AT} < now() - make_interval(secs => $1) \
                 ORDER BY {DELETED_AT} LIMIT {FORGOTTEN_AT_ONCE} \
                 FOR UPDATE SKIP LOCKED))",
            table = resource_table_name(version.release()),
        );
        loop {
            let removed = sqlx::query(AssertSqlSafe(sql.clone()))
                .bind(remembered_for.as_secs_f64())
                .execute(pool)
                .await
                .map_err(|e| write_error("Failed to forget deletes", e))?
                .rows_affected();
            forgotten += removed;
            if removed < FORGOTTEN_AT_ONCE {
                break;
            }
        }
    }
    Ok(forgotten)
}

/// Upserts the anchor row of every resource of the batch, written or
/// deleted, and returns each `res_key`.
///
/// A written resource's row holds its version. A deleted resource's row is
/// kept, marked ([`DELETED_AT`]) at the delete's sequence with its generated
/// columns emptied, and one with no row gets a marked one: the delete is then
/// ordered against other writes of the resource as a version is, by
/// `sequence` and under the row's lock, so a version written before it and
/// arriving after it is refused. A search leaves a marked row out, and so
/// do the indexes a search reads.
///
/// An existing resource keeps its key, one whose row is marked included: a
/// later version writes over the mark and the row is a resource again. The
/// update is skipped (and the resource left out of the result) when what is
/// indexed is newer, so replays can't roll back; the same version passes, so
/// a full reindex rewrites everything.
async fn upsert_anchors(
    conn: &mut sqlx::PgConnection,
    schema_registry: &SchemaRegistry,
    converted: &[Converted],
) -> Result<HashMap<ResourceKey, AnchorKey>, OperationOutcomeError> {
    if converted.is_empty() {
        return Ok(HashMap::new());
    }

    let anchor = &schema_registry.anchor;
    let key = |of: fn(&ResourceKey) -> &String| -> Vec<&str> {
        converted
            .iter()
            .map(|entry| of(&entry.key).as_str())
            .collect()
    };
    let rows: Vec<Option<&[Option<ColumnValue>]>> = converted
        .iter()
        .map(|entry| {
            entry
                .write
                .as_ref()
                .map(|write| write.anchor_row.as_slice())
        })
        .collect();

    let query = sqlx::query(AssertSqlSafe(anchor_upsert_sql(anchor)))
        .bind(key(|key| &key.tenant))
        .bind(key(|key| &key.project))
        .bind(key(|key| &key.resource_type))
        .bind(key(|key| &key.resource_id))
        .bind(
            converted
                .iter()
                .map(|entry| entry.version_id.as_str())
                .collect::<Vec<_>>(),
        )
        .bind(
            converted
                .iter()
                .map(|entry| entry.sequence)
                .collect::<Vec<_>>(),
        )
        .bind(
            converted
                .iter()
                .map(|entry| entry.write.is_none())
                .collect::<Vec<_>>(),
        );

    let rows = bind_column_arrays(query, &anchor.columns, &rows)
        .fetch_all(&mut *conn)
        .await
        .map_err(|e| {
            write_error(
                &format!("Failed to upsert anchor rows into {}", anchor.table_name),
                e,
            )
        })?;

    Ok(rows.iter().map(anchor_entry).collect())
}

/// The anchor's upsert: a row for each element of the arrays bound, the
/// fixed columns' first, then whether the row is a delete, then the
/// generated columns'. [`DELETED_AT`] of a delete is the time the
/// transaction began.
fn anchor_upsert_sql(anchor: &ResourceTypeSchema) -> String {
    let fixed = ANCHOR_FIXED_COLUMNS.map(|(name, _)| name).join(", ");
    let generated = quoted_columns(&anchor.columns);
    let arrays = ANCHOR_FIXED_COLUMNS
        .iter()
        .map(|(_, sql_type)| *sql_type)
        .chain(["bool"])
        .chain(anchor.columns.iter().map(|column| array_type(column)))
        .enumerate()
        .map(|(at, sql_type)| format!("${}::{sql_type}[]", at + 1))
        .collect::<Vec<_>>()
        .join(", ");
    let updates = anchor.columns.iter().fold(
        format!(
            "version_id = EXCLUDED.version_id, sequence = EXCLUDED.sequence, \
             {DELETED_AT} = EXCLUDED.{DELETED_AT}"
        ),
        |mut updates, column| {
            let _ = write!(updates, ", \"{0}\" = EXCLUDED.\"{0}\"", column.name);
            updates
        },
    );

    format!(
        "INSERT INTO {table} ({fixed}, {DELETED_AT}{generated}) \
         SELECT {fixed}, CASE WHEN {ANCHOR_IS_DELETE} THEN now() END{generated} \
         FROM unnest({arrays}) AS batch ({fixed}, {ANCHOR_IS_DELETE}{generated}) \
         ON CONFLICT (tenant, project, resource_type, resource_id) DO UPDATE SET {updates} \
         WHERE {table}.sequence <= EXCLUDED.sequence \
         RETURNING tenant, project, resource_type, resource_id, res_key, \
             (xmax = 0) AS inserted",
        table = anchor.table_name,
    )
}

/// `, "a", "b"`: the generated columns after a statement's fixed ones.
/// Column names are `[a-z0-9_]` (see `code_to_column_base`); no escaping
/// needed.
fn quoted_columns(columns: &[ColumnDef]) -> String {
    columns.iter().fold(String::new(), |mut list, column| {
        let _ = write!(list, ", \"{}\"", column.name);
        list
    })
}

/// The element type of the array a column's values are bound as.
const fn array_type(column: &ColumnDef) -> &'static str {
    match column.column_type {
        ColumnType::Text | ColumnType::ExactText => "text",
        ColumnType::BigInt => "int8",
        ColumnType::Double => "float8",
    }
}

fn anchor_entry(row: &PgRow) -> (ResourceKey, AnchorKey) {
    let key = ResourceKey {
        tenant: row.get("tenant"),
        project: row.get("project"),
        resource_type: row.get("resource_type"),
        resource_id: row.get("resource_id"),
    };
    let inserted: bool = row.get("inserted");
    let anchor = AnchorKey {
        res_key: row.get("res_key"),
        resource_type: key.resource_type.clone(),
        existed: !inserted,
    };
    (key, anchor)
}

/// Deletes these resources' rows from the shared tables and their type
/// tables. No foreign keys: a cascade would fire a trigger per table (~145)
/// per deleted row, so each table gets one `res_key = ANY($1)` statement.
async fn clear_rows(
    conn: &mut sqlx::PgConnection,
    schema_registry: &SchemaRegistry,
    stale: &[(i64, String)],
) -> Result<(), OperationOutcomeError> {
    if stale.is_empty() {
        return Ok(());
    }

    let all: Vec<i64> = stale.iter().map(|(res_key, _)| *res_key).collect();
    for table in SHARED_TABLES {
        let name = shared_table_name(schema_registry.release, table);
        delete_by_res_key(&mut *conn, &name, &all).await?;
    }

    let by_type = stale.iter().fold(
        HashMap::<&str, Vec<i64>>::new(),
        |mut by_type, (res_key, resource_type)| {
            by_type.entry(resource_type).or_default().push(*res_key);
            by_type
        },
    );

    for (resource_type, res_keys) in by_type {
        // Only types with a table; a failed probe would abort the transaction.
        if let Some(schema) = schema_registry.schemas.get(resource_type) {
            delete_by_res_key(&mut *conn, &schema.table_name, &res_keys).await?;
        }
    }

    Ok(())
}

async fn delete_by_res_key(
    conn: &mut sqlx::PgConnection,
    table: &str,
    res_keys: &[i64],
) -> Result<(), OperationOutcomeError> {
    sqlx::query(AssertSqlSafe(format!(
        "DELETE FROM {table} WHERE res_key = ANY($1)"
    )))
    .bind(res_keys)
    .execute(conn)
    .await
    .map_err(|e| write_error("Failed to clear search rows", e))?;
    Ok(())
}

/// Binds an array for each of `columns`, in schema order: the column's value
/// in every one of `rows`, each a row's slots (`None`: a row with no
/// values). A value of another type than its column's is not one the
/// converter lays out, and is bound as none.
fn bind_column_arrays<'q>(
    query: PgQuery<'q>,
    columns: &[ColumnDef],
    rows: &[Option<&'q [Option<ColumnValue>]>],
) -> PgQuery<'q> {
    columns
        .iter()
        .enumerate()
        .fold(query, |query, (at, column)| {
            let slots = rows.iter().map(|row| row.and_then(|row| row[at].as_ref()));
            match column.column_type {
                ColumnType::Text | ColumnType::ExactText => query.bind(
                    slots
                        .map(|slot| match slot {
                            Some(ColumnValue::Text(value)) => Some(value.as_str()),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                ),
                ColumnType::BigInt => query.bind(
                    slots
                        .map(|slot| match slot {
                            Some(ColumnValue::BigInt(value)) => Some(*value),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                ),
                ColumnType::Double => query.bind(
                    slots
                        .map(|slot| match slot {
                            Some(ColumnValue::Double(value)) => Some(*value),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                ),
            }
        })
}

/// A type table's insert: a row for each element of the arrays bound,
/// `res_key` and `scope` first.
fn type_insert_sql(schema: &ResourceTypeSchema) -> String {
    let arrays = ["int8", "int8"]
        .into_iter()
        .chain(schema.columns.iter().map(|column| array_type(column)))
        .enumerate()
        .map(|(at, sql_type)| format!("${}::{sql_type}[]", at + 1))
        .collect::<Vec<_>>()
        .join(", ");

    format!(
        "INSERT INTO {} ({}{}) SELECT * FROM unnest({arrays})",
        schema.table_name,
        TYPE_TABLE_FIXED_COLUMNS.join(", "),
        quoted_columns(&schema.columns),
    )
}

async fn insert_type_rows(
    conn: &mut sqlx::PgConnection,
    schema: &ResourceTypeSchema,
    rows: &[TypeRow<'_>],
) -> Result<(), OperationOutcomeError> {
    let slots: Vec<Option<&[Option<ColumnValue>]>> =
        rows.iter().map(|row| Some(row.slots)).collect();
    let query = sqlx::query(AssertSqlSafe(type_insert_sql(schema)))
        .bind(rows.iter().map(|row| row.res_key).collect::<Vec<_>>())
        .bind(
            rows.iter()
                .map(|row| keys::scope_key(&row.key.tenant, &row.key.project))
                .collect::<Vec<_>>(),
        );

    bind_column_arrays(query, &schema.columns, &slots)
        .execute(&mut *conn)
        .await
        .map_err(|e| {
            write_error(
                &format!(
                    "Failed to insert system search columns into {}",
                    schema.table_name
                ),
                e,
            )
        })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};

    /// The columns of `INSERT INTO <table> (...)`.
    fn inserted_columns(sql: &str) -> Vec<String> {
        let open = sql.find('(').expect("insert names its columns");
        let close = sql[open..].find(')').expect("unterminated column list") + open;
        sql[open + 1..close]
            .split(',')
            .map(|column| column.trim().to_string())
            .collect()
    }

    /// The columns of the `CREATE TABLE`, the DDL's first statement.
    fn declared_columns(ddl: &str) -> Vec<String> {
        let open = ddl.find('(').expect("create table names its columns");
        let close = ddl.find("\n);").expect("unterminated create table");
        ddl[open + 1..close]
            .split(',')
            .filter_map(|line| line.split_whitespace().next().map(str::to_string))
            .collect()
    }

    /// Each insert must name the same columns, in the same order, as its
    /// `CREATE TABLE`, and bind each at its declared type.
    #[test]
    fn every_shared_insert_matches_its_table_definition() {
        for table in SHARED_TABLES {
            let name = shared_table_name(FHIRRelease::R4, table);
            let expected: Vec<String> = SHARED_KEY_COLUMNS
                .iter()
                .map(|column| (*column).to_string())
                .chain(
                    shared_value_columns(table)
                        .iter()
                        .map(|column| column.name.to_string()),
                )
                .collect();

            let sql = dynamic_insert_sql(&name, table);
            assert_eq!(
                inserted_columns(&sql),
                expected,
                "{name}: the insert's columns"
            );
            assert_eq!(
                declared_columns(&crate::pg_search::migration::shared_table_sql_for_test(
                    FHIRRelease::R4,
                    table,
                )),
                expected,
                "{name}: the table's columns"
            );

            for (offset, column) in shared_value_columns(table).iter().enumerate() {
                assert!(
                    sql.contains(&format!(
                        "${}::{}[]",
                        offset + SHARED_KEY_COLUMNS.len() + 1,
                        column.sql_type
                    )),
                    "{name}: {} is bound at the wrong position or type",
                    column.name
                );
            }
        }
    }

    /// The anchor's upsert and a type table's insert name their table's
    /// columns and bind an array for each, at the column's type. Their text
    /// does not depend on the batch, so Postgres parses each once.
    #[test]
    fn the_anchor_and_type_statements_bind_an_array_for_each_column() {
        let registry = crate::pg_search::schema_registry(FHIRRelease::R4);
        let quoted = |schema: &ResourceTypeSchema| -> Vec<String> {
            schema
                .columns
                .iter()
                .map(|column| format!("\"{}\"", column.name))
                .collect()
        };
        let binds = |sql: &str, at: usize, sql_type: &str| {
            sql.matches(&format!("${at}::{sql_type}[]")).count() == 1
        };

        for schema in registry.schemas.values() {
            let sql = type_insert_sql(schema);
            let fixed = TYPE_TABLE_FIXED_COLUMNS.map(str::to_string);
            assert_eq!(
                inserted_columns(&sql),
                [fixed.as_slice(), &quoted(schema)].concat(),
                "{}",
                schema.table_name
            );
            assert!(binds(&sql, 1, "int8") && binds(&sql, 2, "int8"));
            for (at, column) in schema.columns.iter().enumerate() {
                assert!(
                    binds(&sql, at + fixed.len() + 1, array_type(column)),
                    "{}: {}",
                    schema.table_name,
                    column.name
                );
            }
            assert!(!sql.contains(&format!("${}", schema.columns.len() + fixed.len() + 1)));
        }

        let anchor = &registry.anchor;
        let sql = anchor_upsert_sql(anchor);
        let fixed: Vec<String> = ANCHOR_FIXED_COLUMNS
            .iter()
            .map(|(name, _)| (*name).to_string())
            .collect();
        assert_eq!(
            inserted_columns(&sql),
            [fixed.as_slice(), &[DELETED_AT.to_string()], &quoted(anchor)].concat()
        );
        for (at, (_, sql_type)) in ANCHOR_FIXED_COLUMNS.iter().enumerate() {
            assert!(binds(&sql, at + 1, sql_type));
        }
        assert!(binds(&sql, fixed.len() + 1, "bool"));
        for (at, column) in anchor.columns.iter().enumerate() {
            assert!(
                binds(&sql, at + fixed.len() + 2, array_type(column)),
                "{}",
                column.name
            );
        }
        assert!(!sql.contains(&format!("${}", anchor.columns.len() + fixed.len() + 2)));
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "timing probe: cargo test --release -p haste-fhir-search --lib probe_assemble -- --ignored --nocapture"]
    async fn probe_assemble() {
        static RESOURCES: &[&str] = &[
            include_str!("../../../fhirpath/test_data/synthea_patient.json"),
            include_str!(
                "../../../../../artifacts/r4/test-data/examples-json/observation-example.json"
            ),
            include_str!(
                "../../../../../artifacts/r4/test-data/examples-json/encounter-example.json"
            ),
        ];
        let registry = crate::pg_search::schema_registry(FHIRRelease::R4).clone();
        let resources: Vec<IndexResource> = (0..1000)
            .map(|i| {
                let resource = FHIRRelease::R4
                    .parse_any_type(RESOURCES[i % RESOURCES.len()].as_bytes())
                    .unwrap();
                IndexResource {
                    id: ResourceId::new(format!("r{i}")),
                    version_id: VersionId::new(format!("v{i}")),
                    tenant: TenantId::new("tenant-a".to_string()).unwrap(),
                    project: ProjectId::new("project-a".to_string()).unwrap(),
                    fhir_method: FHIRMethod::Create,
                    resource_type: resource.resource_type(),
                    resource,
                    sequence: i as i64,
                }
            })
            .collect();
        let sets = parameter_sets(FHIRRelease::R4, None, &resources).unwrap();
        let (kept, superseded) = dedupe_keep_last(resources);
        let (converted, failed) =
            convert_batch(Arc::new(FPEngine::new()), registry, sets, kept, superseded)
                .await
                .unwrap();
        assert!(failed.is_empty());
        let anchors: HashMap<ResourceKey, AnchorKey> = converted
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let anchor = AnchorKey {
                    res_key: i as i64,
                    resource_type: c.key.resource_type.clone(),
                    existed: false,
                };
                (c.key.clone(), anchor)
            })
            .collect();
        let mut samples: Vec<_> = (0..41)
            .map(|_| {
                let start = std::time::Instant::now();
                std::hint::black_box(assemble_rows(&converted, &anchors));
                start.elapsed()
            })
            .collect();
        samples.sort();
        println!("assemble_rows median={:?}", samples[samples.len() / 2]);
    }
}
