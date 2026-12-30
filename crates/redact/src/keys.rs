//! Which name of a field says that its value is a key, and which value looks like one.

use std::sync::LazyLock;

use crate::{
    mask,
    pattern::{Flags, Pattern, Result, anywhere, whole},
    python::{fold_case, is_letter},
};

/// The names of fields in JSON whose value is always a key.
pub(crate) const JSON_NAMES: &str = concat!(
    r"(?:api_?[Kk]ey|token|secret|password|pgpassword|mysql_pwd|sshpass|access_token|refresh_token|auth_token|bearer",
    r"|secret_value|raw_secret|secret_input|key_material|client[_.\-]?key[_.\-]?data",
    r"|[\w.\-]*(?:secret|private|signing|encryption|encrypt|master|hmac|symmetric|access)",
    r"[_.\-]?(?:key|Key|KEY))"
);
/// `$NAME` or `${NAME}` of a shell.
pub(crate) const SHELL_VARIABLE: &str = r"\$(?:\{[A-Za-z_]\w*[^}]*\}|[A-Za-z_]\w*)";

/// The words that make a name the name of a key.
static KEY_WORD: LazyLock<Pattern> = LazyLock::new(|| {
    anywhere(
        concat!(
            r"(?:api|auth|access|refresh|session|secret)[ _.\\-]?(?:key|token)",
            r"|token|secret|passwd|password|pass|pw|credential|auth|key"
        ),
        Flags::IGNORE_CASE,
    )
});
/// The words for which also a short or readable value is a key. `token` and `key` alone are not in this list:
/// limits of a model and names of a cache use them too.
static STRONG_KEY_WORD: LazyLock<Pattern> = LazyLock::new(|| {
    anywhere(
        concat!(
            r"(?:api|auth|access|refresh|session|id|bearer)[ _.\\-]?(?:key|token)",
            r"|key[ _.\\-]?material|secret|passwd|password|pass|pw|credential|auth|bearer"
        ),
        Flags::IGNORE_CASE,
    )
});
pub(crate) static PASSWORD_OR_PW: LazyLock<Pattern> =
    LazyLock::new(|| anywhere("passwd|password|pass|pw", Flags::IGNORE_CASE));
static PASSWORD_WORD: LazyLock<Pattern> =
    LazyLock::new(|| anywhere("passwd|password", Flags::IGNORE_CASE));
static WHOLE_JSON_NAME: LazyLock<Pattern> = LazyLock::new(|| whole(JSON_NAMES, Flags::IGNORE_CASE));
/// The words in the name of a setting that make it the name of a key.
pub(crate) static SETTING_WORD: LazyLock<Pattern> =
    LazyLock::new(|| anywhere(SETTING_NAMES, Flags::IGNORE_CASE));
pub(crate) const SETTING_NAMES: &str =
    r"(?:api[ _.\-]?key|token|secret|passwd|password|credential|auth)";
/// The same for YAML and for lists of fields.
pub(crate) const FIELD_NAMES: &str = concat!(
    r"(?:api[ _.\-]?key|token|secret|passwd|password|credential",
    r"|client[ _.\-]?key[ _.\-]?data|(?:private|signing|encryption|master|hmac)[ _.\-]?key)"
);
static FIELD_WORD: LazyLock<Pattern> = LazyLock::new(|| anywhere(FIELD_NAMES, Flags::IGNORE_CASE));

/// If the value of `key=value` or `key: value` is a key that a person must not see.
pub(crate) fn is_secret(name: &str, value: &str) -> Result<bool> {
    Ok(has_key_word(name)? && is_secret_value(name, value)?)
}

/// Like [`is_secret`], for a name that is known as the name of a key.
pub(crate) fn is_secret_value(name: &str, value: &str) -> Result<bool> {
    /// A path, a variable or a list of them.
    static PATH_OR_VARIABLE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"^(?:{SHELL_VARIABLE}|\$\(|~|/)(?:[\w./:-]|{SHELL_VARIABLE})*$"),
            Flags::NONE,
        )
    });
    /// An example or a switch.
    static PLACEHOLDER: LazyLock<Pattern> = LazyLock::new(|| {
        whole(
            concat!(
                r"<[a-z]+(?:[ _-][a-z]+)+>|<(?:key|token|secret|password|value)>",
                r"|true|false|yes|no|null|none|default"
            ),
            Flags::IGNORE_CASE,
        )
    });
    let is_setting = ["true", "false", "yes", "no", "on", "off", "null", "none"]
        .iter()
        .any(|word| value.eq_ignore_ascii_case(word));
    if reads_a_variable(value) || mask::is_masked(value) || is_setting {
        return Ok(false);
    }
    let is_password = has_word(name, &PASSWORD_OR_PW)? || has_password_word(name)?;
    if !is_password
        && PATH_OR_VARIABLE.is_match(value)?
        && (value.starts_with('$') || !has_random_part(value))
    {
        return Ok(false);
    }
    Ok(is_password
        || has_word(name, &STRONG_KEY_WORD)?
        || is_known_variable(name)
        || is_qualified_key(name) && !PLACEHOLDER.is_match(value)?
        || looks_random(value))
}

/// If a program reads the value from a variable, as in `key=os.getenv("KEY")`.
pub(crate) fn reads_a_variable(value: &str) -> bool {
    ["os.getenv", "os.environ", "process.env", "$ENV{"]
        .iter()
        .any(|start| value.starts_with(start))
}

/// If the name of a setting is the name of a key: `API_KEY` and `DB_PW` are, `KEYBOARD` and `secretary` are not.
pub(crate) fn has_key_word(name: &str) -> Result<bool> {
    Ok(has_word(name, &KEY_WORD)? || has_password_word(name)? || is_known_variable(name))
}

/// If `password` or `passwd` ends a word in the name, as in `dbpassword`.
pub(crate) fn has_password_word(name: &str) -> Result<bool> {
    for found in PASSWORD_WORD.find_all(name) {
        if ends_word(name, found?.place(0).end) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// If the pattern matches whole words of the name. `clientSecret` and `APIToken` have two words.
fn has_word(name: &str, pattern: &Pattern) -> Result<bool> {
    for found in pattern.find_all(name) {
        let place = found?.place(0);
        if starts_word(name, place.start) && ends_word(name, place.end) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn starts_word(name: &str, at: usize) -> bool {
    let (before, after) = name.split_at(at);
    let mut after = after.chars();
    let (Some(last), Some(first)) = (before.chars().next_back(), after.next()) else {
        return true;
    };
    !is_letter(last)
        || first.is_uppercase()
            && (last.is_lowercase()
                || last.is_uppercase() && after.next().is_some_and(char::is_lowercase))
}

fn ends_word(name: &str, at: usize) -> bool {
    let is_end = |at: usize| {
        let (before, after) = name.split_at(at);
        after.chars().next().is_none_or(|first| {
            !is_letter(first)
                || first.is_uppercase()
                    && before.chars().next_back().is_some_and(char::is_lowercase)
        })
    };
    is_end(at) || name[at..].starts_with(['s', 'S']) && is_end(at + 1)
}

/// The variables of PostgreSQL, MySQL and sshpass have a password but no word for it.
pub(crate) fn is_known_variable(name: &str) -> bool {
    let name = name.trim_matches(['"', '\'']);
    ["pgpassword", "mysql_pwd", "sshpass"].contains(&fold_case(name).as_str())
}

/// If a name such as `signing_key` says which kind of key it is. `public_key` and `key` are no names of a secret.
fn is_qualified_key(name: &str) -> bool {
    const KINDS: [&str; 9] = [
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
    let mut spaced = String::with_capacity(name.len() + 4);
    let mut last = ' ';
    for letter in name.chars() {
        if letter.is_ascii_uppercase() && (last.is_ascii_lowercase() || last.is_ascii_digit()) {
            spaced.push('_');
        }
        spaced.push(letter);
        last = letter;
    }
    let spaced = spaced.to_lowercase();
    let mut words = spaced
        .split(|letter: char| !letter.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty());
    words.next_back() == Some("key") && words.any(|word| KINDS.contains(&word))
}

/// If a value is made of random letters. `CPU` and `local` are not.
pub(crate) fn looks_random(value: &str) -> bool {
    let length = value.chars().count();
    let only = |is_part: fn(u8) -> bool| value.bytes().all(is_part);
    let some = |is_part: fn(&u8) -> bool| usize::from(value.as_bytes().iter().any(is_part));
    length >= 16 && only(|byte| byte.is_ascii_hexdigit())
        || length >= 20 && only(|byte| byte.is_ascii_alphanumeric() || b"_./+=-".contains(&byte))
        || length >= 12
            && some(u8::is_ascii_lowercase)
                + some(u8::is_ascii_uppercase)
                + some(u8::is_ascii_digit)
                >= 2
}

/// If a path has a part of random letters. A key can start with a `/` too.
pub(crate) fn has_random_part(path: &str) -> bool {
    path.split('/').any(|part| {
        let has = |is_part: fn(&u8) -> bool| part.as_bytes().iter().any(is_part);
        part.chars().count() >= 16
            && !part.contains('.')
            && has(u8::is_ascii_lowercase)
            && has(u8::is_ascii_uppercase)
            && has(u8::is_ascii_digit)
    })
}

/// If a field of JSON or of a printed `dict` has a key, by its name alone.
pub(crate) fn is_field_of_key(name: &str) -> bool {
    const NAMES: [&str; 6] = [
        "authorization",
        "bearer",
        "private_key",
        "secret_value",
        "secret_input",
        "key_material",
    ];
    const ENDS: [&str; 8] = [
        "apikey",
        "api_key",
        "token",
        "secret",
        "password",
        "passwd",
        "credential",
        "credentials",
    ];
    let folded = fold_case(name);
    NAMES.contains(&folded.as_str())
        || ENDS.iter().any(|end| folded.ends_with(end))
        || is_qualified_key(name)
}

/// If a field of JSON always has a key, by its name alone.
pub(crate) fn is_json_name(name: &str) -> Result<bool> {
    WHOLE_JSON_NAME.is_match(name)
}

/// If a number in a field with this name is a key.
pub(crate) fn is_field_of_numeric_key(name: &str) -> Result<bool> {
    Ok(is_json_name(name)? || is_field_of_key(&without_value(name.to_owned())?))
}

/// The name without `_value` at the end: `api_key_value` has the key itself. A line end can come after it.
pub(crate) fn without_value(name: String) -> Result<String> {
    static VALUE: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r"[_.\-]?(?:value|Value|VALUE)$", Flags::NONE));
    VALUE.replace(name, |_| Ok(Some(String::new())))
}

/// If a field of JSON has a key under a name that is not in the list of [`is_json_name`].
pub(crate) fn is_secret_json_field(name: &str, value: &str) -> Result<bool> {
    Ok(!is_json_name(name)?
        && (has_word(name, &FIELD_WORD)? || has_password_word(name)?)
        && !is_placeholder(value)?
        && is_secret(name, value)?
        // `password_expires_at` is a time, and `token_url` is an address.
        && is_field_of_key(&without_value(name.to_owned())?))
}

/// If a value only stands for a password in a text that explains something: `<password>` or `${PASSWORD}`.
pub(crate) fn is_placeholder(value: &str) -> Result<bool> {
    static PLACEHOLDER: LazyLock<Pattern> = LazyLock::new(|| {
        whole(
            r"<(?:[a-z][a-z_ -]*|[A-Z][A-Z_ -]*)>|\$\{?[A-Z_][A-Z0-9_]*\}?|%[A-Z_][A-Z0-9_]*%",
            Flags::NONE,
        )
    });
    PLACEHOLDER.is_match(value)
}

/// If the password of an address is a template, an example or the name of the field.
pub(crate) fn is_placeholder_in_address(password: &str) -> Result<bool> {
    const WORDS: [&str; 7] = ["password", "passwd", "pass", "pw", "pwd", "secret", "token"];
    Ok(password.starts_with('{') && password.ends_with('}')
        || is_placeholder(password)?
        || WORDS.contains(&fold_case(password).as_str()))
}
