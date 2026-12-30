//! Keys that signs without a picture cut in two, such as a line end or the color of a terminal.

use std::{collections::BTreeSet, ops::Range, sync::LazyLock};

use super::{Prefixes, is_only_a_name, joined, matches};
use crate::{
    mask::Hide,
    pattern::{Flags, Pattern, Result, anywhere},
};

/// A text without its signs that have no picture.
struct Clean {
    text: String,
    /// For each byte of the first text, if it is not in the clean one.
    is_noise: Vec<bool>,
    /// For each byte of the clean text, its place in the first one.
    places: Vec<usize>,
}

impl Clean {
    fn new(text: &str) -> Result<Self> {
        let mut clean = Self {
            text: String::with_capacity(text.len()),
            is_noise: vec![false; text.len()],
            places: Vec::with_capacity(text.len()),
        };
        let mut at = 0;
        while let Some(sign) = text[at..].chars().next() {
            let end = at + sign.len_utf8();
            let command = end_of_command(text, at, sign)?;
            if command.is_some() || is_noise(sign) {
                let end = command.unwrap_or(end);
                clean.is_noise[at..end].fill(true);
                at = end;
            } else {
                clean.text.push(sign);
                clean.places.extend(at..end);
                at = end;
            }
        }
        Ok(clean)
    }

    /// The part of the first text at `place`, without the noise.
    fn part(&self, text: &str, place: Range<usize>) -> String {
        text[place.clone()]
            .char_indices()
            .filter(|(at, _)| !self.is_noise[place.start + at])
            .map(|(_, sign)| sign)
            .collect()
    }
}

/// The text without the noise in it.
pub(crate) fn without_noise(text: &str) -> Result<String> {
    Ok(Clean::new(text)?.text)
}

fn is_noise(sign: char) -> bool {
    matches!(
        sign,
        '\0'..='\x1f'
            | '\x7f'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202f}'
            | '\u{2060}'
            | '\u{feff}'
    )
}

/// The end of a command for a terminal that starts at `at`, such as the one for a color.
fn end_of_command(text: &str, at: usize, sign: char) -> Result<Option<usize>> {
    static COMMAND: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            concat!(
                r"(?:\x1b\[|\x9b)[\x30-\x3f]*[\x20-\x2f]*[\x40-\x7e]",
                r"|\x1b(?:[\x20-\x2f]+[\x30-\x7e]|[NO][^\x00-\x1f\x7f]|[78=>M])"
            ),
            Flags::NONE,
        )
    });
    if !matches!(sign, '\x1b' | '\u{9b}') {
        return Ok(None);
    }
    Ok(COMMAND.find_at(text, at)?.map(|found| found.place(0).end))
}

/// Hides each key that has noise in it.
pub(super) fn redact(prefixes: &Prefixes, text: String, hide: Hide<'_>) -> Result<String> {
    if !text.contains(|sign| is_noise(sign) || sign == '\u{9b}') {
        return Ok(text);
    }
    let clean = Clean::new(&text)?;
    let mut split = places(prefixes, &text, &clean, false)?;
    split.append(&mut places(prefixes, &text, &clean, true)?);
    if split.is_empty() {
        return Ok(text);
    }
    let starts: BTreeSet<usize> = split.iter().map(|place| place.start).collect();
    // A key without noise that shares a part with one of these places would lose its start here.
    let mut all = split;
    for found in matches(&prefixes.anywhere, &text)? {
        if !is_only_a_name(&found, found.group(1)) {
            all.push(found.place(1));
        }
    }
    let mut changed = String::with_capacity(text.len());
    let mut end = 0;
    for place in joined(all) {
        if starts.range(place.clone()).next().is_some() {
            changed.push_str(&text[end..place.start]);
            changed.push_str(&hide.hide(&clean.part(&text, place.clone())));
            end = place.end;
        }
    }
    changed.push_str(&text[end..]);
    Ok(changed)
}

/// Where the text has a key of the clean text.
fn places(
    prefixes: &Prefixes,
    text: &str,
    clean: &Clean,
    also_after_sign: bool,
) -> Result<Vec<Range<usize>>> {
    let pattern = if also_after_sign {
        &prefixes.anywhere
    } else {
        &prefixes.alone
    };
    let mut places = Vec::new();
    for found in matches(pattern, &clean.text)? {
        let key = found.place(1);
        let start = clean.places[key.start];
        let mut end = clean.places[key.end - 1] + 1;
        let span = &text[start..end];
        let line_end = span.find(['\n', '\r']);
        if also_after_sign {
            let first = span.find(['\t', '\n', '\r']).unwrap_or(span.len());
            if is_only_a_name(&found, &clean.part(text, start..start + first)) {
                continue;
            }
        }
        // A whole key and the line after it are not one key. Without the next line, it is a key with noise only if
        // the noise is in the line, or directly before it.
        if let Some(line_end) = line_end
            && prefixes.alone.is_match(span)?
        {
            let last = clean
                .places
                .partition_point(|place| *place < start + line_end);
            end = clean.places[last - 1] + 1;
            let has_noise = start > 0 && clean.is_noise[start - 1]
                || clean.is_noise[start..end].contains(&true);
            if !has_noise || !prefixes.whole.is_match(&clean.text[key.start..last])? {
                continue;
            }
        }
        // A `=` can only fill up the end of a key. After the key, it makes the key a name.
        let is_in_key = |sign: char| sign.is_ascii_alphanumeric() || "_-.+/".contains(sign);
        let is_one_key = text[start..end]
            .trim_end_matches('=')
            .char_indices()
            .all(|(at, sign)| clean.is_noise[start + at] || is_in_key(sign));
        if is_one_key && !text[end..].starts_with('=') {
            places.push(start..end);
        }
    }
    Ok(places)
}
