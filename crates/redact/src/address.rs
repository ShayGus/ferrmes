//! Keys in web addresses and in the addresses of databases.

use std::sync::LazyLock;

use percent_encoding::percent_decode_str;

use crate::{
    keys::{
        is_field_of_key, is_json_name, is_placeholder, is_placeholder_in_address, without_value,
    },
    mask::{Hide, mask},
    pattern::{Flags, Found, Pattern, Result, anywhere},
    python::{fold_case, is_letter, is_space},
};

/// The names in a query whose value is always a key.
const NAMES: [&str; 19] = [
    "access_token",
    "refresh_token",
    "id_token",
    "token",
    "api_key",
    "apikey",
    "client_secret",
    "password",
    "auth",
    "jwt",
    "session",
    "secret",
    "key",
    "code",
    "signature",
    "x-amz-signature",
    "x-goog-signature",
    "sig",
    "usertoken",
];

/// Hides passwords and the keys of webhooks. The query of a web address stays, because a person or a tool still has to
/// open such a link.
///
/// In a program, `postgres://{user}:{password}@{host}` is a template.
pub(crate) fn redact(mut text: String, hide: Hide<'_>, is_program: bool) -> Result<String> {
    static DATABASE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"((?:postgres(?:ql)?|mysql|mongodb(?:\+srv)?|rediss?|amqps?)://[^:\s]*+:)((?:[^@\s:]++|:(?!//))++)(@)",
            Flags::IGNORE_CASE,
        )
    });
    /// `https://KEY@host`
    static ONLY_KEY: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r#"((?:https?|wss?|git|ssh|ftp|ftps|sftp)://)([^\s:@/"]{8,})(@[^\s]+)"#,
            Flags::IGNORE_CASE,
        )
    });
    static USER: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r#"(//)([^/\s?#@"]+)@"#, Flags::NONE));
    if !text.contains("://") {
        return Ok(text);
    }
    text = DATABASE.replace(text, |found| {
        let password = found.group(2);
        let is_example = is_program && password.starts_with('{') && password.ends_with('}')
            || found.group(1).ends_with("://:") && is_placeholder(password)?;
        Ok((!is_example).then(|| found.with(found.place(2), "***")))
    })?;
    text = redact_database_query(text)?;
    text = redact_webhook(text, hide)?;
    text = ONLY_KEY.replace(text, |found| {
        Ok(Some(found.with(found.place(2), &mask(found.group(2)))))
    })?;
    USER.replace(text, |found| {
        let Some((user, password)) = found.group(2).split_once(':') else {
            return Ok(None);
        };
        if password.is_empty() || is_placeholder_in_address(password)? {
            return Ok(None);
        }
        Ok(Some(format!("//{user}:***@")))
    })
}

/// Hides the password in `//user:password@host`, an address without its kind.
pub(crate) fn redact_network_path(text: String) -> Result<String> {
    static USER: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r#"(?<![^\s"'=(`,\[])(//)([^/\s?#@:"]+):([^/\s?#@"]{8,})@"#,
            Flags::NONE,
        )
    });
    if !text.contains("//") {
        return Ok(text);
    }
    USER.replace(text, |found| {
        let is_example = is_placeholder_in_address(found.group(3))?;
        Ok((!is_example).then(|| found.with(found.place(3), "***")))
    })
}

/// Hides the last part of a webhook. Who has it can write to the chat.
fn redact_webhook(text: String, hide: Hide<'_>) -> Result<String> {
    /// The end of a host: a dot and a port do not change the host.
    const END: &str = r"\.?(?::\d+)?/";
    static WEBHOOK: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r"(https?://hooks\.slack(?:-gov)?\.com",
                END,
                r"workflows/[A-Z0-9]++/[A-Z0-9]++/\d++/)([A-Za-z0-9]{8,})",
                r"|(https?://hooks\.slack(?:-gov)?\.com",
                END,
                r"(?:services|workflows|triggers)/[A-Z0-9]++/[A-Z0-9]++/)(?!\d++/)([A-Za-z0-9]{8,})",
                r"|(https?://(?:canary\.|ptb\.|www\.)?discord(?:app)?\.com",
                END,
                r"api/(?:v\d++/)?webhooks/\d++/)([\w-]{8,})",
                r"|(https?://[A-Za-z0-9.-]*\.?(?:webhook\.office\.com",
                END,
                r"webhookb2|outlook\.office\.com",
                END,
                r"webhook)/)([\w@/%+=-]{8,})",
                r"|(https?://(?>[A-Za-z0-9.-]+\.(?:logic\.azure\.com|api\.powerplatform\.com))",
                END,
                r#"(?:[^\s?#"'<>/]{1,128}/){0,8}workflows/[^\s?#"'<>]{1,512}?\?"#,
                r#"(?:[^\s#"'<>]{0,1024}?&)?sig=)([A-Za-z0-9_%-]{8,})"#,
            ]
            .concat(),
            Flags::IGNORE_CASE,
        )
    });
    WEBHOOK.replace(text, |found| {
        let key = (2..=10).step_by(2).find_map(|group| found.get(group));
        Ok(key.map(|key| found.with(key.range(), &hide.hide(key.as_str()))))
    })
}

/// Hides the password in the query of a database address.
fn redact_database_query(text: String) -> Result<String> {
    static ADDRESS: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r#"(?:postgres(?:ql)?|mysql|mariadb|mongodb|rediss?|amqps?)(?:\+[a-z0-9]++)?://(?:[^\s?#:]++|:(?!//))*+\?[^\s#"<>]+"#,
            Flags::IGNORE_CASE,
        )
    });
    ADDRESS.replace(text, |found| {
        redact_query_of_database(found.group(0)).map(Some)
    })
}

fn redact_query_of_database(address: &str) -> Result<String> {
    static PASSWORD: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r"[?&;](?:(?:ssl)?password|passwd|pwd)=", Flags::IGNORE_CASE));
    static NEXT_NAME: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(";[A-Za-z_][A-Za-z0-9_.-]*=", Flags::NONE));
    // A `;` can be a part of the password. After a template it can also start the next field.
    let ends_value =
        |sign: char| matches!(sign, '&' | '#' | '"' | '\'' | '<' | '>') || is_space(sign);
    let mut changed = String::with_capacity(address.len());
    let mut written = 0;
    let mut end_of_value = 0;
    while let Some(name) = PASSWORD.find(address, written)? {
        let start = name.place(0).end;
        // An address can have thousands of templates in one value.
        if start > end_of_value {
            let end = address[start..].find(ends_value);
            end_of_value = end.map_or(address.len(), |at| start + at);
        }
        let value = &address[start..end_of_value];
        let first = value.split(';').next().unwrap_or_default();
        let is_template =
            first.starts_with('{') || first.starts_with("${") || is_placeholder_in_address(first)?;
        let after_first = start + first.len();
        let is_next_field = NEXT_NAME.find_at(address, after_first)?.is_some();
        let (end, new) = if is_template && (is_next_field || first.len() == value.len()) {
            (after_first, first)
        } else {
            (
                start + value.len(),
                if value.is_empty() { "" } else { "***" },
            )
        };
        changed.push_str(&address[written..start]);
        changed.push_str(new);
        written = end;
    }
    changed.push_str(&address[written..]);
    Ok(changed)
}

/// Hides also the keys in the query of a web address, and the whole user in it. The log needs this, because a server
/// can take its key in the address.
pub(crate) fn redact_strictly(text: String) -> Result<String> {
    static FIELD: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r#"([?#&;])([A-Za-z0-9_.~+%\-]+)=([^#&;\s"'<>]*(?:'[A-Za-z0-9_~+%\-][^#&;\s"'<>]*)*)"#,
            Flags::NONE,
        )
    });
    static USER: LazyLock<Pattern> = LazyLock::new(|| anywhere(r#"//[^/\s?#@"]+@"#, Flags::NONE));
    let text = FIELD.replace(text, |found| {
        Ok(is_secret_name(found.group(2))?.then(|| found.with(found.place(3), "***")))
    })?;
    USER.replace(text, |_| Ok(Some("//***:***@".to_owned())))
}

/// If a field in a query has a key.
fn is_secret_name(name: &str) -> Result<bool> {
    let mut name = name.to_owned();
    // A name can be encoded more than one time.
    for _ in 0..3 {
        let spaced = name.replace('+', " ");
        name = percent_decode_str(&spaced).decode_utf8_lossy().into_owned();
    }
    let folded = fold_case(&name);
    let name = name.replace('-', "_");
    Ok(NAMES.contains(&folded.as_str())
        || NAMES.contains(&folded.replace('-', "_").as_str())
        || is_json_name(&name)?
        || is_field_of_key(&without_value(name)?))
}

/// Hides the keys in a text that is only the body of a form: `name=value&name=value`.
pub(crate) fn redact_form(text: String) -> Result<String> {
    static FORM: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"^[A-Za-z_][A-Za-z0-9_.-]*=[^&\s]*(?:&[A-Za-z_][A-Za-z0-9_.-]*=[^&\s]*)+$",
            Flags::NONE,
        )
    });
    if !text.contains('&') || !text.contains('=') || text.contains('\n') {
        return Ok(text);
    }
    let form = text.trim_matches(is_space);
    if !FORM.is_match(form)? {
        return Ok(text);
    }
    let fields = form.split('&').map(|field| match field.split_once('=') {
        Some((name, _)) if NAMES.contains(&name.to_lowercase().as_str()) => format!("{name}=***"),
        _ => field.to_owned(),
    });
    Ok(fields.collect::<Vec<_>>().join("&"))
}

/// Hides the password in `NAME=user:password`, if the name says that it is for signing in.
pub(crate) fn redact_user_setting(text: String) -> Result<String> {
    static SETTING: LazyLock<Pattern> = LazyLock::new(|| {
        const END: &str = r#"\2(?![^\s;,&|)\]}"'`])"#;
        anywhere(
            &[
                r#"(?<![A-Za-z0-9_.\-])([A-Za-z][A-Za-z0-9_.\-]{0,63})=(["']?)"#,
                // The longest password is almost always the right one.
                r#"([A-Za-z0-9._~\-]{2,}+)(?::(?!//)([^\s'"/:@]++(?="#,
                END,
                r#")|[^\s'"/:@]+))"#,
                END,
            ]
            .concat(),
            Flags::NONE,
        )
    });
    if !text.contains('=') || !text.contains(':') {
        return Ok(text);
    }
    SETTING.replace(text, |found| {
        Ok(is_user_setting(found)?.then(|| found.with(found.place(4), "***")))
    })
}

fn is_user_setting(found: &Found<'_>) -> Result<bool> {
    const WORDS: [&str; 7] = [
        "auth", "basic", "cred", "login", "proxy", "userpass", "userinfo",
    ];
    /// `CHECKSUM=sha256:…` has no password.
    const CHECKSUMS: [&str; 15] = [
        "md5",
        "sha1",
        "sha224",
        "sha256",
        "sha384",
        "sha512",
        "sha3-224",
        "sha3-256",
        "sha3-384",
        "sha3-512",
        "blake2b",
        "blake2s",
        "ripemd160",
        "crc32",
        "crc32c",
    ];
    /// The version of an image, or words: `IMAGE=nginx:stable-alpine`.
    static TAG: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"^[vV]?\d+(\.\d+)+|\A[a-z]++(?:[.\-][a-z]++)*+\z",
            Flags::NONE,
        )
    });
    let name = found.group(1).to_ascii_lowercase();
    let user = found.group(3).to_ascii_lowercase();
    let password = found.group(4);
    Ok(WORDS.iter().any(|word| name.contains(word))
        && !TAG.is_match(password)?
        && password.chars().count() >= 8
        && password.contains(is_letter)
        && !CHECKSUMS.contains(&user.as_str())
        && !is_placeholder_in_address(password)?)
}
