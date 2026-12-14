//! `AccessPolicyV2` policies, translated to `AccessPolicyV3` when they are loaded.
//!
//! There is no V2 engine: a V2 policy is evaluated as the V3 policy [`translate`] makes of
//! it, in V2's place among a principal's policies ([`evaluate_policies`]). The translation
//! keeps what V2 decided, with two changes V3 makes on purpose:
//!
//! - A deny rule whose condition is false no longer permits. V2 read it as a permit, V3
//!   reads it as not applicable, so a policy that relied on it stops granting that access.
//! - A permit rule whose target holds and whose condition is false is not applicable, not
//!   a deny, so it no longer ends the policy for the rules after it.
//!
//! How each part translates:
//!
//! - `engine` `full-access` is one permit rule with no target or condition.
//! - A rule without `combineBehavior` is a decision rule of its `effect` with its target
//!   and condition, which follow V3's boolean reading: empty is false.
//! - `any` is a rule whose nested rules combine permit-overrides.
//! - `all-of` is a rule whose condition is every child's target, so it does not apply
//!   unless they all do. Its children, each wrapped deny-unless-permit, combine
//!   deny-overrides: it permits when every child permits and denies otherwise.
//! - The policy's rules combine deny-overrides: a rule that denies ends the policy, as it
//!   did in V2.
//! - An `attribute` whose operation reads neither `%request` nor another attribute, and
//!   that no other attribute reads, is principal scope; any other is request scope, within
//!   its limits. A target reading a request-scope attribute moves into its rule's
//!   condition, where V3 allows it.
//! - `%user.id` is `%principal.user`. A search attribute's value is the resources the
//!   search returns, not its Bundle, so `%x.entry.resource` and `%x.entry` read `%x`.
//! - An operation's `path` or `params` written in `FHIRPath` becomes x-fhir-query. A
//!   read's whole target is one `{{ }}` expression; a search's parameters must be string
//!   literals and terms joined by `+`, and a search-type's resource type one literal.
//!
//! The deprecated `target.link` is not part of the policy: the server reads it as an
//! assignment.
//!
//! [`evaluate_policies`]: crate::evaluate_policies

#[cfg(test)]
mod tests;
mod text;

use haste_fhir_model::IssueType;
use haste_fhir_model::{
    r4::generated::{
        resources::{
            AccessPolicyV2, AccessPolicyV2Attribute, AccessPolicyV2Rule, AccessPolicyV3,
            AccessPolicyV3Attribute, AccessPolicyV3AttributeOperation, AccessPolicyV3Rule,
            AccessPolicyV3RuleCondition, AccessPolicyV3RuleTarget,
        },
        types::{FHIRCode, FHIRId, FHIRString},
    },
    terminology::{
        AccessPolicyAttributeOperationTypes, AccessPolicyRuleEffect, AccessPolicyv2CombineBehavior,
        AccessPolicyv2Engine, Accesspolicyv3attributescope, Accesspolicyv3combining,
        Accesspolicyv3rulekind, Accesspolicyv3ruletype, BoundCode,
    },
};
// AccessPolicyV2's own expression element. It reads as FHIR's `Expression`
// does, and is the same in every FHIR version, which that type is not.
use haste_fhir_model::r4::generated::resources::AccessPolicyV2RuleTargetExpression as Expression;
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::external_constants;
use haste_x_fhir_query::{ReadTemplate, SearchTemplate};
use text::{Rewrite, concatenation_query, string_literal};

const FHIRPATH: &str = "text/fhirpath";
const X_FHIR_QUERY: &str = "application/x-fhir-query";

/// `%target`, which V3 gives every policy that does not declare it: a request-scope read
/// of the request's instance.
const TARGET: &str = "target";

/// The V3 policy that decides as `policy`, of a project of `release`, did, without a
/// manifest: the server builds it
/// as it does for a stored V3 policy, which also checks the result against V3's limits.
/// Its id is `AccessPolicyV2/<id>`, so it is told apart from a V3 policy of the same id.
///
/// # Errors
///
/// What V2 refused to evaluate or V3 cannot express, with its path: no engine or an
/// unknown one; a rule without `combineBehavior` holding rules or lacking a condition,
/// an `any` or `all-of` rule with a condition, an unknown `combineBehavior` or `effect`; a
/// target or condition not in `FHIRPath`; an attribute without an operation, with an
/// unknown operation type, a dynamic search-type resource type, or parameters that do
/// not make x-fhir-query.
pub fn translate(
    release: FHIRRelease,
    policy: &AccessPolicyV2,
) -> Result<AccessPolicyV3, OperationOutcomeError> {
    let engine = &policy.engine;
    let (attribute, rule) = if *engine == AccessPolicyv2Engine::full_access() {
        (Vec::new(), vec![decision(Accesspolicyv3ruletype::permit())])
    } else if *engine == AccessPolicyv2Engine::rule_engine() {
        rule_engine(release, policy)?
    } else if *engine == AccessPolicyv2Engine::null() {
        return Err(invalid(
            "AccessPolicyV2.engine",
            "the policy names no engine",
        ));
    } else {
        return Err(invalid(
            "AccessPolicyV2.engine",
            "the engine is not full-access or rule-engine",
        ));
    };

    Ok(AccessPolicyV3 {
        id: Some(match &policy.id {
            Some(id) => format!("AccessPolicyV2/{id}"),
            None => "AccessPolicyV2".to_string(),
        }),
        name: Some(policy.name.clone()),
        description: policy.description.clone(),
        combining: Accesspolicyv3combining::deny_overrides(),
        attribute: (!attribute.is_empty()).then_some(attribute),
        rule: Some(rule),
        ..Default::default()
    })
}

/// A `rule-engine` policy's attributes and rules.
fn rule_engine(
    release: FHIRRelease,
    policy: &AccessPolicyV2,
) -> Result<(Vec<AccessPolicyV3Attribute>, Vec<AccessPolicyV3Rule>), OperationOutcomeError> {
    let declared = policy.attribute.as_deref().unwrap_or_default();
    let searches: Vec<&str> = declared
        .iter()
        .filter(|attribute| {
            attribute.operation.as_ref().is_some_and(|operation| {
                operation.type_ != AccessPolicyAttributeOperationTypes::read()
            })
        })
        .map(attribute_id)
        .collect();
    let rewrite = Rewrite {
        searches: &searches,
    };

    let attributes = declared
        .iter()
        .enumerate()
        .map(|(index, attribute)| Attribute::of(release, index, attribute, &rewrite))
        .collect::<Result<Vec<_>, _>>()?;
    let ids: Vec<&str> = attributes.iter().map(|attribute| attribute.id).collect();
    let is_attribute = |name: &str| name == TARGET || ids.contains(&name);
    let read_by_another: Vec<&str> = attributes
        .iter()
        .flat_map(|attribute| &attribute.reads)
        .map(String::as_str)
        .filter(|name| ids.contains(name))
        .collect();
    let request: Vec<bool> = attributes
        .iter()
        .map(|attribute| {
            read_by_another.contains(&attribute.id)
                || attribute
                    .reads
                    .iter()
                    .any(|name| name == "request" || is_attribute(name))
        })
        .collect();
    let scoped: Vec<(Attribute, bool)> = attributes.into_iter().zip(request).collect();

    let request_scoped: Vec<&str> = scoped
        .iter()
        .filter(|(_, request)| *request)
        .map(|(attribute, _)| attribute.id)
        .chain((!ids.contains(&TARGET)).then_some(TARGET))
        .collect();
    let rules = Rules {
        rewrite: &rewrite,
        request_scoped: &request_scoped,
    };
    let rule = policy
        .rule
        .iter()
        .flatten()
        .enumerate()
        .map(|(index, rule)| rules.rule(rule, &format!("AccessPolicyV2.rule[{index}]"), false))
        .collect::<Result<_, _>>()?;

    let attribute = scoped
        .into_iter()
        .map(|(attribute, request)| AccessPolicyV3Attribute {
            attributeId: Box::new(FHIRId::from(attribute.id.to_string())),
            scope: if request {
                Accesspolicyv3attributescope::request()
            } else {
                Accesspolicyv3attributescope::principal()
            },
            operation: Some(attribute.operation),
        })
        .collect();
    Ok((attribute, rule))
}

fn attribute_id(attribute: &AccessPolicyV2Attribute) -> &str {
    attribute.attributeId.value.as_deref().unwrap_or_default()
}

/// An attribute, its operation as V3 writes it.
struct Attribute<'p> {
    id: &'p str,
    operation: AccessPolicyV3AttributeOperation,
    /// The names of the variables its parameters read: `request`, `principal`, attribute
    /// ids.
    reads: Vec<String>,
}

impl<'p> Attribute<'p> {
    fn of(
        release: FHIRRelease,
        index: usize,
        attribute: &'p AccessPolicyV2Attribute,
        rewrite: &Rewrite<'_>,
    ) -> Result<Self, OperationOutcomeError> {
        let id = attribute_id(attribute);
        let path = format!("AccessPolicyV2.attribute[{index}].operation");
        let operation = attribute
            .operation
            .as_ref()
            .ok_or_else(|| invalid(&path, &format!("attribute '{id}' has no operation")))?;
        let type_ = &operation.type_;
        let target_path = format!("{path}.path");
        let params_path = format!("{path}.params");
        let read = *type_ == AccessPolicyAttributeOperationTypes::read();

        let (resource_type, parameters) = if read {
            let parameters = match written(operation.path.as_ref(), &target_path)? {
                Written::FhirPath(target) => format!("{{{{{}}}}}", rewrite.expression(target)),
                Written::Query(target) => rewrite.query(target),
            };
            (None, parameters)
        } else if *type_ == AccessPolicyAttributeOperationTypes::search_type() {
            let resource_type = search_type(release, operation.path.as_ref(), &target_path)?;
            let parameters = search(operation.params.as_ref(), &params_path, rewrite)?;
            (Some(resource_type), parameters)
        } else if *type_ == AccessPolicyAttributeOperationTypes::search_system() {
            let parameters = search(operation.params.as_ref(), &params_path, rewrite)?;
            (None, parameters)
        } else {
            return Err(invalid(
                &format!("{path}.type"),
                "the operation type is not read, search-type or search-system",
            ));
        };

        let at = if read { &target_path } else { &params_path };
        let reads = reads(release, read, &parameters).map_err(|message| invalid(at, &message))?;
        Ok(Attribute {
            id,
            operation: AccessPolicyV3AttributeOperation {
                type_: type_.clone(),
                resourceType: resource_type
                    .map(|resource_type| Box::new(FHIRCode::from(resource_type))),
                parameters: Some(Box::new(FHIRString::from(parameters))),
            },
            reads,
        })
    }
}

/// A V2 expression's text and how it is written.
enum Written<'e> {
    FhirPath(&'e str),
    Query(&'e str),
}

/// `expression`, which `path` names.
fn written<'e>(
    expression: Option<&'e Expression>,
    path: &str,
) -> Result<Written<'e>, OperationOutcomeError> {
    let expression = expression.ok_or_else(|| invalid(path, "it is missing"))?;
    let text = expression
        .expression
        .as_ref()
        .and_then(|text| text.value.as_deref())
        .ok_or_else(|| invalid(path, "the expression has no text"))?;
    match expression.language.value.as_deref() {
        Some(FHIRPATH) => Ok(Written::FhirPath(text)),
        Some(X_FHIR_QUERY) => Ok(Written::Query(text)),
        language => Err(invalid(
            path,
            &format!(
                "the language '{}' is not {FHIRPATH} or {X_FHIR_QUERY}",
                language.unwrap_or_default()
            ),
        )),
    }
}

/// A search-type's resource type, one of `release`, which V3 fixes: a string literal or
/// literal text.
fn search_type(
    release: FHIRRelease,
    path: Option<&Expression>,
    at: &str,
) -> Result<String, OperationOutcomeError> {
    let name = match written(path, at)? {
        Written::FhirPath(expression) => string_literal(expression.trim()),
        Written::Query(text) => (!text.contains("{{")).then(|| text.trim().to_string()),
    }
    .ok_or_else(|| {
        invalid(
            at,
            "a search-type's resource type must be written as it is, not computed",
        )
    })?;
    AnyResourceType::parse(release, &name)
        .map_err(|_| invalid(at, &format!("'{name}' is not a resource type")))?;
    Ok(name)
}

/// A search's parameters as x-fhir-query.
fn search(
    params: Option<&Expression>,
    path: &str,
    rewrite: &Rewrite<'_>,
) -> Result<String, OperationOutcomeError> {
    match written(params, path)? {
        Written::FhirPath(expression) => concatenation_query(&rewrite.expression(expression))
            .map_err(|message| invalid(path, &message)),
        Written::Query(query) => Ok(rewrite.query(query)),
    }
}

/// The names of the variables the x-fhir-query `parameters` read.
fn reads(release: FHIRRelease, read: bool, parameters: &str) -> Result<Vec<String>, String> {
    let expressions: Vec<String> = if read {
        ReadTemplate::parse(release, parameters)
            .map(|template| template.expressions().map(str::to_string).collect())
    } else {
        SearchTemplate::parse(parameters)
            .map(|template| template.expressions().map(str::to_string).collect())
    }
    .map_err(|error| format!("invalid x-fhir-query '{parameters}': {error}"))?;

    expressions
        .iter()
        .try_fold(Vec::new(), |mut names, expression| {
            let constants = external_constants(expression)
                .map_err(|error| format!("invalid FHIRPath '{expression}': {error}"))?;
            names.extend(constants.into_iter().map(|constant| constant.name));
            Ok(names)
        })
}

/// What every rule of one policy's translation shares.
struct Rules<'a> {
    rewrite: &'a Rewrite<'a>,
    /// The request-scope attributes, which a V3 target cannot read.
    request_scoped: &'a [&'a str],
}

impl Rules<'_> {
    /// `rule`, which `path` names. When `gated`, its parent checks its target already.
    fn rule(
        &self,
        rule: &AccessPolicyV2Rule,
        path: &str,
        gated: bool,
    ) -> Result<AccessPolicyV3Rule, OperationOutcomeError> {
        let target = if gated {
            None
        } else {
            self.target(rule, path)?
        };
        let named = |type_| AccessPolicyV3Rule {
            name: Some(rule.name.clone()),
            description: rule.description.clone(),
            ..decision(type_)
        };
        let combine = rule
            .combineBehavior
            .as_ref()
            .filter(|combine| **combine != AccessPolicyv2CombineBehavior::null());
        let nested = rule.rule.as_deref();

        let Some(combine) = combine else {
            if nested.is_some() {
                return Err(invalid(
                    &format!("{path}.rule"),
                    "a rule without combineBehavior cannot hold rules",
                ));
            }
            let condition = rule.condition.as_ref().ok_or_else(|| {
                invalid(
                    &format!("{path}.condition"),
                    "a rule without combineBehavior needs a condition",
                )
            })?;
            let condition = self.fhirpath(&condition.expression, &format!("{path}.condition"))?;
            return Ok(self.gates(named(effect(rule, path)?), target, Some(condition)));
        };

        if rule.condition.is_some() {
            return Err(invalid(
                &format!("{path}.condition"),
                "a rule with a combineBehavior cannot carry a condition",
            ));
        }
        let nested = nested.unwrap_or_default();
        let child_path = |index: usize| format!("{path}.rule[{index}]");

        if *combine == AccessPolicyv2CombineBehavior::any() {
            // V2's `any` with no rules denies.
            if nested.is_empty() {
                return Ok(self.gates(named(Accesspolicyv3ruletype::deny()), target, None));
            }
            let children = nested
                .iter()
                .enumerate()
                .map(|(index, child)| self.rule(child, &child_path(index), false))
                .collect::<Result<_, _>>()?;
            let parent = AccessPolicyV3Rule {
                combining: Some(Accesspolicyv3combining::permit_overrides()),
                rule: Some(children),
                ..named(Accesspolicyv3ruletype::permit())
            };
            Ok(self.gates(parent, target, None))
        } else if *combine == AccessPolicyv2CombineBehavior::all_of() {
            // V2's `all-of` with no rules permits.
            if nested.is_empty() {
                return Ok(self.gates(named(Accesspolicyv3ruletype::permit()), target, None));
            }
            let gate = nested
                .iter()
                .enumerate()
                .map(|(index, child)| self.target(child, &child_path(index)))
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .flatten()
                .reduce(|left, right| conjunction(&left, &right));
            let children = nested
                .iter()
                .enumerate()
                .map(|(index, child)| self.rule(child, &child_path(index), true).map(must_permit))
                .collect::<Result<_, _>>()?;
            let parent = AccessPolicyV3Rule {
                combining: Some(Accesspolicyv3combining::deny_overrides()),
                rule: Some(children),
                ..named(Accesspolicyv3ruletype::permit())
            };
            Ok(self.gates(parent, target, gate))
        } else {
            Err(invalid(
                &format!("{path}.combineBehavior"),
                "the combineBehavior is not any or all-of",
            ))
        }
    }

    /// `rule`'s target as V3 reads it.
    fn target(
        &self,
        rule: &AccessPolicyV2Rule,
        path: &str,
    ) -> Result<Option<String>, OperationOutcomeError> {
        rule.target
            .as_ref()
            .map(|target| self.fhirpath(&target.expression, &format!("{path}.target")))
            .transpose()
    }

    /// The `FHIRPath` `expression`, which `path` names, as V3 reads it.
    fn fhirpath(
        &self,
        expression: &Expression,
        path: &str,
    ) -> Result<String, OperationOutcomeError> {
        match written(Some(expression), path)? {
            Written::FhirPath(expression) => Ok(self.rewrite.expression(expression)),
            Written::Query(_) => Err(invalid(path, &format!("a rule's expression is {FHIRPATH}"))),
        }
    }

    /// `rule` gated by `target` and `condition`. A target that reads a request-scope
    /// attribute joins the condition.
    fn gates(
        &self,
        mut rule: AccessPolicyV3Rule,
        target: Option<String>,
        condition: Option<String>,
    ) -> AccessPolicyV3Rule {
        let (target, condition) = match target {
            Some(target) if self.reads_request_scope(&target) => {
                let condition = match condition {
                    Some(condition) => conjunction(&target, &condition),
                    None => target,
                };
                (None, Some(condition))
            }
            target => (target, condition),
        };
        rule.target = target.map(|expression| AccessPolicyV3RuleTarget {
            expression: Box::new(expression.into()),
        });
        rule.condition = condition.map(|expression| AccessPolicyV3RuleCondition {
            expression: Box::new(expression.into()),
        });
        rule
    }

    /// Whether `expression` reads a request-scope attribute. One that does not parse fails
    /// when the policy is checked, wherever it is.
    fn reads_request_scope(&self, expression: &str) -> bool {
        external_constants(expression).is_ok_and(|constants| {
            constants
                .iter()
                .any(|constant| self.request_scoped.contains(&constant.name.as_str()))
        })
    }
}

/// A decision rule of `type_` with nothing else.
fn decision(type_: BoundCode<Accesspolicyv3ruletype>) -> AccessPolicyV3Rule {
    AccessPolicyV3Rule {
        kind: Accesspolicyv3rulekind::decision(),
        type_,
        ..Default::default()
    }
}

/// `rule`, wrapped so that anything but its permit is a deny: one child of an `all-of`.
fn must_permit(rule: AccessPolicyV3Rule) -> AccessPolicyV3Rule {
    AccessPolicyV3Rule {
        combining: Some(Accesspolicyv3combining::deny_unless_permit()),
        rule: Some(vec![rule]),
        ..decision(Accesspolicyv3ruletype::permit())
    }
}

/// The rule type of a rule's `effect`, permit when it names none.
fn effect(
    rule: &AccessPolicyV2Rule,
    path: &str,
) -> Result<BoundCode<Accesspolicyv3ruletype>, OperationOutcomeError> {
    match &rule.effect {
        None => Ok(Accesspolicyv3ruletype::permit()),
        Some(effect)
            if *effect == AccessPolicyRuleEffect::permit()
                || *effect == AccessPolicyRuleEffect::null() =>
        {
            Ok(Accesspolicyv3ruletype::permit())
        }
        Some(effect) if *effect == AccessPolicyRuleEffect::deny() => {
            Ok(Accesspolicyv3ruletype::deny())
        }
        Some(_) => Err(invalid(
            &format!("{path}.effect"),
            "the effect is not permit or deny",
        )),
    }
}

/// Both `FHIRPath` expressions, under V3's reading of `and`: empty is false. A line
/// comment in one ends before its closing parenthesis.
fn conjunction(left: &str, right: &str) -> String {
    let group = |expression: &str| {
        if expression.contains("//") {
            format!("({expression}\n)")
        } else {
            format!("({expression})")
        }
    };
    format!("{} and {}", group(left), group(right))
}

fn invalid(path: &str, message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), format!("{path}: {message}."))
}
