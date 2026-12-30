//! A text of Python in a `String`.
//!
//! A `str` of Python can have half of a surrogate pair. `surrogateescape` makes such halves from bytes that are not UTF-8,
//! and a model can write one as `\ud83d`. A `String` cannot hold it, so here one of 2048 characters for private use stands
//! for each half. A text that has one of these characters itself gets four stand-ins for its four bytes, so no two texts of
//! Python give one text here.
//!
//! All other characters stay, so code for a `&str` works with such a text too. Only what leaves the program needs
//! [`encode`], [`shown`], [`with_backslashes`] or [`repr`].

use std::borrow::Cow;

use crate::{CodePoint, Wtf8, Wtf8Buf, str_repr};

/// The first of the characters that stand for the halves of a surrogate pair.
const FIRST_STAND_IN: u32 = 0x10_F800;
const FIRST_HALF: u32 = 0xD800;

/// The character for `half`, which is from U+D800 to U+DFFF.
fn stand_in(half: u32) -> Option<char> {
    char::from_u32(half.checked_sub(FIRST_HALF)? + FIRST_STAND_IN)
}

fn stood_for(ch: char) -> Option<u32> {
    Some(u32::from(ch).checked_sub(FIRST_STAND_IN)? + FIRST_HALF)
}

/// `surrogateescape`: the half of a pair for a byte that is not UTF-8.
fn half_of(byte: u8) -> u32 {
    0xDC00 + u32::from(byte)
}

/// The byte for which `surrogateescape` takes this half, if it does.
fn byte_of(half: u32) -> Option<u8> {
    u8::try_from(half.checked_sub(0xDC00)?)
        .ok()
        .filter(|byte| !byte.is_ascii())
}

fn has_stand_in(text: &str) -> bool {
    text.contains(|ch| stood_for(ch).is_some())
}

/// `bytes.decode("utf-8", "surrogateescape")`: each byte that is not UTF-8 becomes one character, and [`encode`] gives
/// the same byte back.
#[must_use]
pub fn decode(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        push_escaped(&mut text, chunk.valid());
        text.extend(
            chunk
                .invalid()
                .iter()
                .copied()
                .map(half_of)
                .filter_map(stand_in),
        );
    }
    text
}

/// A text without halves in the form of this module.
#[must_use]
pub fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    push_escaped(&mut out, text);
    out
}

/// A text of Python in the form of this module.
#[must_use]
pub fn of_python(text: &Wtf8) -> String {
    if let Ok(text) = text.as_str() {
        return escaped(text);
    }
    let mut out = String::with_capacity(text.len());
    for point in text.code_points() {
        match point.to_char() {
            Some(ch) => push_escaped(&mut out, ch.encode_utf8(&mut [0; 4])),
            None => out.extend(stand_in(point.to_u32())),
        }
    }
    out
}

fn push_escaped(out: &mut String, text: &str) {
    if !has_stand_in(text) {
        out.push_str(text);
        return;
    }
    for ch in text.chars() {
        if stood_for(ch).is_some() {
            let mut buffer = [0; 4];
            let bytes = ch.encode_utf8(&mut buffer).bytes();
            out.extend(bytes.map(half_of).filter_map(stand_in));
        } else {
            out.push(ch);
        }
    }
}

/// The text that Python has.
#[must_use]
pub fn to_python(text: &str) -> Cow<'_, Wtf8> {
    if !has_stand_in(text) {
        return Cow::Borrowed(Wtf8::new(text));
    }
    let mut python = Wtf8Buf::with_capacity(text.len());
    let mut rest = text;
    while let Some(ch) = rest.chars().next() {
        let own = own_stand_in(rest);
        let end = own.map_or(ch.len_utf8(), |_| 4 * ch.len_utf8());
        match (own, stood_for(ch).and_then(CodePoint::from_u32)) {
            (Some(own), _) => python.push_char(own),
            (None, Some(half)) => python.push(half),
            (None, None) => python.push_char(ch),
        }
        rest = &rest[end..];
    }
    Cow::Owned(python)
}

/// The character at the start of `text` for which [`push_escaped`] wrote four stand-ins.
fn own_stand_in(text: &str) -> Option<char> {
    let mut bytes = [0; 4];
    let mut found = text.chars().map(|ch| stood_for(ch).and_then(byte_of));
    for byte in &mut bytes {
        *byte = found.next()??;
    }
    let ch = std::str::from_utf8(&bytes).ok()?.chars().next()?;
    stood_for(ch).map(|_| ch)
}

/// `text.encode("utf-8", "surrogateescape")`, which is `os.fsencode(text)` too. Callers look for an [`encode_error`] first:
/// here U+FFFD comes in place of a half that has no byte.
#[must_use]
pub fn encode(text: &str) -> Vec<u8> {
    if !has_stand_in(text) {
        return text.as_bytes().to_vec();
    }
    let mut bytes = Vec::with_capacity(text.len());
    for ch in text.chars() {
        let ch = match stood_for(ch).map(byte_of) {
            None => ch,
            Some(None) => char::REPLACEMENT_CHARACTER,
            Some(Some(byte)) => {
                bytes.push(byte);
                continue;
            }
        };
        bytes.extend_from_slice(ch.encode_utf8(&mut [0; 4]).as_bytes());
    }
    bytes
}

/// A half of a pair that [`encode`] has no byte for (`_LONE_SURROGATE_RE`).
fn is_lone(ch: char) -> bool {
    stood_for(ch).is_some_and(|half| byte_of(half).is_none())
}

/// `repr` of the first half of a surrogate pair that no file can hold.
#[must_use]
pub fn lone_half(text: &str) -> Option<String> {
    text.chars()
        .find(|ch| is_lone(*ch))
        .map(|ch| repr(ch.encode_utf8(&mut [0; 4])))
}

/// The text of the `UnicodeEncodeError` of `text.encode("utf-8", "surrogateescape")`, if Python raises it. A program gets
/// its name and its arguments in this form.
#[must_use]
pub fn encode_error(text: &str) -> Option<String> {
    if !text.contains(is_lone) {
        return None;
    }
    error_at(text, |half| byte_of(half).is_none())
}

/// The text of the `UnicodeEncodeError` of `text.encode("utf-8")`, if Python raises it. Each half is an error there. The
/// body of an HTTP request has this form.
#[must_use]
pub fn strict_encode_error(text: &str) -> Option<String> {
    if !has_stand_in(text) {
        return None;
    }
    error_at(text, |_| true)
}

fn error_at(text: &str, is_wrong: impl Fn(u32) -> bool) -> Option<String> {
    let python = to_python(text);
    let halves = || {
        python
            .code_points()
            .map(|point| point.to_char().is_none().then_some(point.to_u32()))
    };
    let start = halves().position(|half| half.is_some_and(&is_wrong))?;
    // Python counts all halves that follow, also the ones that have a byte.
    let end = start + halves().skip(start).take_while(Option::is_some).count() - 1;
    let what = if start == end {
        let half = halves().nth(start)??;
        format!("character '\\u{half:04x}' in position {start}")
    } else {
        format!("characters in position {start}-{end}")
    };
    Some(format!(
        "'utf-8' codec can't encode {what}: surrogates not allowed"
    ))
}

/// The text as a chat has it: Hermes puts U+FFFD in place of each half of a pair (`_sanitize_surrogates`).
#[must_use]
pub fn shown(text: &str) -> String {
    to_python(text).to_string_lossy().into_owned()
}

/// `text.encode("utf-8", "backslashreplace")`: each half of a pair is `\ud83d`, as on stderr. JSON has the same form for it.
#[must_use]
pub fn with_backslashes(text: &str) -> String {
    let written = |point: CodePoint| {
        let of_half = || format!("\\u{:04x}", point.to_u32());
        point.to_char().map_or_else(of_half, String::from)
    };
    to_python(text).code_points().map(written).collect()
}

/// `repr(text)`
#[must_use]
pub fn repr(text: &str) -> String {
    str_repr(&to_python(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each answer is the one of Python 3.14: `text.encode("utf-8", "surrogateescape")` and `text.encode("utf-8")`.
    #[test]
    fn a_half_of_a_pair_has_the_errors_of_python() {
        let of = |units: &[u16]| of_python(&Wtf8Buf::from_wide(units));
        let one = |half: &str, at: usize| {
            Some(format!(
                "'utf-8' codec can't encode character '\\u{half}' in position {at}: surrogates not allowed"
            ))
        };
        let many = Some(
            "'utf-8' codec can't encode characters in position 1-2: surrogates not allowed"
                .to_owned(),
        );
        for (units, for_program, strict) in [
            (&[0x61, 0xD83D, 0x62][..], one("d83d", 1), one("d83d", 1)),
            (&[0x61, 0xDC00], one("dc00", 1), one("dc00", 1)),
            (&[0x61, 0xDCFF], None, one("dcff", 1)),
            (&[0xDCFF, 0x20, 0xD83D], one("d83d", 2), one("dcff", 0)),
            (&[0x61, 0xDC00, 0xDCFF], many.clone(), many.clone()),
            (&[0xD83D, 0xDCFF], None, None),
        ] {
            let text = of(units);
            assert_eq!(encode_error(&text), for_program, "{units:x?}");
            assert_eq!(strict_encode_error(&text), strict, "{units:x?}");
        }
        assert_eq!(
            with_backslashes(&of(&[0xD83D, 0x61, 0xDCFF])),
            r"\ud83da\udcff"
        );
    }

    /// A file or a command can have a character that stands for a half here.
    #[test]
    fn a_character_for_private_use_stays_what_it_is() {
        let text = "a\u{10f83d}\u{10ffff}b";
        let held = escaped(text);
        assert_eq!(encode(&held), text.as_bytes());
        assert_eq!(shown(&held), text);
        assert_eq!(with_backslashes(&held), text);
        assert_eq!(encode_error(&held), None);
        assert_eq!(strict_encode_error(&held), None);
        assert_eq!(decode(b"a\xff\xc3\xa9").chars().count(), 3);
        assert_eq!(encode(&decode(b"a\xff\xc3\xa9")), b"a\xff\xc3\xa9");
    }
}
