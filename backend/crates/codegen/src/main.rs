//! Runs the generators for the releases in the manifest, the
//! `[workspace.metadata.codegen]` table of `Cargo.toml`. From `backend/`:
//! `cargo codegen <generator>`.

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use haste_codegen::release::{Generator, Manifest};

/// Generates Rust code from FHIR definitions, for each release in the manifest.
#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
struct Cli {
    /// The Cargo.toml whose workspace.metadata.codegen table lists the releases.
    #[arg(short, long, global = true, default_value = "Cargo.toml")]
    manifest: PathBuf,
    /// Generate for this release only. Defaults to every release in the manifest.
    #[arg(short, long, global = true)]
    release: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Generate Rust structs for FHIR resources, data types and terminology.
    Types {
        /// Restrict generation to one tier of types. Defaults to generating all tiers.
        #[arg(short, long)]
        level: Option<GenerateLevel>,
    },
    /// Generate typed Rust bindings for FHIR operations.
    Operations,
    /// Generate the compiled table of single-valued search parameters.
    SearchParamCardinality,
    /// Run every generator above, in that order.
    All,
}

/// Which tier of FHIR types to generate.
#[derive(Clone, Copy, Debug, ValueEnum)]
enum GenerateLevel {
    Primitive,
    Complex,
    Resource,
}

impl Command {
    fn generators(&self) -> Vec<Generator> {
        match self {
            Command::Types { level } => vec![Generator::Types {
                level: level.map(|level| match level {
                    GenerateLevel::Primitive => "primitive-type",
                    GenerateLevel::Complex => "complex-type",
                    GenerateLevel::Resource => "resource",
                }),
            }],
            Command::Operations => vec![Generator::Operations],
            Command::SearchParamCardinality => vec![Generator::SearchParamCardinality],
            Command::All => vec![
                Generator::Types { level: None },
                Generator::Operations,
                Generator::SearchParamCardinality,
            ],
        }
    }
}

fn run(cli: &Cli) -> Result<(), String> {
    let manifest = Manifest::load(&cli.manifest)?;

    for generator in cli.command.generators() {
        for output in manifest.generate(generator, cli.release.as_deref())? {
            output.write()?;
            println!("Generated {}", output.path.display());
        }
    }

    Ok(())
}

fn main() -> ExitCode {
    match run(&Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_line_is_well_formed() {
        use clap::CommandFactory;

        Cli::command().debug_assert();
    }

    #[test]
    fn options_are_accepted_before_and_after_the_generator() {
        for arguments in [
            ["haste-codegen", "--release", "r4", "types"],
            ["haste-codegen", "types", "--release", "r4"],
        ] {
            let cli = Cli::try_parse_from(arguments).unwrap();

            assert_eq!(cli.release.as_deref(), Some("r4"));
            assert_eq!(cli.manifest, PathBuf::from("Cargo.toml"));
        }
    }

    #[test]
    fn all_runs_the_three_generators_in_order() {
        let cli = Cli::try_parse_from(["haste-codegen", "all"]).unwrap();

        assert_eq!(
            cli.command.generators(),
            [
                Generator::Types { level: None },
                Generator::Operations,
                Generator::SearchParamCardinality,
            ]
        );
    }

    #[test]
    fn a_level_restricts_the_types_generator() {
        let cli = Cli::try_parse_from(["haste-codegen", "types", "--level", "complex"]).unwrap();

        assert_eq!(
            cli.command.generators(),
            [Generator::Types {
                level: Some("complex-type")
            }]
        );
        assert!(
            Cli::try_parse_from(["haste-codegen", "operations", "--level", "complex"]).is_err()
        );
    }
}
