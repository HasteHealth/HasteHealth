use super::{instance_id, value_set_of};
use crate::fhir_client::{
    middleware::{Backend, operations::ServerOperationContext},
    resolver::ServerCTXResolver,
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::generated::ValueSetExpand;
use haste_fhir_model::{r4::generated::resources as r4, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_fhir_terminology::FHIRTerminology;
use haste_jwt::{ProjectId, TenantId};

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
                    let expanded = context
                        .state
                        .terminology
                        .expand(ServerCTXResolver::new(context.ctx), value_set)
                        .await?;

                    // The operation answers with R4's ValueSet until operations
                    // are generated for each release.
                    match expanded.into_r4() {
                        Ok(r4::Resource::ValueSet(return_)) => {
                            Ok(ValueSetExpand::Output { return_ })
                        }
                        _ => Err(OperationOutcomeError::error(
                            IssueType::exception(),
                            "The expansion is not an R4 ValueSet.".to_string(),
                        )),
                    }
                })
            },
        ),
    )
}
