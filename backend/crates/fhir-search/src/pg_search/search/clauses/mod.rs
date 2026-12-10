//! Per-type WHERE clause builders.
//!
//! Each builder turns a parameter's parsed values into a [`SqlClause`]
//! against its [`ClauseTarget`], refusing the modifiers it doesn't search.
//! Bind lists are threaded by value: a helper takes the params so far and
//! returns them extended, so the next placeholder is always
//! `params.len() + 1`.

mod date;
mod number;
mod quantity;
mod reference;
mod string;
mod token;
mod uri;

pub use date::*;
pub use number::*;
pub use quantity::*;
pub use reference::*;
pub use string::*;
pub use token::*;
pub use uri::*;

use std::{borrow::Cow, fmt::Write as _};

use crate::{pg_search::schema::ParamColumns, query::QueryBuildError};

/// The resource type table's alias as a literal, which `concat!` needs to
/// build a constant from it.
macro_rules! resource_table_alias {
    () => {
        "rt"
    };
}

/// Alias of the joined resource type table.
pub const RESOURCE_TABLE_ALIAS: &str = resource_table_alias!();

/// How a clause's SQL begins a column of the joined resource type table, as
/// `direct_column` writes it: the alias, then `."`. Only this in a clause says
/// it reads that table; the alias's letters alone also occur in other names
/// (`sr."_lastupdated_start"`, `v.start_ms`).
pub const RESOURCE_TABLE_COLUMN: &str = concat!(resource_table_alias!(), ".\"");

/// Alias of the anchor table, the `FROM` of every search.
pub const ANCHOR_TABLE_ALIAS: &str = "sr";

/// Alias of a shared table inside its `EXISTS` subquery.
pub const SHARED_TABLE_ALIAS: &str = "v";

/// Where a parameter's values are stored.
#[derive(Debug, Clone)]
pub enum ClauseTarget {
    /// Scalar columns on the row under `alias`: an anchor row or a type table.
    DirectColumn {
        alias: Cow<'static, str>,
        columns: ParamColumns,
    },
    /// Rows in a shared table, selected by the parameter's identity hash and
    /// belonging to the anchor row under `correlate`.
    Dynamic {
        table: String,
        param_identity: i64,
        correlate: Cow<'static, str>,
    },
}

/// A quantity's value range and unit.
pub struct QuantityExprs {
    pub start: String,
    pub end: String,
    pub system: String,
    pub code: String,
}

/// A WHERE fragment and its binds. Placeholders start at `$1`; see
/// [`rebase_placeholders`].
#[derive(Debug, Clone)]
pub struct SqlClause {
    pub sql: String,
    pub params: Vec<SqlParam>,
}

/// A typed bind value.
#[derive(Debug, Clone)]
pub enum SqlParam {
    Text(String),
    /// Bound as `text[]`: the values of an `= ANY($n::text[])`.
    TextArray(Vec<String>),
    Int64(i64),
    Float64(f64),
}

/// The binds every clause on `target` starts with: `$1` is the parameter
/// identity for a shared table, nothing for a column.
#[must_use]
pub fn target_params(target: &ClauseTarget) -> Vec<SqlParam> {
    match target {
        ClauseTarget::DirectColumn { .. } => Vec::new(),
        ClauseTarget::Dynamic { param_identity, .. } => vec![SqlParam::Int64(*param_identity)],
    }
}

/// The single value column of a string, uri or number.
///
/// # Errors
///
/// Returns an error if the column shape doesn't match the parameter type.
pub fn value_expr(target: &ClauseTarget) -> Result<String, QueryBuildError> {
    match target {
        ClauseTarget::DirectColumn {
            alias,
            columns:
                ParamColumns::String { value }
                | ParamColumns::Uri { value }
                | ParamColumns::Number { value },
        } => Ok(direct_column(alias, value)),
        ClauseTarget::Dynamic { .. } => Ok(shared_column("value")),
        ClauseTarget::DirectColumn { .. } => Err(unsupported("a single value column")),
    }
}

/// A token's `(system, code)`. With no system column (`_id`) the system is SQL
/// `NULL`, so `|abc` matches and `sys|abc` never does.
///
/// # Errors
///
/// Returns an error if the column shape isn't a token's.
pub fn token_exprs(target: &ClauseTarget) -> Result<(String, String), QueryBuildError> {
    let (system, code) = match target {
        // A quantity's unit is itself a token.
        ClauseTarget::DirectColumn {
            alias,
            columns: ParamColumns::Quantity { system, code, .. },
        } => (
            Some(direct_column(alias, system)),
            direct_column(alias, code),
        ),
        ClauseTarget::DirectColumn {
            alias,
            columns: ParamColumns::Token { system, code },
        } => (
            system.as_ref().map(|system| direct_column(alias, system)),
            direct_column(alias, code),
        ),
        ClauseTarget::Dynamic { .. } => (Some(shared_column("system")), shared_column("code")),
        ClauseTarget::DirectColumn { .. } => return Err(unsupported("token columns")),
    };

    Ok((system.unwrap_or_else(|| "NULL".to_string()), code))
}

/// A date's `(start, end)` bounds.
///
/// # Errors
///
/// Returns an error if the column shape isn't a date's.
pub fn date_exprs(target: &ClauseTarget) -> Result<(String, String), QueryBuildError> {
    match target {
        ClauseTarget::DirectColumn {
            alias,
            columns: ParamColumns::Date { start, end },
        } => Ok((direct_column(alias, start), direct_column(alias, end))),
        ClauseTarget::Dynamic { .. } => Ok((shared_column("start_ms"), shared_column("end_ms"))),
        ClauseTarget::DirectColumn { .. } => Err(unsupported("date columns")),
    }
}

/// A reference's `(target type, target id)`.
///
/// # Errors
///
/// Returns an error if the column shape isn't a reference's.
pub fn reference_exprs(target: &ClauseTarget) -> Result<(String, String), QueryBuildError> {
    match target {
        ClauseTarget::DirectColumn {
            alias,
            columns:
                ParamColumns::Reference {
                    target_type,
                    target_id,
                    ..
                },
        } => Ok((
            direct_column(alias, target_type),
            direct_column(alias, target_id),
        )),
        ClauseTarget::Dynamic { .. } => Ok((
            shared_column("target_resource_type"),
            shared_column("target_id"),
        )),
        ClauseTarget::DirectColumn { .. } => Err(unsupported("reference columns")),
    }
}

/// A quantity's range and unit.
///
/// # Errors
///
/// Returns an error if the column shape isn't a quantity's.
pub fn quantity_exprs(target: &ClauseTarget) -> Result<QuantityExprs, QueryBuildError> {
    match target {
        ClauseTarget::DirectColumn {
            alias,
            columns:
                ParamColumns::Quantity {
                    start,
                    end,
                    system,
                    code,
                },
        } => Ok(QuantityExprs {
            start: direct_column(alias, start),
            end: direct_column(alias, end),
            system: direct_column(alias, system),
            code: direct_column(alias, code),
        }),
        ClauseTarget::Dynamic { .. } => Ok(QuantityExprs {
            start: shared_column("start_value"),
            end: shared_column("end_value"),
            system: shared_column("start_system"),
            code: shared_column("start_code"),
        }),
        ClauseTarget::DirectColumn { .. } => Err(unsupported("quantity columns")),
    }
}

/// Wraps `predicate` for `target`: a test on the row itself, or an `EXISTS`
/// over the parameter's shared-table rows.
#[must_use]
pub fn wrap_predicate(
    target: &ClauseTarget,
    negate: bool,
    predicate: &str,
    params: Vec<SqlParam>,
) -> SqlClause {
    let sql = match target {
        ClauseTarget::DirectColumn { .. } => direct_predicate(negate, predicate),
        ClauseTarget::Dynamic {
            table, correlate, ..
        } => dynamic_exists(table, correlate, negate, Some(predicate)),
    };
    SqlClause { sql, params }
}

/// `:missing=true` (`missing`) or `:missing=false`: whether the parameter
/// has any value.
#[must_use]
pub fn missing_clause(target: &ClauseTarget, missing: bool) -> SqlClause {
    match target {
        // Columns are NULL when there is no value.
        ClauseTarget::DirectColumn { alias, columns } => {
            let columns = presence_columns(columns)
                .into_iter()
                .map(|column| direct_column(alias, column));
            let sql = if missing {
                columns
                    .map(|column| format!("{column} IS NULL"))
                    .collect::<Vec<_>>()
                    .join(" AND ")
            } else {
                columns
                    .map(|column| format!("{column} IS NOT NULL"))
                    .collect::<Vec<_>>()
                    .join(" OR ")
            };
            SqlClause {
                sql: format!("({sql})"),
                params: Vec::new(),
            }
        }
        // No value means no shared-table row.
        ClauseTarget::Dynamic {
            table,
            param_identity,
            correlate,
        } => SqlClause {
            sql: dynamic_exists(table, correlate, missing, None),
            params: vec![SqlParam::Int64(*param_identity)],
        },
    }
}

/// The columns that are all NULL exactly when a parameter has no value. Any
/// part of a token or reference can be present alone (a canonical reference
/// has only a URI).
fn presence_columns(columns: &ParamColumns) -> Vec<&str> {
    match columns {
        ParamColumns::String { value }
        | ParamColumns::Uri { value }
        | ParamColumns::Number { value } => {
            vec![value]
        }
        ParamColumns::Token { system, code } => system
            .iter()
            .map(String::as_str)
            .chain([code.as_str()])
            .collect(),
        ParamColumns::Reference {
            target_type,
            target_id,
            target_uri,
        } => vec![target_type, target_id, target_uri],
        ParamColumns::Date { start, .. } | ParamColumns::Quantity { start, .. } => vec![start],
    }
}

/// Builds one predicate per value and OR-joins them. `predicate` receives the
/// value and the binds so far, and returns its SQL and the extended binds.
pub(super) fn or_predicates<T>(
    values: &[T],
    params: Vec<SqlParam>,
    predicate: impl Fn(&T, Vec<SqlParam>) -> Result<(String, Vec<SqlParam>), QueryBuildError>,
) -> Result<(String, Vec<SqlParam>), QueryBuildError> {
    let (fragments, params) = values.iter().try_fold(
        (Vec::with_capacity(values.len()), params),
        |(mut fragments, params), value| {
            let (fragment, params) = predicate(value, params)?;
            fragments.push(fragment);
            Ok((fragments, params))
        },
    )?;

    Ok((fragments.join(" OR "), params))
}

/// Appends `values` to `params`; returns them and the first value's
/// placeholder number.
pub(super) fn bind<const N: usize>(
    mut params: Vec<SqlParam>,
    values: [SqlParam; N],
) -> (Vec<SqlParam>, usize) {
    let first = params.len() + 1;
    params.extend(values);
    (params, first)
}

/// `column = $n` with `value` bound at `$n`, or nothing for an unconstrained
/// (`None`) value.
pub(super) fn equals(
    params: Vec<SqlParam>,
    column: &str,
    value: Option<&str>,
) -> (Vec<SqlParam>, Option<String>) {
    match value {
        None => (params, None),
        Some(value) => {
            let (params, i) = bind(params, [SqlParam::Text(value.to_string())]);
            (params, Some(format!("{column} = ${i}")))
        }
    }
}

/// `column` equal to one of `values`: `= $n` for one, and for several
/// `= ANY($n::text[])`, one bind however many there are, so a large set (a
/// constraint over a principal's thousands of patients, say) is neither
/// thousands of binds nor a predicate the planner must read term by term.
/// `None` for no values.
pub(super) fn equals_any(
    params: Vec<SqlParam>,
    column: &str,
    mut values: Vec<String>,
) -> (Vec<SqlParam>, Option<String>) {
    match values.len() {
        0 => (params, None),
        1 => {
            let value = values.remove(0);
            let (params, i) = bind(params, [SqlParam::Text(value)]);
            (params, Some(format!("{column} = ${i}")))
        }
        _ => {
            let (params, i) = bind(params, [SqlParam::TextArray(values)]);
            (params, Some(format!("{column} = ANY(${i}::text[])")))
        }
    }
}

/// The conditions present, `AND`ed: one is bare, none is `TRUE`.
pub(super) fn all_of<const N: usize>(conditions: [Option<String>; N]) -> String {
    let conditions = conditions.into_iter().flatten().collect::<Vec<_>>();
    match conditions.as_slice() {
        [] => "TRUE".to_string(),
        [only] => only.clone(),
        _ => format!("({})", conditions.join(" AND ")),
    }
}

/// Escapes the characters PostgreSQL's `LIKE` treats specially.
pub(super) fn escape_like(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}

/// Adds `offset` to every `$n` placeholder in a clause with `param_count`
/// binds.
#[must_use]
pub fn rebase_placeholders(sql: &str, param_count: usize, offset: usize) -> String {
    if offset == 0 {
        return sql.to_string();
    }

    // One pass: rewriting with successive `replace` calls would rewrite its
    // own output (`$2` -> `$11`, then the `$1` rule turns that into `$101`).
    let mut out = String::with_capacity(sql.len() + 8);
    let mut rest = sql;
    while let Some(start) = rest.find('$') {
        out.push_str(&rest[..=start]);
        let after = &rest[start + 1..];
        let digits = &after[..after.bytes().take_while(u8::is_ascii_digit).count()];
        match digits.parse::<usize>() {
            // Only this clause's own placeholders are shifted.
            Ok(n) if (1..=param_count).contains(&n) => {
                let _ = write!(out, "{}", n + offset);
            }
            _ => out.push_str(digits),
        }
        rest = &after[digits.len()..];
    }
    out.push_str(rest);
    out
}

/// The identity of a parameter's shared-table rows in this project.
pub fn resolve_param_identity(
    search_param: &haste_fhir_model::r4::generated::resources::SearchParameter,
    tenant: &str,
    project: &str,
) -> i64 {
    crate::pg_search::keys::param_identity(
        tenant,
        project,
        search_param.url.value.as_deref().unwrap_or(""),
    )
}

fn unsupported(shape: &str) -> QueryBuildError {
    QueryBuildError::UnsupportedParameter(format!("search parameter is not backed by {shape}"))
}

fn direct_column(alias: &str, column: &str) -> String {
    format!("{alias}.\"{column}\"")
}

fn shared_column(column: &str) -> String {
    format!("{SHARED_TABLE_ALIAS}.{column}")
}

/// `[NOT] EXISTS (SELECT 1 FROM {table} v WHERE <correlate> AND
/// v.param_identity = $1 [AND (predicate)])`.
fn dynamic_exists(table: &str, correlate: &str, negate: bool, predicate: Option<&str>) -> String {
    let prefix = if negate { "NOT " } else { "" };
    let extra = predicate.map_or_else(String::new, |p| format!(" AND ({p})"));

    format!(
        "{prefix}EXISTS (SELECT 1 FROM {table} {SHARED_TABLE_ALIAS} \
         WHERE {SHARED_TABLE_ALIAS}.res_key = {correlate}.res_key \
         AND {SHARED_TABLE_ALIAS}.param_identity = $1{extra})"
    )
}

/// A predicate on the row's own columns. Reading the column directly (no
/// `unnest`) keeps its index usable.
///
/// Negation uses `IS NOT TRUE` rather than `NOT`, so `:not` still matches a
/// NULL (valueless) column.
fn direct_predicate(negate: bool, predicate: &str) -> String {
    if negate {
        format!("(({predicate}) IS NOT TRUE)")
    } else {
        format!("({predicate})")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::query::value::{DateValue, NumberValue, QuantityValue};
    use haste_fhir_client::url::Segments;

    fn direct(columns: ParamColumns) -> ClauseTarget {
        ClauseTarget::DirectColumn {
            alias: Cow::Borrowed(RESOURCE_TABLE_ALIAS),
            columns,
        }
    }

    fn dynamic() -> ClauseTarget {
        ClauseTarget::Dynamic {
            table: "r4_param_token_idx".to_string(),
            param_identity: 7,
            correlate: Cow::Borrowed(ANCHOR_TABLE_ALIAS),
        }
    }

    /// `RESOURCE_TABLE_COLUMN` is what `direct_column` writes for the resource
    /// type table, and for no other table.
    #[test]
    fn a_resource_table_column_is_told_by_its_prefix() {
        assert_eq!(
            direct_column(RESOURCE_TABLE_ALIAS, "name"),
            format!("{RESOURCE_TABLE_COLUMN}name\"")
        );
        assert!(
            !direct_column(ANCHOR_TABLE_ALIAS, "_lastupdated_start")
                .contains(RESOURCE_TABLE_COLUMN)
        );
        assert!(!shared_column("start_ms").contains(RESOURCE_TABLE_COLUMN));
    }

    #[test]
    fn a_target_wraps_its_own_predicate() {
        let column = direct(ParamColumns::String {
            value: "name".to_string(),
        });
        assert_eq!(
            wrap_predicate(&column, false, "rt.\"name\" = $1", Vec::new()).sql,
            "(rt.\"name\" = $1)"
        );

        let sql = wrap_predicate(&dynamic(), false, "v.code = $2", Vec::new()).sql;
        assert!(
            sql.starts_with("EXISTS (SELECT 1 FROM r4_param_token_idx v"),
            "{sql}"
        );
        assert!(sql.contains("v.res_key = sr.res_key"), "{sql}");
        assert!(sql.contains("v.param_identity = $1"), "{sql}");
        assert!(sql.ends_with("AND (v.code = $2))"), "{sql}");
    }

    /// A NULL column makes the predicate NULL, and `:not` must still match it.
    #[test]
    fn a_negated_column_predicate_matches_a_missing_value() {
        let target = direct(ParamColumns::Token {
            system: None,
            code: "gender_code".to_string(),
        });

        assert_eq!(
            wrap_predicate(&target, true, "rt.\"gender_code\" = $1", Vec::new()).sql,
            "((rt.\"gender_code\" = $1) IS NOT TRUE)"
        );
    }

    #[test]
    fn a_mismatched_column_shape_is_rejected() {
        let target = direct(ParamColumns::String {
            value: "name".to_string(),
        });

        assert!(value_expr(&target).is_ok());
        assert!(date_exprs(&target).is_err());
    }

    /// A token column pair is missing only when both halves are NULL.
    #[test]
    fn missing_checks_every_column_that_can_hold_the_value() {
        let target = direct(ParamColumns::Token {
            system: Some("gender_system".to_string()),
            code: "gender_code".to_string(),
        });

        assert_eq!(
            missing_clause(&target, true).sql,
            r#"(rt."gender_system" IS NULL AND rt."gender_code" IS NULL)"#
        );
        assert_eq!(
            missing_clause(&target, false).sql,
            r#"(rt."gender_system" IS NOT NULL OR rt."gender_code" IS NOT NULL)"#
        );
    }

    /// A canonical reference has only a URI; it still counts as a value.
    #[test]
    fn missing_counts_a_canonical_reference_as_present() {
        let target = direct(ParamColumns::Reference {
            target_type: "base_type".to_string(),
            target_id: "base_id".to_string(),
            target_uri: "base_uri".to_string(),
        });

        assert_eq!(
            missing_clause(&target, true).sql,
            r#"(rt."base_type" IS NULL AND rt."base_id" IS NULL AND rt."base_uri" IS NULL)"#
        );
    }

    fn quantity(value: &str) -> QuantityValue<'_> {
        QuantityValue::parse(Segments::of(value, '|')).expect("a quantity parses")
    }

    #[test]
    fn a_bare_quantity_value_matches_any_unit() {
        let clause = quantity_clause(&[quantity("70.2")], &dynamic()).unwrap();
        assert!(
            clause
                .sql
                .contains("(v.start_value <= $2 AND v.end_value >= $2)"),
            "{}",
            clause.sql
        );
        assert!(!clause.sql.contains("start_code"), "{}", clause.sql);
    }

    #[test]
    fn quantity_prefixes_compare_the_indexed_range() {
        let clause = quantity_clause(&[quantity("gt60||kg")], &dynamic()).unwrap();
        assert!(
            clause
                .sql
                .contains("(v.start_value >= $2 AND v.start_code = $3)"),
            "{}",
            clause.sql
        );
    }

    #[test]
    fn number_and_date_accept_sa_eb_and_ap() {
        let number = direct(ParamColumns::Number {
            value: "probability".to_string(),
        });
        for value in ["sa1", "eb1", "ap1"] {
            let number_value = NumberValue::parse(value).expect("a number parses");
            assert!(number_clause(&[number_value], &number).is_ok(), "{value}");
        }

        let date = direct(ParamColumns::Date {
            start: "d_start".to_string(),
            end: "d_end".to_string(),
        });
        let date_value = |value: &str| DateValue::parse(value).expect("a date parses");
        assert_eq!(
            date_clause(&[date_value("eb2020")], &date).unwrap().sql,
            r#"(rt."d_end" < $1)"#
        );
        for value in ["sa2020", "ap2020"] {
            assert!(date_clause(&[date_value(value)], &date).is_ok(), "{value}");
        }
    }

    #[test]
    fn rebase_shifts_placeholders() {
        assert_eq!(
            rebase_placeholders("a = $1 AND b = $2", 2, 3),
            "a = $4 AND b = $5"
        );
    }
}
