//! The step of `20261202120000_copy_user_mfa_secrets_again.sql`: copies to
//! the secret store (`tenant_secret`) the secret of each TOTP credential that
//! holds it only in its own row.
//!
//! `20261127130000_copy_user_mfa_secrets` copied them once. A server from
//! before the secret store went on putting the secret of a new credential in
//! its row, and the server that came with that migration read it there. The
//! server that comes with this one reads the store only, so what a row has
//! been given since is copied first, in the same way.

use sqlx::PgConnection;

use super::{Context, m20261127130000_copy_user_mfa_secrets as first_copy};
use crate::StepFuture;

pub(super) fn run<'c>(connection: &'c mut PgConnection, context: &'c Context) -> StepFuture<'c> {
    first_copy::run(connection, context)
}
