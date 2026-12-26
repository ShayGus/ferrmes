//! Reads JSON as `json.loads` of Python does, with its words for a mistake. They go to the log.
//!
//! `serde_json` reads the values. Python also takes some values that are not JSON, for example `NaN`. When Twilio sends
//! one, it took the message, so an error here would send the message a second time. Such a value becomes a text.

use std::ops::Range;

use serde_json::Value;

use crate::python;

pub(crate) fn parse(text: &str) -> Result<Value, String> {
    let mut reader = Reader {
        text: text.chars().collect(),
        place: 0,
        odd: Vec::new(),
    };
    reader.read().map_err(|mistake| reader.describe(mistake))?;
    serde_json::from_str(&reader.standard()).map_err(|error| error.to_string())
}

enum Mistake {
    /// The words, and the place in the text.
    At(&'static str, usize),
    /// A number with too many digits.
    Digits(String),
}

struct Reader {
    text: Vec<char>,
    place: usize,
    /// The parts that `serde_json` does not take, or takes in another way. Each one has the text for its place.
    odd: Vec<(Range<usize>, String)>,
}

impl Reader {
    fn describe(&self, mistake: Mistake) -> String {
        let (words, place) = match mistake {
            Mistake::At(words, place) => (words, place),
            Mistake::Digits(text) => return text,
        };
        let before = &self.text[..place];
        let line = before.iter().filter(|ch| **ch == '\n').count() + 1;
        let start = before
            .iter()
            .rposition(|ch| *ch == '\n')
            .map_or(0, |end| end + 1);
        let column = place - start + 1;
        format!("{words}: line {line} column {column} (char {place})")
    }

    /// The text without the odd parts.
    fn standard(&self) -> String {
        let mut standard = String::new();
        let mut rest = 0;
        for (range, text) in &self.odd {
            standard.extend(&self.text[rest..range.start]);
            standard += text;
            rest = range.end;
        }
        standard.extend(&self.text[rest..]);
        standard
    }

    fn read(&mut self) -> Result<(), Mistake> {
        if self.peek() == Some('\u{feff}') {
            return Err(Mistake::At(
                "Unexpected UTF-8 BOM (decode using utf-8-sig)",
                0,
            ));
        }
        self.skip_space();
        // The ends of the arrays and objects around this place.
        let mut ends = Vec::new();
        loop {
            match self.peek() {
                Some('{') => {
                    self.place += 1;
                    self.skip_space();
                    if !self.take('}') {
                        self.name()?;
                        ends.push('}');
                        continue;
                    }
                }
                Some('[') => {
                    self.place += 1;
                    self.skip_space();
                    if !self.take(']') {
                        ends.push(']');
                        continue;
                    }
                }
                Some('"') => self.string()?,
                _ => self.word_or_number()?,
            }
            loop {
                self.skip_space();
                let Some(&end) = ends.last() else {
                    return match self.peek() {
                        Some(_) => Err(Mistake::At("Extra data", self.place)),
                        None => Ok(()),
                    };
                };
                if self.take(end) {
                    ends.pop();
                    continue;
                }
                let comma = self.place;
                if !self.take(',') {
                    return Err(Mistake::At("Expecting ',' delimiter", comma));
                }
                self.skip_space();
                if self.peek() == Some(end) {
                    let words = if end == '}' {
                        "Illegal trailing comma before end of object"
                    } else {
                        "Illegal trailing comma before end of array"
                    };
                    return Err(Mistake::At(words, comma));
                }
                if end == '}' {
                    self.name()?;
                }
                break;
            }
        }
    }

    fn peek(&self) -> Option<char> {
        self.text.get(self.place).copied()
    }

    fn take(&mut self, wanted: char) -> bool {
        let is_there = self.peek() == Some(wanted);
        self.place += usize::from(is_there);
        is_there
    }

    fn skip(&mut self, fits: impl Fn(char) -> bool) -> usize {
        let rest = &self.text[self.place..];
        let count = rest.iter().take_while(|ch| fits(**ch)).count();
        self.place += count;
        count
    }

    fn skip_space(&mut self) {
        self.skip(|ch| matches!(ch, ' ' | '\t' | '\n' | '\r'));
    }

    /// Reads the name of a field, and goes to its value.
    fn name(&mut self) -> Result<(), Mistake> {
        if self.peek() != Some('"') {
            let words = "Expecting property name enclosed in double quotes";
            return Err(Mistake::At(words, self.place));
        }
        self.string()?;
        self.skip_space();
        if !self.take(':') {
            return Err(Mistake::At("Expecting ':' delimiter", self.place));
        }
        self.skip_space();
        Ok(())
    }

    fn string(&mut self) -> Result<(), Mistake> {
        let start = self.place;
        let no_end = || Mistake::At("Unterminated string starting at", start);
        self.place += 1;
        loop {
            let place = self.place;
            self.place += 1;
            match self.text.get(place) {
                None => return Err(no_end()),
                Some('"') => return Ok(()),
                Some('\0'..='\u{1f}') => {
                    return Err(Mistake::At("Invalid control character at", place));
                }
                Some('\\') => {}
                Some(_) => continue,
            }
            match self.peek() {
                None => return Err(no_end()),
                Some('u') => {
                    let Some(half) = self.escape_at(place) else {
                        return Err(Mistake::At(r"Invalid \uXXXX escape", place + 1));
                    };
                    self.place = place + ESCAPE;
                    let next = self.escape_at(self.place);
                    match half {
                        0xd800..0xdc00 if matches!(next, Some(0xdc00..0xe000)) => {
                            self.place += ESCAPE;
                        }
                        // Half of a character. A text of Rust cannot hold it.
                        0xd800..0xe000 => self.replace(place, r"\ufffd".to_owned()),
                        _ => {}
                    }
                }
                Some('"' | '\\' | '/' | 'b' | 'f' | 'n' | 'r' | 't') => self.place += 1,
                Some(_) => return Err(Mistake::At(r"Invalid \escape", place)),
            }
        }
    }

    /// The number in an escape such as `\u00e9`.
    fn escape_at(&self, place: usize) -> Option<u32> {
        match self.text.get(place..place + ESCAPE)? {
            ['\\', 'u', digits @ ..] => digits
                .iter()
                .try_fold(0, |number, digit| Some(number * 16 + digit.to_digit(16)?)),
            _ => None,
        }
    }

    fn word_or_number(&mut self) -> Result<(), Mistake> {
        /// Each word with the text of its value in Python, if JSON does not have the word.
        const WORDS: [(&str, Option<&str>); 6] = [
            ("null", None),
            ("true", None),
            ("false", None),
            ("NaN", Some("nan")),
            ("Infinity", Some("inf")),
            ("-Infinity", Some("-inf")),
        ];
        let start = self.place;
        let rest = &self.text[start..];
        let word = WORDS
            .into_iter()
            .find(|(word, _)| word.chars().eq(rest.iter().copied().take(word.len())));
        if let Some((word, value)) = word {
            self.place += word.len();
            if let Some(value) = value {
                self.replace(start, format!("\"{value}\""));
            }
            return Ok(());
        }
        self.take('-');
        let is_digit = |ch: char| ch.is_ascii_digit();
        if !self.take('0') && self.skip(is_digit) == 0 {
            return Err(Mistake::At("Expecting value", start));
        }
        // Without digits, the point or the letter does not belong to the number.
        let whole = self.place;
        if self.take('.') && self.skip(is_digit) == 0 {
            self.place = whole;
        }
        let end = self.place;
        if self.take('e') || self.take('E') {
            let _sign = self.take('+') || self.take('-');
            if self.skip(is_digit) == 0 {
                self.place = end;
            }
        }
        let number: String = self.text[start..self.place].iter().collect();
        if self.place == whole {
            let number = python::parse_int(&number).map_err(Mistake::Digits)?;
            if number.parse::<i64>().is_err() && number.parse::<u64>().is_err() {
                self.replace(start, format!("\"{number}\""));
            } else {
                // `-0` is a decimal number for `serde_json`, and 0 for Python.
                self.replace(start, number);
            }
        } else if number.parse().is_ok_and(f64::is_infinite) {
            let sign = if number.starts_with('-') { "-" } else { "" };
            self.replace(start, format!("\"{sign}inf\""));
        }
        Ok(())
    }

    /// Puts a text in the place of what the reader read since `start`.
    fn replace(&mut self, start: usize, text: String) {
        self.odd.push((start..self.place, text));
    }
}

/// The length of an escape such as `\u00e9`.
const ESCAPE: usize = 6;

#[cfg(test)]
mod tests {
    use pretty_assertions::assert_eq;
    use serde_json::json;

    use super::*;
    use crate::testing::cases;

    #[test]
    fn a_mistake_has_the_words_of_python() {
        for ([text], mistake) in cases::<[String; 1], Option<String>>("json_mistake") {
            assert_eq!(parse(&text).err(), mistake, "{text:?}");
        }
    }

    #[test]
    fn a_value_that_only_python_knows_is_a_text() {
        let text = r#" {"a\udfff": [NaN, "x\ud800\ud83d\udc4b\\ud800"], "b": [-0, -1, 18446744073709551615, 18446744073709551616, 1e999, -1e999, -3731648932894.40493069]} "#;
        let value = json!({
            "a\u{fffd}": ["nan", "x\u{fffd}👋\\ud800"],
            "b": [0, -1, u64::MAX, "18446744073709551616", "inf", "-inf", -3_731_648_932_894.405],
        });
        assert_eq!(parse(text), Ok(value));
    }
}
