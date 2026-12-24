//! How mails carry bytes in plain letters: Base64, quoted-printable and uuencode, with the same answers as Python for
//! broken text too.

use std::fmt::Write as _;

use base64::{Engine, prelude::BASE64_STANDARD};

/// Why a Base64 text has no bytes, in the words of Python.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Broken {
    #[error("Incorrect padding")]
    Pads,
    #[error(
        "Invalid base64-encoded string: number of data characters ({0}) cannot be 1 more than a multiple of 4"
    )]
    OneMore(usize),
}

/// `text.encode("raw-unicode-escape")`.
pub fn raw_unicode(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut code = String::new();
    for letter in text.chars() {
        if let Ok(byte) = u8::try_from(letter) {
            bytes.push(byte);
            continue;
        }
        code.clear();
        let number = u32::from(letter);
        let written = if number < 0x1_0000 {
            write!(code, "\\u{number:04x}")
        } else {
            write!(code, "\\U{number:08x}")
        };
        // To write into a `String` cannot fail.
        written.ok();
        bytes.extend(code.bytes());
    }
    bytes
}

fn six_bits(letter: u8) -> Option<u8> {
    Some(match letter {
        b'A'..=b'Z' => letter - b'A',
        b'a'..=b'z' => letter - b'a' + 26,
        b'0'..=b'9' => letter - b'0' + 52,
        b'+' => 62,
        b'/' => 63,
        _ => return None,
    })
}

/// `binascii.a2b_base64(text)`: signs that are no Base64 do not count.
pub fn from_base64(text: &[u8]) -> Result<Vec<u8>, Broken> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count, mut pads) = (0_u32, 0, 0);
    for letter in text {
        if *letter == b'=' {
            pads += 1;
            continue;
        }
        let Some(six) = six_bits(*letter) else {
            continue;
        };
        pads = 0;
        bits = bits << 6 | u32::from(six);
        count += 1;
        if count % 4 != 1 {
            let unused = [0, 0, 4, 2][count % 4];
            bytes.push(u8::try_from(bits >> unused & 0xFF).unwrap_or_default());
        }
    }
    match count % 4 {
        1 => Err(Broken::OneMore(count)),
        place @ 2.. if place + pads < 4 => Err(Broken::Pads),
        _ => Ok(bytes),
    }
}

/// The bytes of a mail part in Base64: `email._encoded_words.decode_b`. A broken text stays as it is.
pub fn from_part(text: &[u8]) -> Vec<u8> {
    let with_pads = |count: usize| [text, &b"==="[..count]].concat();
    let missing = (4 - text.len() % 4) % 4;
    BASE64_STANDARD
        .decode(with_pads(missing))
        .or_else(|_| from_base64(text))
        .or_else(|_| from_base64(&with_pads(2)))
        .unwrap_or_else(|_| text.to_owned())
}

/// `base64.encodebytes(bytes)`: lines of 76 letters.
pub fn to_lines(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() / 57 * 77 + 77);
    for line in bytes.chunks(57) {
        BASE64_STANDARD.encode_string(line, &mut text);
        text.push('\n');
    }
    text
}

fn hex(letters: &[u8]) -> Option<u8> {
    let &[first, second] = letters else {
        return None;
    };
    let digit = |letter: u8| char::from(letter).to_digit(16);
    u8::try_from(digit(first)? << 4 | digit(second)?).ok()
}

/// `quopri.decodestring(text)`.
pub fn from_quoted(text: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text;
    while let [letter, after @ ..] = rest {
        rest = after;
        if *letter != b'=' {
            bytes.push(*letter);
            continue;
        }
        match after {
            [] => {}
            // The line goes on.
            [b'\n' | b'\r', ..] => {
                let end = after.iter().position(|letter| *letter == b'\n');
                rest = end.map_or(&[][..], |end| &after[end + 1..]);
            }
            [b'=', others @ ..] => {
                bytes.push(b'=');
                rest = others;
            }
            _ => match after.get(..2).and_then(hex) {
                Some(byte) => {
                    bytes.push(byte);
                    rest = &after[2..];
                }
                None => bytes.push(b'='),
            },
        }
    }
    bytes
}

/// The text of a word in a header: `email.quoprimime.header_decode`.
pub fn from_quoted_word(text: &str) -> String {
    let text = text.replace('_', " ");
    let (mut plain, mut rest) = (String::with_capacity(text.len()), text.as_str());
    while let Some((before, after)) = rest.split_once('=') {
        plain.push_str(before);
        if let Some(byte) = after.as_bytes().get(..2).and_then(hex) {
            plain.push(char::from(byte));
            rest = &after[2..];
        } else {
            plain.push('=');
            rest = after;
        }
    }
    plain + rest
}

/// The lines of `bytes.splitlines()`.
pub fn byte_lines(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = bytes;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let end = rest.iter().position(|byte| matches!(byte, b'\n' | b'\r'));
        let end = end.unwrap_or(rest.len());
        let (line, after) = rest.split_at(end);
        rest = after
            .strip_prefix(b"\r\n")
            .unwrap_or_else(|| after.get(1..).unwrap_or_default());
        Some(line)
    })
}

/// One line of uuencode: `binascii.a2b_uu`.
fn from_uu_line(line: &[u8]) -> Option<Vec<u8>> {
    let (first, letters) = line.split_first()?;
    let count = usize::from(first.wrapping_sub(b' ') & 63);
    let used = letters.len().min((count * 8).div_ceil(6));
    let (used, others) = letters.split_at(used);
    let six = |letter: &u8| match letter {
        b'\n' | b'\r' => Some(0),
        b' '..=b'`' => Some((letter - b' ') & 63),
        _ => None,
    };
    let sixes: Vec<u8> = used.iter().map(six).collect::<Option<_>>()?;
    if others.iter().any(|letter| !b" `\n\r".contains(letter)) {
        return None;
    }
    let bit = |place: usize| {
        let six = sixes.get(place / 6).copied().unwrap_or_default();
        six >> (5 - place % 6) & 1
    };
    let byte = |start: usize| (start..start + 8).fold(0, |byte, place| byte << 1 | bit(place));
    Some((0..count).map(|index| byte(index * 8)).collect())
}

/// `email.message._decode_uu`. `None` for a text that Python refuses.
pub fn from_uu(text: &[u8]) -> Option<Vec<u8>> {
    let mut lines = byte_lines(text);
    lines.find(|line| {
        let rest = line.strip_prefix(b"begin ");
        rest.is_some_and(|rest| {
            is_octal(rest.split(|byte| *byte == b' ').next().unwrap_or_default())
        })
    })?;
    let mut bytes = Vec::new();
    for line in lines {
        let first = *line.first()?;
        if line.trim_ascii() == b"end" {
            break;
        }
        // Some programs write a line that is too long.
        let needed = (usize::from(first.wrapping_sub(b' ') & 63) * 4 + 5) / 3;
        let shorter = || from_uu_line(&line[..needed.min(line.len())]);
        bytes.extend(from_uu_line(line).or_else(shorter)?);
    }
    Some(bytes)
}

/// Whether `int(text, 8)` works.
fn is_octal(text: &[u8]) -> bool {
    let text = text.trim_ascii();
    let digits = text
        .strip_prefix(b"+")
        .or_else(|| text.strip_prefix(b"-"))
        .unwrap_or(text);
    let prefixed = digits
        .strip_prefix(b"0o")
        .or_else(|| digits.strip_prefix(b"0O"));
    let digits = prefixed.map_or(digits, |digits| digits.strip_prefix(b"_").unwrap_or(digits));
    digits
        .split(|byte| *byte == b'_')
        .all(|part| !part.is_empty() && part.iter().all(|digit| (b'0'..=b'7').contains(digit)))
}

#[cfg(test)]
mod tests {
    use super::{Broken, from_base64, from_part, from_quoted, from_quoted_word, from_uu, to_lines};

    #[test]
    fn base64_is_read_like_python_reads_it() {
        for (text, bytes) in [
            ("YQ==", Ok(b"a".to_vec())),
            ("YQ==YQ==", Ok(b"a\x06\x10".to_vec())),
            ("YWJj====", Ok(b"abc".to_vec())),
            ("Y W\nJ!j", Ok(b"abc".to_vec())),
            ("YQ=Y", Err(Broken::Pads)),
            ("=YQ=", Err(Broken::Pads)),
            ("YWJjY", Err(Broken::OneMore(5))),
        ] {
            assert_eq!(from_base64(text.as_bytes()), bytes, "{text}");
        }
    }

    #[test]
    fn a_broken_part_still_has_its_text() {
        assert_eq!(from_part(b"YWI"), b"ab");
        assert_eq!(from_part(b"YW*I"), b"ab");
        assert_eq!(from_part(b"Y"), b"Y");
    }

    #[test]
    fn long_bytes_have_lines() {
        assert_eq!(to_lines(b""), "");
        let text = to_lines(&[0; 58]);
        assert_eq!(text.lines().map(str::len).collect::<Vec<_>>(), [76, 4]);
    }

    #[test]
    fn quoted_printable_is_read_like_python_reads_it() {
        assert_eq!(from_quoted(b"caf=C3=A9=\r\n!"), "café!".as_bytes());
        assert_eq!(from_quoted(b"a==b=zz="), b"a=b=zz");
        assert_eq!(from_quoted_word("a_b=C3=A9=2"), "a bÃ©=2");
    }

    #[test]
    fn uuencode_is_read() {
        let text = b"x\nbegin 644 a.txt\n#86)C\n`\nend\n";
        assert_eq!(from_uu(text), Some(b"abc".to_vec()));
        assert_eq!(from_uu(b"no start"), None);
    }
}
