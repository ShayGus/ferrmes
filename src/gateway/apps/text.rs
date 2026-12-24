//! Texts that all chat apps handle in the same way.

use std::ops::Range;

use serde_json::Value;

use crate::gateway::{
    commands::loose::grouped,
    pattern::{Pattern, place},
    python::{first_letters, is_space, is_true, str_of},
};

/// `str(value or "")`.
pub(super) fn text_of(value: Option<&Value>) -> String {
    value
        .filter(|value| is_true(value))
        .map_or_else(String::new, str_of)
}

/// The number of letters, as `len(text)`.
pub(super) fn length(text: &str) -> usize {
    text.chars().count()
}

/// `text.rstrip()`.
pub(super) fn strip_end(text: &str) -> &str {
    text.trim_end_matches(is_space)
}

/// `text.lstrip()`.
pub(super) fn strip_start(text: &str) -> &str {
    text.trim_start_matches(is_space)
}

/// The ending of the name of a file with its dot, as `os.path.splitext(name)[1]`.
pub(super) fn ending(name: &str) -> &str {
    let name = &name[name.rfind('/').map_or(0, |at| at + 1)..];
    let name = name.trim_start_matches('.');
    name.rfind('.').map_or("", |at| &name[at..])
}

/// `html.escape(text)`.
pub(super) fn escape_html(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => result += "&amp;",
            '<' => result += "&lt;",
            '>' => result += "&gt;",
            '"' => result += "&quot;",
            '\'' => result += "&#x27;",
            letter => result.push(letter),
        }
    }
    result
}

/// A text that is not longer than the limit. A mark says how much is missing. It is
/// `agent.compression_marker:elide` of Hermes.
pub(super) fn elide(text: &str, limit: usize) -> String {
    let all = length(text);
    if all <= limit {
        return text.to_owned();
    }
    let Some(room) = limit
        .checked_sub(length(&mark(all, all)))
        .filter(|room| *room > 0)
    else {
        return mark(all, all);
    };
    let kept = strip_end(first_letters(text, room));
    format!("{kept}{}", mark(all - length(kept), all))
}

fn mark(missing: usize, all: usize) -> String {
    let [missing, all] =
        [missing, all].map(|size| grouped(i64::try_from(size).unwrap_or(i64::MAX)));
    format!(
        "⟪HERMES-CONTEXT-COMPRESSION: {missing} of {all} chars omitted here by Hermes's context compressor.⟫"
    )
}

/// The longest mark of [`elide`], for a text of less than one terabyte.
pub(super) fn longest_mark() -> usize {
    length(&mark(999_999_999_999, 999_999_999_999))
}

/// Where a reference such as `@diff` or `@file:notes.txt` can start.
static REFERENCE: Pattern = Pattern::new(
    r"(?<![\w/])@(?:(?:diff|staged)(?![\w-])|[A-Za-z][\w-]*:(?=\S|$)|(?:diff|staged)\b)",
    "",
);
static QUOTED: Pattern = Pattern::new(r#"(?:`[^`\n]+`|"[^"\n]+"|'[^'\n]+')(?::\d+(?:-\d+)?)?"#, "");

/// The text, but its references have another `@`, so that the agent does not open them. This is for a text that the
/// sender did not write.
pub(super) fn inert(text: &str) -> String {
    REFERENCE.replace(text, |found| found[0].replacen('@', "\u{ff20}", 1))
}

/// The same only for the references that touch one of these places. A place counts bytes.
pub(super) fn inert_within(text: &str, mut places: Vec<Range<usize>>) -> String {
    places.retain(|place| !place.is_empty());
    places.sort_by_key(|place| (place.start, place.end));
    let mut joined: Vec<Range<usize>> = Vec::new();
    for place in places {
        match joined.last_mut() {
            Some(last) if place.start < last.end => last.end = last.end.max(place.end),
            _ => joined.push(place),
        }
    }
    let (mut result, mut done) = (String::with_capacity(text.len()), 0);
    let mut places = joined.into_iter().peekable();
    let mut end_of_run = 0;
    for found in REFERENCE.all(text) {
        let start = place(&found);
        while places.next_if(|place| place.end <= start.start).is_some() {}
        let Some(next) = places.peek() else { break };
        let is_touched = next.start <= start.start || {
            let value = start.end;
            let after = text[value..].chars().next();
            let end = if !text[..value].ends_with(':') || after.is_none_or(is_space) {
                value
            } else if let Some(quoted) = QUOTED.fits_at(text, value) {
                place(&quoted).end
            } else {
                // Two references in one run of letters end at the same place, so it is searched one time.
                if value >= end_of_run {
                    let gap = text[value..].find(is_space);
                    end_of_run = gap.map_or(text.len(), |gap| value + gap);
                }
                end_of_run
            };
            next.start < end
        };
        if is_touched {
            result += &text[done..start.start];
            result.push('\u{ff20}');
            done = start.start + 1;
        }
    }
    result + &text[done..]
}

#[cfg(test)]
mod tests {
    use super::{elide, inert, inert_within, length};

    #[test]
    fn a_long_text_has_a_mark_and_fits() {
        assert_eq!(elide("short", 5), "short");
        let text = "word ".repeat(2000);
        let short = elide(&text, 500);
        assert!(length(&short) <= 500);
        assert!(short.contains("chars omitted here"));
        assert!(elide(&text, 3).starts_with('⟪'));
    }

    #[test]
    fn only_the_references_of_another_person_stay_text() {
        assert_eq!(
            inert("see @file:a.txt, a@diff and @diff"),
            "see ＠file:a.txt, a@diff and ＠diff"
        );
        let text = "@file:a.txt @file:b.txt";
        assert_eq!(
            inert_within(text, std::iter::once(8..9).collect()),
            "＠file:a.txt @file:b.txt"
        );
        assert_eq!(
            inert_within(text, std::iter::once(12..13).collect()),
            "@file:a.txt ＠file:b.txt"
        );
        assert_eq!(inert_within(text, Vec::new()), text);
    }
}
