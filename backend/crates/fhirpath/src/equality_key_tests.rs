//! A large collection's items are told apart by their keys rather than compared in pairs:
//! every keyed result here is held to what comparing each pair gives.

use haste_fhir_model::{
    r4::generated::resources::{Observation, Patient},
    types::{
        FHIRBoolean, FHIRCode, FHIRDate, FHIRDecimal, FHIRInteger, FHIRString, FHIRUri, Quantity,
    },
};
use haste_reflect::MetaValue;
use haste_reflect_derive::Reflect;
use proptest::prelude::*;
use serde_json::json;

use crate::{
    EqualityKey, FPEngine, KEYED_FROM, contains_value, distinct_values, equivalent_collections,
    filter_by_membership, value_equal, value_equivalent,
};

/// Literals of every kind `=` and `~` compare by value, several of them equal or equivalent
/// to another: across number types, in case and spacing, across units of time, with and
/// without a timezone, and to different precisions.
const LITERALS: &[&str] = &[
    "1",
    "1",
    "1.0",
    "2",
    "0",
    "0.0",
    "-0.0",
    "'a'",
    "'a'",
    "'A'",
    "'a b'",
    "' A   B '",
    "''",
    "true",
    "true",
    "false",
    "@2020",
    "@2020-01",
    "@2020-01-01",
    "@2020-01-01",
    "@2020-01-02",
    "@2020-01-01T10",
    "@2020-01-01T10:00",
    "@2020-01-01T10:00:00",
    "@2020-01-01T10:00:00.000",
    "@2020-01-01T10:00:00Z",
    "@2020-01-01T10:00:00+00:00",
    "@2020-01-01T11:00:00+01:00",
    "@2020-01-01T10:00:01Z",
    "@2020-01-01T10+05:30",
    "@2020-01-01T04Z",
    "@2020-01-01T04:30Z",
    "@T10",
    "@T10:00",
    "@T10:00:00",
    "@T10:00:00.000",
    "@T10:00:01",
    "1 'd'",
    "1 day",
    "1 days",
    "24 'h'",
    "24 hours",
    "86400 seconds",
    "2 weeks",
    "14 days",
    "1 year",
    "1 'a'",
    "1 years",
    "12 months",
    "12 'mo'",
    "1 month",
    "1 'mg'",
    "1 'mg'",
    "1.0 'mg'",
    "2 'mg'",
    "1 'kg'",
];

fn string(value: Option<&str>) -> FHIRString {
    FHIRString {
        value: value.map(str::to_string),
        ..Default::default()
    }
}

fn quantity(value: Option<f64>, code: Option<&str>, unit: Option<&str>) -> Quantity {
    Quantity {
        value: value.map(|value| {
            Box::new(FHIRDecimal {
                value: Some(value),
                ..Default::default()
            })
        }),
        code: code.map(|code| Box::new(FHIRCode::from(code.to_string()))),
        unit: unit.map(|unit| Box::new(string(Some(unit)))),
        ..Default::default()
    }
}

/// Values no literal or resource gives: primitives without a value, numbers that equal none,
/// and Quantities whose unit is written in `unit`, in an empty `code`, or not at all.
fn made() -> Vec<Box<dyn MetaValue>> {
    vec![
        Box::new(string(None)),
        Box::new(FHIRInteger::default()),
        Box::new(FHIRBoolean::default()),
        Box::new(FHIRDate::default()),
        Box::new(FHIRDate::default()),
        Box::new(FHIRUri::from("a".to_string())),
        Box::new(FHIRCode::from("A".to_string())),
        Box::new(FHIRDecimal {
            value: Some(f64::NAN),
            ..Default::default()
        }),
        Box::new(FHIRDecimal {
            value: Some(f64::NAN),
            ..Default::default()
        }),
        Box::new(FHIRDecimal {
            value: Some(f64::INFINITY),
            ..Default::default()
        }),
        Box::new(quantity(Some(1.0), None, Some("d"))),
        Box::new(quantity(Some(1.0), Some(""), Some("d"))),
        Box::new(quantity(Some(1.0), Some("d"), Some("day"))),
        Box::new(quantity(Some(1.0), Some("d"), None)),
        Box::new(quantity(Some(1.0), None, None)),
        Box::new(quantity(Some(1.0), None, None)),
        Box::new(quantity(Some(1.0), Some("1"), None)),
        Box::new(quantity(None, Some("d"), None)),
        Box::new(quantity(None, Some("mg"), None)),
        Box::new(quantity(Some(f64::NAN), Some("mg"), None)),
        Box::new(quantity(Some(f64::NAN), Some("mg"), None)),
        Box::new(quantity(Some(-0.0), Some("mg"), None)),
        Box::new(quantity(Some(0.0), Some("mg"), None)),
        Box::new(quantity(Some(0.0), Some("d"), None)),
        Box::new(quantity(Some(-0.0), Some("h"), None)),
    ]
}

/// An element that starts with another, so the two are at one address.
#[derive(Reflect, Debug, Default)]
#[fhir_type = "BackboneElement"]
#[repr(C)]
struct Outer {
    inner: Inner,
}

#[derive(Reflect, Debug, Default)]
#[fhir_type = "Element"]
struct Inner {
    text: String,
}

/// Elements and primitives as a resource holds them: elements alike that are not the same
/// one, and dates, strings and numbers of FHIR's own types.
fn patient() -> Patient {
    serde_json::from_value(json!({
        "resourceType": "Patient",
        "active": true,
        "birthDate": "2020-01-01",
        "deceasedDateTime": "2020-01-01T11:00:00+01:00",
        "multipleBirthInteger": 1,
        "identifier": [{"value": "a"}, {"value": "a"}, {"system": "s", "value": "a b"}],
        "name": [{"family": "a", "given": ["A", "a b", " a  B"]}, {"family": "a"}],
        "telecom": [{"rank": 1, "period": {"start": "2020", "end": "2020-01"}}],
        "meta": {"lastUpdated": "2020-01-01T10:00:00Z"},
    }))
    .expect("a Patient")
}

/// Calls `test` with the values above, each also a second time, as a collection can hold an
/// item twice.
fn with_values<T>(test: impl FnOnce(&[&dyn MetaValue]) -> T) -> T {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .build()
        .expect("a runtime");
    let engine = FPEngine::new();
    let patient = patient();
    let made = made();
    let outer = Outer::default();
    assert!(std::ptr::addr_eq(&raw const outer, &raw const outer.inner));
    let evaluated: Vec<_> = LITERALS
        .iter()
        .map(|literal| runtime.block_on(engine.evaluate(literal, vec![])))
        .chain([runtime.block_on(engine.evaluate("Patient.descendants()", vec![&patient]))])
        .collect::<Result<_, _>>()
        .expect("every expression evaluates");

    let values: Vec<&dyn MetaValue> = evaluated
        .iter()
        .flat_map(|context| context.values().iter().copied())
        .chain(made.iter().map(AsRef::as_ref))
        .chain([&outer as &dyn MetaValue, &outer.inner])
        .collect();
    test(&[values.as_slice(), values.as_slice()].concat())
}

fn keys(value: &dyn MetaValue, equivalent: bool) -> Vec<EqualityKey<'_>> {
    let (key, other) = EqualityKey::of(value, equivalent).expect("a key");
    std::iter::once(key).chain(other).collect()
}

fn same(left: &[&dyn MetaValue], right: &[&dyn MetaValue]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .all(|(left, right)| std::ptr::addr_eq(*left, *right))
}

/// `values` at `indexes`.
fn chosen<'a>(
    values: &[&'a dyn MetaValue],
    indexes: &[prop::sample::Index],
) -> Vec<&'a dyn MetaValue> {
    indexes.iter().map(|index| *index.get(values)).collect()
}

fn distinct_by_pairs<'a>(values: &[&'a dyn MetaValue]) -> Vec<&'a dyn MetaValue> {
    values.iter().fold(Vec::new(), |mut distinct, value| {
        if !contains_value(&distinct, *value).expect("comparable") {
            distinct.push(*value);
        }
        distinct
    })
}

fn equivalent_by_pairs(left: &[&dyn MetaValue], right: &[&dyn MetaValue]) -> bool {
    let mut taken = vec![false; right.len()];
    left.iter().all(|item| {
        let found = (0..right.len()).find(|index| {
            !taken[*index] && value_equivalent(*item, right[*index]).expect("comparable")
        });
        found.is_some_and(|index| {
            taken[index] = true;
            true
        })
    })
}

#[test]
fn items_have_a_key_in_common_exactly_when_they_are_equal() {
    with_values(|values| {
        for equivalent in [false, true] {
            let keyed: Vec<_> = values
                .iter()
                .map(|value| keys(*value, equivalent))
                .collect();
            let mut pairs_equal = 0;
            for (left, (left_value, left_keys)) in values.iter().zip(&keyed).enumerate() {
                for (right, (right_value, right_keys)) in values.iter().zip(&keyed).enumerate() {
                    let expected = if equivalent {
                        value_equivalent(*left_value, *right_value)
                    } else {
                        value_equal(*left_value, *right_value)
                    }
                    .expect("comparable");
                    assert_eq!(
                        left_keys.iter().any(|key| right_keys.contains(key)),
                        expected,
                        "values {left} ({}) and {right} ({}), equivalent: {equivalent}",
                        left_value.fhir_type(),
                        right_value.fhir_type(),
                    );
                    pairs_equal += usize::from(expected);
                }
            }
            // Many more pairs are equal than each item with itself and its second copy.
            assert!(pairs_equal > 3 * values.len(), "{pairs_equal}");
        }
    });
}

/// Units of time convert, so a Quantity can equal two that are not equal: one whose unit
/// converts to its own, and one with its unit that `=` does not read as a unit of time.
#[test]
fn an_item_equal_to_two_that_differ_is_told_from_neither() {
    let day = quantity(Some(1.0), Some("d"), None);
    let hours = quantity(Some(24.0), Some("h"), None);
    let written = quantity(Some(1.0), Some(""), Some("d"));
    let (day, hours, written): (&dyn MetaValue, &dyn MetaValue, &dyn MetaValue) =
        (&day, &hours, &written);
    assert!(value_equal(day, hours).unwrap() && value_equal(day, written).unwrap());
    assert!(!value_equal(hours, written).unwrap());

    // More than are compared in pairs, all different.
    let fillers: Vec<FHIRInteger> = (0..2 * KEYED_FROM)
        .map(|value| FHIRInteger {
            value: Some(i64::try_from(value).unwrap()),
            ..Default::default()
        })
        .collect();
    let fillers = fillers.iter().map(|filler| filler as &dyn MetaValue);
    for order in [
        [day, hours, written],
        [day, written, hours],
        [hours, day, written],
        [hours, written, day],
        [written, day, hours],
        [written, hours, day],
    ] {
        let values: Vec<_> = fillers.clone().chain(order).collect();
        assert!(same(
            &distinct_values(values.iter().copied()).unwrap(),
            &distinct_by_pairs(&values)
        ));
        for member in [true, false] {
            for other in [[day], [hours], [written]] {
                let other: Vec<_> = fillers.clone().chain(other).collect();
                let expected: Vec<_> = values
                    .iter()
                    .copied()
                    .filter(|value| contains_value(&other, *value).unwrap() == member)
                    .collect();
                assert!(same(
                    &filter_by_membership(&values, &other, member).unwrap(),
                    &expected
                ));
            }
        }
    }
}

proptest! {
    #[test]
    fn distinct_keeps_what_comparing_every_pair_keeps(
        indexes in prop::collection::vec(any::<prop::sample::Index>(), 0..300),
    ) {
        with_values(|values| {
            let values = chosen(values, &indexes);
            let distinct = distinct_values(values.iter().copied()).unwrap();
            prop_assert!(same(&distinct, &distinct_by_pairs(&values)));
            Ok(())
        })?;
    }

    #[test]
    fn membership_is_what_comparing_every_pair_finds(
        indexes in prop::collection::vec(any::<prop::sample::Index>(), 0..120),
        others in prop::collection::vec(any::<prop::sample::Index>(), 0..120),
        member: bool,
    ) {
        with_values(|values| {
            let (values, other) = (chosen(values, &indexes), chosen(values, &others));
            let expected: Vec<_> = values
                .iter()
                .copied()
                .filter(|value| contains_value(&other, *value).unwrap() == member)
                .collect();
            let filtered = filter_by_membership(&values, &other, member).unwrap();
            prop_assert!(same(&filtered, &expected));
            Ok(())
        })?;
    }

    /// Two collections with the same items in another order, and the same with some items
    /// of one exchanged for others.
    #[test]
    fn collections_are_equivalent_when_comparing_every_pair_pairs_them_off(
        (indexes, shuffled) in prop::collection::vec(any::<prop::sample::Index>(), 0..120)
            .prop_flat_map(|indexes| (Just(indexes.clone()), Just(indexes).prop_shuffle())),
        exchanged in prop::collection::vec(any::<(prop::sample::Index, prop::sample::Index)>(), 0..3),
    ) {
        with_values(|values| {
            let left = chosen(values, &indexes);
            let mut right = chosen(values, &shuffled);
            for (at, with) in &exchanged {
                if !right.is_empty() {
                    let at = at.index(right.len());
                    right[at] = *with.get(values);
                }
            }
            let equivalent = equivalent_collections(&left, &right).unwrap();
            prop_assert_eq!(equivalent, equivalent_by_pairs(&left, &right));
            Ok(())
        })?;
    }
}

/// What comparing every pair takes minutes for.
#[tokio::test]
async fn many_items_are_told_apart() {
    const MANY: usize = 100_000;
    let observation: Observation = serde_json::from_value(json!({
        "resourceType": "Observation",
        "status": "final",
        "code": {"text": "c"},
        "component": vec![json!({"code": {"text": "c"}}); MANY],
    }))
    .unwrap();
    let patient: Patient = serde_json::from_value(json!({
        "resourceType": "Patient",
        "identifier": (0..MANY)
            .map(|index| json!({
                "value": format!("id-{}", index % (MANY / 2)),
                "period": {"start": format!("{:04}-{:02}", 1000 + index / 12, 1 + index % 12)},
            }))
            .collect::<Vec<_>>(),
    }))
    .unwrap();

    let engine = FPEngine::new();
    let count = async |expression: &str, resource: &dyn MetaValue| {
        engine
            .evaluate(expression, vec![resource])
            .await
            .map(|found| found.values().len())
    };
    let is_true = async |expression: &str| {
        let found = engine.evaluate(expression, vec![&patient]).await.unwrap();
        found.values().len() == 1
            && haste_fhir_model::conversion::downcast_bool(found.values()[0]).unwrap()
    };

    // The standard `combo-code` parameter: every component's code is another element.
    let codes = "Observation.code | Observation.component.code";
    assert_eq!(count(codes, &observation).await.unwrap(), MANY + 1);
    // Each value is there twice, each month once.
    let values = "Patient.identifier.value";
    assert_eq!(
        count(&format!("{values}.distinct()"), &patient)
            .await
            .unwrap(),
        MANY / 2
    );
    assert_eq!(
        count(&format!("{values} | {values}"), &patient)
            .await
            .unwrap(),
        MANY / 2
    );
    assert_eq!(
        count(&format!("{values}.intersect($this)"), &patient)
            .await
            .unwrap(),
        MANY / 2
    );
    assert_eq!(
        count(&format!("{values}.exclude($this)"), &patient)
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        count("Patient.identifier.period.start.distinct()", &patient)
            .await
            .unwrap(),
        MANY
    );
    assert!(!is_true(&format!("{values}.isDistinct()")).await);
    assert!(is_true("Patient.identifier.subsetOf($this)").await);
    assert!(is_true("Patient.identifier.supersetOf($this.tail())").await);
    assert!(is_true(&format!("{values} ~ {values}")).await);

    // The same items the other way round, then with one of them exchanged.
    let found = engine.evaluate(values, vec![&patient]).await.unwrap();
    let mut reversed: Vec<_> = found.values().iter().rev().copied().collect();
    assert!(equivalent_collections(found.values(), &reversed).unwrap());
    let other = String::from("x");
    reversed[MANY / 3] = &other;
    assert!(!equivalent_collections(found.values(), &reversed).unwrap());
}
