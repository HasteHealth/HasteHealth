//! The HL7 tests as they are checked in under `backend/testdata/tx-ecosystem`:
//! which upstream files the enabled modes need, the manifest that pins their
//! bytes, and the import that copies them from an upstream checkout.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt::Write as _,
    path::Path,
};

/// What rewrites the directory, from `backend/`.
pub const IMPORT: &str = "bash scripts/tx_ecosystem_import.sh";

const MANIFEST: &str = "MANIFEST.sha256";
const SOURCE: &str = "SOURCE.md";

/// Imported whatever the modes: the licence, upstream's notes on the tests,
/// the index, and the profile of a test that names none.
const ALWAYS: [&str; 4] = [
    "LICENSE.txt",
    "tests/readme.md",
    "tests/test-cases.json",
    "tests/parameters-default.json",
];

fn in_modes(item: &Value, modes: &[&str]) -> bool {
    item.get("mode")
        .and_then(Value::as_str)
        .is_none_or(|mode| modes.contains(&mode))
}

/// The upstream files, by their path in the repository, that the suites and
/// tests of `modes` name: setup resources, profiles, and every request and
/// response with their `request:*` and `response:*` variants.
pub fn needed(cases: &Value, modes: &[&str]) -> BTreeSet<String> {
    let suites = cases
        .get("suites")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|suite| in_modes(suite, modes));
    let named = suites.flat_map(|suite| {
        let setup = suite
            .get("setup")
            .and_then(Value::as_array)
            .into_iter()
            .flatten();
        let tests = suite
            .get("tests")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|test| in_modes(test, modes))
            .filter_map(Value::as_object)
            .flatten()
            .filter(|(key, _)| {
                matches!(key.as_str(), "request" | "response" | "profile")
                    || key.starts_with("request:")
                    || key.starts_with("response:")
            })
            .map(|(_, file)| file);
        setup.chain(tests).filter_map(Value::as_str)
    });
    named
        .map(|file| format!("tests/{file}"))
        .chain(ALWAYS.map(str::to_string))
        .collect()
}

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .fold(String::with_capacity(64), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// Every file under `directory`, by its path from it with `/` between parts.
fn files(directory: &Path) -> Result<BTreeSet<String>, String> {
    fn walk(root: &Path, directory: &Path, found: &mut BTreeSet<String>) -> std::io::Result<()> {
        for entry in std::fs::read_dir(directory)? {
            let path = entry?.path();
            if path.is_dir() {
                walk(root, &path, found)?;
            } else if let Ok(relative) = path.strip_prefix(root) {
                found.insert(
                    relative
                        .components()
                        .map(|part| part.as_os_str().to_string_lossy())
                        .collect::<Vec<_>>()
                        .join("/"),
                );
            }
        }
        Ok(())
    }
    let mut found = BTreeSet::new();
    walk(directory, directory, &mut found)
        .map(|()| found)
        .map_err(|error| format!("{}: {error}", directory.display()))
}

fn read(directory: &Path, file: &str) -> Result<Vec<u8>, String> {
    std::fs::read(directory.join(file)).map_err(|error| format!("{file}: {error}"))
}

fn cases(directory: &Path) -> Result<Value, String> {
    let index = read(directory, "tests/test-cases.json")?;
    serde_json::from_slice(&index).map_err(|error| format!("tests/test-cases.json: {error}"))
}

/// The differences between what is checked in and what was imported: a file
/// whose bytes are not the manifest's, one that is missing or not listed, and
/// a manifest that is not what `modes` need. None when there are none.
pub fn check(directory: &Path, modes: &[&str]) -> Vec<String> {
    let verified = || -> Result<Vec<String>, String> {
        let manifest = String::from_utf8(read(directory, MANIFEST)?)
            .map_err(|error| format!("{MANIFEST}: {error}"))?;
        let listed = manifest
            .lines()
            .filter_map(|line| line.split_once("  "))
            .map(|(hash, file)| (file, hash))
            .collect::<BTreeMap<_, _>>();
        let present = files(directory)?;
        let needed = needed(&cases(directory)?, modes);

        let unlisted = present
            .iter()
            .filter(|file| !matches!(file.as_str(), MANIFEST | SOURCE))
            .filter(|file| !listed.contains_key(file.as_str()))
            .map(|file| format!("{file}: not in {MANIFEST}"));
        let changed =
            listed
                .iter()
                .filter_map(|(file, hash)| match std::fs::read(directory.join(file)) {
                    Ok(bytes) if sha256(&bytes) == *hash => None,
                    Ok(_) => Some(format!("{file}: not the bytes that were imported")),
                    Err(error) => Some(format!("{file}: {error}")),
                });
        let unneeded = listed
            .keys()
            .filter(|file| !needed.contains(**file))
            .map(|file| format!("{file}: imported, and no enabled mode names it"));
        let missing = needed
            .iter()
            .filter(|file| !listed.contains_key(file.as_str()))
            .map(|file| format!("{file}: an enabled mode names it, and it is not imported"));
        Ok(unlisted
            .chain(changed)
            .chain(unneeded)
            .chain(missing)
            .collect())
    };
    verified().unwrap_or_else(|error| vec![error])
}

/// Where the files came from, for [`import`] to record.
pub struct Upstream<'a> {
    pub repository: &'a str,
    pub commit: &'a str,
    /// How the runner differs from the upstream tester, as Markdown.
    pub differences: &'a str,
}

/// Makes `directory` the files of `source` (a checkout of the upstream
/// repository) that `modes` need, byte for byte, with their manifest and a
/// note of where they came from. A file no longer needed is removed.
pub fn import(
    source: &Path,
    directory: &Path,
    modes: &[&str],
    upstream: &Upstream<'_>,
) -> Result<usize, String> {
    let needed = needed(&cases(source)?, modes);
    let mut manifest = String::new();
    let mut size = 0;
    for file in &needed {
        let bytes = read(source, file)?;
        let target = directory.join(file);
        let parent = target.parent().ok_or("a file has a directory")?;
        std::fs::create_dir_all(parent).map_err(|error| format!("{file}: {error}"))?;
        std::fs::write(&target, &bytes).map_err(|error| format!("{file}: {error}"))?;
        let _ = writeln!(manifest, "{}  {file}", sha256(&bytes));
        size += bytes.len();
    }
    for stale in files(directory)?
        .iter()
        .filter(|file| !needed.contains(*file) && !matches!(file.as_str(), MANIFEST | SOURCE))
    {
        std::fs::remove_file(directory.join(stale)).map_err(|error| format!("{stale}: {error}"))?;
        // A directory the file leaves empty goes with it.
        let emptied = directory.join(stale);
        let _ = emptied
            .ancestors()
            .skip(1)
            .take_while(|ancestor| *ancestor != directory)
            .try_for_each(std::fs::remove_dir);
    }
    let write = |name: &str, text: &str| {
        std::fs::write(directory.join(name), text).map_err(|error| format!("{name}: {error}"))
    };
    write(MANIFEST, &manifest)?;
    write(SOURCE, &source_note(modes, needed.len(), size, upstream))?;
    Ok(needed.len())
}

fn source_note(modes: &[&str], count: usize, size: usize, upstream: &Upstream<'_>) -> String {
    let Upstream {
        repository,
        commit,
        differences,
    } = upstream;
    let modes = modes
        .iter()
        .map(|mode| format!("`{mode}`"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "# HL7 terminology ecosystem tests\n\
         \n\
         The test cases of the HL7 FHIR terminology ecosystem, the suite terminology\n\
         servers are certified with, as `haste-fhir-terminology` runs them\n\
         (`backend/crates/fhir-terminology/tests/tx_ecosystem.rs`).\n\
         \n\
         - Repository: <{repository}>\n\
         - Commit: `{commit}`\n\
         - Licence: CC0, upstream's `LICENSE.txt` beside this file\n\
         - Modes imported: {modes}, and the suites and tests without a mode\n\
         - Files: {count}, {size} bytes\n\
         \n\
         The files are unmodified and executed as they are. Each is byte for byte the\n\
         file of that commit, at the path it has upstream, and the runner reads them\n\
         where they lie: nothing is converted, reformatted or generated from them.\n\
         `MANIFEST.sha256` lists the SHA-256 of each, and the `corpus` test of the runner\n\
         fails when a file differs from it, is missing or is not listed. Git is told not\n\
         to normalise them (`.gitattributes`). Do not edit them. To move to another\n\
         commit or other modes, change the commit in the script or `MODES` in the runner\n\
         and import again, from `backend/`:\n\
         \n\
         ```bash\n\
         {IMPORT}\n\
         ```\n\
         \n\
         ## What is imported\n\
         \n\
         `tests/test-cases.json` whole, `tests/readme.md`, `LICENSE.txt`,\n\
         `tests/parameters-default.json`, and every file a suite or test of an imported\n\
         mode names: its setup resources, profiles, requests and responses, with each\n\
         `request:*` and `response:*` variant.\n\
         \n\
         Not imported: the files only other modes name (`snomed`, `loinc`, `tx.fhir.org`,\n\
         `icd-11` and the rest), `tx-source/`, and the `messages-*.json` files. Those hold\n\
         the wording of other servers, which the runner does not read, and\n\
         `messages-tx.fhir.org.json` and the other modes carry SNOMED CT and LOINC\n\
         content, which is under those terminologies' own terms.\n\
         \n\
         ## Where the runner is not the HL7 tester\n\
         \n\
         {differences}"
    )
}
