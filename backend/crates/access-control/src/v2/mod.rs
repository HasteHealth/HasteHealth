//! `AccessPolicyV2` policies, translated to `AccessPolicyV3` when they are loaded.
//!
//! There is no V2 engine: a V2 policy is evaluated as the V3 policy [`translate`] makes of
//! it, in V2's place among a principal's policies ([`evaluate_policies`]). The translation
//! keeps what V2 decided, with one change V3 makes on purpose: a deny rule whose condition
//! is false no longer permits. V2 read it as a permit, V3 reads it as not applicable, so a
//! policy that relied on it stops granting that access.
//!
//! A V2 rule permits, denies or, where its target is false, decides nothing, and a policy
//! grants a request when one of its rules permits and none denies. A V3 rule cannot keep
//! the three apart at every depth, so a rule is translated for one half of them: as a
//! rule that permits exactly where it did, or as one that denies exactly where it did.
//!
//! How each part translates:
//!
//! - `engine` `full-access` is one permit rule with no target or condition.
//! - A rule without `combineBehavior` is a decision rule of its `effect` with its target
//!   and condition, which follow V3's boolean reading: empty is false. A permit rule also
//!   denies where its target holds and its condition does not, as it did in V2: its
//!   condition is then on a nested permit rule, under deny-unless-permit.
//! - `any` permits where one of its rules does and denies where every one does; `all-of`
//!   denies where one does and permits where every one does. "One" is the rules under
//!   permit-overrides or deny-overrides; "every one" is each rule wrapped (deny-unless-permit
//!   or permit-unless-deny) under the other.
//! - A policy whose rules hold none of their own is those rules under deny-overrides: each
//!   is exact, and one that denies ends the policy, as it did in V2. Any other policy is
//!   its rules as what denies, then one deny-unless-permit rule holding them as what
//!   permits, under deny-overrides: it permits where no rule denies and one permits.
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

use haste_fhir_model::{
    shared::generated::resources::{
        AccessPolicyV2, AccessPolicyV2Attribute, AccessPolicyV2Rule, AccessPolicyV3,
        AccessPolicyV3Attribute, AccessPolicyV3AttributeOperation, AccessPolicyV3Rule,
        AccessPolicyV3RuleCondition, AccessPolicyV3RuleTarget,
    },
    terminology::{
        AccessPolicyAttributeOperationTypes, AccessPolicyRuleEffect, AccessPolicyv2CombineBehavior,
        AccessPolicyv2Engine, Accesspolicyv3attributescope, Accesspolicyv3combining,
        Accesspolicyv3rulekind, Accesspolicyv3ruletype, BoundCode, IssueType,
    },
    types::{FHIRCode, FHIRId, FHIRString},
};
// AccessPolicyV2's own expression element. It reads as FHIR's `Expression`
// does, and is the same in every FHIR version, which that type is not.
use haste_fhir_model::shared::generated::resources::AccessPolicyV2RuleTargetExpression as Expression;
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
    let rule = rules.policy(policy.rule.as_deref().unwrap_or_default())?;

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

/// What a translated rule keeps of a V2 rule's decision.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Half {
    /// It permits exactly where the V2 rule permitted, and never elsewhere.
    Permits,
    /// It denies exactly where the V2 rule denied, and never elsewhere.
    Denies,
}

impl Half {
    /// The rule type that decides this half.
    fn type_(self) -> BoundCode<Accesspolicyv3ruletype> {
        match self {
            Half::Permits => Accesspolicyv3ruletype::permit(),
            Half::Denies => Accesspolicyv3ruletype::deny(),
        }
    }

    /// The combining under which one rule deciding this half is enough.
    fn overrides(self) -> BoundCode<Accesspolicyv3combining> {
        match self {
            Half::Permits => Accesspolicyv3combining::permit_overrides(),
            Half::Denies => Accesspolicyv3combining::deny_overrides(),
        }
    }

    /// The combining under which every rule must decide this half: one that does not
    /// decides the other.
    fn unless(self) -> BoundCode<Accesspolicyv3combining> {
        match self {
            Half::Permits => Accesspolicyv3combining::deny_unless_permit(),
            Half::Denies => Accesspolicyv3combining::permit_unless_deny(),
        }
    }

    fn other(self) -> Self {
        match self {
            Half::Permits => Half::Denies,
            Half::Denies => Half::Permits,
        }
    }
}

impl Rules<'_> {
    /// A policy's `rules` as V3 rules under deny-overrides.
    fn policy(
        &self,
        rules: &[AccessPolicyV2Rule],
    ) -> Result<Vec<AccessPolicyV3Rule>, OperationOutcomeError> {
        let translated = |half| {
            rules
                .iter()
                .enumerate()
                .map(|(index, rule)| {
                    self.rule(rule, &format!("AccessPolicyV2.rule[{index}]"), half)
                })
                .collect::<Result<Vec<_>, _>>()
        };
        let denies = translated(Half::Denies)?;
        let permits = translated(Half::Permits)?;

        // A rule holding none of its own needs one half only: what denies for it also
        // permits exactly where it did, and one that never denies is what permits for
        // it. So each is evaluated once.
        if rules.iter().all(|rule| rule.rule.is_none()) {
            return Ok(denies
                .into_iter()
                .zip(permits)
                .filter_map(|(denies, permits)| denies.or(permits))
                .collect());
        }
        // What denies may permit elsewhere, so the last rule denies unless a rule permits.
        let permits: Vec<_> = permits.into_iter().flatten().collect();
        let permitted = AccessPolicyV3Rule {
            combining: Some(Half::Permits.unless()),
            rule: (!permits.is_empty()).then_some(permits),
            ..decision(Accesspolicyv3ruletype::deny())
        };
        Ok(denies.into_iter().flatten().chain([permitted]).collect())
    }

    /// `rule`, which `path` names, as a V3 rule that decides `half` exactly where `rule`
    /// did and may decide the other half elsewhere. `None` when `rule` never decides
    /// `half`.
    fn rule(
        &self,
        rule: &AccessPolicyV2Rule,
        path: &str,
        half: Half,
    ) -> Result<Option<AccessPolicyV3Rule>, OperationOutcomeError> {
        let target = self.target(rule, path)?;
        let combine = rule
            .combineBehavior
            .as_ref()
            .filter(|combine| **combine != AccessPolicyv2CombineBehavior::null());
        match combine {
            None => self.conditioned(rule, path, half, target),
            Some(combine) => self.combined(rule, combine, path, half, target),
        }
    }

    /// [`Rules::rule`] for a rule without `combineBehavior`, which decides by its `effect`
    /// where `target` and its condition hold.
    fn conditioned(
        &self,
        rule: &AccessPolicyV2Rule,
        path: &str,
        half: Half,
        target: Option<String>,
    ) -> Result<Option<AccessPolicyV3Rule>, OperationOutcomeError> {
        if rule.rule.is_some() {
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
        let effect = effect(rule, path)?;

        if effect == half.type_() {
            return Ok(Some(self.gates(
                named(rule, effect),
                target,
                Some(condition),
            )));
        }
        // A deny rule never permits, and a permit rule whose condition is always true
        // never denies.
        if half == Half::Permits || condition.trim() == "true" {
            return Ok(None);
        }
        // A permit rule denies where its target holds and its condition does not.
        let permit = self.gates(decision(effect), None, Some(condition));
        let unless_permitted = AccessPolicyV3Rule {
            combining: Some(Half::Permits.unless()),
            rule: Some(vec![permit]),
            ..named(rule, Accesspolicyv3ruletype::permit())
        };
        Ok(Some(self.gates(unless_permitted, target, None)))
    }

    /// [`Rules::rule`] for a rule that decides by the rules it holds: `combine` is `any`
    /// or `all-of`, and `target` gates it.
    fn combined(
        &self,
        rule: &AccessPolicyV2Rule,
        combine: &BoundCode<AccessPolicyv2CombineBehavior>,
        path: &str,
        half: Half,
        target: Option<String>,
    ) -> Result<Option<AccessPolicyV3Rule>, OperationOutcomeError> {
        if rule.condition.is_some() {
            return Err(invalid(
                &format!("{path}.condition"),
                "a rule with a combineBehavior cannot carry a condition",
            ));
        }
        // Whether one nested rule deciding `half` is enough, or every one must.
        let one = if *combine == AccessPolicyv2CombineBehavior::any() {
            half == Half::Permits
        } else if *combine == AccessPolicyv2CombineBehavior::all_of() {
            half == Half::Denies
        } else {
            return Err(invalid(
                &format!("{path}.combineBehavior"),
                "the combineBehavior is not any or all-of",
            ));
        };
        let children = rule
            .rule
            .as_deref()
            .unwrap_or_default()
            .iter()
            .enumerate()
            .map(|(index, child)| self.rule(child, &format!("{path}.rule[{index}]"), half))
            .collect::<Result<Vec<_>, _>>()?;
        let parent = |combining, children| AccessPolicyV3Rule {
            combining: Some(combining),
            rule: Some(children),
            ..named(rule, half.type_())
        };

        let decided = if one {
            let children: Vec<_> = children.into_iter().flatten().collect();
            (!children.is_empty()).then(|| parent(half.overrides(), children))
        } else if children.is_empty() {
            // V2's `all-of` with no rules permits, and its `any` with none denies.
            Some(named(rule, half.type_()))
        } else {
            // One that never decides `half` leaves the rule never deciding it.
            children
                .into_iter()
                .map(|child| child.map(|child| must(half, child)))
                .collect::<Option<Vec<_>>>()
                .map(|children| parent(half.other().overrides(), children))
        };
        Ok(decided.map(|decided| self.gates(decided, target, None)))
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

/// A decision rule of `type_` that keeps `rule`'s name and description.
fn named(
    rule: &AccessPolicyV2Rule,
    type_: BoundCode<Accesspolicyv3ruletype>,
) -> AccessPolicyV3Rule {
    AccessPolicyV3Rule {
        name: Some(rule.name.clone()),
        description: rule.description.clone(),
        ..decision(type_)
    }
}

/// `rule`, wrapped so that it decides `half` where it did and the other half elsewhere:
/// one of the rules that must all decide `half`.
fn must(half: Half, rule: AccessPolicyV3Rule) -> AccessPolicyV3Rule {
    AccessPolicyV3Rule {
        combining: Some(half.unless()),
        rule: Some(vec![rule]),
        ..decision(half.type_())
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
