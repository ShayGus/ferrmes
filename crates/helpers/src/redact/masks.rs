//! What a person sees in place of a secret.

use super::{names::is_digits, patterns::DISPLAY_CONTROL};

/// How Hermes writes a secret after it is hidden.
pub(super) type Mask<'a> = &'a (dyn Fn(&str) -> String + Sync);

/// The switches of `agent.redact:mask_secret`.
pub(crate) struct Shown<'a> {
    pub(crate) head: i64,
    pub(crate) tail: i64,
    pub(crate) floor: usize,
    pub(crate) placeholder: &'a str,
    pub(crate) empty: &'a str,
}

/// `text[from:to]` of Python, with numbers that can count from the end.
fn cut(letters: &[char], from: i64, to: Option<i64>) -> String {
    let length = i64::try_from(letters.len()).unwrap_or(i64::MAX);
    let place = |at: i64| {
        let at = if at < 0 { at + length } else { at };
        usize::try_from(at.clamp(0, length)).unwrap_or(0)
    };
    let (from, to) = (place(from), to.map_or(letters.len(), place));
    letters.get(from..to).unwrap_or(&[]).iter().collect()
}

impl Shown<'_> {
    /// The start and the end of a secret, or only stars when it is short.
    pub(crate) fn of(&self, value: &str) -> String {
        let letters: Vec<char> = DISPLAY_CONTROL.remove(value).chars().collect();
        if letters.is_empty() {
            return self.empty.to_owned();
        }
        if letters.len() < self.floor {
            return self.placeholder.to_owned();
        }
        let head = cut(&letters, 0, Some(self.head));
        format!("{head}...{}", cut(&letters, -self.tail, None))
    }
}

/// It is `agent.redact:_mask_token` of Hermes.
pub(crate) fn token(token: &str) -> String {
    if token.is_empty() {
        return "***".to_owned();
    }
    let shown = Shown {
        head: 6,
        tail: 4,
        floor: 18,
        placeholder: "***",
        empty: "",
    };
    shown.of(token)
}

/// A form that nobody can take for the secret itself, for the text of a file: an agent writes such a text back.
/// It is `agent.redact:_mask_token_nonreusable` of Hermes.
pub(super) fn not_reusable(starts: &[String], token: &str) -> String {
    match starts.iter().find(|start| token.starts_with(*start)) {
        Some(start) if !start.is_empty() => format!("«redacted:{start}…»"),
        _ => "«redacted-secret»".to_owned(),
    }
}

/// A phone number with only its start and its end. It is `agent.redact:_redact_phone` of Hermes.
pub(super) fn phone(phone: &str) -> String {
    let keep = if phone.len() <= 8 { 2 } else { 4 };
    format!("{}****{}", &phone[..keep], &phone[phone.len() - keep..])
}

/// Whether the text is hidden already.
pub(super) fn is_hidden(value: &str) -> bool {
    value == "***" || value.starts_with("«redacted")
}

/// Whether the text only has digits, or nothing.
pub(super) fn is_number(text: &str) -> bool {
    !text.is_empty() && is_digits(text)
}
