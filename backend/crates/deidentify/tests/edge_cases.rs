//! The shapes of FHIR data that are easy to get wrong: primitives that carry
//! extensions, lists of primitives, choice elements, elements that cannot be
//! absent and elements that hold themselves.

mod common;

use common::{apply, compile, trace};
use haste_deidentify::Source;
use serde_json::{Value, json};

const NOTE: &str = r#"{"target":{"extension":"http://example.org/note"},"action":"keep"}"#;

/// A rule that matches nothing in these resources, for a policy that is only
/// its default.
const NONE: &str = r#"{"target":{"extension":"http://example.org/none"},"action":"redact"}"#;

const PATIENT: &str = r#"{
  "resourceType": "Patient",
  "gender": "female",
  "_gender": {"extension": [{"url": "http://example.org/note", "valueString": "self-reported"}]},
  "birthDate": "1984-03-07",
  "_birthDate": {"id": "bd1", "extension": [
    {"url": "http://hl7.org/fhir/StructureDefinition/patient-birthTime", "valueDateTime": "1984-03-07T14:35:00Z"},
    {"url": "http://example.org/note", "valueString": "born at home"}]},
  "name": [{"use": "official", "family": "Rivera",
    "given": ["Ana", "Maria", "Luz"],
    "_given": [null, {"id": "g2", "extension": [{"url": "http://example.org/note", "valueString": "Mari"}]}, null]}],
  "deceasedBoolean": false,
  "_deceasedBoolean": {"extension": [{"url": "http://example.org/other", "valueString": "confirmed"}]},
  "text": {"status": "generated", "div": "<div xmlns=\"http://www.w3.org/1999/xhtml\">Ana Rivera</div>"}
}"#;

const PROVENANCE: &str = r#"{
  "resourceType": "Provenance",
  "target": [{"reference": "Patient/1"}, {"reference": "Observation/2", "type": "Observation"}],
  "recorded": "2020-01-01T00:00:00Z",
  "agent": [
    {"who": {"reference": "Practitioner/9", "display": "Dr X"}},
    {"who": {"display": "Dr Y"}, "role": [{"text": "author"}]}]
}"#;

const ANSWERS: &str = r#"{
  "resourceType": "QuestionnaireResponse",
  "status": "completed",
  "item": [{"linkId": "1",
    "answer": [{"valueString": "a1", "item": [{"linkId": "1.1", "answer": [{"valueString": "a11"}]}]}],
    "item": [{"linkId": "1.2", "answer": [{"valueString": "a12"}]}]}]
}"#;

fn mask() -> Value {
    json!({"extension": [{
        "url": "http://hl7.org/fhir/StructureDefinition/data-absent-reason",
        "valueCode": "masked"
    }]})
}

fn note(text: &str) -> Value {
    json!({"extension": [{"url": "http://example.org/note", "valueString": text}]})
}

fn refused(rules: &str) -> String {
    compile("redact", rules).unwrap_err().to_string()
}

#[test]
fn an_extension_a_rule_keeps_stays_on_a_primitive_whose_value_goes() {
    let patient = apply("redact", NOTE, PATIENT);
    // The value and the id go by default, and so does the extension no rule
    // names.
    assert!(patient.get("birthDate").is_none());
    assert_eq!(patient["_birthDate"], note("born at home"));
    // Of a list the values that are left with nothing go.
    assert!(patient["name"][0].get("given").is_none());
    assert_eq!(patient["name"][0]["_given"], json!([note("Mari")]));
    // A code bound to a value set cannot give up its value alone.
    assert!(patient.get("gender").is_none() && patient.get("_gender").is_none());
    assert!(patient.get("deceasedBoolean").is_none() && patient.get("_deceasedBoolean").is_none());
}

#[test]
fn a_primitive_without_a_value_stays_for_the_extension_a_rule_keeps() {
    let absent = r#"{"resourceType": "Patient",
      "_gender": {"extension": [{"url": "http://example.org/note", "valueString": "asked, declined"}]},
      "_birthDate": {"extension": [{"url": "http://example.org/note", "valueString": "unknown"}]}}"#;
    let patient = apply("redact", NOTE, absent);
    assert_eq!(patient["_gender"], note("asked, declined"));
    assert_eq!(patient["_birthDate"], note("unknown"));

    assert_eq!(
        apply("redact", NONE, absent),
        json!({"resourceType": "Patient"})
    );
    assert_eq!(
        apply("keep", NONE, absent),
        common::json(&common::resource(absent))
    );
}

#[test]
fn a_rule_that_removes_a_primitive_removes_its_extensions() {
    let redact = format!(r#"{NOTE},{{"target":{{"path":"Patient.birthDate"}},"action":"redact"}}"#);
    let patient = apply("keep", &redact, PATIENT);
    assert!(patient.get("birthDate").is_none() && patient.get("_birthDate").is_none());

    let substitute = format!(
        r#"{NOTE},{{"target":{{"path":"Patient.birthDate"}},"action":"substitute","param":{{"value":"2000-01-01"}}}}"#
    );
    let patient = apply("keep", &substitute, PATIENT);
    assert_eq!(patient["birthDate"], "2000-01-01");
    assert!(patient.get("_birthDate").is_none());
}

#[test]
fn a_primitive_that_stays_has_each_extension_and_its_id_decided() {
    let rules = format!(
        r#"{NOTE},{{"target":{{"path":"Patient.birthDate"}},"action":"generalize","param":{{"to":"year"}}}}"#
    );
    let (patient, trace) = trace("redact", &rules, PATIENT);
    assert_eq!(patient["birthDate"], "1984");
    assert_eq!(patient["_birthDate"], note("born at home"));
    let decided = |path: &str| {
        trace
            .0
            .iter()
            .find(|d| d.path == path)
            .map(|d| (d.action, d.source))
    };
    assert_eq!(
        decided("Patient.birthDate.id"),
        Some(("redact", Source::Default))
    );
    assert_eq!(
        decided("Patient.birthDate.extension[0]"),
        Some(("redact", Source::Default))
    );
    assert_eq!(
        decided("Patient.birthDate.extension[1]"),
        Some(("keep", Source::Extension))
    );

    // Kept by a rule of its own, a primitive keeps its id.
    let patient = apply(
        "redact",
        r#"{"target":{"path":"Patient.birthDate"},"action":"keep"}"#,
        PATIENT,
    );
    assert_eq!(patient["_birthDate"], json!({"id": "bd1"}));
}

#[test]
fn a_path_does_not_reach_into_a_primitive_or_name_the_url_of_an_extension() {
    for inside in ["extension", "value", "id"] {
        let path = format!("Patient.birthDate.{inside}");
        assert_eq!(
            refused(&format!(
                r#"{{"target":{{"path":"{path}"}},"action":"keep"}}"#
            )),
            format!("DeidentificationPolicy.rule[0]: unknown element path '{path}'.")
        );
    }
    assert!(
        refused(r#"{"target":{"path":"Extension.url"},"action":"redact"}"#)
            .contains("target the extension by its url")
    );
}

#[test]
fn a_list_of_primitives_keeps_its_values_and_extensions_in_step() {
    let without = |name: &str| {
        let rules = format!(
            r#"{{"target":{{"path":"HumanName.given"}},"action":"generalize","param":{{"to":"truncate:20",
                "case":[{{"when":"$this = '{name}'","to":"redact"}}]}}}}"#
        );
        apply("keep", &rules, PATIENT)["name"][0].clone()
    };
    // The extension moves up with the value it is on.
    let name = without("Ana");
    assert_eq!(name["given"], json!(["Maria", "Luz"]));
    assert_eq!(name["_given"][0]["id"], "g2");
    assert_eq!(name["_given"][1], Value::Null);
    // And goes with it.
    let name = without("Maria");
    assert_eq!(name["given"], json!(["Ana", "Luz"]));
    assert!(name.get("_given").is_none());

    let rules = format!(r#"{NOTE},{{"target":{{"path":"HumanName.given"}},"action":"keep"}}"#);
    let name = apply("redact", &rules, PATIENT)["name"][0].clone();
    assert_eq!(name["given"], json!(["Ana", "Maria", "Luz"]));
    assert_eq!(name["_given"][1]["extension"][0]["valueString"], "Mari");
}

#[test]
fn a_rule_naming_one_type_of_a_choice_leaves_the_others_to_the_default() {
    let patient = apply(
        "redact",
        r#"{"target":{"path":"Patient.deceasedDateTime"},"action":"keep"}"#,
        PATIENT,
    );
    assert!(patient.get("deceasedBoolean").is_none());

    let patient = apply(
        "redact",
        r#"{"target":{"path":"Patient.deceasedBoolean"},"action":"keep"}"#,
        PATIENT,
    );
    assert_eq!(patient["deceasedBoolean"], false);
    assert!(patient.get("_deceasedBoolean").is_none());
}

#[test]
fn a_reduction_removes_the_value_of_a_choice_it_does_not_apply_to() {
    let observation = r#"{"resourceType": "Observation", "status": "final", "code": {"text": "t"},
      "effectivePeriod": {"start": "2020-05-04", "end": "2020-05-09"}}"#;
    let whole = apply(
        "redact",
        r#"{"target":{"path":"Observation.effective[x]"},"action":"generalize","param":{"to":"year"}}"#,
        observation,
    );
    assert!(whole.get("effectivePeriod").is_none());

    // The rules for the types inside it do reach it.
    let inside = apply(
        "redact",
        r#"{"target":{"type":"dateTime"},"action":"generalize","param":{"to":"year"}}"#,
        observation,
    );
    assert_eq!(
        inside["effectivePeriod"],
        json!({"start": "2020", "end": "2020"})
    );
}

#[test]
fn a_required_choice_is_masked_under_the_name_of_its_type() {
    let immunization = |occurrence: &str| {
        format!(
            r#"{{"resourceType": "Immunization", "status": "completed", "vaccineCode": {{"text": "flu"}},
              "patient": {{"reference": "Patient/p1"}}, {occurrence}}}"#
        )
    };
    let year = r#"{"target":{"path":"Immunization.occurrence[x]"},"action":"generalize","param":{"to":"year"}}"#;
    let dated = immunization(r#""occurrenceDateTime": "2021-02-03T09:00:00Z""#);
    assert_eq!(apply("redact", year, &dated)["occurrenceDateTime"], "2021");
    assert_eq!(apply("redact", NONE, &dated)["_occurrenceDateTime"], mask());
    // A value the reduction does not apply to is masked as well.
    let told = immunization(r#""occurrenceString": "last winter""#);
    let told = apply("redact", year, &told);
    assert!(told.get("occurrenceString").is_none());
    assert_eq!(told["_occurrenceString"], mask());

    let request = apply(
        "redact",
        NONE,
        r#"{"resourceType": "MedicationRequest", "status": "active", "intent": "order",
          "medicationCodeableConcept": {"text": "aspirin"}, "subject": {"reference": "Patient/p1"}}"#,
    );
    assert_eq!(request["medicationCodeableConcept"], mask());
}

#[test]
fn what_a_masked_element_cannot_be_without_is_masked_with_it() {
    let provenance = apply("redact", NONE, PROVENANCE);
    assert_eq!(provenance["target"], json!([mask()]));
    assert_eq!(provenance["_recorded"], mask());
    let mut agent = mask();
    agent["who"] = mask();
    assert_eq!(provenance["agent"], json!([agent]));

    let outcome = apply(
        "redact",
        NONE,
        r#"{"resourceType": "OperationOutcome", "issue": [
          {"severity": "error", "code": "invalid", "diagnostics": "Patient Ana"},
          {"severity": "warning", "code": "informational"}]}"#,
    );
    let mut issue = mask();
    issue["_severity"] = mask();
    issue["_code"] = mask();
    assert_eq!(outcome["issue"], json!([issue]));
}

#[test]
fn a_required_list_of_primitives_keeps_one_masked_value() {
    let parameter = r#"{"resourceType": "SearchParameter", "url": "http://example.org/sp", "name": "x",
      "status": "active", "description": "d", "code": "x", "base": ["Patient", "Observation"], "type": "token"}"#;
    let masked = apply("redact", NONE, parameter);
    assert!(masked.get("base").is_none());
    assert_eq!(masked["_base"], json!([mask()]));

    let kept = apply(
        "redact",
        r#"{"target":{"path":"SearchParameter.base"},"action":"keep"}"#,
        parameter,
    );
    assert_eq!(kept["base"], json!(["Patient", "Observation"]));
    assert!(kept.get("_base").is_none());
}

#[test]
fn a_masked_value_gives_way_to_one_that_stays() {
    let provenance = apply(
        "redact",
        r#"{"target":{"path":"Reference.type"},"action":"keep"}"#,
        PROVENANCE,
    );
    assert_eq!(provenance["target"], json!([{"type": "Observation"}]));

    let provenance = apply(
        "redact",
        r#"{"target":{"path":"Provenance.agent.who.display"},"action":"keep"}"#,
        PROVENANCE,
    );
    assert_eq!(
        provenance["agent"],
        json!([{"who": {"display": "Dr X"}}, {"who": {"display": "Dr Y"}}])
    );
}

#[test]
fn a_path_names_one_depth_of_an_element_that_holds_itself() {
    let answers = |rules: &str| {
        let response = apply("keep", rules, ANSWERS);
        let item = &response["item"][0];
        [
            item["answer"][0]["valueString"].clone(),
            item["answer"][0]["item"][0]["answer"][0]["valueString"].clone(),
            item["item"][0]["answer"][0]["valueString"].clone(),
        ]
    };
    assert_eq!(
        answers(
            r#"{"target":{"path":"QuestionnaireResponse.item.answer.value[x]"},"action":"redact"}"#
        ),
        [Value::Null, json!("a11"), json!("a12")]
    );
    assert_eq!(
        answers(
            r#"{"target":{"path":"QuestionnaireResponse.item.item.answer.value[x]"},"action":"redact"}"#
        ),
        [json!("a1"), json!("a11"), Value::Null]
    );
    // A rule for the type reaches every depth.
    assert_eq!(
        apply(
            "keep",
            r#"{"target":{"type":"string"},"action":"redact"}"#,
            ANSWERS
        ),
        json!({"resourceType": "QuestionnaireResponse", "status": "completed"})
    );
}

#[test]
fn an_element_named_like_a_keyword_of_the_language_is_reached() {
    let task = apply(
        "redact",
        r#"{"target":{"path":"Task.for"},"action":"keep"}"#,
        r#"{"resourceType": "Task", "status": "requested", "intent": "order",
          "for": {"reference": "Patient/p1"}}"#,
    );
    assert_eq!(task["for"], json!({"reference": "Patient/p1"}));

    let (patient, trace) = trace("redact", NONE, PATIENT);
    assert!(patient.get("name").is_none());
    assert!(trace.0.iter().any(|d| d.path == "Patient.name[0].use"));
}

#[test]
fn a_type_rule_matches_the_type_by_its_own_name() {
    let condition = r#"{"resourceType": "Condition", "subject": {"reference": "Patient/p1"},
      "onsetAge": {"value": 37, "unit": "a", "system": "http://unitsofmeasure.org", "code": "a"},
      "abatementAge": {"value": 93, "unit": "a", "system": "http://unitsofmeasure.org", "code": "a"}}"#;
    // An Age is a Quantity by descent, not by name.
    let by_quantity = apply(
        "redact",
        r#"{"target":{"type":"Quantity"},"action":"keep"}"#,
        condition,
    );
    assert!(by_quantity.get("onsetAge").is_none());

    let by_age = apply(
        "redact",
        r#"{"target":{"type":"Age"},"action":"generalize","param":{"to":"ageBand:10"}}"#,
        condition,
    );
    assert_eq!(by_age["onsetAge"]["value"], 30.0);
    assert_eq!(by_age["abatementAge"]["value"], 90.0);
}

#[test]
fn a_narrative_left_without_its_text_has_the_text_masked() {
    let patient = apply(
        "redact",
        r#"{"target":{"path":"Narrative.status"},"action":"keep"}"#,
        PATIENT,
    );
    assert_eq!(
        patient["text"],
        json!({"status": "generated", "_div": mask()})
    );
}
