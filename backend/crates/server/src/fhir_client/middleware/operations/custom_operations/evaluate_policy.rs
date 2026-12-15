//! `$evaluate-policy`: what an access policy decides for requests, without running
//! them.
//!
//! A stored policy is evaluated on its instance. A draft `AccessPolicyV3` is given on
//! the type, checked as a save would check it and evaluated without being stored,
//! which lets an editor show what a policy decides while it is being written. With
//! `explain` the answer also says what each rule decided and why.

use crate::fhir_client::{
    ServerCTX,
    batch_transaction_processing::bundle_entry_to_fhir_request,
    middleware::{
        Backend,
        auth_z::access_control::RequestPolicy,
        custom_models::access_policy_v3::{check_draft, load_v2},
        operations::ServerOperationContext,
    },
    version_agnostic_to_resource,
};
use haste_access_control::{
    request_reflection::{Channel, RequestReflection},
    v3::{self, Decision},
};
use haste_fhir_client::request::{FHIRCreateRequest, FHIRRequest, InvocationRequest};
use haste_fhir_generated_ops::generated::HasteHealthEvaluatePolicy;
use haste_repository::{fhir::FHIRRepository, utilities::set_resource_id};
use std::sync::Arc;

use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource, terminology::IssueType};
use haste_fhir_model::{
    r4::generated::resources::{Bundle, OperationOutcome},
    shared::generated::resources::{
        AccessPolicyV2, AccessPolicyV3, AccessPolicyV3RuleObligation, BundleEntryRequest,
        Membership, OperationOutcomeIssue,
    },
    terminology::{Accesspolicyv3attributescope, HttpVerb, IssueSeverity},
    types::{CodeableConcept, FHIRString, Reference},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_jwt::{ProjectId, ResourceId, TenantId};

/// `%target`, the request-scope attribute every policy has without declaring it.
const TARGET: &str = "target";

fn invalid(message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message.to_string())
}

fn string(value: String) -> FHIRString {
    FHIRString {
        value: Some(value),
        ..Default::default()
    }
}

/// Whether the caller writes the project's access policies: an admin or owner, or
/// anyone their own policies let create an `AccessPolicyV3`.
///
/// Only an author may name another principal, give a draft or ask for an explanation.
/// A draft's attributes are looked up as the system, and an author could learn as
/// much by saving the draft and evaluating it; anyone else is evaluated as themselves
/// against stored policies, so the operation is no oracle for other subjects.
async fn is_author<B: Backend>(
    context: &ServerOperationContext<B>,
) -> Result<bool, OperationOutcomeError> {
    let Some(policies) = RequestPolicy::of_caller(&context.state, &context.ctx).await? else {
        return Ok(true);
    };
    let create = FHIRRequest::Create(FHIRCreateRequest {
        resource_type: AnyResourceType::AccessPolicyV3,
        resource: version_agnostic_to_resource(
            context.ctx.fhir_version.release(),
            AccessPolicyV3::default(),
        )?,
    });
    Ok(policies.check(&create).await.is_ok())
}

/// The practitioner `membership` links, as `%principal.practitioner` has it.
fn practitioner(membership: &Resource) -> Option<String> {
    membership
        .as_version_agnostic::<Membership>()?
        .link
        .as_ref()
        .and_then(|link| link.reference.as_ref())
        .and_then(|reference| reference.value.as_deref())
        .filter(|reference| reference.starts_with("Practitioner/"))
        .map(ToString::to_string)
}

async fn membership<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: &TenantId,
    project: &ProjectId,
    id: &str,
) -> Result<Option<Resource>, OperationOutcomeError> {
    context
        .state
        .repo
        .read_latest(
            tenant,
            project,
            &AnyResourceType::Membership,
            &ResourceId::new(id.to_string()),
        )
        .await
}

/// Who the policy is evaluated as, without attributes: the `User` or `Membership`
/// `user` names when the caller is an `author` ([`is_author`]), or the caller. A
/// membership carries the practitioner it links.
async fn principal<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: &TenantId,
    project: &ProjectId,
    user: Option<Reference>,
    author: bool,
) -> Result<v3::Principal, OperationOutcomeError> {
    let named = user
        .and_then(|user| user.reference)
        .and_then(|reference| reference.value)
        .filter(|_| author);

    let Some(reference) = named else {
        let claims = &context.ctx.user.claims;
        let practitioner = match &claims.membership {
            Some(id) => membership(context, tenant, project, id)
                .await?
                .as_ref()
                .and_then(practitioner),
            None => None,
        };
        return Ok(v3::Principal {
            user: claims.user_id.as_ref().to_string(),
            practitioner,
            ..Default::default()
        });
    };

    match reference.split('/').collect::<Vec<_>>().as_slice() {
        ["User", id] => Ok(v3::Principal {
            user: (*id).to_string(),
            ..Default::default()
        }),
        ["Membership", id] => {
            let Some(found) = membership(context, tenant, project, id).await? else {
                return Err(OperationOutcomeError::error(
                    IssueType::not_found(),
                    format!("Membership/{id} not found"),
                ));
            };
            let user = found
                .as_version_agnostic::<Membership>()
                .and_then(|membership| {
                    membership
                        .user
                        .reference
                        .as_ref()
                        .and_then(|reference| reference.value.as_deref())
                        .and_then(|reference| reference.strip_prefix("User/"))
                        .map(ToString::to_string)
                });
            Ok(v3::Principal {
                user: user.ok_or_else(|| invalid("The membership names no user"))?,
                practitioner: practitioner(&found),
                ..Default::default()
            })
        }
        _ => Err(invalid("The user must be a User or a Membership reference")),
    }
}

/// One informational issue. In an explained evaluation `expression` locates it and
/// `state`, as `details.text`, is the decision or state it reports.
fn issue(
    warning: bool,
    expression: Option<String>,
    state: Option<String>,
    diagnostics: Option<String>,
) -> OperationOutcomeIssue {
    OperationOutcomeIssue {
        severity: if warning {
            IssueSeverity::warning()
        } else {
            IssueSeverity::information()
        },
        code: IssueType::informational(),
        details: state.map(|state| {
            Box::new(CodeableConcept {
                text: Some(Box::new(string(state))),
                ..Default::default()
            })
        }),
        diagnostics: diagnostics.map(|diagnostics| Box::new(string(diagnostics))),
        expression: expression.map(|expression| vec![string(expression)]),
        ..Default::default()
    }
}

fn outcome(issue: Vec<OperationOutcomeIssue>) -> HasteHealthEvaluatePolicy::Output {
    HasteHealthEvaluatePolicy::Output {
        return_: OperationOutcome {
            issue,
            ..Default::default()
        },
    }
}

/// `code=value` for each obligation, as the decision's message lists them.
fn obligations(obligations: &[&AccessPolicyV3RuleObligation]) -> Vec<String> {
    obligations
        .iter()
        .map(|obligation| {
            let code = obligation.code.as_str().unwrap_or_default();
            match obligation.value.as_ref().and_then(|v| v.value.as_deref()) {
                Some(value) => format!("{code}={value}"),
                None => code.to_string(),
            }
        })
        .collect()
}

/// One request decided: the decision with its obligations and, when it was asked
/// for, why, with the request-scope attributes that were looked up for it.
struct Decided {
    decision: Decision,
    obligations: Vec<String>,
    explanation: Option<v3::Explanation>,
    request_attributes: v3::AttributeValues,
}

/// What `policy` decides for each of `requests` as `principal`, with the attributes
/// its rules read looked up as the system in the project, as they are when a request
/// is enforced. Also the principal-scope attributes that were looked up.
async fn decide<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: TenantId,
    project: ProjectId,
    policy: &AccessPolicyV3,
    requests: Vec<FHIRRequest>,
    mut principal: v3::Principal,
    explain: bool,
) -> (v3::AttributeValues, Vec<Decided>) {
    let system_ctx = Arc::new(ServerCTX::system(
        tenant,
        project,
        context.ctx.fhir_version.clone(),
        context.ctx.client.clone(),
        context.ctx.rate_limit.clone(),
    ));
    let client = context.ctx.client.as_ref();
    let release = context.ctx.fhir_version.release();

    principal.attributes = v3::principal_attributes(release, &principal, [policy], |query| {
        let system_ctx = system_ctx.clone();
        async move {
            v3::run_attribute_query(client, system_ctx, &query, v3::Limits::PRINCIPAL)
                .await
                .map(Arc::new)
        }
    })
    .await;

    let mut decided = Vec::with_capacity(requests.len());
    for request in requests {
        let request = RequestReflection::new(request, Channel::Rest);
        let request_attributes = v3::request_attributes(
            client,
            system_ctx.clone(),
            release,
            &request,
            &principal,
            [policy],
            None,
        )
        .await;
        let environment = v3::Environment {
            request: &request,
            principal: &principal,
            request_attributes: &request_attributes,
        };
        let ((decision, permitted), explanation) = if explain {
            let (evaluation, explanation) = v3::evaluate_explained(&environment, policy).await;
            (evaluation, Some(explanation))
        } else {
            (v3::evaluate(&environment, policy).await, None)
        };
        decided.push(Decided {
            decision,
            obligations: obligations(&permitted),
            explanation,
            request_attributes,
        });
    }
    (principal.attributes, decided)
}

/// `policy`'s decision as the server makes it: the `AccessPolicyV3` it loads as. The
/// answer is worded as before, which the admin app's checks read.
///
/// # Errors
///
/// The policy does not load, so it grants nothing.
async fn evaluate_v2<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: TenantId,
    project: ProjectId,
    policy: &AccessPolicyV2,
    request: FHIRRequest,
    principal: v3::Principal,
) -> Result<String, OperationOutcomeError> {
    let policy = load_v2(context.ctx.fhir_version.release(), policy)?;
    let (_, decided) = decide(
        context,
        tenant,
        project,
        &policy,
        vec![request],
        principal,
        false,
    )
    .await;

    Ok(match decided.first().map(|decided| decided.decision) {
        Some(Decision::Permit) => "Policy approved user access.",
        _ => "Policy denied user access.",
    }
    .to_string())
}

/// `Policy decision: permit. Obligations: audit-purpose.`
fn summary(decided: &Decided) -> String {
    let mut message = format!("Policy decision: {}.", decided.decision);
    if !decided.obligations.is_empty() {
        message = format!("{message} Obligations: {}.", decided.obligations.join(", "));
    }
    message
}

/// Whether `policy`'s rules read the attribute `id`, by its manifest.
fn is_read(policy: &AccessPolicyV3, id: &str) -> bool {
    policy
        .manifest
        .iter()
        .flatten()
        .flat_map(|entry| &entry.attribute)
        .any(|attribute| attribute.attributeId.value.as_deref() == Some(id))
}

/// The state of an attribute for one request: how much it holds, that it has no
/// value (which makes the rules reading it indeterminate), or that no rule reads it.
fn attribute_issue(
    expression: String,
    name: &str,
    count: Option<usize>,
    read: bool,
    why_not: &str,
) -> OperationOutcomeIssue {
    match count {
        Some(count) => issue(
            false,
            Some(expression),
            Some("value".to_string()),
            Some(format!(
                "{name} holds {count} resource{}",
                if count == 1 { "" } else { "s" }
            )),
        ),
        None if read => issue(
            true,
            Some(expression),
            Some("no-value".to_string()),
            Some(format!("{name} has no value: {why_not}")),
        ),
        None => issue(
            false,
            Some(expression),
            Some("unused".to_string()),
            Some(format!("{name} is not read by any rule")),
        ),
    }
}

/// The issues that explain the `index`th request's decision: the decision, each rule
/// that was evaluated, and each attribute.
fn explain(
    policy: &AccessPolicyV3,
    index: usize,
    decided: &Decided,
    principal_attributes: &v3::AttributeValues,
) -> Vec<OperationOutcomeIssue> {
    let entry = format!("entry[{index}]");
    let mut issues = vec![issue(
        false,
        Some(entry.clone()),
        Some(decided.decision.to_string()),
        Some(summary(decided)),
    )];

    for step in decided
        .explanation
        .iter()
        .flat_map(|explanation| &explanation.rules)
    {
        issues.push(issue(
            step.decision == Decision::Indeterminate,
            Some(format!("{entry}.{}", step.path)),
            Some(step.decision.to_string()),
            step.reason.clone(),
        ));
    }

    for (position, attribute) in policy.attribute.iter().flatten().enumerate() {
        let Some(id) = attribute.attributeId.value.as_deref() else {
            continue;
        };
        let (values, why_not) = if attribute.scope == Accesspolicyv3attributescope::principal() {
            (
                principal_attributes,
                "its lookup failed or found more than an attribute may hold",
            )
        } else {
            (
                &decided.request_attributes,
                "the request names no instance to look it up for, or its lookup failed or found more than an attribute may hold",
            )
        };
        issues.push(attribute_issue(
            format!("{entry}.attribute[{position}]"),
            &format!("%{id}"),
            values.count(policy, id),
            is_read(policy, id),
            why_not,
        ));
    }

    // %target is declared by no policy; it is reported when a rule reads it.
    let declares_target = policy
        .attribute
        .iter()
        .flatten()
        .any(|attribute| attribute.attributeId.value.as_deref() == Some(TARGET));
    if !declares_target && is_read(policy, TARGET) {
        issues.push(attribute_issue(
            format!("{entry}.target"),
            "%target",
            decided.request_attributes.count(policy, TARGET),
            true,
            "the request names no instance, or none that exists",
        ));
    }

    issues
}

/// A stored `AccessPolicyV3` or a draft: what it decides for the first request, or
/// with `explained` for each request and why.
async fn evaluate_v3<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: TenantId,
    project: ProjectId,
    policy: &AccessPolicyV3,
    mut requests: Vec<FHIRRequest>,
    principal: v3::Principal,
    explained: bool,
) -> Vec<OperationOutcomeIssue> {
    if !explained {
        requests.truncate(1);
    }
    let (principal_attributes, decided) = decide(
        context, tenant, project, policy, requests, principal, explained,
    )
    .await;

    if explained {
        decided
            .iter()
            .enumerate()
            .flat_map(|(index, decided)| explain(policy, index, decided, &principal_attributes))
            .collect()
    } else {
        decided
            .iter()
            .map(|decided| issue(false, None, None, Some(summary(decided))))
            .collect()
    }
}

/// The resource a create or update is evaluated with when its entry gives none: an
/// empty one of the type its URL names, with the id an update of an instance names.
/// `None` for any other request.
///
/// A rule reading it finds what every resource of the type has and no more: the
/// elements the type requires exist, without a value, and no other element does.
///
/// A resource is read strictly, so one that is given must have every element its
/// type requires. A caller asking only whether a policy lets a type be written has
/// no such resource, and need not make one up.
fn placeholder(release: FHIRRelease, request: &BundleEntryRequest) -> Option<Resource> {
    let url = request.url.value.as_deref()?;
    let path = url.split_once('?').map_or(url, |(path, _)| path);
    let (resource_type, id) = match path.split_terminator('/').collect::<Vec<_>>()[..] {
        [resource_type]
            if request.method == HttpVerb::post() || request.method == HttpVerb::put() =>
        {
            (resource_type, None)
        }
        [resource_type, id] if request.method == HttpVerb::put() => (resource_type, Some(id)),
        _ => return None,
    };
    let mut resource = release.empty(AnyResourceType::parse(release, resource_type).ok()?)?;
    if let Some(id) = id {
        set_resource_id(&mut resource, Some(id.to_string())).ok()?;
    }
    Some(resource)
}

/// The requests of the batch `bundle`, which must hold one at least. A create or
/// update that gives no resource gets a [`placeholder`].
async fn requests_of<B: Backend>(
    context: &ServerOperationContext<B>,
    bundle: Bundle,
) -> Result<Vec<FHIRRequest>, OperationOutcomeError> {
    // The operation's parameters are R4's until operations are generated for
    // each release.
    let entries = haste_fhir_model::Bundle::from(bundle)
        .entry
        .unwrap_or_default();
    if entries.is_empty() {
        return Err(OperationOutcomeError::fatal(
            IssueType::invalid(),
            "EvaluatePolicy operation requires a request entry".to_string(),
        ));
    }
    let release = context.ctx.fhir_version.release();
    let mut requests = Vec::with_capacity(entries.len());
    for mut entry in entries {
        if entry.resource.is_none() {
            entry.resource = entry
                .request
                .as_ref()
                .and_then(|request| placeholder(release, request))
                .map(Box::new);
        }
        requests.push(bundle_entry_to_fhir_request(entry, &context.ctx).await?);
    }
    Ok(requests)
}

/// What the stored policy `resource_type`/`id` decides.
async fn evaluate_stored<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: TenantId,
    project: ProjectId,
    (resource_type, id): (&AnyResourceType, &str),
    requests: Vec<FHIRRequest>,
    principal: v3::Principal,
    explained: bool,
) -> Result<Vec<OperationOutcomeIssue>, OperationOutcomeError> {
    let policy = context
        .state
        .repo
        .read_latest(
            &tenant,
            &project,
            resource_type,
            &ResourceId::new(id.to_string()),
        )
        .await?;

    let Some(policy) = policy else {
        return Err(OperationOutcomeError::fatal(
            IssueType::not_found(),
            format!(
                "{} resource with id '{id}' not found",
                resource_type.as_ref()
            ),
        ));
    };
    if let Some(policy) = policy.as_version_agnostic::<AccessPolicyV2>() {
        let Some(first) = requests.into_iter().next() else {
            return Err(invalid("EvaluatePolicy operation requires a request entry"));
        };
        let message = evaluate_v2(context, tenant, project, policy, first, principal).await?;
        Ok(vec![issue(false, None, None, Some(message))])
    } else if let Some(policy) = policy.as_version_agnostic::<AccessPolicyV3>() {
        Ok(evaluate_v3(
            context, tenant, project, policy, requests, principal, explained,
        )
        .await)
    } else {
        Err(OperationOutcomeError::fatal(
            IssueType::invalid(),
            "EvaluatePolicy operation must be invoked on an AccessPolicyV2 or AccessPolicyV3 resource".to_string(),
        ))
    }
}

/// The operation: a stored policy on its instance, or a draft on the type.
async fn run<B: Backend>(
    context: ServerOperationContext<B>,
    tenant: TenantId,
    project: ProjectId,
    request: InvocationRequest,
    input: HasteHealthEvaluatePolicy::Input,
) -> Result<HasteHealthEvaluatePolicy::Output, OperationOutcomeError> {
    let explained = input
        .explain
        .as_ref()
        .and_then(|explain| explain.value)
        .unwrap_or(false);
    let author = is_author(&context).await?;
    if (explained || input.policy.is_some()) && !author {
        return Err(OperationOutcomeError::error(
            IssueType::forbidden(),
            "Only who may write the project's access policies may evaluate a draft or ask for an explanation".to_string(),
        ));
    }

    let requests = requests_of(&context, input.request).await?;
    let principal = principal(&context, &tenant, &project, input.user, author).await?;

    let issues = match (&request, input.policy) {
        (InvocationRequest::Instance(_), Some(_)) => {
            return Err(invalid(
                "A draft is evaluated on the type: AccessPolicyV3/$evaluate-policy",
            ));
        }
        (InvocationRequest::Instance(invocation), None) => {
            evaluate_stored(
                &context,
                tenant,
                project,
                (&invocation.resource_type, &invocation.id),
                requests,
                principal,
                explained,
            )
            .await?
        }
        // A draft, which the type has no id for.
        (InvocationRequest::Type(invocation), draft) => {
            if invocation.resource_type != AnyResourceType::AccessPolicyV3 {
                return Err(invalid(
                    "Only an AccessPolicyV3 can be evaluated as a draft",
                ));
            }
            let Some(mut policy) = draft else {
                return Err(invalid(
                    "Invoked on the type, EvaluatePolicy requires the draft as 'policy'",
                ));
            };
            check_draft(
                &context.state,
                &context.ctx.fhir_version,
                &tenant,
                &project,
                &mut policy,
            )
            .await?;
            evaluate_v3(
                &context, tenant, project, &policy, requests, principal, explained,
            )
            .await
        }
        (InvocationRequest::System(_), _) => {
            return Err(OperationOutcomeError::fatal(
                IssueType::exception(),
                "EvaluatePolicy operation is invoked on a policy or, with a draft, on AccessPolicyV3".to_string(),
            ));
        }
    };

    Ok(outcome(issues))
}

pub fn evaluate_policy_op<B: Backend>() -> OperationExecutor<
    ServerOperationContext<B>,
    HasteHealthEvaluatePolicy::Input,
    HasteHealthEvaluatePolicy::Output,
> {
    OperationExecutor::new(
        &HasteHealthEvaluatePolicy::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             tenant: TenantId,
             project: ProjectId,
             request: &InvocationRequest,
             input: HasteHealthEvaluatePolicy::Input| {
                let request = request.clone();
                Box::pin(run(context, tenant, project, request, input))
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::{r4::generated::types::FHIRUri, terminology::BoundCode};
    use haste_reflect::MetaValue;

    fn request(method: BoundCode<HttpVerb>, url: &str) -> BundleEntryRequest {
        BundleEntryRequest {
            method,
            url: Box::new(FHIRUri {
                value: Some(url.to_string()),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    /// The type and id of the placeholder for `method url`.
    fn placeholder_of(method: BoundCode<HttpVerb>, url: &str) -> Option<(String, Option<String>)> {
        placeholder(FHIRRelease::R4, &request(method, url))
            .map(|resource| (resource.fhir_type().to_string(), resource.id().clone()))
    }

    #[test]
    fn a_create_or_update_without_a_resource_gets_an_empty_one_of_its_type() {
        let observation =
            |id: Option<&str>| Some(("Observation".to_string(), id.map(ToString::to_string)));
        assert_eq!(
            placeholder_of(HttpVerb::post(), "Observation"),
            observation(None)
        );
        assert_eq!(
            placeholder_of(HttpVerb::put(), "Observation/o1"),
            observation(Some("o1"))
        );
        // A conditional update: the search decides the id.
        assert_eq!(
            placeholder_of(HttpVerb::put(), "Observation?identifier=a|b"),
            observation(None)
        );
    }

    #[test]
    fn a_request_that_takes_no_resource_gets_no_placeholder() {
        for (method, url) in [
            (HttpVerb::get(), "Observation"),
            (HttpVerb::get(), "Observation/o1"),
            (HttpVerb::delete(), "Observation/o1"),
            (HttpVerb::patch(), "Observation/o1"),
            // A search and an operation take a form and Parameters.
            (HttpVerb::post(), "Observation/_search"),
            (HttpVerb::post(), "_search"),
            (HttpVerb::post(), "Observation/$validate"),
            (HttpVerb::post(), "$export"),
            // A batch, and a type the server does not have, are left to be refused.
            (HttpVerb::post(), ""),
            (HttpVerb::post(), "Nothing"),
        ] {
            assert_eq!(placeholder_of(method, url), None, "{url}");
        }
    }
}
