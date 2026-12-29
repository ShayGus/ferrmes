//! Quoted grep PCRE operand spans for approval detectors (inert data, not commands).
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/grep_spans.py` (MIT, see `test-kit/HERMES-LICENSE`).

use crate::detection::parser_budget::BudgetResult;
use crate::detection::patterns::{
    GREP_OPTIONS_WITH_ARG, GREP_SHORT_OPTIONS_WITH_ARG, basename_posix,
    deobfuscate_shell_word_for_detection, iter_shell_command_word_spans,
    iter_top_level_shell_segments, splice,
};
use crate::detection::shell_tokens::shell_tokens_with_spans;

/// Structurally locate quoted `grep -P` operands -> `(spans, malformed)`.
pub(crate) fn quoted_grep_pattern_spans(
    command: &str,
) -> BudgetResult<(Vec<(usize, usize)>, bool)> {
    let mut spans = Vec::new();
    let mut offset = 0usize;

    for segment in iter_top_level_shell_segments(command) {
        let segment = segment?;
        let segment_at = command[offset..]
            .find(segment)
            .map_or(offset, |rel| offset + rel);
        offset = segment_at + segment.len();

        for word in iter_shell_command_word_spans(segment) {
            let (start, _, word) = word?;
            let deob = deobfuscate_shell_word_for_detection(word)?;
            let base = basename_posix(&deob).to_lowercase();
            if base != "grep" && base != "egrep" {
                continue;
            }
            let Some(tokens) = shell_tokens_with_spans(segment, start)? else {
                return Ok((Vec::new(), true));
            };
            let args = tokens.get(1..).unwrap_or_default();
            let mut pattern_indexes = Vec::new();
            let mut pcre = false;
            let mut explicit_patterns = false;
            let mut operand_index: Option<usize> = None;
            let mut i = 0usize;
            let mut options = true;

            while i < args.len() {
                let token = args[i].value.as_str();
                if options && token == "--" {
                    options = false;
                } else if options && token.starts_with("--") {
                    let (option, has_eq) = match token.split_once('=') {
                        Some((o, _)) => (o, true),
                        None => (token, false),
                    };
                    pcre = pcre || option == "--perl-regexp";
                    explicit_patterns =
                        explicit_patterns || option == "--regexp" || option == "--file";
                    let takes_next = GREP_OPTIONS_WITH_ARG.contains(&option) && !has_eq;
                    if takes_next && i + 1 >= args.len() {
                        return Ok((Vec::new(), true));
                    }
                    if option == "--regexp" {
                        pattern_indexes.push(if takes_next { i + 1 } else { i });
                    }
                    if takes_next {
                        i += 1;
                    }
                } else if options && token.starts_with('-') && token != "-" {
                    let chars: Vec<char> = token[1..].chars().collect();
                    for (j, &ch) in chars.iter().enumerate() {
                        pcre = pcre || ch == 'P';
                        explicit_patterns = explicit_patterns || ch == 'e' || ch == 'f';
                        if GREP_SHORT_OPTIONS_WITH_ARG.contains(&ch) {
                            let attached = j + 1 < chars.len();
                            if !attached && i + 1 >= args.len() {
                                return Ok((Vec::new(), true));
                            }
                            if ch == 'e' {
                                pattern_indexes.push(if attached { i } else { i + 1 });
                            }
                            if !attached {
                                i += 1;
                            }
                            break;
                        }
                    }
                } else if operand_index.is_none() {
                    operand_index = Some(i);
                }
                i += 1;
            }

            if !explicit_patterns {
                let Some(op_idx) = operand_index else {
                    return Ok((Vec::new(), pcre));
                };
                pattern_indexes.push(op_idx);
            }
            if pcre {
                for idx in pattern_indexes {
                    let tok = &args[idx];
                    if tok.inert_single_quoted {
                        spans.push((segment_at + tok.start, segment_at + tok.end));
                    }
                }
            }
        }
    }

    Ok((spans, false))
}

/// Blank quoted `grep -P` operand spans if well-formed; return `(command, malformed)`.
pub(crate) fn grep_safe_detection_variant(command: &str) -> BudgetResult<(String, bool)> {
    let (mut spans, malformed) = quoted_grep_pattern_spans(command)?;
    if malformed || spans.is_empty() {
        return Ok((command.to_owned(), malformed));
    }
    spans.sort_unstable();
    let mut edits = Vec::new();
    let mut last_end = 0usize;
    for (start, end) in spans {
        if start >= last_end {
            edits.push((start, end, " ".repeat(end - start)));
            last_end = end;
        }
    }
    let refs: Vec<(usize, usize, &str)> = edits
        .iter()
        .map(|(s, e, text)| (*s, *e, text.as_str()))
        .collect();
    Ok((splice(command, &refs), false))
}
