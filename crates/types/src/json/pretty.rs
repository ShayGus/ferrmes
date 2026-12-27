//! JSON with one member on each line.

use super::{Json, write::push_control};

/// The number of spaces for each level.
const STEP: usize = 2;

impl Json {
    /// `json.dumps(self, indent=2)`.
    #[must_use]
    pub fn to_pretty_ascii(&self) -> String {
        self.to_pretty(String::push_str)
    }

    /// `json.dumps(self, indent=2, ensure_ascii=False)`. If a string has half of a surrogate pair, this is
    /// [`to_pretty_ascii`](Self::to_pretty_ascii), because no file in UTF-8 can hold the half.
    #[must_use]
    pub fn to_pretty_text(&self) -> String {
        let mut has_half = false;
        let pretty = self.to_pretty(|pretty, string| {
            let text = Self(string.to_owned()).to_text().unwrap_or_default();
            let Ok(text) = text.as_str() else {
                has_half = true;
                return;
            };
            pretty.push('"');
            text.chars().for_each(|ch| push_control(pretty, ch));
            pretty.push('"');
        });
        if has_half {
            self.to_pretty_ascii()
        } else {
            pretty
        }
    }

    /// `push_string` gets each string with its quotes and escapes. The value can have thousands of levels, so this does
    /// not go into them.
    fn to_pretty(&self, mut push_string: impl FnMut(&mut String, &str)) -> String {
        let mut pretty = String::with_capacity(self.0.len() * 2);
        let mut level = 0;
        let mut rest = self.0.as_str();
        let new_line = |pretty: &mut String, level: usize| {
            pretty.push('\n');
            pretty.extend(std::iter::repeat_n(' ', level * STEP));
        };
        while let Some(ch) = rest.chars().next() {
            let mut length = ch.len_utf8();
            match ch {
                '"' => {
                    length = string_length(rest);
                    push_string(&mut pretty, &rest[..length]);
                }
                '[' | '{' if rest[length..].starts_with([']', '}']) => {
                    length += 1;
                    pretty.push_str(&rest[..length]);
                }
                '[' | '{' => {
                    pretty.push(ch);
                    level += 1;
                    new_line(&mut pretty, level);
                }
                ']' | '}' => {
                    level -= 1;
                    new_line(&mut pretty, level);
                    pretty.push(ch);
                }
                ',' => {
                    // The space behind the comma goes away.
                    length += 1;
                    pretty.push(ch);
                    new_line(&mut pretty, level);
                }
                _ => pretty.push(ch),
            }
            rest = &rest[length..];
        }
        pretty
    }
}

/// The length of the string at the start, with its quotes.
fn string_length(json: &str) -> usize {
    let mut bytes = json.bytes().enumerate().skip(1);
    while let Some((place, byte)) = bytes.next() {
        match byte {
            b'\\' => {
                bytes.next();
            }
            b'"' => return place + 1,
            _ => {}
        }
    }
    json.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `hermes sessions repair-profiles` of Hermes writes both forms. The texts come from Python 3.14.
    #[test]
    fn a_value_has_the_lines_of_python() -> Result<(), super::super::JsonError> {
        let json = Json::parse(
            r#"{"a": [], "b": {}, "c": [1, {"d, [": "é\"\\\n\u007f\u0001"}], "e": null, "f": [[]]}"#,
        )?;
        let expected = |string: &str| {
            format!(
                "{{\n  \"a\": [],\n  \"b\": {{}},\n  \"c\": [\n    1,\n    {{\n      \"d, [\": {string}\n    }}\n  ],\n  \
                 \"e\": null,\n  \"f\": [\n    []\n  ]\n}}"
            )
        };
        assert_eq!(
            json.to_pretty_ascii(),
            expected(r#""\u00e9\"\\\n\u007f\u0001""#)
        );
        assert_eq!(
            json.to_pretty_text(),
            expected("\"é\\\"\\\\\\n\u{7f}\\u0001\"")
        );
        let half = Json::parse(r#"["é", "\ud800"]"#)?;
        assert_eq!(half.to_pretty_text(), "[\n  \"\\u00e9\",\n  \"\\ud800\"\n]");
        Ok(())
    }
}
