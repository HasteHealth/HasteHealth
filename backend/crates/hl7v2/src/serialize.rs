use haste_fhir_model::shared::generated::resources::{
    HL7V2, HL7V2Segments, HL7V2SegmentsFields, HL7V2SegmentsFieldsValue,
    HL7V2SegmentsFieldsValueValue,
};

pub struct EncodingInformation {
    pub field_separator: String,
    pub component_separator: String,
    pub repetition_separator: String,
    #[allow(dead_code)]
    pub escape_character: String,
    pub subcomponent_separator: String,
}

/// Writes each item with `separator` between one and the next.
fn write_separated<T>(
    out: &mut String,
    separator: &str,
    items: &[T],
    write: impl Fn(&mut String, &T),
) {
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push_str(separator);
        }
        write(out, item);
    }
}

fn write_component(
    out: &mut String,
    encoding_characters: &EncodingInformation,
    component: &HL7V2SegmentsFieldsValueValue,
) {
    if let Some(subcomponents) = &component.subcomponents {
        write_separated(
            out,
            &encoding_characters.subcomponent_separator,
            subcomponents,
            |out, subcomponent| out.push_str(subcomponent.value.as_deref().unwrap_or_default()),
        );
    } else if let Some(value) = component.value.as_ref().and_then(|s| s.value.as_deref()) {
        out.push_str(value);
    }
}

fn write_repetition(
    out: &mut String,
    encoding_characters: &EncodingInformation,
    repetition: &HL7V2SegmentsFieldsValue,
) {
    if let Some(components) = &repetition.components {
        write_separated(
            out,
            &encoding_characters.component_separator,
            components,
            |out, component| write_component(out, encoding_characters, component),
        );
    } else if let Some(value) = &repetition.value {
        write_component(out, encoding_characters, value);
    }
}

fn write_field(
    out: &mut String,
    encoding_characters: &EncodingInformation,
    field: &HL7V2SegmentsFields,
) {
    if let Some(repetitions) = &field.repetitions {
        write_separated(
            out,
            &encoding_characters.repetition_separator,
            repetitions,
            |out, repetition| write_repetition(out, encoding_characters, repetition),
        );
    } else if let Some(value) = &field.value {
        write_repetition(out, encoding_characters, value);
    }
}

fn write_segment(
    out: &mut String,
    encoding_characters: &EncodingInformation,
    segment: &HL7V2Segments,
) {
    out.push_str(segment.id.value.as_deref().unwrap_or_default());
    out.push_str(&encoding_characters.field_separator);
    write_separated(
        out,
        &encoding_characters.field_separator,
        segment.fields.as_deref().unwrap_or_default(),
        |out, field| write_field(out, encoding_characters, field),
    );
}

/// `None` when the component holds neither a value nor subcomponents.
#[must_use]
pub fn component_to_string(
    encoding_characters: &EncodingInformation,
    component: &HL7V2SegmentsFieldsValueValue,
) -> Option<String> {
    if component.subcomponents.is_none() {
        return component.value.as_ref().and_then(|s| s.value.clone());
    }

    let mut result = String::new();
    write_component(&mut result, encoding_characters, component);
    Some(result)
}

#[must_use]
pub fn segment_field_repetition_to_string(
    encoding_characters: &EncodingInformation,
    segment: &HL7V2SegmentsFieldsValue,
) -> String {
    let mut result = String::new();
    write_repetition(&mut result, encoding_characters, segment);
    result
}

#[must_use]
pub fn segment_field_to_string(
    encoding_characters: &EncodingInformation,
    segment: &HL7V2SegmentsFields,
) -> String {
    let mut result = String::new();
    write_field(&mut result, encoding_characters, segment);
    result
}

#[must_use]
pub fn segment_to_string(
    encoding_characters: &EncodingInformation,
    segment: &HL7V2Segments,
) -> String {
    let mut result = String::new();
    write_segment(&mut result, encoding_characters, segment);
    result
}

fn get_encoding_characters(hl7v2_message: &HL7V2) -> Option<String> {
    let msh = hl7v2_message.segments.as_ref().and_then(|segments| {
        segments
            .iter()
            .find(|s| s.id.value.as_deref() == Some("MSH"))
    })?;

    let encoding_characters_str = msh
        .fields
        .as_ref()
        .and_then(|fields| fields.iter().next())
        .and_then(|field| {
            field.value.as_ref().and_then(|v| {
                v.value
                    .as_ref()
                    .and_then(|s| s.value.as_ref())
                    .and_then(|s| s.value.as_deref())
            })
        })?;

    Some(encoding_characters_str.to_string())
}

pub struct SerializeMessage<'a>(pub &'a HL7V2);

impl<'a> From<SerializeMessage<'a>> for String {
    fn from(value: SerializeMessage<'a>) -> Self {
        let hl7v2_message = value.0;
        let field_separator = hl7v2_message.fieldSeparator.value.as_deref().unwrap_or("|");
        let encoding_characters_str =
            get_encoding_characters(hl7v2_message).unwrap_or("^~\\&".to_string());

        let mut result = String::new();

        let encoding_characters = EncodingInformation {
            field_separator: field_separator.to_string(),
            component_separator: encoding_characters_str
                .chars()
                .nth(0)
                .unwrap_or('^')
                .to_string(),
            repetition_separator: encoding_characters_str
                .chars()
                .nth(1)
                .unwrap_or('~')
                .to_string(),
            escape_character: encoding_characters_str
                .chars()
                .nth(2)
                .unwrap_or('\\')
                .to_string(),

            subcomponent_separator: encoding_characters_str
                .chars()
                .nth(3)
                .unwrap_or('&')
                .to_string(),
        };

        if let Some(segments) = &hl7v2_message.segments {
            write_separated(&mut result, "\n", segments, |out, segment| {
                write_segment(out, &encoding_characters, segment);
            });
        }

        result
    }
}
