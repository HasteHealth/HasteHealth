//! The step of the migration `20261126130000_example_step`, an example. It
//! changes nothing: it reads from the migration's transaction and from what
//! the server gives the steps, and says hello.

use haste_fhir_operation_error::OperationOutcomeError;
use sqlx::PgConnection;

use super::Context;
use crate::StepFuture;

pub(super) fn run<'c>(connection: &'c mut PgConnection, context: &'c Context) -> StepFuture<'c> {
    Box::pin(say_hello(connection, context))
}

async fn say_hello(
    connection: &mut PgConnection,
    context: &Context,
) -> Result<(), OperationOutcomeError> {
    // A query of the step runs in the transaction that applies its migration.
    let database: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(connection)
        .await
        .map_err(|error| {
            crate::failed("The example step failed to read from the database", error)
        })?;

    tracing::info!(
        %database,
        api_uri = %context.config.api_uri,
        "Hello from the step of the example migration."
    );
    Ok(())
}
