//! Work bounds for shell scanners and the budgeted quote/escape lexer.
//!
//! Ported from Hermes Agent v1.0.8 `approval/detection/parser_budget.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::{LazyLock, Mutex, PoisonError};

use indexmap::IndexMap;
use sha2::{Digest, Sha256};

use crate::detection::ansi_c::is_shell_comment_start;
use crate::re::Re;

pub const MAX_SCAN_UNITS: i64 = 4_000_000;
pub const SCAN_UNITS_PER_CHAR: i64 = 16;
const MAX_RECORDED_SCANS: usize = 256;

/// How deep command substitutions may nest in a walk over command starts. Hermes stops where Python does, at 1000
/// calls less the ones of the agent itself, and then refuses the command.
pub(crate) const MAX_NESTED_WALKS: usize = 950;

/// Why a walk over a command stops before its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Halt {
    /// One detection call spent more than its scanner step budget.
    Budget,
    /// The substitutions nest deeper than [`MAX_NESTED_WALKS`].
    Nesting,
    /// [`first`] has its answer. Only that function returns or reads this one.
    Answered,
}

pub(crate) type BudgetResult<T> = Result<T, Halt>;

/// Gets each text that a walk finds, in the order of Hermes. The walk does its next step only after this returns, as
/// a generator of Python does, so a caller that has its answer spends nothing on the rest.
pub(crate) type Visit<'v> = &'v mut dyn FnMut(&str) -> BudgetResult<()>;

/// The first answer that `check` has for a text of `walk`.
pub(crate) fn first<T>(
    walk: impl FnOnce(Visit<'_>) -> BudgetResult<()>,
    mut check: impl FnMut(&str) -> BudgetResult<Option<T>>,
) -> BudgetResult<Option<T>> {
    let mut answer = None;
    let walked = walk(&mut |text| {
        answer = check(text)?;
        if answer.is_some() {
            Err(Halt::Answered)
        } else {
            Ok(())
        }
    });
    match walked {
        Ok(()) | Err(Halt::Answered) => Ok(answer),
        Err(halt) => Err(halt),
    }
}

/// Which substitution closer a remembered scan looked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Closer {
    DollarParen,
    Backtick,
}

struct BudgetState {
    remaining: i64,
    /// A pattern had no result, see [`give_up`].
    gave_up: bool,
    /// Every text a closer was looked up in, by value. A buffer address would not do: a detection
    /// call drops many temporary texts, and a later text at a reused address would get their offsets.
    texts: HashMap<Rc<str>, usize>,
    /// The text of the previous lookup: comparing with it is far cheaper than hashing a long command
    /// again for each of its substitutions.
    last_text: Option<(Rc<str>, usize)>,
    closers: HashMap<(Closer, usize, usize), Option<usize>>,
    words: HashMap<String, String>,
}

impl BudgetState {
    fn new(limit: i64) -> Self {
        Self {
            remaining: limit,
            gave_up: false,
            texts: HashMap::new(),
            last_text: None,
            closers: HashMap::new(),
            words: HashMap::new(),
        }
    }

    fn text_id(&mut self, text: &str) -> usize {
        if let Some((last, id)) = &self.last_text
            && **last == *text
        {
            return *id;
        }
        let (stored, id) = if let Some((stored, &id)) = self.texts.get_key_value(text) {
            (Rc::clone(stored), id)
        } else {
            let stored: Rc<str> = Rc::from(text);
            let id = self.texts.len();
            self.texts.insert(Rc::clone(&stored), id);
            (stored, id)
        };
        self.last_text = Some((stored, id));
        id
    }

    fn spend(&mut self, units: i64) -> BudgetResult<()> {
        self.remaining -= units;
        if self.remaining < 0 {
            Err(Halt::Budget)
        } else {
            Ok(())
        }
    }
}

thread_local! {
    static ACTIVE_BUDGET: RefCell<Option<BudgetState>> = const { RefCell::new(None) };
}

/// Run `f` under a fresh scanner work budget for `command`; nested calls share the active budget.
pub(crate) fn with_parser_budget<T>(
    command: &str,
    f: impl FnOnce() -> BudgetResult<T>,
) -> BudgetResult<T> {
    let already_active = ACTIVE_BUDGET.with(|slot| slot.borrow().is_some());
    if already_active {
        return f();
    }
    let char_count = i64::try_from(command.chars().count()).unwrap_or(i64::MAX / 32);
    let limit = MAX_SCAN_UNITS.saturating_add(SCAN_UNITS_PER_CHAR.saturating_mul(char_count));
    ACTIVE_BUDGET.with(|slot| {
        *slot.borrow_mut() = Some(BudgetState::new(limit));
    });
    let _reset = ResetOnDrop;
    let result = f()?;
    let gave_up = ACTIVE_BUDGET.with(|slot| slot.borrow().as_ref().is_some_and(|b| b.gave_up));
    if gave_up {
        Err(Halt::Budget)
    } else {
        Ok(result)
    }
}

/// Lets the active detection call end as one that spent its budget.
pub(crate) fn give_up() {
    ACTIVE_BUDGET.with(|slot| {
        if let Some(budget) = slot.borrow_mut().as_mut() {
            budget.gave_up = true;
        }
    });
}

/// Ends the budget of a detection call on every way out of it.
struct ResetOnDrop;

impl Drop for ResetOnDrop {
    fn drop(&mut self) {
        ACTIVE_BUDGET.with(|slot| {
            *slot.borrow_mut() = None;
        });
    }
}

/// Spend `units` from the active budget (no-op when no budget is active).
pub(crate) fn charge(units: usize) -> BudgetResult<()> {
    let units = i64::try_from(units).unwrap_or(i64::MAX);
    ACTIVE_BUDGET.with(|slot| {
        if let Some(budget) = slot.borrow_mut().as_mut() {
            budget.spend(units)?;
        }
        Ok(())
    })
}

pub(crate) fn memo_deobfuscate(
    word: &str,
    compute: impl FnOnce(&str) -> BudgetResult<String>,
) -> BudgetResult<String> {
    let cached = ACTIVE_BUDGET.with(|slot| {
        let mut guard = slot.borrow_mut();
        if let Some(budget) = guard.as_mut()
            && let Some(existing) = budget.words.get(word).cloned()
        {
            budget.spend(1)?;
            return Ok(Some(existing));
        }
        Ok(None)
    })?;
    if let Some(hit) = cached {
        return Ok(hit);
    }
    let value = compute(word)?;
    ACTIVE_BUDGET.with(|slot| {
        if let Some(budget) = slot.borrow_mut().as_mut() {
            budget.words.insert(word.to_owned(), value.clone());
            budget.spend(1)?;
        }
        Ok(())
    })?;
    Ok(value)
}

static SCANS: LazyLock<Mutex<IndexMap<[u8; 32], bool>>> =
    LazyLock::new(|| Mutex::new(IndexMap::new()));

fn scan_key(command: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(command.as_bytes());
    hasher.finalize().into()
}

pub(crate) fn record_scan(command: &str, complete: bool) {
    let key = scan_key(command);
    let mut scans = SCANS.lock().unwrap_or_else(PoisonError::into_inner);
    scans.shift_remove(&key);
    scans.insert(key, complete);
    while scans.len() > MAX_RECORDED_SCANS {
        scans.shift_remove_index(0);
    }
}

#[must_use]
pub(crate) fn recorded_scan(command: &str) -> Option<bool> {
    let key = scan_key(command);
    let scans = SCANS.lock().unwrap_or_else(PoisonError::into_inner);
    scans.get(&key).copied()
}

static HEREDOC_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r#"<<(-?)[ \t]*((?:'[^'\n]*'|"[^"\n]*"|\\.|[^\s;&|<>()'"\\])+)"#));

fn quoted_heredoc_body_spans(
    command: &str,
    mut newline: usize,
    pending: &[(String, bool, bool)],
) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    for (delimiter, strip_tabs, quoted) in pending {
        let body_start = (newline + 1).min(command.len());
        let mut line = String::new();
        while newline < command.len() {
            let start = newline + 1;
            let end = command[start..]
                .find('\n')
                .map_or(command.len(), |off| start + off);
            line.push_str(&command[start..end]);
            newline = end;
            if !*quoted && end < command.len() {
                let trailing_bs = line.bytes().rev().take_while(|&b| b == b'\\').count();
                if trailing_bs % 2 == 1 {
                    line.pop();
                    continue;
                }
            }
            let candidate = if *strip_tabs {
                line.trim_start_matches('\t')
            } else {
                line.as_str()
            };
            if candidate == delimiter {
                break;
            }
            line.clear();
        }
        if *quoted {
            spans.push((body_start, newline));
        }
        if newline == command.len() {
            break;
        }
    }
    spans
}

struct DepthFrame {
    quote: Option<char>,
    unquoted_parens: usize,
    is_arith: bool,
}

/// Deepest `$(` nesting under shell quoting of the raw command.
#[must_use]
#[expect(
    clippy::too_many_lines,
    reason = "direct 1-for-1 port of Hermes _substitution_depth lexer"
)]
pub fn substitution_depth(command: &str) -> usize {
    let mut frames = vec![DepthFrame {
        quote: None,
        unquoted_parens: 0,
        is_arith: false,
    }];
    let mut heredocs: Vec<(String, bool, bool)> = Vec::new();
    let mut skip_spans: Vec<(usize, usize)> = Vec::new();
    let mut skip_idx = 0usize;
    let mut deepest = 0usize;
    let mut i = 0usize;
    let n = command.len();

    while i < n {
        if skip_idx < skip_spans.len() && i == skip_spans[skip_idx].0 {
            i = skip_spans[skip_idx].1;
            skip_idx += 1;
            continue;
        }
        let Some(ch) = command[i..].chars().next() else {
            break;
        };
        let ch_len = ch.len_utf8();
        let frame_quote = frames.last().and_then(|f| f.quote);
        let frame_is_arith = frames.last().is_some_and(|f| f.is_arith);

        let prev_is_close_paren = i > 0 && command.as_bytes()[i - 1] == b')';
        if ch == '#'
            && frame_quote.is_none()
            && !prev_is_close_paren
            && is_shell_comment_start(command, i)
        {
            match command[i..].find('\n') {
                Some(off) => i += off,
                None => break,
            }
            continue;
        }
        if command[i..].starts_with("<<<") {
            i += 3;
            continue;
        }
        if ch == '<'
            && frame_quote.is_none()
            && !frame_is_arith
            && let Some(m) = HEREDOC_RE.match_at(command, i)
        {
            let word = m.get(2).map_or("", |g| g.as_str());
            let quoted = word.contains('\'') || word.contains('"') || word.contains('\\');
            let mut delimiter = String::with_capacity(word.len());
            let mut chars = word.chars();
            while let Some(c) = chars.next() {
                let kept = if c == '\\' { chars.next() } else { Some(c) };
                delimiter.extend(kept.filter(|&k| k != '\'' && k != '"'));
            }
            let strip_tabs = m.get(1).is_some_and(|g| !g.as_str().is_empty());
            heredocs.push((delimiter, strip_tabs, quoted));
            i = m.place(0).end;
            continue;
        }
        if ch == '\n' && frame_quote.is_none() && !heredocs.is_empty() {
            let new_spans = quoted_heredoc_body_spans(command, i, &heredocs);
            skip_spans.extend(new_spans);
            heredocs.clear();
        }
        if ch == '\'' && frame_quote.is_none() {
            let end = command[i + 1..].find('\'').map_or(n, |off| i + 1 + off);
            let nested = (frames.len() - 1) + substitution_depth(&command[i + 1..end]);
            deepest = deepest.max(nested);
            i = if end < n { end + 1 } else { n };
            continue;
        }
        if ch == '\\' {
            let next_len = command[i + 1..].chars().next().map_or(0, char::len_utf8);
            i = (i + 1 + next_len).min(n);
            continue;
        }
        if ch == '$' && command[i + 1..].starts_with('(') {
            let is_arith = command[i + 1..].starts_with("((");
            frames.push(DepthFrame {
                quote: None,
                unquoted_parens: 0,
                is_arith,
            });
            deepest = deepest.max(frames.len() - 1);
            i += 2;
            continue;
        }
        if let Some(frame) = frames.last_mut() {
            if frame.quote == Some('"') {
                if ch == '"' {
                    frame.quote = None;
                }
            } else if ch == '"' {
                frame.quote = Some('"');
            } else if ch == '(' {
                frame.unquoted_parens += 1;
            } else if ch == ')' {
                if frame.unquoted_parens > 0 {
                    frame.unquoted_parens -= 1;
                } else if frames.len() > 1 {
                    frames.pop();
                }
            }
        }
        i += ch_len;
    }
    deepest
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StepKind {
    Char,
    Esc,
    Quote,
    Subst,
    Comment,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShellStep {
    pub kind: StepKind,
    pub start: usize,
    pub end: Option<usize>,
    pub quote: Option<char>,
}

#[derive(Clone, Copy, Debug, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors Hermes _scan_shell keyword flags 1-for-1"
)]
pub(crate) struct ScanOptions {
    pub subst_unquoted: bool,
    pub subst_double_quoted: bool,
    pub brace: bool,
    pub stop_unterminated: bool,
    pub naive_backtick: bool,
    pub comments: bool,
}

impl ShellStep {
    /// The character of a step that is outside of quotes and starts no escape, quote, substitution or comment.
    pub(crate) fn bare_char(self, text: &str) -> Option<char> {
        if self.kind == StepKind::Char && self.quote.is_none() {
            text[self.start..].chars().next()
        } else {
            None
        }
    }
}

/// The single quote/escape state machine behind every detection scanner.
///
/// Each step is read, and its unit spent, only when the caller asks for it: a caller that stops at
/// the end of a word pays for that word, not for the rest of the script.
pub(crate) struct ShellScan<'a> {
    text: &'a str,
    pos: usize,
    end: usize,
    quote: Option<char>,
    opts: ScanOptions,
}

pub(crate) fn scan_shell(
    text: &str,
    start: usize,
    end: Option<usize>,
    opts: ScanOptions,
) -> ShellScan<'_> {
    ShellScan {
        text,
        pos: start,
        end: end.unwrap_or(text.len()).min(text.len()),
        quote: None,
        opts,
    }
}

impl ShellScan<'_> {
    fn substitution_end(&self, start: usize, opener: char) -> BudgetResult<Option<usize>> {
        let rest = &self.text[start..];
        if opener == '`' {
            if self.opts.naive_backtick {
                return Ok(rest[1..].find('`').map(|off| start + off + 2));
            }
            return scan_backtick_end(self.text, start);
        }
        if rest.starts_with("$(") {
            return scan_dollar_paren_end(self.text, start);
        }
        Ok(rest[2..].find('}').map(|off| start + off + 3))
    }

    fn step(&mut self, ch: char) -> BudgetResult<ShellStep> {
        charge(1)?;
        let (text, i, n, quote, opts) = (self.text, self.pos, self.end, self.quote, self.opts);
        let mut kind = StepKind::Char;
        let mut end = Some(i + ch.len_utf8());
        if opts.comments && quote.is_none() && is_shell_comment_start(text, i) {
            kind = StepKind::Comment;
            end = Some(text[i..n].find('\n').map_or(n, |off| i + off));
        } else if quote != Some('\'') && ch == '\\' && i + 1 < n {
            kind = StepKind::Esc;
            let escaped = text[i + 1..].chars().next().map_or(0, char::len_utf8);
            end = Some(i + 1 + escaped);
        } else if quote == Some(ch) || (quote.is_none() && matches!(ch, '\'' | '"')) {
            kind = StepKind::Quote;
        } else if match quote {
            None => opts.subst_unquoted,
            Some(open) => open != '\'' && opts.subst_double_quoted,
        } && (ch == '`'
            || text[i..].starts_with("$(")
            || (opts.brace && quote.is_none() && text[i..].starts_with("${")))
        {
            let close = self.substitution_end(i, ch)?;
            if close.is_some() || opts.stop_unterminated {
                kind = StepKind::Subst;
                end = close;
            }
        }
        if kind == StepKind::Quote {
            self.quote = if quote.is_some() { None } else { Some(ch) };
        }
        self.pos = end.unwrap_or(n);
        Ok(ShellStep {
            kind,
            start: i,
            end,
            quote,
        })
    }
}

impl Iterator for ShellScan<'_> {
    type Item = BudgetResult<ShellStep>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.pos >= self.end {
            return None;
        }
        let ch = self.text[self.pos..].chars().next()?;
        let step = self.step(ch);
        if step.is_err() {
            self.pos = self.end;
        }
        Some(step)
    }
}

/// Look up a substitution closer once per text and offset; a repeat costs one unit.
fn memo_closer(
    closer: Closer,
    command: &str,
    start: usize,
    compute: impl FnOnce() -> BudgetResult<Option<usize>>,
) -> BudgetResult<Option<usize>> {
    let looked_up = ACTIVE_BUDGET.with(|slot| {
        let mut guard = slot.borrow_mut();
        let Some(budget) = guard.as_mut() else {
            return Ok(None);
        };
        let key = (closer, budget.text_id(command), start);
        let hit = budget.closers.get(&key).copied();
        if hit.is_some() {
            budget.spend(1)?;
        }
        Ok(Some((key, hit)))
    })?;
    let Some((key, hit)) = looked_up else {
        return compute();
    };
    if let Some(end) = hit {
        return Ok(end);
    }
    let end = compute()?;
    ACTIVE_BUDGET.with(|slot| {
        if let Some(budget) = slot.borrow_mut().as_mut() {
            budget.closers.insert(key, end);
            budget.spend(1)?;
        }
        Ok(end)
    })
}

/// Byte offset after a balanced `$(...)` command substitution starting at `start`.
pub(crate) fn scan_dollar_paren_end(command: &str, start: usize) -> BudgetResult<Option<usize>> {
    memo_closer(Closer::DollarParen, command, start, || {
        let mut depth = 1usize;
        for step in scan_shell(command, start + 2, None, ScanOptions::default()) {
            let step = step?;
            if step.kind != StepKind::Char || step.quote.is_some() {
                continue;
            }
            let rest = &command[step.start..];
            if rest.starts_with("$(") {
                depth += 1;
            } else if rest.starts_with(')') {
                depth -= 1;
            }
            if depth == 0 {
                return Ok(Some(step.start + 1));
            }
        }
        Ok(None)
    })
}

/// Byte offset after a backtick substitution starting at `start`.
pub(crate) fn scan_backtick_end(command: &str, start: usize) -> BudgetResult<Option<usize>> {
    memo_closer(Closer::Backtick, command, start, || {
        let mut found = None;
        let mut chars = command[start + 1..].char_indices();
        while let Some((off, ch)) = chars.next() {
            if ch == '\\' {
                chars.next();
            } else if ch == '`' {
                found = Some(start + off + 2);
                break;
            }
        }
        let scanned = &command[start..found.unwrap_or(command.len())];
        charge(scanned.chars().count())?;
        Ok(found)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Hermes v1.0.8, `_memoized`: a remembered end belongs to the value of a text. The address of a text says nothing,
    /// because the next text can get the same buffer.
    #[test]
    fn a_text_in_a_used_buffer_gets_its_own_ends() {
        let mut buffer = String::with_capacity(16);
        let mut ends = Vec::new();
        with_parser_budget("", || {
            for (text, scan) in [
                ("$(a) b", scan_dollar_paren_end as fn(&str, usize) -> _),
                ("$(abc)", scan_dollar_paren_end),
                ("`a` bc", scan_backtick_end),
                ("`abcd`", scan_backtick_end),
            ] {
                buffer.clear();
                buffer.push_str(text);
                ends.push(scan(&buffer, 0)?);
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(ends, [Some(4), Some(6), Some(3), Some(6)]);
    }

    /// Hermes v1.0.8, `_deobfuscate_shell_word_for_detection`: a word whose reading stopped has no remembered value.
    #[test]
    fn a_word_that_was_not_read_to_its_end_is_not_remembered() {
        let read = with_parser_budget("", || {
            let stopped = memo_deobfuscate("r'm'", |_| Err(Halt::Budget));
            assert_eq!(stopped, Err(Halt::Budget));
            memo_deobfuscate("r'm'", |_| Ok("rm".to_owned()))
        });
        assert_eq!(read.as_deref(), Ok("rm"));
    }
}
