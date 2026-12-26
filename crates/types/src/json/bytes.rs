//! Finds the encoding of JSON, as `detect_encoding` of Python's `json` does.

use rustpython_wtf8::{CodePoint, Wtf8Buf};

/// The text of the bytes. As in Python, it can have half of a surrogate pair.
#[must_use]
pub fn decode(bytes: &[u8]) -> Option<Wtf8Buf> {
    match bytes {
        [0, 0, 0xFE, 0xFF, text @ ..] => utf32(text, u32::from_be_bytes),
        [0xFF, 0xFE, 0, 0, text @ ..] => utf32(text, u32::from_le_bytes),
        [0xFE, 0xFF, text @ ..] => utf16(text, u16::from_be_bytes),
        [0xFF, 0xFE, text @ ..] => utf16(text, u16::from_le_bytes),
        [0xEF, 0xBB, 0xBF, text @ ..] => utf8(text),
        // The first character of JSON is ASCII, so the zeros around it show the encoding.
        [0, 0, _, _, ..] => utf32(bytes, u32::from_be_bytes),
        [0, _, _, _, ..] | [0, _] => utf16(bytes, u16::from_be_bytes),
        [_, 0, 0, 0, ..] => utf32(bytes, u32::from_le_bytes),
        [_, 0, _, _, ..] | [_, 0] => utf16(bytes, u16::from_le_bytes),
        _ => utf8(bytes),
    }
}

fn utf8(bytes: &[u8]) -> Option<Wtf8Buf> {
    Wtf8Buf::from_bytes(bytes.to_vec()).ok()
}

fn utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> Option<Wtf8Buf> {
    let (units, []) = bytes.as_chunks() else {
        return None;
    };
    let units: Vec<_> = units.iter().copied().map(unit).collect();
    Some(Wtf8Buf::from_wide(&units))
}

fn utf32(bytes: &[u8], code: fn([u8; 4]) -> u32) -> Option<Wtf8Buf> {
    let (codes, []) = bytes.as_chunks() else {
        return None;
    };
    let codes = codes.iter().copied().map(code);
    codes.map(CodePoint::from_u32).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `text.encode(encoding, "surrogatepass")` of Python 3.14 made the bytes.
    #[test]
    fn each_encoding_is_found() {
        let text = Wtf8Buf::from_wide(&[0x22, 0xE9, 0xD800, 0x22]);
        for bytes in [
            b"\"\xc3\xa9\xed\xa0\x80\"".as_slice(),
            b"\xef\xbb\xbf\"\xc3\xa9\xed\xa0\x80\"",
            b"\xff\xfe\"\0\xe9\0\0\xd8\"\0",
            b"\"\0\xe9\0\0\xd8\"\0",
            b"\xfe\xff\0\"\0\xe9\xd8\0\0\"",
            b"\0\"\0\xe9\xd8\0\0\"",
            b"\xff\xfe\0\0\"\0\0\0\xe9\0\0\0\0\xd8\0\0\"\0\0\0",
            b"\"\0\0\0\xe9\0\0\0\0\xd8\0\0\"\0\0\0",
            b"\0\0\xfe\xff\0\0\0\"\0\0\0\xe9\0\0\xd8\0\0\0\0\"",
            b"\0\0\0\"\0\0\0\xe9\0\0\xd8\0\0\0\0\"",
        ] {
            assert_eq!(decode(bytes).as_ref(), Some(&text), "{bytes:?}");
        }
        assert_eq!(decode(b"1\0"), Some("1".into()));
        assert_eq!(decode(b"\x001"), Some("1".into()));
        assert_eq!(decode(b"1\0\0"), Some("1\0\0".into()));
        assert_eq!(decode(b""), Some(Wtf8Buf::new()));
    }

    #[test]
    fn bytes_that_are_no_text_are_refused() {
        for bytes in [b"\xff\xff\xff".as_slice(), b"[\0]\0\0", b"\0\0\0[\0"] {
            assert_eq!(decode(bytes), None, "{bytes:?}");
        }
        assert_eq!(decode(b"\0\0\0[\0\x11\0\0"), None);
    }
}
