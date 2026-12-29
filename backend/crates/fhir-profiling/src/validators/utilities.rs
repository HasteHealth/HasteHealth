use std::borrow::Cow;

use haste_fhir_model::terminology::IssueType;
use haste_fhir_model::{
    conversion::{
        BOOLEAN_TYPES, DATE_TIME_TYPES, DowncastError, NUMBER_TYPES, STRING_TYPES, downcast_bool,
        downcast_number, downcast_string,
    },
    datetime::{Date, DateTime, Time},
};
use haste_fhir_operation_error::OperationOutcomeError;
use haste_reflect::MetaValue;

use crate::budget::{Budget, TEXT_BYTES_PER_COST};

/// 067  public static final String `FP_String` = <http://hl7.org/fhirpath/System.String>;
/// 068  public static final String `FP_Boolean` = <http://hl7.org/fhirpath/System.Boolean>;
/// 069  public static final String `FP_Integer` = <http://hl7.org/fhirpath/System.Integer>;
/// 070  public static final String `FP_Decimal` = <http://hl7.org/fhirpath/System.Decimal>;
/// 071  public static final String `FP_Quantity` = <http://hl7.org/fhirpath/System.Quantity>;
/// 072  public static final String `FP_DateTime` = <http://hl7.org/fhirpath/System.DateTime>;
/// 073  public static final String `FP_Time` = <http://hl7.org/fhirpath/System.Time>;
fn downcast_meta_value<T: 'static>(value: &dyn MetaValue) -> Result<&T, OperationOutcomeError> {
    value.as_any().downcast_ref::<T>().ok_or_else(|| {
        OperationOutcomeError::fatal(
            IssueType::invalid(),
            format!("Expected a value of type {}", std::any::type_name::<T>()),
        )
    })
}

#[derive(PartialEq, Debug)]
pub enum Primitive<'a> {
    Boolean(bool),
    Number(f64),
    String(Cow<'a, str>),
}

impl Primitive<'_> {
    /// What comparing it with another costs on top of the comparison itself: text is
    /// compared byte by byte.
    pub fn text_cost(&self) -> usize {
        match self {
            Primitive::String(text) => text.len() / TEXT_BYTES_PER_COST,
            Primitive::Boolean(_) | Primitive::Number(_) => 0,
        }
    }
}

fn string_downcast_error(type_name: &str) -> OperationOutcomeError {
    OperationOutcomeError::fatal(
        IssueType::invalid(),
        format!(
            "Failed to downcast value to string: {}",
            DowncastError::FailedDowncast(type_name.to_string())
        ),
    )
}

/// A `System.String`'s text, borrowed.
fn system_string(value: &dyn MetaValue) -> Result<&str, OperationOutcomeError> {
    if value.fhir_type() == "http://hl7.org/fhirpath/System.String"
        && let Some(text) = value.as_any().downcast_ref::<String>()
    {
        Ok(text)
    } else {
        Err(string_downcast_error(value.fhir_type()))
    }
}

/// A system string itself, or a FHIR string primitive's `value` (empty when unset):
/// what `downcast_string` reads, borrowed instead of copied.
fn string_value(value: &dyn MetaValue) -> Result<&str, OperationOutcomeError> {
    if value.fhir_type() == "http://hl7.org/fhirpath/System.String" {
        system_string(value)
    } else {
        value.get_field("value").map_or(Ok(""), system_string)
    }
}

/// Classifies a value as a primitive with a single lookup per type set.
/// String primitives borrow their text from `value`.
pub fn primitive_conversion(
    value: &dyn MetaValue,
) -> Result<Option<Primitive<'_>>, OperationOutcomeError> {
    let type_name = value.fhir_type();
    if STRING_TYPES.contains(type_name) {
        Ok(Some(Primitive::String(Cow::Borrowed(string_value(value)?))))
    } else if NUMBER_TYPES.contains(type_name) {
        Ok(Some(Primitive::Number(downcast_number(value).map_err(
            |e| {
                OperationOutcomeError::fatal(
                    IssueType::invalid(),
                    format!("Failed to downcast value to number: {e}"),
                )
            },
        )?)))
    } else if BOOLEAN_TYPES.contains(type_name) {
        Ok(Some(Primitive::Boolean(downcast_bool(value).map_err(
            |e| {
                OperationOutcomeError::fatal(
                    IssueType::invalid(),
                    format!("Failed to downcast value to boolean: {e}"),
                )
            },
        )?)))
    } else if DATE_TIME_TYPES.contains(type_name) {
        Ok(Some(Primitive::String(Cow::Owned(
            downcast_string(value).map_err(|e| {
                OperationOutcomeError::fatal(
                    IssueType::invalid(),
                    format!("Failed to downcast value to string: {e}"),
                )
            })?,
        ))))
    } else {
        Ok(None)
    }
}

pub fn check_bare_primitive_pattern(
    data_to_check: &dyn MetaValue,
    pattern: &dyn MetaValue,
    budget: &Budget,
) -> Result<bool, OperationOutcomeError> {
    match pattern.fhir_type() {
        "http://hl7.org/fhirpath/System.String" => {
            let pattern_string = downcast_meta_value::<String>(pattern)?;
            let Ok(value_string) = downcast_meta_value::<String>(data_to_check) else {
                return Ok(false);
            };

            Ok(budget.spend(pattern_string.len() / TEXT_BYTES_PER_COST)
                && pattern_string == value_string)
        }
        "http://hl7.org/fhirpath/System.Boolean" => {
            let pattern_boolean = downcast_meta_value::<bool>(pattern)?;
            let Ok(value_boolean) = downcast_meta_value::<bool>(data_to_check) else {
                return Ok(false);
            };

            Ok(pattern_boolean == value_boolean)
        }
        "http://hl7.org/fhirpath/System.Integer" => {
            let pattern_integer = if pattern.type_id() == std::any::TypeId::of::<i64>() {
                *(downcast_meta_value::<i64>(pattern)?)
            } else {
                (*(downcast_meta_value::<u64>(pattern)?)).cast_signed()
            };

            let value_integer = if data_to_check.type_id() == std::any::TypeId::of::<i64>() {
                *(downcast_meta_value::<i64>(data_to_check)?)
            } else {
                (*(downcast_meta_value::<u64>(data_to_check)?)).cast_signed()
            };

            Ok(pattern_integer == value_integer)
        }
        "http://hl7.org/fhirpath/System.Decimal" => {
            let pattern_decimal = downcast_meta_value::<f64>(pattern)?;
            let Ok(value_decimal) = downcast_meta_value::<f64>(data_to_check) else {
                return Ok(false);
            };

            Ok((pattern_decimal - value_decimal).abs() < f64::EPSILON)
        }

        "http://hl7.org/fhirpath/System.Date" => {
            let pattern_date = downcast_meta_value::<Date>(pattern)?;
            let Ok(value_date) = downcast_meta_value::<Date>(data_to_check) else {
                return Ok(false);
            };
            Ok(pattern_date == value_date)
        }

        "http://hl7.org/fhirpath/System.DateTime" => {
            let pattern_date = downcast_meta_value::<DateTime>(pattern)?;
            let Ok(value_date) = downcast_meta_value::<DateTime>(data_to_check) else {
                return Ok(false);
            };
            Ok(pattern_date == value_date)
        }

        "http://hl7.org/fhirpath/System.Time" => {
            let pattern_time = downcast_meta_value::<Time>(pattern)?;
            let Ok(value_time) = downcast_meta_value::<Time>(data_to_check) else {
                return Ok(false);
            };
            Ok(pattern_time == value_time)
        }

        _ => Err(OperationOutcomeError::fatal(
            IssueType::invalid(),
            format!("Unsupported pattern type: {}", pattern.fhir_type()),
        )),
    }
}
