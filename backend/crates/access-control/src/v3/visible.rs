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
//! A request also returns rows of types it is not a request for: what a search includes,
//! and what an operation or a request across types reads. For those it stands for a
//! search of the type as well ([`RequestReflection::search_of`]), and a constraint rule
//! applies when it applies to either. So a rule written for requests on a type holds that
//! type's rows whichever request returns them.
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
    // The search of the type the request stands for, made when a rule is first read for
    // it.
    let search = OnceLock::new();

    let mut permit = Some(Vec::new());
    let mut deny = Vec::new();
    for policy in policies.iter().copied().chain(others) {
        let grants = granting.iter().any(|granter| ptr::eq(*granter, policy));
        let found = constrained(environment, &search, policy, resource_type, grants).await;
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

/// Whether a constraint rule of `policies` names `resource_type`. When none does, the
/// type is not narrowed for anyone they grant.
pub fn constrains<'p>(
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
    resource_type: AnyResourceType,
) -> bool {
    let resource_type = resource_type.as_ref();
    policies.into_iter().any(|policy| {
        policy
            .rule
            .iter()
            .flatten()
            .any(|rule| mentions(rule, resource_type))
    })
}

/// What one policy's applicable constraint rules say of `resource_type`.
struct Found {
    /// What its permit constraints reach; `None` when none applies, so the policy
    /// narrows nothing.
    permit: Option<Vec<Branch>>,
    deny: Vec<Branch>,
}

/// What `policy`'s constraint rules that apply say of `resource_type`. Its permit
/// constraints are read only when it `grants` the search. `search` keeps the search of
/// the type the request stands for.
async fn constrained(
    environment: &Environment<'_>,
    search: &OnceLock<RequestReflection>,
    policy: &AccessPolicyV3,
    resource_type: AnyResourceType,
    grants: bool,
) -> Found {
    let rules = policy.rule.as_deref().unwrap_or_default();
    // Most policies have no constraint on the type: nothing is evaluated for them.
    if !rules
        .iter()
        .any(|rule| mentions(rule, resource_type.as_ref()))
    {
        return Found {
            permit: None,
            deny: Vec::new(),
        };
    }

    let principal = PolicyPrincipal::of(environment.principal, policy);
    let walk = Walk {
        environment: *environment,
        policy,
        principal: &principal,
        substitution: config(None, &principal),
        resource_type,
        grants,
        search,
        as_request: OnceLock::new(),
        as_search: OnceLock::new(),
    };
    // A request for the type stands for no other.
    let for_the_type = environment.request.resource_type() == Some(resource_type);
    let applies = AppliesTo {
        request: Applies::Yes,
        search: if for_the_type {
            Applies::No
        } else {
            Applies::Yes
        },
    };
    let mut reached = Reached::default();
    walk.rules(rules, None, applies, &mut reached).await;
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

/// Whether a rule applies to a request: its target and condition hold, and those of
/// every rule it is nested in.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Applies {
    Yes,
    No,
    /// One of them failed.
    Unknown,
}

impl Applies {
    /// Whether a rule applies whose own target and condition say `gate`, this being
    /// whether the rule it is nested in does.
    fn and(self, gate: &Gate) -> Self {
        match (self, gate) {
            (Applies::No, _) | (_, Gate::Closed(_)) => Applies::No,
            (Applies::Yes, Gate::Open) => Applies::Yes,
            (Applies::Unknown, Gate::Open) | (_, Gate::Unknown(_)) => Applies::Unknown,
        }
    }

    /// Whether a rule applies to one of two requests, given whether it does to each.
    fn or(self, other: Self) -> Self {
        match (self, other) {
            (Applies::Yes, _) | (_, Applies::Yes) => Applies::Yes,
            (Applies::No, Applies::No) => Applies::No,
            _ => Applies::Unknown,
        }
    }
}

/// Whether a rule applies to the request, and to the search of the type the request
/// stands for: `No` for a request that is one for the type.
#[derive(Clone, Copy)]
struct AppliesTo {
    request: Applies,
    search: Applies,
}

/// One policy's walk over its rules, for the rows of one type.
struct Walk<'e> {
    environment: Environment<'e>,
    policy: &'e AccessPolicyV3,
    principal: &'e PolicyPrincipal,
    /// `%principal` and its attributes, without `%request`: what a constraint's search
    /// reads.
    substitution: Arc<Config<'e>>,
    resource_type: AnyResourceType,
    grants: bool,
    /// The search of the type the request stands for, kept for every policy.
    search: &'e OnceLock<RequestReflection>,
    /// What the rules see of the request, and of that search: each made when a target
    /// or a condition is first read for it, which constraints mostly have none of.
    as_request: OnceLock<Cx<'e>>,
    as_search: OnceLock<Cx<'e>>,
}

/// What a walk has found so far.
#[derive(Default)]
struct Reached {
    /// Whether a permit constraint for the type applies, or may.
    narrows: bool,
    permit: Vec<Branch>,
    deny: Vec<Branch>,
}

impl<'e> Walk<'e> {
    fn as_request(&self) -> &Cx<'e> {
        self.as_request
            .get_or_init(|| Cx::new(self.environment, self.policy, self.principal))
    }

    fn as_search(&self) -> &Cx<'e> {
        self.as_search.get_or_init(|| {
            let request = self
                .search
                .get_or_init(|| self.environment.request.search_of(self.resource_type));
            let environment = Environment {
                request,
                ..self.environment
            };
            Cx::new(environment, self.policy, self.principal)
        })
    }

    /// Gathers the constraints for the type among `rules`, those that apply; `nested_in`
    /// is whether the rule they are nested in does.
    fn rules<'a>(
        &'a self,
        rules: &'a [AccessPolicyV3Rule],
        parent: Option<&'a RulePath<'a>>,
        nested_in: AppliesTo,
        reached: &'a mut Reached,
    ) -> Pin<Box<dyn Future<Output = ()> + Send + 'a>> {
        Box::pin(async move {
            for (index, rule) in rules.iter().enumerate() {
                if !mentions(rule, self.resource_type.as_ref()) {
                    continue;
                }
                let path = RulePath { parent, index };
                let applies = self.applies(rule, &path, nested_in).await;
                let uncertain = match applies.request.or(applies.search) {
                    Applies::No => continue,
                    Applies::Yes => false,
                    Applies::Unknown => true,
                };
                if rule.kind == Accesspolicyv3rulekind::constraint() {
                    self.constraint(rule, &path, uncertain, reached).await;
                }
                self.rules(
                    rule.rule.as_deref().unwrap_or_default(),
                    Some(&path),
                    applies,
                    reached,
                )
                .await;
            }
        })
    }

    /// Whether `rule` applies, `nested_in` being whether the rule it is nested in does.
    /// Its target and condition are read for the request and for the search each only
    /// where the two can differ and both are needed.
    async fn applies(
        &self,
        rule: &AccessPolicyV3Rule,
        path: &RulePath<'_>,
        nested_in: AppliesTo,
    ) -> AppliesTo {
        if rule.target.is_none() && rule.condition.is_none() {
            return nested_in;
        }
        match nested_in {
            AppliesTo {
                search: Applies::No,
                request,
            } => AppliesTo {
                request: request.and(&gate(self.as_request(), rule, path).await),
                search: Applies::No,
            },
            AppliesTo {
                request: Applies::No,
                search,
            } => AppliesTo {
                request: Applies::No,
                search: search.and(&gate(self.as_search(), rule, path).await),
            },
            // What does not read the request says the same of both.
            AppliesTo { request, search } if !may_read_request(rule) => {
                let gate = gate(self.as_request(), rule, path).await;
                AppliesTo {
                    request: request.and(&gate),
                    search: search.and(&gate),
                }
            }
            // It is read first for the one it is likelier written for: a rule that names
            // a type, for requests on that type. Where it applies to that one and nothing
            // nested in it reads the request, the other can add nothing and is not read.
            AppliesTo { request, search } => {
                let nested = rule.rule.as_deref().unwrap_or_default();
                let alike_below = || !any_may_read_request(nested, self.resource_type.as_ref());
                if names_a_type(rule) {
                    let search = search.and(&gate(self.as_search(), rule, path).await);
                    let request = if search == Applies::Yes && alike_below() {
                        Applies::No
                    } else {
                        request.and(&gate(self.as_request(), rule, path).await)
                    };
                    AppliesTo { request, search }
                } else {
                    let request = request.and(&gate(self.as_request(), rule, path).await);
                    let search = if request == Applies::Yes && alike_below() {
                        Applies::No
                    } else {
                        search.and(&gate(self.as_search(), rule, path).await)
                    };
                    AppliesTo { request, search }
                }
            }
        }
    }

    /// The branches of `rule`, a constraint that applies, for the type.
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
        let resource_type = self.resource_type.as_ref();
        let searches = rule
            .data
            .iter()
            .flatten()
            .filter(|data| data.resourceType.value.as_deref() == Some(resource_type))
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
                        policy = self.policy.id.as_deref().unwrap_or_default(),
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

/// Whether a rule among `rules`, or nested in one, that constrains `resource_type` or
/// holds a rule that does may read `%request` ([`may_read_request`]).
fn any_may_read_request(rules: &[AccessPolicyV3Rule], resource_type: &str) -> bool {
    rules.iter().any(|rule| {
        mentions(rule, resource_type)
            && (may_read_request(rule)
                || any_may_read_request(rule.rule.as_deref().unwrap_or_default(), resource_type))
    })
}

/// Whether `rule`'s target or condition may read `%request`: it names it, or holds an
/// escape, which can spell a name. One that does not says the same of every request.
fn may_read_request(rule: &AccessPolicyV3Rule) -> bool {
    expressions(rule).any(|expression| expression.contains("request") || expression.contains('\\'))
}

/// Whether `rule`'s target or condition names the request's resource type. Only which
/// of the two it is read for first follows from this.
fn names_a_type(rule: &AccessPolicyV3Rule) -> bool {
    expressions(rule).any(|expression| expression.contains("resource_type"))
}

/// `rule`'s target and condition, as written.
fn expressions(rule: &AccessPolicyV3Rule) -> impl Iterator<Item = &str> {
    let target = rule.target.as_ref().map(|target| &target.expression);
    let condition = rule
        .condition
        .as_ref()
        .map(|condition| &condition.expression);
    target
        .into_iter()
        .chain(condition)
        .filter_map(|expression| expression.value.as_deref())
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
