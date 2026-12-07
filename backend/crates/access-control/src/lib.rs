use crate::context::PermissionLevel;
use haste_fhir_client::FHIRClient;
use haste_fhir_model::r4::generated::{
    resources::{AccessPolicyV2, AccessPolicyV3, Resource},
    terminology::AccessPolicyv2Engine,
};
use haste_fhir_operation_error::OperationOutcomeError;
use std::sync::Arc;
use v3::Decision;

pub mod context;
mod engine;
pub mod request_reflection;
mod utilities;
pub mod v3;

/// Evaluates an access policy using the configured policy engine.
///
/// # Errors
///
/// Returns an [`OperationOutcomeError`] when:
/// - the policy engine denies access,
/// - the rule engine fails while evaluating rules,
/// - the policy contains an invalid or unsupported configuration.
pub async fn evaluate_policy<
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: Arc<context::PolicyContext<CTX, Client>>,
    policy: Arc<AccessPolicyV2>,
) -> Result<PermissionLevel, OperationOutcomeError> {
    match &policy.engine {
        policy_engine if policy_engine == &AccessPolicyv2Engine::full_access() => {
            Ok(engine::full_access::evaluate(policy.as_ref()))
        }
        policy_engine if policy_engine == &AccessPolicyv2Engine::rule_engine() => {
            Ok(engine::rule_engine::pdp::evaluate(context, policy).await?)
        }
        policy_engine if policy_engine == &AccessPolicyv2Engine::null() => {
            Err(OperationOutcomeError::fatal(
                haste_fhir_model::r4::generated::terminology::IssueType::forbidden(),
                "Access policy denies access.".to_string(),
            ))
        }
        _ => Err(OperationOutcomeError::fatal(
            haste_fhir_model::r4::generated::terminology::IssueType::invalid(),
            "Unsupported policy engine.".to_string(),
        )),
    }
}

/// The access policies a principal's assignments reach, by the engine that evaluates
/// them.
#[derive(Clone, Debug, Default)]
pub struct AssignedPolicies {
    pub v2: Vec<Arc<AccessPolicyV2>>,
    pub v3: Vec<Arc<AccessPolicyV3>>,
}

/// Sorts the policies among `resources` by engine; anything else is skipped.
impl FromIterator<Resource> for AssignedPolicies {
    fn from_iter<I: IntoIterator<Item = Resource>>(resources: I) -> Self {
        let mut policies = Self::default();
        for resource in resources {
            match resource {
                Resource::AccessPolicyV2(policy) => policies.v2.push(Arc::new(policy)),
                Resource::AccessPolicyV3(policy) => policies.v3.push(Arc::new(policy)),
                _ => {}
            }
        }
        policies
    }
}

/// Decides the request in `context` over every policy a principal's assignments reach.
///
/// The `AccessPolicyV3` policies combine deny-overrides ([`v3::evaluate_set`]), as do
/// the two engines: the `AccessPolicyV2` policies are evaluated by their own engine,
/// where any policy that allows permits and nothing else decides, so that engine
/// permits or does not apply and a deny from a V3 policy always wins over it. It is
/// evaluated only when the V3 policies do not apply, the one result it can change.
///
/// The request-scope attributes the V3 rules reaching the request read are looked up
/// first, through the context's client ([`v3::request_attributes`]). `target` is the
/// instance the request reads, when the caller already holds it: it is then `%target`
/// without a lookup.
///
/// Only a [`Decision::Permit`] grants the request, and it comes with the obligations of
/// every V3 rule that permitted, which the caller must enforce or refuse. Not applicable
/// means no policy granted the request.
pub async fn evaluate_policies<
    'p,
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: context::PolicyContext<CTX, Client>,
    principal: &v3::Principal,
    policies: &'p AssignedPolicies,
    target: Option<&Resource>,
) -> v3::Evaluation<'p> {
    let request_attributes = v3::request_attributes(
        context.client.as_ref(),
        context.client_context.clone(),
        &context.environment.request,
        principal,
        policies.v3.iter().map(AsRef::as_ref),
        target,
    )
    .await;
    let environment = v3::Environment {
        request: &context.environment.request,
        principal,
        request_attributes: &request_attributes,
    };
    let evaluation = v3::evaluate_set(&environment, policies.v3.iter().map(AsRef::as_ref)).await;
    if evaluation.0 != Decision::NotApplicable || policies.v2.is_empty() {
        return evaluation;
    }

    (
        evaluate_v2_policies(context, &policies.v2).await,
        Vec::new(),
    )
}

/// The V2 engine's decision over a principal's V2 policies, evaluated in order: the
/// first that allows permits, and otherwise the engine does not apply. A V2 policy that
/// denies or fails does not decide for the others.
async fn evaluate_v2_policies<
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: context::PolicyContext<CTX, Client>,
    policies: &[Arc<AccessPolicyV2>],
) -> Decision {
    let context = Arc::new(context);
    for policy in policies {
        if let Ok(PermissionLevel::Allow) = evaluate_policy(context.clone(), policy.clone()).await {
            return Decision::Permit;
        }
    }
    Decision::NotApplicable
}
