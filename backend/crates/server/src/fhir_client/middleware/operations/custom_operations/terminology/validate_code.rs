use super::{instance_id, value_set_of};
use crate::fhir_client::{
    middleware::{Backend, operations::ServerOperationContext},
    resolver::ServerCTXResolver,
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::generated::ValueSetValidateCode;
use haste_fhir_model::types::{FHIRBoolean, FHIRString};
use haste_fhir_ops::OperationExecutor;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, TenantId};

pub fn valueset_validate_code_op<B: Backend>() -> OperationExecutor<
    ServerOperationContext<B>,
    ValueSetValidateCode::Input,
    ValueSetValidateCode::Output,
> {
    OperationExecutor::new(
        &ValueSetValidateCode::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             _tenant: TenantId,
             _project: ProjectId,
             request: &InvocationRequest,
             input: ValueSetValidateCode::Input| {
                // Resolved before the future so it does not borrow `request`.
                let id = instance_id(request);
                Box::pin(async move {
                    let value_set =
                        value_set_of(context.ctx.clone(), id, input.valueSet, input.url).await?;
                    let resolver = ServerCTXResolver::new(context.ctx);
                    let validation = context
                        .state
                        .terminology
                        .validate(resolver, value_set, input.code)
                        .await?;

                    Ok(ValueSetValidateCode::Output {
                        result: FHIRBoolean {
                            value: Some(validation.result),
                            ..Default::default()
                        },
                        display: None,
                        message: Some(FHIRString {
                            value: Some(validation.message),
                            ..Default::default()
                        }),
                    })
                })
            },
        ),
    )
}
