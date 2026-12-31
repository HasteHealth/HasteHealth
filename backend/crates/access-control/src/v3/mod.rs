//! Tri-state evaluation of `AccessPolicyV3`.
//!
//! A rule is permit, deny or not applicable; a rule whose expression fails is
//! indeterminate, which every combining algorithm counts as a deny. The policy's rules
//! combine under its algorithm and nested rules under their parent's, so a rule means
//! the same thing at any depth. The policies a principal's assignments reach combine
//! deny-overrides, whatever each one's own algorithm is ([`evaluate_set`]).
//!
//! Expressions see `%request` and `%principal`. In one policy's expressions
//! `%principal` also holds the principal-scope attributes that policy declares, each
//! a list readable as `%principal.<attributeId>` or `%<attributeId>`; they are looked
//! up once per principal ([`principal_attributes`]). A condition also sees the
//! request-scope attributes, `%target` among them, as `%<attributeId>`; they are looked
//! up for each request, before any rule ([`request_attributes()`]). A rule that reads an
//! attribute without a value is indeterminate.
//!
//! Constraint rules decide nothing. For a search they say which rows of its type it may
//! return ([`visible()`]): what the policies granting the search let it reach, less what
//! any policy's deny constraints hide.

mod attributes;
mod combining;
mod request_attributes;
#[cfg(test)]
mod tests;
mod visible;

use crate::request_reflection::RequestReflection;
use attributes::{PolicyValues, Reference};
use combining::{finish, step};
use haste_fhir_model::{
    conversion::downcast_bool,
    shared::generated::resources::{
        AccessPolicyV3, AccessPolicyV3Rule, AccessPolicyV3RuleObligation,
    },
    terminology::{
        Accesspolicyv3attributescope, Accesspolicyv3combining, Accesspolicyv3rulekind,
        Accesspolicyv3ruletype, BoundCode,
    },
};
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_fhirpath::{
    Config, ExternalConstantResolver, FHIRPathError, FPEngine, external_constants,
};
use haste_reflect::MetaValue;
use std::{
    any::Any,
    borrow::Cow,
    collections::HashMap,
    fmt,
    future::Future,
    ops::ControlFlow,
    pin::Pin,
    sync::{Arc, Mutex},
};

pub use crate::request_reflection::Channel;
pub use attributes::{
    AttributeQuery, AttributeValue, AttributeValues, Limits, principal_attributes,
    run_attribute_query, substitute_search,
};
pub use request_attributes::request_attributes;
pub use visible::{Branch, Visible, constrained_types, constrains, visible};

/// What a rule, or a whole policy, decides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Permit,
    Deny,
    /// No rule matched the request.
    NotApplicable,
    /// An expression failed. Counts as a deny.
    Indeterminate,
}

impl fmt::Display for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Decision::Permit => "permit",
            Decision::Deny => "deny",
            Decision::NotApplicable => "not-applicable",
            Decision::Indeterminate => "indeterminate",
        })
    }
}

/// The caller, as `%principal`.
#[derive(Clone, Debug, Default)]
pub struct Principal {
    /// The token's subject.
    pub user: String,
    /// `Practitioner/<id>`, when the caller's membership links a Practitioner.
    pub practitioner: Option<String>,
    /// The principal-scope attributes looked up for the caller
    /// ([`principal_attributes`]).
    pub attributes: AttributeValues,
}

/// `%principal` in one policy's expressions: the built-in fields, then the
/// principal-scope attributes that policy declares and that have a value.
#[derive(Debug)]
struct PolicyPrincipal {
    user: String,
    practitioner: Option<String>,
    attributes: PolicyValues,
}

impl PolicyPrincipal {
    fn of(principal: &Principal, policy: &AccessPolicyV3) -> Self {
        PolicyPrincipal {
            user: principal.user.clone(),
            practitioner: principal.practitioner.clone(),
            attributes: principal.attributes.of(policy).cloned().unwrap_or_default(),
        }
    }

    /// `%principal` with its built-in fields alone, as an attribute's own operation sees
    /// it.
    fn built_in(principal: &Principal) -> Self {
        PolicyPrincipal {
            user: principal.user.clone(),
            practitioner: principal.practitioner.clone(),
            attributes: PolicyValues::new(),
        }
    }
}

impl MetaValue for PolicyPrincipal {
    fn fields(&self) -> &'static [&'static str] {
        &["user", "practitioner"]
    }

    fn get_field<'a>(&'a self, field: &str) -> Option<&'a dyn MetaValue> {
        match field {
            "user" => Some(&self.user),
            "practitioner" => Some(&self.practitioner),
            attribute => self
                .attributes
                .get(attribute)
                .map(|value| value.as_ref() as &dyn MetaValue),
        }
    }

    fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
        None
    }

    fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
        None
    }

    fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
        None
    }

    fn flatten(&self) -> Vec<&dyn MetaValue> {
        vec![self]
    }

    fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
        out.push(self);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn fhir_type(&self) -> &'static str {
        "BackboneElement"
    }

    fn is_many(&self) -> bool {
        false
    }
}

/// What a policy's expressions can see: `%request`, `%principal` and the request-scope
/// attributes.
#[derive(Clone, Copy)]
pub struct Environment<'a> {
    pub request: &'a RequestReflection,
    pub principal: &'a Principal,
    /// The request-scope attributes looked up for `request` ([`request_attributes()`]).
    pub request_attributes: &'a AttributeValues,
}

/// A decision and, when it is a permit, the obligations of every rule that permitted.
pub type Evaluation<'p> = (Decision, Vec<&'p AccessPolicyV3RuleObligation>);

/// Evaluates one policy against the request in `environment`.
pub async fn evaluate<'p>(
    environment: &Environment<'_>,
    policy: &'p AccessPolicyV3,
) -> Evaluation<'p> {
    evaluate_with(environment, policy).await
}

/// What one rule did in an evaluation that is explained ([`evaluate_explained`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RuleStep {
    /// The rule's position in the policy: `rule[1].rule[0]`.
    pub path: String,
    pub decision: Decision,
    /// Why, when it is not the rule's own type that decided: its target or condition
    /// is false or failed, it is a constraint, or its nested rules decided.
    pub reason: Option<String>,
}

/// What an explained evaluation says besides the decision.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Explanation {
    /// Each rule that was evaluated, nested rules before their parent. A rule after the
    /// one that settled its siblings' result is not evaluated, so it is not here.
    pub rules: Vec<RuleStep>,
    /// The attributes the policy's rules may read that have no value, by id.
    pub unresolved: Vec<String>,
}

/// [`evaluate`], with what each rule decided and why: for showing an author how a
/// policy reaches its decision. It evaluates as [`evaluate`] does and costs more, so
/// requests are not decided through it.
pub async fn evaluate_explained<'p>(
    environment: &Environment<'_>,
    policy: &'p AccessPolicyV3,
) -> (Evaluation<'p>, Explanation) {
    let principal = PolicyPrincipal::of(environment.principal, policy);
    let mut cx = Cx::new(*environment, policy, &principal);
    cx.steps = Some(Mutex::new(Vec::new()));

    let mut obligations = Vec::new();
    let decision = combine(
        &cx,
        &policy.combining,
        policy.rule.as_deref().unwrap_or_default(),
        None,
        &mut obligations,
    )
    .await;

    let mut unresolved: Vec<String> = cx.unresolved.iter().map(ToString::to_string).collect();
    unresolved.sort_unstable();
    unresolved.dedup();
    let rules = cx
        .steps
        .as_ref()
        .and_then(|steps| {
            steps
                .lock()
                .ok()
                .map(|mut steps| std::mem::take(&mut *steps))
        })
        .unwrap_or_default();
    ((decision, obligations), Explanation { rules, unresolved })
}

/// Evaluates the policies a principal's assignments reach and combines their decisions
/// deny-overrides, whatever each policy's own combining is: a deny in one policy wins
/// over a permit in any other, so a guardrail policy cannot be bypassed by a more
/// permissive assignment. A policy that cannot be evaluated is indeterminate, which
/// counts as a deny from that policy; the policies after it are still evaluated, and
/// a deny settles the result without them.
///
/// On a permit the obligations are those of every rule that permitted, across all
/// the policies. A result of not applicable means no policy granted the request, which
/// the caller refuses like a deny.
pub async fn evaluate_set<'p>(
    environment: &Environment<'_>,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
) -> Evaluation<'p> {
    evaluate_set_noting(environment, policies, None).await
}

/// [`evaluate_set`], noting in `granting` each policy that permits. After a deny settles
/// the result, the policies left are not evaluated or noted.
pub(crate) async fn evaluate_set_noting<'p>(
    environment: &Environment<'_>,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
    mut granting: Option<&mut Vec<&'p AccessPolicyV3>>,
) -> Evaluation<'p> {
    let deny_overrides = Accesspolicyv3combining::deny_overrides();

    let mut result = Decision::NotApplicable;
    let mut obligations = Vec::new();
    for policy in policies {
        // A policy returns obligations only when it permits.
        let (decision, permitted) = evaluate_with(environment, policy).await;
        if decision == Decision::Permit
            && let Some(granting) = granting.as_mut()
        {
            granting.push(policy);
        }
        match step(&deny_overrides, result, decision) {
            ControlFlow::Continue(next) => result = next,
            ControlFlow::Break(settled) => {
                result = settled;
                break;
            }
        }
        obligations.extend(permitted);
    }

    let decision = finish(&deny_overrides, result);
    if decision != Decision::Permit {
        obligations.clear();
    }
    (decision, obligations)
}

/// Evaluates policies that combine the way `AccessPolicyV2` policies did: the first that
/// permits grants the request, and a policy that denies or is indeterminate decides
/// nothing. The policies after a permit are not evaluated. A result of not applicable
/// means none permitted.
pub async fn evaluate_any<'p>(
    environment: &Environment<'_>,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
) -> Evaluation<'p> {
    evaluate_any_noting(environment, policies, None).await
}

/// [`evaluate_any`], noting in `granting` the policy that permits.
pub(crate) async fn evaluate_any_noting<'p>(
    environment: &Environment<'_>,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
    granting: Option<&mut Vec<&'p AccessPolicyV3>>,
) -> Evaluation<'p> {
    for policy in policies {
        let evaluation = evaluate_with(environment, policy).await;
        if evaluation.0 == Decision::Permit {
            if let Some(granting) = granting {
                granting.push(policy);
            }
            return evaluation;
        }
    }
    (Decision::NotApplicable, Vec::new())
}

/// The fields of `%principal` that are not attributes.
const PRINCIPAL_FIELDS: &[&str] = &["user", "practitioner"];

/// The `FHIRPath` configuration of one policy's expressions: `%request` when there is
/// one, `%principal` and, by their ids, the principal-scope attributes `principal` holds.
fn config<'e>(
    request: Option<&'e RequestReflection>,
    principal: &'e PolicyPrincipal,
) -> Arc<Config<'e>> {
    config_with(request, principal, None)
}

/// [`config`], with the request-scope attributes in `request_attributes` as variables by
/// their ids as well.
fn config_with<'e>(
    request: Option<&'e RequestReflection>,
    principal: &'e PolicyPrincipal,
    request_attributes: Option<&'e PolicyValues>,
) -> Arc<Config<'e>> {
    let mut variables: HashMap<String, &'e dyn MetaValue> = principal
        .attributes
        .iter()
        .chain(request_attributes.into_iter().flatten())
        .map(|(id, value)| (id.clone(), value.as_ref() as &dyn MetaValue))
        .collect();
    if let Some(request) = request {
        variables.insert("request".to_string(), request);
    }
    variables.insert("principal".to_string(), principal);
    Arc::new(
        Config::builder()
            .with_variable_resolver(ExternalConstantResolver::Variable(Arc::new(variables))),
    )
}

/// One policy's decision against the request and principal in `environment`.
async fn evaluate_with<'p>(
    environment: &Environment<'_>,
    policy: &'p AccessPolicyV3,
) -> Evaluation<'p> {
    let principal = PolicyPrincipal::of(environment.principal, policy);
    let cx = Cx::new(*environment, policy, &principal);

    let mut obligations = Vec::new();
    let decision = combine(
        &cx,
        &policy.combining,
        policy.rule.as_deref().unwrap_or_default(),
        None,
        &mut obligations,
    )
    .await;
    (decision, obligations)
}

/// What every rule of one evaluation shares.
struct Cx<'e> {
    engine: FPEngine,
    config: Arc<Config<'e>>,
    /// Names the policy in the log entry of an indeterminate rule.
    policy: &'e str,
    /// The ids of the policy's attributes without a value: the principal-scope ones and
    /// the request-scope ones its rules reference, whose lookup failed or never ran.
    unresolved: Vec<&'e str>,
    /// What each rule decided, kept only for an explained evaluation.
    steps: Option<Mutex<Vec<RuleStep>>>,
}

impl<'e> Cx<'e> {
    /// What `policy`'s rules see of `environment`, `principal` being its `%principal`.
    fn new(
        environment: Environment<'e>,
        policy: &'e AccessPolicyV3,
        principal: &'e PolicyPrincipal,
    ) -> Self {
        let request_values = environment.request_attributes.of(policy);
        let unresolved = attributes::declared_principal_attributes(policy)
            .filter(|id| !principal.attributes.contains_key(*id))
            .chain(
                attributes::referenced(policy, Accesspolicyv3attributescope::request())
                    .filter(|id| !request_values.is_some_and(|values| values.contains_key(*id))),
            )
            .collect();
        Cx {
            engine: FPEngine::new(),
            config: config_with(Some(environment.request), principal, request_values),
            policy: policy.id.as_deref().unwrap_or_default(),
            unresolved,
            steps: None,
        }
    }
}

/// A rule's position, `rule[1].rule[0]`; formatted only when it is logged.
struct RulePath<'a> {
    parent: Option<&'a RulePath<'a>>,
    index: usize,
}

impl fmt::Display for RulePath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(parent) = self.parent {
            write!(f, "{parent}.")?;
        }
        write!(f, "rule[{}]", self.index)
    }
}

/// The combining of a parent rule that names none; like any code no algorithm matches,
/// it combines deny-overrides.
static NO_COMBINING: BoundCode<Accesspolicyv3combining> = BoundCode::null();

/// Why a rule is indeterminate.
#[derive(Debug, OperationOutcomeError)]
enum Fault {
    #[error(code = "invalid", diagnostic = "{arg0}")]
    Expression(#[from] FHIRPathError),
    #[error(code = "invalid", diagnostic = "the result is not a single boolean")]
    NotBoolean,
    #[error(code = "invalid", diagnostic = "the attribute '{arg0}' has no value")]
    NoValue(String),
}

/// An attribute `expression` reads that has no value, if any. Reading it as an empty
/// list instead could leave a deny rule unmatched.
fn unresolved_attribute(cx: &Cx<'_>, expression: &str) -> Option<String> {
    if cx.unresolved.is_empty() {
        return None;
    }
    // An expression that does not parse fails on its own.
    external_constants(expression)
        .ok()?
        .iter()
        .filter_map(|constant| Reference::of(constant).attribute())
        .find(|id| cx.unresolved.contains(id))
        .map(str::to_string)
}

/// Evaluates a target or condition the `FHIRPath` way: empty is false, one boolean is
/// itself, anything else is a fault.
async fn holds(cx: &Cx<'_>, expression: &str) -> Result<bool, OperationOutcomeError> {
    let result = cx
        .engine
        .evaluate_with_config(expression, vec![], cx.config.clone())
        .await
        .map_err(Fault::from)?;
    match result.values() {
        [] => Ok(false),
        [value] => Ok(downcast_bool(*value).map_err(|_| Fault::NotBoolean)?),
        _ => Err(Fault::NotBoolean.into()),
    }
}

/// Whether a rule's target and condition let the request through to it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Gate {
    /// Both hold, or the rule has neither.
    Open,
    /// One is false or empty, the one named: the rule does not apply.
    Closed(&'static str),
    /// One fails, which is logged: whether the rule applies is unknown. Why is kept
    /// only for an explained evaluation.
    Unknown(Option<String>),
}

/// What `rule`'s target, then its condition, say of the request.
async fn gate(cx: &Cx<'_>, rule: &AccessPolicyV3Rule, path: &RulePath<'_>) -> Gate {
    let target = rule.target.as_ref().map(|target| &target.expression);
    let condition = rule
        .condition
        .as_ref()
        .map(|condition| &condition.expression);
    let gates = [
        ("its target is false", "target", target),
        ("its condition is false", "condition", condition),
    ];
    for (closed, name, gate) in gates {
        let Some(gate) = gate else { continue };
        let expression = gate.value.as_deref().unwrap_or_default();
        let outcome = match unresolved_attribute(cx, expression) {
            Some(attribute) => Err(Fault::NoValue(attribute).into()),
            None => holds(cx, expression).await,
        };
        match outcome {
            Ok(true) => {}
            Ok(false) => return Gate::Closed(closed),
            Err(fault) => {
                tracing::warn!(
                    policy = cx.policy,
                    rule = %path,
                    rule_name = rule.name.as_ref().and_then(|name| name.value.as_deref()),
                    expression,
                    error = %fault,
                    "AccessPolicyV3 rule is indeterminate"
                );
                return Gate::Unknown(
                    cx.steps
                        .is_some()
                        .then(|| format!("its {name} failed: {}", attributes::diagnostics(&fault))),
                );
            }
        }
    }
    Gate::Open
}

/// One rule: its target and condition gate it, then its nested rules or its type decide.
async fn evaluate_rule<'p>(
    cx: &Cx<'_>,
    rule: &'p AccessPolicyV3Rule,
    path: &RulePath<'_>,
    obligations: &mut Vec<&'p AccessPolicyV3RuleObligation>,
) -> Decision {
    let (decision, reason) = decide(cx, rule, path, obligations).await;
    if let Some(steps) = &cx.steps
        && let Ok(mut steps) = steps.lock()
    {
        steps.push(RuleStep {
            path: path.to_string(),
            decision,
            reason: reason.map(Cow::into_owned),
        });
    }
    decision
}

/// What `rule` decides and, when it is not its own type that decides, why.
async fn decide<'p>(
    cx: &Cx<'_>,
    rule: &'p AccessPolicyV3Rule,
    path: &RulePath<'_>,
    obligations: &mut Vec<&'p AccessPolicyV3RuleObligation>,
) -> (Decision, Option<Cow<'static, str>>) {
    // A constraint narrows the data a request reaches; it decides nothing.
    if rule.kind == Accesspolicyv3rulekind::constraint() {
        return (
            Decision::NotApplicable,
            Some(Cow::Borrowed(
                "a constraint narrows what a request reaches; it decides nothing",
            )),
        );
    }
    match gate(cx, rule, path).await {
        Gate::Open => {}
        Gate::Closed(why) => return (Decision::NotApplicable, Some(Cow::Borrowed(why))),
        Gate::Unknown(why) => return (Decision::Indeterminate, why.map(Cow::Owned)),
    }

    let (decision, reason) = match rule.rule.as_deref() {
        // A parent decides by its nested rules under its own combining; its type is unused.
        Some(nested) if !nested.is_empty() => (
            combine(
                cx,
                rule.combining.as_ref().unwrap_or(&NO_COMBINING),
                nested,
                Some(path),
                obligations,
            )
            .await,
            Some(Cow::Borrowed("its nested rules decide")),
        ),
        _ if rule.type_ == Accesspolicyv3ruletype::permit() => (Decision::Permit, None),
        _ => (Decision::Deny, None),
    };
    if decision == Decision::Permit {
        obligations.extend(rule.obligation.iter().flatten());
    }
    (decision, reason)
}

/// Folds the rules' decisions under `combining`, stopping once the result is settled.
/// Obligations gathered on the way stay only when the result is a permit.
fn combine<'a, 'p: 'a>(
    cx: &'a Cx<'a>,
    combining: &'a BoundCode<Accesspolicyv3combining>,
    rules: &'p [AccessPolicyV3Rule],
    parent: Option<&'a RulePath<'a>>,
    obligations: &'a mut Vec<&'p AccessPolicyV3RuleObligation>,
) -> Pin<Box<dyn Future<Output = Decision> + Send + 'a>> {
    Box::pin(async move {
        let mark = obligations.len();
        let mut result = Decision::NotApplicable;
        for (index, rule) in rules.iter().enumerate() {
            let path = RulePath { parent, index };
            match step(
                combining,
                result,
                evaluate_rule(cx, rule, &path, obligations).await,
            ) {
                ControlFlow::Continue(next) => result = next,
                ControlFlow::Break(settled) => {
                    result = settled;
                    break;
                }
            }
        }

        let decision = finish(combining, result);
        if decision != Decision::Permit {
            obligations.truncate(mark);
        }
        decision
    })
}
