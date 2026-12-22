use haste_fhir_operation_error::OperationOutcomeError;
use haste_reflect::MetaValue;

use crate::{slicing::items, steps::Steps, validators::utilities};

/// Validates perfect match between fixed value and data.
/// Effectively this is a deep equality check between v1 and v2. Out of `steps` the
/// answer is `false` and means nothing ([`Steps::spent`]).
pub fn is_equal(
    v1: &dyn MetaValue,
    v2: &dyn MetaValue,
    steps: &Steps,
) -> Result<bool, OperationOutcomeError> {
    if !steps.take(1) {
        return Ok(false);
    }
    if let Some(primitive) = utilities::primitive_conversion(v1)? {
        let other = utilities::primitive_conversion(v2)?;
        let text = primitive.text_steps();
        return Ok((text == 0 || steps.take(text)) && Some(primitive) == other);
    }
    if v1.fhir_type() != v2.fhir_type() {
        return Ok(false);
    }
    for key in v1.fields() {
        let v1 = v1.get_field(key);
        let v2 = v2.get_field(key);

        if let Some(v1) = v1
            && let Some(v2) = v2
        {
            // Could be an array, so compare the values pairwise and confirm
            // the lengths agree.
            let (held, other) = (items(v1).count(), items(v2).count());
            if !steps.take(held + other) || held != other {
                return Ok(false);
            }
            for (v1_value, v2_value) in items(v1).zip(items(v2)) {
                if !is_equal(v1_value, v2_value, steps)? {
                    return Ok(false);
                }
            }
        } else {
            // If one of the values is none verify that both are none in this case.
            if v1.is_some() != v2.is_some() {
                return Ok(false);
            }
        }
    }

    Ok(true)
}

#[cfg(test)]
mod tests {
    use haste_fhir_model::types::{
        Address, Coding, FHIRCode, FHIRDecimal, FHIRInteger, FHIRString, FHIRUri,
    };

    use super::*;

    fn equal(v1: &dyn MetaValue, v2: &dyn MetaValue) -> bool {
        is_equal(v1, v2, &Steps::new(1_000)).unwrap()
    }

    #[test]
    fn test_are_metavalues_equal() {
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

        assert!(!equal(&data, &pattern));
    }

    fn uri(value: &str) -> FHIRUri {
        FHIRUri {
            value: Some(value.to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn test_uri_equality() {
        let a = uri("http://hl7.org/fhir/StructureDefinition/us-core-race");
        let b = uri("http://hl7.org/fhir/StructureDefinition/us-core-race");
        let c = uri("http://hl7.org/fhir/StructureDefinition/us-core-ethnicity");

        assert!(equal(&a, &b));
        assert!(!equal(&a, &c));
    }

    #[test]
    fn test_code_equals_uri_with_same_text() {
        let code = FHIRCode {
            value: Some("vital-signs".to_string()),
            ..Default::default()
        };

        assert!(equal(&code, &uri("vital-signs")));
        assert!(equal(&uri("vital-signs"), &code));
        assert!(!equal(&code, &uri("laboratory")));
    }

    #[test]
    fn test_missing_string_value_equals_empty_string() {
        let missing = FHIRString::default();
        let empty = FHIRString {
            value: Some(String::new()),
            ..Default::default()
        };

        assert!(equal(&missing, &empty));
        assert!(equal(&empty, &missing));
    }

    #[test]
    fn test_integer_equals_decimal_with_same_number() {
        let integer = FHIRInteger {
            value: Some(5),
            ..Default::default()
        };
        let decimal = FHIRDecimal {
            value: Some(5.0),
            ..Default::default()
        };
        let other_decimal = FHIRDecimal {
            value: Some(5.5),
            ..Default::default()
        };

        assert!(equal(&integer, &decimal));
        assert!(!equal(&integer, &other_decimal));
    }

    /// `Reference.type` is the Rust field `type_`: it is compared like any other
    /// element.
    #[test]
    fn test_complex_value_differing_in_an_element_rust_names_otherwise() {
        use haste_fhir_model::types::Reference;

        let reference = |type_: Option<&str>| Reference {
            type_: type_.map(|type_| Box::new(uri(type_))),
            ..Default::default()
        };

        assert!(equal(
            &reference(Some("Patient")),
            &reference(Some("Patient"))
        ));
        assert!(!equal(
            &reference(Some("Patient")),
            &reference(Some("Group"))
        ));
        assert!(!equal(&reference(Some("Patient")), &reference(None)));
        assert!(!equal(&reference(None), &reference(Some("Patient"))));
    }

    #[test]
    fn test_complex_value_with_one_differing_field() {
        let coding = |code: &str| Coding {
            system: Some(Box::new(uri(
                "http://terminology.hl7.org/CodeSystem/observation-category",
            ))),
            code: Some(Box::new(FHIRCode {
                value: Some(code.to_string()),
                ..Default::default()
            })),
            ..Default::default()
        };

        assert!(equal(&coding("vital-signs"), &coding("vital-signs")));
        assert!(!equal(&coding("vital-signs"), &coding("laboratory")));
    }
}
