//! The in-memory search finds what the Postgres one finds, in the same order,
//! on the searches a release's definitions are served with: a sample of R4's
//! definitions (`StructureDefinition`, `ValueSet`, `CodeSystem` and
//! `SearchParameter`), indexed in both.
//!
//! Requires a reachable Postgres instance, with `DATABASE_URL` set to an
//! admin-capable connection string (`sqlx::test` creates and drops a database
//! per test).

use std::{collections::HashMap, sync::Arc};

use haste_fhir_client::{
    request::{FHIRSearchTypeRequest, SearchRequest},
    url::ParsedParameters,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource};
use haste_fhir_search::{
    IndexResource, SearchEngine,
    memory::{
        SystemParameters,
        search::{MemorySearch, Sort, SortValues},
    },
    pg_search::PgSearchEngine,
};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::types::{FHIRMethod, SupportedFHIRVersions};
use sqlx::PgPool;

/// Every 12th of each type, by id, and the ones the searches below name.
fn sample() -> Vec<&'static Resource> {
    let named = [
        "Patient",
        "Observation",
        "DomainResource",
        "Resource",
        "administrative-gender",
        "individual-gender",
        "Patient-name",
        "Patient-birthdate",
        "Resource-id",
        "clinical-patient",
    ];
    let mut definitions: Vec<&'static Resource> = haste_artifacts::resources(FHIRRelease::R4)
        .iter()
        .filter(|resource| {
            matches!(
                resource.resource_type(),
                AnyResourceType::StructureDefinition
                    | AnyResourceType::ValueSet
                    | AnyResourceType::CodeSystem
                    | AnyResourceType::SearchParameter
            )
        })
        .collect();
    definitions.sort_by(|left, right| {
        (left.resource_type(), left.id()).cmp(&(right.resource_type(), right.id()))
    });
    definitions
        .chunk_by(|left, right| left.resource_type() == right.resource_type())
        .flat_map(|of_type| {
            of_type.iter().enumerate().filter_map(|(at, resource)| {
                let id = resource.id().clone().unwrap_or_default();
                (at % 12 == 0 || named.contains(&id.as_str())).then_some(*resource)
            })
        })
        .collect()
}

const SEARCHES: &[(AnyResourceType, &str)] = &[
    (
        AnyResourceType::StructureDefinition,
        "url=http://hl7.org/fhir/StructureDefinition/Patient",
    ),
    (AnyResourceType::StructureDefinition, "name=Pat"),
    (AnyResourceType::StructureDefinition, "name:exact=Patient"),
    (AnyResourceType::StructureDefinition, "name:contains=ation"),
    (AnyResourceType::StructureDefinition, "type=Patient"),
    (
        AnyResourceType::StructureDefinition,
        "derivation=constraint",
    ),
    (
        AnyResourceType::StructureDefinition,
        "kind=resource&abstract=false",
    ),
    (AnyResourceType::StructureDefinition, "status:not=active"),
    (AnyResourceType::StructureDefinition, "base:missing=true"),
    (AnyResourceType::StructureDefinition, "date=ge2019-11-01"),
    (
        AnyResourceType::StructureDefinition,
        "date=gt2019-11-01&date=lt2030",
    ),
    (AnyResourceType::StructureDefinition, "date=lt2030"),
    (
        AnyResourceType::StructureDefinition,
        "_id=Patient,Observation",
    ),
    (AnyResourceType::StructureDefinition, "title:missing=true"),
    (
        AnyResourceType::StructureDefinition,
        "publisher:contains=hl7",
    ),
    (
        AnyResourceType::StructureDefinition,
        "experimental:missing=true",
    ),
    (
        AnyResourceType::ValueSet,
        "url=http://hl7.org/fhir/ValueSet/administrative-gender",
    ),
    (AnyResourceType::ValueSet, "name:contains=gender"),
    (
        AnyResourceType::ValueSet,
        "reference=http://hl7.org/fhir/administrative-gender",
    ),
    (AnyResourceType::ValueSet, "status=active,draft"),
    (AnyResourceType::ValueSet, "version=4.0.1"),
    (
        AnyResourceType::CodeSystem,
        "url=http://hl7.org/fhir/administrative-gender",
    ),
    (AnyResourceType::CodeSystem, "content-mode=complete"),
    (AnyResourceType::CodeSystem, "code=male"),
    (AnyResourceType::CodeSystem, "supplements:missing=true"),
    (AnyResourceType::SearchParameter, "base=Patient"),
    (AnyResourceType::SearchParameter, "base=Resource,Patient"),
    (AnyResourceType::SearchParameter, "code=name"),
    (AnyResourceType::SearchParameter, "type=token&base=Patient"),
    (AnyResourceType::SearchParameter, "target=Patient"),
    (
        AnyResourceType::StructureDefinition,
        "url:below=http://hl7.org/fhir/StructureDefinition/",
    ),
    (
        AnyResourceType::StructureDefinition,
        "url:below=http://hl7.org/fhir/StructureDefinition/P",
    ),
    (
        AnyResourceType::StructureDefinition,
        "url:above=http://hl7.org/fhir/StructureDefinition/Patient/_history/1",
    ),
    (
        AnyResourceType::ValueSet,
        "url:below=http://hl7.org/fhir/ValueSet/administrative",
    ),
    (
        AnyResourceType::ValueSet,
        "reference:below=http://hl7.org/fhir/",
    ),
    (
        AnyResourceType::CodeSystem,
        "url:below=http://hl7.org/fhir/",
    ),
    (
        AnyResourceType::SearchParameter,
        "url:below=http://hl7.org/fhir/SearchParameter/Patient-",
    ),
    (
        AnyResourceType::SearchParameter,
        "url:above=http://hl7.org/fhir/SearchParameter/Patient-name/x,http://hl7.org/fhir/SearchParameter/Resource-id",
    ),
];

/// Sorted searches. Those that sort by a string are checked for order only
/// where the database compares strings by their bytes, as memory does.
const SORTED: &[(AnyResourceType, &str, bool)] = &[
    (AnyResourceType::StructureDefinition, "_sort=-date", false),
    (AnyResourceType::StructureDefinition, "_sort=date", false),
    (
        AnyResourceType::StructureDefinition,
        "_sort=status,-date&derivation=constraint",
        false,
    ),
    (
        AnyResourceType::StructureDefinition,
        "_sort=date&_offset=5&_count=7",
        false,
    ),
    (
        AnyResourceType::ValueSet,
        "_sort=-date&status=active",
        false,
    ),
    (AnyResourceType::StructureDefinition, "_sort=url", true),
    (AnyResourceType::SearchParameter, "_sort=code", true),
    (AnyResourceType::SearchParameter, "_sort=type,code", true),
];

fn request(resource_type: AnyResourceType, query: &str) -> SearchRequest {
    SearchRequest::Type(FHIRSearchTypeRequest {
        resource_type,
        parameters: ParsedParameters::try_from(query).expect("parses"),
    })
}

/// The ids `engine` finds for `query`, in its order, and the total.
async fn found(
    engine: &impl SearchEngine,
    resource_type: AnyResourceType,
    query: &str,
) -> Result<(Vec<String>, Option<i64>), String> {
    let result = engine
        .search(
            &SupportedFHIRVersions::R4,
            &TenantId::System,
            &ProjectId::System,
            &request(resource_type, query),
            None,
        )
        .await
        .map_err(|error| format!("{query}: {error:?}"))?;
    Ok((
        result
            .entries
            .iter()
            .map(|entry| entry.id.as_ref().to_string())
            .collect(),
        result.total,
    ))
}

/// What differs between the two engines' answers to `query`, if anything.
async fn compared(
    postgres: &impl SearchEngine,
    memory: &MemorySearch,
    resource_type: AnyResourceType,
    query: &str,
) -> Result<(), String> {
    let everything = format!("{query}&_count=10000&_total=accurate");
    let (mut in_postgres, postgres_total) = found(postgres, resource_type, &everything).await?;
    let (mut in_memory, memory_total) = found(memory, resource_type, &everything).await?;
    in_postgres.sort();
    in_memory.sort();
    if in_memory != in_postgres || memory_total != postgres_total {
        return Err(format!(
            "{query}: Postgres finds {postgres_total:?} {in_postgres:?}, memory {memory_total:?} {in_memory:?}"
        ));
    }
    if in_postgres.is_empty() {
        return Err(format!("{query}: both find nothing"));
    }
    Ok(())
}

#[sqlx::test(migrations = "../migrations/sql/search")]
async fn memory_finds_what_postgres_finds(pool: PgPool) {
    let byte_order: String =
        sqlx::query_scalar("SELECT datcollate FROM pg_database WHERE datname = current_database()")
            .fetch_one(&pool)
            .await
            .unwrap();
    let byte_order = matches!(
        byte_order.as_str(),
        "C" | "POSIX" | "C.UTF-8" | "C.utf8" | "ucs_basic"
    );

    let sample = sample();
    let postgres = PgSearchEngine::new(Arc::new(SystemParameters), Arc::new(FPEngine::new()), pool);
    let indexed = postgres
        .index(
            SupportedFHIRVersions::R4,
            sample
                .iter()
                .zip(1..)
                .map(|(resource, sequence)| IndexResource {
                    id: ResourceId::new(resource.id().clone().unwrap_or_default()),
                    version_id: VersionId::new("1".to_string()),
                    tenant: TenantId::System,
                    project: ProjectId::System,
                    fhir_method: FHIRMethod::Update,
                    resource_type: resource.resource_type(),
                    resource: (*resource).clone(),
                    sequence,
                })
                .collect(),
            None,
            1,
        )
        .await
        .unwrap();
    assert!(indexed.failed.is_empty(), "Postgres indexes every one");
    let memory = MemorySearch::shipped(sample.iter().copied());

    let mut differences = Vec::new();
    for (resource_type, query) in SEARCHES {
        if let Err(difference) = compared(&postgres, &memory, *resource_type, query).await {
            differences.push(difference);
        }
    }
    assert!(differences.is_empty(), "{differences:#?}");

    let by_id: HashMap<(AnyResourceType, String), &Resource> = sample
        .iter()
        .map(|resource| {
            (
                (
                    resource.resource_type(),
                    resource.id().clone().unwrap_or_default(),
                ),
                *resource,
            )
        })
        .collect();
    for (resource_type, query, by_string) in SORTED {
        // The database orders strings its own way: only what is found compares.
        if *by_string && !byte_order {
            compared(&postgres, &memory, *resource_type, query)
                .await
                .unwrap();
            continue;
        }
        let (in_postgres, _) = found(&postgres, *resource_type, query).await.unwrap();
        let (in_memory, _) = found(&memory, *resource_type, query).await.unwrap();
        assert!(!in_postgres.is_empty(), "{query} finds something");

        // Ties may come in either order, so the values are compared.
        let sort = Sort::new(
            FHIRRelease::R4,
            Some(resource_type),
            &ParsedParameters::try_from(*query).unwrap(),
        )
        .unwrap()
        .expect("a sort");
        let mut values = Vec::new();
        for ids in [&in_postgres, &in_memory] {
            let mut of_ids: Vec<SortValues> = Vec::new();
            for id in ids {
                let resource = by_id[&(*resource_type, id.clone())];
                of_ids.push(sort.values(FHIRRelease::R4, resource).await.unwrap());
            }
            values.push(of_ids);
        }
        assert_eq!(values[1], values[0], "{query}: the order");
    }
}
