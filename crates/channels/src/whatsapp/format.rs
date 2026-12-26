//! `WhatsApp` renders markdown itself. The adapter converts it before dispatch,
//! while a caller of the HTTP bridge has already done that work.
//! Patterns ported from `whatsapp_common.py` (see `hermes/whatsapp_LICENSE`).
use std::sync::LazyLock;

use regex::{Captures, Regex};

use crate::python;

#[expect(
    clippy::expect_used,
    reason = "These fixed patterns are compiled and exercised by the oracle test"
)]
fn pattern(value: &str) -> Regex {
    Regex::new(value).expect("WhatsApp format regex")
}

fn stash(content: &str, pattern: &Regex, name: &str) -> (String, Vec<String>) {
    let mut saved = Vec::new();
    let masked = pattern.replace_all(content, |captures: &Captures<'_>| {
        let placeholder = format!("\0{name}{}\0", saved.len());
        saved.push(captures[0].to_owned());
        placeholder
    });
    (masked.into_owned(), saved)
}

fn header(captures: &Captures<'_>) -> String {
    let mut inner = python::strip(&captures[1]);
    while let Some(s) = inner.strip_prefix('*').and_then(|s| s.strip_suffix('*')) {
        inner = python::strip(s);
    }
    format!("*{inner}*")
}

/// Convert Markdown to the `WhatsApp` message syntax.
#[must_use]
pub fn message(text: &str) -> String {
    static FENCE: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?s)```.*?```"));
    static CODE: LazyLock<Regex> = LazyLock::new(|| pattern(r"`[^`\n]+`"));
    #[expect(
        clippy::expect_used,
        reason = "This fixed pattern is compiled and exercised by the oracle test"
    )]
    static ITALIC: LazyLock<fancy_regex::Regex> = LazyLock::new(|| {
        fancy_regex::Regex::new(r"(?<!\*)\*(?!\s|\*)([^*\n]*?\S[^*\n]*?)\*(?!\*)")
            .expect("WhatsApp italics regex")
    });
    static BOLD: LazyLock<Regex> = LazyLock::new(|| pattern(r"\*\*(.+?)\*\*"));
    static UNDERLINE: LazyLock<Regex> = LazyLock::new(|| pattern(r"__(.+?)__"));
    static STRIKE: LazyLock<Regex> = LazyLock::new(|| pattern(r"~~(.+?)~~"));
    static HEADER: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?m)^#{1,6}\s+(.+)$"));
    static LINK: LazyLock<Regex> = LazyLock::new(|| pattern(r"\[([^\]]+)\]\(([^)]+)\)"));

    let cleaned: String = text
        .chars()
        .filter_map(|c| match c {
            '\u{200b}' | '\u{2060}' | '\u{2063}' | '\u{feff}' => None,
            '\u{a0}'
            | '\u{1680}'
            | '\u{180e}'
            | '\u{2000}'..='\u{200a}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}' => Some(' '),
            _ => Some(c),
        })
        .collect();
    let (text, fences) = stash(&cleaned, &FENCE, "FENCE");
    let (text, code) = stash(&text, &CODE, "CODE");
    let text = ITALIC
        .try_replacen(&text, 0, "_${1}_")
        .unwrap_or_else(|_| text.as_str().into());
    let text = BOLD.replace_all(&text, "*$1*");
    let text = UNDERLINE.replace_all(&text, "*$1*");
    let text = STRIKE.replace_all(&text, "~$1~");
    let text = HEADER.replace_all(&text, header);
    let mut text = LINK.replace_all(&text, "$1 ($2)").into_owned();
    for (name, values) in [("FENCE", fences), ("CODE", code)] {
        for (index, s) in values.iter().enumerate() {
            text = text.replace(&format!("\0{name}{index}\0"), s);
        }
    }
    text
}

fn js_space(unit: u16) -> bool {
    char::from_u32(u32::from(unit))
        .is_some_and(|c| c == '\u{feff}' || c.is_whitespace() && c != '\u{85}')
}

/// Keep the UTF-16 halves of a pair split at the cap until encoding the frame
/// for the `WhatsApp` client, which represents an unpaired half as U+FFFD.
pub(super) fn frames(text: &str, max: usize) -> Vec<String> {
    let encoded: Vec<_> = text.encode_utf16().collect();
    let mut rest = encoded.as_slice();
    let mut frames = Vec::new();
    while max > 0 && rest.len() > max {
        let window = &rest[..=max];
        let split = window
            .iter()
            .rposition(|c| *c == u16::from(b'\n'))
            .filter(|i| *i >= max / 2)
            .or_else(|| window.iter().rposition(|c| *c == u16::from(b' ')))
            .filter(|i| *i > 0)
            .unwrap_or(max);
        let (head, tail) = rest.split_at(split);
        let end = head
            .iter()
            .rposition(|c| !js_space(*c))
            .map_or(0, |i| i + 1);
        frames.push(String::from_utf16_lossy(&head[..end]));
        rest = &tail[tail.iter().take_while(|unit| js_space(**unit)).count()..];
    }
    if !rest.is_empty() {
        frames.push(String::from_utf16_lossy(rest));
    }
    frames
}
