//! The limits for pictures inside the text of a message. A chat with many pictures would otherwise stop the window of a
//! client. The text in the database stays as it is.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

use super::super::{loose::dict, step::Step};
use crate::gateway::{python::pattern, rules::Rule};

pub(super) const RULES: &[Rule] = &[
    function!("tui_gateway.display_bounds:bounded_display_text", |call| {
        let text: String = call.get("text")?;
        Step::Ok(text_of(&text))
    }),
    function!(
        "tui_gateway.display_bounds:bounded_display_metadata",
        |call| {
            let more: Value = call.get("metadata")?;
            Step::Ok(details(&more))
        }
    ),
];

/// The most letters of one picture, and of all pictures of one message.
const OF_ONE: usize = 262_144;
const OF_ALL: usize = 1_048_576;
const NO_PICTURE: &str =
    "[image preview withheld: display size limit; original preserved in session history]";

/// A line of a long picture has up to 128 letters. A short word behind a longer line does not belong to the picture.
const LONGEST_LINE: usize = 128;
const SHORTEST_PART: usize = 32;

/// The text with a note in place of each picture that is too large.
pub(super) fn text_of(text: &str) -> String {
    static START: LazyLock<Regex> = LazyLock::new(|| pattern(r"(?i)data:image/[\w.+-]+;base64,"));
    let mut left = OF_ALL;
    let mut shown = String::new();
    let (mut copied, mut from) = (0, 0);
    while let Some(start) = START.find_at(text, from) {
        let end = end_of_picture(text.as_bytes(), start.end());
        from = end;
        if end == start.end() {
            continue;
        }
        shown.push_str(&text[copied..start.start()]);
        let picture = &text[start.start()..end];
        let size = picture.chars().count();
        if size > OF_ONE || size > left {
            shown.push_str(NO_PICTURE);
        } else {
            left -= size;
            shown.push_str(picture);
        }
        copied = end;
    }
    shown.push_str(&text[copied..]);
    shown
}

/// Details of a message. Two of them can have the text that the person wrote.
pub(super) fn details(more: &Value) -> Value {
    let Some(pairs) = dict(more) else {
        return more.clone();
    };
    let mut pairs = pairs.clone();
    for key in ["withheld_prompt", "typed_ask"] {
        if let Some(Value::String(text)) = pairs.get_mut(key) {
            *text = text_of(text);
        }
    }
    pairs.into()
}

/// The place after the letters of a picture that start here. They can stand in more than one line. It is
/// `tui_gateway.display_bounds:_scan_data_image_end` of Hermes.
fn end_of_picture(text: &[u8], start: usize) -> usize {
    let is_end_of_line = |at: usize| matches!(text[at], b'\r' | b'\n');
    let mut end = after(text, start, is_letter);
    let first_line = end - start;
    let mut has_more_lines = false;
    while end < text.len() {
        let next = after(text, end, is_space);
        if next == text.len() {
            break;
        }
        if is_end_of_line(next) {
            let is_pair = text[next..].starts_with(b"\r\n");
            let line = after(text, next + if is_pair { 2 } else { 1 }, is_space);
            let line_end = after(text, line, is_letter);
            if line_end == line {
                break;
            }
            let last = after(text, line_end, is_space);
            if last < text.len() && !is_end_of_line(last) {
                break;
            }
            let is_word = first_line > LONGEST_LINE && line_end - line < SHORTEST_PART;
            if !has_more_lines && is_word {
                break;
            }
            end = last;
        } else if next > end {
            let part_end = after(text, next, is_letter);
            if part_end - next < SHORTEST_PART {
                break;
            }
            if part_end < text.len() && !is_space(text[part_end]) && !is_end_of_line(part_end) {
                break;
            }
            end = part_end;
        } else {
            break;
        }
        has_more_lines = true;
    }
    end
}

/// The place after all the letters of this kind.
fn after(text: &[u8], start: usize, is_kind: fn(u8) -> bool) -> usize {
    let length = text[start..].iter().take_while(|letter| is_kind(**letter));
    start + length.count()
}

fn is_letter(letter: u8) -> bool {
    letter.is_ascii_alphanumeric() || matches!(letter, b'+' | b'/' | b'=')
}

fn is_space(letter: u8) -> bool {
    matches!(letter, b' ' | b'\t')
}

#[cfg(test)]
mod tests {
    use super::{NO_PICTURE, OF_ONE, text_of};

    const START: &str = "data:image/png;base64,";

    #[test]
    fn a_small_picture_stays() {
        let text = format!("look {START}AAAA now, and {START} alone");
        assert_eq!(text_of(&text), text);
    }

    #[test]
    fn a_large_picture_goes_away_with_all_its_lines() {
        let line = "A".repeat(76);
        let lines = vec![line; OF_ONE / 76 + 1].join("\r\n");
        let text = format!("look {START}{lines}\nDone");
        // The last word can be a part of the picture, because the lines are short.
        assert_eq!(text_of(&text), format!("look {NO_PICTURE}"));

        let text = format!("look {START}{}\nDone, thanks", "A".repeat(OF_ONE));
        assert_eq!(text_of(&text), format!("look {NO_PICTURE}\nDone, thanks"));
    }

    #[test]
    fn all_pictures_of_a_message_have_one_limit() {
        let picture = format!("{START}{}", "A".repeat(OF_ONE - START.len()));
        let text = [picture.as_str(); 5].join(" | ");
        let shown = [picture.as_str(), &picture, &picture, &picture, NO_PICTURE];
        assert_eq!(text_of(&text), shown.join(" | "));
    }
}
