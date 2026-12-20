use std::io::{BufReader, Read};

use haste_fhir_model::{Json, terminology::IssueType};
use haste_fhir_operation_error::OperationOutcomeError;

/// `value` as indented JSON, for the terminal or a file. Indented from its
/// JSON value: indenting a resource's own text would compile every resource
/// type's writer again, in this crate, for the indenting.
///
/// # Panics
///
/// Panics if `value` cannot be written as JSON.
pub fn pretty_json<T: Json>(value: &T) -> String {
    value
        .to_json_value()
        .and_then(|json| serde_json::to_string_pretty(&json))
        .expect("Failed to serialize as JSON")
}

pub fn read_stdin(k: &mut String) -> Result<(), OperationOutcomeError> {
    let stdin = std::io::stdin();
    let mut reader = BufReader::new(stdin);

    reader.read_to_string(k).map_err(|e| {
        OperationOutcomeError::error(
            IssueType::exception(),
            format!("Failed to read from stdin: {}", e),
        )
    })?;

    Ok(())
}
