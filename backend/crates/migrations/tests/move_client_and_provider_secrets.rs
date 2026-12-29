//! The repository's migration `20261228130000_move_client_and_provider_secrets`,
//! run as `admin migrate repo` runs it: its step moves the secret a
//! ClientApplication or an IdentityProvider holds in its resource to where
//! the server keeps it, and takes it out of every stored version.
//! `20261228140000_move_client_and_provider_secrets_again` runs the step once
//! more, for what a resource was given in between.
//!
//! Requires a reachable Postgres instance, with `DATABASE_URL` set to an
//! admin-capable connection string (`sqlx::test` creates and drops a database
//! per test).

use std::{future::Future, pin::Pin, sync::Arc, time::Duration};

use haste_encryption::{Secret, SecretsProvider};
use haste_fhir_model::{
    AnyResourceType, Resource,
    shared::generated::resources::{ClientApplication, IdentityProvider},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, ResourceId, TenantId};
use haste_migrations::repository::{Context, migrate, migrator};
use haste_repository::{
    client_secret_hash::ClientSecretHash, fhir::FHIRRepository, pg::PGConnection, secret_elements,
};
use haste_server::{
    auth_n::{client_secret, provider_secret},
    config::{LocalKeyConfig, PlatformKey, SecurityConfig, ServerConfig},
    services,
    tenant_secrets::TenantSecrets,
};
use sqlx::PgPool;

const PROJECT: &str = "system";

/// The key that wraps the tenant keys, in memory.
struct StaticSecrets;

impl SecretsProvider for StaticSecrets {
    fn get_secret<'a>(
        &'a self,
        name: &'a str,
    ) -> Pin<Box<dyn Future<Output = Result<Secret, OperationOutcomeError>> + Send + 'a>> {
        Box::pin(async move {
            match name {
                "PLATFORM_KEY" => Ok(Secret::new(vec![1u8; 32])),
                other => {
                    Err(haste_encryption::EncryptionError::SecretNotFound(other.to_string()).into())
                }
            }
        })
    }
}

/// What `admin migrate repo` gives the steps.
fn context(pool: &PgPool) -> Context {
    let config = Arc::new(ServerConfig {
        security: SecurityConfig {
            platform_key: Some(PlatformKey::Local(LocalKeyConfig {
                name: "PLATFORM_KEY".to_string(),
            })),
            ..SecurityConfig::default()
        },
        ..ServerConfig::default()
    });
    let secret_provider: Arc<dyn SecretsProvider + Send + Sync> = Arc::new(StaticSecrets);
    Context {
        tenant_keys: services::tenant_keys(
            &config,
            &secret_provider,
            Arc::new(PGConnection::pool(pool.clone())),
        ),
        secret_provider,
        config,
    }
}

fn tenant(id: &str) -> TenantId {
    TenantId::new(id.to_string()).unwrap()
}

fn project() -> ProjectId {
    ProjectId::new(PROJECT.to_string()).unwrap()
}

/// The version of the migration `description` names.
fn version_of(description: &str) -> i64 {
    migrator()
        .iter()
        .find(|migration| migration.description == description)
        .expect("the repository has the migration")
        .version
}

/// The version of the migration whose step moves the secrets.
fn move_secrets() -> i64 {
    version_of("move client and provider secrets")
}

/// Migrates a new database up to the move, which is left to run: the database
/// of a server that kept secrets in their resources. Adds the tenants `acme`
/// and `globex`, each with the project `system`.
async fn migrate_to_before_the_move(pool: &PgPool) {
    migrate_to_before(pool, move_secrets()).await;
}

/// [`migrate_to_before_the_move`], up to the migration of `version`. A
/// migration before it is recorded without the work of its step.
async fn migrate_to_before(pool: &PgPool, version: i64) {
    migrator().run_to(version - 1, pool).await.unwrap();
    sqlx::query("INSERT INTO tenants (id) VALUES ('acme'), ('globex')")
        .execute(pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO projects (tenant, id, fhir_version) VALUES ('acme', $1, 'r4'), ('globex', $1, 'r4')",
    )
    .bind(PROJECT)
    .execute(pool)
    .await
    .unwrap();
}

/// Stores `resource` as the next version of what it names. `secret` is the
/// JSON its type keeps a secret in (`"secret":"s3cret"`, a mark, or nothing).
async fn store<'e>(
    executor: impl sqlx::PgExecutor<'e>,
    tenant_id: &str,
    resource: &str,
    deleted: bool,
) {
    sqlx::query(
        r"
            INSERT INTO resources
                (tenant, project, author_id, author_type, fhir_version, resource, request_method, fhir_method, deleted)
            VALUES ($1, $2, 'test', 'Membership', 'r4', $3::jsonb, 'PUT', 'update', $4)
        ",
    )
    .bind(tenant_id)
    .bind(PROJECT)
    .bind(resource)
    .bind(deleted)
    .execute(executor)
    .await
    .unwrap();
}

/// Version `version` of the client `id`, with `secret` in it: the JSON
/// members a client keeps a secret in, each followed by a comma.
fn client(id: &str, version: &str, secret: &str) -> String {
    format!(
        r#"{{"resourceType":"ClientApplication","id":"{id}","meta":{{"versionId":"{id}-{version}","lastUpdated":"2026-01-01T00:00:00Z"}},{secret}"name":"A client","grantType":["client_credentials"],"responseTypes":"token"}}"#
    )
}

/// Version `version` of the identity provider `id`, with `secret` in its
/// `oidc.client`, as [`client`] has it.
fn provider(id: &str, version: &str, secret: &str) -> String {
    format!(
        r#"{{"resourceType":"IdentityProvider","id":"{id}","meta":{{"versionId":"{id}-{version}","lastUpdated":"2026-01-01T00:00:00Z"}},"name":"A provider","status":"active","accessType":"oidc","oidc":{{"authorization_endpoint":"https://idp.example/authorize","token_endpoint":"https://idp.example/token","client":{{{secret}"clientId":"haste"}}}}}}"#
    )
}

fn secret(value: &str) -> String {
    format!(r#""secret":"{value}","#)
}

/// The resource as the server reads it now.
async fn read(
    pool: &PgPool,
    tenant_id: &str,
    resource_type: AnyResourceType,
    id: &str,
) -> Option<Resource> {
    PGConnection::pool(pool.clone())
        .read_latest(
            &tenant(tenant_id),
            &project(),
            &resource_type,
            &ResourceId::new(id.to_string()),
        )
        .await
        .unwrap()
}

/// The hash the server holds for the secret of the client as it is now.
async fn client_secret(pool: &PgPool, tenant_id: &str, id: &str) -> Option<ClientSecretHash> {
    let resource = read(pool, tenant_id, AnyResourceType::ClientApplication, id)
        .await
        .expect("the client is stored");
    let client = resource
        .as_version_agnostic::<ClientApplication>()
        .expect("a client");
    client_secret::current(
        &PGConnection::pool(pool.clone()),
        &tenant(tenant_id),
        &project(),
        client,
    )
    .await
    .unwrap()
}

/// The secret the server sends the provider as it is now.
async fn provider_secret(pool: &PgPool, tenant_id: &str, id: &str) -> Option<String> {
    let resource = read(pool, tenant_id, AnyResourceType::IdentityProvider, id)
        .await
        .expect("the provider is stored");
    let provider = resource
        .as_version_agnostic::<IdentityProvider>()
        .expect("a provider");
    let context = context(pool);
    let repo = PGConnection::pool(pool.clone());
    provider_secret::current(
        &TenantSecrets::new(&context.tenant_keys, &repo),
        &tenant(tenant_id),
        provider,
    )
    .await
    .unwrap()
}

/// The stored versions, of any resource, with `text` anywhere in them.
async fn versions_holding(pool: &PgPool, text: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM resources WHERE strpos(resource::text, $1) > 0")
        .bind(text)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// What version `version_id` holds where a secret is shown: `path` is
/// `{_secret}` for a client.
async fn mark(pool: &PgPool, version_id: &str, path: &str) -> Option<String> {
    sqlx::query_scalar("SELECT (resource #> $2::text[])::text FROM resources WHERE version_id = $1")
        .bind(version_id)
        .bind(path)
        .fetch_one(pool)
        .await
        .unwrap()
}

/// The rows of `table`: a query of [`CLIENT_SECRET_HASHES`], [`TENANT_SECRETS`]
/// or [`TENANT_KEYS`].
async fn count(pool: &PgPool, table: &'static str) -> i64 {
    sqlx::query_scalar(table).fetch_one(pool).await.unwrap()
}

const CLIENT_SECRET_HASHES: &str = "SELECT count(*) FROM client_secret_hash";
const TENANT_SECRETS: &str = "SELECT count(*) FROM tenant_secret";
const TENANT_KEYS: &str = "SELECT count(*) FROM tenant_key";

/// The mark of a secret that is set, with no time.
const MASKED: &str = r#"{"extension": [{"url": "http://hl7.org/fhir/StructureDefinition/data-absent-reason", "valueCode": "masked"}]}"#;

/// A client's secret is stored as a hash that only it matches, and the client
/// is left as a write of it would leave it. No version holds a secret.
#[sqlx::test(migrations = false)]
async fn a_clients_secret_is_hashed_and_leaves_every_version(pool: PgPool) {
    migrate_to_before_the_move(&pool).await;
    store(
        &pool,
        "acme",
        &client("c1", "v1", &secret("first-s3cret")),
        false,
    )
    .await;
    store(
        &pool,
        "acme",
        &client("c1", "v2", &secret("second-s3cret")),
        false,
    )
    .await;

    migrate(&pool, &context(&pool)).await.unwrap();

    let hash = client_secret(&pool, "acme", "c1").await.expect("a hash");
    assert!(client_secret::matches(Some(&hash), Some("second-s3cret")).await);
    assert!(!client_secret::matches(Some(&hash), Some("first-s3cret")).await);
    assert_eq!(versions_holding(&pool, "s3cret").await, 0);

    // The client holds what a write of a secret stores, to the letter.
    let set_at = i64::try_from(hash.set_at.unix_timestamp_nanos() / 1000).unwrap();
    let resource = read(&pool, "acme", AnyResourceType::ClientApplication, "c1")
        .await
        .unwrap();
    let shown = secret_elements::secret(&resource).unwrap();
    assert!(secret_elements::is_masked(shown));
    assert_eq!(secret_elements::set_at(shown), Some(set_at));
    assert_eq!(shown.extension.as_ref().map(Vec::len), Some(2));
    // The older version shows that a secret was set, and names none.
    assert_eq!(
        mark(&pool, "c1-v1", "{_secret}").await.as_deref(),
        Some(MASKED)
    );
    assert_eq!(count(&pool, CLIENT_SECRET_HASHES).await, 1);
}

/// A provider's secret is stored under its tenant's key and is what the
/// server sends. No version holds a secret.
#[sqlx::test(migrations = false)]
async fn a_providers_secret_is_encrypted_and_leaves_every_version(pool: PgPool) {
    migrate_to_before_the_move(&pool).await;
    store(
        &pool,
        "acme",
        &provider("idp", "v1", &secret("first-s3cret")),
        false,
    )
    .await;
    store(
        &pool,
        "acme",
        &provider("idp", "v2", &secret("acme-s3cret")),
        false,
    )
    .await;
    // The same id in another tenant: each has its own.
    store(
        &pool,
        "globex",
        &provider("idp", "g1", &secret("globex-s3cret")),
        false,
    )
    .await;

    migrate(&pool, &context(&pool)).await.unwrap();

    assert_eq!(
        provider_secret(&pool, "acme", "idp").await.as_deref(),
        Some("acme-s3cret")
    );
    assert_eq!(
        provider_secret(&pool, "globex", "idp").await.as_deref(),
        Some("globex-s3cret")
    );
    assert_eq!(versions_holding(&pool, "s3cret").await, 0);
    assert_eq!(
        mark(&pool, "idp-v1", "{oidc,client,_secret}")
            .await
            .as_deref(),
        Some(MASKED)
    );
    assert_eq!(count(&pool, TENANT_SECRETS).await, 2);

    let resource = read(&pool, "acme", AnyResourceType::IdentityProvider, "idp")
        .await
        .unwrap();
    let shown = secret_elements::secret(&resource).unwrap();
    assert!(secret_elements::is_masked(shown));
    assert!(secret_elements::set_at(shown).is_some());
}

/// Only the secret of a resource as it is now is stored: not that of one
/// deleted, written since without a secret, or written with an empty one. The
/// versions that held one hold none.
#[sqlx::test(migrations = false)]
async fn a_secret_no_resource_has_now_is_not_stored(pool: PgPool) {
    migrate_to_before_the_move(&pool).await;
    // Deleted: the delete keeps the resource as it was.
    store(
        &pool,
        "acme",
        &client("gone", "v1", &secret("gone-s3cret")),
        false,
    )
    .await;
    store(
        &pool,
        "acme",
        &client("gone", "v2", &secret("gone-s3cret")),
        true,
    )
    .await;
    store(
        &pool,
        "acme",
        &provider("gone-idp", "v1", &secret("idp-s3cret")),
        false,
    )
    .await;
    store(
        &pool,
        "acme",
        &provider("gone-idp", "v2", &secret("idp-s3cret")),
        true,
    )
    .await;
    // Written again without one.
    store(
        &pool,
        "acme",
        &client("public", "v1", &secret("public-s3cret")),
        false,
    )
    .await;
    store(&pool, "acme", &client("public", "v2", ""), false).await;
    // An empty secret is none.
    store(&pool, "acme", &client("empty", "v1", &secret("")), false).await;

    migrate(&pool, &context(&pool)).await.unwrap();

    assert_eq!(count(&pool, CLIENT_SECRET_HASHES).await, 0);
    assert_eq!(count(&pool, TENANT_SECRETS).await, 0);
    assert_eq!(versions_holding(&pool, "s3cret").await, 0);
    assert_eq!(versions_holding(&pool, r#""secret""#).await, 0);
    for id in ["public", "empty"] {
        assert_eq!(client_secret(&pool, "acme", id).await, None, "{id}");
    }
    assert_eq!(mark(&pool, "public-v2", "{_secret}").await, None);
}

/// A client whose secret is hashed already is left as it is. One written
/// since by a server that kept the secret in the resource has that secret
/// hashed in place of the hash it had.
#[sqlx::test(migrations = false)]
async fn a_hash_stored_before_is_kept_unless_the_client_holds_a_newer_secret(pool: PgPool) {
    migrate_to_before_the_move(&pool).await;
    for id in ["hashed", "rewritten"] {
        let hash = client_secret::hash(format!("{id}-first")).await.unwrap();
        sqlx::query(
            "INSERT INTO client_secret_hash (tenant, project, client_id, hash, set_at) VALUES ('acme', $1, $2, $3, '2026-06-01T00:00:00.123456Z')",
        )
        .bind(PROJECT)
        .bind(id)
        .bind(hash)
        .execute(&pool)
        .await
        .unwrap();
        let marker = format!(
            r#""_secret":{{"extension":[{{"url":"{}","valueCode":"masked"}},{{"url":"{}","valueInstant":"2026-06-01T00:00:00.123456+00:00"}}]}},"#,
            secret_elements::DATA_ABSENT_REASON,
            secret_elements::SECRET_SET_AT
        );
        store(&pool, "acme", &client(id, "v1", &marker), false).await;
    }
    store(
        &pool,
        "acme",
        &client("rewritten", "v2", &secret("rewritten-s3cret")),
        false,
    )
    .await;
    let before = mark(&pool, "hashed-v1", "{}").await;

    migrate(&pool, &context(&pool)).await.unwrap();

    let hashed = client_secret(&pool, "acme", "hashed").await;
    assert!(client_secret::matches(hashed.as_ref(), Some("hashed-first")).await);
    assert_eq!(mark(&pool, "hashed-v1", "{}").await, before);

    let rewritten = client_secret(&pool, "acme", "rewritten").await;
    assert!(client_secret::matches(rewritten.as_ref(), Some("rewritten-s3cret")).await);
    assert!(!client_secret::matches(rewritten.as_ref(), Some("rewritten-first")).await);
    assert_eq!(versions_holding(&pool, "s3cret").await, 0);
    assert_eq!(count(&pool, CLIENT_SECRET_HASHES).await, 2);
}

/// A write of a client's secret that has stored its hash and not yet
/// committed is waited for: the client keeps the secret that write gave it,
/// not the one the version before it held.
#[sqlx::test(migrations = false)]
async fn a_write_in_progress_is_waited_for(pool: PgPool) {
    migrate_to_before_the_move(&pool).await;
    store(
        &pool,
        "acme",
        &client("c1", "v1", &secret("first-s3cret")),
        false,
    )
    .await;

    // The write, as the server makes it: the new version, then its hash.
    let mut write = pool.begin().await.unwrap();
    let marker = format!(
        r#""_secret":{{"extension":[{{"url":"{}","valueCode":"masked"}},{{"url":"{}","valueInstant":"2026-06-01T00:00:00.123456+00:00"}}]}},"#,
        secret_elements::DATA_ABSENT_REASON,
        secret_elements::SECRET_SET_AT
    );
    store(&mut *write, "acme", &client("c1", "v2", &marker), false).await;
    let hash = client_secret::hash("second-s3cret".to_string())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO client_secret_hash (tenant, project, client_id, hash, set_at) VALUES ('acme', $1, 'c1', $2, '2026-06-01T00:00:00.123456Z')",
    )
    .bind(PROJECT)
    .bind(hash)
    .execute(&mut *write)
    .await
    .unwrap();

    let migration = tokio::spawn({
        let pool = pool.clone();
        async move { migrate(&pool, &context(&pool)).await }
    });
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert!(!migration.is_finished(), "the migration did not wait");
    write.commit().await.unwrap();
    migration.await.unwrap().unwrap();

    let current = client_secret(&pool, "acme", "c1").await;
    assert!(client_secret::matches(current.as_ref(), Some("second-s3cret")).await);
    assert_eq!(versions_holding(&pool, "s3cret").await, 0);
    assert_eq!(
        mark(&pool, "c1-v1", "{_secret}").await.as_deref(),
        Some(MASKED)
    );
}

/// With no secret in any resource, as on a new database, the migration is
/// applied and nothing is asked of a tenant's key.
#[sqlx::test(migrations = false)]
async fn nothing_is_moved_when_no_resource_holds_a_secret(pool: PgPool) {
    migrate_to_before_the_move(&pool).await;
    store(&pool, "acme", &client("public", "v1", ""), false).await;
    store(&pool, "acme", &provider("idp", "v1", ""), false).await;

    migrate(&pool, &context(&pool)).await.unwrap();

    let applied: bool =
        sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM _sqlx_migrations WHERE version = $1)")
            .bind(move_secrets())
            .fetch_one(&pool)
            .await
            .unwrap();
    assert!(applied);
    assert_eq!(count(&pool, CLIENT_SECRET_HASHES).await, 0);
    assert_eq!(count(&pool, TENANT_SECRETS).await, 0);
    assert_eq!(count(&pool, TENANT_KEYS).await, 0);
}

/// A server from before the tables went on storing secrets as written after
/// the first move. The second move, which comes with the server that reads the
/// tables only, moves those: the client authenticates with the secret it was
/// given, the provider's is what the server sends, and no version holds one.
#[sqlx::test(migrations = false)]
async fn a_secret_stored_after_the_first_move_is_moved_by_the_second(pool: PgPool) {
    migrate_to_before(&pool, version_of("move client and provider secrets again")).await;
    store(
        &pool,
        "acme",
        &client("c1", "v1", &secret("late-s3cret")),
        false,
    )
    .await;
    store(
        &pool,
        "acme",
        &provider("idp", "v1", &secret("late-idp-s3cret")),
        false,
    )
    .await;
    assert_eq!(client_secret(&pool, "acme", "c1").await, None);
    assert_eq!(provider_secret(&pool, "acme", "idp").await, None);

    migrate(&pool, &context(&pool)).await.unwrap();

    let hash = client_secret(&pool, "acme", "c1").await;
    assert!(client_secret::matches(hash.as_ref(), Some("late-s3cret")).await);
    assert_eq!(
        provider_secret(&pool, "acme", "idp").await.as_deref(),
        Some("late-idp-s3cret")
    );
    assert_eq!(versions_holding(&pool, "s3cret").await, 0);
}
