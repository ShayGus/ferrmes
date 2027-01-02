//! What each answer must look like. Meta refuses a wrong one only later, and its error says less.

use crate::python::{decimal_digit, strip};

/// Why the answer cannot be right.
pub(super) type Check = fn(&str) -> Result<(), String>;

fn is_number(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|sign| decimal_digit(sign).is_some())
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
