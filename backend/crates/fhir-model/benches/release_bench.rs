//! What a request pays to name its resource type by `AnyResourceType` and
//! be read through its project's release, beside R4's own `ResourceType`,
//! which is how a request was read before.

use std::hint::black_box;

use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use haste_fhir_model::r4::generated::resources::{self as r4, ResourceType};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Json, Resource};

const PATIENT: &str = r#"{"resourceType":"Patient","id":"b0a06ead-cc42-aa48-dad6-841d4aa679fa","meta":{"versionId":"12","lastUpdated":"2024-03-15T10:30:00.123+00:00"},"active":true,"name":[{"use":"official","family":"Chalmers","given":["Peter","James"]}],"telecom":[{"system":"phone","value":"(03) 5555 6473","use":"work"}],"gender":"male","birthDate":"1974-12-25","address":[{"use":"home","line":["534 Erewhon St"],"city":"PleasantVille","postalCode":"3999"}]}"#;

fn request(c: &mut Criterion) {
    let mut group = c.benchmark_group("request");

    // The type a URL names.
    group.bench_function("type name, R4's own", |b| {
        b.iter(|| ResourceType::try_from(black_box("Patient")));
    });
    group.bench_function("type name, for a release", |b| {
        b.iter(|| AnyResourceType::parse(black_box(FHIRRelease::R4), black_box("Patient")));
    });

    // The check every request passes, and a resource's own type made a request's.
    group.bench_function("type defined in the release", |b| {
        b.iter(|| black_box(AnyResourceType::Patient).defined_in(black_box(FHIRRelease::R4)));
    });
    group.bench_function("own type to any", |b| {
        b.iter(|| AnyResourceType::from(black_box(ResourceType::Patient)));
    });

    // The body of a create or an update.
    group.bench_function("body, R4's own", |b| {
        b.iter(|| black_box(ResourceType::Patient).deserialize(black_box(PATIENT.as_bytes())));
    });
    group.bench_function("body, through the release", |b| {
        b.iter(|| {
            black_box(FHIRRelease::R4).parse(
                black_box(AnyResourceType::Patient),
                black_box(PATIENT.as_bytes()),
            )
        });
    });

    group.finish();
}

/// What code that holds the any-release `Resource` pays beside holding R4's.
fn resource(c: &mut Criterion) {
    eprintln!(
        "size of R4's resource: {} bytes, of the any-release one: {} bytes",
        size_of::<r4::Resource>(),
        size_of::<Resource>()
    );
    let own = ResourceType::Patient
        .deserialize(PATIENT.as_bytes())
        .unwrap();
    let any = Resource::R4(own.clone());
    let mut group = c.benchmark_group("resource");

    group.bench_function("type, R4's own", |b| {
        b.iter(|| AnyResourceType::from(black_box(&own).resource_type()));
    });
    group.bench_function("type, any release", |b| {
        b.iter(|| black_box(&any).resource_type());
    });

    group.bench_function("to JSON, R4's own", |b| {
        b.iter(|| serde_json::to_vec(black_box(&own)).unwrap());
    });
    group.bench_function("to JSON, any release", |b| {
        b.iter(|| serde_json::to_vec(black_box(&any)).unwrap());
    });
    // The writer compiled in the model, beside the one compiled here above.
    group.bench_function("to JSON, any release, by the model's writer", |b| {
        b.iter(|| black_box(&any).to_json().unwrap());
    });

    // A resource read from storage put in a bundle entry: what a search does
    // with each result.
    group.bench_function("into an entry, R4's own", |b| {
        b.iter_batched(|| own.clone(), Box::new, BatchSize::SmallInput);
    });
    group.bench_function("into an entry, any release", |b| {
        b.iter_batched(
            || any.clone(),
            |resource| resource.into_r4().ok().map(Box::new),
            BatchSize::SmallInput,
        );
    });

    // A bundle entry's resource handed to code that reads the any-release
    // one, then put back: what a filter of a bundle's entries does.
    let mut entry = Some(Box::new(own.clone()));
    group.bench_function("entry's resource, borrowed", |b| {
        b.iter(|| black_box(entry.as_deref()).map(r4::Resource::resource_type));
    });
    group.bench_function("entry's resource, moved out and back", |b| {
        b.iter(|| {
            let resource = Resource::R4(*entry.take().unwrap());
            black_box(resource.resource_type());
            entry = resource.into_r4().ok().map(Box::new);
        });
    });

    group.finish();
}

/// Reading a code of a value set later releases added codes to: the code is
/// found among every release's codes, then checked against the added ones.
/// `IssueType` has 2 added codes, `IssueSeverity` 1 and `FHIRVersion` 35.
fn codes(c: &mut Criterion) {
    use haste_fhir_model::terminology::{BoundCode, FHIRVersion};

    const OUTCOME: &str = r#"{"resourceType":"OperationOutcome","issue":[{"severity":"error","code":"not-found","diagnostics":"Patient/1 was not found."},{"severity":"warning","code":"business-rule","diagnostics":"The request was changed."},{"severity":"information","code":"informational","diagnostics":"Read from a replica."}]}"#;

    let mut group = c.benchmark_group("codes");

    group.bench_function("an outcome of 3 issues", |b| {
        b.iter(|| serde_json::from_str::<r4::OperationOutcome>(black_box(OUTCOME)));
    });
    group.bench_function("a FHIR version", |b| {
        b.iter(|| serde_json::from_str::<BoundCode<FHIRVersion>>(black_box(r#""4.0.1""#)));
    });
    group.bench_function("an issue type", |b| {
        b.iter(|| {
            serde_json::from_str::<BoundCode<haste_fhir_model::terminology::IssueType>>(black_box(
                r#""not-found""#,
            ))
        });
    });

    group.finish();
}

criterion_group!(benches, request, resource, codes);
criterion_main!(benches);
