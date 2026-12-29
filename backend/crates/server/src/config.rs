use crate::document_storage::DocumentStorageConfig;
use derivative::Derivative;
use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::config::SearchConfig;
use haste_jwt::SupportedFHIRVersions;
use haste_repository::config::RepoConfig;
use haste_worker::async_jobs::AsyncJobWorkerConfig;
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct ServerConfig {
    /// Port on which the server listens.
    pub port: u16,
    /// Used for JWT signing/verification.
    pub certification_dir: PathBuf,
    /// Main root where the FHIR server is hosted.
    pub api_uri: String,
    /// Where to redirect for the hardcoded admin app.
    pub admin_app_redirect_uri: String,

    pub fhir: FHIRConfig,
    pub repo: RepoConfig,
    /// Where large `Binary.data` is kept instead of the resource rows. A table
    /// in the repository database unless configured otherwise.
    pub document_storage: DocumentStorageConfig,
    pub search: SearchConfig,
    pub email: Option<EmailConfig>,
    pub rate_limits: RateLimitsConfig,
    pub max_request_body_size: usize,
    pub monitoring: MonitoringConfig,
    pub security: SecurityConfig,
    pub operations: OperationsConfig,
    pub signup: SignupConfig,
    pub jobs: JobsConfig,
    pub packages: PackagesConfig,
    pub sql_on_fhir: SqlOnFhirConfig,
    pub terminology: TerminologyConfig,
    pub access_control: AccessControlConfig,
    pub deidentify: DeidentifyConfig,
}

/// De-identification.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct DeidentifyConfig {
    /// How long, in seconds, a server keeps what a `DeidentificationPolicy`
    /// compiles to before reading the policy again. A policy edited without a
    /// new version, or a policy it is based on, applies within this time. 0
    /// compiles the policy for every use.
    pub policy_cache_seconds: u64,
}

impl DeidentifyConfig {
    #[must_use]
    pub fn policy_cache_lifetime(&self) -> Duration {
        Duration::from_secs(self.policy_cache_seconds)
    }
}

impl Default for DeidentifyConfig {
    fn default() -> Self {
        Self {
            policy_cache_seconds: 30,
        }
    }
}

/// Access policies.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct AccessControlConfig {
    /// How long, in seconds, a server keeps which access policies apply to a
    /// principal, each policy's current version, the practitioner the
    /// principal's membership links and the values of its principal-scope
    /// attributes before looking them up again. A policy edited or deleted, an
    /// assignment removed, or a change to what an attribute finds (a care team
    /// joined or left) applies to requests within this time without a new
    /// token; a new assignment once it is also indexed. 0 looks them up for
    /// every request.
    pub policy_cache_seconds: u64,
}

impl AccessControlConfig {
    #[must_use]
    pub fn policy_cache_lifetime(&self) -> Duration {
        Duration::from_secs(self.policy_cache_seconds)
    }
}

impl Default for AccessControlConfig {
    fn default() -> Self {
        Self {
            policy_cache_seconds: 30,
        }
    }
}

/// Terminology. `ValueSet/$expand` and `$validate-code` build the whole
/// expansion of a value set, the value sets it includes among it, so an
/// expansion that would pass a limit is refused with `too-costly` rather than
/// answered with part of its concepts.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct TerminologyConfig {
    /// Most concepts one expansion holds, nested `contains` counted.
    pub max_expansion_concepts: usize,
    /// Most bytes the concepts of one expansion take as JSON, a character
    /// JSON escapes counted once. A concept can be large, and one included
    /// twice is copied twice.
    pub max_expansion_bytes: usize,
    /// Most value sets one expansion resolves through
    /// `compose.include.valueSet`, one resolved twice counted twice. Each can
    /// be a search.
    pub max_included_value_sets: usize,
    /// Most code systems one expansion resolves through
    /// `compose.include.system`, one included twice counted once. Each can be
    /// a search.
    pub max_included_code_systems: usize,
    /// Longest chain of `compose.include.valueSet` references one expansion
    /// follows.
    pub max_value_set_depth: usize,
}

impl TerminologyConfig {
    #[must_use]
    pub fn expansion_limits(&self) -> haste_fhir_terminology::client::ExpansionLimits {
        haste_fhir_terminology::client::ExpansionLimits {
            max_expansion_concepts: self.max_expansion_concepts,
            max_expansion_bytes: self.max_expansion_bytes,
            max_included_value_sets: self.max_included_value_sets,
            max_included_code_systems: self.max_included_code_systems,
            max_value_set_depth: self.max_value_set_depth,
        }
    }
}

impl Default for TerminologyConfig {
    fn default() -> Self {
        let limits = haste_fhir_terminology::client::ExpansionLimits::default();
        Self {
            max_expansion_concepts: limits.max_expansion_concepts,
            max_expansion_bytes: limits.max_expansion_bytes,
            max_included_value_sets: limits.max_included_value_sets,
            max_included_code_systems: limits.max_included_code_systems,
            max_value_set_depth: limits.max_value_set_depth,
        }
    }
}

/// SQL on FHIR. `$viewdefinition-run` answers synchronously with one table, so
/// a run that would pass a limit is refused with `too-costly` rather than
/// answered with part of the table.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct SqlOnFhirConfig {
    /// Most rows one run returns. A larger `_limit` is refused.
    pub max_rows: usize,
    /// Most resources one run reads from storage, earlier versions included.
    pub max_resources: usize,
    /// Most steps one run takes to build its rows: an expression evaluated, a
    /// select read on a node, or a column value written.
    pub max_steps: usize,
}

impl SqlOnFhirConfig {
    #[must_use]
    pub fn run_limits(&self) -> haste_sql_on_fhir::RunLimits {
        haste_sql_on_fhir::RunLimits {
            max_rows: self.max_rows,
            max_resources: self.max_resources,
            max_steps: self.max_steps,
        }
    }
}

impl Default for SqlOnFhirConfig {
    fn default() -> Self {
        let limits = haste_sql_on_fhir::RunLimits::default();
        Self {
            max_rows: limits.max_rows,
            max_resources: limits.max_resources,
            max_steps: limits.max_steps,
        }
    }
}

/// Asynchronous jobs: an operation invoked with `Prefer: respond-async` today,
/// Bulk Data exports next. The first three apply to the server's kick-off and
/// status endpoints; the rest to the worker that runs the jobs.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct JobsConfig {
    /// How long a finished job and its result stay available to poll, in
    /// seconds, and how long a job that never ran waits before it is cleared.
    pub retention_seconds: u64,
    /// Queued or running jobs one project may have at once. A kick-off past
    /// this is refused with `429 Too Many Requests`, as the Bulk Data
    /// specification allows.
    pub max_live_per_project: i64,
    /// What a polling client is told to wait, in seconds (`Retry-After`),
    /// while its job is still queued or running.
    pub retry_after_seconds: u64,
    /// How long one claim or lease renewal holds a job for a worker, in
    /// seconds. A worker that stops renewing for this long loses the job.
    pub lease_seconds: u64,
    /// How often an idle worker looks for queued jobs, in milliseconds.
    pub poll_interval_ms: u64,
    /// Jobs one worker runs at once.
    pub max_concurrent: usize,
    /// How often a worker sweeps abandoned and expired jobs, in seconds.
    pub maintenance_interval_seconds: u64,
}

impl JobsConfig {
    #[must_use]
    pub fn retention(&self) -> Duration {
        Duration::from_secs(self.retention_seconds)
    }

    #[must_use]
    pub fn worker_config(&self) -> AsyncJobWorkerConfig {
        AsyncJobWorkerConfig {
            poll_interval: Duration::from_millis(self.poll_interval_ms),
            lease_duration: Duration::from_secs(self.lease_seconds),
            max_concurrent_jobs: self.max_concurrent,
            maintenance_interval: Duration::from_secs(self.maintenance_interval_seconds),
            retention: self.retention(),
        }
    }
}

impl Default for JobsConfig {
    fn default() -> Self {
        Self {
            retention_seconds: 24 * 60 * 60,
            max_live_per_project: 10,
            retry_after_seconds: 5,
            lease_seconds: 60,
            poll_interval_ms: 1000,
            max_concurrent: 4,
            maintenance_interval_seconds: 60,
        }
    }
}

/// Installing FHIR packages (implementation guides) into a project with
/// `ImplementationGuide/$install`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct PackagesConfig {
    /// The package registry a package named by `name@version` is fetched
    /// from. It serves the npm-style API packages.fhir.org does and must be
    /// an https URL; a redirect is followed only within it. Empty turns off
    /// fetching, so packages can only be uploaded.
    pub registry_url: String,
    /// Packages not installed when another package depends on them: large
    /// terminology and cross-version packages, that would add thousands of
    /// resources to every project that installs an IG. Naming one in `$install` still
    /// installs it. The FHIR core packages are always skipped, as the server
    /// has them built in.
    pub skip_dependencies: Vec<String>,
    /// The largest package tarball fetched or uploaded, compressed, in bytes.
    pub max_package_bytes: u64,
    /// The most files one package may hold.
    pub max_files: usize,
    /// The most packages one install may fetch or upload, dependencies of
    /// dependencies included. A fetch that fails still counts.
    pub max_install_packages: usize,
    /// The most the packages of one install may unpack to together, uploads
    /// included, in bytes. It is enforced while unpacking. An install's peak
    /// memory is about four times what its packages unpack to.
    pub max_install_bytes: u64,
    /// Installs this server runs at once; one more is refused with 429. One
    /// install at the byte limit can peak near 800 MB, so the default is 1.
    pub max_concurrent_installs: usize,
    /// How often one Free tier tenant may start an install, in seconds;
    /// another within this time is refused with 429. 0 turns the wait off.
    pub free_tier_install_interval_seconds: u64,
    /// How often any Free tier tenant may start an install, all of them
    /// together, in seconds; another within this time is refused with 429.
    /// It keeps many Free tier tenants taking turns from holding the
    /// install slot, so set it well above how long one install takes.
    /// 0 turns the wait off.
    pub free_tier_shared_install_interval_seconds: u64,
}

impl Default for PackagesConfig {
    fn default() -> Self {
        Self {
            registry_url: "https://packages.fhir.org".to_string(),
            skip_dependencies: [
                "hl7.terminology",
                "hl7.terminology.r4",
                "hl7.terminology.r5",
                "us.nlm.vsac",
                "us.cdc.phinvads",
                "hl7.fhir.uv.xver-r5.r4",
                "hl7.fhir.uv.xver-r4b.r4",
                "hl7.fhir.uv.xver-r3.r4",
                "hl7.fhir.uv.xver-r2.r4",
            ]
            .map(str::to_string)
            .to_vec(),
            max_package_bytes: 20 * 1024 * 1024,
            max_files: 20_000,
            max_install_packages: 50,
            max_install_bytes: 200 * 1024 * 1024,
            max_concurrent_installs: 1,
            free_tier_install_interval_seconds: 120,
            free_tier_shared_install_interval_seconds: 60,
        }
    }
}

/// Sign-up and login at `/auth/signup` and `/auth/login`.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct SignupConfig {
    /// Whether a visitor may create a tenant for themselves. If `false`,
    /// `/auth/signup` is closed and tenants come only from
    /// `admin tenant create`. Login is unaffected.
    pub enabled: bool,
    /// Optional Cloudflare Turnstile bot check on the email form.
    pub turnstile: Option<TurnstileConfig>,
}

#[derive(Derivative, Clone, Deserialize, Serialize)]
#[derivative(Debug)]
pub struct TurnstileConfig {
    /// Public key rendered into the widget.
    pub site_key: String,
    /// Server-side key used to verify the widget's token.
    #[derivative(Debug = "ignore")]
    pub secret_key: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct SecurityConfig {
    pub publicize_fhir_metadata: bool,
    pub mfa: MFAConfig,
    pub encryption: SecretProviderConfig,
    pub aes_key: Option<String>,
    /// The names of platform keys that no longer wrap and still unwrap: the
    /// ones `aes_key` replaced, until `admin keys rewrap` has moved every
    /// tenant key off them.
    pub retired_aes_keys: Vec<String>,
    /// The platform key, said with its kind: a key in AWS KMS, or a local
    /// key. When set, it wraps the tenant keys instead of `aes_key`, which
    /// then only unwraps what it wrapped.
    pub platform_key: Option<PlatformKey>,
    /// The platform keys that no longer wrap and still unwrap, each with its
    /// kind, as `retired_aes_keys` are for local keys.
    pub retired_platform_keys: Vec<PlatformKey>,
    pub certification_key: Option<String>,
}

/// A key that wraps tenant keys, with what its kind needs to be used.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum PlatformKey {
    /// A key the secrets provider (`security.encryption`) holds.
    Local(LocalKeyConfig),
    /// A symmetric key in AWS KMS, which it never leaves.
    AwsKms(AwsKmsKeyConfig),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct LocalKeyConfig {
    /// The name the secrets provider holds the key under.
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct AwsKmsKeyConfig {
    /// The key, as KMS takes it: its ARN. The region is read from it.
    pub key_id: String,
}

impl PlatformKey {
    fn local(name: &str) -> Self {
        PlatformKey::Local(LocalKeyConfig {
            name: name.to_owned(),
        })
    }

    /// What each tenant key this key wraps is stored with.
    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            PlatformKey::Local(LocalKeyConfig { name }) => name,
            PlatformKey::AwsKms(AwsKmsKeyConfig { key_id }) => key_id,
        }
    }
}

impl SecurityConfig {
    /// The platform key that wraps tenant keys: `platform_key` when set,
    /// otherwise the local key `aes_key` names. `None` when neither is.
    #[must_use]
    pub fn platform_key(&self) -> Option<PlatformKey> {
        self.platform_key
            .clone()
            .or_else(|| self.aes_key.as_deref().map(PlatformKey::local))
    }

    /// The platform keys that only unwrap what they wrapped: the retired
    /// ones, and `aes_key` while `platform_key` wraps in its place.
    pub fn retired_platform_keys(&self) -> impl Iterator<Item = PlatformKey> + '_ {
        self.platform_key
            .iter()
            .flat_map(|_| &self.aes_key)
            .chain(&self.retired_aes_keys)
            .map(String::as_str)
            .map(PlatformKey::local)
            .chain(self.retired_platform_keys.iter().cloned())
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct MFAConfig {
    pub max_credentials_per_user: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct OperationsConfig {
    /// Number of dedicated OS threads in the pool that executes custom
    /// (tenant-authored) FHIR operation scripts in isolated Deno/V8
    /// sandboxes. Each thread handles one script invocation at a time, so
    /// this is a hard ceiling on how many custom operations can run
    /// concurrently. Defaults to roughly half the host's available
    /// parallelism.
    pub deno_pool_threads: usize,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
#[derive(Default)]
pub struct MonitoringConfig {
    pub audit_enabled: bool,
    pub ip_source: IpSource,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SecretProviderConfig {
    Environment { prefix: Option<String> },
    GCP { project_id: String },
    AWS { region: String },
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct FHIRConfig {
    /// Max delete limit for type-delete and system-delete operations.
    pub delete_limit: u64,
    /// Most distinct conditional references (`Type?search`) one transaction may
    /// resolve; a bundle above this is refused. Each is a search, so it caps a
    /// transaction's search work. The largest Synthea sample patient has 19.
    pub max_conditional_references: usize,
    /// How many of a transaction's conditional-reference searches run at once.
    /// Kept below `search.max_connections` (default 20) so one transaction
    /// cannot monopolize the shared search pool. 0 is treated as 1.
    pub conditional_reference_concurrency: usize,
    /// The FHIR versions projects are created and served as: every version,
    /// `["r4", "r5"]`, by default; `["r4"]` serves R4 alone. A project of a
    /// version not listed is refused. The list must hold `r4`, the version of
    /// every `system` project, or the server does not start.
    pub versions: Vec<SupportedFHIRVersions>,
}

impl FHIRConfig {
    /// The versions served, oldest first: the routes of each are registered.
    pub fn served(&self) -> impl Iterator<Item = &'static SupportedFHIRVersions> + '_ {
        SupportedFHIRVersions::ALL
            .iter()
            .filter(|version| self.versions.contains(version))
    }

    /// `Ok` when projects of `version` are created and served.
    ///
    /// # Errors
    ///
    /// `not-supported` when `versions` does not list it.
    pub fn check_served(
        &self,
        version: &SupportedFHIRVersions,
    ) -> Result<(), OperationOutcomeError> {
        if self.versions.contains(version) {
            Ok(())
        } else {
            Err(OperationOutcomeError::error(
                IssueType::not_supported(),
                format!("FHIR {version} is not served by this server."),
            ))
        }
    }

    /// Checks that `versions` holds the `system` project's.
    ///
    /// # Errors
    ///
    /// Names the version that is missing.
    pub fn check_versions(&self) -> Result<(), OperationOutcomeError> {
        let system = SupportedFHIRVersions::SYSTEM_PROJECT;
        if self.versions.contains(&system) {
            Ok(())
        } else {
            Err(OperationOutcomeError::error(
                IssueType::invalid(),
                format!("fhir.versions must list {system}, the version of every system project."),
            ))
        }
    }
}

#[derive(Derivative, Clone, Deserialize, Serialize)]
#[derivative(Debug)]
#[serde(tag = "backend", rename_all = "snake_case")]
pub enum EmailConfig {
    SendGrid {
        #[derivative(Debug = "ignore")]
        api_key: String,
        #[derivative(Debug = "ignore")]
        from_address: String,
    },
    /// Logs each message instead of sending it. For local development.
    Log,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default)]
pub struct RateLimitsConfig {
    pub rate_limit_subscription_tiers: Option<[usize; 4]>,
    pub rate_limit_window_seconds: u64,
    pub rate_limit_operation_points: u32,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum IpSource {
    #[default]
    ConnectInfo,
    CfConnectingIp,
    XRealIp,
}

impl Default for FHIRConfig {
    fn default() -> Self {
        Self {
            delete_limit: 100,
            max_conditional_references: 100,
            conditional_reference_concurrency: 12,
            versions: SupportedFHIRVersions::ALL.to_vec(),
        }
    }
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: 3000,
            certification_dir: PathBuf::from("certifications"),
            api_uri: "http://localhost:3000".into(),
            admin_app_redirect_uri: "http://*.localhost:3001".into(),
            fhir: FHIRConfig::default(),
            repo: RepoConfig::default(),
            document_storage: DocumentStorageConfig::default(),
            search: SearchConfig::default(),
            email: None,
            max_request_body_size: 4 * 1024 * 1024,
            rate_limits: RateLimitsConfig::default(),
            monitoring: MonitoringConfig::default(),
            security: SecurityConfig::default(),
            operations: OperationsConfig::default(),
            signup: SignupConfig::default(),
            jobs: JobsConfig::default(),
            packages: PackagesConfig::default(),
            sql_on_fhir: SqlOnFhirConfig::default(),
            terminology: TerminologyConfig::default(),
            access_control: AccessControlConfig::default(),
            deidentify: DeidentifyConfig::default(),
        }
    }
}

impl Default for SignupConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            turnstile: None,
        }
    }
}

impl Default for RateLimitsConfig {
    fn default() -> Self {
        Self {
            rate_limit_subscription_tiers: None,
            rate_limit_window_seconds: haste_subscription::REQUEST_BUDGET_WINDOW_MINUTES * 60,
            rate_limit_operation_points: 100,
        }
    }
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            publicize_fhir_metadata: true,
            mfa: MFAConfig::default(),
            encryption: SecretProviderConfig::default(),
            aes_key: None,
            retired_aes_keys: Vec::new(),
            platform_key: None,
            retired_platform_keys: Vec::new(),
            certification_key: None,
        }
    }
}

impl Default for MFAConfig {
    fn default() -> Self {
        Self {
            max_credentials_per_user: 1,
        }
    }
}

impl Default for OperationsConfig {
    fn default() -> Self {
        let available = std::thread::available_parallelism()
            .map(std::num::NonZeroUsize::get)
            .unwrap_or(4);

        Self {
            deno_pool_threads: (available / 2).max(2),
        }
    }
}

impl Default for SecretProviderConfig {
    fn default() -> Self {
        Self::Environment {
            prefix: Some("HASTE_SECRET_".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use SupportedFHIRVersions::{R4, R5};

    fn fhir(versions: &[SupportedFHIRVersions]) -> FHIRConfig {
        FHIRConfig {
            versions: versions.to_vec(),
            ..FHIRConfig::default()
        }
    }

    fn security(change: impl FnOnce(&mut SecurityConfig)) -> SecurityConfig {
        let mut security = SecurityConfig::default();
        change(&mut security);
        security
    }

    fn local(name: &str) -> PlatformKey {
        PlatformKey::Local(LocalKeyConfig {
            name: name.to_string(),
        })
    }

    fn aws_kms(key_id: &str) -> PlatformKey {
        PlatformKey::AwsKms(AwsKmsKeyConfig {
            key_id: key_id.to_string(),
        })
    }

    #[test]
    fn the_local_key_wraps_unless_a_platform_key_is_set() {
        let none = security(|_| {});
        assert_eq!(none.platform_key(), None);
        assert_eq!(none.retired_platform_keys().count(), 0);

        let local_only = security(|security| {
            security.aes_key = Some("AES_KEY_2".to_string());
            security.retired_aes_keys = vec!["AES_KEY".to_string()];
        });
        assert_eq!(local_only.platform_key(), Some(local("AES_KEY_2")));
        assert_eq!(
            local_only.retired_platform_keys().collect::<Vec<_>>(),
            [local("AES_KEY")]
        );
    }

    /// With a platform key set, the local key stops wrapping and still
    /// unwraps, without being listed as retired.
    #[test]
    fn a_platform_key_wraps_in_place_of_the_local_key() {
        let moved = security(|security| {
            security.aes_key = Some("AES_KEY_2".to_string());
            security.retired_aes_keys = vec!["AES_KEY".to_string()];
            security.platform_key = Some(aws_kms("arn:aws:kms:eu-west-1:1:key/new"));
            security.retired_platform_keys = vec![aws_kms("arn:aws:kms:eu-west-1:1:key/old")];
        });
        assert_eq!(
            moved.platform_key(),
            Some(aws_kms("arn:aws:kms:eu-west-1:1:key/new"))
        );
        assert_eq!(
            moved.retired_platform_keys().collect::<Vec<_>>(),
            [
                local("AES_KEY_2"),
                local("AES_KEY"),
                aws_kms("arn:aws:kms:eu-west-1:1:key/old"),
            ]
        );

        // Back to a local key: the KMS key is listed as retired, whichever
        // setting names the local key.
        for back in [
            security(|security| {
                security.aes_key = Some("AES_KEY_3".to_string());
                security.retired_platform_keys = vec![aws_kms("arn:aws:kms:eu-west-1:1:key/new")];
            }),
            security(|security| {
                security.platform_key = Some(local("AES_KEY_3"));
                security.retired_platform_keys = vec![aws_kms("arn:aws:kms:eu-west-1:1:key/new")];
            }),
        ] {
            assert_eq!(back.platform_key(), Some(local("AES_KEY_3")));
            assert_eq!(
                back.retired_platform_keys().collect::<Vec<_>>(),
                [aws_kms("arn:aws:kms:eu-west-1:1:key/new")]
            );
        }
    }

    /// A platform key is a table with its kind as `type`.
    #[test]
    fn a_platform_key_is_read_by_its_type() {
        let security: SecurityConfig = serde_json::from_value(serde_json::json!({
            "aes_key": "AES_KEY",
            "platform_key": { "type": "aws_kms", "key_id": "arn:aws:kms:eu-west-1:1:key/new" },
            "retired_platform_keys": [
                { "type": "local", "name": "AES_KEY_0" },
                { "type": "aws_kms", "key_id": "arn:aws:kms:eu-west-1:1:key/old" },
            ],
        }))
        .unwrap();

        assert_eq!(
            security.platform_key(),
            Some(aws_kms("arn:aws:kms:eu-west-1:1:key/new"))
        );
        assert_eq!(
            security.retired_platform_keys().collect::<Vec<_>>(),
            [
                local("AES_KEY"),
                local("AES_KEY_0"),
                aws_kms("arn:aws:kms:eu-west-1:1:key/old"),
            ]
        );

        for unreadable in [
            serde_json::json!({ "platform_key": { "type": "gcp_kms", "key_id": "k" } }),
            serde_json::json!({ "platform_key": { "type": "aws_kms" } }),
            serde_json::json!({ "platform_key": { "key_id": "k" } }),
        ] {
            assert!(serde_json::from_value::<SecurityConfig>(unreadable).is_err());
        }
    }

    #[test]
    fn every_version_is_served_by_default() {
        let config = FHIRConfig::default();

        assert!(config.check_versions().is_ok());
        assert_eq!(config.served().collect::<Vec<_>>(), [&R4, &R5]);
        assert!(config.check_served(&R4).is_ok());
        assert!(config.check_served(&R5).is_ok());
    }

    #[test]
    fn a_version_left_out_is_not_served() {
        let config = fhir(&[R4]);

        assert!(config.check_versions().is_ok());
        assert_eq!(config.served().collect::<Vec<_>>(), [&R4]);
        assert!(config.check_served(&R5).is_err());
    }

    #[test]
    fn versions_are_served_oldest_first_whatever_the_order_listed() {
        let config = fhir(&[R5, R4]);

        assert!(config.check_versions().is_ok());
        assert_eq!(config.served().collect::<Vec<_>>(), [&R4, &R5]);
    }

    #[test]
    fn the_system_projects_version_must_be_served() {
        assert!(fhir(&[]).check_versions().is_err());
        assert!(fhir(&[R5]).check_versions().is_err());
    }

    #[test]
    fn versions_are_read_by_name() {
        let config: FHIRConfig =
            serde_json::from_value(serde_json::json!({ "versions": ["r4", "r5"] })).unwrap();

        assert_eq!(config.versions, [R4, R5]);
        assert_eq!(config.delete_limit, FHIRConfig::default().delete_limit);
    }
}
