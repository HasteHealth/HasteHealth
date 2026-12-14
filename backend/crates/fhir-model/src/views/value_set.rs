use crate::Resource;
use crate::r4::generated::resources as r4;

/// What is read of a `ValueSet`, of any release: the rules that say which
/// codes it holds.
///
/// Each release's `ValueSet` is one, and [`Resource::as_value_set`] answers
/// with it.
pub trait ValueSetView: Send + Sync {
    /// The rules of `compose`, or `None` when the value set has none.
    fn compose(&self) -> Option<ComposeView<'_>>;
}

/// The codes a value set includes, less the ones it excludes.
#[derive(Debug)]
pub struct ComposeView<'a> {
    pub include: Vec<ComposeRuleView<'a>>,
    pub exclude: Vec<ComposeRuleView<'a>>,
}

/// One `include` or `exclude` of a value set.
#[derive(Debug)]
pub struct ComposeRuleView<'a> {
    pub system: Option<&'a str>,
    /// The value sets it takes codes from, by canonical.
    pub value_sets: Vec<&'a str>,
    /// Whether it selects codes of its system by a filter.
    pub has_filter: bool,
    /// The codes it lists, or `None` when it lists none: every code of its
    /// system then.
    pub codes: Option<Vec<&'a str>>,
}

impl Resource {
    /// This resource read as a `ValueSet`, or `None` if it is another type.
    #[must_use]
    pub fn as_value_set(&self) -> Option<&dyn ValueSetView> {
        match self {
            Resource::R4(r4::Resource::ValueSet(value_set)) => Some(value_set),
            Resource::R4(_) => None,
        }
    }
}

fn rule(rule: &r4::ValueSetComposeInclude) -> ComposeRuleView<'_> {
    ComposeRuleView {
        system: rule.system.as_ref().and_then(|s| s.value.as_deref()),
        value_sets: rule
            .valueSet
            .iter()
            .flatten()
            .filter_map(|url| url.value.as_deref())
            .collect(),
        has_filter: rule.filter.is_some(),
        codes: rule.concept.as_ref().map(|concepts| {
            concepts
                .iter()
                .filter_map(|concept| concept.code.value.as_deref())
                .collect()
        }),
    }
}

impl ValueSetView for r4::ValueSet {
    fn compose(&self) -> Option<ComposeView<'_>> {
        self.compose.as_ref().map(|compose| ComposeView {
            include: compose.include.iter().map(rule).collect(),
            exclude: compose.exclude.iter().flatten().map(rule).collect(),
        })
    }
}
