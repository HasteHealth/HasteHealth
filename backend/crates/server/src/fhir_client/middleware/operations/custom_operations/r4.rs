//! The executors of R4's own operations: the ones HL7 defines for R4, whose
//! inputs and outputs are generated as R4's (`haste_fhir_generated_ops::r4`).
//! Each runs for a project of R4 alone, as its definition is R4's. What each
//! does is release-neutral, in the module it names.

use super::terminology::{instance_id, value_set_of};
use crate::fhir_client::{
    middleware::{Backend, operations::ServerOperationContext},
    resolver::ServerCTXResolver,
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::r4::{PatientEverything, ValueSetExpand, ValueSetValidateCode};
use haste_fhir_model::types::{FHIRBoolean, FHIRString};
use haste_fhir_ops::OperationExecutor;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, TenantId};

/// `ValueSet/$expand`.
pub fn valueset_expand_op<B: Backend>()
-> OperationExecutor<ServerOperationContext<B>, ValueSetExpand::Input, ValueSetExpand::Output> {
    OperationExecutor::new(
        &ValueSetExpand::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             _tenant: TenantId,
             _project: ProjectId,
             request: &InvocationRequest,
             input: ValueSetExpand::Input| {
                // Resolved before the future so it does not borrow `request`.
                let id = instance_id(request);
                Box::pin(async move {
                    let value_set =
                        value_set_of(context.ctx.clone(), id, input.valueSet, input.url).await?;
                    let return_ = context
                        .state
                        .terminology
                        .expand(ServerCTXResolver::new(context.ctx), value_set)
                        .await?;

                    Ok(ValueSetExpand::Output { return_ })
                })
            },
        ),
    )
}

/// `ValueSet/$validate-code`.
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

super::patient_everything::executor!(PatientEverything);
