//! A consumer's place in each project's rows of `resources` (`feed_cursors`),
//! and the lease a worker holds on a cursor while it reads from there.
//!
//! A lease is the cursor's `owner` and `epoch` until `lease_expires_at`, by
//! the database's clock. Every claim sets a new epoch, so once another worker
//! has claimed a cursor whose lease lapsed, the old lease renews, releases
//! and moves nothing. Each function is one statement, except a move of the
//! cursor that parks failures, which is one short transaction.
//!
//! A project has one cursor for a consumer, of the whole project. Once
//! [split], it also has one for each of its [slots](SLOTS): a slot's cursor
//! is leased and moved as a project's is, by whichever worker claims it, so
//! a split project is read by as many workers at once as it has slots. The
//! whole project's cursor is not used while the project is split: it is
//! marked, never claimed and does not move, until a [merge] makes it the
//! project's one cursor again.
//!
//! A project is split by `admin index split`, or by the run that finds it
//! far behind ([`Leaseholder::acknowledge_and_split`]). One that a run split is
//! merged once it is quiet ([`merge_quiet`]); one that the command split,
//! by `admin index merge` alone.

use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{
    failed_indexing::{FailedIndexRecord, FailedIndexingProvider},
    fhir::FHIRRepository,
    pg::PGConnection,
    sequence::SLOTS,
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
    /// The slot of the project the cursor is of, or -1 if it is of the whole
    /// project: see [`Lease::slot`].
    pub slot: i16,
    /// What the project's resources are indexed as.
    pub fhir_version: SupportedFHIRVersions,
    /// Every row the cursor is of at or below this sequence has been
    /// consumed. A slot's may be above the slot's last row: at a watermark
    /// its run read up to.
    pub position: i64,
    /// Names the lease: no other lease, of this cursor or another, has it.
    pub epoch: i64,
}

impl Lease {
    /// Which of the project's rows the cursor is of: one slot's, or every
    /// row (`None`) for a project that is not split.
    #[must_use]
    pub const fn slot(&self) -> Option<i16> {
        if self.slot < 0 { None } else { Some(self.slot) }
    }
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

/// Splits `consumer`'s cursor of the project into one for each of its
/// [`SLOTS`], so that as many workers read the project at once: every slot
/// gets a cursor at the position the project's stood at. The project's own
/// cursor is kept, marked as split, and is not used until a [`merge`]: no
/// claim takes it and its position stays where it stood. False, and nothing
/// changes, if the project has no cursor for the consumer (there is no such
/// project) or is split already.
///
/// The project's lease ends here, whoever holds it, as it would had it
/// lapsed: its holder moves the cursor no further and stops at its next
/// renewal. The slots are read again from the position, so a row the holder
/// had written above it, or is still writing, is written again, which a
/// consumer's store takes: it refuses a version older than the one it holds.
///
/// # Errors
///
/// Fails if the statement fails.
pub async fn split(
    repo: &PGConnection,
    consumer: &str,
    tenant: &TenantId,
    project: &ProjectId,
) -> Result<bool, OperationOutcomeError> {
    let slots = sqlx::query(
        r"
            WITH whole AS (
                UPDATE feed_cursors
                SET split = TRUE, merges_when_quiet = FALSE, owner = NULL, lease_expires_at = NULL,
                    epoch = nextval('feed_cursors_epoch_seq')
                WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot = -1 AND NOT split
                RETURNING position
            )
            INSERT INTO feed_cursors (tenant, project, consumer, slot, position)
            SELECT $1, $2, $3, slot, whole.position
            FROM whole, generate_series(0, $4 - 1) AS slot
        ",
    )
    .bind(tenant.as_ref())
    .bind(project.as_ref())
    .bind(consumer)
    .bind(i32::from(SLOTS))
    .execute(pool(repo)?)
    .await
    .map_err(FeedCursorError::from)?;
    Ok(slots.rows_affected() > 0)
}

/// Merges the slots of `consumer`'s cursor of the project back into the one
/// cursor: the project's own takes the lowest position of its slots' and
/// can be claimed again, and the slots' are removed, which ends their
/// leases as [`split`] ends the project's. The rows above that position
/// that a slot had passed are read again. False, and nothing changes, if
/// the project is not split.
///
/// # Errors
///
/// Fails if the statement fails.
pub async fn merge(
    repo: &PGConnection,
    consumer: &str,
    tenant: &TenantId,
    project: &ProjectId,
) -> Result<bool, OperationOutcomeError> {
    let merged = sqlx::query(
        r"
            WITH slots AS (
                DELETE FROM feed_cursors
                WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot >= 0
                RETURNING position
            )
            UPDATE feed_cursors
            SET split = FALSE, merges_when_quiet = FALSE,
                position = (SELECT min(position) FROM slots),
                epoch = nextval('feed_cursors_epoch_seq')
            WHERE tenant = $1 AND project = $2 AND consumer = $3 AND slot = -1 AND split
        ",
    )
    .bind(tenant.as_ref())
    .bind(project.as_ref())
    .bind(consumer)
    .execute(pool(repo)?)
    .await
    .map_err(FeedCursorError::from)?;
    Ok(merged.rows_affected() > 0)
}

/// [Merges](merge) each of `consumer`'s projects that a run split
/// ([`Leaseholder::acknowledge_and_split`]) and that is quiet, and returns
/// them. A project is quiet when:
///
/// - no slot of it is leased, and none has been claimed for `quiet_for`.
///   A write to a split project has every idle slot of it claimed, so
///   nothing was written to it for as long either. A project that is
///   written to in bursts then stays split between them;
/// - it has no row above the lowest position of its slots, so the merge has
///   no row read again, and a project left behind while no worker ran stays
///   split.
///
/// The time is the cursors' own (`updated_at`, which a trigger sets on every
/// change), not a resource's: `resources.created_at` is the resource's
/// `meta.lastUpdated`.
///
/// One statement, which any number of workers may send at once: a project
/// another is merging is skipped. A row written to a project as it is
/// merged is above the position its cursor takes, and is read from there. A
/// slot claimed for such a row as its project is merged loses its lease, as
/// in any [merge].
///
/// # Errors
///
/// Fails if the statement fails.
pub async fn merge_quiet(
    repo: &PGConnection,
    consumer: &str,
    quiet_for: Duration,
) -> Result<Vec<(TenantId, ProjectId)>, OperationOutcomeError> {
    // Whether a row is above the slots is asked as the first row in the
    // order of `resources_project_sequence_idx`, as the claim asks it: asked
    // as any row that matches, the planner may read every row of a project
    // that has none.
    let merged = sqlx::query_as::<_, (TenantId, ProjectId)>(
        r"
            WITH quiet AS (
                SELECT c.tenant, c.project
                FROM feed_cursors c
                WHERE c.consumer = $1 AND c.slot = -1 AND c.split AND c.merges_when_quiet
                  AND NOT EXISTS (
                      SELECT 1 FROM feed_cursors s
                      WHERE s.tenant = c.tenant AND s.project = c.project
                        AND s.consumer = c.consumer AND s.slot >= 0
                        AND ((s.owner IS NOT NULL AND s.lease_expires_at >= now())
                          OR s.updated_at > now() - make_interval(secs => $2)))
                  AND NOT EXISTS (
                      SELECT 1 FROM (
                          SELECT r.sequence FROM resources r
                          WHERE r.tenant = c.tenant AND r.project = c.project
                            AND r.sequence > (
                                SELECT min(s.position) FROM feed_cursors s
                                WHERE s.tenant = c.tenant AND s.project = c.project
                                  AND s.consumer = c.consumer AND s.slot >= 0)
                          ORDER BY r.sequence
                          LIMIT 1) next)
                FOR NO KEY UPDATE OF c SKIP LOCKED
            ), slots AS (
                DELETE FROM feed_cursors s
                USING quiet
                WHERE s.tenant = quiet.tenant AND s.project = quiet.project
                  AND s.consumer = $1 AND s.slot >= 0
                RETURNING s.tenant, s.project, s.position
            )
            UPDATE feed_cursors c
            SET split = FALSE, merges_when_quiet = FALSE, position = lowest.position,
                epoch = nextval('feed_cursors_epoch_seq')
            FROM (
                SELECT tenant, project, min(position) AS position
                FROM slots
                GROUP BY tenant, project) lowest
            WHERE c.tenant = lowest.tenant AND c.project = lowest.project
              AND c.consumer = $1 AND c.slot = -1
            RETURNING c.tenant, c.project
        ",
    )
    .bind(consumer)
    .bind(quiet_for.as_secs_f64())
    .fetch_all(pool(repo)?)
    .await
    .map_err(FeedCursorError::from)?;
    Ok(merged)
}

/// Whether the project has `rows` rows or more above `position` at or below
/// `watermark`: whether a run that has read up to `position` is that far
/// behind. It reads `rows` entries of an index at most, and none of the
/// rows.
///
/// # Errors
///
/// Fails if the statement fails.
pub async fn is_behind_by(
    repo: &PGConnection,
    tenant: &TenantId,
    project: &ProjectId,
    position: i64,
    watermark: i64,
    rows: u64,
) -> Result<bool, OperationOutcomeError> {
    // Whether there is a `rows`th row, in the order of
    // `resources_project_sequence_idx`, which is the index it is read from.
    let behind = sqlx::query_scalar::<_, bool>(
        r"
            SELECT EXISTS (
                SELECT 1 FROM resources r
                WHERE r.tenant = $1 AND r.project = $2 AND r.sequence > $3 AND r.sequence <= $4
                ORDER BY r.sequence
                OFFSET $5 LIMIT 1)
        ",
    )
    .bind(tenant.as_ref())
    .bind(project.as_ref())
    .bind(position)
    .bind(watermark)
    .bind(i64::try_from(rows.max(1) - 1).unwrap_or(i64::MAX))
    .fetch_one(pool(repo)?)
    .await
    .map_err(FeedCursorError::from)?;
    Ok(behind)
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
        //
        // The cursor of a project that is split is never claimed: its
        // slots' cursors are. A slot's cursor is asked the same as a
        // project's: whether the project has a row above it, of any slot.
        // Asked of the slot's own rows, the planner answers through an
        // index that does not hold the slot and reads every row of the
        // project (400 ms a claim for a project of 200,000 rows). So a
        // slot's run leaves its cursor at the watermark it read up to, not
        // at the slot's last row, and the cursor is claimed again when the
        // project is next written to, to find whether the row is its
        // slot's.
        //
        // The statement reads every free cursor, and a split project has
        // 16, so it is written to have one plan:
        //
        // - Whether a cursor has a row is asked as its project's first row
        //   above the position, which is one entry of
        //   `resources_project_sequence_idx`. Asked as any row between the
        //   position and the watermark, the planner may read every row of a
        //   project that has none there through another index:
        //   `resources_slot_sequence_idx` on a database it has no
        //   statistics of yet.
        // - The project's FHIR version is joined to the cursors claimed,
        //   not to the free ones: joined before the limit, the planner may
        //   walk every project to find the cursors. A cursor always has its
        //   project.
        let leases = sqlx::query_as::<_, Lease>(
            r"
                WITH free AS (
                    SELECT c.tenant, c.project, c.slot
                    FROM feed_cursors c
                    WHERE c.consumer = $1
                      AND NOT c.split
                      AND (c.owner IS NULL OR c.lease_expires_at < now())
                      AND EXISTS (
                          SELECT 1 FROM (
                              SELECT r.sequence FROM resources r
                              WHERE r.tenant = c.tenant AND r.project = c.project
                                AND r.sequence > c.position
                              ORDER BY r.sequence
                              LIMIT 1) next
                          WHERE next.sequence <= $4)
                    ORDER BY c.epoch
                    LIMIT $5
                    FOR NO KEY UPDATE SKIP LOCKED
                )
                UPDATE feed_cursors c
                SET owner = $2,
                    lease_expires_at = now() + make_interval(secs => $3),
                    epoch = nextval('feed_cursors_epoch_seq')
                FROM free
                JOIN projects p ON p.tenant = free.tenant AND p.id = free.project
                WHERE c.tenant = free.tenant AND c.project = free.project AND c.consumer = $1
                  AND c.slot = free.slot
                RETURNING c.tenant, c.project, c.slot, p.fhir_version, c.position, c.epoch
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
        // A lease that is held is named by its owner and epoch, here and
        // where it is released or its cursor is moved. No two leases share
        // an epoch, so these statements need no slot: the project and
        // consumer only lead them to the cursor's row.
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
            None,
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
            None,
        )
        .await
    }

    /// [`acknowledge`](Self::acknowledge), and [splits](split) the project
    /// in the same statement: its cursor is moved to `position`, where each
    /// of its slots' cursors starts, so no row is read again. The project
    /// is marked as one to merge once it is quiet ([`merge_quiet`]).
    ///
    /// `lease` is of a project's own cursor.
    ///
    /// # Errors
    ///
    /// Fails if a statement fails; the cursor has then not moved, the
    /// project is not split, and the lease has not ended.
    pub async fn acknowledge_and_split(
        &self,
        repo: &PGConnection,
        lease: &Lease,
        position: i64,
        failures: &[FailedIndexRecord],
    ) -> Result<bool, OperationOutcomeError> {
        self.move_cursor(
            r"
                WITH whole AS (
                    UPDATE feed_cursors
                    SET position = $6, split = TRUE, merges_when_quiet = TRUE,
                        owner = NULL, lease_expires_at = NULL,
                        epoch = nextval('feed_cursors_epoch_seq')
                    WHERE tenant = $1 AND project = $2 AND consumer = $3 AND owner = $4 AND epoch = $5
                      AND slot = -1
                    RETURNING position
                )
                INSERT INTO feed_cursors (tenant, project, consumer, slot, position)
                SELECT $1, $2, $3, slot, whole.position
                FROM whole, generate_series(0, $7 - 1) AS slot
            ",
            repo,
            lease,
            position,
            failures,
            Some(SLOTS),
        )
        .await
    }

    /// Runs `statement`, which moves the cursor of `lease` to `position`
    /// if the lease still holds it, and parks `failures` if it did. With
    /// `slots`, the statement also creates the cursors of that many slots.
    async fn move_cursor(
        &self,
        statement: &'static str,
        repo: &PGConnection,
        lease: &Lease,
        position: i64,
        failures: &[FailedIndexRecord],
        slots: Option<i16>,
    ) -> Result<bool, OperationOutcomeError> {
        let pool = pool(repo)?;
        let mut move_cursor = sqlx::query(statement)
            .bind(lease.tenant.as_ref())
            .bind(lease.project.as_ref())
            .bind(self.consumer)
            .bind(&self.owner)
            .bind(lease.epoch)
            .bind(position);
        if let Some(slots) = slots {
            move_cursor = move_cursor.bind(i32::from(slots));
        }

        // One row, or one for each slot's cursor.
        if failures.is_empty() {
            let moved = move_cursor
                .execute(pool)
                .await
                .map_err(FeedCursorError::from)?;
            return Ok(moved.rows_affected() > 0);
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
            > 0;
        if moved {
            tx.record_failures(failures).await?;
            tx.commit().await?;
        }
        Ok(moved)
    }
}
