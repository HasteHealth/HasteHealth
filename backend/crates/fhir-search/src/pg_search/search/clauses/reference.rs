use super::{
    ClauseTarget, SqlClause, SqlParam, bind, equals_any, reference_exprs, target_params,
    wrap_predicate,
};
use crate::query::{QueryBuildError, value::ReferenceValues};

/// Matches any of the references: by id, and by type when one is named. The ids
/// named without a type, and those of each type, are one condition each
/// ([`equals_any`]), however many there are.
pub fn reference_clause(
    values: &ReferenceValues<'_>,
    target: &ClauseTarget,
) -> Result<SqlClause, QueryBuildError> {
    let references = match values {
        ReferenceValues::References(references) => references,
        // A hierarchy of references isn't followed, and a target's
        // identifier isn't indexed with the reference.
        ReferenceValues::Above(_) | ReferenceValues::Below(_) | ReferenceValues::Identifier(_) => {
            return Err(QueryBuildError::unsupported_modifier(values.modifier()));
        }
    };

    let (type_column, id_column) = reference_exprs(target)?;
    let mut untyped: Vec<String> = Vec::new();
    let mut typed: Vec<(&str, Vec<String>)> = Vec::new();
    for reference in references {
        let id = reference.id.to_string();
        match reference.resource_type.as_deref() {
            None => untyped.push(id),
            Some(resource_type) => {
                match typed.iter_mut().find(|(known, _)| *known == resource_type) {
                    Some((_, ids)) => ids.push(id),
                    None => typed.push((resource_type, vec![id])),
                }
            }
        }
    }

    let mut fragments = Vec::with_capacity(typed.len() + 1);
    let (mut params, untyped) = equals_any(target_params(target), &id_column, untyped);
    fragments.extend(untyped);
    for (resource_type, ids) in typed {
        let (bound, i) = bind(params, [SqlParam::Text(resource_type.to_string())]);
        let (bound, ids) = equals_any(bound, &id_column, ids);
        params = bound;
        fragments.push(format!(
            "({type_column} = ${i} AND {})",
            ids.unwrap_or_default()
        ));
    }

    Ok(wrap_predicate(
        target,
        false,
        &fragments.join(" OR "),
        params,
    ))
}
