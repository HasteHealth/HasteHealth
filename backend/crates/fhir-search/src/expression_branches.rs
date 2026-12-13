//! Prunes a shared search parameter's union expression to the branches that
//! can select from one resource type.
//!
//! A system parameter shared by many types is one union with a branch per type
//! (`Condition.code | Observation.code | ...`). A branch rooted at another type
//! always selects nothing, but evaluating it still costs, so indexing drops it.

use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, PoisonError, RwLock},
};

use haste_fhir_model::{AnyResourceType, FHIRRelease};

/// What [`for_resource_type`] answered for a system parameter's expression, by
/// resource type and then by expression, for each release.
///
/// System parameters are compiled in, so this holds a fixed number of entries
/// and none is ever dropped. A project's own expression is text from a request
/// and must not be put here.
type Pruned = HashMap<String, HashMap<String, Option<Arc<str>>>>;

static SYSTEM: [LazyLock<RwLock<Pruned>>; FHIRRelease::ALL.len()] =
    [const { LazyLock::new(RwLock::default) }; FHIRRelease::ALL.len()];

/// [`for_resource_type`] for a system parameter's expression. The expression
/// is split the first time it is asked about for a resource type, and answered
/// from memory after that.
pub(crate) fn for_system_parameter(
    release: FHIRRelease,
    expression: &str,
    resource_type: &str,
) -> Option<Arc<str>> {
    let system = &SYSTEM[release as usize];
    let cached = system
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(resource_type)
        .and_then(|by_expression| by_expression.get(expression))
        .cloned();
    if let Some(pruned) = cached {
        return pruned;
    }

    // Two callers can prune one expression at the same time; both get the same
    // answer.
    let pruned: Option<Arc<str>> =
        for_resource_type(release, expression, resource_type).map(Arc::from);
    system
        .write()
        .unwrap_or_else(PoisonError::into_inner)
        .entry(resource_type.to_string())
        .or_default()
        .insert(expression.to_string(), pruned.clone());

    pruned
}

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
/// resource type of `release`. `Resource`, `DomainResource` and non-type roots
/// are kept.
fn applies_to(release: FHIRRelease, branch: &str, resource_type: &str) -> bool {
    let root = branch.trim_start_matches(|c: char| c == '(' || c.is_whitespace());
    let end = root
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(root.len());
    let root = &root[..end];

    root == resource_type || AnyResourceType::parse(release, root).is_err()
}

/// `expression` reduced to the branches that apply to `resource_type`, a type
/// of `release`, or `None` when none do (it selects nothing).
#[must_use]
pub fn for_resource_type(
    release: FHIRRelease,
    expression: &str,
    resource_type: &str,
) -> Option<String> {
    let branches = union_branches(expression);
    let kept: Vec<&str> = branches
        .iter()
        .copied()
        .filter(|branch| applies_to(release, branch, resource_type))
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
            for_resource_type(FHIRRelease::R4, expr, "Observation").as_deref(),
            Some(expr)
        );
    }

    #[test]
    fn all_branches_kept_is_unchanged() {
        let expr = "Observation.code | Observation.value.as(CodeableConcept)";
        assert_eq!(
            for_resource_type(FHIRRelease::R4, expr, "Observation").as_deref(),
            Some(expr)
        );
    }

    /// A branch rooted at a type only another release has is rooted at no
    /// resource type, so it is kept as a non-type root is.
    #[test]
    fn a_root_is_a_resource_type_of_the_release() {
        let expr = "DeviceAssociation.subject | Observation.subject";
        assert_eq!(
            for_resource_type(FHIRRelease::R5, expr, "Observation").as_deref(),
            Some("(Observation.subject).distinct()")
        );
        assert_eq!(
            for_resource_type(FHIRRelease::R4, expr, "Observation").as_deref(),
            Some(expr)
        );
    }

    #[test]
    fn all_foreign_branches_select_nothing() {
        assert_eq!(
            for_resource_type(
                FHIRRelease::R4,
                "Condition.code | Procedure.code",
                "Observation"
            ),
            None
        );
    }

    #[test]
    fn one_kept_branch_is_distinct() {
        assert_eq!(
            for_resource_type(
                FHIRRelease::R4,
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
                FHIRRelease::R4,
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
            for_resource_type(FHIRRelease::R4, expr, "Observation").as_deref(),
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
                FHIRRelease::R4,
                "(Condition.onset as dateTime) | (Observation.value as dateTime)",
                "Observation"
            )
            .as_deref(),
            Some("((Observation.value as dateTime)).distinct()")
        );
    }

    #[test]
    fn system_parameter_is_pruned_once() {
        // An expression no other test asks about, so the first call here prunes it.
        let expr = "Condition.note | Observation.note | Procedure.note";

        let first = for_system_parameter(FHIRRelease::R4, expr, "Observation");
        assert_eq!(
            first.as_deref(),
            for_resource_type(FHIRRelease::R4, expr, "Observation").as_deref()
        );
        let second = for_system_parameter(FHIRRelease::R4, expr, "Observation");
        assert!(Arc::ptr_eq(
            first.as_ref().unwrap(),
            second.as_ref().unwrap()
        ));

        // Each resource type has its own answer, including "selects nothing".
        assert_eq!(
            for_system_parameter(FHIRRelease::R4, expr, "Procedure").as_deref(),
            Some("(Procedure.note).distinct()")
        );
        assert_eq!(for_system_parameter(FHIRRelease::R4, expr, "Patient"), None);
        assert_eq!(for_system_parameter(FHIRRelease::R4, expr, "Patient"), None);
    }

    #[test]
    fn resource_rooted_branches_are_kept() {
        let expr = "Resource.meta.tag | DomainResource.text | Condition.code";
        assert_eq!(
            for_resource_type(FHIRRelease::R4, expr, "Observation").as_deref(),
            Some("Resource.meta.tag | DomainResource.text")
        );
    }
}
