mod cache;
mod error;
mod parser;
mod references;
use crate::{
    cache::WeightedCache,
    error::{FunctionError, OperationError},
    parser::{
        Expression, FunctionInvocation, Identifier, Invocation, Literal, Operation, Polarity,
        QualifiedIdentifier, Term, Unit,
    },
};
pub use error::FHIRPathError;
use haste_fhir_model::AnyResourceType;
use haste_fhir_model::{
    conversion::{
        BOOLEAN_TYPES, DATE_TIME_TYPES, DowncastError, NUMBER_TYPES, STRING_TYPES, downcast_bool,
        downcast_datetime, downcast_number, downcast_string,
    },
    datetime::{Date, DateTime, Time, parse_date, parse_partial_time, parse_time},
    types::{
        FHIRBoolean, FHIRCode, FHIRDate, FHIRDateTime, FHIRDecimal, FHIRId, FHIRInteger,
        FHIRPositiveInt, FHIRString, FHIRTime, FHIRUnsignedInt, FHIRUri, Quantity, Reference,
    },
};
use haste_reflect::MetaValue;
use haste_reflect_derive::Reflect;
pub use references::{ExternalConstant, external_constants};
use regex::{Regex, RegexBuilder};
use std::{borrow::Cow, cmp::Ordering, pin::Pin};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard,
        atomic::{AtomicUsize, Ordering as AtomicOrdering},
    },
};

mod allocators;
mod date_arithmetic;
mod date_comparison;
mod fhir_functions;
mod partial_datetime;
mod quantity_comparison;
pub use fhir_functions::{Code, FHIRServices, ServiceFuture};
pub use partial_datetime::PartialDateTime;

#[cfg(test)]
mod equality_key_tests;
#[cfg(test)]
mod proptests;
#[cfg(test)]
mod spec_tests;
use allocators::AllocatorTrait;
use date_arithmetic::{Shifted, Temporal};
use date_comparison::{TemporalKey, TemporalOrder, temporal_key, temporal_order};
use partial_datetime::{AnyDateTime, parse_any_datetime};
use quantity_comparison::{DurationKey, duration_key, time_equivalent, time_order};

fn evaluate_literal<'b>(
    literal: &Literal,
    context: &Context<'b>,
) -> Result<Context<'b>, FHIRPathError> {
    match literal {
        Literal::String(string) => string_result(context, string.clone()),
        Literal::Integer(int) => Ok(context.new_context_from(vec![context.allocate_literal(
            FHIRInteger {
                value: Some(*int),
                ..Default::default()
            },
        )])),
        Literal::Float(decimal) => Ok(context.new_context_from(vec![context.allocate_literal(
            FHIRDecimal {
                value: Some(*decimal),
                ..Default::default()
            },
        )])),
        Literal::Boolean(bool) => Ok(context.new_context_from(vec![context.allocate_literal(
            FHIRBoolean {
                value: Some(*bool),
                ..Default::default()
            },
        )])),
        Literal::Null => Ok(context.new_context_from(vec![])),
        Literal::Quantity(value, unit) => {
            let (system, code) = match unit {
                Unit::Ucum(code) => ("http://unitsofmeasure.org", code),
                Unit::Calendar(code) => ("http://hl7.org/fhirpath/CodeSystem/calendar-units", code),
            };
            Ok(
                context.new_context_from(vec![context.allocate_literal(Quantity {
                    value: Some(Box::new(FHIRDecimal {
                        value: Some(*value),
                        ..Default::default()
                    })),
                    unit: Some(Box::new(FHIRString {
                        value: Some(code.clone()),
                        ..Default::default()
                    })),
                    system: Some(Box::new(FHIRUri {
                        value: Some(system.to_string()),
                        ..Default::default()
                    })),
                    code: Some(Box::new(FHIRCode {
                        value: Some(code.clone()),
                        ..Default::default()
                    })),
                    ..Default::default()
                })]),
            )
        }
        Literal::Date(date) => temporal_literal(
            literal,
            context,
            parse_date(date).ok().map(|value| FHIRDate {
                value: Some(value),
                ..Default::default()
            }),
        ),
        // `@2020-01-01T` is a DateTime of the date's precision.
        Literal::DateTime(datetime) => {
            parse_any_datetime(datetime.strip_suffix('T').unwrap_or(datetime))
                .map(|value| datetime_result(context, value))
                .ok_or_else(|| FHIRPathError::InvalidLiteral(literal.to_owned()))
        }
        Literal::Time(time) => temporal_literal(
            literal,
            context,
            parse_partial_time(time).ok().map(|value| FHIRTime {
                value: Some(value),
                ..Default::default()
            }),
        ),
    }
}

/// The singleton for a parsed `Date`, `DateTime` or `Time` literal.
fn temporal_literal<'b, T: MetaValue + 'static>(
    literal: &Literal,
    context: &Context<'b>,
    value: Option<T>,
) -> Result<Context<'b>, FHIRPathError> {
    value
        .map(|value| context.new_context_from(vec![context.allocate_literal(value)]))
        .ok_or_else(|| FHIRPathError::InvalidLiteral(literal.to_owned()))
}

/// A `FHIRPath` `DateTime`: a FHIR `dateTime` when FHIR's type can hold it.
fn datetime_result<'b>(context: &Context<'b>, value: AnyDateTime) -> Context<'b> {
    context.new_context_from(vec![match value {
        AnyDateTime::Fhir(value) => context.allocate_literal(FHIRDateTime {
            value: Some(value),
            ..Default::default()
        }),
        AnyDateTime::Partial(value) => context.allocate_literal(value),
    }])
}

/// `$index`: the position of the item an iteration function is on.
fn index_accessor<'a>(context: &Context<'a>) -> Context<'a> {
    context.new_context_from(
        context
            .index
            .map(|index| {
                context.allocate_literal(FHIRInteger {
                    value: Some(i64::try_from(index).unwrap_or(i64::MAX)),
                    ..Default::default()
                })
            })
            .into_iter()
            .collect(),
    )
}

/// The `name` member of every item.
fn member<'a>(name: &str, context: &Context<'a>) -> Context<'a> {
    let mut values = Vec::new();
    for value in &context.values {
        if let Some(field) = value.get_field(name) {
            field.flatten_into(&mut values);
        }
    }
    context.new_context_from(values)
}

/// A name that starts an expression: a type filter when it is the type of an
/// item, as in `Patient.name`, else a member.
fn first_member<'a>(name: &str, context: &Context<'a>) -> Context<'a> {
    let spec = TypeSpecifier {
        model: TypeModel::Fhir,
        name,
    };
    let type_filter = filter_by_type(&spec, context);
    if type_filter.values.is_empty() {
        member(name, context)
    } else {
        type_filter
    }
}

/// Whether evaluating `term` awaits nothing: a literal, `$this`, `$index` or a member.
fn is_plain(term: &Term) -> bool {
    matches!(
        term,
        Term::Literal(_)
            | Term::Invocation(
                Invocation::This | Invocation::IndexAccessor | Invocation::Identifier(_)
            )
    )
}

/// What `evaluate_singular` gives for terms that are all `is_plain`, without a future. Each
/// term's collection is counted as there.
fn evaluate_plain<'a>(terms: &[Term], context: Context<'a>) -> Result<Context<'a>, FHIRPathError> {
    (terms.iter().enumerate()).try_fold(context, |context, (position, term)| {
        let context = match term {
            Term::Literal(literal) => evaluate_literal(literal, &context)?,
            Term::Invocation(Invocation::IndexAccessor) => index_accessor(&context),
            Term::Invocation(Invocation::Identifier(Identifier(name))) if position == 0 => {
                first_member(name, &context)
            }
            Term::Invocation(Invocation::Identifier(Identifier(name))) => member(name, &context),
            // `$this`: `is_plain` lets nothing else through.
            _ => context,
        };
        context.count_collection()?;
        Ok(context)
    })
}

async fn evaluate_invocation<'a>(
    invocation: &Invocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    match invocation {
        Invocation::This => Ok(context),
        Invocation::Index(index_expression) => {
            let index = evaluate_expression(index_expression, context.clone(), config).await?;
            if index.values.len() != 1 {
                return Err(FHIRPathError::OperationError(
                    OperationError::InvalidCardinality,
                ));
            }

            let float_index = downcast_number(index.values[0])?;

            // Index must be an integer; a negative one is out of bounds.
            if float_index.fract() != 0.0 {
                return Err(FHIRPathError::OperationError(OperationError::InvalidIndex));
            }
            if float_index < 0.0 {
                return Ok(context.new_context_from(vec![]));
            }

            // Suppress clippy warnings because the float is guaranteed to be a valid,
            // non-negative integer index by the checks immediately above.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let index: usize = (float_index as u64)
                .try_into()
                .map_err(|_| FHIRPathError::OperationError(OperationError::IndexOutOfBounds))?;

            if let Some(value) = context.values.get(index) {
                Ok(context.new_context_from(vec![*value]))
            } else {
                Ok(context.new_context_from(vec![]))
            }
        }
        Invocation::IndexAccessor => Ok(index_accessor(&context)),
        Invocation::Total => Err(FHIRPathError::NotImplemented("total".to_string())),
        Invocation::Identifier(Identifier(id)) => Ok(member(id, &context)),
        Invocation::Function(function) => evaluate_function(function, context, config).await,
    }
}

async fn evaluate_term<'a>(
    term: &Term,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    match term {
        Term::Literal(literal) => evaluate_literal(literal, &context),
        Term::ExternalConstant(constant) => {
            resolve_external_constant(
                constant,
                config.as_ref().and_then(|c| c.variable_resolver.as_ref()),
                context,
            )
            .await
        }
        Term::Parenthesized(expression) => evaluate_expression(expression, context, config).await,
        Term::Invocation(invocation) => evaluate_invocation(invocation, context, config).await,
    }
}

/// Need special handling as the first term could start with a type filter.
/// for example Patient.name
async fn evaluate_first_term<'a>(
    term: &Term,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    match term {
        Term::Invocation(Invocation::Identifier(Identifier(name))) => {
            Ok(first_member(name, &context))
        }
        _ => evaluate_term(term, context, config).await,
    }
}

async fn evaluate_singular<'a>(
    expression: &[Term],
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    let mut current_context = context;

    let mut term_iterator = expression.iter();
    let first_term = term_iterator.next();
    if let Some(first_term) = first_term {
        current_context = evaluate_first_term(first_term, current_context, config.clone()).await?;
        current_context.count_collection()?;
    }

    for term in term_iterator {
        current_context = evaluate_term(term, current_context, config.clone()).await?;
        current_context.count_collection()?;
    }

    Ok(current_context)
}

async fn operation_2<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    executor: impl Fn(
        Context<'a>,
        Context<'a>,
    )
        -> Pin<Box<dyn Future<Output = Result<Context<'a>, FHIRPathError>> + Send + 'a>>,
) -> Result<Context<'a>, FHIRPathError> {
    let left = evaluate_expression(left, context.clone(), config.clone()).await?;
    let right = evaluate_expression(right, context, config).await?;

    // If one of operands is empty per spec return an empty collection
    if left.values.is_empty() || right.values.is_empty() {
        return Ok(left.new_context_from(vec![]));
    }

    if left.values.len() != 1 || right.values.len() != 1 {
        return Err(FHIRPathError::OperationError(
            OperationError::InvalidCardinality,
        ));
    }

    executor(left, right).await
}

async fn operation_n<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    executor: impl Fn(Context<'a>, Context<'a>) -> Result<Context<'a>, FHIRPathError>,
) -> Result<Context<'a>, FHIRPathError> {
    let left = evaluate_expression(left, context.clone(), config.clone()).await?;
    let right = evaluate_expression(right, context, config).await?;
    executor(left, right)
}

enum Cardinality {
    Zero,
    One,
    Many,
    Custom(usize, usize),
}

fn validate_arguments(
    ast_arguments: &[Expression],
    cardinality: &Cardinality,
) -> Result<(), FHIRPathError> {
    match cardinality {
        Cardinality::Zero => {
            if !ast_arguments.is_empty() {
                return Err(FHIRPathError::OperationError(
                    OperationError::InvalidCardinality,
                ));
            }
        }
        Cardinality::Custom(min, max) => {
            if ast_arguments.len() < *min || ast_arguments.len() > *max {
                return Err(FHIRPathError::OperationError(
                    OperationError::InvalidCardinality,
                ));
            }
        }
        Cardinality::One => {
            if ast_arguments.len() != 1 {
                return Err(FHIRPathError::OperationError(
                    OperationError::InvalidCardinality,
                ));
            }
        }
        Cardinality::Many => {}
    }
    Ok(())
}

/// Which model a type specifier names: <https://hl7.org/fhirpath/N1/#models>.
#[derive(Clone, Copy)]
enum TypeModel {
    /// Unqualified: `FHIR` is searched first, then `System`.
    Any,
    Fhir,
    System,
    /// A qualifier that is neither, so no type matches.
    Unknown,
}

struct TypeSpecifier<'n> {
    model: TypeModel,
    name: &'n str,
}

impl<'n> TypeSpecifier<'n> {
    /// From the parts of a possibly qualified name, as in `FHIR.boolean`, read in place by
    /// `name_of`. `None` when a part is not a name.
    fn new<T>(parts: &'n [T], name_of: impl Fn(&'n T) -> Option<&'n str>) -> Option<Self> {
        let (name, qualifier) = parts.split_last()?;
        let model = match qualifier {
            [] => TypeModel::Any,
            [qualifier] => match name_of(qualifier)? {
                "FHIR" => TypeModel::Fhir,
                "System" => TypeModel::System,
                _ => TypeModel::Unknown,
            },
            _ => TypeModel::Unknown,
        };
        Some(Self {
            model,
            name: name_of(name)?,
        })
    }
}

fn derive_typename(expression_ast: &Expression) -> Result<TypeSpecifier<'_>, FHIRPathError> {
    match expression_ast {
        Expression::Singular(terms) => TypeSpecifier::new(terms, |term| match term {
            Term::Invocation(Invocation::Identifier(id)) => Some(id.0.as_str()),
            _ => None,
        }),
        Expression::Operation(_) => None,
    }
    .ok_or(FHIRPathError::FailedTypeNameDerivation)
}

/// The `System` type a value's type maps to, as in `boolean` to `Boolean`.
fn system_type_name(type_name: &str) -> Option<&str> {
    if let Some(name) = type_name.strip_prefix("http://hl7.org/fhirpath/System.") {
        return Some(name);
    }
    match type_name {
        "boolean" => Some("Boolean"),
        "integer" | "positiveInt" | "unsignedInt" => Some("Integer"),
        "decimal" => Some("Decimal"),
        "string" | "code" | "id" | "markdown" => Some("String"),
        "date" => Some("Date"),
        "dateTime" | "instant" => Some("DateTime"),
        "time" => Some("Time"),
        "Quantity" => Some("Quantity"),
        _ => None,
    }
}

/// Whether a value of type `type_name` is of the type `spec` names. A FHIR primitive is also of
/// the `System` type it maps to, so `Patient.active is Boolean` is true. The spec reserves
/// `System` types for literals and results, but the engine stores those as FHIR types too and
/// does not tell them apart from the input data.
fn check_type_name(type_name: &str, spec: &TypeSpecifier) -> bool {
    let fhir = || match spec.name {
        // A value is of its own release, whichever that is.
        "Resource" | "DomainResource" => AnyResourceType::parse_any_release(type_name).is_ok(),
        name => type_name == name,
    };
    let system = || system_type_name(type_name) == Some(spec.name);
    match spec.model {
        TypeModel::Any => fhir() || system(),
        TypeModel::Fhir => fhir(),
        TypeModel::System => system(),
        TypeModel::Unknown => false,
    }
}

fn check_type(value: &dyn MetaValue, spec: &TypeSpecifier) -> bool {
    let fhir_type = value.fhir_type();
    check_type_name(fhir_type, spec)
        // A reference is also of the type of the resource it points to.
        || fhir_type == "Reference"
            && value
                .as_any()
                .downcast_ref::<Reference>()
                .and_then(|reference| reference.reference.as_ref()?.value.as_deref())
                .and_then(|reference| reference.split('/').next())
                .is_some_and(|resource_type| check_type_name(resource_type, spec))
}

fn filter_by_type<'a>(spec: &TypeSpecifier, context: &Context<'a>) -> Context<'a> {
    context.new_context_from(
        context
            .values
            .iter()
            .filter(|v| check_type(**v, spec))
            .copied()
            .collect(),
    )
}

#[derive(Debug, Reflect)]
#[fhir_type = "Element"]
struct Reflection {
    name: String,
}

async fn evaluate_function<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    match function.name.0.as_str() {
        "resolve" => fhir_functions::evaluate_resolve(context, config).await,
        "extension" => fhir_functions::evaluate_extension(function, context, config).await,
        "hasValue" => fhir_functions::evaluate_has_value(function, &context),
        "getValue" => fhir_functions::evaluate_get_value(function, &context),
        "htmlChecks" => fhir_functions::evaluate_html_checks(function, &context),
        "memberOf" => fhir_functions::evaluate_member_of(function, context, config).await,
        "subsumes" | "subsumedBy" => {
            fhir_functions::evaluate_subsumes(function, context, config).await
        }
        "conformsTo" => fhir_functions::evaluate_conforms_to(function, context, config).await,
        "where" => evaluate_where(function, context, config).await,
        // R4 search parameters apply as() to collections, so it filters like ofType.
        "ofType" | "as" => evaluate_of_type(function, &context),
        "is" => evaluate_is_function(function, &context),
        "count" => evaluate_count(function, &context),
        "precision" => evaluate_precision(function, &context),
        "upper" | "lower" => evaluate_case(function, &context),
        "encode" | "decode" => evaluate_codec(function, context, config).await,
        "empty" => evaluate_empty(function, &context),
        "join" => evaluate_join(function, context, config).await,
        "exists" => evaluate_exists(function, context, config).await,
        "children" => evaluate_children(function, &context),
        "repeat" => evaluate_repeat(function, context, config).await,
        "descendants" => evaluate_descendants(&context),
        "type" => evaluate_type(function, &context),
        "first" => evaluate_first(function, &context),
        "single" | "last" | "tail" => evaluate_subsetting(function, &context),
        "skip" | "take" => evaluate_skip_take(function, context, config).await,
        "not" => evaluate_not(function, &context),
        "all" => evaluate_all(function, context, config).await,
        "allTrue" | "anyTrue" | "allFalse" | "anyFalse" => {
            evaluate_boolean_aggregate(function, &context)
        }
        "subsetOf" | "supersetOf" => evaluate_subset(function, context, config).await,
        "distinct" | "isDistinct" => evaluate_distinct(function, &context),
        "sort" => evaluate_sort(function, context, config).await,
        "select" => evaluate_select(function, context, config).await,
        "union" | "combine" | "intersect" | "exclude" => {
            evaluate_combining(function, context, config).await
        }
        "iif" => evaluate_iif(function, context, config).await,
        "abs" | "ceiling" | "exp" | "floor" | "ln" | "log" | "power" | "round" | "sqrt"
        | "truncate" => evaluate_math(function, context, config).await,
        "startsWith" => evaluate_string_match(StringMatch::StartsWith, function, &context),
        "endsWith" => evaluate_string_match(StringMatch::EndsWith, function, &context),
        "contains" => evaluate_string_match(StringMatch::Contains, function, &context),
        "escape" | "unescape" => evaluate_escape(function, context, config).await,
        "getReferenceKey" => evaluate_get_reference_key(function, &context),
        "getResourceKey" => evaluate_get_resource_key(function, &context, config),
        "indexOf" | "substring" | "length" | "toChars" | "split" | "trim" | "replace"
        | "matches" | "matchesFull" | "replaceMatches" => {
            evaluate_string_function(function, context, config).await
        }
        "toBoolean" | "convertsToBoolean" | "toInteger" | "convertsToInteger" | "toDecimal"
        | "convertsToDecimal" | "toString" | "convertsToString" | "toDate" | "convertsToDate"
        | "toDateTime" | "convertsToDateTime" | "toTime" | "convertsToTime" => {
            evaluate_conversion(function, &context)
        }
        "toQuantity" | "convertsToQuantity" => {
            evaluate_to_quantity(function, context, config).await
        }
        "trace" => evaluate_trace(function, context, config).await,
        "now" | "timeOfDay" | "today" => evaluate_current_time(function, &context),

        _ => Err(FHIRPathError::NotImplemented(format!(
            "Function '{}' is not implemented",
            function.name.0
        ))),
    }
}

async fn evaluate_where<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    let where_condition = &function.arguments[0];
    let mut new_context = vec![];

    for (index, value) in context.values.iter().enumerate() {
        let result = evaluate_expression(
            where_condition,
            context.new_item_context(*value, index),
            config.clone(),
        )
        .await?;

        if result.values.len() > 1 {
            return Err(FHIRPathError::InternalError(
                "Where condition did not return a single value".to_string(),
            ));
        }

        // Empty result is treated as false.
        if !result.values.is_empty() && downcast_bool(result.values[0])? {
            new_context.push(*value);
        }
    }

    Ok(context.new_context_from(new_context))
}

fn evaluate_of_type<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    let type_name = derive_typename(&function.arguments[0])?;

    Ok(filter_by_type(&type_name, context))
}

fn evaluate_count<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let count: i64 = context
        .values
        .len()
        .try_into()
        .map_err(|_| FHIRPathError::OperationError(OperationError::SizeOverflow))?;

    Ok(
        context.new_context_from(vec![context.allocate_literal(FHIRInteger {
            value: Some(count),
            ..Default::default()
        })]),
    )
}

/// <https://hl7.org/fhirpath/N1/#precision-integer>: the digits a Date, `DateTime` or Time
/// was written with. Decimal is not supported until the engine keeps trailing zeros.
fn evaluate_precision<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let Some(value) = singleton("precision", context)? else {
        return Ok(context.new_context_from(vec![]));
    };
    let any = value.as_any();
    let precision = if let Some(date) = any.downcast_ref::<FHIRDate>() {
        date.value.as_ref().map(Date::precision)
    } else if let Some(datetime) = any.downcast_ref::<FHIRDateTime>() {
        datetime.value.as_ref().map(DateTime::precision)
    } else if let Some(time) = any.downcast_ref::<FHIRTime>() {
        time.value.as_ref().map(Time::precision)
    } else if let Some(datetime) = any.downcast_ref::<PartialDateTime>() {
        Some(datetime.precision())
    } else {
        return Err(FHIRPathError::OperationError(OperationError::InvalidType(
            value.fhir_type(),
            "a Date, DateTime or Time",
        )));
    };

    Ok(context.new_context_from(
        precision
            .map(|value| {
                context.allocate_literal(FHIRInteger {
                    value: Some(value),
                    ..Default::default()
                })
            })
            .into_iter()
            .collect(),
    ))
}

fn evaluate_case<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let op = function.name.0.as_str();

    if context.values.is_empty() {
        return Ok(context.new_context_from(vec![]));
    }

    if context.values.len() > 1 {
        return Err(FunctionError::InvalidCardinality(op.to_string(), context.values.len()).into());
    }

    let input = downcast_string(context.values[0])?;

    let transformed = match op {
        "upper" => input.to_uppercase(),
        "lower" => input.to_lowercase(),
        _ => unreachable!(),
    };

    string_result(context, transformed)
}

/// `encode(format)` / `decode(format)` for `hex`, `base64` and `urlbase64`.
async fn evaluate_codec<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    use std::fmt::Write;

    use base64::{
        Engine,
        engine::general_purpose::{STANDARD, URL_SAFE},
    };

    validate_arguments(&function.arguments, &Cardinality::One)?;

    let op = function.name.0.as_str();

    if context.values.len() > 1 {
        return Err(FunctionError::InvalidCardinality(op.to_string(), context.values.len()).into());
    }

    let format_context =
        evaluate_expression(&function.arguments[0], context.clone(), config).await?;

    if context.values.is_empty() || format_context.values.is_empty() {
        return Ok(context.new_context_from(vec![]));
    }
    if format_context.values.len() > 1 {
        return Err(
            FunctionError::InvalidCardinality(op.to_string(), format_context.values.len()).into(),
        );
    }

    let input = downcast_string(context.values[0])?;
    let format = downcast_string(format_context.values[0])?;
    let invalid = || FunctionError::InvalidFunctionCall(format!("{op}('{format}') failed"));

    let output = if op == "encode" {
        match format.as_str() {
            "hex" => input
                .bytes()
                .fold(String::with_capacity(input.len() * 2), |mut acc, b| {
                    let _ = write!(acc, "{b:02x}");
                    acc
                }),
            "base64" => STANDARD.encode(input),
            "urlbase64" => URL_SAFE.encode(input),
            _ => return Err(invalid().into()),
        }
    } else {
        let bytes = match format.as_str() {
            "hex" => {
                if !input.len().is_multiple_of(2) || !input.is_ascii() {
                    return Err(invalid().into());
                }
                (0..input.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&input[i..i + 2], 16))
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| invalid())?
            }
            "base64" => STANDARD.decode(&input).map_err(|_| invalid())?,
            "urlbase64" => URL_SAFE.decode(&input).map_err(|_| invalid())?,
            _ => return Err(invalid().into()),
        };
        String::from_utf8(bytes).map_err(|_| invalid())?
    };

    string_result(&context, output)
}

fn evaluate_empty<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    Ok(
        context.new_context_from(vec![context.allocate_literal(FHIRBoolean {
            value: Some(context.values.is_empty()),
            ..Default::default()
        })]),
    )
}

async fn evaluate_join<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Custom(0, 1))?;

    // Spec: an empty input yields empty.
    if context.values.is_empty() {
        return Ok(context.new_context_from(vec![]));
    }

    let separator = if let Some(separator_expression) = function.arguments.first() {
        let separator_context =
            evaluate_expression(separator_expression, context.clone(), config).await?;

        if separator_context.values.len() != 1 {
            return Err(FHIRPathError::OperationError(
                OperationError::InvalidCardinality,
            ));
        }

        downcast_string(separator_context.values[0])?
    } else {
        String::new()
    };

    let items = context
        .values
        .iter()
        .map(|v| downcast_string(*v))
        .collect::<Result<Vec<_>, _>>()?;

    // Sized before it is built: the separator repeats between every two items.
    let length = items
        .iter()
        .map(String::len)
        .sum::<usize>()
        .saturating_add(separator.len().saturating_mul(items.len() - 1));
    context.check_bytes(length)?;

    string_result(&context, items.join(&separator))
}

async fn evaluate_exists<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Many)?;

    if function.arguments.len() > 1 {
        return Err(FunctionError::InvalidCardinality(
            "exists".to_string(),
            function.arguments.len(),
        )
        .into());
    }

    if let Some(condition) = function.arguments.first() {
        for value in &context.values {
            let result = evaluate_expression(
                condition,
                context.new_context_from(vec![*value]),
                config.clone(),
            )
            .await?;

            if result.values.len() > 1 {
                return Err(FHIRPathError::InternalError(
                    "Exists condition did not return a single value".to_string(),
                ));
            }

            if !result.values.is_empty() && downcast_bool(result.values[0])? {
                return Ok(
                    context.new_context_from(vec![context.allocate_literal(FHIRBoolean {
                        value: Some(true),
                        ..Default::default()
                    })]),
                );
            }
        }

        return Ok(
            context.new_context_from(vec![context.allocate_literal(FHIRBoolean {
                value: Some(false),
                ..Default::default()
            })]),
        );
    }

    Ok(
        context.new_context_from(vec![context.allocate_literal(FHIRBoolean {
            value: Some(!context.values.is_empty()),
            ..Default::default()
        })]),
    )
}

/// Adds the children of `value` to `children`.
fn children_of<'a>(value: &'a dyn MetaValue, children: &mut Vec<&'a dyn MetaValue>) {
    for field in value.fields() {
        if let Some(child) = value.get_field(field) {
            child.flatten_into(children);
        }
    }
}

fn evaluate_children<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    Ok(context.new_context_from(context.items_of(&context.values, children_of)?))
}

/// Most items the `repeat()` calls of one evaluation may produce. A projection can
/// keep yielding new values (`1.repeat($this + 1)`), so evaluation fails past this.
const REPEAT_ITEM_LIMIT: usize = 10_000;

/// An item as `repeat()` tells it from the items it already produced: numbers, strings and
/// booleans by value, as `=` compares them, anything else (dates and times included) only
/// equal to itself.
#[derive(PartialEq, Eq, Hash)]
enum SeenKey {
    Number(u64),
    String(String),
    Boolean(bool),
    Item(usize, &'static str),
}

impl SeenKey {
    fn of(value: &dyn MetaValue) -> Result<Self, FHIRPathError> {
        let fhir_type = value.fhir_type();
        Ok(if NUMBER_TYPES.contains(fhir_type) {
            let number = downcast_number(value)?;
            // -0.0 = 0.0
            SeenKey::Number(if number == 0.0 { 0.0 } else { number }.to_bits())
        } else if STRING_TYPES.contains(fhir_type) {
            SeenKey::String(downcast_string(value)?)
        } else if BOOLEAN_TYPES.contains(fhir_type) {
            SeenKey::Boolean(downcast_bool(value)?)
        } else {
            SeenKey::Item(std::ptr::from_ref(value).cast::<()>().addr(), fhir_type)
        })
    }
}

/// <https://hl7.org/fhirpath/N1/#repeatprojection-expression-collection>
async fn evaluate_repeat<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    let projection = &function.arguments[0];
    let mut end_result = vec![];
    let mut seen = HashSet::new();
    let mut cur = context;

    // Repeats only as long as the projection yields items not already in the output.
    while !cur.values.is_empty() {
        let mut next = vec![];
        for (index, value) in cur.values.iter().enumerate() {
            let item = cur.new_item_context(*value, index);
            let projected = evaluate_expression(projection, item, config.clone()).await?;
            for projected_value in projected.values {
                if seen.insert(SeenKey::of(projected_value)?) {
                    next.push(projected_value);
                }
            }
        }
        cur.count_repeat_items(next.len())?;
        end_result.extend_from_slice(&next);
        cur = cur.new_context_from(next);
    }

    Ok(cur.new_context_from(end_result))
}

/// `repeat(children())` without removing equal items, so two equal values at
/// different places in the resource are both returned. A resource is a finite
/// tree, so this ends.
fn evaluate_descendants<'a>(context: &Context<'a>) -> Result<Context<'a>, FHIRPathError> {
    let mut end_result = vec![];
    let mut children = context.items_of(&context.values, children_of)?;

    while !children.is_empty() {
        end_result.extend_from_slice(&children);
        context.check_bytes(size_of_val(end_result.as_slice()))?;
        children = context.items_of(&children, children_of)?;
    }

    Ok(context.new_context_from(end_result))
}

fn evaluate_type<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let mut next_ctx = Vec::with_capacity(context.values.len());

    for value in &context.values {
        let type_name = value.fhir_type();

        next_ctx.push(context.allocate_literal(Reflection {
            name: type_name.to_string(),
        }));
    }

    Ok(context.new_context_from(next_ctx))
}

fn evaluate_first<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    match context.values.first() {
        Some(value) => Ok(context.new_context_from(vec![*value])),
        None => Ok(context.new_context_from(vec![])),
    }
}

fn boolean_result<'a>(context: &Context<'a>, value: bool) -> Context<'a> {
    context.new_context_from(vec![context.allocate_literal(FHIRBoolean {
        value: Some(value),
        ..Default::default()
    })])
}

fn optional_boolean_result<'a>(context: &Context<'a>, value: Option<bool>) -> Context<'a> {
    match value {
        Some(value) => boolean_result(context, value),
        None => context.new_context_from(vec![]),
    }
}

/// A number that keeps its type, so Integer arithmetic gives an Integer.
#[derive(Clone, Copy)]
enum Number {
    Integer(i64),
    Decimal(f64),
}

impl Number {
    fn of(value: &dyn MetaValue) -> Result<Number, FHIRPathError> {
        let any = value.as_any();
        let integer = if let Some(integer) = any.downcast_ref::<FHIRInteger>() {
            integer.value
        } else if let Some(integer) = any.downcast_ref::<FHIRPositiveInt>() {
            integer.value.and_then(|v| i64::try_from(v).ok())
        } else if let Some(integer) = any.downcast_ref::<FHIRUnsignedInt>() {
            integer.value.and_then(|v| i64::try_from(v).ok())
        } else {
            any.downcast_ref::<i64>().copied()
        };

        match integer {
            Some(integer) => Ok(Number::Integer(integer)),
            None => Ok(Number::Decimal(downcast_number(value)?)),
        }
    }

    #[allow(clippy::cast_precision_loss)]
    fn as_f64(self) -> f64 {
        match self {
            Number::Integer(value) => value as f64,
            Number::Decimal(value) => value,
        }
    }

    /// `None` when the whole number does not fit an Integer.
    #[allow(clippy::cast_possible_truncation)]
    fn integer_from(value: f64) -> Option<Number> {
        // 2^63, exact as an f64. The range also rejects NaN and infinity.
        const BOUND: f64 = 9_223_372_036_854_775_808.0;
        (-BOUND..BOUND)
            .contains(&value)
            .then_some(Number::Integer(value as i64))
    }

    /// `None` for NaN and infinity, which a Decimal cannot represent.
    fn decimal_from(value: f64) -> Option<Number> {
        value.is_finite().then_some(Number::Decimal(value))
    }

    /// Two Integers use `integer_op` (`None` on overflow), anything else
    /// uses `decimal_op`. Empty when the result is not finite.
    fn combine(
        self,
        other: Number,
        integer_op: fn(i64, i64) -> Option<i64>,
        decimal_op: fn(f64, f64) -> f64,
    ) -> Option<Number> {
        match (self, other) {
            (Number::Integer(l), Number::Integer(r)) => integer_op(l, r).map(Number::Integer),
            (l, r) => Number::decimal_from(decimal_op(l.as_f64(), r.as_f64())),
        }
    }
}

fn number_result<'a>(context: &Context<'a>, number: Option<Number>) -> Context<'a> {
    let value = match number {
        Some(Number::Integer(value)) => context.allocate_literal(FHIRInteger {
            value: Some(value),
            ..Default::default()
        }),
        Some(Number::Decimal(value)) => context.allocate_literal(FHIRDecimal {
            value: Some(value),
            ..Default::default()
        }),
        None => return context.new_context_from(vec![]),
    };

    context.new_context_from(vec![value])
}

/// The input's only item: `None` when empty, an error for more than one.
fn singleton<'a>(
    name: &str,
    context: &Context<'a>,
) -> Result<Option<&'a dyn MetaValue>, FHIRPathError> {
    match context.values.as_slice() {
        [] => Ok(None),
        [value] => Ok(Some(*value)),
        values => Err(FunctionError::InvalidCardinality(name.to_string(), values.len()).into()),
    }
}

/// <https://hl7.org/fhirpath/N1/#singleton-evaluation-of-collections>: a
/// single item that is not a Boolean counts as true.
fn singleton_boolean(name: &str, context: &Context<'_>) -> Result<Option<bool>, FHIRPathError> {
    match singleton(name, context)? {
        None => Ok(None),
        Some(value) if BOOLEAN_TYPES.contains(value.fhir_type()) => Ok(Some(downcast_bool(value)?)),
        Some(_) => Ok(Some(true)),
    }
}

fn contains_value(
    collection: &[&dyn MetaValue],
    value: &dyn MetaValue,
) -> Result<bool, FHIRPathError> {
    for item in collection {
        if value_equal(*item, value)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The number of items from which a collection's are told apart by [`EqualityKey`]. Fewer
/// are compared in pairs, which is faster for them.
const KEYED_FROM: usize = 16;

/// A number's bits, the same for both zeros; `None` for one that equals no number.
fn number_key(number: f64) -> Option<u64> {
    (!number.is_nan()).then(|| if number == 0.0 { 0.0 } else { number }.to_bits())
}

/// What an item equals others by, so that the items of a large collection are told apart
/// without comparing every pair: two items are equal, as [`equality`] has it, exactly when
/// they have a key in common.
///
/// An item has one key, except a Quantity with a unit of time, which has two: `=` compares
/// it by one of two rules, and which one depends on the other item.
///
/// - Against another Quantity with a unit of time, both are converted (`7 days = 1 week`):
///   they have their [`EqualityKey::Duration`] in common.
/// - Against any other Quantity, the units as written and the values are compared: they
///   have their [`EqualityKey::Quantity`] in common. The other can be written with the same
///   unit and still not have a unit of time: an empty `code` hides `unit` from the reading
///   of a unit of time ([`quantity_unit`]), and not from the unit as written
///   ([`quantity_unit_text`]).
///
/// So it can equal two items that do not equal each other: `1 'd'` equals `24 'h'`, and a
/// Quantity of 1 with the `unit` `d` and an empty `code`. One key could not say so.
#[derive(PartialEq, Eq, Hash)]
enum EqualityKey<'a> {
    Number(u64),
    String(Cow<'a, str>),
    Boolean(bool),
    Temporal(TemporalKey),
    /// A Quantity's unit as written, and its value.
    Quantity(Option<&'a str>, u64),
    /// What a Quantity with a unit of time converts to.
    Duration(DurationKey),
    /// Anything else equals only itself.
    Item(usize, &'static str),
}

impl<'a> EqualityKey<'a> {
    /// The keys of `value` for `=`, or for `~` ([`value_equivalent`]) when `equivalent`: its
    /// key, and the [`EqualityKey::Duration`] of a Quantity with a unit of time.
    fn of(
        value: &'a dyn MetaValue,
        equivalent: bool,
    ) -> Result<(Self, Option<Self>), FHIRPathError> {
        let fhir_type = value.fhir_type();
        let itself = || Self::Item(std::ptr::from_ref(value).cast::<()>().addr(), fhir_type);
        let key = match Primitive::of(fhir_type) {
            Some(Primitive::Number) => {
                number_key(downcast_number(value)?).map_or_else(itself, Self::Number)
            }
            Some(Primitive::String) => {
                let text = string_text(value)?;
                Self::String(if equivalent {
                    Cow::Owned(equivalence_text(text).join(" "))
                } else {
                    Cow::Borrowed(text)
                })
            }
            Some(Primitive::Boolean) => Self::Boolean(downcast_bool(value)?),
            None => {
                if let Some(key) = temporal_key(value) {
                    Self::Temporal(key)
                } else if let Some(quantity) = value.as_any().downcast_ref::<Quantity>()
                    && let Some(amount) = quantity.value.as_ref().and_then(|value| value.value)
                    && let Some(amount) = number_key(amount)
                {
                    // A key for each rule a Quantity is compared by. The second is `None`
                    // unless its unit is one of time.
                    return Ok((
                        Self::Quantity(quantity_unit_text(quantity), amount),
                        duration_key(quantity, equivalent).map(Self::Duration),
                    ));
                } else {
                    itself()
                }
            }
        };
        Ok((key, None))
    }
}

/// The keys of a collection's items.
struct EqualityKeys<'a>(HashSet<EqualityKey<'a>>);

impl<'a> EqualityKeys<'a> {
    fn of(values: &[&'a dyn MetaValue]) -> Result<Self, FHIRPathError> {
        let mut keys = HashSet::with_capacity(values.len());
        for value in values {
            let (key, other) = EqualityKey::of(*value, false)?;
            keys.insert(key);
            keys.extend(other);
        }
        Ok(Self(keys))
    }

    /// Whether `value` equals an item of the collection.
    fn has(&self, value: &'a dyn MetaValue) -> Result<bool, FHIRPathError> {
        let (key, other) = EqualityKey::of(value, false)?;
        Ok(self.0.contains(&key) || other.is_some_and(|other| self.0.contains(&other)))
    }

    /// Adds `value` to the collection unless it equals an item of it; whether it was added.
    fn add(&mut self, value: &'a dyn MetaValue) -> Result<bool, FHIRPathError> {
        Ok(match EqualityKey::of(value, false)? {
            (key, None) => self.0.insert(key),
            (key, Some(other)) => {
                // Either key in common makes it equal to an item.
                let new = !self.0.contains(&key) && !self.0.contains(&other);
                if new {
                    self.0.extend([key, other]);
                }
                new
            }
        })
    }
}

/// The items of `values` whose membership in `other` is `member`.
fn filter_by_membership<'a>(
    values: &[&'a dyn MetaValue],
    other: &[&'a dyn MetaValue],
    member: bool,
) -> Result<Vec<&'a dyn MetaValue>, FHIRPathError> {
    // A few items on either side are few comparisons for each item of the other.
    let others = if values.len().min(other.len()) < KEYED_FROM {
        None
    } else {
        Some(EqualityKeys::of(other)?)
    };
    let mut filtered = Vec::new();
    for value in values {
        let is_member = match &others {
            Some(others) => others.has(*value)?,
            None => contains_value(other, *value)?,
        };
        if is_member == member {
            filtered.push(*value);
        }
    }
    Ok(filtered)
}

fn distinct_values<'a>(
    values: impl IntoIterator<Item = &'a dyn MetaValue>,
) -> Result<Vec<&'a dyn MetaValue>, FHIRPathError> {
    let mut values = values.into_iter();
    let mut distinct = Vec::new();
    while distinct.len() < KEYED_FROM {
        let Some(value) = values.next() else {
            return Ok(distinct);
        };
        if !contains_value(&distinct, value)? {
            distinct.push(value);
        }
    }
    let mut kept = EqualityKeys::of(&distinct)?;
    for value in values {
        if kept.add(value)? {
            distinct.push(value);
        }
    }
    Ok(distinct)
}

/// <https://hl7.org/fhirpath/N1/#not-boolean>
fn evaluate_not<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let value = singleton_boolean("not", context)?;
    Ok(optional_boolean_result(context, value.map(|value| !value)))
}

/// <https://hl7.org/fhirpath/N1/#allcriteria-expression-boolean>
async fn evaluate_all<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    for (index, value) in context.values.iter().enumerate() {
        let item = context.new_item_context(*value, index);
        let result = evaluate_expression(&function.arguments[0], item, config.clone()).await?;

        if singleton_boolean("all", &result)? != Some(true) {
            return Ok(boolean_result(&context, false));
        }
    }

    Ok(boolean_result(&context, true))
}

/// <https://hl7.org/fhirpath/N1/#sort>: stable sort by each key expression in turn. A key
/// written with a leading unary minus sorts descending; an empty key sorts first.
async fn evaluate_sort<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Many)?;

    // Each key's expression with its direction, `None` being the item itself.
    let keys: Vec<(Option<&Expression>, bool)> = if function.arguments.is_empty() {
        vec![(None, false)]
    } else {
        function
            .arguments
            .iter()
            .map(|key| match key {
                Expression::Operation(operation) => match operation.as_ref() {
                    Operation::Polarity(Polarity::Negative, inner) => (Some(inner), true),
                    _ => (Some(key), false),
                },
                Expression::Singular(_) => (Some(key), false),
            })
            .collect()
    };

    // Evaluate every key once per item: `item_keys[item][key]`.
    let mut item_keys = Vec::with_capacity(context.values.len());
    for (index, value) in context.values.iter().enumerate() {
        let mut values = Vec::with_capacity(keys.len());
        for (key, _) in &keys {
            values.push(match key {
                None => Some(*value),
                Some(expression) => {
                    let item = context.new_item_context(*value, index);
                    let result = evaluate_expression(expression, item, config.clone()).await?;
                    singleton("sort", &result)?
                }
            });
        }
        item_keys.push(values);
    }

    let mut error = None;
    let mut order: Vec<usize> = (0..context.values.len()).collect();
    order.sort_by(|a, b| {
        for (position, (_, descending)) in keys.iter().enumerate() {
            let ordering = match (item_keys[*a][position], item_keys[*b][position]) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Less,
                (Some(_), None) => Ordering::Greater,
                (Some(l), Some(r)) => order_values(l, r)
                    .unwrap_or_else(|e| {
                        error.get_or_insert(e);
                        None
                    })
                    .unwrap_or(Ordering::Equal),
            };
            let ordering = if *descending {
                ordering.reverse()
            } else {
                ordering
            };
            if ordering != Ordering::Equal {
                return ordering;
            }
        }
        Ordering::Equal
    });
    if let Some(error) = error {
        return Err(error);
    }

    Ok(context.new_context_from(order.into_iter().map(|i| context.values[i]).collect()))
}

/// <https://hl7.org/fhirpath/N1/#selectprojection-expression-collection>
async fn evaluate_select<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    let mut selected = vec![];
    for (index, value) in context.values.iter().enumerate() {
        let item = context.new_item_context(*value, index);
        let result = evaluate_expression(&function.arguments[0], item, config.clone()).await?;
        selected.extend(result.values);
    }

    Ok(context.new_context_from(selected))
}

/// <https://hl7.org/fhirpath/N1/#alltrue-boolean> and the three that follow it.
fn evaluate_boolean_aggregate<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let values = context
        .values
        .iter()
        .map(|value| downcast_bool(*value))
        .collect::<Result<Vec<_>, _>>()?;

    let result = match function.name.0.as_str() {
        "allTrue" => values.iter().all(|value| *value),
        "anyTrue" => values.iter().any(|value| *value),
        "allFalse" => values.iter().all(|value| !*value),
        "anyFalse" => values.iter().any(|value| !*value),
        _ => unreachable!(),
    };

    Ok(boolean_result(context, result))
}

/// <https://hl7.org/fhirpath/N1/#subsetofother-collection-boolean> and
/// <https://hl7.org/fhirpath/N1/#supersetofother-collection-boolean>
async fn evaluate_subset<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    let other = evaluate_expression(&function.arguments[0], context.clone(), config).await?;
    let (subset, superset) = if function.name.0 == "subsetOf" {
        (&context.values, &other.values)
    } else {
        (&other.values, &context.values)
    };

    let missing = filter_by_membership(subset, superset, false)?;
    Ok(boolean_result(&context, missing.is_empty()))
}

/// <https://hl7.org/fhirpath/N1/#distinct-collection> and
/// <https://hl7.org/fhirpath/N1/#isdistinct-boolean>
fn evaluate_distinct<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let distinct = distinct_values(context.values.iter().copied())?;

    if function.name.0 == "isDistinct" {
        let is_distinct = distinct.len() == context.values.len();
        Ok(boolean_result(context, is_distinct))
    } else {
        Ok(context.new_context_from(distinct))
    }
}

/// <https://hl7.org/fhirpath/N1/#single-collection>,
/// <https://hl7.org/fhirpath/N1/#last-collection> and
/// <https://hl7.org/fhirpath/N1/#tail-collection>
fn evaluate_subsetting<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let values = match function.name.0.as_str() {
        "single" => singleton("single", context)?.into_iter().collect(),
        "last" => context.values.last().copied().into_iter().collect(),
        "tail" => context.values.iter().skip(1).copied().collect(),
        _ => unreachable!(),
    };

    Ok(context.new_context_from(values))
}

/// <https://hl7.org/fhirpath/N1/#skipnum-integer-collection> and
/// <https://hl7.org/fhirpath/N1/#takenum-integer-collection>
async fn evaluate_skip_take<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    let name = function.name.0.as_str();
    let num = evaluate_expression(&function.arguments[0], context.clone(), config).await?;
    let num = match singleton(name, &num)?.map(Number::of).transpose()? {
        Some(Number::Integer(num)) => num,
        None => return Ok(context.new_context_from(vec![])),
        Some(Number::Decimal(_)) => {
            let message = format!("{name} requires an Integer argument");
            return Err(FunctionError::InvalidFunctionCall(message).into());
        }
    };

    // Zero or less skips nothing and takes nothing.
    let num = usize::try_from(num.max(0)).unwrap_or(usize::MAX);
    let values = context.values.iter().copied();
    let values = if name == "skip" {
        values.skip(num).collect()
    } else {
        values.take(num).collect()
    };

    Ok(context.new_context_from(values))
}

/// <https://hl7.org/fhirpath/N1/#unionother-collection>,
/// <https://hl7.org/fhirpath/N1/#combineother-collection-collection>,
/// <https://hl7.org/fhirpath/N1/#intersectother-collection-collection> and
/// <https://hl7.org/fhirpath/N1/#excludeother-collection-collection>
async fn evaluate_combining<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    let other = evaluate_expression(&function.arguments[0], context.clone(), config).await?;
    let input = context.values.iter().copied();
    let both = input.clone().chain(other.values.iter().copied());

    let values = match function.name.0.as_str() {
        "union" => distinct_values(both)?,
        "combine" => both.collect(),
        "intersect" => filter_by_membership(&distinct_values(input)?, &other.values, true)?,
        "exclude" => filter_by_membership(&context.values, &other.values, false)?,
        _ => unreachable!(),
    };

    Ok(context.new_context_from(values))
}

/// <https://hl7.org/fhirpath/N1/#iifcriterion-expression-true-result-collection-otherwise-result-collection-collection>
async fn evaluate_iif<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Custom(2, 3))?;
    singleton("iif", &context)?;

    let criterion =
        evaluate_expression(&function.arguments[0], context.clone(), config.clone()).await?;

    // The criterion must be a Boolean (empty counts as false), unlike `where`.
    let criterion = match criterion.values.as_slice() {
        [] => false,
        [value] if BOOLEAN_TYPES.contains(value.fhir_type()) => downcast_bool(*value)?,
        _ => {
            return Err(FunctionError::InvalidFunctionCall(
                "iif criterion must evaluate to a Boolean".to_string(),
            )
            .into());
        }
    };

    // Only the chosen branch is evaluated.
    let branch = if criterion {
        function.arguments.get(1)
    } else {
        function.arguments.get(2)
    };

    match branch {
        Some(branch) => evaluate_expression(branch, context, config).await,
        None => Ok(context.new_context_from(vec![])),
    }
}

/// <https://hl7.org/fhirpath/N1/#math>: empty for an empty input or a result
/// that cannot be represented, such as `(-1).sqrt()`.
async fn evaluate_math<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    let name = function.name.0.as_str();
    let cardinality = match name {
        "log" | "power" => Cardinality::One,
        "round" => Cardinality::Custom(0, 1),
        _ => Cardinality::Zero,
    };
    validate_arguments(&function.arguments, &cardinality)?;

    let Some(input) = singleton(name, &context)? else {
        return Ok(context.new_context_from(vec![]));
    };

    // abs keeps a Quantity's unit.
    if name == "abs"
        && let Some(quantity) = input.as_any().downcast_ref::<Quantity>()
    {
        let mut quantity = quantity.clone();
        if let Some(value) = quantity.value.as_mut() {
            value.value = value.value.map(f64::abs);
        }
        return Ok(context.new_context_from(vec![context.allocate_literal(quantity)]));
    }

    let argument = match function.arguments.first() {
        Some(argument) => {
            let argument = evaluate_expression(argument, context.clone(), config).await?;
            singleton(name, &argument)?.map(Number::of).transpose()?
        }
        None => None,
    };

    let number = Number::of(input)?;
    let value = number.as_f64();
    let result = match (name, number, argument) {
        ("abs", Number::Integer(integer), _) => integer.checked_abs().map(Number::Integer),
        ("abs", Number::Decimal(decimal), _) => Some(Number::Decimal(decimal.abs())),
        ("ceiling", _, _) => Number::integer_from(value.ceil()),
        ("floor", _, _) => Number::integer_from(value.floor()),
        ("truncate", _, _) => Number::integer_from(value.trunc()),
        ("exp", _, _) => Number::decimal_from(value.exp()),
        ("ln", _, _) => Number::decimal_from(value.ln()),
        ("sqrt", _, _) => Number::decimal_from(value.sqrt()),
        ("log", _, Some(base)) => Number::decimal_from(value.log(base.as_f64())),
        ("power", Number::Integer(base), Some(Number::Integer(exponent))) if exponent >= 0 => {
            u32::try_from(exponent)
                .ok()
                .and_then(|exponent| base.checked_pow(exponent))
                .map(Number::Integer)
        }
        ("power", _, Some(exponent)) => Number::decimal_from(value.powf(exponent.as_f64())),
        ("round", _, None) => Number::decimal_from(value.round()),
        ("round", _, Some(Number::Integer(precision @ 0..))) => {
            // An f64 holds about 15 decimal places, so more changes nothing.
            let scale = 10f64.powi(i32::try_from(precision.min(15)).unwrap_or(15));
            Number::decimal_from((value * scale).round() / scale)
        }
        ("round", _, Some(_)) => {
            let message = "round precision must be an Integer >= 0".to_string();
            return Err(FunctionError::InvalidFunctionCall(message).into());
        }
        // log or power with an empty argument.
        _ => None,
    };

    Ok(number_result(&context, result))
}

/// Sized before it is built: a longer substitution grows the input by the difference for
/// each match.
fn replace(
    context: &Context<'_>,
    input: &str,
    pattern: &str,
    substitution: &str,
) -> Result<String, FHIRPathError> {
    if substitution.len() > pattern.len() {
        let growth = substitution.len() - pattern.len();
        let matches = input.matches(pattern).count();
        context.check_bytes(input.len().saturating_add(matches.saturating_mul(growth)))?;
    }
    Ok(input.replace(pattern, substitution))
}

/// An empty pattern would match between every character, so it leaves the input as is.
fn replace_matches(
    context: &Context<'_>,
    input: String,
    pattern: &str,
    substitution: &str,
) -> Result<String, FHIRPathError> {
    if pattern.is_empty() {
        return Ok(input);
    }
    let regex = compile_regex(pattern)?;
    // A group is never longer than its match, so a match expands to at most this many
    // times its length on top of the substitution's own.
    let references = substitution.matches('$').count();

    // Built match by match, as `Regex::replace_all` does, to size each expansion first.
    let mut replaced = String::new();
    let mut copied = 0;
    for captures in regex.captures_iter(&input) {
        let Some(matched) = captures.get(0) else {
            continue;
        };
        replaced.push_str(&input[copied..matched.start()]);
        let expansion = references
            .saturating_mul(matched.len())
            .saturating_add(substitution.len());
        context.check_bytes(replaced.len().saturating_add(expansion))?;
        captures.expand(substitution, &mut replaced);
        copied = matched.end();
    }
    replaced.push_str(&input[copied..]);
    Ok(replaced)
}

fn string_result<'a>(context: &Context<'a>, value: String) -> Result<Context<'a>, FHIRPathError> {
    Ok(context.new_context_from(vec![context.allocate_string(value)?]))
}

/// The size limits a pattern is compiled under, smallest first. The first one it fits
/// stands in for its compiled size, which `regex` does not report, and the last is the
/// `regex` default, so the patterns that compile are the ones that always did.
const REGEX_SIZE_LIMITS: [usize; 3] = [256 << 10, 2 << 20, 10 << 20];

/// Room for about 250 patterns that fit the smallest size limit, or 6 that need the largest.
const REGEX_CACHE_CAPACITY: usize = 64 << 20;

/// Compiled patterns, which come from expressions and are cached like their ASTs. A
/// pattern weighs its text plus the size limit it was compiled under.
static REGEX: LazyLock<WeightedCache<Arc<Regex>>> =
    LazyLock::new(|| WeightedCache::new(REGEX_CACHE_CAPACITY));

fn compile_regex(pattern: &str) -> Result<Arc<Regex>, FHIRPathError> {
    if let Some(regex) = REGEX.get(pattern) {
        return Ok(regex);
    }

    let (regex, size_limit) = build_regex(pattern)
        .map_err(|e| FunctionError::InvalidFunctionCall(format!("invalid regex: {e}")))?;
    let regex = Arc::new(regex);
    REGEX.insert(
        pattern,
        regex.clone(),
        pattern.len().saturating_add(size_limit),
    );
    Ok(regex)
}

/// Compiles `pattern` under the smallest of [`REGEX_SIZE_LIMITS`] it fits.
fn build_regex(pattern: &str) -> Result<(Regex, usize), regex::Error> {
    let mut too_big = regex::Error::CompiledTooBig(0);
    for size_limit in REGEX_SIZE_LIMITS {
        // The spec's 'single line' mode, where '.' also matches a newline.
        match RegexBuilder::new(pattern)
            .dot_matches_new_line(true)
            .size_limit(size_limit)
            .build()
        {
            Ok(regex) => return Ok((regex, size_limit)),
            Err(e @ regex::Error::CompiledTooBig(_)) => too_big = e,
            Err(e) => return Err(e),
        }
    }
    Err(too_big)
}

/// `full` anchors both ends; the group keeps alternations inside the anchors.
fn pattern_matches(input: &str, pattern: &str, full: bool) -> Result<bool, FHIRPathError> {
    let regex = if full {
        compile_regex(&format!(r"\A(?:{pattern})\z"))?
    } else {
        compile_regex(pattern)?
    };
    Ok(regex.is_match(input))
}

fn char_count(value: &str) -> Result<i64, FHIRPathError> {
    i64::try_from(value.chars().count())
        .map_err(|_| FHIRPathError::OperationError(OperationError::SizeOverflow))
}

fn trim(value: &str) -> String {
    value.trim_matches([' ', '\t', '\r', '\n']).to_owned()
}

/// <https://hl7.org/fhirpath/N1/#indexofsubstring-string-integer> through
/// <https://hl7.org/fhirpath/N1/#tochars-collection>: empty when the input or
/// a required argument is empty.
async fn evaluate_string_function<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    let name = function.name.0.as_str();
    let cardinality = match name {
        "length" | "toChars" | "trim" => Cardinality::Zero,
        "indexOf" | "matches" | "matchesFull" | "split" => Cardinality::One,
        "substring" => Cardinality::Custom(1, 2),
        _ => Cardinality::Custom(2, 2),
    };
    validate_arguments(&function.arguments, &cardinality)?;

    let empty = context.new_context_from(vec![]);
    let Some(input) = singleton(name, &context)? else {
        return Ok(empty);
    };
    let input = downcast_string(input)?;

    let mut arguments = Vec::with_capacity(function.arguments.len());
    for argument in &function.arguments {
        let argument = evaluate_expression(argument, context.clone(), config.clone()).await?;
        arguments.push(singleton(name, &argument)?);
    }
    let string_argument = |index: usize| -> Result<Option<String>, FHIRPathError> {
        Ok(arguments[index].map(downcast_string).transpose()?)
    };
    let integer_argument = |index: usize| -> Result<Option<i64>, FHIRPathError> {
        match arguments
            .get(index)
            .copied()
            .flatten()
            .map(Number::of)
            .transpose()?
        {
            Some(Number::Integer(value)) => Ok(Some(value)),
            None => Ok(None),
            Some(Number::Decimal(_)) => {
                let message = format!("{name} requires Integer arguments");
                Err(FunctionError::InvalidFunctionCall(message).into())
            }
        }
    };

    Ok(match name {
        "length" => number_result(&context, Some(Number::Integer(char_count(&input)?))),
        "trim" => string_result(&context, trim(&input))?,
        "toChars" => {
            let chars = input
                .chars()
                .map(|c| context.allocate_string(c.to_string()));
            context.new_context_from(chars.collect::<Result<_, _>>()?)
        }
        "split" => match string_argument(0)? {
            Some(separator) => split_result(&context, &input, &separator)?,
            None => empty,
        },
        "indexOf" => {
            let Some(substring) = string_argument(0)? else {
                return Ok(empty);
            };
            let index = match input.find(&substring) {
                Some(byte_index) => char_count(&input[..byte_index])?,
                None => -1,
            };
            number_result(&context, Some(Number::Integer(index)))
        }
        "substring" => {
            let Some(start) = integer_argument(0)? else {
                return Ok(empty);
            };
            let Ok(start) = usize::try_from(start) else {
                return Ok(empty);
            };
            if start >= input.chars().count() {
                return Ok(empty);
            }
            // An empty length is the same as none.
            let length = integer_argument(1)?
                .map_or(usize::MAX, |length| usize::try_from(length).unwrap_or(0));
            string_result(&context, input.chars().skip(start).take(length).collect())?
        }
        "replace" => {
            let (Some(pattern), Some(substitution)) = (string_argument(0)?, string_argument(1)?)
            else {
                return Ok(empty);
            };
            let replaced = replace(&context, &input, &pattern, &substitution)?;
            string_result(&context, replaced)?
        }
        "matches" | "matchesFull" => string_argument(0)?
            .map(|pattern| pattern_matches(&input, &pattern, name == "matchesFull"))
            .transpose()?
            .map_or(empty, |matched| boolean_result(&context, matched)),
        "replaceMatches" => {
            let (Some(pattern), Some(substitution)) = (string_argument(0)?, string_argument(1)?)
            else {
                return Ok(empty);
            };
            let replaced = replace_matches(&context, input, &pattern, &substitution)?;
            string_result(&context, replaced)?
        }
        _ => unreachable!(),
    })
}

/// <https://hl7.org/fhirpath/N1/#escapetarget--string--string>: empty when the
/// input or target is empty.
async fn evaluate_escape<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    let name = function.name.0.as_str();
    validate_arguments(&function.arguments, &Cardinality::One)?;
    let Some(input) = singleton(name, &context)? else {
        return Ok(context.new_context_from(vec![]));
    };
    let input = downcast_string(input)?;
    let target = evaluate_expression(&function.arguments[0], context.clone(), config).await?;
    let Some(target) = singleton(name, &target)? else {
        return Ok(context.new_context_from(vec![]));
    };
    let result = escape_target(name == "escape", &downcast_string(target)?, &input)?;
    string_result(&context, result)
}

/// Escapes or unescapes `input` for the `html` or `json` target.
fn escape_target(escape: bool, target: &str, input: &str) -> Result<String, FHIRPathError> {
    match (target, escape) {
        ("html", true) => Ok(escape_html(input)),
        ("html", false) => Ok(unescape_html(input)),
        ("json", true) => Ok(escape_json(input)),
        ("json", false) => Ok(unescape_json(input)),
        _ => {
            let message = format!("Unsupported escape target '{target}'");
            Err(FunctionError::InvalidFunctionCall(message).into())
        }
    }
}

fn escape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Replaces the entities `escape_html` produces; unknown entities stay as written.
fn unescape_html(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let decoded = rest.find(';').and_then(|end| {
            let c = match &rest[1..end] {
                "lt" => '<',
                "gt" => '>',
                "amp" => '&',
                "quot" => '"',
                "apos" | "#39" => '\'',
                _ => return None,
            };
            Some((c, end + 1))
        });
        if let Some((c, len)) = decoded {
            out.push(c);
            rest = &rest[len..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

fn escape_json(input: &str) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(input.len());
    for c in input.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if c < ' ' => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            _ => out.push(c),
        }
    }
    out
}

/// Reverses JSON escapes; an invalid escape stays as written.
fn unescape_json(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        let mut lookahead = chars.clone();
        let decoded = match lookahead.next() {
            Some('"') => Some('"'),
            Some('\\') => Some('\\'),
            Some('/') => Some('/'),
            Some('n') => Some('\n'),
            Some('r') => Some('\r'),
            Some('t') => Some('\t'),
            Some('b') => Some('\u{8}'),
            Some('f') => Some('\u{c}'),
            Some('u') => {
                let hex: String = lookahead.clone().take(4).collect();
                u32::from_str_radix(&hex, 16)
                    .ok()
                    .filter(|_| hex.len() == 4)
                    .and_then(char::from_u32)
                    .inspect(|_| {
                        lookahead.nth(3);
                    })
            }
            _ => None,
        };
        if let Some(d) = decoded {
            out.push(d);
            chars = lookahead;
        } else {
            out.push(c);
        }
    }
    out
}

/// Splits on `separator`, keeping empty pieces; an empty separator gives characters.
fn split_result<'a>(
    context: &Context<'a>,
    input: &str,
    separator: &str,
) -> Result<Context<'a>, FHIRPathError> {
    let allocate = |piece: &str| context.allocate_string(piece.to_string());
    let pieces = if separator.is_empty() {
        input
            .chars()
            .map(|c| allocate(c.encode_utf8(&mut [0; 4])))
            .collect::<Result<_, _>>()?
    } else {
        input
            .split(separator)
            .map(allocate)
            .collect::<Result<_, _>>()?
    };
    Ok(context.new_context_from(pieces))
}

/// The kinds of item the conversion functions accept.
enum Convertible<'v> {
    Boolean(bool),
    Number(Number),
    String(String),
    DateTime(String),
    Quantity(&'v Quantity),
}

impl<'v> Convertible<'v> {
    fn of(value: &'v dyn MetaValue) -> Result<Option<Self>, FHIRPathError> {
        let fhir_type = value.fhir_type();
        let convertible = if BOOLEAN_TYPES.contains(fhir_type) {
            Convertible::Boolean(downcast_bool(value)?)
        } else if NUMBER_TYPES.contains(fhir_type) {
            Convertible::Number(Number::of(value)?)
        } else if STRING_TYPES.contains(fhir_type) {
            Convertible::String(downcast_string(value)?)
        } else if let Some(datetime) = value.as_any().downcast_ref::<PartialDateTime>() {
            Convertible::DateTime(datetime.to_string())
        } else if DATE_TIME_TYPES.contains(fhir_type) {
            Convertible::DateTime(downcast_datetime(value)?)
        } else if let Some(quantity) = value.as_any().downcast_ref::<Quantity>() {
            Convertible::Quantity(quantity)
        } else {
            return Ok(None);
        };
        Ok(Some(convertible))
    }
}

/// <https://hl7.org/fhirpath/N1/#boolean-conversion-functions>
fn to_boolean(value: Convertible) -> Option<bool> {
    match value {
        Convertible::Boolean(value) => Some(value),
        Convertible::Number(number) => match number.as_f64() {
            1.0 => Some(true),
            0.0 => Some(false),
            _ => None,
        },
        Convertible::String(value) => {
            let is = |words: &[&str]| words.iter().any(|word| value.eq_ignore_ascii_case(word));
            if is(&["true", "t", "yes", "y", "1", "1.0"]) {
                Some(true)
            } else if is(&["false", "f", "no", "n", "0", "0.0"]) {
                Some(false)
            } else {
                None
            }
        }
        Convertible::DateTime(_) | Convertible::Quantity(_) => None,
    }
}

/// <https://hl7.org/fhirpath/N1/#integer-conversion-functions>
fn to_integer(value: Convertible) -> Option<i64> {
    match value {
        Convertible::Boolean(value) => Some(i64::from(value)),
        Convertible::Number(Number::Integer(value)) => Some(value),
        // Rust's parser accepts exactly (\+|-)?\d+, failing only on overflow.
        Convertible::String(value) => value.parse().ok(),
        _ => None,
    }
}

/// Whether `value` has the spec's Decimal format, (\+|-)?\d+(\.\d+)?.
fn is_decimal(value: &str) -> bool {
    let unsigned = value.strip_prefix(['+', '-']).unwrap_or(value);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, "0"));
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    digits(whole) && digits(fraction)
}

/// <https://hl7.org/fhirpath/N1/#decimal-conversion-functions>
fn to_decimal(value: Convertible) -> Option<f64> {
    match value {
        Convertible::Boolean(value) => Some(f64::from(u8::from(value))),
        Convertible::Number(number) => Some(number.as_f64()),
        Convertible::String(value) if is_decimal(&value) => value.parse().ok(),
        _ => None,
    }
}

/// <https://hl7.org/fhirpath/N1/#date-conversion-functions>: the date part of a
/// `Date`, `DateTime` or date-formatted `String`, keeping its precision.
fn to_date(value: Convertible) -> Option<Date> {
    let (Convertible::String(value) | Convertible::DateTime(value)) = value else {
        return None;
    };
    parse_any_datetime(&value)?;
    let date = value
        .split_once('T')
        .map_or(value.as_str(), |(date, _)| date);
    parse_date(date).ok()
}

/// <https://hl7.org/fhirpath/N1/#datetime-conversion-functions>: a `Date`,
/// `DateTime` or datetime-formatted `String`, keeping its precision.
fn to_date_time(value: Convertible) -> Option<AnyDateTime> {
    let (Convertible::String(value) | Convertible::DateTime(value)) = value else {
        return None;
    };
    parse_any_datetime(&value)
}

/// <https://hl7.org/fhirpath/N1/#time-conversion-functions>: a `Time` or
/// time-formatted `String`, keeping its precision.
fn to_time(value: Convertible) -> Option<Time> {
    let (Convertible::String(value) | Convertible::DateTime(value)) = value else {
        return None;
    };
    parse_partial_time(&value).ok()
}

/// A Decimal's String form, which keeps a fraction so it reads as a Decimal.
fn decimal_string(value: f64) -> String {
    let string = value.to_string();
    if string.contains('.') {
        string
    } else {
        string + ".0"
    }
}

/// <https://hl7.org/fhirpath/N1/#string-conversion-functions>
fn to_string(value: Convertible) -> Option<String> {
    match value {
        Convertible::Boolean(value) => Some(value.to_string()),
        Convertible::Number(Number::Integer(value)) => Some(value.to_string()),
        Convertible::Number(Number::Decimal(value)) => Some(decimal_string(value)),
        Convertible::String(value) | Convertible::DateTime(value) => Some(value),
        Convertible::Quantity(quantity) => {
            let value = quantity.value.as_ref()?.value?;
            let unit = quantity_unit(quantity);
            // Calendar keywords are bare, UCUM units are quoted.
            Some(if CALENDAR_UNITS.contains(&unit) {
                format!("{value} {unit}")
            } else {
                format!("{value} '{unit}'")
            })
        }
    }
}

/// The UCUM code when there is one, as `FHIRPath` quantities use UCUM units.
fn quantity_unit(quantity: &Quantity) -> &str {
    let code = quantity
        .code
        .as_ref()
        .and_then(|code| code.value.as_deref());
    let unit = quantity
        .unit
        .as_ref()
        .and_then(|unit| unit.value.as_deref());
    code.or(unit).unwrap_or("1")
}

const UCUM_SYSTEM: &str = "http://unitsofmeasure.org";

/// The spec's calendar duration keywords, which are not UCUM units.
const CALENDAR_UNITS: [&str; 16] = [
    "year",
    "years",
    "month",
    "months",
    "week",
    "weeks",
    "day",
    "days",
    "hour",
    "hours",
    "minute",
    "minutes",
    "second",
    "seconds",
    "millisecond",
    "milliseconds",
];

/// The spec's Quantity string format: a number then an optional quoted UCUM
/// unit or calendar duration keyword.
static QUANTITY_STRING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([+-]?\d+(?:\.\d+)?)\s*(?:'([^']+)'|([a-zA-Z]+))?$")
        .expect("quantity regex is valid")
});

fn new_quantity(value: f64, unit: &str) -> Quantity {
    let ucum = !CALENDAR_UNITS.contains(&unit);
    Quantity {
        value: Some(Box::new(FHIRDecimal {
            value: Some(value),
            ..Default::default()
        })),
        unit: Some(Box::new(unit.to_string().into())),
        system: ucum.then(|| Box::new(FHIRUri::from(UCUM_SYSTEM.to_string()))),
        code: Some(Box::new(FHIRCode::from(unit.to_string()))),
        ..Default::default()
    }
}

/// <https://hl7.org/fhirpath/N1/#toquantityunit-string-quantity>. Without a
/// UCUM engine, a `unit` is only satisfied by the item's own unit.
fn to_quantity(value: Convertible, unit: Option<&str>) -> Option<Quantity> {
    let quantity = match value {
        Convertible::Quantity(quantity) => {
            quantity.value.as_ref()?.value?;
            quantity.clone()
        }
        Convertible::Boolean(value) => new_quantity(f64::from(u8::from(value)), "1"),
        Convertible::Number(number) => new_quantity(number.as_f64(), "1"),
        Convertible::String(value) => {
            let captures = QUANTITY_STRING.captures(&value)?;
            let number = captures[1].parse().ok()?;
            let unit = match (captures.get(2), captures.get(3)) {
                (Some(quoted), _) => quoted.as_str(),
                // A bare word must be a calendar keyword.
                (None, Some(bare)) if CALENDAR_UNITS.contains(&bare.as_str()) => bare.as_str(),
                (None, Some(_)) => return None,
                (None, None) => "1",
            };
            new_quantity(number, unit)
        }
        Convertible::DateTime(_) => return None,
    };
    unit.is_none_or(|unit| unit == quantity_unit(&quantity))
        .then_some(quantity)
}

/// `toQuantity([unit])` and `convertsToQuantity([unit])`.
async fn evaluate_to_quantity<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Custom(0, 1))?;

    let name = function.name.0.as_str();
    let converts = name == "convertsToQuantity";
    let empty = context.new_context_from(vec![]);
    let Some(value) = singleton(name, &context)? else {
        return Ok(empty);
    };

    let mut unit = None;
    if let Some(argument) = function.arguments.first() {
        let argument = evaluate_expression(argument, context.clone(), config).await?;
        match singleton(name, &argument)? {
            Some(argument) => unit = Some(downcast_string(argument)?),
            None => return Ok(empty),
        }
    }

    let quantity = Convertible::of(value)?.and_then(|value| to_quantity(value, unit.as_deref()));
    Ok(match quantity {
        _ if converts => boolean_result(&context, quantity.is_some()),
        Some(quantity) => context.new_context_from(vec![context.allocate_literal(quantity)]),
        None => empty,
    })
}

/// `toX()` gives the converted item or empty, `convertsToX()` whether there is
/// one, per <https://hl7.org/fhirpath/N1/#conversion>.
fn evaluate_conversion<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let name = function.name.0.as_str();
    let Some(value) = singleton(name, context)? else {
        return Ok(context.new_context_from(vec![]));
    };
    let (converts, target) = match name.strip_prefix("convertsTo") {
        Some(target) => (true, target),
        None => (false, &name["to".len()..]),
    };

    let converted = match (Convertible::of(value)?, target) {
        (None, _) => None,
        (Some(value), "Boolean") => to_boolean(value).map(|value| boolean_result(context, value)),
        (Some(value), "Integer") => {
            to_integer(value).map(|value| number_result(context, Some(Number::Integer(value))))
        }
        (Some(value), "Decimal") => {
            to_decimal(value).map(|value| number_result(context, Some(Number::Decimal(value))))
        }
        (Some(value), "String") => to_string(value)
            .map(|value| string_result(context, value))
            .transpose()?,
        (Some(value), "Date") => to_date(value).map(|value| {
            context.new_context_from(vec![context.allocate_literal(FHIRDate {
                value: Some(value),
                ..Default::default()
            })])
        }),
        (Some(value), "DateTime") => {
            to_date_time(value).map(|value| datetime_result(context, value))
        }
        (Some(value), "Time") => to_time(value).map(|value| {
            context.new_context_from(vec![context.allocate_literal(FHIRTime {
                value: Some(value),
                ..Default::default()
            })])
        }),
        _ => unreachable!(),
    };

    if converts {
        Ok(boolean_result(context, converted.is_some()))
    } else {
        Ok(converted.unwrap_or_else(|| context.new_context_from(vec![])))
    }
}

/// `now`, `timeOfDay` and `today`, per
/// <https://hl7.org/fhirpath/N1/#current-date-and-time-functions>.
fn evaluate_current_time<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let now = context.now();
    let value = match function.name.0.as_str() {
        "now" => context.allocate_literal(FHIRDateTime {
            value: Some(DateTime::Iso8601(now)),
            ..Default::default()
        }),
        "timeOfDay" => context.allocate_literal(FHIRTime {
            value: Some(
                parse_time(&now.format("%H:%M:%S%.3f").to_string())
                    .map_err(|e| FHIRPathError::InternalError(format!("{e:?}")))?,
            ),
            ..Default::default()
        }),
        _ => context.allocate_literal(FHIRDate {
            value: Some(
                parse_date(&now.format("%Y-%m-%d").to_string())
                    .map_err(|e| FHIRPathError::InternalError(format!("{e:?}")))?,
            ),
            ..Default::default()
        }),
    };
    Ok(context.new_context_from(vec![value]))
}

/// <https://hl7.org/fhirpath/N1/#tracename-string-projection-expression-collection>:
/// logs at debug level and returns the input. The arguments are only evaluated
/// when that level is on.
async fn evaluate_trace<'a>(
    function: &FunctionInvocation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Custom(1, 2))?;

    if tracing::enabled!(tracing::Level::DEBUG) {
        let name = evaluate_expression(&function.arguments[0], context.clone(), config.clone());
        let name = singleton("trace", &name.await?)?.map(downcast_string);
        let name = name.transpose()?.unwrap_or_default();

        let traced = match function.arguments.get(1) {
            Some(projection) => evaluate_expression(projection, context.clone(), config).await?,
            None => context.clone(),
        };
        tracing::debug!(name, values = ?traced.values, "FHIRPath trace");
    }

    Ok(context)
}

/// `is` as an operator or function, per <https://hl7.org/fhirpath/N1/#is-type-specifier>:
/// empty for an empty input and an error for more than one item.
fn is_type<'a>(input: &Context<'a>, spec: &TypeSpecifier) -> Result<Context<'a>, FHIRPathError> {
    let value = singleton("is", input)?;
    Ok(optional_boolean_result(
        input,
        value.map(|value| check_type(value, spec)),
    ))
}

/// <https://hl7.org/fhirpath/N1/#istype-type-specifier>
fn evaluate_is_function<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::One)?;

    is_type(context, &derive_typename(&function.arguments[0])?)
}

fn expression_to_literal(expression: &Expression) -> Result<&Literal, FHIRPathError> {
    match expression {
        Expression::Singular(vec) if vec.len() == 1 => match &vec[0] {
            Term::Literal(lit) => Ok(lit),
            _ => Err(FHIRPathError::InternalError(
                "Expected a literal expression".to_string(),
            )),
        },
        _ => Err(FHIRPathError::InternalError(
            "Expected a singular expression".to_string(),
        )),
    }
}

/// The string functions that test their input against one string argument.
#[derive(Clone, Copy)]
enum StringMatch {
    StartsWith,
    EndsWith,
    Contains,
}

impl StringMatch {
    /// The function's name, as written in an expression.
    fn name(self) -> &'static str {
        match self {
            StringMatch::StartsWith => "startsWith",
            StringMatch::EndsWith => "endsWith",
            StringMatch::Contains => "contains",
        }
    }

    /// What the function calls its argument, for error messages.
    fn argument(self) -> &'static str {
        match self {
            StringMatch::StartsWith => "prefix",
            StringMatch::EndsWith => "suffix",
            StringMatch::Contains => "substring",
        }
    }

    fn matches(self, value: &str, argument: &str) -> bool {
        match self {
            StringMatch::StartsWith => value.starts_with(argument),
            StringMatch::EndsWith => value.ends_with(argument),
            StringMatch::Contains => value.contains(argument),
        }
    }
}

/// `startsWith`, `endsWith` and `contains`, per
/// <https://hl7.org/fhirpath/N1/#startswithprefix-string-boolean> and the two
/// that follow it: empty when the input is empty, an error when it has more
/// than one value.
fn evaluate_string_match<'a>(
    string_match: StringMatch,
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    let name = string_match.name();
    let argument = string_match.argument();

    if context.values.is_empty() {
        return Ok(context.new_context_from(vec![]));
    }

    if context.values.len() > 1 {
        return Err(FHIRPathError::InternalError(format!(
            "{name} function requires no more than one context value"
        )));
    }

    if function.arguments.is_empty() {
        return Ok(context.new_context_from(vec![]));
    }

    validate_arguments(&function.arguments, &Cardinality::Custom(1, 1))?;

    let literal = if let Some(arg) = function.arguments.first() {
        expression_to_literal(arg)?
    } else {
        return Err(FHIRPathError::InternalError(format!(
            "{name} function requires a {argument} argument"
        )));
    };

    let Literal::String(literal) = literal else {
        return Err(FHIRPathError::InternalError(format!(
            "{name} function requires a string {argument}"
        )));
    };

    let value_string = downcast_string(context.values[0])?;

    Ok(
        context.new_context_from(vec![context.allocate_literal(FHIRBoolean {
            value: Some(string_match.matches(&value_string, literal)),
            ..Default::default()
        })]),
    )
}

fn evaluate_get_reference_key<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Custom(0, 1))?;

    let type_to_filter_by = if let Some(resource_type) = function.arguments.first() {
        Some(derive_typename(resource_type)?)
    } else {
        None
    };

    let ids = context
        .iter()
        .filter_map(|value| {
            let reference = value.as_any().downcast_ref::<Reference>()?;

            let mut pieces = reference
                .reference
                .as_ref()
                .and_then(|r| r.value.as_ref())
                .map(|r| r.split('/'))?;

            let resource_type = pieces.next()?;
            let id = pieces.next()?;

            if let Some(type_to_filter_by) = &type_to_filter_by
                && !check_type_name(resource_type, type_to_filter_by)
            {
                return None;
            }

            Some(FHIRId {
                value: Some(id.to_string()),
                ..Default::default()
            })
        })
        .collect::<Vec<_>>();

    let mut next_context = Vec::with_capacity(ids.len());

    for id in ids {
        next_context.push(context.allocate_literal(id));
    }

    Ok(context.new_context_from(next_context))
}

fn evaluate_get_resource_key<'a>(
    function: &FunctionInvocation,
    context: &Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    validate_arguments(&function.arguments, &Cardinality::Zero)?;

    let Some(id) = config.and_then(|c| c.resource_id.clone()) else {
        return Err(FHIRPathError::InternalError(
            "getResourceKey function requires resource_id in config".to_string(),
        ));
    };

    let resource_key = FHIRId {
        value: Some(id),
        ..Default::default()
    };

    Ok(context.new_context_from(vec![context.allocate_literal(resource_key)]))
}

fn equal_check<'b>(left: &Context<'b>, right: &Context<'b>) -> Result<Option<bool>, FHIRPathError> {
    equality(left.values[0], right.values[0])
}

/// Equality as the collection functions use it: dates and times that cannot be compared are
/// unequal.
fn value_equal(left: &dyn MetaValue, right: &dyn MetaValue) -> Result<bool, FHIRPathError> {
    Ok(equality(left, right)?.unwrap_or(false))
}

/// A Quantity's unit as written: the code, else the unit text, `None` when
/// it has neither.
fn quantity_unit_text(quantity: &Quantity) -> Option<&str> {
    let code = quantity
        .code
        .as_ref()
        .and_then(|code| code.value.as_deref());
    let unit = quantity
        .unit
        .as_ref()
        .and_then(|unit| unit.value.as_deref());
    code.filter(|code| !code.is_empty())
        .or_else(|| unit.filter(|unit| !unit.is_empty()))
}

/// Both items as Quantities, `None` when either is another type.
fn as_quantities<'v>(
    left: &'v dyn MetaValue,
    right: &'v dyn MetaValue,
) -> Option<(&'v Quantity, &'v Quantity)> {
    Some((
        left.as_any().downcast_ref::<Quantity>()?,
        right.as_any().downcast_ref::<Quantity>()?,
    ))
}

/// How two Quantities order by value; `None` when they have different units
/// or no value. Units compare case-sensitively and are not converted.
fn quantity_order(left: &Quantity, right: &Quantity) -> Option<Ordering> {
    if quantity_unit_text(left) != quantity_unit_text(right) {
        return None;
    }
    let value = |quantity: &Quantity| quantity.value.as_ref().and_then(|value| value.value);
    value(left)
        .zip(value(right))
        .and_then(|(left, right)| left.partial_cmp(&right))
}

/// What `=` compares by value, whichever FHIR or System type holds it.
#[derive(Clone, Copy, PartialEq)]
enum Primitive {
    Number,
    String,
    Boolean,
}

impl Primitive {
    /// The kind of a `fhir_type`: the members of `NUMBER_TYPES`,
    /// `STRING_TYPES` and `BOOLEAN_TYPES`, matched instead of hashed.
    fn of(fhir_type: &str) -> Option<Self> {
        match fhir_type {
            "integer"
            | "decimal"
            | "positiveInt"
            | "unsignedInt"
            | "http://hl7.org/fhirpath/System.Decimal"
            | "http://hl7.org/fhirpath/System.Integer" => Some(Self::Number),
            "base64Binary"
            | "canonical"
            | "id"
            | "code"
            | "string"
            | "oid"
            | "uri"
            | "url"
            | "uuid"
            | "xhtml"
            | "http://hl7.org/fhirpath/System.String" => Some(Self::String),
            "boolean" | "http://hl7.org/fhirpath/System.Boolean" => Some(Self::Boolean),
            _ => None,
        }
    }
}

/// The text `downcast_string` copies, borrowed from the value. A primitive
/// without a value reads as the empty string.
fn string_text(value: &dyn MetaValue) -> Result<&str, FHIRPathError> {
    let text = match value.fhir_type() {
        "http://hl7.org/fhirpath/System.String" => value,
        _ => match value.get_field("value") {
            Some(text) => text,
            None => return Ok(""),
        },
    };
    text.as_any()
        .downcast_ref::<String>()
        .map(String::as_str)
        .ok_or_else(|| DowncastError::FailedDowncast(text.fhir_type().to_string()).into())
}

/// `=` on two items, `None` for dates and times that cannot be compared.
fn equality(left: &dyn MetaValue, right: &dyn MetaValue) -> Result<Option<bool>, FHIRPathError> {
    // An element equals itself. Other complex values are unequal until
    // member-wise equality is implemented.
    if std::ptr::addr_eq(left, right) && left.fhir_type() == right.fhir_type() {
        return Ok(Some(true));
    }

    // The kind both sides share, if they share one.
    let kind = Primitive::of(left.fhir_type())
        .filter(|kind| Primitive::of(right.fhir_type()) == Some(*kind));

    if kind == Some(Primitive::Number) {
        let left_value = downcast_number(left)?;
        let right_value = downcast_number(right)?;
        #[allow(clippy::float_cmp)]
        Ok(Some(left_value == right_value))
    } else if kind == Some(Primitive::String) {
        Ok(Some(string_text(left)? == string_text(right)?))
    } else if kind == Some(Primitive::Boolean) {
        let left_value = downcast_bool(left)?;
        let right_value = downcast_bool(right)?;
        // Suppress clippy warning because strict equality comparison for float values
        // is intentional and required by the FHIRPath specification.
        #[allow(clippy::float_cmp)]
        Ok(Some(left_value == right_value))
    } else if let Some(order) = temporal_order(left, right) {
        Ok(match order {
            TemporalOrder::Ordered(ordering) => Some(ordering.is_eq()),
            TemporalOrder::Unknown => None,
        })
    } else if let Some(order) = time_order(left, right) {
        Ok(match order {
            TemporalOrder::Ordered(ordering) => Some(ordering.is_eq()),
            TemporalOrder::Unknown => None,
        })
    } else if let Some((left, right)) = as_quantities(left, right) {
        Ok(quantity_order(left, right).map(Ordering::is_eq))
    } else {
        // https://hl7.org/fhirpath/N1/#conversion for implicit conversion rules todo.
        //
        // If types do not match return false.
        // Should consider implicit conversion rules here but for now
        // FPs like 'Patient.deceased.exists() and Patient.deceased != false' (deceased is either boolean or dateTime)
        // Should return false rather than error.
        Ok(Some(false))
    }
}

async fn evaluate_operation<'a>(
    operation: &Operation,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    match operation {
        Operation::Add(left, right) => evaluate_add(left, right, context, config).await,
        Operation::Subtraction(left, right) => {
            evaluate_subtraction(left, right, context, config).await
        }
        Operation::Multiplication(left, right) => {
            evaluate_multiplication(left, right, context, config).await
        }
        Operation::Division(left, right) => evaluate_division(left, right, context, config).await,
        Operation::Equal(left, right) => evaluate_equal(left, right, context, config).await,
        Operation::NotEqual(left, right) => evaluate_not_equal(left, right, context, config).await,
        Operation::And(left, right) => evaluate_and(left, right, context, config).await,
        Operation::Or(left, right) => evaluate_or(left, right, context, config).await,
        Operation::Union(left, right) => evaluate_union(left, right, context, config).await,
        Operation::Is(expr, ty) => evaluate_is(expr, ty, context, config).await,
        Operation::As(expr, ty) => evaluate_as(expr, ty, context, config).await,
        Operation::XOr(left, right) => evaluate_xor(left, right, context, config).await,

        Operation::Modulo(left, right) => {
            evaluate_truncated_division(left, right, context, config, true).await
        }
        Operation::Polarity(polarity, expression) => {
            evaluate_polarity(polarity, expression, context, config).await
        }
        Operation::DivisionTruncated(left, right) => {
            evaluate_truncated_division(left, right, context, config, false).await
        }
        Operation::Concatenate(left, right) => {
            evaluate_concatenate(left, right, context, config).await
        }
        Operation::LessThan(left, right) => evaluate_less_than(left, right, context, config).await,
        Operation::GreaterThan(left, right) => {
            evaluate_greater_than(left, right, context, config).await
        }
        Operation::LessThanEqual(left, right) => {
            evaluate_less_than_equal(left, right, context, config).await
        }
        Operation::GreaterThanEqual(left, right) => {
            evaluate_greater_than_equal(left, right, context, config).await
        }
        Operation::Equivalent(left, right) => {
            evaluate_equivalence(left, right, context, config, false).await
        }
        Operation::NotEquivalent(left, right) => {
            evaluate_equivalence(left, right, context, config, true).await
        }
        Operation::In(element, collection) | Operation::Contains(collection, element) => {
            evaluate_membership(element, collection, context, config).await
        }
        Operation::Implies(left, right) => evaluate_implies(left, right, context, config).await,
    }
}

/// A Date, `DateTime` or Time plus or minus a time-valued Quantity. `None`
/// when the operands are not such a pair; empty when the Quantity cannot
/// shift the value; an error for a unit that is not a fixed-length time unit.
fn temporal_arithmetic<'a>(
    left: &Context<'a>,
    right: &Context<'a>,
    subtract: bool,
) -> Result<Option<Context<'a>>, FHIRPathError> {
    let (Some(temporal), Some(quantity)) = (
        Temporal::of(left.values[0]),
        right.values[0].as_any().downcast_ref::<Quantity>(),
    ) else {
        return Ok(None);
    };
    let Some(amount) = quantity.value.as_ref().and_then(|value| value.value) else {
        return Ok(None);
    };
    let shifted = temporal
        .shift(amount, quantity_unit(quantity), subtract)
        .map_err(FHIRPathError::OperationError)?;
    Ok(Some(left.new_context_from(match shifted {
        Some(Shifted::Date(value)) => vec![left.allocate_literal(FHIRDate {
            value: Some(value),
            ..Default::default()
        })],
        Some(Shifted::DateTime(value)) => vec![left.allocate_literal(FHIRDateTime {
            value: Some(value),
            ..Default::default()
        })],
        Some(Shifted::PartialDateTime(value)) => vec![left.allocate_literal(value)],
        Some(Shifted::Time(value)) => vec![left.allocate_literal(FHIRTime {
            value: Some(value),
            ..Default::default()
        })],
        None => vec![],
    })))
}

async fn evaluate_add<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    operation_2(left, right, context, config, |left, right| {
        Box::pin(async move {
            if let Some(shifted) = temporal_arithmetic(&left, &right, false)? {
                Ok(shifted)
            } else if NUMBER_TYPES.contains(left.values[0].fhir_type())
                && NUMBER_TYPES.contains(right.values[0].fhir_type())
            {
                let sum = Number::of(left.values[0])?.combine(
                    Number::of(right.values[0])?,
                    i64::checked_add,
                    |l, r| l + r,
                );

                Ok(number_result(&left, sum))
            } else if STRING_TYPES.contains(left.values[0].fhir_type())
                && STRING_TYPES.contains(right.values[0].fhir_type())
            {
                let left_string = downcast_string(left.values[0])?;
                let right_string = downcast_string(right.values[0])?;

                string_result(&left, left_string + &right_string)
            } else {
                Err(FHIRPathError::OperationError(OperationError::TypeMismatch(
                    left.values[0].fhir_type(),
                    right.values[0].fhir_type(),
                )))
            }
        })
    })
    .await
}

async fn evaluate_numeric_binary<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    integer_op: fn(i64, i64) -> Option<i64>,
    decimal_op: fn(f64, f64) -> f64,
) -> Result<Context<'a>, FHIRPathError> {
    operation_2(left, right, context, config, move |left, right| {
        Box::pin(async move {
            let result = Number::of(left.values[0])?.combine(
                Number::of(right.values[0])?,
                integer_op,
                decimal_op,
            );

            Ok(number_result(&left, result))
        })
    })
    .await
}

/// Order of two numbers, strings (code point order), temporals or same-unit Quantities.
/// `None` when unordered (NaN, imprecise dates); errors on any other operand types.
fn order_values(l: &dyn MetaValue, r: &dyn MetaValue) -> Result<Option<Ordering>, FHIRPathError> {
    if let Some(order) = temporal_order(l, r).or_else(|| time_order(l, r)) {
        Ok(match order {
            TemporalOrder::Ordered(ordering) => Some(ordering),
            TemporalOrder::Unknown => None,
        })
    } else if let (Ok(l), Ok(r)) = (downcast_number(l), downcast_number(r)) {
        Ok(l.partial_cmp(&r))
    } else if let (Ok(l), Ok(r)) = (downcast_string(l), downcast_string(r)) {
        Ok(Some(l.cmp(&r)))
    } else if let Some((l, r)) = as_quantities(l, r) {
        Ok(quantity_order(l, r))
    } else {
        Err(FHIRPathError::OperationError(OperationError::InvalidType(
            l.fhir_type(),
            r.fhir_type(),
        )))
    }
}

/// Ordered comparison of two numbers, strings (code point order) or
/// same-unit Quantities.
/// Empty when unordered (NaN); errors on any other operand types.
async fn evaluate_ordered_comparison<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    accept: fn(Ordering) -> bool,
) -> Result<Context<'a>, FHIRPathError> {
    operation_2(left, right, context, config, move |left, right| {
        Box::pin(async move {
            let ordering = order_values(left.values[0], right.values[0])?;

            Ok(left.new_context_from(
                ordering
                    .map(|o| {
                        left.allocate_literal(FHIRBoolean {
                            value: Some(accept(o)),
                            ..Default::default()
                        })
                    })
                    .into_iter()
                    .collect(),
            ))
        })
    })
    .await
}

async fn evaluate_subtraction<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    operation_2(left, right, context, config, |left, right| {
        Box::pin(async move {
            if let Some(shifted) = temporal_arithmetic(&left, &right, true)? {
                return Ok(shifted);
            }
            let difference = Number::of(left.values[0])?.combine(
                Number::of(right.values[0])?,
                i64::checked_sub,
                |l, r| l - r,
            );

            Ok(number_result(&left, difference))
        })
    })
    .await
}

async fn evaluate_multiplication<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_numeric_binary(left, right, context, config, i64::checked_mul, |l, r| l * r).await
}

async fn evaluate_division<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    // `/` is always a Decimal; dividing by 0 is empty.
    operation_2(left, right, context, config, |left, right| {
        Box::pin(async move {
            let quotient =
                Number::of(left.values[0])?.as_f64() / Number::of(right.values[0])?.as_f64();

            Ok(number_result(&left, Number::decimal_from(quotient)))
        })
    })
    .await
}

async fn evaluate_less_than<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_ordered_comparison(left, right, context, config, Ordering::is_lt).await
}

async fn evaluate_less_than_equal<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_ordered_comparison(left, right, context, config, Ordering::is_le).await
}

async fn evaluate_greater_than<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_ordered_comparison(left, right, context, config, Ordering::is_gt).await
}

async fn evaluate_greater_than_equal<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_ordered_comparison(left, right, context, config, Ordering::is_ge).await
}

/// Three-valued logic: <https://hl7.org/fhirpath/N1/#boolean-logic>.
/// Both operands are always evaluated (no short-circuit semantics).
async fn evaluate_boolean_binary<'a>(
    name: &str,
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    op: fn(Option<bool>, Option<bool>) -> Option<bool>,
) -> Result<Context<'a>, FHIRPathError> {
    let left = evaluate_expression(left, context.clone(), config.clone()).await?;
    let left = singleton_boolean(name, &left)?;
    let right = evaluate_expression(right, context.clone(), config).await?;
    let right = singleton_boolean(name, &right)?;

    Ok(optional_boolean_result(&context, op(left, right)))
}

/// <https://hl7.org/fhirpath/N1/#and>
async fn evaluate_and<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_boolean_binary("and", left, right, context, config, |l, r| match (l, r) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    })
    .await
}

/// <https://hl7.org/fhirpath/N1/#or>
async fn evaluate_or<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_boolean_binary("or", left, right, context, config, |l, r| match (l, r) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    })
    .await
}

/// <https://hl7.org/fhirpath/N1/#xor>
async fn evaluate_xor<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_boolean_binary("xor", left, right, context, config, |l, r| Some(l? ^ r?)).await
}

/// <https://hl7.org/fhirpath/N1/#equals>. Collections are equal when they have the same length
/// and each pair, in order, is equal. `None` when a pair cannot be compared.
fn collection_equal<'b>(
    left: &Context<'b>,
    right: &Context<'b>,
) -> Result<Option<bool>, FHIRPathError> {
    if left.values.len() != right.values.len() {
        return Ok(Some(false));
    }
    for (l, r) in left.values.iter().zip(&right.values) {
        match equality(*l, *r)? {
            Some(true) => {}
            other => return Ok(other),
        }
    }
    Ok(Some(true))
}

async fn evaluate_equality<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    negate: bool,
) -> Result<Context<'a>, FHIRPathError> {
    operation_n(left, right, context, config, |left, right| {
        // An empty side gives an empty result.
        if left.values.is_empty() || right.values.is_empty() {
            return Ok(left.new_context_from(vec![]));
        }

        let result = if left.values.len() == 1 && right.values.len() == 1 {
            equal_check(&left, &right)?
        } else {
            collection_equal(&left, &right)?
        };

        // Dates and times of different precisions cannot be compared: the result is empty.
        Ok(match result {
            Some(result) => boolean_result(&left, result != negate),
            None => left.new_context_from(vec![]),
        })
    })
    .await
}

async fn evaluate_equal<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_equality(left, right, context, config, false).await
}

async fn evaluate_not_equal<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_equality(left, right, context, config, true).await
}

/// A string's words in lower case: what `~` compares of it.
fn equivalence_text(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// Strings are equivalent ignoring case and whitespace differences; other
/// types follow `=`.
fn value_equivalent(left: &dyn MetaValue, right: &dyn MetaValue) -> Result<bool, FHIRPathError> {
    if STRING_TYPES.contains(left.fhir_type()) && STRING_TYPES.contains(right.fhir_type()) {
        Ok(equivalence_text(string_text(left)?) == equivalence_text(string_text(right)?))
    } else if let Some(equivalent) = time_equivalent(left, right) {
        Ok(equivalent)
    } else {
        value_equal(left, right)
    }
}

/// Whether each item of `left` pairs with an item of `right` it is equivalent to that no
/// earlier item took, each taking the first there is: `left` and `right` have as many items.
fn equivalent_collections(
    left: &[&dyn MetaValue],
    right: &[&dyn MetaValue],
) -> Result<bool, FHIRPathError> {
    // In the same order, each item takes the one at its own place.
    let mut same = 0;
    while same < left.len() && value_equivalent(left[same], right[same])? {
        same += 1;
    }
    let (left, right) = (&left[same..], &right[same..]);

    let mut taken = vec![false; right.len()];
    if left.len() < KEYED_FROM {
        'left: for item in left {
            for (index, candidate) in right.iter().enumerate() {
                if !taken[index] && value_equivalent(*item, *candidate)? {
                    taken[index] = true;
                    continue 'left;
                }
            }
            return Ok(false);
        }
        return Ok(true);
    }

    // The items of `right` with each key, in order.
    let mut keyed: HashMap<EqualityKey<'_>, VecDeque<usize>> = HashMap::new();
    for (index, item) in right.iter().enumerate() {
        let (key, other) = EqualityKey::of(*item, true)?;
        keyed.entry(key).or_default().push_back(index);
        if let Some(other) = other {
            keyed.entry(other).or_default().push_back(index);
        }
    }
    for item in left {
        let (key, other) = EqualityKey::of(*item, true)?;
        let mut first = None;
        for key in std::iter::once(key).chain(other) {
            let Some(indexes) = keyed.get_mut(&key) else {
                continue;
            };
            while indexes.front().is_some_and(|index| taken[*index]) {
                indexes.pop_front();
            }
            first = first.into_iter().chain(indexes.front().copied()).min();
        }
        let Some(index) = first else {
            return Ok(false);
        };
        taken[index] = true;
    }
    Ok(true)
}

/// <https://hl7.org/fhirpath/N1/#equivalent> and
/// <https://hl7.org/fhirpath/N1/#not-equivalent>. Order is ignored.
async fn evaluate_equivalence<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    negate: bool,
) -> Result<Context<'a>, FHIRPathError> {
    operation_n(left, right, context, config, |left, right| {
        let equivalent = left.values.len() == right.values.len()
            && equivalent_collections(&left.values, &right.values)?;
        Ok(boolean_result(&left, equivalent != negate))
    })
    .await
}

async fn evaluate_union<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    // <https://hl7.org/fhirpath/N1/#union-collections> removes duplicates.
    operation_n(left, right, context, config, |left, right| {
        let union = distinct_values(left.values.iter().chain(right.values.iter()).copied())?;

        Ok(left.new_context_from(union))
    })
    .await
}

/// <https://hl7.org/fhirpath/N1/#div> and <https://hl7.org/fhirpath/N1/#mod>:
/// empty when dividing by 0.
async fn evaluate_truncated_division<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    remainder: bool,
) -> Result<Context<'a>, FHIRPathError> {
    operation_2(left, right, context, config, move |left, right| {
        Box::pin(async move {
            let result = match (Number::of(left.values[0])?, Number::of(right.values[0])?) {
                (Number::Integer(dividend), Number::Integer(divisor)) => {
                    let result = if remainder {
                        dividend.checked_rem(divisor)
                    } else {
                        dividend.checked_div(divisor)
                    };
                    result.map(Number::Integer)
                }
                // Dividing by 0.0 gives NaN or infinity, which decimal_from turns into empty.
                (dividend, divisor) => {
                    let (dividend, divisor) = (dividend.as_f64(), divisor.as_f64());
                    Number::decimal_from(if remainder {
                        dividend % divisor
                    } else {
                        (dividend / divisor).trunc()
                    })
                }
            };

            Ok(number_result(&left, result))
        })
    })
    .await
}

/// Unary `+` and `-`, per <https://hl7.org/fhirpath/N1/#operator-precedence>.
async fn evaluate_polarity<'a>(
    polarity: &Polarity,
    expression: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    let operand = evaluate_expression(expression, context, config).await?;
    let Some(value) = singleton("polarity", &operand)? else {
        return Ok(operand);
    };

    if let Some(quantity) = value.as_any().downcast_ref::<Quantity>() {
        return Ok(match polarity {
            Polarity::Positive => operand,
            Polarity::Negative => {
                let mut quantity = quantity.clone();
                if let Some(value) = quantity.value.as_mut() {
                    value.value = value.value.map(|value| -value);
                }
                operand.new_context_from(vec![operand.allocate_literal(quantity)])
            }
        });
    }

    let result = match (polarity, Number::of(value)?) {
        (Polarity::Positive, number) => Some(number),
        (Polarity::Negative, Number::Integer(value)) => value.checked_neg().map(Number::Integer),
        (Polarity::Negative, Number::Decimal(value)) => Some(Number::Decimal(-value)),
    };

    Ok(number_result(&operand, result))
}

/// <https://hl7.org/fhirpath/N1/#string-concatenation>: an empty operand
/// counts as `''`.
async fn evaluate_concatenate<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    operation_n(left, right, context, config, |left, right| {
        let mut concatenated = String::new();
        for operand in [&left, &right] {
            if let Some(value) = singleton("&", operand)? {
                concatenated.push_str(&downcast_string(value)?);
            }
        }

        string_result(&left, concatenated)
    })
    .await
}

/// `in` and `contains`, per <https://hl7.org/fhirpath/N1/#membership>: empty
/// for an empty element, false for an empty collection.
async fn evaluate_membership<'a>(
    element: &Expression,
    collection: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    operation_n(
        element,
        collection,
        context,
        config,
        |element, collection| {
            let Some(value) = singleton("membership", &element)? else {
                return Ok(element);
            };

            let contained = contains_value(&collection.values, value)?;
            Ok(boolean_result(&element, contained))
        },
    )
    .await
}

/// <https://hl7.org/fhirpath/N1/#implies>
async fn evaluate_implies<'a>(
    left: &Expression,
    right: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    let left = evaluate_expression(left, context.clone(), config.clone()).await?;
    let left = singleton_boolean("implies", &left)?;

    // A false left operand makes the right one irrelevant.
    if left == Some(false) {
        return Ok(boolean_result(&context, true));
    }

    let right = evaluate_expression(right, context.clone(), config).await?;
    let right = singleton_boolean("implies", &right)?;

    let result = match (left, right) {
        (Some(_), right) => right,
        (None, Some(true)) => Some(true),
        (None, _) => None,
    };

    Ok(optional_boolean_result(&context, result))
}

async fn evaluate_type_operation<'a>(
    expression: &Expression,
    type_name: &QualifiedIdentifier,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
    return_context: bool,
) -> Result<Context<'a>, FHIRPathError> {
    let left = evaluate_expression(expression, context, config).await?;

    let Some(type_name) = TypeSpecifier::new(&type_name.0, |id| Some(id.0.as_str())) else {
        return Ok(left.new_context_from(vec![]));
    };

    if return_context {
        // <https://hl7.org/fhirpath/N1/#as-type-specifier>
        let value = singleton("as", &left)?.filter(|value| check_type(*value, &type_name));
        Ok(left.new_context_from(value.into_iter().collect()))
    } else {
        is_type(&left, &type_name)
    }
}

async fn evaluate_is<'a>(
    expression: &Expression,
    type_name: &QualifiedIdentifier,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_type_operation(expression, type_name, context, config, false).await
}

async fn evaluate_as<'a>(
    expression: &Expression,
    type_name: &QualifiedIdentifier,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    evaluate_type_operation(expression, type_name, context, config, true).await
}

async fn evaluate_expression<'a>(
    ast: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Result<Context<'a>, FHIRPathError> {
    context.check_bytes(0)?;
    match ast {
        Expression::Singular(terms) if terms.iter().all(is_plain) => evaluate_plain(terms, context),
        _ => evaluate_boxed(ast, context, config).await,
    }
}

/// An expression that can await, in the box the recursion goes through.
fn evaluate_boxed<'a>(
    ast: &Expression,
    context: Context<'a>,
    config: Option<Arc<Config<'a>>>,
) -> Pin<Box<impl Future<Output = Result<Context<'a>, FHIRPathError>>>> {
    Box::pin(async move {
        match ast {
            Expression::Operation(operation) => {
                evaluate_operation(operation, context, config).await
            }
            Expression::Singular(singular_ast) => {
                evaluate_singular(singular_ast, context, config).await
            }
        }
    })
}

#[derive(Debug)]
pub enum ResolvedValue {
    Box(Box<dyn MetaValue>),
    Arc(Arc<dyn MetaValue>),
}

impl ResolvedValue {
    #[must_use]
    pub fn as_meta_value(&self) -> &dyn MetaValue {
        match self {
            ResolvedValue::Box(b) => &**b,
            ResolvedValue::Arc(a) => &**a,
        }
    }
}

/// Most memory the values one evaluation creates and the collections its terms give may
/// take, in bytes. An expression can create far more than it is given: a string function's
/// result can be many times its input (`'a'.replace('a', 'aaaaaaaaaa')`) and be the input of
/// the next call, a collection can hold an item many times over (`$this.combine($this)`),
/// and nested iterations multiply what they evaluate. Evaluation fails past this.
const VALUE_BYTE_LIMIT: usize = 16 * 1024 * 1024;

/// Refuses an evaluation whose values and collections exceed [`VALUE_BYTE_LIMIT`].
fn values_too_costly() -> FHIRPathError {
    FHIRPathError::TooCostly(format!(
        "the values and collections an evaluation creates may take at most {VALUE_BYTE_LIMIT} bytes"
    ))
}

/// What the contexts of one evaluation share.
struct Evaluation {
    allocator: Mutex<allocators::bumpalo::Allocator>,
    // The memory the values created and the collections given so far take, in bytes.
    // Outside the lock, as every expression evaluated reads it.
    bytes: AtomicUsize,
}

impl Evaluation {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            allocator: Mutex::new(allocators::bumpalo::Allocator::new()),
            bytes: AtomicUsize::new(0),
        })
    }
}

pub struct Context<'a> {
    evaluation: Arc<Evaluation>,
    values: Vec<&'a dyn MetaValue>,
    // Position of the current item in an iteration function, backing `$index`.
    index: Option<usize>,
}

pub type ResolvedValueFuture = Pin<Box<dyn Future<Output = Option<ResolvedValue>> + Send>>;
pub type ResolveValueCallback = Box<dyn Fn(String) -> ResolvedValueFuture + Send + Sync>;

pub enum ExternalConstantResolver<'a> {
    Function(ResolveValueCallback),
    Variable(Arc<HashMap<String, &'a dyn MetaValue>>),
}

#[derive(Default)]
pub struct Config<'a> {
    // Used to resolve resource_id in getResourceKey for sql-on-fhir.
    resource_id: Option<String>,
    variable_resolver: Option<ExternalConstantResolver<'a>>,
    // Backs memberOf, subsumes, subsumedBy, conformsTo and resolve.
    services: Option<Arc<dyn FHIRServices>>,
}

impl<'a> Config<'a> {
    #[must_use]
    pub fn builder() -> Self {
        Config::default()
    }

    #[must_use]
    pub fn with_variable_resolver(mut self, resolver: ExternalConstantResolver<'a>) -> Self {
        self.variable_resolver = Some(resolver);
        self
    }

    #[must_use]
    pub fn with_services(mut self, services: Arc<dyn FHIRServices>) -> Self {
        self.services = Some(services);
        self
    }

    #[must_use]
    pub fn with_resource_id(mut self, resource_id: String) -> Self {
        self.resource_id = Some(resource_id);
        self
    }
}

/// Variables FHIR defines for every evaluation, resolved before the caller's resolver.
#[must_use]
pub fn fhir_environment_variable(name: &str) -> Option<String> {
    match name {
        "sct" => Some("http://snomed.info/sct".to_string()),
        "loinc" => Some("http://loinc.org".to_string()),
        "ucum" => Some("http://unitsofmeasure.org".to_string()),
        _ => name
            .strip_prefix("vs-")
            .map(|n| format!("http://hl7.org/fhir/ValueSet/{n}"))
            .or_else(|| {
                name.strip_prefix("ext-")
                    .map(|n| format!("http://hl7.org/fhir/StructureDefinition/{n}"))
            }),
    }
}

async fn resolve_external_constant<'a>(
    name: &str,
    resolver: Option<&ExternalConstantResolver<'a>>,
    context: Context<'a>,
) -> Result<Context<'a>, FHIRPathError> {
    if let Some(value) = fhir_environment_variable(name) {
        return string_result(&context, value);
    }

    let external_constant = match resolver {
        Some(ExternalConstantResolver::Function(func)) => {
            let result = func(name.to_string()).await;

            result.map(|result| context.allocate(result))
        }
        // A name missing from a fixed set of variables is an error, not empty.
        Some(ExternalConstantResolver::Variable(map)) => Some(
            map.get(name)
                .copied()
                .ok_or_else(|| FHIRPathError::UndefinedConstant(name.to_string()))?,
        ),
        None => None,
    };

    // A constant holding a list is that collection, not one item of it.
    if let Some(result) = external_constant {
        return Ok(context.new_context_from(result.flatten()));
    }
    Ok(context.new_context_from(vec![]))
}

impl<'a> IntoIterator for &'a Context<'_> {
    type Item = &'a dyn haste_reflect::MetaValue;

    type IntoIter = std::boxed::Box<
        dyn std::iter::Iterator<Item = &'a (dyn haste_reflect::MetaValue + 'static)> + 'a,
    >;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> Context<'a> {
    /// The context a new evaluation starts from.
    fn new(values: Vec<&'a dyn MetaValue>) -> Self {
        Self {
            evaluation: Evaluation::new(),
            values,
            index: None,
        }
    }
    fn new_context_from(&self, values: Vec<&'a dyn MetaValue>) -> Self {
        Self {
            evaluation: self.evaluation.clone(),
            values,
            index: self.index,
        }
    }
    fn allocator(&self) -> MutexGuard<'_, allocators::bumpalo::Allocator> {
        self.evaluation
            .allocator
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
    /// A singleton context for one item of an iteration function, binding `$index`.
    fn new_item_context(&self, value: &'a dyn MetaValue, index: usize) -> Self {
        Self {
            index: Some(index),
            ..self.new_context_from(vec![value])
        }
    }
    fn allocate(&self, value: ResolvedValue) -> &'a dyn MetaValue {
        self.allocator().allocate_resolved(value)
    }

    fn now(&self) -> chrono::DateTime<chrono::Utc> {
        self.allocator().now()
    }

    /// Counts items `repeat()` produced, failing once the evaluation's total passes
    /// [`REPEAT_ITEM_LIMIT`].
    fn count_repeat_items(&self, count: usize) -> Result<(), FHIRPathError> {
        let total = self.allocator().add_repeat_items(count);
        if total > REPEAT_ITEM_LIMIT {
            return Err(FunctionError::InvalidFunctionCall(format!(
                "repeat() produced more than {REPEAT_ITEM_LIMIT} items"
            ))
            .into());
        }
        Ok(())
    }

    /// Fails if `more` bytes would take the evaluation's values past [`VALUE_BYTE_LIMIT`].
    /// Asked before every expression is evaluated, and with the size of a result that can
    /// be many times its input before it is built.
    fn check_bytes(&self, more: usize) -> Result<(), FHIRPathError> {
        let bytes = self.evaluation.bytes.load(AtomicOrdering::Relaxed);
        if bytes.saturating_add(more) > VALUE_BYTE_LIMIT {
            return Err(values_too_costly());
        }
        Ok(())
    }

    /// Counts the collection a term gave as the memory of its items, and as that of one item
    /// when it has none, so that every term evaluated counts. Fails if it takes the
    /// evaluation past [`VALUE_BYTE_LIMIT`]. A collection is counted for good, as the values
    /// are: the limit bounds what an evaluation does, not only what it holds at once.
    fn count_collection(&self) -> Result<(), FHIRPathError> {
        let bytes = size_of_val(self.values.as_slice()).max(size_of::<&dyn MetaValue>());
        self.check_bytes(bytes)?;
        self.evaluation
            .bytes
            .fetch_add(bytes, AtomicOrdering::Relaxed);
        Ok(())
    }

    /// What `items` adds for each of `values`, in their order. A value can give many items
    /// and be in `values` many times, so the result is checked against [`VALUE_BYTE_LIMIT`]
    /// as it grows, not once it is built.
    fn items_of(
        &self,
        values: &[&'a dyn MetaValue],
        items: impl Fn(&'a dyn MetaValue, &mut Vec<&'a dyn MetaValue>),
    ) -> Result<Vec<&'a dyn MetaValue>, FHIRPathError> {
        let mut all = Vec::new();
        for value in values {
            items(*value, &mut all);
            self.check_bytes(size_of_val(all.as_slice()))?;
        }
        Ok(all)
    }

    /// Allocates a string the evaluation created, unless it takes the evaluation's values
    /// past [`VALUE_BYTE_LIMIT`].
    fn allocate_string(&self, value: String) -> Result<&'a dyn MetaValue, FHIRPathError> {
        self.check_bytes(value.len())?;
        self.evaluation
            .bytes
            .fetch_add(value.len(), AtomicOrdering::Relaxed);
        Ok(self.allocate_literal(FHIRString {
            value: Some(value),
            ..Default::default()
        }))
    }

    /// Allocates a value the evaluation created, counting the memory of its type. Past
    /// [`VALUE_BYTE_LIMIT`] the next expression evaluated fails.
    fn allocate_literal<T: MetaValue>(&self, value: T) -> &'a dyn MetaValue {
        self.evaluation
            .bytes
            .fetch_add(size_of::<T>(), AtomicOrdering::Relaxed);
        self.allocator().allocate_literal(value)
    }

    /// The values, which live as long as `'a` rather than this borrow.
    #[must_use]
    pub fn values(&self) -> &[&'a dyn MetaValue] {
        &self.values
    }

    #[must_use]
    pub fn iter(&'a self) -> Box<dyn Iterator<Item = &'a dyn MetaValue> + 'a> {
        Box::new(self.values.iter().copied())
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

impl Clone for Context<'_> {
    fn clone(&self) -> Self {
        Self {
            evaluation: self.evaluation.clone(),
            values: self.values.clone(),
            index: self.index,
        }
    }
}

pub struct FPEngine {}

/// Room for the text of the cached expressions. An expression weighs its length plus
/// [`AST_ENTRY_OVERHEAD`]; its AST is a multiple of that, about 40 times for the densest text.
const AST_CACHE_CAPACITY: usize = 4 << 20;

/// Bounds the number of short expressions, which cost more than their text.
const AST_ENTRY_OVERHEAD: usize = 256;

static AST: LazyLock<WeightedCache<Arc<Expression>>> =
    LazyLock::new(|| WeightedCache::new(AST_CACHE_CAPACITY));

fn get_ast(path: &str) -> Result<Arc<Expression>, FHIRPathError> {
    if let Some(expression_ast) = AST.get(path) {
        return Ok(expression_ast);
    }

    let expression_ast = Arc::new(parser::parse(path)?);
    AST.insert(
        path,
        expression_ast.clone(),
        path.len().saturating_add(AST_ENTRY_OVERHEAD),
    );

    Ok(expression_ast)
}

impl Default for FPEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl FPEngine {
    #[must_use]
    pub fn new() -> Self {
        Self {}
    }

    /// Evaluate a `FHIRPath` expression against a context.
    /// The context is a vector of references to `MetaValue` objects.
    /// The path is a `FHIRPath` expression.
    /// The result is a vector of references to `MetaValue` objects.
    ///
    /// # Errors
    ///
    /// Returns a [`FHIRPathError`] if the expression parsing fails (bad AST)
    /// or if the evaluation engine encounters an error during execution.
    pub async fn evaluate<'a, 'b>(
        &self,
        path: &str,
        values: Vec<&'a dyn MetaValue>,
    ) -> Result<Context<'b>, FHIRPathError>
    where
        'a: 'b,
    {
        let ast = get_ast(path)?;

        let context = Context::new(values);

        let result = evaluate_expression(&ast, context, None).await?;
        Ok(result)
    }

    /// Evaluate a `FHIRPath` expression against a context.
    /// The context is a vector of references to `MetaValue` objects.
    /// The path is a `FHIRPath` expression.
    /// The result is a vector of references to `MetaValue` objects.
    ///
    /// # Errors
    ///
    /// Returns a [`FHIRPathError`] if the expression parsing fails (bad AST)
    /// or if the evaluation engine encounters an error during execution.
    pub async fn evaluate_with_config<'a, 'b>(
        &self,
        path: &str,
        values: Vec<&'a dyn MetaValue>,
        config: Arc<Config<'b>>,
    ) -> Result<Context<'b>, FHIRPathError>
    where
        'a: 'b,
    {
        let ast = get_ast(path)?;

        let context = Context::new(values);

        let result = evaluate_expression(&ast, context, Some(config)).await?;

        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use haste_fhir_model::r4::generated::resources as r4;
    use haste_fhir_model::{
        datetime::DateTime,
        r4::generated::resources::{Bundle, Group, GroupMember, Patient, SearchParameter},
        shared::generated::resources::{PatientDeceasedTypeChoice, PatientLink},
        types::{
            Extension, ExtensionValueTypeChoice, FHIRDateTime, FHIRString, FHIRUri, HumanName,
            Identifier, Reference,
        },
    };

    use haste_reflect_derive::Reflect;

    #[derive(Reflect, Debug)]
    #[fhir_type = "BackboneElement"]
    struct C {
        c: String,
    }

    #[derive(Reflect, Debug)]
    #[fhir_type = "BackboneElement"]
    struct B {
        b: Vec<C>,
    }

    #[derive(Reflect, Debug)]
    #[fhir_type = "BackboneElement"]
    struct A {
        a: Vec<B>,
    }

    fn load_search_parameters() -> Vec<SearchParameter> {
        let json = include_str!(
            "../../../../artifacts/r4/hl7-core/definitions/hl7/search-parameters.min.json"
        );
        let bundle = serde_json::from_str::<Bundle>(json).unwrap();

        bundle
            .entry
            .unwrap_or_default()
            .into_iter()
            .filter_map(|e| e.resource)
            .filter_map(|e| match *e {
                r4::Resource::SearchParameter(sp) => Some(sp),
                _ => None,
            })
            .collect()
    }

    #[tokio::test]
    async fn filter_typechoice_test() {
        let patient = Patient {
            id: Some("patient-id".to_string()),
            deceased: Some(PatientDeceasedTypeChoice::Boolean(Box::new(FHIRBoolean {
                value: Some(true),
                ..Default::default()
            }))),
            ..Default::default()
        };

        let engine = FPEngine::new();
        let result = engine
            .evaluate("(Patient.deceased.ofType(dateTime))", vec![&patient])
            .await
            .unwrap();

        assert_eq!(result.values.len(), 0);

        let result = engine
            .evaluate("(Patient.deceased.ofType(boolean))", vec![&patient])
            .await
            .unwrap();

        let value = result.values[0];
        let boolean_value: &FHIRBoolean = value
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .expect("Failed to downcast to FHIRBoolean");

        assert_eq!(boolean_value.value, Some(true));

        let patient = Patient {
            id: Some("patient-id".to_string()),
            deceased: Some(PatientDeceasedTypeChoice::DateTime(Box::new(
                FHIRDateTime {
                    value: Some(DateTime::Year(1980)),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        };

        let result = engine
            .evaluate("(Patient.deceased.ofType(boolean))", vec![&patient])
            .await
            .unwrap();

        assert_eq!(result.values.len(), 0);

        let result = engine
            .evaluate("(Patient.deceased.ofType(dateTime))", vec![&patient])
            .await
            .unwrap();

        assert_eq!(result.values.len(), 1);

        let value = result.values[0];
        let datetime_value: &FHIRDateTime = value
            .as_any()
            .downcast_ref::<FHIRDateTime>()
            .expect("Failed to downcast to FHIRDateTime");

        assert_eq!(datetime_value.value, Some(DateTime::Year(1980)));
    }

    #[tokio::test]
    async fn test_current_date_and_time() {
        let engine = FPEngine::new();
        let result = engine
            .evaluate(
                "now().toString().substring(0, 10) = today().toString() \
                 and now().toString().substring(11, 8) = timeOfDay().toString().substring(0, 8) \
                 and today().toString() = today().toString()",
                vec![],
            )
            .await
            .unwrap();
        assert_eq!(result.values.len(), 1);
        assert!(downcast_bool(result.values[0]).unwrap());

        for name in ["now", "today", "timeOfDay"] {
            assert!(
                engine
                    .evaluate(&format!("{name}(1)"), vec![])
                    .await
                    .is_err()
            );
        }
    }

    #[tokio::test]
    async fn test_variable_resolution() {
        let engine = FPEngine::new();
        let patient = Patient {
            id: Some("my-patient".to_string()),
            ..Default::default()
        };
        let config = Arc::new(
            Config::builder().with_variable_resolver(ExternalConstantResolver::Variable(Arc::new(
                vec![("patient".to_string(), &patient as &dyn MetaValue)]
                    .into_iter()
                    .collect(),
            ))),
        );

        let result = engine
            .evaluate_with_config("%patient", vec![], config.clone())
            .await
            .unwrap();

        assert_eq!(result.values.len(), 1);
        let p = result.values[0].as_any().downcast_ref::<Patient>().unwrap();

        assert_eq!(p.id, patient.id);

        let result_failed = engine.evaluate_with_config("%nobody", vec![], config).await;

        assert!(matches!(
            result_failed,
            Err(FHIRPathError::UndefinedConstant(name)) if name == "nobody"
        ));
    }

    #[tokio::test]
    async fn a_list_variable_is_a_collection() {
        let engine = FPEngine::new();
        let patients = vec![
            Patient {
                id: Some("a".to_string()),
                ..Default::default()
            },
            Patient {
                id: Some("b".to_string()),
                ..Default::default()
            },
        ];
        let empty: Vec<Patient> = vec![];
        let config = Arc::new(
            Config::builder().with_variable_resolver(ExternalConstantResolver::Variable(Arc::new(
                vec![
                    ("patients".to_string(), &patients as &dyn MetaValue),
                    ("none".to_string(), &empty as &dyn MetaValue),
                ]
                .into_iter()
                .collect(),
            ))),
        );

        let count = |expression: &'static str| {
            let config = config.clone();
            let engine = &engine;
            async move {
                engine
                    .evaluate_with_config(expression, vec![], config)
                    .await
                    .unwrap()
                    .values
                    .len()
            }
        };
        assert_eq!(count("%patients").await, 2);
        assert_eq!(count("%patients.id").await, 2);
        assert_eq!(count("%patients.where(id = 'b')").await, 1);
        assert_eq!(count("%none").await, 0);
    }

    #[tokio::test]
    async fn test_where_clause() {
        let engine = FPEngine::new();
        let mut patient = Patient::default();
        let mut identifier = Identifier::default();
        let extension = Extension {
            id: None,
            url: "test-extension".to_string(),
            extension: None,
            value: Some(ExtensionValueTypeChoice::String(Box::new(FHIRString {
                id: None,
                extension: None,
                value: Some("example value".to_string()),
            }))),
        };
        identifier.value = Some(Box::new(FHIRString {
            id: None,
            extension: Some(vec![extension]),
            value: Some("12345".to_string()),
        }));
        patient.identifier_ = Some(vec![identifier]);

        let context = engine
            .evaluate(
                "$this.identifier.value.where($this.extension.value.exists())",
                vec![&patient],
            )
            .await;

        assert_eq!(context.unwrap().values.len(), 1);

        let context = engine
            .evaluate(
                "$this.identifier.value.where($this.extension.extension.exists())",
                vec![&patient],
            )
            .await;
        assert_eq!(context.unwrap().values.len(), 0);
    }

    #[tokio::test]
    async fn test_all_parameters() {
        let search_parameters = load_search_parameters();
        for param in &search_parameters {
            if let Some(expression) = &param.expression {
                let engine = FPEngine::new();
                let context = engine
                    .evaluate(expression.value.as_ref().unwrap().as_str(), vec![])
                    .await;

                if let Err(err) = context {
                    panic!(
                        "Failed to evaluate search parameter '{}': {}",
                        expression.value.as_ref().unwrap(),
                        err
                    );
                }
            }
        }
    }

    fn test_patient() -> Patient {
        let mut patient = Patient::default();
        let name = HumanName {
            given: Some(vec![FHIRString {
                id: None,
                extension: None,
                value: Some("Bob".to_string()),
            }]),
            ..Default::default()
        };
        let mrn_identifier = Identifier {
            value: Some(Box::new(FHIRString {
                id: None,
                extension: None,
                value: Some("mrn-12345".to_string()),
            })),
            system: Some(Box::new(FHIRUri {
                id: None,
                extension: None,
                value: Some("mrn".to_string()),
            })),
            ..Default::default()
        };
        let ssn_identifier = Identifier {
            value: Some(Box::new(FHIRString {
                id: None,
                extension: None,
                value: Some("ssn-12345".to_string()),
            })),
            system: Some(Box::new(FHIRUri {
                id: None,
                extension: None,
                value: Some("ssn".to_string()),
            })),
            ..Default::default()
        };

        patient.identifier_ = Some(vec![mrn_identifier, ssn_identifier]);
        patient.name = Some(vec![name]);
        patient
    }

    #[tokio::test]
    async fn indexing_tests() {
        let engine = FPEngine::new();
        let patient = test_patient();

        let given_name = engine
            .evaluate("$this.name.given[0]", vec![&patient])
            .await
            .unwrap();

        assert_eq!(given_name.values.len(), 1);
        let value = given_name.values[0];
        let name: &FHIRString = value
            .as_any()
            .downcast_ref::<FHIRString>()
            .expect("Failed to downcast to FHIRString");

        assert_eq!(name.value.as_deref(), Some("Bob"));

        let ssn_identifier = engine
            .evaluate("$this.identifier[1]", vec![&patient])
            .await
            .unwrap();

        assert_eq!(ssn_identifier.values.len(), 1);
        let value = ssn_identifier.values[0];
        let identifier: &Identifier = value
            .as_any()
            .downcast_ref::<Identifier>()
            .expect("Failed to downcast to Identifier");

        assert_eq!(
            identifier.value.as_ref().unwrap().value.as_deref(),
            Some("ssn-12345")
        );

        let all_identifiers = engine
            .evaluate("$this.identifier", vec![&patient])
            .await
            .unwrap();
        assert_eq!(all_identifiers.values.len(), 2);
    }

    #[tokio::test]
    async fn where_testing() {
        let engine = FPEngine::new();
        let patient = test_patient();

        let name_where_clause = engine
            .evaluate(
                "$this.name.given.where($this.value = 'Bob')",
                vec![&patient],
            )
            .await
            .unwrap();

        assert_eq!(name_where_clause.values.len(), 1);
        let value = name_where_clause.values[0];
        let name: &FHIRString = value
            .as_any()
            .downcast_ref::<FHIRString>()
            .expect("Failed to downcast to FHIRString");

        assert_eq!(name.value.as_deref(), Some("Bob"));

        let ssn_identifier_clause = engine
            .evaluate(
                "$this.identifier.where($this.system.value = 'ssn')",
                vec![&patient],
            )
            .await
            .unwrap();
        assert_eq!(ssn_identifier_clause.values.len(), 1);

        let ssn_identifier = ssn_identifier_clause.values[0]
            .as_any()
            .downcast_ref::<Identifier>()
            .expect("Failed to downcast to Identifier");

        assert_eq!(
            ssn_identifier.value.as_ref().unwrap().value.as_deref(),
            Some("ssn-12345")
        );
    }

    #[tokio::test]
    async fn test_equality() {
        let engine = FPEngine::new();

        // String tests
        let string_equal = engine.evaluate("'test' = 'test'", vec![]).await.unwrap();
        for r in &string_equal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(b);
        }
        let string_unequal = engine.evaluate("'invalid' = 'test'", vec![]).await.unwrap();
        for r in &string_unequal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(!b);
        }

        // Number tests
        let number_equal = engine.evaluate("12 = 12", vec![]).await.unwrap();
        for r in &number_equal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(b);
        }
        let number_unequal = engine.evaluate("13 = 12", vec![]).await.unwrap();
        for r in &number_unequal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(!b);
        }

        // Boolean tests
        let bool_equal = engine.evaluate("false = false", vec![]).await.unwrap();
        for r in &bool_equal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(b);
        }
        let bool_unequal = engine.evaluate("false = true", vec![]).await.unwrap();
        for r in &bool_unequal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(!b);
        }

        // Nested Equality tests
        let bool_equal = engine.evaluate("12 = 13 = false", vec![]).await.unwrap();
        for r in &bool_equal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(b);
        }
        let bool_unequal = engine.evaluate("12 = 13 = true", vec![]).await.unwrap();
        for r in &bool_unequal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(!b);
        }
        let bool_unequal = engine.evaluate("12 = (13 - 1)", vec![]).await.unwrap();
        for r in &bool_unequal {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();
            assert!(b);
        }
    }

    /// `=` compares the text of two string types, whichever they are, and
    /// reads a primitive without a value as the empty string.
    #[tokio::test]
    async fn equality_compares_text_across_string_types() {
        let engine = FPEngine::new();
        let mut patient: Patient =
            serde_json::from_str(r#"{"resourceType":"Patient","gender":"male"}"#).unwrap();
        patient.name = Some(vec![HumanName {
            family: Some(Box::new(FHIRString::default())),
            ..Default::default()
        }]);

        for (expression, expected) in [
            ("Patient.gender = 'male'", true),
            ("Patient.gender != 'male'", false),
            ("Patient.gender = 'female'", false),
            ("Patient.name.family = ''", true),
            ("Patient.name.family != 'Chalmers'", true),
        ] {
            let result = engine.evaluate(expression, vec![&patient]).await.unwrap();
            let truth: Vec<bool> = result
                .iter()
                .map(|value| downcast_bool(value).unwrap())
                .collect();
            assert_eq!(truth, [expected], "{expression}");
        }
    }

    #[tokio::test]
    async fn test_string_concat() {
        let engine = FPEngine::new();
        let patient = test_patient();

        let simple_result = engine.evaluate("'Hello' + ' World'", vec![]).await.unwrap();
        for r in &simple_result {
            let s = r.as_any().downcast_ref::<FHIRString>().unwrap().clone();
            assert_eq!(s.value, Some("Hello World".to_string()));
        }

        let simple_result = engine
            .evaluate("$this.name.given + ' Miller'", vec![&patient])
            .await
            .unwrap();
        for r in &simple_result {
            let s = r.as_any().downcast_ref::<FHIRString>().unwrap().clone();
            assert_eq!(s.value, Some("Bob Miller".to_string()));
        }
    }

    #[tokio::test]
    async fn test_positive_and_unsigned_int() {
        let engine = FPEngine::new();
        let study = serde_json::from_str::<r4::Resource>(
            r#"{"resourceType":"ImagingStudy","status":"available","subject":{"reference":"Patient/1"},"numberOfSeries":9,"numberOfInstances":4}"#,
        )
        .unwrap();

        for (expression, expected) in [
            ("ImagingStudy.numberOfSeries = 9", true),
            ("ImagingStudy.numberOfSeries > 3", true),
            ("ImagingStudy.numberOfInstances < 3", false),
        ] {
            let result = engine.evaluate(expression, vec![&study]).await.unwrap();
            let b = result.values[0]
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap();
            assert_eq!(b.value, Some(expected), "{expression}");
        }

        let sum = engine
            .evaluate("ImagingStudy.numberOfSeries + 1", vec![&study])
            .await
            .unwrap();
        let sum = sum.values[0]
            .as_any()
            .downcast_ref::<FHIRInteger>()
            .unwrap();
        assert_eq!(sum.value, Some(10));
    }

    #[tokio::test]
    async fn test_simple() {
        let root = A {
            a: vec![B {
                b: vec![C {
                    c: "whatever".to_string(),
                }],
            }],
        };

        let engine = FPEngine::new();
        let result = engine.evaluate("a.b.c", vec![&root]).await.unwrap();

        let strings: Vec<&String> = result
            .iter()
            .map(|r| r.as_any().downcast_ref::<String>().unwrap())
            .collect();

        assert_eq!(strings, vec!["whatever"]);
    }

    #[tokio::test]
    async fn allocation() {
        let engine = FPEngine::new();
        let result = engine.evaluate("'asdf'", vec![]).await.unwrap();

        for r in &result {
            let s = r.as_any().downcast_ref::<FHIRString>().unwrap().clone();

            assert_eq!(s.value, Some("asdf".to_string()));
        }
    }

    #[tokio::test]
    async fn order_operation() {
        let engine = FPEngine::new();
        let result = engine.evaluate("45 + 2  * 3", vec![]).await.unwrap();

        for r in &result {
            let s = r.as_any().downcast_ref::<FHIRInteger>().unwrap().clone();

            assert_eq!(s.value, Some(51));
        }
    }

    #[tokio::test]
    async fn xor_operation() {
        let engine = FPEngine::new();
        let result = engine.evaluate("true xor true", vec![]).await.unwrap();

        for r in &result {
            let b = r
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap()
                .value
                .unwrap();

            assert!(!b);
        }
    }

    #[tokio::test]
    async fn domain_resource_filter() {
        let engine = FPEngine::new();

        let patient = serde_json::from_str::<r4::Resource>(
            r#"{"id": "patient-id", "resourceType": "Patient"}"#,
        )
        .unwrap();
        let result = engine
            .evaluate("Resource.id", vec![&patient])
            .await
            .unwrap();
        let ids: Vec<&String> = result
            .iter()
            .map(|r| r.as_any().downcast_ref::<String>().unwrap())
            .collect();

        assert_eq!(ids.len(), 1);
        assert_eq!(ids[0], "patient-id");

        let result2 = engine
            .evaluate("DomainResource.id", vec![&patient])
            .await
            .unwrap();
        let ids2: Vec<&String> = result2
            .iter()
            .map(|r| r.as_any().downcast_ref::<String>().unwrap())
            .collect();
        assert_eq!(ids2.len(), 1);
        assert_eq!(ids2[0], "patient-id");
    }

    #[tokio::test]
    async fn type_test() {
        let engine = FPEngine::new();
        let patient = Patient::default();

        let result = engine
            .evaluate("$this.type().name", vec![&patient])
            .await
            .unwrap();
        let ids: Vec<&String> = result
            .iter()
            .map(|r| r.as_any().downcast_ref::<String>().unwrap())
            .collect();

        assert_eq!(ids.len(), 1);
        assert_eq!(ids[0], "Patient");
    }

    #[tokio::test]
    async fn resolve_test() {
        let engine = FPEngine::new();
        let observation = serde_json::from_str::<r4::Resource>(r#"
             {
                "resourceType": "Observation",
                "id": "f001",
                "text": {
                    "status": "generated",
                    "div": "<div xmlns=\"http://www.w3.org/1999/xhtml\"><p><b>Generated Narrative with Details</b></p><p><b>id</b>: f001</p><p><b>identifier</b>: 6323 (OFFICIAL)</p><p><b>status</b>: final</p><p><b>code</b>: Glucose [Moles/volume] in Blood <span>(Details : {LOINC code '15074-8' = 'Glucose [Moles/volume] in Blood', given as 'Glucose [Moles/volume] in Blood'})</span></p><p><b>subject</b>: <a>P. van de Heuvel</a></p><p><b>effective</b>: 02/04/2013 9:30:10 AM --&gt; (ongoing)</p><p><b>issued</b>: 03/04/2013 3:30:10 PM</p><p><b>performer</b>: <a>A. Langeveld</a></p><p><b>value</b>: 6.3 mmol/l<span> (Details: UCUM code mmol/L = 'mmol/L')</span></p><p><b>interpretation</b>: High <span>(Details : {http://terminology.hl7.org/CodeSystem/v3-ObservationInterpretation code 'H' = 'High', given as 'High'})</span></p><h3>ReferenceRanges</h3><table><tr><td>-</td><td><b>Low</b></td><td><b>High</b></td></tr><tr><td>*</td><td>3.1 mmol/l<span> (Details: UCUM code mmol/L = 'mmol/L')</span></td><td>6.2 mmol/l<span> (Details: UCUM code mmol/L = 'mmol/L')</span></td></tr></table></div>"
                },
                "identifier": [
                    {
                    "use": "official",
                    "system": "http://www.bmc.nl/zorgportal/identifiers/observations",
                    "value": "6323"
                    }
                ],
                "status": "final",
                "code": {
                    "coding": [
                    {
                        "system": "http://loinc.org",
                        "code": "15074-8",
                        "display": "Glucose [Moles/volume] in Blood"
                    }
                    ]
                },
                "subject": {
                    "reference": "Patient/f001",
                    "display": "P. van de Heuvel"
                },
                "effectivePeriod": {
                    "start": "2013-04-02T09:30:10+01:00"
                },
                "issued": "2013-04-03T15:30:10+01:00",
                "performer": [
                    {
                    "reference": "Practitioner/f005",
                    "display": "A. Langeveld"
                    }
                ],
                "valueQuantity": {
                    "value": 6.3,
                    "unit": "mmol/l",
                    "system": "http://unitsofmeasure.org",
                    "code": "mmol/L"
                },
                "interpretation": [
                    {
                    "coding": [
                        {
                        "system": "http://terminology.hl7.org/CodeSystem/v3-ObservationInterpretation",
                        "code": "H",
                        "display": "High"
                        }
                    ]
                    }
                ],
                "referenceRange": [
                    {
                    "low": {
                        "value": 3.1,
                        "unit": "mmol/l",
                        "system": "http://unitsofmeasure.org",
                        "code": "mmol/L"
                    },
                    "high": {
                        "value": 6.2,
                        "unit": "mmol/l",
                        "system": "http://unitsofmeasure.org",
                        "code": "mmol/L"
                    }
                    }
                ]
                }
            "#).unwrap();

        let result = engine
            .evaluate(
                "Observation.subject.where(resolve() is Patient)",
                vec![&observation],
            )
            .await
            .unwrap();

        let references: Vec<&Reference> = result
            .iter()
            .map(|r| r.as_any().downcast_ref::<Reference>().unwrap())
            .collect();

        assert_eq!(references.len(), 1);
        assert_eq!(
            references[0].reference.as_ref().unwrap().value,
            Some("Patient/f001".to_string())
        );
    }

    #[tokio::test]
    async fn children_test() {
        let engine = FPEngine::new();
        let patient = Patient {
            name: Some(vec![HumanName {
                given: Some(vec![FHIRString {
                    value: Some("Alice".to_string()),
                    ..Default::default()
                }]),
                ..Default::default()
            }]),
            deceased: Some(PatientDeceasedTypeChoice::Boolean(Box::new(FHIRBoolean {
                value: Some(true),
                ..Default::default()
            }))),
            ..Default::default()
        };

        let result = engine
            .evaluate("$this.children()", vec![&patient])
            .await
            .unwrap();

        assert_eq!(result.values.len(), 2);
        assert_eq!(
            result
                .values
                .iter()
                .map(|v| v.fhir_type())
                .collect::<Vec<_>>(),
            vec!["HumanName", "boolean"]
        );
    }

    #[tokio::test]
    async fn children_and_descendants_reach_fields_rust_names_otherwise() {
        use haste_fhir_model::r4::generated::resources::Task;

        let reference = |value: &str| Reference {
            reference: Some(Box::new(FHIRString {
                value: Some(value.to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };
        let strings = |context: &Context<'_>| {
            let mut strings = context
                .values
                .iter()
                .filter_map(|value| value.as_any().downcast_ref::<FHIRString>()?.value.clone())
                .collect::<Vec<_>>();
            strings.sort();
            strings
        };
        let engine = FPEngine::new();

        // `Task.for` is the field `for_`.
        let task = Task {
            for_: Some(Box::new(reference("Patient/1"))),
            owner: Some(Box::new(reference("Practitioner/1"))),
            ..Default::default()
        };
        let result = engine
            .evaluate("children().ofType(Reference).reference", vec![&task])
            .await
            .unwrap();
        assert_eq!(strings(&result), vec!["Patient/1", "Practitioner/1"]);

        // `Patient.identifier` is the field `identifier_`, and what it holds is
        // reached through it.
        let patient = Patient {
            identifier_: Some(vec![Identifier {
                assigner: Some(Box::new(reference("Organization/1"))),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let result = engine
            .evaluate("children().count()", vec![&patient])
            .await
            .unwrap();
        assert_eq!(
            result.values[0]
                .as_any()
                .downcast_ref::<FHIRInteger>()
                .and_then(|count| count.value),
            Some(1)
        );
        let result = engine
            .evaluate("descendants().ofType(Reference).reference", vec![&patient])
            .await
            .unwrap();
        assert_eq!(strings(&result), vec!["Organization/1"]);
    }

    #[tokio::test]
    async fn repeat_test() {
        let engine = FPEngine::new();
        let patient = Patient {
            name: Some(vec![HumanName {
                given: Some(vec![FHIRString {
                    value: Some("Alice".to_string()),
                    ..Default::default()
                }]),
                ..Default::default()
            }]),
            deceased: Some(PatientDeceasedTypeChoice::Boolean(Box::new(FHIRBoolean {
                value: Some(true),
                ..Default::default()
            }))),
            ..Default::default()
        };

        let result = engine
            .evaluate("$this.name.given", vec![&patient])
            .await
            .unwrap();

        assert_eq!(result.values.len(), 1);

        assert_eq!(result.values[0].fhir_type(), "string");

        let result = engine
            .evaluate("$this.repeat(children())", vec![&patient])
            .await
            .unwrap();

        // The System values under the primitives equal them, so they are not new items.
        assert_eq!(
            result
                .values
                .iter()
                .map(|v| v.fhir_type())
                .collect::<Vec<_>>(),
            vec!["HumanName", "boolean", "string"]
        );
    }
    #[tokio::test]
    async fn descendants_test() {
        let engine = FPEngine::new();
        let patient = Patient {
            name: Some(vec![HumanName {
                given: Some(vec![FHIRString {
                    value: Some("Alice".to_string()),
                    ..Default::default()
                }]),
                ..Default::default()
            }]),
            deceased: Some(PatientDeceasedTypeChoice::Boolean(Box::new(FHIRBoolean {
                value: Some(true),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let result = engine
            .evaluate("descendants()", vec![&patient])
            .await
            .unwrap();

        assert_eq!(
            result
                .values
                .iter()
                .map(|v| v.fhir_type())
                .collect::<Vec<_>>(),
            vec![
                "HumanName",
                "boolean",
                "string",
                "http://hl7.org/fhirpath/System.Boolean",
                "http://hl7.org/fhirpath/System.String"
            ]
        );
    }

    #[tokio::test]
    async fn descendants_test_filter() {
        let engine = FPEngine::new();
        let patient = Patient {
            link: Some(vec![PatientLink {
                other: Box::new(Reference {
                    reference: Some(Box::new(FHIRString {
                        value: Some("Patient/123".to_string()),
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                ..Default::default()
            }]),
            name: Some(vec![HumanName {
                given: Some(vec![FHIRString {
                    value: Some("Alice".to_string()),
                    ..Default::default()
                }]),
                ..Default::default()
            }]),
            deceased: Some(PatientDeceasedTypeChoice::Boolean(Box::new(FHIRBoolean {
                value: Some(true),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let result = engine
            .evaluate("descendants()", vec![&patient])
            .await
            .unwrap();

        assert_eq!(
            result
                .values
                .iter()
                .map(|v| v.fhir_type())
                .collect::<Vec<_>>(),
            vec![
                "HumanName",
                "boolean",
                "BackboneElement",
                "string",
                "http://hl7.org/fhirpath/System.Boolean",
                "Reference",
                // `Patient.link.type`, the Rust field `type_`.
                "code",
                "http://hl7.org/fhirpath/System.String",
                "string",
                "http://hl7.org/fhirpath/System.String"
            ]
        );

        let result = engine
            .evaluate("descendants().ofType(Reference)", vec![&patient])
            .await
            .unwrap();

        assert_eq!(
            result
                .values
                .iter()
                .map(|v| v.fhir_type())
                .collect::<Vec<_>>(),
            vec!["Reference",]
        );

        let value = result.values[0]
            .as_any()
            .downcast_ref::<Reference>()
            .unwrap();

        assert_eq!(
            value.reference.as_ref().unwrap().value.as_ref().unwrap(),
            "Patient/123"
        );
    }

    #[tokio::test]
    async fn try_unsafe_set_from_ref() {
        let engine = FPEngine::new();
        let patient = Patient {
            link: Some(vec![PatientLink {
                other: Box::new(Reference {
                    reference: Some(Box::new(FHIRString {
                        value: Some("Patient/123".to_string()),
                        ..Default::default()
                    })),
                    ..Default::default()
                }),
                ..Default::default()
            }]),
            name: Some(vec![HumanName {
                given: Some(vec![FHIRString {
                    value: Some("Alice".to_string()),
                    ..Default::default()
                }]),
                ..Default::default()
            }]),
            deceased: Some(PatientDeceasedTypeChoice::Boolean(Box::new(FHIRBoolean {
                value: Some(true),
                ..Default::default()
            }))),
            ..Default::default()
        };

        let result = engine
            .evaluate("descendants().ofType(Reference)", vec![&patient])
            .await
            .unwrap();

        assert_eq!(
            result
                .values
                .iter()
                .map(|v| v.fhir_type())
                .collect::<Vec<_>>(),
            vec!["Reference",]
        );

        let value = result.values[0]
            .as_any()
            .downcast_ref::<Reference>()
            .unwrap();

        assert_eq!(
            value.reference.as_ref().unwrap().value.as_ref().unwrap(),
            "Patient/123"
        );

        // An example for use in transaction processing where we have a reference to an object
        // but need to modify it in place.
        unsafe {
            let r = std::ptr::from_ref::<Reference>(value);
            let mut_ptr = r.cast_mut();

            (*mut_ptr).reference = Some(Box::new(FHIRString {
                value: Some("Patient/456".to_string()),
                ..Default::default()
            }));
        }

        assert_eq!(
            value.reference.as_ref().unwrap().value.as_ref().unwrap(),
            "Patient/456"
        );

        assert_eq!(
            patient.link.as_ref().unwrap()[0]
                .other
                .reference
                .as_ref()
                .unwrap()
                .value
                .as_ref()
                .unwrap(),
            "Patient/456"
        );
    }

    #[tokio::test]
    async fn test_external_constant_function() {
        let engine = FPEngine::new();

        let config = Arc::new(Config::builder().with_variable_resolver(
            ExternalConstantResolver::Function(Box::new(|v| {
                Box::pin(async move {
                    match v.as_ref() {
                        "test_variable" => Some(ResolvedValue::Box(Box::new(Patient {
                            name: Some(vec![HumanName {
                                given: Some(vec![FHIRString {
                                    value: Some("Paul".to_string()),
                                    ..Default::default()
                                }]),
                                ..Default::default()
                            }]),
                            ..Default::default()
                        })
                            as Box<dyn MetaValue>)),
                        _ => None,
                    }
                })
            })),
        ));

        let result = engine
            .evaluate_with_config("%test_variable.name.given", vec![], config)
            .await
            .unwrap();

        let value = result.values[0]
            .as_any()
            .downcast_ref::<FHIRString>()
            .unwrap();

        assert_eq!(value.value.as_ref(), Some(&"Paul".to_string()));
    }

    #[tokio::test]
    async fn test_external_constant_function_reference() {
        let engine = FPEngine::new();

        let patient = Arc::new(Patient {
            name: Some(vec![HumanName {
                given: Some(vec![FHIRString {
                    value: Some("Paul".to_string()),
                    ..Default::default()
                }]),
                ..Default::default()
            }]),
            ..Default::default()
        });

        let resolver = {
            let patient = patient.clone();
            ExternalConstantResolver::Function(Box::new(move |v| {
                let patient = patient.clone();
                Box::pin(async move {
                    // let patient = patient.clone();
                    match v.as_ref() {
                        "test_variable" => Some(ResolvedValue::Arc(patient.clone())),
                        _ => None,
                    }
                })
            }))
        };

        let config = Arc::new(Config::builder().with_variable_resolver(resolver));

        let result = engine
            .evaluate_with_config("%test_variable.name.given", vec![], config)
            .await
            .unwrap();

        let value = result.values[0]
            .as_any()
            .downcast_ref::<FHIRString>()
            .unwrap();

        assert_eq!(value.value.as_ref(), Some(&"Paul".to_string()));
    }

    #[tokio::test]
    async fn test_upper_function() {
        let engine = FPEngine::new();

        let result = engine.evaluate("'hello'.upper()", vec![]).await.unwrap();
        assert_eq!(result.values.len(), 1);
        let value = result.values[0]
            .as_any()
            .downcast_ref::<FHIRString>()
            .unwrap();
        assert_eq!(value.value.as_deref(), Some("HELLO"));

        let result = engine.evaluate("'AbCd'.upper()", vec![]).await.unwrap();
        let value = result.values[0]
            .as_any()
            .downcast_ref::<FHIRString>()
            .unwrap();
        assert_eq!(value.value.as_deref(), Some("ABCD"));

        let result = engine.evaluate("'XYZ'.upper()", vec![]).await.unwrap();
        let value = result.values[0]
            .as_any()
            .downcast_ref::<FHIRString>()
            .unwrap();
        assert_eq!(value.value.as_deref(), Some("XYZ"));
    }

    #[tokio::test]
    async fn test_lower_function() {
        let engine = FPEngine::new();

        let result = engine.evaluate("'HELLO'.lower()", vec![]).await.unwrap();
        assert_eq!(result.values.len(), 1);
        let value = result.values[0]
            .as_any()
            .downcast_ref::<FHIRString>()
            .unwrap();
        assert_eq!(value.value.as_deref(), Some("hello"));

        let result = engine.evaluate("'AbCd'.lower()", vec![]).await.unwrap();
        let value = result.values[0]
            .as_any()
            .downcast_ref::<FHIRString>()
            .unwrap();
        assert_eq!(value.value.as_deref(), Some("abcd"));

        let result = engine.evaluate("'xyz'.lower()", vec![]).await.unwrap();
        let value = result.values[0]
            .as_any()
            .downcast_ref::<FHIRString>()
            .unwrap();
        assert_eq!(value.value.as_deref(), Some("xyz"));
    }

    #[tokio::test]
    async fn get_resource_key() {
        let engine = FPEngine::new();
        let fp_config = Config::builder().with_resource_id("asdf".to_string());

        let result = engine
            .evaluate_with_config("getResourceKey()", vec![], Arc::new(fp_config))
            .await
            .unwrap();

        let k = result.iter().collect::<Vec<_>>();

        assert_eq!(k.len(), 1);

        let s = k[0].as_any().downcast_ref::<FHIRId>().unwrap();
        assert_eq!(s.value.as_deref(), Some("asdf"));
    }

    #[tokio::test]
    async fn get_reference_key() {
        let engine = FPEngine::new();

        let group = Group {
            member: Some(vec![GroupMember {
                entity: Box::new(Reference {
                    reference: Some(Box::new("Patient/123".to_string().into())),
                    ..Default::default()
                }),
                ..Default::default()
            }]),
            ..Default::default()
        };

        let result = engine
            .evaluate("$this.member.entity.getReferenceKey(Patient)", vec![&group])
            .await
            .expect("Failed to evaluate getReferenceKey");

        let ids = result.iter().collect::<Vec<_>>();

        assert_eq!(ids.len(), 1);

        let s = ids[0].as_any().downcast_ref::<FHIRId>().unwrap();
        assert_eq!(s.value.as_deref(), Some("123"));

        let result = engine
            .evaluate("$this.member.entity.getReferenceKey(Group)", vec![&group])
            .await
            .expect("Failed to evaluate getReferenceKey");

        let ids = result.iter().collect::<Vec<_>>();
        assert_eq!(ids.len(), 0);

        let result = engine
            .evaluate("$this.member.entity.getReferenceKey()", vec![&group])
            .await
            .expect("Failed to evaluate getReferenceKey");

        let ids = result.iter().collect::<Vec<_>>();
        assert_eq!(ids.len(), 1);
        let s = ids[0].as_any().downcast_ref::<FHIRId>().unwrap();
        assert_eq!(s.value.as_deref(), Some("123"));
    }

    #[tokio::test]
    async fn exists_with_clause() {
        let patient = Patient {
            name: Some(vec![
                HumanName {
                    given: Some(vec![FHIRString {
                        value: Some("Alice".to_string()),
                        ..Default::default()
                    }]),
                    ..Default::default()
                },
                HumanName {
                    given: Some(vec![FHIRString {
                        value: Some("Matilda".to_string()),
                        ..Default::default()
                    }]),
                    ..Default::default()
                },
            ]),
            ..Default::default()
        };

        let engine = FPEngine::new();
        let result = engine
            .evaluate("$this.name.exists(given.exists())", vec![&patient])
            .await
            .unwrap();

        let result = result.iter().collect::<Vec<_>>();

        assert_eq!(result.len(), 1);
        let s = result[0].as_any().downcast_ref::<FHIRBoolean>().unwrap();
        assert_eq!(s.value, Some(true));

        let result = engine
            .evaluate("$this.name.exists(given.empty())", vec![&patient])
            .await
            .unwrap();

        let result = result.iter().collect::<Vec<_>>();
        assert_eq!(result.len(), 1);
        let s = result[0].as_any().downcast_ref::<FHIRBoolean>().unwrap();
        assert_eq!(s.value, Some(false));

        let result = engine
            .evaluate("$this.name.exists(given = 'Matilda')", vec![&patient])
            .await
            .unwrap();

        let result = result.iter().collect::<Vec<_>>();
        assert_eq!(result.len(), 1);
        let s = result[0].as_any().downcast_ref::<FHIRBoolean>().unwrap();
        assert_eq!(s.value, Some(true));

        let result = engine
            .evaluate("$this.name.exists(given = 'Jane')", vec![&patient])
            .await
            .unwrap();

        let result = result.iter().collect::<Vec<_>>();
        assert_eq!(result.len(), 1);
        let s = result[0].as_any().downcast_ref::<FHIRBoolean>().unwrap();
        assert_eq!(s.value, Some(false));
    }
    #[tokio::test]
    async fn test_first() {
        let engine = FPEngine::new();

        let group = Group {
            member: Some(vec![
                GroupMember {
                    entity: Box::new(Reference {
                        reference: Some(Box::new("Patient/1".to_string().into())),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                GroupMember {
                    entity: Box::new(Reference {
                        reference: Some(Box::new("Patient/2".to_string().into())),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ]),
            ..Default::default()
        };

        let result = engine
            .evaluate("$this.member.entity.first()", vec![&group])
            .await
            .expect("Failed to evaluate first()");

        let references = result.iter().collect::<Vec<_>>();
        assert_eq!(references.len(), 1);

        let s = references[0].as_any().downcast_ref::<Reference>().unwrap();
        assert_eq!(
            s.reference.as_ref().unwrap().value,
            Some("Patient/1".to_string())
        );
    }

    #[tokio::test]
    async fn test_join() {
        let engine = FPEngine::new();

        let mut patient = test_patient();
        patient.name.as_mut().unwrap()[0]
            .given
            .as_mut()
            .unwrap()
            .push(FHIRString {
                value: Some("David".to_string()),
                ..Default::default()
            });

        let result = engine
            .evaluate("$this.name.given.join(',')", vec![&patient])
            .await
            .expect("Failed to evaluate join()");

        let joined_ = result.iter().collect::<Vec<_>>();
        assert_eq!(joined_.len(), 1);
        let s = joined_[0].as_any().downcast_ref::<FHIRString>().unwrap();
        assert_eq!(s.value, Some("Bob,David".to_string()));

        let result = engine
            .evaluate("$this.name.given.join()", vec![&patient])
            .await
            .expect("Failed to evaluate join()");

        let joined_ = result.iter().collect::<Vec<_>>();
        assert_eq!(joined_.len(), 1);
        let s = joined_[0].as_any().downcast_ref::<FHIRString>().unwrap();
        assert_eq!(s.value, Some("BobDavid".to_string()));

        let result = engine.evaluate("$this.name.join()", vec![&patient]).await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn sort_orders_by_keys() {
        let engine = FPEngine::new();
        for (expression, expected) in [
            ("(3 | 2 | 1).sort() = (1 | 2 | 3)", true),
            ("('a' | 'b' | 'c').sort(-$this) = ('c' | 'b' | 'a')", true),
            ("{}.sort().empty()", true),
        ] {
            let result = engine.evaluate(expression, vec![]).await.unwrap();
            let b = result.values[0]
                .as_any()
                .downcast_ref::<FHIRBoolean>()
                .unwrap();
            assert_eq!(b.value, Some(expected), "{expression}");
        }
        assert!(engine.evaluate("(1 | 'a').sort()", vec![]).await.is_err());
    }

    #[tokio::test]
    async fn numerical_comparisons() {
        let engine = FPEngine::new();

        let result = engine
            .evaluate("5 > 5", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(false));

        let result = engine
            .evaluate("5 > 4", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(true));

        let result = engine
            .evaluate("5 >= 5", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(true));

        let result = engine
            .evaluate("4 >= 5", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(false));

        let result = engine
            .evaluate("6 <= 5", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(false));

        let result = engine
            .evaluate("6 <= 6", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(true));

        let result = engine
            .evaluate("6 < 6", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(false));

        let result = engine
            .evaluate("6 < 7", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(true));
    }

    #[tokio::test]
    async fn string_match() {
        let engine = FPEngine::new();

        let result = engine
            .evaluate("'test'.startsWith('te')", vec![])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(true));

        let context: &FHIRString = &"Hello".to_string().into();

        let result = engine
            .evaluate("$this.startsWith('He')", vec![context])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(true));

        let result = engine
            .evaluate("$this.startsWith('EH')", vec![context])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(false));

        let result = engine
            .evaluate("$this.endsWith('lo')", vec![context])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(true));

        let result = engine
            .evaluate("$this.endsWith('ll')", vec![context])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(false));

        let result = engine
            .evaluate("$this.contains('ll')", vec![context])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(true));

        let result = engine
            .evaluate("$this.contains('ele')", vec![context])
            .await
            .expect("Failed to evaluate join()");

        assert_eq!(result.values.len(), 1);
        let b = result.values[0]
            .as_any()
            .downcast_ref::<FHIRBoolean>()
            .unwrap();
        assert_eq!(b.value, Some(false));
    }

    /// `'a'`, made ten times as long by each of `calls` calls of `.replace()`.
    fn grown(calls: usize) -> String {
        format!("'a'{}", ".replace('a', 'aaaaaaaaaa')".repeat(calls))
    }

    /// Ten integers, selected for each of ten integers `depth` times over: 10^(`depth` + 1).
    fn selected(depth: usize) -> String {
        const TEN: &str = "(1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10)";
        (0..depth).fold(TEN.to_string(), |inner, _| format!("{TEN}.select({inner})"))
    }

    /// Whether evaluating `expression` is refused for the values it creates.
    async fn too_costly(expression: &str) -> bool {
        matches!(
            FPEngine::new().evaluate(expression, vec![]).await,
            Err(FHIRPathError::TooCostly(_))
        )
    }

    /// The number `expression` evaluates to.
    async fn number(expression: &str) -> f64 {
        let result = FPEngine::new().evaluate(expression, vec![]).await.unwrap();
        downcast_number(result.values[0]).unwrap()
    }

    #[tokio::test]
    async fn values_within_the_limit_are_created() {
        // 10 MB, after the 1.1 MB of the strings it was made from.
        let length = format!("{}.length()", grown(7));
        assert_eq!(number(&length).await, 10_000_000.0);

        // 10,000 strings of one character.
        let count = format!("{}.toChars().count()", grown(4));
        assert_eq!(number(&count).await, 10_000.0);

        // 1,000 integers.
        let count = format!("{}.count()", selected(2));
        assert_eq!(number(&count).await, 1_000.0);
    }

    #[tokio::test]
    async fn a_string_that_grows_past_the_limit_is_refused() {
        // 100 MB, and 10^40 bytes.
        assert!(too_costly(&grown(8)).await);
        assert!(too_costly(&grown(40)).await);
        // 1 MB around each of twenty characters.
        let twenty = "a".repeat(20);
        assert!(too_costly(&format!("'{twenty}'.replace('', {})", grown(6))).await);

        // 10 KB in place of each of 10,000 characters, and a match of 1 MB twenty times over.
        let text = grown(4);
        assert!(too_costly(&format!("{text}.replaceMatches('a', {text})")).await);
        let groups = "$1".repeat(20);
        assert!(too_costly(&format!("{}.replaceMatches('(a+)', '{groups}')", grown(6))).await);

        // Twice as long with every repetition.
        assert!(too_costly("'a'.repeat($this + $this)").await);
        assert!(too_costly("'a'.repeat($this & $this)").await);
    }

    #[tokio::test]
    async fn values_that_together_pass_the_limit_are_refused() {
        // 1,000,000 strings of one character.
        let characters = grown(6);
        assert!(too_costly(&format!("{characters}.toChars()")).await);
        assert!(too_costly(&format!("{characters}.split('')")).await);

        // 10,000 strings, each made 1 KB longer, and joined by 10 KB.
        let items = format!("{}.toChars()", grown(4));
        assert!(too_costly(&format!("{items}.select($this + {})", grown(3))).await);
        assert!(too_costly(&format!("{items}.join({})", grown(4))).await);

        // 10,000,000 integers.
        assert!(too_costly(&selected(6)).await);
    }

    /// `expression`, then `doublings` calls that each give the collection twice over.
    fn doubled(expression: &str, doublings: usize) -> String {
        format!("{expression}{}", ".combine($this)".repeat(doublings))
    }

    /// How many items `expression` gives for `value`, unless it is refused for what it
    /// creates.
    async fn count_of(expression: &str, value: &dyn MetaValue) -> Option<usize> {
        match FPEngine::new().evaluate(expression, vec![value]).await {
            Ok(context) => Some(context.values.len()),
            Err(FHIRPathError::TooCostly(_)) => None,
            Err(error) => panic!("{expression}: {error}"),
        }
    }

    /// A patient whose one name has `given` given names.
    fn patient_named(given: usize) -> Patient {
        let name = FHIRString {
            value: Some("a".to_string()),
            ..Default::default()
        };
        Patient {
            name: Some(vec![HumanName {
                given: Some(vec![name; given]),
                ..Default::default()
            }]),
            ..Default::default()
        }
    }

    /// A patient with an extension in an extension, `depth` of them.
    fn patient_extended(depth: usize) -> Patient {
        let extension = (0..depth).fold(None, |extension, _| {
            Some(vec![Extension {
                url: "u".to_string(),
                extension,
                ..Default::default()
            }])
        });
        Patient {
            extension,
            ..Default::default()
        }
    }

    /// A patient with `extensions` extensions side by side. Nested that many deep, a value
    /// overflows the stack when it is dropped.
    fn patient_with_extensions(extensions: usize) -> Patient {
        let extension = Extension {
            url: "u".to_string(),
            ..Default::default()
        };
        Patient {
            extension: Some(vec![extension; extensions]),
            ..Default::default()
        }
    }

    #[tokio::test]
    async fn collections_within_the_limit_are_built() {
        // 65,536 items, by a call and by a call for each item.
        let count = format!("{}.count()", doubled("'a'", 16));
        assert_eq!(number(&count).await, 65_536.0);
        let each = ".select($this.combine($this))".repeat(12);
        assert_eq!(number(&format!("'a'{each}.count()")).await, 4_096.0);

        // 10,000 names, 64 times over.
        let patient = patient_named(10_000);
        assert_eq!(count_of("name.given", &patient).await, Some(10_000));
        assert_eq!(count_of("descendants()", &patient).await, Some(20_001));
        let names = format!("{}.given", doubled("name", 6));
        assert_eq!(count_of(&names, &patient).await, Some(640_000));

        // The 60 extensions and their URLs, and what is under each of those.
        let patient = patient_extended(60);
        assert_eq!(count_of("descendants()", &patient).await, Some(120));
        assert_eq!(
            count_of("descendants().descendants()", &patient).await,
            Some(3_600)
        );
    }

    #[tokio::test]
    async fn a_collection_that_grows_past_the_limit_is_refused() {
        // Twice as many items with every call: 2^20, and 2^60.
        assert!(too_costly(&doubled("'a'", 20)).await);
        assert!(too_costly(&doubled("'a'", 60)).await);
        for doublings in [20, 25, 60] {
            let each = ".select($this.combine($this))".repeat(doublings);
            assert!(too_costly(&format!("'a'{each}.count() < 0")).await);
        }

        // 10,000 names for each of 1,024 items, in one step.
        let patient = patient_named(10_000);
        for names in ["given", "children()", "descendants()"] {
            let names = format!("{}.{names}", doubled("name", 10));
            assert_eq!(count_of(&names, &patient).await, None);
        }
        let patient = patient_with_extensions(10_000);
        let patients = doubled("$this", 10);
        assert_eq!(count_of(&patients, &patient).await, Some(1_024));
        let extensions = format!("{patients}.extension('u')");
        assert_eq!(count_of(&extensions, &patient).await, None);

        // Every item under each item, five times over: 60 extensions give 10^7 items.
        let patient = patient_extended(60);
        let under = vec!["descendants()"; 5].join(".");
        assert_eq!(count_of(&under, &patient).await, None);
    }

    #[tokio::test]
    async fn terms_that_create_nothing_are_counted() {
        // 100 terms for each of 65,536 items, each term the item it was given or nothing.
        let items = doubled("'a'", 16);
        let this = ".$this".repeat(100);
        assert!(too_costly(&format!("{items}.select($this{this})")).await);
        let nothing = ".a".repeat(100);
        assert!(too_costly(&format!("{items}.select({{}}{nothing})")).await);

        // As few terms as an expression has for each item are not refused.
        let count = format!("{items}.select($this.$this).count()");
        assert_eq!(number(&count).await, 65_536.0);
    }

    /// A value that owns memory outside an evaluation's arena.
    #[derive(Debug)]
    struct Owner {
        _owned: Arc<()>,
    }

    impl MetaValue for Owner {
        fn fields(&self) -> &'static [&'static str] {
            &[]
        }
        fn get_field<'a>(&'a self, _field: &str) -> Option<&'a dyn MetaValue> {
            None
        }
        fn get_field_mut<'a>(&'a mut self, _field: &str) -> Option<&'a mut dyn MetaValue> {
            None
        }
        fn get_index(&self, _index: usize) -> Option<&dyn MetaValue> {
            None
        }
        fn get_index_mut(&mut self, _index: usize) -> Option<&mut dyn MetaValue> {
            None
        }
        fn flatten(&self) -> Vec<&dyn MetaValue> {
            vec![self]
        }

        fn flatten_into<'a>(&'a self, out: &mut Vec<&'a dyn MetaValue>) {
            out.push(self);
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
        fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
            self
        }
        fn fhir_type(&self) -> &'static str {
            "Owner"
        }
        fn is_many(&self) -> bool {
            false
        }
    }

    #[test]
    fn an_evaluation_drops_the_values_it_created() {
        let owned = Arc::new(());
        let value = || Owner {
            _owned: owned.clone(),
        };
        let context = Context::new(vec![]);
        let last = context.new_context_from(vec![
            context.allocate_literal(value()),
            context.allocate(ResolvedValue::Box(Box::new(value()))),
        ]);
        assert_eq!(Arc::strong_count(&owned), 3);

        // The values live as long as any context of their evaluation.
        drop(context);
        assert_eq!(Arc::strong_count(&owned), 3);
        drop(last);
        assert_eq!(Arc::strong_count(&owned), 1);
    }

    #[test]
    fn deepest_expressions_evaluate() {
        // The stack the server gives its threads.
        const STACK_BYTES: usize = 8000 * 1024;

        let levels = parser::MAX_DEPTH - 1;
        let deepest = [
            format!("{}1{}", "(".repeat(levels), ")".repeat(levels)),
            format!("{}1{}", "iif(true, ".repeat(levels), ")".repeat(levels)),
            format!("{}1", "-".repeat(levels)),
            format!("1{}", " + 1".repeat(levels)),
        ];

        let evaluate = move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap();
            runtime.block_on(async {
                let mut numbers = Vec::new();
                for expression in &deepest {
                    let result = FPEngine::new().evaluate(expression, vec![]).await.unwrap();
                    numbers.push(downcast_number(result.values[0]).unwrap());
                }
                numbers
            })
        };
        let numbers = std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn(evaluate)
            .unwrap()
            .join()
            .unwrap();

        #[allow(clippy::cast_precision_loss)]
        let sum = (levels + 1) as f64;
        assert_eq!(numbers, [1.0, 1.0, -1.0, sum]);
    }

    #[tokio::test]
    async fn ast_cache_stays_within_capacity() {
        let engine = FPEngine::new();
        // More one-off expressions than the cache has room for.
        let count = AST_CACHE_CAPACITY / AST_ENTRY_OVERHEAD + 1_000;
        for i in 0..count {
            let result = engine.evaluate(&format!("'cache-{i}'"), vec![]).await;
            assert_eq!(result.unwrap().values.len(), 1);
            assert!(AST.weight() <= AST_CACHE_CAPACITY);
        }

        assert!(AST.get("'cache-0'").is_none());
    }

    #[tokio::test]
    async fn ast_cache_skips_expression_over_capacity() {
        let expression = format!("'{}'", "a".repeat(AST_CACHE_CAPACITY));
        let result = FPEngine::new().evaluate(&expression, vec![]).await;

        assert_eq!(result.unwrap().values.len(), 1);
        assert!(AST.get(&expression).is_none());
    }

    #[tokio::test]
    async fn regex_cache_stays_within_capacity() {
        let engine = FPEngine::new();
        // More one-off patterns than the cache has room for.
        let count = REGEX_CACHE_CAPACITY / REGEX_SIZE_LIMITS[0] + 50;
        for i in 0..count {
            let expression = format!("'a'.matches('cache-{i}')");
            let result = engine.evaluate(&expression, vec![]).await;
            assert_eq!(result.unwrap().values.len(), 1);
            assert!(REGEX.weight() <= REGEX_CACHE_CAPACITY);
        }

        assert!(REGEX.get("cache-0").is_none());
    }

    #[test]
    fn regex_weighs_the_size_limit_it_fits() {
        let size_limit = |pattern| build_regex(pattern).map(|(_, size_limit)| size_limit);

        assert_eq!(size_limit("[a-z]+").unwrap(), REGEX_SIZE_LIMITS[0]);
        assert_eq!(size_limit(r"\w{20}").unwrap(), REGEX_SIZE_LIMITS[1]);
        assert_eq!(size_limit(r"\w{100}").unwrap(), REGEX_SIZE_LIMITS[2]);
        // Too big for the last limit, the `regex` default.
        assert_eq!(
            size_limit(r"\w{1000}").unwrap_err(),
            regex::Error::CompiledTooBig(10 * (1 << 20))
        );
    }
}
