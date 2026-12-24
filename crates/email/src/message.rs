//! A mail with its headers and parts, as `email.message.Message` with the rules `compat32`.

use std::{borrow::Cow, sync::Arc};

use ferrmes_base::python::{is_space, strip};

use crate::{
    address::{quote, unquote},
    charset,
    coding::{byte_lines, from_part, from_quoted, from_uu, raw_unicode},
    text::ascii,
};

/// The value of a header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Text(String),
    /// A header of a mail that breaks the rules: it has bytes that are no ASCII. Nobody knows their charset.
    Raw(Vec<u8>),
}

impl Value {
    /// `str(value)`.
    pub fn text(&self) -> Cow<'_, str> {
        match self {
            Self::Text(text) => text.into(),
            Self::Raw(bytes) => ascii(bytes),
        }
    }
}

/// The value of a parameter of a header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Param {
    Text(String),
    /// The charset, the language and the text (RFC 2231): `utf-8''caf%C3%A9`.
    Coded(Option<String>, Option<String>, String),
}

impl Param {
    fn unquoted(self) -> Self {
        match self {
            Self::Text(text) => Self::Text(unquote(&text)),
            Self::Coded(charset, language, text) => Self::Coded(charset, language, unquote(&text)),
        }
    }

    /// `email.utils.collapse_rfc2231_value`.
    pub fn collapsed(&self) -> String {
        match self {
            Self::Text(text) => unquote(text),
            Self::Coded(charset, _, text) => {
                let charset = charset.as_deref().unwrap_or("us-ascii");
                let decoded = charset::decode(&raw_unicode(text), charset);
                decoded.unwrap_or_else(|_| unquote(text))
            }
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Payload {
    #[default]
    None,
    /// The text of a mail without parts. A server can send bytes that are no ASCII here.
    Text(Vec<u8>),
    Parts(Vec<Arc<Message>>),
}

/// What `get_payload` gives without `decode=True`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content<'a> {
    None,
    Text(String),
    Parts(&'a [Arc<Message>]),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Message {
    pub headers: Vec<(String, Value)>,
    pub payload: Payload,
    /// The text before the first part, and after the last one.
    pub preamble: Option<Vec<u8>>,
    pub epilogue: Option<Vec<u8>>,
    /// The mail is a part of a digest. Then it is a mail itself if it does not say what it is.
    pub is_in_digest: bool,
}

impl Message {
    pub fn get_all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Value> {
        let all = self.headers.iter();
        all.filter(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value)
    }

    pub fn get<'a>(&'a self, name: &'a str) -> Option<&'a Value> {
        self.get_all(name).next()
    }

    fn header_text(&self, name: &str) -> Option<String> {
        self.get(name).map(|value| value.text().into_owned())
    }

    /// `message[name] = value`: one more header.
    pub fn add(&mut self, name: &str, value: impl Into<String>) {
        self.headers
            .push((name.to_owned(), Value::Text(value.into())));
    }

    /// `del message[name]`.
    pub fn remove(&mut self, name: &str) {
        self.headers
            .retain(|(key, _)| !key.eq_ignore_ascii_case(name));
    }

    pub fn content_type(&self) -> String {
        let Some(value) = self.header_text("content-type") else {
            let default = if self.is_in_digest {
                "message/rfc822"
            } else {
                "text/plain"
            };
            return default.to_owned();
        };
        let kind = first_part(&value).to_lowercase();
        if kind.matches('/').count() == 1 {
            kind
        } else {
            "text/plain".to_owned()
        }
    }

    pub fn main_type(&self) -> String {
        let kind = self.content_type();
        kind.split_once('/')
            .map_or(kind.clone(), |(main, _)| main.to_owned())
    }

    pub fn sub_type(&self) -> String {
        let kind = self.content_type();
        kind.split_once('/')
            .map_or_else(String::new, |(_, sub)| sub.to_owned())
    }

    /// The parameters of a header, with the quotes. The first one is the value itself, such as `text/plain`.
    pub(crate) fn quoted_params(&self, header: &str) -> Option<Vec<(String, Param)>> {
        let value = self.header_text(header)?;
        let params = split_params(&value).into_iter().map(|part| {
            let (name, value) = part.split_once('=').unwrap_or((&part, ""));
            (strip(name).to_owned(), strip(value).to_owned())
        });
        Some(decoded_params(params.collect()))
    }

    /// `get_params(header=header)`.
    pub fn params(&self, header: &str) -> Option<Vec<(String, Param)>> {
        let params = self.quoted_params(header)?.into_iter();
        Some(
            params
                .map(|(name, param)| (name, param.unquoted()))
                .collect(),
        )
    }

    /// `get_param(name, header=header)`.
    pub fn param(&self, name: &str, header: &str) -> Option<Param> {
        let name = name.to_lowercase();
        let mut params = self.quoted_params(header)?.into_iter();
        let (_, param) = params.find(|(key, _)| key.to_lowercase() == name)?;
        Some(param.unquoted())
    }

    pub fn file_name(&self) -> Option<String> {
        let name = self
            .param("filename", "content-disposition")
            .or_else(|| self.param("name", "content-type"))?;
        Some(strip(&name.collapsed()).to_owned())
    }

    pub fn boundary(&self) -> Option<String> {
        let boundary = self.param("boundary", "content-type")?.collapsed();
        Some(boundary.trim_end_matches(is_space).to_owned())
    }

    pub fn content_charset(&self) -> Option<String> {
        let charset = match self.param("charset", "content-type")? {
            Param::Text(text) => text,
            Param::Coded(charset, _, text) => {
                let charset = charset.as_deref().filter(|charset| !charset.is_empty());
                let of = charset.unwrap_or("us-ascii");
                charset::decode_strict(&raw_unicode(&text), of).unwrap_or(text)
            }
        };
        charset.is_ascii().then(|| charset.to_lowercase())
    }

    pub fn is_multipart(&self) -> bool {
        matches!(self.payload, Payload::Parts(_))
    }

    /// The bytes of the content: `get_payload(decode=True)`. `None` for a mail with parts, or without a content.
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let Payload::Text(text) = &self.payload else {
            return None;
        };
        let coding = self.header_text("content-transfer-encoding");
        let coding = coding.unwrap_or_default();
        let bytes = match strip(&coding).to_lowercase().as_str() {
            "quoted-printable" => from_quoted(text),
            "base64" => from_part(&byte_lines(text).collect::<Vec<_>>().concat()),
            "x-uuencode" | "uuencode" | "uue" | "x-uue" => {
                from_uu(text).unwrap_or_else(|| text.clone())
            }
            _ => text.clone(),
        };
        Some(bytes)
    }

    /// `get_payload()`.
    pub fn content(&self) -> Content<'_> {
        match &self.payload {
            Payload::None => Content::None,
            Payload::Parts(parts) => Content::Parts(parts),
            Payload::Text(bytes) if bytes.is_ascii() => Content::Text(ascii(bytes).into_owned()),
            Payload::Text(bytes) => {
                let charset = self.content_charset();
                let decoded = charset::decode(bytes, charset.as_deref().unwrap_or("ascii"));
                Content::Text(decoded.unwrap_or_else(|_| ascii(bytes).into_owned()))
            }
        }
    }

    /// `attach(part)`. An error for a mail that has a text.
    pub fn attach(&mut self, part: Arc<Self>) -> Result<(), ()> {
        match &mut self.payload {
            Payload::None => self.payload = Payload::Parts(vec![part]),
            Payload::Parts(parts) => parts.push(part),
            Payload::Text(_) => return Err(()),
        }
        Ok(())
    }

    /// The mail and all of its parts, from the first to the last: `walk()`.
    pub fn walk(self: &Arc<Self>) -> Vec<Arc<Self>> {
        let (mut all, mut open) = (Vec::new(), vec![self]);
        while let Some(message) = open.pop() {
            all.push(Arc::clone(message));
            if let Payload::Parts(parts) = &message.payload {
                open.extend(parts.iter().rev());
            }
        }
        all
    }

    /// `set_boundary(boundary)`. It changes nothing in a mail without a `Content-Type`.
    pub(crate) fn set_boundary(&mut self, boundary: &str) {
        let Some(mut params) = self.quoted_params("content-type") else {
            return;
        };
        let value = Param::Text(format!("\"{boundary}\""));
        let mut is_there = false;
        for (name, old) in &mut params {
            if name.to_lowercase() == "boundary" {
                (*name, *old) = ("boundary".to_owned(), value.clone());
                is_there = true;
            }
        }
        if !is_there {
            params.push(("boundary".to_owned(), value));
        }
        let parts = params.iter().map(|(name, value)| match value {
            Param::Text(text) if text.is_empty() => name.clone(),
            // Python writes three values for a coded one. No mail that Hermes writes has such a parameter.
            Param::Text(text) | Param::Coded(_, _, text) => format!("{name}={text}"),
        });
        let line = parts.collect::<Vec<_>>().join("; ");
        for (name, value) in &mut self.headers {
            if name.eq_ignore_ascii_case("content-type") {
                *value = Value::Text(line.clone());
            }
        }
    }
}

/// The value of a header without its parameters: `_splitparam(value)[0]`.
fn first_part(value: &str) -> &str {
    strip(value.split_once(';').map_or(value, |(first, _)| first))
}

/// `text.find(letter, start)`, with -1 for none.
fn find(text: &str, letter: u8, start: i64) -> i64 {
    let start = place(text, start);
    let found = text.as_bytes()[start..]
        .iter()
        .position(|byte| *byte == letter);
    found.map_or(-1, |found| i64::try_from(start + found).unwrap_or(-1))
}

/// The place that Python takes for an index: a negative one counts from the end.
fn place(text: &str, index: i64) -> usize {
    let length = i64::try_from(text.len()).unwrap_or(i64::MAX);
    let index = if index < 0 { index + length } else { index };
    usize::try_from(index.clamp(0, length)).unwrap_or_default()
}

/// `text[start:end]`.
fn slice(text: &str, start: i64, end: i64) -> &str {
    text.get(place(text, start)..place(text, end))
        .unwrap_or_default()
}

/// `email.message._parseparam`: the parts between the `;` that are not in quotes.
fn split_params(value: &str) -> Vec<String> {
    let text = format!(";{value}");
    let length = i64::try_from(text.len()).unwrap_or(i64::MAX);
    let mut parts = Vec::new();
    let mut start = 0;
    while find(&text, b';', start) == start {
        start += 1;
        let mut end = find(&text, b';', start);
        let (mut from, mut quotes) = (start, 0_i64);
        // The odd exchange of the two places is the one of Python.
        while end > 0 {
            let part = slice(&text, from, end);
            let (all, hidden) = (part.matches('"').count(), part.matches("\\\"").count());
            quotes += i64::try_from(all - hidden).unwrap_or_default();
            if quotes % 2 == 0 {
                break;
            }
            let next = find(&text, b';', end + 1);
            (end, from) = (from, next);
        }
        if end < 0 {
            end = length;
        }
        let part = slice(&text, start, end);
        let part = match part.split_once('=') {
            None => part.to_owned(),
            Some((name, value)) => {
                let name = name.trim_end_matches(is_space).to_lowercase();
                format!("{name}={}", value.trim_start_matches(is_space))
            }
        };
        parts.push(strip(&part).to_owned());
        start = end;
    }
    parts
}

/// A part of a parameter that has several of them: its number, its text, and whether it is coded.
type Piece = (Option<u64>, String, bool);

/// The name and the number of `name*1*` or `name*`.
fn continued(name: &str) -> Option<(&str, Option<u64>)> {
    let is_name = |name: &str| {
        let is_letter = |letter: u8| letter.is_ascii_alphanumeric() || letter == b'_';
        !name.is_empty() && name.bytes().all(is_letter)
    };
    let (name, rest) = name.split_once('*')?;
    if !is_name(name) {
        return None;
    }
    if rest.is_empty() {
        return Some((name, None));
    }
    let digits = rest.strip_suffix('*').unwrap_or(rest);
    let is_number = !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit());
    // A number that is too large for this computer comes last.
    is_number.then(|| (name, Some(digits.parse().unwrap_or(u64::MAX))))
}

/// `email.utils.decode_params`.
fn decoded_params(params: Vec<(String, String)>) -> Vec<(String, Param)> {
    let text = |value: &str| Param::Text(format!("\"{}\"", quote(value)));
    let mut params = params.into_iter();
    let first = params
        .next()
        .map(|(name, value)| (name, Param::Text(value)));
    let mut decoded: Vec<_> = first.into_iter().collect();
    let mut several: Vec<(String, Vec<Piece>)> = Vec::new();
    for (name, value) in params {
        let value = unquote(&value);
        let Some((plain, number)) = continued(&name) else {
            decoded.push((name, text(&value)));
            continue;
        };
        let piece = (number, value, name.ends_with('*'));
        match several.iter_mut().find(|(known, _)| known == plain) {
            Some((_, pieces)) => pieces.push(piece),
            None => several.push((plain.to_owned(), vec![piece])),
        }
    }
    for (name, mut pieces) in several {
        if pieces.iter().any(|(number, ..)| *number == Some(0)) {
            pieces.retain(|(number, ..)| number.is_some());
        }
        pieces.sort_by_key(|(number, ..)| number.unwrap_or_default());
        let is_coded = pieces.iter().any(|(.., is_coded)| *is_coded);
        let joined: String = pieces
            .iter()
            .map(|(_, text, is_coded)| {
                if *is_coded {
                    from_percent(text)
                } else {
                    text.clone()
                }
            })
            .collect();
        if !is_coded {
            decoded.push((name, text(&joined)));
            continue;
        }
        let joined = quote(&joined);
        let param = match joined.splitn(3, '\'').collect::<Vec<_>>()[..] {
            [charset, language, text] => Param::Coded(
                Some(charset.to_owned()),
                Some(language.to_owned()),
                format!("\"{text}\""),
            ),
            _ => Param::Coded(None, None, format!("\"{joined}\"")),
        };
        decoded.push((name, param));
    }
    decoded
}

/// `urllib.parse.unquote(text, encoding="latin-1")`.
fn from_percent(text: &str) -> String {
    let mut parts = text.split('%');
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        let code = part
            .get(..2)
            .filter(|code| code.bytes().all(|digit| digit.is_ascii_hexdigit()));
        if let Some(byte) = code.and_then(|code| u8::from_str_radix(code, 16).ok()) {
            plain.push(char::from(byte));
            plain.push_str(&part[2..]);
        } else {
            plain.push('%');
            plain.push_str(part);
        }
    }
    plain
}
