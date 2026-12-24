//! Secrets that have a name beside them: `NAME=value`, `name: value`, JSON, and the lines of settings files.

use caseless::default_case_fold_str;

use super::{
    headers::{hide_cookie_values, is_header_secret, is_reference},
    keys::{named, place_of},
    masks::{Mask, is_hidden},
    names::{
        has_password, has_secret_word, has_word, is_number_secret, is_opaque, is_secret,
        is_secret_field,
    },
    patterns::{
        AWS_CREDENTIAL_PROCESS_KEY, CFG_ANCHORED, CFG_DOTTED, CFG_SECRET_WORD, COOKIE_HEADER_JSON,
        COOKIE_HEADER_JSON_UNTERMINATED, DSN_PW_PLACEHOLDER, ENV_ASSIGN, ENV_ASSIGN_LOWER,
        ENV_DUMP_LINE, ENV_LOOKUP_VALUE, IDENTIFIER_PATH, INI_COLON_ASSIGN, INI_SECTION,
        INI_SPACED_ASSIGN, JSON_ANY_KEY_FIELD, JSON_ANY_KEY_FIELD_ESCAPED, JSON_FIELD,
        JSON_FIELD_ESCAPED, JSON_KEY_NAMES_FULL, JSON_VALUE_SUFFIX, LABELLED_FIELD, NETRC_LINE,
        NETRC_TOKEN, NUMERIC_FIELD, PYTEST_DIAGNOSTIC_LINE, PYTHON_EXCEPTION_LINE,
        PYTHON_REPR_FIELD, SECRET_HEADER_JSON, SECRET_HEADER_JSON_UNTERMINATED, SPACED_ANCHORED,
        SPACED_DOTTED, SPACED_EQ, STORE_COLONS, STORE_NPM, YAML_ASSIGN, YAML_CFG_WORD,
    },
    shapes::kept_lines,
};
use crate::{
    pattern::{Captures, group, place},
    python::{is_space, json_dumps_utf8, parse},
};

/// The fit as it is.
pub(super) fn whole(found: &Captures<'_>) -> String {
    found[0].to_owned()
}

/// The text without the quotes around it, and the quote.
pub(super) fn unquoted(value: &str) -> (&str, &str) {
    for quote in ["\"", "'"] {
        let inner = value.strip_prefix(quote);
        if let Some(inner) = inner.and_then(|rest| rest.strip_suffix(quote)) {
            return (quote, inner);
        }
    }
    ("", value)
}

/// It is `agent.redact_credential_stores:may_have_assignment_key` of Hermes.
fn may_have_key(text: &str) -> bool {
    const WORDS: [&str; 8] = [
        "cookie",
        "key",
        "token",
        "secret",
        "pass",
        "pw",
        "credential",
        "auth",
    ];
    if !text.is_ascii() {
        return true;
    }
    let low = text.to_ascii_lowercase();
    WORDS.iter().any(|word| low.contains(word))
}

/// `NAME=value`: the groups are the name, the quote and the value.
fn variable(found: &Captures<'_>, mask: Mask<'_>) -> String {
    let (key, quote, value) = (&found[1], &found[2], &found[3]);
    if !is_secret(key, value, true) {
        return whole(found);
    }
    format!("{key}={quote}{}{quote}", mask(value))
}

/// Hides all secrets with a name. It is `agent.redact:_redact_assignments` of Hermes.
pub(super) fn hide_assignments(text: &str, mask: Mask<'_>) -> String {
    let mut text = text.to_owned();
    if text.contains('=') && may_have_key(&text) {
        text = hide_equals(&text, mask);
    }
    if text.contains(':') && text.contains('"') {
        text = hide_json(&text, mask);
    }
    if text.contains(':') && text.contains('\'') {
        text = hide_repr_fields(&text);
    }
    if text.contains(':') {
        text = NUMERIC_FIELD.replace(&text, number_field);
    }
    if text.contains(':') && !text.contains("://") {
        text = YAML_ASSIGN.replace(&text, |found| yaml(&text, found, mask));
    }
    text
}

fn hide_equals(text: &str, mask: Mask<'_>) -> String {
    let mut text = hide_cookie_values(text, mask);
    let has_setting = |text: &str| !text.contains("://") && CFG_SECRET_WORD.is_in(text);
    if has_setting(&text) {
        text = hide_spaced(text, mask);
    }
    text = ENV_ASSIGN.replace(&text, |found| variable(found, mask));
    if !text.contains("://") {
        text = ENV_ASSIGN_LOWER.replace(&text, |found| variable(found, mask));
    }
    if has_setting(&text) {
        text = CFG_DOTTED.replace(&text, |found| variable(found, mask));
        text = CFG_ANCHORED.replace(&text, |found| variable(found, mask));
        text = hide_spaced(text, mask);
    }
    text
}

fn hide_json(text: &str, mask: Mask<'_>) -> String {
    let mut text = text.to_owned();
    for pattern in [&SECRET_HEADER_JSON, &COOKIE_HEADER_JSON] {
        text = pattern.replace(&text, |found| json_text(found, mask));
    }
    for pattern in [
        &SECRET_HEADER_JSON_UNTERMINATED,
        &COOKIE_HEADER_JSON_UNTERMINATED,
    ] {
        text = pattern.replace(&text, |found| open_json_text(found, mask));
    }
    text = JSON_FIELD.replace(&text, |found| {
        let (key, value) = (&found[1], &found[2]);
        let is_other = key.trim_matches('"').eq_ignore_ascii_case("apikey");
        if is_other || !is_secret(key, value, false) {
            return whole(found);
        }
        format!("{key}: \"{}\"", mask(value))
    });
    if text.contains("\\\"") {
        text = JSON_FIELD_ESCAPED.replace(&text, |found| {
            let (key, escape, value) = (&found[1], &found[2], &found[3]);
            if !is_secret(key, value, false) {
                return whole(found);
            }
            format!("{key}: {escape}\"{}{escape}\"", mask(value))
        });
    }
    text = JSON_ANY_KEY_FIELD.replace(&text, |found| {
        if !is_affixed(&found[2], &found[3]) {
            return whole(found);
        }
        format!("{}: \"{}\"", &found[1], mask(&found[3]))
    });
    if text.contains("\\\"") {
        text = JSON_ANY_KEY_FIELD_ESCAPED.replace(&text, |found| {
            if !is_affixed(&found[3], &found[4]) {
                return whole(found);
            }
            let escape = &found[2];
            format!("{}: {escape}\"{}{escape}\"", &found[1], mask(&found[4]))
        });
    }
    text
}

/// The text that a part of JSON means, or the part itself when it is no JSON.
fn meant(encoded: &str) -> String {
    let value = parse(&format!("\"{encoded}\"")).ok();
    let text = value.and_then(|value| value.as_str().map(str::to_owned));
    text.unwrap_or_else(|| encoded.to_owned())
}

fn json_part(text: &str) -> String {
    let text = json_dumps_utf8(&text).unwrap_or_default();
    unquoted(&text).1.to_owned()
}

/// It is `agent.redact:_redact_json_string_value` of Hermes.
fn json_text(found: &Captures<'_>, mask: Mask<'_>) -> String {
    let value = meant(&found[2]);
    if !is_header_secret(&found[1], &value) {
        return whole(found);
    }
    format!("{}{}{}", &found[1], json_part(&mask(&value)), &found[3])
}

/// It is `agent.redact:_redact_unterminated_json_string_value` of Hermes.
fn open_json_text(found: &Captures<'_>, mask: Mask<'_>) -> String {
    format!("{}{}", &found[1], json_part(&mask(&meant(&found[2]))))
}

/// A name in JSON that has more words around the word for a secret.
/// It is `agent.redact:_json_affixed_key_secret` of Hermes.
fn is_affixed(key: &str, value: &str) -> bool {
    JSON_KEY_NAMES_FULL.fits(key).is_none()
        && (has_word(key, &YAML_CFG_WORD) || has_password(key))
        && DSN_PW_PLACEHOLDER.fits(value).is_none()
        && is_secret(key, value, true)
        && is_secret_field(&JSON_VALUE_SUFFIX.remove(key))
}

/// It is `agent.redact:_redact_python_repr_fields` of Hermes.
fn hide_repr_fields(text: &str) -> String {
    PYTHON_REPR_FIELD.replace(text, |found| {
        let key = named(found, "key").unwrap_or_default();
        let single = named(found, "single_value");
        let (prefix, quote, value) = match single {
            Some(value) => (named(found, "single_prefix"), '\'', value),
            None => {
                let value = named(found, "double_value").unwrap_or_default();
                (named(found, "double_prefix"), '"', value)
            }
        };
        if !is_secret_field(key)
            || ENV_LOOKUP_VALUE.fits_at(value, 0).is_some()
            || value.contains("***")
            || value.starts_with("«redacted:")
        {
            return whole(found);
        }
        let sep = named(found, "sep").unwrap_or_default();
        format!(
            "'{key}'{sep}{}{quote}***{quote}",
            prefix.unwrap_or_default()
        )
    })
}

/// It is `agent.redact:_redact_numeric_field` of Hermes.
fn number_field(found: &Captures<'_>) -> String {
    let [opening, quote, key, escape, sep] = [1, 2, 3, 4, 5].map(|number| &found[number]);
    if escape.len() > opening.len() || !is_number_secret(key) {
        return whole(found);
    }
    format!("{opening}{quote}{key}{escape}{quote}{sep}{escape}{quote}***{escape}{quote}")
}

/// `name: value` as in YAML.
fn yaml(text: &str, found: &Captures<'_>, mask: Mask<'_>) -> String {
    let (key, sep, value) = (&found[1], &found[2], &found[3]);
    let (quote, inner) = unquoted(value);
    let start = place_of(found, 3).start;
    let line = text[start..].split('\n').next().unwrap_or_default();
    let rest = if quote.is_empty() {
        line.trim_end_matches(is_space)
    } else {
        inner
    };
    let is_named = !quote.is_empty() || (!rest.contains('-') && is_reference(rest));
    let is_slot =
        DSN_PW_PLACEHOLDER.fits(rest).is_some() || (rest.starts_with("{{") && rest.ends_with("}}"));
    if (!quote.is_empty() && inner.is_empty())
        || (is_named && is_slot)
        || !is_secret(key, inner, true)
    {
        return whole(found);
    }
    format!("{key}{sep}{quote}{}{quote}", mask(inner))
}

/// `field api_token: value`. It is `agent.redaction.field_dumps:redact_labelled_fields` of Hermes.
pub(super) fn hide_fields(text: String, mask: Mask<'_>) -> String {
    if !text.contains(':') || !LABELLED_FIELD.is_in(&text) {
        return text;
    }
    LABELLED_FIELD.replace(&text, |found| {
        let (key, sep, value) = (&found[1], &found[2], &found[3]);
        let (quote, inner) = unquoted(value);
        let is_slot = inner.starts_with("{{") && inner.ends_with("}}");
        if inner.is_empty()
            || is_slot
            || DSN_PW_PLACEHOLDER.fits(inner).is_some()
            || !has_secret_word(key)
        {
            return whole(found);
        }
        let is_token = sep.contains('=') && !has_password(key);
        if !is_secret(if is_token { "api_token" } else { key }, inner, true) {
            return whole(found);
        }
        format!("{key}{sep}{quote}{}{quote}", mask(inner))
    })
}

/// It is `agent.redact_spaced_cfg:_key_names_secret` of Hermes.
fn names_secret(name: &str, is_dotted: bool) -> bool {
    if is_dotted {
        let first = name.find('.').filter(|at| *at > 0);
        let body = &name[..name.len().saturating_sub(1)];
        let last = body.rfind('.').filter(|at| *at > 0);
        return first.is_some_and(|at| CFG_SECRET_WORD.find_from(name, at + 1).is_some())
            || last.is_some_and(|at| CFG_SECRET_WORD.is_in(&name[..at]));
    }
    let mut parts = name.split(['.', ' ']);
    if let (Some(first), Some(second)) = (parts.next(), parts.next()) {
        let is_api_key = first.to_lowercase().ends_with("api")
            && second.to_lowercase().starts_with("key")
            && parts.next().is_none();
        if !is_api_key {
            return false;
        }
    }
    CFG_SECRET_WORD.is_in(name)
}

fn is_letter_of_name(letter: char) -> bool {
    letter.is_alphanumeric() || matches!(letter, '_' | '-')
}

/// It is `agent.redact_spaced_cfg:_is_code_expression` of Hermes.
fn is_code(key: &str, value: &str) -> bool {
    const WORDS: [&str; 6] = ["none", "null", "true", "false", "nil", "undefined"];
    let folded = default_case_fold_str(value);
    let last = key
        .rsplit(|letter| !is_letter_of_name(letter) && letter != '$')
        .next();
    let last = default_case_fold_str(last.unwrap_or(key));
    if value.contains(['(', '[', '{'])
        || value.ends_with(';')
        || WORDS.contains(&folded.as_str())
        || folded == last
        || !is_opaque(value)
    {
        return true;
    }
    IDENTIFIER_PATH.fits(value).is_some()
        && (value.contains('.') || !value.contains(char::is_numeric))
}

/// It is `agent.redact_spaced_cfg:_quoted_value_is_secret` of Hermes.
fn is_quoted_secret(key: &str, value: &str) -> bool {
    let name = key.rsplit(|letter| !is_letter_of_name(letter)).next();
    let name = name.unwrap_or(key).replace('-', "_");
    if default_case_fold_str(value) == default_case_fold_str(&name) {
        return false;
    }
    is_secret_field(&name) || (!value.contains(is_space) && is_opaque(value))
}

/// `name = value` with a space. It is `agent.redact_spaced_cfg:redact_spaced_cfg_assignments` of Hermes.
fn hide_spaced(text: String, mask: Mask<'_>) -> String {
    let one = |found: &Captures<'_>, is_dotted: bool| {
        let key = named(found, "key").unwrap_or_default();
        let quoted = found.name("qv");
        let Some(value) = quoted.or_else(|| found.name("uv")) else {
            return whole(found);
        };
        let is_value = |value| match quoted {
            Some(_) => is_quoted_secret(key, value),
            None => !is_code(key, value),
        };
        if !names_secret(named(found, "name").unwrap_or_default(), is_dotted)
            || !is_value(value.as_str())
            || !is_secret(key, value.as_str(), true)
        {
            return whole(found);
        }
        let start = place(found).start;
        let (before, after) = (value.start() - start, value.end() - start);
        let hidden = mask(value.as_str());
        format!("{}{hidden}{}", &found[0][..before], &found[0][after..])
    };
    if !SPACED_EQ.is_in(&text) {
        return text;
    }
    let text = SPACED_DOTTED.replace(&text, |found| one(found, true));
    SPACED_ANCHORED.replace(&text, |found| one(found, false))
}

/// The places of the names of commands that give a login for AWS.
/// It is `agent.redact_credential_stores:aws_credential_process_keys` of Hermes.
pub(super) fn command_keys(text: &str) -> Vec<(usize, usize)> {
    let header = INI_SECTION.find(text);
    match header.filter(|_| text.contains("credential_process")) {
        None => Vec::new(),
        Some(header) => AWS_CREDENTIAL_PROCESS_KEY
            .all_from(text, header.end)
            .map(|found| (place(&found).start, place(&found).end))
            .collect(),
    }
}

/// Does the work for each part of the text outside of the spans. A part behind a span is no start of a line.
/// It is `agent.redact_credential_stores:outside_spans` of Hermes.
pub(super) fn outside(
    text: &str,
    spans: &[(usize, usize)],
    work: impl Fn(&str) -> String,
) -> String {
    let (mut result, mut done) = (String::new(), 0);
    let inside = |part: &str, is_first: bool| {
        if is_first {
            return work(part);
        }
        let part = work(&format!("\0{part}"));
        part.chars().skip(1).collect()
    };
    for (start, end) in spans {
        result += &inside(&text[done..*start], done == 0);
        result += &text[*start..*end];
        done = *end;
    }
    result + &inside(&text[done..], done == 0)
}

/// One line of `.netrc`.
fn netrc(found: &Captures<'_>, mask: Mask<'_>) -> String {
    const WORDS: [&str; 5] = ["machine", "login", "password", "account", "port"];
    let line = &found[2];
    let (mut result, mut done) = (found[1].to_owned(), 0);
    let (mut keyword, mut before) = (None, None);
    for part in NETRC_TOKEN.all(line) {
        let (span, value) = (place(&part), group(&part, 0).unwrap_or_default());
        let is_word = WORDS.contains(&value);
        let is_secret = keyword == Some("password") || (before == Some("password") && !is_word);
        let bare = value.trim_start_matches(['=', ':']);
        if is_secret && !bare.is_empty() && !is_hidden(bare) {
            result += &line[done..span.start];
            result += &mask(value);
            done = span.end;
        }
        keyword = (keyword.is_none() && is_word).then_some(value);
        before = Some(value);
    }
    result + &line[done..]
}

/// The lines of files that hold logins: `.netrc`, `.pgpass`, `.npmrc`, the files of AWS.
/// It is `agent.redact_credential_stores:redact_credential_store_lines` of Hermes.
pub(super) fn hide_store_lines(text: &str, mask: Mask<'_>) -> String {
    let lines = if INI_SECTION.is_in(text) {
        &INI_COLON_ASSIGN
    } else {
        &INI_SPACED_ASSIGN
    };
    let setting = |found: &Captures<'_>| {
        let (key, value) = (&found[1], &found[3]);
        if !CFG_SECRET_WORD.is_in(&found[2]) || !is_secret(key, value, true) {
            return whole(found);
        }
        format!("{key}{}", mask(value))
    };
    let mut text = outside(text, &command_keys(text), |part| {
        lines.replace(part, setting)
    });
    text = NETRC_LINE.replace(&text, |found| netrc(found, mask));
    for pattern in [&STORE_COLONS, &STORE_NPM] {
        text = pattern.replace(&text, |found| {
            if is_hidden(&found[2]) {
                return whole(found);
            }
            format!("{}{}", &found[1], mask(&found[2]))
        });
    }
    text
}

/// The fields in the error texts of Python and of its tests.
/// It is `agent.redact:_redact_python_diagnostic_repr_fields` of Hermes.
pub(super) fn hide_error_fields(text: &str) -> String {
    let mut result = String::with_capacity(text.len());
    for line in kept_lines(text) {
        let ending = ["\r\n", "\n", "\r"];
        let ending = ending.into_iter().find(|ending| line.ends_with(ending));
        let ending = ending.unwrap_or_default();
        let body = &line[..line.len() - ending.len()];
        let found = PYTEST_DIAGNOSTIC_LINE.fits_at(body, 0);
        match found.or_else(|| PYTHON_EXCEPTION_LINE.fits_at(body, 0)) {
            None => result += line,
            Some(found) => {
                result += named(&found, "prefix").unwrap_or_default();
                let body = hide_repr_fields(named(&found, "body").unwrap_or_default());
                result += &NUMERIC_FIELD.replace(&body, number_field);
                result += ending;
            }
        }
    }
    result
}

/// The lines `NAME=value` in the output of a program. It is the last part of `agent.redact:redact_code_output`.
pub(super) fn hide_variables(text: &str, mask: Mask<'_>) -> String {
    ENV_DUMP_LINE.replace(text, |found| {
        let (prefix, key, value) = (&found[1], &found[2], &found[3]);
        let (quote, inner) = unquoted(value);
        if is_secret(key, inner, true) {
            return format!("{prefix}{key}={quote}{}{quote}", mask(inner));
        }
        ENV_ASSIGN.replace(&found[0], |found| variable(found, mask))
    })
}
