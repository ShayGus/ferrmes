//! Hides keys in a reply that still grows.
//!
//! The start of a key does not look like a key yet. So the end of the text waits until it is clear what it is: the
//! last word, a name such as `password:` without its value, a quote that is open, or a private key without its end.

use std::sync::LazyLock;

use crate::{
    Outgoing,
    pattern::{Flags, Pattern, Result, anywhere, whole},
    prefix::without_noise,
    python::{back, forward, is_word},
};

// In these numbers, a letter counts as one, and not its bytes.

/// How far before the end, or before an open value, a name can start.
const MOST_BEFORE: usize = 512;
/// The longest name with the signs after it.
const LONGEST_NAME: usize = 256;
/// How far before the end a private key can start.
const LONGEST_PRIVATE_KEY: usize = 16384;
/// How much of the text that is clear is read again with the new text.
const MOST_AGAIN: usize = 1024;

/// What can come next in a word. If one of them makes the word a key, the word waits.
const NEXT: [&str; 6] = [
    REST_OF_KEY,
    ".Q7mZ2xW9rT4kL8vB3nH6pD1sF5gJ0cYa8Kd2LmP4",
    ":Q7mZ2xW9rT4kL8vB3nH6pD1sF5gJ0cYa8Kd2LmP4",
    "-Q7mZ2xW9rT4kL8vB3nH6pD1sF5gJ0cYa8Kd2LmP4",
    "_Q7mZ2xW9rT4kL8vB3nH6pD1sF5gJ0cYa8Kd2LmP4",
    "@example.com/",
];
/// Random letters of no real key.
const REST_OF_KEY: &str = "Q7mZ2xW9rT4kL8vB3nH6pD1sF5gJ0cYa8Kd2LmP4";
/// The starts of keys that have a rule of their own. They can also follow a letter.
const OTHER_STARTS: [&str; 4] = ["eyJ", "LS0tLS1CRUdJTi", "AGE-SECRET-KEY-1", "mfa."];
const START_OF_PRIVATE_KEY: &str = "-----BEGIN";
const WHITE_SPACE: [char; 4] = [' ', '\t', '\r', '\n'];

/// A reply after a part of it was hidden.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Growing {
    pub text: String,
    /// How many bytes at the start of the text are clear, and can be shown.
    pub clear: usize,
}

impl Outgoing<'_> {
    /// Hides the keys in the clear part of a reply that still grows. `shown` is the clear part of the last time. This
    /// part never changes any more. With `is_whole`, no more text comes.
    #[must_use]
    pub fn redact_growing(&self, text: &str, shown: &str, is_whole: bool) -> Growing {
        self.redactor.prefixes_of_growing();
        let shown = if text.starts_with(shown) {
            shown.len()
        } else {
            0
        };
        let clear = if is_whole {
            text.len()
        } else {
            // After an error, the new text waits for the end.
            self.end_of_clear(text).unwrap_or_default().max(shown)
        };
        let unchanged = |clear| Growing {
            text: text.to_owned(),
            clear,
        };
        if shown == clear && shown > 0 {
            return unchanged(clear);
        }
        let mut start = start_again(text, shown);
        if is_whole {
            start = start.min(start_of_line(text, shown));
        }
        if clear <= start {
            return unchanged(clear);
        }
        let new = self.redact_until_stable(&text[start..clear]);
        // The new text would change a part that the person has seen already.
        if !is_whole && !new.starts_with(&text[start..shown]) {
            return unchanged(shown);
        }
        Growing {
            clear: start + new.len(),
            text: [&text[..start], &new, &text[clear..]].concat(),
        }
    }

    /// Hides keys until nothing changes any more. For some keys, a second search also hides the kind of the key.
    #[must_use]
    pub fn redact_until_stable(&self, text: &str) -> String {
        let mut text = text.to_owned();
        for _ in 0..4 {
            let again = self.redact(&text);
            if again == text {
                break;
            }
            text = again;
        }
        text
    }

    /// Where the part ends that can no longer become a key.
    fn end_of_clear(&self, text: &str) -> Result<usize> {
        let mut end = text.len();
        let word = start_of_word(text);
        if word < end && self.last_word_can_be_key(text, word)? {
            end = word;
        }
        if let Some(start) = open_value(text)? {
            end = end.min(start);
        }
        let first = back(text, LONGEST_PRIVATE_KEY);
        if let Some(start) = open_putty_key(text, first)? {
            end = end.min(start);
        }
        if let Some(start) = split_word(text)
            && start < end
        {
            let word = &text[start..];
            let next = self.redact(&[word, REST_OF_KEY].concat());
            if next != self.redact(word) + REST_OF_KEY {
                end = start;
            }
        }
        // The clear part cannot end in an open value either. Without its name, a value is no key any more.
        loop {
            let last = end;
            if let Some(start) = open_value(&text[..end])? {
                end = end.min(start);
            }
            if let Some(start) = open_private_key(text, first, end)? {
                end = end.min(start);
            }
            if end == last {
                return Ok(end);
            }
        }
    }

    fn last_word_can_be_key(&self, text: &str, word: usize) -> Result<bool> {
        let last = back(text, MOST_BEFORE);
        let start = if word >= last {
            word
        } else {
            // In a word that is longer than all keys, no key goes across one of these signs.
            let is_in_key = |sign: char| sign.is_ascii_alphanumeric() || matches!(sign, '_' | '-');
            match text[last..].find(|sign| !is_in_key(sign)) {
                Some(at) => last + at,
                None => return Ok(true),
            }
        };
        let before = |at| start_of_line(text, at).max(back(&text[..at], MOST_BEFORE));
        if self.can_be_key(&text[before(start)..start], &text[start..])? {
            return Ok(true);
        }
        let first = word..forward(text, word, MOST_BEFORE);
        Ok(start > word && self.can_be_key(&text[before(word)..word], &text[first])?)
    }

    /// If a word that still grows is a key, or can become one.
    fn can_be_key(&self, before: &str, word: &str) -> Result<bool> {
        /// The first part of a key of Zhipu.
        static NUMBER: LazyLock<Pattern> =
            LazyLock::new(|| anywhere(r"(?<![A-Za-z0-9_.-])[0-9a-f]{8,32}\Z", Flags::NONE));
        if OTHER_STARTS.iter().any(|start| word.contains(start)) || NUMBER.is_match(word)? {
            return Ok(true);
        }
        let clean = without_noise(word)?;
        if self.has_start(word) || clean != word && self.has_start(&clean) {
            return Ok(true);
        }
        let text = [before, word].concat();
        let hidden = self.redact(&text);
        Ok(hidden != text && !hidden.ends_with(word)
            || NEXT
                .iter()
                .any(|next| self.redact(&[&text, *next].concat()) != [&hidden, *next].concat()))
    }

    /// If a word has the start of a key, or ends with the first letters of one.
    fn has_start(&self, word: &str) -> bool {
        let prefixes = self.redactor.prefixes_of_growing();
        let starts = || prefixes.starts().iter().map(String::as_str);
        let is_alone = |at: usize| !word[..at].ends_with(|sign: char| sign.is_ascii_alphanumeric());
        let has_whole = starts().any(|start| word.match_indices(start).any(|(at, _)| is_alone(at)));
        has_whole
            || word.char_indices().any(|(at, _)| {
                let end = &word[at..];
                let is_after_letter = word[..at].ends_with(|sign| is_word(sign) && sign != '_');
                // A number alone can be the start of a key of Google, whose first letters can be seen anyway.
                !is_after_letter
                    && !end.bytes().all(|byte| byte.is_ascii_digit())
                    && starts()
                        .chain(OTHER_STARTS)
                        .any(|start| start.starts_with(end))
            })
    }
}

fn start_of_word(text: &str) -> usize {
    text.rfind(WHITE_SPACE).map_or(0, |at| at + 1)
}

/// The start of the line that has the place `at`.
fn start_of_line(text: &str, at: usize) -> usize {
    text[..at].rfind('\n').map_or(0, |at| at + 1)
}

/// Where to start again after the part that the person has seen: at the start of its line, if this is not too far.
fn start_again(text: &str, shown: usize) -> usize {
    let first = back(&text[..shown], MOST_AGAIN);
    if let Some(at) = text[first..shown].rfind('\n') {
        first + at + 1
    } else if first == 0 {
        0
    } else {
        text[..first].rfind([' ', '\t']).map_or(0, |at| at + 1)
    }
}

/// The start of a word at the end of the text that signs without a picture cut in parts.
fn split_word(text: &str) -> Option<usize> {
    let is_noise = |sign: char| {
        matches!(
            sign,
            '\0'..='\x1f' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202f}' | '\u{2060}' | '\u{feff}'
        )
    };
    let is_in_key = |sign: char| {
        is_noise(sign) || sign.is_ascii_alphanumeric() || matches!(sign, '_' | '.' | '/' | '-')
    };
    let first = back(text, MOST_BEFORE);
    text.ends_with(is_noise)
        .then(|| first + text[first..].trim_end_matches(is_in_key).len())
}

/// Where a private key starts that has no end before `end`.
fn open_private_key(text: &str, first: usize, end: usize) -> Result<Option<usize>> {
    static START: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"-----BEGIN(?:[A-Z0-9 ]*-{0,4}\Z|[A-Z0-9 ]*PRIVATE KEY[A-Z ]*-----)",
            Flags::NONE,
        )
    });
    static END: LazyLock<Pattern> =
        LazyLock::new(|| anywhere("-----END[A-Z0-9 ]*-----", Flags::NONE));
    let mut from = first;
    while let Some(found) = START.find(text, from)? {
        let start = found.place(0);
        if start.start >= end {
            break;
        }
        let close = END.find(text, start.end)?;
        if close.is_none_or(|close| close.place(0).end > end) {
            return Ok(Some(start.start));
        }
        from = start.end;
    }
    // The first signs of a private key. In a line with more `-`, they are a part of its end.
    let is_in_line = |sign: char| sign.is_ascii_uppercase() || sign.is_ascii_digit() || sign == '-';
    let begins = (1..=START_OF_PRIVATE_KEY.len()).rev().find_map(|length| {
        let before = text.strip_suffix(&START_OF_PRIVATE_KEY[..length])?;
        (!before.ends_with(is_in_line)).then_some(before.len())
    });
    Ok(begins)
}

/// Where the lines of a key of `PuTTY` start that go to the end of the text.
fn open_putty_key(text: &str, first: usize) -> Result<Option<usize>> {
    static LINES: LazyLock<Pattern> = LazyLock::new(|| {
        whole(
            concat!(
                r"Private-Lines:[ \t]*\d*[ \t]*",
                r"(?:(?:\r?\n|\\r\\n|\\n)[ \t]*(?:\d+[|:\t][ \t]*)?[A-Za-z0-9+/=]*[ \t]*)*"
            ),
            Flags::NONE,
        )
    });
    let Some(at) = text[first..].rfind("Private-Lines:") else {
        return Ok(None);
    };
    let start = first + at;
    Ok(LINES.is_match(&text[start..])?.then_some(start))
}

/// The names whose value is a key. Each is a pattern for the name and an open value.
fn open_values() -> [String; 7] {
    const WORD: &str = concat!(
        r"(?:key|token|secret|passw(?:or)?d|pass(?:phrase)?|pwd|pw|credentials?|auth\w*|cookie|sig\w*",
        "|bearer)"
    );
    /// A value in open quotes, or a word.
    const VALUE: &str = r#"(?:\\?"[^"\n]*|\\?'[^'\n]*|\S*)"#;
    /// In a command, it can have more than one line.
    const OF_COMMAND: &str =
        r#"(?:\\?"(?:\\[\s\S]|[^"\\]){0,512}\\?|\\?'(?:'\\''|[^']){0,512}|\S*)"#;
    [
        r"\b(?:proxy-)?authorization\s*(?::\s*(?:\S+[ \t]+)?\S*)?".to_owned(),
        r"\bbearer\s*\S*".to_owned(),
        [
            r"(?<![\w-])-{1,2}[\w-]*",
            WORD,
            r"[\w-]*(?:\s*=\s*|\s+)",
            OF_COMMAND,
        ]
        .concat(),
        [r"(?<![\w-])-p\s+", OF_COMMAND].concat(),
        [
            r#"(?<![\w.-])\\?["']?[\w.-]*"#,
            WORD,
            r#"[\w.-]*\\?["']?\s*(?:[:=]\s*"#,
            VALUE,
            ")?",
        ]
        .concat(),
        // A later `host=` makes this a connection text.
        r"\b(?:password|pwd)[ \t]*=[^\n]*".to_owned(),
        r"\b(?:set-)?cookie:[ \t]*(?:[^\s;]+;[ \t]*)*\S*".to_owned(),
    ]
}

/// Where the first open value starts that goes to the end of the text, with its name.
fn open_value(text: &str) -> Result<Option<usize>> {
    static TO_THE_END: LazyLock<Pattern> = LazyLock::new(|| {
        let to_the_end = open_values().map(|value| value + r"\Z").join("|");
        anywhere(&to_the_end, Flags::IGNORE_CASE)
    });
    static START: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(&open_values().join("|"), Flags::IGNORE_CASE));
    let last = back(text, MOST_BEFORE);
    let mut best = TO_THE_END
        .find(text, last)?
        .map(|found| found.place(0).start);
    // The value can be longer than this. Then its name is before the place where the value can start.
    for start in starts_of_value(text)? {
        let mut from = back(&text[..start], MOST_BEFORE);
        let until = forward(text, start, 1).min(last);
        let end = forward(text, until, LONGEST_NAME);
        while from < until {
            let Some(name) = START.find(&text[..end], from)? else {
                break;
            };
            let name = name.place(0).start;
            if name >= until {
                break;
            }
            if TO_THE_END.find_at(text, name)?.is_some() {
                best = Some(best.map_or(name, |best| best.min(name)));
                break;
            }
            from = forward(text, name, 1);
        }
    }
    Ok(best)
}

/// Where the value at the end of the text can start.
fn starts_of_value(text: &str) -> Result<Vec<usize>> {
    static WITH_SPACES: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"\b(?:(?:set-)?cookie:|(?:password|pwd)[ \t]*=)",
            Flags::IGNORE_CASE,
        )
    });
    let line = start_of_line(text, text.len());
    let word = start_of_word(text);
    let mut starts = vec![word];
    // A `=` at the end can fill up the value.
    let equals = text[word..].trim_end_matches('=').rfind('=');
    let sign = equals.max(text[word..].rfind(':'));
    starts.extend(sign.map(|at| word + at));
    let quotes = ['"', '\''].map(|quote| text[line..].rfind(quote));
    starts.extend(quotes.iter().flatten().map(|at| line + at));
    let mut from = line;
    let mut last = None;
    while let Some(found) = WITH_SPACES.find(text, from)? {
        last = Some(found.place(0).start);
        from = found.place(0).end;
    }
    starts.extend(last);
    Ok(starts)
}
