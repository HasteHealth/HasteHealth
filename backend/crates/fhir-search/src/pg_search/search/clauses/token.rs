use super::{
    ClauseTarget, SqlClause, SqlParam, all_of, equals, equals_any, target_params, token_exprs,
    wrap_predicate,
};
use crate::query::{
    QueryBuildError,
    value::{TokenSystem, TokenValue, TokenValues, grouped},
};

/// Matches any of the tokens, or with `:not` excludes them. System and code
/// share a row, so no recombination is needed.
pub fn token_clause(
    values: &TokenValues<'_>,
    target: &ClauseTarget,
) -> Result<SqlClause, QueryBuildError> {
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

    let (system_column, code_column) = token_exprs(target)?;
    // The codes of one system together, one condition each ([`equals_any`]),
    // however many there are; a token without a code on its own.
    let codeless = tokens.iter().filter(|token| token.code.is_none());
    let by_system = grouped(
        tokens
            .iter()
            .filter_map(|token| Some((&token.system, token.code.as_deref()?.to_string()))),
    );

    let mut params = target_params(target);
    let mut fragments = Vec::with_capacity(by_system.len());
    for token in codeless {
        let (fragment, bound) = token_predicate(token, &system_column, &code_column, params);
        params = bound;
        fragments.push(fragment);
    }
    for (system, codes) in by_system {
        let (bound, system) = system_predicate(system, &system_column, params);
        let (bound, codes) = equals_any(bound, &code_column, codes);
        params = bound;
        fragments.push(all_of([system, codes]));
    }

    Ok(wrap_predicate(
        target,
        negate,
        &fragments.join(" OR "),
        params,
    ))
}

/// What a token says of the system.
fn system_predicate(
    system: &TokenSystem<'_>,
    system_column: &str,
    params: Vec<SqlParam>,
) -> (Vec<SqlParam>, Option<String>) {
    match system {
        TokenSystem::Any => (params, None),
        TokenSystem::Absent => (params, Some(format!("{system_column} IS NULL"))),
        TokenSystem::Is(system) => equals(params, system_column, Some(system)),
    }
}

/// What the token says of the system and of the code, both required; `|`
/// says nothing of either and matches any token.
fn token_predicate(
    token: &TokenValue<'_>,
    system_column: &str,
    code_column: &str,
    params: Vec<SqlParam>,
) -> (String, Vec<SqlParam>) {
    let (params, system) = system_predicate(&token.system, system_column, params);
    let (params, code) = equals(params, code_column, token.code.as_deref());

    (all_of([system, code]), params)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pg_search::{schema::ParamColumns, search::clauses::ANCHOR_TABLE_ALIAS};
    use haste_fhir_client::url::Segments;

    fn search(target: &ClauseTarget, values: &[&str]) -> String {
        let tokens = values
            .iter()
            .map(|value| TokenValue::parse(Segments::of(value, '|')).expect("a token parses"))
            .collect::<Vec<_>>();
        token_clause(&TokenValues::Codes(tokens), target)
            .expect("a token search builds")
            .sql
    }

    /// `_id` has no system; it reads the anchor's primary key column, one
    /// `= ANY` of the ids for several.
    #[test]
    fn an_id_search_reads_the_key_column() {
        let target = ClauseTarget::DirectColumn {
            alias: std::borrow::Cow::Borrowed(ANCHOR_TABLE_ALIAS),
            columns: ParamColumns::Token {
                system: None,
                code: "resource_id".to_string(),
            },
        };

        assert_eq!(search(&target, &["a"]), r#"(sr."resource_id" = $1)"#);
        assert_eq!(
            search(&target, &["a", "b"]),
            r#"(sr."resource_id" = ANY($1::text[]))"#
        );
    }

    /// The codes of a system are one condition, systems in the order first
    /// named, and time grows with the values, not with values times systems.
    #[test]
    fn codes_group_by_system_in_one_pass() {
        let target = ClauseTarget::Dynamic {
            table: "r4_param_token_idx".to_string(),
            param_identity: 7,
            correlate: std::borrow::Cow::Borrowed(ANCHOR_TABLE_ALIAS),
        };

        assert_eq!(
            search(&target, &["s|a", "t|b", "c", "s|d", "|e", "s|"]),
            "EXISTS (SELECT 1 FROM r4_param_token_idx v \
             WHERE v.res_key = sr.res_key AND v.param_identity = $1 AND (\
             v.system = $2 OR \
             (v.system = $3 AND v.code = ANY($4::text[])) OR \
             (v.system = $5 AND v.code = $6) OR \
             v.code = $7 OR \
             (v.system IS NULL AND v.code = $8)))"
        );

        let values = (0..100_000).map(|i| format!("{i}|1")).collect::<Vec<_>>();
        let values = values.iter().map(String::as_str).collect::<Vec<_>>();
        let started = std::time::Instant::now();
        search(&target, &values);
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    /// A repeating token is a correlated `EXISTS` on the shared table.
    #[test]
    fn a_repeating_token_reads_the_shared_table_by_identity() {
        let target = ClauseTarget::Dynamic {
            table: "r4_param_token_idx".to_string(),
            param_identity: 7,
            correlate: std::borrow::Cow::Borrowed(ANCHOR_TABLE_ALIAS),
        };

        assert_eq!(
            search(&target, &["vital-signs"]),
            "EXISTS (SELECT 1 FROM r4_param_token_idx v \
             WHERE v.res_key = sr.res_key AND v.param_identity = $1 AND (v.code = $2))"
        );
    }
}
