//! Quoted command and option words as the shell passes them (`rm '-rf' X`, `git reset "--hard"`).
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/quoted_args.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::HashSet;
use std::sync::LazyLock;

use crate::detection::DetectionEnv;
use crate::detection::ansi_c::expand_ansi_c_quotes;
use crate::detection::parser_budget::{BudgetResult, ScanOptions, StepKind, scan_shell};
use crate::detection::patterns::{
    iter_shell_command_word_spans, mark_command_starts, normalize_command_for_detection,
};
use crate::detection::quoted_newlines::mask_quoted_newlines;
use crate::detection::shell_heredoc::heredoc_body_spans;
use crate::re::Re;

const RESERVED_WORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
    "in", "function", "select", "time", "coproc",
];

static ASSIGNMENT_RE: LazyLock<Re> = LazyLock::new(|| Re::new("[A-Za-z_][A-Za-z0-9_]*="));

fn is_word_break(ch: char) -> bool {
    matches!(
        ch,
        ' ' | '\t' | '\r' | '\n' | ';' | '&' | '|' | '(' | ')' | '<' | '>'
    )
}

fn is_literal_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric()
        || matches!(
            ch,
            '_' | '.' | '/' | ':' | '@' | '%' | '+' | '=' | ',' | '-'
        )
}

/// Tells whether the walker over command words finds a word at one of the offsets.
type IsCommandWord<'w> = &'w mut dyn FnMut(&[usize]) -> BudgetResult<bool>;

struct Word {
    keys: Vec<usize>,
    pieces: Vec<String>,
    quotes: Vec<usize>,
    plain: bool,
    value: String,
}

impl Word {
    fn new(start: usize) -> Self {
        Self {
            keys: vec![start],
            pieces: Vec::new(),
            quotes: Vec::new(),
            plain: true,
            value: String::new(),
        }
    }

    fn text(
        mut self,
        is_command_word: IsCommandWord<'_>,
        redirect_target: bool,
    ) -> BudgetResult<String> {
        if !self.quotes.is_empty() && self.plain && !redirect_target {
            let is_option = self.value.starts_with('-');
            let is_cmd = if is_option {
                false
            } else {
                is_command_word(&self.keys)?
                    && ASSIGNMENT_RE.match_at(&self.value, 0).is_none()
                    && !RESERVED_WORDS.contains(&self.value.as_str())
            };
            if is_option || is_cmd {
                for &idx in &self.quotes {
                    self.pieces[idx].clear();
                }
            }
        }
        Ok(self.pieces.concat())
    }
}

/// `script` with every `$((...))` blanked: its `<<` is a shift, not a heredoc. Each byte gives a space, because the
/// caller reads the original text at the offsets of the result.
fn blank_arithmetic(script: &str) -> BudgetResult<String> {
    let mut out = String::with_capacity(script.len());
    let opts = ScanOptions {
        subst_unquoted: true,
        subst_double_quoted: true,
        ..ScanOptions::default()
    };
    let mut cursor = 0usize;
    for step in scan_shell(script, 0, None, opts) {
        let step = step?;
        if step.kind == StepKind::Subst
            && let Some(j) = step.end
        {
            out.push_str(&script[cursor..step.start]);
            if script[step.start..].starts_with("$((") {
                out.push_str(&" ".repeat(j - step.start));
            } else {
                let body_start = step.start
                    + if script[step.start..].starts_with("$(") {
                        2
                    } else {
                        1
                    };
                let body_end = j.saturating_sub(1);
                out.push_str(&script[step.start..body_start]);
                if body_start <= body_end {
                    out.push_str(&blank_arithmetic(&script[body_start..body_end])?);
                }
                out.push_str(&script[body_end..j]);
            }
            cursor = j;
        }
    }
    out.push_str(&script[cursor..]);
    Ok(out)
}

fn rewrite(
    command: &str,
    is_command_word: IsCommandWord<'_>,
    start: usize,
    end: usize,
    out: &mut Vec<String>,
) -> BudgetResult<bool> {
    let script = &command[start..end];
    let bodies = if script.contains("<<") {
        let probe = if script.contains("$((") {
            blank_arithmetic(script)?
        } else {
            script.to_owned()
        };
        let Some(b) = heredoc_body_spans(&probe) else {
            return Ok(false);
        };
        b
    } else {
        Vec::new()
    };

    let mut cursor = start;
    let mut ranges: Vec<(usize, usize)> = bodies
        .into_iter()
        .map(|(a, b)| (start + a, start + b))
        .collect();
    ranges.push((end, end));

    for (body_start, body_end) in ranges {
        if !rewrite_words(command, is_command_word, cursor, body_start, out)? {
            return Ok(false);
        }
        let terminator_end = if body_end < end {
            command[body_end..end]
                .find('\n')
                .map_or(end, |off| body_end + off)
        } else {
            end
        };
        out.push(command[body_start..terminator_end].to_owned());
        cursor = terminator_end;
    }
    Ok(true)
}

fn rewrite_words(
    command: &str,
    is_command_word: IsCommandWord<'_>,
    start: usize,
    end: usize,
    out: &mut Vec<String>,
) -> BudgetResult<bool> {
    let mut word: Option<Word> = None;
    let mut redirect_target = false;
    let mut closed = true;
    let opts = ScanOptions {
        subst_unquoted: true,
        subst_double_quoted: true,
        comments: true,
        ..ScanOptions::default()
    };

    for step in scan_shell(command, start, Some(end), opts) {
        let step = step?;
        let i = step.start;
        let j = step.end.unwrap_or(end);
        let Some(ch) = command[i..j].chars().next() else {
            continue;
        };
        if step.kind == StepKind::Char && step.quote.is_none() && is_word_break(ch) {
            if let Some(w) = word.take() {
                out.push(w.text(is_command_word, redirect_target)?);
                redirect_target = false;
            }
            redirect_target = redirect_target || ch == '<' || ch == '>';
            out.push(ch.to_string());
            continue;
        }
        if step.kind == StepKind::Comment
            || (word.is_none() && step.kind == StepKind::Esc && command[i..j] == *"\\\n")
        {
            out.push(command[i..j].to_owned());
            continue;
        }
        if word.is_none() {
            let mut w = Word::new(i);
            if out.last().is_some_and(|s| s.starts_with("\\\n")) && i >= 2 {
                w.keys.push(i - 2);
            }
            word = Some(w);
        }
        let Some(w) = word.as_mut() else {
            continue;
        };
        if step.kind == StepKind::Quote {
            closed = step.quote.is_some();
            w.quotes.push(w.pieces.len());
            w.pieces.push(command[i..j].to_owned());
            continue;
        }
        if step.kind == StepKind::Subst {
            if command[i..].starts_with("$((") {
                w.pieces.push(command[i..j].to_owned());
                w.plain = false;
                continue;
            }
            let body = i + if command[i..].starts_with("$(") { 2 } else { 1 };
            w.pieces.push(command[i..body].to_owned());
            if !rewrite(
                command,
                is_command_word,
                body,
                j.saturating_sub(1),
                &mut w.pieces,
            )? {
                return Ok(false);
            }
            w.pieces.push(command[j.saturating_sub(1)..j].to_owned());
            w.plain = false;
            continue;
        }
        w.pieces.push(command[i..j].to_owned());
        let effective_ch = if step.kind == StepKind::Esc {
            command[i + 1..j].chars().next().unwrap_or(ch)
        } else {
            ch
        };
        if (step.quote.is_some() && (step.kind == StepKind::Esc || !is_literal_char(effective_ch)))
            || effective_ch == '$'
            || effective_ch == '`'
        {
            w.plain = false;
        }
        if w.value.chars().count() < 64 && !(step.kind == StepKind::Esc && effective_ch == '\n') {
            w.value.push(effective_ch);
        }
    }
    if let Some(w) = word {
        out.push(w.text(is_command_word, redirect_target)?);
    }
    Ok(closed)
}

/// Return `command` with quoted command and option words unquoted, normalized, and start-marked;
/// returns `""` when nothing unquotes or words cannot be separated safely.
pub(crate) fn unquoted_word_variant(command: &str, env: &DetectionEnv) -> BudgetResult<String> {
    if !command.contains('\'') && !command.contains('"') {
        return Ok(String::new());
    }
    let probe = if command.contains("$((") {
        blank_arithmetic(command)?
    } else {
        command.to_owned()
    };
    let Some(bodies) = heredoc_body_spans(&probe) else {
        return Ok(String::new());
    };
    let mut blanked = String::with_capacity(command.len());
    let mut end = 0;
    for (body_start, body_end) in bodies {
        blanked.push_str(&command[end..body_start]);
        blanked.extend(
            command[body_start..body_end]
                .chars()
                .map(|ch| if ch == '\n' { '\n' } else { ' ' }),
        );
        end = body_end;
    }
    blanked.push_str(&command[end..]);
    let scanned = mask_quoted_newlines(&expand_ansi_c_quotes(&blanked))?;
    let mut words: Option<HashSet<usize>> = None;
    let mut is_command_word = |keys: &[usize]| -> BudgetResult<bool> {
        let starts = match &mut words {
            Some(starts) => starts,
            None => words.insert(
                iter_shell_command_word_spans(&scanned)
                    .map(|word| word.map(|(start, _, _)| start))
                    .collect::<BudgetResult<_>>()?,
            ),
        };
        Ok(keys.iter().any(|key| starts.contains(key)))
    };

    let mut pieces = Vec::new();
    if !rewrite(
        &scanned,
        &mut is_command_word,
        0,
        scanned.len(),
        &mut pieces,
    )? {
        return Ok(String::new());
    }
    let unquoted = pieces.concat();
    if unquoted.len() == scanned.len() {
        return Ok(String::new());
    }
    let marked = mark_command_starts(&unquoted, " \n", &[])?;
    Ok(normalize_command_for_detection(&marked, env))
}
