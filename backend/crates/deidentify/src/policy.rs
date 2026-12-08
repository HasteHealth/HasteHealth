//! The rules of a `DeidentificationPolicy`: how they are identified, ordered,
//! merged over a parent policy, and what each action may be given.

use haste_fhir_model::r4::generated::{
    resources::{
        DeidentificationPolicy, DeidentificationPolicyRule, DeidentificationPolicyRuleParam,
    },
    terminology::Deidentificationpolicyaction as ActionCode,
};
use std::{collections::HashMap, fmt};

/// Why a policy is refused: the element that is wrong and what is wrong with it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{at}: {message}.")]
pub struct PolicyError {
    pub at: String,
    pub message: String,
}

pub(crate) fn invalid(at: &str, message: impl Into<String>) -> PolicyError {
    PolicyError {
        at: at.to_string(),
        message: message.into(),
    }
}

/// What a rule matches. Variant order is the resolution precedence, so
/// sorting by it puts the most specific targets first.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetKey {
    Path(String),
    Extension(String),
    Type(String),
}

/// The target of `rule`, or `None` unless exactly one of path, type and
/// extension is set.
#[must_use]
pub fn target_key(rule: &DeidentificationPolicyRule) -> Option<TargetKey> {
    let target = &rule.target;
    let path = target.path.as_ref().and_then(|v| v.value.clone());
    let kind = target.type_.as_ref().and_then(|v| v.value.clone());
    let extension = target.extension.as_ref().and_then(|v| v.value.clone());
    match (path, kind, extension) {
        (Some(path), None, None) => Some(TargetKey::Path(path)),
        (None, Some(kind), None) => Some(TargetKey::Type(kind)),
        (None, None, Some(url)) => Some(TargetKey::Extension(url)),
        _ => None,
    }
}

/// Orders rules by precedence then target, so equal policies serialize equally
/// and diffs are semantic.
pub fn sort_rules(policy: &mut DeidentificationPolicy) {
    if let Some(rules) = policy.rule.as_mut() {
        rules.sort_by_cached_key(target_key);
    }
}

/// Resolves `child` against its `parent`: the child's rules override the
/// parent's by target identity, parent rules it does not mention carry over
/// and the child's `default` applies.
#[must_use]
pub fn merge(
    parent: &DeidentificationPolicy,
    child: &DeidentificationPolicy,
) -> DeidentificationPolicy {
    let by_target: HashMap<Option<TargetKey>, &DeidentificationPolicyRule> = parent
        .rule
        .iter()
        .chain(&child.rule)
        .flatten()
        .map(|rule| (target_key(rule), rule))
        .collect();
    let mut merged = child.clone();
    merged.rule = Some(by_target.into_values().cloned().collect());
    sort_rules(&mut merged);
    merged
}

pub(crate) fn is_semver(version: &str) -> bool {
    let core_end = version.find(['-', '+']).unwrap_or(version.len());
    let (core, rest) = version.split_at(core_end);
    let numeric = |p: &str| {
        !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) && (p == "0" || !p.starts_with('0'))
    };
    let parts: Vec<&str> = core.split('.').collect();
    let tail_ok = rest.is_empty()
        || rest[1..]
            .split(['-', '+', '.'])
            .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric()));
    parts.len() == 3 && parts.iter().all(|p| numeric(p)) && tail_ok
}

/// What `generalize` reduces a value to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reduce {
    Year,
    YearMonth,
    Zip3,
    /// The lower bound of the band of this many years the age falls in.
    AgeBand(u32),
    /// The first characters, this many.
    Truncate(usize),
    /// A case may also drop the value, or leave it as it is.
    Redact,
    Keep,
}

const REDUCTIONS: &str = "year, yearMonth, zip3, ageBand:n or truncate:n";

impl fmt::Display for Reduce {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Year => f.write_str("year"),
            Self::YearMonth => f.write_str("yearMonth"),
            Self::Zip3 => f.write_str("zip3"),
            Self::AgeBand(years) => write!(f, "ageBand:{years}"),
            Self::Truncate(length) => write!(f, "truncate:{length}"),
            Self::Redact => f.write_str("redact"),
            Self::Keep => f.write_str("keep"),
        }
    }
}

impl Reduce {
    /// `month` is what `yearMonth` was first called and still reads as it.
    fn parse(code: &str, in_case: bool) -> Option<Self> {
        let counted = |n: &str| n.parse::<u32>().ok().filter(|n| *n > 0);
        match (code, code.split_once(':')) {
            ("year", _) => Some(Self::Year),
            ("yearMonth" | "month", _) => Some(Self::YearMonth),
            ("zip3", _) => Some(Self::Zip3),
            ("redact", _) if in_case => Some(Self::Redact),
            ("keep", _) if in_case => Some(Self::Keep),
            (_, Some(("ageBand", n))) => counted(n).map(Self::AgeBand),
            (_, Some(("truncate", n))) => counted(n).map(|n| Self::Truncate(n as usize)),
            _ => None,
        }
    }

    /// Whether a value of `type_name` can be reduced this way.
    pub(crate) fn fits(self, type_name: &str) -> bool {
        match self {
            Self::Year | Self::YearMonth => matches!(type_name, "date" | "dateTime"),
            Self::Zip3 => type_name == "string",
            Self::AgeBand(_) => matches!(
                type_name,
                "integer" | "unsignedInt" | "positiveInt" | "decimal" | "Age" | "Quantity"
            ),
            Self::Truncate(_) => {
                matches!(
                    type_name,
                    "string"
                        | "markdown"
                        | "code"
                        | "id"
                        | "uri"
                        | "url"
                        | "canonical"
                        | "oid"
                        | "uuid"
                ) || type_name == "http://hl7.org/fhirpath/System.String"
            }
            Self::Redact | Self::Keep => true,
        }
    }
}

/// One condition of a `generalize`: where `when` holds for the value, `to`
/// decides what becomes of it.
#[derive(Clone, Debug)]
pub(crate) struct Case {
    pub when: String,
    pub to: Reduce,
}

#[derive(Clone, Debug)]
pub(crate) struct Generalize {
    pub cases: Vec<Case>,
    /// What applies when no case holds. Without it such a value is redacted.
    pub otherwise: Option<Reduce>,
    /// Only a date that puts its subject over this age is reduced.
    pub age_over: Option<u32>,
}

impl Generalize {
    pub(crate) fn reductions(&self) -> impl Iterator<Item = Reduce> + '_ {
        self.cases.iter().map(|c| c.to).chain(self.otherwise)
    }
}

/// What a rule does, before it is fitted to the type of what it targets.
#[derive(Clone, Debug)]
pub(crate) enum Action {
    Keep,
    Redact,
    Substitute(String),
    Generalize(Generalize),
    /// cryptoHash, pseudonymize, encrypt, dateShift and perturb take a project
    /// key. Their parameters are checked here; until an engine holds a key the
    /// elements they target are redacted.
    Keyed(&'static str),
}

/// The predicate must parse, and reads nothing but the element it is asked
/// about: the walk holds no other part of the resource to show it.
fn check_predicate(when: &str, at: &str) -> Result<(), PolicyError> {
    let constants = haste_fhirpath::external_constants(when)
        .map_err(|error| invalid(at, format!("case predicate '{when}': {error}")))?;
    constants
        .iter()
        .find(|c| haste_fhirpath::fhir_environment_variable(&c.name).is_none())
        .map_or(Ok(()), |c| {
            Err(invalid(
                at,
                format!(
                    "case predicate '{when}' reads %{}, and a predicate sees the matched element only",
                    c.name
                ),
            ))
        })
}

fn generalize(
    param: &DeidentificationPolicyRuleParam,
    at: &str,
) -> Result<Generalize, PolicyError> {
    let reduce = |code: Option<&str>, in_case: bool, name: &str| {
        code.and_then(|code| Reduce::parse(code, in_case))
            .ok_or_else(|| {
                let extra = if in_case { ", redact or keep" } else { "" };
                invalid(at, format!("param '{name}' must be {REDUCTIONS}{extra}"))
            })
    };
    let otherwise = param
        .to
        .as_ref()
        .map(|to| reduce(to.value.as_deref(), false, "to"))
        .transpose()?;
    let cases = param
        .case
        .iter()
        .flatten()
        .map(|case| {
            let when = case.when.value.clone().unwrap_or_default();
            check_predicate(&when, at)?;
            Ok(Case {
                when,
                to: reduce(case.to.value.as_deref(), true, "case.to")?,
            })
        })
        .collect::<Result<Vec<_>, PolicyError>>()?;
    let age_over = param
        .ageOver
        .as_ref()
        .and_then(|v| v.value)
        .map(|age| u32::try_from(age).unwrap_or(u32::MAX));
    let dated = |r: Reduce| matches!(r, Reduce::Year | Reduce::YearMonth);
    if age_over.is_some() && !(cases.is_empty() && otherwise.is_some_and(dated)) {
        return Err(invalid(
            at,
            "param 'ageOver' applies to 'to' year or yearMonth, without cases",
        ));
    }
    Ok(Generalize {
        cases,
        otherwise,
        age_over,
    })
}

/// Reads the action of `rule`, rejecting a param that is missing for it or
/// does not apply to it.
pub(crate) fn action(rule: &DeidentificationPolicyRule, at: &str) -> Result<Action, PolicyError> {
    let empty = DeidentificationPolicyRuleParam::default();
    let param = rule.param.as_ref().unwrap_or(&empty);
    let code = &rule.action;
    let present = [
        ("keep", param.keep.as_ref().is_some_and(|k| !k.is_empty())),
        ("to", param.to.is_some()),
        ("ageOver", param.ageOver.is_some()),
        ("case", param.case.as_ref().is_some_and(|c| !c.is_empty())),
        ("rangeDays", param.rangeDays.is_some()),
        ("value", param.value.is_some()),
        ("percent", param.percent.is_some()),
    ];
    // What the action is called, what it may be given, and of that what it
    // cannot do without: any one of the alternatives.
    let (name, allowed, required): (&'static str, &[&str], &[&str]) = match code {
        code if *code == ActionCode::keep() => ("keep", &[], &[]),
        code if *code == ActionCode::redact() => ("redact", &[], &[]),
        code if *code == ActionCode::substitute() => ("substitute", &["value"], &["value"]),
        code if *code == ActionCode::generalize() => {
            ("generalize", &["to", "ageOver", "case"], &["to", "case"])
        }
        code if *code == ActionCode::crypto_hash() => ("cryptoHash", &["keep"], &[]),
        code if *code == ActionCode::pseudonymize() => ("pseudonymize", &["keep"], &[]),
        code if *code == ActionCode::encrypt() => ("encrypt", &[], &[]),
        code if *code == ActionCode::date_shift() => ("dateShift", &["rangeDays"], &["rangeDays"]),
        code if *code == ActionCode::perturb() => ("perturb", &["percent"], &["percent"]),
        _ => return Err(invalid(at, "an action is required")),
    };
    if let Some((given, _)) = present
        .iter()
        .find(|(given, is_set)| *is_set && !allowed.contains(given))
    {
        return Err(invalid(
            at,
            format!("param '{given}' does not apply to action '{name}'"),
        ));
    }
    if !required.is_empty()
        && !present
            .iter()
            .any(|(given, is_set)| *is_set && required.contains(given))
    {
        return Err(invalid(
            at,
            format!(
                "action '{name}' requires param '{}'",
                required.join("' or '")
            ),
        ));
    }
    if let Some(percent) = param.percent.as_ref().and_then(|v| v.value)
        && !(percent > 0.0 && percent <= 100.0)
    {
        return Err(invalid(at, "param 'percent' must be in (0, 100]"));
    }
    Ok(match code {
        code if *code == ActionCode::keep() => Action::Keep,
        code if *code == ActionCode::redact() => Action::Redact,
        code if *code == ActionCode::substitute() => Action::Substitute(
            param
                .value
                .as_ref()
                .and_then(|v| v.value.clone())
                .unwrap_or_default(),
        ),
        code if *code == ActionCode::generalize() => Action::Generalize(generalize(param, at)?),
        // The rest take a project key.
        _ => Action::Keyed(name),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::terminology::BoundCode;

    fn policy(rules: &str) -> DeidentificationPolicy {
        serde_json::from_str(&format!(
            r#"{{"resourceType":"DeidentificationPolicy","url":"http://x/p","version":"1.0.0",
            "status":"active","default":"redact","rule":[{rules}]}}"#
        ))
        .unwrap()
    }

    fn action_of<'a>(p: &'a DeidentificationPolicy, key: &TargetKey) -> &'a BoundCode<ActionCode> {
        let rule = p
            .rule
            .iter()
            .flatten()
            .find(|r| target_key(r).as_ref() == Some(key))
            .unwrap();
        &rule.action
    }

    fn parsed(rule: &str) -> Result<Action, PolicyError> {
        let policy = policy(rule);
        action(&policy.rule.as_ref().unwrap()[0], "rule[0]")
    }

    #[test]
    fn sorts_by_precedence() {
        let mut p = policy(
            r#"{"target":{"type":"id"},"action":"redact"},
               {"target":{"extension":"http://x/e"},"action":"keep"},
               {"target":{"path":"Patient.id"},"action":"keep"}"#,
        );
        sort_rules(&mut p);
        let keys: Vec<_> = p.rule.iter().flatten().filter_map(target_key).collect();
        assert!(matches!(
            keys[..],
            [
                TargetKey::Path(_),
                TargetKey::Extension(_),
                TargetKey::Type(_)
            ]
        ));
    }

    #[test]
    fn merge_overrides_adds_and_inherits() {
        let parent = policy(
            r#"{"target":{"type":"HumanName"},"action":"redact"},
               {"target":{"path":"Patient.birthDate"},"action":"keep"}"#,
        );
        let mut child = policy(
            r#"{"target":{"path":"Patient.birthDate"},"action":"generalize","param":{"to":"year"}},
               {"target":{"type":"id"},"action":"keep"}"#,
        );
        child.default = parent.default.clone();
        let merged = merge(&parent, &child);
        assert_eq!(merged.rule.as_ref().unwrap().len(), 3);
        assert_eq!(
            action_of(&merged, &TargetKey::Path("Patient.birthDate".into())),
            &ActionCode::generalize()
        );
        assert_eq!(
            action_of(&merged, &TargetKey::Type("HumanName".into())),
            &ActionCode::redact()
        );
        assert_eq!(
            action_of(&merged, &TargetKey::Type("id".into())),
            &ActionCode::keep()
        );
        assert_eq!(merged.default, child.default);
    }

    #[test]
    fn reads_semver() {
        for bad in ["1.0", "v1.0.0", "01.0.0", "1.0.0-", ""] {
            assert!(!is_semver(bad), "{bad}");
        }
        assert!(is_semver("1.2.3-rc.1+build.5"));
    }

    #[test]
    fn rejects_params_that_do_not_fit_the_action() {
        let t = r#""target":{"type":"dateTime"}"#;
        for bad in [
            format!(r#"{{{t},"action":"redact","param":{{"rangeDays":1}}}}"#),
            format!(r#"{{{t},"action":"dateShift"}}"#),
            format!(r#"{{{t},"action":"dateShift","param":{{"value":"x"}}}}"#),
            format!(r#"{{{t},"action":"generalize","param":{{"to":"decade"}}}}"#),
            format!(r#"{{{t},"action":"generalize"}}"#),
            format!(r#"{{{t},"action":"generalize","param":{{"to":"redact"}}}}"#),
            format!(r#"{{{t},"action":"generalize","param":{{"to":"ageBand:0"}}}}"#),
            format!(r#"{{{t},"action":"generalize","param":{{"to":"zip3","ageOver":89}}}}"#),
            format!(r#"{{{t},"action":"substitute"}}"#),
            format!(r#"{{{t},"action":"perturb","param":{{"percent":0}}}}"#),
        ] {
            assert!(parsed(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_generalize_params() {
        let Action::Generalize(g) = parsed(
            r#"{"target":{"type":"Age"},"action":"generalize","param":{"to":"ageBand:5",
               "case":[{"when":"value >= 90","to":"redact"},{"when":"value < 1","to":"keep"}]}}"#,
        )
        .unwrap() else {
            panic!("not a generalize")
        };
        assert_eq!(g.otherwise, Some(Reduce::AgeBand(5)));
        assert_eq!(
            g.cases.iter().map(|c| c.to).collect::<Vec<_>>(),
            [Reduce::Redact, Reduce::Keep]
        );
        let Action::Generalize(g) = parsed(
            r#"{"target":{"type":"date"},"action":"generalize","param":{"to":"month","ageOver":89}}"#,
        )
        .unwrap() else {
            panic!("not a generalize")
        };
        assert_eq!(
            (g.otherwise, g.age_over),
            (Some(Reduce::YearMonth), Some(89))
        );
    }

    #[test]
    fn rejects_predicates_that_do_not_parse_or_read_beyond_the_element() {
        let rule = |when: &str| {
            format!(
                r#"{{"target":{{"type":"date"}},"action":"generalize",
                "param":{{"case":[{{"when":"{when}","to":"year"}}]}}}}"#
            )
        };
        assert!(parsed(&rule("$this <= today() - 90 years")).is_ok());
        assert!(parsed(&rule("$this <=")).is_err());
        let error = parsed(&rule("%resource.deceased.exists()")).unwrap_err();
        assert!(error.message.contains("%resource"), "{error}");
    }
}
