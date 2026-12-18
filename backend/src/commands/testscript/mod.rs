//! `haste-health testscript`: runs TestScripts against the active profile's
//! server.

use crate::cli::{client::profile_release, state::CliState};
use clap::Subcommand;
use haste_fhir_client::http::{HeaderMap, HttpRequestHeaders, WithRequestHeaders};
use haste_fhir_model::{FHIRRelease, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use std::sync::Arc;
use tokio::sync::Mutex;

mod r4;

/// Per-operation client context for a TestScript run.
///
/// Carries the headers declared by an operation's `requestHeader` entries so they
/// reach the outgoing HTTP request. Commands that never set headers use `()` instead.
#[derive(Debug, Default, Clone)]
pub(crate) struct TestScriptContext {
    headers: Option<HeaderMap>,
}

impl HttpRequestHeaders for TestScriptContext {
    fn request_headers(&self) -> Option<&HeaderMap> {
        self.headers.as_ref()
    }
}

impl WithRequestHeaders for TestScriptContext {
    fn with_request_headers(mut self, headers: HeaderMap) -> Self {
        self.headers = Some(headers);
        self
    }
}

/// Run FHIR TestScript resources against the active profile's server.
#[derive(Subcommand, Debug)]
pub(crate) enum TestScriptCommands {
    /// Run every TestScript resource found under the given input path(s), in parallel,
    /// and write a transaction Bundle of the resulting TestReports.
    Run {
        /// File or directory to search for TestScript resources (JSON). Repeatable.
        #[arg(short, long)]
        input: Vec<String>,
        /// Write the resulting TestReport bundle to this file instead of stdout.
        #[arg(short, long)]
        output: Option<String>,
        /// Delay between operations within a TestScript, in milliseconds.
        #[arg(short, long)]
        wait_between_operations_ms: Option<u64>,
        /// Before a search, an operation or a conditional delete/update, wait up
        /// to this many milliseconds for the TestScript's latest writes to be
        /// indexed. Search indexing is asynchronous; this waits only as long as
        /// it takes.
        #[arg(long)]
        index_wait_ms: Option<u64>,
        /// A TestScript id whose failure is known and shouldn't fail the run.
        /// Its TestReport is still recorded as `fail`. Repeatable.
        #[arg(long = "allow-failure", value_name = "TESTSCRIPT_ID")]
        allowed_failures: Vec<String>,
    },
}

/// Runs the `testscript` command group. The runner reads R4's
/// `TestScript` resources only, so it runs against a profile of an R4 server.
pub(crate) async fn run(
    state: Arc<Mutex<CliState>>,
    command: &TestScriptCommands,
) -> Result<(), OperationOutcomeError> {
    let release = profile_release(&state).await?;
    if release != FHIRRelease::R4 {
        return Err(OperationOutcomeError::error(
            IssueType::not_supported(),
            format!(
                "TestScripts run against an R4 server only, and the active profile's server speaks {}.",
                release.name()
            ),
        ));
    }

    r4::run(state, command).await
}
