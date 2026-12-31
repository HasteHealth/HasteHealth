//! Chained search parameters, e.g. `Observation?subject:Patient.name=Smith`.
//!
//! Each reference followed is a correlated `EXISTS` over the referenced
//! resource's anchor row, nested one level per link, with the final
//! parameter's clause innermost:
//!
//! ```sql
//! EXISTS (SELECT 1 FROM r4_resource_idx c0 [JOIN r4_patient_idx ct0 ON ...]
//!         WHERE c0.tenant = sr.tenant AND c0.project = sr.project
//!           AND c0.resource_type = 'Patient' AND c0.deleted_at IS NULL
//!           AND (rt."subject_id" = c0.resource_id AND rt."subject_type" = 'Patient')
//!           AND (<final clause against c0 / ct0>))
//! ```
//!
//! A repeating reference is not a column of the row holding it. Its rows in
//! the shared reference table are joined to the level's row:
//!
//! ```sql
//! EXISTS (SELECT 1 FROM r4_param_reference_idx r0
//!         JOIN r4_resource_idx c0 ON c0.resource_id = r0.target_id JOIN ...
//!         WHERE c0.tenant = sr.tenant AND c0.project = sr.project
//!           AND c0.resource_type = 'Practitioner' AND c0.deleted_at IS NULL
//!           AND r0.res_key = sr.res_key AND r0.param_identity = $1
//!           AND r0.target_resource_type = 'Practitioner'
//!           AND (<final clause against c0 / ct0>))
//! ```
//!
//! A level counts only if its row passes the caller's access filters of the
//! type (`SearchOptions::access_filters`), written into the level's own
//! `WHERE` against the row it already reads:
//!
//! ```sql
//! EXISTS (SELECT 1 FROM r4_resource_idx c0 [JOIN r4_patient_idx ct0 ON ...]
//!         WHERE ... AND (rt."subject_id" = c0.resource_id AND ...)
//!           AND (<a permit branch against c0 / ct0>)
//!           AND (<a deny branch against c0 / ct0>) IS NOT TRUE
//!           AND (<final clause against c0 / ct0>))
//! ```
//!
//! `EXISTS`, rather than fetching the inner ids first, lets the planner pick
//! the join order from statistics and never needs a capped id list, which
//! would silently drop matches. On 2M Observations over 200k Patients a
//! selective chain answers a 50-row page in 771 buffer hits.

use std::{borrow::Cow, fmt::Write as _};

use haste_fhir_client::url::Parameter;
use haste_fhir_model::views::SearchParameterView;
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhir_operation_error::OperationOutcomeError;

use crate::{
    ResolvedParameter, SearchParameterResolve,
    pg_search::schema::{is_indexed, resource_table_name},
    query::QueryBuildError,
};

use super::{
    ClauseRow, SearchScope, bound_after, clause_target,
    clauses::{ANCHOR_TABLE_ALIAS, ClauseTarget, SqlClause, SqlParam, reference_exprs},
    parameter_to_sql_clause, read_through_sql, resolve_parameter,
};

/// How many references a chain may follow. Each is another join for the
/// planner to get right.
const MAX_CHAIN_DEPTH: usize = 3;

/// A chained parameter's links, each a reference parameter with the type it
/// is followed into, and the final parameter, searched on the last of those
/// types.
type Chain = (Vec<(ResolvedParameter, AnyResourceType)>, ResolvedParameter);

/// `param`, a chained parameter, resolved: `subject:Patient.organization.name`
/// follows `subject:Patient` and `organization`, then searches `name`.
async fn chain_of<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    param: &Parameter,
) -> Result<Chain, OperationOutcomeError> {
    let Some((last, rest)) = param.chains.split_last() else {
        return Err(QueryBuildError::InvalidParameterValue(param.key()).into());
    };
    let depth = rest.len() + 1;
    if depth > MAX_CHAIN_DEPTH {
        return Err(QueryBuildError::UnsupportedParameter(format!(
            "'{}' follows {depth} references; at most {MAX_CHAIN_DEPTH} are supported",
            param.key()
        ))
        .into());
    }
    let links = std::iter::once((param.name.as_str(), param.modifier.as_deref())).chain(
        rest.iter()
            .map(|link| (link.name.as_str(), link.modifier.as_deref())),
    );

    resolve_chain(scope, links, &last.name).await
}

/// The types a chained parameter's links are followed into, outermost first.
pub(super) async fn chain_types<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    param: &Parameter,
) -> Result<impl Iterator<Item = AnyResourceType>, OperationOutcomeError> {
    let (links, _) = chain_of(scope, param).await?;
    Ok(links.into_iter().map(|(_, target_type)| target_type))
}

/// The clause for a chained parameter of `start`, a row of the scope's type.
///
/// Levels are written outside-in into one bind list, so only the final
/// parameter's clause and what narrows a level have their placeholders
/// shifted.
pub(super) async fn chained_clause<ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    start: &ClauseRow<'_>,
    param: &Parameter,
) -> Result<SqlClause, OperationOutcomeError> {
    // Every link and the final parameter are resolved before any SQL is
    // written: whether a level joins its type table depends on what reads it.
    let (resolved, parameter) = chain_of(scope, param).await?;
    let (Some(last), depth) = (param.chains.last(), resolved.len()) else {
        return Err(QueryBuildError::InvalidParameterValue(param.key()).into());
    };

    let anchor_table = resource_table_name(scope.registry.release);
    // A chain a constraint holds is written inside the level it narrows.
    let within = start.alias_suffix();

    let mut sql = String::new();
    let mut params: Vec<SqlParam> = Vec::new();
    // The row holding the next reference: the row started from, then each level.
    let mut row = start.clone();

    for (level, (reference, target_type)) in resolved.iter().enumerate() {
        let target = target_type.as_ref();
        let alias = format!("c{level}{within}");

        // The reference, read on the row holding it, names this level's row.
        let reference_target = clause_target(scope, &row, reference);
        let (from, correlation_sql) = level_rows(
            &reference_target,
            &anchor_table,
            (&format!("r{level}{within}"), &alias),
            target,
            &mut params,
        )?;

        // The type table holds the level's singular parameters. It is joined
        // only when what is read on this level, the next link, the final
        // parameter or what narrows the level, is one of them: the join
        // filters nothing (every resource of the type has a row there), and a
        // parameter that repeats is in a shared table.
        let schema = scope.registry.schemas.get(target);
        let type_alias = format!("ct{level}{within}");
        let level_row = ClauseRow {
            anchor: Cow::Owned(alias.clone()),
            type_table: schema.map(|schema| (Cow::Owned(type_alias.clone()), schema)),
        };
        let read_here = resolved
            .get(level + 1)
            .map_or(&parameter, |(reference, _)| reference);
        let reads_type_table = matches!(
            clause_target(scope, &level_row, read_here),
            ClauseTarget::DirectColumn { alias, .. } if alias == type_alias
        );
        // Only a row that is one of the caller's rows of the type is followed.
        let (type_join, narrowed) = read_through_sql(
            scope,
            &level_row,
            target_type,
            reads_type_table,
            &mut params,
        )
        .await?;

        // Tenant and project come from the searched row, so a chain cannot
        // reach another tenant's resources.
        let _ = write!(
            sql,
            "EXISTS (SELECT 1 FROM {from}{type_join} \
             WHERE {alias}.tenant = {ANCHOR_TABLE_ALIAS}.tenant \
             AND {alias}.project = {ANCHOR_TABLE_ALIAS}.project \
             AND {alias}.resource_type = '{target}' \
             AND {indexed} AND {correlation_sql}{narrowed} AND (",
            indexed = is_indexed(&alias),
        );

        row = level_row;
    }

    // The final parameter, searched on the innermost level's row.
    let target = clause_target(scope, &row, &parameter);
    let clause = parameter_to_sql_clause(
        scope.release,
        &parameter,
        &target,
        &Parameter {
            name: last.name.clone(),
            value: param.value.clone(),
            modifier: last.modifier.clone(),
            chains: Vec::new(),
        },
    )?;
    sql.push_str(&bound_after(&mut params, clause));
    sql.push_str(&"))".repeat(depth));

    Ok(SqlClause { sql, params })
}

/// A level's `FROM` and the condition that `reference` names its row: the
/// anchor row `alias`, of type `target`. A repeating reference's rows are read
/// as `held`, and it binds its identity in `params`.
///
/// Ids are unique only within a type, so the type must match as well. It is
/// compared to a literal: correlating it to `{alias}.resource_type` is not
/// sargable and turns the seek into a sequential scan.
fn level_rows(
    reference: &ClauseTarget,
    anchor_table: &str,
    (held, alias): (&str, &str),
    target: &str,
    params: &mut Vec<SqlParam>,
) -> Result<(String, String), QueryBuildError> {
    Ok(match reference {
        // The reference's shared-table rows are joined to the level's row. An
        // `EXISTS` of their own would read two rows outside it, the level's
        // and the one holding the reference; such a subquery is never planned
        // as a join and runs once for every pair of them.
        ClauseTarget::Dynamic {
            table,
            param_identity,
            correlate,
        } => {
            params.push(SqlParam::Int64(*param_identity));
            (
                format!(
                    "{table} {held} JOIN {anchor_table} {alias} \
                     ON {alias}.resource_id = {held}.target_id"
                ),
                format!(
                    "{held}.res_key = {correlate}.res_key \
                     AND {held}.param_identity = ${bind} \
                     AND {held}.target_resource_type = '{target}'",
                    bind = params.len(),
                ),
            )
        }
        ClauseTarget::DirectColumn { .. } => {
            let (type_column, id_column) = reference_exprs(reference)?;
            (
                format!("{anchor_table} {alias}"),
                format!("({id_column} = {alias}.resource_id AND {type_column} = '{target}')"),
            )
        }
    })
}

/// Each link's reference parameter with the type it is followed into, and
/// the final parameter, searched on the last of those types.
async fn resolve_chain<'a, ParameterResolver: SearchParameterResolve>(
    scope: &SearchScope<'_, ParameterResolver>,
    links: impl Iterator<Item = (&'a str, Option<&'a str>)>,
    last: &str,
) -> Result<Chain, OperationOutcomeError> {
    let mut resolved = Vec::new();
    let mut resource_type = scope.resource_type.copied();
    for (name, modifier) in links {
        let reference = resolve_parameter(scope, resource_type.as_ref(), name).await?;
        if reference.search_parameter.type_.as_str() != Some("reference") {
            return Err(QueryBuildError::UnsupportedParameter(format!(
                "'{name}' is not a reference, so it cannot be chained"
            ))
            .into());
        }
        let target_type = link_target_type(scope.release, &reference.search_parameter, modifier)?;
        resource_type = Some(target_type);
        resolved.push((reference, target_type));
    }
    let parameter = resolve_parameter(scope, resource_type.as_ref(), last).await?;

    Ok((resolved, parameter))
}

/// The type of `release` a reference is followed into: its `:Type` modifier,
/// or its only target. A modifier must be one of the declared targets, and a
/// reference with several targets needs one.
fn link_target_type(
    release: FHIRRelease,
    reference: &SearchParameterView,
    modifier: Option<&str>,
) -> Result<AnyResourceType, QueryBuildError> {
    let code = reference.code.value.as_deref().unwrap_or_default();
    let targets = &reference.target;

    let target = match (modifier, targets.as_slice()) {
        (Some(modifier), _) if targets.is_empty() || targets.contains(&modifier) => modifier,
        (Some(modifier), _) => {
            return Err(QueryBuildError::InvalidParameterValue(format!(
                "'{code}' cannot point at '{modifier}'"
            )));
        }
        (None, [only]) => only,
        (None, []) => {
            return Err(QueryBuildError::UnsupportedParameter(format!(
                "'{code}' declares no target type; name one as '{code}:<Type>'"
            )));
        }
        (None, _) => {
            return Err(QueryBuildError::UnsupportedParameter(format!(
                "'{code}' can point at several types; name one as '{code}:<Type>'"
            )));
        }
    };

    AnyResourceType::parse(release, target).map_err(|_| {
        QueryBuildError::InvalidParameterValue(format!("'{target}' is not a resource type"))
    })
}
