//! The releases manifest: which FHIR releases code is generated for, what each
//! generator reads for a release and where it writes.
//!
//! It is the `[workspace.metadata.codegen]` table of a `Cargo.toml`, a table
//! Cargo leaves to tools:
//!
//! ```toml
//! [workspace.metadata.codegen.release.r4.types]
//! inputs = ["../artifacts/r4/hl7-core/definitions/hl7/profiles-types.min.json"]
//! output = "crates/fhir-model/src/r4/generated"
//! ```
//!
//! Supporting another release starts with a `release.<name>` table. Nothing a
//! generator reads or writes is named anywhere else.

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use quote::quote;
use serde::Deserialize;

use crate::definitions::{Definitions, ResourceTypes};
use crate::search_param_cardinality;
use crate::type_gen::{operation_definitions, rust_types};

/// The releases of a manifest, in name order.
#[derive(Debug, Clone)]
pub struct Manifest {
    pub releases: Vec<Release>,
}

/// The parts of a `Cargo.toml` the manifest is under.
#[derive(Deserialize)]
struct CargoToml {
    workspace: Option<CargoWorkspace>,
}

#[derive(Deserialize)]
struct CargoWorkspace {
    metadata: Option<CargoMetadata>,
}

#[derive(Deserialize)]
struct CargoMetadata {
    codegen: Option<Codegen>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Codegen {
    #[serde(default)]
    release: BTreeMap<String, Release>,
}

/// One FHIR release. A generator with no section is not run for the release.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// The release's module in the generated model: `r4` for
    /// `haste_fhir_model::r4`. It is the key of the release's table.
    #[serde(skip)]
    pub name: String,
    pub types: Option<Types>,
    pub operations: Option<Operations>,
    pub search_param_cardinality: Option<SearchParamCardinality>,
}

/// The model: resources, data types and bound code types.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Types {
    /// Files or directories of `StructureDefinition`, `ValueSet` and
    /// `CodeSystem` resources. Structs are generated in this order.
    pub inputs: Vec<PathBuf>,
    /// Directory for `resources.rs`, `types.rs`, `terminology.rs` and `mod.rs`.
    pub output: PathBuf,
}

/// Typed operation bindings.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Operations {
    /// Files or directories of `OperationDefinition` resources. Modules are
    /// generated in this order.
    pub inputs: Vec<PathBuf>,
    /// The Rust file to write.
    pub output: PathBuf,
}

/// The table of search parameters that yield at most one value.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchParamCardinality {
    /// Files or directories of the `StructureDefinition` resources the
    /// expressions are resolved against.
    pub definitions: Vec<PathBuf>,
    /// Files or directories of the `SearchParameter` resources to classify.
    pub parameters: Vec<PathBuf>,
    /// The Rust file to write.
    pub output: PathBuf,
}

/// A generator the manifest can configure for a release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Generator {
    /// `level` restricts the structs to one tier (`"primitive-type"`,
    /// `"complex-type"` or `"resource"`).
    Types {
        level: Option<&'static str>,
    },
    Operations,
    SearchParamCardinality,
}

/// A generated file: where the manifest says it goes, and its formatted source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    pub path: PathBuf,
    pub contents: String,
}

impl Output {
    fn rust(path: PathBuf, code: &str) -> Result<Self, String> {
        let contents = rustfmt(code).map_err(|e| format!("{}: {e}", path.display()))?;

        Ok(Self { path, contents })
    }

    /// Writes the file, creating its directory if needed.
    ///
    /// # Errors
    ///
    /// Returns an error if the directory or the file cannot be written.
    pub fn write(&self) -> Result<(), String> {
        if let Some(directory) = self.path.parent() {
            std::fs::create_dir_all(directory)
                .map_err(|e| format!("{}: {e}", directory.display()))?;
        }

        std::fs::write(&self.path, &self.contents)
            .map_err(|e| format!("{}: {e}", self.path.display()))
    }
}

impl Generator {
    fn section(self) -> &'static str {
        match self {
            Generator::Types { .. } => "types",
            Generator::Operations => "operations",
            Generator::SearchParamCardinality => "search_param_cardinality",
        }
    }
}

impl Manifest {
    /// Reads the manifest in the `Cargo.toml` at `path`. Relative paths in it
    /// are resolved against the directory it is in.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read, has no
    /// `[workspace.metadata.codegen]` table, has a key the manifest does not
    /// define, or names a release that is not a Rust module name.
    pub fn load(path: &Path) -> Result<Self, String> {
        let contents =
            std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;

        Self::parse(&contents, path.parent().unwrap_or(Path::new("")))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    fn parse(contents: &str, directory: &Path) -> Result<Self, String> {
        let cargo: CargoToml = toml::from_str(contents).map_err(|e| e.to_string())?;

        let codegen = cargo
            .workspace
            .and_then(|workspace| workspace.metadata)
            .and_then(|metadata| metadata.codegen)
            .ok_or("no [workspace.metadata.codegen] table")?;

        let releases = codegen
            .release
            .into_iter()
            .map(|(name, mut release)| {
                if !is_module_name(&name) {
                    return Err(format!("release name '{name}' is not a Rust module name"));
                }

                release.name = name;
                release.resolve_paths(directory);

                Ok(release)
            })
            .collect::<Result<_, _>>()?;

        Ok(Self { releases })
    }

    /// Runs `generator` for the release named `only`, or for every release
    /// that configures it, and returns the files it generates. Nothing is
    /// written: see [`Output::write`].
    ///
    /// # Errors
    ///
    /// Returns an error if `only` names no release, no release configures the
    /// generator, or generation fails.
    pub fn generate(
        &self,
        generator: Generator,
        only: Option<&str>,
    ) -> Result<Vec<Output>, String> {
        if let Some(name) = only
            && !self.releases.iter().any(|release| release.name == name)
        {
            return Err(format!("the manifest has no release '{name}'"));
        }

        let mut outputs = Vec::new();

        for release in self
            .releases
            .iter()
            .filter(|release| only.is_none_or(|name| release.name == name))
        {
            outputs.extend(
                release
                    .generate(generator)
                    .map_err(|e| format!("release '{}': {e}", release.name))?,
            );
        }

        if outputs.is_empty() {
            return Err(format!("no release has a `{}` table", generator.section()));
        }

        Ok(outputs)
    }
}

fn is_module_name(name: &str) -> bool {
    let mut characters = name.chars();

    characters
        .next()
        .is_some_and(|first| first.is_ascii_lowercase())
        && characters.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

impl Release {
    fn resolve_paths(&mut self, directory: &Path) {
        let resolve = |path: &mut PathBuf| {
            if path.is_relative() {
                *path = directory.join(&*path);
            }
        };

        if let Some(types) = self.types.as_mut() {
            types.inputs.iter_mut().for_each(resolve);
            resolve(&mut types.output);
        }
        if let Some(operations) = self.operations.as_mut() {
            operations.inputs.iter_mut().for_each(resolve);
            resolve(&mut operations.output);
        }
        if let Some(cardinality) = self.search_param_cardinality.as_mut() {
            cardinality.definitions.iter_mut().for_each(resolve);
            cardinality.parameters.iter_mut().for_each(resolve);
            resolve(&mut cardinality.output);
        }
    }

    /// The release's resource types, read from the definitions its model is
    /// generated from.
    ///
    /// # Errors
    ///
    /// Returns an error if the release has no `types` section or its
    /// definitions cannot be read.
    pub fn resource_types(&self) -> Result<ResourceTypes, String> {
        let types = self
            .types
            .as_ref()
            .ok_or("its resource types are read from its `types` inputs, and it has none")?;

        Ok(ResourceTypes::new(
            &Definitions::load(&types.inputs)?.of_type()?,
        ))
    }

    /// Runs `generator` if the release configures it, and returns the files it
    /// generates.
    ///
    /// # Errors
    ///
    /// Returns an error if a definition cannot be read or generation fails.
    pub fn generate(&self, generator: Generator) -> Result<Vec<Output>, String> {
        match generator {
            Generator::Types { level } => self
                .types
                .as_ref()
                .map_or(Ok(vec![]), |types| self.generate_types(types, level)),
            Generator::Operations => self.operations.as_ref().map_or(Ok(vec![]), |operations| {
                self.generate_operations(operations)
            }),
            Generator::SearchParamCardinality => self
                .search_param_cardinality
                .as_ref()
                .map_or(Ok(vec![]), generate_search_param_cardinality),
        }
    }

    fn generate_types(
        &self,
        types: &Types,
        level: Option<&'static str>,
    ) -> Result<Vec<Output>, String> {
        let generated =
            rust_types::generate(&self.name, &Definitions::load(&types.inputs)?, level)?;

        let module = quote! {
            #![doc = " @generated by `cargo codegen types` - do not edit."]
            pub mod resources;
            pub mod types;
            pub mod terminology;
        };

        [
            ("resources.rs", generated.resources),
            ("types.rs", generated.types),
            ("terminology.rs", generated.terminology),
            ("mod.rs", module),
        ]
        .into_iter()
        .map(|(file, code)| Output::rust(types.output.join(file), &code.to_string()))
        .collect()
    }

    fn generate_operations(&self, operations: &Operations) -> Result<Vec<Output>, String> {
        let generated = operation_definitions::generate_operation_definitions(
            &self.name,
            &Definitions::load(&operations.inputs)?,
            &self.resource_types()?,
        )?;

        Ok(vec![Output::rust(operations.output.clone(), &generated)?])
    }
}

fn generate_search_param_cardinality(
    cardinality: &SearchParamCardinality,
) -> Result<Vec<Output>, String> {
    let generated = search_param_cardinality::generate_lookup(
        &Definitions::load(&cardinality.definitions)?.of_type()?,
        &Definitions::load(&cardinality.parameters)?.of_type()?,
    );

    Ok(vec![Output::rust(cardinality.output.clone(), &generated)?])
}

/// Formats Rust source with the `rustfmt` on `PATH`, which reads the
/// `rustfmt.toml` of the directory it is run in.
///
/// # Errors
///
/// Returns an error if `rustfmt` cannot be run or rejects the source.
pub fn rustfmt(code: &str) -> Result<String, String> {
    let mut child = Command::new("rustfmt")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("could not run rustfmt: {e}"))?;

    // Written from another thread: rustfmt writes as it reads, and would block
    // on a full pipe that nothing is reading yet.
    let mut stdin = child.stdin.take().ok_or("rustfmt has no stdin")?;
    let source = code.to_string();
    let writer = std::thread::spawn(move || stdin.write_all(source.as_bytes()));

    let output = child
        .wait_with_output()
        .map_err(|e| format!("could not read from rustfmt: {e}"))?;

    if !output.status.success() {
        return Err(format!(
            "rustfmt failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }

    writer
        .join()
        .map_err(|_| "writing to rustfmt panicked".to_string())?
        .map_err(|e| format!("could not write to rustfmt: {e}"))?;

    String::from_utf8(output.stdout).map_err(|e| format!("rustfmt wrote invalid UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = r#"
        [workspace]
        members = ["crates/a"]

        [workspace.metadata.codegen.release.r5.operations]
        inputs = ["definitions/operations"]
        output = "ops/r5.rs"

        [workspace.metadata.codegen.release.r4.types]
        inputs = ["definitions/types", "/absolute/valuesets.json"]
        output = "model/r4"

        [workspace.metadata.other-tool]
        anything = true
    "#;

    fn codegen(tables: &str) -> Result<Manifest, String> {
        Manifest::parse(tables, Path::new(""))
    }

    #[test]
    fn relative_paths_are_resolved_against_the_manifest_directory() {
        let manifest = Manifest::parse(MANIFEST, Path::new("/repo/backend")).unwrap();
        let types = manifest.releases[0].types.as_ref().unwrap();

        assert_eq!(
            types.inputs,
            [
                PathBuf::from("/repo/backend/definitions/types"),
                PathBuf::from("/absolute/valuesets.json"),
            ]
        );
        assert_eq!(types.output, PathBuf::from("/repo/backend/model/r4"));
    }

    #[test]
    fn releases_are_named_by_their_table_and_keep_their_own_sections() {
        let manifest = codegen(MANIFEST).unwrap();

        let names: Vec<_> = manifest.releases.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["r4", "r5"]);
        assert!(manifest.releases[0].operations.is_none());
        assert!(manifest.releases[1].types.is_none());
    }

    #[test]
    fn a_cargo_toml_without_the_table_is_an_error() {
        assert_eq!(
            codegen("[workspace]\nmembers = []").unwrap_err(),
            "no [workspace.metadata.codegen] table"
        );
    }

    #[test]
    fn a_release_name_must_be_a_module_name() {
        for name in ["R4", "4", "r4-b"] {
            let error = codegen(&format!(
                "[workspace.metadata.codegen.release.{name}.types]\ninputs = []\noutput = \"x\""
            ))
            .unwrap_err();
            assert!(error.contains("not a Rust module name"), "{name}: {error}");
        }
    }

    #[test]
    fn an_unknown_key_is_an_error() {
        let error =
            codegen("[workspace.metadata.codegen.release.r4.types]\ninput = []\noutput = \"x\"")
                .unwrap_err();

        assert!(error.contains("unknown field `input`"), "{error}");
    }

    #[test]
    fn running_for_a_release_that_is_not_listed_is_an_error() {
        let manifest = codegen(MANIFEST).unwrap();

        assert_eq!(
            manifest
                .generate(Generator::Operations, Some("r6"))
                .unwrap_err(),
            "the manifest has no release 'r6'"
        );
    }

    #[test]
    fn running_a_generator_no_release_configures_is_an_error() {
        let manifest = codegen(MANIFEST).unwrap();

        assert_eq!(
            manifest
                .generate(Generator::SearchParamCardinality, None)
                .unwrap_err(),
            "no release has a `search_param_cardinality` table"
        );
    }
}
