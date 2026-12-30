pub mod errors;
mod field_key;
pub mod release;

pub use field_key::FieldKey;

/// `json`, the bytes of a JSON document, as text to parse with
/// `serde_json::from_str`: the bytes are checked as UTF-8 once.
/// `serde_json::from_slice` checks every key and every string value on its
/// own instead, a call for each.
///
/// # Errors
///
/// For bytes that are not UTF-8, the error `serde_json` has for them, with the
/// place it finds them.
pub fn json_text(json: &[u8]) -> serde_json::Result<&str> {
    core::str::from_utf8(json).map_err(|_| invalid_utf8(json))
}

/// Not generic, so it is compiled once: the document is read as a value, not
/// as the type that was asked for.
#[cold]
fn invalid_utf8(json: &[u8]) -> serde_json::Error {
    match serde_json::from_slice::<serde_json::Value>(json) {
        Err(error) => error,
        Ok(_) => serde::de::Error::custom("the JSON is not valid UTF-8"),
    }
}

#[cfg(feature = "derive")]
pub mod derive;

#[cfg(test)]
mod tests {
    use super::json_text;
    use std::collections::BTreeMap;

    type Object = BTreeMap<String, String>;

    #[test]
    fn text_is_parsed_as_it_was_from_bytes() {
        let json = r#"{"name":"Zoë \u00e9 \" 名"}"#.as_bytes();
        assert_eq!(
            serde_json::from_str::<Object>(json_text(json).unwrap()).unwrap(),
            serde_json::from_slice::<Object>(json).unwrap()
        );
    }

    /// Bytes that are not UTF-8 are refused with the error reading them as
    /// bytes gave, wherever they are.
    #[test]
    fn bytes_that_are_not_utf8_are_refused_as_before() {
        for json in [
            // In a value, in a key, before and after the document.
            &b"{\"name\":\"a\xffb\"}"[..],
            b"{\"na\xffme\":\"a\"}",
            b"\xff{\"name\":\"a\"}",
            b"{\"name\":\"a\"}\xff",
            // A sequence cut short, and one at the end of the input.
            b"{\"name\":\"a\xe2\x82\"}",
            b"{\"name\":\"a\xe2\x82",
        ] {
            let as_text = json_text(json).unwrap_err().to_string();
            let as_bytes = serde_json::from_slice::<Object>(json)
                .unwrap_err()
                .to_string();
            assert_eq!(as_text, as_bytes, "{json:?}");
        }
    }
}
