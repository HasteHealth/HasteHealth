//! What the walk does with the elements of a resource.

mod common;

use common::{apply, trace};
use haste_deidentify::Source;
use serde_json::{Value, json};

const MASKED: &str = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

const PATIENT: &str = r#"{
  "resourceType": "Patient",
  "id": "p1",
  "meta": {"versionId": "3", "lastUpdated": "2024-05-01T10:00:00Z"},
  "text": {"status": "generated", "div": "<div xmlns=\"http://www.w3.org/1999/xhtml\">Ann Example</div>"},
  "extension": [
    {"url": "http://hl7.org/fhir/us/core/StructureDefinition/us-core-race", "extension": [
      {"url": "ombCategory", "valueCoding": {"system": "urn:oid:2.16.840.1.113883.6.238", "code": "2054-5"}},
      {"url": "text", "valueString": "Black or African American"}]},
    {"url": "http://example.org/favourite-colour", "valueString": "teal"}
  ],
  "identifier": [{"system": "http://example.org/mrn", "value": "12345"}],
  "active": true,
  "name": [
    {"use": "official", "family": "Example", "given": ["Ann", "B."]},
    {"use": "nickname", "given": ["Annie"]}
  ],
  "telecom": [{"system": "phone", "value": "555-0100"}],
  "gender": "female",
  "birthDate": "1984-03-17",
  "_birthDate": {"extension": [
    {"url": "http://hl7.org/fhir/StructureDefinition/patient-birthTime", "valueDateTime": "1984-03-17T04:20:00Z"}]},
  "deceasedBoolean": false,
  "address": [{"line": ["1 Main St"], "city": "Cambridge", "state": "MA", "postalCode": "02139", "country": "US"}],
  "contact": [{"name": {"family": "Example", "given": ["Bob"]}, "gender": "male"}],
  "communication": [{"language": {"coding": [{"system": "urn:ietf:bcp:47", "code": "en"}], "text": "English"}, "preferred": true}]
}"#;

const OBSERVATION: &str = r#"{
  "resourceType": "Observation",
  "id": "o1",
  "contained": [{"resourceType": "Patient", "id": "inner", "name": [{"family": "Inner"}], "gender": "male"}],
  "status": "final",
  "code": {
    "coding": [{"system": "http://loinc.org", "code": "8302-2", "display": "Body Height",
                "extension": [{"url": "http://example.org/note", "valueString": "seen by Dr. Who"}]}],
    "text": "Body Height"},
  "subject": {"reference": "Patient/p1", "display": "Ann Example"},
  "effectiveDateTime": "1992-04-10T04:14:47-04:00",
  "issued": "1992-04-10T04:14:47.085-04:00",
  "valueQuantity": {"value": 186, "unit": "cm", "system": "http://unitsofmeasure.org", "code": "cm"},
  "component": [{"code": {"text": "systolic"}, "valueQuantity": {"value": 120, "unit": "mmHg"}}]
}"#;

fn masked(element: &Value) -> bool {
    element["extension"] == json!([{"url": MASKED, "valueCode": "masked"}])
}

#[test]
fn the_default_decides_what_no_rule_matches() {
    assert_eq!(
        apply("redact", "", PATIENT),
        json!({"resourceType": "Patient"})
    );
    assert_eq!(
        apply("keep", "", PATIENT),
        common::json(&common::resource(PATIENT))
    );
}

#[test]
fn a_required_element_is_masked_not_removed() {
    let observation = apply("redact", "", OBSERVATION);
    assert_eq!(observation.as_object().unwrap().len(), 3, "{observation}");
    assert!(observation.get("status").is_none());
    assert!(masked(&observation["_status"]));
    assert!(masked(&observation["code"]));
    assert_eq!(observation["code"].as_object().unwrap().len(), 1);

    // What is left reads back as a resource.
    let text = observation.to_string();
    assert_eq!(common::json(&common::resource(&text)), observation);
}

#[test]
fn a_required_element_inside_a_kept_one_is_masked() {
    let patient = apply(
        "redact",
        r#"{"target":{"path":"Patient.communication.preferred"},"action":"keep"}"#,
        PATIENT,
    );
    let communication = &patient["communication"][0];
    assert_eq!(communication["preferred"], true);
    assert!(masked(&communication["language"]));
}

#[test]
fn a_required_list_keeps_one_masked_value() {
    let composition = r#"{"resourceType":"Composition","status":"final",
        "type":{"text":"note"},"date":"2020-01-01","title":"A note",
        "author":[{"reference":"Practitioner/1"},{"reference":"Practitioner/2"}]}"#;
    let all_gone = apply(
        "redact",
        r#"{"target":{"path":"Composition.title"},"action":"keep"}"#,
        composition,
    );
    assert_eq!(all_gone["author"].as_array().unwrap().len(), 1);
    assert!(masked(&all_gone["author"][0]));

    // With a value that stays there is nothing to mask.
    let one_stays = apply(
        "redact",
        r#"{"target":{"path":"Reference.reference"},"action":"generalize",
            "param":{"case":[{"when":"$this = 'Practitioner/2'","to":"keep"}]}}"#,
        composition,
    );
    assert_eq!(
        one_stays["author"],
        json!([{"reference": "Practitioner/2"}])
    );
}

#[test]
fn a_type_rule_reaches_every_element_of_the_type() {
    let patient = apply(
        "keep",
        r#"{"target":{"type":"HumanName"},"action":"redact"}"#,
        PATIENT,
    );
    assert!(patient.get("name").is_none());
    assert_eq!(patient["contact"], json!([{"gender": "male"}]));
    assert_eq!(patient["gender"], "female");
}

#[test]
fn a_path_rule_wins_over_a_type_rule() {
    let patient = apply(
        "redact",
        r#"{"target":{"type":"string"},"action":"redact"},
           {"target":{"type":"code"},"action":"keep"},
           {"target":{"path":"HumanName.family"},"action":"keep"},
           {"target":{"path":"Patient.contact.name.family"},"action":"substitute","param":{"value":"Kin"}}"#,
        PATIENT,
    );
    // A path from a datatype holds wherever the datatype is, and a path that
    // reaches into one from a resource holds over it there.
    assert_eq!(
        patient["name"],
        json!([{"use": "official", "family": "Example"}, {"use": "nickname"}])
    );
    assert_eq!(patient["contact"][0]["name"], json!({"family": "Kin"}));
}

#[test]
fn keep_holds_for_what_is_under_the_element() {
    let rules = r#"{"target":{"path":"Observation.code"},"action":"keep"}"#;
    let observation = apply("redact", rules, OBSERVATION);
    assert_eq!(
        observation["code"],
        json!({"coding": [{"system": "http://loinc.org", "code": "8302-2", "display": "Body Height"}],
               "text": "Body Height"})
    );
    // The same element elsewhere is not kept.
    assert!(observation.get("component").is_none());

    // A rule for an element under it still applies there.
    let observation = apply(
        "redact",
        &format!(r#"{rules},{{"target":{{"type":"string"}},"action":"redact"}}"#),
        OBSERVATION,
    );
    assert_eq!(
        observation["code"],
        json!({"coding": [{"system": "http://loinc.org", "code": "8302-2"}]})
    );
}

#[test]
fn an_extension_is_kept_by_its_url_only() {
    let patient = apply(
        "redact",
        r#"{"target":{"extension":"http://hl7.org/fhir/us/core/StructureDefinition/us-core-race"},"action":"keep"}"#,
        PATIENT,
    );
    // With what is nested in it, which is part of it.
    let given = serde_json::from_str::<Value>(PATIENT).unwrap();
    assert_eq!(patient["extension"], json!([given["extension"][0]]));

    // An extension no rule names is not kept by a keep above it.
    let observation = apply(
        "redact",
        r#"{"target":{"path":"Observation.code"},"action":"keep"}"#,
        OBSERVATION,
    );
    assert!(observation["code"]["coding"][0].get("extension").is_none());

    // Nor is one on a primitive that is kept.
    let patient = apply(
        "redact",
        r#"{"target":{"path":"Patient.birthDate"},"action":"keep"}"#,
        PATIENT,
    );
    assert_eq!(patient["birthDate"], "1984-03-17");
    assert!(patient.get("_birthDate").is_none());

    let patient = apply(
        "redact",
        r#"{"target":{"path":"Patient.birthDate"},"action":"keep"},
           {"target":{"extension":"http://hl7.org/fhir/StructureDefinition/patient-birthTime"},"action":"keep"}"#,
        PATIENT,
    );
    assert_eq!(
        patient["_birthDate"]["extension"][0]["valueDateTime"],
        "1984-03-17T04:20:00+00:00"
    );
}

#[test]
fn an_extension_left_without_content_is_removed() {
    let patient = apply(
        "redact",
        r#"{"target":{"extension":"http://example.org/favourite-colour"},"action":"keep"},
           {"target":{"type":"string"},"action":"redact"}"#,
        PATIENT,
    );
    assert!(patient.get("extension").is_none(), "{patient}");
}

#[test]
fn an_extension_rule_can_redact_under_a_default_of_keep() {
    let patient = apply(
        "keep",
        r#"{"target":{"extension":"http://example.org/favourite-colour"},"action":"redact"}"#,
        PATIENT,
    );
    let extensions = patient["extension"].as_array().unwrap();
    assert_eq!(extensions.len(), 1);
    assert!(
        extensions[0]["url"]
            .as_str()
            .unwrap()
            .ends_with("us-core-race")
    );
}

#[test]
fn a_choice_is_matched_by_type_or_as_a_whole() {
    let by_type = apply(
        "redact",
        r#"{"target":{"path":"Observation.valueQuantity"},"action":"keep"}"#,
        OBSERVATION,
    );
    assert_eq!(by_type["valueQuantity"]["value"], 186.0);
    let other_type = apply(
        "redact",
        r#"{"target":{"path":"Observation.valueString"},"action":"keep"}"#,
        OBSERVATION,
    );
    assert!(other_type.get("valueQuantity").is_none());
    let whole = apply(
        "keep",
        r#"{"target":{"path":"Observation.value[x]"},"action":"redact"},
           {"target":{"path":"Observation.valueQuantity"},"action":"keep"}"#,
        OBSERVATION,
    );
    assert_eq!(whole["valueQuantity"]["unit"], "cm");
    let into = apply(
        "redact",
        r#"{"target":{"path":"Observation.valueQuantity.value"},"action":"keep"}"#,
        OBSERVATION,
    );
    assert_eq!(into["valueQuantity"], json!({"value": 186.0}));
}

#[test]
fn a_path_from_a_base_type_holds_for_every_type_built_on_it() {
    let rules = r#"{"target":{"path":"Resource.id"},"action":"keep"}"#;
    let observation = apply("redact", rules, OBSERVATION);
    assert_eq!(observation["id"], "o1");
    assert_eq!(
        observation["contained"],
        json!([{"resourceType": "Patient", "id": "inner"}])
    );

    // The nearer type decides where both speak.
    let observation = apply(
        "redact",
        &format!(r#"{rules},{{"target":{{"path":"Patient.id"}},"action":"redact"}}"#),
        OBSERVATION,
    );
    assert_eq!(observation["id"], "o1");
    assert!(observation.get("contained").is_none());
}

#[test]
fn a_resource_inside_a_resource_is_walked_as_its_own_type() {
    let bundle = format!(
        r#"{{"resourceType":"Bundle","type":"collection","entry":[{{"resource":{PATIENT}}},{{"resource":{OBSERVATION}}}]}}"#
    );
    let bundle = apply(
        "redact",
        r#"{"target":{"path":"Patient.gender"},"action":"keep"},
           {"target":{"path":"Bundle.type"},"action":"keep"}"#,
        &bundle,
    );
    assert_eq!(bundle["type"], "collection");
    assert_eq!(
        bundle["entry"][0]["resource"],
        json!({"resourceType": "Patient", "gender": "female"})
    );
    // The observation's contained patient is a Patient too.
    assert_eq!(
        bundle["entry"][1]["resource"]["contained"],
        json!([{"resourceType": "Patient", "gender": "male"}])
    );
}

#[test]
fn substitute_replaces_a_value_or_a_whole_element() {
    let patient = apply(
        "redact",
        r#"{"target":{"type":"HumanName"},"action":"substitute","param":{"value":"{\"family\":\"Anonymous\"}"}},
           {"target":{"path":"Patient.birthDate"},"action":"substitute","param":{"value":"1900"}},
           {"target":{"path":"Resource.id"},"action":"substitute","param":{"value":"anonymous"}}"#,
        PATIENT,
    );
    assert_eq!(
        patient["name"],
        json!([{"family": "Anonymous"}, {"family": "Anonymous"}])
    );
    assert_eq!(patient["birthDate"], "1900");
    assert!(patient.get("_birthDate").is_none());
    assert_eq!(patient["id"], "anonymous");
}

#[test]
fn a_code_bound_to_a_value_set_is_redacted_where_it_cannot_be_replaced() {
    let patient = apply(
        "redact",
        r#"{"target":{"path":"Patient.gender"},"action":"substitute","param":{"value":"unknown"}}"#,
        PATIENT,
    );
    assert!(patient.get("gender").is_none());
}

#[test]
fn generalize_reduces_dates_ages_and_text() {
    let patient = apply(
        "redact",
        r#"{"target":{"type":"date"},"action":"generalize","param":{"to":"year"}},
           {"target":{"path":"Address.postalCode"},"action":"generalize","param":{"to":"zip3"}},
           {"target":{"path":"Address.city"},"action":"generalize","param":{"to":"truncate:3"}},
           {"target":{"path":"Resource.id"},"action":"generalize","param":{"to":"truncate:1"}}"#,
        PATIENT,
    );
    assert_eq!(patient["birthDate"], "1984");
    assert_eq!(
        patient["address"],
        json!([{"city": "Cam", "postalCode": "021"}])
    );
    assert_eq!(patient["id"], "p");

    let observation = apply(
        "redact",
        r#"{"target":{"type":"dateTime"},"action":"generalize","param":{"to":"yearMonth"}},
           {"target":{"path":"Observation.valueQuantity"},"action":"generalize","param":{"to":"ageBand:10"}}"#,
        OBSERVATION,
    );
    assert_eq!(observation["effectiveDateTime"], "1992-04");
    // Centimetres are not an age.
    assert!(observation.get("valueQuantity").is_none());
}

#[test]
fn a_case_decides_before_the_general_reduction() {
    let rules = |year: u16| {
        format!(
            r#"{{"target":{{"path":"Patient.birthDate"}},"action":"generalize","param":{{"to":"year",
            "case":[{{"when":"$this < @{year}-01-01","to":"redact"}},{{"when":"$this < @2000-01-01","to":"yearMonth"}}]}}}}"#
        )
    };
    assert_eq!(
        apply("redact", &rules(1940), PATIENT)["birthDate"],
        "1984-03"
    );
    assert!(
        apply("redact", &rules(1990), PATIENT)
            .get("birthDate")
            .is_none()
    );

    // A predicate can count from the day it is asked on.
    let aged = |years: u32| {
        format!(
            r#"{{"target":{{"path":"Patient.birthDate"}},"action":"generalize","param":{{"to":"year",
            "case":[{{"when":"$this <= today() - {years} years","to":"redact"}}]}}}}"#
        )
    };
    assert_eq!(apply("redact", &aged(90), PATIENT)["birthDate"], "1984");
    assert!(
        apply("redact", &aged(30), PATIENT)
            .get("birthDate")
            .is_none()
    );

    // Without a reduction for the rest, what no case holds for is redacted.
    let only_cases = r#"{"target":{"path":"Patient.birthDate"},"action":"generalize",
        "param":{"case":[{"when":"$this > @2000-01-01","to":"keep"}]}}"#;
    assert!(
        apply("redact", only_cases, PATIENT)
            .get("birthDate")
            .is_none()
    );

    // And so is a value a case cannot be decided for.
    let undecided = r#"{"target":{"path":"Patient.birthDate"},"action":"generalize",
        "param":{"to":"year","case":[{"when":"$this.toString()","to":"keep"}]}}"#;
    assert!(
        apply("redact", undecided, PATIENT)
            .get("birthDate")
            .is_none()
    );
}

#[test]
fn age_over_reduces_only_the_dates_of_the_old() {
    let rule = |age: u32| {
        format!(
            r#"{{"target":{{"path":"Patient.birthDate"}},"action":"generalize","param":{{"to":"year","ageOver":{age}}}}}"#
        )
    };
    // 42 on the day the tests count ages to.
    assert_eq!(
        apply("redact", &rule(89), PATIENT)["birthDate"],
        "1984-03-17"
    );
    assert_eq!(apply("redact", &rule(41), PATIENT)["birthDate"], "1984");
    assert_eq!(
        apply("redact", &rule(42), PATIENT)["birthDate"],
        "1984-03-17"
    );
}

#[test]
fn an_action_that_needs_a_key_redacts_until_there_is_one() {
    let patient = apply(
        "keep",
        r#"{"target":{"type":"Identifier"},"action":"cryptoHash","param":{"keep":["system"]}},
           {"target":{"type":"date"},"action":"dateShift","param":{"rangeDays":30}}"#,
        PATIENT,
    );
    assert!(patient.get("identifier").is_none());
    assert!(patient.get("birthDate").is_none());
    assert_eq!(patient["gender"], "female");
}

#[test]
fn a_walk_reports_what_decided_each_element() {
    let (_, trace) = trace(
        "redact",
        r#"{"target":{"path":"Patient.birthDate"},"action":"generalize","param":{"to":"year"}},
           {"target":{"type":"HumanName"},"action":"redact"},
           {"target":{"path":"Patient.communication"},"action":"keep"},
           {"target":{"extension":"http://hl7.org/fhir/us/core/StructureDefinition/us-core-race"},"action":"keep"}"#,
        PATIENT,
    );
    let decided = |path: &str| {
        trace
            .0
            .iter()
            .find(|d| d.path == path)
            .map(|d| (d.action, d.source))
            .unwrap_or_else(|| panic!("{path} is not in {:#?}", trace.0))
    };
    assert_eq!(decided("Patient.birthDate"), ("generalize", Source::Path));
    assert_eq!(decided("Patient.name[1]"), ("redact", Source::Type));
    assert_eq!(decided("Patient.extension[0]"), ("keep", Source::Extension));
    assert_eq!(
        decided("Patient.extension[0].extension[1].valueString"),
        ("keep", Source::Inherited)
    );
    assert_eq!(decided("Patient.communication[0]"), ("keep", Source::Path));
    assert_eq!(
        decided("Patient.communication[0].language.text"),
        ("keep", Source::Inherited)
    );
    // What hit the default is what a policy's author has to look at.
    let defaults: Vec<&str> = trace
        .0
        .iter()
        .filter(|d| d.source == Source::Default)
        .map(|d| d.path.as_str())
        .collect();
    for path in [
        "Patient.id",
        "Patient.gender",
        "Patient.extension[1]",
        "Patient.address[0].city",
        "Patient.birthDate.extension[0]",
    ] {
        assert!(defaults.contains(&path), "{path} is not in {defaults:#?}");
    }
    assert!(!defaults.iter().any(|path| path.starts_with("Patient.name")));
}
