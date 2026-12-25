use std::{borrow::Cow, sync::LazyLock};

use fancy_regex::{Regex, RegexBuilder};

use crate::python::{SPACE, WORD, strip};

/// Each rule with the text that it puts in place of what it finds. A rule reads the result of the one before it.
#[expect(
    clippy::expect_used,
    reason = "the patterns never change, and each test reads all of them"
)]
static RULES: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    let around = |mark: &str| {
        format!(r"(?s)(?<!{WORD}){mark}(?!{SPACE}|_)(.+?)(?<!{SPACE}|_){mark}(?!{WORD})")
    };
    [
        (r"(?s)\*\*(.+?)\*\*".to_owned(), "$1"),
        (r"(?s)\*(.+?)\*".to_owned(), "$1"),
        (around("__"), "$1"),
        (around("_"), "$1"),
        (r"```[a-zA-Z0-9_+-]*\n?".to_owned(), ""),
        ("`(.+?)`".to_owned(), "$1"),
        (format!("(?m)^#{{1,6}}{SPACE}+"), ""),
        (r"\[([^\]]+)\]\([^\)]+\)".to_owned(), "$1"),
        (r"\n{3,}".to_owned(), "\n\n"),
    ]
    .into_iter()
    .map(|(pattern, replacement)| {
        // Without a limit, a long text gives a result and not an error, as in Python.
        let rule = RegexBuilder::new(&pattern)
            .backtrack_limit(usize::MAX)
            .build()
            .expect("a pattern is wrong");
        (rule, replacement)
    })
    .collect()
});

/// Removes the marks of Markdown, for a chat app that shows them as letters. A link keeps only its label.
#[must_use]
pub fn without_markdown(text: &str) -> String {
    let mut text = Cow::Borrowed(text);
    for (rule, replacement) in RULES.iter() {
        text = Cow::Owned(rule.replace_all(&text, *replacement).into_owned());
    }
    strip(&text).to_owned()
}
