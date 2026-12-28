//! Limits on wrong guesses of a password or a TOTP code.
//!
//! A guess spends one point of each of its limits before the secret is
//! compared. The points are counted in the store
//! ([`RateLimit::check_uncached`]), which counts the requests of a burst one
//! at a time, so a window never compares more guesses than its limit. A right
//! guess gets its points back: only wrong guesses use a limit up. Once one is
//! used up nothing is compared until its window ends, so a right guess is
//! refused then as a wrong one is.

use axum::{
    http::{StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::TenantId;
use haste_rate_limit::{RateLimit, RateLimitError};
use maud::Markup;
use sha2::{Digest, Sha256};
use std::{net::IpAddr, time::Duration};

const WINDOW_SECONDS: i32 = 15 * 60;
/// Wrong passwords for one address of a tenant in a window.
const PASSWORDS_PER_ACCOUNT: i32 = 10;
/// Wrong passwords from one client address in a window, whatever the account.
const PASSWORDS_PER_IP: i32 = 100;
/// Wrong TOTP codes for one user in a window. A guess is right three times
/// in a million (one step of skew), so a day of nothing but guessing is 480
/// guesses and one chance in 700 of a right one.
const TOTP_CODES_PER_USER: i32 = 5;

/// The limits one guess is counted against: each a key and its maximum.
pub struct Limits(Vec<(String, i32)>);

impl Limits {
    /// A password for `email` in `tenant`, sent from `ip`. The address is
    /// counted however it is written, and by its hash, so what is typed into
    /// the form sets neither the length of a key nor a second count.
    pub fn password(tenant: &TenantId, email: &str, ip: Option<IpAddr>) -> Self {
        let email: String = Sha256::digest(email.trim().to_lowercase())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();

        Self(
            ip.map(|ip| (format!("login:ip:{ip}"), PASSWORDS_PER_IP))
                .into_iter()
                .chain([(
                    format!("login:account:{tenant}:{email}"),
                    PASSWORDS_PER_ACCOUNT,
                )])
                .collect(),
        )
    }

    /// A TOTP code for the user `user_id` of `tenant`, whatever session it is
    /// entered in.
    pub fn totp(tenant: &TenantId, user_id: &str) -> Self {
        Self(vec![(
            format!("totp:user:{tenant}:{user_id}"),
            TOTP_CODES_PER_USER,
        )])
    }

    /// Spends one point of each limit, before the guess is compared. `Err` is
    /// how long until the limit that is used up starts over: the guess is not
    /// to be compared.
    pub async fn spend(
        &self,
        rate_limit: &dyn RateLimit,
    ) -> Result<Result<(), Duration>, OperationOutcomeError> {
        for (key, max) in &self.0 {
            match rate_limit
                .check_uncached(key, *max, 1, WINDOW_SECONDS)
                .await
            {
                Ok(_) => {}
                Err(RateLimitError::Exceeded { retry_after }) => return Ok(Err(retry_after)),
                Err(RateLimitError::Error(error)) => {
                    tracing::error!(error, key, "attempt limit check failed");
                    return Err(OperationOutcomeError::fatal(
                        IssueType::exception(),
                        "Could not check the attempt limit.".to_string(),
                    ));
                }
            }
        }

        Ok(Ok(()))
    }

    /// Gives back what [`Limits::spend`] spent, once the guess was right. A
    /// point that cannot be given back is not worth failing a right guess for.
    /// The store's count stops at zero, so a point given back once its window
    /// has ended adds nothing to the next one.
    pub async fn give_back(&self, rate_limit: &dyn RateLimit) {
        for (key, max) in &self.0 {
            if let Err(RateLimitError::Error(error)) = rate_limit
                .check_uncached(key, *max, -1, WINDOW_SECONDS)
                .await
            {
                tracing::error!(error, key, "attempt could not be given back");
            }
        }
    }
}

/// What the form says of a refused guess, `what` being what there were too
/// many of.
pub fn refusal(what: &str, retry_after: Duration) -> String {
    match retry_after.as_secs().div_ceil(60) {
        0 | 1 => format!("Too many {what}. Try again in a minute."),
        minutes => format!("Too many {what}. Try again in {minutes} minutes."),
    }
}

/// The form of a refused guess as its response.
pub fn refused(retry_after: Duration, form: Markup) -> Response {
    (
        StatusCode::TOO_MANY_REQUESTS,
        [(RETRY_AFTER, retry_after.as_secs().max(1).to_string())],
        form,
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    //! Against a real database, since the count is the store's. Requires
    //! `DATABASE_URL`, as the tests of `haste-repository` do.

    use super::*;
    use haste_repository::pg::PGConnection;
    use sqlx::PgPool;
    use std::sync::Arc;

    fn tenant(id: &str) -> TenantId {
        TenantId::new(id.to_string()).unwrap()
    }

    fn password(tenant_id: &str, email: &str, ip: Option<&str>) -> Limits {
        Limits::password(&tenant(tenant_id), email, ip.map(|ip| ip.parse().unwrap()))
    }

    /// Whether a guess counted against `limits` would be compared.
    async fn compared(store: &PGConnection, limits: &Limits) -> bool {
        limits
            .spend(store)
            .await
            .unwrap_or_else(|_| panic!("the limit could not be checked"))
            .is_ok()
    }

    /// Makes `wrong` wrong guesses, which are all expected to be compared.
    async fn guess_wrong(store: &PGConnection, limits: &Limits, wrong: i32) {
        for n in 0..wrong {
            assert!(compared(store, limits).await, "guess {n} was refused");
        }
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn wrong_passwords_use_up_an_accounts_limit(pool: PgPool) {
        let store = PGConnection::pool(pool);
        let ann = password("acme", "ann@example.com", None);

        guess_wrong(&store, &ann, PASSWORDS_PER_ACCOUNT).await;
        // Regression test: every password was compared, however many came before.
        assert!(!compared(&store, &ann).await);
        // However the address is written.
        assert!(!compared(&store, &password("acme", " Ann@Example.COM ", None)).await);

        // Another address, and the same one in another tenant, have their own.
        assert!(compared(&store, &password("acme", "bob@example.com", None)).await);
        assert!(compared(&store, &password("globex", "ann@example.com", None)).await);
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_right_guess_uses_nothing_up(pool: PgPool) {
        let store = PGConnection::pool(pool);
        let ann = password("acme", "ann@example.com", Some("203.0.113.7"));

        for _ in 0..PASSWORDS_PER_IP * 2 {
            assert!(compared(&store, &ann).await);
            ann.give_back(&store).await;
        }

        // What was given back is there to spend, and no more than that.
        guess_wrong(&store, &ann, PASSWORDS_PER_ACCOUNT).await;
        assert!(!compared(&store, &ann).await);
    }

    /// A right guess whose window ended before its points were given back
    /// leaves the next window its limit, and no more.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_point_given_back_after_its_window_adds_nothing_to_the_next(pool: PgPool) {
        let store = PGConnection::pool(pool.clone());
        let ann = password("acme", "ann@example.com", Some("203.0.113.7"));

        for _ in 0..3 {
            assert!(compared(&store, &ann).await);
        }
        sqlx::query(
            "UPDATE rate_limits SET window_start = window_start - make_interval(secs => $1)",
        )
        .bind(f64::from(WINDOW_SECONDS + 1))
        .execute(&pool)
        .await
        .unwrap();
        for _ in 0..3 {
            ann.give_back(&store).await;
        }

        guess_wrong(&store, &ann, PASSWORDS_PER_ACCOUNT).await;
        assert!(!compared(&store, &ann).await);
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn one_client_is_limited_across_accounts(pool: PgPool) {
        let store = PGConnection::pool(pool);
        let from = |n: i32, ip| password("acme", &format!("user-{n}@example.com"), Some(ip));

        for n in 0..PASSWORDS_PER_IP {
            assert!(compared(&store, &from(n, "203.0.113.7")).await);
        }
        assert!(!compared(&store, &from(PASSWORDS_PER_IP, "203.0.113.7")).await);

        // Another client is not, nor is a request whose address is unknown.
        assert!(compared(&store, &from(PASSWORDS_PER_IP, "203.0.113.8")).await);
        assert!(compared(&store, &password("acme", "user-0@example.com", None)).await);
    }

    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn wrong_codes_use_up_a_users_limit(pool: PgPool) {
        let store = PGConnection::pool(pool);
        let ann = Limits::totp(&tenant("acme"), "ann");

        guess_wrong(&store, &ann, TOTP_CODES_PER_USER).await;
        // Regression test: every code was compared, however many came before.
        assert!(!compared(&store, &ann).await);
        // The limit is the user's, whichever session the code is entered in.
        assert!(!compared(&store, &Limits::totp(&tenant("acme"), "ann")).await);

        // Another user, and the same id in another tenant, have their own.
        assert!(compared(&store, &Limits::totp(&tenant("acme"), "bob")).await);
        assert!(compared(&store, &Limits::totp(&tenant("globex"), "ann")).await);
    }

    /// Requests sent at once are counted one at a time.
    #[sqlx::test(migrations = "../migrations/sql/repository")]
    async fn a_burst_compares_no_more_than_the_limit(pool: PgPool) {
        let store = Arc::new(PGConnection::pool(pool));
        let ann = Arc::new(Limits::totp(&tenant("acme"), "ann"));

        let guesses = (0..40).map(|_| {
            let (store, ann) = (store.clone(), ann.clone());
            tokio::spawn(async move { compared(&store, &ann).await })
        });
        let mut compared_guesses = 0;
        for guess in guesses.collect::<Vec<_>>() {
            compared_guesses += i32::from(guess.await.unwrap());
        }

        assert_eq!(compared_guesses, TOTP_CODES_PER_USER);
    }

    #[test]
    fn a_refusal_says_when_to_try_again() {
        let said = |seconds| refusal("wrong codes", Duration::from_secs(seconds));

        assert_eq!(said(0), "Too many wrong codes. Try again in a minute.");
        assert_eq!(said(60), "Too many wrong codes. Try again in a minute.");
        assert_eq!(said(61), "Too many wrong codes. Try again in 2 minutes.");
        assert_eq!(said(900), "Too many wrong codes. Try again in 15 minutes.");
    }
}
