//! How the HL7 terminology test runner decides that a response is the
//! expected one: a port of the JSON comparison in `CompareUtilities.java`
//! (`org.hl7.fhir.services/src/main/java/org/hl7/fhir/services/testing/`) of
//! <https://github.com/hapifhir/org.hl7.fhir.core> at commit
//! `144bf9c059c7b74344fb715d4155357cf0f8fc58`, with the regular expressions of
//! `org.hl7.fhir.utilities/.../regex/RegexConstants.java`.
//!
//! The expected response is a template. Its strings may be control words
//! (`$uuid$`, `$instant$`, `$choice:a|b$`, `$fragments:a|b$`,
//! `$external:name:fragments$` and the rest), and its objects may carry
//! `$optional$`, `$only$`, `$optional-properties$` and `$count-arrays$`.
//! Arrays compare in order; the caller sorts the actual response first.
//!
//! Two strings that differ are still the same when both are Base64 of the
//! same bytes, as in the Java (`BaseTestingUtilities.unBase64`). The runner
//! has no externals file, so an `$external$` string is checked against its
//! fragments only, as the Java does without one. An unknown `$word$` is a
//! difference here and an `Error` there, and `$semver$` follows semver.org
//! rather than the Java's `SemverParser`: `DIFFERENCES.md` lists these with
//! the rest of what the runner does not share with the tester.

use regex::Regex;
use serde_json::{Map, Value};
use std::sync::LazyLock;

/// The first difference found, as the Java words it.
pub type Difference = Option<String>;

const DATE: &str =
    "([0-9]([0-9]([0-9][1-9]|[1-9]0)|[1-9]00)|[1-9]000)-(0[1-9]|1[0-2])-(0[1-9]|[1-2][0-9]|3[0-1])";
const TIME: &str = "T([01][0-9]|2[0-3]):[0-5][0-9]:([0-5][0-9]|60)(\\.[0-9]{1,9})?(Z|(\\+|-)((0[0-9]|1[0-3]):[0-5][0-9]|14:00))";

fn whole(pattern: &str) -> Regex {
    Regex::new(&format!("^(?:{pattern})$")).expect("a pattern written in this file")
}

static INSTANT: LazyLock<Regex> = LazyLock::new(|| whole(&format!("{DATE}{TIME}")));
static DATE_TIME: LazyLock<Regex> = LazyLock::new(|| whole(&format!("{DATE}({TIME})?")));
static UUID: LazyLock<Regex> = LazyLock::new(|| {
    whole("urn:uuid:[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
});
static ID: LazyLock<Regex> = LazyLock::new(|| whole("[A-Za-z0-9\\-\\.]{1,64}"));
// The Java pattern ends in `[[:blank:|:blank:]]`, which Java reads as the
// characters of `:blank|`, not as a POSIX class.
static URL: LazyLock<Regex> = LazyLock::new(|| {
    whole("(((https?)://)(%[0-9A-Fa-f]{2}|[-()_.!~*';/?:@&=+$,A-Za-z0-9])+)([).!';/?:,][:blank|])?")
});
static TOKEN: LazyLock<Regex> = LazyLock::new(|| whole("[0-9a-zA-Z_][0-9a-zA-Z_\\.\\-]*"));
static SEMVER: LazyLock<Regex> = LazyLock::new(|| {
    whole(
        "(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)\\.(0|[1-9][0-9]*)(-[0-9A-Za-z.\\-]+)?(\\+[0-9A-Za-z.\\-]+)?",
    )
});

/// The bytes of `text` when, whitespace aside, it is Base64, and none
/// otherwise: `BaseTestingUtilities.unBase64(text, true, false)`. Unused
/// trailing bits are dropped, as the Java's decoder drops them.
fn un_base64(text: &str) -> Vec<u8> {
    let stripped = text
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect::<Vec<_>>();
    let data = stripped
        .iter()
        .position(|byte| *byte == b'=')
        .unwrap_or(stripped.len());
    let sextet = |byte: &u8| match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let padded = stripped[data..].iter().all(|byte| *byte == b'=');
    let Some(sextets) = stripped[..data]
        .iter()
        .map(sextet)
        .collect::<Option<Vec<_>>>()
    else {
        return Vec::new();
    };
    if stripped.is_empty() || stripped.len() % 4 != 0 || !padded {
        return Vec::new();
    }
    sextets
        .chunks(4)
        .flat_map(|chunk| {
            let bits = chunk
                .iter()
                .fold(0u32, |bits, sextet| (bits << 6) | u32::from(*sextet))
                << (6 * (4 - chunk.len()));
            let [_, first, second, third] = bits.to_be_bytes();
            [first, second, third].into_iter().take(chunk.len() * 6 / 8)
        })
        .collect()
}

/// Compares a response with the expected one for a run in `modes` against a
/// server of FHIR `version`.
pub struct Comparer<'a> {
    pub modes: &'a [&'a str],
    pub version: &'a str,
}

impl Comparer<'_> {
    /// `None` when `actual` is a response `expected` describes.
    pub fn compare(&self, expected: &Value, actual: &Value) -> Difference {
        match (expected, actual) {
            (Value::Object(expected), Value::Object(actual)) => self.objects("", expected, actual),
            _ => Some("a response is a JSON object".to_string()),
        }
    }

    fn objects(
        &self,
        path: &str,
        expected: &Map<String, Value>,
        actual: &Map<String, Value>,
    ) -> Difference {
        let optionals = optionals(expected);
        let count_only = strings(expected.get("$count-arrays$"));
        for (name, value) in actual {
            if name == "fhir_comments" {
                continue;
            }
            match expected.get(name) {
                Some(expected) if self.prohibited(expected) => {
                    return Some(format!(
                        "properties differ at {path}: prohibited property {name}"
                    ));
                }
                Some(expected) => {
                    let difference = self.nodes(
                        &format!("{path}.{name}"),
                        expected,
                        value,
                        count_only.contains(&name.as_str()),
                    );
                    if difference.is_some() {
                        return difference;
                    }
                }
                None if !optionals.contains(&name.as_str()) => {
                    return Some(format!(
                        "properties differ at {path}: unexpected property {name}"
                    ));
                }
                None => {}
            }
        }
        expected
            .iter()
            .find(|(name, value)| {
                let optional = matches!(name.as_str(), "fhir_comments" | "$optional$" | "$only$")
                    || optionals.contains(&"*")
                    || optionals.contains(&name.as_str());
                !optional
                    && !self.prohibited(value)
                    && !actual.contains_key(name.as_str())
                    && !self.all_optional(value)
            })
            .map(|(name, _)| format!("properties differ at {path}: missing property {name}"))
    }

    fn nodes(&self, path: &str, expected: &Value, actual: &Value, count_only: bool) -> Difference {
        match (expected, actual) {
            (Value::Object(expected), Value::Object(actual)) => {
                self.objects(path, expected, actual)
            }
            (Value::Array(expected), Value::Array(actual)) => {
                self.arrays(path, expected, actual, count_only)
            }
            (Value::Bool(expected), Value::Bool(actual)) => (expected != actual)
                .then(|| differ("boolean property values differ", path, expected, actual)),
            (Value::String(expected), Value::String(actual)) => {
                let same = (actual.contains("<div") && expected.contains("<div"))
                    || self.matches(actual, expected)
                    || {
                        let (actual, expected) = (un_base64(actual), un_base64(expected));
                        !actual.is_empty() && actual == expected
                    };
                (!same).then(|| differ("string property values differ", path, expected, actual))
            }
            (Value::Number(expected), Value::Number(actual)) => (expected.to_string()
                != actual.to_string())
            .then(|| differ("number property values differ", path, expected, actual)),
            (Value::Null, Value::Null) => None,
            (Value::Object(_) | Value::Array(_), _) | (_, Value::Object(_) | Value::Array(_)) => {
                Some(format!("properties differ at {path}"))
            }
            _ => Some(differ("property types differ", path, expected, actual)),
        }
    }

    fn arrays(
        &self,
        path: &str,
        expected: &[Value],
        actual: &[Value],
        count_only: bool,
    ) -> Difference {
        // An item of another version or mode must not be there at all.
        for item in expected.iter().filter(|item| self.prohibited(item)) {
            if let Some(index) = actual.iter().position(|actual| {
                self.nodes(&format!("{path}[]"), item, actual, false)
                    .is_none()
            }) {
                return Some(format!("prohibited item found at {path}[{index}]"));
            }
        }
        let expected = expected
            .iter()
            .filter(|item| !self.prohibited(item))
            .collect::<Vec<_>>();
        let optional = expected.iter().filter(|item| self.optional(item)).count();
        if count_only {
            return (actual.len() != expected.len()).then(|| {
                differ(
                    "array item count differs",
                    path,
                    &expected.len(),
                    &actual.len(),
                )
            });
        }
        if actual.len() > expected.len() || actual.len() < expected.len() - optional {
            return Some(differ(
                "array item count differs",
                path,
                &expected.len(),
                &actual.len(),
            ));
        }
        let mut next = 0;
        for (index, item) in expected.iter().enumerate() {
            let Some(candidate) = actual.get(next) else {
                // What is left of the expected array may only be optional.
                return (index < expected.len() - optional || !self.optional(item)).then(|| {
                    format!(
                        "One or more array items did not match at {path} starting at index {index}"
                    )
                });
            };
            match self.nodes(&format!("{path}[{index}]"), item, candidate, false) {
                None => next += 1,
                Some(_) if self.optional(item) => {}
                difference => return difference,
            }
        }
        (next < actual.len())
            .then(|| format!("Unexpected Node found in array at '{path}' at index {next}"))
    }

    /// `$only$` with a filter that does not pass: the item belongs to another
    /// version or mode.
    fn prohibited(&self, expected: &Value) -> bool {
        expected
            .get("$only$")
            .and_then(Value::as_str)
            .is_some_and(|filter| !self.passes(filter))
    }

    fn optional(&self, expected: &Value) -> bool {
        self.prohibited(expected)
            || match expected.get("$optional$") {
                Some(Value::String(filter)) => self.passes(filter),
                Some(Value::Bool(optional)) => *optional,
                _ => false,
            }
    }

    /// An array whose every object is marked optional may be left out whole.
    fn all_optional(&self, expected: &Value) -> bool {
        expected.as_array().is_some_and(|items| {
            items
                .iter()
                .filter(|item| item.is_object())
                .all(|item| item.get("$optional$").is_some() || self.prohibited(item))
        })
    }

    /// Whether an `$optional$` or `$only$` filter holds for this run.
    pub fn passes(&self, filter: &str) -> bool {
        if let Some(mode) = filter.strip_prefix('!') {
            !self.modes.contains(&mode)
        } else if filter.starts_with("warning:") {
            true
        } else if let Some(version) = filter.strip_prefix("version:") {
            self.version.starts_with(version)
        } else {
            self.modes.contains(&filter)
        }
    }

    fn matches(&self, actual: &str, expected: &str) -> bool {
        let Some(word) = expected
            .strip_prefix('$')
            .and_then(|rest| rest.strip_suffix('$'))
        else {
            return actual == expected.replace("$version$", self.version);
        };
        let all_in = |fragments: &str| {
            let actual = actual.to_lowercase();
            fragments
                .split('|')
                .all(|fragment| actual.contains(&fragment.to_lowercase()))
        };
        if let Some(choices) = word.strip_prefix("choice:") {
            choices.split('|').any(|choice| choice == actual)
        } else if let Some(fragments) = word.strip_prefix("fragments:") {
            all_in(fragments)
        } else if let Some(external) = word.strip_prefix("external:") {
            // `name` or `name:fragments`; no externals file names the wording.
            external
                .split_once(':')
                .is_none_or(|(_, fragments)| all_in(fragments))
        } else {
            match word {
                "" => expected == "$$",
                "instant" => INSTANT.is_match(actual),
                "date" => DATE_TIME.is_match(actual),
                "uuid" => UUID.is_match(actual),
                "string" => actual == actual.trim(),
                "id" => ID.is_match(actual),
                "url" => URL.is_match(actual),
                "token" => TOKEN.is_match(actual),
                "semver" => SEMVER.is_match(actual),
                "version" => actual == self.version,
                _ => false,
            }
        }
    }
}

fn differ(
    what: &str,
    path: &str,
    expected: &dyn std::fmt::Display,
    actual: &dyn std::fmt::Display,
) -> String {
    format!("{what} at {path}: expected {expected}, found {actual}")
}

fn strings(list: Option<&Value>) -> Vec<&str> {
    list.and_then(Value::as_array)
        .map(|items| items.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default()
}

/// The properties the actual object may have beyond the expected ones, and
/// the expected ones it may leave out.
fn optionals(expected: &Map<String, Value>) -> Vec<&str> {
    expected
        .get("$optional-properties$")
        .map(|listed| {
            ["$optional-properties$", "$count-arrays$"]
                .into_iter()
                .chain(strings(Some(listed)))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const GENERAL: Comparer<'static> = Comparer {
        modes: &["general"],
        version: "4.0.1",
    };

    fn same(expected: &Value, actual: &Value) -> bool {
        GENERAL.compare(expected, actual).is_none()
    }

    #[test]
    fn control_words_match_by_pattern() {
        let expected = json!({
            "id": "$id$", "when": "$instant$", "ref": "$uuid$", "any": "$$",
            "one": "$choice:a|b$", "text": "$fragments:Unknown|code$",
            "message": "$external:1:not found$", "wording": "$external:2$",
            "version": "v$version$"
        });
        let actual = json!({
            "id": "abc-1.2", "when": "2024-01-02T03:04:05.123Z",
            "ref": "urn:uuid:01234567-89ab-cdef-0123-456789abcdef", "any": "whatever",
            "one": "b", "text": "unknown CODE 'x'", "message": "Code Not Found",
            "wording": "anything", "version": "v4.0.1"
        });
        assert!(same(&expected, &actual));
        for (name, wrong) in [
            ("id", "has space"),
            ("when", "2024-01-02"),
            ("ref", "01234567-89ab-cdef-0123-456789abcdef"),
            ("one", "c"),
            ("text", "unknown"),
            ("message", "missing"),
            ("version", "v5.0"),
        ] {
            let mut actual = actual.clone();
            actual[name] = json!(wrong);
            assert!(!same(&expected, &actual), "{name}");
        }
    }

    #[test]
    fn strings_that_are_the_same_base64_bytes_are_the_same() {
        assert_eq!(un_base64("aGVsbG8="), b"hello");
        assert_eq!(un_base64("aGVs\nbG8="), b"hello");
        assert_eq!(un_base64("aGVsbG9="), b"hello");
        assert!(un_base64("hello").is_empty());
        assert!(un_base64("aGV=bG8=").is_empty());
        assert!(same(
            &json!({"data": "aGVsbG8="}),
            &json!({"data": "aGVs bG8="})
        ));
        assert!(!same(
            &json!({"data": "aGVsbG8="}),
            &json!({"data": "aGVsbG8h"})
        ));
        // Text that is not Base64 has no bytes, and no bytes are never the same.
        assert!(!same(&json!({"data": "a b"}), &json!({"data": "ab"})));
    }

    #[test]
    fn properties_are_exact_unless_listed_as_optional() {
        let expected = json!({"a": 1, "b": true, "$optional-properties$": ["b", "c"]});
        assert!(same(&expected, &json!({"a": 1})));
        assert!(same(&expected, &json!({"a": 1, "b": true, "c": "extra"})));
        assert!(!same(&expected, &json!({"a": 1, "d": 2})));
        assert!(!same(&expected, &json!({"b": true})));
        assert!(!same(&expected, &json!({"a": 1.0})));
        assert!(!same(&expected, &json!({"a": "1"})));
    }

    #[test]
    fn arrays_compare_in_order_and_skip_optional_items() {
        let expected = json!({"list": [
            {"name": "a"},
            {"name": "b", "$optional$": true},
            {"name": "c"},
            {"name": "d", "$optional$": "!tx.fhir.org"}
        ]});
        let list = |names: &[&str]| json!({"list": names.iter().map(|name| json!({"name": name})).collect::<Vec<_>>()});
        assert!(same(&expected, &list(&["a", "b", "c", "d"])));
        assert!(same(&expected, &list(&["a", "c"])));
        assert!(same(&expected, &list(&["a", "c", "d"])));
        assert!(!same(&expected, &list(&["c", "a"])));
        assert!(!same(&expected, &list(&["a"])));
        assert!(!same(&expected, &list(&["a", "c", "e"])));
        assert!(!same(&expected, &list(&["a", "b", "c", "d", "e"])));
    }

    #[test]
    fn an_item_of_another_version_must_be_absent() {
        let expected = json!({"list": [
            {"name": "r4", "$only$": "version:4"},
            {"name": "r5", "$only$": "version:5"}
        ]});
        assert!(same(&expected, &json!({"list": [{"name": "r4"}]})));
        assert!(!same(
            &expected,
            &json!({"list": [{"name": "r4"}, {"name": "r5"}]})
        ));
        assert!(!same(&expected, &json!({"list": []})));
        // An array that is optional throughout may be missing.
        let optional = json!({"list": [{"name": "x", "$optional$": true}]});
        assert!(same(&optional, &json!({})));
    }

    #[test]
    fn a_counted_array_compares_by_length() {
        let expected = json!({"list": [{"a": 1}, {"a": 2}], "$count-arrays$": ["list"],
            "$optional-properties$": []});
        assert!(same(&expected, &json!({"list": [{"z": 9}, {"y": 8}]})));
        assert!(!same(&expected, &json!({"list": [{"a": 1}]})));
    }
}
