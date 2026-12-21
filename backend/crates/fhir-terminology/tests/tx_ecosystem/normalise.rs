//! What the HL7 terminology test runner does to a response before comparing
//! it: a port of `TxTesterScrubbers.java` and `TxTesterSorters.java`
//! (`org.hl7.fhir.validation/src/main/java/org/hl7/fhir/validation/special/`)
//! of <https://github.com/hapifhir/org.hl7.fhir.core> at commit
//! `144bf9c059c7b74344fb715d4155357cf0f8fc58`, working on the JSON rather
//! than on the Java model.
//!
//! Scrubbing drops what no test asserts (`text`, `meta`, issue `diagnostics`,
//! extensions outside the list the suite checks). Sorting puts the lists
//! whose order a server is free to choose into the order the expected files
//! are written in. Only the actual response goes through either.

use serde_json::{Map, Value};
use std::cmp::Ordering;

/// The extensions a test may assert; any other absolute one is dropped.
const MANAGED_EXTENSIONS: &[&str] = &[
    "http://hl7.org/fhir/StructureDefinition/codesystem-alternate",
    "http://hl7.org/fhir/StructureDefinition/codesystem-conceptOrder",
    "http://hl7.org/fhir/StructureDefinition/codesystem-label",
    "http://hl7.org/fhir/StructureDefinition/coding-sctdescid",
    "http://hl7.org/fhir/StructureDefinition/structuredefinition-standards-status",
    "http://hl7.org/fhir/StructureDefinition/itemWeight",
    "http://hl7.org/fhir/StructureDefinition/rendering-style",
    "http://hl7.org/fhir/StructureDefinition/rendering-xhtml",
    "http://hl7.org/fhir/StructureDefinition/translation",
    "http://hl7.org/fhir/StructureDefinition/valueset-concept-definition",
    "http://hl7.org/fhir/StructureDefinition/valueset-conceptOrder",
    "http://hl7.org/fhir/StructureDefinition/valueset-deprecated",
    "http://hl7.org/fhir/StructureDefinition/valueset-label",
    "http://hl7.org/fhir/StructureDefinition/valueset-supplement",
    "http://hl7.org/fhir/test/CodeSystem/de-multi",
    "http://hl7.org/fhir/test/CodeSystem/en-multi",
    "http://hl7.org/fhir/test/StructureDefinition/unknown-extension-1",
    "http://hl7.org/fhir/test/StructureDefinition/unknown-extension-3",
    "http://hl7.org/fhir/test/StructureDefinition/unknown-extension-4",
    "http://hl7.org/fhir/test/StructureDefinition/unknown-extension-5",
    "http://hl7.org/fhir/test/ValueSet/extensions-bad-supplement",
    "http://hl7.org/fhir/test/ValueSet/simple-all",
    "http://hl7.org/fhir/test/ValueSet/simple-enumerated",
    "http://hl7.org/fhir/StructureDefinition/alternate-code-use",
    "http://hl7.org/fhir/StructureDefinition/alternate-code-status",
    "http://hl7.org/fhir/StructureDefinition/operationoutcome-message-id",
    "http://hl7.org/fhir/test/ValueSet/simple-filter-isa",
    "http://hl7.org/fhir/StructureDefinition/valueset-unclosed",
    "http://hl7.org/fhir/StructureDefinition/valueset-unclosed-reason",
    "http://hl7.org/fhir/StructureDefinition/expansion-issue",
];

/// Scrubs and sorts a response by its `resourceType`, as the tester does for
/// the operations that answer with a `ValueSet` or a `Parameters`, or fail
/// with an `OperationOutcome`.
///
/// # Errors
///
/// When the tester cannot sort the response and so fails the test: its
/// comparison of two expansion entries throws if either has no `code`.
pub fn response(body: &mut Value) -> Result<(), String> {
    match body.get("resourceType").and_then(Value::as_str) {
        Some("ValueSet") => {
            scrub_domain_resource(body);
            sort_value_set(body)?;
        }
        Some("Parameters") => {
            scrub_parameters(body);
            sort_parameters(body);
        }
        // An error is scrubbed and not sorted.
        Some("OperationOutcome") => scrub_operation_outcome(body),
        _ => {}
    }
    Ok(())
}

fn scrub_domain_resource(resource: &mut Value) {
    let value_set = resource.get("resourceType").and_then(Value::as_str) == Some("ValueSet");
    if let Some(resource) = resource.as_object_mut() {
        resource.remove("text");
        resource.remove("meta");
        scrub_extensions(resource, value_set);
    }
}

/// `Utilities.isAbsoluteUrl`.
fn absolute(url: &str) -> bool {
    const ISO: [&str; 6] = [
        "urn:iso:",
        "urn:iso-iec:",
        "urn:iso-cie:",
        "urn:iso-astm:",
        "urn:iso-ieee:",
        "urn:iec:",
    ];
    url.split_once(':').is_some_and(|(scheme, details)| {
        let token = scheme.starts_with(|first: char| first.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '[' | ']'));
        (matches!(scheme, "http" | "https" | "urn" | "file:")
            || (token && scheme == scheme.to_lowercase())
            || ISO.iter().any(|prefix| url.starts_with(prefix)))
            && !details.is_empty()
            && !details.contains(' ')
    })
}

/// Drops the extensions no test asserts from `element` itself.
fn retain_managed(element: &mut Map<String, Value>) {
    if let Some(Value::Array(extensions)) = element.get_mut("extension") {
        extensions.retain(|extension| {
            extension
                .get("url")
                .and_then(Value::as_str)
                .is_none_or(|url| !absolute(url) || MANAGED_EXTENSIONS.contains(&url))
        });
        if extensions.is_empty() {
            element.remove("extension");
        }
    }
}

/// Drops them from `element` and everything under it. A value set's `compose`
/// loses its own and is not gone into.
fn scrub_extensions(element: &mut Map<String, Value>, value_set: bool) {
    retain_managed(element);
    for (name, child) in element.iter_mut() {
        match child {
            Value::Object(child) if value_set && name == "compose" => retain_managed(child),
            Value::Object(child) => scrub_extensions(child, false),
            Value::Array(children) => children
                .iter_mut()
                .filter_map(Value::as_object_mut)
                .for_each(|child| scrub_extensions(child, false)),
            _ => {}
        }
    }
    // A primitive that only carried extensions is gone with them.
    element.retain(|name, child| {
        !(name.starts_with('_') && child.as_object().is_some_and(Map::is_empty))
    });
}

fn scrub_parameters(parameters: &mut Value) {
    let Some(parameters) = parameters.as_object_mut() else {
        return;
    };
    parameters.remove("meta");
    let Some(Value::Array(list)) = parameters.get_mut("parameter") else {
        return;
    };
    list.retain(|parameter| parameter.get("name").and_then(Value::as_str) != Some("diagnostics"));
    for resource in list
        .iter_mut()
        .filter_map(|parameter| parameter.get_mut("resource"))
    {
        match resource.get("resourceType").and_then(Value::as_str) {
            Some("ValueSet") => scrub_domain_resource(resource),
            Some("OperationOutcome") => scrub_operation_outcome(resource),
            Some("Parameters") => scrub_parameters(resource),
            _ => {}
        }
    }
}

/// `diagnostics` is the server's own detail and never asserted. An issue that
/// carried nothing else is dropped, while one issue at least is left.
fn scrub_operation_outcome(outcome: &mut Value) {
    scrub_domain_resource(outcome);
    let Some(Value::Array(issues)) = outcome.get_mut("issue") else {
        return;
    };
    if issues.len() > 1 {
        issues.retain(|issue| issue.get("diagnostics").is_none() || issue.get("details").is_some());
    }
    for issue in issues.iter_mut().filter_map(Value::as_object_mut) {
        issue.remove("diagnostics");
    }
}

fn text<'a>(value: &'a Value, name: &str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn list_mut<'a>(value: &'a mut Value, name: &str) -> Option<&'a mut Vec<Value>> {
    value.get_mut(name).and_then(Value::as_array_mut)
}

/// A stable sort that, unlike `sort_by`, takes an ordering that is not total:
/// the Java sorts designations by language when both have one and by value
/// otherwise.
fn insertion_sort(list: &mut [Value], order: impl Fn(&Value, &Value) -> Ordering) {
    for sorted in 1..list.len() {
        let mut at = sorted;
        while at > 0 && order(&list[at - 1], &list[at]) == Ordering::Greater {
            list.swap(at - 1, at);
            at -= 1;
        }
    }
}

/// Sorts a list of extensions by URL. Java sorts the extensions inside the
/// ones it compares, so a list of one is left as it is.
fn sort_extensions(element: &mut Value) {
    let Some(extensions) = list_mut(element, "extension") else {
        return;
    };
    if extensions.len() > 1 {
        extensions.iter_mut().for_each(sort_extensions);
        extensions.sort_by(|a, b| text(a, "url").cmp(text(b, "url")));
    }
}

/// The value of an element's `value[x]`, when it is a primitive.
fn primitive(element: &Value) -> Option<String> {
    choice(element).and_then(|value| match value {
        Value::String(value) => Some(value.clone()),
        Value::Bool(_) | Value::Number(_) => Some(value.to_string()),
        _ => None,
    })
}

fn choice(element: &Value) -> Option<&Value> {
    element
        .as_object()?
        .iter()
        .find_map(|(name, value)| (name.len() > 5 && name.starts_with("value")).then_some(value))
}

fn part<'a>(parameter: &'a Value, name: &str) -> Option<&'a Value> {
    parameter
        .get("part")?
        .as_array()?
        .iter()
        .find(|part| text(part, "name") == name)
}

fn part_value(parameter: &Value, name: &str) -> String {
    part(parameter, name)
        .and_then(primitive)
        .unwrap_or_default()
        .to_lowercase()
}

/// What a `property` sorts by after its code: its value, or the codes and
/// values of its subproperties when it has none.
fn property_value(parameter: &Value) -> Option<String> {
    if let Some(value) = part(parameter, "value") {
        return primitive(value)
            .or_else(|| {
                let coding = value.get("valueCoding")?;
                Some(format!(
                    "{}|{}",
                    text(coding, "system"),
                    text(coding, "code")
                ))
            })
            .map(|value| value.to_lowercase());
    }
    let subproperties = parameter
        .get("part")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|part| text(part, "name") == "subproperty")
        .filter_map(|sub| {
            let code = part(sub, "code").and_then(primitive)?;
            Some(format!(
                "{}={};",
                code.to_lowercase(),
                property_value(sub).unwrap_or_default()
            ))
        })
        .collect::<String>();
    (!subproperties.is_empty()).then_some(subproperties)
}

fn parameter_order(a: &Value, b: &Value) -> Ordering {
    let name = text(a, "name");
    let by_parts = if name != text(b, "name") {
        Ordering::Equal
    } else if matches!(name, "property" | "subproperty") {
        part_value(a, "code")
            .cmp(&part_value(b, "code"))
            .then_with(|| {
                property_value(a)
                    .unwrap_or_default()
                    .cmp(&property_value(b).unwrap_or_default())
            })
    } else if name == "designation" {
        part_value(a, "language")
            .cmp(&part_value(b, "language"))
            .then_with(|| part_value(a, "value").cmp(&part_value(b, "value")))
    } else if matches!(name, "x-caused-by-unknown-system" | "x-unknown-system") {
        primitive(a)
            .unwrap_or_default()
            .cmp(&primitive(b).unwrap_or_default())
    } else {
        Ordering::Equal
    };
    by_parts.then_with(|| name.cmp(text(b, "name")))
}

/// Sorts a list of parameters and, first, the parts of each.
fn sort_parameter_list(list: &mut [Value]) {
    for parameter in list.iter_mut() {
        sort_extensions(parameter);
        if let Some(parts) = list_mut(parameter, "part") {
            sort_parameter_list(parts);
        }
    }
    list.sort_by(parameter_order);
}

fn issue_order(a: &Value, b: &Value) -> Ordering {
    let expression = |issue: &Value| {
        issue
            .get("expression")
            .and_then(|expressions| expressions.get(0))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let details = |issue: &Value| {
        issue
            .get("details")
            .map(|details| text(details, "text").to_string())
            .unwrap_or_default()
    };
    text(a, "severity")
        .cmp(text(b, "severity"))
        .then_with(|| text(a, "code").cmp(text(b, "code")))
        .then_with(|| expression(a).cmp(&expression(b)))
        .then_with(|| details(a).cmp(&details(b)))
}

fn sort_parameters(parameters: &mut Value) {
    let Some(list) = list_mut(parameters, "parameter") else {
        return;
    };
    sort_parameter_list(list);
    for parameter in list.iter_mut() {
        let message = text(parameter, "name") == "message";
        if let Some(resource) = parameter.get_mut("resource") {
            match resource.get("resourceType").and_then(Value::as_str) {
                Some("OperationOutcome") => {
                    if let Some(issues) = list_mut(resource, "issue") {
                        issues.sort_by(issue_order);
                    }
                }
                Some("Parameters") => sort_parameters(resource),
                _ => {}
            }
        }
        // Several messages come joined in one string, in the server's order.
        // Whatever primitive carried them, the tester puts a string back.
        if message
            && let Some(parameter) = parameter.as_object_mut()
            && let Some((key, joined)) = parameter.iter().find_map(|(key, value)| {
                let joined = value.as_str().filter(|value| value.contains("; "))?;
                (key.len() > 5 && key.starts_with("value")).then(|| (key.clone(), joined))
            })
        {
            let mut messages = joined.split("; ").collect::<Vec<_>>();
            messages.sort_unstable();
            let sorted = Value::String(messages.join("; "));
            parameter.remove(&key);
            parameter.insert("valueString".to_string(), sorted);
        }
    }
}

/// Sorts expansion entries by code, as the tester's `ContainsSorter` does. It
/// compares `getCode()` of both, so two or more entries of which one has no
/// code are a `NullPointerException` there.
fn sort_by_code(entries: &mut [Value]) -> Result<(), String> {
    if entries.len() > 1 && entries.iter().any(|entry| entry.get("code").is_none()) {
        return Err(
            "an expansion entry without a code beside others: the tester cannot sort them"
                .to_string(),
        );
    }
    entries.sort_by(|a, b| text(a, "code").cmp(text(b, "code")));
    Ok(())
}

fn sort_contains(contains: &mut Value) -> Result<(), String> {
    if let Some(nested) = list_mut(contains, "contains") {
        sort_by_code(nested)?;
    }
    sort_extensions(contains);
    if let Some(designations) = list_mut(contains, "designation") {
        insertion_sort(designations, |a, b| {
            match (a.get("language"), b.get("language")) {
                (Some(_), Some(_)) => text(a, "language").cmp(text(b, "language")),
                _ => text(a, "value").cmp(text(b, "value")),
            }
        });
    }
    if let Some(properties) = list_mut(contains, "property") {
        properties.sort_by(|a, b| text(a, "code").cmp(text(b, "code")));
    }
    list_mut(contains, "contains")
        .into_iter()
        .flatten()
        .try_for_each(sort_contains)
}

fn sort_value_set(value_set: &mut Value) -> Result<(), String> {
    sort_extensions(value_set);
    let Some(expansion) = value_set.get_mut("expansion") else {
        return Ok(());
    };
    if let Some(parameters) = list_mut(expansion, "parameter") {
        if parameters.len() > 1 {
            parameters.iter_mut().for_each(sort_extensions);
        }
        parameters.sort_by(|a, b| {
            text(a, "name").cmp(text(b, "name")).then_with(|| {
                primitive(a)
                    .unwrap_or_default()
                    .cmp(&primitive(b).unwrap_or_default())
            })
        });
    }
    if let Some(properties) = list_mut(expansion, "property") {
        // A property without a URI sorts first.
        properties.sort_by(|a, b| {
            a.get("uri")
                .and_then(Value::as_str)
                .cmp(&b.get("uri").and_then(Value::as_str))
                .then_with(|| text(a, "code").cmp(text(b, "code")))
        });
    }
    sort_extensions(expansion);
    let Some(contains) = list_mut(expansion, "contains") else {
        return Ok(());
    };
    sort_by_code(contains)?;
    contains.iter_mut().try_for_each(sort_contains)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_value_set_loses_what_no_test_asserts_and_is_sorted_by_code() {
        let mut body = json!({
            "resourceType": "ValueSet",
            "meta": {"versionId": "1"},
            "text": {"status": "generated"},
            "extension": [
                {"url": "http://example.org/own", "valueString": "x"},
                {"url": "http://hl7.org/fhir/StructureDefinition/valueset-supplement", "valueCanonical": "s"}
            ],
            "expansion": {
                "parameter": [
                    {"name": "used-codesystem", "valueUri": "b"},
                    {"name": "excludeNested", "valueBoolean": true},
                    {"name": "used-codesystem", "valueUri": "a"}
                ],
                "contains": [
                    {"code": "b", "contains": [{"code": "z"}, {"code": "y"}]},
                    {"code": "a", "designation": [
                        {"language": "en", "value": "two"},
                        {"language": "de", "value": "one"}
                    ]}
                ]
            }
        });
        response(&mut body).unwrap();
        assert_eq!(
            body,
            json!({
                "resourceType": "ValueSet",
                "extension": [
                    {"url": "http://hl7.org/fhir/StructureDefinition/valueset-supplement", "valueCanonical": "s"}
                ],
                "expansion": {
                    "parameter": [
                        {"name": "excludeNested", "valueBoolean": true},
                        {"name": "used-codesystem", "valueUri": "a"},
                        {"name": "used-codesystem", "valueUri": "b"}
                    ],
                    "contains": [
                        {"code": "a", "designation": [
                            {"language": "de", "value": "one"},
                            {"language": "en", "value": "two"}
                        ]},
                        {"code": "b", "contains": [{"code": "y"}, {"code": "z"}]}
                    ]
                }
            })
        );
    }

    #[test]
    fn parameters_sort_by_name_and_messages_within_one_string() {
        let mut body = json!({
            "resourceType": "Parameters",
            "parameter": [
                {"name": "result", "valueBoolean": false},
                {"name": "message", "valueString": "b is wrong; a is wrong"},
                {"name": "diagnostics", "valueString": "internal"},
                {"name": "property", "part": [
                    {"name": "value", "valueCode": "x"}, {"name": "code", "valueCode": "status"}
                ]},
                {"name": "property", "part": [
                    {"name": "code", "valueCode": "parent"}, {"name": "value", "valueCode": "p"}
                ]},
                {"name": "issues", "resource": {"resourceType": "OperationOutcome", "issue": [
                    {"severity": "warning", "code": "invalid", "diagnostics": "d"},
                    {"severity": "error", "code": "code-invalid", "details": {"text": "t"}}
                ]}}
            ]
        });
        response(&mut body).unwrap();
        let names = body["parameter"]
            .as_array()
            .unwrap()
            .iter()
            .map(|parameter| text(parameter, "name"))
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            ["issues", "message", "property", "property", "result"]
        );
        assert_eq!(
            body["parameter"][1]["valueString"],
            "a is wrong; b is wrong"
        );
        assert_eq!(body["parameter"][2]["part"][0]["valueCode"], "parent");
        assert_eq!(body["parameter"][3]["part"][1]["valueCode"], "x");
        let issues = body["parameter"][0]["resource"]["issue"]
            .as_array()
            .unwrap();
        assert_eq!(issues.len(), 1);
        assert_eq!(issues[0]["severity"], "error");
    }

    #[test]
    fn an_outcome_keeps_an_issue_that_only_had_diagnostics_when_it_is_the_only_one() {
        let mut body = json!({"resourceType": "OperationOutcome", "text": {}, "issue": [
            {"severity": "error", "code": "not-found", "diagnostics": "internal"}
        ]});
        response(&mut body).unwrap();
        assert_eq!(
            body,
            json!({"resourceType": "OperationOutcome", "issue": [
                {"severity": "error", "code": "not-found"}
            ]})
        );
    }
}
