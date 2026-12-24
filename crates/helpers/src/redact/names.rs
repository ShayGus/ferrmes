//! Which names belong to a secret, and which values can be one.

use std::sync::LazyLock;

use caseless::default_case_fold_str;

use super::{
    masks::is_hidden,
    patterns::{
        CONFIG_PLACEHOLDER_VALUE, ENV_LOOKUP_VALUE, GLUED_CREDENTIAL_ENV, JSON_KEY_NAMES_FULL,
        JSON_VALUE_SUFFIX, KEY_KEYWORD, OPAQUE_PATH_SEGMENT, PASSWORD_KEY, PASSWORD_WORD,
        PATH_OR_VAR_VALUE, STRONG_KEY_KEYWORD,
    },
};
use crate::pattern::Pattern;

/// It is `agent.redact:_is_word_start` of Hermes.
fn is_word_start(text: &str, at: usize) -> bool {
    let Some(before) = text[..at].chars().next_back() else {
        return true;
    };
    let mut rest = text[at..].chars();
    let now = rest.next().unwrap_or_default();
    if !before.is_alphabetic() || (now.is_uppercase() && before.is_lowercase()) {
        return true;
    }
    now.is_uppercase() && before.is_uppercase() && rest.next().is_some_and(char::is_lowercase)
}

/// It is `agent.redact:_is_word_end` of Hermes.
fn is_word_end(text: &str, at: usize, allow_plural: bool) -> bool {
    let Some(now) = text[at..].chars().next() else {
        return true;
    };
    let before = text[..at].chars().next_back();
    if !now.is_alphabetic() || (now.is_uppercase() && before.is_some_and(char::is_lowercase)) {
        return true;
    }
    allow_plural && matches!(now, 's' | 'S') && is_word_end(text, at + 1, false)
}

/// Whether the name has a word of the pattern, and not only as a part of a longer word (`keyboard`).
/// It is `agent.redact:_has_word_bounded_keyword` of Hermes.
pub(super) fn has_word(key: &str, words: &Pattern) -> bool {
    words.all(key).any(|found| {
        let place = crate::pattern::place(&found);
        is_word_start(key, place.start) && is_word_end(key, place.end, true)
    })
}

/// It is `agent.redact:_has_password_keyword` of Hermes.
pub(super) fn has_password(key: &str) -> bool {
    PASSWORD_WORD
        .all(key)
        .any(|found| is_word_end(key, crate::pattern::place(&found).end, true))
}

/// It is `agent.redact:_is_glued_credential_env` of Hermes.
pub(super) fn is_glued(key: &str) -> bool {
    GLUED_CREDENTIAL_ENV
        .fits(key.trim_matches(['"', '\'']))
        .is_some()
}

/// Whether a variable or a setting with this name holds a secret.
/// It is `agent.redact:_key_has_secret_keyword` of Hermes.
pub(crate) fn has_secret_word(key: &str) -> bool {
    has_word(key, &KEY_KEYWORD) || has_password(key) || is_glued(key)
}

/// A long text with letters of more than one kind. It is `agent.redact:_looks_like_opaque_credential` of Hermes.
pub(super) fn is_opaque(value: &str) -> bool {
    if value == "***" || value.starts_with("«redacted:") {
        return true;
    }
    let length = value.chars().count();
    if length >= 16 && value.bytes().all(|sign| sign.is_ascii_hexdigit()) {
        return true;
    }
    let is_plain = |sign: u8| sign.is_ascii_alphanumeric() || b"_./+=-".contains(&sign);
    if length >= 20 && value.bytes().all(is_plain) {
        return true;
    }
    let kinds: [fn(&u8) -> bool; 3] = [
        u8::is_ascii_lowercase,
        u8::is_ascii_uppercase,
        u8::is_ascii_digit,
    ];
    let has = |kind: &&fn(&u8) -> bool| value.as_bytes().iter().any(**kind);
    length >= 12 && kinds.iter().filter(has).count() >= 2
}

const NO_SECRETS: [&str; 8] = ["true", "false", "yes", "no", "on", "off", "null", "none"];

/// Whether `key = value` holds a secret. It is `agent.redact:_should_redact_assignment` of Hermes.
pub(super) fn is_secret(key: &str, value: &str, check_keyword: bool) -> bool {
    if ENV_LOOKUP_VALUE.fits_at(value, 0).is_some()
        || is_hidden(value)
        || NO_SECRETS.contains(&value.to_lowercase().as_str())
        || (check_keyword && !has_secret_word(key))
    {
        return false;
    }
    let is_password = has_word(key, &PASSWORD_KEY) || has_password(key);
    if !is_password && PATH_OR_VAR_VALUE.fits_at(value, 0).is_some() {
        let is_path = value.starts_with('$') || !has_opaque_part(value);
        if is_path {
            return false;
        }
    }
    is_password
        || has_word(key, &STRONG_KEY_KEYWORD)
        || is_glued(key)
        || (is_qualified(key) && CONFIG_PLACEHOLDER_VALUE.fits(value).is_none())
        || is_opaque(value)
}

/// Whether a part of a path looks like a secret.
pub(super) fn has_opaque_part(path: &str) -> bool {
    path.split('/')
        .any(|part| OPAQUE_PATH_SEGMENT.fits(part).is_some())
}

const SECRET_KEYS: [&str; 20] = [
    "access_token",
    "refresh_token",
    "id_token",
    "auth_token",
    "token",
    "api_key",
    "apikey",
    "client_secret",
    "secret",
    "password",
    "passwd",
    "private_key",
    "credential",
    "credentials",
    "authorization",
    "bearer",
    "secret_value",
    "raw_secret",
    "secret_input",
    "key_material",
];
const VARIABLE_ENDS: [&str; 7] = [
    "_API_KEY",
    "_TOKEN",
    "_SECRET",
    "_PASSWORD",
    "_PASSWD",
    "_CREDENTIAL",
    "_CREDENTIALS",
];
const KEY_ENDS: [&str; 8] = [
    "apikey",
    "api_key",
    "token",
    "secret",
    "password",
    "passwd",
    "credential",
    "credentials",
];

/// Whether a field with this name holds a secret. It is `agent.redact:_is_python_repr_secret_key` of Hermes.
pub(super) fn is_secret_field(key: &str) -> bool {
    let folded = default_case_fold_str(key);
    let is_upper = key.contains(char::is_uppercase) && !key.contains(char::is_lowercase);
    SECRET_KEYS.contains(&folded.as_str())
        || (is_upper && VARIABLE_ENDS.iter().any(|end| key.ends_with(end)))
        || KEY_ENDS.iter().any(|end| folded.ends_with(end))
        || is_qualified(key)
}

const QUALIFIERS: [&str; 9] = [
    "secret",
    "private",
    "signing",
    "encryption",
    "encrypt",
    "master",
    "hmac",
    "symmetric",
    "access",
];

/// The words of `signingKey` or `signing_key`. It is `agent.redact:_key_name_words` of Hermes.
fn words(key: &str) -> Vec<String> {
    let mut spaced = String::with_capacity(key.len() + 8);
    let mut before = ' ';
    for letter in key.chars() {
        let was_small = before.is_ascii_lowercase() || before.is_ascii_digit();
        if letter.is_ascii_uppercase() && was_small {
            spaced.push('_');
        }
        spaced.push(letter);
        before = letter;
    }
    spaced
        .to_lowercase()
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect()
}

/// It is `agent.redact:_is_qualified_key_name` of Hermes.
fn is_qualified(key: &str) -> bool {
    match words(key).split_last() {
        Some((last, rest)) if last == "key" => {
            rest.iter().any(|word| QUALIFIERS.contains(&word.as_str()))
        }
        _ => false,
    }
}

/// It is `agent.redact:_is_numeric_secret_key` of Hermes.
pub(super) fn is_number_secret(key: &str) -> bool {
    JSON_KEY_NAMES_FULL.fits(key).is_some() || is_secret_field(&JSON_VALUE_SUFFIX.remove(key))
}

/// `text.isdigit()`, but an empty text is a number too.
pub(super) fn is_digits(text: &str) -> bool {
    static DIGITS: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\d*", ""));
    DIGITS.fits(text).is_some()
}
