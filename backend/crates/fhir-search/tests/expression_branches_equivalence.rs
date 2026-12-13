//! Pruning a system parameter's expression must not change what is indexed.
use std::path::Path;

use haste_fhir_model::AnyResourceType;
use haste_fhir_model::FHIRRelease;
use haste_fhir_model::r4::generated::resources::Resource;
use haste_fhir_search::{
    ParameterLevel, SearchParameterResolve, expression_branches::for_resource_type,
    indexing_conversion::to_insertable_index, memory::R4_SEARCH_PARAMETERS_INDEX,
};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, TenantId};

const DIRS: [&str; 3] = [
    "../../../artifacts/r4/test-data/examples-json",
    "../fhirpath/tests/hl7/input",
    "../fhirpath/test_data",
];

#[tokio::test]
async fn pruned_expressions_index_the_same_values() {
    let engine = FPEngine::new();
    let tenant = TenantId::new("tenant".into()).unwrap();
    let project = ProjectId::new("project".into()).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let (mut evaluations, mut pruned_count) = (0, 0);

    for dir in DIRS {
        for entry in std::fs::read_dir(root.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Ok(resource) = serde_json::from_slice::<Resource>(&std::fs::read(&path).unwrap())
            else {
                continue;
            };
            let resource_type = AnyResourceType::from(resource.resource_type());
            let params = R4_SEARCH_PARAMETERS_INDEX
                .by_resource_type(&tenant, &project, &resource_type)
                .await
                .unwrap();

            for p in params
                .iter()
                .filter(|p| matches!(p.level, ParameterLevel::System))
            {
                let Some(expr) = p
                    .search_parameter
                    .expression
                    .as_ref()
                    .and_then(|e| e.value.as_ref())
                else {
                    continue;
                };
                let Ok(full) = engine.evaluate(expr, vec![&resource]).await else {
                    continue;
                };
                let Ok(full) =
                    to_insertable_index(FHIRRelease::R4, p, &full.iter().collect::<Vec<_>>())
                else {
                    continue;
                };
                let pruned_expr = for_resource_type(FHIRRelease::R4, expr, resource_type.as_ref());
                let pruned = match &pruned_expr {
                    Some(e) => {
                        let v = engine.evaluate(e, vec![&resource]).await.unwrap();
                        to_insertable_index(FHIRRelease::R4, p, &v.iter().collect::<Vec<_>>())
                    }
                    None => to_insertable_index(FHIRRelease::R4, p, &[]),
                }
                .unwrap();

                assert_eq!(
                    format!("{full:?}"),
                    format!("{pruned:?}"),
                    "{} {expr}",
                    path.display()
                );
                evaluations += 1;
                pruned_count += usize::from(pruned_expr.as_deref() != Some(expr.as_str()));
            }
        }
    }
    println!("{evaluations} evaluations, {pruned_count} pruned");
    assert!(pruned_count >= 300, "only {pruned_count} pruned");
}
