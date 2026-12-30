//! `ClientApplication/{id}/$launch`: starts a SMART App Launch EHR launch.
//!
//! Haste Health plays the EHR. The caller names a patient (and optionally one
//! of their encounters) and gets back an opaque `launch` value and the
//! client's `launchUri` with `iss` and `launch` added to its query. Opening
//! that URL starts the app, which passes `launch` back when it asks for
//! authorization.
//!
//! A launch is an authorization code of kind `smart_launch` holding the
//! context in its `meta`, so it expires like any other code. It is tied to the
//! user who started it, since the same user must then authorize the app; a
//! client signed in on its own cannot start one.

use crate::{
    fhir_client::middleware::{Backend, operations::ServerOperationContext},
    route_path::api_fhir_root_url,
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::shared::HasteHealthSmartLaunch;
use haste_fhir_model::{AnyResourceType, Resource, terminology::IssueType};
use haste_fhir_model::{
    shared::generated::resources::ClientApplication,
    types::{FHIRString, FHIRUri, Reference},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_jwt::{AuthorId, AuthorKind, ProjectId, ResourceId, TenantId};
use haste_reflect::MetaValue;
use haste_repository::fhir::FHIRRepository;
use haste_repository::{
    admin::ProjectModelAdmin,
    types::authorization_code::{AuthorizationCodeKind, CreateAuthorizationCode},
};
use serde_json::json;
use std::time::Duration;
use url::Url;

/// How long a launch can be redeemed. An app is opened and asks for
/// authorization within seconds, so this matches an authorization code.
const LAUNCH_EXPIRY: Duration = Duration::from_secs(5 * 60);

fn invalid(message: impl Into<String>) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message.into())
}

fn not_found(message: impl Into<String>) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::not_found(), message.into())
}

/// The id `reference` points at, which must be a relative reference to a
/// `resource_type`: `123` for `Patient/123`.
fn reference_id(
    reference: &Reference,
    resource_type: AnyResourceType,
    parameter: &str,
) -> Result<String, OperationOutcomeError> {
    let value = reference
        .reference
        .as_ref()
        .and_then(|reference| reference.value.as_deref())
        .unwrap_or_default();

    match value.split_once('/') {
        Some((type_, id))
            if type_ == resource_type.as_ref() && !id.is_empty() && !id.contains('/') =>
        {
            Ok(id.to_string())
        }
        _ => Err(invalid(format!(
            "'{parameter}' must reference a {type_}, as {type_}/<id>.",
            type_ = resource_type.as_ref()
        ))),
    }
}

/// Whether `encounter`, of any release, is one of `patient_id`'s: its
/// `subject`, which every release defines alike, is the patient.
fn belongs_to_patient(encounter: &Resource, patient_id: &str) -> bool {
    encounter
        .get_field("subject")
        .and_then(|subject| subject.as_any().downcast_ref::<Reference>())
        .and_then(|subject| subject.reference.as_ref())
        .and_then(|reference| reference.value.as_deref())
        == Some(format!("Patient/{patient_id}").as_str())
}

/// `launch_uri` parsed, so `iss` and `launch` can be added to its query. It
/// is opened in a browser, so only an absolute http or https URL will do.
fn parse_launch_uri(launch_uri: &str) -> Result<Url, OperationOutcomeError> {
    Url::parse(launch_uri)
        .ok()
        .filter(|url| matches!(url.scheme(), "http" | "https"))
        .ok_or_else(|| invalid("The client's launchUri must be an absolute http or https URL."))
}

pub fn smart_launch_op<B: Backend>() -> OperationExecutor<
    ServerOperationContext<B>,
    HasteHealthSmartLaunch::Input,
    HasteHealthSmartLaunch::Output,
> {
    OperationExecutor::new(
        &HasteHealthSmartLaunch::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             tenant: TenantId,
             project: ProjectId,
             request: &InvocationRequest,
             input: HasteHealthSmartLaunch::Input| {
                let request = request.clone();

                Box::pin(async move {
                    let client_app_id = match &request {
                        InvocationRequest::Instance(instance)
                            if instance.resource_type == AnyResourceType::ClientApplication =>
                        {
                            instance.id.clone()
                        }
                        _ => {
                            return Err(invalid(
                                "$launch is invoked on a client: ClientApplication/<id>/$launch.",
                            ));
                        }
                    };

                    // The user who starts a launch is the one who must then
                    // authorize the app, so a client on its own cannot.
                    let claims = &context.ctx.user.claims;
                    if claims.resource_type != AuthorKind::Membership
                        || !matches!(claims.sub, AuthorId::User(_))
                    {
                        return Err(OperationOutcomeError::error(
                            IssueType::forbidden(),
                            "Only a signed-in user can start a launch: the same user must then \
                             authorize the app."
                                .to_string(),
                        ));
                    }

                    // The invocation itself was authorized, and a user starting
                    // a launch need not be able to read client registrations,
                    // which hold secrets.
                    let Some(client_app) = context
                        .state
                        .repo
                        .read_latest(
                            &tenant,
                            &project,
                            &AnyResourceType::ClientApplication,
                            &ResourceId::new(client_app_id.clone()),
                        )
                        .await?
                        .and_then(|resource| ClientApplication::try_from(resource).ok())
                    else {
                        return Err(not_found(format!(
                            "ClientApplication/{client_app_id} was not found."
                        )));
                    };

                    let launch_uri = client_app
                        .launchUri
                        .as_ref()
                        .and_then(|uri| uri.value.as_deref())
                        .ok_or_else(|| {
                            invalid(format!(
                                "ClientApplication/{client_app_id} has no launchUri to open the \
                                 app at."
                            ))
                        })?;
                    let mut url = parse_launch_uri(launch_uri)?;

                    // Read as the caller, so their scopes and access policies
                    // decide whether they may launch an app for this patient.
                    let patient_id =
                        reference_id(&input.patient, AnyResourceType::Patient, "patient")?;
                    if context
                        .ctx
                        .client
                        .read(
                            context.ctx.clone(),
                            AnyResourceType::Patient,
                            patient_id.clone(),
                        )
                        .await?
                        .is_none()
                    {
                        return Err(not_found(format!("Patient/{patient_id} was not found.")));
                    }

                    let encounter_id = match &input.encounter {
                        None => None,
                        Some(reference) => {
                            let encounter_id =
                                reference_id(reference, AnyResourceType::Encounter, "encounter")?;
                            let Some(encounter) = context
                                .ctx
                                .client
                                .read(
                                    context.ctx.clone(),
                                    AnyResourceType::Encounter,
                                    encounter_id.clone(),
                                )
                                .await?
                            else {
                                return Err(not_found(format!(
                                    "Encounter/{encounter_id} was not found."
                                )));
                            };
                            if !belongs_to_patient(&encounter, &patient_id) {
                                return Err(invalid(format!(
                                    "Encounter/{encounter_id} is not Patient/{patient_id}'s."
                                )));
                            }
                            Some(encounter_id)
                        }
                    };

                    let iss = api_fhir_root_url(&context.state.config.api_uri, &tenant, &project)?;

                    let mut launch_context = json!({ "patient": patient_id });
                    if let Some(encounter_id) = encounter_id {
                        launch_context["encounter"] = json!(encounter_id);
                    }

                    let launch = ProjectModelAdmin::create(
                        context.state.repo.as_ref(),
                        &tenant,
                        &project,
                        CreateAuthorizationCode {
                            membership: claims.membership.clone(),
                            expires_in: LAUNCH_EXPIRY,
                            kind: AuthorizationCodeKind::SmartLaunch,
                            user_id: claims.sub.as_ref().to_string(),
                            client_id: Some(client_app_id),
                            pkce_code_challenge: None,
                            pkce_code_challenge_method: None,
                            redirect_uri: None,
                            meta: Some(sqlx::types::Json(launch_context)),
                        },
                    )
                    .await?
                    .issued()?;

                    url.query_pairs_mut()
                        .append_pair("iss", iss.as_str())
                        .append_pair("launch", &launch);

                    Ok(HasteHealthSmartLaunch::Output {
                        launch: FHIRString {
                            value: Some(launch),
                            ..Default::default()
                        },
                        iss: FHIRUri {
                            value: Some(iss.to_string()),
                            ..Default::default()
                        },
                        url: FHIRUri {
                            value: Some(url.to_string()),
                            ..Default::default()
                        },
                    })
                })
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::FHIRRelease;

    fn encounter(subject: &str) -> Resource {
        let json = format!(
            r#"{{"resourceType":"Encounter","status":"finished","class":{{"code":"AMB"}},"subject":{{"reference":"{subject}"}}}}"#
        );
        FHIRRelease::R4.parse_any_type(json.as_bytes()).unwrap()
    }

    #[test]
    fn an_encounter_is_its_subjects() {
        assert!(belongs_to_patient(&encounter("Patient/p1"), "p1"));
        assert!(!belongs_to_patient(&encounter("Patient/p2"), "p1"));
        assert!(!belongs_to_patient(&encounter("Group/p1"), "p1"));
    }
}
