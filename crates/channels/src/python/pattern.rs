//! Patterns supplied by profiles use the character classes, anchors and errors of Python `re`.

use std::sync::LazyLock;

use super::{SPACE, WORD};

// Boundaries use the same Python word class on both sides. Rust's default
// includes combining marks and omits some numeric characters.
static BOUNDARY: LazyLock<String> =
    LazyLock::new(|| format!(r"(?:(?<={WORD})(?!{WORD})|(?<!{WORD})(?={WORD}))"));
static NON_BOUNDARY: LazyLock<String> =
    LazyLock::new(|| format!(r"(?:(?<={WORD})(?={WORD})|(?<!{WORD})(?!{WORD}))"));

fn escape(out: &mut String, escaped: char, class: bool) {
    match escaped {
        'w' => out.push_str(WORD),
        's' => out.push_str(SPACE),
        'W' | 'S' => {
            let positive = if escaped == 'W' { WORD } else { SPACE };
            out.push_str("[^");
            out.push_str(&positive[1..]);
        }
        'b' if !class => out.push_str(&BOUNDARY),
        'B' if !class => out.push_str(&NON_BOUNDARY),
        'b' => out.push_str(r"\x08"),
        'Z' if !class => out.push_str(r"\z"),
        other => {
            out.push('\\');
            out.push(other);
        }
    }
}

// Python's \Z is strict; '$' also matches just before a final newline.
// Keep escapes and character classes intact when translating the anchors.
pub(crate) fn compile(pattern: &str, insensitive: bool) -> Result<fancy_regex::Regex, String> {
    let mut translated = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    let mut class = false;
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if let Some(next) = chars.next() {
                    escape(&mut translated, next, class);
                } else {
                    translated.push(ch);
                }
            }
            '$' if !class => translated.push_str(r"(?:$|(?=\n\z))"),
            _ => {
                if ch == '[' {
                    class = true;
                }
                if ch == ']' {
                    class = false;
                }
                translated.push(ch);
            }
        }
    }

    fancy_regex::RegexBuilder::new(&translated)
        .case_insensitive(insensitive)
        .build()
        .map_err(|error| regex_error(pattern, &error))
}

fn regex_error(pattern: &str, error: &fancy_regex::Error) -> String {
    let mut brackets = None;
    let mut groups = Vec::new();
    let mut escaped = false;
    let mut previous = None;
    let mut range = None;
    let mut repeatable = false;
    for (i, ch) in pattern.chars().enumerate() {
        if escaped {
            escaped = false;
            repeatable = true;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if brackets.is_none()
            && !repeatable
            && (matches!(ch, '*' | '+') || ch == '?' && groups.last().is_none_or(|g| *g + 1 != i))
        {
            return format!("nothing to repeat at position {i}");
        }
        repeatable = !matches!(ch, '(' | '^' | '$' | '|');
        if brackets.is_some() {
            if ch == ']' {
                brackets = None;
                previous = None;
                range = None;
                continue;
            }
            if let Some(from) = range.take()
                && from > ch
            {
                return format!(
                    "bad character range {from}-{ch} at position {}",
                    i.saturating_sub(2)
                );
            }
            if ch == '-' {
                range = previous;
            }
            previous = Some(ch);
        } else if ch == '[' {
            brackets = Some(i);
        } else if ch == '(' {
            groups.push(i);
        } else if ch == ')' && groups.pop().is_none() {
            return format!("unbalanced parenthesis at position {i}");
        }
    }
    if let Some(i) = brackets {
        return format!("unterminated character set at position {i}");
    }
    if let Some(i) = groups.last() {
        return format!("missing ), unterminated subpattern at position {i}");
    }
    if escaped {
        return format!(
            "bad escape (end of pattern) at position {}",
            pattern.chars().count() - 1
        );
    }
    error.to_string()
}

#[cfg(test)]
#[test]
fn hermes_python_multiline_anchors_follow_scope() {
    for pattern in ["*", "+", "?"] {
        assert_eq!(
            compile(pattern, false).unwrap_err(),
            "nothing to repeat at position 0"
        );
    }
    for pattern in ["(?im)^bot$", "(?im:^bot$)"] {
        assert!(
            compile(pattern, false)
                .unwrap()
                .is_match("BOT\nnext")
                .unwrap()
        );
    }
    let local = compile("(?m:^bot$)|^other$", false).unwrap();
    assert!(!local.is_match("other\nnext").unwrap());
    assert!(local.is_match("other\n").unwrap());
}
