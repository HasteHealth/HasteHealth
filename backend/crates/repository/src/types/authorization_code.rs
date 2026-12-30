use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::{OperationOutcomeError, derive::OperationOutcomeError};
use haste_jwt::{ProjectId, TenantId};
use sqlx::types::{Json, time::OffsetDateTime};
use std::time::Duration;

#[derive(Clone, Debug, PartialEq, PartialOrd, sqlx::Type, serde::Deserialize, serde::Serialize)]
#[sqlx(type_name = "code_kind", rename_all = "lowercase")] // only for PostgreSQL to match a type definition
pub enum AuthorizationCodeKind {
    #[sqlx(rename = "password_reset")]
    PasswordReset,
    #[sqlx(rename = "oauth2_code_grant")]
    OAuth2CodeGrant,
    #[sqlx(rename = "refresh_token")]
    RefreshToken,
    /// An emailed link to accept or decline an invitation.
    #[sqlx(rename = "invitation")]
    Invitation,
    /// A SMART EHR launch: the opaque `launch` value an app is started with,
    /// standing for the patient (and encounter) it is launched for.
    #[sqlx(rename = "smart_launch")]
    SmartLaunch,
}

#[derive(Clone, Debug, PartialEq, PartialOrd, sqlx::Type, serde::Deserialize, serde::Serialize)]
#[sqlx(type_name = "pkce_method")] // only for PostgreSQL to match a type definition
pub enum PKCECodeChallengeMethod {
    S256,
}

impl<'a> TryFrom<&'a str> for PKCECodeChallengeMethod {
    type Error = OperationOutcomeError;

    fn try_from(value: &'a str) -> Result<Self, Self::Error> {
        match value {
            "S256" => Ok(PKCECodeChallengeMethod::S256),
            _ => Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Invalid PKCE code challenge method.".to_string(),
            )),
        }
    }
}

impl From<PKCECodeChallengeMethod> for String {
    fn from(method: PKCECodeChallengeMethod) -> Self {
        match method {
            PKCECodeChallengeMethod::S256 => "S256".to_string(),
        }
    }
}

pub struct AuthorizationCodeSearchClaims {
    pub client_id: Option<String>,
    pub code: Option<String>,
    pub kind: Option<AuthorizationCodeKind>,
    pub user_id: Option<String>,
    pub user_agent: Option<String>,
    pub is_expired: Option<bool>,
}

pub struct CreateAuthorizationCode {
    pub membership: Option<String>,
    pub expires_in: Duration,
    pub kind: AuthorizationCodeKind,
    pub user_id: String,
    pub client_id: Option<String>,
    pub pkce_code_challenge: Option<String>,
    pub pkce_code_challenge_method: Option<PKCECodeChallengeMethod>,
    pub redirect_uri: Option<String>,
    pub meta: Option<Json<serde_json::Value>>,
}

#[derive(sqlx::FromRow, Debug)]
pub struct AuthorizationCode {
    pub membership: Option<String>,
    pub tenant: TenantId,
    pub is_expired: Option<bool>,
    pub kind: AuthorizationCodeKind,
    /// The code as it was issued, in the row `create` returns and in no
    /// other: what is stored is the code's hash, so a row read back has none.
    #[sqlx(skip)]
    pub code: Option<String>,
    pub user_id: String,
    pub project: Option<ProjectId>,
    pub client_id: Option<String>,
    pub pkce_code_challenge: Option<String>,
    pub pkce_code_challenge_method: Option<PKCECodeChallengeMethod>,
    pub redirect_uri: Option<String>,
    pub meta: Option<Json<serde_json::Value>>,
    pub created_at: Option<OffsetDateTime>,
}

impl AuthorizationCode {
    /// The code of the row `create` returned, to hand to whoever it is for.
    ///
    /// # Errors
    ///
    /// When the row was read back: only its hash is stored.
    pub fn issued(self) -> Result<String, OperationOutcomeError> {
        self.code.ok_or_else(|| CodeErrors::NotIssued.into())
    }
}

#[derive(OperationOutcomeError)]
pub enum CodeErrors {
    #[error(code = "invalid", diagnostic = "Invalid duration for expires.")]
    InvalidDuration,
    #[fatal(
        code = "exception",
        diagnostic = "A stored code holds no value to issue."
    )]
    NotIssued,
}
