//! A write that comes late or out of order leaves a search index as it is,
//! whichever store holds the index: each scenario here runs against the
//! Postgres index and against Elasticsearch. The tests after them hold the
//! Postgres index to how it remembers a delete.
//!
//! The Postgres tests require a reachable Postgres instance
//! (`DATABASE_URL`): `sqlx::test` creates and drops a database for each,
//! which the test migrates ([`migrated`]). The scenarios share one: each
//! indexes a project of its own.
//! The Elasticsearch tests are ignored unless asked for (`-- --ignored`),
//! and then read `HASTE_TEST_ELASTICSEARCH_URL`: a cluster to throw away,
//! since they write to the index a server of that cluster searches, each
//! under a tenant of its own.

use std::{sync::Arc, time::Duration};

use ::elasticsearch::{Elasticsearch, indices::IndicesRefreshParts};
use haste_fhir_client::{
    request::{FHIRSearchSystemRequest, FHIRSearchTypeRequest, SearchRequest},
    url::ParsedParameters,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhirpath::FPEngine;
use haste_jwt::{ProjectId, ResourceId, TenantId, VersionId};
use haste_repository::types::{FHIRMethod, SupportedFHIRVersions};
use sqlx::{PgPool, migrate::Migrator};

use crate::{
    IndexResource, SearchEngine, SearchReturn,
    elastic_search::{ElasticSearchEngine, IndexSettings, create_es_client, index_name},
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

/// The search migrations, which a test here applies itself and does not
/// leave to `sqlx::test`: see [`migrated`].
static MIGRATIONS: Migrator = sqlx::migrate!("../migrations/sql/search");

/// `pool`, once the search migrations are applied to its database: to one
/// database at a time, whichever tests ask.
///
/// A migration of every search table takes about 5,700 locks until it
/// commits, and the lock table of a server left as it is installed
/// (`max_locks_per_transaction` 64) holds three such migrations. Four tests
/// that begin together, as many as run at once on a machine of four cores,
/// all failed with "out of shared memory" (53200).
async fn migrated(pool: PgPool) -> PgPool {
    /// Tests run on runtimes of their own; this is held across them.
    static ONE_AT_A_TIME: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    let _held = ONE_AT_A_TIME.lock().await;
    MIGRATIONS
        .run(&pool)
        .await
        .expect("the search migrations are applied");
    pool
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
        IndexSettings::default(),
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
    /// The row written at `sequence` for `resource`, a resource as JSON.
    fn row(
        &self,
        resource: &serde_json::Value,
        sequence: i64,
        fhir_method: FHIRMethod,
    ) -> IndexResource {
        let field = |name: &str| resource[name].as_str().expect("a string").to_owned();
        IndexResource {
            id: ResourceId::new(field("id")),
            version_id: VersionId::new(sequence.to_string()),
            tenant: self.tenant.clone(),
            project: self.project.clone(),
            fhir_method,
            resource_type: AnyResourceType::parse(RELEASE, &field("resourceType"))
                .expect("a resource type"),
            resource: RELEASE
                .parse_any_type(resource.to_string().as_bytes())
                .expect("a resource"),
            sequence,
        }
    }

    fn patient(id: &str, family: &str) -> serde_json::Value {
        serde_json::json!({
            "resourceType": "Patient",
            "id": id,
            "name": [{ "family": family }],
        })
    }

    /// The version of Patient `id` written at `sequence`, whose family name
    /// is `family`.
    fn version(&self, id: &str, family: &str, sequence: i64) -> IndexResource {
        self.row(&Self::patient(id, family), sequence, FHIRMethod::Update)
    }

    /// The delete of Patient `id` written at `sequence`.
    fn delete(&self, id: &str, sequence: i64) -> IndexResource {
        self.row(&Self::patient(id, "Deleted"), sequence, FHIRMethod::Delete)
    }

    /// Indexes `rows`, in time or late: none is reported as failed, to be
    /// parked. A row older than what the index holds for its resource is one
    /// of them, and is not written.
    async fn indexed(&self, rows: Vec<IndexResource>) {
        let count = rows.len();
        let outcome = self
            .engine
            .index(VERSION, rows, None)
            .await
            .expect("the batch is indexed");
        assert_eq!((outcome.succeeded, outcome.failed.len()), (count, 0));
    }

    /// What a search of the project for `query` returns: of `resource_type`,
    /// or of every type.
    async fn search(&self, resource_type: Option<AnyResourceType>, query: &str) -> SearchReturn {
        if let Some(client) = &self.refreshed_through {
            let refreshed = client
                .indices()
                .refresh(IndicesRefreshParts::Index(&[index_name(RELEASE)]))
                .send()
                .await
                .expect("the index is refreshed");
            assert!(refreshed.status_code().is_success());
        }
        let parameters = ParsedParameters::try_from(query).expect("parses");
        let request = match resource_type {
            Some(resource_type) => SearchRequest::Type(FHIRSearchTypeRequest {
                resource_type,
                parameters,
            }),
            None => SearchRequest::System(FHIRSearchSystemRequest { parameters }),
        };
        self.engine
            .search(&VERSION, &self.tenant, &self.project, &request, None)
            .await
            .expect("the search is answered")
    }

    /// The resources of `resource_type` that a search for `query` finds, as
    /// `(id, version)`.
    async fn matching(&self, resource_type: AnyResourceType, query: &str) -> Vec<(String, String)> {
        let mut found: Vec<(String, String)> = self
            .search(Some(resource_type), query)
            .await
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

    /// The project's Patients that a search by the family name finds, as
    /// `(id, version)`.
    async fn found(&self, family: &str) -> Vec<(String, String)> {
        self.matching(
            AnyResourceType::Patient,
            &format!("family={family}&_count=1000"),
        )
        .await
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
    index.indexed(batch()).await;
    index.indexed(batch()).await;
    assert_eq!(index.found("Alder").await, found(&[("a", 10), ("b", 11)]));
}

/// The version a resource is indexed at is written again: a project
/// indexed again from its first row, with other search parameters, replaces
/// what the index held for each resource.
async fn the_indexed_version_is_written_again<Engine: SearchEngine>(index: &Index<Engine>) {
    index.indexed(vec![index.version("a", "Birch", 10)]).await;
    index.indexed(vec![index.version("a", "Cedar", 10)]).await;
    assert_eq!(index.found("Cedar").await, found(&[("a", 10)]));
    assert_eq!(index.found("Birch").await, found(&[]));
}

/// Versions of a resource that arrive out of order: the older one does not
/// replace the newer, and is not a failure.
async fn an_older_version_does_not_replace_a_newer_one<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index.indexed(vec![index.version("a", "Newer", 20)]).await;
    index.indexed(vec![index.version("a", "Older", 10)]).await;
    assert_eq!(index.found("Newer").await, found(&[("a", 20)]));
    assert_eq!(index.found("Older").await, found(&[]));
}

/// A worker whose lease lapsed while it wrote, writing after the worker
/// that took the project over has indexed a later version.
async fn a_lapsed_leases_version_does_not_replace_a_later_leases<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index.indexed(vec![index.version("a", "First", 10)]).await;
    index.indexed(vec![index.version("a", "Third", 30)]).await;
    index.indexed(vec![index.version("a", "Second", 20)]).await;
    assert_eq!(index.found("Third").await, found(&[("a", 30)]));
    assert_eq!(index.found("Second").await, found(&[]));
}

/// A late write of a version of a resource deleted since does not bring
/// the resource back: the index remembers the delete, and at what sequence.
async fn a_late_write_does_not_bring_a_deleted_resource_back<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index.indexed(vec![index.version("a", "Elm", 10)]).await;
    index.indexed(vec![index.delete("a", 30)]).await;
    index.indexed(vec![index.version("a", "Elm", 20)]).await;
    assert_eq!(index.found("Elm").await, found(&[]));
}

/// The same for a resource whose delete reached the index before any
/// version of it did.
async fn a_late_write_does_not_bring_back_a_resource_deleted_before_it_was_indexed<
    Engine: SearchEngine,
>(
    index: &Index<Engine>,
) {
    index.indexed(vec![index.delete("a", 30)]).await;
    index.indexed(vec![index.version("a", "Fir", 20)]).await;
    assert_eq!(index.found("Fir").await, found(&[]));
}

/// A late delete does not remove a resource created again since.
async fn a_late_delete_leaves_a_resource_created_again<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index.indexed(vec![index.version("a", "Hazel", 10)]).await;
    index.indexed(vec![index.version("a", "Hazel", 30)]).await;
    index.indexed(vec![index.delete("a", 20)]).await;
    assert_eq!(index.found("Hazel").await, found(&[("a", 30)]));
}

/// A remembered delete does not keep a later version of its resource out.
async fn a_resource_created_again_after_its_delete_is_indexed<Engine: SearchEngine>(
    index: &Index<Engine>,
) {
    index.indexed(vec![index.version("a", "Ivy", 10)]).await;
    index.indexed(vec![index.delete("a", 20)]).await;
    assert_eq!(index.found("Ivy").await, found(&[]));
    index.indexed(vec![index.version("a", "Ivy", 30)]).await;
    assert_eq!(index.found("Ivy").await, found(&[("a", 30)]));
}

/// The scenarios as one test against the Postgres index, and each as a test
/// against Elasticsearch.
///
/// Against Postgres they share a database, migrated once, as against
/// Elasticsearch they share an index: a scenario indexes a project of its
/// own. Every one of them runs, and the test names the ones that failed.
macro_rules! against_each_store {
    ($($scenario:ident,)*) => {
        mod postgres {
            use sqlx::PgPool;

            #[sqlx::test(migrations = false)]
            async fn each_scenario(pool: PgPool) {
                let pool = super::migrated(pool).await;
                let mut failed = Vec::new();
                $(
                    let index = super::postgres(pool.clone());
                    let scenario = tokio::spawn(async move { super::$scenario(&index).await });
                    if scenario.await.is_err() {
                        failed.push(stringify!($scenario));
                    }
                )*
                assert!(failed.is_empty(), "failed against Postgres: {failed:?}");
            }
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
    a_resource_created_again_after_its_delete_is_indexed,
}

/// How many rows of the test's project the Postgres anchor holds: those of
/// resources and those that remember a delete.
async fn anchor_rows(pool: &PgPool, index: &Index<PgSearchEngine<SystemParameters>>) -> (i64, i64) {
    sqlx::query_as(
        "SELECT count(*) FILTER (WHERE deleted_at IS NULL), \
             count(*) FILTER (WHERE deleted_at IS NOT NULL) \
         FROM r4_resource_idx WHERE tenant = $1 AND project = $2",
    )
    .bind(index.tenant.as_ref())
    .bind(index.project.as_ref())
    .fetch_one(pool)
    .await
    .expect("the anchor is read")
}

/// The row Postgres keeps of a deleted resource is no resource to a search,
/// whichever way the search reads the anchor: by nothing but the type, by
/// id, for the lack of a value, across types, for a total, or as the target
/// of a chain. Nothing else is kept of the resource.
#[sqlx::test(migrations = false)]
async fn postgres_leaves_a_deleted_resource_out_of_every_search(pool: PgPool) {
    let pool = migrated(pool).await;
    let index = postgres(pool.clone());
    let observation = serde_json::json!({
        "resourceType": "Observation",
        "id": "of-gone",
        "status": "final",
        "code": { "text": "weight" },
        "subject": { "reference": "Patient/gone" },
    });
    index
        .indexed(vec![
            index.version("gone", "Juniper", 10),
            index.version("kept", "Juniper", 11),
            index.row(&observation, 12, FHIRMethod::Create),
        ])
        .await;
    // A parameter that repeats: read by the lack of its rows, which a
    // deleted resource lacks too.
    let chained = "subject:Patient.identifier:missing=true";
    assert_eq!(
        index.matching(AnyResourceType::Observation, chained).await,
        found(&[("of-gone", 12)])
    );

    index.indexed(vec![index.delete("gone", 20)]).await;

    assert_eq!(anchor_rows(&pool, &index).await, (2, 1));
    let kept = found(&[("kept", 11)]);
    for query in [
        "_count=100",
        "_id=gone,kept",
        "birthdate:missing=true",
        "identifier:missing=true",
        "_source:missing=true",
        "_sort=_lastUpdated",
        "_sort=-_lastUpdated",
    ] {
        assert_eq!(
            index.matching(AnyResourceType::Patient, query).await,
            kept,
            "{query}"
        );
    }
    assert_eq!(
        index
            .search(Some(AnyResourceType::Patient), "_total=accurate&_count=0")
            .await
            .total,
        Some(1)
    );
    let of_every_type = index.search(None, "_id=gone,kept,of-gone").await;
    assert_eq!(of_every_type.entries.len(), 2);
    assert_eq!(
        index.matching(AnyResourceType::Observation, chained).await,
        found(&[])
    );

    let rows_of_deleted: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM r4_param_string_idx v WHERE v.res_key = sr.res_key) \
             + (SELECT count(*) FROM r4_patient_idx rt WHERE rt.res_key = sr.res_key) \
         FROM r4_resource_idx sr WHERE sr.tenant = $1 AND sr.deleted_at IS NOT NULL",
    )
    .bind(index.tenant.as_ref())
    .fetch_one(&pool)
    .await
    .expect("the deleted resource's rows are counted");
    assert_eq!(rows_of_deleted, 0);
}

/// Postgres remembers a delete until it is told to forget the ones that
/// old. Until then a late version is refused; after, the row is gone and
/// nothing is left to refuse one by, which is what `remembered_for` bounds.
#[sqlx::test(migrations = false)]
async fn postgres_forgets_a_delete_once_it_is_old(pool: PgPool) {
    let pool = migrated(pool).await;
    let index = postgres(pool.clone());
    index
        .indexed(vec![
            index.version("kept", "Pine", 10),
            index.version("gone", "Pine", 11),
        ])
        .await;
    index
        .indexed(vec![index.delete("gone", 20), index.delete("never", 21)])
        .await;
    assert_eq!(anchor_rows(&pool, &index).await, (1, 2));

    let forgotten = |remembered_for| index.engine.forget_deletes(remembered_for);
    assert_eq!(forgotten(Duration::from_secs(3600)).await.expect("ran"), 0);
    index.indexed(vec![index.version("gone", "Pine", 15)]).await;
    assert_eq!(index.found("Pine").await, found(&[("kept", 10)]));

    assert_eq!(forgotten(Duration::ZERO).await.expect("ran"), 2);
    assert_eq!(anchor_rows(&pool, &index).await, (1, 0));
    assert_eq!(index.found("Pine").await, found(&[("kept", 10)]));

    index.indexed(vec![index.version("gone", "Pine", 15)]).await;
    assert_eq!(
        index.found("Pine").await,
        found(&[("gone", 15), ("kept", 10)])
    );
}

/// Forgetting leaves a remembered delete whose resource a writer is creating
/// again, and does not wait for the writer: it holds no row while it waits
/// for another, so it cannot deadlock with a batch that writes several.
#[sqlx::test(migrations = false)]
async fn postgres_forgets_no_delete_whose_resource_is_being_created_again(
    pool: PgPool,
) -> sqlx::Result<()> {
    let pool = migrated(pool).await;
    let index = postgres(pool.clone());
    index
        .indexed(vec![index.delete("again", 20), index.delete("gone", 21)])
        .await;

    let mut writer = pool.begin().await?;
    sqlx::query(
        "UPDATE r4_resource_idx SET deleted_at = NULL, version_id = '30', sequence = 30 \
         WHERE tenant = $1 AND project = $2 AND resource_id = 'again'",
    )
    .bind(index.tenant.as_ref())
    .bind(index.project.as_ref())
    .execute(writer.as_mut())
    .await?;

    let forgotten = tokio::time::timeout(
        Duration::from_secs(5),
        index.engine.forget_deletes(Duration::ZERO),
    )
    .await
    .expect("does not wait for the writer")
    .expect("ran");
    assert_eq!(forgotten, 1);
    writer.commit().await?;

    assert_eq!(anchor_rows(&pool, &index).await, (1, 0));
    assert_eq!(
        index
            .engine
            .forget_deletes(Duration::ZERO)
            .await
            .expect("ran"),
        0
    );
    assert_eq!(anchor_rows(&pool, &index).await, (1, 0));
    Ok(())
}

/// A delete waits for a write of its resource that is still under way, and
/// is ordered after it: here a writer has inserted the anchor row of a
/// resource the index did not hold and has not committed. A delete that
/// found no row and went on would leave the resource indexed for good once
/// the writer commits.
#[sqlx::test(migrations = false)]
async fn postgres_orders_a_delete_after_a_write_still_under_way(pool: PgPool) -> sqlx::Result<()> {
    let pool = migrated(pool).await;
    let index = Arc::new(postgres(pool.clone()));
    let mut writer = pool.begin().await?;
    sqlx::query(
        "INSERT INTO r4_resource_idx \
             (tenant, project, resource_type, resource_id, version_id, sequence) \
         VALUES ($1, $2, 'Patient', 'a', '10', 10)",
    )
    .bind(index.tenant.as_ref())
    .bind(index.project.as_ref())
    .execute(writer.as_mut())
    .await?;

    let delete = tokio::spawn({
        let index = index.clone();
        async move { index.indexed(vec![index.delete("a", 20)]).await }
    });
    // A delete that did not wait would be done long before this.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!delete.is_finished(), "waits for the writer");
    writer.commit().await?;
    delete.await.expect("the delete is indexed");

    assert_eq!(
        index.matching(AnyResourceType::Patient, "_id=a").await,
        found(&[])
    );
    assert_eq!(anchor_rows(&pool, &index).await, (0, 1));
    Ok(())
}

/// Any number of writers index one project at once, each sending rows the
/// others also hold parts of, in no order between them: the index ends with
/// each resource at its latest row, and no writer fails for another (their
/// batches lock rows in one order, so none deadlocks).
#[sqlx::test(migrations = false)]
async fn postgres_writers_of_one_project_at_once_end_at_each_resources_latest_row(pool: PgPool) {
    let pool = migrated(pool).await;
    const RESOURCES: i64 = 40;
    const ROWS_EACH: i64 = 6;
    const WRITERS: usize = 8;

    let index = Arc::new(postgres(pool));
    let is_delete = |resource: i64, nth: i64| (resource + nth) % 3 == 2;
    let sequence = |resource: i64, nth: i64| 1 + resource * ROWS_EACH + nth;
    let mut rows: Vec<IndexResource> = (0..RESOURCES)
        .flat_map(|resource| (0..ROWS_EACH).map(move |nth| (resource, nth)))
        .map(|(resource, nth)| {
            let id = format!("r{resource}");
            if is_delete(resource, nth) {
                index.delete(&id, sequence(resource, nth))
            } else {
                index.version(&id, "Rowan", sequence(resource, nth))
            }
        })
        .collect();

    // Shuffled the same way each run, then dealt out.
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    for last in (1..rows.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        rows.swap(
            last,
            usize::try_from(state % (last as u64 + 1)).expect("fits"),
        );
    }
    let mut dealt: Vec<Vec<IndexResource>> = (0..WRITERS).map(|_| Vec::new()).collect();
    for (nth, row) in rows.into_iter().enumerate() {
        dealt[nth % WRITERS].push(row);
    }

    let writers: Vec<_> = dealt
        .into_iter()
        .map(|rows| {
            let index = index.clone();
            tokio::spawn(async move {
                for batch in rows.chunks(5) {
                    // A batch is in the order of its rows' sequences.
                    let mut batch = batch.to_vec();
                    batch.sort_by_key(|row| row.sequence);
                    index.indexed(batch).await;
                }
            })
        })
        .collect();
    for writer in writers {
        writer.await.expect("the writer's batches are indexed");
    }

    let latest = ROWS_EACH - 1;
    let expected: Vec<(String, i64)> = (0..RESOURCES)
        .filter(|resource| !is_delete(*resource, latest))
        .map(|resource| (format!("r{resource}"), sequence(resource, latest)))
        .collect();
    let mut expected: Vec<(String, String)> = expected
        .into_iter()
        .map(|(id, sequence)| (id, sequence.to_string()))
        .collect();
    expected.sort();
    assert_eq!(index.found("Rowan").await, expected);
}
