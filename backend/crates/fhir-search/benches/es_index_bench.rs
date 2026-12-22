//! The CPU side of `ElasticSearchEngine::index`, measured without a cluster:
//! every resource of a batch evaluated into its document and serialized to
//! its `_bulk` lines.
//!
//! The batch is the Synthea transaction bundle the model's serialization
//! bench uses (744 resources, mostly Observations), indexed with the system
//! search parameters as a project without parameters of its own would be.
use std::{hint::black_box, sync::Arc};

use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::FHIRRelease;
use haste_fhir_search::{IndexResource, elastic_search::bench_support::bulk_lines};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::types::FHIRMethod;

static SYNTHEA_BUNDLE: &str =
    include_str!("../../fhir-model/benches/fixtures/synthea_transaction_bundle.json");

fn load_batch() -> Vec<IndexResource> {
    let bundle: serde_json::Value = serde_json::from_str(SYNTHEA_BUNDLE).expect("fixture parses");
    let tenant = TenantId::new("tenant".to_string()).unwrap();
    let project = ProjectId::new("project".to_string()).unwrap();
    bundle["entry"]
        .as_array()
        .expect("the bundle has entries")
        .iter()
        .enumerate()
        .map(|(i, entry)| {
            let resource = FHIRRelease::R4
                .parse_any_type_value(entry["resource"].clone())
                .expect("the entry parses");
            IndexResource {
                id: ResourceId::new(format!("r{i}")),
                version_id: VersionId::new(format!("v{i}")),
                tenant: tenant.clone(),
                project: project.clone(),
                fhir_method: FHIRMethod::Create,
                resource_type: resource.resource_type(),
                resource,
                sequence: i64::try_from(i).unwrap(),
            }
        })
        .collect()
}

fn es_index(c: &mut Criterion) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let engine = Arc::new(FPEngine::new());
    let batch = load_batch();

    let bytes: usize = rt.block_on(async {
        let mut bytes = 0;
        for resource in &batch {
            bytes += bulk_lines(engine.clone(), FHIRRelease::R4, resource)
                .await
                .unwrap()
                .len();
        }
        bytes
    });
    println!("{} resources, {bytes} _bulk bytes", batch.len());

    let mut group = c.benchmark_group("es_index");
    group.bench_function("bulk_lines/synthea_744", |b| {
        b.iter(|| {
            rt.block_on(async {
                for resource in &batch {
                    black_box(
                        bulk_lines(engine.clone(), FHIRRelease::R4, resource)
                            .await
                            .unwrap(),
                    );
                }
            });
        });
    });
    group.finish();
}

criterion_group!(benches, es_index);
criterion_main!(benches);
