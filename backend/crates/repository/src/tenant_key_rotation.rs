//! What a rotation of a tenant's key reads and writes.
//!
//! A rotation gives a tenant a new key version, which becomes the active
//! one, and then moves each of the tenant's secrets to it: decrypted under
//! the version it was stored with and encrypted again under the active one.
//! A retired version is kept: it still decrypts what a backup holds.
//!
//! A change of the platform key touches no secret: each tenant key is
//! unwrapped with the platform key that wrapped it and wrapped again with the
//! new one.
//!
//! This module stores what either produced. The keys and the encryption are
//! the caller's (`haste-server`'s `tenant_key_rotation` and `tenant_keys`).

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
    /// When it was wrapped by that platform key: when it was created, or
    /// when the platform key was last changed.
    pub wrapped_at: OffsetDateTime,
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

/// A stored key version with the tenant it belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedTenantKey {
    pub tenant: String,
    pub key: TenantKey,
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

    /// One page of the key versions, of every tenant and active or retired,
    /// that the platform key `wrapped_by` does not wrap.
    ///
    /// The page holds up to `limit` key versions in order of tenant and
    /// version. It starts after `after_tenant_and_version`, the tenant and
    /// version of the last key of the page before, and at the first key when
    /// `None`.
    fn tenant_keys_not_wrapped_by(
        &self,
        wrapped_by: &str,
        after_tenant_and_version: Option<(&str, i32)>,
        limit: i64,
    ) -> impl std::future::Future<Output = Result<Vec<OwnedTenantKey>, OperationOutcomeError>> + Send;

    /// Stores `wrapped_key`, wrapped by the platform key `wrapped_by`, in
    /// place of `from`: the same key of `tenant` under another platform key.
    ///
    /// `false`, and nothing stored, when the stored key is no longer `from`.
    fn rewrap_tenant_key(
        &self,
        tenant: &TenantId,
        from: &TenantKey,
        wrapped_key: &[u8],
        wrapped_by: &str,
    ) -> impl std::future::Future<Output = Result<bool, OperationOutcomeError>> + Send;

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
