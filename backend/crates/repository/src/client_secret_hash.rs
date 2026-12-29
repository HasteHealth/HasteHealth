//! Storage for the hashes of client secrets.
//!
//! The server never reads a client secret back: it checks the secret a client
//! presents against a hash. This module stores and returns that hash, an
//! Argon2id hash in the PHC string format, which carries its salt and its
//! parameters. It does not hash, and never sees a secret itself.
//!
//! A hash is found by its tenant, its project and the id of the
//! `ClientApplication` it belongs to, and a client has at most one.
//!
//! See the `20261215120000_client_secret_hash` migration.

use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use sqlx::types::time::OffsetDateTime;

/// The hash of a client's secret, as stored.
#[derive(sqlx::FromRow, Clone, Debug, PartialEq, Eq)]
pub struct ClientSecretHash {
    /// The Argon2id hash in the PHC string format.
    pub hash: String,
    /// When the secret was last set.
    pub set_at: OffsetDateTime,
}

pub trait ClientSecretHashProvider {
    /// Stores `hash` as the hash of the secret of client `client_id`, set at
    /// `set_at`, in place of the one it has. `set_at` is kept to the
    /// microsecond: the caller writes the same time into the client's
    /// `secret-set-at` marker, and a hash counts only for the client whose
    /// marker matches it.
    ///
    /// Fails when `hash` is not an Argon2id hash, or when the tenant has no
    /// such project.
    fn put_client_secret_hash(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        client_id: &str,
        hash: &str,
        set_at: OffsetDateTime,
    ) -> impl std::future::Future<Output = Result<(), OperationOutcomeError>> + Send;

    /// The hash of the secret of client `client_id`, or `None` when it has
    /// none.
    fn client_secret_hash(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        client_id: &str,
    ) -> impl std::future::Future<Output = Result<Option<ClientSecretHash>, OperationOutcomeError>> + Send;

    /// Removes the hash of the secret of client `client_id`. `false` when it
    /// had none.
    fn delete_client_secret_hash(
        &self,
        tenant: &TenantId,
        project: &ProjectId,
        client_id: &str,
    ) -> impl std::future::Future<Output = Result<bool, OperationOutcomeError>> + Send;
}
