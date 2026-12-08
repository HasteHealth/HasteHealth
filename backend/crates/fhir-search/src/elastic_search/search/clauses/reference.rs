use crate::{
    elastic_search::search::clauses::{all_of, any_of, match_any, match_query, nested},
    query::{QueryBuildError, value::ReferenceValues},
};

/// Matches any of the references: by id, and by type when one is named. The ids
/// named without a type, and those of each type, are one query each
/// ([`match_any`]), however many there are.
pub fn reference(
    field: &str,
    values: &ReferenceValues<'_>,
) -> Result<serde_json::Value, QueryBuildError> {
    let references = match values {
        ReferenceValues::References(references) => references,
        // A hierarchy of references isn't followed, and a target's
        // identifier isn't indexed with the reference.
        ReferenceValues::Above(_) | ReferenceValues::Below(_) | ReferenceValues::Identifier(_) => {
            return Err(QueryBuildError::unsupported_modifier(values.modifier()));
        }
    };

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

    let untyped = (!untyped.is_empty()).then(|| nested(field, match_any(field, "id", &untyped)));
    let typed = typed.into_iter().map(|(resource_type, ids)| {
        nested(
            field,
            all_of(
                vec![
                    match_query(field, "resource_type", resource_type),
                    match_any(field, "id", &ids),
                ],
                Vec::new(),
            ),
        )
    });
    Ok(any_of(untyped.into_iter().chain(typed).collect()))
}
