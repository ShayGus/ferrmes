//! Keys in the headers of HTTP, as a program or a person writes them: in a line, for `curl`, or in JSON.

use std::sync::LazyLock;

use crate::{
    fields::{Surrogates, hide_json_value, json_value},
    keys::{SHELL_VARIABLE, is_secret_value, reads_a_variable},
    mask::{Hide, is_masked, mask},
    pattern::{Flags, Found, Pattern, Result, anywhere, whole},
    python::{back, is_space},
};

/// The headers whose value is a key.
const NAMES: &str =
    "(?:x-api-key|x-goog-api-key|api-key|apikey|x-api-token|x-auth-token|x-access-token)";
/// The part of a `curl` command in front of a header.
const OPTION: &str = r"(?:^|[ \t])(?:-H(?:(?:[ \t]|\\\r?\n)*|=)|--header(?:(?:[ \t]|\\\r?\n)+|=))";
/// The letters in the name of a cookie.
const COOKIE_NAME: &str = r"[!#$%&'*+\-.^_`|~0-9A-Za-z]+=";

/// If a value only says where the key is, such as `$API_KEY`, `$(cat key.txt)`, `{{ secrets.KEY }}` or `<token>`.
pub(crate) fn is_reference(value: &str) -> Result<bool> {
    static WHOLE: LazyLock<Pattern> = LazyLock::new(|| whole(&reference(), Flags::NONE));
    let value = value.trim_matches(is_space).trim_matches(['"', '\'']);
    Ok(WHOLE
        .find(value, 0)?
        .is_some_and(|found| has_no_key(&found)))
}

/// If such a value starts at `at` and is a whole word.
fn is_reference_at(text: &str, at: usize) -> Result<bool> {
    static START: LazyLock<Pattern> = LazyLock::new(|| anywhere(&reference(), Flags::NONE));
    Ok(START.find_at(text, at)?.is_some_and(|found| {
        let after = text[found.place(0).end..].chars().next();
        has_no_key(&found) && after.is_none_or(|after| " \t\r\n\"'".contains(after))
    }))
}

fn reference() -> String {
    /// The commands that only read a key. Others, such as `printf`, can have the key itself behind them.
    const COMMANDS: [&str; 17] = [
        "cat",
        "printenv",
        "op read",
        "op item get",
        "pass show",
        "gopass show",
        "gcloud secrets versions access",
        "gcloud auth print-access-token",
        "gcloud auth print-identity-token",
        "gcloud auth application-default print-access-token",
        "gh auth token",
        "vault kv get",
        "vault read",
        "vault print token",
        "security find-generic-password",
        "security find-internet-password",
        "secret-tool lookup",
    ];
    /// `=` in a word gives a value to the command, unless the word is an option.
    const LETTER: &str = r"(?:[^()<>|&;$`=\s]++|\$(?:\{[A-Za-z_]\w*\}|[A-Za-z_]\w*+))";
    const NAME: &str = r"[A-Za-z_$][\w$]*+(?:\.[A-Za-z_$][\w$]*+)*+";
    let commands = COMMANDS.join("|").replace(' ', r"[ \t]+");
    let words = format!(r"(?:[ \t]+(?:-{LETTER}*+(?:={LETTER}*+)?|(?!-){LETTER}++)){{0,24}}[ \t]*");
    let path = format!(r#"\.?{NAME}(?:\[\s*(?:'[\w.-]+'|"[\w.-]+"|\d+)\s*\])*"#);
    let template = format!(r"\s*{path}(?:\s*\|\s*{NAME})*\s*");
    [
        &format!(r"(?:(?P<name>\\?\$\{{(?:env:)?{NAME}\}}"),
        r"|\$[A-Z_][A-Z0-9_]*+|\$env:[A-Za-z_]\w*+",
        r"|\{[A-Za-z_][\w.]*+\}|%(?:\([A-Za-z_]\w*+\))?s|%[A-Z_][A-Z0-9_]*+%",
        r"|(?:\$env|process\.env|import\.meta\.env)\.[A-Za-z_]\w*+)",
        &format!(r"|\$\((?:{commands})(?![\w.-]){words}\)"),
        &format!(r"|\{{\{{(?:{template}\}}\}}|\.?(?:{NAME})?)|<[A-Za-z][\w.-]*+>"),
        r")[`)\]},;]*",
    ]
    .concat()
}

/// If the text of a command or a template has no part that looks like a key.
fn has_no_key(found: &Found<'_>) -> bool {
    let is_key = |part: &str| {
        part.len() >= 16 || part.len() >= 8 && part.bytes().any(|byte| byte.is_ascii_digit())
    };
    found.get(1).is_some()
        || !found
            .group(0)
            .split(|letter: char| !letter.is_ascii_alphanumeric())
            .any(is_key)
}

/// Hides the key in `Authorization: Bearer …`. The name and the kind stay.
pub(crate) fn redact_authorization(text: String) -> Result<String> {
    static NAME: LazyLock<Pattern> = LazyLock::new(|| anywhere("uthorization", Flags::IGNORE_CASE));
    static HEADER: LazyLock<Pattern> = LazyLock::new(|| {
        /// A kind with no key after it.
        const KIND: &str = r#"(?:bearer|basic|bot|token|digest|negotiate|ntlm|oauth)(?=[`)\],.;:!?]*(?:[\s"']|$))"#;
        anywhere(
            &format!(
                r#"((?:Proxy-)?Authorization:\s*)(?!\\s[*+?])(`?[A-Za-z][\w.+-]*\s+)?(?!{KIND})([^\s"']+)"#
            ),
            Flags::IGNORE_CASE,
        )
    });
    if !NAME.is_match(&text)? {
        return Ok(text);
    }
    HEADER.replace(text, |found| {
        let key = found.group(3);
        let is_reference = is_reference(key)?
            || key.starts_with("$(") && is_reference_at(found.text, found.place(3).start)?;
        Ok((!is_reference).then(|| found.with(found.place(3), &mask(key))))
    })
}

/// Hides the values of the headers for keys and cookies. The ones in JSON are in [`redact_json`].
pub(crate) fn redact(mut text: String) -> Result<String> {
    static LINE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"(^[ \t]*(?:[<>][ \t]+)?{NAMES}[ \t]*:[ \t]*)([^\r\n]+)"),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    static IN_QUOTES: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r#"({OPTION}")({NAMES}:[ \t]*)((?:\\\r?\n|\\.|[^"\\\r\n])+)(")"#),
            Flags::IGNORE_CASE,
        )
    });
    static IN_SINGLE_QUOTES: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"({OPTION}')({NAMES}:[ \t]*)([^'\r\n]+)(')"),
            Flags::IGNORE_CASE,
        )
    });
    static WITHOUT_QUOTES: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"({OPTION}{NAMES}:)((?:\\[^\r\n]|[^ \t\r\n;&|<>()$`\\])+)"),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    /// In a line with other text. A sign such as `;` ends the value only if a space or another sign follows.
    static IN_LINE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                "(",
                NAMES,
                r"[ \t]*:[ \t]*)((?:[<(&;|]+(?![\s;&|<>()]|$))?",
                r#"(?:[^\s"';&|<>()`\\]++|[;&|](?![\s;&|<>()]|$))++)"#,
            ]
            .concat(),
            Flags::IGNORE_CASE,
        )
    });
    text = LINE.replace(text, hide_line)?;
    for pattern in [&IN_QUOTES, &IN_SINGLE_QUOTES] {
        text = pattern.replace(text, |found| {
            Ok((!is_reference(found.group(3))?).then(|| found.with(found.place(3), "***")))
        })?;
    }
    text = WITHOUT_QUOTES.replace(text, |found| {
        Ok((!is_reference(found.group(2))?).then(|| found.with(found.place(2), "***")))
    })?;
    text = IN_LINE.replace(text, hide_in_line)?;
    redact_cookies(text)
}

fn hide_in_line(found: &Found<'_>) -> Result<Option<String>> {
    /// The end of a `curl` option: then the header has no value, and the address of the command follows it.
    static OPTION_BEFORE: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r#"(?:-H|--header)(?:[ \t]*|=)["']?$"#, Flags::IGNORE_CASE));
    let before = &found.text[..found.place(0).start];
    let before = &before[back(before, 32)..];
    let value = found.place(2);
    let stays = OPTION_BEFORE.is_match(before)?
        || is_reference(&found.text[value.clone()])?
        || is_reference_at(found.text, value.start)?;
    Ok((!stays).then(|| found.with(value, "***")))
}

/// Hides the value of a header that has a line for itself.
fn hide_line(found: &Found<'_>) -> Result<Option<String>> {
    /// A `curl` option at the end of the line before. The next line is its value.
    static OPTION_BEFORE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"(?:^|[ \t])(?:-H|--header)(?:[ \t]+|=).*\\[ \t]*$",
            Flags::IGNORE_CASE,
        )
    });
    static HIDDEN: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"\A(?:\*{3}|«redacted(?::[^»\s]*|-secret)»|\[REDACTED\])(?:\s|$)",
            Flags::NONE,
        )
    });
    let lines_before = found.text[..found.place(0).start].rsplit_once('\n');
    if let Some((lines, _)) = lines_before {
        let line = lines.rsplit('\n').next().unwrap_or_default();
        let line = line.trim_end_matches('\r');
        if line.trim_end_matches(is_space).ends_with('\\') && OPTION_BEFORE.is_match(line)? {
            return Ok(None);
        }
    }
    let value = found.place(2);
    let stays = HIDDEN.is_match(found.group(2))? || is_reference(found.group(2))?;
    Ok((!stays).then(|| found.with(value, "***")))
}

/// Hides the cookies in the headers `Cookie` and `Set-Cookie`. A text about a cookie has no `name=value`.
fn redact_cookies(mut text: String) -> Result<String> {
    static LINE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"(^[ \t]*(?:[<>][ \t]+)?(?:Set-)?Cookie:[ \t]*)({COOKIE_NAME}[^\r\n]*)"),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    static IN_QUOTES: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(
                r#"({OPTION}"(?:Set-)?Cookie:[ \t]*)({COOKIE_NAME}(?:\\\r?\n|\\.|[^"\\\r\n])*)(")"#
            ),
            Flags::IGNORE_CASE,
        )
    });
    static IN_SINGLE_QUOTES: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"({OPTION}'(?:Set-)?Cookie:[ \t]*)({COOKIE_NAME}[^'\r\n]*)(')"),
            Flags::IGNORE_CASE,
        )
    });
    static WITHOUT_QUOTES: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(
                r"({OPTION}(?:Set-)?Cookie:[ \t]*)({COOKIE_NAME}(?:\\[^\r\n]|[^ \t\r\n;&|<>()$`\\])*)"
            ),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    /// In a line with other text. `Set-Cookie:` can also have a long key without a name.
    static IN_LINE: LazyLock<Pattern> = LazyLock::new(|| {
        let pair =
            format!(r#"{COOKIE_NAME}(?:"[^"\r\n]*+"|(?:[^\s;\\"'`]++|'(?![\s'"`;&|<>()]|$))*+)"#);
        anywhere(
            &format!(
                r#"(\b(?P<set>Set-)?Cookie:[ \t]*)((?:{pair}(?:;[ \t]*{pair})*+|(?(set)[^\s\\"';&|<>()$`*=]{{16,}}+(?![^\s;])|(?!))))"#
            ),
            Flags::IGNORE_CASE,
        )
    });
    text = LINE.replace(text, hide_line)?;
    for pattern in [&IN_QUOTES, &IN_SINGLE_QUOTES, &WITHOUT_QUOTES] {
        text = pattern.replace(text, |found| Ok(Some(found.with(found.place(2), "***"))))?;
    }
    IN_LINE.replace(text, |found| Ok(Some(found.with(found.place(3), "***"))))
}

/// Hides the values of these headers in JSON. A value without its end goes to the end of the line.
pub(crate) fn redact_json(
    mut text: String,
    hide: Hide<'_>,
    mut surrogates: Option<&mut Surrogates<'_>>,
) -> Result<String> {
    const COOKIES: &str = "(?:Set-)?Cookie";
    const LETTER: &str = r#"(?:\\[^\r\n]|[^"\\\r\n])"#;
    static KEY: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r#"("{NAMES}"\s*:\s*")({LETTER}+)(")"#),
            Flags::IGNORE_CASE,
        )
    });
    static COOKIE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r#"("{COOKIES}"\s*:\s*")({LETTER}*)(")"#),
            Flags::IGNORE_CASE,
        )
    });
    static KEY_WITHOUT_END: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r#"("{NAMES}"\s*:\s*")({LETTER}*(?:\\)?)(?=\r?\n|\Z)"#),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    static COOKIE_WITHOUT_END: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r#"("{COOKIES}"\s*:\s*")({LETTER}*(?:\\)?)(?=\r?\n|\Z)"#),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    });
    static VARIABLE: LazyLock<Pattern> = LazyLock::new(|| whole(SHELL_VARIABLE, Flags::NONE));
    for pattern in [&KEY, &COOKIE] {
        text = pattern.replace(text, |found| {
            let value = json_value(found.group(2), surrogates.as_deref_mut());
            // The pattern also finds `COOKİE`, but its small letters are not `cookie`.
            let is_key = if found.group(1).to_lowercase().contains("cookie") {
                is_cookie(&value, false)?
            } else {
                !is_masked(&value) && !reads_a_variable(&value) && !VARIABLE.is_match(&value)?
            };
            Ok(is_key.then(|| hide_json_value(found, &value, hide)))
        })?;
    }
    for pattern in [&KEY_WITHOUT_END, &COOKIE_WITHOUT_END] {
        text = pattern.replace(text, |found| {
            Ok(Some(hide_json_value(
                found,
                &json_value(found.group(2), surrogates.as_deref_mut()),
                hide,
            )))
        })?;
    }
    Ok(text)
}

/// If a value is a cookie. `name=value` always is one. Else a name such as `SESSION_COOKIE` is as strong as
/// `SESSION_TOKEN`, and for `cookie` alone the value must look like a key.
fn is_cookie(value: &str, has_long_name: bool) -> Result<bool> {
    let name = if has_long_name {
        "session_token"
    } else {
        "cookie"
    };
    Ok(!value.starts_with("«redacted")
        && (value.contains('=') && !value.starts_with('$') || is_secret_value(name, value)?))
}

/// Hides the value of `cookie=` and `SESSION_COOKIE=`.
pub(crate) fn redact_cookie_setting(text: String, hide: Hide<'_>) -> Result<String> {
    static SETTING: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            concat!(
                r"(?<![\w?&])((?:[A-Za-z0-9]+_)*+cookie\s*=(?!=)\s*)",
                r#"(?:(?P<quoted>"(?:[^"\\\r\n]|\\.)*+"|'(?:[^'\\\r\n]|\\.)*+')"#,
                r#"(?P<tail>(?:\\.|'[^'\r\n]*+'|"[^"\s\\,:{}\[\]]*+"|[^\s"'\\;&|<>(),]++)*+)"#,
                r#"|(?P<bare>(?:[^\s"'`\\;,&|<>()]++|&(?![&\s]|$)|;(?=[!#$%'*+\-.^_|~0-9A-Za-z]++=))++))"#
            ),
            Flags::IGNORE_CASE,
        )
    });
    SETTING.replace(text, |found| {
        let name = found.group(1);
        let quoted = found.place(2);
        // A shell joins a part in quotes and the part after it to one word.
        let is_one_part = found.get(2).is_some() && found.group(3).is_empty();
        let value = if is_one_part {
            quoted.start + 1..quoted.end - 1
        } else {
            found.place(1).end..found.place(0).end
        };
        let key = &found.text[value.clone()];
        Ok(is_cookie(key, name.contains('_'))?.then(|| found.with(value, &hide.hide(key))))
    })
}
