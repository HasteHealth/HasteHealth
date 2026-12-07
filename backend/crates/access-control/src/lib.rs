use haste_fhir_client::FHIRClient;
use haste_fhir_model::r4::generated::resources::{AccessPolicyV3, Resource};
use haste_fhir_operation_error::OperationOutcomeError;
use std::sync::Arc;
use v3::Decision;

pub mod context;
pub mod request_reflection;
pub mod v2;
pub mod v3;

/// The access policies a principal's assignments reach, all as `AccessPolicyV3`.
#[derive(Clone, Debug, Default)]
pub struct AssignedPolicies {
    /// The `AccessPolicyV2` policies, each as [`v2::translate`] makes it.
    pub v2: Vec<Arc<AccessPolicyV3>>,
    pub v3: Vec<Arc<AccessPolicyV3>>,
}

/// Decides the request in `context` over every policy a principal's assignments reach.
///
/// The `AccessPolicyV3` policies combine deny-overrides ([`v3::evaluate_set`]). The
/// `AccessPolicyV2` policies keep V2's place: they are asked only when no V3 policy
/// applies, and any of them that permits grants the request, while one that denies or
/// fails decides nothing ([`v3::evaluate_any`]). So a V3 deny always wins over them.
///
/// The request-scope attributes the rules reaching the request read are looked up first,
/// through the context's client ([`v3::request_attributes`]), those of the V2 policies
/// only when they are asked. `target` is the instance the request reads, when the caller
/// already holds it: it is then `%target` without a lookup.
///
/// Only a [`Decision::Permit`] grants the request, and it comes with the obligations of
/// every rule that permitted, which the caller must enforce or refuse. Not applicable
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
    let v3_attributes = request_attributes(&context, principal, &policies.v3, target).await;
    let environment = v3::Environment {
        request: &context.environment.request,
        principal,
        request_attributes: &v3_attributes,
    };
    let evaluation = v3::evaluate_set(&environment, policies.v3.iter().map(AsRef::as_ref)).await;
    if evaluation.0 != Decision::NotApplicable || policies.v2.is_empty() {
        return evaluation;
    }

    let v2_attributes = request_attributes(&context, principal, &policies.v2, target).await;
    let environment = v3::Environment {
        request: &context.environment.request,
        principal,
        request_attributes: &v2_attributes,
    };
    v3::evaluate_any(&environment, policies.v2.iter().map(AsRef::as_ref)).await
}

/// The request-scope attributes `policies` read for the request in `context`.
async fn request_attributes<
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: &context::PolicyContext<CTX, Client>,
    principal: &v3::Principal,
    policies: &[Arc<AccessPolicyV3>],
    target: Option<&Resource>,
) -> v3::AttributeValues {
    v3::request_attributes(
        context.client.as_ref(),
        context.client_context.clone(),
        &context.environment.request,
        principal,
        policies.iter().map(AsRef::as_ref),
        target,
    )
    .await
}
