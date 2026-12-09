use crate::{
    elastic_search::search::clauses::{all_of, any_of, match_any, match_query, nested},
    query::{
        QueryBuildError,
        value::{TokenSystem, TokenValue, TokenValues},
    },
};
use serde_json::json;

/// Matches any of the tokens, and whether `:not` negates the match. The
/// caller applies the negation outside the nested query.
pub fn token(
    field: &str,
    values: &TokenValues<'_>,
) -> Result<(serde_json::Value, bool), QueryBuildError> {
    let (tokens, negate) = match values {
        TokenValues::Codes(tokens) => (tokens, false),
        TokenValues::Not(tokens) => (tokens, true),
        // Subsumption and value set membership need the terminology service;
        // text and identifier types aren't indexed.
        TokenValues::Above(_)
        | TokenValues::Below(_)
        | TokenValues::Text(_)
        | TokenValues::In(_)
        | TokenValues::NotIn(_)
        | TokenValues::OfType(_) => {
            return Err(QueryBuildError::unsupported_modifier(values.modifier()));
        }
    };

    // The codes of one system together, one query each ([`match_any`]),
    // however many there are; a token without a code on its own.
    let mut codeless: Vec<&TokenValue<'_>> = Vec::new();
    let mut by_system: Vec<(&TokenSystem<'_>, Vec<String>)> = Vec::new();
    for token in tokens {
        match &token.code {
            None => codeless.push(token),
            Some(code) => match by_system
                .iter_mut()
                .find(|(system, _)| **system == token.system)
            {
                Some((_, codes)) => codes.push(code.to_string()),
                None => by_system.push((&token.system, vec![code.to_string()])),
            },
        }
    }

    let codeless = codeless
        .into_iter()
        .map(|token| nested(field, token_query(field, token)));
    let by_system = by_system.into_iter().map(|(system, codes)| {
        let (mut filter, must_not) = system_query(field, system);
        filter.push(match_any(field, "code", &codes));
        nested(field, all_of(filter, must_not))
    });
    Ok((any_of(codeless.chain(by_system).collect()), negate))
}

/// What a token says of the system, as filters and exclusions.
fn system_query(
    field: &str,
    system: &TokenSystem<'_>,
) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    match system {
        TokenSystem::Any => (Vec::new(), Vec::new()),
        TokenSystem::Absent => (
            Vec::new(),
            vec![json!({ "exists": { "field": format!("{field}.system") } })],
        ),
        TokenSystem::Is(system) => (vec![match_query(field, "system", system)], Vec::new()),
    }
}

/// What the token says of the system and of the code, both required; `|`
/// says nothing of either and matches any token.
fn token_query(field: &str, token: &TokenValue<'_>) -> serde_json::Value {
    let (mut filter, must_not) = system_query(field, &token.system);
    if let Some(code) = token.code.as_deref() {
        filter.push(match_query(field, "code", code));
    }
    all_of(filter, must_not)
}
