//! The data types every FHIR version defines the same way are generated once,
//! and a version's module re-exports them: both paths name one type. A shared
//! value set has one path, the crate root's `terminology`.

use std::any::TypeId;

use haste_fhir_model::r4::generated as r4;
use haste_fhir_model::shared::generated as shared;
use haste_fhir_model::terminology::{
    AddressUse, BoundCode, EventTiming, QuantityComparator, ValueSetDef,
};
use haste_reflect::MetaValue;
use shared::FHIRRelease;
use shared::types::{Extension, ExtensionValueTypeChoice};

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
        TypeId::of::<shared::terminology::BoundCode<shared::terminology::AddressUse>>(),
        TypeId::of::<BoundCode<AddressUse>>()
    );
    // So is what is generated inside a resource, when the releases agree.
    assert_eq!(
        TypeId::of::<r4::resources::OperationOutcomeIssue>(),
        TypeId::of::<shared::resources::OperationOutcomeIssue>()
    );
    // `Extension` is shared, whatever release its value is of.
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
/// code types list them, and a code is read when the release being parsed has
/// it.
#[test]
fn a_code_a_later_release_added_is_read_in_that_release_only() {
    const AD: &str = r#"{"value":2.5,"comparator":"ad"}"#;

    // The codes R5 added come after R4's.
    assert_eq!(QuantityComparator::CODES, ["<", "<=", ">", ">=", "ad"]);
    assert_eq!(QuantityComparator::ADDED, [FHIRRelease::R5 as u8]);
    assert!(AddressUse::ADDED.is_empty());

    // Outside a resource there is no release, and only the codes every
    // release has are read.
    let refused = |json: &str| {
        let error = serde_json::from_str::<r4::types::Quantity>(json).unwrap_err();
        assert!(
            error.to_string().contains("'ad' is not a valid code"),
            "{error}"
        );
    };
    refused(AD);
    assert!(BoundCode::<QuantityComparator>::new("ad").is_none());
    assert!(BoundCode::<EventTiming>::new("IMD").is_none());

    // R4 does not have it, in a resource or parsed as R4 on its own.
    let observation = format!(
        r#"{{"resourceType":"Observation","status":"final","code":{{}},"valueQuantity":{AD}}}"#
    );
    let error = serde_json::from_str::<r4::resources::Observation>(&observation).unwrap_err();
    assert!(
        error.to_string().contains("'ad' is not a valid code"),
        "{error}"
    );
    {
        let _r4 = FHIRRelease::R4.enter();
        refused(AD);
    }

    // R5 has it.
    {
        let _r5 = FHIRRelease::R5.enter();
        let quantity = serde_json::from_str::<r4::types::Quantity>(AD).unwrap();
        assert_eq!(quantity.comparator, Some(QuantityComparator::ad()));
    }
    refused(AD);

    // The codes every release has are read as before.
    for code in ["<", "<=", ">", ">="] {
        let read = BoundCode::<QuantityComparator>::new(code).unwrap();
        assert_eq!(read.as_str(), Some(code));
        assert_eq!(read.added_in(), None);
    }

    assert_eq!(QuantityComparator::ad().added_in(), Some(FHIRRelease::R5));
    assert_eq!(EventTiming::imd().added_in(), Some(FHIRRelease::R5));
}

/// Source that names a code asks whether every release has it as a constant:
/// what `BoundCode::new` reads, and nothing else.
#[test]
fn whether_every_release_has_a_code_is_a_constant() {
    use haste_fhir_model::terminology::IssueType;

    const NOT_FOUND: bool = BoundCode::<IssueType>::every_release_has("not-found");
    // R5 added it.
    const SUCCESS: bool = BoundCode::<IssueType>::every_release_has("success");
    assert!(NOT_FOUND);
    assert!(!SUCCESS);

    let not_codes = ["", "not-foun", "not-found ", "Not-Found", "no-such-code"];
    for code in IssueType::CODES.iter().copied().chain(not_codes) {
        assert_eq!(
            BoundCode::<IssueType>::every_release_has(code),
            BoundCode::<IssueType>::new(code).is_some(),
            "{code}"
        );
    }
}

/// A value set only a resource binds is shared too. `IssueType` gains
/// `success` and `limited-filter` in R5.
#[test]
fn a_value_set_a_resource_binds_is_shared() {
    use haste_fhir_model::terminology::IssueType;

    assert_eq!(
        TypeId::of::<IssueType>(),
        TypeId::of::<shared::terminology::IssueType>()
    );
    assert_eq!(IssueType::success().added_in(), Some(FHIRRelease::R5));
    assert_eq!(IssueType::not_found().added_in(), None);
    assert_eq!(
        IssueType::CODES[IssueType::CODES.len() - 2..],
        ["limited-filter", "success"]
    );
    assert_eq!(IssueType::success().as_str(), Some("success"));
    assert_eq!(IssueType::value().as_str(), Some("value"));

    let outcome = |code: &str| {
        format!(
            r#"{{"resourceType":"OperationOutcome","issue":[{{"severity":"error","code":"{code}"}}]}}"#
        )
    };
    let read = |code: &str| serde_json::from_str::<r4::resources::OperationOutcome>(&outcome(code));

    assert_eq!(
        read("not-found").unwrap().issue[0].code,
        IssueType::not_found()
    );
    let error = read("success").unwrap_err();
    assert!(
        error.to_string().contains("'success' is not a valid code"),
        "{error}"
    );
}

const DOSAGE: &str = r#"{"url":"http://example.org/dose","valueDosage":{"text":"one a day"}}"#;

fn patient_with(extension: &str) -> String {
    format!(r#"{{"resourceType":"Patient","extension":[{extension}]}}"#)
}

/// A release's own values are held inline, each one boxed as a shared value
/// is: an extension with one costs the allocations one with a shared value
/// does. With one release's own values, neither `Extension` nor its value
/// grows for them. A second release's (R5's, with its feature) costs the value
/// a tag of its own: 8 bytes more, and still no allocation.
#[test]
fn a_releases_own_extension_values_add_no_allocation_and_no_size() {
    use haste_fhir_model::shared::generated::types::Extension;
    use std::mem::size_of;

    assert_eq!(size_of::<r4::types::ExtensionValue>(), 16);
    #[cfg(not(feature = "r5"))]
    {
        assert_eq!(size_of::<ExtensionValueTypeChoice>(), 16);
        assert_eq!(size_of::<Option<ExtensionValueTypeChoice>>(), 16);
        assert_eq!(size_of::<Extension>(), 88);
    }
    #[cfg(feature = "r5")]
    {
        assert_eq!(size_of::<ExtensionValueTypeChoice>(), 24);
        assert_eq!(size_of::<Option<ExtensionValueTypeChoice>>(), 24);
        assert_eq!(size_of::<Extension>(), 96);
    }
}

/// `Dosage` differs between releases, so a `valueDosage` is R4's `Dosage` in
/// an R4 resource, and that is the only place it is read.
#[test]
fn an_extension_holds_a_value_of_the_resources_release() {
    let json = patient_with(DOSAGE);

    let patient: r4::resources::Patient = serde_json::from_str(&json).unwrap();

    let extension = &patient.extension.as_ref().unwrap()[0];
    let Some(ExtensionValueTypeChoice::R4(value)) = &extension.value else {
        panic!("a value of R4's own: {:?}", extension.value);
    };
    let r4::types::ExtensionValue::Dosage(dosage) = value else {
        panic!("a Dosage: {value:?}");
    };
    assert_eq!(
        dosage.text.as_ref().and_then(|text| text.value.as_deref()),
        Some("one a day")
    );

    // It is written under the same key.
    assert_eq!(serde_json::to_string(&patient).unwrap(), json);

    // Read through `Resource`, the release is the resource's as well.
    let resource: r4::resources::Resource = serde_json::from_str(&json).unwrap();
    assert_eq!(serde_json::to_string(&resource).unwrap(), json);

    // The release is left when the resource has been read.
    assert_eq!(FHIRRelease::current(), None);
}

#[test]
fn an_extension_outside_a_resource_holds_shared_values_only() {
    let shared: Extension =
        serde_json::from_str(r#"{"url":"http://example.org/note","valueString":"a"}"#).unwrap();
    assert!(matches!(
        shared.value,
        Some(ExtensionValueTypeChoice::String(_))
    ));

    let error = serde_json::from_str::<Extension>(DOSAGE).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("'valueDosage' is not a value of the FHIR release being read"),
        "{error}"
    );

    // Parsed as R4 it is R4's. Built without R5's model, R5 has no values of
    // its own to read it as; with it, it is R5's own `Dosage`.
    {
        let _r4 = FHIRRelease::R4.enter();
        assert!(serde_json::from_str::<Extension>(DOSAGE).is_ok());
    }
    {
        let _r5 = FHIRRelease::R5.enter();
        #[cfg(not(feature = "r5"))]
        assert!(serde_json::from_str::<Extension>(DOSAGE).is_err());
        #[cfg(feature = "r5")]
        assert!(matches!(
            serde_json::from_str::<Extension>(DOSAGE).unwrap().value,
            Some(ExtensionValueTypeChoice::R5(_))
        ));
    }
}

const CONTRIBUTOR: &str =
    r#"{"url":"http://example.org/by","valueContributor":{"type":"author","name":"A. Author"}}"#;

/// R4 and R5 define `Contributor` alike, and only R4 lists it among the types
/// an extension can hold: it is R4's value, so an R5 resource refuses it.
#[test]
fn a_shared_type_one_release_cannot_hold_is_a_value_of_the_others_only() {
    let json = patient_with(CONTRIBUTOR);

    let patient: r4::resources::Patient = serde_json::from_str(&json).unwrap();
    assert!(matches!(
        patient.extension.as_ref().unwrap()[0].value,
        Some(ExtensionValueTypeChoice::R4(
            r4::types::ExtensionValue::Contributor(_)
        ))
    ));
    assert_eq!(serde_json::to_string(&patient).unwrap(), json);

    #[cfg(feature = "r5")]
    {
        let error =
            serde_json::from_str::<haste_fhir_model::r5::generated::resources::Patient>(&json)
                .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("'valueContributor' is not a value of the FHIR release being read"),
            "{error}"
        );
    }
}

/// A resource inside another is read as its own release, and leaves the
/// release of its container in place for what follows it.
#[test]
fn a_contained_resource_leaves_its_containers_release() {
    let json = format!(
        r#"{{"resourceType":"Patient","contained":[{}],"extension":[{DOSAGE}]}}"#,
        patient_with(DOSAGE)
    );

    let patient: r4::resources::Patient = serde_json::from_str(&json).unwrap();

    assert_eq!(serde_json::to_string(&patient).unwrap(), json);
}

/// A shared type generated inside a resource is no release's own, so its
/// extensions are read as the release of the resource it is in: R4's own
/// values in an R4 resource, in `extension`, in `modifierExtension` and on a
/// primitive alike. On its own it reads only the values every release shares.
#[test]
fn a_shared_resource_element_reads_extensions_as_its_resources_release() {
    type Issue = shared::resources::OperationOutcomeIssue;

    let issue = format!(
        r#"{{"extension":[{DOSAGE}],"modifierExtension":[{DOSAGE}],"severity":"error","code":"invalid","diagnostics":"d","_diagnostics":{{"extension":[{DOSAGE}]}}}}"#
    );
    let outcome = format!(r#"{{"resourceType":"OperationOutcome","issue":[{issue}]}}"#);
    let is_r4_dosage = |extensions: &Option<Vec<Extension>>| {
        matches!(
            &extensions.as_ref().unwrap()[0].value,
            Some(ExtensionValueTypeChoice::R4(
                r4::types::ExtensionValue::Dosage(_)
            ))
        )
    };

    let read: r4::resources::OperationOutcome = serde_json::from_str(&outcome).unwrap();
    let in_resource: &Issue = &read.issue[0];
    assert!(is_r4_dosage(&in_resource.extension));
    assert!(is_r4_dosage(&in_resource.modifierExtension));
    assert!(is_r4_dosage(
        &in_resource.diagnostics.as_ref().unwrap().extension
    ));
    assert_eq!(serde_json::to_string(&read).unwrap(), outcome);

    // On its own there is no release: a release's own value is not read.
    let error = serde_json::from_str::<Issue>(&issue).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("'valueDosage' is not a value of the FHIR release being read"),
        "{error}"
    );
    {
        let _r4 = FHIRRelease::R4.enter();
        assert!(is_r4_dosage(
            &serde_json::from_str::<Issue>(&issue).unwrap().extension
        ));
    }
    {
        let _r5 = FHIRRelease::R5.enter();
        #[cfg(not(feature = "r5"))]
        assert!(serde_json::from_str::<Issue>(&issue).is_err());
        #[cfg(feature = "r5")]
        assert!(matches!(
            &serde_json::from_str::<Issue>(&issue)
                .unwrap()
                .extension
                .unwrap()[0]
                .value,
            Some(ExtensionValueTypeChoice::R5(_))
        ));
    }
}

/// What holds the value is not seen through reflection: the value answers as
/// the type it is.
#[test]
fn a_release_value_is_reflected_as_the_value_it_holds() {
    let patient: r4::resources::Patient = serde_json::from_str(&patient_with(DOSAGE)).unwrap();

    let value = patient.extension.as_ref().unwrap()[0]
        .get_field("value")
        .unwrap();

    assert_eq!(value.fhir_type(), "Dosage");
    assert!(value.as_any().is::<r4::types::Dosage>());
    assert!(value.get_field("text").is_some());
}

/// A primitive value takes its id and extensions from `_value<Type>`, which
/// can be all there is of it.
#[test]
fn a_shared_primitive_value_keeps_its_element() {
    for json in [
        r#"{"url":"http://example.org/note","valueString":"a","_valueString":{"id":"n"}}"#,
        r#"{"url":"http://example.org/note","_valueString":{"id":"n"}}"#,
    ] {
        let extension: Extension = serde_json::from_str(json).unwrap();

        let Some(ExtensionValueTypeChoice::String(value)) = &extension.value else {
            panic!("a string: {:?}", extension.value);
        };
        assert_eq!(value.id.as_deref(), Some("n"));
        assert_eq!(serde_json::to_string(&extension).unwrap(), json);
    }
}

/// A Membership whose `meta` carries an extension only R4 can read: `Dosage`
/// is R4's own.
fn membership_with_a_release_value() -> String {
    format!(
        r#"{{"resourceType":"Membership","id":"m","meta":{{"extension":[{DOSAGE}]}},"user":{{"reference":"User/u"}}}}"#
    )
}

/// A resource every release defines alike from shared types is generated
/// once: Haste Health's own resources, and `Binary`.
#[test]
fn a_resource_every_release_defines_alike_is_shared() {
    assert_eq!(
        TypeId::of::<r4::resources::Membership>(),
        TypeId::of::<shared::resources::Membership>()
    );
    assert_eq!(
        TypeId::of::<r4::resources::AccessPolicyV3>(),
        TypeId::of::<shared::resources::AccessPolicyV3>()
    );
    assert_eq!(
        TypeId::of::<r4::resources::Binary>(),
        TypeId::of::<shared::resources::Binary>()
    );
}

/// A shared resource has no release of its own. Whatever reads it for a
/// release reads it as that release, so it keeps the extension values the
/// release defines its own way.
#[test]
fn a_shared_resource_is_read_as_the_release_that_reads_it() {
    use haste_fhir_model::AnyResourceType;

    let json = membership_with_a_release_value();
    let holds_the_dosage = |meta: &Option<Box<shared::types::Meta>>| {
        matches!(
            meta.as_ref().unwrap().extension.as_ref().unwrap()[0].value,
            Some(ExtensionValueTypeChoice::R4(
                r4::types::ExtensionValue::Dosage(_)
            ))
        )
    };

    // R4's resource, by its `resourceType`.
    let resource: r4::resources::Resource = serde_json::from_str(&json).unwrap();
    let r4::resources::Resource::Membership(membership) = &resource else {
        panic!("a Membership: {resource:?}");
    };
    assert!(holds_the_dosage(&membership.meta));
    assert_eq!(serde_json::to_string(&resource).unwrap(), json);
    assert_eq!(FHIRRelease::current(), None);

    // R4's resource of a type known beforehand.
    let resource = r4::resources::ResourceType::Membership
        .deserialize(&json)
        .unwrap();
    assert_eq!(serde_json::to_string(&resource).unwrap(), json);
    assert_eq!(FHIRRelease::current(), None);

    // Through the release, either way.
    for resource in [
        FHIRRelease::R4
            .parse(AnyResourceType::Membership, json.as_bytes())
            .unwrap(),
        FHIRRelease::R4.parse_any_type(json.as_bytes()).unwrap(),
    ] {
        assert_eq!(serde_json::to_string(&resource).unwrap(), json);
    }
    assert_eq!(FHIRRelease::current(), None);

    // Inside another resource of the release.
    let bundle = format!(
        r#"{{"resourceType":"Bundle","type":"collection","entry":[{{"resource":{json}}}]}}"#
    );
    let parsed: r4::resources::Bundle = serde_json::from_str(&bundle).unwrap();
    assert_eq!(serde_json::to_string(&parsed).unwrap(), bundle);
}

/// Read on its own, a shared resource is of no release, and holds only what
/// every release has, as a shared data type does.
#[test]
fn a_shared_resource_read_on_its_own_is_of_no_release() {
    use shared::resources::Membership;

    let json = membership_with_a_release_value();

    let error = serde_json::from_str::<Membership>(&json).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("'valueDosage' is not a value of the FHIR release being read"),
        "{error}"
    );

    // Its own caller says which release it is read as.
    {
        let _r4 = FHIRRelease::R4.enter();
        let membership = serde_json::from_str::<Membership>(&json).unwrap();
        assert_eq!(serde_json::to_string(&membership).unwrap(), json);
    }

    // What every release has needs no release.
    let plain = r#"{"resourceType":"Membership","id":"m","user":{"reference":"User/u"}}"#;
    let membership = serde_json::from_str::<Membership>(plain).unwrap();
    assert_eq!(serde_json::to_string(&membership).unwrap(), plain);
}

/// A version-agnostic resource is read out of a resource of any release, and put back
/// in as the release asked for.
#[test]
fn a_version_agnostic_resource_is_read_out_of_and_into_a_release() {
    use shared::resources::{Membership, User};

    let user = User {
        id: Some("u".to_string()),
        ..Default::default()
    };
    let mut resource = FHIRRelease::R4.resource(user).unwrap();
    assert_eq!(resource.release(), FHIRRelease::R4);
    assert_eq!(
        resource
            .as_version_agnostic::<User>()
            .and_then(|user| user.id.as_deref()),
        Some("u")
    );
    assert!(resource.as_version_agnostic::<Membership>().is_none());

    resource.as_version_agnostic_mut::<User>().unwrap().id = Some("v".to_string());
    let resource = Membership::try_from(resource).unwrap_err();
    assert_eq!(User::try_from(resource).unwrap().id.as_deref(), Some("v"));

    // A release without a model has none to put it in; with one, it is that
    // release's resource.
    #[cfg(not(feature = "r5"))]
    assert!(FHIRRelease::R5.resource(User::default()).is_none());
    #[cfg(feature = "r5")]
    assert_eq!(
        FHIRRelease::R5
            .resource(User::default())
            .map(|resource| resource.release()),
        Some(FHIRRelease::R5)
    );
}
