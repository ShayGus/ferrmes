//! Keys in the options of a command: `--token …`, `docker login -p …`, and the connection text of Azure.

use std::sync::LazyLock;

use crate::{
    keys::{PASSWORD_OR_PW, has_random_part},
    mask::{Hide, is_marker},
    pattern::{Flags, Found, Pattern, Result, anywhere, whole},
    python::{is_digit, is_space},
};

const OPTIONS: &str = concat!(
    r"(?:password|passwd|passphrase|pass|token|api[-_]?key|apikey",
    r"|client[-_]?secret|access[-_]?key|account[-_]?key|auth[-_]?token|session[-_]?token",
    r"|secret|bearer|credential)s?"
);
/// A value in quotes, or one word. A value whose quote has no end goes to the end of its line.
const VALUE: &str = concat!(
    r#""(?:\\[\s\S]|[^"\\]){1,512}+"|'(?:'\\''|[^']){1,512}+'"#,
    r#"|["'][^\n]*+|\S++"#
);

pub(crate) fn redact(mut text: String, hide: Hide<'_>) -> Result<String> {
    /// A `-` directly after a closed part is a minus in a program.
    static OPTION: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r"(?P<flag>(?:(?<![\w-])--|(?<![\w\-)}\]])-)",
                OPTIONS,
                r")(?P<sep>\s*+=|\s++)(?P<value>",
                VALUE,
                ")",
            ]
            .concat(),
            Flags::IGNORE_CASE,
        )
    });
    static LOGIN: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r"(?P<flag>\b(?:docker|podman|nerdctl)\s+login\b[^\n;|&]*?\s-p\s*)(?P<value>",
                VALUE,
                ")",
            ]
            .concat(),
            Flags::NONE,
        )
    });
    /// The same options as a list in a program: `["docker", "login", "-p", "…"]`.
    static OPTION_IN_LIST: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r#"(?P<flag>(?P<q>['"])(?:--?"#,
                OPTIONS,
                r"|(?:docker|podman|nerdctl)(?P=q)\s*,\s*(?P=q)login(?P=q)[^\n\])]*?(?P=q)-p)(?P=q))",
                r"(?P<sep>\s*,\s*)",
                r#"(?P<value>"(?!-)(?:\\.|[^"\\\s]){1,512}+"|'(?!-)(?:\\.|[^'\\\s]){1,512}+')(?!\s*:)"#,
            ]
            .concat(),
            Flags::IGNORE_CASE,
        )
    });
    /// The value of a signature is a query itself, and ends after its `sig=`.
    static AZURE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            concat!(
                r#"(?P<flag>(?<![^;,?&'"\s])(?:AccountKey|SharedAccessKey|(?P<sas>SharedAccessSignature))"#,
                r"(?:=|[ \t]*+=[ \t]*+(?=[A-Za-z+/]*+[0-9])(?=(?:[A-Za-z0-9+/]{16,}+={0,2}+|[A-Za-z0-9+/]{16,}={0,2})(?![\w.(]))))",
                r#"(?P<value>(?(sas)(?:(?!sig=)[^;\s'"&),`|]++&)*+(?:sig=)?[^;\s'"&),`|]*+|[^;\s'"&]++))"#
            ),
            Flags::IGNORE_CASE,
        )
    });
    static OPTION_START: LazyLock<Pattern> =
        LazyLock::new(|| anywhere("-{1,2}[A-Za-z]", Flags::NONE));
    static LOGIN_START: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r"(?:docker|podman|nerdctl)\s+login\b", Flags::IGNORE_CASE));
    static AZURE_NAME: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            "(?:AccountKey|SharedAccessKey|SharedAccessSignature)",
            Flags::IGNORE_CASE,
        )
    });
    let has_option = OPTION_START.is_match(&text)?;
    if text.contains(['=', ' ']) {
        if has_option {
            text = OPTION.replace(text, |found| {
                let value = found.named("value").map_or("", |value| value.as_str());
                if is_no_key(found, value)? {
                    Ok(None)
                } else {
                    hide_value(found, hide)
                }
            })?;
        }
        if LOGIN_START.is_match(&text)? {
            text = LOGIN.replace(text, |found| hide_value(found, hide))?;
        }
    }
    if has_option && text.contains(',') {
        text = OPTION_IN_LIST.replace(text, |found| {
            let value = found.named("value").map_or("", |value| value.as_str());
            if is_no_key(found, value.trim_matches(QUOTES))? {
                Ok(None)
            } else {
                hide_value(found, hide)
            }
        })?;
    }
    if AZURE_NAME.is_match(&text)? {
        text = AZURE.replace(text, |found| hide_value(found, hide))?;
    }
    Ok(text)
}

const QUOTES: [char; 2] = ['\'', '"'];

/// Hides the value of an option, with its quotes. The name of a variable and a number are no key.
fn hide_value(found: &Found<'_>, hide: Hide<'_>) -> Result<Option<String>> {
    let Some(value) = found.named("value") else {
        return Ok(None);
    };
    let key = value.as_str().trim_matches(QUOTES);
    let after = &found.text[value.end()..];
    if key.is_empty()
        || is_marker(key.trim_matches(is_space), after)?
        || key.starts_with(['$', '<', '{', '%'])
        || key.chars().all(is_digit)
    {
        return Ok(None);
    }
    Ok(Some(found.with(value.range(), &hide.hide(key))))
}

/// If the text after an option is no key, but the next word or the name of a file.
fn is_no_key(found: &Found<'_>, value: &str) -> Result<bool> {
    /// The name of a value in a help text, a usual word, the next option or an example.
    static WORD: LazyLock<Pattern> = LazyLock::new(|| {
        whole(
            concat!(
                r"(?:[A-Z][A-Z_]*|[a-z]{1,8}|[a-z]{1,8}_[a-z]{1,8}|[a-z]{1,8}[A-Z][a-z]{1,8})[\]).,:;]*",
                r"|[-\[(<].*|[a-z][\w-]*=.*",
                r"|\S*(?:xxx|XXX|\.\.\.)"
            ),
            Flags::NONE,
        )
    });
    let named = |name| found.named(name).map_or("", |part| part.as_str());
    let is_word =
        !named("sep").contains('=') && !value.starts_with(QUOTES) && WORD.is_match(value)?;
    let path = value.trim_matches(QUOTES);
    let is_path = ["/", "~", "./", "../"]
        .iter()
        .any(|start| path.starts_with(start))
        && !has_random_part(path);
    Ok(is_word || is_path && !PASSWORD_OR_PW.is_match(named("flag"))?)
}
