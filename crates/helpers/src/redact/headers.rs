//! Secrets in the headers of a web request, as text, in a command of `curl` and in JSON.

use super::{
    assign::whole,
    keys::{named, place_of},
    masks::Mask,
    names::is_secret,
    patterns::{
        ALNUM_RUN, AUTH_GATE, AUTH_HEADER, COOKIE_ASSIGN, COOKIE_HEADER_DOUBLE_QUOTED,
        COOKIE_HEADER_INLINE, COOKIE_HEADER_LINE, COOKIE_HEADER_SINGLE_QUOTED,
        COOKIE_HEADER_UNQUOTED_CURL, ENV_LOOKUP_VALUE, MASKED_VALUE, REFERENCE_VALUE,
        SECRET_HEADER_DOUBLE_QUOTED, SECRET_HEADER_INLINE, SECRET_HEADER_LINE,
        SECRET_HEADER_SINGLE_QUOTED, SECRET_HEADER_UNQUOTED_CURL,
    },
};
use crate::{
    pattern::{Captures, Pattern, place},
    python::{is_space, strip},
};

/// The name of a variable or of a command, and not the secret itself.
/// It is `agent.redact_headers:_is_reference` of Hermes.
fn is_name(found: &Captures<'_>) -> bool {
    named(found, "name").is_some()
        || !ALNUM_RUN
            .all(&found[0])
            .any(|run| run[0].len() >= 16 || !run[0].bytes().all(|sign| sign.is_ascii_alphabetic()))
}

/// It is `agent.redact_headers:is_reference_value` of Hermes.
pub(super) fn is_reference(value: &str) -> bool {
    let value = strip(value).trim_matches(['"', '\'']);
    REFERENCE_VALUE
        .fits(value)
        .is_some_and(|found| is_name(&found))
}

/// It is `agent.redact_headers:_reference_at` of Hermes.
fn is_reference_at(text: &str, at: usize) -> bool {
    let Some(found) = REFERENCE_VALUE.fits_at(text, at) else {
        return false;
    };
    let rest = &text[place(&found).end..];
    is_name(&found) && (rest.is_empty() || rest.starts_with([' ', '\t', '\r', '\n', '"', '\'']))
}

/// It is `agent.redact_headers:redact_authorization_headers` of Hermes.
pub(super) fn hide_authorization(text: String, mask: Mask<'_>) -> String {
    if !AUTH_GATE.is_in(&text) {
        return text;
    }
    AUTH_HEADER.replace(&text, |found| {
        let value = &found[3];
        let is_command =
            || value.starts_with("$(") && is_reference_at(&text, place_of(found, 3).start);
        if is_reference(value) || is_command() {
            return whole(found);
        }
        let scheme = found.get(2).map_or("", |scheme| scheme.as_str());
        format!("{}{scheme}{}", &found[1], mask(value))
    })
}

/// It is `agent.redact_headers:_redact_inline_secret_header` of Hermes.
fn inline(text: &str, found: &Captures<'_>) -> String {
    static OPTION: Pattern = Pattern::new(r#"(?:-H|--header)(?:[ \t]*|=)["']?$"#, "i");
    let start = place(found).start;
    let from = text[..start].char_indices().rev().nth(31);
    let before = &text[from.map_or(0, |(at, _)| at)..start];
    if OPTION.is_in(before)
        || is_reference(&found[2])
        || is_reference_at(text, place_of(found, 2).start)
    {
        return whole(found);
    }
    format!("{}***", &found[1])
}

/// It is `agent.redact_headers:_redact_header_line_value` of Hermes.
fn line_value(text: &str, found: &Captures<'_>) -> String {
    static OPTION: Pattern =
        Pattern::new(r"(?:^|[ \t])(?:-H|--header)(?:[ \t]+|=).*\\[ \t]*$", "i");
    let line_start = text[..place(found).start]
        .rfind('\n')
        .map_or(0, |at| at + 1);
    if line_start > 0 {
        let before = &text[..line_start - 1];
        let before = &before[before.rfind('\n').map_or(0, |at| at + 1)..];
        let before = before.trim_end_matches('\r');
        // The header is in a command of `curl` that goes over two lines.
        if before.trim_end_matches(is_space).ends_with('\\') && OPTION.is_in(before) {
            return whole(found);
        }
    }
    if MASKED_VALUE.fits_at(&found[2], 0).is_some() || is_reference(&found[2]) {
        return whole(found);
    }
    format!("{}***", &found[1])
}

/// It is `agent.redact_headers:redact_header_credentials` of Hermes.
pub(super) fn hide_headers(text: &str) -> String {
    let text = SECRET_HEADER_LINE.replace(text, |found| line_value(text, found));
    // It is `agent.redact_headers:_mask_quoted_header_value` of Hermes.
    let quoted = |found: &Captures<'_>| {
        if is_reference(&found[3]) {
            return whole(found);
        }
        format!("{}{}***{}", &found[1], &found[2], &found[4])
    };
    let text = SECRET_HEADER_DOUBLE_QUOTED.replace(&text, quoted);
    let text = SECRET_HEADER_SINGLE_QUOTED.replace(&text, quoted);
    // It is `agent.redact_headers:_mask_unquoted_curl_header_value` of Hermes.
    let text = SECRET_HEADER_UNQUOTED_CURL.replace(&text, |found| {
        if is_reference(&found[2]) {
            return whole(found);
        }
        format!("{}***", &found[1])
    });
    let text = SECRET_HEADER_INLINE.replace(&text, |found| inline(&text, found));
    let text = COOKIE_HEADER_LINE.replace(&text, |found| line_value(&text, found));
    let cookie = |found: &Captures<'_>| format!("{}{}***{}", &found[1], &found[2], &found[4]);
    let text = COOKIE_HEADER_DOUBLE_QUOTED.replace(&text, cookie);
    let text = COOKIE_HEADER_SINGLE_QUOTED.replace(&text, cookie);
    let start = |found: &Captures<'_>| format!("{}***", &found[1]);
    let text = COOKIE_HEADER_UNQUOTED_CURL.replace(&text, start);
    COOKIE_HEADER_INLINE.replace(&text, start)
}

/// It is `agent.redact_headers:cookie_value_is_credential` of Hermes.
fn is_cookie(value: &str, is_qualified: bool) -> bool {
    if value.starts_with("«redacted") {
        return false;
    }
    let key = if is_qualified {
        "session_token"
    } else {
        "cookie"
    };
    (value.contains('=') && !value.starts_with('$')) || is_secret(key, value, false)
}

/// It is `agent.redact_headers:json_header_value_is_credential` of Hermes.
pub(super) fn is_header_secret(key: &str, value: &str) -> bool {
    /// It is `agent.redact:_SHELL_VAR_REF` of Hermes.
    static VARIABLE: Pattern = Pattern::new(r"\$(?:\{[A-Za-z_]\w*[^}]*\}|[A-Za-z_]\w*)", "");
    if key.to_lowercase().contains("cookie") {
        return is_cookie(value, false);
    }
    !super::masks::is_hidden(value)
        && ENV_LOOKUP_VALUE.fits_at(value, 0).is_none()
        && VARIABLE.fits(value).is_none()
}

/// `cookie = "name=value"` in code. It is `agent.redact_headers:redact_cookie_assignments` of Hermes.
pub(super) fn hide_cookie_values(text: &str, mask: Mask<'_>) -> String {
    COOKIE_ASSIGN.replace(text, |found| {
        let start = &found[1];
        let quote = named(found, "q");
        let has_tail = named(found, "tail").is_some_and(|tail| !tail.is_empty());
        let (quote, value) = match quote {
            Some(quote) if !has_tail => (quote, named(found, "quoted").unwrap_or_default()),
            _ => ("", &found[0][start.len()..]),
        };
        if !is_cookie(value, start.contains('_')) {
            return whole(found);
        }
        format!("{start}{quote}{}{quote}", mask(value))
    })
}
