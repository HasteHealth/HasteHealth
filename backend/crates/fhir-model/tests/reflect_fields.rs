//! A generated type lists its fields by their FHIR element names, which are the
//! names it can be asked for, also where the Rust field is named otherwise
//! (`for_`, `type_`, `use_`, `identifier_`).

use haste_fhir_model::r4::generated::{
    resources::{DocumentManifestRelated, Patient, StructureDefinition, Task},
    types::{Address, ContactPoint, HumanName, Identifier, Reference},
};
use haste_reflect::MetaValue;

/// Every field `value` lists is one it can be fetched by.
fn lists_only_fields_it_has(value: &mut dyn MetaValue) {
    for field in value.fields() {
        assert!(
            value.get_field_mut(field).is_some(),
            "{} lists '{field}' and has no such field",
            value.fhir_type()
        );
    }
}

#[test]
fn every_listed_field_can_be_fetched() {
    lists_only_fields_it_has(&mut Task::default());
    lists_only_fields_it_has(&mut Patient::default());
    lists_only_fields_it_has(&mut StructureDefinition::default());
    lists_only_fields_it_has(&mut DocumentManifestRelated::default());
    lists_only_fields_it_has(&mut Identifier::default());
    lists_only_fields_it_has(&mut Reference::default());
    lists_only_fields_it_has(&mut HumanName::default());
    lists_only_fields_it_has(&mut Address::default());
    lists_only_fields_it_has(&mut ContactPoint::default());
}

#[test]
fn a_field_rust_names_otherwise_is_listed_by_its_element_name() {
    let listed = |value: &dyn MetaValue, field: &str| value.fields().contains(&field);

    assert!(listed(&Task::default(), "for"));
    assert!(!listed(&Task::default(), "for_"));
    assert!(listed(&DocumentManifestRelated::default(), "ref"));
    assert!(listed(&Patient::default(), "identifier"));
    assert!(listed(&StructureDefinition::default(), "abstract"));
    assert!(listed(&StructureDefinition::default(), "type"));
    assert!(listed(&Identifier::default(), "use"));
    assert!(listed(&Identifier::default(), "type"));
    assert!(listed(&Reference::default(), "type"));
    assert!(listed(&Reference::default(), "identifier"));
}
