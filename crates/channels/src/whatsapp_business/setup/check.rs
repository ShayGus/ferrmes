//! What each answer must look like. Meta refuses a wrong one only later, and its error says less.

use crate::python::{is_digit, strip};

/// Why the answer cannot be right.
pub(super) type Check = fn(&str) -> Result<(), String>;

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(is_digit)
}

pub(super) fn phone_number_id(answer: &str) -> Result<(), String> {
    let text = strip(answer);
    let reason = match text.chars().count() {
        _ if answer.is_empty() => "Phone Number ID is required",
        _ if !is_number(text) => "Phone Number ID must be numeric (no '+', spaces, or dashes)",
        10..=12 => {
            "That looks like a phone number — but this field needs the Phone Number ID (Meta's internal ID, 15-17 digits, \
             e.g. '7794189252778687'). Look just BELOW the 'From' dropdown in API Setup → it's labelled 'Phone number ID'."
        }
        ..13 => "Phone Number ID looks too short (expected 13-18 digits)",
        21.. => "Phone Number ID looks too long (expected 13-18 digits)",
        _ => return Ok(()),
    };
    Err(reason.to_owned())
}

pub(super) fn business_id(answer: &str) -> Result<(), String> {
    id("WABA ID", 10..=25, "10-25 digits", answer)
}

pub(super) fn app_id(answer: &str) -> Result<(), String> {
    id("App ID", 13..=20, "15-16 digits", answer)
}

fn id(
    name: &str,
    length: std::ops::RangeInclusive<usize>,
    expected: &str,
    answer: &str,
) -> Result<(), String> {
    let text = strip(answer);
    if answer.is_empty() {
        Err(format!("{name} is required"))
    } else if !is_number(text) {
        Err(format!("{name} must be numeric"))
    } else if !length.contains(&text.chars().count()) {
        Err(format!("{name} looks wrong (expected {expected})"))
    } else {
        Ok(())
    }
}

pub(super) fn app_secret(answer: &str) -> Result<(), String> {
    let text = strip(answer);
    let length = text.chars().count();
    if answer.is_empty() {
        Err("App Secret is required".to_owned())
    } else if text.is_empty() || !text.chars().all(|sign| sign.is_ascii_hexdigit()) {
        Err("App Secret should be a hex string (only digits 0-9 and letters a-f). Make sure you copied the 'App secret' \
             from Settings → Basic, not some other token."
            .to_owned())
    } else if length != 32 {
        Err(format!(
            "App Secret should be exactly 32 hex characters (got {length})"
        ))
    } else {
        Ok(())
    }
}

pub(super) fn access_token(answer: &str) -> Result<(), String> {
    let text = strip(answer);
    let begins = |starts: &[&str]| starts.iter().any(|start| text.starts_with(start));
    let length = text.chars().count();
    if answer.is_empty() {
        Err("Access token is required".to_owned())
    } else if begins(&["EAA"]) && length < 100 {
        Err(format!(
            "Access token looks too short ({length} chars, expected 100+)"
        ))
    } else if begins(&["EAA"]) {
        Ok(())
    } else if begins(&["sk-"]) {
        Err("That's an OpenAI key (starts with 'sk-'), not a Meta WhatsApp access token. Meta tokens start with 'EAA'."
            .to_owned())
    } else if begins(&["xoxb-", "xoxp-"]) {
        Err(
            "That's a Slack token, not a Meta WhatsApp access token. Meta tokens start with 'EAA'."
                .to_owned(),
        )
    } else if begins(&["ghp_", "gho_"]) {
        Err("That's a GitHub token, not a Meta WhatsApp access token. Meta tokens start with 'EAA'."
            .to_owned())
    } else {
        Err("Meta WhatsApp access tokens start with 'EAA'. Check that you're copying from the right place (API Setup → \
             'Generate access token', or Business Settings → System Users → 'Generate token' for a permanent one)."
            .to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validators_cover_every_rejection_and_boundary_in_hermes() {
        assert!(phone_number_id("").unwrap_err().contains("required"));
        assert!(
            phone_number_id("+15551234567")
                .unwrap_err()
                .contains("numeric")
        );
        assert!(
            phone_number_id("15551234567")
                .unwrap_err()
                .contains("looks like a phone number")
        );
        assert!(
            phone_number_id("123456789")
                .unwrap_err()
                .contains("too short")
        );
        assert!(
            phone_number_id(&"1".repeat(21))
                .unwrap_err()
                .contains("too long")
        );
        assert_eq!(phone_number_id("7794189252778687"), Ok(()));
        // Python str.isdigit() accepts Unicode Digit characters (e.g. superscript ²), not fractions (½).
        assert_eq!(phone_number_id("779418925277868²"), Ok(()));
        assert!(
            phone_number_id("779418925277868½")
                .unwrap_err()
                .contains("numeric")
        );

        assert!(business_id("123456789").is_err());
        assert_eq!(business_id("1234567890"), Ok(()));
        assert_eq!(business_id(&"1".repeat(25)), Ok(()));
        assert!(business_id(&"1".repeat(26)).is_err());

        assert!(app_id("123456789012").is_err());
        assert_eq!(app_id("1234567890123"), Ok(()));
        assert_eq!(app_id(&"1".repeat(20)), Ok(()));
        assert!(app_id(&"1".repeat(21)).is_err());

        assert!(app_secret("").unwrap_err().contains("required"));
        assert!(
            app_secret(&"g".repeat(32))
                .unwrap_err()
                .contains("hex string")
        );
        assert!(app_secret(&"a".repeat(31)).unwrap_err().contains("got 31"));
        assert!(app_secret(&"a".repeat(33)).unwrap_err().contains("got 33"));
        assert_eq!(app_secret(&"0a1b".repeat(8)), Ok(()));

        assert!(access_token("").unwrap_err().contains("required"));
        assert!(
            access_token("sk-proj-abc")
                .unwrap_err()
                .contains("OpenAI key")
        );
        assert!(
            access_token("xoxb-123")
                .unwrap_err()
                .contains("Slack token")
        );
        assert!(
            access_token("xoxp-123")
                .unwrap_err()
                .contains("Slack token")
        );
        assert!(
            access_token("ghp_abc")
                .unwrap_err()
                .contains("GitHub token")
        );
        assert!(
            access_token("gho_abc")
                .unwrap_err()
                .contains("GitHub token")
        );
        assert!(
            access_token("random-token")
                .unwrap_err()
                .contains("start with 'EAA'")
        );
        assert!(access_token("EAAshort").unwrap_err().contains("too short"));
        assert_eq!(access_token(&format!("EAA{}", "x".repeat(97))), Ok(()));
    }
}
