//! Rewrite bash/zsh ANSI-C quoting (`$'...'`) into plain single quotes for approval detection.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/ansi_c.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use ferrmes_redact::pattern::{Flags, Found};
use ferrmes_redact::python::is_space;

use crate::re::Re;

static ESCAPE_RE: LazyLock<Re> = LazyLock::new(|| {
    Re::with(
        r"\\(?:x([0-9A-Fa-f]{1,2})|([0-7]{1,3})|u([0-9A-Fa-f]{1,4})|U([0-9A-Fa-f]{1,8})|c(.)|(.))",
        Flags::DOT_ALL,
    )
});

fn decode_escape(caps: &Found<'_>) -> String {
    let whole = caps.get(0).map_or("", |m| m.as_str());
    if let Some(hex) = caps.get(1).or_else(|| caps.get(3)).or_else(|| caps.get(4)) {
        if let Ok(code) = u32::from_str_radix(hex.as_str(), 16)
            && code <= 0x0010_FFFF
            && !(0xD800..=0xDFFF).contains(&code)
            && let Some(ch) = char::from_u32(code)
        {
            return ch.to_string();
        }
        return whole.to_owned();
    }
    if let Some(oct) = caps.get(2)
        && let Ok(val) = u32::from_str_radix(oct.as_str(), 8)
    {
        return char::from(u8::try_from(val & 0xFF).unwrap_or(0)).to_string();
    }
    if let Some(ctrl) = caps.get(5)
        && let Some(ch) = ctrl.as_str().chars().next()
        && let Some(masked) = char::from_u32(u32::from(ch) & 0x1F)
    {
        return masked.to_string();
    }
    if let Some(named) = caps.get(6) {
        let mapped = match named.as_str() {
            "a" => Some('\x07'),
            "b" => Some('\x08'),
            "e" | "E" => Some('\x1b'),
            "f" => Some('\x0c'),
            "n" => Some('\n'),
            "r" => Some('\r'),
            "t" => Some('\t'),
            "v" => Some('\x0b'),
            "\\" => Some('\\'),
            "'" => Some('\''),
            "\"" => Some('"'),
            "?" => Some('?'),
            _ => None,
        };
        if let Some(ch) = mapped {
            return ch.to_string();
        }
    }
    whole.to_owned()
}

/// Byte offset just past the closing quote of `$'...'` starting at `start`; `None` if unterminated.
fn ansi_c_span_end(text: &str, start: usize) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut i = start + 2;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => {
                if i + 1 >= bytes.len() {
                    return None;
                }
                let next_char_len = text[i + 1..].chars().next().map_or(1, char::len_utf8);
                i += 1 + next_char_len;
            }
            b'\'' => return Some(i + 1),
            _ => {
                let ch_len = text[i..].chars().next().map_or(1, char::len_utf8);
                i += ch_len;
            }
        }
    }
    None
}

fn single_quoted(body: &str) -> String {
    let decoded = ESCAPE_RE.replace_all(body, decode_escape);
    let literal = decoded.split('\0').next().unwrap_or("");
    let mut out = String::with_capacity(literal.len() + 2);
    out.push('\'');
    for ch in literal.chars() {
        if ch == '\'' {
            out.push_str("'\"'\"'");
        } else {
            out.push(ch);
        }
    }
    out.push('\'');
    out
}

/// Whether the `#` at byte offset `index` starts a shell comment (must begin a word).
#[must_use]
pub(crate) fn is_shell_comment_start(command: &str, index: usize) -> bool {
    if !command[index..].starts_with('#') {
        return false;
    }
    if index == 0 {
        return true;
    }
    let Some(prev) = command[..index].chars().next_back() else {
        return true;
    };
    if !(is_space(prev) || matches!(prev, ';' | '&' | '|' | '(' | ')' | '<' | '>')) {
        return false;
    }
    let prev_start = index - prev.len_utf8();
    let backslashes = command[..prev_start]
        .bytes()
        .rev()
        .take_while(|&b| b == b'\\')
        .count();
    backslashes.is_multiple_of(2)
}

fn skip_continuations(command: &str, mut i: usize) -> usize {
    while command[i..].starts_with("\\\n") {
        i += 2;
    }
    i
}

#[derive(Clone, Copy)]
enum Context {
    Unquoted,
    DoubleQuote,
    DollarParen(usize),
    Backtick,
}

/// Return `command` with each shell-recognized `$'...'` span rewritten as `'decoded'`.
#[must_use]
pub fn expand_ansi_c_quotes(command: &str) -> String {
    if !command.contains('$') {
        return command.to_owned();
    }
    let mut out = String::with_capacity(command.len());
    let mut stack = vec![Context::Unquoted];
    let mut i = 0usize;
    let n = command.len();
    while i < n {
        i = step(command, i, &mut stack, &mut out);
    }
    out
}

fn step(command: &str, i: usize, stack: &mut Vec<Context>, out: &mut String) -> usize {
    if command[i..].starts_with("\\\n") {
        return i + 2;
    }
    let Some(ch) = command[i..].chars().next() else {
        return command.len();
    };
    let ch_len = ch.len_utf8();
    if ch == '\\' {
        let next_len = command[i + 1..].chars().next().map_or(0, char::len_utf8);
        let end = (i + 1 + next_len).min(command.len());
        out.push_str(&command[i..end]);
        return end;
    }

    let after = if ch == '$' {
        skip_continuations(command, i + 1)
    } else {
        i + ch_len
    };
    let following = command[after..].chars().next();

    if ch == '$' && following == Some('$') {
        out.push_str("$$");
        return after + 1;
    }

    if let Some(Context::DoubleQuote) = stack.last().copied() {
        if ch == '"' {
            stack.pop();
        } else if ch == '$' && following == Some('(') {
            stack.push(Context::DollarParen(0));
            out.push_str("$(");
            return after + 1;
        } else if ch == '`' {
            stack.push(Context::Backtick);
            out.push('`');
            return i + 1;
        }
        out.push(ch);
        return i + ch_len;
    }

    if ch == '$'
        && following == Some('\'')
        && after >= 1
        && let Some(end) = ansi_c_span_end(command, after - 1)
    {
        out.push_str(&single_quoted(&command[after + 1..end - 1]));
        return end;
    }
    if ch == '$' && following == Some('"') {
        return after;
    }
    if ch == '\'' {
        let end = command[i + 1..]
            .find('\'')
            .map_or(command.len(), |off| i + 1 + off + 1);
        out.push_str(&command[i..end]);
        return end;
    }
    if ch == '#' && is_shell_comment_start(command, i) {
        let end = command[i..].find('\n').map_or(command.len(), |off| i + off);
        out.push_str(&command[i..end]);
        return end;
    }

    if ch == '"' {
        stack.push(Context::DoubleQuote);
    } else {
        match stack.last_mut() {
            Some(Context::Backtick) if ch == '`' => {
                stack.pop();
            }
            Some(Context::DollarParen(_)) if ch == '(' => {
                if let Some(Context::DollarParen(depth)) = stack.last_mut() {
                    *depth += 1;
                }
            }
            Some(Context::DollarParen(depth)) if ch == ')' => {
                if *depth > 0 {
                    *depth -= 1;
                } else {
                    stack.pop();
                }
            }
            _ => {}
        }
    }
    out.push(ch);
    i + ch_len
}
