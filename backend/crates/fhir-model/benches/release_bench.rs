//! What a request pays to name its resource type by `AnyResourceType` and
//! be read through its project's release, beside R4's own `ResourceType`,
//! which is how a request was read before.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::r4::generated::resources::ResourceType;
use haste_fhir_model::{AnyResourceType, FHIRRelease};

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
        b.iter(|| black_box(ResourceType::Patient).deserialize(black_box(PATIENT)));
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

criterion_group!(benches, request);
criterion_main!(benches);
