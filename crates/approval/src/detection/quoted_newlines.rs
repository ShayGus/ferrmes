//! Quote-aware newline masking for approval detection.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/quoted_newlines.py` (MIT, see `test-kit/HERMES-LICENSE`).

use crate::detection::parser_budget::{BudgetResult, ScanOptions, StepKind, scan_shell};

/// Replace raw newlines/CRs inside single or double quotes with a space, while preserving
/// executable command boundaries inside `$(...)` and backtick substitutions in double quotes.
pub(crate) fn mask_quoted_newlines(command: &str) -> BudgetResult<String> {
    if !command.contains('\n') && !command.contains('\r') {
        return Ok(command.to_owned());
    }
    mask_quoted_newlines_span(command, 0, command.len())
}

fn mask_quoted_newlines_span(command: &str, start: usize, end: usize) -> BudgetResult<String> {
    let mut out = String::with_capacity(end - start);
    let opts = ScanOptions {
        subst_double_quoted: true,
        comments: true,
        ..ScanOptions::default()
    };
    for step in scan_shell(command, start, Some(end), opts) {
        let step = step?;
        let j = step.end.unwrap_or(end);
        if step.kind == StepKind::Subst {
            let body_start = step.start
                + if command[step.start..].starts_with("$(") {
                    2
                } else {
                    1
                };
            let body_end = j.saturating_sub(1);
            out.push_str(&command[step.start..body_start]);
            if body_start <= body_end {
                out.push_str(&mask_quoted_newlines_span(command, body_start, body_end)?);
            }
            out.push_str(&command[body_end..j]);
        } else if step.quote.is_some()
            && step.kind == StepKind::Char
            && matches!(command.as_bytes()[step.start], b'\r' | b'\n')
        {
            out.push(' ');
        } else {
            out.push_str(&command[step.start..j]);
        }
    }
    Ok(out)
}
