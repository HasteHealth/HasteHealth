use chrono::{Datelike, Days, NaiveDate, Timelike};
use regex::Regex;
use std::fmt;
use std::sync::LazyLock;

mod reflect;
mod serialize;

#[cfg(test)]
mod proptests;

#[derive(Debug, Clone, PartialEq)]
pub enum DateTime {
    Year(u16),
    YearMonth(u16, u8),
    YearMonthDay(u16, u8, u8),
    Iso8601(chrono::DateTime<chrono::Utc>),
}

/// Text of a known greatest length, built on the stack and written in one piece.
struct Text<const N: usize> {
    bytes: [u8; N],
    len: usize,
}

impl<const N: usize> Text<N> {
    const fn new() -> Self {
        Text {
            bytes: [0; N],
            len: 0,
        }
    }

    fn push(&mut self, byte: u8) {
        self.bytes[self.len] = byte;
        self.len += 1;
    }

    /// `number` in `width` digits, zero-padded. The caller keeps it within `width`.
    fn push_digits(&mut self, mut number: u32, width: usize) {
        for slot in self.bytes[self.len..self.len + width].iter_mut().rev() {
            *slot = b'0' + (number % 10) as u8;
            number /= 10;
        }
        self.len += width;
    }

    fn write(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Only ASCII digits and punctuation are pushed.
        f.write_str(std::str::from_utf8(&self.bytes[..self.len]).map_err(|_| fmt::Error)?)
    }
}

/// `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
fn write_date(
    f: &mut fmt::Formatter<'_>,
    year: u16,
    month: Option<u8>,
    day: Option<u8>,
) -> fmt::Result {
    // Parsing gives a year of four digits and a month and day of two. A value
    // built with more is written by the formatter, which widens the field.
    if year > 9999 || month.is_some_and(|m| m > 99) || day.is_some_and(|d| d > 99) {
        write!(f, "{year:04}")?;
        if let Some(month) = month {
            write!(f, "-{month:02}")?;
        }
        if let Some(day) = day {
            write!(f, "-{day:02}")?;
        }
        return Ok(());
    }
    let mut text = Text::<10>::new();
    text.push_digits(u32::from(year), 4);
    for part in [month, day].into_iter().flatten() {
        text.push(b'-');
        text.push_digits(u32::from(part), 2);
    }
    text.write(f)
}

/// What `to_rfc3339` gives, without the `String` it builds.
fn write_rfc3339(
    f: &mut fmt::Formatter<'_>,
    datetime: &chrono::DateTime<chrono::Utc>,
) -> fmt::Result {
    let (date, time) = (datetime.date_naive(), datetime.time());
    // Only a year of four digits has a fixed layout.
    let Some(year) = u32::try_from(date.year()).ok().filter(|year| *year <= 9999) else {
        return f.write_str(&datetime.to_rfc3339());
    };
    // Chrono keeps a leap second as second 59 with a second of nanoseconds more.
    let leap = time.nanosecond() >= 1_000_000_000;
    let nanosecond = time.nanosecond() % 1_000_000_000;

    let mut text = Text::<35>::new();
    text.push_digits(year, 4);
    text.push(b'-');
    text.push_digits(date.month(), 2);
    text.push(b'-');
    text.push_digits(date.day(), 2);
    text.push(b'T');
    text.push_digits(time.hour(), 2);
    text.push(b':');
    text.push_digits(time.minute(), 2);
    text.push(b':');
    text.push_digits(time.second() + u32::from(leap), 2);
    if nanosecond != 0 {
        text.push(b'.');
        // Whole milliseconds, whole microseconds, or nanoseconds.
        if nanosecond % 1_000_000 == 0 {
            text.push_digits(nanosecond / 1_000_000, 3);
        } else if nanosecond % 1_000 == 0 {
            text.push_digits(nanosecond / 1_000, 6);
        } else {
            text.push_digits(nanosecond, 9);
        }
    }
    for byte in *b"+00:00" {
        text.push(byte);
    }
    text.write(f)
}

impl fmt::Display for DateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DateTime::Year(year) => write_date(f, *year, None, None),
            DateTime::YearMonth(year, month) => write_date(f, *year, Some(*month), None),
            DateTime::YearMonthDay(year, month, day) => {
                write_date(f, *year, Some(*month), Some(*day))
            }
            DateTime::Iso8601(dt) => write_rfc3339(f, dt),
        }
    }
}

impl TryFrom<DateTime> for chrono::DateTime<chrono::Utc> {
    type Error = ParseError;

    fn try_from(value: DateTime) -> Result<Self, Self::Error> {
        match value {
            // "1996-12-19T16:39:57-08:00"
            DateTime::Year(year) => {
                let datetime = chrono::DateTime::parse_from_rfc3339(
                    format!("{year}-01-01T00:00:00Z").as_str(),
                )
                .map_err(|_| ParseError::InvalidFormat)?;

                Ok(datetime.with_timezone(&chrono::Utc))
            }
            DateTime::YearMonth(year, month) => {
                let datetime = chrono::DateTime::parse_from_rfc3339(
                    format!("{year}-{month:02}-01T00:00:00Z").as_str(),
                )
                .map_err(|_| ParseError::InvalidFormat)?;

                Ok(datetime.with_timezone(&chrono::Utc))
            }
            DateTime::YearMonthDay(year, month, day) => {
                let datetime = chrono::DateTime::parse_from_rfc3339(
                    format!("{year}-{month:02}-{day:02}T00:00:00Z").as_str(),
                )
                .map_err(|_| ParseError::InvalidFormat)?;

                Ok(datetime.with_timezone(&chrono::Utc))
            }
            DateTime::Iso8601(dt) => Ok(dt),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Date {
    Year(u16),
    YearMonth(u16, u8),
    YearMonthDay(u16, u8, u8),
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Date::Year(year) => write_date(f, *year, None, None),
            Date::YearMonth(year, month) => write_date(f, *year, Some(*month), None),
            Date::YearMonthDay(year, month, day) => write_date(f, *year, Some(*month), Some(*day)),
        }
    }
}

impl Date {
    /// The digits written, as `FHIRPath` `precision()` counts them.
    #[must_use]
    pub fn precision(&self) -> i64 {
        match self {
            Date::Year(_) => 4,
            Date::YearMonth(..) => 6,
            Date::YearMonthDay(..) => 8,
        }
    }
}

impl DateTime {
    /// The digits written, as `FHIRPath` `precision()` counts them. A full time counts
    /// to the second, or the millisecond when it has a fraction.
    #[must_use]
    pub fn precision(&self) -> i64 {
        match self {
            DateTime::Year(_) => 4,
            DateTime::YearMonth(..) => 6,
            DateTime::YearMonthDay(..) => 8,
            DateTime::Iso8601(dt) if dt.nanosecond() == 0 => 14,
            DateTime::Iso8601(_) => 17,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Instant {
    Iso8601(chrono::DateTime<chrono::Utc>),
}

impl Instant {
    #[must_use]
    pub fn format(&self, fmt: &str) -> String {
        match self {
            Instant::Iso8601(dt) => dt.to_utc().format(fmt).to_string(),
        }
    }
}

impl fmt::Display for Instant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Instant::Iso8601(dt) => write_rfc3339(f, dt),
        }
    }
}

/// A time of day. FHIR's `time` always has seconds; `FHIRPath`'s also allows
/// hour and minute precision.
#[derive(Debug, Clone, PartialEq)]
pub enum Time {
    Hour(u8),
    HourMinute(u8, u8),
    HourMinuteSecond(chrono::NaiveTime),
    /// Seconds written with a fraction, as in a `FHIRPath` literal `@T10:30:00.000`.
    /// Kept apart so `precision()` sees the digits, which `NaiveTime` drops when zero.
    HourMinuteSecondFraction(chrono::NaiveTime),
}

impl Time {
    /// The digits written, as `FHIRPath` `precision()` counts them.
    #[must_use]
    pub fn precision(&self) -> i64 {
        match self {
            Time::Hour(_) => 2,
            Time::HourMinute(..) => 4,
            Time::HourMinuteSecond(time) if time.nanosecond() == 0 => 6,
            Time::HourMinuteSecond(_) | Time::HourMinuteSecondFraction(_) => 9,
        }
    }
}

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Time::Hour(hour) => write!(f, "{hour:02}"),
            Time::HourMinute(hour, minute) => write!(f, "{hour:02}:{minute:02}"),
            Time::HourMinuteSecond(time) | Time::HourMinuteSecondFraction(time) => {
                write!(f, "{}", time.format("%H:%M:%S%.f"))
            }
        }
    }
}

#[derive(Debug)]
pub enum ParseError {
    InvalidFormat,
}

pub static DATE_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?<year>[0-9]([0-9]([0-9][1-9]|[1-9]0)|[1-9]00)|[1-9]000)(-(?<month>0[1-9]|1[0-2])(-(?<day>0[1-9]|[1-2][0-9]|3[0-1]))?)?$",
    ).unwrap()
});

pub static DATETIME_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?<year>[0-9]([0-9]([0-9][1-9]|[1-9]0)|[1-9]00)|[1-9]000)(-(?<month>0[1-9]|1[0-2])(-(?<day>0[1-9]|[1-2][0-9]|3[0-1])(?<time>T([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)(\.[0-9]+)?(Z|(\+|-)((0[0-9]|1[0-3]):[0-5][0-9]|14:00)))?)?)?$",
    ).unwrap()
});

pub static INSTANT_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^([0-9]([0-9]([0-9][1-9]|[1-9]0)|[1-9]00)|[1-9]000)-(0[1-9]|1[0-2])-(0[1-9]|[1-2][0-9]|3[0-1])T([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)(\.[0-9]+)?(Z|(\+|-)((0[0-9]|1[0-3]):[0-5][0-9]|14:00))$",
    ).unwrap()
});

pub static TIME_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)(\.[0-9]+)?$").unwrap()
});

/// A FHIR `time`, or one cut off after the hour or minute.
static PARTIAL_TIME_REGEX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([01][0-9]|2[0-3])(?::([0-5][0-9])(?::([0-5][0-9]|60)(\.[0-9]+)?)?)?$").unwrap()
});

/// A capture the regex matched as digits.
#[inline]
fn captured<T: std::str::FromStr>(capture: regex::Match<'_>) -> T
where
    T::Err: std::fmt::Debug,
{
    capture.as_str().parse().expect("the regex matched digits")
}

/// The digits at `range` of text a date regex matched. The regexes fix the
/// layout as `YYYY-MM-DD` in ASCII digits, so the year, month and day sit at
/// known offsets and need no capture groups to find.
#[inline]
fn digits<T: std::str::FromStr>(text: &str, range: std::ops::Range<usize>) -> T
where
    T::Err: std::fmt::Debug,
{
    text[range].parse().expect("the regex matched digits")
}

/// The calendar date `day` of `month` names. The regexes admit any day up
/// to 31; a day the month lacks carries into the next month as chrono
/// counts from the first: `2023-02-30` is `2023-03-02`, `2024-06-31` is
/// `2024-07-01`. Every month has 28 days, so only a later day is checked.
#[inline]
fn calendar_date(year: u16, month: u8, day: u8) -> Result<(u16, u8, u8), ParseError> {
    let (y, m) = (i32::from(year), u32::from(month));
    if day <= 28 || NaiveDate::from_ymd_opt(y, m, u32::from(day)).is_some() {
        return Ok((year, month, day));
    }
    let carried = NaiveDate::from_ymd_opt(y, m, 1)
        .and_then(|first| first.checked_add_days(Days::new(u64::from(day).saturating_sub(1))))
        .ok_or(ParseError::InvalidFormat)?;
    Ok((
        u16::try_from(carried.year()).map_err(|_| ParseError::InvalidFormat)?,
        u8::try_from(carried.month()).map_err(|_| ParseError::InvalidFormat)?,
        u8::try_from(carried.day()).map_err(|_| ParseError::InvalidFormat)?,
    ))
}

/// RFC 3339 text a regex matched, parsed. Chrono rejects a day the month
/// lacks, so that text is parsed again with the day carried over
/// ([`calendar_date`]); the regex fixes the date at ten characters.
#[inline]
fn parse_rfc3339(text: &str) -> Result<chrono::DateTime<chrono::FixedOffset>, ParseError> {
    if let Ok(datetime) = chrono::DateTime::parse_from_rfc3339(text) {
        return Ok(datetime);
    }
    let (date, time) = text.split_at(10);
    let (year, rest) = date.split_once('-').ok_or(ParseError::InvalidFormat)?;
    let (month, day) = rest.split_once('-').ok_or(ParseError::InvalidFormat)?;
    let (year, month, day) = calendar_date(
        year.parse().map_err(|_| ParseError::InvalidFormat)?,
        month.parse().map_err(|_| ParseError::InvalidFormat)?,
        day.parse().map_err(|_| ParseError::InvalidFormat)?,
    )?;
    chrono::DateTime::parse_from_rfc3339(&format!("{year:04}-{month:02}-{day:02}{time}"))
        .map_err(|_| ParseError::InvalidFormat)
}

/// Parses a FHIR `instant`.
///
/// # Errors
///
/// Returns [`ParseError::InvalidFormat`] if the input is not a valid FHIR `instant`.
pub fn parse_instant(instant_string: &str) -> Result<Instant, ParseError> {
    if INSTANT_REGEX.is_match(instant_string) {
        let datetime = parse_rfc3339(instant_string)?;
        Ok(Instant::Iso8601(datetime.with_timezone(&chrono::Utc)))
    } else {
        Err(ParseError::InvalidFormat)
    }
}

/// Parses a FHIR `time`, which always has seconds.
///
/// # Errors
///
/// Returns [`ParseError::InvalidFormat`] if the input is not a valid FHIR `time`.
pub fn parse_time(time_string: &str) -> Result<Time, ParseError> {
    if TIME_REGEX.is_match(time_string) {
        chrono::NaiveTime::parse_from_str(time_string, "%H:%M:%S%.f")
            .map(Time::HourMinuteSecond)
            .map_err(|_| ParseError::InvalidFormat)
    } else {
        Err(ParseError::InvalidFormat)
    }
}

/// A `FHIRPath` Time, which unlike a FHIR `time` may stop at hour or minute.
///
/// # Errors
///
/// Returns [`ParseError::InvalidFormat`] if the input is not a valid `FHIRPath` Time.
pub fn parse_partial_time(time_string: &str) -> Result<Time, ParseError> {
    let captures = PARTIAL_TIME_REGEX
        .captures(time_string)
        .ok_or(ParseError::InvalidFormat)?;
    match (captures.get(1), captures.get(2)) {
        (Some(hour), None) => Ok(Time::Hour(captured(hour))),
        (Some(hour), Some(minute)) if time_string.len() == 5 => {
            Ok(Time::HourMinute(captured(hour), captured(minute)))
        }
        _ => parse_time(time_string).map(|time| match time {
            Time::HourMinuteSecond(t) if time_string.contains('.') => {
                Time::HourMinuteSecondFraction(t)
            }
            time => time,
        }),
    }
}

/// Parses a FHIR `dateTime`, at year, month, day or full RFC 3339 precision.
///
/// # Errors
///
/// Returns [`ParseError::InvalidFormat`] if the input is not a valid FHIR `dateTime`.
pub fn parse_datetime(datetime_string: &str) -> Result<DateTime, ParseError> {
    // Text longer than `YYYY-MM-DD` can only be the full form, and the full
    // form's grammar is the instant's.
    if datetime_string.len() > 10 {
        if !INSTANT_REGEX.is_match(datetime_string) {
            return Err(ParseError::InvalidFormat);
        }
        let datetime = parse_rfc3339(datetime_string)?;
        return Ok(DateTime::Iso8601(datetime.with_timezone(&chrono::Utc)));
    }
    if !DATETIME_REGEX.is_match(datetime_string) {
        return Err(ParseError::InvalidFormat);
    }
    // A match without a time is `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
    match datetime_string.len() {
        4 => Ok(DateTime::Year(digits(datetime_string, 0..4))),
        7 => Ok(DateTime::YearMonth(
            digits(datetime_string, 0..4),
            digits(datetime_string, 5..7),
        )),
        _ => {
            let (year, month, day) = calendar_date(
                digits(datetime_string, 0..4),
                digits(datetime_string, 5..7),
                digits(datetime_string, 8..10),
            )?;
            Ok(DateTime::YearMonthDay(year, month, day))
        }
    }
}

/// Parses a FHIR `date`, at year, month or day precision.
///
/// # Errors
///
/// Returns [`ParseError::InvalidFormat`] if the input is not a valid FHIR `date`.
pub fn parse_date(date_string: &str) -> Result<Date, ParseError> {
    if !DATE_REGEX.is_match(date_string) {
        return Err(ParseError::InvalidFormat);
    }
    // A match is `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
    match date_string.len() {
        4 => Ok(Date::Year(digits(date_string, 0..4))),
        7 => Ok(Date::YearMonth(
            digits(date_string, 0..4),
            digits(date_string, 5..7),
        )),
        _ => {
            let (year, month, day) = calendar_date(
                digits(date_string, 0..4),
                digits(date_string, 5..7),
                digits(date_string, 8..10),
            )?;
            Ok(Date::YearMonthDay(year, month, day))
        }
    }
}

#[derive(Clone, Copy)]
pub enum DateKind {
    DateTime,
    Date,
    Time,
    Instant,
}

pub enum DateResult {
    DateTime(DateTime),
    Date(Date),
    Time(Time),
    Instant(Instant),
}

/// Parses `input` as the FHIR primitive `kind` names.
///
/// # Errors
///
/// Returns [`ParseError::InvalidFormat`] if the input is not valid for `kind`.
pub fn parse(kind: DateKind, input: &str) -> Result<DateResult, ParseError> {
    match kind {
        DateKind::DateTime => Ok(DateResult::DateTime(parse_datetime(input)?)),
        DateKind::Date => Ok(DateResult::Date(parse_date(input)?)),
        DateKind::Time => Ok(DateResult::Time(parse_time(input)?)),
        DateKind::Instant => Ok(DateResult::Instant(parse_instant(input)?)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(seconds: i64, nanoseconds: u32) -> chrono::DateTime<chrono::Utc> {
        chrono::DateTime::from_timestamp(seconds, nanoseconds).unwrap()
    }

    #[test]
    fn dates_and_date_times_render_exact_text() {
        assert_eq!(Date::Year(987).to_string(), "0987");
        assert_eq!(Date::YearMonth(2024, 3).to_string(), "2024-03");
        assert_eq!(DateTime::YearMonthDay(2024, 3, 5).to_string(), "2024-03-05");
        // 2024-03-15T10:30:00Z
        let base = 1_710_498_600;
        assert_eq!(
            DateTime::Iso8601(utc(base, 0)).to_string(),
            "2024-03-15T10:30:00+00:00"
        );
        assert_eq!(
            DateTime::Iso8601(utc(base, 120_000_000)).to_string(),
            "2024-03-15T10:30:00.120+00:00"
        );
        assert_eq!(
            Instant::Iso8601(utc(base, 120_000)).to_string(),
            "2024-03-15T10:30:00.000120+00:00"
        );
        assert_eq!(
            DateTime::Iso8601(utc(base, 120)).to_string(),
            "2024-03-15T10:30:00.000000120+00:00"
        );
        // 2016-12-31T23:59:59Z with a leap second.
        assert_eq!(
            DateTime::Iso8601(utc(1_483_228_799, 1_000_000_000)).to_string(),
            "2016-12-31T23:59:60+00:00"
        );
        // Year 10000 is chrono's `+10000-...`.
        let far = utc(253_402_300_800, 0);
        assert_eq!(
            DateTime::Iso8601(far).to_string(),
            "+10000-01-01T00:00:00+00:00"
        );
    }

    #[test]
    fn parse_datetime_reads_each_precision() {
        assert_eq!(parse_datetime("2024").unwrap(), DateTime::Year(2024));
        assert_eq!(
            parse_datetime("2024-03").unwrap(),
            DateTime::YearMonth(2024, 3)
        );
        assert_eq!(
            parse_datetime("2024-03-15").unwrap(),
            DateTime::YearMonthDay(2024, 3, 15)
        );
        // A day the month lacks carries into the next month.
        assert_eq!(
            parse_datetime("2023-02-30").unwrap(),
            DateTime::YearMonthDay(2023, 3, 2)
        );
        let utc = |text: &str| {
            DateTime::Iso8601(
                chrono::DateTime::parse_from_rfc3339(text)
                    .unwrap()
                    .with_timezone(&chrono::Utc),
            )
        };
        assert_eq!(
            parse_datetime("2024-03-15T10:30:00.123+02:00").unwrap(),
            utc("2024-03-15T08:30:00.123Z")
        );
        assert_eq!(
            parse_datetime("2024-02-30T10:30:00Z").unwrap(),
            utc("2024-03-01T10:30:00Z")
        );

        assert_eq!(parse_date("2024").unwrap(), Date::Year(2024));
        assert_eq!(parse_date("2024-03").unwrap(), Date::YearMonth(2024, 3));
        assert_eq!(
            parse_date("2024-03-15").unwrap(),
            Date::YearMonthDay(2024, 3, 15)
        );
        assert_eq!(
            parse_date("2023-02-30").unwrap(),
            Date::YearMonthDay(2023, 3, 2)
        );
    }

    #[test]
    fn parse_date_and_datetime_reject_what_the_regexes_reject() {
        for text in [
            "2024-13",
            "2024-03-32",
            "20244",
            "2024-03-15T10:30:00",
            "2024-03-15T10:30:00Z\n",
            "2024-03-15\n",
            "२०२४",
            "2024-03-15T",
            "",
        ] {
            assert!(parse_datetime(text).is_err(), "{text:?}");
            assert!(parse_date(text).is_err(), "{text:?}");
        }
        // A date has no time.
        assert!(parse_date("2024-03-15T10:30:00Z").is_err());
    }

    #[test]
    fn test_parse_time() {
        assert!(parse_time("12:34:56").is_ok());
        assert!(parse_time("23:59:59").is_ok());
        assert!(parse_time("23:59:59.232").is_ok());
        assert_eq!(
            parse_time("23:59:59.232").unwrap(),
            Time::HourMinuteSecond(chrono::NaiveTime::from_hms_milli_opt(23, 59, 59, 232).unwrap())
        );
    }

    #[test]
    fn test_parse_instant() {
        assert!(parse_instant("2015-02-07T13:28:17.239+02:00").is_ok());
        assert!(parse_instant("2017-01-01T00:00:00Z").is_ok());
    }

    #[test]
    fn test_parse_date() {
        assert_eq!(parse_date("2023").unwrap(), Date::Year(2023));
        assert_eq!(parse_date("2023-01").unwrap(), Date::YearMonth(2023, 1));
        assert_eq!(
            parse_date("2023-01-01").unwrap(),
            Date::YearMonthDay(2023, 1, 1)
        );

        assert_eq!(
            Date::YearMonthDay(2023, 1, 19),
            parse_date("2023-01-19").unwrap()
        );

        assert!(parse_date("2023-01-33").is_err());
        assert!(parse_date("2023-13-30").is_err());
        assert!(parse_date("2023-01-01T12:00:00Z").is_err());
    }
    #[test]
    fn test_parse_datetime() {
        assert_eq!(parse_datetime("2023").unwrap(), DateTime::Year(2023));
        assert_eq!(
            parse_datetime("2023-01").unwrap(),
            DateTime::YearMonth(2023, 1)
        );
        assert_eq!(
            parse_datetime("2023-01-01").unwrap(),
            DateTime::YearMonthDay(2023, 1, 1)
        );

        assert_eq!(
            DateTime::YearMonthDay(2023, 1, 19),
            parse_datetime("2023-01-19").unwrap()
        );

        // Invalid day won't parse.
        assert!(parse_datetime("2023-01-42").is_err());

        assert_eq!(
            parse_datetime("2023-01-01T12:00:00Z").unwrap(),
            DateTime::Iso8601(
                chrono::DateTime::parse_from_rfc3339("2023-01-01T12:00:00Z")
                    .unwrap()
                    .with_timezone(&chrono::Utc)
            )
        );
        assert!(parse_datetime("2023-01-01T12:00:00+00:00").is_ok());
        assert!(parse_datetime("2023-01-01T12:00:00+01:00").is_ok());
        assert!(parse_datetime("2023-01-01T12:00:00-01:00").is_ok());
        assert!(parse_datetime("2023-01-01T12:00:00+02:00").is_ok());
        assert!(parse_datetime("2023-01-01T12:00:00-02:00").is_ok());
        assert!(parse_datetime("2023-01-01T12:00:00+14:00").is_ok());
    }
}
