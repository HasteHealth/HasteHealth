//! What the tests and the benchmark share: the schema of the embedded
//! definitions, and policies and resources from JSON.

#![allow(dead_code, reason = "each test binary uses a part of this")]

use chrono::NaiveDate;
use haste_artifacts::ARTIFACT_RESOURCES;
use haste_deidentify::{CompiledPolicy, PolicyError, Schema, Trace};
use haste_fhir_model::r4::generated::resources as r4;
use haste_fhir_model::r4::generated::resources::DeidentificationPolicy;
use haste_fhir_model::{FHIRRelease, Resource};
use serde_json::Value;
use std::sync::LazyLock;

pub static SCHEMA: LazyLock<Schema> = LazyLock::new(|| {
    Schema::new(ARTIFACT_RESOURCES.iter().filter_map(|r| match r {
        r4::Resource::StructureDefinition(definition) => Some(definition),
        _ => None,
    }))
});

pub const SYNTHEA: &str =
    include_str!("../../../fhir-model/benches/fixtures/synthea_transaction_bundle.json");

/// The rules a Safe Harbor policy has for what this engine can do without a
/// key: names, contact points and narrative go, dates keep their year, a ZIP
/// code its first three digits, and what identifies nobody is kept.
pub const SAFE_HARBOR: &str = r#"
    {"target":{"type":"HumanName"},"action":"redact"},
    {"target":{"type":"ContactPoint"},"action":"redact"},
    {"target":{"type":"Identifier"},"action":"redact"},
    {"target":{"type":"Narrative"},"action":"redact"},
    {"target":{"type":"Attachment"},"action":"redact"},
    {"target":{"type":"date"},"action":"generalize","param":{"to":"year",
        "case":[{"when":"$this <= today() - 90 years","to":"redact"}]}},
    {"target":{"type":"dateTime"},"action":"generalize","param":{"to":"year"}},
    {"target":{"type":"instant"},"action":"redact"},
    {"target":{"path":"Address.state"},"action":"keep"},
    {"target":{"path":"Address.country"},"action":"keep"},
    {"target":{"path":"Address.postalCode"},"action":"generalize","param":{"to":"zip3"}},
    {"target":{"type":"Coding"},"action":"keep"},
    {"target":{"type":"Quantity"},"action":"keep"},
    {"target":{"type":"code"},"action":"keep"},
    {"target":{"type":"boolean"},"action":"keep"},
    {"target":{"type":"integer"},"action":"keep"},
    {"target":{"type":"decimal"},"action":"keep"},
    {"target":{"type":"positiveInt"},"action":"keep"},
    {"target":{"type":"unsignedInt"},"action":"keep"},
    {"target":{"extension":"http://hl7.org/fhir/us/core/StructureDefinition/us-core-race"},"action":"keep"},
    {"target":{"extension":"http://hl7.org/fhir/us/core/StructureDefinition/us-core-birthsex"},"action":"keep"}
"#;

pub fn today() -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, 6, 15).unwrap()
}

pub fn policy_resource(default: &str, rules: &str) -> DeidentificationPolicy {
    serde_json::from_str(&format!(
        r#"{{"resourceType":"DeidentificationPolicy","url":"http://x/p","version":"1.0.0",
        "status":"active","default":"{default}","rule":[{rules}]}}"#
    ))
    .unwrap()
}

pub fn compile(default: &str, rules: &str) -> Result<CompiledPolicy, PolicyError> {
    CompiledPolicy::compile(&SCHEMA, &policy_resource(default, rules))
}

pub fn resource(json: &str) -> Resource {
    FHIRRelease::R4.parse_any_type(json.as_bytes()).unwrap()
}

pub fn json(resource: &Resource) -> Value {
    serde_json::to_value(resource).unwrap()
}

/// Applies the policy of `rules` to the resource in `input`.
pub fn apply(default: &str, rules: &str, input: &str) -> Value {
    let mut resource = resource(input);
    compile(default, rules)
        .unwrap()
        .apply(&mut resource, today())
        .unwrap();
    json(&resource)
}

/// As [`apply`], with every decision the walk made.
pub fn trace(default: &str, rules: &str, input: &str) -> (Value, Trace) {
    let mut resource = resource(input);
    let mut trace = Trace::default();
    compile(default, rules)
        .unwrap()
        .observe(&mut resource, today(), &mut trace)
        .unwrap();
    (json(&resource), trace)
}
