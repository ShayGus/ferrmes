//! The text of bytes in the charsets that Python knows, as `bytes.decode` gives it.

use std::{collections::HashMap, iter, sync::LazyLock};

use encoding_rs::{BIG5, EUC_JP, EUC_KR, Encoding, GB18030, GBK, ISO_2022_JP, SHIFT_JIS};

/// Why bytes have no text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoText {
    /// Python does not know the charset either.
    UnknownCharset,
    /// The bytes are wrong, and the caller wants no signs in place of them.
    WrongBytes,
}

const WRONG: char = char::REPLACEMENT_CHARACTER;

/// The letters of the bytes from 128, or of all 256 bytes.
type Letters = Vec<char>;

struct Charset {
    name: &'static str,
    letters: Letters,
}

/// The charsets by all of their names.
static CHARSETS: LazyLock<HashMap<&'static str, &'static Charset>> = LazyLock::new(|| {
    let lines = include_str!("charsets.tsv").lines();
    let mut all = HashMap::new();
    for line in lines.filter(|line| !line.starts_with('#')) {
        let mut parts = line.split('\t');
        let name = parts.next().unwrap_or_default();
        let others = parts.next().unwrap_or_default().split(',');
        let letters = parts.next().unwrap_or_default().split_ascii_whitespace();
        let letter = |code| u32::from_str_radix(code, 16).ok().and_then(char::from_u32);
        let letters = letters.map(|code| letter(code).unwrap_or(WRONG)).collect();
        // The list lives as long as the program.
        let charset: &'static Charset = Box::leak(Box::new(Charset { name, letters }));
        all.insert(name, charset);
        all.extend(
            others
                .filter(|other| !other.is_empty())
                .map(|other| (other, charset)),
        );
    }
    all
});

/// `encodings.normalize_encoding`: `ISO-8859-1` becomes `iso_8859_1`.
fn plain_name(label: &str) -> String {
    let (mut name, mut has_gap) = (String::new(), false);
    for letter in label.chars() {
        if letter.is_alphanumeric() || letter == '.' {
            if has_gap && !name.is_empty() {
                name.push('_');
            }
            has_gap = false;
            name.extend(
                Some(letter)
                    .filter(char::is_ascii)
                    .map(|letter| letter.to_ascii_lowercase()),
            );
        } else {
            has_gap = true;
        }
    }
    name
}

fn find(label: &str) -> Option<&'static Charset> {
    let name = plain_name(label);
    let known = CHARSETS.get(name.as_str()).copied();
    known.or_else(|| CHARSETS.get(name.replace('.', "_").as_str()).copied())
}

/// `bytes.decode(label, "replace")`.
pub fn decode(bytes: &[u8], label: &str) -> Result<String, NoText> {
    let Charset { name, letters } = find(label).ok_or(NoText::UnknownCharset)?;
    if !letters.is_empty() {
        let first = 256 - letters.len();
        let letter = |byte: &u8| {
            let place = usize::from(*byte).checked_sub(first);
            place.map_or(char::from(*byte), |place| letters[place])
        };
        return Ok(bytes.iter().map(letter).collect());
    }
    let with = |charset: &'static Encoding, bytes: &[u8]| {
        charset.decode_without_bom_handling(bytes).0.into_owned()
    };
    Ok(match *name {
        "utf_8" => String::from_utf8_lossy(bytes).into_owned(),
        "utf_8_sig" => {
            let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
            String::from_utf8_lossy(bytes).into_owned()
        }
        "utf_16" => match bytes {
            [0xfe, 0xff, bytes @ ..] => utf16(bytes, u16::from_be_bytes),
            [0xff, 0xfe, bytes @ ..] | bytes => utf16(bytes, u16::from_le_bytes),
        },
        "utf_16_le" => utf16(bytes, u16::from_le_bytes),
        "utf_16_be" => utf16(bytes, u16::from_be_bytes),
        "utf_32" => match bytes {
            [0, 0, 0xfe, 0xff, bytes @ ..] => utf32(bytes, u32::from_be_bytes),
            [0xff, 0xfe, 0, 0, bytes @ ..] | bytes => utf32(bytes, u32::from_le_bytes),
        },
        "utf_32_le" => utf32(bytes, u32::from_le_bytes),
        "utf_32_be" => utf32(bytes, u32::from_be_bytes),
        "utf_7" => utf7(bytes),
        "hz" => with(GBK, &shifted(bytes, b"~{", b"~}")),
        "iso2022_kr" => {
            let bytes = bytes.strip_prefix(b"\x1b$)C").unwrap_or(bytes);
            with(EUC_KR, &shifted(bytes, b"\x0e", b"\x0f"))
        }
        "gb2312" | "gbk" => with(GBK, bytes),
        "gb18030" => with(GB18030, bytes),
        "euc_kr" | "cp949" => with(EUC_KR, bytes),
        "big5" | "cp950" | "big5hkscs" => with(BIG5, bytes),
        name if name.starts_with("euc_ji") || name == "euc_jp" => with(EUC_JP, bytes),
        name if name.starts_with("iso2022_jp") => with(ISO_2022_JP, bytes),
        // Shift JIS and its larger forms.
        _ => with(SHIFT_JIS, bytes),
    })
}

/// `str(bytes, label)`: wrong bytes are an error.
pub fn decode_strict(bytes: &[u8], label: &str) -> Result<String, NoText> {
    let text = decode(bytes, label)?;
    if text.contains(WRONG) {
        return Err(NoText::WrongBytes);
    }
    Ok(text)
}

fn utf16(bytes: &[u8], number: fn([u8; 2]) -> u16) -> String {
    let (pairs, rest) = bytes.as_chunks();
    let letters = char::decode_utf16(pairs.iter().copied().map(number));
    let letters = letters.map(|letter| letter.unwrap_or(WRONG));
    letters.chain((!rest.is_empty()).then_some(WRONG)).collect()
}

fn utf32(bytes: &[u8], number: fn([u8; 4]) -> u32) -> String {
    let (groups, rest) = bytes.as_chunks();
    let letters = groups.iter().copied().map(number);
    let letters = letters.map(|code| char::from_u32(code).unwrap_or(WRONG));
    letters.chain((!rest.is_empty()).then_some(WRONG)).collect()
}

/// Text where two marks switch to letters of two bytes. In that part, the bytes get the bit that the usual form of the
/// charset has.
fn shifted(bytes: &[u8], start: &[u8], end: &[u8]) -> Vec<u8> {
    let (mut out, mut rest, mut is_wide) = (Vec::with_capacity(bytes.len()), bytes, false);
    while let [first, others @ ..] = rest {
        let mark = if is_wide { end } else { start };
        if let Some(after) = rest.strip_prefix(mark) {
            (is_wide, rest) = (!is_wide, after);
        } else if let Some(after) = rest.strip_prefix(b"~~").filter(|_| start == b"~{") {
            out.push(b'~');
            rest = after;
        } else {
            let is_letter = is_wide && *first > b' ';
            out.push(if is_letter { first | 0x80 } else { *first });
            rest = others;
        }
    }
    out
}

/// UTF-7 (RFC 2152): the other letters are in Base64 between `+` and `-`.
fn utf7(bytes: &[u8]) -> String {
    let (mut text, mut rest) = (String::new(), bytes);
    while let [first, others @ ..] = rest {
        rest = others;
        if *first != b'+' {
            text.push(if first.is_ascii() {
                char::from(*first)
            } else {
                WRONG
            });
            continue;
        }
        let value = |byte: &u8| match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b'+' => Some(62),
            b'/' => Some(63),
            _ => None,
        };
        let coded = rest.iter().take_while(|byte| value(byte).is_some()).count();
        let (coded, after) = rest.split_at(coded);
        let has_end = after.first() == Some(&b'-');
        rest = if has_end { &after[1..] } else { after };
        if coded.is_empty() {
            text.push(if has_end { '+' } else { WRONG });
            continue;
        }
        let (mut bits, mut count) = (0_u32, 0);
        let units: Vec<u16> = coded
            .iter()
            .filter_map(value)
            .filter_map(|six| {
                bits = bits << 6 | u32::from(six);
                count += 6;
                (count >= 16).then(|| {
                    count -= 16;
                    let unit = bits >> count;
                    bits &= (1 << count) - 1;
                    // Only 16 bits are left after the shift.
                    u16::try_from(unit & 0xffff).unwrap_or_default()
                })
            })
            .collect();
        let letters = char::decode_utf16(units).map(|letter| letter.unwrap_or(WRONG));
        // At most 5 bits can be left, and all of them are 0.
        let is_wrong = count >= 6 || bits != 0;
        text.extend(letters.chain(iter::repeat_n(WRONG, usize::from(is_wrong))));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The expected texts are from Python 3.14.
    #[test]
    fn bytes_become_the_text_that_python_gives() {
        for (label, bytes, text) in [
            ("ISO-8859-1", &b"caf\xe9"[..], "café"),
            ("windows-1252", b"\x80 5", "€ 5"),
            ("cp437", b"\x81ber", "über"),
            ("koi8-r", b"\xf0\xd2\xc9\xd7\xc5\xd4", "Привет"),
            ("GB18030", b"\xc4\xe3\xba\xc3", "你好"),
            ("iso-2022-jp", b"\x1b$B$3$s\x1b(B", "こん"),
            ("iso-2022-kr", b"\x1b$)C\x0e>H3g\x0f a", "안녕 a"),
            ("hz-gb-2312", b"~{Dc:C~} ~~", "你好 ~"),
            ("utf-7", b"Hi +AOQ-+- +2D3eAA!", "Hi ä+ 😀!"),
            ("utf-16", b"\xff\xfeh\0i\0", "hi"),
            ("ascii", b"a\xff", "a\u{fffd}"),
        ] {
            let read = if label == "hz-gb-2312" { "hz" } else { label };
            assert_eq!(decode(bytes, read).as_deref(), Ok(text), "{label}");
        }
        assert_eq!(decode(b"a", "unknown-8bit"), Err(NoText::UnknownCharset));
        assert_eq!(decode(b"a", ""), Err(NoText::UnknownCharset));
        assert_eq!(decode_strict(b"\xff", "utf-8"), Err(NoText::WrongBytes));
    }
}
