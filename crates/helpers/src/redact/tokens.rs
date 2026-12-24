//! Tokens that a text shows by their own form: the known starts of keys, and the tokens of Discord and Telegram.

use std::{
    ops::Range,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use super::{
    keys::{decoded, named, place_of},
    masks::Mask,
    patterns::{
        CONTROL_CHARS, CSI_SEQ, DISCORD_TOKEN, ESCAPE_TAIL, KEYS, LONG_ALNUM_RUN, TELEGRAM,
        ZHIPU_API_KEY,
    },
};
use crate::pattern::{Captures, Pattern, escape, place};

/// The patterns for all known kinds of keys, those of the plugins too.
pub(crate) struct Kinds {
    /// The plugins gave these.
    more: Vec<String>,
    /// The letters at the start of each kind. A text without one of them has no such key.
    pub(super) starts: Vec<String>,
    /// A key that begins a word.
    whole: Pattern,
    /// A key that can also begin behind `-` or `_`.
    inner: Pattern,
}

/// The kinds with those of the plugins. The last ones stay ready, because the plugins change them only at the start.
pub(crate) fn kinds(more: Vec<String>) -> Arc<Kinds> {
    static LAST: LazyLock<Mutex<Arc<Kinds>>> =
        LazyLock::new(|| Mutex::new(Arc::new(Kinds::new(Vec::new()))));
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    if last.more != more {
        *last = Arc::new(Kinds::new(more));
    }
    Arc::clone(&last)
}

impl Kinds {
    fn new(more: Vec<String>) -> Self {
        let [whole, inner] = Self::sources(&more);
        Self {
            starts: Self::starts(&more),
            more,
            whole: Pattern::built(whole, ""),
            inner: Pattern::built(inner, ""),
        }
    }

    fn all(more: &[String]) -> impl Iterator<Item = &str> + Clone {
        KEYS.into_iter().chain(more.iter().map(String::as_str))
    }

    /// The letters at the start of each kind.
    pub(super) fn starts(more: &[String]) -> Vec<String> {
        let starts = Self::all(more).map(|kind| literal_start(kind).to_owned());
        starts.collect()
    }

    /// The two patterns for all kinds. They are `agent.redact:_compile_prefix_matcher` of Hermes for a key that begins
    /// a word, and `agent.redact:_compile_prefix_sub_matcher` of Hermes for the others.
    pub(super) fn sources(more: &[String]) -> [String; 2] {
        let all = Self::all(more);
        let whole: Vec<String> = all
            .clone()
            .map(|kind| format!("(?:{kind}){}", guard(kind)))
            .collect();
        let whole = format!("(?<![A-Za-z0-9_-])({})", whole.join("|"));
        let mut by_first: Vec<(char, Vec<String>)> = Vec::new();
        for kind in all {
            let mut letters = kind.chars();
            let first = letters.next().unwrap_or_default();
            let rest = format!("(?:{}){}", letters.as_str(), guard(kind));
            match by_first.iter_mut().find(|(letter, _)| *letter == first) {
                Some((_, kinds)) => kinds.push(rest),
                None => by_first.push((first, vec![rest])),
            }
        }
        let inner: Vec<String> = by_first
            .iter()
            .map(|(first, kinds)| {
                format!(
                    "{}(?:{})",
                    escape(first.encode_utf8(&mut [0; 4])),
                    kinds.join("|")
                )
            })
            .collect();
        let inner = format!("(?<![A-Za-z0-9])({})", inner.join("|"));
        [whole, inner]
    }

    /// It is `agent.redact:_has_known_prefix_substring` of Hermes.
    pub(super) fn may_be_in(&self, text: &str) -> bool {
        self.starts.iter().any(|start| text.contains(start))
    }

    /// Hides all keys of these kinds.
    pub(super) fn hide(&self, text: String, mask: Mask<'_>) -> String {
        let text = self.hide_split(text, mask);
        let found = with_swallowed(&self.inner, &text);
        let spans = found
            .into_iter()
            .filter(|place| !is_glued(&text, place, &text[place.clone()]))
            .map(|place| (place, true));
        let (mut result, mut done) = (String::with_capacity(text.len()), 0);
        for (place, _) in union(spans.collect()) {
            result += &text[done..place.start];
            result += &mask(&text[place.clone()]);
            done = place.end;
        }
        result + &text[done..]
    }

    /// Hides keys that have control signs between their letters, such as the colours of a terminal.
    /// It is `agent.redact_control_split:mask_control_split_tokens` of Hermes.
    fn hide_split(&self, text: String, mask: Mask<'_>) -> String {
        if !CONTROL_CHARS.is_in(&text) && !text.contains('\u{9b}') {
            return text;
        }
        let shadow = Shadow::of(&text);
        if shadow.text.len() == text.len() {
            return text;
        }
        let mut spans = shadow.candidates(&text, &self.whole, &self.whole, false);
        spans.extend(shadow.candidates(&text, &self.inner, &self.whole, true));
        if spans.is_empty() {
            return text;
        }
        let plain = with_swallowed(&self.inner, &text);
        let plain = plain
            .into_iter()
            .filter(|place| !is_glued(&text, place, &text[place.clone()]));
        spans.extend(plain.map(|place| (place, true)));
        let (mut result, mut done) = (String::with_capacity(text.len()), 0);
        for (place, is_plain) in union(spans) {
            if !is_plain {
                result += &text[done..place.start];
                result += &mask(&shadow.without_noise(&text, place.clone()));
                done = place.end;
            }
        }
        result + &text[done..]
    }
}

/// The fixed letters at the start of a pattern. It is `agent.redact:_extract_literal_prefix` of Hermes.
pub(super) fn literal_start(pattern: &str) -> &str {
    let end = pattern.find(['[', '(', '\\', '.', '?', '*', '+', '|', '{', '^', '$']);
    &pattern[..end.unwrap_or(pattern.len())]
}

/// The last set of letters (`[...]`) of a pattern. It is `agent.redact:_last_char_class` of Hermes.
fn last_set(pattern: &str) -> Option<&str> {
    let signs = pattern.as_bytes();
    let (mut last, mut at) = (None, 0);
    while at < signs.len() {
        match signs[at] {
            b'\\' => at += 2,
            b'[' => {
                let mut end = at + 1;
                end += usize::from(signs.get(end) == Some(&b'^'));
                end += usize::from(signs.get(end) == Some(&b']'));
                while end < signs.len() && signs[end] != b']' {
                    end += if signs[end] == b'\\' { 2 } else { 1 };
                }
                last = pattern.get(at..=end);
                at = end + 1;
            }
            _ => at += 1,
        }
    }
    last
}

/// What may not follow a key: a letter that the key itself cannot have.
/// It is `agent.redact:_trailing_guard` of Hermes.
fn guard(pattern: &str) -> String {
    let Some(set) = last_set(pattern) else {
        return "(?![A-Za-z0-9_-])".to_owned();
    };
    let set = Pattern::built(set.to_owned(), "");
    let signs = ["_", "-"]
        .into_iter()
        .filter(|sign| set.fits(sign).is_some());
    format!("(?![A-Za-z0-9{}])", signs.collect::<String>())
}

type Span = (Range<usize>, bool);

/// All fits, and a longer fit that begins inside of another one.
/// It is `agent.redact_control_split:_iter_with_swallowed` of Hermes.
fn with_swallowed(pattern: &Pattern, text: &str) -> Vec<Range<usize>> {
    let mut all = Vec::new();
    for found in pattern.all(text) {
        let outer = place_of(&found, 1);
        let first = text[outer.clone()].chars().next().map_or(1, char::len_utf8);
        let (mut at, end) = (outer.start + first, outer.end);
        all.push(outer);
        while let Some(inner) = pattern.first_from(text, at) {
            let inner = place_of(&inner, 1);
            if inner.start >= end {
                break;
            }
            if inner.end > end {
                all.push(inner);
                break;
            }
            at = inner.end;
        }
    }
    all
}

/// Joins the spans that overlap. It is `agent.redact_control_split:_union` of Hermes.
fn union(mut spans: Vec<Span>) -> Vec<Span> {
    spans.sort_by_key(|(place, flag)| (place.start, place.end, *flag));
    let mut merged: Vec<Span> = Vec::new();
    for (place, flag) in spans {
        match merged.last_mut() {
            Some((last, all)) if place.start < last.end => {
                last.end = last.end.max(place.end);
                *all = *all && flag;
            }
            _ => merged.push((place, flag)),
        }
    }
    merged
}

/// Whether a part of the token has letters of more than one kind.
/// It is `agent.redact:_is_opaque_prefixed_token` of Hermes.
fn is_opaque(token: &str) -> bool {
    LONG_ALNUM_RUN.all(token).any(|run| {
        let run = run[0].as_bytes();
        let is_word = run.iter().all(u8::is_ascii_lowercase)
            || run.iter().all(u8::is_ascii_uppercase)
            || run.iter().all(u8::is_ascii_digit);
        !is_word
    })
}

/// A name such as `my-sk-something` is no key. It is `agent.redact:_is_glued_identifier` of Hermes.
fn is_glued(text: &str, place: &Range<usize>, token: &str) -> bool {
    text[..place.start].ends_with(['-', '_'])
        && !["GOCSPX-", "ya29.", "1//0"]
            .iter()
            .any(|start| token.starts_with(start))
        && !is_opaque(token)
}

/// A text without its control signs. It is `agent.redact_control_split:_strip_shadow` of Hermes.
struct Shadow {
    text: String,
    /// For each byte of the whole text: whether it belongs to a control sign.
    is_noise: Vec<bool>,
    /// For each byte of the short text: its place in the whole text.
    places: Vec<usize>,
}

impl Shadow {
    fn of(text: &str) -> Self {
        let mut shadow = Self {
            text: String::with_capacity(text.len()),
            is_noise: vec![false; text.len()],
            places: Vec::with_capacity(text.len()),
        };
        let mut at = 0;
        while let Some(letter) = text[at..].chars().next() {
            let mut end = at + letter.len_utf8();
            let command = matches!(letter, '\u{1b}' | '\u{9b}').then(|| CSI_SEQ.fits_at(text, at));
            let is_noise = if let Some(command) = command.flatten() {
                end = place(&command).end;
                true
            } else {
                CONTROL_CHARS.is_in(&text[at..end])
            };
            if is_noise {
                shadow.is_noise[at..end].fill(true);
            } else {
                shadow.text.push(letter);
                shadow.places.extend(at..end);
            }
            at = end;
        }
        shadow
    }

    fn without_noise(&self, text: &str, span: Range<usize>) -> String {
        let letters = text[span.clone()].char_indices();
        let letters = letters.filter(|(at, _)| !self.is_noise[span.start + at]);
        letters.map(|(_, letter)| letter).collect()
    }

    /// The places in the whole text that are a key without the control signs.
    /// It is `agent.redact_control_split:_candidate_spans` of Hermes.
    fn candidates(&self, text: &str, pattern: &Pattern, whole: &Pattern, skips: bool) -> Vec<Span> {
        let mut spans = Vec::new();
        for body in with_swallowed(pattern, &self.text) {
            let start = self.places[body.start];
            let mut end = self.places[body.end - 1] + 1;
            if skips {
                let line = text[start..end].split(['\t', '\n', '\r']).next();
                let line = start..start + line.map_or(0, str::len);
                if is_glued(&self.text, &body, &self.without_noise(text, line)) {
                    continue;
                }
            }
            let line = text[start..end].find(['\n', '\r']);
            if let Some(line) = line.filter(|_| whole.is_in(&text[start..end])) {
                // The key ends with its line, and the next line is another text.
                let line_end = self.places.partition_point(|place| *place < start + line);
                end = self.places[line_end - 1] + 1;
                let is_split = (start > 0 && self.is_noise[start - 1])
                    || self.is_noise[start..end].contains(&true);
                let body = &self.text[body.start..body.end.min(line_end)];
                if !is_split || whole.fits(body).is_none() {
                    continue;
                }
            }
            let span = text[start..end].trim_end_matches('=').bytes().enumerate();
            let is_body = |sign: u8| sign.is_ascii_alphanumeric() || b"_-.+/".contains(&sign);
            let mut signs = span.map(|(at, sign)| self.is_noise[start + at] || is_body(sign));
            if signs.all(|is_ok| is_ok) && !text[end..].starts_with('=') {
                spans.push((start..end, false));
            }
        }
        spans
    }
}

/// It is `agent.redact_zhipu` of Hermes.
pub(super) fn hide_zhipu(text: &str, mask: Mask<'_>) -> String {
    ZHIPU_API_KEY.replace(text, |found| mask(&found[1]))
}

/// Whether the letters before a token of Discord cannot belong to it.
/// It is `agent.redact_discord:_mfa_left_ok` of Hermes.
fn is_free_before(text: &str, start: usize) -> bool {
    let Some(before) = text[..start].chars().next_back() else {
        return true;
    };
    if !(before.is_ascii_alphanumeric() || matches!(before, '_' | '.' | '-')) {
        return true;
    }
    let from = text[..start].char_indices().rev().nth(11);
    ESCAPE_TAIL.is_in(&text[from.map_or(0, |(at, _)| at)..start])
}

/// The first part of a token is the number of the bot.
/// It is `agent.redact_discord:_is_discord_token` of Hermes.
fn is_of_discord(token: &str) -> bool {
    let head = token.split('.').next().unwrap_or(token);
    let head = head.replace('-', "+").replace('_', "/");
    decoded(&head).is_some_and(|number| {
        (17..=20).contains(&number.len()) && number.iter().all(u8::is_ascii_digit)
    })
}

/// It is `agent.redact_discord:_redact_discord_tokens` of Hermes.
pub(super) fn hide_discord(text: String, mask: Mask<'_>) -> String {
    let (mut result, mut done) = (String::new(), 0);
    for found in DISCORD_TOKEN.all(&text) {
        let is_personal = found.get(1).is_some();
        let place = place_of(&found, if is_personal { 1 } else { 2 });
        let token = &text[place.clone()];
        let is_token = if is_personal {
            is_free_before(&text, place.start)
        } else {
            is_of_discord(token)
        };
        if place.start < done || !is_token {
            continue;
        }
        result += &text[done..place.start];
        result += &mask(token);
        done = place.end;
    }
    if done == 0 {
        return text;
    }
    result + &text[done..]
}

/// The token of a bot of Telegram. It is `agent.redact:_redact_telegram_token` of Hermes.
fn telegram(found: &Captures<'_>) -> String {
    let whole = || found[0].to_owned();
    let boundary = named(found, "boundary").unwrap_or_default();
    if boundary.len() > 2 && named(found, "csi").is_none() {
        let from = if boundary.starts_with('%') { 1 } else { 2 };
        let number = u32::from_str_radix(&boundary[from..], 16);
        let letter = match number.as_ref().map(|number| char::from_u32(*number)) {
            Ok(Some(letter)) => letter,
            // One half of a letter pair is no letter.
            Ok(None) if (0xd800..0xe000).contains(number.as_ref().unwrap_or(&0)) => ' ',
            _ => return whole(),
        };
        static DIGIT: Pattern = Pattern::new(r"\d", "");
        if letter.is_ascii_alphabetic()
            || letter == '_'
            || DIGIT.is_in(letter.encode_utf8(&mut [0; 4]))
        {
            return whole();
        }
    }
    let bot = named(found, "bot").unwrap_or_default();
    let id = named(found, "id").unwrap_or_default();
    format!("{boundary}{bot}{id}:***")
}

pub(super) fn hide_telegram(text: &str) -> String {
    TELEGRAM.replace(text, telegram)
}
