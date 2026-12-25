//! What Python does with a text in another way than Rust.

use unicode_general_category::{GeneralCategory, get_general_category};

/// `ch.isalpha()`
pub(crate) fn is_letter(ch: char) -> bool {
    use GeneralCategory::{
        LowercaseLetter, ModifierLetter, OtherLetter, TitlecaseLetter, UppercaseLetter,
    };
    if ch.is_ascii() {
        return ch.is_ascii_alphabetic();
    }
    matches!(
        get_general_category(ch),
        LowercaseLetter | ModifierLetter | OtherLetter | TitlecaseLetter | UppercaseLetter
    )
}

/// `ch.isdecimal()`. It also stands for `ch.isdigit()`, which has some more signs such as `²`.
pub(crate) fn is_decimal(ch: char) -> bool {
    ch.is_ascii_digit()
        || !ch.is_ascii() && get_general_category(ch) == GeneralCategory::DecimalNumber
}

/// If `\w` of `re` takes the letter.
pub(crate) fn is_word(ch: char) -> bool {
    ch == '_' || is_letter(ch) || ch.is_numeric()
}

/// `ch.isspace()`. Unlike Rust, Python counts the four separators of ASCII as white space.
pub(crate) fn is_space(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// `text.casefold()`, as far as the result is compared with words of ASCII.
pub(crate) fn fold_case(text: &str) -> String {
    text.to_lowercase().replace('ß', "ss").replace('ſ', "s")
}

/// `text.splitlines(keepends=True)`. Python knows more line ends than Rust.
pub(crate) fn lines_with_ends(text: &str) -> impl Iterator<Item = &str> {
    let mut rest = text;
    std::iter::from_fn(move || {
        let end = match rest.find(ends_line) {
            Some(at) if rest[at..].starts_with("\r\n") => at + 2,
            Some(at) => at + rest[at..].chars().next().map_or(0, char::len_utf8),
            None if rest.is_empty() => return None,
            None => rest.len(),
        };
        let line;
        (line, rest) = rest.split_at(end);
        Some(line)
    })
}

fn ends_line(ch: char) -> bool {
    matches!(ch, '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// The place `count` letters before the end of the text.
pub(crate) fn back(text: &str, count: usize) -> usize {
    text.char_indices()
        .rev()
        .take(count)
        .last()
        .map_or(text.len(), |(at, _)| at)
}

/// The place `count` letters after `from`, or the end of the text.
pub(crate) fn forward(text: &str, from: usize, count: usize) -> usize {
    text[from..]
        .char_indices()
        .nth(count)
        .map_or(text.len(), |(at, _)| from + at)
}

/// `repr(text)`
pub(crate) fn repr(text: &str) -> String {
    // Python takes the quote that needs no escape, if there is one.
    let quote = if text.contains('\'') && !text.contains('"') {
        '"'
    } else {
        '\''
    };
    let mut repr = String::with_capacity(text.len() + 2);
    repr.push(quote);
    for sign in text.chars() {
        match sign {
            '\t' => repr.push_str(r"\t"),
            '\n' => repr.push_str(r"\n"),
            '\\' => repr.push_str(r"\\"),
            _ if sign == quote => repr.extend(['\\', sign]),
            _ if is_printable(sign) => repr.push(sign),
            _ => repr.push_str(&escape(sign)),
        }
    }
    repr.push(quote);
    repr
}

/// `ch.isprintable()`
fn is_printable(sign: char) -> bool {
    use GeneralCategory::{
        Control, Format, LineSeparator, ParagraphSeparator, PrivateUse, SpaceSeparator, Unassigned,
    };
    sign == ' '
        || !matches!(
            get_general_category(sign),
            Control
                | Format
                | LineSeparator
                | ParagraphSeparator
                | PrivateUse
                | SpaceSeparator
                | Unassigned
        )
}

/// The name of a sign that has no picture, as in `ch.encode("unicode_escape")`.
pub(crate) fn escape(sign: char) -> String {
    match u32::from(sign) {
        0x0d => r"\r".to_owned(),
        code @ ..=0xff => format!(r"\x{code:02x}"),
        code @ ..=0xffff => format!(r"\u{code:04x}"),
        code => format!(r"\U{code:08x}"),
    }
}
