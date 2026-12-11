//! The data types every FHIR version defines the same way are generated once,
//! and a version's module re-exports them: both paths name one type.

use std::any::TypeId;

use haste_fhir_model::r4::generated as r4;
use haste_fhir_model::shared::generated as shared;
use shared::terminology::{AddressUse, BoundCode, EventTiming, QuantityComparator, ValueSetDef};

#[test]
fn a_version_path_and_the_shared_path_name_one_type() {
    assert_eq!(
        TypeId::of::<r4::types::Coding>(),
        TypeId::of::<shared::types::Coding>()
    );
    assert_eq!(
        TypeId::of::<r4::types::FHIRString>(),
        TypeId::of::<shared::types::FHIRString>()
    );
    // The types generated inside a shared type are shared with it.
    assert_eq!(
        TypeId::of::<r4::types::TimingRepeatBoundsTypeChoice>(),
        TypeId::of::<shared::types::TimingRepeatBoundsTypeChoice>()
    );
    assert_eq!(
        TypeId::of::<r4::terminology::BoundCode<r4::terminology::AddressUse>>(),
        TypeId::of::<BoundCode<AddressUse>>()
    );
    // `Extension` is R4's, which the shared types hold.
    assert_eq!(
        TypeId::of::<r4::types::Extension>(),
        TypeId::of::<shared::types::Extension>()
    );
}

#[test]
fn a_shared_type_reads_and_writes_as_before() {
    let json = r#"{"value":2.5,"comparator":"<","unit":"mg"}"#;

    let quantity: r4::types::Quantity = serde_json::from_str(json).unwrap();

    assert_eq!(
        quantity.comparator.as_ref().and_then(BoundCode::as_str),
        Some("<")
    );
    assert_eq!(serde_json::to_string(&quantity).unwrap(), json);
}

/// R5 adds `ad` to quantity-comparator and `IMD` to event-timing. The shared
/// code types list them, and nothing that reads a code accepts them yet.
#[test]
fn a_code_a_later_version_added_is_listed_and_not_read() {
    assert_eq!(QuantityComparator::CODES, ["<", "<=", ">", ">=", "ad"]);
    assert_eq!(QuantityComparator::ADDED, [(4, "r5")]);
    assert!(AddressUse::ADDED.is_empty());

    let error = serde_json::from_str::<r4::types::Quantity>(r#"{"value":5,"comparator":"ad"}"#)
        .unwrap_err();
    assert!(
        error.to_string().contains("'ad' is not a valid code"),
        "{error}"
    );
    assert!(BoundCode::<QuantityComparator>::new("ad").is_none());
    assert!(BoundCode::<EventTiming>::new("IMD").is_none());

    // The codes every version has are read as before.
    for code in ["<", "<=", ">", ">="] {
        let read = BoundCode::<QuantityComparator>::new(code).unwrap();
        assert_eq!(read.as_str(), Some(code));
        assert_eq!(read.added_in(), None);
    }
    assert_eq!(
        BoundCode::<EventTiming>::new("WAKE").unwrap().as_str(),
        Some("WAKE")
    );

    // Its constructor names it, with the version it is from.
    assert_eq!(QuantityComparator::ad().as_str(), Some("ad"));
    assert_eq!(QuantityComparator::ad().added_in(), Some("r5"));
    assert_eq!(EventTiming::imd().added_in(), Some("r5"));
}
