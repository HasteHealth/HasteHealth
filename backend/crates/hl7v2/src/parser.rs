use haste_fhir_model::r4::generated::resources::{
    HL7V2, HL7V2Segments, HL7V2SegmentsFields, HL7V2SegmentsFieldsValue,
    HL7V2SegmentsFieldsValueValue,
};
use haste_fhir_model::r4::generated::terminology::IssueType;
use haste_fhir_model::r4::generated::types::{FHIRId, FHIRString};
use haste_fhir_operation_error::OperationOutcomeError;

#[derive(Debug, Clone)]
pub struct ParsedHL7V2Message(pub HL7V2);

/// Marks an element that holds an empty value. JSON drops an empty string, so
/// without the marker an empty field, component or subcomponent would vanish
/// and shift the positions after it. A value that is not empty needs none.
const EMPTY_VALUE_MARKER: &str = "_non_empty";

fn parse_empty_string(v: String) -> FHIRString {
    let empty = v.is_empty();
    let mut fhir_string: FHIRString = v.into();

    if empty {
        fhir_string.id = Some(EMPTY_VALUE_MARKER.to_string());
    }
    fhir_string
}

fn parse_empty_id(v: String) -> FHIRId {
    let empty = v.is_empty();
    let mut fhir_id: FHIRId = v.into();

    if empty {
        fhir_id.id = Some(EMPTY_VALUE_MARKER.to_string());
    }
    fhir_id
}

/// The separators a message declares in MSH-2, read once per message.
#[derive(Clone, Copy)]
struct Separators {
    component: char,
    repetition: char,
    subcomponent: char,
}

impl Separators {
    /// `encoding_characters` is MSH-2 (`^~\&`): component, repetition, escape
    /// and subcomponent, in that order. One that is missing falls back to the
    /// HL7 default.
    fn new(encoding_characters: &str) -> Self {
        let mut characters = encoding_characters.chars();
        let component = characters.next().unwrap_or('^');
        let repetition = characters.next().unwrap_or('~');
        // Skips the escape character.
        let subcomponent = characters.nth(1).unwrap_or('&');

        Self {
            component,
            repetition,
            subcomponent,
        }
    }
}

fn parse_component(component: &str, separators: Separators) -> HL7V2SegmentsFieldsValueValue {
    if component.contains(separators.subcomponent) {
        HL7V2SegmentsFieldsValueValue {
            value: None,
            subcomponents: Some(
                component
                    .split(separators.subcomponent)
                    .map(|subcomponent| parse_empty_string(subcomponent.to_string()))
                    .collect(),
            ),
        }
    } else {
        HL7V2SegmentsFieldsValueValue {
            value: Some(Box::new(parse_empty_string(component.to_string()))),
            subcomponents: None,
        }
    }
}

fn parse_repetition(repetition: &str, separators: Separators) -> HL7V2SegmentsFieldsValue {
    if repetition.contains(separators.component) {
        HL7V2SegmentsFieldsValue {
            value: None,
            components: Some(
                repetition
                    .split(separators.component)
                    .map(|component| parse_component(component, separators))
                    .collect(),
            ),
        }
    } else {
        HL7V2SegmentsFieldsValue {
            value: Some(parse_component(repetition, separators)),
            components: None,
        }
    }
}

/// Splits one field on the repetition, component and subcomponent
/// separators, in that order. A level whose separator is absent is one
/// value, built without splitting.
fn parse_field(field: &str, separators: Separators) -> HL7V2SegmentsFields {
    if field.contains(separators.repetition) {
        HL7V2SegmentsFields {
            value: None,
            repetitions: Some(
                field
                    .split(separators.repetition)
                    .map(|repetition| parse_repetition(repetition, separators))
                    .collect(),
            ),
        }
    } else {
        HL7V2SegmentsFields {
            value: Some(parse_repetition(field, separators)),
            repetitions: None,
        }
    }
}

impl TryFrom<&str> for ParsedHL7V2Message {
    type Error = OperationOutcomeError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        let mut segments = vec![];

        let segment_lines = value.split(['\r', '\n']).filter(|s| !s.is_empty());

        // A malformed message is a caller error, so every rejection is
        // `invalid` (HTTP 400).
        if !value.starts_with("MSH") {
            return Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Message does not start with MSH segment".to_string(),
            ));
        }

        // `MSH|^~\&|...`: the 4th character is the field separator, and the
        // encoding characters run up to the next one.
        let mut header_chars = value.chars();
        let field_seperator = header_chars.nth(3).ok_or_else(|| {
            OperationOutcomeError::error(
                IssueType::invalid(),
                "Missing field separator".to_string(),
            )
        })?;

        let encoding_characters: String =
            header_chars.take_while(|&c| c != field_seperator).collect();
        if encoding_characters.is_empty() {
            return Err(OperationOutcomeError::error(
                IssueType::invalid(),
                "Missing encoding characters".to_string(),
            ));
        }

        let separators = Separators::new(&encoding_characters);

        for segment in segment_lines {
            let mut segment = segment.split(field_seperator);
            let segment_id = segment.next().ok_or_else(|| {
                OperationOutcomeError::error(IssueType::invalid(), "Missing segment ID".to_string())
            })?;
            let is_header = segment_id == "MSH";

            let segment_fields = segment.enumerate().map(|(index, field)| {
                // MSH-2 holds the encoding characters themselves, so it is
                // kept as one value rather than split on them.
                if is_header && index == 0 {
                    return HL7V2SegmentsFields {
                        value: Some(HL7V2SegmentsFieldsValue {
                            value: Some(HL7V2SegmentsFieldsValueValue {
                                value: Some(Box::new(parse_empty_string(field.to_string()))),
                                subcomponents: None,
                            }),
                            components: None,
                        }),
                        repetitions: None,
                    };
                }

                parse_field(field, separators)
            });

            segments.push(HL7V2Segments {
                id: Box::new(parse_empty_id(segment_id.to_string())),
                fields: Some(segment_fields.collect()),
            });
        }

        Ok(ParsedHL7V2Message(HL7V2 {
            fieldSeparator: Box::new(parse_empty_string(field_seperator.to_string())),
            segments: Some(segments),
            ..Default::default()
        }))
    }
}

#[cfg(test)]
mod tests {
    use crate::serialize::SerializeMessage;

    use super::*;

    #[test]
    fn test_parse_hl7v2_message() {
        let input = std::fs::read_to_string("./test_data/message1.bin").unwrap();

        let result = ParsedHL7V2Message::try_from(input.as_str());

        assert!(result.is_ok());

        let message = result.unwrap().0;
        let segments = message.segments.expect("message should contain segments");
        assert_eq!(segments.len(), 8);

        assert_eq!(segments[1].id.value.as_deref(), Some("SCH"));

        let sch_fields = segments[1]
            .fields
            .clone()
            .expect("SCH should contain fields");
        assert_eq!(sch_fields.len(), 25);
        assert_eq!(
            sch_fields[0]
                .value
                .clone()
                .unwrap()
                .components
                .unwrap()
                .into_iter()
                .map(|c| c.value.unwrap().value.unwrap())
                .collect::<Vec<_>>(),
            vec!["10345".to_string(), "10345".to_string()]
        );

        assert_eq!(segments[2].id.value.as_deref(), Some("PID"));
        assert_eq!(segments[3].id.value.as_deref(), Some("PV1"));
        assert_eq!(segments[4].id.value.as_deref(), Some("RGS"));
        assert_eq!(segments[5].id.value.as_deref(), Some("AIG"));
        assert_eq!(segments[6].id.value.as_deref(), Some("AIL"));
        assert_eq!(segments[7].id.value.as_deref(), Some("AIP"));
    }

    #[test]
    fn round_trip() {
        let input = std::fs::read_to_string("./test_data/message1.bin").unwrap();
        let result = ParsedHL7V2Message::try_from(input.as_str());
        assert!(result.is_ok());

        let message = result.unwrap();
        let serialized: String = (SerializeMessage(&message.0)).into();

        pretty_assertions::assert_eq!(serialized, input);
    }

    #[test]
    fn round_trip_json_serialize() {
        let input = std::fs::read_to_string("./test_data/message1.bin").unwrap();
        let result = ParsedHL7V2Message::try_from(input.as_str());
        assert!(result.is_ok());

        let message = result.unwrap();
        let json = serde_json::to_string_pretty(&message.0).unwrap();
        println!("{json}");
        let deserialized: HL7V2 = serde_json::from_str(&json).unwrap();
        let serialized: String = (SerializeMessage(&deserialized)).into();

        pretty_assertions::assert_eq!(serialized, input);
    }
}
