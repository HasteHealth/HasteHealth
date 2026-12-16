use crate::fhir_client::{
    middleware::{Backend, operations::ServerOperationContext},
    version_agnostic_to_resource,
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::shared::ProjectInformation;
use haste_fhir_model::{
    AnyResourceType, shared::generated::resources::Project, terminology::IssueType,
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_jwt::{ProjectId, ResourceId, TenantId};
use haste_repository::fhir::FHIRRepository;

pub fn project_information_op<B: Backend>() -> OperationExecutor<
    ServerOperationContext<B>,
    ProjectInformation::Input,
    ProjectInformation::Output,
> {
    OperationExecutor::new(
        &ProjectInformation::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             tenant: TenantId,
             project: ProjectId,
             _request: &InvocationRequest,
             _input: ProjectInformation::Input| {
                Box::pin(async move {
                    let output = context
                        .state
                        .repo
                        .read_latest(
                            &tenant,
                            &ProjectId::System,
                            &AnyResourceType::Project,
                            &ResourceId::new(project.to_string()),
                        )
                        .await?;

                    // Read from the tenant's system project, and answered as the
                    // release of the project it describes.
                    if let Some(project) =
                        output.and_then(|resource| Project::try_from(resource).ok())
                    {
                        Ok(ProjectInformation::Output {
                            project: version_agnostic_to_resource(
                                context.ctx.fhir_version.release(),
                                project,
                            )?,
                        })
                    } else {
                        Err(OperationOutcomeError::fatal(
                            IssueType::not_found(),
                            "Project not found".to_string(),
                        ))
                    }
                })
            },
        ),
    )
}
