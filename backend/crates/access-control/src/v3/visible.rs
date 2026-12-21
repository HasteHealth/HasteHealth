//! What a search may return: the rows of one resource type that a principal's
//! constraint rules leave visible, as a predicate the search backend can plan.
//!
//! A constraint rule applies to a request when its target, and the target and condition
//! of every rule it is nested in, hold. Each of its `data` entries for the searched type
//! is a branch, its search with the principal's values substituted
//! ([`substitute_search`](super::substitute_search)). Then:
//!
//! - each policy that grants the search makes visible what its applicable permit
//!   constraints for the type reach, or every row when it has none;
//! - the applicable deny constraints of every policy hide what they reach, whether their
//!   policy grants the search or not, so deny-overrides holds for rows as for requests.
//!
//! A policy that only adds permits never hides what another grants. Where a constraint
//! cannot be read, the result errs towards hiding: a permit constraint whose target fails
//! or whose search cannot be substituted narrows its policy and reaches nothing, a deny
//! constraint whose target fails applies, and one whose search cannot be substituted hides
//! every row.
//!
//! Nothing here is kept between requests. What it is built from is: the policies'
//! current versions and the principal-scope attribute values, for as long as the server
//! keeps them. Building it again is substitution over those values.

use super::{
    Cx, Environment, Gate, PolicyPrincipal, RulePath, attributes::substitute, config, gate,
};
use crate::request_reflection::RequestReflection;
use haste_fhir_client::url::{Parameter, ParsedParameter, ParsedParameters};
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhir_model::{
    shared::generated::resources::{AccessPolicyV3, AccessPolicyV3Rule},
    terminology::{Accesspolicyv3rulekind, Accesspolicyv3ruletype},
};
use haste_fhirpath::Config;
use std::{
    future::Future,
    pin::Pin,
    ptr,
    sync::{Arc, OnceLock},
};

/// Parameters a row matches every one of. With none it matches every row.
pub type Branch = Vec<Parameter>;

/// The rows of one resource type a search may return: those that match a [`permit`]
/// branch and no [`deny`] branch.
///
/// Normalized: each branch's parameters and values are sorted and free of repeats, no
/// branch is implied by another on its side, no permit branch lies within a deny
/// branch, and a side that reaches every row says so plainly.
///
/// [`permit`]: Visible::permit
/// [`deny`]: Visible::deny
#[derive(Clone, Debug)]
pub struct Visible {
    /// Branches a visible row matches at least one of; `None` when every row may be.
    pub permit: Option<Vec<Branch>>,
    /// Branches no visible row matches.
    pub deny: Vec<Branch>,
}

impl Visible {
    /// Every row.
    #[must_use]
    pub fn everything() -> Self {
        Visible {
            permit: None,
            deny: Vec::new(),
        }
    }

    /// No row.
    #[must_use]
    pub fn nothing() -> Self {
        Visible {
            permit: Some(Vec::new()),
            deny: Vec::new(),
        }
    }

    #[must_use]
    pub fn is_everything(&self) -> bool {
        self.permit.is_none() && self.deny.is_empty()
    }

    #[must_use]
    pub fn is_nothing(&self) -> bool {
        self.permit.as_ref().is_some_and(Vec::is_empty)
    }

    /// The rows `permit` reaches, `None` being every row, less those `deny` reaches,
    /// normalized.
    #[must_use]
    pub fn new(permit: Option<Vec<Branch>>, deny: Vec<Branch>) -> Self {
        let deny = union(deny);
        if deny.iter().any(Vec::is_empty) {
            return Visible::nothing();
        }
        let permit = permit
            .map(union)
            .filter(|branches| !branches.iter().any(Vec::is_empty));
        match permit {
            None => Visible { permit, deny },
            Some(branches) => {
                let branches: Vec<Branch> = branches
                    .into_iter()
                    .filter(|branch| !deny.iter().any(|denied| within(branch, denied)))
                    .collect();
                if branches.is_empty() {
                    Visible::nothing()
                } else {
                    Visible {
                        permit: Some(branches),
                        deny,
                    }
                }
            }
        }
    }
}

/// The rows of `resource_type` a search may return, for the principal and request in
/// `environment`: what the policies in `granting`, those that grant the search, make
/// visible, less what the constraint rules of `policies` and `granting` hide. See the
/// module documentation.
///
/// A request returns rows of a type it is not a request for (what a search includes,
/// say), and for those it also stands for a search of that type
/// ([`RequestReflection::search_of`]): a constraint applies when its gates hold for
/// either, so a rule written for requests on the type holds the rows another request
/// brings along too.
pub async fn visible<'p>(
    environment: &Environment<'_>,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
    granting: &[&'p AccessPolicyV3],
    resource_type: AnyResourceType,
) -> Visible {
    let policies: Vec<&AccessPolicyV3> = policies.into_iter().collect();
    let others = granting
        .iter()
        .copied()
        .filter(|policy| !policies.iter().any(|known| ptr::eq(*known, *policy)));
    // The search of the type the request stands for, worked out when a policy first
    // needs it.
    let as_search = OnceLock::new();

    let mut permit = Some(Vec::new());
    let mut deny = Vec::new();
    for policy in policies.iter().copied().chain(others) {
        let grants = granting.iter().any(|granter| ptr::eq(*granter, policy));
        let found = constrained(environment, &as_search, policy, resource_type, grants).await;
        deny.extend(found.deny);
        if grants {
            permit = match (permit, found.permit) {
                (Some(mut reached), Some(branches)) => {
                    reached.extend(branches);
                    Some(reached)
                }
                _ => None,
            };
        }
    }
    Visible::new(permit, deny)
}

/// The resource types of `release` the constraint rules of `policies` name, each once,
/// in the order they are first named. A type none names is not narrowed for anyone they
/// grant.
pub fn constrained_types<'p>(
    release: FHIRRelease,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
) -> Vec<AnyResourceType> {
    fn named(release: FHIRRelease, rules: &[AccessPolicyV3Rule], types: &mut Vec<AnyResourceType>) {
        for rule in rules {
            if rule.kind == Accesspolicyv3rulekind::constraint() {
                let codes = rule
                    .data
                    .iter()
                    .flatten()
                    .filter_map(|data| data.resourceType.value.as_deref())
                    .filter_map(|code| AnyResourceType::parse(release, code).ok());
                for resource_type in codes {
                    if !types.contains(&resource_type) {
                        types.push(resource_type);
                    }
                }
            }
            named(release, rule.rule.as_deref().unwrap_or_default(), types);
        }
    }
    let mut types = Vec::new();
    for policy in policies {
        named(
            release,
            policy.rule.as_deref().unwrap_or_default(),
            &mut types,
        );
    }
    types
}

/// What one policy's applicable constraint rules say of `resource_type`.
struct Found {
    /// What its permit constraints reach; `None` when none applies, so the policy
    /// narrows nothing.
    permit: Option<Vec<Branch>>,
    deny: Vec<Branch>,
}

/// What `policy`'s constraint rules reaching the request say of `resource_type`. Its
/// permit constraints are read only when it `grants` the search. `as_search` is the
/// search of the type the request stands for, once a policy has needed it.
async fn constrained(
    environment: &Environment<'_>,
    as_search: &OnceLock<Option<RequestReflection>>,
    policy: &AccessPolicyV3,
    resource_type: AnyResourceType,
    grants: bool,
) -> Found {
    let type_name = resource_type.as_ref();
    let rules = policy.rule.as_deref().unwrap_or_default();
    // Most policies have no constraint on the type: nothing is evaluated for them.
    if !rules.iter().any(|rule| mentions(rule, type_name)) {
        return Found {
            permit: None,
            deny: Vec::new(),
        };
    }

    let principal = PolicyPrincipal::of(environment.principal, policy);
    let substitution = config(None, &principal);
    let mut reached = Reached::default();
    let walk = Walk {
        cx: Cx::new(environment, policy, &principal),
        principal: &principal,
        substitution: substitution.clone(),
        resource_type: type_name,
        grants,
    };
    walk.rules(rules, None, false, &mut reached).await;

    // A rule the request did not reach may be one for requests on the type itself, which
    // the rows are held to as well when the request is not for the type. Where it
    // reached every rule there is nothing more to find, and the search is not made.
    if reached.unreached
        && let Some(request) =
            as_search.get_or_init(|| environment.request.search_of(resource_type))
    {
        let environment = Environment {
            request,
            principal: environment.principal,
            request_attributes: environment.request_attributes,
        };
        let walk = Walk {
            cx: Cx::new(&environment, policy, &principal),
            principal: &principal,
            substitution,
            resource_type: type_name,
            grants,
        };
        walk.rules(rules, None, false, &mut reached).await;
    }
    Found {
        permit: reached.narrows.then_some(reached.permit),
        deny: reached.deny,
    }
}

/// Whether `rule`, or a rule nested in it, constrains `resource_type`.
fn mentions(rule: &AccessPolicyV3Rule, resource_type: &str) -> bool {
    (rule.kind == Accesspolicyv3rulekind::constraint()
        && rule
            .data
            .iter()
            .flatten()
            .any(|data| data.resourceType.value.as_deref() == Some(resource_type)))
        || rule
            .rule
            .iter()
            .flatten()
            .any(|nested| mentions(nested, resource_type))
}

/// One policy's walk over its rules.
struct Walk<'e> {
    cx: Cx<'e>,
    principal: &'e PolicyPrincipal,
    /// `%principal` and its attributes, without `%request`: what a constraint's search
    /// reads.
    substitution: Arc<Config<'e>>,
    resource_type: &'e str,
    grants: bool,
}

/// What a walk has found so far.
#[derive(Default)]
struct Reached {
    /// Whether the request did not reach, or may not have reached, a rule that holds a
    /// constraint for the type.
    unreached: bool,
    /// Whether a permit constraint for the type applies, or may.
    narrows: bool,
    permit: Vec<Branch>,
    deny: Vec<Branch>,
}

impl Walk<'_> {
    /// Gathers the constraints for the type among `rules`, which the request reaches when
    /// their gates hold; `uncertain` when whether it reaches them is unknown.
    fn rules<'a>(
        &'a self,
        rules: &'a [AccessPolicyV3Rule],
        parent: Option<&'a RulePath<'a>>,
        uncertain: bool,
        reached: &'a mut Reached,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            for (index, rule) in rules.iter().enumerate() {
                if !mentions(rule, self.resource_type) {
                    continue;
                }
                let path = RulePath { parent, index };
                let uncertain = match gate(&self.cx, rule, &path).await {
                    Gate::Closed(_) => {
                        reached.unreached = true;
                        continue;
                    }
                    Gate::Open => uncertain,
                    Gate::Unknown(_) => {
                        reached.unreached = true;
                        true
                    }
                };
                if rule.kind == Accesspolicyv3rulekind::constraint() {
                    self.constraint(rule, &path, uncertain, reached).await;
                }
                self.rules(
                    rule.rule.as_deref().unwrap_or_default(),
                    Some(&path),
                    uncertain,
                    reached,
                )
                .await;
            }
        })
    }

    /// The branches of `rule`, a constraint the request reaches, for the type.
    async fn constraint(
        &self,
        rule: &AccessPolicyV3Rule,
        path: &RulePath<'_>,
        uncertain: bool,
        reached: &mut Reached,
    ) {
        let permit = rule.type_ == Accesspolicyv3ruletype::permit();
        if permit && !self.grants {
            return;
        }
        let searches = rule
            .data
            .iter()
            .flatten()
            .filter(|data| data.resourceType.value.as_deref() == Some(self.resource_type))
            .map(|data| data.search.value.as_deref().unwrap_or_default());
        for search in searches {
            if permit {
                reached.narrows = true;
                // Whether it applies is unknown: it reaches nothing.
                if uncertain {
                    continue;
                }
            }
            match self.branch(search).await {
                Ok(Some(branch)) if permit => reached.permit.push(branch),
                Ok(Some(branch)) => reached.deny.push(branch),
                // A parameter without a value matches nothing.
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(
                        policy = self.cx.policy,
                        rule = %path,
                        search,
                        %error,
                        "AccessPolicyV3 constraint cannot be read for this principal"
                    );
                    if !permit {
                        reached.deny.push(Vec::new());
                    }
                }
            }
        }
    }

    /// `search` with the principal's values substituted, as a branch; `None` when a
    /// parameter is left without a value.
    async fn branch(&self, search: &str) -> Result<Option<Branch>, String> {
        let parameters = substitute(search, self.principal, &self.substitution).await?;
        parameters.map(resource_parameters).transpose()
    }
}

/// `parameters`, each a resource parameter; a stored policy's constraints are checked to
/// have no other kind.
fn resource_parameters(parameters: ParsedParameters) -> Result<Branch, String> {
    parameters
        .owned_parameters()
        .into_iter()
        .map(|parameter| match parameter {
            ParsedParameter::Resource(parameter) => Ok(parameter),
            ParsedParameter::Result(parameter) => Err(format!(
                "'{}' shapes a result rather than narrowing which resources match",
                parameter.name
            )),
        })
        .collect()
}

/// Whether two parameters are about the same thing: name, modifier and chain.
fn same_key(left: &Parameter, right: &Parameter) -> bool {
    left.name == right.name && left.modifier == right.modifier && left.chains == right.chains
}

fn key_order(left: &Parameter, right: &Parameter) -> std::cmp::Ordering {
    let chain = |parameter: &Parameter| {
        parameter
            .chains
            .iter()
            .map(|link| (link.name.clone(), link.modifier.clone()))
            .collect::<Vec<_>>()
    };
    left.name
        .cmp(&right.name)
        .then_with(|| left.modifier.cmp(&right.modifier))
        .then_with(|| chain(left).cmp(&chain(right)))
}

/// Whether every row `left` matches, `right` matches: of each parameter of `right`,
/// `left` holds one with the same key and values among its values. A parameter's values
/// are alternatives without a modifier; with one (`:not`, say) they are compared whole.
fn implies(left: &Parameter, right: &Parameter) -> bool {
    same_key(left, right)
        && if left.modifier.is_none() {
            left.value.iter().all(|value| right.value.contains(value))
        } else {
            left.value == right.value
        }
}

/// Whether every row `branch` matches, `wider` matches too.
fn within(branch: &Branch, wider: &Branch) -> bool {
    wider
        .iter()
        .all(|needed| branch.iter().any(|held| implies(held, needed)))
}

/// `branch` with its parameters in order, each parameter's values sorted and unique, and
/// no parameter another one implies.
fn normalize(mut branch: Branch) -> Branch {
    for parameter in &mut branch {
        parameter.value.sort();
        parameter.value.dedup();
    }
    branch.sort_by(key_order);
    let mut kept: Branch = Vec::with_capacity(branch.len());
    for parameter in branch {
        if kept.iter().any(|held| implies(held, &parameter)) {
            continue;
        }
        kept.retain(|held| !implies(&parameter, held));
        kept.push(parameter);
    }
    kept
}

/// `branches`, each normalized, without one that another implies. A branch without
/// parameters, every row, makes the rest redundant.
fn union(branches: Vec<Branch>) -> Vec<Branch> {
    let mut kept: Vec<Branch> = Vec::with_capacity(branches.len());
    for branch in branches.into_iter().map(normalize) {
        if kept.iter().any(|wider| within(&branch, wider)) {
            continue;
        }
        kept.retain(|narrower| !within(narrower, &branch));
        kept.push(branch);
    }
    kept
}

#[cfg(test)]
mod tests;
