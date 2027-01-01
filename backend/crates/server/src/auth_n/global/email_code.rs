//! One-time email codes for sign-up, kept in the visitor's session.
//! Nothing touches the tenant or user tables until the address is verified,
//! and a code only works in the browser that asked for it.

use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_rate_limit::{RateLimit, RateLimitError};
use haste_repository::utilities::generate_id;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    net::IpAddr,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tower_sessions::Session;

/// A code verifies an address for sign-up and signs no one in. An address is
/// sent a few codes an hour with [`MAX_ATTEMPTS`] guesses each: at eight
/// digits a day of nothing but guessing is right once in 170,000.
pub const CODE_DIGITS: usize = 8;
pub const CODE_VALID_FOR: Duration = Duration::from_secs(10 * 60);
pub const MAX_ATTEMPTS: u8 = 5;
/// How long after the email form asked for a code another can be sent
/// without the form. The form runs the bot check, a resend does not: past
/// this the visitor starts over.
const SENT_AGAIN_FOR: Duration = Duration::from_secs(30 * 60);
/// How long a verified address may still pick or create a tenant.
const VERIFIED_VALID_FOR: Duration = Duration::from_secs(10 * 60);

const PENDING_KEY: &str = "email_code_pending";
const VERIFIED_KEY: &str = "email_code_verified";

/// Which email form was used. Only sign-up's asks for a code: `Login` is
/// read from a session that was sent one before login stopped sending them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Purpose {
    Signup,
    Login,
}

/// The code a session is waiting on. Only a salted hash of it is stored. The
/// count of wrong guesses is not kept here: a session is a per-request copy, so
/// a counter in it is lost under concurrent guesses. [`check`] counts guesses
/// in the shared, serialized rate limiter instead.
#[derive(Serialize, Deserialize)]
pub struct PendingCode {
    pub email: String,
    pub purpose: Purpose,
    salt: String,
    code_hash: String,
    expires_at: u64,
    /// When the email form asked for the first code: a code sent again keeps
    /// it. A session written before this field reads as asked long ago.
    #[serde(default)]
    asked_at: u64,
}

impl PendingCode {
    /// Whether another code may be sent without the email form.
    pub fn may_be_sent_again(&self) -> bool {
        now() < self.asked_at + SENT_AGAIN_FOR.as_secs()
    }
}

/// An address whose code was entered correctly.
#[derive(Clone, Serialize, Deserialize)]
pub struct VerifiedEmail {
    pub email: String,
    pub purpose: Purpose,
    expires_at: u64,
}

pub enum CheckOutcome {
    Verified(VerifiedEmail),
    Incorrect {
        attempts_left: u8,
    },
    Expired,
    TooManyAttempts,
    /// No code was requested in this session.
    NotPending,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn session_error(what: &str) -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::exception(), format!("Session error: {what}."))
}

fn hash_code(salt: &str, code: &str) -> String {
    Sha256::digest(format!("{salt}:{code}"))
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn generate_code() -> String {
    let max = 10u32.pow(CODE_DIGITS as u32);
    format!(
        "{:0width$}",
        rand::random_range(0..max),
        width = CODE_DIGITS
    )
}

async fn store_pending(
    session: &Session,
    pending: &PendingCode,
) -> Result<(), OperationOutcomeError> {
    session
        .insert(PENDING_KEY, pending)
        .await
        .map_err(|_| session_error("failed to store the pending code"))
}

/// Stores a new code for `email`, asked for at `asked_at`, and returns it.
async fn store_new_code(
    session: &Session,
    email: &str,
    purpose: Purpose,
    asked_at: u64,
) -> Result<String, OperationOutcomeError> {
    let code = generate_code();
    let salt = generate_id(Some(16));

    store_pending(
        session,
        &PendingCode {
            email: email.to_string(),
            purpose,
            code_hash: hash_code(&salt, &code),
            salt,
            expires_at: now() + CODE_VALID_FOR.as_secs(),
            asked_at,
        },
    )
    .await?;

    Ok(code)
}

/// Starts verification for `email`, as the email form asks, and returns the
/// code to send.
pub async fn start(
    session: &Session,
    email: &str,
    purpose: Purpose,
) -> Result<String, OperationOutcomeError> {
    store_new_code(session, email, purpose, now()).await
}

/// Replaces `pending`'s code and returns the new one to send. The address
/// was asked for when `pending` was.
pub async fn start_again(
    session: &Session,
    pending: &PendingCode,
) -> Result<String, OperationOutcomeError> {
    store_new_code(session, &pending.email, pending.purpose, pending.asked_at).await
}

/// The code this session is waiting on, expired or not, so the page can still
/// offer a resend.
pub async fn pending(session: &Session) -> Result<Option<PendingCode>, OperationOutcomeError> {
    session
        .get::<PendingCode>(PENDING_KEY)
        .await
        .map_err(|_| session_error("failed to read the pending code"))
}

/// A correct code consumes the pending entry and marks the address verified.
///
/// Every guess spends one point of a shared [`MAX_ATTEMPTS`] budget before the
/// code is compared, so a code can be compared at most [`MAX_ATTEMPTS`] times
/// however many requests run at once. The budget is counted in `rate_limit`
/// with [`RateLimit::check_uncached`], which serializes concurrent spends in
/// the database; a counter kept in the session would be lost under a burst,
/// because each request holds its own copy. The key is the code's salted hash,
/// so a fresh code (a resend) starts over, and the key is never guessable or
/// shared between addresses.
///
/// A wrong code is said in the log, with the hash of its address and the
/// client's `ip`, so that guessing kept up over many codes can be seen.
pub async fn check(
    session: &Session,
    rate_limit: &dyn RateLimit,
    submitted: &str,
    ip: Option<IpAddr>,
) -> Result<CheckOutcome, OperationOutcomeError> {
    let Some(pending) = pending(session).await? else {
        return Ok(CheckOutcome::NotPending);
    };

    if now() >= pending.expires_at {
        return Ok(CheckOutcome::Expired);
    }

    let attempt_key = format!("email_code_attempt:{}", pending.code_hash);
    let spent = match rate_limit
        .check_uncached(
            &attempt_key,
            MAX_ATTEMPTS as i32,
            1,
            CODE_VALID_FOR.as_secs() as i32,
        )
        .await
    {
        Ok(spent) => spent,
        Err(RateLimitError::Exceeded { .. }) => return Ok(CheckOutcome::TooManyAttempts),
        Err(RateLimitError::Error(error)) => {
            tracing::error!(error, "email code attempt limit check failed");
            return Err(session_error("failed to check the attempt limit"));
        }
    };

    if hash_code(&pending.salt, submitted.trim()) != pending.code_hash {
        let address = hash_code("", &pending.email.to_lowercase());
        tracing::warn!(address, ?ip, "wrong email code");
        return Ok(match MAX_ATTEMPTS as i32 - spent {
            left if left <= 0 => CheckOutcome::TooManyAttempts,
            left => CheckOutcome::Incorrect {
                attempts_left: left as u8,
            },
        });
    }

    session
        .remove::<PendingCode>(PENDING_KEY)
        .await
        .map_err(|_| session_error("failed to clear the pending code"))?;

    let verified = VerifiedEmail {
        email: pending.email,
        purpose: pending.purpose,
        expires_at: now() + VERIFIED_VALID_FOR.as_secs(),
    };

    session
        .insert(VERIFIED_KEY, &verified)
        .await
        .map_err(|_| session_error("failed to store the verified address"))?;

    Ok(CheckOutcome::Verified(verified))
}

/// The address verified in this session, while still fresh.
pub async fn verified(session: &Session) -> Result<Option<VerifiedEmail>, OperationOutcomeError> {
    let verified = session
        .get::<VerifiedEmail>(VERIFIED_KEY)
        .await
        .map_err(|_| session_error("failed to read the verified address"))?;

    Ok(verified.filter(|verified| now() < verified.expires_at))
}

/// Forgets the verified address once it has been used.
pub async fn clear_verified(session: &Session) -> Result<(), OperationOutcomeError> {
    session
        .remove::<VerifiedEmail>(VERIFIED_KEY)
        .await
        .map(|_| ())
        .map_err(|_| session_error("failed to clear the verified address"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_sent_again_only_for_a_while_after_the_form() {
        let asked = |seconds_ago: u64| PendingCode {
            email: "ann@example.com".to_string(),
            purpose: Purpose::Login,
            salt: String::new(),
            code_hash: String::new(),
            expires_at: 0,
            asked_at: now() - seconds_ago,
        };

        assert!(asked(0).may_be_sent_again());
        assert!(asked(SENT_AGAIN_FOR.as_secs() - 60).may_be_sent_again());
        assert!(!asked(SENT_AGAIN_FOR.as_secs()).may_be_sent_again());

        // A session from before the field: asked long ago.
        let old: PendingCode = serde_json::from_str(
            r#"{"email":"ann@example.com","purpose":"Login","salt":"","code_hash":"","expires_at":0}"#,
        )
        .unwrap();
        assert!(!old.may_be_sent_again());
    }

    #[test]
    fn a_code_has_its_digits() {
        for _ in 0..100 {
            let code = generate_code();
            assert_eq!(code.len(), CODE_DIGITS);
            assert!(code.bytes().all(|digit| digit.is_ascii_digit()));
        }
    }

    #[test]
    fn hash_code_is_lowercase_hex_sha256() {
        assert_eq!(
            hash_code("pepper-salt", "042137"),
            "ae70154548452abbd9d8db0a71c3ecf8cc453af8ea6ab2e5988415ed93d0a2f4"
        );
    }
}
