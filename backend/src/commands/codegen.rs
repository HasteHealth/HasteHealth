use clap::Subcommand;
use figment::{
    Figment,
    providers::{Env, Format, Toml},
};
use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{config::SearchConfig, pg_search::create_pg_search_pool};
use haste_migrations::search::pending_migration;
use haste_server::config::ServerConfig;
use haste_testscript_runner::generate::generate_testscripts;
use std::path::Path;

/// Generators that need the server: the search index migration and TestScripts.
///
/// The Rust model, operation bindings and search parameter table are generated
/// by `cargo codegen`, which builds without the server.
#[derive(Subcommand, Debug)]
pub(crate) enum CodeGen {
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
        CodeGen::SearchMigration { directory, name } => {
            search_migration(Path::new(directory), name).await
        }
        CodeGen::TestScripts { input, output } => {
            let output_path = Path::new(output);
            let testscripts = generate_testscripts(input)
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
