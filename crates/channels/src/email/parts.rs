//! A borrowed view of Python's compat32 MIME structure. The same field
//! reader handles preflight and full messages. Only the latter walks bodies.
//! A malformed line starts the body verbatim. A later boundary cannot
//! repair the first missing delimiter and make a new attachment appear.

use std::borrow::Cow;

use percent_encoding::percent_decode_str;

use super::decode;
use crate::python::strip;

pub(super) struct Part<'a> {
    pub fields: Vec<(&'a str, &'a [u8])>,
    pub body: &'a [u8],
    pub mime: String,
}

fn without_newline(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\r\n")
        .or_else(|| line.strip_suffix(b"\n"))
        .or_else(|| line.strip_suffix(b"\r"))
        .unwrap_or(line)
}

/// Offsets of physical lines, preserving CR, LF and CRLF even when mixed.
fn lines(raw: &[u8]) -> impl Iterator<Item = (usize, usize)> + '_ {
    let mut end = 0;
    std::iter::from_fn(move || {
        let start = end;
        if start == raw.len() {
            return None;
        }
        while end < raw.len() {
            let byte = raw[end];
            end += 1;
            if byte == b'\r' {
                end += usize::from(raw.get(end) == Some(&b'\n'));
                break;
            }
            if byte == b'\n' {
                break;
            }
        }
        Some((start, end))
    })
}

fn unquote(text: &str) -> String {
    if let Some(value) = text.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        value.replace("\\\\", "\\").replace("\\\"", "\"")
    } else {
        text.strip_prefix('<')
            .and_then(|s| s.strip_suffix('>'))
            .unwrap_or(text)
            .to_owned()
    }
}

fn parameters(raw: &str) -> impl Iterator<Item = (&str, &str)> {
    let mut quoted = false;
    let mut backslash = false;
    raw.split(move |c| {
        if c == '"' && !backslash {
            quoted = !quoted;
        }
        backslash = c == '\\';
        c == ';' && !quoted
    })
    .skip(1)
    .map(|pair| {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        (strip(key), strip(value))
    })
}

fn file_parameter(raw: &[u8], key: &str, damaged: &str) -> String {
    let utf8 = std::str::from_utf8(raw).ok().and_then(|header| {
        parameters(header).find_map(|(name, value)| {
            (name.eq_ignore_ascii_case(key)
                && value
                    .chars()
                    .any(|ch| matches!(ch, '\u{0590}'..='\u{05ff}')))
            .then_some(value)
        })
    });
    let value = utf8.unwrap_or(damaged);
    if let Some(bare) = value.strip_prefix('"')
        && !bare.contains('"')
    {
        return bare.to_owned();
    }
    unquote(value)
}

/// A plain parameter takes precedence over RFC 2231 continuations. Join
/// bytes before decoding, because a character can span two segments.
fn parameter(raw: &[u8], name: &str) -> Option<String> {
    let header = decode::ascii(raw);
    let mut segments = Vec::new();
    for (key, value) in parameters(&header) {
        if key.eq_ignore_ascii_case(name) {
            // ferrmes-7hd. A plain filename sometimes lacks its end
            // quote, or contains raw UTF-8 Hebrew instead of RFC 2231.
            if matches!(name, "filename" | "name") {
                return Some(file_parameter(raw, key, value));
            }
            return Some(unquote(value));
        }
        let suffix = match key.split_once('*') {
            Some((key, suffix)) if key.eq_ignore_ascii_case(name) => suffix,
            _ => continue,
        };
        let encoded = suffix.is_empty() || suffix.ends_with('*');
        let index = if suffix.is_empty() {
            None
        } else {
            let digits = suffix.strip_suffix('*').unwrap_or(suffix);
            let Ok(number) = digits.parse::<u64>() else {
                continue;
            };
            Some(number)
        };
        segments.push((index, encoded, unquote(value)));
    }
    if segments.is_empty() {
        return None;
    }
    if segments.iter().any(|(index, _, _)| *index == Some(0)) {
        segments.retain(|(index, _, _)| index.is_some());
    }
    segments.sort_by_key(|(index, _, _)| index.unwrap_or(0));
    let mut extended = false;
    let mut bytes = Vec::new();
    for (_, encoded, value) in segments {
        if encoded {
            extended = true;
            bytes.extend(percent_decode_str(&value.replace('\u{fffd}', r"\ufffd")));
        } else {
            bytes.extend(value.as_bytes());
        }
    }
    if !extended {
        return Some(String::from_utf8_lossy(&bytes).into_owned());
    }
    let mut fields = bytes.splitn(3, |&c| c == b'\'');
    let charset = fields.next().and_then(|raw| std::str::from_utf8(raw).ok());
    fields.next();
    Some(match fields.next() {
        Some(payload) => decode::text(payload, charset),
        None => decode::ascii(&bytes),
    })
}

impl<'a> Part<'a> {
    pub fn parse(raw: &'a [u8], default: &str) -> Self {
        let mut fields = Vec::new();
        let mut active = None;
        let mut body = raw.len();
        for (start, end) in lines(raw) {
            let line = without_newline(&raw[start..end]);
            if matches!(line.first(), Some(b' ' | b'\t')) {
                continue;
            }
            if let Some((name, value)) = active.take() {
                fields.push((name, without_newline(&raw[value..start])));
            }
            if line.is_empty() {
                body = end;
                break;
            }
            if line.starts_with(b"From ") {
                continue;
            }
            let Some(colon) = line.iter().position(|&byte| byte == b':') else {
                body = start;
                break;
            };
            let name = &line[..colon];
            if !name.iter().all(u8::is_ascii_graphic) {
                body = start;
                break;
            }
            if let Ok(name) = std::str::from_utf8(name)
                && !name.is_empty()
            {
                let mut value = colon + 1;
                while matches!(line.get(value), Some(b' ' | b'\t')) {
                    value += 1;
                }
                active = Some((name, start + value));
            }
        }
        if let Some((name, value)) = active {
            fields.push((name, without_newline(&raw[value..])));
        }
        let mut part = Self {
            fields,
            body: &raw[body..],
            mime: default.to_owned(),
        };
        if let Some(raw) = part.field("Content-Type") {
            let header = decode::ascii(raw);
            let kind = strip(header.split(';').next().unwrap_or_default());
            part.mime = if kind.matches('/').count() == 1 {
                kind.to_lowercase()
            } else {
                "text/plain".to_owned()
            };
        }
        part
    }

    pub fn field(&self, name: &str) -> Option<&'a [u8]> {
        self.fields
            .iter()
            .find_map(|(key, value)| key.eq_ignore_ascii_case(name).then_some(*value))
    }

    fn content_parameter(&self, name: &str) -> Option<String> {
        parameter(self.field("Content-Type")?, name)
    }

    pub fn file_name(&self) -> String {
        let name = self
            .field("Content-Disposition")
            .and_then(|value| parameter(value, "filename"))
            .or_else(|| self.content_parameter("name"));
        if let Some(name) = name
            && !strip(&name).is_empty()
        {
            return decode::header(strip(&name));
        }
        let subtype = self
            .mime
            .split_once('/')
            .map(|(_, subtype)| subtype)
            .filter(|ext| !ext.is_empty())
            .unwrap_or("bin");
        format!("attachment.{subtype}")
    }

    pub fn payload(&self) -> Cow<'a, [u8]> {
        let mut body = self.body;
        // With a closing delimiter but no opening one, Python keeps
        // everything before the closing line as a literal body.
        if self.mime.starts_with("multipart/")
            && let Some(boundary) = self.content_parameter("boundary")
        {
            let close = format!("--{}--", boundary.trim_end());
            if let Some((end, _)) = lines(body)
                .find(|&(start, end)| body[start..end].trim_ascii_end() == close.as_bytes())
            {
                body = &body[..end];
            }
        }
        decode::payload(body, self.field("Content-Transfer-Encoding"))
    }

    pub fn text(&self) -> String {
        self.body_text().unwrap_or_default()
    }

    /// Hermes selects the first nonempty transfer-decoded payload. A charset
    /// decoder may then consume every byte, for example a lone UTF-8 BOM.
    pub fn body_text(&self) -> Option<String> {
        let charset = self.content_parameter("charset").filter(|s| s.is_ascii());
        if self.mime.starts_with("text/") {
            return readable(
                self.body,
                self.field("Content-Transfer-Encoding"),
                charset.as_deref(),
            );
        }
        let payload = self.payload();
        (!payload.is_empty()).then(|| decode::text(&payload, charset.as_deref()))
    }

    pub fn children(&self) -> Option<Vec<Self>> {
        if self.mime.starts_with("message/") {
            return Some(vec![Self::parse(self.body, "text/plain")]);
        }
        if !self.mime.starts_with("multipart/") {
            return None;
        }
        let boundary = self.content_parameter("boundary")?;
        let marker = format!("--{}", boundary.trim_end());
        let default = if self.mime == "multipart/digest" {
            "message/rfc822"
        } else {
            "text/plain"
        };
        let mut parts = Vec::new();
        let mut begin = None;
        for (start, end) in lines(self.body) {
            let line = without_newline(&self.body[start..end]);
            let Some(suffix) = line.strip_prefix(marker.as_bytes()) else {
                continue;
            };
            let close = suffix.starts_with(b"--");
            let suffix = suffix.strip_prefix(b"--").unwrap_or(suffix);
            if !suffix.iter().all(|byte| matches!(byte, b' ' | b'\t')) {
                continue;
            }
            if let Some(head) = begin
                && (head != start || close)
            {
                parts.push(Self::parse(
                    without_newline(&self.body[head..start]),
                    default,
                ));
            }
            if close && begin.is_some() {
                return Some(parts);
            }
            if !close {
                begin = Some(end);
            }
        }
        // The Python feed parser also strips the final line break when
        // the closing delimiter is missing. No opening delimiter means
        // this is a single, damaged message with a literal body.
        let head = begin?;
        parts.push(Self::parse(without_newline(&self.body[head..]), default));
        Some(parts)
    }
}

/// ferrmes-zb1. An independently readable base64 prefix is followed
/// by plain lines. Keep their original line endings and intervening text.
fn with_footer(raw: &[u8], charset: Option<&str>) -> Option<String> {
    let mut end = 0;
    let mut padded = false;
    for (start, next) in lines(raw) {
        let line = raw[start..next].trim_ascii();
        if line.is_empty() {
            continue;
        }
        let plain = line
            .iter()
            .any(|byte| !byte.is_ascii_alphanumeric() && !b"+/=".contains(byte));
        if padded || plain {
            if end == 0 {
                return None;
            }
            if !padded && line.iter().any(u8::is_ascii_whitespace) {
                use base64::{Engine as _, engine::general_purpose::STANDARD};
                let compact: Vec<_> = raw
                    .iter()
                    .copied()
                    .filter(|c| !c.is_ascii_whitespace())
                    .collect();
                if let Ok(bytes) = STANDARD.decode(compact)
                    && (charset.is_some_and(|s| {
                        !s.eq_ignore_ascii_case("utf-8") && !s.eq_ignore_ascii_case("utf8")
                    }) || std::str::from_utf8(&bytes).is_ok())
                {
                    return Some(readable_bytes(&bytes, charset));
                }
            }
            let suffix = std::str::from_utf8(&raw[start..]).ok()?;
            // A damaged MIME delimiter or a corrupt digit in a wrapped
            // encoding is not an appended plain-text line.
            if suffix.lines().any(|line| {
                line.starts_with("Content-Type:") || line.starts_with("Content-Transfer-Encoding:")
            }) || suffix.chars().any(|c| c.is_control() && !c.is_whitespace())
            {
                return None;
            }
            let signal = line
                .iter()
                .filter(|c| !c.is_ascii_alphanumeric() && !b"+/=".contains(c))
                .count();
            if !padded && !line.contains(&b' ') && signal < 2 {
                return None;
            }
            let prefix = &raw[..end];
            let digits = prefix.iter().filter(|b| !b.is_ascii_whitespace()).count();
            if !digits.is_multiple_of(4) {
                return None;
            }
            let payload = decode::base64(prefix)?;
            let mut text = readable_bytes(&payload, charset);
            if !text.ends_with('\n') {
                text.push('\n');
            }
            text += suffix;
            return Some(text);
        }
        padded = line.ends_with(b"=");
        end = next;
    }
    None
}

fn readable_bytes(payload: &[u8], charset: Option<&str>) -> String {
    if charset.is_some_and(|label| strip(label).eq_ignore_ascii_case("iso-8859-1"))
        && payload.iter().any(|b| (0x80..=0x9f).contains(b))
    {
        return decode::text(payload, Some("windows-1252"));
    }
    decode::text(payload, charset)
}

/// The four text repairs in ferrmes-zb1 apply only to text, never to
/// binary attachments or a fallback body from malformed multipart mail.
fn readable(raw: &[u8], encoding: Option<&[u8]>, charset: Option<&str>) -> Option<String> {
    let mut coding = encoding.unwrap_or_default();
    if let Some(open) = coding.iter().position(|c| *c == b'(')
        && coding.trim_ascii_end().ends_with(b")")
    {
        coding = coding[..open].trim_ascii_end();
    }
    if coding.eq_ignore_ascii_case(b"base64")
        && let Some(text) = with_footer(raw, charset)
    {
        return Some(text);
    }
    let mut joined = Vec::new();
    let mut body = raw;
    if coding.eq_ignore_ascii_case(b"quoted-printable") && raw.windows(2).any(|pair| pair == b"= ")
    {
        let mut copied = 0;
        for (start, end) in lines(raw) {
            let line = without_newline(&raw[start..end]);
            if start + line.len() != end && line.ends_with(b"= ") {
                joined.extend_from_slice(&raw[copied..start + line.len() - 1]);
                copied = start + line.len();
            }
        }
        if copied != 0 {
            joined.extend_from_slice(&raw[copied..]);
            body = &joined;
        }
    }
    let payload = decode::payload(body, Some(coding));
    (!payload.is_empty()).then(|| readable_bytes(&payload, charset))
}

#[test]
fn hermes_wrapped_base64_whitespace_is_not_a_plain_footer() {
    let mail = "Content-Transfer-Encoding: base64\r\n\r\nYWJj\r\nZG Vm\r\nZ2hp\r\n";
    assert_eq!(
        Part::parse(mail.as_bytes(), "text/plain").text(),
        "abcdefghi"
    );
    let multipart =
        format!("Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\n{mail}--b--\r\n");
    assert_eq!(
        Part::parse(multipart.as_bytes(), "text/plain")
            .children()
            .unwrap()[0]
            .text(),
        "abcdefghi"
    );
}
