//! Keys that start with the sign of their service, such as `ghp_`.

mod added;
mod known;
mod split;

use std::{
    ops::Range,
    sync::{Arc, LazyLock},
};

pub use added::AddError;
pub(crate) use added::Added;
pub(crate) use split::without_noise;

use crate::{
    mask::mask,
    pattern::{Flags, Found, Pattern, PatternError, Result},
};

/// The patterns that find a key by its sign.
#[derive(Debug)]
pub(crate) struct Prefixes {
    /// The letters that never change at the start of each pattern.
    starts: Vec<String>,
    /// A key that does not follow a letter, a digit, `-` or `_`.
    alone: Pattern,
    whole: Pattern,
    /// Also a key after `-` or `_`, as in `backup-sk-…`. [`is_only_a_name`] tells it from a name such as
    /// `scikit-learn`.
    anywhere: Pattern,
}

impl Prefixes {
    /// The signs of Hermes, without the ones of a plugin.
    pub(crate) fn known() -> Arc<Self> {
        static KNOWN: LazyLock<Arc<Prefixes>> = LazyLock::new(|| {
            #[expect(
                clippy::expect_used,
                reason = "the signs never change, and the tests read all of them"
            )]
            let known = Prefixes::new(&known::KNOWN).expect("the signs of Hermes");
            Arc::new(known)
        });
        Arc::clone(&KNOWN)
    }

    fn new(patterns: &[&str]) -> std::result::Result<Self, PatternError> {
        let keys: Vec<Key<'_>> = patterns.iter().map(|pattern| Key::new(pattern)).collect();
        let alone = |each: Vec<String>| format!("(?<![A-Za-z0-9_-])({})", each.join("|"));
        // An error names its place in the pattern of Hermes.
        let of_hermes = alone(keys.iter().map(Key::of_hermes).collect());
        Pattern::new(&of_hermes, Flags::NONE)?;
        let alone = alone(keys.iter().map(|key| key.search(key.pattern)).collect());
        // One branch for each first letter is much faster than one for each sign.
        let mut by_letter: Vec<(char, Vec<String>)> = Vec::new();
        for key in &keys {
            let mut rest = key.pattern.chars();
            let Some(first) = rest.next() else { continue };
            let branch = key.search(rest.as_str());
            match by_letter.iter_mut().find(|(letter, _)| *letter == first) {
                Some((_, branches)) => branches.push(branch),
                None => by_letter.push((first, vec![branch])),
            }
        }
        let branches: Vec<String> = by_letter
            .iter()
            .map(|(letter, branches)| format!("{letter}(?:{})", branches.join("|")))
            .collect();
        let anywhere = format!("(?<![A-Za-z0-9])({})", branches.join("|"));
        Ok(Self {
            starts: patterns
                .iter()
                .map(|pattern| start_of(pattern).to_owned())
                .collect(),
            alone: Pattern::new(&alone, Flags::NONE)?,
            whole: Pattern::whole(&alone, Flags::NONE)?,
            anywhere: Pattern::new(&anywhere, Flags::NONE)?,
        })
    }

    /// If all searches can be built.
    fn check(&self) -> std::result::Result<(), PatternError> {
        [&self.alone, &self.whole, &self.anywhere]
            .into_iter()
            .try_for_each(Pattern::check)
    }

    /// The letters with which a key can start.
    pub(crate) fn starts(&self) -> &[String] {
        &self.starts
    }

    /// Hides each key with a known sign.
    pub(crate) fn redact(&self, text: String) -> Result<String> {
        if !self.starts.iter().any(|start| text.contains(start)) {
            return Ok(text);
        }
        let text = split::redact(self, text)?;
        let mut places = Vec::new();
        for found in matches(&self.anywhere, &text)? {
            if !is_only_a_name(&found, found.group(1)) {
                places.push(found.place(1));
            }
        }
        let mut changed = String::with_capacity(text.len());
        let mut end = 0;
        for place in joined(places) {
            changed.push_str(&text[end..place.start]);
            changed.push_str(&mask(&text[place.clone()]));
            end = place.end;
        }
        changed.push_str(&text[end..]);
        Ok(changed)
    }
}

/// The matches of a pattern, and also each match that starts inside another one and ends after it.
fn matches<'t>(pattern: &Pattern, text: &'t str) -> Result<Vec<Found<'t>>> {
    let mut all = Vec::new();
    for found in pattern.find_all(text) {
        let found = found?;
        let outer = found.place(1);
        all.push(found);
        let mut from = after_first_letter(text, outer.start);
        while let Some(inner) = pattern.find(text, from)? {
            let place = inner.place(1);
            if place.start >= outer.end {
                break;
            }
            if place.end > outer.end {
                all.push(inner);
                break;
            }
            from = place.end;
        }
    }
    Ok(all)
}

fn after_first_letter(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(0, char::len_utf8)
}

/// Sorts the places, and joins the ones that share a part of the text.
fn joined(mut places: Vec<Range<usize>>) -> Vec<Range<usize>> {
    places.sort_by_key(|place| (place.start, place.end));
    let mut joined: Vec<Range<usize>> = Vec::new();
    for place in places {
        match joined.last_mut() {
            Some(last) if place.start < last.end => last.end = last.end.max(place.end),
            _ => joined.push(place),
        }
    }
    joined
}

/// If a match after `-` or `_` is a part of a name such as `scikit-learn`. A key has a long part of random letters.
/// The keys of Google have such a part too, but signs can break it.
fn is_only_a_name(found: &Found<'_>, key: &str) -> bool {
    let before = &found.text[..found.place(0).start];
    let is_random = |part: &str| {
        let all = |is_part: fn(&u8) -> bool| part.as_bytes().iter().all(is_part);
        part.len() >= 16
            && !all(u8::is_ascii_lowercase)
            && !all(u8::is_ascii_uppercase)
            && !all(u8::is_ascii_digit)
    };
    before.ends_with(['-', '_'])
        && !["GOCSPX-", "ya29.", "1//0"]
            .iter()
            .any(|sign| key.starts_with(sign))
        && !key
            .split(|letter: char| !letter.is_ascii_alphanumeric())
            .any(is_random)
}

/// The pattern of a key, and what cannot follow the key.
struct Key<'p> {
    pattern: &'p str,
    /// `_` and `-`, if the key can have them. A letter or a digit can never follow.
    signs: String,
    longest: Longest,
}

/// If the longest text for a repetition is always the right one. Then a search needs no way back. For a way back,
/// `fancy-regex` keeps a step for each letter, and it has a limit for them.
#[derive(PartialEq, Eq)]
enum Longest {
    /// For all of the pattern: the repetition at its end takes each sign that cannot follow a key.
    Whole,
    /// For each repetition, in the other patterns of Hermes.
    Each,
    Unknown,
}

impl<'p> Key<'p> {
    fn new(pattern: &'p str) -> Self {
        let class = last_class(pattern).and_then(|class| Pattern::whole(class, Flags::NONE).ok());
        let takes = |sign: char| {
            let class = class.as_ref()?;
            class.is_match(sign.encode_utf8(&mut [0; 4])).ok()
        };
        let mut letters = ('0'..='9').chain('A'..='Z').chain('a'..='z');
        let longest =
            if repeats_last_class(pattern) && letters.all(|sign| takes(sign) == Some(true)) {
                Longest::Whole
            } else if known::KNOWN.contains(&pattern) {
                Longest::Each
            } else {
                Longest::Unknown
            };
        Self {
            pattern,
            signs: ['_', '-']
                .into_iter()
                .filter(|sign| takes(*sign).unwrap_or(true))
                .collect(),
            longest,
        }
    }

    fn of_hermes(&self) -> String {
        format!("(?:{})(?![A-Za-z0-9{}])", self.pattern, self.signs)
    }

    /// The search for `pattern`, which is the one of the key or its rest.
    fn search(&self, pattern: &str) -> String {
        let pattern = match self.longest {
            Longest::Whole => format!("(?>{pattern})"),
            Longest::Each => format!("(?:{})", pattern.replace(",}", ",}+")),
            Longest::Unknown => format!("(?:{pattern})"),
        };
        format!("{pattern}(?![A-Za-z0-9{}])", self.signs)
    }
}

/// If a pattern ends with its last class, which can come as often as the text has it. In `sk-…`, each letter can have a
/// dot before it.
fn repeats_last_class(pattern: &str) -> bool {
    let Some((repeated, least)) = pattern
        .strip_suffix(",}")
        .and_then(|rest| rest.rsplit_once('{'))
    else {
        return false;
    };
    let class = last_class(repeated).unwrap_or_default();
    least.bytes().all(|byte| byte.is_ascii_digit())
        && (repeated.ends_with(class) || repeated.ends_with(&format!(r"(?:\.?{class})")))
}

/// The last class such as `[a-z]` of a pattern.
fn last_class(pattern: &str) -> Option<&str> {
    let bytes = pattern.as_bytes();
    let mut last = None;
    let mut at = 0;
    while at < bytes.len() {
        let end = if bytes[at] == b'[' {
            let end = end_of_class(bytes, at, true);
            last = pattern.get(at..(end + 1).min(bytes.len()));
            end
        } else {
            at + usize::from(bytes[at] == b'\\')
        };
        at = end + 1;
    }
    last
}

/// The place of the `]` that ends the class at `start`, or the end of the pattern. A `]` at the start of the class
/// is only a sign. `reads_not` is for a class such as `[^]a]`.
fn end_of_class(pattern: &[u8], start: usize, reads_not: bool) -> usize {
    let mut at = start + 1;
    if reads_not && pattern.get(at) == Some(&b'^') {
        at += 1;
    }
    if pattern.get(at) == Some(&b']') {
        at += 1;
    }
    while at < pattern.len() && pattern[at] != b']' {
        at += if pattern[at] == b'\\' { 2 } else { 1 };
    }
    at
}

/// The letters at the start of a pattern that never change.
fn start_of(pattern: &str) -> &str {
    let end = pattern.find(['[', '(', '\\', '.', '?', '*', '+', '|', '{', '^', '$']);
    &pattern[..end.unwrap_or(pattern.len())]
}
