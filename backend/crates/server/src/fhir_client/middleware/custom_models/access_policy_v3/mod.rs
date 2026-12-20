use crate::fhir_client::{
    ClientState, ServerCTX,
    middleware::{Backend, Middleware, Next, Output},
};
use haste_fhir_client::request::{FHIRRequest, UpdateRequest};
use haste_fhir_model::{FHIRRelease, Resource, terminology::IssueType};
use haste_fhir_model::{
    shared::generated::resources::{AccessPolicyV2, AccessPolicyV3, AccessPolicyV3Rule},
    terminology::{Accesspolicyv3rulekind, Accesspolicyv3ruletype},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhir_search::SearchEngine;
use haste_jwt::{ProjectId, TenantId};
use haste_repository::types::SupportedFHIRVersions;
use std::sync::Arc;

mod constraints;
mod references;

fn invalid(path: &str, message: &str) -> OperationOutcomeError {
    OperationOutcomeError::fatal(IssueType::invalid(), format!("{path}: {message}."))
}

/// Refuses a rule, or a nested one, that mixes elements of the other kind.
fn validate_rules(rules: &[AccessPolicyV3Rule], parent: &str) -> Result<(), OperationOutcomeError> {
    for (index, rule) in rules.iter().enumerate() {
        let path = format!("{parent}.rule[{index}]");
        let has_data = rule.data.as_ref().is_some_and(|data| !data.is_empty());

        if rule.kind == Accesspolicyv3rulekind::constraint() {
            if !has_data {
                return Err(invalid(&path, "a constraint rule requires data"));
            }
            if rule.condition.is_some() {
                return Err(invalid(&path, "a constraint rule cannot carry a condition"));
            }
        } else if has_data {
            return Err(invalid(&path, "a decision rule cannot carry data"));
        }

        let has_permit_only = rule.field.as_ref().is_some_and(|f| !f.is_empty())
            || rule.obligation.as_ref().is_some_and(|o| !o.is_empty());
        if has_permit_only && rule.type_ != Accesspolicyv3ruletype::permit() {
            return Err(invalid(
                &path,
                "field and obligation are only allowed on permit rules",
            ));
        }

        if let Some(nested) = &rule.rule {
            validate_rules(nested, &path)?;
        }
    }
    Ok(())
}

/// Checks the policy's shape and expressions, and its constraints on `planner`'s search
/// backend, then stores what its rules reference in place of whatever manifest the
/// client sent.
async fn prepare<Search: SearchEngine>(
    planner: &constraints::Planner<'_, Search>,
    policy: &mut AccessPolicyV3,
) -> Result<(), OperationOutcomeError> {
    validate_rules(policy.rule.as_deref().unwrap_or_default(), "AccessPolicyV3")?;
    let manifest = references::manifest(planner.fhir_version.release(), policy)?;
    constraints::check(planner, policy).await?;
    policy.manifest = (!manifest.is_empty()).then_some(manifest);
    Ok(())
}

/// Checks `policy` as a save would and gives it its manifest, without storing it: what
/// `$evaluate-policy` does to a draft before evaluating it.
///
/// # Errors
///
/// What a save of the policy would be refused for.
pub(crate) async fn check_draft<B: Backend>(
    state: &ClientState<B>,
    fhir_version: &SupportedFHIRVersions,
    tenant: &TenantId,
    project: &ProjectId,
    policy: &mut AccessPolicyV3,
) -> Result<(), OperationOutcomeError> {
    let planner = constraints::Planner {
        search: state.search.as_ref(),
        fhir_version,
        tenant,
        project,
    };
    prepare(&planner, policy).await
}

/// `policy`, of a project of `release`, as the `AccessPolicyV3` the server evaluates in its place
/// ([`haste_access_control::v2::translate`]), checked and given its manifest as a stored
/// V3 policy is. A translated policy has no constraint rules, so the search backend is
/// not asked.
///
/// # Errors
///
/// The policy does not translate, or its translation breaks a rule or limit of V3. Paths
/// in the second kind of message are those of the translation.
pub(crate) fn load_v2(
    release: FHIRRelease,
    policy: &AccessPolicyV2,
) -> Result<AccessPolicyV3, OperationOutcomeError> {
    let mut translated = haste_access_control::v2::translate(release, policy)?;
    validate_rules(
        translated.rule.as_deref().unwrap_or_default(),
        "AccessPolicyV3",
    )?;
    let manifest = references::manifest(release, &translated)?;
    translated.manifest = (!manifest.is_empty()).then_some(manifest);
    Ok(translated)
}

/// Validates an `AccessPolicyV3` on save and records the attributes each rule needs.
pub struct AccessPolicyV3Validation;

impl<B: Backend> Middleware<B> for AccessPolicyV3Validation {
    fn call<'a>(
        &'a self,
        state: &'a ClientState<B>,
        ctx: Arc<ServerCTX<B>>,
        mut request: FHIRRequest,
        next: Next<'a, B>,
    ) -> Output<'a> {
        Box::pin(async move {
            let resource = match &mut request {
                FHIRRequest::Create(create) => Some(&mut create.resource),
                FHIRRequest::Update(UpdateRequest::Instance(update)) => Some(&mut update.resource),
                FHIRRequest::Update(UpdateRequest::Conditional(update)) => {
                    Some(&mut update.resource)
                }
                _ => None,
            };
            if let Some(policy) =
                resource.and_then(Resource::as_version_agnostic_mut::<AccessPolicyV3>)
            {
                let planner = constraints::Planner {
                    search: state.search.as_ref(),
                    fhir_version: &ctx.fhir_version,
                    tenant: &ctx.tenant,
                    project: &ctx.project,
                };
                prepare(&planner, policy).await?;
            }
            next.run(state, ctx, request).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::load_v2;
    use haste_fhir_model::FHIRRelease;
    use haste_fhir_model::shared::generated::resources::AccessPolicyV2;
    use serde_json::Value;
    use std::path::Path;

    /// Every `AccessPolicyV2` in `value`, at any depth.
    fn v2_policies(value: &Value, found: &mut Vec<Value>) {
        match value {
            Value::Object(object) => {
                if object.get("resourceType").and_then(Value::as_str) == Some("AccessPolicyV2") {
                    found.push(value.clone());
                }
                object.values().for_each(|value| v2_policies(value, found));
            }
            Value::Array(items) => items.iter().for_each(|value| v2_policies(value, found)),
            _ => {}
        }
    }

    /// Every V2 policy the TestScripts write loads as the server evaluates it.
    #[test]
    fn every_v2_policy_in_the_testscripts_loads() {
        let testscripts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../testscripts");
        let mut loaded = 0;
        for entry in walkdir::WalkDir::new(&testscripts)
            .into_iter()
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        {
            let path = entry.path().display();
            let json: Value =
                serde_json::from_str(&std::fs::read_to_string(entry.path()).unwrap()).unwrap();
            let mut found = Vec::new();
            v2_policies(&json, &mut found);
            for policy in found {
                let policy: AccessPolicyV2 = serde_json::from_value(policy)
                    .unwrap_or_else(|error| panic!("{path}: {error}"));
                load_v2(FHIRRelease::R4, &policy).unwrap_or_else(|error| {
                    panic!(
                        "{path}: AccessPolicyV2/{:?} does not load: {error}",
                        policy.id
                    )
                });
                loaded += 1;
            }
        }
        assert!(loaded > 20, "only {loaded} V2 policies found");
    }
}
