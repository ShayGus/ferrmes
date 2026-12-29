//! GNU `env -S` / `--split-string` projection for approval detectors.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/env_split.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::cell::Cell;
use std::sync::LazyLock;

use crate::detection::parser_budget::{BudgetResult, charge};
use crate::detection::wrappers::short_bundle;
use crate::fnmatch::shlex_join;
use crate::re::Re;

static ENV_SPLIT_EXPANSION_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"\$\{[A-Za-z_][A-Za-z0-9_]*\}"));

static ENV_SPLIT_ASSIGNMENT_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"[A-Za-z_][A-Za-z0-9_]*="));

/// `\0N\0` is the Nth expansion, and `\0Q\0` a quote that opened here.
static ENV_SPLIT_MARKER_RE: LazyLock<Re> = LazyLock::new(|| Re::new("\0(\\d+|Q)\0"));

const ENV_OPTIONS_WITH_ARG: &[&str] = &[
    "-a",
    "--argv0",
    "-C",
    "--chdir",
    "-S",
    "--split-string",
    "-u",
    "--unset",
];

/// Project GNU `env -S` literal argv, not POSIX shell words.
#[must_use]
pub fn split_env_string(payload: &str) -> Option<Vec<String>> {
    let chars: Vec<char> = payload.chars().collect();
    let mut args = Vec::new();
    let mut word = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    let mut index = 0usize;

    while index < chars.len() {
        let ch = chars[index];
        index += 1;
        if ch == '\\' {
            if index == chars.len() {
                return None;
            }
            let escaped = chars[index];
            if quote == Some('\'') && escaped != '\'' && escaped != '\\' {
                word.push(ch);
                started = true;
                continue;
            }
            index += 1;
            if escaped == 'c' {
                if quote.is_some() {
                    return None;
                }
                break;
            }
            if escaped == '_' && quote.is_none() {
                if started {
                    args.push(std::mem::take(&mut word));
                }
                started = false;
                continue;
            }
            let mapped = match escaped {
                '_' => ' ',
                'f' => '\x0c',
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                'v' => '\x0b',
                '#' => '#',
                '$' => '$',
                '"' => '"',
                '\'' => '\'',
                '\\' => '\\',
                _ => return None,
            };
            word.push(mapped);
            started = true;
            continue;
        }
        if (ch == '\'' || ch == '"') && (quote.is_none() || quote == Some(ch)) {
            quote = if quote.is_none() { Some(ch) } else { None };
            started = true;
            continue;
        }
        if quote.is_none() && matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c') {
            if started {
                args.push(std::mem::take(&mut word));
            }
            started = false;
            continue;
        }
        if quote.is_none() && ch == '#' && !started {
            break;
        }
        if ch == '$' && quote != Some('\'') {
            return None;
        }
        word.push(ch);
        started = true;
    }
    if quote.is_some() {
        return None;
    }
    if started {
        args.push(word);
    }
    Some(args)
}

fn executable_field(args: &mut [String]) -> usize {
    let mut first = 0usize;
    while first < args.len() {
        if ENV_SPLIT_ASSIGNMENT_RE.match_at(&args[first], 0).is_some() {
            first += 1;
            continue;
        }
        let mut has_marker = false;
        let mut has_quote = false;
        let literal = ENV_SPLIT_MARKER_RE.replace_all(&args[first], |marker| {
            has_marker = true;
            has_quote |= marker.get(1).is_some_and(|kind| kind.as_str() == "Q");
            String::new()
        });
        if !has_marker {
            break;
        }
        if !literal.is_empty() {
            args[first] = literal;
            break;
        }
        if has_quote {
            break;
        }
        first += 1;
    }
    first
}

/// Split an `env -S` string holding `${NAME}` expansions as an argv (for `approvals.deny`).
pub(crate) fn split_env_string_unresolved(payload: &str) -> BudgetResult<Option<Vec<String>>> {
    charge(payload.chars().count())?;
    let mut out = String::with_capacity(payload.len());
    let mut names: Vec<String> = Vec::new();
    let mut quote: Option<char> = None;
    let mut index = 0usize;
    let mut word_start = true;

    while index < payload.len() {
        let Some(ch) = payload[index..].chars().next() else {
            break;
        };
        if quote.is_none() && ((ch == '#' && word_start) || payload[index..].starts_with("\\c")) {
            if ch == '\\' {
                out.push_str(&payload[index..(index + 2).min(payload.len())]);
            } else {
                out.push(ch);
            }
            break;
        }
        if ch == '\\' {
            let next_len = payload[index + 1..]
                .chars()
                .next()
                .map_or(0, char::len_utf8);
            let end = (index + 1 + next_len).min(payload.len());
            out.push_str(&payload[index..end]);
            word_start = quote.is_none() && payload[index..].starts_with("\\_");
            index = end;
            continue;
        }
        word_start = quote.is_none() && matches!(ch, ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c');
        if (ch == '\'' || ch == '"') && (quote.is_none() || quote == Some(ch)) {
            if quote.is_none() {
                out.push(ch);
                out.push_str("\0Q\0");
                quote = Some(ch);
                index += 1;
                continue;
            }
            quote = None;
        } else if ch == '$' && quote != Some('\'') {
            let Some(m) = ENV_SPLIT_EXPANSION_RE.match_at(payload, index) else {
                return Ok(None);
            };
            out.push('\0');
            out.push_str(&names.len().to_string());
            out.push('\0');
            let place = m.place(0);
            index = place.end;
            names.push(payload[place].to_owned());
            continue;
        }
        out.push(ch);
        index += ch.len_utf8();
    }

    charge(out.chars().count())?;
    let Some(mut args) = split_env_string(&out) else {
        return Ok(None);
    };
    let first = executable_field(&mut args);
    let expanded = args[first..]
        .iter()
        .map(|arg| {
            ENV_SPLIT_MARKER_RE.replace_all(arg, |marker| {
                marker
                    .get(1)
                    .and_then(|number| number.as_str().parse::<usize>().ok())
                    .and_then(|number| names.get(number))
                    .cloned()
                    .unwrap_or_default()
            })
        })
        .collect();
    Ok(Some(expanded))
}

/// The argv an `env -S` / `--split-string` string runs, joined with literal separators protected.
pub(crate) fn env_split_payload(
    tokens: &[String],
    depth: usize,
    unresolved: bool,
    capped: Option<&Cell<bool>>,
) -> BudgetResult<Option<String>> {
    let mut index = 1usize;
    while index < tokens.len() {
        let token = &tokens[index];
        if token == "--" || !token.starts_with('-') {
            return Ok(None);
        }
        let attached: Option<String>;
        if let Some((opt, val)) = token.split_once('=') {
            if opt == "--split-string" {
                attached = Some(val.to_owned());
            } else if token.starts_with("--") {
                index += 1;
                continue;
            } else {
                let (_, owner, rest) = short_bundle("env", token);
                if owner.as_deref() != Some("-S") {
                    index += if owner.is_some() && rest.is_empty() {
                        2
                    } else {
                        1
                    };
                    continue;
                }
                attached = if rest.is_empty() {
                    None
                } else {
                    Some(rest.to_owned())
                };
            }
        } else if token.starts_with("--") {
            if token == "--split-string" {
                attached = None;
            } else {
                index += if ENV_OPTIONS_WITH_ARG.contains(&token.as_str()) {
                    2
                } else {
                    1
                };
                continue;
            }
        } else {
            let (_, owner, rest) = short_bundle("env", token);
            if owner.as_deref() != Some("-S") {
                index += if owner.is_some() && rest.is_empty() {
                    2
                } else {
                    1
                };
                continue;
            }
            attached = if rest.is_empty() {
                None
            } else {
                Some(rest.to_owned())
            };
        }

        if attached.is_none() {
            index += 1;
        }
        let payload = attached
            .as_deref()
            .unwrap_or_else(|| tokens.get(index).map_or("", String::as_str));
        let mut args = split_env_string(payload);
        if args.is_none() && unresolved {
            args = split_env_string_unresolved(payload)?;
        }
        let Some(mut args) = args else {
            return Ok(None);
        };
        if index < tokens.len() {
            args.extend_from_slice(&tokens[index + 1..]);
        }
        if args.first().is_some_and(|a| a.starts_with('-')) {
            if depth < 8 {
                let mut nested_tokens = Vec::with_capacity(args.len() + 1);
                nested_tokens.push("env".to_owned());
                nested_tokens.extend(args.iter().cloned());
                if let Some(nested) =
                    env_split_payload(&nested_tokens, depth + 1, unresolved, capped)?
                {
                    return Ok(Some(nested));
                }
            } else if let Some(capped) = capped {
                capped.set(true);
                return Ok(None);
            }
        }
        return Ok(Some(shlex_join(&args)));
    }
    Ok(None)
}
