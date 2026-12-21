//! The date and time primitives: what they parse and the text they write.

use haste_fhir_model::datetime::*;

mod proptests;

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
