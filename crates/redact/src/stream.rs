//! Hides the known keys in a text that comes in parts.
//!
//! Who keeps only the start and the end of an output would cut a key in two, and no part of a key is found any more.
//! So the keys go before the cut. The rules are the ones of `agent/redaction/exact_stream.py` in Hermes Agent v1.0.8.

use std::{ops::Range, sync::Arc};

use crate::known::{KnownSecrets, hide_all};

/// Hides the known keys in a stream. It holds the end of the stream back while this end can be the start of a key.
#[derive(Debug)]
pub struct StreamRedactor {
    known: Arc<KnownSecrets>,
    held: String,
}

impl StreamRedactor {
    #[must_use]
    pub fn new(known: Arc<KnownSecrets>) -> Self {
        Self {
            known,
            held: String::new(),
        }
    }

    /// Adds a part, and gives the text in which no later part can complete a key.
    #[must_use]
    pub fn feed(&mut self, part: &str) -> String {
        self.held.push_str(part);
        let text = &self.held;
        let (cut, clear) = self.known.with_all(|values| {
            let held = values.iter().map(|(value, _)| length_of_start(text, value));
            let cut = text.len() - held.max().unwrap_or_default();
            let cut = start_of_key_at(text, values, cut);
            (cut, hide_all(text[..cut].to_owned(), values))
        });
        self.held.drain(..cut);
        clear
    }

    /// The rest, when the stream has ended.
    #[must_use]
    pub fn finish(&mut self) -> String {
        let rest = std::mem::take(&mut self.held);
        self.known.redact(&rest)
    }

    /// The text that is held back now. It can have the start of a key.
    #[must_use]
    pub fn held_back(&self) -> &str {
        &self.held
    }
}

/// The length of the longest end of `text` with which `value` starts, but not the whole value.
fn length_of_start(text: &str, value: &str) -> usize {
    let longest = text.len().min(value.len().saturating_sub(1));
    (1..=longest)
        .rev()
        .find(|length| {
            value.is_char_boundary(*length)
                && text.as_bytes().ends_with(&value.as_bytes()[..*length])
        })
        .unwrap_or_default()
}

/// If the text at `cut` is inside of a key, the start of this key. Else `cut`.
///
/// Each value hides its places from left to right, and never inside of a place of a longer value. So a value such as
/// `12341234` in many `1234` does not move the cut back to the start of the text.
fn start_of_key_at(text: &str, values: &[(&str, &'static str)], cut: usize) -> usize {
    // Sorted, and without a common part.
    let mut places: Vec<Range<usize>> = Vec::new();
    for (value, _) in values {
        let mut from = 0;
        while let Some(found) = text[from..].find(value) {
            let place = from + found..from + found + value.len();
            if place.start >= cut {
                break;
            }
            let after = places.partition_point(|other| other.start < place.end);
            if after > 0 && places[after - 1].end > place.start {
                let sign = text[place.start..].chars().next().map_or(1, char::len_utf8);
                from = place.start + sign;
                continue;
            }
            if cut < place.end {
                return place.start;
            }
            from = place.end;
            places.insert(after, place);
        }
    }
    cut
}
