use crate::{cli::state::CliState, utilities};
use clap::Subcommand;
use clap_complete::engine::{ArgValueCandidates, CompletionCandidate};
use haste_fhir_client::{FHIRClient, url::ParsedParameters};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::{AnyResourceType, Resource, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Make FHIR REST API calls against the active profile's server.
///
/// Commands that take a resource body accept it via `--data` (inline JSON), `--file`
/// (a JSON file), or, if neither is given, a single line read from stdin.
#[derive(Subcommand, Debug)]
pub(crate) enum ApiCommands {
    /// Create a resource (`POST [base]/[type]`).
    Create {
        /// Resource JSON, inline.
        #[arg(short, long)]
        data: Option<String>,
        /// Path to a file containing the resource JSON.
        #[arg(short, long)]
        file: Option<String>,
        /// FHIR resource type to create.
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
    },
    /// Read the current version of a resource (`GET [base]/[type]/[id]`).
    Read {
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        id: String,
    },

    /// Read a specific historical version of a resource (`GET [base]/[type]/[id]/_history/[vid]`).
    VersionRead {
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        id: String,
        version_id: String,
    },

    /// Apply a JSON Patch to a resource (`PATCH [base]/[type]/[id]`).
    Patch {
        /// JSON Patch document, inline.
        #[arg(short, long)]
        data: Option<String>,
        /// Path to a file containing the JSON Patch document.
        #[arg(short, long)]
        file: Option<String>,
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        id: String,
    },
    /// Create or replace a resource at a known ID (`PUT [base]/[type]/[id]`).
    Update {
        /// Resource JSON, inline.
        #[arg(short, long)]
        data: Option<String>,
        /// Path to a file containing the resource JSON.
        #[arg(short, long)]
        file: Option<String>,
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        id: String,
    },
    /// Submit a transaction Bundle (`POST [base]`, type `transaction`).
    Transaction {
        /// Bundle JSON, inline.
        #[arg(short, long)]
        data: Option<String>,
        /// Submit the same bundle this many times concurrently. Defaults to 1.
        #[arg(short, long)]
        parallel: Option<usize>,
        /// Path to a file containing the Bundle JSON.
        #[arg(short, long)]
        file: Option<String>,
        /// Print each response bundle to stdout.
        #[arg(short, long)]
        output: Option<bool>,
    },
    /// Submit a batch Bundle (`POST [base]`, type `batch`).
    Batch {
        /// Bundle JSON, inline.
        #[arg(short, long)]
        data: Option<String>,
        /// Path to a file containing the Bundle JSON.
        #[arg(short, long)]
        file: Option<String>,
        /// Print the response bundle to stdout.
        #[arg(short, long)]
        output: Option<bool>,
    },

    /// Fetch the system-wide history (`GET [base]/_history`).
    HistorySystem {
        /// FHIR search-style parameters, e.g. `_since=2024-01-01`.
        parameters: Option<String>,
    },

    /// Fetch the history of a resource type (`GET [base]/[type]/_history`).
    HistoryType {
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        /// FHIR search-style parameters, e.g. `_since=2024-01-01`.
        parameters: Option<String>,
    },

    /// Fetch the history of a single resource instance (`GET [base]/[type]/[id]/_history`).
    HistoryInstance {
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        id: String,
        /// FHIR search-style parameters, e.g. `_since=2024-01-01`.
        parameters: Option<String>,
    },

    /// Search a resource type (`GET [base]/[type]?...`).
    SearchType {
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        /// FHIR search parameters, e.g. `name=eve&_count=20`.
        parameters: Option<String>,
    },

    /// Search across all resource types (`GET [base]?...`).
    SearchSystem {
        /// FHIR search parameters, e.g. `_lastUpdated=gt2024-01-01`.
        parameters: Option<String>,
    },

    /// Invoke a system-level operation (`POST [base]/$[operation_name]`).
    InvokeSystem {
        /// Parameters resource JSON, inline.
        #[arg(short, long)]
        data: Option<String>,
        /// Path to a file containing the Parameters resource JSON.
        #[arg(short, long)]
        file: Option<String>,
        operation_name: String,
    },

    /// Invoke a type-level operation (`POST [base]/[type]/$[operation_name]`).
    InvokeType {
        /// Parameters resource JSON, inline.
        #[arg(short, long)]
        data: Option<String>,
        /// Path to a file containing the Parameters resource JSON.
        #[arg(short, long)]
        file: Option<String>,
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        operation_name: String,
    },

    /// Fetch the server's CapabilityStatement (`GET [base]/metadata`).
    Capabilities {},

    /// Delete a single resource instance (`DELETE [base]/[type]/[id]`).
    DeleteInstance {
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        id: String,
    },

    /// Delete all resources of a type matching search parameters (`DELETE [base]/[type]?...`).
    DeleteType {
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        /// FHIR search parameters selecting which resources to delete.
        parameters: Option<String>,
    },

    /// Delete all resources matching system-level search parameters (`DELETE [base]?...`).
    DeleteSystem {
        /// FHIR search parameters selecting which resources to delete.
        parameters: Option<String>,
    },

    /// Invoke an instance-level operation (`POST [base]/[type]/[id]/$[operation_name]`).
    InvokeInstance {
        /// Parameters resource JSON, inline.
        #[arg(short, long)]
        data: Option<String>,
        /// Path to a file containing the Parameters resource JSON.
        #[arg(short, long)]
        file: Option<String>,
        #[arg(value_parser = parse_resource_type, add = ArgValueCandidates::new(resource_type_names))]
        resource_type: AnyResourceType,
        id: String,
        operation_name: String,
    },
}

/// Parses a `resource_type` argument, so clap rejects an unknown type before the command runs.
fn parse_resource_type(value: &str) -> Result<AnyResourceType, String> {
    AnyResourceType::parse_any_release(value)
        .map_err(|_| "not a valid FHIR resource type".to_string())
}

/// Shell completion candidates for a `resource_type` argument.
fn resource_type_names() -> Vec<CompletionCandidate> {
    AnyResourceType::NAMES
        .iter()
        .map(|name| CompletionCandidate::new(*name))
        .collect()
}

async fn derive_resource_data_arg_file_arg_or_stdin<Type: serde::de::DeserializeOwned>(
    data_arg: &Option<String>,
    file_path: &Option<String>,
) -> Result<Type, OperationOutcomeError> {
    if let Some(data) = data_arg {
        serde_json::from_str::<Type>(data).map_err(|e| {
            OperationOutcomeError::error(
                IssueType::exception(),
                format!("Failed to parse transaction data: {}", e),
            )
        })
    } else if let Some(file_path) = file_path {
        let file_content = tokio::fs::read_to_string(file_path).await.map_err(|e| {
            OperationOutcomeError::error(
                IssueType::exception(),
                format!("Failed to read transaction file: {}", e),
            )
        })?;

        serde_json::from_str::<Type>(&file_content).map_err(|e| {
            OperationOutcomeError::error(
                IssueType::exception(),
                format!("Failed to parse file: {}", e),
            )
        })
    } else {
        // Read from stdin
        let mut buffer = String::new();
        utilities::read_stdin(&mut buffer)?;

        serde_json::from_str::<Type>(&buffer).map_err(|e| {
            OperationOutcomeError::error(
                IssueType::exception(),
                format!("Failed to parse transaction from stdin: {}", e),
            )
        })
    }
}

/// Runs the `api` command group.
pub(crate) async fn run(
    state: Arc<Mutex<CliState>>,
    command: &ApiCommands,
) -> Result<(), OperationOutcomeError> {
    let fhir_client = crate::cli::client::fhir_client(state).await?;

    match command {
        ApiCommands::Create {
            data,
            resource_type,
            file,
        } => {
            let resource_type = *resource_type;

            let resource = derive_resource_data_arg_file_arg_or_stdin(data, file)
                .await
                .map(Resource::R4)?;

            let result = fhir_client.create((), resource_type, resource).await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::Read { resource_type, id } => {
            let resource_type = *resource_type;

            let result = fhir_client.read((), resource_type, id.clone()).await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::Patch {
            resource_type,
            id,
            data,
            file,
        } => {
            let patches = if let Some(file) = file {
                let file_content = tokio::fs::read_to_string(file).await.map_err(|e| {
                    OperationOutcomeError::error(
                        IssueType::exception(),
                        format!("Failed to read transaction file: {}", e),
                    )
                })?;

                serde_json::from_str::<json_patch::Patch>(&file_content).map_err(|e| {
                    OperationOutcomeError::error(
                        IssueType::invalid(),
                        format!("Failed to parse patch JSON: {}", e),
                    )
                })?
            } else if let Some(data) = data {
                serde_json::from_str::<json_patch::Patch>(&data).map_err(|e| {
                    OperationOutcomeError::error(
                        IssueType::invalid(),
                        format!("Failed to parse patch JSON: {}", e),
                    )
                })?
            } else {
                return Err(OperationOutcomeError::error(
                    IssueType::invalid(),
                    "Either --data or --file must be provided for patch operation.".to_string(),
                ));
            };

            let resource_type = *resource_type;

            let result = fhir_client
                .patch((), resource_type, id.clone(), patches)
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::Update {
            resource_type,
            id,
            data,
            file,
        } => {
            let resource_type = *resource_type;

            let resource = derive_resource_data_arg_file_arg_or_stdin(data, file)
                .await
                .map(Resource::R4)?;

            let result = fhir_client
                .update((), resource_type, id.clone(), resource)
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );
            Ok(())
        }
        ApiCommands::Transaction {
            data,
            file,
            output,
            parallel,
        } => {
            // The CLI's endpoint is its profile's `r4_url`.
            let bundle: haste_fhir_model::Bundle =
                derive_resource_data_arg_file_arg_or_stdin::<r4::Bundle>(data, file)
                    .await?
                    .into();

            let parallel = parallel.unwrap_or(1);

            let mut futures = tokio::task::JoinSet::new();

            for _ in 0..parallel {
                let client = fhir_client.clone();
                let bundle = bundle.clone();
                let res = async move { client.transaction((), bundle).await };
                futures.spawn(res);
            }

            let res = futures.join_all().await;

            for bundle_result in res {
                let bundle = bundle_result?;
                if let Some(true) = output {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&bundle)
                            .expect("Failed to serialize response")
                    );
                }
            }

            Ok(())
        }
        ApiCommands::VersionRead {
            resource_type,
            id,
            version_id,
        } => {
            let resource_type = *resource_type;

            let result = fhir_client
                .vread((), resource_type, id.clone(), version_id.clone())
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::Batch { data, file, output } => {
            // The CLI's endpoint is its profile's `r4_url`.
            let bundle: haste_fhir_model::Bundle =
                derive_resource_data_arg_file_arg_or_stdin::<r4::Bundle>(data, file)
                    .await?
                    .into();

            let result = fhir_client.batch((), bundle).await?;

            if let Some(true) = output {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&result).expect("Failed to serialize response")
                );
            }

            Ok(())
        }
        ApiCommands::HistorySystem { parameters } => {
            let result = fhir_client
                .history_system(
                    (),
                    ParsedParameters::try_from(parameters.clone().unwrap_or_default().as_str())?,
                )
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::HistoryType {
            resource_type,
            parameters,
        } => {
            let resource_type = *resource_type;

            let result = fhir_client
                .history_type(
                    (),
                    resource_type,
                    ParsedParameters::try_from(parameters.clone().unwrap_or_default().as_str())?,
                )
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::HistoryInstance {
            resource_type,
            id,
            parameters,
        } => {
            let resource_type = *resource_type;

            let result = fhir_client
                .history_instance(
                    (),
                    resource_type,
                    id.clone(),
                    ParsedParameters::try_from(parameters.clone().unwrap_or_default().as_str())?,
                )
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::SearchType {
            resource_type,
            parameters,
        } => {
            let resource_type = *resource_type;

            let result = fhir_client
                .search_type(
                    (),
                    resource_type,
                    ParsedParameters::try_from(parameters.clone().unwrap_or_default().as_str())?,
                )
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::SearchSystem { parameters } => {
            let result = fhir_client
                .search_system(
                    (),
                    ParsedParameters::try_from(parameters.clone().unwrap_or_default().as_str())?,
                )
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::InvokeSystem {
            operation_name,
            file,
            data,
        } => {
            // The CLI's endpoint is its profile's `r4_url`.
            let parameters: haste_fhir_model::Parameters =
                derive_resource_data_arg_file_arg_or_stdin::<r4::Parameters>(data, file)
                    .await?
                    .into();

            let result = fhir_client
                .invoke_system((), operation_name.clone(), parameters)
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::InvokeType {
            resource_type,
            operation_name,
            file,
            data,
        } => {
            let resource_type = *resource_type;

            // The CLI's endpoint is its profile's `r4_url`.
            let parameters: haste_fhir_model::Parameters =
                derive_resource_data_arg_file_arg_or_stdin::<r4::Parameters>(data, file)
                    .await?
                    .into();

            let result = fhir_client
                .invoke_type((), resource_type, operation_name.clone(), parameters)
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::InvokeInstance {
            resource_type,
            id,
            operation_name,
            file,
            data,
        } => {
            let resource_type = *resource_type;

            // The CLI's endpoint is its profile's `r4_url`.
            let parameters: haste_fhir_model::Parameters =
                derive_resource_data_arg_file_arg_or_stdin::<r4::Parameters>(data, file)
                    .await?
                    .into();

            let result = fhir_client
                .invoke_instance(
                    (),
                    resource_type,
                    id.clone(),
                    operation_name.clone(),
                    parameters,
                )
                .await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::Capabilities {} => {
            let result = fhir_client.capabilities(()).await?;

            println!(
                "{}",
                serde_json::to_string_pretty(&result).expect("Failed to serialize response")
            );

            Ok(())
        }
        ApiCommands::DeleteInstance { resource_type, id } => {
            let resource_type = *resource_type;

            fhir_client
                .delete_instance((), resource_type, id.clone())
                .await?;

            println!(
                "Resource of type '{}' with ID '{}' deleted.",
                resource_type.as_ref(),
                id
            );

            Ok(())
        }
        ApiCommands::DeleteType {
            resource_type,
            parameters,
        } => {
            let resource_type = *resource_type;

            let parsed_parameters =
                ParsedParameters::try_from(parameters.clone().unwrap_or_default().as_str())?;

            fhir_client
                .delete_type((), resource_type, parsed_parameters)
                .await?;

            println!(
                "Resources of type '{}' deleted based on provided parameters.",
                resource_type.as_ref()
            );

            Ok(())
        }
        ApiCommands::DeleteSystem { parameters } => {
            let parsed_parameters =
                ParsedParameters::try_from(parameters.clone().unwrap_or_default().as_str())?;

            fhir_client.delete_system((), parsed_parameters).await?;

            println!("Resources deleted based on provided system-level parameters.");

            Ok(())
        }
    }
}
