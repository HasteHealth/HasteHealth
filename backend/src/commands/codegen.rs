use clap::{Subcommand, ValueEnum};
use figment::{
    Figment,
    providers::{Env, Format, Toml},
};
use haste_codegen::{search_param_cardinality, testscript_gen, type_gen};
use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{config::SearchConfig, pg_search::create_pg_search_pool};
use haste_migrations::search::pending_migration;
use haste_server::config::ServerConfig;
use quote::quote;
use std::{io::Write, path::Path, process::Stdio};

/// Which tier of FHIR types to generate.
#[derive(Clone, Debug, ValueEnum)]
pub(crate) enum GenerateLevel {
    Primitive,
    Complex,
    Resource,
}

/// Code generators (Rust FHIR types, operations, TestScripts) used to build this crate.
#[derive(Subcommand, Debug)]
pub(crate) enum CodeGen {
    /// Generate Rust structs for FHIR resources/types/terminology from StructureDefinitions.
    Types {
        /// Input FHIR StructureDefinition file(s) or directories (JSON). Repeatable.
        #[arg(short, long)]
        input: Vec<String>,
        /// Output directory for the generated `resources.rs`, `types.rs`, `terminology.rs`, `mod.rs`.
        #[arg(short, long)]
        output: String,
        /// Restrict generation to one tier of types. Defaults to generating all tiers.
        #[arg(short, long)]
        level: Option<GenerateLevel>,
    },
    /// Generate Rust bindings for FHIR OperationDefinitions.
    Operations {
        /// Input FHIR OperationDefinition file(s) or directories (JSON). Repeatable.
        #[arg(short, long)]
        input: Vec<String>,
        /// Output Rust file path. Prints to stdout if omitted.
        #[arg(short, long)]
        output: Option<String>,
    },
    /// Generate the compiled table of single-valued search parameters.
    SearchParamCardinality {
        /// StructureDefinition file(s) or directories (JSON) to resolve paths
        /// against. Repeatable.
        #[arg(short, long)]
        definitions: Vec<String>,
        /// SearchParameter file(s) or directories (JSON) to classify.
        /// Repeatable.
        #[arg(short, long)]
        parameters: Vec<String>,
        /// Output Rust file path. Prints to stdout if omitted.
        #[arg(short, long)]
        output: Option<String>,
    },
    /// Migrate the configured PG search database, then write a migration
    /// creating what the search schema still lacks, if anything.
    SearchMigration {
        /// The PG search migrations directory.
        #[arg(short, long)]
        directory: String,
        /// The new migration's description, after its version in the file name.
        #[arg(short, long, default_value = "search_schema")]
        name: String,
    },
    /// Generate FHIR TestScript resources.
    TestScripts {
        /// Input file(s) or directories describing the TestScripts to generate. Repeatable.
        #[arg(short, long)]
        input: Vec<String>,
        /// Output directory for the generated TestScript JSON files.
        #[arg(short, long)]
        output: String,
    },
}

fn format_code(rust_code: String) -> String {
    let mut format_command = std::process::Command::new("rustfmt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("Failed to spawn child process");

    let mut stdin = format_command.stdin.take().expect("Failed to open stdin");
    std::thread::spawn(move || {
        stdin
            .write_all(rust_code.as_bytes())
            .expect("Failed to write to stdin");
    });

    let command_output = format_command
        .wait_with_output()
        .expect("Failed to read stdout");

    let formatted_code = String::from_utf8_lossy(&command_output.stdout);

    formatted_code.to_string()
}

/// Migrates the configured PG search database, then writes
/// `<timestamp>_<name>.sql` into `directory` creating what the search schema
/// still lacks, if anything.
async fn search_migration(directory: &Path, name: &str) -> Result<(), OperationOutcomeError> {
    let error = |message: String| OperationOutcomeError::error(IssueType::exception(), message);

    let config: ServerConfig = Figment::new()
        .merge(Toml::file("haste.toml"))
        .merge(Env::prefixed("HASTE_"))
        .extract()
        .map_err(|e| error(e.to_string()))?;
    let SearchConfig::Postgres(search) = &config.search else {
        return Err(error(
            "The configured search backend is not PostgreSQL (HASTE_SEARCH.backend).".to_string(),
        ));
    };
    let pool = create_pg_search_pool(&search.database_url, haste_migrations::CONNECTIONS).await?;

    match pending_migration(&pool).await? {
        None => println!("PG search migrations are up to date."),
        Some(sql) => {
            let version = chrono::Utc::now().format("%Y%m%d%H%M%S");
            let path = directory.join(format!("{version}_{name}.sql"));
            tokio::fs::write(&path, sql)
                .await
                .map_err(|e| error(format!("{}: {e}", path.display())))?;
            println!("PG search migration written to: {}", path.display());
        }
    }
    Ok(())
}

/// Runs the `generate` command group.
pub(crate) async fn run(command: &CodeGen) -> Result<(), OperationOutcomeError> {
    match command {
        CodeGen::Operations { input, output } => {
            let generated_operation_definitions =
                type_gen::operation_definitions::generate_operation_definitions_from_files(input)
                    .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e))?;

            let formatted_code = format_code(generated_operation_definitions);

            match output {
                Some(output_path) => {
                    tokio::fs::write(output_path, formatted_code.to_string())
                        .await
                        .map_err(|e| {
                            OperationOutcomeError::error(IssueType::exception(), e.to_string())
                        })?;
                    println!("Generated FHIR types written to: {}", output_path);
                }
                None => {
                    println!("{}", formatted_code);
                }
            }

            Ok(())
        }
        CodeGen::Types {
            input,
            output,
            level,
        } => {
            let level = {
                match level {
                    Some(GenerateLevel::Primitive) => Some("primitive-type"),
                    Some(GenerateLevel::Complex) => Some("complex-type"),
                    Some(GenerateLevel::Resource) => Some("resource"),
                    None => None,
                }
            };

            let rust_code = type_gen::rust_types::generate(input, level).await?;

            let output_path = Path::new(output);
            let resource_path = output_path.join("resources.rs");
            tokio::fs::write(resource_path, format_code(rust_code.resources.to_string()))
                .await
                .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e.to_string()))?;

            let type_path = output_path.join("types.rs");
            tokio::fs::write(type_path, format_code(rust_code.types.to_string()))
                .await
                .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e.to_string()))?;

            let terminology_path = output_path.join("terminology.rs");
            tokio::fs::write(
                terminology_path,
                format_code(rust_code.terminology.to_string()),
            )
            .await
            .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e.to_string()))?;

            let mod_path = output_path.join("mod.rs");
            let module_code = quote! {
                #![doc = " @generated by `bash scripts/types_build.sh` - do not edit."]
               pub mod resources;
               pub mod types;
               pub mod terminology;
            };
            tokio::fs::write(mod_path, format_code(module_code.to_string()))
                .await
                .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e.to_string()))?;

            println!("Generated FHIR types written to: {}", output_path.display());
            Ok(())
        }
        CodeGen::SearchParamCardinality {
            definitions,
            parameters,
            output,
        } => {
            let definitions = search_param_cardinality::load_definitions(definitions)
                .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e))?;
            let parameters = search_param_cardinality::load_search_parameters(parameters)
                .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e))?;

            let generated = format_code(search_param_cardinality::generate_lookup(
                &definitions,
                &parameters,
            ));

            match output {
                Some(output_path) => {
                    tokio::fs::write(output_path, &generated)
                        .await
                        .map_err(|e| {
                            OperationOutcomeError::error(IssueType::exception(), e.to_string())
                        })?;
                    println!("Search parameter cardinality table written to: {output_path}");
                }
                None => println!("{generated}"),
            }

            Ok(())
        }
        CodeGen::SearchMigration { directory, name } => {
            search_migration(Path::new(directory), name).await
        }
        CodeGen::TestScripts { input, output } => {
            let output_path = Path::new(output);
            let testscripts = testscript_gen::generate_testscripts(input)
                .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e))?;

            for testscript in &testscripts {
                let id = testscript.id.clone().unwrap();
                let id = id.replace("/", "_").replace(" ", "").replace(".", "_") + ".json";
                let testscript_path = output_path.join(id);

                println!("Writing TestScript to: {}", testscript_path.display());

                tokio::fs::write(
                    testscript_path,
                    serde_json::to_string_pretty(testscript)
                        .expect("Failed to serialize TestScript to JSON"),
                )
                .await
                .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e.to_string()))?;
            }

            println!(
                "Generated TestScripts written to: {}",
                output_path.display()
            );

            Ok(())
        }
    }
}
