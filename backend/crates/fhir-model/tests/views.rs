//! A view is what an engine reads of a resource, built from any release's.

use haste_fhir_model::{
    FHIRRelease, Resource,
    terminology::{
        BindingStrength, CodesystemContentMode, DiscriminatorType, SearchParamType,
        StructureDefinitionKind, TypeDerivationRule,
    },
    types::{FHIRCode, FHIRDateTime, FHIRString, FHIRUri},
    views::{ComposeRuleView, ConceptDesignation, ExpansionConcept, SearchParameterView},
};
use serde_json::{Value, json};

fn search_parameter(code: &str) -> Value {
    json!({
        "resourceType": "SearchParameter",
        "id": format!("Observation-{code}"),
        "url": format!("http://example.org/SearchParameter/Observation-{code}"),
        "name": code,
        "status": "active",
        "description": format!("The {code} of an observation"),
        "code": code,
        "base": ["Observation", "DiagnosticReport"],
        "type": "reference",
        "expression": format!("Observation.{code} | DiagnosticReport.{code}"),
        "target": ["Patient", "Group"]
    })
}

fn views(resource: Value) -> Vec<SearchParameterView> {
    SearchParameterView::all_in(FHIRRelease::R4.parse_any_type_value(resource).unwrap())
}

#[test]
fn a_search_parameter_is_viewed_with_what_a_search_reads() {
    let [view] = views(search_parameter("subject")).try_into().unwrap();

    assert_eq!(view.id.as_deref(), Some("Observation-subject"));
    assert_eq!(
        view.url.value.as_deref(),
        Some("http://example.org/SearchParameter/Observation-subject")
    );
    assert_eq!(view.name.value.as_deref(), Some("subject"));
    assert_eq!(view.code.value.as_deref(), Some("subject"));
    assert_eq!(
        view.description.value.as_deref(),
        Some("The subject of an observation")
    );
    assert_eq!(view.base, ["Observation", "DiagnosticReport"]);
    assert_eq!(view.type_, SearchParamType::reference());
    assert_eq!(
        view.expression.and_then(|expression| expression.value),
        Some("Observation.subject | DiagnosticReport.subject".to_string())
    );
    assert_eq!(view.target, ["Patient", "Group"]);
}

#[test]
fn a_parameter_that_declares_no_target_has_none() {
    let mut parameter = search_parameter("code");
    parameter.as_object_mut().unwrap().remove("target");

    let [view] = views(parameter).try_into().unwrap();

    assert!(view.target.is_empty());
}

/// A file of definitions is a Bundle: its search parameters are viewed, in
/// order, and what else it holds is passed over.
#[test]
fn the_search_parameters_of_a_bundle_are_viewed() {
    let bundle = json!({
        "resourceType": "Bundle",
        "type": "collection",
        "entry": [
            { "resource": search_parameter("subject") },
            { "resource": { "resourceType": "Patient", "id": "p" } },
            { "resource": search_parameter("code") },
            { "fullUrl": "urn:uuid:5b0a5b3c-6b3c-4a54-8f0b-9f6c3f0f8a11" }
        ]
    });

    let codes: Vec<_> = views(bundle)
        .into_iter()
        .map(|view| view.code.value.unwrap())
        .collect();

    assert_eq!(codes, ["subject", "code"]);
}

#[test]
fn any_other_resource_holds_no_search_parameter() {
    assert!(views(json!({ "resourceType": "Patient", "id": "p" })).is_empty());
}

fn resource(json: Value) -> Resource {
    FHIRRelease::R4.parse_any_type_value(json).unwrap()
}

fn profile() -> Resource {
    resource(json!({
        "resourceType": "StructureDefinition",
        "id": "example-patient",
        "url": "http://example.org/StructureDefinition/example-patient",
        "name": "ExamplePatient",
        "status": "active",
        "kind": "resource",
        "abstract": false,
        "type": "Patient",
        "baseDefinition": "http://hl7.org/fhir/StructureDefinition/Patient",
        "derivation": "constraint",
        "snapshot": { "element": [
            { "id": "Patient", "path": "Patient", "min": 0, "max": "*" },
            {
                "id": "Patient.identifier",
                "path": "Patient.identifier",
                "slicing": {
                    "discriminator": [{ "type": "value", "path": "system" }],
                    "rules": "open"
                },
                "min": 1,
                "max": "*",
                "type": [{ "code": "Identifier" }]
            },
            {
                "id": "Patient.identifier:mrn",
                "path": "Patient.identifier",
                "sliceName": "mrn",
                "min": 1,
                "max": "1",
                "type": [{
                    "code": "Identifier",
                    "profile": ["http://example.org/StructureDefinition/mrn"]
                }]
            },
            {
                "id": "Patient.identifier:mrn.system",
                "path": "Patient.identifier.system",
                "min": 1,
                "max": "1",
                "type": [{ "code": "uri" }],
                "fixedUri": "http://example.org/mrn"
            },
            {
                "id": "Patient.gender",
                "path": "Patient.gender",
                "min": 0,
                "max": "1",
                "type": [{ "code": "code" }],
                "patternCode": "female",
                "binding": {
                    "strength": "required",
                    "valueSet": "http://hl7.org/fhir/ValueSet/administrative-gender|4.0.1"
                }
            },
            {
                "id": "Patient.contact.organization",
                "path": "Patient.contact.organization",
                "contentReference": "#Patient.link",
                "slicing": { "rules": "open" }
            }
        ] }
    }))
}

#[test]
fn a_structure_definition_is_read_through_its_view() {
    let profile = profile();
    let view = profile.as_structure_definition().unwrap();

    assert_eq!(view.id(), Some("example-patient"));
    assert_eq!(
        view.url(),
        Some("http://example.org/StructureDefinition/example-patient")
    );
    assert_eq!(view.name(), Some("ExamplePatient"));
    assert_eq!(view.type_(), Some("Patient"));
    assert_eq!(*view.kind(), StructureDefinitionKind::resource());
    assert_eq!(view.is_abstract(), Some(false));
    assert_eq!(view.derivation(), Some(&TypeDerivationRule::constraint()));
    assert_eq!(
        view.base_definition(),
        Some("http://hl7.org/fhir/StructureDefinition/Patient")
    );
    assert_eq!(view.snapshot().unwrap().len(), 6);

    assert!(
        resource(json!({ "resourceType": "Patient" }))
            .as_structure_definition()
            .is_none()
    );
}

#[test]
fn a_structure_definition_without_a_snapshot_has_no_elements() {
    let definition = resource(json!({
        "resourceType": "StructureDefinition",
        "url": "http://example.org/StructureDefinition/bare",
        "name": "Bare",
        "status": "draft",
        "kind": "complex-type",
        "abstract": true,
        "type": "Bare"
    }));
    let view = definition.as_structure_definition().unwrap();

    assert!(view.snapshot().is_none());
    assert_eq!(view.id(), None);
    assert_eq!(view.derivation(), None);
    assert_eq!(view.base_definition(), None);
    assert_eq!(view.is_abstract(), Some(true));
}

#[test]
fn an_element_definition_is_read_through_its_view() {
    let profile = profile();
    let elements = profile
        .as_structure_definition()
        .unwrap()
        .snapshot()
        .unwrap();
    let [root, sliced, slice, system, gender, contact] = elements.as_slice() else {
        panic!("six elements");
    };

    // The root lists no types, and nothing else.
    assert_eq!(root.id(), Some("Patient"));
    assert_eq!(root.path(), Some("Patient"));
    assert_eq!((root.min(), root.max()), (Some(0), Some("*")));
    assert!(root.types().is_none());
    assert!(root.slice_name().is_none() && root.slicing().is_none());
    assert!(root.fixed().is_none() && root.pattern().is_none());
    assert!(root.binding().is_none() && root.content_reference().is_none());

    let discriminators = sliced.slicing().unwrap().discriminators.unwrap();
    assert_eq!(discriminators.len(), 1);
    assert_eq!(*discriminators[0].type_, DiscriminatorType::value());
    assert_eq!(discriminators[0].path, Some("system"));
    assert_eq!(sliced.types().unwrap()[0].code, Some("Identifier"));
    assert!(sliced.types().unwrap()[0].profiles.is_empty());

    assert_eq!(slice.slice_name(), Some("mrn"));
    assert_eq!((slice.min(), slice.max()), (Some(1), Some("1")));
    assert_eq!(
        slice.types().unwrap()[0].profiles,
        ["http://example.org/StructureDefinition/mrn"]
    );

    let binding = gender.binding().unwrap();
    assert_eq!(*binding.strength, BindingStrength::required());
    assert_eq!(
        binding.value_set,
        Some("http://hl7.org/fhir/ValueSet/administrative-gender|4.0.1")
    );

    assert_eq!(contact.content_reference(), Some("#Patient.link"));
    // Sliced, with no discriminator listed.
    assert!(contact.slicing().unwrap().discriminators.is_none());

    assert!(system.pattern().is_none() && gender.fixed().is_none());
}

/// A fixed or pattern value is a copy of the value the element holds,
/// reflected as that value: its own type, with its own fields.
#[test]
fn a_fixed_or_pattern_value_reflects_as_the_value_it_holds() {
    let profile = profile();
    let elements = profile
        .as_structure_definition()
        .unwrap()
        .snapshot()
        .unwrap();

    let fixed = elements[3].fixed().unwrap();
    let fixed = fixed.value();
    assert_eq!(fixed.fhir_type(), "uri");
    assert_eq!(
        fixed
            .get_field("value")
            .and_then(|value| value.as_any().downcast_ref::<String>())
            .map(String::as_str),
        Some("http://example.org/mrn")
    );

    let pattern = elements[4].pattern().unwrap();
    let pattern = pattern.value();
    assert_eq!(pattern.fhir_type(), "code");
    assert_eq!(
        pattern
            .get_field("value")
            .and_then(|value| value.as_any().downcast_ref::<String>())
            .map(String::as_str),
        Some("female")
    );
}

#[test]
fn a_value_set_is_read_through_its_view() {
    let value_set = resource(json!({
        "resourceType": "ValueSet",
        "url": "http://example.org/ValueSet/example",
        "status": "active",
        "compose": {
            "include": [
                {
                    "system": "http://example.org/CodeSystem/a",
                    "concept": [{ "code": "one" }, { "code": "two", "display": "Two" }]
                },
                { "system": "http://example.org/CodeSystem/b" },
                {
                    "system": "http://example.org/CodeSystem/c",
                    "filter": [{ "property": "concept", "op": "is-a", "value": "root" }]
                },
                { "valueSet": ["http://example.org/ValueSet/other|1.0", "http://example.org/ValueSet/more"] }
            ],
            "exclude": [{
                "system": "http://example.org/CodeSystem/a",
                "concept": [{ "code": "two" }]
            }]
        }
    }));
    let compose = value_set.as_value_set().unwrap().compose().unwrap();
    let [listed, whole, filtered, included] = compose.include.as_slice() else {
        panic!("four includes");
    };

    assert_eq!(
        listed.system.and_then(|system| system.value.as_deref()),
        Some("http://example.org/CodeSystem/a")
    );
    assert_eq!(codes(listed), Some(vec!["one", "two"]));
    let displays: Vec<_> = listed
        .concepts
        .as_ref()
        .unwrap()
        .iter()
        .map(|c| c.display.map(|d| d.value.as_deref().unwrap()))
        .collect();
    assert_eq!(displays, [None, Some("Two")]);
    assert!(!listed.has_filter && listed.value_sets.is_empty());

    // No concept listed: every code of the system.
    assert!(whole.concepts.is_none() && !whole.has_filter);

    assert!(filtered.has_filter && filtered.concepts.is_none());

    assert!(included.system.is_none());
    assert_eq!(
        included.value_sets,
        [
            "http://example.org/ValueSet/other|1.0",
            "http://example.org/ValueSet/more"
        ]
    );

    assert_eq!(compose.exclude.len(), 1);
    assert_eq!(codes(&compose.exclude[0]), Some(vec!["two"]));
    assert_eq!(
        value_set.as_value_set().unwrap().url(),
        Some("http://example.org/ValueSet/example")
    );
}

/// The codes an include or exclude lists.
fn codes<'a>(rule: &ComposeRuleView<'a>) -> Option<Vec<&'a str>> {
    rule.concepts.as_ref().map(|concepts| {
        concepts
            .iter()
            .map(|concept| concept.code.value.as_deref().unwrap())
            .collect()
    })
}

#[test]
fn a_value_set_without_a_compose_has_no_rules() {
    let value_set = resource(json!({
        "resourceType": "ValueSet",
        "url": "http://example.org/ValueSet/expanded",
        "status": "active"
    }));

    assert!(value_set.as_value_set().unwrap().compose().is_none());
    assert!(
        resource(json!({ "resourceType": "Patient" }))
            .as_value_set()
            .is_none()
    );
}

fn code_system() -> Resource {
    resource(json!({
        "resourceType": "CodeSystem",
        "url": "http://example.org/CodeSystem/a",
        "version": "1.0.0",
        "status": "active",
        "content": "complete",
        "concept": [
            {
                "code": "one",
                "display": "One",
                "definition": "The first.",
                "designation": [{ "language": "fr", "value": "Un" }],
                "concept": [{ "code": "one-a" }, { "code": "one-b", "display": "One B" }]
            },
            { "code": "two" }
        ]
    }))
}

#[test]
fn a_code_system_is_read_through_its_view() {
    let code_system = code_system();
    let view = code_system.as_code_system().unwrap();

    assert_eq!(view.url(), Some("http://example.org/CodeSystem/a"));
    assert_eq!(view.version(), Some("1.0.0"));
    assert_eq!(*view.content(), CodesystemContentMode::complete());

    let concepts = view.concepts();
    let [one, two] = concepts.as_slice() else {
        panic!("two concepts");
    };
    assert_eq!(one.code().value.as_deref(), Some("one"));
    assert_eq!(one.display().and_then(|d| d.value.as_deref()), Some("One"));
    let designations = one.designations().unwrap();
    assert_eq!(designations.len(), 1);
    assert_eq!(
        designations[0]
            .language
            .as_ref()
            .and_then(|l| l.value.as_deref()),
        Some("fr")
    );
    assert_eq!(designations[0].value.value.as_deref(), Some("Un"));

    let nested: Vec<_> = one
        .concepts()
        .unwrap()
        .iter()
        .map(|concept| concept.code().value.clone().unwrap())
        .collect();
    assert_eq!(nested, ["one-a", "one-b"]);

    // Nothing listed is `None`, not empty.
    assert!(two.display().is_none() && two.designations().is_none() && two.concepts().is_none());

    assert!(
        resource(json!({ "resourceType": "Patient" }))
            .as_code_system()
            .is_none()
    );
}

#[test]
fn a_code_system_without_concepts_has_none() {
    let code_system = resource(json!({
        "resourceType": "CodeSystem",
        "url": "http://example.org/CodeSystem/empty",
        "status": "active",
        "content": "not-present"
    }));

    let view = code_system.as_code_system().unwrap();
    assert!(view.concepts().is_empty());
    assert_eq!(view.version(), None);
    assert_eq!(*view.content(), CodesystemContentMode::not_present());
}

/// The release's ValueSet with the expansion an engine computed: a copy of
/// the value set, its other elements as they were.
#[test]
fn an_expansion_is_built_as_the_value_sets_release() {
    let value_set = resource(json!({
        "resourceType": "ValueSet",
        "id": "vs",
        "url": "http://example.org/ValueSet/example",
        "status": "active",
        "compose": { "include": [{ "system": "http://example.org/CodeSystem/a" }] }
    }));
    let text = |value: &str| {
        Some(Box::new(FHIRString {
            value: Some(value.to_string()),
            ..Default::default()
        }))
    };
    let concept = |code: &str| ExpansionConcept {
        system: Some(Box::new(FHIRUri {
            value: Some("http://example.org/CodeSystem/a".to_string()),
            ..Default::default()
        })),
        code: Some(Box::new(FHIRCode {
            value: Some(code.to_string()),
            ..Default::default()
        })),
        ..Default::default()
    };
    let contains = vec![ExpansionConcept {
        version: text("1.0.0"),
        display: text("One"),
        designation: Some(vec![ConceptDesignation {
            id: None,
            extension: None,
            modifier_extension: None,
            language: Some(Box::new(FHIRCode {
                value: Some("fr".to_string()),
                ..Default::default()
            })),
            use_: None,
            value: text("Un").unwrap(),
        }]),
        contains: Some(vec![concept("one-a")]),
        ..concept("one")
    }];
    let timestamp: FHIRDateTime =
        serde_json::from_value(json!("2026-12-15T10:00:00+00:00")).unwrap();

    let expanded = value_set
        .as_value_set()
        .unwrap()
        .expanded(contains, timestamp);

    assert_eq!(expanded.release(), FHIRRelease::R4);
    assert_eq!(
        serde_json::to_value(&expanded).unwrap(),
        json!({
            "resourceType": "ValueSet",
            "id": "vs",
            "url": "http://example.org/ValueSet/example",
            "status": "active",
            "compose": { "include": [{ "system": "http://example.org/CodeSystem/a" }] },
            "expansion": {
                "timestamp": "2026-12-15T10:00:00+00:00",
                "contains": [{
                    "system": "http://example.org/CodeSystem/a",
                    "version": "1.0.0",
                    "code": "one",
                    "display": "One",
                    "designation": [{ "language": "fr", "value": "Un" }],
                    "contains": [{ "system": "http://example.org/CodeSystem/a", "code": "one-a" }]
                }]
            }
        })
    );
}

#[test]
fn a_capability_statement_lists_the_types_it_serves() {
    let statement = FHIRRelease::R4
        .parse_any_type_value(json!({
            "resourceType": "CapabilityStatement",
            "status": "active",
            "date": "2025",
            "kind": "capability",
            "fhirVersion": "4.0.1",
            "format": ["application/fhir+json"],
            "rest": [
                {
                    "mode": "server",
                    "resource": [
                        {
                            "type": "Patient",
                            "searchParam": [
                                { "name": "name", "type": "string" },
                                { "name": "birthdate", "type": "date" }
                            ]
                        },
                        { "type": "Observation" }
                    ]
                },
                { "mode": "client", "resource": [{ "type": "Encounter" }] }
            ]
        }))
        .unwrap();

    let view = statement.as_capability_statement().unwrap();
    let resources = view.resources();

    assert_eq!(
        resources
            .iter()
            .map(|resource| resource.type_)
            .collect::<Vec<_>>(),
        [Some("Patient"), Some("Observation"), Some("Encounter")]
    );
    let names: Vec<_> = resources[0]
        .search_params
        .unwrap()
        .iter()
        .map(|parameter| parameter.name.value.as_deref().unwrap())
        .collect();
    assert_eq!(names, ["name", "birthdate"]);
    assert_eq!(
        resources[0].search_params.unwrap()[1].type_,
        SearchParamType::date()
    );
    // A type listed without search parameters has none, not an empty list.
    assert!(resources[1].search_params.is_none());

    let patient = FHIRRelease::R4
        .parse_any_type(br#"{"resourceType":"Patient"}"#)
        .unwrap();
    assert!(patient.as_capability_statement().is_none());
}
