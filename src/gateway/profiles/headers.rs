//! The headers of an HTTP request.

use std::fmt;

use serde::{
    Deserialize, Deserializer,
    de::{self, MapAccess, Visitor},
};
use serde_json::{Map, Value};

/// The headers in the order of the request. Upper and lower case of a name are the same.
#[derive(Clone, Debug, Default)]
pub(super) struct Headers(Vec<(String, HeaderText)>);

impl Headers {
    /// The first value with this name.
    pub(super) fn get(&self, name: &str) -> Option<&HeaderText> {
        self.0
            .iter()
            .find_map(|(other, value)| other.eq_ignore_ascii_case(name).then_some(value))
    }

    /// The result of `dict(headers)`: here, the case of a name counts. `None` means that a value is no text.
    pub(super) fn as_dictionary(&self) -> Option<Map<String, Value>> {
        let names = self.0.iter().map(|(name, _)| name);
        names
            .map(|name| Some((name.clone(), self.get(name)?.text()?.into())))
            .collect()
    }

    /// The first value with this name, or `None` if it is empty.
    pub(super) fn filled(&self, name: &str) -> Option<&HeaderText> {
        self.get(name).filter(|value| !value.bytes().is_empty())
    }
}

/// The value of a header. A client can send bytes that are no text, and then Python has half of a surrogate pair for
/// each of them. So these are the bytes of `text.encode(errors="surrogatepass")`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HeaderText(Vec<u8>);

impl HeaderText {
    pub(super) fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// `None` if the value is no text.
    pub(super) fn text(&self) -> Option<&str> {
        str::from_utf8(&self.0).ok()
    }
}

impl<'de> Deserialize<'de> for HeaderText {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Text;

        impl Visitor<'_> for Text {
            type Value = HeaderText;

            fn expecting(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
                to.write_str("the value of a header")
            }

            fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<HeaderText, E> {
                Ok(HeaderText(bytes.to_vec()))
            }
        }

        from.deserialize_bytes(Text)
    }
}

/// A test of Hermes gives a plain dictionary. The headers of `aiohttp` come as a list of pairs.
impl<'de> Deserialize<'de> for Headers {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Pairs;

        impl<'de> Visitor<'de> for Pairs {
            type Value = Headers;

            fn expecting(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
                to.write_str("headers")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Headers, A::Error> {
                let mut headers = Vec::new();
                while let Some(name) = map.next_key::<String>()? {
                    if name == "$map" {
                        headers.extend(map.next_value::<Vec<(String, HeaderText)>>()?);
                    } else {
                        headers.push((name, map.next_value()?));
                    }
                }
                Ok(Headers(headers))
            }
        }

        from.deserialize_map(Pairs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_value_counts_and_the_case_of_a_name_does_not() {
        for wire in [
            r#"{"$map": [["X-Token", "a"], ["x-token", "b"], ["Empty", ""]]}"#,
            r#"{"X-Token": "a", "Empty": ""}"#,
        ] {
            let headers: Headers = serde_json::from_str(wire).unwrap();
            assert_eq!(headers.get("x-TOKEN").unwrap().text(), Some("a"));
            assert!(headers.get("empty").is_some());
            assert!(headers.filled("empty").is_none());
            assert!(headers.get("other").is_none());
        }
    }

    #[test]
    fn a_byte_that_is_no_text_stays() {
        let headers: Headers = serde_json::from_str(r#"{"a": "x\udce9"}"#).unwrap();
        let value = headers.get("a").unwrap();
        assert_eq!(value.text(), None);
        assert_eq!(value.bytes(), b"x\xed\xb3\xa9");
    }
}
