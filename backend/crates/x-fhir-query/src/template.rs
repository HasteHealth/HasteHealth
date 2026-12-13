//! An x-fhir-query read as what the caller runs itself: search parameters, or
//! the resource a read names.
//!
//! A [`SearchTemplate`] splits the query into its `name=value` pairs before
//! anything is evaluated, and `{{ }}` expressions stand only in values. Each
//! value an expression yields is escaped, so it is one value of the parameter
//! it was written in whatever it holds: a `,` in it does not start another
//! value, nor an `&` another parameter.
//!
//! A [`ReadTemplate`] is a read's target, `Type/id` or an id alone. Each of its
//! expressions yields one value, and the whole, substituted, must still be a
//! resource type and an id, so a value cannot name a path of its own.

use crate::conversion::stringify_meta_value;
use haste_fhir_client::url::{ParsedParameters, escape};
use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_model::{AnyResourceType, FHIRRelease};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::{Config, FPEngine};
use haste_reflect::MetaValue;
use std::{collections::HashMap, fmt, sync::Arc};

/// Most values one parameter may expand to.
pub const MAX_VALUES: usize = 10_000;

/// Why a query cannot be read as a [`SearchTemplate`] or a [`ReadTemplate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TemplateError {
    /// A `{{` with no `}}` after it, before the next `{{`.
    Unclosed,
    /// A `}}` with no `{{` before it.
    Unopened,
    /// `{{ }}` with nothing in it.
    EmptyExpression,
    /// A pair without a `=`, or with nothing before it.
    NotAPair(String),
    /// An expression in a parameter's name; only values may hold one.
    ExpressionInName(String),
    /// A read's target with text that cannot be part of `Type/id`: a `?`,
    /// `&` or `=`, a second `/`, or nothing at all.
    NotAReadTarget(String),
    /// A read's target written as `Type/...` whose type is not a resource type.
    UnknownResourceType(String),
}

impl fmt::Display for TemplateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unclosed => f.write_str("a '{{' is not closed by '}}'"),
            Self::Unopened => f.write_str("a '}}' is not opened by '{{'"),
            Self::EmptyExpression => f.write_str("an expression is empty"),
            Self::NotAPair(pair) => write!(f, "'{pair}' is not name=value"),
            Self::ExpressionInName(pair) => write!(
                f,
                "'{pair}' has an expression in its name; only a value can hold one"
            ),
            Self::NotAReadTarget(target) => {
                write!(f, "a read names Type/id or an id, not '{target}'")
            }
            Self::UnknownResourceType(name) => write!(f, "'{name}' is not a resource type"),
        }
    }
}

impl std::error::Error for TemplateError {}

/// Literal text, or a `FHIRPath` expression from between `{{` and `}}`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Segment {
    Text(String),
    Expression(String),
}

/// One `name=value` pair. Its value is a list of items, one per unescaped comma
/// in the value's text, each the segments that make it up.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Parameter {
    name: String,
    items: Vec<Vec<Segment>>,
}

/// An x-fhir-query as search parameters whose values may hold `{{ FHIRPath }}`
/// expressions. Parse it once with [`SearchTemplate::parse`], then evaluate it for
/// each set of values with [`SearchTemplate::evaluate`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SearchTemplate {
    parameters: Vec<Parameter>,
}

impl SearchTemplate {
    /// Reads `query`, with or without a leading `?`, as `name=value` pairs
    /// joined by `&`. The text between `{{` and `}}` is a `FHIRPath`
    /// expression, which may stand anywhere in a value: alone, with text around
    /// it (`Patient/{{%id}}`), or as one of several comma-separated values.
    ///
    /// # Errors
    ///
    /// When a `{{` is not closed or a `}}` not opened, an expression is empty,
    /// a pair has no `=` or no name, or a name holds an expression.
    pub fn parse(query: &str) -> Result<Self, TemplateError> {
        let query = query.strip_prefix('?').unwrap_or(query);
        if query.is_empty() {
            return Ok(Self::default());
        }

        let parameters = split(segments(query)?, '&', false)
            .into_iter()
            .map(parameter)
            .collect::<Result<_, _>>()?;
        Ok(Self { parameters })
    }

    /// The `FHIRPath` expressions, in order, each as often as it is written.
    pub fn expressions(&self) -> impl Iterator<Item = &str> {
        self.parameters
            .iter()
            .flat_map(|parameter| &parameter.items)
            .flatten()
            .filter_map(|segment| match segment {
                Segment::Expression(expression) => Some(expression.as_str()),
                Segment::Text(_) => None,
            })
    }

    /// The search parameters, each expression evaluated against `values` with
    /// `config`, which carries the variables it may read.
    ///
    /// An expression stands for every value it yields, each escaped. In an
    /// item with text or other expressions around it, each of its values gives
    /// one value of the item: `Patient/{{ids}}` with two ids is
    /// `Patient/a,Patient/b`. A value is a primitive's string form; navigate to
    /// one (`subject.reference`, `subject.getReferenceKey(Patient)`) rather than
    /// substitute a complex type.
    ///
    /// `None` when a parameter has no value left: every item it has holds an
    /// expression that yielded nothing. Such a search matches nothing.
    ///
    /// # Errors
    ///
    /// When an expression fails, yields a value with no string form, or
    /// expands a parameter past [`MAX_VALUES`] values, or the result is not a
    /// valid search parameter.
    pub async fn evaluate<'a, 'b>(
        &self,
        values: Vec<&'a dyn MetaValue>,
        config: Arc<Config<'b>>,
    ) -> Result<Option<ParsedParameters>, OperationOutcomeError>
    where
        'a: 'b,
    {
        let results = evaluate_expressions(self.expressions(), values, config).await?;
        self.fill(&results)
    }

    /// The search parameters with each expression standing for the values
    /// `values` gives it, as [`SearchTemplate::evaluate`] substitutes what an
    /// expression yields: each value escaped, and every combination of them in
    /// an item. An expression `values` has no entry for yields nothing.
    ///
    /// For values known without evaluating, such as stand-ins that check what
    /// the parameters would be when a template is saved.
    ///
    /// # Errors
    ///
    /// When a parameter expands past [`MAX_VALUES`] values, or the result is
    /// not a valid search parameter.
    pub fn fill<S: AsRef<str>>(
        &self,
        values: &HashMap<&str, Vec<S>>,
    ) -> Result<Option<ParsedParameters>, OperationOutcomeError> {
        let results: HashMap<&str, Vec<String>> = values
            .iter()
            .map(|(expression, strings)| {
                let escaped = strings
                    .iter()
                    .map(|text| escape(text.as_ref()).into_owned())
                    .collect();
                (*expression, escaped)
            })
            .collect();

        let mut pairs = Vec::with_capacity(self.parameters.len());
        let mut matches_nothing = false;
        for parameter in &self.parameters {
            let mut expanded = Vec::new();
            for item in &parameter.items {
                expanded.extend(expand(item, &results, &parameter.name)?);
                if expanded.len() > MAX_VALUES {
                    return Err(too_many(&parameter.name));
                }
            }
            matches_nothing |= expanded.is_empty();
            pairs.push((parameter.name.as_str(), expanded.join(",")));
        }
        if matches_nothing {
            return Ok(None);
        }

        ParsedParameters::try_from(pairs.as_slice())
            .map(Some)
            .map_err(|error| invalid(&error.to_string()))
    }
}

/// The resource a read names: its type, when the target names one, and its id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadTarget {
    pub resource_type: Option<AnyResourceType>,
    pub id: String,
}

impl ReadTarget {
    /// `text` as `Type/id`, the type one of `release`, or as an id alone.
    ///
    /// # Errors
    ///
    /// When the type is not a resource type of `release`, or the id is not a
    /// FHIR id: one to 64 letters, digits, `-` and `.`.
    pub fn parse(release: FHIRRelease, text: &str) -> Result<Self, OperationOutcomeError> {
        let (resource_type, id) = match text.split_once('/') {
            Some((name, id)) => {
                let resource_type = AnyResourceType::parse(release, name).map_err(|_| {
                    invalid(&TemplateError::UnknownResourceType(name.to_string()).to_string())
                })?;
                (Some(resource_type), id)
            }
            None => (None, text),
        };
        let is_id = (1..=64).contains(&id.len())
            && id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.');
        if !is_id {
            return Err(invalid(
                &TemplateError::NotAReadTarget(text.to_string()).to_string(),
            ));
        }
        Ok(Self {
            resource_type,
            id: id.to_string(),
        })
    }
}

/// A read's target as x-fhir-query: `Type/id` or an id alone, with `{{ FHIRPath }}`
/// expressions anywhere in it, such as `Practitioner/{{%id}}` or
/// `{{%principal.practitioner}}`. Parse it once with [`ReadTemplate::parse`],
/// then evaluate it for each set of values with [`ReadTemplate::evaluate`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReadTemplate {
    /// The release its resource type is one of.
    release: FHIRRelease,
    segments: Vec<Segment>,
}

impl ReadTemplate {
    /// Reads `target`, its surrounding whitespace ignored, as the target of a
    /// read in `release`.
    ///
    /// # Errors
    ///
    /// When a `{{` is not closed or a `}}` not opened, an expression is empty,
    /// the target is empty, its text holds anything but letters, digits, `-`,
    /// `.` and one `/`, or the text before that `/` is not a resource type of
    /// `release`.
    pub fn parse(release: FHIRRelease, target: &str) -> Result<Self, TemplateError> {
        let target = target.trim();
        let not_a_target = || TemplateError::NotAReadTarget(target.to_string());
        let segments = segments(target)?;
        if segments.is_empty() {
            return Err(not_a_target());
        }

        let mut slashes = 0;
        for segment in &segments {
            let Segment::Text(text) = segment else {
                continue;
            };
            slashes += text.matches('/').count();
            let allowed = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '/');
            if slashes > 1 || !text.chars().all(allowed) {
                return Err(not_a_target());
            }
        }
        if let Some(Segment::Text(text)) = segments.first()
            && let Some((name, _)) = text.split_once('/')
            && AnyResourceType::parse(release, name).is_err()
        {
            return Err(TemplateError::UnknownResourceType(name.to_string()));
        }

        Ok(Self { release, segments })
    }

    /// The resource type written before the `/`, when the target starts with
    /// one: `Practitioner` in `Practitioner/{{%id}}`, none in `{{%reference}}`.
    #[must_use]
    pub fn resource_type(&self) -> Option<AnyResourceType> {
        match self.segments.first() {
            Some(Segment::Text(text)) => text
                .split_once('/')
                .and_then(|(name, _)| AnyResourceType::parse(self.release, name).ok()),
            _ => None,
        }
    }

    /// The `FHIRPath` expressions, in order, each as often as it is written.
    pub fn expressions(&self) -> impl Iterator<Item = &str> {
        self.segments.iter().filter_map(|segment| match segment {
            Segment::Expression(expression) => Some(expression.as_str()),
            Segment::Text(_) => None,
        })
    }

    /// The resource named, each expression evaluated against `values` with
    /// `config`, which carries the variables it may read.
    ///
    /// `None` when an expression yields nothing: there is nothing to read.
    ///
    /// # Errors
    ///
    /// When an expression fails, yields more than one value or a value with no
    /// string form, or the target with its values substituted is not `Type/id`
    /// or an id (see [`ReadTarget::parse`]).
    pub async fn evaluate<'a, 'b>(
        &self,
        values: Vec<&'a dyn MetaValue>,
        config: Arc<Config<'b>>,
    ) -> Result<Option<ReadTarget>, OperationOutcomeError>
    where
        'a: 'b,
    {
        let results = evaluate_expressions(self.expressions(), values, config).await?;
        let mut target = String::new();
        for segment in &self.segments {
            match segment {
                Segment::Text(text) => target.push_str(text),
                Segment::Expression(expression) => {
                    match results.get(expression.as_str()).map(Vec::as_slice) {
                        Some([value]) => target.push_str(value),
                        None | Some([]) => return Ok(None),
                        Some(_) => {
                            return Err(invalid(&format!(
                                "'{expression}' yields more than one value; a read names one \
                                 resource"
                            )));
                        }
                    }
                }
            }
        }
        ReadTarget::parse(self.release, &target).map(Some)
    }
}

/// The string form of each value each of `expressions` yields, by expression.
async fn evaluate_expressions<'e, 'a, 'b>(
    expressions: impl Iterator<Item = &'e str>,
    values: Vec<&'a dyn MetaValue>,
    config: Arc<Config<'b>>,
) -> Result<HashMap<&'e str, Vec<String>>, OperationOutcomeError>
where
    'a: 'b,
{
    let engine = FPEngine::new();
    let mut results = HashMap::new();
    for expression in expressions {
        if results.contains_key(expression) {
            continue;
        }
        let result = engine
            .evaluate_with_config(expression, values.clone(), config.clone())
            .await
            .map_err(|error| {
                invalid(&format!(
                    "FHIRPath evaluation error in '{expression}': {error}"
                ))
            })?;
        let strings = result
            .iter()
            .map(stringify_meta_value)
            .collect::<Result<_, _>>()?;
        results.insert(expression, strings);
    }
    Ok(results)
}

/// The values of one item: its segments' values, every combination of them.
fn expand(
    item: &[Segment],
    results: &HashMap<&str, Vec<String>>,
    name: &str,
) -> Result<Vec<String>, OperationOutcomeError> {
    let mut values = vec![String::new()];
    for segment in item {
        let parts: &[String] = match segment {
            Segment::Text(text) => std::slice::from_ref(text),
            Segment::Expression(expression) => {
                results.get(expression.as_str()).map_or(&[], Vec::as_slice)
            }
        };
        if values.len().saturating_mul(parts.len()) > MAX_VALUES {
            return Err(too_many(name));
        }
        values = values
            .iter()
            .flat_map(|value| parts.iter().map(move |part| format!("{value}{part}")))
            .collect();
    }
    Ok(values)
}

/// The text and expressions of `query`, in order.
fn segments(query: &str) -> Result<Vec<Segment>, TemplateError> {
    let mut segments = Vec::new();
    let mut rest = query;
    while let Some(open) = rest.find("{{") {
        let (text, after) = (&rest[..open], &rest[open + 2..]);
        if text.contains("}}") {
            return Err(TemplateError::Unopened);
        }
        let close = after.find("}}").ok_or(TemplateError::Unclosed)?;
        let expression = after[..close].trim();
        if expression.contains("{{") {
            return Err(TemplateError::Unclosed);
        }
        if expression.is_empty() {
            return Err(TemplateError::EmptyExpression);
        }
        if !text.is_empty() {
            segments.push(Segment::Text(text.to_string()));
        }
        segments.push(Segment::Expression(expression.to_string()));
        rest = &after[close + 2..];
    }
    if rest.contains("}}") {
        return Err(TemplateError::Unopened);
    }
    if !rest.is_empty() {
        segments.push(Segment::Text(rest.to_string()));
    }
    Ok(segments)
}

/// `segments` split at each `separator` in their text, expressions kept whole.
/// With `backslash_escapes`, a separator after a backslash is text.
fn split(segments: Vec<Segment>, separator: char, backslash_escapes: bool) -> Vec<Vec<Segment>> {
    let mut groups = Vec::new();
    let mut current = Vec::new();
    for segment in segments {
        let Segment::Text(text) = segment else {
            current.push(segment);
            continue;
        };
        let mut start = 0;
        let mut escaped = false;
        for (at, c) in text.char_indices() {
            if escaped {
                escaped = false;
            } else if backslash_escapes && c == '\\' {
                escaped = true;
            } else if c == separator {
                push_text(&mut current, &text[start..at]);
                groups.push(std::mem::take(&mut current));
                start = at + c.len_utf8();
            }
        }
        push_text(&mut current, &text[start..]);
    }
    groups.push(current);
    groups
}

fn push_text(segments: &mut Vec<Segment>, text: &str) {
    if !text.is_empty() {
        segments.push(Segment::Text(text.to_string()));
    }
}

/// One `&`-separated pair as a parameter: its name the text before the first
/// `=`, its value the rest.
fn parameter(segments: Vec<Segment>) -> Result<Parameter, TemplateError> {
    let pair = written(&segments);
    let Some(at) = segments
        .iter()
        .position(|segment| matches!(segment, Segment::Text(text) if text.contains('=')))
    else {
        return Err(if segments.iter().any(is_expression) {
            TemplateError::ExpressionInName(pair)
        } else {
            TemplateError::NotAPair(pair)
        });
    };
    if segments[..at].iter().any(is_expression) {
        return Err(TemplateError::ExpressionInName(pair));
    }

    let mut name = String::new();
    let mut value = Vec::new();
    for (index, segment) in segments.into_iter().enumerate() {
        match (index.cmp(&at), segment) {
            (std::cmp::Ordering::Less, Segment::Text(text)) => name.push_str(&text),
            (std::cmp::Ordering::Equal, Segment::Text(text)) => {
                let (before, after) = text.split_once('=').unwrap_or((&text, ""));
                name.push_str(before);
                push_text(&mut value, after);
            }
            (_, segment) => value.push(segment),
        }
    }
    if name.is_empty() {
        return Err(TemplateError::NotAPair(pair));
    }

    Ok(Parameter {
        name,
        items: split(value, ',', true),
    })
}

fn is_expression(segment: &Segment) -> bool {
    matches!(segment, Segment::Expression(_))
}

/// `segments` as they were written, for an error.
fn written(segments: &[Segment]) -> String {
    segments
        .iter()
        .map(|segment| match segment {
            Segment::Text(text) => text.clone(),
            Segment::Expression(expression) => format!("{{{{{expression}}}}}"),
        })
        .collect()
}

fn invalid(message: &str) -> OperationOutcomeError {
    OperationOutcomeError::error(IssueType::invalid(), message.to_string())
}

fn too_many(name: &str) -> OperationOutcomeError {
    invalid(&format!(
        "the search parameter '{name}' has more than {MAX_VALUES} values"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_client::url::ParsedParameter;
    use haste_fhir_model::r4::generated::{
        resources::Patient,
        types::{FHIRString, HumanName, Reference},
    };
    use haste_fhirpath::ExternalConstantResolver;

    /// Each parameter's name and values, escapes resolved.
    fn read(parameters: &ParsedParameters) -> Vec<(String, Vec<String>)> {
        parameters
            .parameters()
            .iter()
            .map(|parameter| match parameter {
                ParsedParameter::Result(parameter) | ParsedParameter::Resource(parameter) => {
                    (parameter.name.clone(), parameter.values().into_owned())
                }
            })
            .collect()
    }

    fn pair(name: &str, values: &[&str]) -> (String, Vec<String>) {
        (
            name.to_string(),
            values.iter().map(ToString::to_string).collect(),
        )
    }

    /// Evaluates `query` with `%name.given` yielding each of `values`.
    async fn evaluate(query: &str, values: &[&str]) -> Option<Vec<(String, Vec<String>)>> {
        let name = HumanName {
            given: Some(
                values
                    .iter()
                    .map(|value| FHIRString::from((*value).to_string()))
                    .collect(),
            ),
            ..Default::default()
        };
        let config = Arc::new(Config::builder().with_variable_resolver(
            ExternalConstantResolver::Variable(Arc::new(HashMap::from([(
                "name".to_string(),
                &name as &dyn MetaValue,
            )]))),
        ));
        SearchTemplate::parse(query)
            .expect("parses")
            .evaluate(vec![], config)
            .await
            .expect("evaluates")
            .as_ref()
            .map(read)
    }

    #[test]
    fn filling_substitutes_given_values_as_evaluation_would() {
        let template =
            SearchTemplate::parse("subject=Patient/{{%a}}&code={{%b}},x&status=active").unwrap();
        let values = HashMap::from([("%a", vec!["1", "2"]), ("%b", vec!["c,d"])]);
        assert_eq!(
            template.fill(&values).unwrap().as_ref().map(read),
            Some(vec![
                pair("subject", &["Patient/1", "Patient/2"]),
                pair("code", &["c,d", "x"]),
                pair("status", &["active"]),
            ])
        );
        // An expression without values yields nothing.
        let none: HashMap<&str, Vec<&str>> = HashMap::from([("%a", vec!["1"])]);
        let only_a = SearchTemplate::parse("subject={{%a}}&code={{%b}}").unwrap();
        assert_eq!(only_a.fill(&none).unwrap().as_ref().map(read), None);
    }

    #[tokio::test]
    async fn a_query_without_expressions_is_its_parameters() {
        assert_eq!(
            evaluate("?status=active&_count=10", &[]).await,
            Some(vec![pair("status", &["active"]), pair("_count", &["10"])])
        );
    }

    #[tokio::test]
    async fn an_expression_stands_for_each_of_its_values() {
        assert_eq!(
            evaluate(
                "patient={{%name.given}}&status=active",
                &["Patient/a", "Patient/b"]
            )
            .await,
            Some(vec![
                pair("patient", &["Patient/a", "Patient/b"]),
                pair("status", &["active"]),
            ])
        );
    }

    #[tokio::test]
    async fn text_around_an_expression_joins_each_value() {
        assert_eq!(
            evaluate("patient=Patient/{{%name.given}},Group/g", &["a", "b"]).await,
            Some(vec![pair(
                "patient",
                &["Patient/a", "Patient/b", "Group/g"]
            )])
        );
    }

    #[tokio::test]
    async fn a_value_is_one_value_of_its_parameter() {
        assert_eq!(
            evaluate("code={{%name.given}}", &["a,b|c$d\\e&_id=x"]).await,
            Some(vec![pair("code", &["a,b|c$d\\e&_id=x"])])
        );
    }

    #[tokio::test]
    async fn an_expression_with_no_value_matches_nothing() {
        assert_eq!(
            evaluate("patient={{%name.given}}&status=active", &[]).await,
            None
        );
        // A value left from text alone still matches.
        assert_eq!(
            evaluate("patient={{%name.given}},Patient/p", &[]).await,
            Some(vec![pair("patient", &["Patient/p"])])
        );
    }

    #[tokio::test]
    async fn an_expression_may_navigate_and_call_functions() {
        let patient = Patient {
            id: Some("p1".to_string()),
            generalPractitioner: Some(vec![Reference {
                reference: Some(Box::new(FHIRString::from("Practitioner/dr".to_string()))),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let parameters = SearchTemplate::parse(
            "_id={{ $this.id }}&practitioner={{$this.generalPractitioner.getReferenceKey(Practitioner)}}",
        )
        .unwrap()
        .evaluate(vec![&patient], Arc::new(Config::default()))
        .await
        .unwrap()
        .unwrap();

        assert_eq!(
            read(&parameters),
            [pair("_id", &["p1"]), pair("practitioner", &["dr"])]
        );
    }

    #[tokio::test]
    async fn a_complex_value_has_no_string_form() {
        let patient = Patient {
            generalPractitioner: Some(vec![Reference::default()]),
            ..Default::default()
        };
        let result = SearchTemplate::parse("practitioner={{$this.generalPractitioner}}")
            .unwrap()
            .evaluate(vec![&patient], Arc::new(Config::default()))
            .await;

        assert!(result.is_err());
    }

    #[test]
    fn the_expressions_are_listed_in_order() {
        let template =
            SearchTemplate::parse("a={{%x.y}}&b=Patient/{{ %z }},{{%x.y}}&c=literal").unwrap();
        assert_eq!(
            template.expressions().collect::<Vec<_>>(),
            ["%x.y", "%z", "%x.y"]
        );
    }

    #[test]
    fn an_expression_may_hold_what_separates_parameters() {
        let template = SearchTemplate::parse("a={{%x.where(b = 'c&d,e')}}").unwrap();
        assert_eq!(
            template.expressions().collect::<Vec<_>>(),
            ["%x.where(b = 'c&d,e')"]
        );
    }

    #[test]
    fn a_malformed_query_is_refused() {
        let error = |query| SearchTemplate::parse(query).unwrap_err();
        assert_eq!(error("a={{%x"), TemplateError::Unclosed);
        assert_eq!(error("a={{%x {{%y}}"), TemplateError::Unclosed);
        assert_eq!(error("a=%x}}"), TemplateError::Unopened);
        assert_eq!(error("a={{ }}"), TemplateError::EmptyExpression);
        assert_eq!(error("a"), TemplateError::NotAPair("a".to_string()));
        assert_eq!(error("a=1&"), TemplateError::NotAPair(String::new()));
        assert_eq!(error("=1"), TemplateError::NotAPair("=1".to_string()));
        assert_eq!(
            error("{{%x}}=1"),
            TemplateError::ExpressionInName("{{%x}}=1".to_string())
        );
        assert_eq!(
            error("a{{%x}}"),
            TemplateError::ExpressionInName("a{{%x}}".to_string())
        );
    }

    /// Evaluates the read `target` with `%name.given` yielding each of `values`.
    async fn read_target(target: &str, values: &[&str]) -> Result<Option<ReadTarget>, String> {
        let name = HumanName {
            given: Some(
                values
                    .iter()
                    .map(|value| FHIRString::from((*value).to_string()))
                    .collect(),
            ),
            ..Default::default()
        };
        let config = Arc::new(Config::builder().with_variable_resolver(
            ExternalConstantResolver::Variable(Arc::new(HashMap::from([(
                "name".to_string(),
                &name as &dyn MetaValue,
            )]))),
        ));
        ReadTemplate::parse(FHIRRelease::R4, target)
            .expect("parses")
            .evaluate(vec![], config)
            .await
            .map_err(|error| {
                error.outcome().issue[0]
                    .diagnostics
                    .as_ref()
                    .and_then(|d| d.value.clone())
                    .unwrap_or_default()
            })
    }

    fn target(resource_type: Option<AnyResourceType>, id: &str) -> Option<ReadTarget> {
        Some(ReadTarget {
            resource_type,
            id: id.to_string(),
        })
    }

    #[tokio::test]
    async fn a_read_names_a_type_and_an_id_or_an_id_alone() {
        assert_eq!(
            read_target("Practitioner/{{%name.given}}", &["p-1"]).await,
            Ok(target(Some(AnyResourceType::Practitioner), "p-1"))
        );
        // One expression may give the whole reference.
        assert_eq!(
            read_target(" {{%name.given}} ", &["Practitioner/p-1"]).await,
            Ok(target(Some(AnyResourceType::Practitioner), "p-1"))
        );
        assert_eq!(
            read_target("{{%name.given}}", &["p.1"]).await,
            Ok(target(None, "p.1"))
        );
        assert_eq!(
            read_target("Patient/example", &[]).await,
            Ok(target(Some(AnyResourceType::Patient), "example"))
        );
    }

    #[tokio::test]
    async fn a_read_without_a_value_has_nothing_to_read() {
        assert_eq!(
            read_target("Practitioner/{{%name.given}}", &[]).await,
            Ok(None)
        );
    }

    #[tokio::test]
    async fn a_read_names_one_resource() {
        assert_eq!(
            read_target("Practitioner/{{%name.given}}", &["a", "b"]).await,
            Err("'%name.given' yields more than one value; a read names one resource".to_string())
        );
    }

    #[tokio::test]
    async fn a_value_cannot_name_a_path_of_its_own() {
        for value in ["a/b", "../Patient/x", "a?_id=b", "a,b", ""] {
            assert_eq!(
                read_target("Practitioner/{{%name.given}}", &[value]).await,
                Err(format!(
                    "a read names Type/id or an id, not 'Practitioner/{value}'"
                )),
                "{value}"
            );
        }
        assert_eq!(
            read_target("{{%name.given}}", &["Nope/x"]).await,
            Err("'Nope' is not a resource type".to_string())
        );
    }

    #[test]
    fn a_read_target_with_more_than_type_and_id_is_refused() {
        let error = |target| ReadTemplate::parse(FHIRRelease::R4, target).unwrap_err();
        let not_a_target = |target: &str| TemplateError::NotAReadTarget(target.to_string());
        assert_eq!(error(""), not_a_target(""));
        assert_eq!(error("Patient?_id=1"), not_a_target("Patient?_id=1"));
        assert_eq!(error("_id={{%x}}"), not_a_target("_id={{%x}}"));
        assert_eq!(
            error("Patient/{{%x}}/_history/1"),
            not_a_target("Patient/{{%x}}/_history/1")
        );
        assert_eq!(
            error("Practioner/{{%x}}"),
            TemplateError::UnknownResourceType("Practioner".to_string())
        );
        assert_eq!(error("Patient/{{%x"), TemplateError::Unclosed);

        let template = ReadTemplate::parse(FHIRRelease::R4, "Patient/{{%a}}{{%b}}").unwrap();
        assert_eq!(template.expressions().collect::<Vec<_>>(), ["%a", "%b"]);
        assert_eq!(template.resource_type(), Some(AnyResourceType::Patient));
        assert_eq!(
            ReadTemplate::parse(FHIRRelease::R4, "{{%reference}}")
                .unwrap()
                .resource_type(),
            None
        );
    }

    /// R5 added `DeviceAssociation`, which no R4 read names.
    #[test]
    fn a_read_names_a_resource_type_of_its_release() {
        let target = "DeviceAssociation/{{%id}}";
        assert_eq!(
            ReadTemplate::parse(FHIRRelease::R4, target).unwrap_err(),
            TemplateError::UnknownResourceType("DeviceAssociation".to_string())
        );
        assert_eq!(
            ReadTemplate::parse(FHIRRelease::R5, target)
                .unwrap()
                .resource_type(),
            Some(AnyResourceType::DeviceAssociation)
        );

        assert!(ReadTarget::parse(FHIRRelease::R4, "DeviceAssociation/1").is_err());
        assert_eq!(
            ReadTarget::parse(FHIRRelease::R5, "DeviceAssociation/1").unwrap(),
            ReadTarget {
                resource_type: Some(AnyResourceType::DeviceAssociation),
                id: "1".to_string(),
            }
        );
    }
}
