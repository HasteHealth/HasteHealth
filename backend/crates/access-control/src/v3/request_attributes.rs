//! Request-scope attributes: what a policy reads about the instance a request reaches,
//! looked up for that request alone.
//!
//! An attribute declared with scope `request` is a read or a search written as
//! x-fhir-query whose expressions read `%request`, `%principal`'s built-in fields, FHIR
//! environment variables, and at most one hop further: other request-scope attributes
//! that read none themselves. `%target`, the instance an instance-level request reads or
//! writes, is one every policy has without declaring it: a read of the request's type and
//! id, unless the caller already holds the instance.
//!
//! [`request_attributes`] looks them up before any rule is evaluated, in three steps:
//!
//! 1. Plan. Of the attributes the manifest lists, a policy needs those its decision
//!    rules reaching the request reference, and those these read ([`Plan`]). A rule
//!    reaches the request when its target, and the target of every rule it is nested in,
//!    holds; a target never reads a request-scope attribute.
//! 2. Look up the attributes that read no other, `%target` among them.
//! 3. Look up the attributes that read one of those, now that it has a value: one hop.
//!
//! The lookups of a step run together, and a lookup asking what another asks runs once,
//! so rules and policies that read `%target` cost one read between them. Nothing is
//! looked up for a request that is not instance-level, so a search never reads
//! `%target`. A search stays within [`Limits::REQUEST`]. An attribute whose lookup
//! fails or goes over them has no value, and the rules reading it are indeterminate.

use super::{
    PolicyPrincipal, Principal,
    attributes::{
        AttributeQuery, AttributeValue, AttributeValues, Limits, Operation, Pending, Reads,
        Reference, referenced, run_attribute_query, settle,
    },
    config, config_with,
};
use crate::request_reflection::RequestReflection;
use futures_util::future::join_all;
use haste_fhir_client::FHIRClient;
use haste_fhir_model::r4::generated::resources::ResourceType;
use haste_fhir_model::r4::{
    conversion::downcast_bool,
    generated::{
        resources::{
            AccessPolicyV3, AccessPolicyV3Attribute, AccessPolicyV3Manifest, AccessPolicyV3Rule,
            Resource,
        },
        terminology::{Accesspolicyv3attributescope, Accesspolicyv3rulekind},
    },
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::{Config, FPEngine};
use haste_reflect::MetaValue;
use std::sync::{Arc, OnceLock};

/// The id of `%target`, which every policy has without declaring it.
const TARGET: &str = "target";

/// Looks up, through `client` as `ctx`, the request-scope attributes the decision rules
/// of `policies` that reach `request` reference, with those they read in turn; see the
/// module documentation. `held` is the instance the request reads, when the caller
/// already holds it: it is then `%target` rather than read again.
///
/// An attribute left without a value is logged and missing from the result.
pub async fn request_attributes<'p, CTX, Client>(
    client: &Client,
    ctx: CTX,
    request: &RequestReflection,
    principal: &Principal,
    policies: impl IntoIterator<Item = &'p AccessPolicyV3>,
    held: Option<&Resource>,
) -> AttributeValues
where
    CTX: Clone,
    Client: FHIRClient<CTX, OperationOutcomeError>,
{
    let mut values = AttributeValues::default();
    let Some(target) = Target::of(request, held) else {
        return values;
    };
    // Most policies reference no request-scope attribute: nothing is evaluated for them.
    let referencing = policies.into_iter().filter(|policy| {
        referenced(policy, Accesspolicyv3attributescope::request())
            .next()
            .is_some()
    });
    let plans: Vec<Plan<'p>> =
        join_all(referencing.map(|policy| Plan::of(policy, request, principal)))
            .await
            .into_iter()
            .flatten()
            .collect();
    if plans.is_empty() {
        return values;
    }

    // An operation reads `%principal`'s built-in fields, never its attributes.
    let built_in = PolicyPrincipal::built_in(principal);
    let lookup = |query: AttributeQuery| {
        let ctx = ctx.clone();
        async move {
            run_attribute_query(client, ctx, &query, Limits::REQUEST)
                .await
                .map(Arc::new)
        }
    };

    // First the attributes that read no other.
    let reading_none = config(Some(request), &built_in);
    let first = join_all(plans.iter().map(|plan| {
        let allowed = Reads::Request(None);
        plan.pending(&plan.first, &target, reading_none.clone(), allowed)
    }))
    .await;
    settle(&mut values, first.into_iter().flatten(), &lookup).await;

    // Then those that read one of them, which now has its value: one hop.
    let reading = plans.iter().filter(|plan| !plan.second.is_empty());
    let second = join_all(reading.map(|plan| {
        let known = values.of(plan.policy);
        let reading_known = config_with(Some(request), &built_in, known);
        plan.pending(&plan.second, &target, reading_known, Reads::Request(known))
    }))
    .await;
    settle(&mut values, second.into_iter().flatten(), &lookup).await;

    values
}

/// `%target`: the instance an instance-level request reads or writes.
struct Target<'r> {
    /// The request's `resource_type` and `id`.
    resource_type: &'r str,
    id: &'r str,
    /// The instance, when the caller already holds it.
    held: Option<&'r Resource>,
    /// The held instance as an attribute's value, made when a policy first needs it.
    value: OnceLock<AttributeValue>,
}

impl<'r> Target<'r> {
    /// `request`'s target; `None` unless the request is instance-level.
    fn of(request: &'r RequestReflection, held: Option<&'r Resource>) -> Option<Self> {
        let field = |name: &str| {
            request
                .get_field(name)
                .and_then(|value| value.as_any().downcast_ref::<String>())
        };
        if field("level")? != "instance" {
            return None;
        }
        Some(Target {
            resource_type: field("resource_type")?,
            id: field("id")?,
            held,
            value: OnceLock::new(),
        })
    }

    /// How `%target` comes by its value: it is the instance the caller holds, or a
    /// read of the one the request names.
    fn pending(&self) -> Pending {
        match (self.held, ResourceType::try_from(self.resource_type)) {
            (Some(instance), _) => Pending::Known(
                self.value
                    .get_or_init(|| Arc::new(vec![instance.clone()]))
                    .clone(),
            ),
            (None, Ok(resource_type)) => Pending::Query(AttributeQuery::Read {
                resource_type: resource_type.into(),
                id: self.id.to_string(),
            }),
            (None, Err(_)) => Pending::Failed(format!(
                "Attribute '{TARGET}': unknown resource type '{}'.",
                self.resource_type
            )),
        }
    }
}

/// What one policy needs looked up for a request, in the order to look it up.
struct Plan<'p> {
    policy: &'p AccessPolicyV3,
    /// The attributes that read no other.
    first: Vec<Needed<'p>>,
    /// The attributes that read one of the first.
    second: Vec<Needed<'p>>,
}

impl<'p> Plan<'p> {
    /// What `policy` needs looked up for `request`: the request-scope attributes its
    /// decision rules reaching the request reference, and those these read. `None` when
    /// it needs none.
    async fn of(
        policy: &'p AccessPolicyV3,
        request: &RequestReflection,
        principal: &Principal,
    ) -> Option<Self> {
        let request_scope = Accesspolicyv3attributescope::request();
        // The request-scope attributes a manifest entry lists for its rule.
        let listed = |entry: &'p AccessPolicyV3Manifest| {
            entry
                .attribute
                .iter()
                .filter(|attribute| attribute.scope == request_scope)
                .filter_map(|attribute| attribute.attributeId.value.as_deref())
        };
        let entries: Vec<&'p AccessPolicyV3Manifest> = policy
            .manifest
            .iter()
            .flatten()
            .filter(|entry| listed(entry).next().is_some())
            .collect();

        let principal = PolicyPrincipal::of(principal, policy);
        let mut reach = Reach {
            policy,
            engine: FPEngine::new(),
            config: config(Some(request), &principal),
            known: Vec::new(),
        };
        let mut reached: Vec<Declared<'p>> = Vec::new();
        for entry in entries {
            let path = entry.rule.value.as_deref().unwrap_or_default();
            if reach.reaches(path).await {
                reached = listed(entry)
                    .filter_map(|id| declared(policy, id))
                    .fold(reached, unique);
            }
        }

        let reached: Vec<Needed<'p>> = reached
            .into_iter()
            .map(|attribute| Needed::new(policy, attribute))
            .collect();
        // What these read is needed as well, unless it reads another itself: that is a
        // second hop, and the attribute reading it is left without a value.
        let read = reached
            .iter()
            .flat_map(|needed| needed.reads.iter().copied())
            .filter(|(id, _)| !reached.iter().any(|needed| needed.id == *id))
            .fold(Vec::new(), unique)
            .into_iter()
            .map(|attribute| Needed::new(policy, attribute))
            .filter(|needed| needed.reads.is_empty());

        let (first, second): (Vec<_>, Vec<_>) = reached
            .into_iter()
            .chain(read)
            .partition(|needed| needed.reads.is_empty());
        (!first.is_empty() || !second.is_empty()).then_some(Plan {
            policy,
            first,
            second,
        })
    }

    /// How each of `needed` comes by its value, with its policy and id; see
    /// [`Needed::pending`].
    async fn pending(
        &self,
        needed: &[Needed<'p>],
        target: &Target<'_>,
        config: Arc<Config<'_>>,
        allowed: Reads<'_>,
    ) -> Vec<(&'p AccessPolicyV3, &'p str, Pending)> {
        let pending = join_all(
            needed
                .iter()
                .map(|needed| needed.pending(target, &config, allowed)),
        )
        .await;
        needed
            .iter()
            .zip(pending)
            .map(|(needed, pending)| (self.policy, needed.id, pending))
            .collect()
    }
}

/// A request-scope attribute of a policy: its id and its declaration, which the
/// implicit `%target` has none of.
type Declared<'p> = (&'p str, Option<&'p AccessPolicyV3Attribute>);

/// The request-scope attribute `name` stands for in `policy`: one it declares, or the
/// implicit `%target`.
fn declared<'p>(policy: &'p AccessPolicyV3, name: &str) -> Option<Declared<'p>> {
    let attribute = policy
        .attribute
        .iter()
        .flatten()
        .find(|attribute| attribute.attributeId.value.as_deref() == Some(name));
    match attribute {
        Some(attribute) if attribute.scope == Accesspolicyv3attributescope::request() => {
            Some((attribute.attributeId.value.as_deref()?, Some(attribute)))
        }
        Some(_) => None,
        None => (name == TARGET).then_some((TARGET, None)),
    }
}

/// `attributes` with `attribute`, unless they hold it already.
fn unique<'p>(mut attributes: Vec<Declared<'p>>, attribute: Declared<'p>) -> Vec<Declared<'p>> {
    if !attributes.iter().any(|(id, _)| *id == attribute.0) {
        attributes.push(attribute);
    }
    attributes
}

/// A request-scope attribute a policy needs looked up.
struct Needed<'p> {
    id: &'p str,
    /// Its operation, or why it has none to ask; `None` is the implicit `%target`.
    operation: Option<Result<Operation<'p>, String>>,
    /// The request-scope attributes its operation reads.
    reads: Vec<Declared<'p>>,
}

impl<'p> Needed<'p> {
    fn new(policy: &'p AccessPolicyV3, (id, attribute): Declared<'p>) -> Self {
        let operation = attribute.map(Operation::parse);
        let reads = operation
            .iter()
            .flatten()
            .flat_map(Operation::reads)
            .filter_map(|constant| match Reference::of(constant) {
                Reference::Variable(name) => declared(policy, name),
                _ => None,
            })
            .fold(Vec::new(), unique);
        Needed {
            id,
            operation,
            reads,
        }
    }

    /// How it comes by its value: `%target` as `target` has it, any other by its
    /// operation, whose expressions are evaluated with `config`'s variables and read
    /// nothing but what `allowed` holds.
    async fn pending(
        &self,
        target: &Target<'_>,
        config: &Arc<Config<'_>>,
        allowed: Reads<'_>,
    ) -> Pending {
        match &self.operation {
            None => target.pending(),
            Some(Ok(operation)) => operation.query(config, allowed).await.into(),
            Some(Err(message)) => Pending::Failed(message.clone()),
        }
    }
}

/// Which decision rules of a policy reach a request: those whose target, and the target
/// of every rule they are nested in, holds.
struct Reach<'e, 'p> {
    policy: &'p AccessPolicyV3,
    engine: FPEngine,
    config: Arc<Config<'e>>,
    /// Whether the rule at each path worked out so far lets the request through. Nested
    /// rules share the rules they are nested in, whose targets are evaluated once.
    known: Vec<(&'p str, bool)>,
}

impl<'p> Reach<'_, 'p> {
    /// Whether the rule at `path`, as the manifest writes it (`rule[0].rule[1]`),
    /// reaches the request.
    async fn reaches(&mut self, path: &'p str) -> bool {
        let mut rules = self.policy.rule.as_deref();
        for (rule_path, index) in steps(path) {
            let Some(rule) = index.and_then(|index| rules?.get(index)) else {
                return false;
            };
            let known = self.known.iter().find(|(known, _)| *known == rule_path);
            let passes = if let Some((_, passes)) = known {
                *passes
            } else {
                let passes = self.passes(rule).await;
                self.known.push((rule_path, passes));
                passes
            };
            if !passes {
                return false;
            }
            rules = rule.rule.as_deref();
        }
        true
    }

    /// Whether `rule` lets the request through to its condition and its nested rules:
    /// it is a decision rule whose target, if it has one, is true. A target that fails
    /// is not: its rule is then indeterminate whatever an attribute holds.
    async fn passes(&self, rule: &AccessPolicyV3Rule) -> bool {
        if rule.kind == Accesspolicyv3rulekind::constraint() {
            return false;
        }
        let target = rule
            .target
            .as_ref()
            .and_then(|target| target.expression.value.as_deref());
        let Some(target) = target else {
            return true;
        };
        self.engine
            .evaluate_with_config(target, vec![], self.config.clone())
            .await
            .is_ok_and(|result| {
                matches!(result.values(), [value] if downcast_bool(*value).unwrap_or(false))
            })
    }
}

/// The rules on the way to the one at `path`, as the manifest writes it: for
/// `rule[0].rule[1]`, `rule[0]` then `rule[0].rule[1]`, each with its index among its
/// siblings. The index is `None` when a step is not written `rule[<index>]`.
fn steps(path: &str) -> impl Iterator<Item = (&str, Option<usize>)> {
    path.match_indices('.')
        .map(|(end, _)| end)
        .chain([path.len()])
        .map(move |end| {
            let path = &path[..end];
            let step = path.rsplit('.').next().unwrap_or(path);
            let index = step
                .strip_prefix("rule[")
                .and_then(|index| index.strip_suffix(']'))
                .and_then(|index| index.parse().ok());
            (path, index)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::request::{FHIRReadRequest, FHIRRequest};
    use haste_fhir_model::AnyResourceType;
    use haste_fhir_model::r4::generated::{
        resources::{
            AccessPolicyV3AttributeOperation, AccessPolicyV3Manifest,
            AccessPolicyV3ManifestAttribute, AccessPolicyV3RuleTarget,
        },
        terminology::{AccessPolicyAttributeOperationTypes, Accesspolicyv3ruletype},
        types::{FHIRCode, FHIRId, FHIRString},
    };

    fn string(value: &str) -> Box<FHIRString> {
        Box::new(FHIRString::from(value.to_string()))
    }

    /// A decision rule whose target is `target`, with `nested` under it.
    fn rule(target: &str, nested: Vec<AccessPolicyV3Rule>) -> AccessPolicyV3Rule {
        AccessPolicyV3Rule {
            kind: Accesspolicyv3rulekind::decision(),
            type_: Accesspolicyv3ruletype::permit(),
            target: Some(AccessPolicyV3RuleTarget {
                expression: string(target),
            }),
            rule: (!nested.is_empty()).then_some(nested),
            ..Default::default()
        }
    }

    /// A request-scope read of a Patient, `parameters` naming it.
    fn attribute(id: &str, parameters: &str) -> AccessPolicyV3Attribute {
        AccessPolicyV3Attribute {
            attributeId: Box::new(FHIRId::from(id.to_string())),
            scope: Accesspolicyv3attributescope::request(),
            operation: Some(AccessPolicyV3AttributeOperation {
                type_: AccessPolicyAttributeOperationTypes::read(),
                resourceType: Some(Box::new(FHIRCode::from("Patient".to_string()))),
                parameters: Some(string(parameters)),
            }),
        }
    }

    /// A manifest entry: the rule at `path` references the request-scope `ids`.
    fn entry(path: &str, ids: &[&str]) -> AccessPolicyV3Manifest {
        AccessPolicyV3Manifest {
            rule: string(path),
            attribute: ids
                .iter()
                .map(|id| AccessPolicyV3ManifestAttribute {
                    attributeId: Box::new(FHIRId::from((*id).to_string())),
                    scope: Accesspolicyv3attributescope::request(),
                })
                .collect(),
        }
    }

    const PATIENTS: &str = "%request.resource_type = 'Patient'";
    const READS: &str = "%request.type = 'read'";
    const NEVER: &str = "false";

    fn ids<'p>(needed: &[Needed<'p>]) -> Vec<&'p str> {
        needed.iter().map(|needed| needed.id).collect()
    }

    /// The ids `policy` looks up first, and second, for a read of a Patient.
    async fn planned(policy: &AccessPolicyV3) -> Option<(Vec<&str>, Vec<&str>)> {
        let request = RequestReflection::from(FHIRRequest::Read(FHIRReadRequest {
            resource_type: AnyResourceType::Patient,
            id: "p1".to_string(),
        }));
        let plan = Plan::of(policy, &request, &Principal::default()).await?;
        Some((ids(&plan.first), ids(&plan.second)))
    }

    #[test]
    fn a_rule_path_is_walked_from_the_top() {
        let walked: Vec<_> = steps("rule[0].rule[12]").collect();
        assert_eq!(
            walked,
            [("rule[0]", Some(0)), ("rule[0].rule[12]", Some(12))]
        );
        assert_eq!(steps("rule[x]").collect::<Vec<_>>(), [("rule[x]", None)]);
        assert_eq!(steps("").collect::<Vec<_>>(), [("", None)]);
    }

    #[tokio::test]
    async fn only_the_rules_reaching_the_request_have_their_attributes_planned() {
        let policy = AccessPolicyV3 {
            attribute: Some(vec![
                attribute("mother", "{{%request.id}}"),
                attribute("father", "{{%request.id}}"),
            ]),
            rule: Some(vec![
                rule(PATIENTS, vec![rule(READS, vec![]), rule(NEVER, vec![])]),
                rule(NEVER, vec![rule(READS, vec![])]),
            ]),
            manifest: Some(vec![
                entry("rule[0].rule[0]", &["target"]),
                entry("rule[0].rule[1]", &["mother"]),
                // Its own target holds, the one it is nested in does not.
                entry("rule[1].rule[0]", &["father"]),
                entry("rule[7]", &["father"]),
            ]),
            ..Default::default()
        };

        assert_eq!(planned(&policy).await, Some((vec!["target"], vec![])));
    }

    #[tokio::test]
    async fn an_attribute_is_planned_after_the_one_it_reads() {
        let policy = AccessPolicyV3 {
            attribute: Some(vec![
                attribute("mother", "{{%target.link.other.reference}}"),
                attribute("grandmother", "{{%mother.link.other.reference}}"),
            ]),
            rule: Some(vec![rule(PATIENTS, vec![])]),
            manifest: Some(vec![entry("rule[0]", &["mother"])]),
            ..Default::default()
        };
        // `%target` is needed for `mother`, though no rule references it.
        assert_eq!(
            planned(&policy).await,
            Some((vec!["target"], vec!["mother"]))
        );

        // A second hop is not taken: `mother` is not looked up for `grandmother`, which
        // is then left without a value.
        let policy = AccessPolicyV3 {
            manifest: Some(vec![entry("rule[0]", &["grandmother"])]),
            ..policy
        };
        assert_eq!(planned(&policy).await, Some((vec![], vec!["grandmother"])));
    }

    #[tokio::test]
    async fn a_policy_referencing_no_request_attribute_plans_nothing() {
        let policy = AccessPolicyV3 {
            rule: Some(vec![rule(PATIENTS, vec![])]),
            ..Default::default()
        };
        assert!(planned(&policy).await.is_none());

        let unreached = AccessPolicyV3 {
            rule: Some(vec![rule(NEVER, vec![])]),
            manifest: Some(vec![entry("rule[0]", &["target"])]),
            ..Default::default()
        };
        assert!(planned(&unreached).await.is_none());
    }
}
