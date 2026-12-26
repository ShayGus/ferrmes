//! Patterns supplied by profiles use the character classes, anchors and errors of Python `re`.

use super::{SPACE, WORD};
use std::fmt::Write as _;

fn escape(out: &mut String, escaped: char, class: bool, ascii: bool) -> Result<(), String> {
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
        'b' if !class => write!(out, r"(?:(?<={word})(?!{word})|(?<!{word})(?={word}))")
            .map_err(|e| e.to_string())?,
        'B' if !class => write!(out, r"(?:(?<={word})(?={word})|(?<!{word})(?!{word}))")
            .map_err(|e| e.to_string())?,
        'b' => out.push_str(r"\x08"),
        'Z' if !class => out.push_str(r"\z"),
        other => {
            out.push('\\');
            out.push(other);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Default)]
struct Mode {
    ascii: bool,
    verbose: bool,
    insensitive: bool,
}

impl Mode {
    fn fold_ascii(self) -> bool {
        self.ascii && self.insensitive
    }

    fn flags(&mut self, flags: &str, scoped: bool, out: &mut String) -> Result<(), String> {
        let (on, off) = flags.split_once('-').unwrap_or((flags, ""));
        if !scoped && flags.contains('-') {
            return Err("missing :".into());
        }
        if flags.ends_with('-') || off.contains('-') {
            return Err("missing flag".into());
        }
        if off.contains(['a', 'u']) {
            return Err("bad inline flags: cannot turn off flags 'a', 'u' and 'L'".into());
        }
        if on.chars().any(|flag| off.contains(flag)) {
            return Err("bad inline flags: flag turned on and off".into());
        }
        if on.contains('a') && on.contains('u') {
            return Err("bad inline flags: flags 'a', 'u' and 'L' are incompatible".into());
        }
        let unicode_fold = self.insensitive && !self.ascii;
        if on.contains(['a', 'u']) {
            self.ascii = on.contains('a');
        }
        self.verbose = on.contains('x') || (self.verbose && !off.contains('x'));
        self.insensitive = on.contains('i') || (self.insensitive && !off.contains('i'));
        let mut enable = on.replace(['a', 'u', 'x', 'i'], "");
        let mut disable = off.replace(['x', 'i'], "");
        if unicode_fold != (self.insensitive && !self.ascii) {
            if unicode_fold {
                disable.push('i');
            } else {
                enable.push('i');
            }
        }
        if !disable.is_empty() {
            enable.push('-');
            enable.push_str(&disable);
        }
        if scoped || !enable.is_empty() {
            out.push_str("(?");
            out.push_str(&enable);
            out.push(if scoped { ':' } else { ')' });
        }
        Ok(())
    }
}

fn hex_literal(kind: char, chars: &mut std::str::Chars<'_>) -> Option<char> {
    let n = match kind {
        'x' => 2,
        'u' => 4,
        'U' => 8,
        _ => return None,
    };
    let text = chars.as_str().get(..n)?;
    if !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let code = char::from_u32(u32::from_str_radix(text, 16).ok()?)?;
    *chars = chars.as_str()[n..].chars();
    Some(code)
}

fn letter(out: &mut String, c: char) {
    out.extend(['[', c.to_ascii_lowercase(), c.to_ascii_uppercase(), ']']);
}

const I_VARIANTS: &str = "iIİı";

fn fold_class(out: &mut String, start: usize, ascii: bool) {
    let class = &out[start..];
    let negated = class.starts_with("[^");
    let Ok(set) = regex::Regex::new(class) else {
        return;
    };
    let mut extra = String::new();
    if ascii {
        for lower in 'a'..='z' {
            let upper = lower.to_ascii_uppercase();
            let has_lower = set.is_match(lower.encode_utf8(&mut [0; 4])) != negated;
            let has_upper = set.is_match(upper.encode_utf8(&mut [0; 4])) != negated;
            if has_lower != has_upper {
                extra.push(if has_lower { upper } else { lower });
            }
        }
    } else if I_VARIANTS
        .chars()
        .any(|c| set.is_match(c.encode_utf8(&mut [0; 4])) != negated)
    {
        extra.push_str(I_VARIANTS);
    }
    let first = start + 1 + usize::from(negated);
    let offset = usize::from(out[first..].starts_with('-'));
    out.insert_str(first + offset, &extra);
}

fn translate_escape(
    translated: &mut String,
    chars: &mut std::str::Chars<'_>,
    class: bool,
    mode: Mode,
) -> Result<(), String> {
    if let Some(next) = chars.next() {
        if mode.insensitive
            && let Some(code) = hex_literal(next, chars)
        {
            if !class && !mode.ascii && I_VARIANTS.contains(code) {
                translated.push_str("[iIİı]");
            } else if !class && mode.ascii && code.is_ascii_alphabetic() {
                letter(translated, code);
            } else {
                write!(translated, r"\x{{{:x}}}", u32::from(code)).map_err(|e| e.to_string())?;
            }
        } else {
            escape(translated, next, class, mode.ascii)?;
        }
    } else {
        translated.push('\\');
    }
    Ok(())
}

fn skip_verbose(chars: &mut std::str::Chars<'_>, ch: char) {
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
}

// Python's \Z is strict; '$' also matches just before a final newline.
// Keep escapes and character classes intact when translating the anchors.
pub(crate) fn compile(pattern: &str, insensitive: bool) -> Result<fancy_regex::Regex, String> {
    let translated = translate(pattern, insensitive)?;
    fancy_regex::RegexBuilder::new(&translated)
        .case_insensitive(insensitive)
        .build()
        .map_err(|error| regex_error(pattern, &error))
}

fn translate(pattern: &str, insensitive: bool) -> Result<String, String> {
    let mut translated = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    let mut class = false;
    let mut mode = Mode {
        ascii: false,
        verbose: false,
        insensitive,
    };
    let mut class_start = 0;
    let mut global_charset = None;
    let mut prefix = 0;
    let mut stack = Vec::new();
    while let Some(ch) = chars.next() {
        let start = pattern.len() - chars.as_str().len() - ch.len_utf8();
        if mode.verbose && !class && matches!(ch, ' ' | '\t' | '\r' | '\n' | '\x0b' | '\x0c' | '#')
        {
            skip_verbose(&mut chars, ch);
            if start == prefix {
                prefix = pattern.len() - chars.as_str().len();
            }
            continue;
        }
        match ch {
            '\\' => {
                translate_escape(&mut translated, &mut chars, class, mode)?;
            }
            '(' if !class => {
                let rest = chars.as_str();
                if let Some(flags) = rest.strip_prefix('?')
                    && let Some(end) = flags.find([':', ')'])
                    && end > 0
                    && flags[..end].chars().all(|c| "aiumsx-".contains(c))
                {
                    let scoped = flags.as_bytes()[end] == b':';
                    if scoped {
                        stack.push(mode);
                    } else {
                        if start != prefix {
                            return Err(format!(
                                "global flags not at the start of the expression at position {}",
                                pattern[..start].chars().count()
                            ));
                        }
                        if let Some(charset) =
                            flags[..end].chars().find(|c| matches!(*c, 'a' | 'u'))
                            && global_charset
                                .replace(charset)
                                .is_some_and(|old| old != charset)
                        {
                            return Err("ASCII and UNICODE flags are incompatible".into());
                        }
                        prefix = start + end + 3;
                    }
                    mode.flags(&flags[..end], scoped, &mut translated)?;
                    chars = rest[end + 2..].chars();
                } else {
                    stack.push(mode);
                    translated.push(ch);
                    if mode.insensitive
                        && (rest.starts_with("?P<") || rest.starts_with("?P="))
                        && let Some(end) = rest.find(['>', ')'])
                    {
                        let len = end + usize::from(rest.starts_with("?P<"));
                        translated.push_str(&rest[..len]);
                        chars = rest[len..].chars();
                    }
                }
            }
            ')' if !class => {
                mode = stack.pop().unwrap_or_default();
                translated.push(ch);
            }
            '$' if !class => translated.push_str(r"(?:$|(?=\n\z))"),
            '[' if !class => {
                class_start = translated.len();
                class = true;
                translated.push(ch);
            }
            ']' if class && matches!(&translated[class_start..], "[" | "[^") => {
                translated.push_str(r"\]");
            }
            ']' if class => {
                class = false;
                translated.push(ch);
                if mode.insensitive {
                    fold_class(&mut translated, class_start, mode.ascii);
                }
            }
            c if !class && mode.insensitive && !mode.ascii && I_VARIANTS.contains(c) => {
                translated.push_str("[iIİı]");
            }
            c if !class && mode.fold_ascii() && c.is_ascii_alphabetic() => {
                letter(&mut translated, c);
            }
            _ => translated.push(ch),
        }
    }

    Ok(translated)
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
        if let Some(open) = brackets {
            if ch == ']' && i != open + 1 && !(i == open + 2 && previous == Some('^')) {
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
        "(?u)(?a)bot",
        "(?a)(?u)bot",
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

#[test]
fn python_ascii_ignorecase_keeps_unicode_literals_exact() {
    for (pattern, insensitive) in [
        ("(?a)^héllo$", true),
        ("(?ai)^héllo$", false),
        (r"^(?ai:\x68[é][a-z]lo)$", false),
        ("(?i)(?a)^héllo$", false),
    ] {
        let re = compile(pattern, insensitive).unwrap();
        assert!(re.is_match("HéLLO").unwrap(), "{pattern}");
        assert!(!re.is_match("HÉLLO").unwrap(), "{pattern}");
    }
    let re = compile(r"^(?ai:[^k](?u:é)(?-i:s)\w)é$", true).unwrap();
    assert!(re.is_match("\u{212a}ÉsKÉ").unwrap());
    for text in ["KÉsKÉ", "\u{212a}ÉSKÉ", "\u{212a}És\u{212a}É"] {
        assert!(!re.is_match(text).unwrap());
    }
}

#[test]
fn python_leading_close_bracket_is_a_class_member() {
    for flags in ["(?ai)", "(?i)", "(?a)"] {
        for (class, positive) in [("[]a]", true), ("[^]a]", false)] {
            let re = compile(&format!("{flags}^{class}$"), true).unwrap();
            for input in ["]", "a", "A"] {
                assert_eq!(re.is_match(input).unwrap(), positive);
            }
            assert_ne!(re.is_match("b").unwrap(), positive);
        }
    }
    for invalid in ["[]", "[^]"] {
        assert_eq!(
            compile(invalid, false).unwrap_err(),
            "unterminated character set at position 0"
        );
    }
}

#[test]
fn python_ignorecase_matches_dotted_and_dotless_i() {
    assert!(
        compile("^istanbul$", true)
            .unwrap()
            .is_match("İstanbul")
            .unwrap()
    );
    for pattern in [
        r"i",
        "I",
        "İ",
        "ı",
        r"\x49",
        r"\u0130",
        "[A-Z]",
        "[h-j]",
        "[ı]",
        r"[\u0130]",
        "(?P<id>i)",
    ] {
        let re = compile(&format!("(?i)^{pattern}$"), false).unwrap();
        for input in ["i", "I", "İ", "ı"] {
            assert!(re.is_match(input).unwrap(), "{pattern} {input}");
        }
    }
    for pattern in [
        "(?i)^[^a-z]$",
        "(?i)^(?a:i)$",
        "(?i)^(?-i:i)$",
        "(?ai)^[A-Z]$",
    ] {
        let re = compile(pattern, false).unwrap();
        for input in ["İ", "ı"] {
            assert!(!re.is_match(input).unwrap(), "{pattern} {input}");
        }
    }
}
