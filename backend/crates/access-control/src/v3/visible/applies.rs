//! Whether a rule applies, for the rows of one type a request returns.
//!
//! A rule applies to a request when its target and condition hold, and those of every
//! rule it is nested in. A request that returns rows of a type it is not a request for
//! (an operation, or a search or a history across types) also stands for the search of
//! every row of that type ([`search_of`](crate::request_reflection::search_of)). A rule
//! then applies to the type's rows when it applies to the request or to that search,
//! each read whole: never by one rule's target holding for the one and a nested rule's
//! for the other.
//!
//! Both are followed in the one walk of a policy's rules ([`AppliesTo`]), and a target or
//! a condition is read once where it can say only one thing: when the rule can still
//! apply to one of the two alone, or when it does not read `%request`.

use super::super::{Cx, Environment, Gate, PolicyPrincipal, RulePath, gate};
use super::mentions;
use crate::request_reflection::RequestReflection;
use haste_fhir_model::{
    AnyResourceType,
    shared::generated::resources::{AccessPolicyV3, AccessPolicyV3Rule},
};
use std::sync::OnceLock;

/// Whether a rule applies to a request.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Applies {
    Yes,
    No,
    /// A target or a condition failed.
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
}

/// Whether a rule applies to the request, and to the search of the type the request
/// stands for.
#[derive(Clone, Copy)]
pub(super) struct AppliesTo {
    /// The request as it was made.
    actual_request: Applies,
    /// The search of the type it stands for: a request made up for the rule to be read
    /// for, never run.
    implied_search: Applies,
}

impl AppliesTo {
    /// Whether the rule applies to one of the two.
    pub(super) fn either(self) -> Applies {
        match (self.actual_request, self.implied_search) {
            (Applies::Yes, _) | (_, Applies::Yes) => Applies::Yes,
            (Applies::No, Applies::No) => Applies::No,
            _ => Applies::Unknown,
        }
    }
}

/// The request and the search of the type it stands for, as one policy's rules see
/// them. Each is made when a target or a condition is first read for it: constraints
/// mostly have none.
pub(super) struct Requests<'e> {
    environment: &'e Environment<'e>,
    pub(super) policy: &'e AccessPolicyV3,
    principal: &'e PolicyPrincipal,
    resource_type: AnyResourceType,
    /// The search, which the walk's caller keeps: what is read for it borrows it.
    implied_search: &'e OnceLock<RequestReflection>,
    as_actual_request: OnceLock<Cx<'e>>,
    as_implied_search: OnceLock<Cx<'e>>,
}

impl<'e> Requests<'e> {
    pub(super) fn new(
        environment: &'e Environment<'e>,
        implied_search: &'e OnceLock<RequestReflection>,
        policy: &'e AccessPolicyV3,
        principal: &'e PolicyPrincipal,
        resource_type: AnyResourceType,
    ) -> Self {
        Requests {
            environment,
            policy,
            principal,
            resource_type,
            implied_search,
            as_actual_request: OnceLock::new(),
            as_implied_search: OnceLock::new(),
        }
    }

    /// Whether a rule nested in no other applies, before its own target and condition
    /// are read: to the request, and to the search unless the request is one for the
    /// type, which stands for no other.
    pub(super) fn at_the_top(&self) -> AppliesTo {
        let for_the_type = self.environment.request.resource_type() == Some(self.resource_type);
        AppliesTo {
            actual_request: Applies::Yes,
            implied_search: if for_the_type {
                Applies::No
            } else {
                Applies::Yes
            },
        }
    }

    /// What the policy's rules see when they are read for the request.
    fn as_actual_request(&self) -> &Cx<'e> {
        self.as_actual_request
            .get_or_init(|| Cx::new(self.environment, self.policy, self.principal))
    }

    /// What they see when they are read for the search: all but `%request` is the
    /// request's.
    fn as_implied_search(&self) -> &Cx<'e> {
        self.as_implied_search.get_or_init(|| {
            let request = self
                .implied_search
                .get_or_init(|| self.environment.request.search_of(self.resource_type));
            let environment = Environment {
                request,
                ..*self.environment
            };
            Cx::new(&environment, self.policy, self.principal)
        })
    }

    /// Whether `rule` applies, `nested_in` being whether the rule it is nested in does.
    pub(super) async fn applies(
        &self,
        rule: &AccessPolicyV3Rule,
        path: &RulePath<'_>,
        nested_in: AppliesTo,
    ) -> AppliesTo {
        if rule.target.is_none() && rule.condition.is_none() {
            return nested_in;
        }
        let AppliesTo {
            actual_request,
            implied_search,
        } = nested_in;
        match (actual_request, implied_search) {
            // It can still apply to one of the two alone, and is read for that one.
            (_, Applies::No) => AppliesTo {
                actual_request: actual_request
                    .and(&gate(self.as_actual_request(), rule, path).await),
                implied_search,
            },
            (Applies::No, _) => AppliesTo {
                actual_request,
                implied_search: implied_search
                    .and(&gate(self.as_implied_search(), rule, path).await),
            },
            // What does not read the request says the same of both.
            _ if !may_read_request(rule) => {
                let gate = gate(self.as_actual_request(), rule, path).await;
                AppliesTo {
                    actual_request: actual_request.and(&gate),
                    implied_search: implied_search.and(&gate),
                }
            }
            // It is read first for the one it is likelier written for: a rule that names
            // a type, for the search of the type. Where it applies to that one and
            // nothing nested in it reads the request, the other can add nothing and is
            // not read.
            _ if names_a_type(rule) => {
                let implied_search =
                    implied_search.and(&gate(self.as_implied_search(), rule, path).await);
                let actual_request = if implied_search == Applies::Yes && self.alike_below(rule) {
                    Applies::No
                } else {
                    actual_request.and(&gate(self.as_actual_request(), rule, path).await)
                };
                AppliesTo {
                    actual_request,
                    implied_search,
                }
            }
            _ => {
                let actual_request =
                    actual_request.and(&gate(self.as_actual_request(), rule, path).await);
                let implied_search = if actual_request == Applies::Yes && self.alike_below(rule) {
                    Applies::No
                } else {
                    implied_search.and(&gate(self.as_implied_search(), rule, path).await)
                };
                AppliesTo {
                    actual_request,
                    implied_search,
                }
            }
        }
    }

    /// Whether every rule nested in `rule` that the walk reads says the same of the
    /// request and of the search: none may read `%request`.
    fn alike_below(&self, rule: &AccessPolicyV3Rule) -> bool {
        !any_may_read_request(
            rule.rule.as_deref().unwrap_or_default(),
            self.resource_type.as_ref(),
        )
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
