//! The `Reflect` derive on a struct with fields Rust cannot name as FHIR does.

use haste_reflect::{MetaValue, derive::Reflect};

#[derive(Reflect, Debug)]
#[fhir_type = "Task"]
struct Task {
    status: Option<String>,
    #[rename_field = "for"]
    for_: Option<String>,
    #[rename_field = "type"]
    type_: Vec<String>,
}

fn task() -> Task {
    Task {
        status: Some("draft".to_string()),
        for_: Some("Patient/1".to_string()),
        type_: vec!["a".to_string()],
    }
}

#[test]
fn a_renamed_field_is_listed_by_the_name_it_is_fetched_by() {
    assert_eq!(task().fields(), vec!["status", "for", "type"]);
}

#[test]
fn every_listed_field_can_be_fetched() {
    let mut task = task();
    for field in task.fields() {
        assert!(task.get_field(field).is_some(), "get_field({field})");
        assert!(
            task.get_field_mut(field).is_some(),
            "get_field_mut({field})"
        );
    }
}

#[test]
fn the_rust_identifier_of_a_renamed_field_is_not_its_name() {
    let mut task = task();
    assert!(task.get_field("for_").is_none());
    assert!(task.get_field_mut("type_").is_none());
}

#[test]
fn a_struct_flattens_to_itself() {
    let task = task();
    let mut out = Vec::new();
    task.flatten_into(&mut out);
    assert_eq!(out.len(), 1);
    assert!(out[0].as_any().is::<Task>());
}
