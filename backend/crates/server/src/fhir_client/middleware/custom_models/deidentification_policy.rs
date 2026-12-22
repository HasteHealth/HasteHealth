//! Saving a `DeidentificationPolicy`, and the policies compiled for those who
//! apply one.
//!
//! A policy is compiled when it is saved, so one that does not compile is
//! never stored: the save is refused with what is wrong. What a saved policy
//! compiles to is kept by [`CompiledPolicies`], under the canonical and
//! version it is asked for by, for
//! [`DeidentifyConfig::policy_cache_seconds`]. A policy edited without a new
//! version so applies within that time, on every server alike: a save does
//! not reach into what servers keep, as it could only reach the one it was
//! sent to.
//!
//! [`DeidentifyConfig::policy_cache_seconds`]: crate::config::DeidentifyConfig::policy_cache_seconds

use crate::fhir_client::{
    ClientState, ServerCTX,
    middleware::{Backend, Middleware, Next, Output},
};
use haste_deidentify::{CompiledPolicy, Schema, sort_rules};
use haste_fhir_client::request::{FHIRRequest, UpdateRequest};
use haste_fhir_model::shared::generated::resources::DeidentificationPolicy;
use haste_fhir_model::{FHIRRelease, PerRelease, Resource, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_jwt::{ProjectId, TenantId};
use moka::future::Cache;
use std::{future::Future, sync::Arc, time::Duration};

/// Most compiled policies one server keeps. One takes about half a megabyte:
/// an action for each of the 8,000 elements of the resource types.
const MAX_COMPILED: u64 = 128;

static SCHEMAS: PerRelease<Schema> = PerRelease::new();

/// The resources and datatypes policies of a project of `release` are checked
/// and compiled against: those the server is built with for the release.
fn schema(release: FHIRRelease) -> &'static Schema {
    SCHEMAS.get_or_init(release, || {
        Schema::new(
            release,
            haste_artifacts::resources(release)
                .iter()
                .filter_map(Resource::as_structure_definition),
        )
    })
}

/// Compiles `policy`, of a project of `release`, as it is. One that is
/// `basedOn` another is merged over it first ([`haste_deidentify::merge`]).
///
/// # Errors
///
/// An `invalid` outcome naming the rule that is wrong, and why.
pub fn compile(
    release: FHIRRelease,
    policy: &DeidentificationPolicy,
) -> Result<CompiledPolicy, OperationOutcomeError> {
    CompiledPolicy::compile(schema(release), policy)
        .map_err(|error| OperationOutcomeError::fatal(IssueType::invalid(), error.to_string()))
}

/// The policies a server has compiled, by the project and the
/// `canonical|version` they are asked for by.
pub struct CompiledPolicies {
    /// `None` keeps nothing: every use compiles.
    kept: Option<Cache<(TenantId, ProjectId, String), Arc<CompiledPolicy>>>,
}

impl CompiledPolicies {
    /// Keeps a compiled policy for `lifetime`.
    #[must_use]
    pub fn new(lifetime: Duration) -> Self {
        Self {
            kept: (!lifetime.is_zero()).then(|| {
                Cache::builder()
                    .max_capacity(MAX_COMPILED)
                    .time_to_live(lifetime)
                    .build()
            }),
        }
    }

    /// The policy `canonical` names in a project, compiled. `load` reads it
    /// when it is not kept: the policy as it applies, merged over those it is
    /// based on. Requests for the same policy at once wait on one load.
    ///
    /// # Errors
    ///
    /// What `load` fails with, or the policy does not compile with.
    #[allow(dead_code, reason = "consumed by $deidentify")]
    pub async fn get_or_compile(
        &self,
        release: FHIRRelease,
        tenant: &TenantId,
        project: &ProjectId,
        canonical: &str,
        load: impl Future<Output = Result<DeidentificationPolicy, OperationOutcomeError>>,
    ) -> Result<Arc<CompiledPolicy>, OperationOutcomeError> {
        let compiled = async { compile(release, &load.await?).map(Arc::new) };
        match &self.kept {
            None => compiled.await,
            Some(kept) => kept
                .try_get_with(
                    (tenant.clone(), project.clone(), canonical.to_string()),
                    compiled,
                )
                .await
                .map_err(|error| OperationOutcomeError::new(None, error.outcome().clone())),
        }
    }
}

/// Compiles a `DeidentificationPolicy` on save, refusing one that does not
/// compile, and sorts its rules. Resolving `basedOn` is left to the consumer
/// of the policy.
pub struct DeidentificationPolicyValidation;

impl<B: Backend> Middleware<B> for DeidentificationPolicyValidation {
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        mut request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        let resource = match &mut request {
            FHIRRequest::Create(create) => Some(&mut create.resource),
            FHIRRequest::Update(UpdateRequest::Instance(update)) => Some(&mut update.resource),
            FHIRRequest::Update(UpdateRequest::Conditional(update)) => Some(&mut update.resource),
            _ => None,
        };
        if let Some(policy) =
            resource.and_then(Resource::as_version_agnostic_mut::<DeidentificationPolicy>)
        {
            if let Err(error) = compile(ctx.fhir_version.release(), policy) {
                return Box::pin(std::future::ready(Err(error)));
            }
            sort_rules(policy);
        }
        next.run(state, ctx, request)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn policy(rules: &str) -> DeidentificationPolicy {
        serde_json::from_str(&format!(
            r#"{{"resourceType":"DeidentificationPolicy","url":"http://x/p","version":"1.0.0",
            "status":"active","default":"redact","rule":[{rules}]}}"#
        ))
        .unwrap()
    }

    #[test]
    fn a_policy_that_does_not_compile_is_refused_with_what_is_wrong() {
        compile(FHIRRelease::R4, &policy(
            r#"{"target":{"path":"Patient.birthDate"},"action":"generalize","param":{"to":"year"}}"#,
        ))
        .unwrap();
        let error = compile(
            FHIRRelease::R4,
            &policy(r#"{"target":{"path":"Patient.birthDay"},"action":"redact"}"#),
        )
        .unwrap_err();
        let diagnostics = error.outcome().issue[0]
            .diagnostics
            .as_ref()
            .and_then(|d| d.value.clone())
            .unwrap();
        assert_eq!(
            diagnostics,
            "DeidentificationPolicy.rule[0]: unknown element path 'Patient.birthDay'."
        );
    }

    /// The policies the `TestScript` saves are accepted and refused here as
    /// it expects the server to.
    #[test]
    fn the_testscript_policies_compile_as_it_expects() {
        let script: serde_json::Value = serde_json::from_str(include_str!(
            "../../../../../../testscripts/base/deidentification-policy-validation.testscript.json"
        ))
        .unwrap();
        let policies = script["contained"].as_array().unwrap();
        assert_eq!(policies.len(), 12);
        for policy in policies {
            let id = policy["id"].as_str().unwrap();
            let policy: DeidentificationPolicy = serde_json::from_str(&policy.to_string()).unwrap();
            let accepted = matches!(id, "valid" | "update" | "cases");
            assert_eq!(compile(FHIRRelease::R4, &policy).is_ok(), accepted, "{id}");
        }
    }

    async fn compiled(
        policies: &CompiledPolicies,
        project: &str,
        canonical: &str,
        loads: &AtomicUsize,
    ) -> Result<Arc<CompiledPolicy>, OperationOutcomeError> {
        policies
            .get_or_compile(
                FHIRRelease::R4,
                &TenantId::new("tenant".to_string()).unwrap(),
                &ProjectId::new(project.to_string()).unwrap(),
                canonical,
                async {
                    loads.fetch_add(1, Ordering::Relaxed);
                    Ok(policy(""))
                },
            )
            .await
    }

    #[tokio::test]
    async fn a_compiled_policy_is_kept_by_project_canonical_and_version() {
        let policies = CompiledPolicies::new(Duration::from_secs(60));
        let loads = AtomicUsize::new(0);
        let first = compiled(&policies, "a", "http://x/p|1.0.0", &loads)
            .await
            .unwrap();
        let again = compiled(&policies, "a", "http://x/p|1.0.0", &loads)
            .await
            .unwrap();
        assert!(Arc::ptr_eq(&first, &again));
        assert_eq!(loads.load(Ordering::Relaxed), 1);

        compiled(&policies, "a", "http://x/p|1.1.0", &loads)
            .await
            .unwrap();
        compiled(&policies, "b", "http://x/p|1.0.0", &loads)
            .await
            .unwrap();
        assert_eq!(loads.load(Ordering::Relaxed), 3);
    }

    #[tokio::test]
    async fn a_lifetime_of_zero_keeps_nothing() {
        let policies = CompiledPolicies::new(Duration::ZERO);
        let loads = AtomicUsize::new(0);
        compiled(&policies, "a", "http://x/p|1.0.0", &loads)
            .await
            .unwrap();
        compiled(&policies, "a", "http://x/p|1.0.0", &loads)
            .await
            .unwrap();
        assert_eq!(loads.load(Ordering::Relaxed), 2);
    }

    #[tokio::test]
    async fn a_policy_that_fails_to_load_or_compile_is_not_kept() {
        let policies = CompiledPolicies::new(Duration::from_secs(60));
        let key = (
            TenantId::new("tenant".to_string()).unwrap(),
            ProjectId::new("a".to_string()).unwrap(),
        );
        let bad = policy(r#"{"target":{"type":"nope"},"action":"redact"}"#);
        for _ in 0..2 {
            let refused = policies
                .get_or_compile(FHIRRelease::R4, &key.0, &key.1, "http://x/p|1.0.0", async {
                    Ok(bad.clone())
                })
                .await;
            assert!(refused.is_err());
        }
        let loads = AtomicUsize::new(0);
        compiled(&policies, "a", "http://x/p|1.0.0", &loads)
            .await
            .unwrap();
        assert_eq!(loads.load(Ordering::Relaxed), 1);
    }
}
