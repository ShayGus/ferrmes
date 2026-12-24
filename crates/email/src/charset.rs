//! The text of bytes in the charset that a mail names.

use std::borrow::Cow;

use ferrmes_objects::codec::Codec;
use mail_parser::Charset;
use oem_cp::{
    code_table::DECODING_TABLE_CP_MAP,
    code_table_type::TableType::{Complete, Incomplete},
};

/// Names that only the browsers know. Python takes them for unknown ones.
const NOT_IN_PYTHON: &[&str] = &[
    "cn-big5",
    "cseuckr",
    "cseucpkdfmtjapanese",
    "csgb2312",
    "csiso88596e",
    "csiso88596i",
    "csiso88598e",
    "csiso88598i",
    "csisolatin9",
    "csksc56011987",
    "csmacintosh",
    "csunicode",
    "dos-874",
    "gb-2312",
    "gb-2312-80",
    "iso-10646-ucs-2",
    "iso-2022-cn",
    "iso-2022-cn-ext",
    "iso-8859-6-e",
    "iso-8859-6-i",
    "iso-8859-8-e",
    "iso-8859-8-i",
    "iso-ir-149",
    "iso88591",
    "iso885910",
    "iso885911",
    "iso885913",
    "iso885914",
    "iso885915",
    "iso88592",
    "iso88593",
    "iso88594",
    "iso88595",
    "iso88596",
    "iso88597",
    "iso88598",
    "iso88599",
    "koi",
    "koi8",
    "koi8-ru",
    "ks-c-5601-1989",
    "ksc-5601",
    "logical",
    "mac",
    "replacement",
    "sun-eu-greek",
    "ucs-2",
    "unicode",
    "unicode-1-1-utf-8",
    "unicode11utf8",
    "unicode20utf8",
    "unicodefeff",
    "unicodefffe",
    "visual",
    "windows-874",
    "windows-949",
    "x-cp1250",
    "x-cp1251",
    "x-cp1252",
    "x-cp1253",
    "x-cp1254",
    "x-cp1255",
    "x-cp1256",
    "x-cp1257",
    "x-cp1258",
    "x-euc-jp",
    "x-gbk",
    "x-mac-cyrillic",
    "x-mac-roman",
    "x-mac-ukrainian",
    "x-sjis",
    "x-unicode20utf8",
    "x-user-defined",
    "x-x-big5",
];

/// The letters of Python for `0xc6a1` to `0xc7fc` in Big5. The browsers have other ones there, from Hong Kong.
const BIG5: &str = "ヾゝゞ々ぁあぃいぅうぇえぉおかがきぎくぐけげこごさざしじすずせぜそぞただちぢっつづてでとどなにぬねのはばぱひびぴふぶぷへべぺほぼぽ\
    まみむめもゃやゅゆょよらりるれろゎわゐゑをんァアィイゥウェエォオカガキギクグケゲコゴサザシジスズセゼソゾタダチヂッツヅテデトドナニヌネノハバパヒビピフ\
    ブプヘベペホボポマミムメモャヤュユョヨラリルレロヮワヰヱヲンヴヵヶДЕЁЖЗИЙКЛМУФХЦЧШЩЪЫЬЭЮЯабвгдеёжзийклмнопрстуфхцчшщъыьэюя\
    ①②③④⑤⑥⑦⑧⑨⑩⑴⑵⑶⑷⑸⑹⑺⑻⑼⑽";

/// The text of these bytes, as `bytes.decode(charset, "replace")`. An unknown charset means UTF-8.
pub fn decode<'a>(bytes: &'a [u8], charset: &str) -> Cow<'a, str> {
    let charset = match charset.to_ascii_lowercase().replace('_', "-").as_str() {
        "hz" | "hz-gb" | "hz-gb-2312" | "hzgb" => return of_hz(bytes).into(),
        "unicode-1-1-utf-7" => "utf-7",
        "big5" | "big5-tw" | "csbig5" => return of_big5(bytes).into(),
        name if NOT_IN_PYTHON.contains(&name) => "utf-8",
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

/// Big5 as Python has it, without the letters of Hong Kong.
fn of_big5(mut bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    while let [first, rest @ ..] = bytes {
        let letter = match (first, rest.first()) {
            (first, _) if first.is_ascii() => Some((char::from(*first), 1)),
            (first @ (0xa1..=0xc7 | 0xc9..=0xf9), Some(second)) => {
                big5_letter(*first, *second).map(|letter| (letter, 2))
            }
            _ => None,
        };
        let (letter, count) = letter.unwrap_or((char::REPLACEMENT_CHARACTER, 1));
        text.push(letter);
        bytes = bytes.get(count..).unwrap_or_default();
    }
    text
}

fn big5_letter(first: u8, second: u8) -> Option<char> {
    let place = match second {
        0x40..=0x7e => second - 0x40,
        0xa1..=0xfe => second - 0xa1 + 63,
        _ => return None,
    };
    match (first, usize::from(place)) {
        (0xc6, place @ 63..) => BIG5.chars().nth(place - 63),
        (0xc7, place) => BIG5.chars().nth(place + 94),
        (0xf9, _) if second > 0xd5 => None,
        _ => {
            let letter =
                Codec::named("big5").and_then(|codec| codec.decode(&[first, second], "strict"));
            letter.ok()?.chars().next()
        }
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
            (
                "big5",
                b"\xa4\xe9\xc6\xd2\xc7\xd9?\x87@\xf9",
                "日のр?\u{fffd}@\u{fffd}",
            ),
            ("x-sjis", b"\x84P", "\u{fffd}P"),
        ] {
            assert_eq!(decode(bytes, charset), text, "{charset}");
        }
    }
}
