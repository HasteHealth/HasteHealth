//! Parsing of the FHIR date and time primitives, which every resource with
//! a date goes through.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::datetime::{
    Date, DateTime, parse_date, parse_datetime, parse_instant, parse_time,
};
use haste_fhir_model::r4::generated::resources::Observation;

/// A vital sign as the server stores and returns it: `meta.lastUpdated`,
/// `effectiveDateTime` and `issued` are full date-times.
const OBSERVATION: &str = r#"{"resourceType":"Observation","id":"9d72f8a4-a93b-8d73-8830-9065311c8b90","meta":{"versionId":"1042","lastUpdated":"2024-03-15T10:30:00.123+00:00","profile":["http://hl7.org/fhir/StructureDefinition/heartrate","http://hl7.org/fhir/StructureDefinition/vitalsigns"]},"status":"final","category":[{"coding":[{"system":"http://terminology.hl7.org/CodeSystem/observation-category","code":"vital-signs","display":"vital-signs"}]}],"code":{"coding":[{"system":"http://loinc.org","code":"8867-4","display":"Heart rate"}],"text":"Heart rate"},"subject":{"reference":"Patient/b0a06ead-cc42-aa48-dad6-841d4aa679fa"},"encounter":{"reference":"Encounter/d331b9e7-cc03-6a74-ecac-64fedddb57a9"},"effectiveDateTime":"1992-04-10T04:14:47-04:00","issued":"1992-04-10T04:14:47.085-04:00","valueQuantity":{"value":99,"unit":"/min","system":"http://unitsofmeasure.org","code":"/min"}}"#;

fn parsing(c: &mut Criterion) {
    let mut group = c.benchmark_group("datetime_parse");
    group.bench_function("date year", |b| b.iter(|| parse_date(black_box("2024"))));
    group.bench_function("date month", |b| {
        b.iter(|| parse_date(black_box("2024-03")))
    });
    group.bench_function("date day", |b| {
        b.iter(|| parse_date(black_box("2024-03-15")))
    });
    group.bench_function("dateTime day", |b| {
        b.iter(|| parse_datetime(black_box("2024-03-15")))
    });
    group.bench_function("dateTime full", |b| {
        b.iter(|| parse_datetime(black_box("2024-03-15T10:30:00.123+02:00")))
    });
    group.bench_function("instant", |b| {
        b.iter(|| parse_instant(black_box("2024-03-15T10:30:00.123Z")))
    });
    group.bench_function("time", |b| b.iter(|| parse_time(black_box("10:30:00.123"))));
    group.finish();
}

fn rendering(c: &mut Criterion) {
    let mut group = c.benchmark_group("datetime_render");
    let year = Date::Year(2024);
    let day = DateTime::YearMonthDay(2024, 3, 15);
    group.bench_function("date year", |b| b.iter(|| black_box(&year).to_string()));
    group.bench_function("dateTime day", |b| b.iter(|| black_box(&day).to_string()));
    group.finish();
}

/// Through `serde_json`, which is how a resource's dates are written.
fn serializing(c: &mut Criterion) {
    let mut group = c.benchmark_group("datetime_serialize");
    let year = Date::Year(2024);
    let day = Date::YearMonthDay(2024, 3, 15);
    let full = parse_datetime("2024-03-15T10:30:00.123+02:00").expect("a valid dateTime");
    let days = vec![day.clone(); 20];
    group.bench_function("date year", |b| {
        b.iter(|| serde_json::to_string(black_box(&year)))
    });
    group.bench_function("date day", |b| {
        b.iter(|| serde_json::to_string(black_box(&day)))
    });
    group.bench_function("dateTime full", |b| {
        b.iter(|| serde_json::to_string(black_box(&full)))
    });
    group.bench_function("20 dates", |b| {
        b.iter(|| serde_json::to_string(black_box(&days)))
    });
    let instant = parse_instant("2024-03-15T10:30:00Z").expect("a valid instant");
    group.bench_function("instant", |b| {
        b.iter(|| serde_json::to_string(black_box(&instant)))
    });
    let observation: Observation = serde_json::from_str(OBSERVATION).expect("a valid Observation");
    group.bench_function("Observation", |b| {
        b.iter(|| serde_json::to_string(black_box(&observation)))
    });
    group.finish();
}

criterion_group!(benches, parsing, rendering, serializing);
criterion_main!(benches);
