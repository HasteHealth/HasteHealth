use haste_fhir_client::FHIRClient;
use haste_fhir_model::shared::generated::resources::AccessPolicyV3;
use haste_fhir_model::{AnyResourceType, Resource};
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
    decide(&context, principal, policies, target, None).await
}

/// [`evaluate_policies`] for a search, and when it is granted, the rows of each resource
/// type a constraint rule of the V3 policies names that the search, and what it
/// includes, may return ([`v3::visible`]). A type no constraint names is not narrowed:
/// every policy that grants the search grants all of it.
///
/// The policies that grant it are those that permit it: the V3 policies that do, or
/// the V2 policy that does when no V3 policy applies. A translated V2 policy has no
/// constraint rules, so it grants every row. The deny constraints of every V3 policy
/// apply either way.
///
/// A search reads no request-scope attribute: those are looked up only for a request
/// that names an instance.
pub async fn evaluate_search<
    'p,
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: context::PolicyContext<CTX, Client>,
    principal: &v3::Principal,
    policies: &'p AssignedPolicies,
) -> (
    v3::Evaluation<'p>,
    Option<Vec<(AnyResourceType, v3::Visible)>>,
) {
    let mut granting = Vec::new();
    let evaluation = decide(&context, principal, policies, None, Some(&mut granting)).await;
    if evaluation.0 != Decision::Permit {
        return (evaluation, None);
    }

    let request_attributes = v3::AttributeValues::default();
    let environment = v3::Environment {
        request: &context.environment.request,
        principal,
        request_attributes: &request_attributes,
    };
    let types = v3::constrained_types(
        context.environment.release,
        policies.v3.iter().map(AsRef::as_ref),
    );
    let mut visible = Vec::with_capacity(types.len());
    for resource_type in types {
        let rows = v3::visible(
            &environment,
            policies.v3.iter().map(AsRef::as_ref),
            &granting,
            resource_type,
        )
        .await;
        visible.push((resource_type, rows));
    }
    (evaluation, Some(visible))
}

/// [`evaluate_search`] for the rows of one resource type: when the search is granted,
/// what it may read of `resource_type`, which is every row when no constraint names the
/// type. A request that reads one type's rows works out no other type's.
pub async fn evaluate_search_of<
    'p,
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: context::PolicyContext<CTX, Client>,
    principal: &v3::Principal,
    policies: &'p AssignedPolicies,
    resource_type: AnyResourceType,
) -> (v3::Evaluation<'p>, Option<v3::Visible>) {
    let mut granting = Vec::new();
    let evaluation = decide(&context, principal, policies, None, Some(&mut granting)).await;
    if evaluation.0 != Decision::Permit {
        return (evaluation, None);
    }
    if !v3::constrains(policies.v3.iter().map(AsRef::as_ref), resource_type) {
        return (evaluation, Some(v3::Visible::everything()));
    }

    let request_attributes = v3::AttributeValues::default();
    let environment = v3::Environment {
        request: &context.environment.request,
        principal,
        request_attributes: &request_attributes,
    };
    let rows = v3::visible(
        &environment,
        policies.v3.iter().map(AsRef::as_ref),
        &granting,
        resource_type,
    )
    .await;
    (evaluation, Some(rows))
}

/// [`evaluate_policies`], noting in `granting` the policies that permit.
async fn decide<
    'p,
    CTX: Send + Sync + Clone + 'static,
    Client: FHIRClient<CTX, OperationOutcomeError> + Send + Sync + 'static,
>(
    context: &context::PolicyContext<CTX, Client>,
    principal: &v3::Principal,
    policies: &'p AssignedPolicies,
    target: Option<&Resource>,
    mut granting: Option<&mut Vec<&'p AccessPolicyV3>>,
) -> v3::Evaluation<'p> {
    let v3_attributes = request_attributes(context, principal, &policies.v3, target).await;
    let environment = v3::Environment {
        request: &context.environment.request,
        principal,
        request_attributes: &v3_attributes,
    };
    let evaluation = v3::evaluate_set_noting(
        &environment,
        policies.v3.iter().map(AsRef::as_ref),
        granting.as_deref_mut(),
    )
    .await;
    if evaluation.0 != Decision::NotApplicable || policies.v2.is_empty() {
        return evaluation;
    }

    let v2_attributes = request_attributes(context, principal, &policies.v2, target).await;
    let environment = v3::Environment {
        request: &context.environment.request,
        principal,
        request_attributes: &v2_attributes,
    };
    v3::evaluate_any_noting(
        &environment,
        policies.v2.iter().map(AsRef::as_ref),
        granting,
    )
    .await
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
        context.environment.release,
        &context.environment.request,
        principal,
        policies.iter().map(AsRef::as_ref),
        target,
    )
    .await
}
