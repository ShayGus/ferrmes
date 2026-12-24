//! A dictionary of Python, for example a part of the settings. Its keys do not have to be texts.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use serde_json::{Map, Value, json};

/// Whether the value is a dictionary, and not another thing that JSON writes in the same way.
pub(in crate::gateway) fn is_dictionary(value: &Value) -> bool {
    value.as_object().is_some_and(|content| {
        let tag = content.keys().next().filter(|key| key.starts_with('$'));
        tag.is_none_or(|tag| tag == "$map")
    })
}

/// The rows of a dictionary that have a text as the key. Another value has none.
pub(in crate::gateway) fn rows(dictionary: &Value) -> Vec<(&str, &Value)> {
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
pub(in crate::gateway) fn field<'a>(dictionary: &'a Value, key: &str) -> Option<&'a Value> {
    let mut rows = rows(dictionary).into_iter();
    rows.find(|(name, _)| *name == key)
        .map(|(_, value)| value)
        .filter(|value| !value.is_null())
}

/// A dictionary that Rust changes. It keeps the order of the keys, and a key can be a number, such as the id of a chat.
#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::gateway) struct Dictionary(pub(in crate::gateway) Vec<(Value, Value)>);

impl Dictionary {
    /// `None` is another kind of value.
    pub(in crate::gateway) fn of(value: &Value) -> Option<Self> {
        let content = value.as_object().filter(|_| is_dictionary(value))?;
        let row = |row: &Value| Some((row.get(0)?.clone(), row.get(1)?.clone()));
        Some(Self(match content.get("$map").and_then(Value::as_array) {
            Some(rows) => rows.iter().map(row).collect::<Option<_>>()?,
            None => content
                .iter()
                .map(|(key, value)| (key.as_str().into(), value.clone()))
                .collect(),
        }))
    }

    /// The dictionary, or an empty one for another kind of value.
    pub(in crate::gateway) fn or_empty(value: Option<&Value>) -> Self {
        value.and_then(Self::of).unwrap_or_default()
    }

    /// The value of a key, also when it is `None` in Python.
    pub(in crate::gateway) fn get(&self, key: &Value) -> Option<&Value> {
        let row = self.0.iter().find(|(name, _)| name == key);
        row.map(|(_, value)| value)
    }

    pub(in crate::gateway) fn has(&self, key: &str) -> bool {
        self.named(key).is_some()
    }

    /// The value of a key that is a text.
    pub(in crate::gateway) fn named(&self, key: &str) -> Option<&Value> {
        let row = self.0.iter().find(|(name, _)| name == key);
        row.map(|(_, value)| value)
    }

    pub(in crate::gateway) fn set(&mut self, key: Value, value: Value) {
        match self.0.iter_mut().find(|(name, _)| *name == key) {
            Some((_, old)) => *old = value,
            None => self.0.push((key, value)),
        }
    }

    pub(in crate::gateway) fn remove(&mut self, key: &Value) {
        self.0.retain(|(name, _)| name != key);
    }

    /// Adds the rows of another dictionary. They win.
    pub(in crate::gateway) fn update(&mut self, other: Self) {
        for (key, value) in other.0 {
            self.set(key, value);
        }
    }

    /// The dictionary behind a key. Another value there makes place for an empty one, and [`Self::set`] puts it back.
    pub(in crate::gateway) fn part(&self, key: &str) -> Self {
        Self::or_empty(self.named(key))
    }
}

impl From<Dictionary> for Value {
    fn from(Dictionary(rows): Dictionary) -> Self {
        let is_text = |key: &Value| key.as_str().is_some_and(|key| !key.starts_with('$'));
        if !rows.iter().all(|(key, _)| is_text(key)) {
            let rows = rows.into_iter().map(|(key, value)| json!([key, value]));
            return json!({"$map": rows.collect::<Vec<_>>()});
        }
        let text = |key: Value| key.as_str().unwrap_or_default().to_owned();
        let rows = rows.into_iter().map(|(key, value)| (text(key), value));
        Self::Object(rows.collect::<Map<_, _>>())
    }
}

impl Serialize for Dictionary {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        Value::from(self.clone()).serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for Dictionary {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let content = Value::deserialize(deserializer)?;
        Self::of(&content).ok_or_else(|| D::Error::custom("it is no dictionary"))
    }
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
    #[test]
    fn a_dictionary_keeps_its_order_and_its_kind() {
        let mut settings = Dictionary::of(&json!({"b": 1, "a": 2})).unwrap();
        settings.set("b".into(), json!(3));
        settings.update(Dictionary::of(&json!({"c": null})).unwrap());
        settings.remove(&"a".into());
        assert_eq!(Value::from(settings.clone()), json!({"b": 3, "c": null}));
        assert!(settings.has("c") && !settings.has("a"));
        settings.set(json!(-100), json!({}));
        let rows = json!({"$map": [["b", 3], ["c", null], [-100, {}]]});
        assert_eq!(Value::from(settings), rows);
        assert_eq!(Value::from(Dictionary::of(&rows).unwrap()), rows);
        assert_eq!(Dictionary::of(&json!({"$ref": 5})), None);
    }
}
