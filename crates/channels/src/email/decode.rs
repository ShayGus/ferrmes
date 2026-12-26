//! MIME character sets and transfer encodings. The wire format follows
//! Python 3.14's email module, including malformed encoded words.

use std::{borrow::Cow, sync::LazyLock};

use base64::{
    Engine as _, alphabet,
    engine::{GeneralPurpose, general_purpose::PAD_INDIFFERENT},
};
use mail_parser::Charset;
use regex::Regex;

use super::pattern;
use crate::python::{lines, strip, strip_start};

// Python accepts non-zero pad bits and missing padding in mail.
const BASE64: GeneralPurpose = GeneralPurpose::new(
    &alphabet::STANDARD,
    PAD_INDIFFERENT.with_decode_allow_trailing_bits(true),
);

pub(super) fn text(bytes: &[u8], label: Option<&str>) -> String {
    let label = strip(label.unwrap_or_default())
        .trim_matches(['"', '\''])
        .to_ascii_lowercase();
    let label = if label.contains("--") {
        label
            .split('-')
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    } else {
        label
    };
    let charset = match label.as_str() {
        // Browsers read both labels as Windows-1252. Python distinguishes them.
        "us-ascii" | "ascii" => return ascii(bytes),
        "iso-8859-1" | "iso8859-1" | "iso_8859-1" | "latin1" | "latin-1" | "ansi_x3.110-1983" => {
            return bytes.iter().copied().map(char::from).collect();
        }
        "cp-850" => Charset::Ibm850,
        "gb2312" | "gbk" => Charset::Gb18030,
        "ks_c_5601-1987" => Charset::EucKr,
        "utf-8-sig" => {
            return String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes))
                .into_owned();
        }
        _ => Charset::from_label(label.as_bytes()).unwrap_or(Charset::Utf8),
    };
    let result = charset.decode(bytes);
    if charset == Charset::Iso2022Jp && result.contains(char::REPLACEMENT_CHARACTER) {
        return damaged_japanese(bytes);
    }
    result.into_owned()
}

// Python consumes a bad JIS pair as one unit even if its second
// byte starts another escape. WHATWG decoders resynchronize there.
fn damaged_japanese(mut bytes: &[u8]) -> String {
    #[derive(Clone, Copy)]
    enum Set {
        Ascii,
        Roman,
        Jis,
    }
    let mut set = Set::Ascii;
    let mut text = String::new();
    while let Some((&first, rest)) = bytes.split_first() {
        bytes = rest;
        if first == 0x1b {
            match bytes {
                [b'(', b'B', rest @ ..] => {
                    set = Set::Ascii;
                    bytes = rest;
                }
                [b'(', b'J', rest @ ..] => {
                    set = Set::Roman;
                    bytes = rest;
                }
                [b'$', b'B' | b'@', rest @ ..] => {
                    set = Set::Jis;
                    bytes = rest;
                }
                [b'$' | b'(' | b')' | b'&', ..] | [] => {
                    let count = bytes
                        .iter()
                        .position(|c| matches!(*c, b'@'..=b'Z'))
                        .map_or(bytes.len(), |i| i + 1);
                    text.push(char::REPLACEMENT_CHARACTER);
                    bytes = &bytes[count..];
                }
                _ => {
                    let count = bytes
                        .iter()
                        .position(|c| matches!(*c, b'@'..=b'Z'))
                        .map_or(bytes.len(), |i| i + 1);
                    text.push('\x1b');
                    text.push_str(&ascii(&bytes[..count]));
                    bytes = &bytes[count..];
                }
            }
        } else if first >= 128 {
            text.push(char::REPLACEMENT_CHARACTER);
        } else if first < 32 {
            text.push(char::from(first));
        } else if matches!(set, Set::Jis) {
            let Some((&second, rest)) = bytes.split_first() else {
                text.push(char::REPLACEMENT_CHARACTER);
                break;
            };
            bytes = rest;
            if (0x21..=0x74).contains(&first) && (0x21..=0x7e).contains(&second) {
                text += &Charset::EucJp.decode(&[first | 128, second | 128]);
            } else {
                text.push(char::REPLACEMENT_CHARACTER);
            }
        } else {
            text.push(match (set, first) {
                (Set::Roman, b'\\') => '¥',
                (Set::Roman, b'~') => '‾',
                _ => char::from(first),
            });
        }
    }
    text
}

pub(super) fn ascii(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|&byte| {
            if byte.is_ascii() {
                char::from(byte)
            } else {
                char::REPLACEMENT_CHARACTER
            }
        })
        .collect()
}

pub(super) fn base64(bytes: &[u8]) -> Option<Vec<u8>> {
    // In a broken body, Python drops embedded padding and all non-alphabet
    // characters before decoding. A lone trailing digit leaves the source intact.
    if let Ok(decoded) = BASE64.decode(bytes) {
        return Some(decoded);
    }
    let digits: Vec<_> = bytes
        .iter()
        .copied()
        .filter(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
        .collect();
    BASE64.decode(digits).ok()
}

// Python's body decoder preserves trailing spaces and even invalid
// '= ' soft breaks. Header Q words have no soft line breaks.
fn quoted_printable(mut raw: &[u8], header: bool) -> Vec<u8> {
    let mut result = Vec::with_capacity(raw.len());
    while let [byte, rest @ ..] = raw {
        raw = rest;
        if *byte == b'=' {
            let mut hex = [0];
            if let Some((pair, rest)) = raw.split_at_checked(2)
                && base16ct::mixed::decode(pair, &mut hex).is_ok()
            {
                result.push(hex[0]);
                raw = rest;
                continue;
            }
            if !header {
                match raw {
                    [] => break,
                    [b'\n' | b'\r', ..] => {
                        raw = raw
                            .iter()
                            .position(|&b| b == b'\n')
                            .map_or(&[][..], |i| &raw[i + 1..]);
                        continue;
                    }
                    [b'=', rest @ ..] => raw = rest,
                    _ => {}
                }
            }
        }
        result.push(if header && *byte == b'_' { b' ' } else { *byte });
    }
    result
}

pub(super) fn payload<'a>(raw: &'a [u8], encoding: Option<&[u8]>) -> Cow<'a, [u8]> {
    let encoding = encoding.map(<[u8]>::to_ascii_lowercase);
    match encoding.as_deref() {
        Some(b"base64") => Cow::Owned(base64(raw).unwrap_or_else(|| {
            raw.iter()
                .copied()
                .filter(|b| !matches!(b, b'\r' | b'\n'))
                .collect()
        })),
        Some(b"quoted-printable") => Cow::Owned(quoted_printable(raw, false)),
        Some(b"x-uuencode" | b"uuencode" | b"uue" | b"x-uue") => match uuencoding::decode(raw) {
            Ok(value) => Cow::Owned(value.data),
            Err(_) => Cow::Borrowed(raw),
        },
        // A transfer encoding followed by a comment is unknown to Python.
        _ => Cow::Borrowed(raw),
    }
}

// Header decoding first pads the *encoded word*, then discards stray
// bytes. If a quantum remains incomplete Python keeps the original field.
fn word_base64(input: &[u8]) -> Option<Vec<u8>> {
    if let Ok(decoded) = BASE64.decode(input) {
        return Some(decoded);
    }
    let mut digits = Vec::new();
    let mut trailing = 0;
    for &byte in input {
        if byte == b'=' {
            trailing += 1;
        } else if byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/') {
            digits.push(byte);
            trailing = 0;
        }
    }
    let added = (4 - input.len() % 4) % 4;
    let required = (4 - digits.len() % 4) % 4;
    if trailing + added < required {
        return None;
    }
    BASE64.decode(digits).ok()
}

struct Word {
    charset: Option<String>,
    bytes: Vec<u8>,
}

impl Word {
    fn plain(value: &str) -> Self {
        Self {
            charset: None,
            bytes: value.as_bytes().to_owned(),
        }
    }

    fn encoded(charset: &str, method: &str, bytes: &str) -> Option<Self> {
        let bytes = if method.eq_ignore_ascii_case("b") {
            word_base64(bytes.as_bytes())?
        } else {
            quoted_printable(bytes.as_bytes(), true)
        };
        Some(Self {
            charset: Some(charset.to_lowercase()),
            bytes,
        })
    }
}

/// compat32 wraps a field containing 8-bit bytes as a single
/// `unknown-8bit` chunk, even when some of it looks like encoded words.
pub(super) fn field(raw: &[u8]) -> String {
    if raw.is_ascii() {
        header(&String::from_utf8_lossy(raw))
    } else {
        String::from_utf8_lossy(raw).into_owned()
    }
}

/// Consecutive encoded words of one charset are one byte stream. One code
/// point can be split across words. Gaps beside plain text get an extra space.
#[must_use]
pub fn header(raw: &str) -> String {
    static WORD: LazyLock<Regex> = LazyLock::new(|| pattern(r"=\?([^?]*)\?([bBqQ])\?(.*?)\?="));
    if !WORD.is_match(raw) {
        return raw.to_owned();
    }
    let mut words: Vec<Word> = Vec::new();
    for line in lines(raw).map(strip_start) {
        let mut offset = 0;
        for found in WORD.captures_iter(line) {
            let Some(whole) = found.get(0) else { continue };
            let gap = &line[offset..whole.start()];
            let separator =
                strip(gap).is_empty() && words.last().is_some_and(|w| w.charset.is_some());
            if !gap.is_empty() && !separator {
                words.push(Word::plain(gap));
            }
            let Some(encoded) = Word::encoded(&found[1], &found[2], &found[3]) else {
                return raw.to_owned();
            };
            words.push(encoded);
            offset = whole.end();
        }
        if offset < line.len() {
            words.push(Word::plain(&line[offset..]));
        }
    }
    let mut joined: Vec<Word> = Vec::new();
    for word in words {
        if let Some(previous) = joined.last_mut()
            && previous.charset == word.charset
        {
            if previous.charset.is_none() {
                previous.bytes.push(b' ');
            }
            previous.bytes.extend(word.bytes);
        } else {
            joined.push(word);
        }
    }
    joined
        .into_iter()
        .map(|w| text(&w.bytes, w.charset.as_deref()))
        .collect::<Vec<_>>()
        .join(" ")
}

#[must_use]
pub fn html(value: &str) -> String {
    static TAGS: LazyLock<[(Regex, &str); 5]> = LazyLock::new(|| {
        [
            (pattern(r"(?i)<br\s*/?>"), "\n"),
            (pattern(r"(?i)<p[^>]*>"), "\n"),
            (pattern(r"(?i)</p>"), "\n"),
            (pattern(r"<[^>]+>"), ""),
            (pattern(r"\n{3,}"), "\n\n"),
        ]
    });
    let mut result = value.to_owned();
    for (tag, replacement) in &TAGS[..4] {
        if let Cow::Owned(next) = tag.replace_all(&result, *replacement) {
            result = next;
        }
    }
    result = result
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">");
    strip(&TAGS[4].0.replace_all(&result, TAGS[4].1)).to_owned()
}
