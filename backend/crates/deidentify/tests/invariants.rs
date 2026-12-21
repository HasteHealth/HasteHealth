//! What holds for every resource whatever the policy, checked over the
//! Synthea record and the example resources of the US Core and CARIN Blue
//! Button packages: extensions, primitives with extensions, contained
//! resources and choices of every kind.

mod common;

use common::{SAFE_HARBOR, SYNTHEA, compile, json, resource, today};
use haste_deidentify::CompiledPolicy;
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::{FHIRRelease, Resource};
use serde_json::Value;
use std::sync::LazyLock;

const EXAMPLES: [&str; 2] = [
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../artifacts/r4/hl7.fhir.us.core-7.0.0/example"
    ),
    concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../artifacts/r4/hl7.fhir.us.carin-bb/example"
    ),
];

/// A rule that matches nothing in the sample, for a policy that is only its
/// default.
const NONE: &str = r#"{"target":{"extension":"http://example.org/none"},"action":"redact"}"#;

/// The sample: each resource by a name to report it under.
static SAMPLE: LazyLock<Vec<(String, Resource)>> = LazyLock::new(|| {
    let Resource::R4(r4::Resource::Bundle(record)) = resource(SYNTHEA) else {
        panic!("the Synthea sample is a bundle")
    };
    let record = record
        .entry
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.resource)
        .enumerate()
        .map(|(index, resource)| (format!("synthea[{index}]"), Resource::R4(*resource)));
    let examples = EXAMPLES
        .iter()
        .flat_map(|directory| std::fs::read_dir(directory).unwrap())
        .filter_map(|file| {
            let file = file.unwrap();
            // The packages hold an index beside their resources.
            let resource = FHIRRelease::R4
                .parse_any_type(&std::fs::read(file.path()).ok()?)
                .ok()?;
            Some((file.file_name().to_string_lossy().into_owned(), resource))
        });
    let sample: Vec<_> = record.chain(examples).collect();
    assert!(sample.len() >= 990, "{} resources read", sample.len());
    sample
});

fn applied(policy: &CompiledPolicy, resource: &Resource) -> Value {
    let mut resource = resource.clone();
    policy.apply(&mut resource, today()).unwrap();
    json(&resource)
}

/// Every string, number and boolean in `value`, with the name it is under.
fn values<'a>(name: &'a str, value: &'a Value, found: &mut Vec<(&'a str, &'a Value)>) {
    match value {
        Value::Object(members) => members
            .iter()
            .for_each(|(name, value)| values(name, value, found)),
        Value::Array(items) => items.iter().for_each(|value| values(name, value, found)),
        Value::Null => {}
        value => found.push((name, value)),
    }
}

#[test]
fn what_is_left_still_reads_as_a_resource() {
    let policies = [
        compile("redact", NONE).unwrap(),
        compile("keep", NONE).unwrap(),
        compile("redact", SAFE_HARBOR).unwrap(),
    ];
    for (name, resource) in SAMPLE.iter() {
        for policy in &policies {
            let left = applied(policy, resource);
            let read = FHIRRelease::R4
                .parse_any_type_value(left.clone())
                .unwrap_or_else(|error| panic!("{name}: {error}\n{left}"));
            assert_eq!(json(&read), left, "{name}");
        }
    }
}

#[test]
fn nothing_is_left_where_nothing_is_kept() {
    let policy = compile("redact", NONE).unwrap();
    for (name, resource) in SAMPLE.iter() {
        let left = applied(&policy, resource);
        let mut found = Vec::new();
        values("", &left, &mut found);
        // What stands in for the elements that cannot be absent says nothing.
        let told: Vec<_> = found
            .into_iter()
            .filter(|(name, value)| {
                !matches!(
                    (*name, value.as_str()),
                    ("resourceType", _)
                        | (
                            "url",
                            Some("http://hl7.org/fhir/StructureDefinition/data-absent-reason")
                        )
                        | ("valueCode", Some("masked"))
                )
            })
            .collect();
        assert!(told.is_empty(), "{name}: {told:?}");
    }
}

#[test]
fn nothing_changes_where_everything_is_kept() {
    let policy = compile("keep", NONE).unwrap();
    for (name, resource) in SAMPLE.iter() {
        assert_eq!(applied(&policy, resource), json(resource), "{name}");
    }
}
