//! What Python does with a text and Rust does not.

use std::borrow::Cow;

fn is_line_end(letter: char) -> bool {
    matches!(
        letter,
        '\n'..='\r' | '\x1c'..='\x1e' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// The lines of `text.splitlines()`.
pub fn lines(text: &str) -> Vec<&str> {
    let (mut lines, mut rest) = (Vec::new(), text);
    while !rest.is_empty() {
        let Some((line, after)) = rest.split_once(is_line_end) else {
            lines.push(rest);
            break;
        };
        let is_pair = rest[line.len()..].starts_with("\r\n");
        rest = if is_pair { &after[1..] } else { after };
        lines.push(line);
    }
    lines
}

/// `bytes.decode("ascii", "replace")`: one sign for each byte that is no ASCII.
pub fn ascii(bytes: &[u8]) -> Cow<'_, str> {
    match str::from_utf8(bytes) {
        Ok(text) if text.is_ascii() => text.into(),
        _ => bytes
            .iter()
            .map(|byte| {
                if byte.is_ascii() {
                    char::from(*byte)
                } else {
                    char::REPLACEMENT_CHARACTER
                }
            })
            .collect::<String>()
            .into(),
    }
}

/// A text that has letters outside of ASCII, for a server that takes none. The text is the one of `UnicodeEncodeError`.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("'ascii' codec can't encode {0}: ordinal not in range(128)")]
pub struct NotAscii(String);

impl NotAscii {
    /// `text.encode("ascii")`, without its bytes.
    pub fn check(text: &str) -> Result<(), Self> {
        let Some(start) = text.chars().position(|letter| !letter.is_ascii()) else {
            return Ok(());
        };
        let wrong: Vec<char> = text
            .chars()
            .skip(start)
            .take_while(|letter| !letter.is_ascii())
            .collect();
        Err(Self(match wrong[..] {
            [letter] => {
                let number = u32::from(letter);
                let code = match number {
                    ..=0xFF => format!("\\x{number:02x}"),
                    0x100..=0xFFFF => format!("\\u{number:04x}"),
                    _ => format!("\\U{number:08x}"),
                };
                format!("character '{code}' in position {start}")
            }
            _ => format!("characters in position {start}-{}", start + wrong.len() - 1),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::{NotAscii, ascii, lines};

    #[test]
    fn letters_that_are_no_ascii_have_a_place() {
        let error = |text| NotAscii::check(text).map_err(|error| error.to_string());
        assert_eq!(error("abc"), Ok(()));
        let one =
            "'ascii' codec can't encode character '\\xe9' in position 1: ordinal not in range(128)";
        assert_eq!(error("aéb€"), Err(one.to_owned()));
        let two =
            "'ascii' codec can't encode characters in position 0-1: ordinal not in range(128)";
        assert_eq!(error("é€b"), Err(two.to_owned()));
    }

    #[test]
    fn python_has_more_ends_of_a_line() {
        assert_eq!(lines("a\r\nb\u{2028}\x0bc\n"), ["a", "b", "", "c"]);
        assert_eq!(lines(""), [""; 0]);
    }

    #[test]
    fn other_bytes_have_a_sign() {
        assert_eq!(ascii("é!".as_bytes()), "\u{fffd}\u{fffd}!");
    }
}
