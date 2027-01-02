//! The place in a chat from which a program reads back.
//!
//! The text form is that of `TranscriptCursor` of Hermes, so a program can go on with a place from Hermes.

use base64::{
    Engine,
    alphabet::STANDARD,
    engine::{
        DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig, general_purpose::URL_SAFE_NO_PAD,
    },
};
use ferrmes_types::Json;
use sha2::{Digest, Sha256};

const VERSION: &str = "m1";
const LONGEST: usize = 512;
const TAG_LENGTH: usize = 32;
/// The messages that the model gets, those that a person sees, and all rows. A page has one of the first two.
const VIEWS: [&str; 3] = ["active", "display", "all"];

/// The oldest message of a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageCursor {
    position: i64,
    /// The first row of the message. It stays when Hermes makes the chat shorter.
    message: i64,
    view: &'static str,
    /// Names the chat.
    tag: String,
}

/// Why a text names no place in a chat. The texts are those of Hermes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum CursorError {
    #[error("invalid transcript cursor")]
    Unreadable,
    #[error("TranscriptCursor.position must be a positive int")]
    Position,
    #[error("TranscriptCursor.durable_id must be a positive int")]
    Message,
}

impl PageCursor {
    pub(super) fn new(position: i64, message: i64, with_archived: bool, first_part: &str) -> Self {
        Self {
            position,
            message,
            view: view(with_archived),
            tag: tag(first_part),
        }
    }

    /// # Errors
    ///
    /// If the text is not one of [`to_text`](Self::to_text).
    pub fn from_text(text: &str) -> Result<Self, CursorError> {
        use CursorError::Unreadable;

        if text.is_empty() || !text.is_ascii() || text.len() > LONGEST {
            return Err(Unreadable);
        }
        let parts = Json::parse_bytes(&decode(text).ok_or(Unreadable)?)
            .ok()
            .and_then(|json| json.to_items())
            .ok_or(Unreadable)?;
        let [version, position, message, view, tag] = parts.as_slice() else {
            return Err(Unreadable);
        };
        let text = |json: &Json| json.to_text().and_then(|text| text.into_string().ok());
        if text(version).as_deref() != Some(VERSION)
            || !is_integer(position)
            || !is_integer(message)
        {
            return Err(Unreadable);
        }
        let view = text(view).ok_or(Unreadable)?;
        let view = VIEWS
            .into_iter()
            .find(|known| *known == view)
            .ok_or(Unreadable)?;
        let is_hex = |tag: &String| {
            tag.bytes()
                .all(|sign| matches!(sign, b'0'..=b'9' | b'a'..=b'f'))
        };
        let tag = text(tag)
            .filter(|tag| tag.len() == TAG_LENGTH && is_hex(tag))
            .ok_or(Unreadable)?;
        let positive = |json: &Json| {
            json.to_i64()
                .filter(|number| (1..i64::MAX).contains(number))
        };
        Ok(Self {
            position: positive(position).ok_or(CursorError::Position)?,
            message: positive(message).ok_or(CursorError::Message)?,
            view,
            tag,
        })
    }

    #[must_use]
    pub fn to_text(&self) -> String {
        let Self {
            position,
            message,
            view,
            tag,
        } = self;
        URL_SAFE_NO_PAD.encode(format!(
            r#"["{VERSION}",{position},{message},"{view}","{tag}"]"#
        ))
    }

    /// Whether the page has the messages that only a person still sees, or only those of the model.
    #[must_use]
    pub fn is_for(&self, with_archived: bool) -> bool {
        self.view == view(with_archived)
    }

    pub(super) fn position(&self) -> i64 {
        self.position
    }

    pub(super) fn message(&self) -> i64 {
        self.message
    }

    pub(super) fn is_of(&self, parts: &[String]) -> bool {
        parts.iter().any(|part| tag(part) == self.tag)
    }
}

fn view(with_archived: bool) -> &'static str {
    if with_archived { "display" } else { "active" }
}

fn is_integer(json: &Json) -> bool {
    let digits = json.as_str();
    let digits = digits.strip_prefix('-').unwrap_or(digits);
    !digits.is_empty() && digits.bytes().all(|digit| digit.is_ascii_digit())
}

fn tag(chat: &str) -> String {
    let mut tag = base16ct::lower::encode_string(&Sha256::digest(chat));
    tag.truncate(TAG_LENGTH);
    tag
}

/// Python takes both alphabets, and it goes over each other sign.
fn decode(text: &str) -> Option<Vec<u8>> {
    const LENIENT: GeneralPurpose = GeneralPurpose::new(
        &STANDARD,
        GeneralPurposeConfig::new()
            .with_decode_allow_trailing_bits(true)
            .with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let signs = text
        .bytes()
        .filter_map(|sign| match sign {
            b'-' => Some(b'+'),
            b'_' => Some(b'/'),
            b'+' | b'/' => Some(sign),
            sign => sign.is_ascii_alphanumeric().then_some(sign),
        })
        .collect::<Vec<_>>();
    LENIENT.decode(signs).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cursor_is_the_text_of_hermes() {
        // `TranscriptCursor.for_lineage(position=7, durable_id=3, view=DISPLAY, lineage_root="chat").encode()`.
        let text = "WyJtMSIsNywzLCJkaXNwbGF5IiwiMzFlMDZmN2Q4OWZlYjk5YTBlNmMwYWZmZTE5ODc0OGMiXQ";
        let cursor = PageCursor::new(7, 3, true, "chat");
        assert_eq!(
            PageCursor::from_text(&cursor.to_text()).as_ref(),
            Ok(&cursor)
        );
        assert_eq!(cursor.to_text(), text);
        assert!(cursor.is_of(&["first".to_owned(), "chat".to_owned()]));
        assert!(!cursor.is_of(&["first".to_owned()]));
    }

    #[test]
    fn another_text_is_no_cursor() {
        let text = |json: &str| URL_SAFE_NO_PAD.encode(json);
        let tag = "0".repeat(32);
        for (json, error) in [
            ("{}".to_owned(), CursorError::Unreadable),
            (
                format!(r#"["m2",1,1,"active","{tag}"]"#),
                CursorError::Unreadable,
            ),
            (
                format!(r#"["m1",1.5,1,"active","{tag}"]"#),
                CursorError::Unreadable,
            ),
            (
                format!(r#"["m1",true,1,"active","{tag}"]"#),
                CursorError::Unreadable,
            ),
            (
                format!(r#"["m1",1,1,"new","{tag}"]"#),
                CursorError::Unreadable,
            ),
            (
                r#"["m1",1,1,"active","ABC"]"#.to_owned(),
                CursorError::Unreadable,
            ),
            (
                format!(r#"["m1",0,1,"active","{tag}"]"#),
                CursorError::Position,
            ),
            (
                format!(r#"["m1",1,9223372036854775807,"active","{tag}"]"#),
                CursorError::Message,
            ),
        ] {
            assert_eq!(PageCursor::from_text(&text(&json)), Err(error), "{json}");
        }
        assert_eq!(PageCursor::from_text(""), Err(CursorError::Unreadable));
        assert_eq!(PageCursor::from_text("é"), Err(CursorError::Unreadable));
    }
}
