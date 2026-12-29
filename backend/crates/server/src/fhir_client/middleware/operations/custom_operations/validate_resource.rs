//! `$validate-resource`: what a profile finds wrong with a resource, without
//! storing either.
//!
//! A stored profile is validated against on its instance. A draft
//! `StructureDefinition` is given on the type and is not stored, which lets an
//! editor show whether its test data conforms while the profile is being written.
//! The answer is the one a write of the resource claiming the profile would get,
//! as an `OperationOutcome` in place of a refusal.

use crate::fhir_client::{
    middleware::{Backend, operations::ServerOperationContext},
    resolver::ServerCTXResolver,
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::shared::HasteHealthValidateResource;
use haste_fhir_model::{
    AnyResourceType, Resource,
    shared::generated::resources::OperationOutcomeIssue,
    terminology::{IssueSeverity, IssueType},
    types::FHIRString,
    views::StructureDefinitionView,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_fhir_profiling::{FHIRProfileCTX, validate_profile};
use haste_jwt::{ProjectId, TenantId};
use haste_reflect::MetaValue;
use std::sync::Arc;

fn invalid(message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message.to_string())
}

fn issue(
    severity: haste_fhir_model::terminology::BoundCode<IssueSeverity>,
    code: haste_fhir_model::terminology::BoundCode<IssueType>,
    diagnostics: String,
) -> OperationOutcomeIssue {
    OperationOutcomeIssue {
        severity,
        code,
        diagnostics: Some(Box::new(FHIRString {
            value: Some(diagnostics),
            ..Default::default()
        })),
        ..Default::default()
    }
}

/// Why `resource` cannot be a resource of `profile` whatever its elements hold: the
/// profile is of another type. Validation walks the elements the profile names,
/// which a resource of another type does not have, so it would find a required one
/// missing and say nothing of the cause.
fn wrong_type(profile: &dyn StructureDefinitionView, resource: &Resource) -> Option<String> {
    let of = profile.type_()?;
    let found = resource.fhir_type();
    (of != found).then(|| format!("The profile is of {of}; the resource is of type {found}."))
}

/// The profile to validate against: the stored one the instance names, read as
/// the caller, or the draft given on the type.
async fn profile_of<B: Backend>(
    context: &ServerOperationContext<B>,
    request: &InvocationRequest,
    draft: Option<Resource>,
) -> Result<Resource, OperationOutcomeError> {
    match (request, draft) {
        (InvocationRequest::Instance(_), Some(_)) => Err(invalid(
            "A draft is validated against on the type: StructureDefinition/$validate-resource",
        )),
        (InvocationRequest::Instance(invocation), None) => context
            .ctx
            .client
            .read(
                context.ctx.clone(),
                AnyResourceType::StructureDefinition,
                invocation.id.clone(),
            )
            .await?
            .ok_or_else(|| {
                OperationOutcomeError::error(
                    IssueType::not_found(),
                    format!(
                        "StructureDefinition resource with id '{}' not found",
                        invocation.id
                    ),
                )
            }),
        (InvocationRequest::Type(_), Some(draft)) => Ok(draft),
        (InvocationRequest::Type(_), None) => Err(invalid(
            "Invoked on the type, ValidateResource requires the draft as 'profile'",
        )),
        (InvocationRequest::System(_), _) => Err(OperationOutcomeError::fatal(
            IssueType::exception(),
            "ValidateResource operation is invoked on a profile or, with a draft, on StructureDefinition"
                .to_string(),
        )),
    }
}

/// The operation: a stored profile on its instance, or a draft on the type.
async fn run<B: Backend>(
    context: ServerOperationContext<B>,
    request: InvocationRequest,
    input: HasteHealthValidateResource::Input,
) -> Result<HasteHealthValidateResource::Output, OperationOutcomeError> {
    let profile = profile_of(&context, &request, input.profile).await?;
    let Some(definition) = profile.as_structure_definition() else {
        return Err(invalid("'profile' must be a StructureDefinition"));
    };
    // Validation reads the snapshot: the elements with all they inherit.
    if definition
        .snapshot()
        .is_none_or(|elements| elements.is_empty())
    {
        return Err(invalid(
            "The profile has no snapshot, which validation reads. Give the draft with its snapshot.",
        ));
    }

    let issues = if let Some(message) = wrong_type(definition, &input.resource) {
        vec![issue(IssueSeverity::error(), IssueType::invalid(), message)]
    } else {
        // The profiles and value sets the profile names are the project's own.
        let resolver = Arc::new(ServerCTXResolver::new(context.ctx.clone()));
        let resource: &dyn MetaValue = &input.resource;
        // The profile was read, or given, for this call alone: nothing is kept
        // of it, where a profile the resolver serves is compiled once.
        let validation = FHIRProfileCTX::new(resolver, Arc::new(profile), resource)?
            .once()
            .with_limits(context.state.config.validation.limits());
        validate_profile(Arc::new(validation)).await?.issue
    };

    // An outcome has at least one issue.
    let issues = if issues.is_empty() {
        vec![issue(
            IssueSeverity::information(),
            IssueType::informational(),
            "The resource conforms to the profile.".to_string(),
        )]
    } else {
        issues
    };

    Ok(HasteHealthValidateResource::Output {
        return_: context.outcome(issues),
    })
}

pub fn validate_resource_op<B: Backend>() -> OperationExecutor<
    ServerOperationContext<B>,
    HasteHealthValidateResource::Input,
    HasteHealthValidateResource::Output,
> {
    OperationExecutor::new(
        &HasteHealthValidateResource::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             _tenant: TenantId,
             _project: ProjectId,
             request: &InvocationRequest,
             input: HasteHealthValidateResource::Input| {
                let request = request.clone();
                Box::pin(run(context, request, input))
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::FHIRRelease;

    fn parse(resource_type: AnyResourceType, json: &str) -> Resource {
        FHIRRelease::R4
            .parse(resource_type, json.as_bytes())
            .expect("the resource parses")
    }

    fn profile_of(type_: &str) -> Resource {
        parse(
            AnyResourceType::StructureDefinition,
            &format!(
                r#"{{"resourceType":"StructureDefinition","url":"http://example.org/p","name":"P",
                "status":"draft","kind":"resource","abstract":false,"type":"{type_}",
                "derivation":"constraint"}}"#
            ),
        )
    }

    #[test]
    fn a_resource_of_the_profiles_type_is_validated() {
        let profile = profile_of("Patient");
        let patient = parse(AnyResourceType::Patient, r#"{"resourceType":"Patient"}"#);
        assert_eq!(
            wrong_type(profile.as_structure_definition().unwrap(), &patient),
            None
        );
    }

    #[test]
    fn a_resource_of_another_type_is_told_so() {
        let profile = profile_of("Patient");
        let observation = parse(
            AnyResourceType::Observation,
            r#"{"resourceType":"Observation","status":"final","code":{"text":"Weight"}}"#,
        );
        assert_eq!(
            wrong_type(profile.as_structure_definition().unwrap(), &observation),
            Some("The profile is of Patient; the resource is of type Observation.".to_string())
        );
    }
}
