//! Telegram has two different text formats. This is the `MarkdownV2` path.
//! The conversion rules and macro names come from Hermes v1.0.8, copyright
//! 2025 Nous Research, MIT (see test-kit/HERMES-LICENSE).

use std::collections::HashMap;

use regex::{Captures, Regex};

use crate::python::{is_whitespace, is_word, strip};

#[expect(
    clippy::expect_used,
    reason = "only fixed patterns in the formatter use this function"
)]
fn pattern(expression: &'static str) -> Regex {
    Regex::new(expression).expect("invalid Telegram pattern")
}

/// Compile each literal only once, including those used in inner loops.
macro_rules! re {
    ($pattern:literal) => {{
        static RULE: std::sync::LazyLock<regex::Regex> =
            std::sync::LazyLock::new(|| crate::telegram::markdown::pattern($pattern));
        &*RULE
    }};
}

mod breaks;
mod chunks;
mod code;
mod emphasis;
mod latex;
pub(crate) mod rich;
mod table;

pub(super) use chunks::{chunks, delivered_prefix, edit_text, split_edit};

const SPECIAL: &str = "_*[]()~`>#+-=|{}.!\\";
const QUOTE: &str = "\0EQ\0";

pub(super) fn invisible(text: &str) -> bool {
    text.chars().all(|c| {
        is_whitespace(c)
            || matches!(c,
                '\u{200b}'..='\u{200f}' | '\u{2060}'..='\u{2064}' | '\u{202a}'..='\u{202e}' |
                '\u{2066}'..='\u{2069}' | '\u{feff}' | '\u{00ad}' | '\u{180e}')
    })
}

fn escaped(text: &str, special: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        if special.contains(ch) {
            out.push('\\');
        }
        out.push(ch);
    }
    out
}

pub(super) fn escape(text: &str) -> String {
    escaped(text, SPECIAL)
}

/// A formatted fragment must survive the following passes. Save each one with
/// its children already resolved, so a long row of links takes one scan.
#[derive(Default)]
struct Fragments(Vec<String>);

impl Fragments {
    fn keep(&mut self, rendered: &str) -> String {
        let key = format!("\0PH{}\0", self.0.len());
        self.0.push(self.expand(rendered));
        key
    }

    fn expand(&self, text: &str) -> String {
        if !text.contains('\0') {
            return text.to_owned();
        }
        re!(r"\x00PH([0-9]+)\x00")
            .replace_all(text, |hit: &Captures<'_>| {
                hit[1]
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| self.0.get(n))
                    .cloned()
                    .unwrap_or_else(|| hit[0].to_owned())
            })
            .into_owned()
    }

    fn fenced(&mut self, text: &str) -> String {
        if !text.contains("```") {
            return text.to_owned();
        }
        let mut out = String::new();
        let mut start = 0;
        let mut body = None;
        for line in text.split_inclusive('\n') {
            let end = start + line.len();
            let plain = line.trim_end_matches([' ', '\t', '\n', '\r']);
            if let Some((from, content)) = body {
                if plain.trim_start_matches([' ', '\t']) == "```" {
                    let code = escaped(&text[content..start], "\\`");
                    let held = self.keep(&format!("{}{code}{plain}", &text[from..content]));
                    out.push_str(&held);
                    if line.ends_with('\n') {
                        out.push('\n');
                    }
                    body = None;
                }
            } else if let Some(open) = line
                .find("```")
                .filter(|i| line.ends_with('\n') && !line[i + 3..].contains('`'))
            {
                out.push_str(&line[..open]);
                body = Some((start + open, end));
            } else {
                out.push_str(line);
            }
            start = end;
        }
        if let Some((from, _)) = body {
            out.push_str(&text[from..]);
        }
        out
    }

    fn inline(&mut self, text: &str) -> String {
        if !text.contains('`') {
            return text.to_owned();
        }
        let mut out = String::new();
        let mut at = 0;
        for (begin, inner, close, end) in inline_regions(text) {
            out.push_str(&text[at..begin]);
            out.push_str(&self.keep(&format!("`{}`", escaped(&text[inner..close], "\\`"))));
            at = end;
        }
        out.push_str(&text[at..]);
        out
    }

    fn links(&mut self, text: &str) -> String {
        let links = links();
        links
            .replace_all(text, |m: &Captures<'_>| {
                if m[0].contains('\n')
                    && let Some(span) = m.get(0)
                    && crosses_quote(text, span.start(), span.end())
                {
                    return m[0].to_owned();
                }
                let label = escape(&m[1]);
                if !renderable(&m[2]) {
                    return self.keep(&label);
                }
                // Telegram allows the outer parentheses, but all inner brackets
                // have to be escaped, including parentheses in URL parameters.
                let url = escaped(&m[2], "\\(){}");
                self.keep(&format!("[{label}]({url})"))
            })
            .into_owned()
    }

    fn headers(&mut self, text: &str) -> String {
        re!(r"(?m)^#{1,6}\s+(.+)$")
            .replace_all(text, |m: &Captures<'_>| {
                let heading = re!(r"\*\*(.+?)\*\*").replace_all(strip(&m[1]), "$1");
                self.keep(&format!("*{}*", escape(&heading)))
            })
            .into_owned()
    }

    fn quotes(&mut self, text: &str) -> String {
        let mut lines = text.split('\n').peekable();
        let mut out = Vec::new();
        let mut expandable = false;
        for line in std::iter::from_fn(|| {
            let current = lines.next()?;
            Some((
                current,
                lines.peek().is_some_and(|next| quote_line(next).is_some()),
            ))
        }) {
            let (value, continues) = line;
            let open = value.strip_prefix(QUOTE);
            let Some((prefix, body)) = quote_line(open.unwrap_or(value)) else {
                expandable = false;
                out.push(value.replace(QUOTE, "**"));
                continue;
            };
            expandable |= open.is_some();
            let prefix = if open.is_some() {
                format!("**{prefix}")
            } else {
                prefix.to_owned()
            };
            let last = expandable && !continues && body.ends_with("||");
            let end = if last { "||" } else { "" };
            let inside = escape(&body[..body.len() - end.len()]);
            out.push(self.keep(&format!("{prefix} {inside}{end}")));
            expandable &= continues;
        }
        out.join("\n")
    }
}

fn quote_line(line: &str) -> Option<(&str, &str)> {
    line.split_once(' ')
        .filter(|(prefix, body)| matches!(*prefix, ">" | ">>" | ">>>") && !body.is_empty())
}

fn crosses_quote(text: &str, start: usize, end: usize) -> bool {
    let first = text[..start].rfind('\n').map_or(0, |p| p + 1);
    text[first..end]
        .split('\n')
        .any(|line| line.starts_with('>') || line.starts_with(QUOTE))
}

fn links() -> &'static regex::Regex {
    re!(r"\[([^\]]+)\]\(([^()]*(?:\([^()]*\)[^()]*)*)\)")
}

fn renderable(target: &str) -> bool {
    re!(r"(?i)^(?:[a-z][a-z0-9+.-]*:[^\s@]\S*|[a-z0-9-]+(?:\.[a-z0-9-]+)+(?:[/?#:]\S*)?)$")
        .is_match(strip(target))
}

/// Byte positions of the opening marks, the code, the closing marks, and
/// the first character after each same-line span. Index widths once.
fn inline_regions(text: &str) -> Vec<(usize, usize, usize, usize)> {
    let mut spans = Vec::new();
    let mut base = 0;
    for line in text.split_inclusive(['\r', '\n']) {
        let ticks: Vec<_> = re!(r"`+").find_iter(line).collect();
        let mut end_for = HashMap::new();
        let mut ends = vec![None; ticks.len()];
        for (i, run) in ticks.iter().enumerate().rev() {
            ends[i] = end_for.insert(run.len(), i);
        }
        let mut at = 0;
        while at < ticks.len() {
            let i = at;
            at += 1;
            let Some(close) = ends[i] else {
                continue;
            };
            let left = ticks[i];
            let right = ticks[close];
            if left.len() > 2 || (left.len() == 2 && close > i + 1) {
                ends[close] = None;
                continue;
            }
            spans.push((
                base + left.start(),
                base + left.end(),
                base + right.start(),
                base + right.end(),
            ));
            at = close + 1;
        }
        base += line.len();
    }
    spans
}

pub(super) fn format(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut fields = Fragments::default();
    let text = if text.contains('\\') {
        code::map(text, |body, _| latex::replace(body))
    } else {
        text.to_owned()
    };
    let text = table::to_bullets(&text);
    let text = fields.fenced(&text);
    let text = fields.inline(&text);
    let text = fields.links(&text);
    let text = emphasis::urls(&text, &mut fields);
    let text = fields.headers(&text);
    let text = re!(r"(?m)^\*\*(>{1,3} )").replace_all(&text, "\0EQ\0$1");
    let text = emphasis::render(&text, &mut fields);
    let text = re!(r"~~(.+?)~~").replace_all(&text, |m: &Captures<'_>| {
        fields.keep(&format!("~{}~", escape(&m[1])))
    });
    let text = re!(r"\|\|(.+?)\|\|").replace_all(&text, |m: &Captures<'_>| {
        fields.keep(&format!("||{}||", escape(&m[1])))
    });
    let text = fields.quotes(&text);
    fields.expand(&escape(&text))
}

/// Fallback on a rejected markup entity. Do not eat the underscores in a name.
#[must_use]
pub fn plain(text: &str) -> String {
    let text = re!(r"\\([_*\[\]()~`>#+\-=|{}.!\\])").replace_all(text, "$1");
    let text = re!(r"\*\*([^*]+)\*\*").replace_all(&text, "$1");
    let text = re!(r"\*([^*]+)\*").replace_all(&text, "$1");
    let mut clean = String::new();
    let mut at = 0;
    // An underscore that failed as a closer can still open the next
    // emphasis span. A non-overlapping regex iterator would skip it.
    let mut marks = text.match_indices('_').map(|(at, _)| at).peekable();
    while let Some(left) = marks.next() {
        let Some(&right) = marks.peek() else {
            break;
        };
        if right > left + 1
            && !text[..left].chars().next_back().is_some_and(is_word)
            && !text[right + 1..].chars().next().is_some_and(is_word)
        {
            clean.push_str(&text[at..left]);
            clean.push_str(&text[left + 1..right]);
            at = right + 1;
            marks.next();
        }
    }
    clean.push_str(&text[at..]);
    let strike = re!(r"~([^~]+)~").replace_all(&clean, "$1");
    re!(r"\|\|([^|]+)\|\|")
        .replace_all(&strike, "$1")
        .into_owned()
}

pub(super) fn quotable(text: &str, formatted: bool) -> String {
    let mut out = String::new();
    let mut at = 0;
    for code in re!(r"(?s)```.*?(?:```|\z)|`[^`\n]*`").find_iter(text) {
        out.push_str(&plain(&text[at..code.start()]));
        if formatted {
            out.push_str(&re!(r"\\([`\\])").replace_all(code.as_str(), "$1"));
        } else {
            out.push_str(code.as_str());
        }
        at = code.end();
    }
    out.push_str(&plain(&text[at..]));
    out
}

pub(super) fn standalone_html(text: &str) -> Option<String> {
    let tags = re!(
        r#"(?i)</?(?:b|strong|i|em|u|ins|s|strike|del|a|code|pre|blockquote|tg-spoiler|span|tg-emoji)(?:\s(?:[^>"']|"[^"]*"|'[^']*')*)?>"#
    );
    if !text.contains('<') || !tags.is_match(&code::prose(text)) {
        return None;
    }
    let escape = |s: &str| {
        re!(r"&(?:#\d+|#x[0-9a-fA-F]+|[a-zA-Z]+);|[&<>]")
            .replace_all(s, |hit: &Captures<'_>| match &hit[0] {
                "&" => "&amp;".into(),
                "<" => "&lt;".into(),
                ">" => "&gt;".into(),
                v => v.to_owned(),
            })
            .into_owned()
    };
    let mut result = String::new();
    let mut start = 0;
    for tag in tags.find_iter(text) {
        result.push_str(&escape(&text[start..tag.start()]));
        result.push_str(tag.as_str());
        start = tag.end();
    }
    result.push_str(&escape(&text[start..]));
    Some(result)
}
