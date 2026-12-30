//! `ImplementationGuide/$install` and `ImplementationGuide/$uninstall`: FHIR
//! packages (implementation guides) installed into a project.
//!
//! A package's conformance resources are written to the project under their
//! package ids, each tagged with the package: [`PACKAGE_TAG_SYSTEM`], the
//! package name as the code and its version as the coding's version. The
//! package itself is recorded as an `ImplementationGuide` whose id is the
//! package name and whose `definition.resource` lists what was written. A
//! later install or uninstall reads that record to find what to replace or
//! delete, so neither depends on the search index having caught up.
//!
//! Everything one install writes or deletes goes through the caller's client
//! in one transaction: access control, plan limits and auditing apply to
//! each resource, and a failure leaves the project as it was.

use crate::{
    config::PackagesConfig,
    fhir_client::{
        middleware::{Backend, operations::ServerOperationContext},
        resolver,
    },
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use haste_fhir_client::request::InvocationRequest;
use haste_fhir_generated_ops::shared::{
    HasteHealthImplementationguideInstall as Install,
    HasteHealthImplementationguideUninstall as Uninstall,
};
use haste_fhir_model::{AnyResourceType, FHIRRelease, Resource, terminology::IssueType};
use haste_fhir_model::{
    Bundle, BundleEntry,
    shared::generated::resources::{BundleEntryRequest, OperationOutcomeIssue},
    terminology::{BoundCode, BundleType, FHIRVersion, HttpVerb, IssueSeverity},
    types::{Coding, FHIRCode, FHIRInteger, FHIRString, FHIRUri, Meta},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_ops::OperationExecutor;
use haste_fhir_package::{Limits, Manifest, Package, PackageError, PackageFile, PackageSpec};
use haste_jwt::{ProjectId, ResourceId, TenantId, claims::SubscriptionTier};
use haste_rate_limit::{RateLimit, RateLimitError};
use haste_reflect::MetaValue;
use haste_repository::fhir::FHIRRepository;
use haste_subscription::{InstallBudget, ResourceLimit};
use std::{
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    sync::OnceLock,
};
use tokio::sync::{Semaphore, SemaphorePermit};

mod r4;
mod r5;

/// The `meta.tag` system marking a resource as installed from a package.
pub const PACKAGE_TAG_SYSTEM: &str = "https://haste.health/fhir/CodeSystem/fhir-package";

/// The conformance resource types installed from a package. HAPI's default
/// set, without Subscription: an installed Subscription would start sending
/// notifications.
const INSTALL_TYPES: [AnyResourceType; 6] = [
    AnyResourceType::StructureDefinition,
    AnyResourceType::ValueSet,
    AnyResourceType::CodeSystem,
    AnyResourceType::SearchParameter,
    AnyResourceType::ConceptMap,
    AnyResourceType::NamingSystem,
];

/// Example resource types never installed, as they would change what the
/// server does rather than add data: custom operations, subscriptions,
/// search parameters, and Haste Health's own administrative types.
const EXAMPLE_SKIP_TYPES: [AnyResourceType; 14] = [
    AnyResourceType::OperationDefinition,
    AnyResourceType::Subscription,
    AnyResourceType::SearchParameter,
    AnyResourceType::ImplementationGuide,
    AnyResourceType::AccessPolicyV2,
    AnyResourceType::AccessPolicyV2Assignment,
    AnyResourceType::AccessPolicyV3,
    AnyResourceType::AccessPolicyV3Assignment,
    AnyResourceType::ClientApplication,
    AnyResourceType::DeidentificationPolicy,
    AnyResourceType::IdentityProvider,
    AnyResourceType::Membership,
    AnyResourceType::Project,
    AnyResourceType::User,
];

/// The most warnings one response lists; the rest are counted.
const MAX_ISSUES: usize = 200;

/// The FHIR core packages (`hl7.fhir.r4.core`, `hl7.fhir.r5.core`, ...) and
/// their companions: the server has the project's release built in, and the
/// others are for other releases.
fn is_core_package(name: &str) -> bool {
    name.starts_with("hl7.fhir.r")
        && [".core", ".examples", ".expansions", ".elements"]
            .iter()
            .any(|suffix| name.ends_with(suffix))
}

/// Whether a package is for `release`, the project's: it names the release
/// (`r4`) or a version of it (`4.0.1`). A package that does not say is given
/// the benefit of the doubt.
fn is_for(release: FHIRRelease, manifest: &Manifest) -> bool {
    // Any patch of the release will do: `4.0.1` is read as `4.0`.
    let minor = release
        .version()
        .rsplit_once('.')
        .map_or(release.version(), |(minor, _)| minor);
    manifest.fhir_versions.is_empty()
        || manifest.fhir_versions.iter().any(|version| {
            version.starts_with(minor) || version.eq_ignore_ascii_case(release.name())
        })
}

/// The id of the `ImplementationGuide` recording package `name`: the name,
/// limited to the characters and length an id allows.
fn record_id(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '.') {
                c
            } else {
                '-'
            }
        })
        .take(64)
        .collect()
}

/// The FHIR version `version` names, as a code of `release`: `5.0.0` is one
/// from R5 on. Read as a value of the release, since only reading one knows
/// the codes a release added.
fn fhir_version(release: FHIRRelease, version: &str) -> Option<BoundCode<FHIRVersion>> {
    release.parse_value_as(version.into()).ok()
}

fn fhir_string(value: impl Into<String>) -> Box<FHIRString> {
    Box::new(FHIRString {
        value: Some(value.into()),
        ..Default::default()
    })
}

fn package_coding(manifest: &Manifest) -> Coding {
    Coding {
        system: Some(Box::new(FHIRUri {
            value: Some(PACKAGE_TAG_SYSTEM.to_string()),
            ..Default::default()
        })),
        version: Some(fhir_string(manifest.version.clone())),
        code: Some(Box::new(FHIRCode {
            value: Some(manifest.name.clone()),
            ..Default::default()
        })),
        ..Default::default()
    }
}

fn meta(resource: &Resource) -> Option<&Meta> {
    resource
        .get_field("meta")
        .and_then(|meta| meta.as_any().downcast_ref::<Meta>())
}

/// The package that installed `resource`, from its tag.
fn installed_by(resource: &Resource) -> Option<&str> {
    package_tag(meta(resource))
}

/// The package named by a package tag in `meta`.
fn package_tag(meta: Option<&Meta>) -> Option<&str> {
    meta?
        .tag
        .as_ref()?
        .iter()
        .find(|tag| {
            tag.system
                .as_ref()
                .and_then(|system| system.value.as_deref())
                == Some(PACKAGE_TAG_SYSTEM)
        })
        .and_then(|tag| tag.code.as_ref())
        .and_then(|code| code.value.as_deref())
}

fn canonical_url(resource: &Resource) -> Option<&str> {
    resource
        .get_field("url")
        .and_then(|url| url.as_any().downcast_ref::<FHIRUri>())
        .and_then(|url| url.value.as_deref())
}

/// Tags `resource` as installed from the package, replacing any package tag
/// it came with.
fn tag(resource: &mut Resource, manifest: &Manifest) -> Result<(), OperationOutcomeError> {
    let meta = resource
        .get_field_mut("meta")
        .and_then(|meta| {
            let meta: &mut dyn std::any::Any = meta;
            meta.downcast_mut::<Option<Box<Meta>>>()
        })
        .ok_or_else(|| {
            OperationOutcomeError::fatal(
                IssueType::exception(),
                "A package resource has no meta element.".to_string(),
            )
        })?;
    let tags = meta
        .get_or_insert_with(Box::default)
        .tag
        .get_or_insert_with(Vec::new);
    tags.retain(|tag| {
        tag.system
            .as_ref()
            .and_then(|system| system.value.as_deref())
            != Some(PACKAGE_TAG_SYSTEM)
    });
    tags.push(package_coding(manifest));
    Ok(())
}

fn entry(method: BoundCode<HttpVerb>, key: &Key, resource: Option<Resource>) -> BundleEntry {
    BundleEntry {
        resource: resource.map(Box::new),
        request: Some(BundleEntryRequest {
            method,
            url: Box::new(format!("{}/{}", key.0.as_ref(), key.1).into()),
            ..Default::default()
        }),
        ..Default::default()
    }
}

/// A resource in the project: its type and id.
type Key = (AnyResourceType, String);

/// The resources a package record lists in `definition.resource`, each of a
/// resource type of `release`.
fn record_resources(release: FHIRRelease, record: &Resource) -> Vec<Key> {
    record
        .as_implementation_guide()
        .map(|guide| guide.resource_references())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|reference| {
            let (resource_type, id) = reference.split_once('/')?;
            Some((
                AnyResourceType::parse(release, resource_type).ok()?,
                id.to_string(),
            ))
        })
        .collect()
}

/// The project's record of package `name`, if it is installed.
async fn installed_record<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: &TenantId,
    project: &ProjectId,
    name: &str,
) -> Result<Option<Resource>, OperationOutcomeError> {
    let record = context
        .state
        .repo
        .read_latest(
            tenant,
            project,
            &AnyResourceType::ImplementationGuide,
            &ResourceId::new(record_id(name)),
        )
        .await?;
    Ok(record.filter(|record| {
        record
            .as_implementation_guide()
            .is_some_and(|guide| guide.package_id() == Some(name))
            && installed_by(record) == Some(name)
    }))
}

/// The current version of each of `keys` in the project, by key.
async fn read_existing<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: &TenantId,
    project: &ProjectId,
    keys: Vec<Key>,
) -> Result<HashMap<Key, Resource>, OperationOutcomeError> {
    let keys = keys
        .into_iter()
        .collect::<HashSet<_>>()
        .into_iter()
        .map(|(resource_type, id)| (resource_type, ResourceId::new(id)))
        .collect::<Vec<_>>();
    let mut existing = HashMap::new();
    for chunk in keys.chunks(1000) {
        for resource in context
            .state
            .repo
            .read_latest_many(tenant, project, chunk)
            .await?
        {
            if let Some(id) = resource.id().clone() {
                existing.insert((resource.resource_type(), id), resource);
            }
        }
    }
    Ok(existing)
}

/// What an install reports back.
#[derive(Default)]
struct Report {
    packages: Vec<Install::OutputPackage>,
    issues: Vec<OperationOutcomeIssue>,
    omitted_issues: usize,
}

impl Report {
    fn warn(&mut self, diagnostic: String) {
        if self.issues.len() >= MAX_ISSUES {
            self.omitted_issues += 1;
            return;
        }
        self.issues.push(OperationOutcomeIssue {
            severity: IssueSeverity::warning(),
            code: IssueType::informational(),
            diagnostics: Some(fhir_string(diagnostic)),
            ..Default::default()
        });
    }

    fn skip(&mut self, name: &str, version: &str, reason: String) {
        self.packages.push(Install::OutputPackage {
            name: *fhir_string(name),
            version: *fhir_string(version),
            status: FHIRCode {
                value: Some("skipped".to_string()),
                ..Default::default()
            },
            previousVersion: None,
            resources: None,
            reason: Some(*fhir_string(reason)),
        });
    }
}

/// A package chosen for installation.
struct Selected {
    package: Package,
    /// Named or uploaded by the caller, rather than pulled in as a
    /// dependency. Only these have their examples installed.
    requested: bool,
    /// The project's record of the version installed before, if any.
    previous: Option<Resource>,
}

/// Where a package to consider comes from.
enum Source {
    /// The name of an upload.
    Uploaded(String),
    Named(PackageSpec),
    Dependency {
        name: String,
        version: String,
    },
}

/// Fetches `name` from the configured registry and reads it within `limits`.
async fn fetch<B: Backend>(
    context: &ServerOperationContext<B>,
    name: &str,
    version: Option<&str>,
    limits: &Limits,
) -> Result<Package, PackageError> {
    let config = &context.state.config.packages;
    let version = haste_fhir_package::resolve_version(&config.registry_url, name, version).await?;
    let bytes = haste_fhir_package::download(
        &config.registry_url,
        name,
        &version,
        config.max_package_bytes,
    )
    .await?;
    haste_fhir_package::read(&bytes, limits)
}

fn decode_upload(
    content: &str,
    config: &PackagesConfig,
    usage: &Usage,
) -> Result<Package, OperationOutcomeError> {
    let content = content
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect::<String>();
    // Base64 is 4 characters for 3 bytes.
    if (content.len() as u64) / 4 * 3 > config.max_package_bytes {
        return Err(package_error(
            PackageError::TooLarge(config.max_package_bytes),
            usage,
            config,
        ));
    }
    let bytes = STANDARD.decode(content).map_err(|e| {
        OperationOutcomeError::error(
            IssueType::invalid(),
            format!("npmContent is not valid base64: {e}"),
        )
    })?;
    let package = haste_fhir_package::read(&bytes, &read_limits(usage, config))
        .map_err(|e| package_error(e, usage, config))?;
    if !haste_fhir_package::valid_name(&package.manifest.name) {
        return Err(PackageError::InvalidName(package.manifest.name.clone()).into());
    }
    if !haste_fhir_package::valid_version(&package.manifest.version) {
        return Err(PackageError::InvalidVersion(package.manifest.version.clone()).into());
    }
    Ok(package)
}

/// Unmetered installs running at once on this server.
static INSTALLS: OnceLock<Semaphore> = OnceLock::new();

/// Metered installs run one at a time, apart from [`INSTALLS`]: tenants of a
/// plan anyone can sign up to never hold a place another plan's install
/// could use.
static METERED_INSTALLS: Semaphore = Semaphore::const_new(1);

/// The install refused with 429, as its place is taken.
fn busy() -> OperationOutcomeError {
    OperationOutcomeError::error(
        IssueType::throttled(),
        "The server is busy installing other packages. Try again in a minute.".to_string(),
    )
}

/// A place among the unmetered installs this server runs at once
/// (`packages.max_concurrent_installs`), or 429 when they are all taken: an
/// install can hold a few hundred MB while it runs.
fn install_permit(
    config: &PackagesConfig,
) -> Result<SemaphorePermit<'static>, OperationOutcomeError> {
    INSTALLS
        .get_or_init(|| Semaphore::new(config.max_concurrent_installs))
        .try_acquire()
        .map_err(|_| busy())
}

/// The place in `installs` for `tenant`'s metered install, or 429 when the
/// tenant started one within `interval` seconds or the place is taken. The
/// tenant's turn is its own: no other tenant's requests use it up, and one
/// refused for the place gets it back. An install that then fails has still
/// had its turn, as the server did its work.
async fn metered_permit(
    rate_limit: &dyn RateLimit,
    installs: &'static Semaphore,
    tenant: &TenantId,
    interval: u64,
    plan: &str,
) -> Result<SemaphorePermit<'static>, OperationOutcomeError> {
    let turn = format!("package_install:{}", tenant.as_ref());
    let window = i32::try_from(interval).unwrap_or(i32::MAX);
    // One point each `interval` seconds. Before the place is asked for, so the
    // requests this refuses never hold it.
    match rate_limit.check_uncached(&turn, 1, 1, window).await {
        Ok(_) => {}
        Err(RateLimitError::Exceeded { .. }) => {
            return Err(OperationOutcomeError::error(
                IssueType::throttled(),
                format!(
                    "The {plan} plan allows one package install every {}. Try again later.",
                    describe_seconds(interval)
                ),
            ));
        }
        Err(RateLimitError::Error(message)) => {
            tracing::error!("Package install rate limit error: {message}");
            return Err(OperationOutcomeError::fatal(
                IssueType::exception(),
                "Failed to process rate limit".to_string(),
            ));
        }
    }
    match installs.try_acquire() {
        Ok(permit) => Ok(permit),
        Err(_) => {
            // The store's count stops at zero, so a turn given back once its
            // interval has ended adds nothing to the next.
            if let Err(RateLimitError::Error(message)) =
                rate_limit.check_uncached(&turn, 1, -1, window).await
            {
                tracing::error!("Package install turn could not be given back: {message}");
            }
            Err(busy())
        }
    }
}

/// `seconds` for a message: whole minutes when it is, else seconds.
fn describe_seconds(seconds: u64) -> String {
    match seconds {
        1 => "second".to_string(),
        60 => "minute".to_string(),
        seconds if seconds.is_multiple_of(60) => format!("{} minutes", seconds / 60),
        seconds => format!("{seconds} seconds"),
    }
}

/// What one install has used so far, and the most it may: what the server
/// allows any install (`packages.max_install_packages`,
/// `packages.max_install_bytes`) or what the caller's plan allows its own,
/// whichever is less.
struct Usage {
    packages: usize,
    bytes: u64,
    max_packages: usize,
    max_bytes: u64,
    /// The caller's plan, named when a limit refused is its own.
    plan: &'static str,
}

impl Usage {
    fn new(config: &PackagesConfig, budget: InstallBudget, plan: &'static str) -> Self {
        let (max_packages, max_bytes) = match budget {
            InstallBudget::Metered {
                max_packages,
                max_bytes,
                ..
            } => (
                max_packages.min(config.max_install_packages),
                max_bytes.min(config.max_install_bytes),
            ),
            InstallBudget::Unmetered => (config.max_install_packages, config.max_install_bytes),
        };
        Self {
            packages: 0,
            bytes: 0,
            max_packages,
            max_bytes,
            plan,
        }
    }

    /// Whose limit a refusal names: the plan's when it is `below` the
    /// server's, else the server's `setting`.
    fn limit(&self, below: bool, setting: &str) -> String {
        if below {
            format!("the limit of the {} plan", self.plan)
        } else {
            format!("the limit is {setting}")
        }
    }
}

/// Counts one more package fetched or uploaded, refusing the install past
/// its limit.
fn count_package(usage: &mut Usage, config: &PackagesConfig) -> Result<(), OperationOutcomeError> {
    usage.packages += 1;
    if usage.packages > usage.max_packages {
        return Err(limit_error(format!(
            "This install needs more than {} packages, counting their dependencies. \
             Install fewer at once, or turn off 'dependencies' ({}).",
            usage.max_packages,
            usage.limit(
                usage.max_packages < config.max_install_packages,
                "packages.max_install_packages"
            )
        )));
    }
    Ok(())
}

/// Limits for reading the install's next package: what is left of its byte
/// budget, so its packages together never unpack past it.
fn read_limits(usage: &Usage, config: &PackagesConfig) -> Limits {
    Limits {
        max_uncompressed_bytes: usage.max_bytes.saturating_sub(usage.bytes),
        max_files: config.max_files,
    }
}

/// `bytes` for a message: whole MiB when it is, else bytes.
fn describe_bytes(bytes: u64) -> String {
    const MIB: u64 = 1024 * 1024;
    if bytes >= MIB && bytes.is_multiple_of(MIB) {
        format!("{} MiB", bytes / MIB)
    } else {
        format!("{bytes} bytes")
    }
}

/// A request that asks for more than one install may take: 422, as it is
/// well formed but past this server's limits.
fn limit_error(diagnostic: String) -> OperationOutcomeError {
    as_limit(&OperationOutcomeError::error(
        IssueType::too_costly(),
        diagnostic,
    ))
}

/// `error` answered with 422 rather than the status its issue code maps to.
fn as_limit(error: &OperationOutcomeError) -> OperationOutcomeError {
    OperationOutcomeError::unprocessable(error.outcome().clone())
}

/// The install refused for unpacking past its byte budget.
fn over_budget(usage: &Usage, config: &PackagesConfig) -> OperationOutcomeError {
    limit_error(format!(
        "The packages in this install unpack to more than {} together, counting their \
         dependencies. Install fewer at once, or turn off 'dependencies' ({}).",
        describe_bytes(usage.max_bytes),
        usage.limit(
            usage.max_bytes < config.max_install_bytes,
            "packages.max_install_bytes"
        )
    ))
}

/// A package error as the install's error: a package that unpacks past what
/// is left of the budget refuses the whole install.
fn package_error(
    error: PackageError,
    usage: &Usage,
    config: &PackagesConfig,
) -> OperationOutcomeError {
    match error {
        PackageError::TooLargeUnpacked(_) => over_budget(usage, config),
        error @ (PackageError::TooLarge(_) | PackageError::TooManyFiles(_)) => {
            as_limit(&error.into())
        }
        error => error.into(),
    }
}

/// Fetches a dependency within the install's limits. `None` when it cannot
/// be fetched, which is reported as a skip; going past the limits refuses
/// the install.
async fn fetch_dependency<B: Backend>(
    context: &ServerOperationContext<B>,
    name: &str,
    version: &str,
    usage: &mut Usage,
    report: &mut Report,
) -> Result<Option<Package>, OperationOutcomeError> {
    let config = &context.state.config.packages;
    count_package(usage, config)?;
    match fetch(context, name, Some(version), &read_limits(usage, config)).await {
        Ok(package) => {
            usage.bytes += package.unpacked_bytes;
            Ok(Some(package))
        }
        Err(PackageError::TooLargeUnpacked(_)) => Err(over_budget(usage, config)),
        Err(error) => {
            let reason = OperationOutcomeError::from(error)
                .outcome()
                .issue
                .first()
                .and_then(|issue| issue.diagnostics.as_ref())
                .and_then(|diagnostics| diagnostics.value.clone())
                .unwrap_or_else(|| "It could not be fetched.".to_string());
            report.skip(name, version, reason);
            Ok(None)
        }
    }
}

/// The dependency to install, or `None` when it is skipped: the FHIR core
/// package, one of `packages.skip_dependencies`, a package the project has
/// already, or one that cannot be fetched.
async fn resolve_dependency<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: &TenantId,
    project: &ProjectId,
    name: &str,
    version: &str,
    usage: &mut Usage,
    report: &mut Report,
) -> Result<Option<Package>, OperationOutcomeError> {
    if is_core_package(name) {
        return Ok(None);
    }
    if context
        .state
        .config
        .packages
        .skip_dependencies
        .iter()
        .any(|skipped| skipped == name)
    {
        report.skip(
            name,
            version,
            "Not installed as a dependency, as it is one of the large packages \
             this server skips (packages.skip_dependencies). Install it by name to \
             include it."
                .to_string(),
        );
        return Ok(None);
    }
    if let Some(record) = installed_record(context, tenant, project, name).await? {
        let installed = version_of(&record).unwrap_or_default();
        report.skip(
            name,
            &installed,
            format!("Already installed (version {installed})."),
        );
        return Ok(None);
    }
    fetch_dependency(context, name, version, usage, report).await
}

/// The package name a source stands for.
fn source_name(source: &Source) -> &str {
    match source {
        Source::Uploaded(name) | Source::Dependency { name, .. } => name,
        Source::Named(spec) => &spec.name,
    }
}

/// The packages to install: the uploads and the ones named, then (when
/// `dependencies`) the packages they depend on, breadth first, so the
/// version a package nearer the top asks for wins. Each name is considered
/// once, so a cycle ends, and `usage` (the uploads already counted) bounds
/// how much more is fetched.
#[allow(clippy::too_many_arguments)]
async fn select<B: Backend>(
    context: &ServerOperationContext<B>,
    tenant: &TenantId,
    project: &ProjectId,
    uploads: Vec<Package>,
    named: Vec<PackageSpec>,
    dependencies: bool,
    mut usage: Usage,
    report: &mut Report,
) -> Result<Vec<Selected>, OperationOutcomeError> {
    let config = &context.state.config.packages;
    let release = context.ctx.fhir_version.release();

    // Uploads come first, so a dependency on one finds it already chosen.
    let mut queue = VecDeque::new();
    let mut uploaded = HashMap::new();
    for package in uploads {
        let name = package.manifest.name.clone();
        queue.push_back(Source::Uploaded(name.clone()));
        uploaded.entry(name).or_insert(package);
    }
    queue.extend(named.into_iter().map(Source::Named));

    let mut selected: Vec<Selected> = Vec::new();
    let mut seen = HashSet::new();
    while let Some(source) = queue.pop_front() {
        if !seen.insert(source_name(&source).to_string()) {
            continue;
        }
        let (package, requested) = match source {
            Source::Uploaded(name) => {
                let Some(package) = uploaded.remove(&name) else {
                    continue;
                };
                (package, true)
            }
            Source::Named(spec) => {
                if is_core_package(&spec.name) {
                    report.skip(
                        &spec.name,
                        spec.version.as_deref().unwrap_or_default(),
                        "The FHIR core package is built into the server.".to_string(),
                    );
                    continue;
                }
                count_package(&mut usage, config)?;
                let limits = read_limits(&usage, config);
                let package = fetch(context, &spec.name, spec.version.as_deref(), &limits)
                    .await
                    .map_err(|e| package_error(e, &usage, config))?;
                usage.bytes += package.unpacked_bytes;
                (package, true)
            }
            Source::Dependency { name, version } => {
                let Some(package) = resolve_dependency(
                    context, tenant, project, &name, &version, &mut usage, report,
                )
                .await?
                else {
                    continue;
                };
                (package, false)
            }
        };

        if !is_for(release, &package.manifest) {
            let reason = format!(
                "It is for FHIR {}; this project is FHIR {} ({}).",
                package.manifest.fhir_versions.join(", "),
                release.name().to_uppercase(),
                release.version()
            );
            if requested {
                return Err(OperationOutcomeError::error(
                    IssueType::not_supported(),
                    format!(
                        "Package '{}' cannot be installed. {reason}",
                        package.manifest.name
                    ),
                ));
            }
            report.skip(&package.manifest.name, &package.manifest.version, reason);
            continue;
        }

        if dependencies {
            for (name, version) in &package.manifest.dependencies {
                queue.push_back(Source::Dependency {
                    name: name.clone(),
                    version: version.clone(),
                });
            }
        }

        let previous = installed_record(context, tenant, project, &package.manifest.name).await?;
        selected.push(Selected {
            package,
            requested,
            previous,
        });
    }

    Ok(selected)
}

/// A resource to write for a package.
struct Write {
    key: Key,
    resource: Resource,
    example: bool,
}

/// The resources of `selected` to install, and its own ImplementationGuide
/// if it ships one. Files that cannot be read, that another package in this
/// install already wrote, or whose type the caller's plan does not allow
/// (`SearchParameter` on the Free tier) are reported and left out.
fn package_writes(
    release: FHIRRelease,
    selected: &mut Selected,
    examples: bool,
    tier: &SubscriptionTier,
    claimed: &mut HashMap<Key, String>,
    report: &mut Report,
) -> (Vec<Write>, Option<Resource>) {
    let manifest = &selected.package.manifest;
    let label = format!("{}@{}", manifest.name, manifest.version);
    // The files are taken, so each one's bytes are freed once it is parsed
    // and examples that are not installed are freed now.
    let resources = std::mem::take(&mut selected.package.resources);
    let mut example_files = std::mem::take(&mut selected.package.examples);
    if !(examples && selected.requested) {
        example_files = Vec::new();
    }
    let files = resources
        .into_iter()
        .map(|file| (file, false))
        .chain(example_files.into_iter().map(|file| (file, true)));

    let mut own_guide = None;
    let mut writes = Vec::new();
    let mut retargeted = HashSet::new();
    let mut withheld = BTreeMap::<String, usize>::new();
    for (file, example) in files {
        let Some(resource) = parse_file(release, &file, example, &label, &mut retargeted, report)
        else {
            continue;
        };
        let resource_type = resource.resource_type();
        if resource_type == AnyResourceType::ImplementationGuide {
            own_guide.get_or_insert(resource);
            continue;
        }
        if haste_subscription::resource_limit_for(tier, &resource_type) == ResourceLimit::Count(0) {
            *withheld
                .entry(resource_type.as_ref().to_string())
                .or_default() += 1;
            continue;
        }

        let Some(id) = resource.id().clone() else {
            report.warn(format!("{label}: '{}' has no id.", file.path));
            continue;
        };
        let key = (resource_type, id);
        if let Some(other) = claimed.get(&key) {
            report.warn(format!(
                "{label}: {}/{} was not installed, as {other} has a resource with that id.",
                key.0.as_ref(),
                key.1
            ));
            continue;
        }
        claimed.insert(key.clone(), label.clone());
        writes.push(Write {
            key,
            resource,
            example,
        });
    }
    if !retargeted.is_empty() {
        let mut versions = retargeted.into_iter().collect::<Vec<_>>();
        versions.sort();
        report.warn(format!(
            "{label}: StructureDefinitions that name FHIR {} were installed as FHIR {}, \
             the version the package is for.",
            versions.join(", "),
            release.version()
        ));
    }
    for (resource_type, count) in withheld {
        report.warn(format!(
            "{label}: {count} {resource_type} resources were not installed, as the {} plan \
             does not allow them.",
            haste_subscription::limits_for(tier).display_name
        ));
    }
    (writes, own_guide)
}

/// Enough of a file to decide whether to read the rest.
#[derive(serde::Deserialize)]
struct FileHead {
    #[serde(rename = "resourceType")]
    resource_type: Option<String>,
    #[serde(rename = "fhirVersion")]
    fhir_version: Option<serde_json::Value>,
}

/// The resource in `file`, when it is one an install writes: an installed
/// conformance type (or the package's ImplementationGuide), or an example
/// of a type examples may have. Anything else is skipped without reading it
/// in full, and a file that cannot be read is reported.
///
/// A StructureDefinition naming a FHIR version `release` does not have is
/// read as the release's (4.0.1 for R4), the version of the package it is in
/// (`retargeted` collects the versions named). `hl7.fhir.uv.extensions.r4@1.0.0`, which US Core 6
/// depends on, labels every extension 5.0.0.
fn parse_file(
    release: FHIRRelease,
    file: &PackageFile,
    example: bool,
    label: &str,
    retargeted: &mut HashSet<String>,
    report: &mut Report,
) -> Option<Resource> {
    let unreadable = |report: &mut Report, error: &dyn std::fmt::Display| {
        report.warn(format!(
            "{label}: '{}' could not be read: {error}",
            file.path
        ));
    };
    let head = match serde_json::from_slice::<FileHead>(&file.content) {
        Ok(head) => head,
        Err(error) => {
            unreadable(report, &error);
            return None;
        }
    };
    // Not a resource (an index, say), or a type from another FHIR version.
    let resource_type = AnyResourceType::parse(release, head.resource_type?.as_str()).ok()?;
    let wanted = if example {
        !EXAMPLE_SKIP_TYPES.contains(&resource_type)
    } else {
        INSTALL_TYPES.contains(&resource_type)
            || resource_type == AnyResourceType::ImplementationGuide
    };
    if !wanted {
        return None;
    }

    let foreign_version = match &head.fhir_version {
        Some(serde_json::Value::String(version))
            if resource_type == AnyResourceType::StructureDefinition
                && fhir_version(release, version).is_none() =>
        {
            Some(version.clone())
        }
        _ => None,
    };
    let parsed = match &foreign_version {
        None => release.parse_any_type(&file.content),
        Some(_) => {
            serde_json::from_slice::<serde_json::Value>(&file.content).and_then(|mut value| {
                value["fhirVersion"] = serde_json::Value::String(release.version().to_string());
                release.parse_any_type_value(value)
            })
        }
    };
    match parsed {
        Ok(resource) => {
            retargeted.extend(foreign_version);
            Some(resource)
        }
        // A package's own ImplementationGuide only seeds its record, which
        // is made from package.json when it cannot be read.
        Err(_) if resource_type == AnyResourceType::ImplementationGuide => None,
        Err(error) => {
            unreadable(report, &error);
            None
        }
    }
}

/// Whether installing `write` for package `name` may replace `existing`:
/// the package installed it, or nothing did and it is the same canonical
/// resource (loaded by hand, say).
fn may_replace(existing: &Resource, write: &Write, name: &str) -> Result<(), String> {
    match installed_by(existing) {
        Some(owner) if owner == name => Ok(()),
        Some(owner) => Err(format!(
            "package '{owner}' installed a resource with that id"
        )),
        None if canonical_url(existing).is_some()
            && canonical_url(existing) == canonical_url(&write.resource) =>
        {
            Ok(())
        }
        None => Err("the project already has a resource with that id".to_string()),
    }
}

/// A release's `package_record`, written once: `$r` is the release's
/// generated resources, which define the `definition` and
/// `definition_resource` the record's resources are listed with.
macro_rules! release_package_record {
    ($r:ident, $release:ident) => {
        /// The `ImplementationGuide` recording an installed package: the
        /// package's own `ImplementationGuide` when it ships one, otherwise one
        /// made from its package.json, listing the resources installed.
        pub(super) fn package_record(
            manifest: &haste_fhir_package::Manifest,
            own_guide: Option<haste_fhir_model::Resource>,
            written: &[(super::Key, bool)],
            canonicals: &std::collections::HashMap<String, String>,
        ) -> haste_fhir_model::Resource {
            use super::{fhir_string, fhir_version, package_coding, record_id};
            use haste_fhir_model::{
                FHIRRelease, Resource,
                terminology::PublicationStatus,
                types::{FHIRCanonical, FHIRId, FHIRMarkdown, FHIRUri, Meta, Reference},
            };
            let release = FHIRRelease::$release;

            let own_guide = match own_guide {
                Some(Resource::$release($r::Resource::ImplementationGuide(guide))) => Some(guide),
                _ => None,
            };
            let mut record = own_guide.unwrap_or_else(|| $r::ImplementationGuide {
                url: Box::new(FHIRUri {
                    value: Some(match &manifest.canonical {
                        Some(canonical) => format!(
                            "{}/ImplementationGuide/{}",
                            canonical.trim_end_matches('/'),
                            manifest.name
                        ),
                        None => format!("urn:fhir-package:{}", manifest.name),
                    }),
                    ..Default::default()
                }),
                name: fhir_string(
                    manifest
                        .name
                        .chars()
                        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
                        .collect::<String>(),
                ),
                status: PublicationStatus::active(),
                dependsOn: Some(
                    manifest
                        .dependencies
                        .iter()
                        .filter_map(|(name, version)| {
                            Some($r::ImplementationGuideDependsOn {
                                uri: Box::new(FHIRCanonical {
                                    value: Some(canonicals.get(name)?.clone()),
                                    ..Default::default()
                                }),
                                packageId: Some(Box::new(FHIRId {
                                    value: Some(name.clone()),
                                    ..Default::default()
                                })),
                                version: Some(fhir_string(version.clone())),
                                ..Default::default()
                            })
                        })
                        .collect::<Vec<_>>(),
                )
                .filter(|depends_on| !depends_on.is_empty()),
                ..Default::default()
            });

            record.id = Some(record_id(&manifest.name));
            record.meta = Some(Box::new(Meta {
                tag: Some(vec![package_coding(manifest)]),
                ..Default::default()
            }));
            record.text = None;
            record.manifest = None;
            record.packageId = Box::new(FHIRId {
                value: Some(manifest.name.clone()),
                ..Default::default()
            });
            record.version = Some(fhir_string(manifest.version.clone()));
            if record.title.is_none() {
                record.title = manifest.title.clone().map(fhir_string);
            }
            if record.description.is_none() {
                record.description = manifest.description.clone().map(|description| {
                    Box::new(FHIRMarkdown {
                        value: Some(description),
                        ..Default::default()
                    })
                });
            }
            if record.fhirVersion.is_empty() {
                record.fhirVersion = manifest
                    .fhir_versions
                    .iter()
                    .filter_map(|version| fhir_version(release, version))
                    .collect();
            }
            if record.fhirVersion.is_empty() {
                record.fhirVersion = fhir_version(release, release.version())
                    .into_iter()
                    .collect();
            }
            record.definition = if written.is_empty() {
                None
            } else {
                Some(definition(
                    written
                        .iter()
                        .map(|((resource_type, id), example)| {
                            definition_resource(
                                Box::new(Reference {
                                    reference: Some(fhir_string(format!(
                                        "{}/{id}",
                                        resource_type.as_ref()
                                    ))),
                                    ..Default::default()
                                }),
                                *example,
                            )
                        })
                        .collect(),
                ))
            };
            Resource::from($r::Resource::ImplementationGuide(record))
        }
    };
}
use release_package_record;

/// `release`'s record of an installed package.
fn package_record(
    release: FHIRRelease,
    manifest: &Manifest,
    own_guide: Option<Resource>,
    written: &[(Key, bool)],
    canonicals: &HashMap<String, String>,
) -> Resource {
    match release {
        FHIRRelease::R4 => r4::package_record(manifest, own_guide, written, canonicals),
        FHIRRelease::R5 => r5::package_record(manifest, own_guide, written, canonicals),
    }
}

fn version_of(record: &Resource) -> Option<String> {
    record
        .as_implementation_guide()?
        .version()
        .map(str::to_string)
}

/// Writes the examples as a batch, after the conformance resources they
/// may claim as profiles: an example is data, so one the server refuses
/// (one its profile's validation rejects, say) is reported and left out
/// rather than failing the install. `owners` names each entry's package
/// report, whose resource count drops for each example refused.
async fn write_examples<B: Backend>(
    context: &ServerOperationContext<B>,
    entries: Vec<BundleEntry>,
    owners: &[(usize, String, Key)],
    installed: &mut [Install::OutputPackage],
    report: &mut Report,
) -> Result<(), OperationOutcomeError> {
    let response = context
        .ctx
        .client
        .batch(
            context.ctx.clone(),
            Bundle {
                type_: BundleType::batch(),
                entry: Some(entries),
                ..Default::default()
            },
        )
        .await?;
    for ((owner, label, key), entry) in owners.iter().zip(response.entry.unwrap_or_default()) {
        let Some(issues) = entry
            .response
            .as_ref()
            .and_then(|response| response.outcome.as_deref())
            .and_then(Resource::outcome_issues)
        else {
            continue;
        };
        let diagnostics = issues
            .iter()
            .filter_map(|issue| issue.diagnostics.as_ref()?.value.clone())
            .collect::<Vec<_>>()
            .join(" ");
        report.warn(format!(
            "{label}: example {}/{} was not installed: {diagnostics}",
            key.0.as_ref(),
            key.1
        ));
        if let Some(count) = installed
            .get_mut(*owner)
            .and_then(|package| package.resources.as_mut())
            .and_then(|resources| resources.value.as_mut())
        {
            *count -= 1;
        }
    }
    Ok(())
}

/// Deletes for what the replaced version of package `name` installed and
/// this one does not (`written`), limited to what the package still owns.
fn removals(
    release: FHIRRelease,
    previous: &Resource,
    written: &[(Key, bool)],
    existing: &HashMap<Key, Resource>,
    name: &str,
) -> Vec<BundleEntry> {
    let kept = written.iter().map(|(key, _)| key).collect::<HashSet<_>>();
    record_resources(release, previous)
        .into_iter()
        .filter(|key| {
            !kept.contains(key)
                && existing
                    .get(key)
                    .is_some_and(|resource| installed_by(resource) == Some(name))
        })
        .map(|key| entry(HttpVerb::delete(), &key, None))
        .collect()
}

async fn install<B: Backend>(
    context: ServerOperationContext<B>,
    tenant: TenantId,
    project: ProjectId,
    input: Install::Input,
) -> Result<Install::Output, OperationOutcomeError> {
    let config = &context.state.config.packages;
    let tier = context.ctx.user.claims.subscription_tier.clone();
    let plan = haste_subscription::limits_for(&tier);
    let release = context.ctx.fhir_version.release();
    let dependencies = input
        .dependencies
        .and_then(|value| value.value)
        .unwrap_or(true);
    let examples = input
        .examples
        .and_then(|value| value.value)
        .unwrap_or(false);

    let named = input
        .package
        .unwrap_or_default()
        .into_iter()
        .map(|name| name.value.unwrap_or_default().parse())
        .collect::<Result<Vec<PackageSpec>, _>>()?;
    let npm_content = input.npmContent.unwrap_or_default();
    if named.is_empty() && npm_content.is_empty() {
        return Err(OperationOutcomeError::error(
            IssueType::required(),
            "Name a package to install ('package', for example 'hl7.fhir.us.core@6.1.0') \
             or upload one ('npmContent')."
                .to_string(),
        ));
    }

    // Held until the install returns.
    let _permit = match plan.package_installs {
        InstallBudget::Unmetered => install_permit(config)?,
        InstallBudget::Metered {
            interval_seconds, ..
        } => {
            metered_permit(
                context.ctx.rate_limit.as_ref(),
                &METERED_INSTALLS,
                &tenant,
                interval_seconds,
                plan.display_name,
            )
            .await?
        }
    };

    // Uploads count toward the install's limits like fetched packages.
    let mut usage = Usage::new(config, plan.package_installs, plan.display_name);
    let mut uploads = Vec::new();
    for upload in npm_content {
        count_package(&mut usage, config)?;
        let package = decode_upload(&upload.value.unwrap_or_default(), config, &usage)?;
        usage.bytes += package.unpacked_bytes;
        uploads.push(package);
    }

    let mut report = Report::default();
    let mut selected = select(
        &context,
        &tenant,
        &project,
        uploads,
        named,
        dependencies,
        usage,
        &mut report,
    )
    .await?;

    let canonicals = selected
        .iter()
        .filter_map(|selected| {
            let manifest = &selected.package.manifest;
            Some((manifest.name.clone(), manifest.canonical.clone()?))
        })
        .collect::<HashMap<_, _>>();

    let mut claimed = HashMap::new();
    let planned = selected
        .iter_mut()
        .map(|selected| {
            package_writes(
                release,
                selected,
                examples,
                &tier,
                &mut claimed,
                &mut report,
            )
        })
        .collect::<Vec<_>>();

    // What is in the project now: every id about to be written, and
    // everything the replaced versions installed.
    let keys = planned
        .iter()
        .flat_map(|(writes, _)| writes.iter().map(|write| write.key.clone()))
        .chain(
            selected
                .iter()
                .filter_map(|selected| selected.previous.as_ref())
                .flat_map(|record| record_resources(release, record)),
        )
        .collect::<Vec<_>>();
    let existing = read_existing(&context, &tenant, &project, keys).await?;

    let mut entries = Vec::new();
    // Examples go in a batch after the transaction (see `write_examples`),
    // each with the index of its package's report and its key.
    let mut example_entries = Vec::new();
    let mut example_owners = Vec::new();
    let mut installed = Vec::new();
    for (selected, (writes, own_guide)) in selected.into_iter().zip(planned) {
        let manifest = &selected.package.manifest;
        let label = format!("{}@{}", manifest.name, manifest.version);

        let mut written = Vec::new();
        for mut write in writes {
            if let Some(existing) = existing.get(&write.key)
                && let Err(reason) = may_replace(existing, &write, &manifest.name)
            {
                report.warn(format!(
                    "{label}: {}/{} was not installed, as {reason}.",
                    write.key.0.as_ref(),
                    write.key.1
                ));
                continue;
            }
            tag(&mut write.resource, manifest)?;
            let put = entry(HttpVerb::put(), &write.key, Some(write.resource));
            if write.example {
                example_entries.push(put);
                example_owners.push((installed.len(), label.clone(), write.key.clone()));
            } else {
                entries.push(put);
            }
            written.push((write.key, write.example));
        }

        if let Some(previous) = &selected.previous {
            entries.extend(removals(
                release,
                previous,
                &written,
                &existing,
                &manifest.name,
            ));
        }

        let record = package_record(release, manifest, own_guide, &written, &canonicals);
        let record_key = (
            AnyResourceType::ImplementationGuide,
            record_id(&manifest.name),
        );
        entries.push(entry(HttpVerb::put(), &record_key, Some(record)));

        installed.push(Install::OutputPackage {
            name: *fhir_string(manifest.name.clone()),
            version: *fhir_string(manifest.version.clone()),
            status: FHIRCode {
                value: Some(
                    if selected.previous.is_some() {
                        "updated"
                    } else {
                        "installed"
                    }
                    .to_string(),
                ),
                ..Default::default()
            },
            previousVersion: selected
                .previous
                .as_ref()
                .and_then(version_of)
                .map(|version| *fhir_string(version)),
            resources: Some(FHIRInteger {
                value: Some(i64::try_from(written.len()).unwrap_or(i64::MAX)),
                ..Default::default()
            }),
            reason: None,
        });
    }

    if !entries.is_empty() {
        context
            .ctx
            .client
            .transaction(
                context.ctx.clone(),
                Bundle {
                    type_: BundleType::transaction(),
                    entry: Some(entries),
                    ..Default::default()
                },
            )
            .await?;
    }
    if !example_entries.is_empty() {
        write_examples(
            &context,
            example_entries,
            &example_owners,
            &mut installed,
            &mut report,
        )
        .await?;
    }
    // Last: validating an example resolves its profile, which before the
    // install is indexed finds the version it replaces.
    resolver::invalidate_project(&tenant, &project);

    if report.omitted_issues > 0 {
        let omitted = report.omitted_issues;
        report.issues.push(OperationOutcomeIssue {
            severity: IssueSeverity::warning(),
            code: IssueType::informational(),
            diagnostics: Some(fhir_string(format!("... and {omitted} more warnings."))),
            ..Default::default()
        });
    }

    installed.append(&mut report.packages);
    Ok(Install::Output {
        package: Some(installed).filter(|packages| !packages.is_empty()),
        outcome: if report.issues.is_empty() {
            None
        } else {
            Some(context.outcome(report.issues))
        },
    })
}

async fn uninstall<B: Backend>(
    context: ServerOperationContext<B>,
    tenant: TenantId,
    project: ProjectId,
    input: Uninstall::Input,
) -> Result<Uninstall::Output, OperationOutcomeError> {
    let name = input.name.value.unwrap_or_default();
    let name = name.trim();
    let requested_version = input.version.and_then(|version| version.value);

    let record = installed_record(&context, &tenant, &project, name)
        .await?
        .ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::not_found(),
                format!("Package '{name}' is not installed in this project."),
            )
        })?;
    let installed_version = version_of(&record).unwrap_or_default();
    if let Some(requested) = requested_version
        && requested != installed_version
    {
        return Err(OperationOutcomeError::error(
            IssueType::conflict(),
            format!(
                "Version {installed_version} of '{name}' is installed, not {requested}; \
                 nothing was uninstalled."
            ),
        ));
    }

    let keys = record_resources(context.ctx.fhir_version.release(), &record);
    let existing = read_existing(&context, &tenant, &project, keys.clone()).await?;
    let mut entries = keys
        .iter()
        .filter(|key| {
            existing
                .get(key)
                .is_some_and(|resource| installed_by(resource) == Some(name))
        })
        .map(|key| entry(HttpVerb::delete(), key, None))
        .collect::<Vec<_>>();
    let deleted = entries.len();
    entries.push(entry(
        HttpVerb::delete(),
        &(AnyResourceType::ImplementationGuide, record_id(name)),
        None,
    ));

    context
        .ctx
        .client
        .transaction(
            context.ctx.clone(),
            Bundle {
                type_: BundleType::transaction(),
                entry: Some(entries),
                ..Default::default()
            },
        )
        .await?;
    resolver::invalidate_project(&tenant, &project);

    Ok(Uninstall::Output {
        return_: context.outcome(vec![OperationOutcomeIssue {
            severity: IssueSeverity::information(),
            code: IssueType::informational(),
            diagnostics: Some(fhir_string(format!(
                "Uninstalled {name}@{installed_version}: deleted {deleted} resources."
            ))),
            ..Default::default()
        }]),
    })
}

pub fn implementation_guide_install_op<B: Backend>()
-> OperationExecutor<ServerOperationContext<B>, Install::Input, Install::Output> {
    OperationExecutor::new(
        &Install::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             tenant: TenantId,
             project: ProjectId,
             _request: &InvocationRequest,
             input: Install::Input| {
                Box::pin(install(context, tenant, project, input))
            },
        ),
    )
}

pub fn implementation_guide_uninstall_op<B: Backend>()
-> OperationExecutor<ServerOperationContext<B>, Uninstall::Input, Uninstall::Output> {
    OperationExecutor::new(
        &Uninstall::OPERATION_DEFINITION,
        Box::new(
            |context: ServerOperationContext<B>,
             tenant: TenantId,
             project: ProjectId,
             _request: &InvocationRequest,
             input: Uninstall::Input| {
                Box::pin(uninstall(context, tenant, project, input))
            },
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{pin::Pin, sync::Mutex, time::Duration};

    /// Counts points per key, as the store does within one window: a count
    /// stops at zero.
    #[derive(Default)]
    struct Turns(Mutex<HashMap<String, i32>>);

    impl Turns {
        fn spent(&self, tenant: &str) -> i32 {
            let spent = self.0.lock().unwrap();
            spent
                .get(&format!("package_install:{tenant}"))
                .copied()
                .unwrap_or(0)
        }
    }

    impl RateLimit for Turns {
        fn check<'a>(
            &'a self,
            rate_key: &'a str,
            max: i32,
            points: i32,
            _window_in_seconds: i32,
        ) -> Pin<Box<dyn Future<Output = Result<i32, RateLimitError>> + Send + 'a>> {
            let mut spent = self.0.lock().unwrap();
            let total = spent.get(rate_key).copied().unwrap_or(0) + points;
            let result = if total > max {
                Err(RateLimitError::Exceeded {
                    retry_after: Duration::from_secs(60),
                })
            } else {
                spent.insert(rate_key.to_string(), total.max(0));
                Ok(total.max(0))
            };
            Box::pin(async move { result })
        }
    }

    async fn metered(
        turns: &Turns,
        installs: &'static Semaphore,
        tenant: &str,
    ) -> Result<SemaphorePermit<'static>, OperationOutcomeError> {
        metered_permit(
            turns,
            installs,
            &TenantId::new(tenant.to_string()).unwrap(),
            120,
            "Developer",
        )
        .await
    }

    #[tokio::test]
    async fn a_tenants_turn_is_its_own() {
        static INSTALLS: Semaphore = Semaphore::const_new(1);
        let turns = Turns::default();

        // One tenant's installs, the failed ones too, leave another's turn alone.
        drop(metered(&turns, &INSTALLS, "a").await.unwrap());
        assert_eq!(
            metered(&turns, &INSTALLS, "a")
                .await
                .unwrap_err()
                .http_status(),
            429
        );
        drop(metered(&turns, &INSTALLS, "b").await.unwrap());
        assert_eq!(
            turns.0.lock().unwrap().keys().collect::<HashSet<_>>(),
            HashSet::from([
                &"package_install:a".to_string(),
                &"package_install:b".to_string()
            ])
        );
    }

    #[tokio::test]
    async fn an_install_refused_for_the_place_keeps_its_turn() {
        static INSTALLS: Semaphore = Semaphore::const_new(1);
        let turns = Turns::default();

        let running = metered(&turns, &INSTALLS, "a").await.unwrap();
        let refused = metered(&turns, &INSTALLS, "b").await.unwrap_err();
        assert_eq!(refused.http_status(), 429);
        assert_eq!(turns.spent("b"), 0);

        drop(running);
        drop(metered(&turns, &INSTALLS, "b").await.unwrap());
        assert_eq!(turns.spent("b"), 1);
    }

    #[test]
    fn metered_and_unmetered_installs_hold_different_places() {
        let _metered = METERED_INSTALLS.try_acquire().unwrap();
        assert!(install_permit(&PackagesConfig::default()).is_ok());
    }

    fn diagnostics(error: &OperationOutcomeError) -> String {
        error
            .outcome()
            .issue
            .first()
            .and_then(|issue| issue.diagnostics.as_ref())
            .and_then(|diagnostics| diagnostics.value.clone())
            .unwrap_or_default()
    }

    #[test]
    fn an_install_is_held_to_the_lower_of_its_plans_and_the_servers_limits() {
        let config = PackagesConfig::default();
        let budget = InstallBudget::Metered {
            interval_seconds: 120,
            max_packages: 2,
            max_bytes: 1024 * 1024,
        };

        let mut usage = Usage::new(&config, budget, "Developer");
        assert_eq!(
            read_limits(&usage, &config).max_uncompressed_bytes,
            1024 * 1024
        );
        count_package(&mut usage, &config).unwrap();
        count_package(&mut usage, &config).unwrap();
        let refused = count_package(&mut usage, &config).unwrap_err();
        assert_eq!(refused.http_status(), 422);
        assert!(diagnostics(&refused).contains("more than 2 packages"));
        assert!(diagnostics(&refused).contains("the limit of the Developer plan"));
        assert!(diagnostics(&over_budget(&usage, &config)).contains("more than 1 MiB"));

        // A server that allows less than the plan does is what limits it.
        let small = PackagesConfig {
            max_install_packages: 1,
            max_install_bytes: 1024,
            ..PackagesConfig::default()
        };
        let mut usage = Usage::new(&small, budget, "Developer");
        assert_eq!(read_limits(&usage, &small).max_uncompressed_bytes, 1024);
        count_package(&mut usage, &small).unwrap();
        let refused = count_package(&mut usage, &small).unwrap_err();
        assert!(diagnostics(&refused).contains("packages.max_install_packages"));

        let usage = Usage::new(&config, InstallBudget::Unmetered, "Production");
        assert_eq!(usage.max_packages, config.max_install_packages);
        assert_eq!(usage.max_bytes, config.max_install_bytes);
        assert!(diagnostics(&over_budget(&usage, &config)).contains("packages.max_install_bytes"));
    }

    fn manifest(fhir_versions: &[&str]) -> Manifest {
        Manifest {
            name: "example.package".to_string(),
            version: "1.0.0".to_string(),
            fhir_versions: fhir_versions.iter().map(|v| (*v).to_string()).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_package_is_for_the_release_it_names() {
        let r4 = FHIRRelease::R4;
        assert!(is_for(r4, &manifest(&[])));
        assert!(is_for(r4, &manifest(&["4.0.1"])));
        assert!(is_for(r4, &manifest(&["4.0"])));
        assert!(is_for(r4, &manifest(&["R4"])));
        assert!(is_for(r4, &manifest(&["5.0.0", "4.0.1"])));
        assert!(!is_for(r4, &manifest(&["5.0.0"])));
        assert!(!is_for(r4, &manifest(&["4.3.0"])));
        assert!(is_for(FHIRRelease::R5, &manifest(&["5.0.0"])));
    }

    #[test]
    fn a_record_lists_what_it_installed() {
        let written = vec![
            (
                (AnyResourceType::StructureDefinition, "a".to_string()),
                false,
            ),
            ((AnyResourceType::Patient, "b".to_string()), true),
        ];
        let release = FHIRRelease::R4;
        let record = package_record(
            release,
            &manifest(&["4.0.1"]),
            None,
            &written,
            &HashMap::new(),
        );

        assert_eq!(record.id().as_deref(), Some("example.package"));
        assert_eq!(installed_by(&record), Some("example.package"));
        assert_eq!(version_of(&record).as_deref(), Some("1.0.0"));
        assert_eq!(
            record_resources(release, &record),
            written.into_iter().map(|(key, _)| key).collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_version_is_a_code_of_the_releases_that_have_it() {
        let code = |release, version| fhir_version(release, version).and_then(|code| code.as_str());
        assert_eq!(code(FHIRRelease::R5, "5.0.0"), Some("5.0.0"));
        assert_eq!(code(FHIRRelease::R4, "5.0.0"), None);
        assert_eq!(code(FHIRRelease::R4, "4.0.1"), Some("4.0.1"));
        assert_eq!(code(FHIRRelease::R5, "4.0.1"), Some("4.0.1"));
        assert_eq!(code(FHIRRelease::R5, "5"), None);
    }

    /// R5's record is R5's, names the versions R5 has, and lists what it
    /// installed as R4's does.
    #[test]
    fn an_r5_record_is_r5s() {
        use haste_fhir_model::r5::generated::resources as r5;
        let written = vec![
            ((AnyResourceType::ActorDefinition, "a".to_string()), false),
            ((AnyResourceType::Patient, "b".to_string()), true),
        ];
        let release = FHIRRelease::R5;
        let record = package_record(
            release,
            &manifest(&["5.0.0", "4.0.1"]),
            None,
            &written,
            &HashMap::new(),
        );

        let Resource::R5(r5::Resource::ImplementationGuide(guide)) = &record else {
            panic!("not R5's ImplementationGuide: {record:?}");
        };
        assert_eq!(
            guide
                .fhirVersion
                .iter()
                .map(BoundCode::as_str)
                .collect::<Vec<_>>(),
            [Some("5.0.0"), Some("4.0.1")]
        );
        let examples = guide
            .definition
            .iter()
            .flat_map(|definition| definition.resource.iter().flatten())
            .map(|resource| resource.isExample.as_ref().and_then(|e| e.value))
            .collect::<Vec<_>>();
        assert_eq!(examples, [Some(false), Some(true)]);
        assert_eq!(
            record_resources(release, &record),
            written.into_iter().map(|(key, _)| key).collect::<Vec<_>>()
        );

        // A package naming no version is recorded as the release's.
        let unnamed = package_record(release, &manifest(&[]), None, &[], &HashMap::new());
        let Resource::R5(r5::Resource::ImplementationGuide(unnamed)) = unnamed else {
            panic!("not R5's ImplementationGuide");
        };
        assert_eq!(
            unnamed
                .fhirVersion
                .iter()
                .map(BoundCode::as_str)
                .collect::<Vec<_>>(),
            [Some("5.0.0")]
        );
    }
}
