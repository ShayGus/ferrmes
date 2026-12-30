//! `approvals.deny` executable projections.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/deny_projection.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::cell::Cell;
use std::collections::HashSet;

use ferrmes_redact::python::is_space;

use crate::detection::DetectionEnv;
use crate::detection::ansi_c::expand_ansi_c_quotes;
use crate::detection::env_split::env_split_payload;
use crate::detection::fetch_exec::heredoc_scan_sources;
use crate::detection::parser_budget::{BudgetResult, ScanOptions, StepKind, Visit, scan_shell};
use crate::detection::patterns::{
    MAX_EVAL_NESTING, basename_posix, deobfuscate_shell_word_for_detection,
    iter_shell_command_word_spans, nested_payloads, normalize_command_for_detection,
    shell_command_segment, shell_segment_tokens,
};

const DENY_PROJECTION_WORK_PER_CHAR: usize = MAX_EVAL_NESTING + 1;

fn dequoted_escape(ch: char, quote: Option<char>) -> String {
    if ch == '\n' {
        return String::new();
    }
    if quote.is_none() || matches!(ch, '$' | '`' | '"' | '\\') {
        ch.to_string()
    } else {
        format!("\\{ch}")
    }
}

/// Executable projections for `approvals.deny`.
///
/// `capped` is set when a source was left unread, so that the caller refuses the command.
pub(crate) fn deny_projection_variants(
    command: &str,
    env: &DetectionEnv,
    capped: &Cell<bool>,
    visit: Visit<'_>,
) -> BudgetResult<()> {
    let mut roots: Vec<String> = Vec::new();
    for source in heredoc_scan_sources(command, true) {
        let expanded = expand_ansi_c_quotes(&source);
        if !roots.contains(&expanded) {
            roots.push(expanded);
        }
    }
    let mut pending: Vec<(String, usize)> = roots.iter().map(|s| (s.clone(), 0)).collect();
    let mut seen: HashSet<String> = HashSet::new();
    let mut work = DENY_PROJECTION_WORK_PER_CHAR * command.chars().count() + 1024;

    while let Some((source, eval_depth)) = pending.pop() {
        if !seen.insert(source.clone()) {
            continue;
        }
        if !roots.contains(&source) {
            let Some(left) = work.checked_sub(source.chars().count()) else {
                capped.set(true);
                return Ok(());
            };
            work = left;
        }
        for word in iter_shell_command_word_spans(&source) {
            let (start, end, spelled) = word?;
            let segment = shell_command_segment(&source, start)?;
            let executable = deobfuscate_shell_word_for_detection(spelled)?;
            let (tail, bare) = collapsed_tail(segment.get(end - start..).unwrap_or(""))?;
            let program = basename_posix(&executable);
            let names = [
                Some(executable.as_str()),
                Some(program).filter(|p| *p != executable),
            ];
            for name in names.into_iter().flatten() {
                let candidate = format!("{name}{tail}");
                visit(&candidate)?;
                visit(&format!("{name}{bare}"))?;
                visit(&normalize_command_for_detection(&candidate, env))?;
            }
            if program == "env"
                && let Some(tokens) = shell_segment_tokens(&segment, 0)
                && !tokens.is_empty()
                && let Some(payload) = env_split_payload(&tokens, 0, true, Some(capped))?
                && !payload.is_empty()
            {
                pending.push((payload, eval_depth));
            }
        }
        nested_payloads(&source, eval_depth, Some(capped), &mut |payload, depth| {
            pending.push((payload.to_owned(), depth));
            Ok(())
        })?;
    }
    Ok(())
}

/// The arguments with each unquoted gap as one space, as written and without their quotes. Quoted prose is data.
fn collapsed_tail(tail: &str) -> BudgetResult<(String, String)> {
    let mut parts = String::with_capacity(tail.len());
    let mut bare = String::with_capacity(tail.len());
    let mut after_gap = false;
    for step in scan_shell(tail, 0, None, ScanOptions::default()) {
        let step = step?;
        let text = &tail[step.start..step.end.unwrap_or(tail.len())];
        if step.bare_char(tail).is_some_and(is_space) {
            if !after_gap {
                parts.push(' ');
                bare.push(' ');
            }
            after_gap = true;
            continue;
        }
        after_gap = false;
        parts.push_str(text);
        match step.kind {
            StepKind::Quote => {}
            StepKind::Esc => bare.extend(
                text.chars()
                    .nth(1)
                    .map(|escaped| dequoted_escape(escaped, step.quote)),
            ),
            _ => bare.push_str(text),
        }
    }
    Ok((parts, bare))
}
