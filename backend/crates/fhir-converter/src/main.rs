use haste_fhir_model::{FHIRRelease, Json};
use std::{collections::HashMap, io::Read};

use clap::{Arg, Command};
use haste_fhir_converter::{
    Input, Output, OutputFormat, convert_input, create_environment, transform,
};
use minijinja::Value;

#[derive(Clone, Copy, Debug)]
enum InputType {
    HL7V2,
    Fhir,
    Json,
}

fn parse_input_type(value: &str) -> Result<InputType, String> {
    match value.to_ascii_lowercase().as_str() {
        "hl7v2" => Ok(InputType::HL7V2),
        "fhir" => Ok(InputType::Fhir),
        "json" => Ok(InputType::Json),
        _ => Err("invalid input type; expected one of: hl7v2, fhir, json".to_string()),
    }
}

fn parse_output_type(value: &str) -> Result<InputType, String> {
    parse_input_type(value)
        .map_err(|_| "invalid output type; expected one of: hl7v2, fhir, json".to_string())
}

/// The release a FHIR input or output is read as, by its name: `r4`.
fn parse_release(value: &str) -> Result<FHIRRelease, String> {
    FHIRRelease::ALL
        .iter()
        .copied()
        .find(|release| release.name() == value.to_ascii_lowercase())
        .ok_or_else(|| {
            let names: Vec<&str> = FHIRRelease::ALL.iter().map(|r| r.name()).collect();
            format!(
                "invalid FHIR release; expected one of: {}",
                names.join(", ")
            )
        })
}

fn read_stdin() -> Result<String, std::io::Error> {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    Ok(input)
}

fn parse_input_value(
    input_type: InputType,
    release: FHIRRelease,
    raw_input: String,
) -> Result<Input, String> {
    match input_type {
        InputType::HL7V2 => Ok(Input::HL7V2(raw_input)),
        InputType::Fhir => release
            .parse_any_type(raw_input.as_bytes())
            .map(Box::new)
            .map(Input::FHIR)
            .map_err(|e| format!("failed to parse FHIR input: {e}")),
        InputType::Json => serde_json::from_str::<serde_json::Value>(&raw_input)
            .map(Input::JSON)
            .map_err(|e| format!("failed to parse JSON input: {e}")),
    }
}

/// The program's arguments.
fn arguments() -> Command {
    Command::new("haste-fhir-converter")
        .about("Transforms template input from one format to another")
        .arg(
            Arg::new("template")
                .long("template")
                .short('t')
                .required(true)
                .value_name("TEMPLATE")
                .help("Template string used for transformation"),
        )
        .arg(
            Arg::new("template-directory")
                .long("template-directory")
                .short('d')
                .value_name("TEMPLATE_DIRECTORY")
                .help("Directory containing template files"),
        )
        .arg(
            Arg::new("input-type")
                .long("input-type")
                .required(true)
                .value_name("TYPE")
                .value_parser(parse_input_type)
                .help("Input type: hl7v2, fhir, json"),
        )
        .arg(
            Arg::new("output-type")
                .long("output-type")
                .required(true)
                .value_name("TYPE")
                .value_parser(parse_output_type)
                .help("Output type: hl7v2, fhir, json"),
        )
        .arg(
            Arg::new("fhir-release")
                .long("fhir-release")
                .value_name("RELEASE")
                .default_value(FHIRRelease::ALL[0].name())
                .value_parser(parse_release)
                .help("FHIR release a fhir input or output is read as"),
        )
        .arg(
            Arg::new("input")
                .long("input")
                .short('i')
                .value_name("INPUT")
                .help("Raw input content. If omitted, stdin is used"),
        )
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let command = arguments().get_matches();

    let main_template_id = command
        .get_one::<String>("template")
        .expect("template is required");

    let template_directory = command
        .get_one::<String>("template-directory")
        .expect("template-directory is required");

    let input_type = command
        .get_one::<InputType>("input-type")
        .expect("input-type is required");

    let release = *command
        .get_one::<FHIRRelease>("fhir-release")
        .expect("fhir-release has a default");

    let output_type = match command
        .get_one::<InputType>("output-type")
        .expect("output-type is required")
    {
        InputType::HL7V2 => OutputFormat::HL7V2,
        InputType::Fhir => OutputFormat::FHIR(release),
        InputType::Json => OutputFormat::JSON,
    };

    let raw_input = match command.get_one::<String>("input") {
        Some(input) => input.clone(),
        None => read_stdin()?,
    };

    let input = parse_input_value(*input_type, release, raw_input)?;
    let converted_input = convert_input(input).map_err(|e| e.to_string())?;

    let mut context = HashMap::<&str, Value>::new();
    context.insert("input", converted_input.clone());

    match input_type {
        InputType::HL7V2 => {
            context.insert("hl7v2", converted_input);
        }
        InputType::Fhir => {
            context.insert("fhir", converted_input);
        }
        InputType::Json => {
            context.insert("json", converted_input);
        }
    }

    let env = create_environment(Some(template_directory));
    let template = env
        .get_template(main_template_id)
        .map_err(|e| e.to_string())?;

    let output = transform(&template, context, &output_type).map_err(|e| e.to_string())?;

    match output {
        Output::FHIR(resource) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&resource.to_json_value()?)?
            );
        }
        Output::JSON(json) => {
            println!("{}", serde_json::to_string_pretty(&json)?);
        }
        Output::HL7V2(message) => {
            println!("{message}");
        }
    }

    Ok(())
}
