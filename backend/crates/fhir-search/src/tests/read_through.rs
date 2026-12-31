//! A search's own parameters read only the rows of a type the caller's access
//! filters let through ([`SearchOptions::access_filters`]): a chained
//! parameter follows a reference only to one of them, and `_list` reads only
//! a `List` that is one of them.
//!
//! Run against the Postgres index, the one backend that follows a chain or
//! reads a `List`, in a database `sqlx::test` creates and drops
//! (`DATABASE_URL`).

use std::sync::Arc;

use haste_fhir_client::{
    request::{FHIRSearchTypeRequest, SearchRequest},
    url::{ParsedParameter, ParsedParameters},
};
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::types::{FHIRMethod, SupportedFHIRVersions};
use serde_json::{Value, json};
use sqlx::PgPool;

use super::migrated;
use crate::{
    AccessFilter, AllOf, AnyOf, IndexResource, SearchEngine, SearchOptions,
    memory::SystemParameters, pg_search::PgSearchEngine,
};

const RELEASE: FHIRRelease = FHIRRelease::R4;
const VERSION: SupportedFHIRVersions = SupportedFHIRVersions::R4;

/// One project's resources, indexed in Postgres.
struct Project {
    engine: PgSearchEngine<SystemParameters>,
    tenant: TenantId,
    project: ProjectId,
}

fn reference(target: &str) -> Value {
    json!({ "reference": target })
}

fn organization(id: &str, name: &str) -> Value {
    json!({ "resourceType": "Organization", "id": id, "name": name })
}

/// A Patient managed by `organization`, linked to each of `links`.
fn patient(id: &str, family: &str, gender: &str, organization: &str, links: &[&str]) -> Value {
    json!({
        "resourceType": "Patient",
        "id": id,
        "name": [{ "family": family }],
        "gender": gender,
        "managingOrganization": reference(organization),
        "link": links
            .iter()
            .map(|other| json!({ "other": reference(other), "type": "seealso" }))
            .collect::<Vec<_>>(),
    })
}

fn observation(id: &str, subject: &str) -> Value {
    json!({
        "resourceType": "Observation",
        "id": id,
        "status": "final",
        "code": { "text": "weight" },
        "subject": reference(subject),
    })
}

fn list(id: &str, status: &str, items: &[&str]) -> Value {
    json!({
        "resourceType": "List",
        "id": id,
        "status": status,
        "mode": "working",
        "entry": items
            .iter()
            .map(|item| json!({ "item": reference(item) }))
            .collect::<Vec<_>>(),
    })
}

/// The parameters of `query` as one branch: a row matches all of them.
fn filter(query: &str) -> AnyOf {
    let parameters = ParsedParameters::try_from(query)
        .expect("parses")
        .owned_parameters()
        .into_iter()
        .map(|parameter| match parameter {
            ParsedParameter::Resource(parameter) | ParsedParameter::Result(parameter) => parameter,
        })
        .collect();
    AnyOf(vec![AllOf(parameters)])
}

/// The caller's rows of `resource_type`: those `permit` matches, when given,
/// less those `deny` matches.
fn access_filter(
    resource_type: AnyResourceType,
    permit: Option<&str>,
    deny: Option<&str>,
) -> AccessFilter {
    AccessFilter {
        resource_type,
        permit: permit.map(filter),
        deny: deny.map_or_else(|| AnyOf(vec![]), filter),
    }
}

impl Project {
    /// Two Organizations, the Patients each manages (two of them linked to
    /// another), an Observation of each Patient, two Lists of Patients and a
    /// List of one of those.
    async fn indexed(pool: PgPool) -> Self {
        let project = Project {
            engine: PgSearchEngine::new(
                Arc::new(SystemParameters),
                Arc::new(FPEngine::new()),
                pool,
            ),
            tenant: TenantId::random(16),
            project: ProjectId::random(16),
        };
        let resources = [
            organization("clinic", "Clinic"),
            organization("lab", "Lab"),
            patient("ada", "Alder", "female", "Organization/clinic", &[]),
            patient("ben", "Alder", "male", "Organization/lab", &[]),
            patient("cyd", "Birch", "female", "Organization/clinic", &[]),
            patient(
                "of-ada",
                "Linked",
                "male",
                "Organization/lab",
                &["Patient/ada"],
            ),
            patient(
                "of-ben",
                "Linked",
                "male",
                "Organization/lab",
                &["Patient/ben"],
            ),
            observation("ada-weight", "Patient/ada"),
            observation("ben-weight", "Patient/ben"),
            observation("cyd-weight", "Patient/cyd"),
            observation("of-ada-weight", "Patient/of-ada"),
            observation("of-ben-weight", "Patient/of-ben"),
            list("open", "current", &["Patient/ada", "Patient/ben"]),
            list("closed", "retired", &["Patient/cyd"]),
            list("lists", "current", &["List/closed"]),
        ];
        let rows: Vec<IndexResource> = resources
            .iter()
            .zip(1..)
            .map(|(resource, sequence)| {
                let field = |name: &str| resource[name].as_str().expect("a string").to_owned();
                IndexResource {
                    id: ResourceId::new(field("id")),
                    version_id: VersionId::new(sequence.to_string()),
                    tenant: project.tenant.clone(),
                    project: project.project.clone(),
                    fhir_method: FHIRMethod::Update,
                    resource_type: AnyResourceType::parse(RELEASE, &field("resourceType"))
                        .expect("a resource type"),
                    resource: RELEASE
                        .parse_any_type(resource.to_string().as_bytes())
                        .expect("a resource"),
                    sequence,
                }
            })
            .collect();
        let count = rows.len();
        let outcome = project
            .engine
            .index(VERSION, rows, None)
            .await
            .expect("the batch is indexed");
        assert_eq!((outcome.succeeded, outcome.failed.len()), (count, 0));
        project
    }

    /// The ids, in order, and the total of what a search of `resource_type`
    /// for `query` finds for a caller who may read of each type what
    /// `access_filters` let through.
    async fn found(
        &self,
        resource_type: AnyResourceType,
        query: &str,
        access_filters: Vec<AccessFilter>,
    ) -> (Vec<String>, Option<i64>) {
        let request = SearchRequest::Type(FHIRSearchTypeRequest {
            resource_type,
            parameters: ParsedParameters::try_from(format!("{query}&_total=accurate").as_str())
                .expect("parses"),
        });
        let options = SearchOptions {
            access_filters: access_filters.into(),
            ..Default::default()
        };
        let found = self
            .engine
            .search(
                &VERSION,
                &self.tenant,
                &self.project,
                &request,
                Some(options),
            )
            .await
            .unwrap_or_else(|error| panic!("{query} is answered: {error}"));
        let mut ids: Vec<String> = found
            .entries
            .into_iter()
            .map(|entry| entry.id.as_ref().to_owned())
            .collect();
        ids.sort();
        (ids, found.total)
    }

    /// Asserts that [`found`](Self::found) is exactly `ids`, and counted so.
    async fn finds(
        &self,
        resource_type: AnyResourceType,
        query: &str,
        access_filters: Vec<AccessFilter>,
        ids: &[&str],
    ) {
        let (found, total) = self.found(resource_type, query, access_filters).await;
        assert_eq!(found, ids, "{query}");
        assert_eq!(total, i64::try_from(ids.len()).ok(), "{query}");
    }
}

#[sqlx::test(migrations = false)]
async fn a_chain_follows_only_the_callers_rows_of_the_type(pool: PgPool) {
    use AnyResourceType::{Observation, Organization, Patient};
    let project = Project::indexed(migrated(pool).await).await;

    let alders = "subject:Patient.family=Alder";
    project
        .finds(Observation, alders, vec![], &["ada-weight", "ben-weight"])
        .await;
    // A permit on a column of the type's own table.
    let women = access_filter(Patient, Some("gender=female"), None);
    project
        .finds(Observation, alders, vec![women.clone()], &["ada-weight"])
        .await;
    // A deny on the row itself.
    let not_ada = access_filter(Patient, None, Some("_id=ada"));
    project
        .finds(Observation, alders, vec![not_ada], &["ben-weight"])
        .await;
    // A permit on a repeating parameter, less a deny.
    let alders_but_ben = access_filter(Patient, Some("family=Alder,Birch"), Some("_id=ben"));
    project
        .finds(Observation, alders, vec![alders_but_ben], &["ada-weight"])
        .await;
    // No row of the type.
    let none = AccessFilter {
        resource_type: Patient,
        permit: Some(AnyOf(vec![])),
        deny: AnyOf(vec![]),
    };
    project.finds(Observation, alders, vec![none], &[]).await;
    // Another type's rows narrow nothing here.
    let one_organization = access_filter(Organization, Some("_id=lab"), None);
    project
        .finds(
            Observation,
            alders,
            vec![one_organization.clone()],
            &["ada-weight", "ben-weight"],
        )
        .await;

    // Each level by the rows of its own type.
    let at_the_clinic = "subject:Patient.organization.name=Clinic";
    project
        .finds(
            Observation,
            at_the_clinic,
            vec![],
            &["ada-weight", "cyd-weight"],
        )
        .await;
    project
        .finds(Observation, at_the_clinic, vec![one_organization], &[])
        .await;
    project
        .finds(
            Observation,
            at_the_clinic,
            vec![
                access_filter(Organization, Some("name=Clinic"), None),
                access_filter(Patient, None, Some("family=Birch")),
            ],
            &["ada-weight"],
        )
        .await;

    // A chain into the searched type: one filter holds the rows it returns
    // and the rows it follows the reference to.
    let linked = "link:Patient.family=Alder";
    project
        .finds(Patient, linked, vec![], &["of-ada", "of-ben"])
        .await;
    let not_ben = access_filter(Patient, None, Some("_id=ben"));
    project
        .finds(Patient, linked, vec![not_ben], &["of-ada"])
        .await;
    let not_of_ada = access_filter(Patient, None, Some("_id=of-ada"));
    project
        .finds(Patient, linked, vec![not_of_ada], &["of-ben"])
        .await;
    project.finds(Patient, linked, vec![women], &[]).await;
    // Listed twice, a type is held to both entries.
    project
        .finds(
            Observation,
            alders,
            vec![
                access_filter(Patient, Some("family=Alder"), None),
                access_filter(Patient, None, Some("_id=ada")),
            ],
            &["ben-weight"],
        )
        .await;
}

#[sqlx::test(migrations = false)]
async fn a_list_is_read_only_if_it_is_one_of_the_callers_rows(pool: PgPool) {
    use AnyResourceType::{List, Patient};
    let project = Project::indexed(migrated(pool).await).await;

    let listed = "_list=open,closed";
    project
        .finds(Patient, listed, vec![], &["ada", "ben", "cyd"])
        .await;
    // A column of the List table.
    project
        .finds(
            Patient,
            listed,
            vec![access_filter(List, Some("status=current"), None)],
            &["ada", "ben"],
        )
        .await;
    project
        .finds(
            Patient,
            listed,
            vec![access_filter(List, None, Some("_id=open"))],
            &["cyd"],
        )
        .await;
    // The caller's Patients narrow what is returned, not the Lists read.
    project
        .finds(
            Patient,
            listed,
            vec![access_filter(Patient, Some("_id=ada"), None)],
            &["ada"],
        )
        .await;
}

/// A constraint that itself follows a chain or reads a `List` does so from
/// the row it narrows, and reads every row its policy wrote it to.
#[sqlx::test(migrations = false)]
async fn a_constraint_reads_through_from_the_row_it_narrows(pool: PgPool) {
    use AnyResourceType::{List, Observation, Organization, Patient};
    let project = Project::indexed(migrated(pool).await).await;

    let any_family = "subject:Patient.family=Alder,Birch";
    project
        .finds(
            Observation,
            any_family,
            vec![access_filter(Patient, Some("organization.name=Lab"), None)],
            &["ben-weight"],
        )
        .await;
    project
        .finds(
            Observation,
            any_family,
            vec![access_filter(
                Patient,
                Some("_list=closed"),
                Some("_list=open"),
            )],
            &["cyd-weight"],
        )
        .await;
    // The constraint's own chain and `_list` are not narrowed by the caller's
    // rows of the types they read.
    project
        .finds(
            Observation,
            any_family,
            vec![
                access_filter(Patient, Some("organization.name=Lab"), Some("_list=closed")),
                access_filter(Organization, Some("_id=clinic"), None),
                access_filter(List, Some("_id=open"), None),
            ],
            &["ben-weight"],
        )
        .await;
    // A constraint's chain through a reference that repeats, and its `_list`
    // of a `List`: each is read from the row it narrows, not from a row of
    // the same kind it is written inside.
    let linked = "subject:Patient.family=Linked";
    project
        .finds(
            Observation,
            linked,
            vec![],
            &["of-ada-weight", "of-ben-weight"],
        )
        .await;
    project
        .finds(
            Observation,
            linked,
            vec![access_filter(
                Patient,
                Some("link:Patient.gender=female"),
                None,
            )],
            &["of-ada-weight"],
        )
        .await;
    project
        .finds(
            Patient,
            "_list=open,closed",
            vec![access_filter(List, None, Some("_list=lists"))],
            &["ada", "ben"],
        )
        .await;
    // Both at once, at two levels.
    project
        .finds(
            Observation,
            "subject:Patient.organization.name=Clinic,Lab",
            vec![
                access_filter(Patient, Some("_list=open"), None),
                access_filter(Organization, None, Some("name=Lab")),
            ],
            &["ada-weight"],
        )
        .await;
}
