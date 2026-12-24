//! Markdown in the form of Telegram ("`MarkdownV2`"). It is `telegram_markdown.py` of Hermes, with the stars and the
//! addresses in files of their own.
//!
//! Telegram refuses a message when one sign in it is wrong. So each finished part is hidden behind a short name first,
//! then all signs of the rest get a `\`, and at the end the parts come back.

use std::{borrow::Cow, ops::Range};

use super::{
    addresses::without_addresses,
    code::{outside, runs},
    latex::{with_signs, with_signs_outside},
    stars::{OPEN_QUOTE, crosses_quote, with_styles},
};
use crate::gateway::{
    access::app_text::with_lists,
    pattern::{Captures, Pattern, group, place},
    python::strip,
    rules::{HermesError, Rule, live::Live, macros::flow, macros::plain},
};

/// An address that Telegram can open. It shows `[Title](Title)` as it is.
static TARGET: Pattern = Pattern::new(
    r"^(?:[a-z][a-z0-9+.-]*:[^\s@]\S*|[a-z0-9-]+(?:\.[a-z0-9-]+)+(?:[/?#:]\S*)?)$",
    "i",
);
static LINK: Pattern = Pattern::new(r"\[([^\]]+)\]\(([^()]*(?:\([^()]*\)[^()]*)*)\)", "");
/// A block of code. It can begin after some words, and its end has a line of its own.
static BLOCK: Pattern = Pattern::new(
    r"^((?:(?!```)[^\n])*)(```[^`\n]*\n)([\s\S]*?)(^[ \t]*```)[ \t]*\r?$",
    "m",
);
static HEADER: Pattern = Pattern::new(r"^#{1,6}\s+(.+)$", "m");
static BOLD: Pattern = Pattern::new(r"\*\*(.+?)\*\*", "");
static STRUCK: Pattern = Pattern::new(r"~~(.+?)~~", "");
static SPOILER: Pattern = Pattern::new(r"\|\|(.+?)\|\|", "");
static OPEN_QUOTE_SIGNS: Pattern = Pattern::new(r"^\*\*(?=>{1,3} )", "m");
static QUOTE: Pattern = Pattern::new("^(?:\0EQ\0)?>{1,3} .+$(?:\n>{1,3} .+$)*", "m");
static NAME: Pattern = Pattern::new("\0PH(\\d+)\0", "");
static CODE: Pattern = Pattern::new(r"```[\s\S]*?```|`[^`\r\n]+`", "");
/// The `$` in a text for a rich message. The app reads each two `$` as a formula. `keep` is a real formula or a `\$`,
/// and `currency` is a sum of money.
static DOLLAR: Pattern = Pattern::new(
    concat!(
        r"(?P<keep>\\\$|\$\$(?:[^$\n`]|(?<=\\)\$|(?<!\\)\$(?![\d$])|\n(?![ \t>]*(?:\n|$)))*?\$\$",
        r"|(?<![\w$])\$(?![\d\s$])(?:\\.|[^\\\n$])+?(?<!\s)\$(?![\d$])",
        r"|(?<![\w$\\])\$\d[\w.,]*(?:[-+*/^=<>]|\\[a-zA-Z]++)(?:[\w.,(){}^_+*/=<>-]|\\[a-zA-Z]+)*+(?<![-+*/^=<>])\$(?![\w$])",
        r"|(?<![\w$\\])\$\d[\w.,]*(?<![.,])\$(?![\w$])",
        r"|(?<![\w$\\])\$\d(?=[^$\n]*?(?:[^\w\s$.,`]|\\))",
        r"(?:\\[a-zA-Z]+(?:\{[^{}$\n\\]*\})*+|\\[^a-zA-Z\s$]|[^\W\d_](?![^\W\d_])|[^$\n\\\w`]|[\d_])*+(?<![-+*/^=<>\s])\$(?![\w$]|\s?\d))",
        r"|(?P<currency>(?<![\\$])\$(?!\$)(?=\d)|(?<=[A-Z])\$(?=\s?\d))",
    ),
    "",
);
static BRACKET_FORMULA: Pattern = Pattern::new(r"\\\[[\s\S]*?\\\]|\\\([\s\S]*?\\\)", "");

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.format_message",
        |call, content: String| async {
            to_telegram(&Live::argument(call, "self"), &content).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.telegram_markdown:to_markdown_v2",
        |call, content: String| to_telegram(
            &Live::name(call, "gateway.platforms.helpers:_STRIP_RULES"),
            &content
        )
    ),
    plain!(
        "plugins.platforms.telegram.telegram_markdown:link_target_renders",
        &[],
        |call, target: String| can_open(&target)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_markdown:degrade_unrenderable_links",
        &[],
        |call, markdown: String| with_good_links(&markdown)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_markdown:_escape_mdv2",
        &[],
        |call, text: String| escaped(&text)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_markdown:normalize_rich_latex",
        &[],
        |call, text: String| rich_signs(&text)
    ),
    plain!(
        "plugins.platforms.telegram.telegram_markdown:escape_rich_currency_dollars",
        &[],
        |call, text: String| rich_dollars(&text)
    ),
];

/// The finished parts of a text. Each one has a name that no step changes.
#[derive(Default)]
pub(super) struct Hidden(Vec<String>);

impl Hidden {
    pub(super) fn hide(&mut self, part: String) -> String {
        self.0.push(part);
        format!("\0PH{}\0", self.0.len() - 1)
    }

    /// The text with all parts back in their places. A part has only parts in it that are older.
    fn show(self, text: &str) -> String {
        let mut known: Vec<String> = Vec::with_capacity(self.0.len());
        for part in self.0 {
            let part = filled(&part, &known);
            known.push(part);
        }
        filled(text, &known)
    }
}

fn filled(text: &str, known: &[String]) -> String {
    if !text.contains('\0') {
        return text.to_owned();
    }
    NAME.replace(text, |name| {
        let number = part(name, 1);
        let index: Option<usize> = number.parse().ok();
        let index = index.filter(|index| index.to_string() == number);
        let found = index.and_then(|index| known.get(index));
        found.map_or_else(|| part(name, 0).to_owned(), Clone::clone)
    })
}

fn part<'t>(found: &Captures<'t>, number: usize) -> &'t str {
    group(found, number).unwrap_or_default()
}

/// The text with a `\` before each sign that has a meaning.
pub(super) fn escaped(text: &str) -> String {
    let mut result = String::with_capacity(text.len() + 8);
    for letter in text.chars() {
        if is_sign(letter) {
            result.push('\\');
        }
        result.push(letter);
    }
    result
}

pub(super) const fn is_sign(letter: char) -> bool {
    matches!(
        letter,
        '_' | '*'
            | '['
            | ']'
            | '('
            | ')'
            | '~'
            | '`'
            | '>'
            | '#'
            | '+'
            | '-'
            | '='
            | '|'
            | '{'
            | '}'
            | '.'
            | '!'
            | '\\'
    )
}

fn can_open(target: &str) -> bool {
    TARGET.fits_at(strip(target), 0).is_some()
}

/// A link that Telegram cannot open becomes its text.
pub(super) fn with_good_links(text: &str) -> String {
    if !text.contains("](") {
        return text.to_owned();
    }
    outside(text, |part_of_text| {
        LINK.replace(part_of_text, |link| {
            let shown = usize::from(!can_open(part(link, 2)));
            part(link, shown).to_owned()
        })
    })
}

/// Normal Markdown in the form of Telegram.
pub(super) async fn to_telegram(near: &Live<'_>, content: &str) -> Result<String, HermesError> {
    if content.is_empty() {
        return Ok(String::new());
    }
    let content = if content.contains('\\') {
        Cow::Owned(outside(content, with_signs))
    } else {
        Cow::Borrowed(content)
    };
    let text = with_lists(near, &content).await?;
    let mut hidden = Hidden::default();
    let text = BLOCK.replace(&text, |block| {
        let code = part(block, 3).replace('\\', r"\\").replace('`', r"\`");
        let code = [part(block, 2), &code, part(block, 4)].concat();
        part(block, 1).to_owned() + &hidden.hide(code)
    });
    let text = without_code(&text, &mut hidden);
    let text = without_links(&text, &mut hidden);
    let text = without_addresses(&text, &mut hidden);
    let text = HEADER.replace(&text, |header| {
        let title = BOLD.replace(strip(part(header, 1)), |bold| part(bold, 1).to_owned());
        hidden.hide(format!("*{}*", escaped(&title)))
    });
    let text = OPEN_QUOTE_SIGNS.replace(&text, |_| OPEN_QUOTE.to_owned());
    let text = with_styles(&text, &mut hidden);
    let text = STRUCK.replace(&text, |found| {
        hidden.hide(format!("~{}~", escaped(part(found, 1))))
    });
    let text = SPOILER.replace(&text, |found| {
        hidden.hide(format!("||{}||", escaped(part(found, 1))))
    });
    let text = QUOTE.replace(&text, |quote| quoted(part(quote, 0), &mut hidden));
    let text = escaped(&text.replace(OPEN_QUOTE, "**"));
    Ok(with_safe_brackets(&hidden.show(&text)))
}

/// Code in a line. A run of backticks ends at the next run with the same length on this line.
///
/// Telegram has only code between single backticks. A longer run stays as text when its code has backticks.
fn without_code(text: &str, hidden: &mut Hidden) -> String {
    let ticks = runs(text, b'`');
    let breaks: Vec<usize> = text
        .match_indices(['\r', '\n'])
        .map(|(place, _)| place)
        .collect();
    // For each run, the next one with the same length.
    let mut next = vec![None; ticks.len()];
    let mut last = std::collections::HashMap::new();
    for (index, run) in ticks.iter().enumerate().rev() {
        next[index] = last.insert(run.len(), index);
    }
    let mut is_text = vec![false; ticks.len()];
    let (mut result, mut done, mut index) = (String::with_capacity(text.len()), 0, 0);
    while let Some(run) = ticks.get(index) {
        let line_end = breaks.get(breaks.partition_point(|place| *place < run.end));
        let line_end = line_end.copied().unwrap_or(text.len());
        let end = next[index].filter(|end| ticks[*end].start <= line_end && !is_text[index]);
        let Some(end) = end else {
            index += 1;
            continue;
        };
        let code = &text[run.end..ticks[end].start];
        if run.len() > 2 || (run.len() == 2 && code.contains('`')) {
            is_text[end] = true;
            index += 1;
            continue;
        }
        let code = code.replace('\\', r"\\").replace('`', r"\`");
        result += &text[done..run.start];
        result += &hidden.hide(format!("`{code}`"));
        done = ticks[end].end;
        index = end + 1;
    }
    result + &text[done..]
}

fn without_links(text: &str, hidden: &mut Hidden) -> String {
    LINK.replace(text, |link| {
        let place = place(link);
        let (label, target) = (escaped(part(link, 1)), part(link, 2));
        if crosses_quote(text, place.start, place.end) {
            return part(link, 0).to_owned(); // Telegram would cut the link at the line break
        }
        hidden.hide(if can_open(target) {
            let target = target.replace('\\', r"\\").replace(')', r"\)");
            format!("[{label}]({target})")
        } else {
            label
        })
    })
}

/// One quote. When a person can open it, a `||` ends its last line.
fn quoted(quote: &str, hidden: &mut Hidden) -> String {
    let lines: Vec<&str> = quote.split('\n').collect();
    let can_open = quote.starts_with(OPEN_QUOTE);
    let last = lines.len() - 1;
    let line = |(index, line): (usize, &&str)| {
        let (signs, text) = line.split_once(' ').unwrap_or((line, ""));
        let signs = if index == 0 {
            Cow::Owned(signs.replace(OPEN_QUOTE, "**"))
        } else {
            Cow::Borrowed(signs)
        };
        hidden.hide(match text.strip_suffix("||") {
            Some(text) if can_open && index == last => format!("{signs} {}||", escaped(text)),
            _ => format!("{signs} {}", escaped(text)),
        })
    };
    let lines: Vec<String> = lines.iter().enumerate().map(line).collect();
    lines.join("\n")
}

/// Puts a `\` before each bracket outside of code that has none and that is no part of a link.
fn with_safe_brackets(text: &str) -> String {
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    let end = text.len()..text.len();
    for code in CODE.all(text).map(|found| place(&found)).chain([end]) {
        let part = &text[done..code.start];
        let first_link = part.find("](");
        for (place, letter) in part.char_indices() {
            if matches!(letter, '(' | ')' | '{' | '}') {
                let before = &part[..place];
                let is_part_of_link = match letter {
                    '(' => before.ends_with(']'),
                    ')' => first_link.is_some_and(|link| link + 2 <= place) && ends_link(before),
                    _ => false,
                };
                if !before.ends_with('\\') && !is_part_of_link {
                    result.push('\\');
                }
            }
            result.push(letter);
        }
        result += &text[code.clone()];
        done = code.end;
    }
    result
}

/// Whether a `)` after this text ends the address of a link. It looks back over 2,000 letters at most.
fn ends_link(before: &str) -> bool {
    let mut depth = 0;
    for (place, letter) in before.char_indices().rev().take(1999) {
        match letter {
            '(' if depth == 0 => return before[..place].ends_with(']'),
            '(' => depth -= 1,
            ')' => depth += 1,
            _ => {}
        }
    }
    false
}

/// The signs for the words of LaTeX in a rich message. The app draws formulas itself.
pub(super) fn rich_signs(text: &str) -> String {
    if !text.contains('\\') {
        return text.to_owned();
    }
    outside(text, |part| {
        if !part.contains('\\') {
            return part.to_owned();
        }
        let is_kept = |found: &Captures<'_>| found.name("keep").is_some();
        let mut formulas: Vec<Range<usize>> = DOLLAR
            .all(part)
            .filter(is_kept)
            .chain(BRACKET_FORMULA.all(part))
            .map(|found| place(&found))
            .collect();
        formulas.sort_by_key(|formula| (formula.start, formula.end));
        with_signs_outside(part, &formulas)
    })
}

/// A `\` before each `$` of a sum of money in a rich message.
pub(super) fn rich_dollars(text: &str) -> String {
    if !text.contains('$') {
        return text.to_owned();
    }
    outside(text, |text| {
        DOLLAR.replace(text, |found| match found.name("keep") {
            Some(formula) => formula.as_str().to_owned(),
            None => r"\$".to_owned(),
        })
    })
}
