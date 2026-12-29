//! Comparing Date, `DateTime` and Time values for `=`, `!=`, `~`, `!~`, `<`, `>`, `<=` and
//! `>=` (<https://hl7.org/fhirpath/N1/#datetime-equality> and
//! <https://hl7.org/fhirpath/N1/#comparison>).
//!
//! Values are compared one precision at a time, from the year (the hour for a Time) down to
//! the second, where seconds and milliseconds are one precision. A Date compares as a
//! `DateTime` of the same precision, and a FHIR `instant` as a `DateTime`. Times with a
//! timezone offset are compared in UTC.

use crate::partial_datetime::{PartialDateTime, naive_time};
use chrono::{Datelike, NaiveDateTime, NaiveTime, Timelike};
use haste_fhir_model::datetime::{Date, DateTime, Instant, Time};
use haste_reflect::MetaValue;
use std::cmp::Ordering;

/// How two Date, `DateTime` or Time values compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TemporalOrder {
    Ordered(Ordering),
    /// They agree as far as both go but one has a precision the other lacks, or both have a
    /// time and only one has a timezone offset. `=` and the ordering operators give empty,
    /// `~` gives false.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kind {
    /// A Date, `DateTime` or `instant`.
    DateTime,
    Time,
}

/// A value's parts from the coarsest precision down: year, month, day, hour, minute and
/// second for a `DateTime`, hour, minute and second for a Time. The second is in
/// nanoseconds, so a fraction is part of it.
#[derive(PartialEq, Eq, Hash)]
struct Parts {
    kind: Kind,
    values: [i64; 6],
    len: usize,
    /// Whether the time has a timezone offset; `None` when there is no time.
    zoned: Option<bool>,
}

fn nanoseconds(time: NaiveTime) -> i64 {
    i64::from(time.second()) * 1_000_000_000 + i64::from(time.nanosecond())
}

/// The number of parts a Time has.
fn time_len(time: &Time) -> usize {
    match time {
        Time::Hour(_) => 1,
        Time::HourMinute(..) => 2,
        Time::HourMinuteSecond(_) | Time::HourMinuteSecondFraction(_) => 3,
    }
}

impl Parts {
    fn date(parts: &[i64]) -> Self {
        let mut values = [0; 6];
        values[..parts.len()].copy_from_slice(parts);
        Parts {
            kind: Kind::DateTime,
            values,
            len: parts.len(),
            zoned: None,
        }
    }

    fn date_time(value: &NaiveDateTime, len: usize, zoned: bool) -> Self {
        Parts {
            kind: Kind::DateTime,
            values: [
                i64::from(value.year()),
                i64::from(value.month()),
                i64::from(value.day()),
                i64::from(value.hour()),
                i64::from(value.minute()),
                nanoseconds(value.time()),
            ],
            len,
            zoned: Some(zoned),
        }
    }

    /// `value`'s parts, given its type, one [`is_temporal`] accepts.
    fn of(value: &dyn MetaValue, fhir_type: &str) -> Option<Self> {
        if let Some(datetime) = value.as_any().downcast_ref::<PartialDateTime>() {
            return Some(Parts::date_time(
                &datetime.utc()?,
                3 + time_len(&datetime.time),
                datetime.offset.is_some(),
            ));
        }
        // A FHIR primitive holds its System value in `value`, read the same way through a Box.
        let value = match fhir_type {
            "date" | "dateTime" | "instant" | "time" => value.get_field("value")?,
            _ => value,
        };
        let any = value.as_any();
        if let Some(date) = any.downcast_ref::<Date>() {
            Some(match date {
                Date::Year(year) => Parts::date(&[i64::from(*year)]),
                Date::YearMonth(year, month) => Parts::date(&[i64::from(*year), i64::from(*month)]),
                Date::YearMonthDay(year, month, day) => {
                    Parts::date(&[i64::from(*year), i64::from(*month), i64::from(*day)])
                }
            })
        } else if let Some(date_time) = any.downcast_ref::<DateTime>() {
            Some(match date_time {
                DateTime::Year(year) => Parts::date(&[i64::from(*year)]),
                DateTime::YearMonth(year, month) => {
                    Parts::date(&[i64::from(*year), i64::from(*month)])
                }
                DateTime::YearMonthDay(year, month, day) => {
                    Parts::date(&[i64::from(*year), i64::from(*month), i64::from(*day)])
                }
                DateTime::Iso8601(utc) => Parts::date_time(&utc.naive_utc(), 6, true),
            })
        } else if let Some(Instant::Iso8601(utc)) = any.downcast_ref::<Instant>() {
            Some(Parts::date_time(&utc.naive_utc(), 6, true))
        } else if let Some(time) = any.downcast_ref::<Time>() {
            let clock = naive_time(time);
            Some(Parts {
                kind: Kind::Time,
                values: [
                    i64::from(clock.hour()),
                    i64::from(clock.minute()),
                    nanoseconds(clock),
                    0,
                    0,
                    0,
                ],
                len: time_len(time),
                zoned: None,
            })
        } else {
            None
        }
    }
}

/// Whether `fhir_type` is a Date, `DateTime`, `instant` or Time type: a check on the name
/// alone, so other values pay almost nothing for being asked.
fn is_temporal(fhir_type: &str) -> bool {
    matches!(
        fhir_type,
        "date"
            | "dateTime"
            | "instant"
            | "time"
            | "http://hl7.org/fhirpath/System.Date"
            | "http://hl7.org/fhirpath/System.DateTime"
            | "http://hl7.org/fhirpath/System.Instant"
            | "http://hl7.org/fhirpath/System.Time"
    )
}

/// What a Date, `DateTime` or Time equals others by: two have the same key exactly when
/// [`temporal_order`] finds them equal.
#[derive(PartialEq, Eq, Hash)]
pub struct TemporalKey(Parts);

/// `None` for a value that is not a Date, `DateTime` or Time, or holds none.
pub fn temporal_key(value: &dyn MetaValue) -> Option<TemporalKey> {
    let fhir_type = value.fhir_type();
    if !is_temporal(fhir_type) {
        return None;
    }
    let mut parts = Parts::of(value, fhir_type)?;
    // Only the parts a value has are compared.
    parts.values[parts.len..].fill(0);
    Some(TemporalKey(parts))
}

/// How `left` compares with `right`, or `None` when they are not both Date or `DateTime`
/// values, or both Time values.
pub fn temporal_order(left: &dyn MetaValue, right: &dyn MetaValue) -> Option<TemporalOrder> {
    let left_type = left.fhir_type();
    if !is_temporal(left_type) {
        return None;
    }
    let right_type = right.fhir_type();
    if !is_temporal(right_type) {
        return None;
    }
    let (left, right) = (Parts::of(left, left_type)?, Parts::of(right, right_type)?);
    if left.kind != right.kind {
        return None;
    }
    // Without a default offset, a time with one cannot be compared with a time without.
    if matches!((left.zoned, right.zoned), (Some(l), Some(r)) if l != r) {
        return Some(TemporalOrder::Unknown);
    }
    for (l, r) in left.values[..left.len]
        .iter()
        .zip(&right.values[..right.len])
    {
        if l != r {
            return Some(TemporalOrder::Ordered(l.cmp(r)));
        }
    }
    Some(if left.len == right.len {
        TemporalOrder::Ordered(Ordering::Equal)
    } else {
        TemporalOrder::Unknown
    })
}
