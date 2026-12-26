//! A consumer's place in each project's rows of `resources` (`feed_cursors`),
//! and the lease a worker holds on a cursor while it reads from there.
//!
//! A lease is the cursor's `owner` and `epoch` until `lease_expires_at`, by
//! the database's clock. Every claim sets a new epoch, so once another worker
//! has claimed a cursor whose lease lapsed, the old lease renews, releases
//! and moves nothing. Each function is one statement, except a move of the
//! cursor that parks failures, which is one short transaction.

use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{
    failed_indexing::{FailedIndexRecord, FailedIndexingProvider},
    fhir::FHIRRepository,
    pg::PGConnection,
    types::SupportedFHIRVersions,
    utilities::generate_id,
};
use sqlx::PgPool;
use std::time::Duration;

#[derive(OperationOutcomeError, Debug)]
pub enum FeedCursorError {
    #[fatal(code = "exception", diagnostic = "SQL error occurred {arg0}")]
    SQLError(#[from] sqlx::Error),
    #[fatal(
        code = "exception",
        diagnostic = "A cursor is leased on a pool connection, not inside a transaction."
    )]
    InTransaction,
}

/// A cursor leased to this worker.
#[derive(sqlx::FromRow, Debug, Clone)]
pub struct Lease {
    pub tenant: TenantId,
    pub project: ProjectId,
    /// What the project's resources are indexed as.
    pub fhir_version: SupportedFHIRVersions,
    /// Every row of the project at or below this sequence has been consumed.
    pub position: i64,
    /// Names the lease: no other lease, of this cursor or another, has it.
    pub epoch: i64,
}

/// A worker as a claimant of one consumer's cursors.
#[derive(Debug, Clone)]
pub struct Leaseholder {
    /// Whose cursors: a search backend's name.
    pub consumer: &'static str,
    /// Names the worker process in `feed_cursors.owner`.
    pub owner: String,
    /// How long a claim or a renewal holds a cursor.
    pub lease_duration: Duration,
}

impl Leaseholder {
    /// A claimant of `consumer`'s cursors named for this process: host,
    /// process id and a random part, so that no two workers share a name.
    pub fn new(consumer: &'static str, lease_duration: Duration) -> Self {
        let host = std::env::var("HOSTNAME").unwrap_or_else(|_| "worker".to_string());
        Self {
            consumer,
            owner: format!("{host}-{}-{}", std::process::id(), generate_id(Some(6))),
            lease_duration,
        }
    }
}

fn pool(repo: &PGConnection) -> Result<&PgPool, FeedCursorError> {
    match repo {
        PGConnection::Pool(pool, _) => Ok(pool),
        PGConnection::Transaction(..) => Err(FeedCursorError::InTransaction),
    }
}

impl Leaseholder {
    /// Claims up to `limit` of the consumer's free cursors that have rows to
    /// read up to `safe_sequence`, in one statement. None claimed means none
    /// has work that another worker is not already doing.
    ///
    /// # Errors
    ///
    /// Fails if the statement fails.
    pub async fn claim(
        &self,
        repo: &PGConnection,
        safe_sequence: i64,
        limit: i64,
    ) -> Result<Vec<Lease>, OperationOutcomeError> {
        // The cursors that are free (never leased, released, or their lease
        // lapsed) and have a row above their position at or below the
        // watermark, the ones claimed longest ago first, so that a project
        // with constant work cannot keep the others waiting. The row lock
        // makes the claim exclusive: a cursor another claim is taking is
        // skipped, and one it has just taken is checked again as it now
        // stands and no longer free.
        let leases = sqlx::query_as::<_, Lease>(
            r"
                WITH free AS (
                    SELECT c.tenant, c.project, p.fhir_version
                    FROM feed_cursors c
                    JOIN projects p ON p.tenant = c.tenant AND p.id = c.project
                    WHERE c.consumer = $1
                      AND (c.owner IS NULL OR c.lease_expires_at < now())
                      AND EXISTS (
                          SELECT 1 FROM resources r
                          WHERE r.tenant = c.tenant AND r.project = c.project
                            AND r.sequence > c.position AND r.sequence <= $4)
                    ORDER BY c.epoch
                    LIMIT $5
                    FOR NO KEY UPDATE OF c SKIP LOCKED
                )
                UPDATE feed_cursors c
                SET owner = $2,
                    lease_expires_at = now() + make_interval(secs => $3),
                    epoch = nextval('feed_cursors_epoch_seq')
                FROM free
                WHERE c.tenant = free.tenant AND c.project = free.project AND c.consumer = $1
                RETURNING c.tenant, c.project, free.fhir_version, c.position, c.epoch
            ",
        )
        .bind(self.consumer)
        .bind(&self.owner)
        .bind(self.lease_duration.as_secs_f64())
        .bind(safe_sequence)
        .bind(limit)
        .fetch_all(pool(repo)?)
        .await
        .map_err(FeedCursorError::from)?;
        Ok(leases)
    }

    /// Extends the leases of `held` (tenant, project, epoch) to a whole lease
    /// from now, lapsed or not, and returns the epochs of those extended.
    /// One that is missing is lost: another worker has claimed its cursor.
    ///
    /// # Errors
    ///
    /// Fails if the statement fails.
    pub async fn renew(
        &self,
        repo: &PGConnection,
        held: &[(TenantId, ProjectId, i64)],
    ) -> Result<Vec<i64>, OperationOutcomeError> {
        let tenants: Vec<&str> = held.iter().map(|(tenant, ..)| tenant.as_ref()).collect();
        let projects: Vec<&str> = held
            .iter()
            .map(|(_, project, _)| project.as_ref())
            .collect();
        let epochs: Vec<i64> = held.iter().map(|(.., epoch)| *epoch).collect();
        let renewed = sqlx::query_scalar::<_, i64>(
            r"
                UPDATE feed_cursors c
                SET lease_expires_at = now() + make_interval(secs => $3)
                FROM unnest($4::text[], $5::text[], $6::bigint[]) AS held (tenant, project, epoch)
                WHERE c.tenant = held.tenant AND c.project = held.project AND c.consumer = $1
                  AND c.owner = $2 AND c.epoch = held.epoch
                RETURNING c.epoch
            ",
        )
        .bind(self.consumer)
        .bind(&self.owner)
        .bind(self.lease_duration.as_secs_f64())
        .bind(tenants)
        .bind(projects)
        .bind(epochs)
        .fetch_all(pool(repo)?)
        .await
        .map_err(FeedCursorError::from)?;
        Ok(renewed)
    }

    /// Ends `lease` without moving its cursor, if it still holds it, so the
    /// cursor can be claimed again at once.
    ///
    /// # Errors
    ///
    /// Fails if the statement fails.
    pub async fn release(
        &self,
        repo: &PGConnection,
        lease: &Lease,
    ) -> Result<(), OperationOutcomeError> {
        sqlx::query(
            r"
                UPDATE feed_cursors SET owner = NULL, lease_expires_at = NULL
                WHERE tenant = $1 AND project = $2 AND consumer = $3 AND owner = $4 AND epoch = $5
            ",
        )
        .bind(lease.tenant.as_ref())
        .bind(lease.project.as_ref())
        .bind(self.consumer)
        .bind(&self.owner)
        .bind(lease.epoch)
        .execute(pool(repo)?)
        .await
        .map_err(FeedCursorError::from)?;
        Ok(())
    }

    /// Moves the cursor of `lease` to `position` and parks `failures`, all
    /// or nothing, and keeps the lease. Returns `false`, having changed
    /// nothing, if the lease no longer holds the cursor: its rows belong to
    /// whoever claimed the cursor since.
    ///
    /// # Errors
    ///
    /// Fails if a statement fails; the cursor has then not moved.
    pub async fn advance(
        &self,
        repo: &PGConnection,
        lease: &Lease,
        position: i64,
        failures: &[FailedIndexRecord],
    ) -> Result<bool, OperationOutcomeError> {
        self.move_cursor(
            r"
                UPDATE feed_cursors SET position = $6
                WHERE tenant = $1 AND project = $2 AND consumer = $3 AND owner = $4 AND epoch = $5
            ",
            repo,
            lease,
            position,
            failures,
        )
        .await
    }

    /// [`advance`](Self::advance), and ends the lease in the same statement.
    ///
    /// # Errors
    ///
    /// Fails if a statement fails; the cursor has then not moved, and the
    /// lease has not ended.
    pub async fn acknowledge(
        &self,
        repo: &PGConnection,
        lease: &Lease,
        position: i64,
        failures: &[FailedIndexRecord],
    ) -> Result<bool, OperationOutcomeError> {
        self.move_cursor(
            r"
                UPDATE feed_cursors SET position = $6, owner = NULL, lease_expires_at = NULL
                WHERE tenant = $1 AND project = $2 AND consumer = $3 AND owner = $4 AND epoch = $5
            ",
            repo,
            lease,
            position,
            failures,
        )
        .await
    }

    /// Runs `statement`, [`advance`](Self::advance)'s or
    /// [`acknowledge`](Self::acknowledge)'s, and parks `failures` if it
    /// moved the cursor.
    async fn move_cursor(
        &self,
        statement: &'static str,
        repo: &PGConnection,
        lease: &Lease,
        position: i64,
        failures: &[FailedIndexRecord],
    ) -> Result<bool, OperationOutcomeError> {
        let pool = pool(repo)?;
        let move_cursor = sqlx::query(statement)
            .bind(lease.tenant.as_ref())
            .bind(lease.project.as_ref())
            .bind(self.consumer)
            .bind(&self.owner)
            .bind(lease.epoch)
            .bind(position);

        if failures.is_empty() {
            let moved = move_cursor
                .execute(pool)
                .await
                .map_err(FeedCursorError::from)?;
            return Ok(moved.rows_affected() == 1);
        }

        // Dropped, and so rolled back, unless it commits.
        let tx = repo.transaction(false).await?;
        let PGConnection::Transaction(connection, ..) = &tx else {
            return Err(FeedCursorError::InTransaction.into());
        };
        let moved = move_cursor
            .execute(&mut **connection.lock().await)
            .await
            .map_err(FeedCursorError::from)?
            .rows_affected()
            == 1;
        if moved {
            tx.record_failures(failures).await?;
            tx.commit().await?;
        }
        Ok(moved)
    }
}
