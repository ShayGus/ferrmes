//! Passwords in the files where programs keep them: `.netrc`, `.pgpass`, `.npmrc`, `.pypirc` and `~/.aws/credentials`.
//!
//! These rules are only for such a file. They hide each value there, also a short and simple one.

use std::{ops::Range, sync::LazyLock};

use crate::{
    keys::{SETTING_WORD, is_secret},
    mask::{Hide, is_masked},
    pattern::{Flags, Found, Pattern, Result, anywhere},
    settings::LINE_NUMBER,
};

/// `[section]` in a line of its own.
static SECTION: LazyLock<Pattern> = LazyLock::new(|| {
    anywhere(
        &format!(r"^[ \t]*{LINE_NUMBER}\[[^\[\]\s][^\[\]\r\n]*\][ \t]*+$"),
        Flags::MULTI_LINE,
    )
});

pub(crate) fn redact(mut text: String, hide: Hide<'_>) -> Result<String> {
    /// `host:port:database:user:password` of `.pgpass`.
    static DATABASE: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"(^[ \t]*{LINE_NUMBER}(?:[^:\s=#]*:){{2}}(?:[^:\s]*:){{2}})(\S[^\r\n]*)"),
            Flags::MULTI_LINE,
        )
    });
    /// `//registry/:_authToken=…` of `.npmrc`. A value such as `${NAME}` is only the name of a variable.
    static REGISTRY: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            r#"(:_(?:authToken|auth|password)[ \t]*=[ \t]*)(?!"?\$\{\w+\??\}"?[ \t\r]*$)(\S(?:[^\r\n]*\S)?)"#,
            Flags::MULTI_LINE,
        )
    });
    static LOGIN: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(
                r"^([ \t]*{LINE_NUMBER})((?:machine|default|login|account|port|password)\b[^\r\n]*)"
            ),
            Flags::MULTI_LINE,
        )
    });
    // The rule for `.netrc` would hide only the first word of `password = a b`.
    text = redact_settings(text, hide)?;
    text = LOGIN.replace(text, |found| {
        Ok(Some(format!(
            "{}{}",
            found.group(1),
            hide_login(found.group(2), hide)?
        )))
    })?;
    for pattern in [&DATABASE, &REGISTRY] {
        text = pattern.replace(text, |found| {
            let value = found.group(2);
            Ok((!is_masked(value)).then(|| format!("{}{}", found.group(1), hide.hide(value))))
        })?;
    }
    Ok(text)
}

/// Hides the value in `password = a b`, up to the end of the line. In a file with sections, `:` is as good as `=`.
fn redact_settings(text: String, hide: Hide<'_>) -> Result<String> {
    fn setting(sign: &str) -> Pattern {
        let name = r"[A-Za-z0-9_.\-]*+(?:(?<=api) (?=key)[A-Za-z0-9_.\-]*+)?+";
        // Without a space, only a value with a space needs this rule.
        let sign = format!(r"(?:[ \t]++{sign}[ \t]*+|{sign}[ \t]++|{sign}(?=\S+[ \t]+[^\s#]))");
        anywhere(
            &format!(r"(^[ \t]*{LINE_NUMBER}({name}){sign})(\S(?:[^\r\n]*\S)?)"),
            Flags::IGNORE_CASE_MULTI_LINE,
        )
    }
    static WITH_EQUALS: LazyLock<Pattern> = LazyLock::new(|| setting("="));
    static WITH_COLON: LazyLock<Pattern> = LazyLock::new(|| setting("[=:]"));
    let pattern = if SECTION.is_match(&text)? {
        &WITH_COLON
    } else {
        &WITH_EQUALS
    };
    let hide_setting = |found: &Found<'_>| {
        let (name, value) = (found.group(1), found.group(3));
        let is_key = SETTING_WORD.is_match(found.group(2))? && is_secret(name, value)?;
        Ok(is_key.then(|| format!("{name}{}", hide.hide(value))))
    };
    let commands = names_of_commands(&text)?;
    outside(text, &commands, |text| pattern.replace(text, hide_setting))
}

/// Hides the passwords in `machine … login … password …`.
fn hide_login(line: &str, hide: Hide<'_>) -> Result<String> {
    /// A word can have a space after a backslash, or be in quotes.
    static WORD: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r#""(?:\\.|[^"\\\r\n])*"?|(?:\\.|\S)+"#, Flags::NONE));
    let is_name = |word: &str| ["machine", "login", "password", "account", "port"].contains(&word);
    let mut out = String::with_capacity(line.len());
    let mut written = 0;
    // The word before is the name of this value.
    let mut name = None;
    let mut before = "";
    for found in WORD.find_all(line) {
        let found = found?;
        let word = found.group(0);
        // In `login password X`, nobody knows if X is a password.
        let can_be_password = name == Some("password") || before == "password" && !is_name(word);
        // `= x` belongs to a setting, which has its own rule.
        let bare = word.trim_start_matches(['=', ':']);
        if can_be_password && !bare.is_empty() && !is_masked(bare) {
            out.push_str(&line[written..found.place(0).start]);
            out.push_str(&hide.hide(word));
            written = found.place(0).end;
        }
        name = (name.is_none() && is_name(word)).then_some(word);
        before = word;
    }
    out.push_str(&line[written..]);
    Ok(out)
}

/// Where a file of AWS has `credential_process =`. Its value is the command that gives the key, and not the key.
pub(crate) fn names_of_commands(text: &str) -> Result<Vec<Range<usize>>> {
    static NAME: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"^[ \t]*{LINE_NUMBER}credential_process[ \t]*+=[ \t]*+"),
            Flags::MULTI_LINE,
        )
    });
    let mut places = Vec::new();
    if !text.contains("credential_process") {
        return Ok(places);
    }
    let mut from = SECTION.find(text, 0)?.map(|found| found.place(0).end);
    while let Some(at) = from {
        let place = NAME.find(text, at)?.map(|found| found.place(0));
        from = place.as_ref().map(|place| place.end);
        places.extend(place);
    }
    Ok(places)
}

/// Runs `change` on the text around `places`.
pub(crate) fn outside(
    text: String,
    places: &[Range<usize>],
    mut change: impl FnMut(String) -> Result<String>,
) -> Result<String> {
    let Some((first, rest)) = places.split_first() else {
        return change(text);
    };
    let mut out = change(text[..first.start].to_owned())?;
    let mut place = first;
    let mut rest = rest.iter();
    loop {
        out.push_str(&text[place.clone()]);
        let next = rest.next();
        let part = &text[place.end..next.map_or(text.len(), |next| next.start)];
        // So that a rule does not take the middle of a line for its start.
        let changed = change(format!("\0{part}"))?;
        out.push_str(changed.strip_prefix('\0').unwrap_or(&changed));
        let Some(next) = next else {
            return Ok(out);
        };
        place = next;
    }
}
