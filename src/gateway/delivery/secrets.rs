//! Hides secrets in a text that still arrives. It is all of `gateway/stream_consumer_redact.py` of Hermes.
//!
//! A pattern can judge only a text that is complete. So live text ends at a safe place: what comes after it can still
//! become a key or a password. What the chat already shows never changes. The patterns for the secrets themselves are a
//! part of the agent, and Python answers for them.
//!
//! All places in a text are bytes. The sizes in the names of the constants are code points.

use std::{
    collections::BTreeSet,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use serde_json::json;

use super::{
    pattern::{Pattern, escape, place},
    python_text::{after_letters, len},
};
use crate::gateway::rules::{
    Answer, Call, HermesError, Rule,
    values::{Object, Tuple},
};

/// How far before the end, or before an open value, a label can start.
const TAIL: usize = 512;
/// The longest label before an open value.
const LONGEST_LABEL: usize = 256;
/// How far back an open block with a key can start.
const KEY_BLOCK: usize = 16384;
/// How much finished text is judged again with the new text.
const LOOK_BACK: usize = 1024;
/// An end for a word that still arrives. With it, the patterns find a key that has only its start.
const PROBE: &str = "Q7mZ2xW9rT4kL8vB3nH6pD1sF5gJ0cYa8Kd2LmP4";
const PROBES: [&str; 6] = ["", ".", ":", "-", "_", "@example.com/"];
/// Starts of secrets that are not in the list of the agent. These count in the middle of a word too.
const STARTS: [&str; 4] = ["eyJ", "LS0tLS1CRUdJTi", "AGE-SECRET-KEY-1", "mfa."];
const KEY_BEGIN: &str = "-----BEGIN";
const PPK_BEGIN: &str = "Private-Lines:";

const PREFIXES: &str = "agent.redact:_PREFIX_SUBSTRINGS";
const HIDE: &str = "gateway.stream_consumer_redact:redact_for_egress";
/// What a rule needs for [`Secrets`].
pub(super) const NEEDS: [&str; 2] = [PREFIXES, HIDE];

macro_rules! label {
    () => {
        r"(?:key|token|secret|passw(?:or)?d|pass(?:phrase)?|pwd|pw|credentials?|auth\w*|cookie|sig\w*|bearer)"
    };
}
/// An open value in quotation marks, or a word.
macro_rules! value {
    () => {
        r#"(?:\\?"[^"\n]*|\\?'[^'\n]*|\S*)"#
    };
}
/// The value of an option of a command can have more than one line.
macro_rules! option_value {
    () => {
        r#"(?:\\?"(?:\\[\s\S]|[^"\\]){0,512}\\?|\\?'(?:'\\''|[^']){0,512}|\S*)"#
    };
}
macro_rules! open_value {
    ($end:literal) => {
        concat!(
            r"\b(?:proxy-)?authorization\s*(?::\s*(?:\S+[ \t]+)?\S*)?",
            $end,
            r"|\bbearer\s*\S*",
            $end,
            r"|(?<![\w-])-{1,2}[\w-]*",
            label!(),
            r"[\w-]*(?:\s*=\s*|\s+)",
            option_value!(),
            $end,
            r"|(?<![\w-])-p\s+",
            option_value!(),
            $end,
            r#"|(?<![\w.-])\\?["']?[\w.-]*"#,
            label!(),
            r#"[\w.-]*\\?["']?\s*(?:[:=]\s*"#,
            value!(),
            ")?",
            $end,
            r"|\b(?:password|pwd)[ \t]*=[^\n]*",
            $end,
            r"|\b(?:set-)?cookie:[ \t]*(?:[^\s;]+;[ \t]*)*\S*",
            $end,
        )
    };
}
/// A label with a value that can go on after the end of the text.
static OPEN_VALUE: Pattern = Pattern::new(open_value!(r"\Z"), "i");
/// The same anywhere in the text.
static LABEL: Pattern = Pattern::new(open_value!(""), "i");
static LINE_LABEL: Pattern = Pattern::new(r"\b(?:(?:set-)?cookie:|(?:password|pwd)[ \t]*=)", "i");
static KEY_END: Pattern = Pattern::new(r"-----END[A-Z0-9 ]*-----", "");
/// The first line of a private key, also when it still arrives.
static KEY_LINE: Pattern = Pattern::new(
    r"-----BEGIN(?:[A-Z0-9 ]*-{0,4}\Z|[A-Z0-9 ]*PRIVATE KEY[A-Z ]*-----)",
    "",
);
static PPK_LINES: Pattern = Pattern::new(
    r"Private-Lines:[ \t]*\d*[ \t]*(?:(?:\r?\n|\\r\\n|\\n)[ \t]*(?:\d+[|:\t][ \t]*)?[A-Za-z0-9+/=]*[ \t]*)*",
    "",
);
/// A word that only signs without a form divide. The agent joins it before it looks for secrets.
static DIVIDED_WORD: Pattern = Pattern::new(
    concat!(
        r"[A-Za-z0-9_./\-\x00-\x1f\x{200b}-\x{200f}\x{2028}-\x{202f}\x{2060}\x{feff}]*",
        r"[\x00-\x1f\x{200b}-\x{200f}\x{2028}-\x{202f}\x{2060}\x{feff}]\Z",
    ),
    "",
);
static HEX_NAME: Pattern = Pattern::new(r"(?<![A-Za-z0-9_.-])[0-9a-f]{8,32}\Z", "");
static NOT_IN_KEY: Pattern = Pattern::new(r"[^A-Za-z0-9_\-]", "");
static LETTER: Pattern = Pattern::new(r"[^\W_]", "");
/// Signs without a form, and the codes for the colors of a terminal.
static NOISE: Pattern = Pattern::new(
    concat!(
        r"(?:\x1b\[|\x{9b})[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]",
        r"|\x1b(?:[\x20-\x2f]+[\x30-\x7e]|[NO][^\x00-\x1f\x7f]|[78=>M])",
        r"|[\x00-\x1f\x7f\x{200b}-\x{200f}\x{2028}-\x{202f}\x{2060}\x{feff}]",
    ),
    "",
);

pub(super) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.stream_consumer_redact:settled_end",
        &NEEDS,
        |call| {
            Box::pin(async move {
                let text: String = call.get("text")?;
                let end = Secrets::of(&call)?.safe_end(&text).await;
                Some(Answer::result(end.map(|end| len(&text[..end]))))
            })
        },
    ),
    Rule::flow(
        "gateway.stream_consumer_redact:redact_to_fixpoint",
        &NEEDS,
        |call| {
            Box::pin(async move {
                let text = call.get("text")?;
                Some(Answer::result(Secrets::of(&call)?.hide_all(text).await))
            })
        },
    ),
    Rule::flow(
        "gateway.stream_consumer_redact:redact_settled",
        &NEEDS,
        |call| {
            Box::pin(async move {
                let (text, safe): (String, String) =
                    (call.get("text")?, call.get("redacted_prefix")?);
                let secrets = Secrets::of(&call)?;
                let result = secrets.hide(text, &safe, call.get("done")?).await;
                Some(Answer::result(result.map(|(text, end)| {
                    let end = len(&text[..end]);
                    json!(Tuple { items: (text, end) })
                })))
            })
        },
    ),
];

/// Makes the large patterns. The first live text of a program waits for them otherwise, and some tests of Hermes wait
/// only 50 ms for a text.
#[cfg(test)]
pub(in crate::gateway) fn prepare() {
    OPEN_VALUE.is_in("");
    OPEN_VALUE.fits_at("", 0);
    LABEL.is_in("");
}

/// The starts of secrets, and a pattern that finds those that begin a word.
struct Starts {
    prefixes: Vec<String>,
    at_word: Pattern,
    longest: usize,
}

impl Starts {
    /// The list of the agent does not change while it runs, so the pattern stays.
    fn of(call: &Call) -> Option<Arc<Self>> {
        static LAST: LazyLock<Mutex<Option<Arc<Starts>>>> = LazyLock::new(Mutex::default);
        let Tuple::<Vec<String>> { items } = call.need(PREFIXES)?;
        let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(starts) = last.as_ref().filter(|starts| starts.prefixes == items) {
            return Some(Arc::clone(starts));
        }
        let mut sorted: Vec<&String> = items.iter().filter(|start| !start.is_empty()).collect();
        sorted.sort_by_key(|start| std::cmp::Reverse(start.len()));
        let all: Vec<String> = sorted.iter().map(|start| escape(start)).collect();
        let longest = STARTS.iter().map(|start| start.len());
        let starts = Arc::new(Self {
            at_word: Pattern::built(format!("(?<![A-Za-z0-9])(?:{})", all.join("|")), ""),
            longest: longest
                .chain(sorted.iter().map(|start| start.len()))
                .max()?,
            prefixes: items,
        });
        Some(Arc::clone(last.insert(starts)))
    }

    /// Whether the end of the word is the start of a secret.
    fn may_begin(&self, word: &str) -> bool {
        let mut ends = word
            .char_indices()
            .rev()
            .take(self.longest)
            .map(|(at, _)| at);
        ends.any(|at| {
            let end = &word[at..];
            let mut starts = self.prefixes.iter().map(String::as_str).chain(STARTS);
            // A number alone can be the start of `1//0`, but the digits are no secret.
            starts.any(|start| !start.is_empty() && start.starts_with(end))
                && !end.bytes().all(|sign| sign.is_ascii_digit())
                && !word[..at].chars().next_back().is_some_and(is_letter)
        })
    }
}

fn is_letter(letter: char) -> bool {
    LETTER.is_in(letter.encode_utf8(&mut [0; 4]))
}

/// The place in bytes that is `count` code points before `end`.
fn back(text: &str, end: usize, count: usize) -> usize {
    match text[..end]
        .char_indices()
        .rev()
        .nth(count.saturating_sub(1))
    {
        Some((at, _)) if count > 0 => at,
        Some(_) => end,
        None => 0,
    }
}

/// `text.rfind(sign, 0, end) + 1`.
fn after_last(text: &str, end: usize, signs: &[char]) -> usize {
    text[..end].rfind(signs).map_or(0, |at| at + 1)
}

/// The places where the open thing before `end` can start: the last word, a quotation mark in the line, or a label
/// with a value that has spaces. The label is just before one of them.
/// `gateway.stream_consumer_redact:_open_anchors` of Hermes.
fn anchors(text: &str, end: usize) -> BTreeSet<usize> {
    let line = after_last(text, end, &['\n']);
    let word = after_last(text, end, &[' ', '\t', '\r', '\n']);
    let mut anchors = BTreeSet::from([word]);
    let body = &text[word..end];
    let equals = body.trim_end_matches('=').rfind('=');
    anchors.extend(equals.max(body.rfind(':')).map(|at| word + at));
    let line_text = &text[line..end];
    anchors.extend(
        [line_text.rfind('"'), line_text.rfind('\'')]
            .into_iter()
            .flatten()
            .map(|at| line + at),
    );
    // Letters before the line still count for the start of a word, and a line end is no letter.
    anchors.extend(last_line_label(line_text).map(|at| line + at));
    anchors
}

/// `gateway.stream_consumer_redact:_last_line_opener` of Hermes.
fn last_line_label(line: &str) -> Option<usize> {
    LINE_LABEL.all(line).last().map(|found| place(&found).start)
}

/// The start of the first label with a value that goes on until `end`.
/// `gateway.stream_consumer_redact:_open_tail_start` of Hermes.
fn open_value(text: &str, end: usize) -> Option<usize> {
    let whole = &text[..end];
    let tail = back(text, end, TAIL);
    let mut first = OPEN_VALUE.find_from(whole, tail).map(|place| place.start);
    for anchor in anchors(text, end) {
        let mut from = back(text, anchor, TAIL);
        let to = tail.min(anchor + text[anchor..].chars().next().map_or(1, char::len_utf8));
        while from < to {
            let longest = after_letters(&text[to..end], LONGEST_LABEL) + to;
            let label = LABEL.find_from(&text[..longest], from);
            let Some(start) = label.map(|place| place.start).filter(|start| *start < to) else {
                break;
            };
            if OPEN_VALUE.fits_at(whole, start).is_some() {
                first = Some(first.map_or(start, |first| first.min(start)));
                break;
            }
            from = start + text[start..].chars().next().map_or(1, char::len_utf8);
        }
    }
    first
}

/// The start of the first private key that has no end before `end`.
/// `gateway.stream_consumer_redact:_open_key_block` of Hermes.
fn open_key(text: &str, from: usize, end: usize) -> Option<usize> {
    let mut next = from;
    while let Some(line) = KEY_LINE
        .find_from(text, next)
        .filter(|line| line.start < end)
    {
        match KEY_END.find_from(text, line.end) {
            Some(last) if last.end <= end => next = line.end,
            _ => return Some(line.start),
        }
    }
    let is_of_a_line =
        |sign: char| sign.is_ascii_uppercase() || sign.is_ascii_digit() || sign == '-';
    (1..=KEY_BEGIN.len().min(text.len()))
        .rev()
        .filter(|size| text.ends_with(&KEY_BEGIN[..*size]))
        .map(|size| text.len() - size)
        .find(|start| !text[..*start].ends_with(is_of_a_line))
}

/// Where to begin with the last word. A very long one is judged from a sign that no key has. `None` means that there
/// is no such sign, so all of it can be a secret.
/// `gateway.stream_consumer_redact:_probe_start` of Hermes.
fn start_of_probe(text: &str, word: usize) -> Option<usize> {
    let tail = back(text, text.len(), TAIL);
    if word >= tail {
        return Some(word);
    }
    NOT_IN_KEY.find_from(text, tail).map(|place| place.start)
}

/// Where the text is judged again: at the start of the line, or not so far back in a long line.
/// `gateway.stream_consumer_redact:_lookback_start` of Hermes.
fn start_of_look_back(text: &str, end: usize) -> usize {
    let from = back(text, end, LOOK_BACK);
    match text[from..end].rfind('\n') {
        Some(line) => from + line + 1,
        None if from == 0 => 0,
        None => after_last(text, from, &[' ', '\t']),
    }
}

pub(super) struct Secrets<'c> {
    call: &'c Call,
    starts: Arc<Starts>,
}

impl<'c> Secrets<'c> {
    /// The rule needs [`NEEDS`].
    pub(super) fn of(call: &'c Call) -> Option<Self> {
        let starts = Starts::of(call)?;
        Some(Self { call, starts })
    }

    pub(super) async fn hide_once(&self, text: &str) -> Result<String, HermesError> {
        self.call
            .python(&Object::need(HIDE), "", json!([text]), json!({}))
            .await
    }

    /// Whether the last word is a secret, or can become one.
    /// `gateway.stream_consumer_redact:_token_may_be_secret` of Hermes.
    async fn may_be_secret(&self, before: &str, word: &str) -> Result<bool, HermesError> {
        if STARTS.iter().any(|start| word.contains(start)) || HEX_NAME.is_in(word) {
            return Ok(true);
        }
        let is_start = |word: &str| self.starts.at_word.is_in(word) || self.starts.may_begin(word);
        // The agent looks at the word without its noise too.
        if is_start(word) || is_start(&NOISE.remove(word)) {
            return Ok(true);
        }
        let text = [before, word].concat();
        let hidden = self.hide_once(&text).await?;
        if hidden != text && !hidden.ends_with(word) {
            return Ok(true);
        }
        for start in PROBES {
            let end = if start.ends_with('/') {
                start.to_owned()
            } else {
                [start, PROBE].concat()
            };
            if self.hide_once(&[&text, &*end].concat()).await? != [&*hidden, &end].concat() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The start of a very long word, which the probe at its end does not see.
    /// `gateway.stream_consumer_redact:_long_token_head_may_be_secret` of Hermes.
    async fn may_begin_secret(&self, text: &str, word: usize) -> Result<bool, HermesError> {
        let line = after_last(text, word, &['\n']).max(back(text, word, TAIL));
        let end = word + after_letters(&text[word..], TAIL);
        self.may_be_secret(&text[line..word], &text[word..end])
            .await
    }

    async fn is_last_word_open(&self, text: &str, word: usize) -> Result<bool, HermesError> {
        let Some(probe) = start_of_probe(text, word) else {
            return Ok(true);
        };
        let line = after_last(text, probe, &['\n']).max(back(text, probe, TAIL));
        Ok(self
            .may_be_secret(&text[line..probe], &text[probe..])
            .await?
            || (probe > word && self.may_begin_secret(text, word).await?))
    }

    /// The place before the text that can still become a part of a secret.
    pub(super) async fn safe_end(&self, text: &str) -> Result<usize, HermesError> {
        let size = text.len();
        let mut end = size;
        let word = after_last(text, size, &[' ', '\t', '\r', '\n']);
        if word < size && self.is_last_word_open(text, word).await? {
            end = word;
        }
        end = open_value(text, size).map_or(end, |start| end.min(start));
        let from = back(text, size, KEY_BLOCK);
        let ppk = text[from..].rfind(PPK_BEGIN).map(|at| from + at);
        if let Some(start) = ppk.filter(|start| PPK_LINES.fits(&text[*start..]).is_some()) {
            end = end.min(start);
        }
        let divided = DIVIDED_WORD.find_from(text, back(text, size, TAIL));
        if let Some(start) = divided
            .map(|place| place.start)
            .filter(|start| *start < end)
        {
            let run = &text[start..];
            let with_probe = self.hide_once(&[run, PROBE].concat()).await?;
            if with_probe != self.hide_once(run).await? + PROBE {
                end = start;
            }
        }
        // The finished text must not end with an open label either, and no cut can be in a key.
        loop {
            let before = end;
            end = open_value(text, end).map_or(end, |start| end.min(start));
            end = open_key(text, from, end).map_or(end, |start| end.min(start));
            if end == before {
                return Ok(end);
            }
        }
    }

    /// Hides until nothing changes. The mask of a secret can look like a secret again.
    pub(super) async fn hide_all(&self, mut text: String) -> Result<String, HermesError> {
        for _ in 0..4 {
            let again = self.hide_once(&text).await?;
            if again == text {
                break;
            }
            text = again;
        }
        Ok(text)
    }

    /// Hides the secrets up to the safe place, and gives that place too. `safe` is the finished text of the last time.
    pub(super) async fn hide(
        &self,
        text: String,
        safe: &str,
        is_done: bool,
    ) -> Result<(String, usize), HermesError> {
        let shown = if text.starts_with(safe) {
            safe.len()
        } else {
            0
        };
        let end = if is_done {
            text.len()
        } else {
            self.safe_end(&text).await?.max(shown)
        };
        if shown == end && !safe.is_empty() {
            return Ok((text, end));
        }
        let mut start = start_of_look_back(&text, shown);
        if is_done {
            start = start.min(after_last(&text, shown, &['\n']));
        }
        if end <= start {
            return Ok((text, end));
        }
        let hidden = self.hide_all(text[start..end].to_owned()).await?;
        if !is_done && !hidden.starts_with(&text[start..shown]) {
            // The new text changes what the chat already shows. It waits until all of it is there.
            return Ok((text, shown));
        }
        let whole = [&text[..start], &hidden, &text[end..]].concat();
        Ok((whole, start + hidden.len()))
    }
}
