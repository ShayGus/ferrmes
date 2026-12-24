//! Private keys in a text, whole ones and parts of them.

use std::{collections::HashSet, ops::Range};

use base64::{Engine, engine::GeneralPurposeConfig};

use super::patterns::{
    AGE_SECRET_KEY, B64_PEM, PEM_BODY_LINE, PEM_TRAILER, PGP_PRIVATE_KEY, PRIVATE_KEY,
    PRIVATE_KEY_ARMOR, PUTTY_PRIVATE_LINES,
};
use crate::pattern::{Captures, group};

const HIDDEN: &str = "[REDACTED PRIVATE KEY]";

/// The text of a group with a name.
pub(super) fn named<'t>(found: &Captures<'t>, name: &str) -> Option<&'t str> {
    found.name(name).map(|group| group.as_str())
}

/// The place of a group.
pub(super) fn place_of(found: &Captures<'_>, number: usize) -> Range<usize> {
    found.get(number).map_or(0..0, |group| group.range())
}

/// Hides all private keys. It is `agent.redact:_redact_private_key_blocks` of Hermes.
pub(super) fn hide_private_keys(text: String) -> String {
    let mut text = text;
    let hidden = |_: &Captures<'_>| HIDDEN.to_owned();
    if text.contains("-----BEGIN") && text.contains("-----END") {
        text = PRIVATE_KEY.replace(&text, hidden);
    }
    if text.contains("PRIVATE KEY-----") {
        text = hide_parts(text);
    }
    if text.contains("LS0tLS1CRUdJTi") {
        text = B64_PEM.replace(&text, |found| {
            let blob = &found[0];
            let shown = if is_wrapped_key(blob) { HIDDEN } else { blob };
            shown.to_owned()
        });
    }
    if text.contains("END PGP PRIVATE KEY BLOCK") {
        text = PGP_PRIVATE_KEY.replace(&text, hidden);
    }
    if text.contains("Private-Lines:") {
        text = PUTTY_PRIVATE_LINES.replace(&text, |found| {
            let end = named(found, "eol").unwrap_or_default();
            format!("{}{HIDDEN}{end}", &found[1])
        });
    }
    if text.contains("AGE-SECRET-KEY-1") {
        text = AGE_SECRET_KEY.replace(&text, hidden);
    }
    text
}

/// `base64.b64decode(text, validate=False)` for a text without other letters. The first `=` ends the data.
pub(super) fn decoded(text: &str) -> Option<Vec<u8>> {
    let config = GeneralPurposeConfig::new()
        .with_decode_allow_trailing_bits(true)
        .with_decode_padding_mode(base64::engine::DecodePaddingMode::RequireNone);
    let engine = base64::engine::GeneralPurpose::new(&base64::alphabet::STANDARD, config);
    engine.decode(text.split('=').next().unwrap_or(text)).ok()
}

/// A private key that is written once more in base64, as Kubernetes does.
/// It is `agent.redact:_is_b64_pem_key` of Hermes.
fn is_wrapped_key(blob: &str) -> bool {
    let Some(bytes) = decoded(blob) else {
        return false;
    };
    let start = &bytes[..bytes.len().min(64)];
    let word = b"PRIVATE KEY";
    start.starts_with(b"-----BEGIN") && start.windows(word.len()).any(|part| part == word)
}

/// Hides the lines of a key that has lost its first or its last line, for example in the last lines of a file.
/// It is `agent.redact_partial_keys:_redact_partial_private_keys` of Hermes.
fn hide_parts(text: String) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    let is_body = |line: &str| PEM_BODY_LINE.fits(line.trim_end_matches('\r')).is_some();
    let is_rest = |line: &str| PEM_TRAILER.fits(line.trim_end_matches('\r')).is_some();
    let mut drop = HashSet::new();
    for at in 0..lines.len() {
        let Some(found) = PRIVATE_KEY_ARMOR.first_from(lines[at], 0) else {
            continue;
        };
        let goes_on = group(&found, 1) == Some("BEGIN");
        let next = |place: usize| {
            if goes_on {
                Some(place + 1)
            } else {
                place.checked_sub(1)
            }
        };
        let first = next(at);
        let mut place = first;
        if let Some(last) = place.filter(|last| !goes_on && *last > 0)
            && is_rest(lines[last])
            && is_body(lines[last - 1])
        {
            drop.insert(last);
            place = Some(last - 1);
        }
        while let Some(line) = place.filter(|line| *line < lines.len() && !drop.contains(line)) {
            if !is_body(lines[line]) {
                break;
            }
            drop.insert(line);
            place = next(line);
        }
        if let Some(line) = place.filter(|line| goes_on && at + 1 < *line && *line < lines.len())
            && is_rest(lines[line])
            && lines[line].trim_end().ends_with('=')
        {
            drop.insert(line);
        }
        if place != first {
            lines[at] = HIDDEN;
        }
    }
    if drop.is_empty() {
        return text;
    }
    let kept = lines.iter().enumerate();
    let kept = kept.filter(|(at, _)| !drop.contains(at));
    kept.map(|(_, line)| *line).collect::<Vec<_>>().join("\n")
}
