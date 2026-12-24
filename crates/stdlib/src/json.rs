//! `json`. The reader is own code: `serde_json` refuses `NaN`, makes a fraction of a number with more than 64 bits, and
//! has other texts and places for a mistake, which Hermes shows to people.

use std::sync::Arc;

use ferrmes_base::python::float_text;
use ferrmes_objects::{Dict, Key};
use futures_util::future::BoxFuture;

use ferrmes_objects::codec::Codec;

use crate::{arguments::class_name, prelude::*};

const NO_VALUE: &str = "Expecting value";

/// How deep lists and dictionaries can be in each other. Python has a similar limit.
const MOST_DEPTH: usize = 900;

struct Reader<'t> {
    text: &'t str,
    bytes: &'t [u8],
    at: usize,
    depth: usize,
    /// Whether a text cannot have a line break in it.
    is_strict: bool,
}

impl Reader<'_> {
    fn wrong<T>(&self, text: &str, at: usize) -> Result<T> {
        Err(decode_error(text, self.text, at))
    }

    fn next(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn skip_space(&mut self) {
        while let Some(b' ' | b'\t' | b'\n' | b'\r') = self.next() {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Result {
        let words = [
            ("null", Val::None),
            ("true", Val::Bool(true)),
            ("false", Val::Bool(false)),
            ("NaN", Val::Float(f64::NAN)),
            ("Infinity", Val::Float(f64::INFINITY)),
            ("-Infinity", Val::Float(f64::NEG_INFINITY)),
        ];
        match self.next() {
            Some(b'"') => return Ok(self.string()?.into()),
            Some(open @ (b'{' | b'[')) => {
                self.depth += 1;
                if self.depth > MOST_DEPTH {
                    let text = "Stack overflow while decoding a JSON object from a unicode string";
                    return Err(Error::new("builtins:RecursionError", text));
                }
                let value = if open == b'{' {
                    self.object()
                } else {
                    self.array()
                };
                self.depth -= 1;
                return value;
            }
            _ => {}
        }
        for (word, value) in words {
            if self.bytes[self.at..].starts_with(word.as_bytes()) {
                self.at += word.len();
                return Ok(value);
            }
        }
        self.number()
    }

    fn number(&mut self) -> Result {
        let start = self.at;
        let rest = &self.bytes[start..];
        let digits = |from: usize| {
            let rest = rest.get(from..).unwrap_or_default();
            rest.iter().take_while(|byte| byte.is_ascii_digit()).count()
        };
        let sign = usize::from(rest.first() == Some(&b'-'));
        let whole = match rest.get(sign) {
            Some(b'0') => 1,
            Some(b'1'..=b'9') => digits(sign),
            _ => return self.wrong(NO_VALUE, start),
        };
        let mut end = sign + whole;
        let mut is_float = false;
        if rest.get(end) == Some(&b'.') && digits(end + 1) > 0 {
            end += 1 + digits(end + 1);
            is_float = true;
        }
        if let Some(b'e' | b'E') = rest.get(end) {
            let sign = usize::from(matches!(rest.get(end + 1), Some(b'+' | b'-')));
            let count = digits(end + 1 + sign);
            if count > 0 {
                end += 1 + sign + count;
                is_float = true;
            }
        }
        self.at += end;
        let text = &self.text[start..start + end];
        if is_float {
            return Ok(text.parse().unwrap_or(f64::NAN).into());
        }
        text.parse::<i128>()
            .map(Val::from)
            .map_err(|_| value_error("the number is too large for this gateway"))
    }

    /// `[...]`.
    fn array(&mut self) -> Result {
        let mut items = Vec::new();
        self.at += 1;
        self.skip_space();
        if self.next() == Some(b']') {
            self.at += 1;
            return Ok(items.into_iter().collect());
        }
        loop {
            items.push(self.value()?);
            if self.is_last(b']', "array")? {
                return Ok(items.into_iter().collect());
            }
        }
    }

    /// `{...}`.
    fn object(&mut self) -> Result {
        let all = Dict::default();
        self.at += 1;
        self.skip_space();
        if self.next() == Some(b'}') {
            self.at += 1;
            return Ok(Val::Dict(Arc::new(all)));
        }
        loop {
            if self.next() != Some(b'"') {
                return self.wrong("Expecting property name enclosed in double quotes", self.at);
            }
            let name = self.string()?;
            self.skip_space();
            if self.next() != Some(b':') {
                return self.wrong("Expecting ':' delimiter", self.at);
            }
            self.at += 1;
            self.skip_space();
            all.put(name, self.value()?);
            if self.is_last(b'}', "object")? {
                return Ok(Val::Dict(Arc::new(all)));
            }
        }
    }

    /// Goes on after a thing of a list or of a dictionary.
    fn is_last(&mut self, close: u8, kind: &str) -> Result<bool> {
        self.skip_space();
        let comma = self.at;
        match self.next() {
            Some(sign) if sign == close => {
                self.at += 1;
                return Ok(true);
            }
            Some(b',') => self.at += 1,
            _ => return self.wrong("Expecting ',' delimiter", comma),
        }
        self.skip_space();
        if self.next() == Some(close) {
            let text = format!("Illegal trailing comma before end of {kind}");
            return self.wrong(&text, comma);
        }
        Ok(false)
    }

    fn string(&mut self) -> Result<String> {
        let start = self.at;
        self.at += 1;
        let mut done = String::new();
        loop {
            let from = self.at;
            let rest = &self.bytes[from..];
            let is_strict = self.is_strict;
            let ends = |byte: &u8| matches!(byte, b'"' | b'\\') || (is_strict && *byte < b' ');
            let Some(length) = rest.iter().position(ends) else {
                return self.wrong("Unterminated string starting at", start);
            };
            done += &self.text[from..from + length];
            self.at += length + 1;
            match rest[length] {
                b'"' => return Ok(done),
                b'\\' => done.push(self.escape(start)?),
                _ => return self.wrong("Invalid control character at", from + length),
            }
        }
    }

    /// The letter after a `\`.
    fn escape(&mut self, start: usize) -> Result<char> {
        let Some(kind) = self.text[self.at..].chars().next() else {
            return self.wrong("Unterminated string starting at", start);
        };
        self.at += kind.len_utf8();
        Ok(match kind {
            '"' | '\\' | '/' => kind,
            'b' => '\x08',
            'f' => '\x0c',
            'n' => '\n',
            'r' => '\r',
            't' => '\t',
            'u' => {
                let high = self.hex(self.at)?;
                self.at += 4;
                if !(0xd800..0xdc00).contains(&high) {
                    return Ok(char::from_u32(high).unwrap_or(char::REPLACEMENT_CHARACTER));
                }
                if !self.bytes[self.at..].starts_with(b"\\u") {
                    return Ok(char::REPLACEMENT_CHARACTER);
                }
                let low = self.hex(self.at + 2)?;
                if !(0xdc00..0xe000).contains(&low) {
                    return Ok(char::REPLACEMENT_CHARACTER);
                }
                self.at += 6;
                let code = 0x10000 + ((high - 0xd800) << 10) + (low - 0xdc00);
                char::from_u32(code).unwrap_or(char::REPLACEMENT_CHARACTER)
            }
            _ => return self.wrong("Invalid \\escape", self.at - kind.len_utf8() - 1),
        })
    }

    fn hex(&self, at: usize) -> Result<u32> {
        let digits = self.bytes.get(at..at + 4).unwrap_or_default();
        let digits = str::from_utf8(digits).unwrap_or_default();
        // A text cannot end directly after the four digits.
        let is_right = digits.len() == 4
            && at + 4 < self.bytes.len()
            && digits.bytes().all(|byte| byte.is_ascii_hexdigit());
        match u32::from_str_radix(digits, 16) {
            Ok(code) if is_right => Ok(code),
            _ => self.wrong("Invalid \\uXXXX escape", at - 1),
        }
    }
}

/// `json.JSONDecodeError(msg, doc, pos)`. `at` is a byte, and Python counts letters.
fn decode_error(text: &str, doc: &str, at: usize) -> Error {
    let before = doc.get(..at).unwrap_or(doc);
    let line = before.matches('\n').count() + 1;
    let last = before.rsplit('\n').next().unwrap_or_default();
    let (column, place) = (last.chars().count() + 1, before.chars().count());
    error_at(text, doc, [place, line, column])
}

fn error_at(text: &str, doc: &str, [place, line, column]: [usize; 3]) -> Error {
    let number = |number: usize| Val::from(number as i128);
    let shown = format!("{text}: line {line} column {column} (char {place})");
    Error::new("json.decoder:JSONDecodeError", shown)
        .with("msg", text)
        .with("doc", doc)
        .with("pos", number(place))
        .with("lineno", number(line))
        .with("colno", number(column))
}

/// `JSONDecodeError(...)` in Hermes.
fn make_error(args: &Args) -> Result<Error> {
    let (text, doc) = (args.text(0, "msg")?, args.need(1, "doc")?.to_text());
    let place = usize::try_from(args.need_whole(2, "pos")?).unwrap_or_default();
    let before: String = doc.chars().take(place).collect();
    let line = before.matches('\n').count() + 1;
    let last = before.rsplit('\n').next().unwrap_or_default();
    Ok(error_at(
        text,
        &doc,
        [place, line, last.chars().count() + 1],
    ))
}

/// The value of a text of JSON, as `json.loads` gives it.
///
/// # Errors
///
/// `json:JSONDecodeError`, with the text and the place that Python gives.
pub fn read(text: &str) -> Result {
    read_with(text, true)
}

/// `json.JSONDecoder()`.
struct Decoder;

/// `decoder.raw_decode(s, idx)`: the value that begins at this letter, and the place after it.
fn read_part(args: &Args) -> Result {
    let text = args.text(0, "s")?;
    let first = usize::try_from(args.whole(1, "idx")?.unwrap_or_default());
    let first = first.map_err(|_| value_error("idx cannot be negative"))?;
    let at = text.char_indices().nth(first);
    let mut reader = Reader {
        text: &text,
        bytes: text.as_bytes(),
        at: at.map_or(text.len(), |(byte, _)| byte),
        depth: 0,
        is_strict: true,
    };
    let value = reader.value()?;
    let end = text[..reader.at].chars().count();
    Ok(Val::tuple([value, end.into()]))
}

impl Object for Decoder {
    fn class(&self) -> &'static str {
        "json.decoder:JSONDecoder"
    }

    fn has(&self, name: &str) -> bool {
        ["decode", "raw_decode"].contains(&name)
    }

    fn call<'a>(self: Arc<Self>, name: &'a str, args: Args, _: &'a World) -> BoxFuture<'a, Result> {
        Box::pin(async move {
            match name {
                "decode" => loads(&args),
                "raw_decode" => read_part(&args),
                _ => Err(Error::no_field(self.class(), name)),
            }
        })
    }
}

fn read_with(text: &str, is_strict: bool) -> Result {
    let mut reader = Reader {
        text,
        bytes: text.as_bytes(),
        at: 0,
        depth: 0,
        is_strict,
    };
    if text.starts_with('\u{feff}') {
        return reader.wrong("Unexpected UTF-8 BOM (decode using utf-8-sig)", 0);
    }
    reader.skip_space();
    let value = reader.value()?;
    reader.skip_space();
    if reader.at < text.len() {
        return reader.wrong("Extra data", reader.at);
    }
    Ok(value)
}

fn loads(args: &Args) -> Result {
    let given = args
        .given(0, "s")
        .ok_or_else(|| type_error("loads() missing 1 required positional argument: 's'"))?;
    let decoded;
    let known = text_of(given);
    let text = if let Some(text) = &known {
        text
    } else if let Some(bytes) = given.bytes() {
        let codec = if bytes.starts_with(b"\xef\xbb\xbf") {
            Codec::Utf8Sig
        } else {
            Codec::Utf8
        };
        decoded = codec.decode(bytes, "surrogatepass")?;
        &decoded
    } else {
        let class = class_name(given);
        return Err(type_error(format!(
            "the JSON object must be str, bytes or bytearray, not {class}"
        )));
    };
    read_with(text, args.flag(usize::MAX, "strict", true))
}

/// How `json.dumps` writes.
#[expect(
    clippy::struct_excessive_bools,
    reason = "`json.dumps` has these four options"
)]
struct Writer {
    is_ascii: bool,
    allows_nan: bool,
    skips_keys: bool,
    sorts: bool,
    indent: Option<String>,
    comma: String,
    colon: String,
}

impl Writer {
    fn of(args: &Args) -> Self {
        let given = |name: &str| args.named(name);
        let indent = given("indent").map(|indent| match indent.int() {
            Some(count) => " ".repeat(usize::try_from(count).unwrap_or_default()),
            None => indent.to_text(),
        });
        let comma = if indent.is_some() { "," } else { ", " };
        let mut marks = [comma.to_owned(), ": ".to_owned()];
        if let Some(separators) = given("separators") {
            let parts = crate::record::items_of(separators).unwrap_or_default();
            if let [comma, colon] = parts.as_slice() {
                marks = [comma.to_text(), colon.to_text()];
            }
        }
        let [comma, colon] = marks;
        Self {
            is_ascii: args.flag(usize::MAX, "ensure_ascii", true),
            allows_nan: args.flag(usize::MAX, "allow_nan", true),
            skips_keys: args.flag(usize::MAX, "skipkeys", false),
            sorts: args.flag(usize::MAX, "sort_keys", false),
            indent,
            comma,
            colon,
        }
    }

    fn string(&self, text: &str, to: &mut String) {
        to.push('"');
        for letter in text.chars() {
            match letter {
                '"' => *to += "\\\"",
                '\\' => *to += "\\\\",
                '\n' => *to += "\\n",
                '\r' => *to += "\\r",
                '\t' => *to += "\\t",
                '\x08' => *to += "\\b",
                '\x0c' => *to += "\\f",
                ' '..='~' => to.push(letter),
                '\0'..' ' => to.extend(hex_escape(letter)),
                _ if self.is_ascii => to.extend(hex_escape(letter)),
                _ => to.push(letter),
            }
        }
        to.push('"');
    }

    fn float(&self, number: f64) -> Result<String> {
        if !number.is_finite() && !self.allows_nan {
            let number = Val::Float(number).repr();
            return Err(value_error(format!(
                "Out of range float values are not JSON compliant: {number}"
            )));
        }
        Ok(if number.is_nan() {
            "NaN".to_owned()
        } else if number.is_infinite() {
            if number > 0.0 {
                "Infinity"
            } else {
                "-Infinity"
            }
            .to_owned()
        } else {
            float_text(number)
        })
    }

    /// The text of a key. `None` leaves the key out.
    fn key(&self, key: &Val) -> Result<Option<String>> {
        Ok(Some(match key {
            Val::Text(text) => text.to_string(),
            Val::Float(number) => self.float(*number)?,
            Val::Bool(true) => "true".to_owned(),
            Val::Bool(false) => "false".to_owned(),
            Val::None => "null".to_owned(),
            Val::Int(number) => number.to_string(),
            _ if self.skips_keys => return Ok(None),
            _ => {
                let class = class_name(key);
                return Err(type_error(format!(
                    "keys must be str, int, float, bool or None, not {class}"
                )));
            }
        }))
    }

    fn line(&self, depth: usize, to: &mut String) {
        if let Some(indent) = &self.indent {
            to.push('\n');
            to.extend(std::iter::repeat_n(indent.as_str(), depth));
        }
    }

    /// Writes a value that has no objects in it.
    fn write(&self, value: &Val, depth: usize, to: &mut String) -> Result<()> {
        if depth > MOST_DEPTH {
            return Err(value_error("Circular reference detected"));
        }
        match value {
            Val::None => *to += "null",
            Val::Bool(is_true) => *to += if *is_true { "true" } else { "false" },
            Val::Int(number) => *to += &number.to_string(),
            Val::Float(number) => *to += &self.float(*number)?,
            Val::Text(text) => self.string(text, to),
            Val::List(list) => self.list(&list.items().clone(), depth, to)?,
            Val::Tuple(items) => self.list(items, depth, to)?,
            Val::Dict(dict) => {
                let mut items: Vec<_> = dict
                    .items()
                    .iter()
                    .map(|(key, value)| (key.0.clone(), value.clone()))
                    .collect();
                if self.sorts {
                    sort(&mut items)?;
                }
                to.push('{');
                let mut is_first = true;
                for (key, value) in &items {
                    let Some(key) = self.key(key)? else { continue };
                    if !is_first {
                        *to += &self.comma;
                    }
                    is_first = false;
                    self.line(depth + 1, to);
                    self.string(&key, to);
                    *to += &self.colon;
                    self.write(value, depth + 1, to)?;
                }
                if !is_first {
                    self.line(depth, to);
                }
                to.push('}');
            }
            Val::Bytes(_) | Val::Set(_) | Val::Object(_) => return Err(not_plain(value)),
        }
        Ok(())
    }

    fn list(&self, items: &[Val], depth: usize, to: &mut String) -> Result<()> {
        to.push('[');
        for (place, item) in items.iter().enumerate() {
            if place > 0 {
                *to += &self.comma;
            }
            self.line(depth + 1, to);
            self.write(item, depth + 1, to)?;
        }
        if !items.is_empty() {
            self.line(depth, to);
        }
        to.push(']');
        Ok(())
    }
}

fn hex_escape(letter: char) -> impl Iterator<Item = char> {
    let mut units = [0; 2];
    let units = letter.encode_utf16(&mut units).to_vec();
    units
        .into_iter()
        .flat_map(|unit| format!("\\u{unit:04x}").into_bytes())
        .map(char::from)
}

/// Sorts by the keys. Keys of different kinds have no order.
fn sort(items: &mut [(Val, Val)]) -> Result<()> {
    let mut wrong = None;
    items.sort_by(|(a, _), (b, _)| {
        let order = match (a, b) {
            (Val::Text(a), Val::Text(b)) => Some(a.cmp(b)),
            (a, b) => a
                .number()
                .and_then(|number| number.partial_cmp(&b.number()?)),
        };
        order.unwrap_or_else(|| {
            wrong.get_or_insert_with(|| {
                let (a, b) = (class_name(a), class_name(b));
                type_error(format!(
                    "'<' not supported between instances of '{a}' and '{b}'"
                ))
            });
            std::cmp::Ordering::Equal
        })
    });
    wrong.map_or(Ok(()), Err)
}

fn not_plain(value: &Val) -> Error {
    let class = class_name(value);
    type_error(format!("Object of type {class} is not JSON serializable"))
}

fn is_plain(value: &Val) -> bool {
    match value {
        Val::List(list) => list.items().iter().all(is_plain),
        Val::Tuple(items) => items.iter().all(is_plain),
        Val::Dict(dict) => dict
            .items()
            .iter()
            .all(|(key, value)| !matches!(key.0, Val::Object(_)) && is_plain(value)),
        Val::Bytes(_) | Val::Set(_) | Val::Object(_) => false,
        _ => true,
    }
}

/// The value without objects: a member of an enumeration is its value, a class that comes from a dictionary is one,
/// and `default` changes what JSON does not know.
fn plain<'a>(
    value: &'a Val,
    default: Option<&'a Val>,
    depth: usize,
    world: &'a World,
) -> BoxFuture<'a, Result> {
    Box::pin(async move {
        if depth > MOST_DEPTH {
            return Err(value_error("Circular reference detected"));
        }
        let object = match value {
            Val::Dict(dict) => {
                let items: Vec<_> = dict
                    .items()
                    .iter()
                    .map(|(key, value)| (key.0.clone(), value.clone()))
                    .collect();
                let all = Dict::default();
                for (key, value) in items {
                    let key = known(&key).unwrap_or(key);
                    let value = plain(&value, default, depth + 1, world).await?;
                    all.items().insert(Key(key), value);
                }
                return Ok(Val::Dict(Arc::new(all)));
            }
            Val::List(_) | Val::Tuple(_) => {
                let mut all = Vec::new();
                for item in crate::record::items_of(value).unwrap_or_default() {
                    all.push(plain(&item, default, depth + 1, world).await?);
                }
                return Ok(all.into_iter().collect());
            }
            Val::Bytes(_) | Val::Set(_) | Val::Object(_) => value,
            other => return Ok(other.clone()),
        };
        if let Some(value) = known(object) {
            return Ok(value);
        }
        if world.is_a(object, "builtins:dict") {
            let all = Dict::default();
            for pair in world
                .items(&world.call(object, "items", Args::default()).await?)
                .await?
            {
                if let [key, value] = world.items(&pair).await?.as_slice() {
                    all.put(key.clone(), value.clone());
                }
            }
            return plain(&Val::Dict(Arc::new(all)), default, depth, world).await;
        }
        let is_list = object.as_object::<crate::record::Record>().is_some()
            || world.is_a(object, "builtins:list")
            || world.is_a(object, "builtins:tuple")
            || world
                .record(object)
                .is_some_and(|record| record.kind == ferrmes_objects::RecordKind::Tuple);
        if is_list {
            let items: Val = world.items(object).await?.into_iter().collect();
            return plain(&items, default, depth, world).await;
        }
        let Some(function) = default else {
            return Err(not_plain(object));
        };
        let changed = world.run(function, Args::new([object.clone()])).await?;
        plain(&changed, default, depth + 1, world).await
    })
}

/// The value of a member of an enumeration of texts or of numbers.
fn known(value: &Val) -> Option<Val> {
    let Val::Object(object) = value else {
        return None;
    };
    object
        .key()
        .filter(|key| matches!(key, Val::Text(_) | Val::Int(_) | Val::Float(_)))
}

async fn write(value: &Val, args: &Args, world: &World) -> Result<String> {
    let writer = Writer::of(args);
    let mut done = String::new();
    if is_plain(value) {
        writer.write(value, 0, &mut done)?;
    } else {
        let value = plain(value, args.named("default"), 0, world).await?;
        writer.write(&value, 0, &mut done)?;
    }
    Ok(done)
}

/// `json.dumps`.
pub async fn dumps(args: Args, world: &World) -> Result<String> {
    let value = args.given(0, "obj").cloned().unwrap_or_default();
    write(&value, &args, world).await
}

async fn dump(args: Args, world: &World) -> Result<()> {
    let value = args.given(0, "obj").cloned().unwrap_or_default();
    let text = write(&value, &args, world).await?;
    let file = args.need(1, "fp")?;
    world.call(file, "write", Args::new([text.into()])).await?;
    Ok(())
}

async fn load(mut args: Args, world: &World) -> Result {
    let text = world
        .call(args.need(0, "fp")?, "read", Args::default())
        .await?;
    args.named.retain(|(name, _)| name != "fp");
    args.items = vec![text];
    loads(&args)
}

pub(crate) static NAMES: Names = &[
    ("json:loads", quick!(loads)),
    (
        "json.decoder:JSONDecoder",
        class!(
            &[],
            quickly!(|_: &Args| Ok::<_, Error>(Val::object(Decoder)))
        ),
    ),
    ("json:JSONDecoder", Native::Same("json.decoder:JSONDecoder")),
    ("json:dumps", calls!(dumps)),
    ("json:load", calls!(load)),
    ("json:dump", calls!(dump)),
    (
        "json.decoder:JSONDecodeError",
        class!(&["builtins:ValueError"], quickly!(make_error)),
    ),
    (
        "json:JSONDecodeError",
        Native::Same("json.decoder:JSONDecodeError"),
    ),
];
