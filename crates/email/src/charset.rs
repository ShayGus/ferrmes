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
    let charset = match charset.to_ascii_lowercase().replace('_', "-").as_str() {
        "hz" | "hz-gb" | "hz-gb-2312" | "hzgb" => return of_hz(bytes).into(),
        "unicode-1-1-utf-7" => "utf-7",
        _ => charset,
    };
    // `mail-parser` takes ASCII and Latin-1 for the charset of Windows, as a browser does.
    if let Ok(text) = Codec::named(charset).and_then(|codec| codec.decode(bytes, "replace")) {
        return text.into();
    }
    match Charset::from_label(charset.as_bytes()) {
        Some(charset) => charset.decode(bytes),
        None => of_dos(bytes, charset).unwrap_or_else(|| String::from_utf8_lossy(bytes)),
    }
}

/// HZ (RFC 1843): Chinese in letters of seven bits, between `~{` and `~}`. The browsers dropped it, so the crates have no
/// reader for it. Between the signs, two bytes are a letter of GB 2312 without the highest bits.
fn of_hz(mut bytes: &[u8]) -> String {
    let (mut text, mut is_chinese) = (String::with_capacity(bytes.len()), false);
    while let [first, rest @ ..] = bytes {
        let second = rest.first();
        let mut count = 2;
        match (first, second) {
            (b'~', Some(b'{')) if !is_chinese => is_chinese = true,
            (b'~', Some(b'}')) if is_chinese => is_chinese = false,
            (b'~', Some(b'\n')) => {}
            (b'~', Some(b'~')) if !is_chinese => text.push('~'),
            (b'~', _) => {
                text.push(char::REPLACEMENT_CHARACTER);
                count = 1;
            }
            (first, _) if !is_chinese => {
                let letter = first.is_ascii().then(|| char::from(*first));
                text.push(letter.unwrap_or(char::REPLACEMENT_CHARACTER));
                count = 1;
            }
            (first, second) => {
                let pair = second.map(|second| [first | 0x80, second | 0x80]);
                let pair = pair.filter(|pair| pair.iter().all(|byte| (0xa1..=0xfe).contains(byte)));
                let codec = Codec::named("gbk").ok().zip(pair);
                if let Some(letter) =
                    codec.and_then(|(codec, pair)| codec.decode(&pair, "strict").ok())
                {
                    text += &letter;
                } else {
                    text.push(char::REPLACEMENT_CHARACTER);
                    count = 1;
                }
            }
        }
        bytes = bytes.get(count..).unwrap_or_default();
    }
    text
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

    #[test]
    fn letters_of_seven_bits_are_a_text() {
        for (charset, bytes, text) in [
            ("hz-gb-2312", &b"Hi ~~ ~{VPND~}!"[..], "Hi ~ 中文!"),
            (
                "HZ",
                b"a~\nb ~{VP\nc ~}~a",
                "ab 中\u{fffd}\u{fffd}\u{fffd}\u{fffd}a",
            ),
            ("unicode-1-1-utf-7", b"Gr+APw-n", "Grün"),
        ] {
            assert_eq!(decode(bytes, charset), text, "{charset}");
        }
    }
}
