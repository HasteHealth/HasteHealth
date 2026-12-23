//! A write that comes late or out of order leaves a search index as it is,
//! whichever store holds the index: each scenario here runs against the
//! Postgres index and against Elasticsearch.
//!
//! The Postgres tests require a reachable Postgres instance
//! (`DATABASE_URL`): `sqlx::test` creates and drops a database for each.
//! The Elasticsearch tests are ignored unless asked for (`-- --ignored`),
//! and then read `HASTE_TEST_ELASTICSEARCH_URL`: a cluster to throw away,
//! since they write to the index a server of that cluster searches, each
//! under a tenant of its own.

use std::sync::Arc;

use ::elasticsearch::{Elasticsearch, indices::IndicesRefreshParts};
use haste_fhir_client::{
    request::{FHIRSearchTypeRequest, SearchRequest},
    url::ParsedParameters,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::types::{FHIRMethod, SupportedFHIRVersions};
use sqlx::PgPool;

use crate::{
    IndexOutcome, IndexResource, LeaseSuperseded, SearchEngine,
    elastic_search::{ElasticSearchEngine, create_es_client, index_name},
    memory::SystemParameters,
    pg_search::PgSearchEngine,
};

const RELEASE: FHIRRelease = FHIRRelease::R4;
const VERSION: SupportedFHIRVersions = SupportedFHIRVersions::R4;

/// A search index and a project of the test's own in it.
struct Index<Engine> {
    engine: Engine,
    /// Elasticsearch shows a search what was indexed once it is refreshed.
    refreshed_through: Option<Arc<Elasticsearch>>,
    tenant: TenantId,
    project: ProjectId,
}

/// The Postgres index in `pool`.
fn postgres(pool: PgPool) -> Index<PgSearchEngine<SystemParameters>> {
    Index {
        engine: PgSearchEngine::new(Arc::new(SystemParameters), Arc::new(FPEngine::new()), pool),
        refreshed_through: None,
        tenant: TenantId::random(16),
        project: ProjectId::random(16),
    }
}

/// The index of the Elasticsearch cluster `HASTE_TEST_ELASTICSEARCH_URL`
/// names, created if the cluster has none. `HASTE_TEST_ELASTICSEARCH_USERNAME`
/// and `HASTE_TEST_ELASTICSEARCH_PASSWORD` are sent if set.
async fn elasticsearch() -> Index<ElasticSearchEngine<SystemParameters>> {
    /// The tests run at once and the index is created once.
    static CREATED: tokio::sync::OnceCell<()> = tokio::sync::OnceCell::const_new();

    let url = std::env::var("HASTE_TEST_ELASTICSEARCH_URL")
        .expect("HASTE_TEST_ELASTICSEARCH_URL names an Elasticsearch cluster to throw away");
    let setting = |name: &str| std::env::var(name).unwrap_or_default();
    let client = create_es_client(
        &url,
        setting("HASTE_TEST_ELASTICSEARCH_USERNAME"),
        setting("HASTE_TEST_ELASTICSEARCH_PASSWORD"),
        None,
        false,
    )
    .expect("an Elasticsearch client");
    let engine = ElasticSearchEngine::new(
        Arc::new(SystemParameters),
        Arc::new(FPEngine::new()),
        client.clone(),
        false,
    );
    CREATED
        .get_or_init(|| async {
            engine
                .migrate(&VERSION)
                .await
                .expect("the index is created");
        })
        .await;

    Index {
        engine,
        refreshed_through: Some(client),
        tenant: TenantId::random(16),
        project: ProjectId::random(16),
    }
}

impl<Engine: SearchEngine> Index<Engine> {
    fn row(&self, id: &str, family: &str, sequence: i64, fhir_method: FHIRMethod) -> IndexResource {
        let patient = serde_json::json!({
            "resourceType": "Patient",
            "id": id,
            "name": [{ "family": family }],
        });
        IndexResource {
            id: ResourceId::new(id.to_owned()),
            version_id: VersionId::new(sequence.to_string()),
            tenant: self.tenant.clone(),
            project: self.project.clone(),
            fhir_method,
            resource_type: AnyResourceType::Patient,
            resource: RELEASE
                .parse_any_type(patient.to_string().as_bytes())
                .expect("a Patient"),
            sequence,
        }
    }

    /// The version of Patient `id` written at `sequence`, whose family name
    /// is `family`.
    fn version(&self, id: &str, family: &str, sequence: i64) -> IndexResource {
        self.row(id, family, sequence, FHIRMethod::Update)
    }

    /// The delete of Patient `id` written at `sequence`.
    fn delete(&self, id: &str, sequence: i64) -> IndexResource {
        self.row(id, "Deleted", sequence, FHIRMethod::Delete)
    }

    async fn index(
        &self,
        lease_epoch: i64,
        rows: Vec<IndexResource>,
    ) -> Result<IndexOutcome, OperationOutcomeError> {
        self.engine.index(VERSION, rows, None, lease_epoch).await
    }

    /// Indexes `rows` under a lease that holds the project: every row is
    /// indexed.
    async fn indexed(&self, lease_epoch: i64, rows: Vec<IndexResource>) {
        let count = rows.len();
        let outcome = self
            .index(lease_epoch, rows)
            .await
            .expect("the batch is indexed");
        assert_eq!((outcome.succeeded, outcome.failed.len()), (count, 0));
    }

    /// Indexes `rows` that come too late, under a lease that a later one
    /// has written since. A store refuses the batch for its lease
    /// (Postgres) or takes each row as done for its version
    /// (Elasticsearch); neither reports a row as failed, to be parked.
    async fn late(&self, lease_epoch: i64, rows: Vec<IndexResource>) {
        match self.index(lease_epoch, rows).await {
            Ok(outcome) => assert!(
                outcome.failed.is_empty(),
                "a late row is parked: {:?}",
                outcome.failed[0].error
            ),
            Err(error) => assert!(
                LeaseSuperseded::cause_of(&error).is_some(),
                "a late batch fails: {error:?}"
            ),
        }
    }

    /// The project's Patients that a search by the family name finds, as
    /// `(id, version)`.
    async fn found(&self, family: &str) -> Vec<(String, String)> {
        if let Some(client) = &self.refreshed_through {
            let refreshed = client
                .indices()
                .refresh(IndicesRefreshParts::Index(&[index_name(RELEASE)]))
                .send()
                .await
                .expect("the index is refreshed");
            assert!(refreshed.status_code().is_success());
        }
        let query = format!("family={family}&_count=100");
        let mut found: Vec<(String, String)> = self
            .engine
            .search(
                &VERSION,
                &self.tenant,
                &self.project,
                &SearchRequest::Type(FHIRSearchTypeRequest {
                    resource_type: AnyResourceType::Patient,
                    parameters: ParsedParameters::try_from(query.as_str()).expect("parses"),
                }),
                None,
            )
            .await
            .expect("the search is answered")
            .entries
            .into_iter()
            .map(|entry| {
                (
                    entry.id.as_ref().to_owned(),
                    entry.version_id.as_ref().to_owned(),
                )
            })
            .collect();
        found.sort();
        found
    }
}

fn found(patients: &[(&str, i64)]) -> Vec<(String, String)> {
    patients
        .iter()
        .map(|(id, version)| ((*id).to_owned(), version.to_string()))
        .collect()
}

/// A batch sent again, after its worker failed before it moved the cursor,
/// leaves what the first left.
async fn a_batch_indexed_again_changes_nothing<Engine: SearchEngine>(index: &Index<Engine>) {
    let batch = || {
        vec![
            index.version("a", "Alder", 10),
            index.version("b", "Alder", 11),
            index.version("gone", "Alder", 12),
            index.delete("gone", 13),
        ]
    };
    index.indexed(1, batch()).await;
    index.indexed(2, batch()).await;
    assert_eq!(index.found("Alder").await, found(&[("a", 10), ("b", 11)]));
}

/// The version a resource is indexed at is written again: a project
/// indexed again from its first row, with other search parameters, replaces
/// what the index held for each resource.
async fn the_indexed_version_is_written_again<Engine: SearchEngine>(index: &Index<Engine>) {
    index
        .indexed(1, vec![index.version("a", "Birch", 10)])
        .await;
    index
        .indexed(2, vec![index.version("a", "Cedar", 10)])
        .await;
    assert_eq!(index.found("Cedar").await, found(&[("a", 10)]));
    assert_eq!(index.found("Birch").await, found(&[]));
}

/// Versions of a resource that arrive out of order: the older one does not
/// replace the newer, and is not a failure.
async fn an_older_version_does_not_replace_a_newer_one<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index
        .indexed(1, vec![index.version("a", "Newer", 20)])
        .await;
    index
        .indexed(1, vec![index.version("a", "Older", 10)])
        .await;
    assert_eq!(index.found("Newer").await, found(&[("a", 20)]));
    assert_eq!(index.found("Older").await, found(&[]));
}

/// A worker whose lease lapsed while it wrote, writing after the worker
/// that took the project over has indexed a later version.
async fn a_lapsed_leases_version_does_not_replace_a_later_leases<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index
        .indexed(1, vec![index.version("a", "First", 10)])
        .await;
    index
        .indexed(2, vec![index.version("a", "Third", 30)])
        .await;
    index.late(1, vec![index.version("a", "Second", 20)]).await;
    assert_eq!(index.found("Third").await, found(&[("a", 30)]));
    assert_eq!(index.found("Second").await, found(&[]));
}

/// A late write of a version of a resource deleted since does not bring
/// the resource back: there is no version left in the index to compare it
/// with.
async fn a_late_write_does_not_bring_a_deleted_resource_back<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index.indexed(1, vec![index.version("a", "Elm", 10)]).await;
    index.indexed(2, vec![index.delete("a", 30)]).await;
    index.late(1, vec![index.version("a", "Elm", 20)]).await;
    assert_eq!(index.found("Elm").await, found(&[]));
}

/// The same for a resource whose delete reached the index before any
/// version of it did.
async fn a_late_write_does_not_bring_back_a_resource_deleted_before_it_was_indexed<
    Engine: SearchEngine,
>(
    index: &Index<Engine>,
) {
    index.indexed(2, vec![index.delete("a", 30)]).await;
    index.late(1, vec![index.version("a", "Fir", 20)]).await;
    assert_eq!(index.found("Fir").await, found(&[]));
}

/// A late delete does not remove a resource created again since.
async fn a_late_delete_leaves_a_resource_created_again<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index
        .indexed(1, vec![index.version("a", "Hazel", 10)])
        .await;
    index
        .indexed(2, vec![index.version("a", "Hazel", 30)])
        .await;
    index.late(1, vec![index.delete("a", 20)]).await;
    assert_eq!(index.found("Hazel").await, found(&[("a", 30)]));
}

/// Each scenario as a test against the Postgres index and as one against
/// Elasticsearch.
macro_rules! against_each_store {
    ($($scenario:ident,)*) => {
        mod postgres {
            use sqlx::PgPool;

            $(
                #[sqlx::test(migrations = "../migrations/sql/search")]
                async fn $scenario(pool: PgPool) {
                    super::$scenario(&super::postgres(pool)).await;
                }
            )*
        }

        mod elasticsearch {
            $(
                #[tokio::test]
                #[ignore = "needs the Elasticsearch cluster HASTE_TEST_ELASTICSEARCH_URL names"]
                async fn $scenario() {
                    super::$scenario(&super::elasticsearch().await).await;
                }
            )*
        }
    };
}

against_each_store! {
    a_batch_indexed_again_changes_nothing,
    the_indexed_version_is_written_again,
    an_older_version_does_not_replace_a_newer_one,
    a_lapsed_leases_version_does_not_replace_a_later_leases,
    a_late_write_does_not_bring_a_deleted_resource_back,
    a_late_write_does_not_bring_back_a_resource_deleted_before_it_was_indexed,
    a_late_delete_leaves_a_resource_created_again,
}

/// Postgres checks the lease itself, in the transaction that writes: a
/// batch under a lease that a later one has written since is refused whole,
/// its rows newer than anything indexed included, and the later lease and
/// the ones after it go on writing.
#[sqlx::test(migrations = "../migrations/sql/search")]
async fn postgres_writes_none_of_a_batch_under_a_superseded_lease(pool: PgPool) {
    let index = postgres(pool);
    index
        .indexed(7, vec![index.version("a", "Larch", 10)])
        .await;

    let refused = index
        .index(
            5,
            vec![
                index.version("a", "Maple", 20),
                index.version("b", "Maple", 21),
            ],
        )
        .await
        .err()
        .expect("the batch is refused");
    assert_eq!(
        LeaseSuperseded::cause_of(&refused),
        Some(LeaseSuperseded { held: 5, seen: 7 })
    );
    assert_eq!(index.found("Maple").await, found(&[]));
    assert_eq!(index.found("Larch").await, found(&[("a", 10)]));

    index
        .indexed(7, vec![index.version("b", "Maple", 21)])
        .await;
    index
        .indexed(8, vec![index.version("a", "Maple", 20)])
        .await;
    assert_eq!(index.found("Maple").await, found(&[("a", 20), ("b", 21)]));
}

/// A lease is a project's: one project's epochs do not refuse another's.
#[sqlx::test(migrations = "../migrations/sql/search")]
async fn postgres_holds_each_projects_lease_apart(pool: PgPool) {
    let ahead = postgres(pool.clone());
    let behind = Index {
        project: ProjectId::random(16),
        tenant: ahead.tenant.clone(),
        ..postgres(pool)
    };
    ahead.indexed(9, vec![ahead.version("a", "Oak", 10)]).await;
    behind
        .indexed(3, vec![behind.version("a", "Oak", 11)])
        .await;
    assert_eq!(ahead.found("Oak").await, found(&[("a", 10)]));
    assert_eq!(behind.found("Oak").await, found(&[("a", 11)]));
}
