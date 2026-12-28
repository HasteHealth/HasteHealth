pub(crate) mod admin;
mod admin_keys;
pub(crate) mod api;
pub(crate) mod artifacts;
pub(crate) mod codegen;
pub(crate) mod doc;
pub(crate) mod fhirpath;
pub(crate) mod hl7v2;
pub(crate) mod login;
pub(crate) mod package;
pub(crate) mod profile;
pub(crate) mod server;
pub(crate) mod subscription;
pub(crate) mod testscript;
pub(crate) mod worker;

use crate::{CliCommand, cli::state::CliState};
use haste_fhir_operation_error::OperationOutcomeError;
use std::sync::Arc;
use tokio::sync::Mutex;

pub(crate) async fn run(
    state: Arc<Mutex<CliState>>,
    command: &CliCommand,
) -> Result<(), OperationOutcomeError> {
    match command {
        CliCommand::Doc { output } => doc::run(output).await,
        CliCommand::FHIRPath { fhirpath } => fhirpath::run(fhirpath).await,
        CliCommand::Generate { command } => codegen::run(command).await,
        CliCommand::Artifacts { command } => artifacts::run(command).await,
        CliCommand::Subscription { command } => subscription::run(command).await,
        CliCommand::Server { command } => server::run(command).await,
        CliCommand::Worker { command } => worker::run(command).await,
        CliCommand::Profile { command } => profile::run(state, command).await,
        CliCommand::Login { no_browser } => login::run(state, *no_browser).await,
        CliCommand::Api { command } => api::run(state, command).await,
        CliCommand::Testscript { command } => testscript::run(state, command).await,
        CliCommand::Admin { command } => admin::run(command).await,
        CliCommand::Hl7v2 { command } => hl7v2::run(state, command).await,
        CliCommand::Package { command } => package::run(state, command).await,
    }
}
