//! The convert phase of search indexing: evaluate every search parameter of a
//! resource's type and convert the results to index values, as
//! `resource_to_search_index` does for each resource the worker indexes.
use std::hint::black_box;

use criterion::{Criterion, criterion_group, criterion_main};
use haste_fhir_model::AnyResourceType;
use haste_fhir_model::FHIRRelease;
use haste_fhir_model::r4::generated::resources::Resource;
use haste_fhir_search::{
    SearchParameterResolve, expression_branches::for_resource_type,
    indexing_conversion::to_insertable_index, memory::R4_SEARCH_PARAMETERS_INDEX,
};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, TenantId};

static RESOURCES: &[(&str, &str)] = &[
    (
        "synthea_patient",
        include_str!("../../fhirpath/test_data/synthea_patient.json"),
    ),
    (
        "observation",
        include_str!("../../../../artifacts/r4/test-data/examples-json/observation-example.json"),
    ),
    (
        "encounter",
        include_str!("../../../../artifacts/r4/test-data/examples-json/encounter-example.json"),
    ),
];

fn bench(c: &mut Criterion, group_name: &str, prune: bool) {
    let rt = tokio::runtime::Builder::new_current_thread()
        .build()
        .unwrap();
    let engine = FPEngine::new();
    let mut group = c.benchmark_group(group_name);
    for (name, json) in RESOURCES {
        let resource: Resource = serde_json::from_str(json).unwrap();
        let resource_type: AnyResourceType = AnyResourceType::from(resource.resource_type());
        let params = rt
            .block_on(R4_SEARCH_PARAMETERS_INDEX.by_resource_type(
                &TenantId::new("tenant".into()).unwrap(),
                &ProjectId::new("project".into()).unwrap(),
                &resource_type,
            ))
            .unwrap();
        let params: Vec<_> = params
            .into_iter()
            .filter_map(|p| {
                let expr = p.search_parameter.expression.as_ref()?.value.clone()?;
                let expr = if prune {
                    for_resource_type(FHIRRelease::R4, &expr, resource_type.as_ref())
                } else {
                    Some(expr)
                };
                Some((p, expr))
            })
            .collect();
        group.bench_function(*name, |b| {
            b.iter(|| {
                rt.block_on(async {
                    for (p, expr) in &params {
                        if let Some(expr) = expr {
                            let evaluated = engine.evaluate(expr, vec![&resource]).await.unwrap();
                            black_box(
                                to_insertable_index(
                                    FHIRRelease::R4,
                                    p,
                                    &evaluated.iter().collect::<Vec<_>>(),
                                )
                                .ok(),
                            );
                        } else {
                            black_box(to_insertable_index(FHIRRelease::R4, p, &[]).ok());
                        }
                    }
                });
            });
        });
    }
    group.finish();
}

fn convert(c: &mut Criterion) {
    bench(c, "index_conversion", false);
    bench(c, "index_conversion_pruned", true);
}

criterion_group!(benches, convert);
criterion_main!(benches);
