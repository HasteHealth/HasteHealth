//! What a rotation of a tenant's key reads and writes.
//!
//! A rotation gives a tenant a new key version, which becomes the active
//! one, and then moves each of the tenant's secrets to it: decrypted under
//! the version it was stored with and encrypted again under the active one.
//! A retired version is kept: it still decrypts what a backup holds.
//!
//! This module stores what the rotation produced. The keys and the
//! encryption are the caller's (`haste-server`'s `tenant_key_rotation`).

use crate::{tenant_key::TenantKey, tenant_secret::TenantSecret};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use sqlx::types::time::OffsetDateTime;
use std::time::Duration;

/// Whether a key version encrypts, as the `state` column stores it.
#[derive(sqlx::Type, Clone, Copy, Debug, PartialEq, Eq)]
#[sqlx(type_name = "text", rename_all = "lowercase")]
pub enum TenantKeyState {
    /// Encrypts and decrypts.
    Active,
    /// Decrypts what it encrypted.
    Retired,
}

impl TenantKeyState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            TenantKeyState::Active => "active",
            TenantKeyState::Retired => "retired",
        }
    }
}

/// One version of a tenant's key with its dates, and how many secrets are
/// encrypted under it.
#[derive(sqlx::FromRow, Clone, Debug, PartialEq, Eq)]
pub struct TenantKeyStatus {
    pub tenant: String,
    pub version: i32,
    pub state: TenantKeyState,
    /// The platform key that wraps this version.
    pub wrapped_by: String,
    pub created_at: OffsetDateTime,
    pub retired_at: Option<OffsetDateTime>,
    pub secrets: i64,
}

/// A stored secret with what finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedTenantSecret {
    /// The kind as the `kind` column stores it.
    pub kind: String,
    pub owner: String,
    /// What the store holds for it.
    pub stored: TenantSecret,
}

pub trait TenantKeyRotation {
    /// Every key version of `tenant`, or of every tenant, by tenant and
    /// version.
    fn tenant_key_status(
        &self,
        tenant: Option<&TenantId>,
    ) -> impl std::future::Future<Output = Result<Vec<TenantKeyStatus>, OperationOutcomeError>> + Send;

    /// Retires the active key of `tenant` and stores `wrapped_key` as its
    /// next version, which is the active one from then on. Both happen or
    /// neither does. Answers the new key.
    ///
    /// `None`, and nothing stored, when the tenant has no active key: a
    /// tenant gets its first key when something is encrypted for it.
    ///
    /// Refused inside a transaction, as creating the first key is.
    fn rotate_tenant_key(
        &self,
        tenant: &TenantId,
        wrapped_key: &[u8],
        wrapped_by: &str,
    ) -> impl std::future::Future<Output = Result<Option<TenantKey>, OperationOutcomeError>> + Send;

    /// How long ago a key of `tenant`, or of any tenant, was last retired.
    /// `None` when none was.
    fn since_last_retirement(
        &self,
        tenant: Option<&TenantId>,
    ) -> impl std::future::Future<Output = Result<Option<Duration>, OperationOutcomeError>> + Send;

    /// One page of the secrets of `tenant` that a retired key encrypts:
    /// every secret whose key version is not `active_version`, the version
    /// of the tenant's active key.
    ///
    /// The page holds up to `limit` secrets in order of kind and owner. It
    /// starts after `after_kind_and_owner`, the kind and owner of the last
    /// secret of the page before, and at the first secret when `None`.
    fn tenant_secrets_under_retired_keys(
        &self,
        tenant: &TenantId,
        active_version: i32,
        after_kind_and_owner: Option<(&str, &str)>,
        limit: i64,
    ) -> impl std::future::Future<Output = Result<Vec<OwnedTenantSecret>, OperationOutcomeError>> + Send;

    /// Stores `to` in place of `from`, the same secret under another key
    /// version, and leaves the time the secret was set as it is.
    ///
    /// `false`, and nothing stored, when the owner's secret is no longer
    /// `from`: it was replaced or removed meanwhile, and what replaced it is
    /// not overwritten.
    fn reencrypt_tenant_secret(
        &self,
        tenant: &TenantId,
        kind: &str,
        owner: &str,
        from: &TenantSecret,
        to: &TenantSecret,
    ) -> impl std::future::Future<Output = Result<bool, OperationOutcomeError>> + Send;
}
