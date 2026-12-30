use crate::pg::{PGConnection, StoreError};
use haste_fhir_operation_error::OperationOutcomeError;
use sqlx::{Postgres, Transaction};
use std::sync::Arc;
use tokio::sync::Mutex;

/// Begins a transaction that registers with the sequence guard, and may stay
/// open for a minute. While it is open, readers of the sequence stop at where
/// it registered, in every project: Postgres ends one that is open longer,
/// with its connection, and none of its writes are stored.
pub const BEGIN_REGISTERED: &str = "BEGIN; \
     SET LOCAL transaction_timeout = '60s'; \
     SELECT register_sequence_transaction('resources_sequence_seq')";

pub async fn create_transaction(
    connection: &PGConnection,
    is_updating_sequence: bool,
) -> Result<Arc<Mutex<Transaction<'static, Postgres>>>, OperationOutcomeError> {
    match connection {
        PGConnection::Pool(pool, _cache) => {
            let tx: Transaction<'_, Postgres> = if is_updating_sequence {
                pool.begin_with(BEGIN_REGISTERED)
                    .await
                    .map_err(StoreError::from)?
            } else {
                // Sequence consumers read the watermark (`max_safe_seq`) and
                // the rows in separate statements and rely on the second one
                // taking its snapshot after the first's lock scan, which only
                // READ COMMITTED's per-statement snapshots guarantee. Pin it so
                // a non-default `default_transaction_isolation` cannot turn
                // that into silently skipped rows.
                pool.begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                    .await
                    .map_err(StoreError::from)?
            };

            Ok(Arc::new(Mutex::new(tx)))
        }
        PGConnection::Transaction(tx, _, _) => Ok(tx.clone()), // Transaction doesn't live long enough so cannot create.
    }
}

pub async fn commit_transaction(
    tx: Arc<Mutex<Transaction<'static, Postgres>>>,
) -> Result<(), OperationOutcomeError> {
    let conn = Mutex::into_inner(Arc::try_unwrap(tx).map_err(|e| {
        println!("Error during commit: {e:?}");
        StoreError::FailedCommitTransaction
    })?);

    // Handle PgConnection connection
    conn.commit()
        .await
        .map_err(StoreError::from)
        .map_err(OperationOutcomeError::from)
}

#[allow(dead_code)]
pub async fn rollback_transaction(
    tx: Arc<Mutex<Transaction<'static, Postgres>>>,
) -> Result<(), OperationOutcomeError> {
    let conn = Mutex::into_inner(Arc::try_unwrap(tx).map_err(|e| {
        println!("Error during rollback: {e:?}");
        StoreError::FailedCommitTransaction
    })?);

    // Handle PgConnection connection
    conn.rollback()
        .await
        .map_err(StoreError::from)
        .map_err(OperationOutcomeError::from)
}
