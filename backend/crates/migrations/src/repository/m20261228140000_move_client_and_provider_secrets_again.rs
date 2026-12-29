//! The step of `20261228140000_move_client_and_provider_secrets_again.sql`: moves the secret a
//! `ClientApplication` or an `IdentityProvider` holds in its resource to
//! where the server keeps it, and takes it out of every stored version.
//!
//! `20261228130000_move_client_and_provider_secrets` moved them once. A
//! server from before the tables went on storing a secret as it was written,
//! and the server that came with that migration still read it there and hid
//! it from responses. The server that comes with this one reads the tables
//! only and shows a resource as it is stored, so what a resource has been
//! given since is moved first, in the same way.

use sqlx::PgConnection;

use super::{Context, m20261228130000_move_client_and_provider_secrets as first_move};
use crate::StepFuture;

pub(super) fn run<'c>(connection: &'c mut PgConnection, context: &'c Context) -> StepFuture<'c> {
    first_move::run(connection, context)
}
