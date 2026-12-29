//! Makes the hidden signs of a command visible before a person allows it.

use std::{fmt::Write as _, sync::LazyLock};

use unicode_general_category::{GeneralCategory, get_general_category};

use crate::{
    fields::Surrogates,
    pattern::{Flags, Pattern, Result, anywhere},
    python::escape,
};

/// What the person reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// A command that runs after the person allows it.
    Command,
    /// A question. It keeps the signs without a picture that emoji and languages such as Persian need.
    Question,
}

/// More equal signs than this are one sign with their number.
const MOST_EQUAL: usize = 3;

pub(crate) fn show(text: &str, shown: Shown, surrogates: &Surrogates<'_>) -> Result<String> {
    /// The spaces that a line can have.
    const SPACE: &str = "[ \\t\u{a0}\u{1680}\u{2000}-\u{200a}\u{202f}\u{205f}\u{3000}]";
    static EMPTY_LINES: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(&format!(r"\n(?:{SPACE}*\n){{3,}}"), Flags::NONE));
    /// Spaces that move the rest of a line out of the view.
    static SPACES: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"(?<=\S){SPACE}{{21,}}|^{SPACE}{{65,}}"),
            Flags::MULTI_LINE,
        )
    });
    let text = EMPTY_LINES.replace(with_hidden(text, shown, surrogates), |found| {
        let count = found.group(0).matches('\n').count() - 1;
        Ok(Some(format!("\n⟨+{count} blank lines⟩\n")))
    })?;
    SPACES.replace(text, |found| {
        let count = found.group(0).chars().count();
        Ok(Some(format!(" ⟨+{count} whitespace chars⟩ ")))
    })
}

/// The text with a name in place of each hidden sign.
fn with_hidden(text: &str, shown: Shown, surrogates: &Surrogates<'_>) -> String {
    let mut changed = String::with_capacity(text.len());
    let mut signs = text.chars().peekable();
    while let Some(sign) = signs.next() {
        let surrogate = surrogates.code_of(sign);
        if surrogate.is_none() && !is_hidden(sign, shown) {
            changed.push(sign);
            continue;
        }
        let mut count = 1;
        while signs.next_if_eq(&sign).is_some() {
            count += 1;
        }
        let name = match surrogate {
            Some(code) => format!(r"\u{code:04x}"),
            None => escape(sign),
        };
        if count > MOST_EQUAL {
            write!(changed, "⟨{name} ×{count}⟩").ok();
        } else {
            changed.push_str(&name.repeat(count));
        }
    }
    changed
}

fn is_hidden(sign: char, shown: Shown) -> bool {
    use GeneralCategory::{
        Control, Format, LineSeparator, ParagraphSeparator, PrivateUse, Surrogate, Unassigned,
    };
    if matches!(sign, '\t' | '\n' | ' '..='~') {
        return false;
    }
    let category = get_general_category(sign);
    let ends_line = matches!(category, Control | LineSeparator | ParagraphSeparator);
    ends_line
        || match shown {
            Shown::Command => {
                matches!(category, Format | PrivateUse | Surrogate | Unassigned) || is_empty(sign)
            }
            Shown::Question => changes_direction(sign),
        }
}

/// A letter or a mark whose picture is empty.
fn is_empty(sign: char) -> bool {
    matches!(
        sign,
        '\u{34f}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
            | '\u{180b}'..='\u{180d}'
            | '\u{180f}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{fe00}'..='\u{fe0f}'
            | '\u{ffa0}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// A sign that shows the text after it in another order.
fn changes_direction(sign: char) -> bool {
    matches!(sign, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}
