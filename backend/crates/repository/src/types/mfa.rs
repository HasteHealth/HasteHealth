use crate::types::scope::UserId;
use haste_jwt::TenantId;
use sqlx::types::time::OffsetDateTime;

#[derive(sqlx::FromRow, Clone)]
pub struct UserMFACredential {
    pub id: Option<String>,
    pub tenant: TenantId,
    pub user_id: String,
    pub credential_type: String,
    /// The secret as a credential held it before secrets were stored in
    /// `tenant_secret`: encrypted with the key `key_id` names. `None` for a
    /// credential created since, like `secret_nonce` and `key_id`.
    pub secret_ciphertext: Option<Vec<u8>>,
    pub secret_nonce: Option<Vec<u8>>,
    pub key_id: Option<String>,
    pub totp_algorithm: String,
    pub totp_digits: i16,
    pub totp_period: i16,
    pub totp_skew: i16,
    pub is_active: bool,

    pub created_at: OffsetDateTime,
    // pub activated_at: Option<OffsetDateTime>,
}

pub struct UserMFASearchClaims {
    pub tenant: TenantId,
    pub user_id: UserId,
    pub is_active: Option<bool>,
}

#[derive(Clone)]
pub enum MFACredentialType {
    TOTP,
}

impl From<MFACredentialType> for &str {
    fn from(credential_type: MFACredentialType) -> Self {
        match credential_type {
            MFACredentialType::TOTP => "totp",
        }
    }
}

/// A new credential. Its secret is not part of it: that is stored in
/// `tenant_secret`, as the `mfa_totp` secret of the id the credential gets.
#[derive(Clone)]
pub struct UserMFACredentialCreate {
    pub user_id: UserId,
    pub credential_type: MFACredentialType,
    pub totp_algorithm: Option<String>,
    pub totp_digits: Option<i16>,
    pub totp_period: Option<i16>,
    pub totp_skew: Option<i16>,
}

// Update model right now is just about activation and deactivation of the MFA credential.
// If we need to update other fields in the future, we can add them here.
pub struct UserMFACredentialUpdate {
    pub id: String,
    pub user_id: UserId,
    pub activated_at: Option<OffsetDateTime>,
    pub is_active: bool,
}

pub struct MFAId(pub String);

pub struct MFAKey(UserId, MFAId);
impl MFAKey {
    #[must_use]
    pub fn new(user_id: UserId, mfa_id: String) -> Self {
        MFAKey(user_id, MFAId(mfa_id))
    }
    #[must_use]
    pub fn user_id(&self) -> &UserId {
        &self.0
    }

    #[must_use]
    pub fn mfa_id(&self) -> &MFAId {
        &self.1
    }
}
