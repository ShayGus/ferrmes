use std::{borrow::Cow, str};

use encoding_rs::{Encoding, UTF_8};

use crate::python;

/// `body.decode(charset)`. A text that does not fit is an error, and an unknown charset is UTF-8.
pub(super) fn decode<'a>(body: &'a [u8], charset: &str) -> Result<Cow<'a, str>, String> {
    // Python takes each of these marks between the parts of a name.
    let charset = &*charset.replace(['_', ' '], "-");
    match charset {
        // The standard of the web takes these names for Windows-1252. Python does not.
        "ascii" | "us-ascii" => match body.iter().position(|byte| !byte.is_ascii()) {
            Some(place) => Err(format!(
                "'ascii' codec can't decode byte 0x{:02x} in position {place}: ordinal not in range(128)",
                body[place],
            )),
            None => Ok(String::from_utf8_lossy(body)),
        },
        "iso-8859-1" | "iso8859-1" | "latin1" | "latin-1" => {
            Ok(body.iter().copied().map(char::from).collect())
        }
        // Only these two take the mark for the order of the bytes away.
        "utf-8-sig" => decode(body.strip_prefix(b"\xef\xbb\xbf").unwrap_or(body), "utf-8"),
        "utf-16" | "utf16" => match body {
            [0xfe, 0xff, rest @ ..] => decode(rest, "utf-16be"),
            [0xff, 0xfe, rest @ ..] => decode(rest, "utf-16le"),
            _ => decode(body, "utf-16le"),
        },
        "utf-16-le" => decode(body, "utf-16le"),
        "utf-16-be" => decode(body, "utf-16be"),
        _ => match Encoding::for_label(charset.as_bytes()) {
            Some(encoding) if encoding != UTF_8 => encoding
                .decode_without_bom_handling_and_without_replacement(body)
                .ok_or_else(|| format!("'{charset}' codec can't decode the text")),
            _ => str::from_utf8(body)
                .map(Into::into)
                .map_err(|error| python::utf8_error(body, error)),
        },
    }
}
