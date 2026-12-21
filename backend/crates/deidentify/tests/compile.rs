//! What a policy is checked for when it is compiled.

mod common;

use common::compile;

fn refused(rules: &str) -> String {
    compile("redact", rules).unwrap_err().to_string()
}

#[test]
fn accepts_valid_targets() {
    compile(
        "redact",
        r#"{"target":{"path":"Patient.birthDate"},"action":"generalize","param":{"to":"year","ageOver":89}},
           {"target":{"path":"Patient.name.family"},"action":"redact"},
           {"target":{"path":"Observation.valueQuantity"},"action":"keep"},
           {"target":{"path":"Observation.value[x]"},"action":"redact"},
           {"target":{"path":"Observation.valueQuantity.value"},"action":"keep"},
           {"target":{"path":"Questionnaire.item.item.text"},"action":"keep"},
           {"target":{"path":"Address.postalCode"},"action":"generalize","param":{"to":"zip3"}},
           {"target":{"path":"Resource.id"},"action":"keep"},
           {"target":{"path":"DomainResource.text.div"},"action":"redact"},
           {"target":{"type":"dateTime"},"action":"dateShift","param":{"rangeDays":365}},
           {"target":{"type":"Identifier"},"action":"cryptoHash","param":{"keep":["system"]}},
           {"target":{"extension":"http://x/ext"},"action":"keep"}"#,
    )
    .unwrap();
}

#[test]
fn names_the_target_it_does_not_know() {
    let error = refused(r#"{"target":{"path":"Patient.birthDay"},"action":"redact"}"#);
    assert!(error.contains("Patient.birthDay"), "{error}");
    assert!(
        error.starts_with("DeidentificationPolicy.rule[0]"),
        "{error}"
    );
    for unknown in [
        r#"{"path":"Nope.id"}"#,
        r#"{"path":"Patient"}"#,
        r#"{"path":"Patient.name.nope"}"#,
        r#"{"path":"Observation.valueNope"}"#,
        r#"{"path":"Observation.value[x].unit"}"#,
        r#"{"path":"string.value"}"#,
        r#"{"type":"Patient"}"#,
        r#"{"type":"Element"}"#,
        r#"{"type":"nope"}"#,
    ] {
        let rule = format!(r#"{{"target":{unknown},"action":"redact"}}"#);
        assert!(compile("redact", &rule).is_err(), "{unknown}");
    }
}

#[test]
fn requires_exactly_one_target_and_no_duplicate() {
    assert!(
        compile(
            "redact",
            r#"{"target":{"path":"Patient.id","type":"id"},"action":"redact"}"#
        )
        .is_err()
    );
    let rule = r#"{"target":{"type":"id"},"action":"redact"}"#;
    assert!(refused(&format!("{rule},{rule}")).contains("duplicate"));
}

#[test]
fn requires_a_semver_version() {
    let mut policy = common::policy_resource("redact", "");
    policy.version.value = Some("1.0".into());
    let error = haste_deidentify::CompiledPolicy::compile(&common::SCHEMA, &policy).unwrap_err();
    assert_eq!(error.at, "DeidentificationPolicy.version");
}

#[test]
fn a_generalization_has_to_apply_to_its_target() {
    let rule = |target: &str, to: &str| {
        format!(r#"{{"target":{target},"action":"generalize","param":{{"to":"{to}"}}}}"#)
    };
    for (target, to) in [
        (r#"{"type":"date"}"#, "year"),
        (r#"{"type":"dateTime"}"#, "yearMonth"),
        (r#"{"path":"Address.postalCode"}"#, "zip3"),
        (r#"{"type":"Age"}"#, "ageBand:5"),
        (r#"{"path":"Observation.valueInteger"}"#, "ageBand:10"),
        (r#"{"type":"string"}"#, "truncate:3"),
        (r#"{"path":"Resource.id"}"#, "truncate:8"),
        // One of the types a choice can take is enough.
        (r#"{"path":"Patient.deceased[x]"}"#, "year"),
    ] {
        compile("redact", &rule(target, to)).unwrap_or_else(|e| panic!("{target} {to}: {e}"));
    }
    for (target, to) in [
        (r#"{"type":"string"}"#, "year"),
        (r#"{"type":"instant"}"#, "year"),
        (r#"{"type":"date"}"#, "zip3"),
        (r#"{"type":"HumanName"}"#, "truncate:3"),
        (r#"{"path":"Patient.deceasedBoolean"}"#, "year"),
        (r#"{"extension":"http://x/ext"}"#, "truncate:3"),
    ] {
        let error = refused(&rule(target, to));
        assert!(error.contains("does not apply"), "{target} {to}: {error}");
    }
    // Every outcome of a case has to apply, as `to` does.
    assert!(
        compile(
            "redact",
            r#"{"target":{"type":"date"},"action":"generalize",
               "param":{"to":"year","case":[{"when":"true","to":"zip3"}]}}"#
        )
        .is_err()
    );
}

#[test]
fn a_substitute_has_to_spell_a_value_of_its_target() {
    let rule = |target: &str, value: &str| {
        format!(
            r#"{{"target":{target},"action":"substitute","param":{{"value":{}}}}}"#,
            serde_json::Value::from(value)
        )
    };
    for (target, value) in [
        (r#"{"type":"string"}"#, "REDACTED"),
        (r#"{"path":"Patient.birthDate"}"#, "1900"),
        (r#"{"path":"Patient.multipleBirthInteger"}"#, "1"),
        (r#"{"path":"Patient.active"}"#, "true"),
        (r#"{"type":"HumanName"}"#, r#"{"family":"Anonymous"}"#),
        (r#"{"path":"Resource.id"}"#, "anonymous"),
        (
            r#"{"extension":"http://x/ext"}"#,
            r#"{"url":"http://x/ext","valueBoolean":true}"#,
        ),
    ] {
        compile("redact", &rule(target, value)).unwrap_or_else(|e| panic!("{target}: {e}"));
    }
    for (target, value) in [
        (r#"{"path":"Patient.birthDate"}"#, "last year"),
        (r#"{"path":"Patient.active"}"#, "yes"),
        (r#"{"type":"HumanName"}"#, "Anonymous"),
        // A choice has to be named by one type, and a backbone element has
        // no type to spell.
        (r#"{"path":"Patient.deceased[x]"}"#, "true"),
        (r#"{"path":"Patient.contact"}"#, "{}"),
    ] {
        assert!(
            compile("redact", &rule(target, value)).is_err(),
            "{target} {value}"
        );
    }
}

/// A type that holds itself, such as Extension in `Extension.extension`, takes a rule
/// rooted at it of any depth: what is built under the rule ends where its path does.
#[test]
fn accepts_a_path_through_a_type_that_holds_itself() {
    for path in [
        "Extension.extension.extension",
        "Extension.extension.extension.extension.valueString",
        "Identifier.assigner.identifier.assigner",
        "Reference.identifier.assigner.identifier",
        "Questionnaire.item.item.item.item.text",
    ] {
        let rule = format!(r#"{{"target":{{"path":"{path}"}},"action":"redact"}}"#);
        assert!(compile("keep", &rule).is_ok(), "{path}");
    }
}

#[test]
fn a_path_through_a_type_that_holds_itself_applies_at_its_depth() {
    // The value three extensions down is redacted, at every depth it is found at;
    // the ones above it are kept.
    let nested = |depth: usize| {
        let mut extension = r#"{"url":"http://x/end","valueString":"deepest"}"#.to_string();
        for level in (0..depth).rev() {
            extension = format!(
                r#"{{"url":"http://x/{level}","valueString":"at {level}","extension":[{extension}]}}"#
            );
        }
        format!(r#"{{"resourceType":"Patient","id":"p","extension":[{extension}]}}"#)
    };
    let output = common::apply(
        "keep",
        r#"{"target":{"path":"Extension.extension.extension.valueString"},"action":"redact"}"#,
        &nested(4),
    )
    .to_string();

    for kept in ["at 0", "at 1"] {
        assert!(output.contains(kept), "{kept} is kept: {output}");
    }
    for redacted in ["at 2", "at 3", "deepest"] {
        assert!(
            !output.contains(redacted),
            "{redacted} is redacted: {output}"
        );
    }
}

#[test]
fn refuses_a_path_of_too_many_elements() {
    let path = |elements: usize| format!("Extension{}", ".extension".repeat(elements));
    let rule = |elements| {
        format!(
            r#"{{"target":{{"path":"{}"}},"action":"redact"}}"#,
            path(elements)
        )
    };

    assert!(compile("keep", &rule(32)).is_ok());
    let error = refused(&rule(33));
    assert!(error.contains("at most 32 elements"), "{error}");
}

/// `count` rules, each a path through the values of three nested extensions
/// and `tail` more extensions, no two through the same three types.
fn paths_through_extensions(count: usize, tail: usize) -> String {
    const TYPES: [&str; 22] = [
        "Address",
        "Age",
        "Annotation",
        "Attachment",
        "CodeableConcept",
        "Coding",
        "ContactPoint",
        "Count",
        "Distance",
        "Duration",
        "HumanName",
        "Identifier",
        "Money",
        "Period",
        "Quantity",
        "Range",
        "Ratio",
        "Reference",
        "SampledData",
        "Signature",
        "Timing",
        "Dosage",
    ];
    let tail = ".extension".repeat(tail);
    (0..count)
        .map(|n| {
            let [a, b, c] = [n, n / 22, n / 22 / 22].map(|n| TYPES[n % 22]);
            format!(
                r#"{{"target":{{"path":"Extension.value{a}.extension.value{b}.extension.value{c}{tail}"}},"action":"keep"}}"#
            )
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// Paths through each other's types are compiled for every combination of
/// them, nodes thousands deep in one another. A policy is held to what it may
/// build, however deep, and is refused past it.
#[test]
fn refuses_path_rules_that_reach_into_too_many_elements() {
    assert!(compile("redact", &paths_through_extensions(10_000, 0)).is_ok());
    assert!(compile("redact", &paths_through_extensions(100, 27)).is_ok());

    assert_eq!(
        refused(&paths_through_extensions(7000, 27)),
        "DeidentificationPolicy.rule: the path rules reach into too many elements: use fewer of them, or shorter paths."
    );
}
