//! Hides all secrets in a text that show by their form or by the name beside them.

use std::sync::Arc;

use serde::Deserialize;

use super::{
    assign::{command_keys, hide_assignments, hide_fields, hide_store_lines, outside},
    commands::hide_flags,
    headers::{hide_authorization, hide_headers},
    keys::hide_private_keys,
    masks::{not_reusable, phone, token},
    patterns::{JWT, SIGNAL_PHONE, WEBAPP_LINK_CREDENTIAL},
    tokens::{Kinds, hide_discord, hide_telegram, hide_zhipu},
    urls::{
        hide_connections, hide_form, hide_in_urls, hide_network_logins, hide_pairs, hide_strictly,
    },
};

/// The switches of `agent.redact:redact_sensitive_text`.
#[derive(Clone, Copy, Default, Deserialize)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "these are the switches of Hermes"
)]
#[serde(default)]
pub(crate) struct Ways {
    pub(crate) force: bool,
    pub(crate) code_file: bool,
    pub(crate) file_read: bool,
    pub(crate) secret_file: bool,
    pub(crate) redact_url_credentials: bool,
    pub(crate) keep_phone_numbers: bool,
}

/// The lines of a text with their ends. It is `text.splitlines(keepends=True)`.
pub(super) fn kept_lines(text: &str) -> Vec<&str> {
    let is_end = |letter| matches!(letter, '\n'..='\r' | '\u{1c}'..='\u{1e}' | '\u{85}' | '\u{2028}' | '\u{2029}');
    let (mut lines, mut rest) = (Vec::new(), text);
    while let Some(at) = rest.find(is_end) {
        let after = &rest[at..];
        let length = after.chars().next().map_or(1, char::len_utf8);
        let end = at + if after.starts_with("\r\n") { 2 } else { length };
        lines.push(&rest[..end]);
        rest = &rest[end..];
    }
    if !rest.is_empty() {
        lines.push(rest);
    }
    lines
}

/// It is `agent.redact:redact_credential_shapes` of Hermes.
pub(crate) fn hide(text: String, kinds: &Arc<Kinds>, ways: Ways) -> String {
    let is_code = (ways.code_file || ways.file_read) && !ways.secret_file;
    let for_file = |secret: &str| not_reusable(&kinds.starts, secret);
    // The text of a file goes back into the file. There a person must see that this is not the secret.
    let mask: super::masks::Mask<'_> = if ways.file_read { &for_file } else { &token };
    let mut text = hide_private_keys(text);
    if kinds.may_be_in(&text) {
        text = kinds.hide(text, mask);
    }
    if text.contains('.') {
        text = hide_discord(hide_zhipu(&text, mask), mask);
    }
    let mut commands = Vec::new();
    if ways.secret_file {
        text = hide_store_lines(&text, mask);
        commands = command_keys(&text);
    }
    if !is_code {
        text = outside(&text, &commands, |part| hide_assignments(part, mask));
    }
    text = hide_fields(hide_flags(text, mask), mask);
    if ways.force && text.contains('=') && text.contains(':') {
        text = hide_pairs(&text);
    }
    text = hide_authorization(text, &token);
    if text.contains(':') {
        text = hide_telegram(&hide_headers(&text));
    }
    if text.contains("://") {
        text = hide_in_urls(&text, is_code, mask);
    }
    if ways.force && text.contains("//") {
        text = hide_network_logins(&text);
    }
    text = hide_connections(text, is_code);
    if text.contains("eyJ") {
        text = JWT.replace(&text, |found| token(&found[0]));
    }
    if text.contains("hermes-session=") || text.contains("/webapp/launch#") {
        text = WEBAPP_LINK_CREDENTIAL.replace(&text, |found| format!("{}***", &found[1]));
    }
    if ways.redact_url_credentials {
        text = hide_strictly(&text);
    }
    if text.contains('&') && text.contains('=') {
        text = hide_form(text);
    }
    if text.contains('+') && !ways.keep_phone_numbers {
        text = SIGNAL_PHONE.replace(&text, |found| phone(&found[1]));
    }
    text
}
