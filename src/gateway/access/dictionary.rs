//! A dictionary of Python, for example a part of the settings. Its keys do not have to be texts.

use serde_json::Value;

/// Whether the value is a dictionary, and not another thing that JSON writes in the same way.
pub(super) fn is_dictionary(value: &Value) -> bool {
    value.as_object().is_some_and(|content| {
        let tag = content.keys().next().filter(|key| key.starts_with('$'));
        tag.is_none_or(|tag| tag == "$map")
    })
}

/// The rows of a dictionary that have a text as the key. Another value has none.
pub(super) fn rows(dictionary: &Value) -> Vec<(&str, &Value)> {
    let Some(content) = dictionary.as_object().filter(|_| is_dictionary(dictionary)) else {
        return Vec::new();
    };
    match content.get("$map").and_then(Value::as_array) {
        Some(rows) => rows
            .iter()
            .filter_map(|row| Some((row.get(0)?.as_str()?, row.get(1)?)))
            .collect(),
        None => content
            .iter()
            .map(|(key, value)| (key.as_str(), value))
            .collect(),
    }
}

/// The value of a key. It is `None` in Rust when Python has `None` too, as in `dictionary.get(key)`.
pub(super) fn field<'a>(dictionary: &'a Value, key: &str) -> Option<&'a Value> {
    let mut rows = rows(dictionary).into_iter();
    rows.find(|(name, _)| *name == key)
        .map(|(_, value)| value)
        .filter(|value| !value.is_null())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn only_a_dictionary_has_rows() {
        for value in [
            json!([]),
            json!(null),
            json!({"$ref": 5}),
            json!({"$tuple": []}),
        ] {
            assert!(!is_dictionary(&value) && rows(&value).is_empty(), "{value}");
        }
        assert!(is_dictionary(&json!({})) && is_dictionary(&json!({"$map": []})));
        let numbers = json!({"$map": [[1, "a"], ["b", "c"], ["d", null]]});
        assert_eq!(rows(&numbers).len(), 2);
        assert_eq!(field(&numbers, "b"), Some(&json!("c")));
        assert_eq!((field(&numbers, "d"), field(&numbers, "1")), (None, None));
    }
}
