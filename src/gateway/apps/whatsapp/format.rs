//! The text of an answer in the signs of WhatsApp.

use std::sync::LazyLock;

use crate::gateway::{
    pattern::{Pattern, group},
    python::strip,
    rules::{Rule, macros::plain},
};

/// A function of the class for both ways to WhatsApp.
macro_rules! shared {
    ($name:literal, $($rest:tt)+) => {
        plain!(concat!("gateway.platforms.whatsapp_common:WhatsAppBehaviorMixin.", $name), $($rest)+)
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    shared!(
        "_sanitize_outbound_text",
        &[],
        |call, content: Option<String>| content.map(|text| readable(&text))
    ),
    shared!("format_message", &[], |call, content: Option<String>| {
        content.map(|text| formatted(&text))
    }),
];

const HIDDEN: &[char] = &['\u{200b}', '\u{2060}', '\u{2063}', '\u{feff}'];

static BLOCK: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"```[\s\S]*?```", ""));
static CODE: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"`[^`\n]+`", ""));
/// Not the sign of a list, and not the signs of a bold text.
static ITALIC: LazyLock<Pattern> =
    LazyLock::new(|| Pattern::new(r"(?<!\*)\*(?!\s|\*)([^*\n]*?\S[^*\n]*?)\*(?!\*)", ""));
static BOLD: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\*\*(.+?)\*\*", ""));
static ALSO_BOLD: LazyLock<Pattern> = LazyLock::new(|| Pattern::new("__(.+?)__", ""));
static STRUCK: LazyLock<Pattern> = LazyLock::new(|| Pattern::new("~~(.+?)~~", ""));
static HEADER: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"^#{1,6}\s+(.+)$", "m"));
static LINK: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\[([^\]]+)\]\(([^)]+)\)", ""));

/// The text without letters that nobody sees, and with plain spaces. WhatsApp shows the others as signs without a
/// sense. The parts of an emoji stay together.
fn readable(text: &str) -> String {
    let letters = text.chars().filter(|letter| !HIDDEN.contains(letter));
    let plain = |letter| {
        let is_odd = matches!(
            letter,
            '\u{a0}' | '\u{1680}' | '\u{180e}' | '\u{2000}'
                ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
        );
        if is_odd { ' ' } else { letter }
    };
    letters.map(plain).collect()
}

/// Markdown in the form of WhatsApp: `*bold*`, `_italic_` and `~struck~`. Code stays as it is.
fn formatted(text: &str) -> String {
    let (text, blocks) = put_away(&BLOCK, &readable(text), "FENCE");
    let (text, codes) = put_away(&CODE, &text, "CODE");
    // This is before the bold texts, or else they would become italic.
    let mut text = around(&ITALIC, &text, "_");
    for (pattern, sign) in [(&BOLD, "*"), (&ALSO_BOLD, "*"), (&STRUCK, "~")] {
        text = around(pattern, &text, sign);
    }
    let text = HEADER.replace(&text, |found| header(group(found, 1).unwrap_or_default()));
    let mut text = LINK.replace(&text, |found| {
        let [name, link] = [1, 2].map(|number| group(found, number).unwrap_or_default());
        format!("{name} ({link})")
    });
    for (tag, saved) in [("FENCE", blocks), ("CODE", codes)] {
        for (index, original) in saved.iter().enumerate() {
            text = text.replace(&place_of(tag, index), original);
        }
    }
    text
}

/// Puts a sign in the place of each fit. It is `gateway.platforms.whatsapp_common:_stash` of Hermes.
fn put_away(pattern: &Pattern, text: &str, tag: &str) -> (String, Vec<String>) {
    let mut saved = Vec::new();
    let text = pattern.replace(text, |found| {
        saved.push(group(found, 0).unwrap_or_default().to_owned());
        place_of(tag, saved.len() - 1)
    });
    (text, saved)
}

fn place_of(tag: &str, index: usize) -> String {
    format!("\0{tag}{index}\0")
}

/// The first group of each fit between two of these signs.
fn around(pattern: &Pattern, text: &str, sign: &str) -> String {
    pattern.replace(text, |found| {
        format!("{sign}{}{sign}", group(found, 1).unwrap_or_default())
    })
}

/// A header becomes a bold line. A header that is bold already has its signs only one time. It is
/// `gateway.platforms.whatsapp_common:_header_to_bold` of Hermes.
fn header(text: &str) -> String {
    let mut text = strip(text);
    while let Some(inner) = text
        .strip_prefix('*')
        .and_then(|text| text.strip_suffix('*'))
    {
        text = strip(inner);
    }
    format!("*{text}*")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts come from `format_message` of Hermes.
    #[test]
    fn markdown_gets_the_signs_of_whatsapp() {
        for (text, expected) in [
            ("**bold** and *italic*", "*bold* and _italic_"),
            ("# **Title**\n* one\n* two", "*Title*\n* one\n* two"),
            (
                "[text](https://a.b) ~~old~~ __x__",
                "text (https://a.b) ~old~ *x*",
            ),
            (
                "`**code**` ```\n**block**\n```",
                "`**code**` ```\n**block**\n```",
            ),
            ("a\u{200b}b\u{a0}c", "ab c"),
            ("# *", "***"),
        ] {
            assert_eq!(formatted(text), expected);
        }
    }
}
