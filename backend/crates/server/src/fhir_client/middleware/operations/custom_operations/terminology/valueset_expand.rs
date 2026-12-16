use super::{instance_id, value_set_of};
use crate::fhir_client::{
    middleware::{Backend, operations::ServerOperationContext},
    resolver::ServerCTXResolver,
};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::r4::ValueSetExpand;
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
