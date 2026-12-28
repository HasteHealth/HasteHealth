//! The step of `20261228130000_move_client_and_provider_secrets.sql`: moves
//! the secret a `ClientApplication` or an `IdentityProvider` still holds in
//! its resource to where the server keeps it, and takes it out of every
//! stored version.
//!
//! The secret of a resource as it is now is stored as a write of it would
//! be: a client's as a hash in `client_secret_hash`, a provider's encrypted
//! under its tenant's key in `tenant_secret`, and the resource is left with
//! the mark that a secret is set and when, which is what ties the two. Every
//! other version that holds a secret (an older one, or the one a delete
//! kept) is left with the mark alone: it shows that a secret was set, and
//! names none.
//!
//! The two tables are locked first, so a write of a secret is either
//! finished, and seen here, or stores its secret after this one, and its
//! resource is the newer version.
//!
//! The search index is not written: no search parameter of the server reads
//! either secret.

use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::{secret_elements, tenant_secret::TenantSecretKind};
use haste_server::{auth_n::client_secret, tenant_secrets};
use sqlx::PgConnection;

use super::Context;
use crate::{StepFuture, failed};

const KIND: TenantSecretKind = TenantSecretKind::IdpClientSecret;

const MOVE_FAILED: &str =
    "Failed to move client and identity provider secrets out of their resources";

/// A resource type that held its secret in the resource.
struct Holder {
    resource_type: &'static str,
    /// Where the secret's value is in the resource.
    value: &'static [&'static str],
    /// Where the mark of a secret that is not shown goes.
    mark: &'static [&'static str],
}

const CLIENT: Holder = Holder {
    resource_type: "ClientApplication",
    value: &["secret"],
    mark: &["_secret"],
};

const PROVIDER: Holder = Holder {
    resource_type: "IdentityProvider",
    value: &["oidc", "client", "secret"],
    mark: &["oidc", "client", "_secret"],
};

/// A stored version that holds a secret.
#[derive(sqlx::FromRow)]
struct Held {
    tenant: TenantId,
    project: ProjectId,
    id: String,
    version_id: String,
    /// Whether it is the resource as it is now.
    live: bool,
    secret: String,
}

/// A write of a secret waits until this transaction ends.
const LOCK: &str = "LOCK TABLE client_secret_hash, tenant_secret IN SHARE ROW EXCLUSIVE MODE";

/// The versions of `$1` resources that hold a value at `$2`. Joined to the
/// projects, so the index on a project's resources of one type finds them.
const VERSIONS: &str = r"
    SELECT
        version.tenant,
        version.project,
        version.id,
        version.version_id,
        NOT version.deleted AND NOT EXISTS (
            SELECT 1 FROM resources newer
            WHERE newer.tenant = version.tenant
                AND newer.project = version.project
                AND newer.resource_type = version.resource_type
                AND newer.id = version.id
                AND newer.sequence > version.sequence
        ) AS live,
        COALESCE(version.resource #>> $2, '') AS secret
    FROM projects project
    JOIN resources version
        ON version.tenant = project.tenant
        AND version.project = project.id
        AND version.resource_type = $1
    WHERE version.resource #> $2 IS NOT NULL
    ORDER BY version.tenant, version.project, version.id, version.sequence
";

const STORE_HASH: &str = r"
    INSERT INTO client_secret_hash (tenant, project, client_id, hash, set_at)
    VALUES ($1, $2, $3, $4, now())
    ON CONFLICT (tenant, project, client_id) DO UPDATE SET
        hash = EXCLUDED.hash,
        set_at = EXCLUDED.set_at
";

const STORE_ENCRYPTED: &str = r"
    INSERT INTO tenant_secret (tenant, kind, owner, ciphertext, nonce, key_version, set_at)
    VALUES ($1, $2, $3, $4, $5, $6, now())
    ON CONFLICT (tenant, kind, owner) DO UPDATE SET
        ciphertext = EXCLUDED.ciphertext,
        nonce = EXCLUDED.nonce,
        key_version = EXCLUDED.key_version,
        set_at = EXCLUDED.set_at
";

/// Takes the value at `$4` out of a version and leaves the mark at `$5`:
/// that a secret is set (`$6` is the extension that says so) and, when `$8`,
/// that it was set now (`$7` is the extension that says when). `now()` is the
/// time of the transaction, the one the secret is stored under.
const MARK: &str = r#"
    UPDATE resources
    SET resource = jsonb_set(
        resource #- $4,
        $5,
        jsonb_build_object(
            'extension',
            jsonb_build_array(jsonb_build_object('url', $6::text, 'valueCode', 'masked'))
            || CASE
                WHEN $8 THEN jsonb_build_array(jsonb_build_object(
                    'url', $7::text,
                    'valueInstant', to_char(now() AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.US"+00:00"')
                ))
                ELSE '[]'::jsonb
            END
        )
    )
    WHERE tenant = $1 AND project = $2 AND version_id = $3
"#;

pub(super) fn run<'c>(connection: &'c mut PgConnection, context: &'c Context) -> StepFuture<'c> {
    Box::pin(move_secrets(connection, context))
}

async fn move_secrets(
    connection: &mut PgConnection,
    context: &Context,
) -> Result<(), OperationOutcomeError> {
    sqlx::query(LOCK)
        .execute(&mut *connection)
        .await
        .map_err(|error| failed(MOVE_FAILED, error))?;

    let (mut moved, mut versions) = (0_usize, 0_usize);
    for holder in [&CLIENT, &PROVIDER] {
        let held: Vec<Held> = sqlx::query_as(VERSIONS)
            .bind(holder.resource_type)
            .bind(holder.value)
            .fetch_all(&mut *connection)
            .await
            .map_err(|error| failed(MOVE_FAILED, error))?;

        for version in held {
            // An empty secret is none, as on a write.
            let stored = version.live && !version.secret.is_empty();
            if stored {
                store(connection, context, holder, &version).await?;
                moved += 1;
            }
            sqlx::query(MARK)
                .bind(version.tenant.as_ref())
                .bind(version.project.as_ref())
                .bind(&version.version_id)
                .bind(holder.value)
                .bind(holder.mark)
                .bind(secret_elements::DATA_ABSENT_REASON)
                .bind(secret_elements::SECRET_SET_AT)
                .bind(stored)
                .execute(&mut *connection)
                .await
                .map_err(|error| failed(MOVE_FAILED, error))?;
            versions += 1;
        }
    }

    if versions > 0 {
        tracing::info!(
            moved,
            versions,
            "Moved client and identity provider secrets out of their resources."
        );
    }
    Ok(())
}

/// Stores the secret of `version`, the resource as it is now, under the time
/// of the transaction.
async fn store(
    connection: &mut PgConnection,
    context: &Context,
    holder: &Holder,
    version: &Held,
) -> Result<(), OperationOutcomeError> {
    let query = if holder.resource_type == CLIENT.resource_type {
        let hash = client_secret::hash(version.secret.clone()).await?;
        sqlx::query(STORE_HASH)
            .bind(version.tenant.as_ref())
            .bind(version.project.as_ref())
            .bind(&version.id)
            .bind(hash)
    } else {
        let encrypted = tenant_secrets::encrypt(
            &context.tenant_keys,
            &version.tenant,
            KIND,
            &version.id,
            version.secret.as_bytes(),
        )
        .await?;
        sqlx::query(STORE_ENCRYPTED)
            .bind(version.tenant.as_ref())
            .bind(KIND.as_str())
            .bind(&version.id)
            .bind(encrypted.ciphertext)
            .bind(encrypted.nonce)
            .bind(encrypted.key_version)
    };
    query
        .execute(&mut *connection)
        .await
        .map(drop)
        .map_err(|error| failed(MOVE_FAILED, error))
}
