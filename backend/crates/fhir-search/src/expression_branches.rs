//! Prunes a shared search parameter's union expression to the branches that
//! can select from one resource type.
//!
//! A system parameter shared by many types is one union with a branch per type
//! (`Condition.code | Observation.code | ...`). A branch rooted at another type
//! always selects nothing, but evaluating it still costs, so indexing drops it.

use haste_fhir_model::r4::generated::resources::ResourceType;

/// `expression` split at its top-level `|`: outside `()`, `[]`, `{}`, quoted
/// strings and backtick identifiers.
fn union_branches(expression: &str) -> Vec<&str> {
    let mut branches = Vec::new();
    let (mut depth, mut start) = (0_usize, 0);
    let mut quote: Option<u8> = None;
    let mut bytes = expression.bytes().enumerate();

    while let Some((i, byte)) = bytes.next() {
        match (quote, byte) {
            (Some(_), b'\\') => {
                bytes.next();
            }
            (Some(q), _) if byte == q => quote = None,
            (Some(_), _) => {}
            (None, b'\'' | b'"' | b'`') => quote = Some(byte),
            (None, b'(' | b'[' | b'{') => depth += 1,
            (None, b')' | b']' | b'}') => depth = depth.saturating_sub(1),
            (None, b'|') if depth == 0 => {
                branches.push(expression[start..i].trim());
                start = i + 1;
            }
            _ => {}
        }
    }
    branches.push(expression[start..].trim());
    branches
}

/// A branch can select from `resource_type` unless it is rooted at another
/// resource type. `Resource`, `DomainResource` and non-type roots are kept.
fn applies_to(branch: &str, resource_type: &str) -> bool {
    let root = branch.trim_start_matches(|c: char| c == '(' || c.is_whitespace());
    let end = root
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(root.len());
    let root = &root[..end];

    root == resource_type || ResourceType::try_from(root).is_err()
}

/// `expression` reduced to the branches that apply to `resource_type`, or
/// `None` when none do (it selects nothing).
#[must_use]
pub fn for_resource_type(expression: &str, resource_type: &str) -> Option<String> {
    let branches = union_branches(expression);
    let kept: Vec<&str> = branches
        .iter()
        .copied()
        .filter(|branch| applies_to(branch, resource_type))
        .collect();

    match kept.len() {
        0 => None,
        n if n == branches.len() => Some(expression.to_string()),
        // `|` removes duplicates, which a lone branch does not.
        1 => Some(format!("({}).distinct()", kept[0])),
        _ => Some(kept.join(" | ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_union_is_unchanged() {
        let expr = "Observation.code";
        assert_eq!(
            for_resource_type(expr, "Observation").as_deref(),
            Some(expr)
        );
    }

    #[test]
    fn all_branches_kept_is_unchanged() {
        let expr = "Observation.code | Observation.value.as(CodeableConcept)";
        assert_eq!(
            for_resource_type(expr, "Observation").as_deref(),
            Some(expr)
        );
    }

    #[test]
    fn all_foreign_branches_select_nothing() {
        assert_eq!(
            for_resource_type("Condition.code | Procedure.code", "Observation"),
            None
        );
    }

    #[test]
    fn one_kept_branch_is_distinct() {
        assert_eq!(
            for_resource_type(
                "Condition.code | Observation.code | Procedure.code",
                "Observation"
            )
            .as_deref(),
            Some("(Observation.code).distinct()")
        );
    }

    #[test]
    fn several_kept_branches_are_rejoined() {
        assert_eq!(
            for_resource_type(
                "Condition.code | Observation.code | Observation.value",
                "Observation"
            )
            .as_deref(),
            Some("Observation.code | Observation.value")
        );
    }

    #[test]
    fn pipes_in_brackets_and_strings_are_not_split() {
        let expr = "Observation.where(code = 'a|b' | code = \"c|d\") | Observation.code[0 | 1]";
        assert_eq!(union_branches(expr).len(), 2);
        assert_eq!(
            for_resource_type(expr, "Observation").as_deref(),
            Some(expr)
        );
        assert_eq!(
            union_branches(r"Observation.where(code = 'it\'s | x')").len(),
            1
        );
    }

    #[test]
    fn leading_parentheses_are_skipped() {
        assert_eq!(
            for_resource_type(
                "(Condition.onset as dateTime) | (Observation.value as dateTime)",
                "Observation"
            )
            .as_deref(),
            Some("((Observation.value as dateTime)).distinct()")
        );
    }

    #[test]
    fn resource_rooted_branches_are_kept() {
        let expr = "Resource.meta.tag | DomainResource.text | Condition.code";
        assert_eq!(
            for_resource_type(expr, "Observation").as_deref(),
            Some("Resource.meta.tag | DomainResource.text")
        );
    }
}
