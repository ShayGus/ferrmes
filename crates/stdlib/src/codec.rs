//! Texts as bytes: `bytes.decode` and `str.encode`.

use std::{borrow::Cow, str};

use ferrmes_objects::{Error, Result, Val};

/// The encodings that the gateway uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    Utf8,
    /// UTF-8 with a mark at the start.
    Utf8Sig,
    Ascii,
    Latin1,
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
            _ => {
                let text = format!("unknown encoding: {name}");
                return Err(Error::new("builtins:LookupError", text));
            }
        })
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Utf8 | Self::Utf8Sig => "utf-8",
            Self::Ascii => "ascii",
            Self::Latin1 => "latin-1",
        }
    }

    /// `bytes.decode(encoding, errors)`.
    pub fn decode(self, bytes: &[u8], errors: &str) -> Result<String> {
        let bytes = match self {
            Self::Utf8Sig => bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes),
            _ => bytes,
        };
        match self {
            Self::Latin1 => Ok(bytes.iter().map(|byte| char::from(*byte)).collect()),
            Self::Ascii => self.decode_parts(bytes, errors, |rest| {
                let good = rest.iter().take_while(|byte| byte.is_ascii()).count();
                (good, 1, "ordinal not in range(128)")
            }),
            Self::Utf8 | Self::Utf8Sig => self.decode_parts(bytes, errors, |rest| {
                let Err(error) = str::from_utf8(rest) else {
                    return (rest.len(), 0, "");
                };
                let good = error.valid_up_to();
                match error.error_len() {
                    None => (good, rest.len() - good, "unexpected end of data"),
                    Some(length) => {
                        let is_start = matches!(rest[good], 0xc2..=0xf4);
                        let why = if is_start {
                            "invalid continuation byte"
                        } else {
                            "invalid start byte"
                        };
                        (good, length, why)
                    }
                }
            }),
        }
    }

    /// `check` gives the number of good bytes, the number of wrong ones behind them, and what is wrong.
    fn decode_parts(
        self,
        bytes: &[u8],
        errors: &str,
        check: impl Fn(&[u8]) -> (usize, usize, &'static str),
    ) -> Result<String> {
        let (mut text, mut at) = (String::with_capacity(bytes.len()), 0);
        while at < bytes.len() {
            let (good, wrong, why) = check(&bytes[at..]);
            text += &String::from_utf8_lossy(&bytes[at..at + good]);
            at += good;
            if at == bytes.len() {
                break;
            }
            let end = at + wrong;
            match errors {
                "ignore" => {}
                "backslashreplace" => {
                    let bytes = bytes[at..end].iter();
                    text.extend(bytes.map(|byte| format!("\\x{byte:02x}")));
                }
                // A Rust text cannot hold the half letters of `surrogateescape`.
                "surrogatepass" if !matches!(bytes[at..], [0xed, 0xa0..=0xbf, ..]) => {
                    return Err(self.decode_error(bytes, at, end, why));
                }
                "replace" | "surrogateescape" | "surrogatepass" => {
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
            ("encoding", name.into()),
            ("object", Val::from(bytes.to_vec())),
            ("start", start.into()),
            ("end", end.into()),
            ("reason", why.into()),
        ];
        unicode_error("builtins:UnicodeDecodeError", args, shown)
    }

    /// `str.encode(encoding, errors)`.
    pub fn encode<'a>(self, text: &'a str, errors: &str) -> Result<Cow<'a, [u8]>> {
        let most = match self {
            Self::Utf8 => return Ok(text.as_bytes().into()),
            Self::Utf8Sig => return Ok([b"\xef\xbb\xbf", text.as_bytes()].concat().into()),
            Self::Ascii => 0x7f,
            Self::Latin1 => 0xff,
        };
        let is_wrong = |letter: char| u32::from(letter) > most;
        let mut bytes = Vec::with_capacity(text.len());
        for (place, letter) in text.chars().enumerate() {
            match u8::try_from(u32::from(letter)) {
                Ok(byte) if !is_wrong(letter) => bytes.push(byte),
                _ => match errors {
                    "ignore" => {}
                    "replace" => bytes.push(b'?'),
                    "backslashreplace" => bytes.extend(escaped(letter).bytes()),
                    "xmlcharrefreplace" => {
                        bytes.extend(format!("&#{};", u32::from(letter)).bytes());
                    }
                    _ => {
                        let end = place
                            + text
                                .chars()
                                .skip(place)
                                .take_while(|letter| is_wrong(*letter))
                                .count();
                        return Err(self.encode_error(text, letter, place, end, most));
                    }
                },
            }
        }
        Ok(bytes.into())
    }

    fn encode_error(self, text: &str, letter: char, start: usize, end: usize, most: u32) -> Error {
        let name = self.name();
        let why = format!("ordinal not in range({})", most + 1);
        let shown = if end - start == 1 {
            let letter = escaped(letter);
            format!("'{name}' codec can't encode character '{letter}' in position {start}: {why}")
        } else {
            let last = end - 1;
            format!("'{name}' codec can't encode characters in position {start}-{last}: {why}")
        };
        let args = [
            ("encoding", name.into()),
            ("object", Val::from(text)),
            ("start", start.into()),
            ("end", end.into()),
            ("reason", why.into()),
        ];
        unicode_error("builtins:UnicodeEncodeError", args, shown)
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
        code @ 0..=0xff => format!("\\x{code:02x}"),
        code @ 0x100..=0xffff => format!("\\u{code:04x}"),
        code => format!("\\U{code:08x}"),
    }
}
