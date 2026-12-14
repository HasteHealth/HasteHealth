use haste_fhir_model::r4::generated::resources as r4;
use std::{path::Path, sync::Arc};

use haste_fhir_model::terminology::IssueType;
use haste_fhir_operation_error::OperationOutcomeError;
use haste_hl7v2::parser::ParsedHL7V2Message;
use minijinja::{Environment, Template, Value};

mod jinja_extensions;
mod liquid_extensions;

pub enum Input {
    HL7V2(String),
    FHIR(Box<r4::Resource>),
    JSON(serde_json::Value),
}

/// Converts an [`Input`] into a [`minijinja::Value`] suitable for template
/// rendering.
///
/// HL7 v2 messages are parsed and wrapped in a Jinja-compatible object, while
/// FHIR resources and JSON values are converted using Serde serialization.
///
/// # Errors
///
/// Returns an [`OperationOutcomeError`] if the input is an HL7 v2 message that
/// cannot be parsed.
pub fn convert_input(input: Input) -> Result<minijinja::Value, OperationOutcomeError> {
    match input {
        Input::HL7V2(message) => {
            let parsed_message = ParsedHL7V2Message::try_from(message.as_str())?.0;

            Ok(Value::from_dyn_object(Arc::new(
                jinja_extensions::conversions::hl7v2::JHL7V2::new(parsed_message),
            )))
        }
        Input::FHIR(resource) => Ok(minijinja::Value::from(minijinja::value::Serde(resource))),
        Input::JSON(json) => Ok(minijinja::Value::from(minijinja::value::Serde(json))),
    }
}

#[derive(Clone, Copy, Debug)]
pub enum OutputFormat {
    FHIR,
    JSON,
    HL7V2,
}

pub enum Output {
    FHIR(Box<r4::Resource>),
    JSON(serde_json::Value),
    HL7V2(String),
}

// Uses relative path from template directory and strips ending jinja prefix.
fn derive_template_name(template_dir: &Path, path: &Path) -> Option<String> {
    let relative_path = path.strip_prefix(template_dir).unwrap_or(path);
    let Some(template_file_stem) = relative_path.file_stem().and_then(|s| s.to_str()) else {
        eprintln!("Failed to get template name from path: {}", path.display());
        return None;
    };
    let Some(parent) = relative_path.parent() else {
        eprintln!(
            "Failed to get parent directory for template: {}",
            relative_path.display()
        );
        return None;
    };

    let template_name_path = parent.join(template_file_stem);

    let Some(template_name) = template_name_path.to_str() else {
        eprintln!(
            "Failed to convert template name to string: {}",
            template_name_path.display()
        );
        return None;
    };

    Some(template_name.to_string())
}

fn add_template(env: &mut Environment<'_>, template_dir: &Path, path: &Path) -> Option<()> {
    let Ok(template_content) = std::fs::read_to_string(path) else {
        eprintln!("Failed to read template file: {}", path.display());
        return None;
    };

    let Some(template_name) = derive_template_name(template_dir, path) else {
        eprintln!(
            "Failed to derive template name for file: {}",
            path.display()
        );
        return None;
    };

    println!(
        "Adding template '{template_name}' from file: {}",
        path.display()
    );

    if let Err(e) = env.add_template_owned(template_name.clone(), template_content) {
        eprintln!("Failed to add template '{template_name}': {e}");
    }

    Some(())
}

/// The compiled templates [`create_environment`] returns. It is `Send` and
/// `Sync`, so one can be built at startup and shared by every conversion.
pub type TemplateEnvironment<'a> = Environment<'a>;

pub fn create_environment<'a>(template_dir: Option<&str>) -> Environment<'a> {
    let mut env = Environment::new();
    env.add_filter(
        "hl7v2_segments",
        jinja_extensions::filters::hl7v2::hl7v2_segments,
    );

    if let Some(template_dir) = template_dir {
        let template_dir = Path::new(template_dir);
        walkdir::WalkDir::new(template_dir)
            .into_iter()
            .filter_map(std::result::Result::ok)
            .filter(|e| {
                e.file_type().is_file()
                    && e.path()
                        .extension()
                        .is_some_and(|ext| ext == "jinja" || ext == "j2")
            })
            .for_each(|entry| {
                let path = entry.path();
                add_template(&mut env, template_dir, path);
            });
    }

    env
}

/// Renders a template into the requested output format.
///
/// The template is rendered using the provided serializable context and the
/// resulting text is validated or parsed according to `output`.
///
/// - [`OutputFormat::FHIR`] parses the rendered output as a FHIR resource.
/// - [`OutputFormat::JSON`] parses the rendered output as arbitrary JSON.
/// - [`OutputFormat::HL7V2`] validates that the rendered output is a valid
///   HL7 v2 message.
///
/// # Errors
///
/// Returns an [`OperationOutcomeError`] if:
///
/// - template rendering fails,
/// - the rendered output cannot be parsed as the requested format, or
/// - HL7 v2 validation fails.
pub fn transform<S>(
    template: &Template<'_, '_>,
    ctx: S,
    output: &OutputFormat,
) -> Result<Output, OperationOutcomeError>
where
    S: serde::Serialize,
{
    let output_data = template
        .render(minijinja::value::Serde(ctx))
        .map_err(|e| OperationOutcomeError::error(IssueType::invalid(), e.to_string()))?;

    match output {
        OutputFormat::FHIR => Ok(Output::FHIR(serde_json::from_str(&output_data).map_err(
            |e| OperationOutcomeError::error(IssueType::invalid(), e.to_string()),
        )?)),
        OutputFormat::JSON => Ok(Output::JSON(
            serde_json::from_str::<serde_json::Value>(&output_data)
                .map_err(|e| OperationOutcomeError::error(IssueType::invalid(), e.to_string()))?,
        )),
        OutputFormat::HL7V2 => {
            // Verify that the output is a valid HL7v2 message by attempting to parse it.
            ParsedHL7V2Message::try_from(output_data.as_str())?;

            Ok(Output::HL7V2(output_data))
        }
    }
}
