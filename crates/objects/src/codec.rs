//! Texts as bytes: `bytes.decode` and `str.encode`.

use std::{borrow::Cow, str};

use encoding_rs::{DecoderResult, EncoderResult, Encoding, UTF_16BE, UTF_16LE};

use crate::{Error, Result, Val};

/// The mark at the start of a text in UTF-8.
const MARK: &[u8] = b"\xef\xbb\xbf";
const HALF_LETTERS: u32 = 0x0010_ff00;

/// An encoding. The crate `encoding_rs` does the work, except for UTF-8, ASCII and Latin-1: it reads
/// the last two as Windows-1252, and it does not tell what Python tells about a wrong byte of UTF-8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Utf8,
    /// UTF-8 with a mark at the start.
    Utf8Sig,
    Ascii,
    Latin1,
    /// UTF-16 with a mark at the start.
    Utf16,
    Utf16Le,
    Utf16Be,
    /// `unicode_escape`, only for writing.
    Escape,
    /// `raw_unicode_escape`, only for writing.
    RawEscape,
    Other(&'static Encoding),
}

impl Codec {
    /// The codec with this name. Python takes a name in many spellings.
    pub fn named(name: &str) -> Result<Self> {
        let known = name.to_ascii_lowercase().replace(['-', ' '], "_");
        Ok(match known.as_str() {
            "utf_8" | "utf8" | "u8" | "cp65001" | "locale" => Self::Utf8,
            "utf_8_sig" | "utf8_sig" => Self::Utf8Sig,
            "ascii" | "us_ascii" | "646" => Self::Ascii,
            "latin_1" | "latin1" | "latin" | "l1" | "iso_8859_1" | "iso8859_1" | "8859"
            | "cp819" => Self::Latin1,
            "utf_16" | "utf16" | "u16" => Self::Utf16,
            "utf_16_le" | "utf_16le" => Self::Utf16Le,
            "utf_16_be" | "utf_16be" => Self::Utf16Be,
            "unicode_escape" => Self::Escape,
            "raw_unicode_escape" => Self::RawEscape,
            known => {
                let label = match known {
                    "cp932" => "shift_jis",
                    "cp936" => "gbk",
                    "cp949" => "euc-kr",
                    "mac_roman" => "macintosh",
                    known => &known.replace('_', "-"),
                };
                let found = [label, known]
                    .into_iter()
                    .find_map(|label| Encoding::for_label_no_replacement(label.as_bytes()))
                    .filter(|encoding| ![UTF_16LE, UTF_16BE].contains(encoding));
                Self::Other(found.ok_or_else(|| {
                    let text = format!("unknown encoding: {name}");
                    Error::new("builtins:LookupError", text)
                })?)
            }
        })
    }

    fn name(self) -> String {
        let name = match self {
            Self::Utf8 | Self::Utf8Sig => "utf-8",
            Self::Ascii => "ascii",
            Self::Latin1 => "latin-1",
            Self::Utf16 => "utf-16",
            Self::Utf16Le => "utf-16-le",
            Self::Utf16Be => "utf-16-be",
            Self::Escape => "unicodeescape",
            Self::RawEscape => "rawunicodeescape",
            Self::Other(encoding) if encoding.is_single_byte() => "charmap",
            Self::Other(encoding) => encoding.name(),
        };
        name.to_ascii_lowercase().replace("euc-", "euc_")
    }

    /// `bytes.decode(encoding, errors)`.
    pub fn decode(self, bytes: &[u8], errors: &str) -> Result<String> {
        match self {
            Self::Latin1 => Ok(bytes.iter().map(|byte| char::from(*byte)).collect()),
            Self::Ascii => self.decode_parts(bytes, 0, errors, |rest, text| {
                let good = rest.iter().take_while(|byte| byte.is_ascii()).count();
                *text += &String::from_utf8_lossy(&rest[..good]);
                (good, 1, "ordinal not in range(128)")
            }),
            Self::Utf8 => self.decode_parts(bytes, 0, errors, utf_8),
            Self::Utf8Sig => {
                let start = if bytes.starts_with(MARK) { 3 } else { 0 };
                self.decode_parts(bytes, start, errors, utf_8)
            }
            Self::Utf16 => {
                let (encoding, start) = match bytes {
                    [0xfe, 0xff, ..] => (UTF_16BE, 2),
                    [0xff, 0xfe, ..] => (UTF_16LE, 2),
                    _ => (UTF_16LE, 0),
                };
                self.decode_parts(bytes, start, errors, other(encoding))
            }
            Self::Utf16Le => self.decode_parts(bytes, 0, errors, other(UTF_16LE)),
            Self::Utf16Be => self.decode_parts(bytes, 0, errors, other(UTF_16BE)),
            Self::Other(encoding) => self.decode_parts(bytes, 0, errors, other(encoding)),
            Self::Escape | Self::RawEscape => Err(Error::new(
                "builtins:NotImplementedError",
                format!("the gateway cannot decode {}", self.name()),
            )),
        }
    }

    /// `read` adds the text of the good bytes at the start. It gives their number, the number of the
    /// wrong ones behind them, and what is wrong.
    fn decode_parts(
        self,
        bytes: &[u8],
        start: usize,
        errors: &str,
        read: impl Fn(&[u8], &mut String) -> (usize, usize, &'static str),
    ) -> Result<String> {
        let (mut text, mut at) = (String::with_capacity(bytes.len()), start);
        while at < bytes.len() {
            let (good, wrong, why) = read(&bytes[at..], &mut text);
            at += good;
            if at == bytes.len() || wrong == 0 {
                continue;
            }
            let end = at + wrong;
            match errors {
                "ignore" => {}
                "backslashreplace" => {
                    let bytes = bytes[at..end].iter();
                    text.extend(bytes.map(|byte| format!("\\x{byte:02x}")));
                }
                "surrogateescape" => {
                    text.extend(bytes[at..end].iter().map(|&byte| half_letter(byte)));
                }
                "surrogatepass" if !matches!(bytes[at..], [0xed, 0xa0..=0xbf, ..]) => {
                    return Err(self.decode_error(bytes, at, end, why));
                }
                "replace" | "surrogatepass" => {
                    text.push(char::REPLACEMENT_CHARACTER);
                }
                _ => return Err(self.decode_error(bytes, at, end, why)),
            }
            at = end;
        }
        Ok(text)
    }

    fn decode_error(self, bytes: &[u8], start: usize, end: usize, why: &str) -> Error {
        let name = self.name();
        let shown = if end - start == 1 {
            let byte = bytes[start];
            format!("'{name}' codec can't decode byte 0x{byte:02x} in position {start}: {why}")
        } else {
            let last = end - 1;
            format!("'{name}' codec can't decode bytes in position {start}-{last}: {why}")
        };
        let args = [
            ("encoding", name.clone().into()),
            ("object", Val::from(bytes.to_vec())),
            ("start", start.into()),
            ("end", end.into()),
            ("reason", why.into()),
        ];
        unicode_error("builtins:UnicodeDecodeError", args, shown)
    }

    /// `str.encode(encoding, errors)`.
    pub fn encode<'a>(self, text: &'a str, errors: &str) -> Result<Cow<'a, [u8]>> {
        let wide = |to_bytes: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(to_bytes);
        Ok(match self {
            Self::Utf8 | Self::Utf8Sig if text.contains(is_half) => {
                let bytes = self.encode_parts(text, errors, |letter, bytes| {
                    if !is_half(letter) {
                        bytes.extend(letter.encode_utf8(&mut [0; 4]).bytes());
                    }
                    !is_half(letter)
                })?;
                let mark: &[u8] = if self == Self::Utf8 { b"" } else { MARK };
                [mark, &bytes].concat().into()
            }
            Self::Utf8 => text.as_bytes().into(),
            Self::Utf8Sig => [MARK, text.as_bytes()].concat().into(),
            Self::Ascii => self.encode_parts(text, errors, |letter, bytes| {
                bytes.extend(u8::try_from(letter).ok().filter(u8::is_ascii));
                letter.is_ascii()
            })?,
            Self::Latin1 => self.encode_parts(text, errors, |letter, bytes| {
                let byte = u8::try_from(u32::from(letter)).ok();
                bytes.extend(byte);
                byte.is_some()
            })?,
            Self::Utf16 => [0xff, 0xfe]
                .into_iter()
                .chain(wide(u16::to_le_bytes))
                .collect(),
            Self::Utf16Le => wide(u16::to_le_bytes).collect(),
            Self::Utf16Be => wide(u16::to_be_bytes).collect(),
            Self::RawEscape => {
                let mut bytes = Vec::with_capacity(text.len());
                for letter in text.chars() {
                    match u8::try_from(letter) {
                        Ok(byte) => bytes.push(byte),
                        Err(_) => bytes.extend(escaped(letter).bytes()),
                    }
                }
                bytes.into()
            }
            Self::Escape => {
                let parts = text.chars().map(|letter| match letter {
                    '\\' | '\n' | '\r' | '\t' => letter.escape_default().to_string(),
                    ' '..='~' => letter.to_string(),
                    letter => escaped(letter),
                });
                parts.collect::<String>().into_bytes().into()
            }
            Self::Other(encoding) => {
                let (bytes, _, has_wrong) = encoding.encode(text);
                if !has_wrong {
                    return Ok(bytes);
                }
                let mut encoder = encoding.new_encoder();
                self.encode_parts(text, errors, |letter, bytes| {
                    bytes.reserve(16);
                    let letter = letter.encode_utf8(&mut [0; 4]).to_owned();
                    let (done, _) =
                        encoder.encode_from_utf8_to_vec_without_replacement(&letter, bytes, false);
                    done == EncoderResult::InputEmpty
                })?
            }
        })
    }

    /// `write` adds the bytes of a letter, or tells that the encoding does not have it.
    fn encode_parts(
        self,
        text: &str,
        errors: &str,
        mut write: impl FnMut(char, &mut Vec<u8>) -> bool,
    ) -> Result<Cow<'static, [u8]>> {
        let mut bytes = Vec::with_capacity(text.len());
        for (place, letter) in text.chars().enumerate() {
            if write(letter, &mut bytes) {
                continue;
            }
            match errors {
                "ignore" => {}
                "surrogateescape" if is_half(letter) => bytes.push(half_byte(letter)),
                "replace" => bytes.push(b'?'),
                "backslashreplace" => bytes.extend(escaped(letter).bytes()),
                "xmlcharrefreplace" => bytes.extend(format!("&#{};", u32::from(letter)).bytes()),
                _ => {
                    let rest = text.chars().skip(place);
                    let wrong = rest.take_while(|letter| !write(*letter, &mut bytes));
                    let end = place + wrong.count();
                    return Err(self.encode_error(text, letter, place, end));
                }
            }
        }
        Ok(bytes.into())
    }

    fn encode_error(self, text: &str, letter: char, start: usize, end: usize) -> Error {
        let name = self.name();
        let why = match self {
            Self::Utf8 | Self::Utf8Sig => "surrogates not allowed",
            Self::Ascii => "ordinal not in range(128)",
            Self::Latin1 => "ordinal not in range(256)",
            Self::Other(encoding) if !encoding.is_single_byte() => "illegal multibyte sequence",
            _ => "character maps to <undefined>",
        };
        let shown = if end - start == 1 {
            let letter = escaped(letter);
            format!("'{name}' codec can't encode character '{letter}' in position {start}: {why}")
        } else {
            let last = end - 1;
            format!("'{name}' codec can't encode characters in position {start}-{last}: {why}")
        };
        let args = [
            ("encoding", name.clone().into()),
            ("object", Val::from(text)),
            ("start", start.into()),
            ("end", end.into()),
            ("reason", why.into()),
        ];
        unicode_error("builtins:UnicodeEncodeError", args, shown)
    }
}

/// Python reads a wrong byte with `surrogateescape` as a half letter (`\udc80` to `\udcff`), and can write the same byte
/// again. A Rust text cannot hold half letters, so the last letters for private use stand for them.
fn half_letter(byte: u8) -> char {
    char::from_u32(HALF_LETTERS + u32::from(byte)).unwrap_or(char::REPLACEMENT_CHARACTER)
}

fn is_half(letter: char) -> bool {
    u32::from(letter) >= HALF_LETTERS + 0x80
}

fn half_byte(letter: char) -> u8 {
    u32::from(letter).to_le_bytes()[0]
}

/// The good bytes of UTF-8 at the start, and what Python says about the first wrong one.
fn utf_8(rest: &[u8], text: &mut String) -> (usize, usize, &'static str) {
    let Err(error) = str::from_utf8(rest) else {
        *text += &String::from_utf8_lossy(rest);
        return (rest.len(), 0, "");
    };
    let good = error.valid_up_to();
    *text += &String::from_utf8_lossy(&rest[..good]);
    match error.error_len() {
        None => (good, rest.len() - good, "unexpected end of data"),
        Some(length) if matches!(rest[good], 0xc2..=0xf4) => {
            (good, length, "invalid continuation byte")
        }
        Some(length) => (good, length, "invalid start byte"),
    }
}

/// The same for an encoding of `encoding_rs`.
fn other(
    encoding: &'static Encoding,
) -> impl Fn(&[u8], &mut String) -> (usize, usize, &'static str) {
    move |rest, text| {
        let mut decoder = encoding.new_decoder_without_bom_handling();
        let most = decoder.max_utf8_buffer_length_without_replacement(rest.len());
        text.reserve(most.unwrap_or_default());
        let start = text.len();
        let (result, count) = decoder.decode_to_string_without_replacement(rest, text, true);
        // A byte without a letter becomes a control letter in the browsers. Python refuses it.
        let is_control = |letter: char| matches!(letter, '\u{80}'..='\u{9f}');
        if encoding.name().starts_with("windows-")
            && let Some(place) = text[start..].find(is_control)
        {
            let good = text[start..start + place].chars().count();
            text.truncate(start + place);
            return (good, 1, "character maps to <undefined>");
        }
        let DecoderResult::Malformed(wrong, after) = result else {
            return (count, 0, "");
        };
        let end = count - usize::from(after);
        let good = end - usize::from(wrong);
        let is_wide = [UTF_16LE, UTF_16BE].contains(&encoding);
        let why = match (&rest[good..end], end == rest.len()) {
            ([_], _) if is_wide => "truncated data",
            (_, true) if is_wide => "unexpected end of data",
            _ if is_wide => "illegal UTF-16 surrogate",
            _ if encoding.is_single_byte() => "character maps to <undefined>",
            (_, true) => "incomplete multibyte sequence",
            _ => "illegal multibyte sequence",
        };
        (good, end - good, why)
    }
}

fn unicode_error(class: &str, args: [(&str, Val); 5], shown: String) -> Error {
    let values = args.iter().map(|(_, value)| value.clone()).collect();
    let error = Error::with_args(class, values).with_text(shown);
    args.into_iter()
        .fold(error, |error, (name, value)| error.with(name, value))
}

/// The letter as `\xe9`, `\u20ac` or `\U0001f600`.
fn escaped(letter: char) -> String {
    match u32::from(letter) {
        _ if is_half(letter) => format!("\\udc{:02x}", half_byte(letter)),
        code @ 0..=0xff => format!("\\x{code:02x}"),
        code @ 0x100..=0xffff => format!("\\u{code:04x}"),
        code => format!("\\U{code:08x}"),
    }
}
