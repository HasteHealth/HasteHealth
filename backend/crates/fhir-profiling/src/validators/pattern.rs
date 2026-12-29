use haste_fhir_operation_error::OperationOutcomeError;
use haste_reflect::MetaValue;

use crate::{budget::Budget, slicing::items, validators::utilities};

/// Whether `value` holds everything `pattern` does. Out of budget the answer is `false`
/// and means nothing ([`Budget::exhausted`]).
pub fn validate_pattern(
    value: &dyn MetaValue,
    pattern: &dyn MetaValue,
    budget: &Budget,
) -> Result<bool, OperationOutcomeError> {
    if !budget.spend(1) || value.fhir_type() != pattern.fhir_type() {
        return Ok(false);
    }

    let pattern_fields = pattern.fields();

    if pattern_fields.is_empty() {
        utilities::check_bare_primitive_pattern(value, pattern, budget)
    } else {
        for key in pattern_fields {
            if let Some(pattern_value) = pattern.get_field(key) {
                let Some(data_value) = value.get_field(key) else {
                    return Ok(false);
                };

                let (wanted, held) = (items(pattern_value).count(), items(data_value).count());
                if !budget.spend(wanted + held) || wanted > held {
                    return Ok(false);
                }

                // Every value the pattern lists must be matched by some value
                // of the data, in any order.
                for pattern_value in items(pattern_value) {
                    let found = items(data_value)
                        .any(|v| validate_pattern(v, pattern_value, budget).unwrap_or(false));

                    if !found {
                        return Ok(false);
                    }
                }
            }
        }

        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use haste_fhir_model::types::{Address, FHIRString};

    use super::*;

    fn matches(value: &dyn MetaValue, pattern: &dyn MetaValue) -> bool {
        validate_pattern(value, pattern, &Budget::new(1_000)).unwrap()
    }

    #[test]
    fn test_validate_pattern() {
        let pattern = "test".to_string();
        let data = "test".to_string();
        assert!(matches(&data, &pattern));

        let pattern: u64 = 42;
        let data: u64 = 42;
        assert!(matches(&data, &pattern));
    }

    #[test]
    fn test_complex_pattern() {
        use haste_fhir_model::types::CodeableConcept;

        let pattern = CodeableConcept {
            coding: None,
            text: Some(Box::new(FHIRString {
                value: Some("test".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };

        let data = CodeableConcept {
            coding: None,
            text: Some(Box::new(FHIRString {
                value: Some("test".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };

        assert!(matches(&data, &pattern));

        let data2 = CodeableConcept {
            coding: None,
            text: Some(Box::new(FHIRString {
                value: Some("not-valid".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };

        assert!(!matches(&data2, &pattern));
    }

    /// `Reference.type` is the Rust field `type_`: a pattern that sets it is
    /// matched on it like on any other element.
    #[test]
    fn test_pattern_on_an_element_rust_names_otherwise() {
        use haste_fhir_model::types::{FHIRUri, Reference};

        let reference = |type_: Option<&str>| Reference {
            type_: type_.map(|type_| {
                Box::new(FHIRUri {
                    value: Some(type_.to_string()),
                    ..Default::default()
                })
            }),
            reference: Some(Box::new(FHIRString {
                value: Some("Group/1".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };
        let pattern = Reference {
            type_: reference(Some("Patient")).type_,
            ..Default::default()
        };

        assert!(matches(&reference(Some("Patient")), &pattern));
        assert!(!matches(&reference(Some("Group")), &pattern));
        assert!(!matches(&reference(None), &pattern));
    }

    #[test]
    fn test_partial_pattern() {
        let pattern = Address {
            line: Some(vec![FHIRString {
                value: Some("test".to_string()),
                ..Default::default()
            }]),
            ..Default::default()
        };

        let data = Address {
            line: Some(vec![FHIRString {
                value: Some("test".to_string()),
                ..Default::default()
            }]),
            city: Some(Box::new(FHIRString {
                value: Some("any".to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };

        assert!(matches(&data, &pattern));
    }
}
