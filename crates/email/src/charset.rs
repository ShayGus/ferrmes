//! The text of bytes in the charset that a mail names.

use std::borrow::Cow;

use ferrmes_objects::codec::Codec;
use mail_parser::Charset;
use oem_cp::{
    code_table::DECODING_TABLE_CP_MAP,
    code_table_type::TableType::{Complete, Incomplete},
};

/// The text of these bytes, as `bytes.decode(charset, "replace")`. An unknown charset means UTF-8.
pub fn decode<'a>(bytes: &'a [u8], charset: &str) -> Cow<'a, str> {
    // `mail-parser` takes ASCII and Latin-1 for the charset of Windows, as a browser does.
    if let Ok(text) = Codec::named(charset).and_then(|codec| codec.decode(bytes, "replace")) {
        return text.into();
    }
    match Charset::from_label(charset.as_bytes()) {
        Some(charset) => charset.decode(bytes),
        None => of_dos(bytes, charset).unwrap_or_else(|| String::from_utf8_lossy(bytes)),
    }
}

/// The charsets of DOS, such as `cp437`, which `mail-parser` does not have.
fn of_dos(bytes: &[u8], charset: &str) -> Option<Cow<'static, str>> {
    let name = charset.to_ascii_lowercase();
    let number = name.trim_start_matches(|letter: char| !letter.is_ascii_digit());
    if !matches!(name.strip_suffix(number)?, "" | "cp" | "ibm") {
        return None;
    }
    let table = DECODING_TABLE_CP_MAP.get(&number.parse().ok()?)?;
    let letter = |byte: &u8| {
        let place = usize::from(byte.checked_sub(128)?);
        match table {
            Complete(table) => table.get(place).copied(),
            Incomplete(table) => {
                let letter = table.get(place).copied().flatten();
                Some(letter.unwrap_or(char::REPLACEMENT_CHARACTER))
            }
        }
    };
    let letters = bytes
        .iter()
        .map(|byte| letter(byte).unwrap_or(char::from(*byte)));
    Some(letters.collect::<String>().into())
}

#[cfg(test)]
mod tests {
    use super::decode;

    #[test]
    fn a_charset_has_its_own_letters() {
        for (charset, text) in [
            ("CP437", "é≥"),
            ("ibm850", "é‗"),
            ("iso-8859-1", "\u{82}ò"),
            ("US-ASCII", "\u{fffd}\u{fffd}"),
            ("iso-8859-2", "\u{82}ň"),
            ("nobody-knows", "\u{fffd}\u{fffd}"),
        ] {
            assert_eq!(decode(b"\x82\xf2", charset), text, "{charset}");
        }
    }
}
