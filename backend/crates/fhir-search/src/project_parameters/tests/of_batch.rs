//! A process that indexes holds each project's own `SearchParameter`s: read
//! from the repository, then kept current from the batches it indexes.
//! Whatever a process has indexed before, a batch is indexed with every
//! parameter written before its rows.
//!
//! Requires a reachable Postgres instance (`DATABASE_URL`): `sqlx::test`
//! creates and drops a database for each test.

use std::sync::atomic::{AtomicUsize, Ordering};

use haste_fhir_model::AnyResourceType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId, VersionId};
use haste_repository::{
    pg::PGConnection,
    sequence::{ReadLimit, ResourceSequential, SequenceChunk, SequenceRow},
    types::FHIRMethod,
};
use sqlx::PgPool;

use crate::{
    IndexResource,
    memory::SearchParametersIndex,
    project_parameters::{BatchRows, ParametersByProject},
};

const TENANT: &str = "tenant";
const PROJECT: &str = "project";

fn tenant() -> TenantId {
    TenantId::new(TENANT.to_string()).unwrap()
}

fn project_id(id: &str) -> ProjectId {
    ProjectId::new(id.to_string()).unwrap()
}

/// The repository, counting the two reads of a project's parameters.
struct Log {
    repository: PGConnection,
    /// Reads of the parameters as they stand.
    standing: AtomicUsize,
    /// Reads of the writes a process missed.
    missed: AtomicUsize,
}

impl Log {
    fn new(pool: PgPool) -> Self {
        Log {
            repository: PGConnection::pool(pool),
            standing: AtomicUsize::new(0),
            missed: AtomicUsize::new(0),
        }
    }

    /// How often each was read: `(standing, missed)`.
    fn reads(&self) -> (usize, usize) {
        (
            self.standing.load(Ordering::Relaxed),
            self.missed.load(Ordering::Relaxed),
        )
    }
}

impl ResourceSequential for Log {
    async fn max_safe_sequence(&self) -> Result<i64, OperationOutcomeError> {
        self.repository.max_safe_sequence().await
    }

    async fn get_sequence(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        slot: Option<i16>,
        sequence_id: u64,
        safe_sequence: i64,
        most: ReadLimit,
    ) -> Result<SequenceChunk, OperationOutcomeError> {
        self.repository
            .get_sequence(
                tenant_id,
                project_id,
                slot,
                sequence_id,
                safe_sequence,
                most,
            )
            .await
    }

    async fn latest_versions_of_type_as_of(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        sequence: i64,
    ) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
        self.standing.fetch_add(1, Ordering::Relaxed);
        self.repository
            .latest_versions_of_type_as_of(tenant_id, project_id, resource_type, sequence)
            .await
    }

    async fn writes_of_type(
        &self,
        tenant_id: &TenantId,
        project_id: &ProjectId,
        resource_type: &AnyResourceType,
        after: i64,
        up_to: i64,
    ) -> Result<Vec<SequenceRow>, OperationOutcomeError> {
        self.missed.fetch_add(1, Ordering::Relaxed);
        self.repository
            .writes_of_type(tenant_id, project_id, resource_type, after, up_to)
            .await
    }
}

async fn projects(pool: &PgPool) -> sqlx::Result<()> {
    sqlx::query("INSERT INTO tenants (id) VALUES ($1)")
        .bind(TENANT)
        .execute(pool)
        .await?;
    sqlx::query(
        "INSERT INTO projects (tenant, id, fhir_version) VALUES ($1, $2, 'r4'), ($1, 'other', 'r4')",
    )
    .bind(TENANT)
    .bind(PROJECT)
    .execute(pool)
    .await?;
    Ok(())
}

/// A row of the log: `resource` with the id and a version of its own.
async fn write(
    pool: &PgPool,
    project: &str,
    method: FHIRMethod,
    id: &str,
    resource: &str,
) -> sqlx::Result<i64> {
    static VERSIONS: AtomicUsize = AtomicUsize::new(0);
    let version = VERSIONS.fetch_add(1, Ordering::Relaxed);

    sqlx::query_scalar(
        r"
            INSERT INTO resources
                (tenant, project, author_id, author_type, fhir_version, resource, request_method, fhir_method)
            VALUES (
                $1, $2, 'test', 'Membership', 'r4',
                $3::jsonb || jsonb_build_object('id', $4::text, 'meta', jsonb_build_object('versionId', $5::text, 'lastUpdated', '2026-01-01T00:00:00Z')),
                'POST', $6
            )
            RETURNING sequence
        ",
    )
    .bind(TENANT)
    .bind(project)
    .bind(resource)
    .bind(id)
    .bind(format!("{id}-{version}"))
    .bind(method)
    .fetch_one(pool)
    .await
}

async fn patient(pool: &PgPool, id: &str) -> sqlx::Result<i64> {
    write(
        pool,
        PROJECT,
        FHIRMethod::Create,
        id,
        r#"{"resourceType":"Patient"}"#,
    )
    .await
}

/// A `SearchParameter` of Patient named `code`.
fn parameter(code: &str, status: &str) -> String {
    format!(
        r#"{{"resourceType":"SearchParameter","url":"http://example.org/SearchParameter/{code}","name":"{code}","status":"{status}","description":"{code}","code":"{code}","base":["Patient"],"type":"string","expression":"Patient.name.given"}}"#
    )
}

/// The codes of the parameters of its own that a Patient is indexed with,
/// sorted.
fn codes(parameters: Option<&SearchParametersIndex>) -> Vec<String> {
    let mut codes: Vec<String> = parameters
        .into_iter()
        .flat_map(|parameters| parameters.of_resource_type(&AnyResourceType::Patient))
        .filter_map(|parameter| parameter.search_parameter.code.value.clone())
        .collect();
    codes.sort();
    codes
}

/// The project's rows above `after` up to `up_to`, as a worker reads them.
async fn batch(log: &Log, project: &ProjectId, after: i64, up_to: i64) -> Vec<IndexResource> {
    log.get_sequence(
        &tenant(),
        project,
        None,
        after.cast_unsigned(),
        up_to,
        ReadLimit::rows(100),
    )
    .await
    .unwrap()
    .rows
    .into_iter()
    .map(|row| row.expect("the row decodes"))
    .map(|row| IndexResource {
        id: row.id,
        version_id: VersionId::new(row.version_id),
        tenant: row.tenant,
        project: row.project,
        fhir_method: row.fhir_method,
        resource_type: row.resource_type,
        resource: row.resource.0,
        sequence: row.sequence,
    })
    .collect()
}

/// One process that indexes.
#[derive(Default)]
struct Process {
    parameters: ParametersByProject,
}

impl Process {
    /// Indexes the project's rows above `after` up to `up_to` as one batch,
    /// read with the watermark at `watermark`. Returns what its Patients are
    /// indexed with.
    async fn index_below(
        &self,
        log: &Log,
        project: &str,
        after: i64,
        up_to: i64,
        watermark: i64,
    ) -> Vec<String> {
        let (tenant, project) = (tenant(), project_id(project));
        let batch = batch(log, &project, after, up_to).await;
        assert!(!batch.is_empty(), "a batch has rows");

        let parameters = self
            .parameters
            .of_batch(
                log,
                &tenant,
                &project,
                BatchRows {
                    after,
                    up_to: watermark,
                    decoded: &batch,
                    undecoded: &[],
                },
            )
            .await
            .unwrap();
        codes(parameters.as_deref())
    }

    /// [`Self::index_below`] with the watermark at the batch's end.
    async fn index(&self, log: &Log, after: i64, up_to: i64) -> Vec<String> {
        self.index_below(log, PROJECT, after, up_to, up_to).await
    }
}

/// A batch's end and the parameters that stand there.
type Step = (i64, Vec<&'static str>);

/// The life of two parameters, one step for each batch: created, updated to
/// another code, deleted, created again, retired and made active again, with
/// Patients written around them.
async fn history(pool: &PgPool) -> sqlx::Result<Vec<Step>> {
    projects(pool).await?;
    let put = |method: FHIRMethod, id: &'static str, code: &'static str, status: &'static str| async move {
        write(pool, PROJECT, method, id, &parameter(code, status)).await
    };
    let mut steps = Vec::new();

    steps.push((patient(pool, "p0").await?, vec![]));

    // A batch that holds the parameter and Patients on both sides of it.
    patient(pool, "p1").await?;
    put(FHIRMethod::Create, "a", "nick", "active").await?;
    steps.push((patient(pool, "p2").await?, vec!["nick"]));

    put(FHIRMethod::Update, "a", "alias", "active").await?;
    steps.push((patient(pool, "p3").await?, vec!["alias"]));

    put(FHIRMethod::Create, "b", "born", "active").await?;
    write(
        pool,
        PROJECT,
        FHIRMethod::Delete,
        "a",
        &parameter("alias", "active"),
    )
    .await?;
    steps.push((patient(pool, "p4").await?, vec!["born"]));

    put(FHIRMethod::Create, "a", "nick", "active").await?;
    steps.push((patient(pool, "p5").await?, vec!["born", "nick"]));

    put(FHIRMethod::Update, "b", "born", "retired").await?;
    steps.push((patient(pool, "p6").await?, vec!["nick"]));

    put(FHIRMethod::Update, "b", "born", "active").await?;
    // Another project's parameter is none of this one's.
    write(
        pool,
        "other",
        FHIRMethod::Create,
        "c",
        &parameter("theirs", "active"),
    )
    .await?;
    // One that is not active yet is not indexed with.
    put(FHIRMethod::Create, "d", "later", "draft").await?;
    steps.push((patient(pool, "p7").await?, vec!["born", "nick"]));

    Ok(steps)
}

/// Each step with the end of the one before: the batch's start.
fn batches(steps: &[Step]) -> impl Iterator<Item = (i64, &Step)> {
    std::iter::once(0)
        .chain(steps.iter().map(|(end, _)| *end))
        .zip(steps)
}

/// A process that indexes every batch of a project reads the repository for
/// its parameters once: each batch holds the writes since the one before.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_process_that_indexes_every_batch_reads_the_parameters_once(
    pool: PgPool,
) -> sqlx::Result<()> {
    let steps = history(&pool).await?;
    let log = Log::new(pool);
    let process = Process::default();

    for (after, (up_to, standing)) in batches(&steps) {
        assert_eq!(
            process.index(&log, after, *up_to).await,
            *standing,
            "up to {up_to}"
        );
    }
    assert_eq!(log.reads(), (1, 0));
    Ok(())
}

/// A process that has not indexed the project reads its parameters as they
/// stand, whichever batch it starts at.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_process_new_to_a_project_reads_its_parameters(pool: PgPool) -> sqlx::Result<()> {
    let steps = history(&pool).await?;
    let log = Log::new(pool);

    for (n, (after, (up_to, standing))) in batches(&steps).enumerate() {
        let process = Process::default();
        assert_eq!(
            process.index(&log, after, *up_to).await,
            *standing,
            "up to {up_to}"
        );
        assert_eq!(log.reads(), (n + 1, 0), "up to {up_to}");
    }
    Ok(())
}

/// A process behind the batch's start, because another indexed in between,
/// reads the writes it missed and no more.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_process_that_is_behind_reads_what_it_missed(pool: PgPool) -> sqlx::Result<()> {
    let steps = history(&pool).await?;
    let log = Log::new(pool);
    let first = steps[0].0;

    for (n, (after, (up_to, standing))) in batches(&steps).enumerate().skip(2) {
        let process = Process::default();
        process.index(&log, 0, first).await;
        assert_eq!(
            process.index(&log, after, *up_to).await,
            *standing,
            "up to {up_to}"
        );
        assert_eq!(log.reads(), (n - 1, n - 1), "up to {up_to}");
    }
    Ok(())
}

/// Two processes that take turns, each behind the other at every batch,
/// index with the same parameters as one that indexes them all.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn processes_that_take_turns_index_with_the_same_parameters(
    pool: PgPool,
) -> sqlx::Result<()> {
    let steps = history(&pool).await?;
    let log = Log::new(pool);
    let processes = [Process::default(), Process::default()];

    for (n, (after, (up_to, standing))) in batches(&steps).enumerate() {
        assert_eq!(
            processes[n % 2].index(&log, after, *up_to).await,
            *standing,
            "up to {up_to}"
        );
    }
    // Each read them once as they stood, then what the other's batches wrote.
    assert_eq!(log.reads(), (2, steps.len() - 2));
    Ok(())
}

/// A copy ahead of the batch is used as it is: a batch indexed again is
/// indexed with the parameters as the process last had them, and nothing is
/// read.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_batch_indexed_again_does_not_take_the_parameters_back(pool: PgPool) -> sqlx::Result<()> {
    let steps = history(&pool).await?;
    let log = Log::new(pool);
    let process = Process::default();
    let (last, standing) = steps.last().unwrap();

    for (after, (up_to, _)) in batches(&steps) {
        process.index(&log, after, *up_to).await;
    }
    for (after, (up_to, _)) in batches(&steps) {
        assert_eq!(
            process.index(&log, after, *up_to).await,
            *standing,
            "up to {up_to}, again"
        );
    }
    assert_eq!(process.index(&log, 0, *last).await, *standing);
    assert_eq!(log.reads(), (1, 0));
    Ok(())
}

/// A read goes up to the watermark, past the batch's end, so a batch may be
/// indexed with a parameter written after its rows as well. The batches that
/// follow, up to the watermark, read nothing.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_read_goes_up_to_the_watermark(pool: PgPool) -> sqlx::Result<()> {
    let steps = history(&pool).await?;
    let log = Log::new(pool);
    let process = Process::default();
    let (watermark, standing) = steps.last().unwrap();

    for (after, (up_to, _)) in batches(&steps) {
        assert_eq!(
            process
                .index_below(&log, PROJECT, after, *up_to, *watermark)
                .await,
            *standing,
            "up to {up_to}"
        );
    }
    assert_eq!(log.reads(), (1, 0));
    Ok(())
}

/// Rows that are not every row of the project (one slot's) are indexed with
/// the parameters as of the watermark they were read up to, whichever rows
/// they are: a copy behind it reads the writes it lacks, one current to it
/// or ahead of it reads nothing, and a process new to the project reads the
/// parameters as they stood there.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn rows_read_up_to_a_watermark_are_indexed_with_the_parameters_as_of_it(
    pool: PgPool,
) -> sqlx::Result<()> {
    let steps = history(&pool).await?;
    let log = Log::new(pool);
    let (tenant, project) = (tenant(), project_id(PROJECT));
    let as_of = async |process: &Process, watermark: i64| {
        let parameters = process
            .parameters
            .as_of(&log, &tenant, &project, watermark)
            .await
            .unwrap();
        codes(parameters.as_deref())
    };

    // One process, a watermark after another: the first read is of the
    // parameters as they stand, each later one of the writes since.
    let process = Process::default();
    for (n, (watermark, standing)) in steps.iter().enumerate() {
        assert_eq!(
            as_of(&process, *watermark).await,
            *standing,
            "as of {watermark}"
        );
        assert_eq!(log.reads(), (1, n), "as of {watermark}");
        // A second slot read up to the same watermark reads nothing.
        assert_eq!(as_of(&process, *watermark).await, *standing);
        assert_eq!(log.reads(), (1, n), "as of {watermark}, again");
    }

    // A copy ahead of the watermark is used as it is.
    let (_, last) = steps.last().unwrap();
    assert_eq!(as_of(&process, steps[1].0).await, *last);
    assert_eq!(log.reads(), (1, steps.len() - 1));

    // A copy a whole-project batch left is brought forward the same way.
    let process = Process::default();
    process.index(&log, 0, steps[0].0).await;
    let (watermark, standing) = &steps[3];
    assert_eq!(as_of(&process, *watermark).await, *standing);
    assert_eq!(log.reads(), (2, steps.len()));

    // The system project's parameters are the base ones: none is read.
    let system = Process::default()
        .parameters
        .as_of(&log, &TenantId::System, &ProjectId::System, *watermark)
        .await
        .unwrap();
    assert!(system.is_none());
    assert_eq!(log.reads(), (2, steps.len()));
    Ok(())
}

/// A project is indexed with its own parameters, not another's, and the
/// system project, whose `SearchParameter`s are the base parameters, has
/// none read.
#[sqlx::test(migrations = "../migrations/sql/repository")]
async fn a_project_has_its_own_parameters(pool: PgPool) -> sqlx::Result<()> {
    let steps = history(&pool).await?;
    let other = write(
        &pool,
        "other",
        FHIRMethod::Create,
        "p",
        r#"{"resourceType":"Patient"}"#,
    )
    .await?;
    let log = Log::new(pool);
    let process = Process::default();
    let (last, standing) = steps.last().unwrap();

    assert_eq!(process.index(&log, 0, *last).await, *standing);
    assert_eq!(
        process.index_below(&log, "other", 0, other, other).await,
        ["theirs"]
    );
    assert_eq!(log.reads(), (2, 0));

    let system = process
        .parameters
        .of_batch(
            &log,
            &TenantId::System,
            &ProjectId::System,
            BatchRows {
                after: 0,
                up_to: other,
                decoded: &[],
                undecoded: &[],
            },
        )
        .await
        .unwrap();
    assert!(system.is_none());
    assert_eq!(log.reads(), (2, 0));
    Ok(())
}
