//! What Python does with a text in another way than Rust.

use unicase::UniCase;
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

/// `ch.isdecimal()`
pub(crate) fn is_decimal(ch: char) -> bool {
    ch.is_ascii_digit()
        || !ch.is_ascii() && get_general_category(ch) == GeneralCategory::DecimalNumber
}

/// `ch.isdigit()`. Unlike `is_decimal`, it also takes digits in another form, such as `²` and `①`.
pub(crate) fn is_digit(ch: char) -> bool {
    is_decimal(ch)
        || matches!(
            ch,
            '\u{b2}' | '\u{b3}' | '\u{b9}' | '\u{1369}'..='\u{1371}' | '\u{19da}' | '\u{2070}'
            | '\u{2074}'..='\u{2079}' | '\u{2080}'..='\u{2089}' | '\u{2460}'..='\u{2468}'
            | '\u{2474}'..='\u{247c}' | '\u{2488}'..='\u{2490}' | '\u{24ea}' | '\u{24f5}'..='\u{24fd}'
            | '\u{24ff}' | '\u{2776}'..='\u{277e}' | '\u{2780}'..='\u{2788}' | '\u{278a}'..='\u{2792}'
            | '\u{10a40}'..='\u{10a43}' | '\u{10e60}'..='\u{10e68}' | '\u{11052}'..='\u{1105a}'
            | '\u{1f100}'..='\u{1f10a}'
        )
}

/// If `\w` of `re` takes the letter.
#[must_use]
pub fn is_word(ch: char) -> bool {
    ch == '_' || is_letter(ch) || ch.is_numeric()
}

/// `ch.isspace()`. Unlike Rust, Python counts the four separators of ASCII as white space.
#[must_use]
pub fn is_space(ch: char) -> bool {
    ch.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&ch)
}

/// `text.casefold()`
#[must_use]
pub fn fold_case(text: &str) -> String {
    UniCase::new(text).to_folded_case()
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

/// `text.splitlines()`
pub fn lines(text: &str) -> impl Iterator<Item = &str> {
    lines_with_ends(text).map(|line| {
        line.strip_suffix("\r\n")
            .or_else(|| line.strip_suffix(ends_line))
            .unwrap_or(line)
    })
}

pub(crate) fn ends_line(ch: char) -> bool {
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
