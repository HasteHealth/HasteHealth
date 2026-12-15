use crate::{
    AuthorId, AuthorKind, ProjectId, SupportedFHIRVersions, TenantId, UserRole, scopes::Scopes,
};
use derivative::Derivative;
use haste_fhir_model::r4::generated::types::FHIRUrl;
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq, Hash)]
pub enum SubscriptionTier {
    #[serde(rename = "free")]
    Free,
    #[serde(rename = "professional")]
    Professional,
    #[serde(rename = "team")]
    Team,
    #[serde(rename = "unlimited")]
    Unlimited,
}

impl From<SubscriptionTier> for String {
    fn from(tier: SubscriptionTier) -> Self {
        match tier {
            SubscriptionTier::Free => "free",
            SubscriptionTier::Professional => "professional",
            SubscriptionTier::Team => "team",
            SubscriptionTier::Unlimited => "unlimited",
        }
        .to_string()
    }
}

impl TryFrom<String> for SubscriptionTier {
    type Error = OperationOutcomeError;
    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.as_str() {
            "free" => Ok(SubscriptionTier::Free),
            "professional" => Ok(SubscriptionTier::Professional),
            "team" => Ok(SubscriptionTier::Team),
            "unlimited" => Ok(SubscriptionTier::Unlimited),
            _ => Err(OperationOutcomeError::error(
                IssueType::invalid(),
                format!("Invalid subscription tier: '{value}'"),
            )),
        }
    }
}

#[derive(Derivative, Serialize, Deserialize, Clone)]
#[derivative(Debug = "transparent")]
pub struct UserTokenClaims {
    pub sub: AuthorId,
    #[derivative(Debug = "ignore")]
    pub exp: usize,
    #[derivative(Debug = "ignore")]
    pub aud: String,
    #[derivative(Debug = "ignore")]
    pub scope: Scopes,

    /// Smart on fhir claims.
    #[derivative(Debug = "ignore")]
    #[serde(rename = "fhirUser")]
    pub fhir_user: Option<FHIRUrl>,
    /// The Patient (an id in the token's project) that `patient/` scopes are
    /// bound to. Issued only when the user is that patient.
    #[serde(
        rename = "https://haste.health/patient",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[derivative(Debug = "ignore")]
    pub patient: Option<String>,
    /// The Encounter of the SMART EHR launch the token was issued for, when
    /// the token response returned one.
    #[serde(
        rename = "https://haste.health/encounter",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    #[derivative(Debug = "ignore")]
    pub encounter: Option<String>,
    /// The client the token was issued to (RFC 9068 §2.2). Tokens issued
    /// before the claim existed, and the server's own system context, have
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[derivative(Debug = "ignore")]
    pub client_id: Option<String>,

    // Haste Health claims.
    #[serde(rename = "https://haste.health/tenant")]
    #[derivative(Debug = "ignore")]
    pub tenant: TenantId,
    #[serde(rename = "https://haste.health/subscription_tier")]
    #[derivative(Debug = "ignore")]
    pub subscription_tier: SubscriptionTier,
    #[serde(rename = "https://haste.health/project")]
    #[derivative(Debug = "ignore")]
    pub project: Option<ProjectId>,
    #[serde(rename = "https://haste.health/user_role")]
    #[derivative(Debug = "ignore")]
    pub user_role: UserRole,
    #[serde(rename = "https://haste.health/user_id")]
    #[derivative(Debug = "ignore")]
    pub user_id: AuthorId,
    #[serde(rename = "https://haste.health/resource_type")]
    #[derivative(Debug = "ignore")]
    pub resource_type: AuthorKind,
    #[serde(rename = "https://haste.health/membership")]
    #[derivative(Debug = "ignore")]
    pub membership: Option<String>,
    /// The FHIR version of the project this token was issued for, so a request
    /// does not have to look the project up to know it. Required: a token
    /// without it is from before the claim existed, and is rejected rather than
    /// guessed at.
    #[serde(rename = "https://haste.health/fhir_version")]
    #[derivative(Debug = "ignore")]
    pub fhir_version: SupportedFHIRVersions,
}

/// The id token issued with an access token when `openid` is granted (`OpenID
/// Connect Core`). It tells the client that requested the sign-in who signed
/// in, so unlike the access token its audience is that client and not the FHIR
/// server. A Haste Health server using this one as an identity provider
/// verifies it on federated login.
#[derive(Serialize, Deserialize, Clone)]
pub struct IdTokenClaims {
    pub iss: String,
    pub sub: String,
    pub aud: String,
    pub exp: usize,
    pub iat: usize,
    /// Issued with the `email` scope.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub email_verified: Option<bool>,
    /// Issued with the `fhirUser` scope (SMART App Launch).
    #[serde(rename = "fhirUser", default, skip_serializing_if = "Option::is_none")]
    pub fhir_user: Option<FHIRUrl>,
    // Where the user signed in, for clients that show it.
    #[serde(rename = "https://haste.health/tenant")]
    pub tenant: TenantId,
    #[serde(rename = "https://haste.health/project")]
    pub project: ProjectId,
    #[serde(rename = "https://haste.health/user_role")]
    pub user_role: UserRole,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claims() -> UserTokenClaims {
        UserTokenClaims {
            sub: AuthorId::new("user".to_string()),
            exp: 0,
            aud: "audience".to_string(),
            scope: Scopes(vec![]),
            fhir_user: None,
            patient: None,
            encounter: None,
            client_id: None,
            tenant: TenantId::new("tenant".to_string()).unwrap(),
            subscription_tier: SubscriptionTier::Free,
            project: Some(ProjectId::new("project".to_string()).unwrap()),
            user_role: UserRole::Member,
            user_id: AuthorId::new("user".to_string()),
            resource_type: AuthorKind::Membership,
            membership: Some("membership".to_string()),
            fhir_version: SupportedFHIRVersions::R4,
        }
    }

    /// The access policies a caller had are no longer issued in its token
    /// (servers look them up for each request), and tokens issued before,
    /// which still carry them, are accepted.
    #[test]
    fn access_policies_are_not_issued_and_ignored() {
        let mut token = serde_json::to_value(claims()).unwrap();
        assert!(token.get("https://haste.health/access_policies").is_none());

        token.as_object_mut().unwrap().insert(
            "https://haste.health/access_policies".to_string(),
            serde_json::json!(["1"]),
        );
        let parsed: UserTokenClaims = serde_json::from_value(token).unwrap();
        assert_eq!(parsed.membership.as_deref(), Some("membership"));
    }
}
