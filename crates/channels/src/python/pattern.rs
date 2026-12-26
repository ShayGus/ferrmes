//! Patterns supplied by profiles use the character classes, anchors and errors of Python `re`.

use super::{SPACE, WORD};

fn escape(out: &mut String, escaped: char, class: bool, ascii: bool) {
    let word = if ascii { r"[A-Za-z0-9_]" } else { WORD };
    let space = if ascii { r"[ \t\n\r\x0b\x0c]" } else { SPACE };
    match escaped {
        'w' | 's' | 'W' | 'S' | 'd' | 'D' => {
            let positive = match escaped {
                'w' | 'W' => word,
                's' | 'S' => space,
                _ if ascii => "[0-9]",
                _ => r"[\p{Nd}]",
            };
            if escaped.is_uppercase() {
                out.push_str("[^");
                out.push_str(&positive[1..]);
            } else {
                out.push_str(positive);
            }
        }
        'b' if !class => out.push_str(&format!(r"(?:(?<={word})(?!{word})|(?<!{word})(?={word}))")),
        'B' if !class => out.push_str(&format!(r"(?:(?<={word})(?={word})|(?<!{word})(?!{word}))")),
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
    let mut ascii = false;
    let mut verbose = false;
    let mut prefix = 0;
    let mut stack = Vec::new();
    while let Some(ch) = chars.next() {
        let start = pattern.len() - chars.as_str().len() - ch.len_utf8();
        if verbose && !class && matches!(ch, ' ' | '\t' | '\r' | '\n' | '\x0b' | '\x0c' | '#') {
            if ch == '#' {
                while let Some(c) = chars.next() {
                    if c == '\n' {
                        break;
                    }
                    if c == '\\' {
                        chars.next();
                    }
                }
            }
            if start == prefix {
                prefix = pattern.len() - chars.as_str().len();
            }
            continue;
        }
        match ch {
            '\\' => {
                if let Some(next) = chars.next() {
                    escape(&mut translated, next, class, ascii);
                } else {
                    translated.push(ch);
                }
            }
            '(' if !class => {
                let rest = chars.as_str();
                if let Some(flags) = rest.strip_prefix('?')
                    && let Some(end) = flags.find([':', ')'])
                    && end > 0
                    && flags[..end].chars().all(|c| "aiumsx-".contains(c))
                {
                    let scoped = flags.as_bytes()[end] == b':';
                    let flags = &flags[..end];
                    if !scoped && flags.contains('-') {
                        return Err("missing :".into());
                    }
                    let (on, off) = flags.split_once('-').unwrap_or((flags, ""));
                    if flags.ends_with('-') || off.contains('-') {
                        return Err("missing flag".into());
                    }
                    if off.contains(['a', 'u']) {
                        return Err(
                            "bad inline flags: cannot turn off flags 'a', 'u' and 'L'".into()
                        );
                    }
                    if on.chars().any(|flag| off.contains(flag)) {
                        return Err("bad inline flags: flag turned on and off".into());
                    }
                    if flags.contains('a') && flags.contains('u') {
                        return Err(
                            "bad inline flags: flags 'a', 'u' and 'L' are incompatible".into()
                        );
                    }
                    if scoped {
                        stack.push((ascii, verbose));
                    } else {
                        if start != prefix {
                            return Err(format!(
                                "global flags not at the start of the expression at position {}",
                                pattern[..start].chars().count()
                            ));
                        }
                        prefix = start + end + 3;
                    }
                    if flags.contains(['a', 'u']) {
                        ascii = flags.contains('a');
                    }
                    if on.contains('x') {
                        verbose = true;
                    }
                    if off.contains('x') {
                        verbose = false;
                    }
                    let mut others = on.replace(['a', 'u', 'x'], "");
                    let off = off.replace('x', "");
                    if !off.is_empty() {
                        others.push('-');
                        others.push_str(&off);
                    }
                    if scoped || !others.is_empty() {
                        translated.push_str("(?");
                        translated.push_str(&others);
                        translated.push(if scoped { ':' } else { ')' });
                    }
                    chars = rest[end + 2..].chars();
                } else {
                    stack.push((ascii, verbose));
                    translated.push(ch);
                }
            }
            ')' if !class => {
                (ascii, verbose) = stack.pop().unwrap_or_default();
                translated.push(ch);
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

#[test]
fn python_ascii_classes_restore_unicode_after_nested_scopes() {
    for pattern in [
        "(?x) (?i)^bot$",
        "(?x) # (?u) [ignored\n (?i)^bot$",
        "(?x)(?i) ^b(?-x:o)t$",
    ] {
        let re = compile(pattern, false).unwrap();
        assert!(re.is_match("BOT").unwrap());
        assert!(!re.is_match("boat").unwrap());
    }
    for invalid in [
        "^(?a)bot$",
        "b(?u)ot",
        "((?i)bot)",
        "(?x)b # ignored\n (?i)ot",
        " (?i)bot",
        "(?-x)bot",
        "(?x-x:bot)",
        "(?-a:bot)",
        "(?-u:bot)",
        "(?i-i:bot)",
        "(?x-:bot)",
    ] {
        assert!(compile(invalid, false).is_err());
    }
    assert!(
        compile(r"(?i)(?a)^\w+$", false)
            .unwrap()
            .is_match("BOT")
            .unwrap()
    );
    for pattern in [r"(?a)^\b\w+\b$", r"^(?a:\w+)$"] {
        let re = compile(pattern, false).unwrap();
        assert!(re.is_match("bot").unwrap());
        assert!(!re.is_match("é").unwrap());
    }
    let re = compile(r"^(?a:\d\s(?u:\w)\W)\w$", false).unwrap();
    assert!(re.is_match("1 ééé").unwrap());
    assert!(!re.is_match("١ ééé").unwrap());
    assert!(!re.is_match("1\u{a0}ééé").unwrap());
}
