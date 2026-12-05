//! An x-fhir-query read as FHIR search parameters, for a caller that runs the
//! search itself.
//!
//! A [`Template`] splits the query into its `name=value` pairs before anything
//! is evaluated, and `{{ }}` expressions stand only in values. Each value an
//! expression yields is escaped, so it is one value of the parameter it was
//! written in whatever it holds: a `,` in it does not start another value, nor
//! an `&` another parameter.

use crate::conversion::stringify_meta_value;
use haste_fhir_client::url::{ParsedParameters, escape};
use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_fhirpath::{Config, FPEngine};
use haste_reflect::MetaValue;
use std::{collections::HashMap, fmt, sync::Arc};

/// Most values one parameter may expand to.
pub const MAX_VALUES: usize = 10_000;

/// Why a query cannot be read as a [`Template`].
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
/// expressions. Parse it once with [`Template::parse`], then evaluate it for
/// each set of values with [`Template::evaluate`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Template {
    parameters: Vec<Parameter>,
}

impl Template {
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
        let engine = FPEngine::new();
        let mut results: HashMap<&str, Vec<String>> = HashMap::new();
        for expression in self.expressions() {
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
                .map(|value| stringify_meta_value(value).map(|text| escape(&text).into_owned()))
                .collect::<Result<_, _>>()?;
            results.insert(expression, strings);
        }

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
        Template::parse(query)
            .expect("parses")
            .evaluate(vec![], config)
            .await
            .expect("evaluates")
            .as_ref()
            .map(read)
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
        let parameters = Template::parse(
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
        let result = Template::parse("practitioner={{$this.generalPractitioner}}")
            .unwrap()
            .evaluate(vec![&patient], Arc::new(Config::default()))
            .await;

        assert!(result.is_err());
    }

    #[test]
    fn the_expressions_are_listed_in_order() {
        let template = Template::parse("a={{%x.y}}&b=Patient/{{ %z }},{{%x.y}}&c=literal").unwrap();
        assert_eq!(
            template.expressions().collect::<Vec<_>>(),
            ["%x.y", "%z", "%x.y"]
        );
    }

    #[test]
    fn an_expression_may_hold_what_separates_parameters() {
        let template = Template::parse("a={{%x.where(b = 'c&d,e')}}").unwrap();
        assert_eq!(
            template.expressions().collect::<Vec<_>>(),
            ["%x.where(b = 'c&d,e')"]
        );
    }

    #[test]
    fn a_malformed_query_is_refused() {
        let error = |query| Template::parse(query).unwrap_err();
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
}
