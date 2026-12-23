//! Finds an answer in which the model says the same thing again and again.
//!
//! The rules are those of `agent/repetition_guard.py` in Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::collections::HashMap;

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

/// Whether repeats fill at least half of the text.
pub(super) fn fills(text: &str) -> bool {
    let letters: Vec<char> = text.chars().collect();
    letters.len() >= SHORTEST_TEXT
        && (one_line_fills(text, letters.len())
            || one_window_fills(&letters)
            || one_long_part_fills(&letters))
}

fn one_line_fills(text: &str, length: usize) -> bool {
    let mut counts = HashMap::<&str, usize>::new();
    for line in text.split(LINE_BREAKS).map(str::trim) {
        *counts.entry(line).or_default() += 1;
    }
    counts
        .iter()
        .any(|(line, &count)| count >= FEWEST_REPEATS && 2 * count * line.chars().count() >= length)
}

/// Also finds repeats that are not the same everywhere, for example because of a counter.
fn one_window_fills(letters: &[char]) -> bool {
    let needed = letters.len().div_ceil(2 * WINDOW).max(FEWEST_REPEATS);
    let mut counts = HashMap::<&[char], usize>::new();
    letters.windows(WINDOW).any(|window| {
        let count = counts.entry(window).or_default();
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
