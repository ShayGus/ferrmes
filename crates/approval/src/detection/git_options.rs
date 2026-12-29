//! Git global-option grammar for destructive-git approval rules.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/git_options.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use crate::re::Re;

const GIT_SUBST_DEPTH: usize = 4;
const GIT_TAIL_WORDS: usize = 2;

const GIT_NO_VALUE: &str = concat!(
    r"(?:--no-pager|--paginate|--bare|--no-replace-objects|--no-lazy-fetch|--no-optional-locks",
    r"|--no-advice|--(?:literal|glob|noglob|icase)-pathspecs|--(?:html|man|info)-path|--version|--help|-[pPvh])"
);

pub const GIT_GLOBAL_OPTIONS_WITH_VALUE: &[&str] = &[
    "-C",
    "-c",
    "--git-dir",
    "--work-tree",
    "--namespace",
    "--exec-path",
    "--super-prefix",
    "--config-env",
    "--attr-source",
];

fn git_any_word() -> String {
    let mut parens = r"\([^()\n]*\)".to_owned();
    for _ in 0..(GIT_SUBST_DEPTH - 1) {
        parens = format!(r"\((?>[^()\n]|{parens})*+\)");
    }
    format!(r#"(?:"[^"]*"|'[^']*'|\${parens}|`[^`\n]*`|[^\s;|&"'])++"#)
}

fn git_option(word: &str) -> String {
    let valued = GIT_GLOBAL_OPTIONS_WITH_VALUE
        .iter()
        .copied()
        .filter(|&o| o != "-C")
        .collect::<Vec<_>>()
        .join("|");
    format!(
        r#"\s+(?:(?:{valued})\s+{word}|(?!{GIT_NO_VALUE}\s)(?:--[^\s=;|&"\'`$]++|-[^\s;|&"\'`$-])\s+(?!-|(?:push|reset|clean|branch)\s){word}(?=\s+-)|-(?:{word}|(?=\s)))"#
    )
}

fn git_with_tail(tail_words: usize) -> String {
    let any_word = git_any_word();
    let word = format!(r"{any_word}(?<!\bgit)");
    let opt = git_option(&word);
    let any_opt = git_option(&any_word);
    format!(r"\bgit(?>{opt})*(?:(?>{any_opt})(?<=\bgit)(?>{opt})*){{0,{tail_words}}}\s+")
}

pub(crate) static GIT: LazyLock<String> = LazyLock::new(|| git_with_tail(GIT_TAIL_WORDS));
pub(crate) static GIT_PUSH: LazyLock<String> = LazyLock::new(|| format!(r"{}push\b", GIT.as_str()));
pub(crate) static GIT_ANCHORED_PUSH: LazyLock<String> =
    LazyLock::new(|| format!(r"{}push\b", git_with_tail(32)));

pub(crate) static GIT_PUSH_ARGS: LazyLock<String> = LazyLock::new(|| {
    let any_word = git_any_word();
    let word = format!(r"{any_word}(?<!\bgit)");
    let opt = git_option(&word);
    let push_stop = format!(r"\bgit(?>{opt})*\s+push\b");
    format!(
        r#"(?:(?>'[^']*'|"(?:[^"\\]|\\[\s\S])*")|'(?![^']*')|"(?![^"]*")|\\[\s\S]|(?!{push_stop})[^;&|\n'"\\]|(?<=[<>])&|(?<![<>])&(?=>)|(?<=>)\|)*"#
    )
});

static SPAN_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r#"'[^']*'|"(?:[^"\\]|\\[\s\S])*"|\\[\s\S]"#));

static ESCAPED_CHAR_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"\\(.)"));

/// Turn each escaped `;`/`&`/`|`, space, tab, or quote into `_`, so it stays literal text inside
/// its word after normalization strips the backslash.
#[must_use]
pub(crate) fn join_escaped_word_chars(command: &str) -> String {
    SPAN_RE.replace_all(command, |found| {
        let span = &command[found.place(0)];
        let joined = if span.starts_with('\'') {
            ";&|"
        } else {
            ";&| \t\"'`"
        };
        ESCAPED_CHAR_RE.replace_all(span, |escape| match escape.get(1) {
            Some(escaped) if joined.contains(escaped.as_str()) => "_".to_owned(),
            _ => span[escape.place(0)].to_owned(),
        })
    })
}
