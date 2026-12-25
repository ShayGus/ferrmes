//! Finds an answer in which the model says the same thing again and again.
//!
//! The rules are those of `agent/repetition_guard.py` in Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::collections::{HashMap, HashSet};

/// A shorter text can repeat itself for a good reason. All lengths are in characters.
const SHORTEST_TEXT: usize = 400;
/// People and models do not write so much text two times by chance.
const WINDOW: usize = 60;
const FEWEST_REPEATS: usize = 5;
/// Where `str.splitlines` of Python starts a new line.
const LINE_BREAKS: [char; 10] = [
    '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}',
];
/// The places in the text from which the search for a long repeated part starts.
const PLACES: usize = 32;
const MATCHES_FOR_EACH_PLACE: usize = 8;

/// From this length on, the gateway also discards an answer that is complete. A person can ask for a shorter
/// text with many repeats.
pub(super) const RUNAWAY_LENGTH: usize = 16_000;
/// A look at an answer that still comes reads only this much of its end.
const LAST_PART: usize = 4 * RUNAWAY_LENGTH;

/// Looks at a text while it comes from the model, because a model that repeats itself may never end.
pub(super) struct Watch {
    /// The end of the text.
    last_part: String,
    length: usize,
    next_look: usize,
}

impl Watch {
    pub(super) fn new() -> Self {
        Self {
            last_part: String::new(),
            length: 0,
            next_look: RUNAWAY_LENGTH,
        }
    }

    pub(super) fn is_empty(&self) -> bool {
        self.length == 0
    }

    /// Adds a part of the text. Returns whether the text now only repeats itself.
    pub(super) fn add(&mut self, part: &str) -> bool {
        self.last_part += part;
        self.length += part.chars().count();
        if self.length < self.next_look {
            return false;
        }
        self.next_look = self.length + self.length.min(LAST_PART);
        if let Some((start, _)) = self.last_part.char_indices().nth_back(LAST_PART - 1) {
            self.last_part.drain(..start);
        }
        only_repeats(&self.last_part)
    }
}

/// Whether the text is a few things again and again. A list in which each line is different is not, also when
/// its lines have a long part in common.
pub(super) fn only_repeats(text: &str) -> bool {
    if !fills(text) {
        return false;
    }
    let lines: Vec<&str> = lines(text).filter(|line| !line.is_empty()).collect();
    let different: HashSet<&str> = lines.iter().copied().collect();
    lines.len() < FEWEST_REPEATS || 2 * different.len() <= lines.len()
}

/// Whether repeats fill at least half of the text.
pub(super) fn fills(text: &str) -> bool {
    let letters: Vec<char> = text.chars().collect();
    letters.len() >= SHORTEST_TEXT
        && (one_line_fills(text, letters.len())
            || one_window_fills(text, letters.len())
            || one_long_part_fills(&letters))
}

fn one_line_fills(text: &str, length: usize) -> bool {
    let mut counts = HashMap::<&str, usize>::new();
    for line in lines(text) {
        *counts.entry(line).or_default() += 1;
    }
    counts
        .iter()
        .any(|(line, &count)| count >= FEWEST_REPEATS && 2 * count * line.chars().count() >= length)
}

fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(LINE_BREAKS).map(str::trim)
}

/// Also finds repeats that are not the same everywhere, for example because of a counter.
fn one_window_fills(text: &str, length: usize) -> bool {
    let needed = length.div_ceil(2 * WINDOW).max(FEWEST_REPEATS);
    let starts = text.char_indices().map(|(start, _)| start);
    let ends = starts.clone().skip(WINDOW).chain([text.len()]);
    let mut counts = HashMap::<&str, usize>::with_capacity(length);
    starts.zip(ends).any(|(start, end)| {
        let count = counts.entry(&text[start..end]).or_default();
        *count += 1;
        *count >= needed
    })
}

/// Also finds long parts. Each window of a long part comes too seldom to count.
fn one_long_part_fills(letters: &[char]) -> bool {
    let last = letters.len() - WINDOW;
    let step = last.div_ceil(PLACES - 1).max(1);
    let places = (0..last).step_by(step).chain([last]);
    for place in places {
        let window = &letters[place..place + WINDOW];
        let matches = (place + 1..=last).filter(|&other| letters[other..].starts_with(window));
        for other in matches.take(MATCHES_FOR_EACH_PLACE) {
            let run = length_of_run(letters, place, other - place);
            if run >= FEWEST_REPEATS * (other - place) && 2 * run >= letters.len() {
                return true;
            }
        }
    }
    false
}

/// The length of the text around `place` that repeats itself after each `period`.
fn length_of_run(letters: &[char], place: usize, period: usize) -> usize {
    let repeats = |&start: &usize| letters[start] == letters[start + period];
    let before = (0..place).rev().take_while(repeats).count();
    let after = (place..letters.len() - period).take_while(repeats).count();
    before + after + period
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sentence that a model repeated until its limit. The cases are from
    /// `tests/agent/test_repetition_guard.py` in Hermes (MIT, see test-kit/HERMES-LICENSE).
    const ECHO: &str = "好，你幫我更改成 Google Gemini 4 31B。";

    fn numbered(count: u32, line: impl Fn(u32) -> String) -> String {
        (0..count).map(line).collect()
    }

    #[test]
    fn a_text_that_repeats_a_line_a_sentence_or_a_paragraph_is_found() {
        assert!(fills(
            &format!("We need to verify the model setting.\n{ECHO}\n").repeat(800)
        ));
        assert!(fills(&ECHO.repeat(2000)));
        let paragraph = numbered(150, |number| format!("{} ", number * number));
        assert!(paragraph.len() > 700);
        for count in [100, 1_000] {
            assert!(fills(&paragraph.repeat(count)));
        }
    }

    #[test]
    fn a_counter_or_other_text_around_the_repeats_does_not_hide_them() {
        assert!(fills(&numbered(200, |step| format!(
            "Step {step}: I will now carefully re-check the configuration file for the error again.\n"
        ))));
        let paragraph = "A deliberately long repeated paragraph has enough distinct text to make its period \
                         exceed the guard's minimum anchor length.\nIt also spans multiple lines, matching \
                         the real incident shape.\n";
        assert!(fills(&format!(
            "{}{}{}",
            "unique introduction ".repeat(20),
            paragraph.repeat(20),
            " unique ending".repeat(20)
        )));
    }

    /// The text between the repeated lines is different, so only the lines show the repeats.
    #[test]
    fn a_line_ends_where_it_ends_in_python() {
        // Python's str.splitlines ends a line at each of these characters.
        for line_break in [
            '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}',
            '\u{2029}',
        ] {
            let text = ["a", "b", "c", "d", "e"]
                .map(|letter| {
                    let (other, line) = (letter.repeat(30), "-".repeat(55));
                    format!("{line}{line_break}{other}{line_break}")
                })
                .concat();
            assert!(fills(&text), "{line_break:?}");
            assert!(!fills(&text.replace(line_break, " ")), "{line_break:?}");
        }
    }

    #[test]
    fn a_list_with_different_lines_does_not_only_repeat() {
        let row = |number| {
            format!("INSERT INTO a_table_with_a_very_long_name VALUES ({number}, 'the value');\n")
        };
        let list = numbered(100, row);
        assert!(fills(&list) && !only_repeats(&list));
        assert!(only_repeats(&row(1).repeat(100)));
        // Half of the lines are different.
        let mixed = numbered(50, row) + &row(1).repeat(50);
        assert!(only_repeats(&mixed) && !only_repeats(&(mixed + &row(50))));
        // Without lines, only the repeats count.
        assert!(only_repeats(&ECHO.repeat(100)));
    }

    /// The first look is after 16,000 characters. The text between two looks doubles, up to 64,000.
    #[test]
    fn a_watch_looks_again_and_again_at_the_end_of_a_text() {
        let looks = |normal_parts: u32| {
            let mut watch = Watch::new();
            let mut finds = move |number: &u32| {
                let part = match number {
                    number if *number > normal_parts => "é again\n".repeat(1_000),
                    number => numbered(1_000, |line| format!("{:07}\n", number * 1_000 + line)),
                };
                watch.add(&part)
            };
            (1..=40).filter(|number| finds(number)).collect::<Vec<_>>()
        };
        assert_eq!(looks(0), [2, 4, 8, 16, 24, 32, 40]);
        assert_eq!(looks(8), [16, 24, 32, 40]);
        // More than half of the last 64,000 characters are repeats.
        assert_eq!(looks(19), [24, 32, 40]);
        assert_eq!(looks(20), [32, 40]);
    }

    #[test]
    fn a_normal_or_short_text_is_not_found() {
        assert!(!fills(&numbered(1200, |number| format!(
            "Sentence number {number} describes a distinct topic with unique words such as \
             quasar-{number} and nebula-{number} to keep every window distinct. "
        ))));
        assert!(!fills(&"A. ".repeat(50)));
        assert!(!fills(""));
        let filler = numbered(3000, |number| format!("unique filler token {number} "));
        assert!(!fills(&format!(
            "{filler}{}",
            format!("\n{ECHO}\n").repeat(30)
        )));
    }
}
