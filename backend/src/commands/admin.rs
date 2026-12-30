use clap::{Subcommand, ValueEnum};
use figment::{
    Figment,
    providers::{Env, Format, Toml},
};
use haste_fhir_client::FHIRClient;
use haste_fhir_model::terminology::IssueType;
use haste_fhir_model::{
    Bundle, BundleEntry,
    shared::generated::resources::{
        AccessPolicyV2, AccessPolicyV2Assignment, BundleEntryRequest, ClientApplication,
    },
    terminology::{
        AccessPolicyv2Engine, BundleType, ClientapplicationGrantType,
        ClientapplicationResponseTypes, HttpVerb, UserRole,
    },
    types::{FHIRString, FHIRUri, Reference},
};
use haste_fhir_model::{FHIRRelease, Resource, VersionAgnosticResource};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::{SearchEngine, config::SearchConfig, pg_search::create_pg_search_pool};
use haste_jwt::{ProjectId, SupportedFHIRVersions, TenantId, claims::SubscriptionTier};
use haste_repository::{
    admin::TenantModelAdmin,
    pg::PGConnection,
    types::user::{AuthMethod, CreateUser, UserSearchClauses},
};
use haste_server::{
    auth_n::{
        client_secret, invitations,
        oidc::utilities::{revoke_refresh_tokens, set_user_password},
    },
    config::ServerConfig,
    document_storage,
    fhir_client::ServerCTX,
    project_version::project_fhir_version,
    services,
    tenants::{create_tenant, create_user},
};
use haste_worker::search_indexing;

use super::admin_keys::{self, KeysCommands};
use std::sync::Arc;

/// Subscription tier to assign a newly created tenant.
#[derive(Clone, Debug, ValueEnum)]
pub(crate) enum UserSubscriptionChoice {
    Free,
    Professional,
    Team,
    Unlimited,
}

impl From<UserSubscriptionChoice> for SubscriptionTier {
    fn from(choice: UserSubscriptionChoice) -> Self {
        match choice {
            UserSubscriptionChoice::Free => SubscriptionTier::Free,
            UserSubscriptionChoice::Professional => SubscriptionTier::Professional,
            UserSubscriptionChoice::Team => SubscriptionTier::Team,
            UserSubscriptionChoice::Unlimited => SubscriptionTier::Unlimited,
        }
    }
}

/// How a newly created OIDC client authenticates.
#[derive(Clone, Debug, ValueEnum, PartialEq, Eq)]
pub(crate) enum ClientGrantTypeChoice {
    /// A confidential (server-to-server) client authenticated with a client secret.
    ClientCredentials,
    /// A public client (no secret) a human logs into via the browser (authorization_code + PKCE).
    AuthorizationCode,
}

/// Manage OIDC ClientApplication resources.
#[derive(Subcommand, Debug)]
pub(crate) enum ClientCommands {
    /// Create a ClientApplication and, for client-credentials clients, an AccessPolicyV2
    /// granting it full access.
    Create {
        /// OIDC client ID to create.
        #[arg(short, long)]
        id: String,
        /// The secret of a --grant-type client-credentials client. Without it the
        /// server generates one and prints it once: it is stored as a hash and
        /// cannot be read again. Ignored (and unset, making the client public)
        /// for --grant-type authorization-code.
        #[arg(short, long)]
        secret: Option<String>,
        /// Tenant to create the client in.
        #[arg(short, long)]
        tenant: String,
        /// Project to create the client in.
        #[arg(short, long)]
        project: String,
        /// OAuth grant type the client uses to authenticate.
        #[arg(long, value_enum, default_value = "client-credentials")]
        grant_type: ClientGrantTypeChoice,
        /// Loopback redirect URI(s) to allow, e.g. http://127.0.0.1:8976/callback.
        /// Required for --grant-type authorization-code.
        #[arg(long)]
        redirect_uri: Vec<String>,
        /// OAuth scope to grant the client. Defaults depend on --grant-type.
        #[arg(long)]
        scope: Option<String>,
    },
}

/// Server-side administrative operations (tenants, users, clients, migrations).
#[derive(Subcommand, Debug)]
pub(crate) enum AdminCommands {
    /// Manage tenants.
    Tenant {
        #[command(subcommand)]
        command: TenantCommands,
    },

    /// Manage users.
    User {
        #[command(subcommand)]
        command: UserCommands,
    },

    /// Manage OIDC ClientApplication resources.
    Client {
        #[command(subcommand)]
        command: ClientCommands,
    },

    /// Run repository and search migrations.
    Migrate {
        #[command(subcommand)]
        command: MigrationCommands,
    },

    /// Manage the keys that encrypt tenants' secrets.
    Keys {
        #[command(subcommand)]
        command: KeysCommands,
    },

    /// Maintain the document storage that holds large Binary content.
    DocumentStorage {
        #[command(subcommand)]
        command: DocumentStorageCommands,
    },

    /// Change how a project is indexed for search.
    Index {
        #[command(subcommand)]
        command: IndexCommands,
    },
}

/// Change how a project is indexed for search. Each command is for the
/// search backend this configuration names.
#[derive(Subcommand, Debug)]
pub(crate) enum IndexCommands {
    /// Have a project indexed as 16 slots, each by a run of its own, so that
    /// several workers index it at once. For a project written to faster
    /// than one run indexes it. What the project's run had indexed since its
    /// cursor last moved is indexed again.
    Split {
        /// Tenant of the project.
        #[arg(short, long)]
        tenant: String,
        /// Project to split.
        #[arg(short, long)]
        project: String,
    },
    /// Have a split project indexed as one run again, from the lowest
    /// position its slots reached: what the other slots had indexed past it
    /// is indexed again.
    Merge {
        /// Tenant of the project.
        #[arg(short, long)]
        tenant: String,
        /// Project to merge.
        #[arg(short, long)]
        project: String,
    },
}

/// Maintain the document storage that holds large Binary content.
#[derive(Subcommand, Debug)]
pub(crate) enum DocumentStorageCommands {
    /// Remove stored Binary content that no resource version refers to: left
    /// behind by a rolled back transaction or a write that failed after the
    /// upload. Prints a JSON report.
    Sweep {
        /// Keep documents younger than this many hours, which may belong to a
        /// write still in progress.
        #[arg(long, default_value_t = 24)]
        older_than_hours: u64,
        /// Count what would be removed without removing anything.
        #[arg(long)]
        dry_run: bool,
    },
}

/// Run repository and search migrations.
#[derive(Subcommand, Debug)]
pub(crate) enum MigrationCommands {
    /// Does nothing: a FHIR release's definitions are served from memory.
    /// Kept so scripts that run it still work.
    #[command(hide = true)]
    Artifacts {},
    /// Does nothing, as `artifacts`.
    #[command(hide = true)]
    ResetArtifacts {},
    /// Run pending repository (Postgres) migrations, including the document storage table.
    Repo {},
    /// Run pending search index (Postgres or Elasticsearch) migrations.
    Search {},
    /// Run all of the above: search, then repo.
    All,
}

/// Manage tenants.
#[derive(Subcommand, Debug)]
pub(crate) enum TenantCommands {
    /// Create a tenant and its owner user.
    Create {
        /// Tenant ID to create.
        #[arg(short, long)]
        id: String,
        /// Subscription tier to assign. Defaults to Free.
        #[arg(short, long)]
        subscription_tier: Option<UserSubscriptionChoice>,
        /// Email address for the tenant's owner user.
        #[arg(long)]
        owner_email: String,
        /// Password for the tenant's owner user.
        #[arg(long)]
        owner_password: String,
    },
}

/// Manage users.
#[derive(Subcommand, Debug)]
pub(crate) enum UserCommands {
    /// Create an admin user within a tenant.
    Create {
        /// Email address for the new user.
        #[arg(short, long)]
        email: String,
        /// Password for the new user.
        #[arg(short, long)]
        password: String,
        /// Tenant to create the user in.
        #[arg(short, long)]
        tenant: String,
    },
    /// Set a user's password, accept their invitation and revoke their refresh tokens.
    SetPassword {
        /// Email address of the user.
        #[arg(short, long)]
        email: String,
        /// New password for the user.
        #[arg(short, long)]
        password: String,
        /// Tenant the user belongs to.
        #[arg(short, long)]
        tenant: String,
    },
}

async fn migrate_repo(config: Arc<ServerConfig>) -> Result<(), OperationOutcomeError> {
    let pool = services::get_pool(&config).await;
    // Some of the repository's migrations encrypt with the server's keys.
    let context = haste_migrations::repository::Context::new(config.clone(), pool)?;
    haste_migrations::repository::migrate(pool, &context).await?;
    // After the repository's: in its database, a document refers to its project.
    if let Some(pool) = document_storage::migration_pool(&config).await? {
        haste_migrations::document_storage::migrate(&pool).await?;
    }
    Ok(())
}

async fn migrate_search(config: Arc<ServerConfig>) -> Result<(), OperationOutcomeError> {
    match &config.search {
        SearchConfig::Postgres(search) => {
            let pool =
                create_pg_search_pool(&search.database_url, haste_migrations::CONNECTIONS).await?;
            haste_migrations::search::migrate(&pool).await
        }
        // No SQL to run: the engine brings the index's mappings up to date,
        // of every version, served or not, as the PG search migrations create
        // every version's tables.
        SearchConfig::Elasticsearch(_) => {
            let services = services::create_services(config).await?;
            for fhir_version in SupportedFHIRVersions::ALL {
                services.search.migrate(fhir_version).await?;
            }
            Ok(())
        }
    }
}

/// What the artifact migrations, which load nothing now, print.
fn artifacts_are_in_memory() {
    println!(
        "Nothing to load: a FHIR release's definitions are served from memory. \
         This command does nothing and can be removed."
    );
}

/// Runs the `admin` command group.

/// `resource`, which every release defines alike, as a resource of
/// `release`.
fn of_release<T: VersionAgnosticResource>(
    release: FHIRRelease,
    resource: T,
) -> Result<Box<Resource>, OperationOutcomeError> {
    release.resource(resource).map(Box::new).ok_or_else(|| {
        OperationOutcomeError::error(
            IssueType::not_supported(),
            format!("The server has no model of FHIR {}.", release.name()),
        )
    })
}
pub(crate) async fn run(command: &AdminCommands) -> Result<(), OperationOutcomeError> {
    let config: Arc<ServerConfig> = Arc::new(
        Figment::new()
            .merge(Toml::file("haste.toml"))
            .merge(Env::prefixed("HASTE_"))
            .extract()
            .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e.to_string()))?,
    );

    match &command {
        AdminCommands::Migrate { command } => match command {
            MigrationCommands::Artifacts {} | MigrationCommands::ResetArtifacts {} => {
                artifacts_are_in_memory();
                Ok(())
            }
            MigrationCommands::Repo {} => migrate_repo(config).await,
            MigrationCommands::Search {} => migrate_search(config).await,
            MigrationCommands::All => {
                migrate_search(config.clone()).await?;
                migrate_repo(config).await
            }
        },
        AdminCommands::Tenant { command } => match command {
            TenantCommands::Create {
                id,
                subscription_tier,
                owner_email,
                owner_password,
            } => {
                let services = services::create_services(config).await?;
                let result = create_tenant(
                    services.as_ref(),
                    Some(id.clone()),
                    &SubscriptionTier::from(
                        subscription_tier
                            .clone()
                            .unwrap_or(UserSubscriptionChoice::Free),
                    ),
                    None,
                    haste_fhir_model::shared::generated::resources::User {
                        role: UserRole::owner(),
                        email: Some(Box::new(haste_fhir_model::types::FHIRString {
                            value: Some(owner_email.clone()),
                            ..Default::default()
                        })),
                        ..Default::default()
                    },
                    Some(owner_password),
                )
                .await;

                if let Err(operation_outcome_error) = result.as_ref()
                    && let Some(issue) = operation_outcome_error.outcome().issue.first()
                    && issue.code == IssueType::duplicate()
                {
                    println!("Tenant with ID '{}' already exists.", id);
                    return Ok(());
                }

                result?;

                Ok(())
            }
        },
        AdminCommands::User { command } => match command {
            UserCommands::Create {
                email,
                password,
                tenant,
            } => {
                let services = services::create_services(config)
                    .await?
                    .transaction()
                    .await?;

                let tenant = TenantId::new(tenant.clone())?;

                create_user(
                    &services,
                    &tenant,
                    haste_fhir_model::shared::generated::resources::User {
                        role: UserRole::admin(),
                        email: Some(Box::new(haste_fhir_model::types::FHIRString {
                            value: Some(email.clone()),
                            ..Default::default()
                        })),
                        ..Default::default()
                    },
                    Some(password),
                )
                .await?;

                services.commit().await?;

                Ok(())
            }
            UserCommands::SetPassword {
                email,
                password,
                tenant,
            } => {
                let services = services::create_services(config)
                    .await?
                    .transaction()
                    .await?;

                let tenant = TenantId::new(tenant.clone())?;

                let Some(user) = TenantModelAdmin::<CreateUser, _, _, _, String>::search(
                    services.repo.as_ref(),
                    &tenant,
                    &UserSearchClauses {
                        email: Some(email.clone()),
                        role: None,
                        method: Some(AuthMethod::EmailPassword),
                    },
                )
                .await?
                .into_iter()
                .next() else {
                    return Err(OperationOutcomeError::error(
                        IssueType::not_found(),
                        format!(
                            "No email/password user with email '{}' in tenant '{}'.",
                            email, tenant
                        ),
                    ));
                };

                set_user_password(services.repo.as_ref(), &tenant, email, &user.id, password)
                    .await?;
                revoke_refresh_tokens(services.repo.as_ref(), &tenant, &user.id).await?;
                // Sign-in requires an accepted (email-verified) user.
                invitations::accept(&services, user).await?;

                services.commit().await?;

                Ok(())
            }
        },
        AdminCommands::Client { command } => match command {
            ClientCommands::Create {
                tenant,
                project,
                id,
                secret,
                grant_type,
                redirect_uri,
                scope,
            } => {
                // A secret made here is shown once, after the client is stored.
                let generated_secret = (*grant_type == ClientGrantTypeChoice::ClientCredentials
                    && secret.is_none())
                .then(client_secret::generate);

                let client_app = match grant_type {
                    ClientGrantTypeChoice::ClientCredentials => ClientApplication {
                        id: Some(id.clone()),
                        secret: Some(Box::new(FHIRString {
                            value: secret.clone().or_else(|| generated_secret.clone()),
                            ..Default::default()
                        })),
                        scope: Some(Box::new(FHIRString {
                            value: Some(scope.clone().unwrap_or("openid system/*.*".to_string())),
                            ..Default::default()
                        })),
                        name: Box::new(FHIRString {
                            value: Some("CLI".to_string()),
                            ..Default::default()
                        }),
                        grantType: vec![ClientapplicationGrantType::client_credentials()],
                        responseTypes: ClientapplicationResponseTypes::token(),
                        ..Default::default()
                    },
                    ClientGrantTypeChoice::AuthorizationCode => {
                        if redirect_uri.is_empty() {
                            return Err(OperationOutcomeError::error(
                                IssueType::invalid(),
                                "At least one --redirect-uri is required for --grant-type authorization-code"
                                    .to_string(),
                            ));
                        }

                        ClientApplication {
                            id: Some(id.clone()),
                            secret: None,
                            scope: Some(Box::new(FHIRString {
                                value: Some(scope.clone().unwrap_or(
                                    "openid profile fhirUser offline_access user/*.*".to_string(),
                                )),
                                ..Default::default()
                            })),
                            name: Box::new(FHIRString {
                                value: Some("CLI".to_string()),
                                ..Default::default()
                            }),
                            grantType: vec![
                                ClientapplicationGrantType::authorization_code(),
                                ClientapplicationGrantType::refresh_token(),
                            ],
                            responseTypes: ClientapplicationResponseTypes::code(),
                            redirectUri: Some(
                                redirect_uri
                                    .iter()
                                    .map(|uri| FHIRString {
                                        value: Some(uri.clone()),
                                        ..Default::default()
                                    })
                                    .collect(),
                            ),
                            ..Default::default()
                        }
                    }
                };

                let services = services::create_services(config).await?;

                let tenant = TenantId::new(tenant.clone())?;
                let project = ProjectId::new(project.clone())?;
                let fhir_version =
                    project_fhir_version(services.repo.as_ref(), &tenant, &project).await?;
                let release = fhir_version.release();
                let ctx = Arc::new(ServerCTX::system(
                    tenant,
                    project,
                    fhir_version,
                    services.fhir_client.clone(),
                    services.rate_limit.clone(),
                ));

                let mut entries = Vec::with_capacity(3);

                // Authorization-code clients are used by humans and rely on whatever
                // access policy is attached to the authenticating user, so only
                // client-credentials clients get an access policy of their own.
                if *grant_type == ClientGrantTypeChoice::ClientCredentials {
                    entries.push(BundleEntry {
                        fullUrl: Some(Box::new(FHIRUri {
                            value: Some("access-policy".to_string()),
                            ..Default::default()
                        })),
                        request: Some(BundleEntryRequest {
                            method: HttpVerb::post(),
                            url: Box::new(FHIRUri {
                                value: Some("AccessPolicyV2".to_string()),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                        resource: Some(of_release(
                            release,
                            AccessPolicyV2 {
                                name: Box::new(FHIRString {
                                    value: Some("ADMIN".to_string()),
                                    ..Default::default()
                                }),
                                engine: AccessPolicyv2Engine::full_access(),
                                ..Default::default()
                            },
                        )?),
                        ..Default::default()
                    });
                    entries.push(BundleEntry {
                        request: Some(BundleEntryRequest {
                            method: HttpVerb::post(),
                            url: Box::new(FHIRUri {
                                value: Some("AccessPolicyV2Assignment".to_string()),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }),
                        resource: Some(of_release(
                            release,
                            AccessPolicyV2Assignment {
                                accessPolicy: Box::new(Reference {
                                    reference: Some(Box::new(FHIRString {
                                        value: Some("access-policy".to_string()),
                                        ..Default::default()
                                    })),
                                    ..Default::default()
                                }),
                                link: Box::new(Reference {
                                    reference: Some(Box::new(FHIRString {
                                        value: Some("client-app".to_string()),
                                        ..Default::default()
                                    })),
                                    ..Default::default()
                                }),
                                ..Default::default()
                            },
                        )?),
                        ..Default::default()
                    });
                }

                entries.push(BundleEntry {
                    fullUrl: Some(Box::new(FHIRUri {
                        value: Some("client-app".to_string()),
                        ..Default::default()
                    })),
                    request: Some(BundleEntryRequest {
                        method: HttpVerb::put(),
                        url: Box::new(FHIRUri {
                            value: Some(format!("ClientApplication/{}", id)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    }),
                    resource: Some(of_release(release, client_app)?),
                    ..Default::default()
                });

                let transaction_bundle = Bundle {
                    type_: BundleType::transaction(),
                    entry: Some(entries),
                    ..Default::default()
                };

                services
                    .fhir_client
                    .transaction(ctx, transaction_bundle)
                    .await?;

                if let Some(secret) = generated_secret {
                    println!(
                        "Client '{id}' created. Its secret, which is not shown again:\n{secret}"
                    );
                }

                Ok(())
            }
        },
        AdminCommands::DocumentStorage { command } => match command {
            DocumentStorageCommands::Sweep {
                older_than_hours,
                dry_run,
            } => sweep_document_storage(&config, *older_than_hours, *dry_run).await,
        },
        AdminCommands::Index { command } => split_or_merge(&config, command).await,
        AdminCommands::Keys { command } => admin_keys::run(&config, command).await,
    }
}

/// Splits a project's search indexing into slots, or merges them, and says
/// which it did. A project the command does not apply to is an error, so a
/// script does not go on as if it had.
async fn split_or_merge(
    config: &ServerConfig,
    command: &IndexCommands,
) -> Result<(), OperationOutcomeError> {
    let repo = PGConnection::pool(services::get_pool(config).await.clone());
    let backend = config.search.lock_kind();
    let (IndexCommands::Split { tenant, project } | IndexCommands::Merge { tenant, project }) =
        command;
    let (tenant, project) = (
        TenantId::new(tenant.clone())?,
        ProjectId::new(project.clone())?,
    );
    let (changed, done, refused) = match command {
        IndexCommands::Split { .. } => (
            search_indexing::split_project(&repo, backend, &tenant, &project).await?,
            "is now indexed as slots",
            "does not exist or is split already",
        ),
        IndexCommands::Merge { .. } => (
            search_indexing::merge_project(&repo, backend, &tenant, &project).await?,
            "is now indexed as one run",
            "is not split",
        ),
    };
    let subject = format!(
        "Tenant '{tenant}' project '{}' ({backend})",
        project.as_ref()
    );
    if changed {
        println!("{subject} {done}.");
        Ok(())
    } else {
        Err(OperationOutcomeError::error(
            IssueType::invalid(),
            format!("{subject} {refused}."),
        ))
    }
}

async fn sweep_document_storage(
    config: &ServerConfig,
    older_than_hours: u64,
    dry_run: bool,
) -> Result<(), OperationOutcomeError> {
    let Some(storage) = document_storage::connect(config).await? else {
        return Err(OperationOutcomeError::error(
            IssueType::invalid(),
            "Document storage is off ([document_storage] backend = \"none\").".to_string(),
        ));
    };
    let repo = PGConnection::pool(services::get_pool(config).await.clone());

    let report = document_storage::sweep(
        &repo,
        storage.as_ref(),
        std::time::Duration::from_secs(older_than_hours.saturating_mul(60 * 60)),
        dry_run,
    )
    .await?;
    println!(
        "{}",
        serde_json::to_string_pretty(&report)
            .map_err(|e| OperationOutcomeError::error(IssueType::exception(), e.to_string()))?
    );
    Ok(())
}
