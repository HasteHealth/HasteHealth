//! Reading a resource from bytes by its `ResourceType`: how a stored row and
//! the body of a create or an update are read.

use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::r4::generated::resources::{Resource, ResourceType};
use serde_json::Value;

fn row_decode(c: &mut Criterion) {
    let bundle: Value =
        serde_json::from_str(include_str!("./fixtures/synthea_transaction_bundle.json")).unwrap();

    // Each resource of the fixture as a row holds it: its type and compact JSON.
    let rows: Vec<(ResourceType, Vec<u8>)> = bundle["entry"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| &entry["resource"])
        .map(|resource| {
            (
                ResourceType::try_from(resource["resourceType"].as_str().unwrap()).unwrap(),
                serde_json::to_vec(resource).unwrap(),
            )
        })
        .collect();
    let row_of = |wanted: ResourceType| {
        rows.iter()
            .find(|(resource_type, _)| *resource_type == wanted)
            .map(|(_, json)| json.clone())
            .expect("the fixture has the type")
    };
    let patient = row_of(ResourceType::Patient);
    let observation = row_of(ResourceType::Observation);
    let compact_bundle = serde_json::to_vec(&bundle).unwrap();

    let mut group = c.benchmark_group("row_decode");
    group.bench_function("Patient row", |b| {
        b.iter(|| -> Resource {
            black_box(ResourceType::Patient)
                .deserialize(black_box(&patient))
                .unwrap()
        });
    });
    group.bench_function("Observation row", |b| {
        b.iter(|| -> Resource {
            black_box(ResourceType::Observation)
                .deserialize(black_box(&observation))
                .unwrap()
        });
    });
    group.sample_size(30);
    group.bench_function(format!("{} rows", rows.len()), |b| {
        b.iter(|| {
            for (resource_type, json) in &rows {
                black_box(resource_type.deserialize(black_box(json)).unwrap());
            }
        });
    });
    group.bench_function("Bundle body", |b| {
        b.iter(|| -> Resource {
            black_box(ResourceType::Bundle)
                .deserialize(black_box(&compact_bundle))
                .unwrap()
        });
    });
    group.finish();
}

criterion_group!(benches, row_decode);
criterion_main!(benches);
