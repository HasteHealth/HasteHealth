//! The changes made to single values: the reductions of `generalize`, the
//! replacement of `substitute` and the marker left where a required element
//! is redacted.

use crate::policy::Reduce;
use chrono::{Datelike, NaiveDate};
use haste_fhir_model::{
    FHIRRelease,
    datetime::{Date, DateTime},
    types::{
        Age, Extension, ExtensionValueTypeChoice, FHIRBoolean, FHIRCanonical, FHIRCode, FHIRDate,
        FHIRDateTime, FHIRDecimal, FHIRId, FHIRInteger, FHIRMarkdown, FHIROid, FHIRPositiveInt,
        FHIRString, FHIRUnsignedInt, FHIRUri, FHIRUrl, FHIRUuid, Narrative, Quantity,
    },
};
use haste_fhirpath::FPEngine;
use haste_reflect::MetaValue;
use std::{
    any::Any,
    borrow::Cow,
    future::Future,
    pin::pin,
    task::{Context, Poll, Waker},
};

const DATA_ABSENT_REASON: &str = "http://hl7.org/fhir/StructureDefinition/data-absent-reason";

/// The age Safe Harbor stops telling ages apart at: 90 stands for 90 or older.
const OLDEST_AGE: u32 = 90;

/// The three-digit ZIP prefixes of areas holding 20,000 people or fewer, which
/// Safe Harbor replaces by `000` (45 CFR 164.514(b)(2)(i)(B)). The list is the
/// one in the HHS de-identification guidance, from the 2000 Census.
const SPARSE_ZIP3: [&str; 17] = [
    "036", "059", "063", "102", "203", "556", "692", "790", "821", "823", "830", "831", "878",
    "879", "884", "890", "893",
];

/// What stands in for a required element that was redacted: the
/// data-absent-reason extension with code `masked`.
pub(crate) fn masked() -> Extension {
    Extension {
        url: DATA_ABSENT_REASON.to_string(),
        value: Some(ExtensionValueTypeChoice::Code(Box::new(FHIRCode {
            value: Some("masked".to_string()),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The first three digits of a US ZIP code (five digits, or ZIP+4), `000`
/// where few enough people live under them. `None` for anything else, which
/// is then not passed on.
fn zip3(zip: &str) -> Option<&str> {
    let zip = zip.trim();
    let digits = |s: &str, n: usize| s.len() == n && s.bytes().all(|b| b.is_ascii_digit());
    let well_formed = match zip.split_once('-') {
        Some((five, four)) => digits(five, 5) && digits(four, 4),
        None => digits(zip, 5) || digits(zip, 9),
    };
    well_formed.then(|| {
        let prefix = &zip[..3];
        if SPARSE_ZIP3.contains(&prefix) {
            "000"
        } else {
            prefix
        }
    })
}

/// The lower bound of the band of `width` years `age` is in. Every age from
/// 90 up is 90.
fn band(age: u64, width: u32) -> u64 {
    let width = u64::from(width);
    (age / width * width).min(u64::from(OLDEST_AGE))
}

fn band_decimal(age: f64, width: u32) -> Option<f64> {
    let width = f64::from(width);
    (age.is_finite() && age >= 0.0)
        .then(|| ((age / width).floor() * width).min(f64::from(OLDEST_AGE)))
}

/// Whether a date puts its subject over `age` on `today`. A partial date
/// counts from its first day, the oldest it can mean.
fn over_age(year: u16, month: u8, day: u8, age: u32, today: NaiveDate) -> bool {
    NaiveDate::from_ymd_opt(i32::from(year), u32::from(month), u32::from(day))
        .and_then(|date| today.years_since(date))
        .is_some_and(|years| years > age)
}

fn narrow(value: i32) -> Option<u16> {
    u16::try_from(value).ok()
}

fn narrow_month(value: u32) -> Option<u8> {
    u8::try_from(value).ok()
}

/// A date as year, month and day, a part it does not state being its first.
fn date_parts(date: &Date) -> (u16, u8, u8) {
    match *date {
        Date::Year(y) => (y, 1, 1),
        Date::YearMonth(y, m) => (y, m, 1),
        Date::YearMonthDay(y, m, d) => (y, m, d),
    }
}

fn datetime_parts(value: &DateTime) -> Option<(u16, u8, u8)> {
    match value {
        DateTime::Year(y) => Some((*y, 1, 1)),
        DateTime::YearMonth(y, m) => Some((*y, *m, 1)),
        DateTime::YearMonthDay(y, m, d) => Some((*y, *m, *d)),
        DateTime::Iso8601(at) => Some((
            narrow(at.year())?,
            narrow_month(at.month())?,
            narrow_month(at.day())?,
        )),
    }
}

/// Cuts a date to its year, or to year and month. A date already that coarse
/// stays as it is.
fn coarsen(slot: &mut dyn Any, months: bool, age_over: Option<u32>, today: NaiveDate) -> bool {
    let spared =
        |(y, m, d): (u16, u8, u8)| age_over.is_some_and(|age| !over_age(y, m, d, age, today));
    if let Some(date) = slot.downcast_mut::<FHIRDate>() {
        let Some(value) = date.value.as_mut() else {
            return false;
        };
        let (y, m, d) = date_parts(value);
        if !spared((y, m, d)) {
            *value = if months && !matches!(value, Date::Year(_)) {
                Date::YearMonth(y, m)
            } else {
                Date::Year(y)
            };
        }
        return true;
    }
    if let Some(datetime) = slot.downcast_mut::<FHIRDateTime>() {
        let Some(value) = datetime.value.as_mut() else {
            return false;
        };
        let Some((y, m, d)) = datetime_parts(value) else {
            return false;
        };
        if !spared((y, m, d)) {
            *value = if months && !matches!(value, DateTime::Year(_)) {
                DateTime::YearMonth(y, m)
            } else {
                DateTime::Year(y)
            };
        }
        return true;
    }
    false
}

/// A unit that says the quantity counts years: the UCUM code, or one of the
/// ways people write it.
fn in_years(code: Option<&str>, unit: Option<&str>) -> bool {
    code.map_or_else(
        || {
            unit.is_some_and(|unit| {
                ["a", "yr", "yrs", "year", "years"]
                    .iter()
                    .any(|year| unit.eq_ignore_ascii_case(year))
            })
        },
        |code| code == "a",
    )
}

/// Bands the value of an age held as a quantity. Only an age in years can be
/// banded; the value also loses whatever was attached to it.
fn band_quantity(
    value: &mut Option<Box<FHIRDecimal>>,
    code: Option<&str>,
    unit: Option<&str>,
    width: u32,
) -> bool {
    let banded = in_years(code, unit)
        .then(|| value.as_ref().and_then(|v| v.value))
        .flatten()
        .and_then(|age| band_decimal(age, width));
    banded.is_some_and(|banded| {
        *value = Some(Box::new(FHIRDecimal {
            value: Some(banded),
            ..Default::default()
        }));
        true
    })
}

fn text_of<T>(primitive: Option<&T>, value: impl Fn(&T) -> Option<&String>) -> Option<&str> {
    primitive.and_then(value).map(String::as_str)
}

fn band_age(slot: &mut dyn Any, width: u32) -> bool {
    if let Some(age) = slot.downcast_mut::<FHIRInteger>() {
        return age
            .value
            .and_then(|v| u64::try_from(v).ok())
            .and_then(|v| i64::try_from(band(v, width)).ok())
            .is_some_and(|banded| {
                age.value = Some(banded);
                true
            });
    }
    if let Some(age) = slot.downcast_mut::<FHIRUnsignedInt>() {
        return age.value.is_some_and(|v| {
            age.value = Some(band(v, width));
            true
        });
    }
    // A positiveInt cannot hold the 0 a low age bands to.
    if let Some(age) = slot.downcast_mut::<FHIRPositiveInt>() {
        return age
            .value
            .map(|v| band(v, width))
            .filter(|banded| *banded > 0)
            .is_some_and(|banded| {
                age.value = Some(banded);
                true
            });
    }
    if let Some(age) = slot.downcast_mut::<FHIRDecimal>() {
        return age
            .value
            .and_then(|v| band_decimal(v, width))
            .is_some_and(|banded| {
                age.value = Some(banded);
                true
            });
    }
    // An age as a quantity keeps its unit and comparator, and nothing that
    // was attached to it.
    macro_rules! quantity {
        ($($datatype:ty),*) => {
            $(if let Some(age) = slot.downcast_mut::<$datatype>() {
                (age.id, age.extension) = (None, None);
                let code = text_of(age.code.as_deref(), |c| c.value.as_ref());
                let unit = text_of(age.unit.as_deref(), |u| u.value.as_ref());
                return band_quantity(&mut age.value, code, unit, width);
            })*
        };
    }
    quantity!(Age, Quantity);
    false
}

/// The text of a value that is held as a string, whichever primitive it is.
fn text(slot: &mut dyn Any) -> Option<&mut String> {
    macro_rules! held_by {
        ($($primitive:ty),*) => {
            $(if slot.is::<$primitive>() {
                return slot.downcast_mut::<$primitive>().and_then(|p| p.value.as_mut());
            })*
        };
    }
    held_by!(
        FHIRString,
        FHIRMarkdown,
        FHIRCode,
        FHIRId,
        FHIRUri,
        FHIRUrl,
        FHIRCanonical,
        FHIROid,
        FHIRUuid
    );
    slot.downcast_mut::<String>()
}

/// Reduces the value in `slot` and answers whether a value is left. `false`
/// for a value the reduction does not apply to: what cannot be reduced is
/// dropped, not passed on.
pub(crate) fn reduce(
    slot: &mut dyn Any,
    to: Reduce,
    age_over: Option<u32>,
    today: NaiveDate,
) -> bool {
    match to {
        Reduce::Keep => true,
        Reduce::Redact => false,
        Reduce::Year => coarsen(slot, false, age_over, today),
        Reduce::YearMonth => coarsen(slot, true, age_over, today),
        Reduce::AgeBand(width) => band_age(slot, width),
        Reduce::Zip3 => slot
            .downcast_mut::<FHIRString>()
            .and_then(|zip| zip.value.as_mut())
            .is_some_and(|zip| {
                zip3(zip).map(str::to_owned).is_some_and(|prefix| {
                    *zip = prefix;
                    true
                })
            }),
        Reduce::Truncate(length) => text(slot).is_some_and(|text| {
            if let Some((end, _)) = text.char_indices().nth(length) {
                text.truncate(end);
            }
            true
        }),
    }
}

/// Whether `when` holds for `value`. `None` when it cannot be told: the
/// expression failed, did not answer one boolean, or waits on a service the
/// walk does not have.
pub(crate) fn holds(when: &str, value: &dyn MetaValue) -> Option<bool> {
    let engine = FPEngine::new();
    let mut evaluation = pin!(engine.evaluate(when, vec![value]));
    let Poll::Ready(Ok(result)) = evaluation
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    else {
        return None;
    };
    match result.values() {
        [] => Some(false),
        [answer] => {
            let answer = answer.as_any();
            answer
                .downcast_ref::<bool>()
                .copied()
                .or_else(|| answer.downcast_ref::<FHIRBoolean>().and_then(|b| b.value))
        }
        _ => None,
    }
}

/// Puts a replacement into a value of the type it was made for, answering
/// `false` for a value of another type.
pub(crate) type Assign = Box<dyn Fn(&mut dyn Any) -> bool + Send + Sync>;

/// Makes the replacement `substitute` gives an element of `type_name`, of
/// `release`: the literal for a primitive, and for a complex datatype the
/// JSON fragment that spells it.
pub(crate) fn replacement(
    release: FHIRRelease,
    type_name: &str,
    value: &str,
) -> Result<Assign, String> {
    fn assign<T: Clone + Send + Sync + 'static>(replacement: T) -> Assign {
        Box::new(move |slot| {
            slot.downcast_mut::<T>()
                .map(|slot| slot.clone_from(&replacement))
                .is_some()
        })
    }
    let not_a = |error: serde_json::Error| format!("'{value}' is not a {type_name}: {error}");

    if type_name == "http://hl7.org/fhirpath/System.String" {
        return Ok(assign(value.to_string()));
    }
    // A number or boolean is written as it is; every other primitive is a
    // JSON string, and a complex datatype is the fragment given.
    let json: Cow<str> = match type_name {
        "boolean" | "integer" | "unsignedInt" | "positiveInt" | "decimal" => Cow::Borrowed(value),
        primitive if primitive.starts_with(char::is_lowercase) => {
            Cow::Owned(serde_json::Value::from(value).to_string())
        }
        _ => Cow::Borrowed(value),
    };
    match type_name {
        // Datatypes an extension's value cannot be. Read as `release` like
        // every other: it decides the values an extension inside holds.
        "Extension" => release
            .parse_as::<Extension>(json.as_bytes())
            .map(assign)
            .map_err(not_a),
        "Narrative" => {
            let _release = release.enter();
            serde_json::from_str::<Narrative>(&json)
                .map(assign)
                .map_err(not_a)
        }
        // Any other type is read as an extension's value: its key
        // (`valueDate`, `valueAttachment`) names the type, and an extension
        // read as `release` reads every type a value can be, the release's
        // own included. A type a value cannot be is an unknown key.
        _ => {
            let fragment = serde_json::from_str::<serde_json::Value>(&json).map_err(not_a)?;
            let mut key = String::with_capacity("value".len() + type_name.len());
            key.push_str("value");
            let mut chars = type_name.chars();
            key.extend(chars.next().map(|first| first.to_ascii_uppercase()));
            key.push_str(chars.as_str());

            let mut extension = serde_json::Map::with_capacity(2);
            extension.insert("url".to_string(), "substitute".into());
            extension.insert(key, fragment);
            let replacement = release
                .parse_value_as::<Extension>(serde_json::Value::Object(extension))
                .map_err(|error| {
                    format!("substitute cannot write '{value}' as a {type_name}: {error}")
                })?
                .value
                .ok_or_else(|| format!("substitute cannot replace a {type_name}"))?;

            Ok(Box::new(move |slot| replacement.assign_to(slot)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::types::Attachment;
    use haste_fhir_model::types::HumanName;

    fn today() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 6, 15).unwrap()
    }

    fn date(text: &str) -> FHIRDate {
        serde_json::from_str(&format!("\"{text}\"")).unwrap()
    }

    fn reduced<T: Any + Clone>(mut value: T, to: Reduce, age_over: Option<u32>) -> Option<T> {
        reduce(&mut value, to, age_over, today()).then_some(value)
    }

    #[test]
    fn zip_codes_keep_three_digits_unless_sparse() {
        assert_eq!(zip3("02139"), Some("021"));
        assert_eq!(zip3(" 02139-4307 "), Some("021"));
        assert_eq!(zip3("021394307"), Some("021"));
        assert_eq!(zip3("03601"), Some("000"));
        assert_eq!(zip3("89301"), Some("000"));
        for not_a_zip in ["", "0213", "0213A", "SW1A 1AA", "02139-43"] {
            assert_eq!(zip3(not_a_zip), None, "{not_a_zip}");
        }
    }

    #[test]
    fn ages_band_and_stop_at_ninety() {
        assert_eq!(band(37, 5), 35);
        assert_eq!(band(89, 10), 80);
        assert_eq!(band(4, 5), 0);
        assert_eq!(band(90, 5), 90);
        assert_eq!(band(104, 5), 90);
        assert_eq!(band_decimal(37.9, 5), Some(35.0));
        assert_eq!(band_decimal(-1.0, 5), None);
    }

    #[test]
    fn dates_coarsen_to_year_and_month() {
        let year = |text: &str, to| reduced(date(text), to, None).and_then(|d| d.value);
        assert_eq!(year("1984-03-17", Reduce::Year), Some(Date::Year(1984)));
        assert_eq!(
            year("1984-03-17", Reduce::YearMonth),
            Some(Date::YearMonth(1984, 3))
        );
        assert_eq!(year("1984", Reduce::YearMonth), Some(Date::Year(1984)));
        let at: FHIRDateTime = serde_json::from_str("\"1984-03-17T10:00:00Z\"").unwrap();
        assert_eq!(
            reduced(at, Reduce::Year, None).and_then(|d| d.value),
            Some(DateTime::Year(1984))
        );
    }

    #[test]
    fn age_over_spares_the_dates_of_the_younger() {
        let reduce = |text: &str| reduced(date(text), Reduce::Year, Some(89)).and_then(|d| d.value);
        // 90 on 2026-06-15: born on or before 1936-06-15.
        assert_eq!(reduce("1936-06-15"), Some(Date::Year(1936)));
        assert_eq!(reduce("1936-06-16"), Some(Date::YearMonthDay(1936, 6, 16)));
        // A year alone counts from its first day.
        assert_eq!(reduce("1936"), Some(Date::Year(1936)));
        assert_eq!(reduce("2030-01-01"), Some(Date::YearMonthDay(2030, 1, 1)));
    }

    #[test]
    fn a_reduction_drops_what_it_does_not_apply_to() {
        let text = FHIRString {
            value: Some("1984-03-17".into()),
            ..Default::default()
        };
        assert!(reduced(text.clone(), Reduce::Year, None).is_none());
        assert!(reduced(text, Reduce::AgeBand(5), None).is_none());
        assert!(reduced(date("1984"), Reduce::Zip3, None).is_none());
    }

    #[test]
    fn ages_band_only_in_years() {
        let age = |value: f64, code: &str| Age {
            value: Some(Box::new(FHIRDecimal {
                value: Some(value),
                ..Default::default()
            })),
            code: Some(Box::new(FHIRCode {
                value: Some(code.into()),
                ..Default::default()
            })),
            ..Default::default()
        };
        let banded = |value, code| {
            reduced(age(value, code), Reduce::AgeBand(10), None)
                .and_then(|a| a.value)
                .and_then(|v| v.value)
        };
        assert_eq!(banded(47.0, "a"), Some(40.0));
        assert_eq!(banded(93.0, "a"), Some(90.0));
        assert_eq!(banded(18.0, "mo"), None);
    }

    #[test]
    fn text_truncates_on_characters() {
        let text = |value: &str| FHIRString {
            value: Some(value.into()),
            ..Default::default()
        };
        let cut =
            |value: &str, n| reduced(text(value), Reduce::Truncate(n), None).and_then(|t| t.value);
        assert_eq!(cut("abcdef", 3).as_deref(), Some("abc"));
        assert_eq!(cut("ab", 3).as_deref(), Some("ab"));
        assert_eq!(cut("éèêë", 2).as_deref(), Some("éè"));
        assert_eq!(
            reduced("abcdef".to_string(), Reduce::Truncate(2), None).as_deref(),
            Some("ab")
        );
    }

    #[test]
    fn replacements_are_typed() {
        let mut birth = date("1984-03-17");
        assert!(replacement(FHIRRelease::R4, "date", "1900").unwrap()(
            &mut birth
        ));
        assert_eq!(birth.value, Some(Date::Year(1900)));

        let mut name = HumanName::default();
        assert!(replacement(
            FHIRRelease::R4,
            "HumanName",
            r#"{"family":"Anonymous"}"#
        )
        .unwrap()(&mut name));
        assert_eq!(
            name.family.and_then(|f| f.value).as_deref(),
            Some("Anonymous")
        );

        let mut count = FHIRInteger::default();
        assert!(replacement(FHIRRelease::R4, "integer", "7").unwrap()(
            &mut count
        ));
        assert_eq!(count.value, Some(7));

        // A replacement made for one type leaves a value of another alone.
        assert!(!replacement(FHIRRelease::R4, "string", "x").unwrap()(
            &mut birth
        ));
        assert!(replacement(FHIRRelease::R4, "date", "not a date").is_err());
        assert!(replacement(FHIRRelease::R4, "HumanName", "Anonymous").is_err());
        assert!(replacement(FHIRRelease::R4, "BackboneElement", "{}").is_err());
    }

    #[test]
    fn a_type_of_the_release_is_replaced_as_it_reads_it() {
        let mut attachment = Attachment::default();
        let replace = replacement(
            FHIRRelease::R4,
            "Attachment",
            r#"{"contentType":"text/plain","title":"Withheld"}"#,
        )
        .unwrap();
        assert!(replace(&mut attachment));
        assert_eq!(
            attachment.title.and_then(|title| title.value).as_deref(),
            Some("Withheld")
        );
        assert!(!replace(&mut HumanName::default()));
        // Read as another release it is that release's type, not this one's.
        let as_r5 = replacement(FHIRRelease::R5, "Attachment", r#"{"title":"Withheld"}"#).unwrap();
        assert!(!as_r5(&mut Attachment::default()));
    }

    #[test]
    fn an_extension_and_a_narrative_are_read_as_the_release_too() {
        // `valueInteger64` is a value only R5's extensions hold.
        let extension = r#"{"url":"http://example.com/e","valueInteger64":"7"}"#;
        let replace = replacement(FHIRRelease::R5, "Extension", extension).unwrap();
        assert!(replace(&mut Extension::default()));
        assert!(replacement(FHIRRelease::R4, "Extension", extension).is_err());

        let narrative = r#"{"status":"generated","div":"<div>x</div>","extension":[{"url":"http://example.com/e","valueInteger64":"7"}]}"#;
        let replace = replacement(FHIRRelease::R5, "Narrative", narrative).unwrap();
        assert!(replace(&mut Narrative::default()));
        assert!(replacement(FHIRRelease::R4, "Narrative", narrative).is_err());
    }

    #[test]
    fn predicates_answer_for_the_value_alone() {
        let birth = date("1930-01-01");
        assert_eq!(holds("$this < @1940-01-01", &birth), Some(true));
        assert_eq!(holds("$this > @1940-01-01", &birth), Some(false));
        assert_eq!(holds("$this.nope", &birth), Some(false));
        assert_eq!(holds("'text'", &birth), None);
    }
}
