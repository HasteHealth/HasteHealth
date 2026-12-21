//! Parsing a token's `scope` claim, which every authenticated request does.

use criterion::{Criterion, criterion_group, criterion_main};
use haste_jwt::scopes::Scopes;
use std::hint::black_box;

/// What a SMART app's token carries: OIDC scopes, a launch context and
/// resource scopes at each level.
const SCOPES: &str = "openid profile email offline_access fhirUser launch/patient \
patient/Patient.rs patient/Observation.rs patient/Condition.rs patient/Encounter.rs \
patient/Procedure.rs patient/MedicationRequest.rs patient/AllergyIntolerance.rs \
patient/Immunization.rs patient/DiagnosticReport.rs patient/DocumentReference.rs \
user/Patient.cruds user/Observation.cruds user/Condition.cruds system/*.*";

fn scopes_parse(c: &mut Criterion) {
    c.bench_function("scopes_parse", |b| {
        b.iter(|| Scopes::try_from(black_box(SCOPES)).expect("valid scopes"));
    });
    let json = format!("\"{SCOPES}\"");
    c.bench_function("scopes_deserialize", |b| {
        b.iter(|| serde_json::from_str::<Scopes>(black_box(&json)).expect("valid scopes"));
    });
}

criterion_group!(benches, scopes_parse);
criterion_main!(benches);
