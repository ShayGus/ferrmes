//! Reads JSON and writes it in the form of Python in one pass. The open arrays and objects are in a list and not on
//! the stack, so the number of levels has no limit.

use std::{collections::HashMap, iter, ops::Range};

use rustpython_wtf8::{CodePoint, Wtf8};

use super::{JsonError, write};

/// `sys.int_info.default_max_str_digits` of Python.
const MAX_DIGITS: usize = 4300;
const LITERALS: [&str; 6] = ["null", "true", "false", "NaN", "Infinity", "-Infinity"];

/// The text of `json.dumps(json.loads(text))`.
pub(super) fn normalize(text: &Wtf8) -> Result<String, JsonError> {
    let mut parser = Parser {
        input: text,
        place: 0,
        output: String::with_capacity(text.len()),
        open: Vec::new(),
    };
    if text.starts_with("\u{feff}") {
        return Err(parser.mistake("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0));
    }
    while !parser.value()? {}
    Ok(parser.output)
}

struct Parser<'a> {
    input: &'a Wtf8,
    place: usize,
    output: String,
    open: Vec<Open>,
}

/// An array or an object that has not ended.
enum Open {
    Array,
    Object {
        /// Where the object starts in the output.
        start: usize,
        /// The places of the names and of their values in the output.
        members: Vec<(Range<usize>, Range<usize>)>,
        /// The name before the current value.
        name: Range<usize>,
    },
}

impl Parser<'_> {
    /// The error of Python for this byte of the text.
    fn mistake(&self, what: &'static str, byte: usize) -> JsonError {
        let before = &self.input.as_bytes()[..byte];
        // The other bytes of a character start with these two bits.
        let characters = |bytes: &[u8]| bytes.iter().filter(|byte| **byte >> 6 != 0b10).count();
        let line_start = before
            .iter()
            .rposition(|byte| *byte == b'\n')
            .map_or(0, |end| end + 1);
        JsonError::Syntax {
            what,
            line: before.split(|byte| *byte == b'\n').count(),
            column: characters(&before[line_start..]) + 1,
            place: characters(before),
        }
    }

    /// Reads one value, or the start of an array or object that has values. Then reads up to the next value. Returns
    /// if the text ended.
    fn value(&mut self) -> Result<bool, JsonError> {
        self.skip_space();
        if self.take(b'[') {
            self.output.push('[');
            self.open.push(Open::Array);
            self.skip_space();
            if self.peek() != Some(b']') {
                return Ok(false);
            }
        } else if self.take(b'{') {
            let start = self.output.len();
            self.output.push('{');
            self.open.push(Open::Object {
                start,
                members: Vec::new(),
                name: 0..0,
            });
            self.skip_space();
            if self.peek() != Some(b'}') {
                self.name()?;
                return Ok(false);
            }
        } else {
            self.scalar()?;
            self.end_member();
        }
        self.after_value()
    }

    /// Reads the ends of arrays and objects, up to the next value or to the end of the text.
    fn after_value(&mut self) -> Result<bool, JsonError> {
        loop {
            self.skip_space();
            let Some(open) = self.open.last() else {
                return match self.peek() {
                    None => Ok(true),
                    Some(_) => Err(self.mistake("Extra data", self.place)),
                };
            };
            let is_array = matches!(open, Open::Array);
            let end = if is_array { b']' } else { b'}' };
            let comma = self.place;
            if self.take(b',') {
                self.output.push_str(", ");
                self.skip_space();
                if self.peek() == Some(end) {
                    let what = if is_array {
                        "Illegal trailing comma before end of array"
                    } else {
                        "Illegal trailing comma before end of object"
                    };
                    return Err(self.mistake(what, comma));
                }
                if !is_array {
                    self.name()?;
                }
                return Ok(false);
            }
            if !self.take(end) {
                return Err(self.mistake("Expecting ',' delimiter", self.place));
            }
            self.close();
            self.end_member();
        }
    }

    fn close(&mut self) {
        match self.open.pop() {
            Some(Open::Object { start, members, .. }) => {
                if let Some(object) = self.without_repeated_names(&members) {
                    self.output.truncate(start + 1);
                    self.output.push_str(&object);
                }
                self.output.push('}');
            }
            _ => self.output.push(']'),
        }
    }

    /// The members, if a name is there more than once: the name keeps its first place and gets the last value.
    fn without_repeated_names(&self, members: &[(Range<usize>, Range<usize>)]) -> Option<String> {
        let text = |place: &Range<usize>| self.output.get(place.clone()).unwrap_or_default();
        let mut places = HashMap::with_capacity(members.len());
        let mut unique: Vec<(&str, &str)> = Vec::with_capacity(members.len());
        for (name, value) in members {
            let place = *places.entry(text(name)).or_insert(unique.len());
            match unique.get_mut(place) {
                Some(member) => member.1 = text(value),
                None => unique.push((text(name), text(value))),
            }
        }
        if unique.len() == members.len() {
            return None;
        }
        let unique = unique
            .iter()
            .map(|(name, value)| format!("{name}: {value}"));
        Some(unique.collect::<Vec<_>>().join(", "))
    }

    /// Reads the name of a member and the colon.
    fn name(&mut self) -> Result<(), JsonError> {
        if self.peek() != Some(b'"') {
            let what = "Expecting property name enclosed in double quotes";
            return Err(self.mistake(what, self.place));
        }
        let start = self.output.len();
        self.string()?;
        if let Some(Open::Object { name, .. }) = self.open.last_mut() {
            *name = start..self.output.len();
        }
        self.skip_space();
        if !self.take(b':') {
            return Err(self.mistake("Expecting ':' delimiter", self.place));
        }
        self.output.push_str(": ");
        Ok(())
    }

    /// Notes the value that just ended, if it is in an object.
    fn end_member(&mut self) {
        if let Some(Open::Object { members, name, .. }) = self.open.last_mut() {
            members.push((name.clone(), name.end + 2..self.output.len()));
        }
    }

    fn scalar(&mut self) -> Result<(), JsonError> {
        let rest = &self.input.as_bytes()[self.place..];
        if let Some(literal) = LITERALS
            .iter()
            .find(|literal| rest.starts_with(literal.as_bytes()))
        {
            self.place += literal.len();
            self.output.push_str(literal);
            return Ok(());
        }
        if rest.first() == Some(&b'"') {
            return self.string();
        }
        self.number()
    }

    fn number(&mut self) -> Result<(), JsonError> {
        let start = self.place;
        self.take(b'-');
        let digits = if self.take(b'0') { 1 } else { self.digits() };
        let no_value = |parser: &Self| parser.mistake("Expecting value", start);
        if digits == 0 {
            return Err(no_value(self));
        }
        let integer_end = self.place;
        if self.take(b'.') && self.digits() == 0 {
            self.place = integer_end;
        }
        let exponent_start = self.place;
        if self.take(b'e') || self.take(b'E') {
            let _ = self.take(b'-') || self.take(b'+');
            if self.digits() == 0 {
                self.place = exponent_start;
            }
        }
        let text = self.input.get(start..self.place);
        let text = text.and_then(|text| text.as_str().ok());
        let text = text.ok_or_else(|| no_value(self))?;
        if self.place > integer_end {
            let number = text.parse().map_err(|_| no_value(self))?;
            self.output.push_str(&write::float(number));
        } else if digits > MAX_DIGITS {
            return Err(JsonError::TooManyDigits(digits));
        } else {
            self.output.push_str(if text == "-0" { "0" } else { text });
        }
        Ok(())
    }

    /// Reads a string. The next byte is its first quote.
    fn string(&mut self) -> Result<(), JsonError> {
        let start = self.place;
        self.place += 1;
        self.output.push('"');
        loop {
            let rest = self.input.get(self.place..).unwrap_or_default();
            self.place += write::push_plain(&mut self.output, rest);
            let place = self.place;
            let ch = self.next().ok_or_else(|| self.no_end(start))?;
            match ch.to_u32() {
                0x22 => break,
                0..0x20 => return Err(self.mistake("Invalid control character at", place)),
                0x5C => self.escape(start)?,
                code => match ch.to_char() {
                    Some(ch) => {
                        for unit in ch.encode_utf16(&mut [0; 2]) {
                            write::push_unit(&mut self.output, *unit);
                        }
                    }
                    // Only half of a surrogate pair is no character, and it has 16 bits.
                    None => {
                        write::push_unit(&mut self.output, u16::try_from(code).unwrap_or(0xFFFD));
                    }
                },
            }
        }
        self.output.push('"');
        Ok(())
    }

    fn no_end(&self, start: usize) -> JsonError {
        self.mistake("Unterminated string starting at", start)
    }

    /// Reads the rest of an escape. The string starts at `start`.
    fn escape(&mut self, start: usize) -> Result<(), JsonError> {
        let backslash = self.place - 1;
        let ch = self.next().ok_or_else(|| self.no_end(start))?;
        let unit = match ch.to_char() {
            Some(ch @ ('"' | '\\' | '/')) => ch as u16,
            Some('b') => 0x08,
            Some('f') => 0x0C,
            Some('n') => 0x0A,
            Some('r') => 0x0D,
            Some('t') => 0x09,
            Some('u') => {
                let digits = self.input.as_bytes().get(self.place..self.place + 4);
                let unit = digits.and_then(|digits| {
                    digits.iter().try_fold(0, |unit, digit| {
                        let digit = char::from(*digit).to_digit(16)?;
                        Some(unit << 4 | u16::try_from(digit).ok()?)
                    })
                });
                self.place += 4;
                unit.ok_or_else(|| self.mistake("Invalid \\uXXXX escape", backslash + 1))?
            }
            _ => return Err(self.mistake("Invalid \\escape", backslash)),
        };
        write::push_unit(&mut self.output, unit);
        Ok(())
    }

    fn next(&mut self) -> Option<CodePoint> {
        let ch = self.input.get(self.place..)?.code_points().next()?;
        self.place += ch.len_wtf8();
        Some(ch)
    }

    fn peek(&self) -> Option<u8> {
        self.input.as_bytes().get(self.place).copied()
    }

    fn take(&mut self, byte: u8) -> bool {
        let is_next = self.peek() == Some(byte);
        self.place += usize::from(is_next);
        is_next
    }

    fn digits(&mut self) -> usize {
        let start = self.place;
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
            self.place += 1;
        }
        self.place - start
    }

    fn skip_space(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.place += 1;
        }
    }
}

/// The UTF-16 units of a string between its quotes. The string is in the form of [`normalize`].
pub(super) fn units(escaped: &str) -> Vec<u16> {
    let mut bytes = escaped.bytes();
    iter::from_fn(|| {
        Some(match bytes.next()? {
            b'\\' => match bytes.next()? {
                b'b' => 0x08,
                b'f' => 0x0C,
                b'n' => 0x0A,
                b'r' => 0x0D,
                b't' => 0x09,
                b'u' => {
                    let digits = bytes.by_ref().take(4);
                    let digits = digits.filter_map(|digit| char::from(digit).to_digit(16));
                    let unit = digits.fold(0, |unit, digit| unit << 4 | digit);
                    u16::try_from(unit).unwrap_or_default()
                }
                other => other.into(),
            },
            other => other.into(),
        })
    })
    .collect()
}

/// The parts of the inside of an array, an object or a member. The text is in the form of [`normalize`].
pub(super) fn split<'a>(text: &'a str, separator: &'static str) -> impl Iterator<Item = &'a str> {
    let mut rest = (!text.is_empty()).then_some(text);
    iter::from_fn(move || {
        let text = rest?;
        let mut level = 0_usize;
        let mut in_string = false;
        let mut bytes = text.bytes().enumerate();
        while let Some((place, byte)) = bytes.next() {
            match byte {
                b'\\' => {
                    bytes.next();
                }
                b'"' => in_string = !in_string,
                _ if in_string => {}
                b'[' | b'{' => level += 1,
                b']' | b'}' => level -= 1,
                _ if level == 0 && text[place..].starts_with(separator) => {
                    rest = Some(&text[place + separator.len()..]);
                    return Some(&text[..place]);
                }
                _ => {}
            }
        }
        rest = None;
        Some(text)
    })
}
