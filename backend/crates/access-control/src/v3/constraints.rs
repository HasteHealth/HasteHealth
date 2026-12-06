//! Constraint rules compiled for the search planner.
//!
//! A constraint rule narrows the data a request reaches. Each of its `data` entries is a
//! resource type and a search, written as x-fhir-query, that a resource of that type
//! must match. [`PolicyConstraints::compile`] reads a policy's constraint rules once per
//! policy version: it parses each search and checks that every parameter it names is a
//! resource parameter, one that narrows which resources match rather than how a result
//! is paged or shaped. What depends on the caller is left to [`CompiledData::conjunct`]:
//! the search's expressions evaluated with the principal's values, giving the
//! parameters a resource must match every one of. That is the conjunct a search of the
//! type `AND`s in, as parameters, so the planner runs it on its indexes; nothing is
//! evaluated against a resource or `%request`.
//!
//! Whether the planner can index a search is checked when its policy is saved, by
//! planning [`CompiledData::representative`], the parameters with a stand-in for each
//! expression.

use super::{
    Principal,
    attributes::{diagnostics, substitute_template},
};
use haste_fhir_client::url::{Parameter, ParsedParameter, ParsedParameters};
use haste_fhir_model::r4::generated::{
    resources::{AccessPolicyV3, AccessPolicyV3Rule, ResourceType},
    terminology::{Accesspolicyv3rulekind, Accesspolicyv3ruletype, IssueType},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_x_fhir_query::SearchTemplate;
use std::collections::HashMap;

/// What stands for an expression's value in [`CompiledData::representative`]. It reads as
/// a value of every search parameter type: a string, a token's code, a uri, a
/// reference's id, a date (a year), a number and a quantity.
pub const STAND_IN: &str = "2000";

/// Whether a constraint rule permits the data it describes or denies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstraintEffect {
    Permit,
    Deny,
}

/// One constraint rule, compiled.
#[derive(Debug)]
pub struct CompiledConstraint {
    /// The rule's place in the policy, `rule[0].rule[1]`, as the manifest names it.
    pub rule: String,
    pub effect: ConstraintEffect,
    /// The rule's `data` entries, in order.
    pub data: Vec<CompiledData>,
}

/// A constraint rule's `data` entry, compiled: the resources of one type that match one
/// search.
#[derive(Debug)]
pub struct CompiledData {
    pub resource_type: ResourceType,
    /// The search as written, to name it in messages.
    pub search: String,
    template: SearchTemplate,
}

/// A policy's constraint rules, compiled once for one version of it, or why they do not
/// compile. A policy saved since constraints are checked on save always compiles; one
/// that does not must reach nothing through its constraints.
#[derive(Debug)]
pub struct PolicyConstraints(Result<Vec<CompiledConstraint>, OperationOutcomeError>);

impl PolicyConstraints {
    /// Compiles `policy`'s constraint rules, keeping the error if they do not compile.
    #[must_use]
    pub fn compile(policy: &AccessPolicyV3) -> Self {
        PolicyConstraints(compile(policy))
    }

    /// The compiled constraint rules, in document order, nested rules after their
    /// parent.
    ///
    /// # Errors
    ///
    /// Why the policy's constraint rules do not compile.
    pub fn constraints(&self) -> Result<&[CompiledConstraint], &OperationOutcomeError> {
        self.0.as_deref()
    }
}

/// Compiles `policy`'s constraint rules: each `data` entry's resource type and search.
///
/// # Errors
///
/// A rule is neither permit nor deny, or a `data` entry names no resource type, a search
/// that does not parse as x-fhir-query, or a parameter that is not a resource parameter
/// (`_count`, `_sort`, `_include` and the like). The error names the entry's path.
pub fn compile(policy: &AccessPolicyV3) -> Result<Vec<CompiledConstraint>, OperationOutcomeError> {
    let mut constraints = Vec::new();
    compile_rules(
        policy.rule.as_deref().unwrap_or_default(),
        "",
        &mut constraints,
    )?;
    Ok(constraints)
}

fn compile_rules(
    rules: &[AccessPolicyV3Rule],
    parent: &str,
    constraints: &mut Vec<CompiledConstraint>,
) -> Result<(), OperationOutcomeError> {
    for (index, rule) in rules.iter().enumerate() {
        let path = if parent.is_empty() {
            format!("rule[{index}]")
        } else {
            format!("{parent}.rule[{index}]")
        };
        if rule.kind == Accesspolicyv3rulekind::constraint() {
            constraints.push(compile_rule(rule, &path)?);
        }
        if let Some(nested) = &rule.rule {
            compile_rules(nested, &path, constraints)?;
        }
    }
    Ok(())
}

fn compile_rule(
    rule: &AccessPolicyV3Rule,
    path: &str,
) -> Result<CompiledConstraint, OperationOutcomeError> {
    let effect = if rule.type_ == Accesspolicyv3ruletype::permit() {
        ConstraintEffect::Permit
    } else if rule.type_ == Accesspolicyv3ruletype::deny() {
        ConstraintEffect::Deny
    } else {
        return Err(invalid(
            &format!("AccessPolicyV3.{path}.type"),
            "a constraint rule permits or denies",
        ));
    };

    let data = rule
        .data
        .iter()
        .flatten()
        .enumerate()
        .map(|(index, data)| {
            let path = format!("AccessPolicyV3.{path}.data[{index}]");
            let code = data.resourceType.value.as_deref().unwrap_or_default();
            let resource_type = ResourceType::try_from(code).map_err(|_| {
                invalid(
                    &format!("{path}.resourceType"),
                    &format!("'{code}' is not a resource type"),
                )
            })?;
            let search = data.search.value.clone().unwrap_or_default();
            let compiled = CompiledData::new(resource_type, search)
                .map_err(|message| invalid(&format!("{path}.search"), &message))?;
            Ok::<_, OperationOutcomeError>(compiled)
        })
        .collect::<Result<_, _>>()?;

    Ok(CompiledConstraint {
        rule: path.to_string(),
        effect,
        data,
    })
}

impl CompiledData {
    fn new(resource_type: ResourceType, search: String) -> Result<Self, String> {
        let template = SearchTemplate::parse(&search)
            .map_err(|error| format!("invalid x-fhir-query '{search}': {error}"))?;
        let compiled = CompiledData {
            resource_type,
            search,
            template,
        };
        // Names hold no expression, so the stand-ins name what any principal gets.
        compiled.representative_parameters()?;
        Ok(compiled)
    }

    /// The parameters with [`STAND_IN`] for every expression's value: what the planner
    /// gets for this search, its literal text exactly and a value of the right shape in
    /// each expression's place. Planning them checks, before the policy is kept, that the
    /// planner can index the search.
    ///
    /// # Errors
    ///
    /// A parameter is not a resource parameter.
    pub fn representative(&self) -> Result<Vec<Parameter>, OperationOutcomeError> {
        self.representative_parameters()
            .map_err(|message| invalid(&format!("'{}'", self.search), &message))
    }

    fn representative_parameters(&self) -> Result<Vec<Parameter>, String> {
        let stand_ins: HashMap<&str, Vec<&str>> = self
            .template
            .expressions()
            .map(|expression| (expression, vec![STAND_IN]))
            .collect();
        let parameters = self
            .template
            .fill(&stand_ins)
            .map_err(|error| diagnostics(&error))?
            .ok_or_else(|| "a parameter has no value".to_string())?;
        resource_parameters(parameters)
    }

    /// The parameters a resource of [`CompiledData::resource_type`] must match every one
    /// of for `principal`: the search's expressions evaluated with `policy`'s
    /// principal-scope attributes, the principal's built-in fields and FHIR environment
    /// variables. `None` when a parameter is left without a value, as a principal with
    /// no care teams leaves `care-team=CareTeam/{{%principal.careTeams.id}}`: this entry
    /// reaches nothing. An entry with no parameters reaches every resource of its type.
    ///
    /// # Errors
    ///
    /// An expression reads `%request` or an attribute without a value, or fails.
    pub async fn conjunct(
        &self,
        policy: &AccessPolicyV3,
        principal: &Principal,
    ) -> Result<Option<Vec<Parameter>>, OperationOutcomeError> {
        let fail = |message: &str| invalid(&format!("'{}'", self.search), message);
        let Some(parameters) = substitute_template(&self.template, policy, principal)
            .await
            .map_err(|message| fail(&message))?
        else {
            return Ok(None);
        };
        resource_parameters(parameters)
            .map(Some)
            .map_err(|message| fail(&message))
    }
}

/// `parameters`, each a resource parameter.
fn resource_parameters(parameters: ParsedParameters) -> Result<Vec<Parameter>, String> {
    parameters
        .owned_parameters()
        .into_iter()
        .map(|parameter| match parameter {
            ParsedParameter::Resource(parameter) => Ok(parameter),
            ParsedParameter::Result(parameter) => Err(format!(
                "'{}' shapes a result rather than narrowing which resources match, so a \
                 constraint cannot use it",
                parameter.name
            )),
        })
        .collect()
}

fn invalid(path: &str, message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), format!("{path}: {message}."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::v3::AttributeValues;
    use haste_fhir_model::r4::generated::{
        resources::{AccessPolicyV3RuleData, Group, GroupMember, Organization, Resource},
        types::{FHIRCode, FHIRString, Reference},
    };
    use std::sync::Arc;

    fn data(resource_type: &str, search: &str) -> AccessPolicyV3RuleData {
        AccessPolicyV3RuleData {
            resourceType: Box::new(FHIRCode::from(resource_type.to_string())),
            search: Box::new(FHIRString::from(search.to_string())),
        }
    }

    fn constraint(
        type_: haste_fhir_model::r4::generated::terminology::BoundCode<Accesspolicyv3ruletype>,
        data: Vec<AccessPolicyV3RuleData>,
    ) -> AccessPolicyV3Rule {
        AccessPolicyV3Rule {
            kind: Accesspolicyv3rulekind::constraint(),
            type_,
            data: Some(data),
            ..Default::default()
        }
    }

    fn policy(rules: Vec<AccessPolicyV3Rule>) -> AccessPolicyV3 {
        AccessPolicyV3 {
            id: Some("clinic".to_string()),
            rule: Some(rules),
            ..Default::default()
        }
    }

    /// The issue's three constraints, as x-fhir-query.
    fn examples() -> AccessPolicyV3 {
        policy(vec![
            constraint(
                Accesspolicyv3ruletype::permit(),
                vec![data(
                    "Observation",
                    "patient:Patient.organization=Organization/{{%principal.orgs.id}}\
                     &_security:not=R",
                )],
            ),
            constraint(
                Accesspolicyv3ruletype::permit(),
                vec![data("Encounter", "participant={{%principal.practitioner}}")],
            ),
            AccessPolicyV3Rule {
                kind: Accesspolicyv3rulekind::decision(),
                type_: Accesspolicyv3ruletype::permit(),
                rule: Some(vec![constraint(
                    Accesspolicyv3ruletype::deny(),
                    vec![data(
                        "Patient",
                        "_id={{%principal.patientGroups.member.entity\
                         .getReferenceKey(Patient)}}",
                    )],
                )]),
                ..Default::default()
            },
        ])
    }

    fn reference(target: &str) -> Reference {
        Reference {
            reference: Some(Box::new(FHIRString::from(target.to_string()))),
            ..Default::default()
        }
    }

    fn principal(policy: &AccessPolicyV3) -> Principal {
        let mut attributes = AttributeValues::default();
        attributes.insert(
            policy,
            "orgs",
            Arc::new(vec![Resource::Organization(Organization {
                id: Some("o-1".to_string()),
                ..Default::default()
            })]),
        );
        attributes.insert(
            policy,
            "patientGroups",
            Arc::new(vec![Resource::Group(Group {
                id: Some("g-1".to_string()),
                member: Some(vec![
                    GroupMember {
                        entity: Box::new(reference("Patient/a")),
                        ..Default::default()
                    },
                    GroupMember {
                        entity: Box::new(reference("Patient/b")),
                        ..Default::default()
                    },
                ]),
                ..Default::default()
            })]),
        );
        Principal {
            user: "user-1".to_string(),
            practitioner: Some("Practitioner/p-1".to_string()),
            attributes,
        }
    }

    /// Each parameter's key and values.
    fn read(parameters: &[Parameter]) -> Vec<(String, Vec<String>)> {
        parameters
            .iter()
            .map(|parameter| (parameter.key(), parameter.values().into_owned()))
            .collect()
    }

    fn pair(key: &str, values: &[&str]) -> (String, Vec<String>) {
        (
            key.to_string(),
            values.iter().map(ToString::to_string).collect(),
        )
    }

    #[tokio::test]
    async fn constraint_rules_compile_to_conjuncts_per_principal() {
        let policy = examples();
        let principal = principal(&policy);
        let compiled = PolicyConstraints::compile(&policy);
        let constraints = compiled.constraints().unwrap();

        let rules: Vec<_> = constraints
            .iter()
            .map(|constraint| (constraint.rule.as_str(), constraint.effect))
            .collect();
        assert_eq!(
            rules,
            [
                ("rule[0]", ConstraintEffect::Permit),
                ("rule[1]", ConstraintEffect::Permit),
                ("rule[2].rule[0]", ConstraintEffect::Deny),
            ]
        );

        let mut conjuncts = Vec::new();
        for constraint in constraints {
            let data = &constraint.data[0];
            let conjunct = data.conjunct(&policy, &principal).await.unwrap().unwrap();
            conjuncts.push((data.resource_type, read(&conjunct)));
        }
        assert_eq!(
            conjuncts,
            [
                (
                    ResourceType::Observation,
                    vec![
                        pair("patient:Patient.organization", &["Organization/o-1"]),
                        pair("_security:not", &["R"]),
                    ]
                ),
                (
                    ResourceType::Encounter,
                    vec![pair("participant", &["Practitioner/p-1"])]
                ),
                (ResourceType::Patient, vec![pair("_id", &["a", "b"])]),
            ]
        );
    }

    #[tokio::test]
    async fn a_conjunct_without_a_value_reaches_nothing() {
        let policy = examples();
        let principal = Principal {
            user: "user-1".to_string(),
            ..Default::default()
        };
        let compiled = PolicyConstraints::compile(&policy);
        let encounters = &compiled.constraints().unwrap()[1].data[0];
        assert!(
            encounters
                .conjunct(&policy, &principal)
                .await
                .unwrap()
                .is_none()
        );

        // An attribute without a value is refused, not read as an empty list.
        let observations = &compiled.constraints().unwrap()[0].data[0];
        assert!(observations.conjunct(&policy, &principal).await.is_err());
    }

    #[test]
    fn the_representative_has_a_stand_in_for_each_expression() {
        let compiled = PolicyConstraints::compile(&examples());
        let observations = &compiled.constraints().unwrap()[0].data[0];
        assert_eq!(
            read(&observations.representative().unwrap()),
            [
                pair("patient:Patient.organization", &["Organization/2000"]),
                pair("_security:not", &["R"]),
            ]
        );
    }

    #[test]
    fn what_cannot_narrow_a_search_does_not_compile() {
        let refused = |type_, resource_type: &str, search: &str| {
            let policy = policy(vec![constraint(type_, vec![data(resource_type, search)])]);
            compile(&policy).unwrap_err().to_string()
        };

        assert!(
            refused(
                Accesspolicyv3ruletype::permit(),
                "Patient",
                "_count=10&active=true"
            )
            .contains("'_count' shapes a result")
        );
        assert!(
            refused(Accesspolicyv3ruletype::permit(), "Nope", "active=true")
                .contains("rule[0].data[0].resourceType: 'Nope' is not a resource type")
        );
        assert!(
            refused(
                Accesspolicyv3ruletype::permit(),
                "Patient",
                "_id={{%principal.user"
            )
            .contains("invalid x-fhir-query")
        );
        assert!(
            refused(Accesspolicyv3ruletype::null(), "Patient", "active=true")
                .contains("permits or denies")
        );
    }
}
