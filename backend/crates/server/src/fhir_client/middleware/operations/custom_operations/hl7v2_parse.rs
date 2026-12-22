use crate::fhir_client::{
    middleware::{Backend, operations::ServerOperationContext},
    version_agnostic_to_resource,
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::shared::Hl7v2Parse;
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_jwt::{ProjectId, TenantId};

pub fn hl7v2_parse_op<B: Backend>()
-> OperationExecutor<ServerOperationContext<B>, Hl7v2Parse::Input, Hl7v2Parse::Output> {
    OperationExecutor::new(
        &Hl7v2Parse::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             _tenant: TenantId,
             _project: ProjectId,
             _request: &InvocationRequest,
             input: Hl7v2Parse::Input| {
                Box::pin(async move {
                    if let Some(hl7v2_message) = input.hl7v2.value.as_ref() {
                        let message = haste_hl7v2::parser::ParsedHL7V2Message::try_from(
                            hl7v2_message.as_str(),
                        )?;

                        Ok(Hl7v2Parse::Output {
                            hl7v2: version_agnostic_to_resource(
                                context.ctx.fhir_version.release(),
                                message.0,
                            )?,
                        })
                    } else {
                        Err(OperationOutcomeError::error(
                            IssueType::invalid(),
                            "Missing hl7v2 message".to_string(),
                        ))
                    }
                })
            },
        ),
    )
}
