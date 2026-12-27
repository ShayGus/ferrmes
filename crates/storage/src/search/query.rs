//! The text of a search: what the user wrote, and what the indexes of `SQLite` take.
//!
//! The rules are those of `search.py` of Hermes (MIT, see `test-kit/HERMES-LICENSE`), which has them as patterns of
//! Python.

use crate::hermes_format::{is_whitespace, is_word};

/// A longer text loses its end, so that each search ends soon.
const MOST_CHARS: usize = 2048;
/// These signs have a meaning for the index, and a user does not know it.
const SPECIAL: &str = r#"+{}():"^@/#&|~[]<>,;!?$=\'"#;
/// The substring index knows no part of a word that is shorter.
const SUBSTRING_CHARS: usize = 3;

/// The query for the index, without the parts that it does not understand. Text in quotes stays as it is.
pub(super) fn sanitized(text: &str) -> String {
    let text: String = text.chars().take(MOST_CHARS).collect();
    let mut quoted = Vec::new();
    let mut query = String::new();
    let mut rest = text.as_str();
    while let Some((before, after)) = rest.split_once('"')
        && let Some((inside, after)) = after.split_once('"')
    {
        query += before;
        query += &place_of(quoted.len());
        quoted.push(format!("\"{inside}\""));
        rest = after;
    }
    query += rest;
    let mut query = query.replace(|sign| SPECIAL.contains(sign), " ");
    if !has_cjk(&query) {
        query = query.replace('%', " ");
    }
    let query = without_loose_stars(&query);
    let query = without_operators_at_ends(&query);
    let mut query = with_quoted_names(query);
    for (number, quoted) in quoted.iter().enumerate() {
        query = query.replace(&place_of(number), quoted);
    }
    query.trim_matches(is_whitespace).to_owned()
}

/// Stands for a text in quotes until the end. The user can write such a sign too, and it gets the text as well.
fn place_of(number: usize) -> String {
    format!("\0Q{number}\0")
}

/// A star after a word stands for its possible ends. One star says that, and a star without a word is an error.
fn without_loose_stars(query: &str) -> String {
    let mut before = None;
    query
        .chars()
        .filter(|sign| {
            let before = before.replace(*sign);
            *sign != '*' || before.is_some_and(|before| before != '*' && !is_whitespace(before))
        })
        .collect()
}

fn without_operators_at_ends(query: &str) -> &str {
    let query = query.trim_matches(is_whitespace);
    let start = query.find(|sign| !is_word(sign)).unwrap_or(query.len());
    let query = if is_operator(&query[..start]) {
        query[start..].trim_matches(is_whitespace)
    } else {
        query
    };
    match query.rfind(is_whitespace) {
        Some(end) if is_operator(query[end..].trim_start_matches(is_whitespace)) => {
            query[..end].trim_end_matches(is_whitespace)
        }
        _ => query,
    }
}

/// Puts quotes around names such as `chat-send`, `P2.2` and `my_app`. The index splits them into words, and the quotes
/// keep these together.
fn with_quoted_names(query: &str) -> String {
    let mut result = String::new();
    let mut rest = query;
    while let Some(start) = rest.find(is_word) {
        let (before, from_word) = rest.split_at(start);
        let (name, after) = from_word.split_at(length_of_name(from_word));
        result += before;
        let has_parts = name.contains(['.', '-'])
            || name
                .char_indices()
                .any(|(place, sign)| sign == '_' && place > 0 && place + 1 < name.len());
        if has_parts {
            result.extend(["\"", name, "\""]);
        } else {
            result += name;
        }
        rest = after;
    }
    result + rest
}

/// The words at the start of the text, with one point or one line between each two.
fn length_of_name(text: &str) -> usize {
    let mut end = 0;
    loop {
        let word = &text[end..];
        end += word.find(|sign| !is_word(sign)).unwrap_or(word.len());
        match text[end..].strip_prefix(['.', '-']) {
            Some(next) if next.starts_with(is_word) => end += 1,
            _ => return end,
        }
    }
}

fn is_operator(token: &str) -> bool {
    ["AND", "OR", "NOT"]
        .iter()
        .any(|operator| token.eq_ignore_ascii_case(operator))
}

/// `text.split()` of Python.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(is_whitespace).filter(|word| !word.is_empty())
}

/// What is between the outer quotes.
pub(super) fn bare(query: &str) -> &str {
    query.trim_matches('"').trim_matches(is_whitespace)
}

pub(super) fn terms(query: &str) -> Vec<&str> {
    words(query).filter(|word| !is_operator(word)).collect()
}

/// Puts quotes around each word, so that no sign in it has a meaning.
pub(super) fn quoted(query: &str) -> String {
    let words = words(query).map(|word| {
        if is_operator(word) {
            word.to_owned()
        } else {
            format!("\"{}\"", word.replace('"', "\"\""))
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// A program can put a star after each word. The searches for Chinese text would look for the star itself.
pub(super) fn without_end_stars(query: &str) -> String {
    if !query.contains('*') {
        return query.to_owned();
    }
    let words = words(query).map(|word| match word.trim_end_matches('*') {
        "" => word,
        start => start,
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Whether the substring index can find each of the words.
pub(super) fn has_only_long_terms(query: &str) -> bool {
    let terms = terms(bare(query));
    !terms.is_empty()
        && terms
            .iter()
            .all(|term| term.chars().count() >= SUBSTRING_CHARS)
}

/// The same for Chinese text. A word with some of its letters needs three of them.
pub(super) fn has_only_long_cjk_terms(query: &str) -> bool {
    let count = |text: &str| text.chars().filter(|sign| is_cjk(*sign)).count();
    let is_short = |term: &&str| (1..SUBSTRING_CHARS).contains(&count(term));
    count(query) >= SUBSTRING_CHARS && !terms(query).iter().any(is_short)
}

pub(super) fn has_cjk(text: &str) -> bool {
    text.contains(is_cjk)
}

/// Letters of Chinese, Japanese and Korean, and their punctuation. The word index has no words of these languages.
fn is_cjk(sign: char) -> bool {
    matches!(
        u32::from(sign),
        0x4E00..=0x9FFF
            | 0x3400..=0x4DBF
            | 0x2_0000..=0x2_A6DF
            | 0x3000..=0x30FF
            | 0xAC00..=0xD7AF
    )
}

/// The words of a query. A text in quotes is one of them, with its quotes.
fn tokens(mut text: &str) -> impl Iterator<Item = &str> {
    std::iter::from_fn(move || {
        text = text.trim_start_matches(is_whitespace);
        let in_quotes = text.strip_prefix('"').and_then(|inside| inside.find('"'));
        let end = match in_quotes {
            Some(length @ 1..) => length + 2,
            _ => text.find(is_whitespace).unwrap_or(text.len()),
        };
        let (token, rest) = text.split_at(end);
        text = rest;
        (!token.is_empty()).then_some(token)
    })
}

/// What the messages must contain for this word.
fn term(token: &str) -> &str {
    token
        .trim_matches('"')
        .trim_matches('*')
        .trim_matches(is_whitespace)
}

/// A query for messages with one of the words. `None` if the user said which words count, or if there is only one.
pub(super) fn any_of(query: &str) -> Option<String> {
    let mut words = Vec::new();
    for token in tokens(query) {
        let is = |word| token.eq_ignore_ascii_case(word);
        if is("OR") || is("NOT") {
            return None;
        }
        if !is("AND") {
            words.push(token);
        }
    }
    (words.len() >= 2).then(|| words.join(" OR "))
}

/// The words of a query as parts of a text, for a search without an index.
pub(super) fn parts(query: &str) -> Vec<&str> {
    let is_operator = |term: &str| is_operator(term) || term.eq_ignore_ascii_case("NEAR");
    tokens(query)
        .map(term)
        .filter(|term| !term.is_empty() && !is_operator(term))
        .collect()
}

/// A part of a text that a message must have, or must not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Part<'a> {
    pub(super) text: &'a str,
    pub(super) is_excluded: bool,
}

/// The query as groups, for a search without an index. A message must fit all parts of one group.
pub(super) fn groups(query: &str) -> Vec<Vec<Part<'_>>> {
    let mut groups = vec![Vec::new()];
    let mut is_excluded = false;
    for token in tokens(query) {
        let is = |word| token.eq_ignore_ascii_case(word);
        if is("OR") {
            groups.push(Vec::new());
            is_excluded = false;
        } else if is("NOT") {
            is_excluded = true;
        } else if !is("AND")
            && !is("NEAR")
            && let text = term(token)
            && !text.is_empty()
            && let Some(group) = groups.last_mut()
        {
            group.push(Part { text, is_excluded });
            is_excluded = false;
        }
    }
    groups.retain(|group| group.iter().any(|part| !part.is_excluded));
    groups
}
