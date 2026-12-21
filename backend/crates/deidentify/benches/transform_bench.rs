//! How long a compiled policy takes over a resource, and how long compiling
//! one takes. The policy is the Safe Harbor rule set of the tests, the
//! resources are the Synthea sample.

#[path = "../tests/common/mod.rs"]
mod common;

use common::{SAFE_HARBOR, SCHEMA, SYNTHEA, compile, policy_resource, resource, today};
use criterion::{BatchSize, Criterion, criterion_group, criterion_main};
use haste_deidentify::{CompiledPolicy, Trace};
use haste_fhir_model::Resource;
use haste_fhir_model::r4::generated::resources as r4;
use std::hint::black_box;

fn entries(bundle: Resource) -> Vec<Resource> {
    let Resource::R4(r4::Resource::Bundle(bundle)) = bundle else {
        panic!("the sample is a bundle")
    };
    bundle
        .entry
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.resource.map(|resource| Resource::R4(*resource)))
        .collect()
}

fn transform(c: &mut Criterion) {
    let policy = compile("redact", SAFE_HARBOR).unwrap();
    let resources = entries(resource(SYNTHEA));
    let today = today();
    let of = |wanted: fn(&Resource) -> bool| resources.iter().find(|r| wanted(r)).unwrap().clone();

    // A vital sign with a quantity: a category, a code, a subject, an
    // encounter, two dates and the value.
    let observation = of(|r| matches!(r, Resource::R4(r4::Resource::Observation(_))));
    let patient = of(|r| matches!(r, Resource::R4(r4::Resource::Patient(_))));
    let mut group = c.benchmark_group("transform");
    group.bench_function("observation", |b| {
        b.iter_batched(
            || observation.clone(),
            |mut resource| {
                policy.apply(&mut resource, today).unwrap();
                resource
            },
            BatchSize::SmallInput,
        );
    });
    group.bench_function("observation_traced", |b| {
        b.iter_batched(
            || observation.clone(),
            |mut resource| {
                let mut trace = Trace::default();
                policy.observe(&mut resource, today, &mut trace).unwrap();
                (resource, trace)
            },
            BatchSize::SmallInput,
        );
    });
    group.bench_function("patient", |b| {
        b.iter_batched(
            || patient.clone(),
            |mut resource| {
                policy.apply(&mut resource, today).unwrap();
                resource
            },
            BatchSize::SmallInput,
        );
    });
    // The whole record, 744 resources of 16 types.
    group.bench_function("record", |b| {
        b.iter_batched(
            || resources.clone(),
            |mut resources| {
                for resource in &mut resources {
                    policy.apply(resource, today).unwrap();
                }
                resources
            },
            BatchSize::LargeInput,
        );
    });
    group.finish();
}

fn compiling(c: &mut Criterion) {
    let policy = policy_resource("redact", SAFE_HARBOR);
    c.bench_function("compile", |b| {
        b.iter(|| CompiledPolicy::compile(&SCHEMA, black_box(&policy)).unwrap());
    });
}

criterion_group!(benches, transform, compiling);
criterion_main!(benches);
