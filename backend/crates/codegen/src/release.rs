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
//!
//! Data types that several releases define the same way are generated once,
//! into the module the `shared` table names, and re-exported by each of those
//! releases:
//!
//! ```toml
//! [workspace.metadata.codegen.shared]
//! releases = ["r4", "r5"]
//! output = "crates/fhir-model/src/shared/generated"
//! # Definitions that belong to no release: generating fails unless each
//! # comes out shared.
//! must_be_shared = ["../artifacts/haste/.../structure_definition"]
//! ```

use std::collections::BTreeMap;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use quote::quote;
use serde::Deserialize;

use crate::definitions::{Definitions, ResourceTypes};
use crate::search_param_cardinality;
use crate::type_gen::rust_types::{Candidate, GenerationTarget, Shared};
use crate::type_gen::{operation_definitions, rust_types};

/// The releases of a manifest, in name order, and what they share.
#[derive(Debug, Clone)]
pub struct Manifest {
    pub releases: Vec<Release>,
    pub shared: Option<SharedTypes>,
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
    shared: Option<SharedTypes>,
}

/// The data types every release listed defines the same way. They are
/// generated once, and each of those releases re-exports them.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SharedTypes {
    /// The releases whose `types` inputs are compared, oldest first. A shared
    /// type is generated from the first one's definition.
    pub releases: Vec<String>,
    /// Directory for the shared `types.rs`, `terminology.rs` and `mod.rs`, and
    /// for `shared-types.json`, which lists what is shared and why the rest is
    /// not.
    pub output: PathBuf,
    /// Files or directories of `StructureDefinition`s that belong to no
    /// release, such as Haste Health's own resources. Generating fails unless
    /// every release defines each one the same way from shared types, so an
    /// edit cannot tie one of them to a release unnoticed.
    #[serde(default)]
    pub must_be_shared: Vec<PathBuf>,
    /// Operations that belong to no release, such as Haste Health's own:
    /// generated once, with the data types every release shares, read from
    /// `shared-types.json`. Run `types` first.
    pub operations: Option<Operations>,
}

/// One FHIR release. A generator with no section is not run for the release.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Release {
    /// The release's module in the generated model: `r4` for
    /// `haste_fhir_model::r4`. It is the key of the release's table.
    #[serde(skip)]
    pub name: String,
    /// The cargo feature the release's model is compiled with, for a release
    /// that is not in every build, such as one still being written. All that
    /// is generated outside the release's own files and names the release is
    /// then behind `#[cfg(feature = "<feature>")]`. Without one the release
    /// is in every build.
    pub feature: Option<String>,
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
    /// Without one no model is generated for the release: its definitions are
    /// only compared with those of the releases it shares types with.
    pub output: Option<PathBuf>,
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
    /// define, names a release that is not a Rust module name, or shares types
    /// between releases it does not define them for.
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

        let releases: Vec<Release> = codegen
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
            .collect::<Result<_, String>>()?;

        let shared = codegen
            .shared
            .map(|mut shared| {
                shared.check(&releases)?;
                if shared.output.is_relative() {
                    shared.output = directory.join(&shared.output);
                }
                for input in &mut shared.must_be_shared {
                    if input.is_relative() {
                        *input = directory.join(&*input);
                    }
                }
                if let Some(operations) = shared.operations.as_mut() {
                    for path in operations
                        .inputs
                        .iter_mut()
                        .chain(std::iter::once(&mut operations.output))
                    {
                        if path.is_relative() {
                            *path = directory.join(&*path);
                        }
                    }
                }

                Ok::<_, String>(shared)
            })
            .transpose()?;

        Ok(Self { releases, shared })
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

        let selected = self
            .releases
            .iter()
            .filter(|release| only.is_none_or(|name| release.name == name));

        let outputs = match generator {
            Generator::Types { level } => self.generate_types(selected, level)?,
            Generator::Operations => {
                let mut outputs = selected
                    .map(|release| {
                        release
                            .generate(generator)
                            .map_err(|e| format!("release '{}': {e}", release.name))
                    })
                    .collect::<Result<Vec<_>, _>>()?
                    .concat();
                if only.is_none() {
                    outputs.extend(self.generate_shared_operations()?);
                }
                outputs
            }
            Generator::SearchParamCardinality => selected
                .map(|release| {
                    release
                        .generate(generator)
                        .map_err(|e| format!("release '{}': {e}", release.name))
                })
                .collect::<Result<Vec<_>, _>>()?
                .concat(),
        };

        if outputs.is_empty() {
            return Err(format!("no release has a `{}` table", generator.section()));
        }

        Ok(outputs)
    }

    /// The operations that belong to no release, when the `shared` table lists
    /// any. A parameter of a data type every release shares is of that type,
    /// one of a release's own type is of the open type, and a resource is the
    /// any-release `Resource`.
    fn generate_shared_operations(&self) -> Result<Vec<Output>, String> {
        let Some((shared, operations)) = self
            .shared
            .as_ref()
            .and_then(|shared| Some((shared, shared.operations.as_ref()?)))
        else {
            return Ok(vec![]);
        };

        let manifest_path = shared.output.join("shared-types.json");
        let manifest: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&manifest_path)
                .map_err(|e| format!("{}: {e}", manifest_path.display()))?,
        )
        .map_err(|e| format!("{}: {e}", manifest_path.display()))?;
        let shared_types = manifest["types"]
            .as_array()
            .ok_or_else(|| format!("{}: no `types` list", manifest_path.display()))?
            .iter()
            .filter_map(|name| name.as_str().map(str::to_string))
            .collect::<std::collections::BTreeSet<_>>();

        // Every release defines the resources these operations name: Haste
        // Health's own, and the core types the oldest release has.
        let oldest = shared
            .releases
            .first()
            .and_then(|name| self.releases.iter().find(|release| &release.name == name))
            .ok_or("shared: the oldest release is not in the manifest")?;

        let generated = operation_definitions::generate_operation_definitions(
            &operation_definitions::Target::Shared {
                shared_types: &shared_types,
            },
            &Definitions::load(&operations.inputs)?,
            &oldest.resource_types()?,
        )?;

        Ok(vec![Output::rust(operations.output.clone(), &generated)?])
    }

    /// The model of each of `selected`, and the shared module when one of
    /// them shares types. A release's definitions are read once, for the
    /// comparison and for its own model.
    fn generate_types<'a>(
        &'a self,
        selected: impl Iterator<Item = &'a Release>,
        level: Option<&'static str>,
    ) -> Result<Vec<Output>, String> {
        let selected: Vec<&Release> = selected.collect();
        let shared = self.shared.as_ref().filter(|shared| {
            selected
                .iter()
                .any(|release| shared.releases.contains(&release.name))
        });

        let definitions = self
            .releases
            .iter()
            .filter(|release| {
                selected
                    .iter()
                    .any(|selected| selected.name == release.name)
                    || shared.is_some_and(|shared| shared.releases.contains(&release.name))
            })
            .filter_map(|release| Some((release, release.types.as_ref()?)))
            .map(|(release, types)| {
                Definitions::load(&types.inputs)
                    .map(|definitions| (release.name.as_str(), definitions))
                    .map_err(|e| format!("release '{}': {e}", release.name))
            })
            .collect::<Result<BTreeMap<_, _>, _>>()?;

        let shared = shared
            .map(|config| {
                let releases: Vec<_> = config
                    .releases
                    .iter()
                    .map(|name| {
                        let release = self.releases.iter().find(|release| release.name == *name);

                        Candidate {
                            name,
                            definitions: &definitions[name.as_str()],
                            generated: release
                                .and_then(|release| release.types.as_ref())
                                .is_some_and(|types| types.output.is_some()),
                            feature: release.and_then(|release| release.feature.as_deref()),
                        }
                    })
                    .collect();

                let shared = Shared::compare(&releases)?;
                shared.require(&Definitions::load(&config.must_be_shared)?.of_type()?)?;

                Ok::<_, String>((config, shared))
            })
            .transpose()?;

        let mut outputs = Vec::new();

        for release in selected {
            let Some((output, definitions)) = release
                .types
                .as_ref()
                .and_then(|types| types.output.as_ref())
                .zip(definitions.get(release.name.as_str()))
            else {
                continue;
            };

            let target = match &shared {
                Some((config, shared)) if config.releases.contains(&release.name) => {
                    GenerationTarget::OwnToRelease(shared)
                }
                _ => GenerationTarget::WholeModel,
            };

            outputs.extend(
                types_outputs(&release.name, definitions, output, level, target)
                    .map_err(|e| format!("release '{}': {e}", release.name))?,
            );
        }

        if let Some((config, shared)) = &shared {
            let oldest = config.releases[0].as_str();

            outputs.extend(
                shared_outputs(oldest, &definitions[oldest], &config.output, level, shared)
                    .map_err(|e| format!("shared types: {e}"))?,
            );
        }

        Ok(outputs)
    }
}

impl SharedTypes {
    /// Checks that the types of every release listed can be compared, and
    /// that the oldest has a model: the shared types take `Extension` from it.
    fn check(&self, releases: &[Release]) -> Result<(), String> {
        let types = |name: &String| {
            releases
                .iter()
                .find(|release| release.name == *name)
                .ok_or_else(|| format!("shared: the manifest has no release '{name}'"))?
                .types
                .as_ref()
                .ok_or_else(|| format!("shared: release '{name}' has no `types` table"))
        };

        let oldest = self
            .releases
            .first()
            .ok_or("shared: `releases` lists no release")?;

        if types(oldest)?.output.is_none() {
            return Err(format!(
                "shared: the oldest release, '{oldest}', has no `types.output`"
            ));
        }

        self.releases
            .iter()
            .try_for_each(|name| types(name).map(drop))
    }
}

/// The files of one release's model.
fn types_outputs(
    release: &str,
    definitions: &Definitions,
    output: &Path,
    level: Option<&'static str>,
    target: GenerationTarget,
) -> Result<Vec<Output>, String> {
    let generated = rust_types::generate_target(release, definitions, level, target)?;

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
    .map(|(file, code)| Output::rust(output.join(file), &code.to_string()))
    .collect()
}

/// The files of the shared module, generated from the definitions of
/// `oldest`, and the shared-types manifest.
fn shared_outputs(
    oldest: &str,
    definitions: &Definitions,
    output: &Path,
    level: Option<&'static str>,
    shared: &Shared,
) -> Result<Vec<Output>, String> {
    let generated = rust_types::generate_target(
        oldest,
        definitions,
        level,
        GenerationTarget::SharedAcrossReleases(shared),
    )?;

    let releases = shared.release_enum();
    let module = quote! {
        #![doc = " @generated by `cargo codegen types` - do not edit."]
        pub mod resources;
        pub mod types;
        pub mod terminology;

        #releases
    };

    let mut outputs = [
        ("resources.rs", generated.resources),
        ("types.rs", generated.types),
        ("terminology.rs", generated.terminology),
        ("mod.rs", module),
    ]
    .into_iter()
    .map(|(file, code)| Output::rust(output.join(file), &code.to_string()))
    .collect::<Result<Vec<_>, _>>()?;

    outputs.push(Output {
        path: output.join("shared-types.json"),
        contents: shared.manifest()?,
    });

    Ok(outputs)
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
            types.output.iter_mut().for_each(resolve);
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
    /// The release is generated on its own: its model has every type, shared
    /// with another release or not. [`Manifest::generate`] is what applies the
    /// manifest's `shared` table.
    ///
    /// # Errors
    ///
    /// Returns an error if a definition cannot be read or generation fails.
    pub fn generate(&self, generator: Generator) -> Result<Vec<Output>, String> {
        match generator {
            Generator::Types { level } => self
                .types
                .as_ref()
                .and_then(|types| Some((types, types.output.as_ref()?)))
                .map_or(Ok(vec![]), |(types, output)| {
                    types_outputs(
                        &self.name,
                        &Definitions::load(&types.inputs)?,
                        output,
                        level,
                        GenerationTarget::WholeModel,
                    )
                }),
            Generator::Operations => self.operations.as_ref().map_or(Ok(vec![]), |operations| {
                self.generate_operations(operations)
            }),
            Generator::SearchParamCardinality => self
                .search_param_cardinality
                .as_ref()
                .map_or(Ok(vec![]), generate_search_param_cardinality),
        }
    }

    fn generate_operations(&self, operations: &Operations) -> Result<Vec<Output>, String> {
        let generated = operation_definitions::generate_operation_definitions(
            &operation_definitions::Target::Release(&self.name),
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
        assert_eq!(types.output, Some(PathBuf::from("/repo/backend/model/r4")));
    }

    const SHARED: &str = r#"
        [workspace.metadata.codegen.shared]
        releases = ["r4", "r5"]
        output = "model/shared"

        [workspace.metadata.codegen.release.r4.types]
        inputs = []
        output = "model/r4"
    "#;

    /// `SHARED` with an `r5` whose `types` table is `r5`.
    fn shared(r5: &str) -> Result<Manifest, String> {
        Manifest::parse(&format!("{SHARED}\n{r5}"), Path::new("/repo/backend"))
    }

    #[test]
    fn shared_types_are_compared_with_a_release_that_has_no_model() {
        let manifest =
            shared("[workspace.metadata.codegen.release.r5.types]\ninputs = []").unwrap();

        let shared = manifest.shared.unwrap();
        assert_eq!(shared.releases, ["r4", "r5"]);
        assert_eq!(shared.output, PathBuf::from("/repo/backend/model/shared"));
        assert_eq!(manifest.releases[1].types.as_ref().unwrap().output, None);
    }

    #[test]
    fn a_release_names_the_feature_its_model_is_compiled_with() {
        let manifest = shared(
            "[workspace.metadata.codegen.release.r5]\nfeature = \"r5\"\n\
             [workspace.metadata.codegen.release.r5.types]\ninputs = []\noutput = \"model/r5\"",
        )
        .unwrap();
        let feature = |name: &str| {
            manifest
                .releases
                .iter()
                .find(|release| release.name == name)
                .and_then(|release| release.feature.as_deref())
        };

        assert_eq!(feature("r5"), Some("r5"));
        // Without the key a release is in every build.
        assert_eq!(feature("r4"), None);
    }

    #[test]
    fn shared_types_need_the_types_of_every_release_they_list() {
        assert_eq!(
            shared("").unwrap_err(),
            "shared: the manifest has no release 'r5'"
        );
        assert_eq!(
            shared(
                "[workspace.metadata.codegen.release.r5.operations]\ninputs = []\noutput = \"x\""
            )
            .unwrap_err(),
            "shared: release 'r5' has no `types` table"
        );
    }

    #[test]
    fn the_oldest_release_sharing_types_needs_a_model() {
        let error = codegen(
            r#"
            [workspace.metadata.codegen.shared]
            releases = ["r4"]
            output = "model/shared"

            [workspace.metadata.codegen.release.r4.types]
            inputs = []
            "#,
        )
        .unwrap_err();

        assert_eq!(
            error,
            "shared: the oldest release, 'r4', has no `types.output`"
        );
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
