//! Keys that have a form of their own but no sign at the start.

use std::sync::LazyLock;

use base64::{Engine as _, alphabet, engine::GeneralPurpose};

use crate::{
    mask::{Hide, mask},
    pattern::{Flags, Found, Pattern, Result, anywhere},
    private_key::LENIENT,
    python::{back, is_decimal},
};

/// Hides keys of Zhipu and of Discord. Both have a dot.
pub(crate) fn redact_dotted(text: String, hide: Hide<'_>) -> Result<String> {
    static ZHIPU: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"(?<![A-Za-z0-9_.-])([0-9a-f]{32}\.[A-Za-z0-9]{16,}+)(?![A-Za-z0-9_.-])",
            Flags::NONE,
        )
    });
    if !text.contains('.') {
        return Ok(text);
    }
    let text = ZHIPU.replace(text, |found| Ok(Some(hide.hide(found.group(1)))))?;
    redact_discord(text, hide)
}

/// Hides the key of a Discord bot. A long name with dots can look like one, but its start is not the number of a user.
fn redact_discord(text: String, hide: Hide<'_>) -> Result<String> {
    static KEY: LazyLock<Pattern> = LazyLock::new(|| {
        const END: &str = r"(?![A-Za-z0-9_-]|\.[A-Za-z0-9_-])";
        anywhere(
            &format!(
                r"(?=(mfa\.[A-Za-z0-9_-]{{84}}){END})|(?=([MNO][A-Za-z0-9_-]{{22,27}}\.[A-Za-z0-9_-]{{6,7}}\.[A-Za-z0-9_-]{{27,}}+){END})"
            ),
            Flags::NONE,
        )
    });
    /// The pattern of a key only looks at the text, so it has no fast search of its own.
    static START: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r"mfa\.|[MNO][A-Za-z0-9_-]{22,27}\.", Flags::NONE));
    if !START.is_match(&text)? {
        return Ok(text);
    }
    let mut changed = String::new();
    let mut end = 0;
    for found in KEY.find_all(&text) {
        let found = found?;
        let is_mfa = found.get(1).is_some();
        let place = found.place(if is_mfa { 1 } else { 2 });
        let key = &text[place.clone()];
        let is_key = if is_mfa {
            can_start_after(&text[..place.start])?
        } else {
            starts_with_user(key)
        };
        if place.start < end || !is_key {
            continue;
        }
        changed.push_str(&text[end..place.start]);
        changed.push_str(&hide.hide(key));
        end = place.end;
    }
    if end == 0 {
        return Ok(text);
    }
    changed.push_str(&text[end..]);
    Ok(changed)
}

/// If the text before `mfa.` ends a word. A letter can also belong to a sign that a program wrote as `\n` or `%0A`.
fn can_start_after(before: &str) -> Result<bool> {
    static SIGN: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"(?:\\[nrtbf]|\\x[0-9A-Fa-f]{2}|%[0-9A-Fa-f]{2}|\\u[0-9A-Fa-f]{4}|(?:\x1b|\\x1b|\\033|\\e)\[[0-9;]*m)\Z",
            Flags::NONE,
        )
    });
    let is_part = |letter: char| letter.is_ascii_alphanumeric() || "_.-".contains(letter);
    if !before.ends_with(is_part) {
        return Ok(true);
    }
    Ok(SIGN.find(before, back(before, 12))?.is_some())
}

/// If the first part of the key is the number of a Discord user.
fn starts_with_user(key: &str) -> bool {
    let engine = GeneralPurpose::new(&alphabet::URL_SAFE, LENIENT);
    let user = engine.decode(key.split('.').next().unwrap_or_default());
    user.is_ok_and(|user| (17..=20).contains(&user.len()) && user.iter().all(u8::is_ascii_digit))
}

/// Hides the key of a Telegram bot. Its number stays.
pub(crate) fn redact_telegram(text: String) -> Result<String> {
    /// The text before the key can also end with a sign that a program wrote as `\n`, `%0A` or a color.
    static KEY: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            concat!(
                r"(?P<boundary>\\[nrtbfv]|\\x[0-9a-fA-F]{2}|\\u[0-9a-fA-F]{4}|",
                r"\\U[0-9a-fA-F]{8}|%[0-9a-fA-F]{2}|(?P<csi>(?:\x1b|\\x1b|\\u001[bB]|\\033)\[[0-?]*[ -/]*[@-~])|(?<![A-Za-z_\d]))",
                r"(?P<bot>bot)?(?P<id>\d{8,}):(?P<body>[-A-Za-z0-9_]{30,})"
            ),
            Flags::NONE,
        )
    });
    KEY.replace(text, |found| {
        let is_color = found.get(2).is_some();
        if !is_color && is_escaped_letter(found.group(1)) {
            return Ok(None);
        }
        Ok(Some(
            [found.group(1), found.group(3), found.group(4), ":***"].concat(),
        ))
    })
}

/// If a sign such as `\u0041` or `%41` stands for a letter, a digit or `_`.
fn is_escaped_letter(sign: &str) -> bool {
    let number = sign.strip_prefix('%').or_else(|| sign.get(2..));
    let Some(number) = number.and_then(|number| u32::from_str_radix(number, 16).ok()) else {
        return false;
    };
    // A half of a surrogate pair is no letter, and there is no sign after U+10FFFF.
    char::from_u32(number).map_or(number > 0x10_FFFF, |letter| {
        letter.is_ascii_alphabetic() || letter == '_' || is_decimal(letter)
    })
}

/// Hides tokens in the form of JWT.
pub(crate) fn redact_jwt(text: String) -> Result<String> {
    static KEY: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"eyJ[A-Za-z0-9_-]{10,}(?:\.[A-Za-z0-9_=-]{4,}){0,2}",
            Flags::NONE,
        )
    });
    if !text.contains("eyJ") {
        return Ok(text);
    }
    KEY.replace(text, |found| Ok(Some(mask(found.group(0)))))
}

/// Hides the key in an address with which a browser signs in to Hermes.
pub(crate) fn redact_sign_in_link(text: String) -> Result<String> {
    static LINK: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"((?<![A-Za-z0-9_-])hermes-session=|/webapp/launch#(?:[^\s#]*?&)?ticket=)[A-Za-z0-9_-]{20,}",
            Flags::NONE,
        )
    });
    if !text.contains("hermes-session=") && !text.contains("/webapp/launch#") {
        return Ok(text);
    }
    LINK.replace(text, |found| Ok(Some(format!("{}***", found.group(1)))))
}

/// Hides the middle of a phone number.
pub(crate) fn redact_phone_numbers(text: String) -> Result<String> {
    static NUMBER: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r"(?<![0-9A-Za-z_.])(\+[1-9]\d{6,14})(?![A-Za-z0-9])",
            Flags::NONE,
        )
    });
    if !text.contains('+') {
        return Ok(text);
    }
    NUMBER.replace(text, |found| Ok(Some(hide_middle(found))))
}

fn hide_middle(found: &Found<'_>) -> String {
    let number: Vec<char> = found.group(1).chars().collect();
    let keep = if number.len() <= 8 { 2 } else { 4 };
    let (start, end) = (&number[..keep], &number[number.len() - keep..]);
    start.iter().chain(&['*'; 4]).chain(end).collect()
}
