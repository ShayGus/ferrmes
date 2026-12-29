//! Span-keeping shell word lexer for quoted grep operand handling.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/shell_tokens.py` (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_redact::python::is_space;

use crate::detection::parser_budget::{BudgetResult, ScanOptions, StepKind, scan_shell};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TokenSpan {
    pub value: String,
    pub start: usize,
    pub end: usize,
    pub inert_single_quoted: bool,
}

fn backtick_end_from(segment: &str, i: usize) -> Option<usize> {
    let mut search_from = i + 1;
    while let Some(off) = segment[search_from..].find('`') {
        let pos = search_from + off;
        if pos > 0 && segment.as_bytes()[pos - 1] == b'\\' {
            search_from = pos + 1;
            continue;
        }
        return Some(pos);
    }
    None
}

/// Lex shell words starting at `start` as `(value, start, end, inert_single_quoted)` or `None` on
/// malformed quoting.
pub(crate) fn shell_tokens_with_spans(
    segment: &str,
    start: usize,
) -> BudgetResult<Option<Vec<TokenSpan>>> {
    let mut tokens = Vec::new();
    let mut value = String::new();
    let mut token_start: Option<usize> = None;
    let mut quote: Option<char> = None;
    let mut depth = 0usize;
    let mut in_backtick = false;

    let flush = |tokens: &mut Vec<TokenSpan>, value: &mut String, tstart: usize, tend: usize| {
        let raw = &segment[tstart..tend];
        let inert = (raw.starts_with('\'') && raw.ends_with('\''))
            || (raw.contains("='") && raw.ends_with('\''));
        tokens.push(TokenSpan {
            value: std::mem::take(value),
            start: tstart,
            end: tend,
            inert_single_quoted: inert,
        });
    };

    let mut end_at = segment.len();
    for step in scan_shell(segment, start, None, ScanOptions::default()) {
        let step = step?;
        let i = step.start;
        let Some(ch) = segment[i..].chars().next() else {
            break;
        };
        if step.kind == StepKind::Char && quote.is_none() {
            if is_space(ch) && ch != '\n' {
                if let Some(ts) = token_start.take() {
                    flush(&mut tokens, &mut value, ts, i);
                }
                continue;
            }
            if segment[i..].starts_with("$(") {
                depth += 1;
            } else if ch == '`' {
                if in_backtick {
                    in_backtick = false;
                } else if depth == 0 && backtick_end_from(segment, i).is_none() {
                    end_at = i;
                    break;
                } else {
                    in_backtick = true;
                }
            } else if ch == ')' {
                if depth == 0 {
                    end_at = i;
                    break;
                }
                depth -= 1;
            } else if matches!(ch, ';' | '|' | '&' | '\n') {
                end_at = i;
                break;
            }
        }
        if token_start.is_none() {
            token_start = Some(i);
        }
        match step.kind {
            StepKind::Quote => {
                quote = if quote.is_some() { None } else { Some(ch) };
            }
            StepKind::Esc => {
                if let Some(esc) = segment[i + 1..].chars().next() {
                    value.push(esc);
                }
            }
            _ => {
                if ch == '\\' && quote.is_none() {
                    return Ok(None);
                }
                value.push(ch);
            }
        }
    }

    if quote.is_some() {
        return Ok(None);
    }
    if let Some(ts) = token_start {
        flush(&mut tokens, &mut value, ts, end_at);
    }
    Ok(Some(tokens))
}
