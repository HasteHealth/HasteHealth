//! Safe Harbor rules over the Synthea sample: a patient's whole record, 744
//! resources of 16 types.

mod common;

use common::{SAFE_HARBOR, SYNTHEA, compile, json, today};
use haste_deidentify::{Source, Trace};
use haste_fhir_model::Resource;
use haste_fhir_model::r4::generated::resources as r4;
use serde_json::Value;

fn transformed() -> Value {
    let mut bundle = common::resource(SYNTHEA);
    compile("redact", SAFE_HARBOR)
        .unwrap()
        .apply(&mut bundle, today())
        .unwrap();
    json(&bundle)
}

/// Every value in `value`, with the name of the element holding it.
fn values<'a>(name: &'a str, value: &'a Value, found: &mut Vec<(&'a str, &'a Value)>) {
    found.push((name, value));
    match value {
        Value::Object(fields) => fields.iter().for_each(|(name, v)| values(name, v, found)),
        Value::Array(items) => items.iter().for_each(|v| values(name, v, found)),
        _ => {}
    }
}

/// A date or time more exact than its year: `1984-03`, `1984-03-17`, or any
/// of those with a time.
fn finer_than_a_year(text: &str) -> bool {
    let bytes = text.as_bytes();
    let digits = |range: std::ops::Range<usize>| {
        bytes
            .get(range)
            .is_some_and(|part| part.iter().all(u8::is_ascii_digit))
    };
    digits(0..4) && bytes.get(4) == Some(&b'-') && digits(5..7)
}

#[test]
fn the_sample_has_what_safe_harbor_removes() {
    let sample: Value = serde_json::from_str(SYNTHEA).unwrap();
    let mut found = Vec::new();
    values("", &sample, &mut found);
    assert!(found.iter().any(|(name, _)| *name == "family"));
    assert!(found.iter().any(|(name, _)| *name == "telecom"));
    assert!(
        found
            .iter()
            .any(|(_, v)| v.as_str().is_some_and(finer_than_a_year))
    );
}

#[test]
fn no_names_contact_points_or_dates_finer_than_a_year_are_left() {
    let bundle = transformed();
    let mut found = Vec::new();
    values("", &bundle, &mut found);

    // The elements of a HumanName and of a ContactPoint, and the elements
    // that hold them, under whichever resource.
    for gone in [
        "name", "family", "given", "prefix", "suffix", "telecom", "text", "div",
    ] {
        let left: Vec<_> = found.iter().filter(|(name, _)| *name == gone).collect();
        assert!(left.is_empty(), "{gone}: {left:?}");
    }
    let dates: Vec<_> = found
        .iter()
        .filter(|(_, v)| v.as_str().is_some_and(finer_than_a_year))
        .collect();
    assert!(dates.is_empty(), "{dates:?}");

    // No string that named the patient is anywhere, in whichever element.
    let text = bundle.to_string();
    for name in ["Harris789", "Abdul218", "Beckie79", "DuBuque211", "Keebler"] {
        assert!(SYNTHEA.contains(name), "{name} is not in the sample");
        assert!(!text.contains(name), "{name} is left");
    }
}

#[test]
fn what_identifies_nobody_is_left() {
    let bundle = transformed();
    let resources: Vec<&Value> = bundle["entry"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| &entry["resource"])
        .collect();
    assert_eq!(resources.len(), 744);
    let of = |kind: &str| -> Vec<&Value> {
        resources
            .iter()
            .copied()
            .filter(|r| r["resourceType"] == kind)
            .collect()
    };

    let patient = of("Patient")[0];
    assert_eq!(patient["gender"], "male");
    assert_eq!(patient["birthDate"].as_str().map(str::len), Some(4));
    let address = &patient["address"][0];
    assert_eq!(address["state"], "MA");
    assert_eq!(address["postalCode"].as_str().map(str::len), Some(3));
    assert!(address.get("line").is_none() && address.get("city").is_none());
    let extensions: Vec<&str> = patient["extension"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["url"].as_str())
        .collect();
    assert_eq!(
        extensions,
        [
            "http://hl7.org/fhir/us/core/StructureDefinition/us-core-race",
            "http://hl7.org/fhir/us/core/StructureDefinition/us-core-birthsex"
        ]
    );

    let observations = of("Observation");
    assert_eq!(observations.len(), 289);
    for observation in &observations {
        assert_eq!(observation["status"], "final");
        assert!(observation["code"]["coding"][0]["code"].is_string());
        assert_eq!(
            observation["effectiveDateTime"].as_str().map(str::len),
            Some(4)
        );
        assert!(observation.get("issued").is_none());
        assert!(observation.get("subject").is_none());
    }
    assert!(
        observations
            .iter()
            .any(|o| o["valueQuantity"]["value"].is_number())
    );
}

#[test]
fn every_element_left_was_kept_by_a_rule() {
    let mut bundle = common::resource(SYNTHEA);
    let mut trace = Trace::default();
    compile("redact", SAFE_HARBOR)
        .unwrap()
        .observe(&mut bundle, today(), &mut trace)
        .unwrap();
    assert!(matches!(bundle, Resource::R4(r4::Resource::Bundle(_))));
    // Under a default of redact nothing is kept by default: what hits it is
    // what the policy does not speak of, and all of it is gone.
    assert!(
        trace
            .0
            .iter()
            .filter(|d| d.source == Source::Default)
            .all(|d| d.action == "redact")
    );
    assert!(trace.0.iter().any(|d| d.source == Source::Default));
}
