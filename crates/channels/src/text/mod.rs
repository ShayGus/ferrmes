//! Changes a text so that a chat app can take it.

mod markdown;
mod split;
mod table;

pub use markdown::without_markdown;
pub use split::{TextUnit, split};

/// The first characters of a text.
pub(crate) fn first_characters(text: &str, count: usize) -> &str {
    let end = text.char_indices().nth(count);
    end.map_or(text, |(end, _)| &text[..end])
}

/// The last characters of a text.
pub(crate) fn last_characters(text: &str, count: usize) -> &str {
    let start = text.char_indices().rev().take(count).last();
    start.map_or("", |(start, _)| &text[start..])
}
