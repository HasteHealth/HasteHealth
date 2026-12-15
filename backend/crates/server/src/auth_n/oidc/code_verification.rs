use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use haste_fhir_model::shared::generated::resources::ClientApplication;
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{
    Repository,
    admin::ProjectModelAdmin,
    types::authorization_code::{
        AuthorizationCode, AuthorizationCodeKind, AuthorizationCodeSearchClaims,
        PKCECodeChallengeMethod,
    },
    utilities::generate_id,
};
use sha2::{Digest, Sha256};

pub fn generate_code_verifier() -> String {
    // Generate a random code verifier between 43 and 128 characters.

    generate_id(Some(100))
}

/// RFC 7636 §4.2: `BASE64URL-ENCODE(SHA256(ASCII(code_verifier)))`, without
/// padding.
pub fn generate_code_challenge(
    code_verifier: &str,
    method: &PKCECodeChallengeMethod,
) -> Result<String, OperationOutcomeError> {
    match method {
        PKCECodeChallengeMethod::S256 => {
            let mut hasher = Sha256::new();
            hasher.update(code_verifier.as_bytes());

            Ok(URL_SAFE_NO_PAD.encode(hasher.finalize()))
        }
    }
}

pub fn verify_code_verifier(
    pkce_code_challenge: &Option<String>,
    pkce_code_challenge_method: &Option<PKCECodeChallengeMethod>,
    code_verifier: &str,
) -> Result<(), OperationOutcomeError> {
    match pkce_code_challenge_method {
        Some(method) => {
            let computed_challenge = generate_code_challenge(code_verifier, method)?;

            if Some(computed_challenge) != *pkce_code_challenge {
                return Err(OperationOutcomeError::error(
                    IssueType::invalid(),
                    "PKCE code verifier does not match the code challenge.".to_string(),
                ));
            }

            Ok(())
        }

        _ => Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "PKCE code challenge method not supported.".to_string(),
        )),
    }
}

pub async fn retrieve_and_verify_code<Repo: Repository>(
    repo: &Repo,
    tenant: &TenantId,
    project: &ProjectId,
    client: &ClientApplication,
    kind: AuthorizationCodeKind,
    code: &str,
    redirect_uri: Option<&str>,
    code_verifier: Option<&str>,
) -> Result<AuthorizationCode, OperationOutcomeError> {
    let mut code: Vec<AuthorizationCode> = ProjectModelAdmin::search(
        repo,
        tenant,
        project,
        &AuthorizationCodeSearchClaims {
            client_id: client.id.clone(),
            code: Some(code.to_string()),
            kind: Some(kind),
            user_id: None,
            user_agent: None,
            is_expired: None,
        },
    )
    .await?;

    if let Some(code) = code.pop() {
        if code.project.as_ref() != Some(project) {
            return Err(OperationOutcomeError::fatal(
                IssueType::invalid(),
                "Code does not belong to the specified project.".to_string(),
            ));
        }

        if code.tenant != *tenant {
            return Err(OperationOutcomeError::fatal(
                IssueType::invalid(),
                "Code does not belong to the specified tenant.".to_string(),
            ));
        }

        if code.is_expired.unwrap_or(true) {
            return Err(OperationOutcomeError::fatal(
                IssueType::security(),
                "Code has expired.".to_string(),
            ));
        }

        match code_verifier {
            Some(code_verifier) => {
                if verify_code_verifier(
                    &code.pkce_code_challenge,
                    &code.pkce_code_challenge_method,
                    code_verifier,
                )
                .is_err()
                {
                    return Err(OperationOutcomeError::fatal(
                        IssueType::invalid(),
                        "Failed to verify PKCE code verifier.".to_string(),
                    ));
                }
            }
            // RFC 7636 §4.6: a code issued to a request that carried a
            // code_challenge can only be redeemed with its verifier. Leaving
            // the verifier out must not skip the check.
            None if code.pkce_code_challenge.is_some() => {
                return Err(OperationOutcomeError::fatal(
                    IssueType::invalid(),
                    "code_verifier is required: the authorization request used PKCE.".to_string(),
                ));
            }
            None => {}
        }

        if code.client_id.as_deref() != client.id.as_deref() {
            return Err(OperationOutcomeError::fatal(
                IssueType::invalid(),
                "Invalid authorization code.".to_string(),
            ));
        }

        if code.redirect_uri.as_deref() != redirect_uri {
            return Err(OperationOutcomeError::fatal(
                IssueType::invalid(),
                "Redirect URI does not match the one used to create the authorization code."
                    .to_string(),
            ));
        }

        Ok(code)
    } else {
        Err(OperationOutcomeError::fatal(
            IssueType::invalid(),
            "Authorization code not found.".to_string(),
        ))
    }
}
