//! The CPU side of `ElasticSearchEngine::index`, measured without a cluster:
//! every resource of a batch evaluated into its document and serialized to
//! its `_bulk` lines.
//!
//! The batch is the Synthea transaction bundle the model's serialization
//! bench uses (744 resources, mostly Observations), indexed with the system
//! search parameters as a project without parameters of its own would be.
//!
//! `own_parameters` is what a worker does for the batch before that, for
//! either backend: taking the project's own parameters, in a process whose
//! copy of them is current.
use std::{hint::black_box, sync::Arc};

use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{
    IndexResource,
    elastic_search::bench_support::bulk_lines,
    project_parameters::{BatchRows, ParametersByProject},
};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::{
    sequence::{ReadLimit, ResourceSequential, SequenceChunk, SequenceRow},
    types::FHIRMethod,
};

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

    let bytes: usize = rt
        .block_on(bulk_lines(&engine, FHIRRelease::R4, &batch))
        .unwrap()
        .iter()
        .map(bytes::Bytes::len)
        .sum();
    println!("{} resources, {bytes} _bulk bytes", batch.len());

    let mut group = c.benchmark_group("es_index");
    group.bench_function("bulk_lines/synthea_744", |b| {
        b.iter(|| {
            black_box(
                rt.block_on(bulk_lines(&engine, FHIRRelease::R4, &batch))
                    .unwrap(),
            );
        });
    });
    group.finish();
}

/// A repository that holds no `SearchParameter` of the project.
struct NoParameters;

impl ResourceSequential for NoParameters {
    async fn max_safe_sequence(&self) -> Result<i64, OperationOutcomeError> {
        Ok(0)
    }

    async fn get_sequence(
        &self,
        _tenant_id: &TenantId,
        _project_id: &ProjectId,
        _slot: Option<i16>,
        _sequence_id: u64,
        _safe_sequence: i64,
        _most: ReadLimit,
    ) -> Result<SequenceChunk, OperationOutcomeError> {
        Ok(SequenceChunk::default())
    }

    async fn latest_versions_of_type_as_of(
        &self,
        _tenant_id: &TenantId,
        _project_id: &ProjectId,
        _resource_type: &AnyResourceType,
        _sequence: i64,
    ) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
        Ok(Vec::new())
    }

    async fn writes_of_type(
        &self,
        _tenant_id: &TenantId,
        _project_id: &ProjectId,
        _resource_type: &AnyResourceType,
        _after: i64,
        _up_to: i64,
    ) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
        Ok(Vec::new())
    }
}

/// The repository is read for the first batch only: every later one finds
/// the process's copy current, and looks over its rows for a
/// `SearchParameter`.
fn own_parameters(c: &mut Criterion) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let batch = load_batch();
    let (tenant, project) = (batch[0].tenant.clone(), batch[0].project.clone());
    let last = batch.last().expect("the batch has rows").sequence;
    let parameters = ParametersByProject::default();

    c.bench_function("own_parameters/synthea_744", |b| {
        b.iter(|| {
            black_box(
                rt.block_on(parameters.of_batch(
                    &NoParameters,
                    &tenant,
                    &project,
                    BatchRows {
                        after: 0,
                        up_to: last,
                        decoded: &batch,
                        undecoded: &[],
                    },
                ))
                .unwrap(),
            );
        });
    });
}

criterion_group!(benches, es_index, own_parameters);
criterion_main!(benches);
