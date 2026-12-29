//! Keys in settings: `NAME=value`, `name = value` and `name: value`.

use std::sync::LazyLock;

use crate::{
    headers,
    keys::{
        FIELD_NAMES, SETTING_NAMES, SETTING_WORD, has_key_word, has_password_word, is_field_of_key,
        is_placeholder, is_secret, looks_random,
    },
    mask::Hide,
    pattern::{Flags, Found, Pattern, Result, anywhere},
    python::{back, fold_case, forward, is_digit, is_space, is_word},
};

/// The number of a line, as `grep -n` and `cat -n` write it.
pub(crate) const LINE_NUMBER: &str = r"(?:[0-9]+(?:[|:\-]|\t)[ \t]*)?";

/// Hides the values in `NAME=value`. An address can have the same form in its query, so most of these rules leave a
/// text with an address as it is.
pub(crate) fn redact_equals(mut text: String, hide: Hide<'_>) -> Result<String> {
    /// A name in capital letters is almost never a usual word.
    static CAPITALS: LazyLock<Pattern> = LazyLock::new(|| {
        const NAMES: &str = "(?:API_?KEY|KEY|TOKEN|SECRET|PASSWORD|PASSWD|PASS|PW|CREDENTIAL|AUTH)";
        anywhere(
            &format!(r#"([A-Z0-9_]{{0,50}}{NAMES}[A-Z0-9_]{{0,50}})\s*=\s*("\S+"|'\S+'|\S+)"#),
            Flags::NONE,
        )
    });
    static SMALL_LETTERS: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            concat!(
                r"(?<![a-z0-9_])([a-z0-9_]+(?:_|^)(?:key|pass|pw|token|secret|password|passwd|credential|auth))",
                r#"\s*=\s*("\S+"|'\S+'|\S+)"#
            ),
            Flags::IGNORE_CASE,
        )
    });
    static WITH_DOTS: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r"(?<![A-Za-z0-9_.\-])([A-Za-z0-9_\-]+\.[A-Za-z0-9_.\-]*",
                SETTING_NAMES,
                r"[A-Za-z0-9_.\-]*|[A-Za-z0-9_.\-]*",
                SETTING_NAMES,
                r"[A-Za-z0-9_.\-]*\.[A-Za-z0-9_.\-]+)=([^\s&]+)",
            ]
            .concat(),
            Flags::IGNORE_CASE,
        )
    });
    static AT_LINE_START: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r"(^[ \t]*",
                LINE_NUMBER,
                r"(?:export[ \t]+)?[A-Za-z0-9_\-]*",
                SETTING_NAMES,
                r"[A-Za-z0-9_\-]*)=([^\s&]+)",
            ]
            .concat(),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    if !text.contains('=') || !can_have_name(&text) {
        return Ok(text);
    }
    text = headers::redact_cookie_setting(text, hide)?;
    // A rule can hide the address itself, so each one looks again.
    let has_address = |text: &str| text.contains("://");
    // The next rule would hide only the first word of a value with spaces.
    if !has_address(&text) && SETTING_WORD.is_match(&text)? {
        text = redact_spaced(text, hide)?;
    }
    text = CAPITALS.replace(text, |found| hide_setting(found, hide))?;
    if !has_address(&text) {
        text = SMALL_LETTERS.replace(text, |found| hide_setting(found, hide))?;
    }
    if !has_address(&text) && SETTING_WORD.is_match(&text)? {
        text = WITH_DOTS.replace(text, |found| hide_setting(found, hide))?;
        text = AT_LINE_START.replace(text, |found| hide_setting(found, hide))?;
        text = redact_spaced(text, hide)?;
    }
    Ok(text)
}

/// A quick look for the words in the names of the rules for `=`.
fn can_have_name(text: &str) -> bool {
    if !text.is_ascii() {
        return true;
    }
    let text = text.to_ascii_lowercase();
    [
        "cookie",
        "key",
        "token",
        "secret",
        "pass",
        "pw",
        "credential",
        "auth",
    ]
    .iter()
    .any(|word| text.contains(word))
}

fn hide_setting(found: &Found<'_>, hide: Hide<'_>) -> Result<Option<String>> {
    let (name, value) = (found.group(1), found.group(2));
    let (quote, value) = match without_quotes(value) {
        (_, "") => ("", value),
        parts => parts,
    };
    if !is_secret(name, value)? {
        return Ok(None);
    }
    Ok(Some([name, "=", quote, &hide.hide(value), quote].concat()))
}

/// Hides the value in `name = value`. Programs are written in this form too, so the value must look like a setting.
fn redact_spaced(text: String, hide: Hide<'_>) -> Result<String> {
    static SPACED: LazyLock<Pattern> = LazyLock::new(|| anywhere(r"[ \t]=|=[ \t]", Flags::NONE));
    const VALUE: &str = concat!(
        r"(?:[ \t]++=(?![=>~])[ \t]*+|=(?![=>~])[ \t]++)",
        r#"(?:(?P<quoted>"(?:\\.|[^"\\\n])++"|'(?:\\.|[^'\\\n])++')(?=[ \t]*+(?:[;,#]|//|\r?$))"#,
        r#"|(?P<uv>[^\s'"]++)(?=(?:[ \t]++[#;][^\n]*+)?[ \t]*+\r?$))"#
    );
    /// The only space in a name is the one in `api key`.
    const SPACE: &str = "(?<=[Aa][Pp][Ii]) (?=[Kk][Ee][Yy])";
    static WITH_DOTS: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(
                r"(?<![A-Za-z0-9_.\-])(?!(?<=[Aa][Pp][Ii] )[Kk][Ee][Yy])(?P<key>(?P<name>(?:[A-Za-z0-9_\-]++|{SPACE})*+\.(?:[A-Za-z0-9_.\-]++|{SPACE})*+)){VALUE}"
            ),
            Flags::MULTI_LINE,
        )
    });
    static AT_LINE_START: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(
                r"(?P<key>^[ \t]*{LINE_NUMBER}(?:export[ \t]+)?(?P<name>(?:[A-Za-z0-9_.\-]++|{SPACE})++)){VALUE}"
            ),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    if !SPACED.is_match(&text)? {
        return Ok(text);
    }
    let text = WITH_DOTS.replace(text, |found| hide_spaced(found, names_key_after_dot, hide))?;
    AT_LINE_START.replace(text, |found| hide_spaced(found, names_key, hide))
}

fn hide_spaced(
    found: &Found<'_>,
    names_key: fn(&str) -> Result<bool>,
    hide: Hide<'_>,
) -> Result<Option<String>> {
    let (key, name) = (found.group(1), found.group(2));
    let quoted = found.named("quoted").map(|quoted| quoted.range());
    let place = match (&quoted, found.named("uv")) {
        (Some(quoted), _) => quoted.start + 1..quoted.end - 1,
        (None, Some(value)) => value.range(),
        (None, None) => return Ok(None),
    };
    let value = &found.text[place.clone()];
    let looks_like_key = if quoted.is_some() {
        is_quoted_key(key, value)
    } else {
        !is_program(key, value)
    };
    if !names_key(name)? || !looks_like_key || !is_secret(key, value)? {
        return Ok(None);
    }
    Ok(Some(found.with(place, &hide.hide(value))))
}

/// If a name without a dot names a key. Only `api.key` and `api key` can have a sign inside.
fn names_key(name: &str) -> Result<bool> {
    if let Some((before, after)) = name.split_once(['.', ' ']) {
        let last = &before[back(before, 3)..];
        let first = &after[..forward(after, 0, 3)];
        if after.contains(['.', ' '])
            || last.to_lowercase() != "api"
            || first.to_lowercase() != "key"
        {
            return Ok(false);
        }
    }
    SETTING_WORD.is_match(name)
}

/// If a name with dots names a key: after its first part, or before a dot that is not at its end.
fn names_key_after_dot(name: &str) -> Result<bool> {
    let first = name.find('.').filter(|at| *at > 0);
    let last = name
        .char_indices()
        .next_back()
        .and_then(|(end, _)| name[..end].rfind('.'));
    if let Some(first) = first
        && SETTING_WORD.find(name, first + 1)?.is_some()
    {
        return Ok(true);
    }
    last.map_or(Ok(false), |last| SETTING_WORD.is_match(&name[..last]))
}

/// If a value without quotes is a part of a program, such as `getpass()`, `self.x` or `None`.
fn is_program(key: &str, value: &str) -> bool {
    let folded = fold_case(value);
    let name = key
        .rsplit(|letter: char| !(letter == '$' || letter == '-' || is_word(letter)))
        .next()
        .unwrap_or_default();
    value.contains(['(', '[', '{'])
        || value.ends_with(';')
        || ["none", "null", "true", "false", "nil", "undefined"].contains(&folded.as_str())
        || folded == fold_case(name)
        || !looks_random(value)
        || is_path_of_names(value) && (value.contains('.') || !value.contains(is_digit))
}

/// `self.settings.token`
fn is_path_of_names(value: &str) -> bool {
    value.split('.').all(|name| {
        name.starts_with(|first: char| first.is_ascii_alphabetic() || matches!(first, '_' | '$'))
            && name.chars().all(|letter| letter == '$' || is_word(letter))
    })
}

/// If a value in quotes is a key. In a program, `auth_type = "oauth"` is only a word.
fn is_quoted_key(key: &str, value: &str) -> bool {
    let name = key
        .rsplit(|letter: char| !(letter == '-' || is_word(letter)))
        .next()
        .unwrap_or_default()
        .replace('-', "_");
    fold_case(value) != fold_case(&name)
        && (is_field_of_key(&name) || !value.contains(is_space) && looks_random(value))
}

/// Hides the values in `name: value`.
pub(crate) fn redact_yaml(text: String, hide: Hide<'_>) -> Result<String> {
    /// A value in quotes that has no end goes to the end of its line.
    static SETTING: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r"(^[ \t]*",
                LINE_NUMBER,
                r"[A-Za-z0-9_.\-]*",
                FIELD_NAMES,
                r"[A-Za-z0-9_.\-]*)(:[ \t]*)",
                r#"("(?:\\[^\r\n]|[^"\\\r\n])*"|'(?:''|[^'\r\n])*'|['"][^\r\n]*|[^\s&]+)"#,
            ]
            .concat(),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    if !text.contains(':') || text.contains("://") {
        return Ok(text);
    }
    SETTING.replace(text, |found| {
        let (quote, value) = without_quotes(found.group(3));
        // Without quotes, the pattern stops at a space, but `{{ secrets.KEY }}` goes on.
        let rest = &found.text[found.place(3).start..];
        let line = rest
            .split('\n')
            .next()
            .unwrap_or_default()
            .trim_end_matches(is_space);
        let example = if quote.is_empty() { line } else { value };
        let can_be_example =
            !quote.is_empty() || !line.contains('-') && headers::is_reference(line)?;
        if !quote.is_empty() && value.is_empty()
            || can_be_example && (is_placeholder(example)? || is_template(example))
            || !is_secret(found.group(1), value)?
        {
            return Ok(None);
        }
        Ok(Some(
            [
                found.group(1),
                found.group(2),
                quote,
                &hide.hide(value),
                quote,
            ]
            .concat(),
        ))
    })
}

/// The quote around a value, and the value in it.
fn without_quotes(text: &str) -> (&str, &str) {
    for quote in ["\"", "'"] {
        if let Some(rest) = text.strip_prefix(quote)
            && let Some(value) = rest.strip_suffix(quote)
        {
            return (&text[..1], value);
        }
    }
    ("", text)
}

/// `{{ … }}` of Helm and Jinja.
fn is_template(value: &str) -> bool {
    value.starts_with("{{") && value.ends_with("}}")
}

/// Hides the values in a list of fields, as some programs print it: `field password: CONCEALED = "…"`.
pub(crate) fn redact_labelled(text: String, hide: Hide<'_>) -> Result<String> {
    static FIELD: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r"(^[ \t]{0,64}",
                LINE_NUMBER,
                r"(?:db[ \t]{1,8})?field[ \t]{1,8}[A-Za-z0-9_.\-]{0,64}",
                FIELD_NAMES,
                r"[A-Za-z0-9_.\-]{0,64})",
                r#"(:[ \t]{0,16}(?:[A-Za-z][A-Za-z0-9_\[\],.]{0,63}[ \t]{0,16}=[ \t]{0,16}|(?=['"])))"#,
                r#"("(?:\\[^\r\n]|[^"\\\r\n])*+"|'(?:''|[^'\r\n])*+'|['"][^\r\n]*+"#,
                r"|<[^<>\r\n]{1,128}>|\$\{[^}\r\n]{1,128}\}|[^\s&]++)",
            ]
            .concat(),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    if !text.contains(':') {
        return Ok(text);
    }
    FIELD.replace(text, |found| {
        let (name, sign) = (found.group(1), found.group(2));
        let (quote, value) = without_quotes(found.group(3));
        if value.is_empty() || is_placeholder(value)? || is_template(value) || !has_key_word(name)?
        {
            return Ok(None);
        }
        // A field with a type has a token, whatever the name says.
        let is_token = sign.contains('=') && !has_password_word(name)?;
        if !is_secret(if is_token { "api_token" } else { name }, value)? {
            return Ok(None);
        }
        Ok(Some([name, sign, quote, &hide.hide(value), quote].concat()))
    })
}
