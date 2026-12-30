//! Passwords in the connection text of a database: `Host=db;Password=…` and `host=db password=…`.

use std::sync::LazyLock;

use crate::{
    pattern::{Flags, Pattern, Result, anywhere, whole},
    python::lines_with_ends,
};

/// The fields that make a text with a password a connection text.
const FIELDS: &str = concat!(
    r"host|server|data\s+source|address|addr|network\s+address|user\s*id|uid|",
    r"user(?:name)?|database|dbname|hostaddr|initial\s+catalog|port"
);
/// What can be directly in front of a field.
const START: &str = r#"(?<![^\s;"'])"#;

/// Hides these passwords. A line needs one more field, so a text about `password=` stays as it is.
///
/// In a program, a value such as `{password}` is a template.
pub(crate) fn redact(text: String, is_program: bool) -> Result<String> {
    static ANY_PASSWORD: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(r"(?:password|pwd)\s*=", Flags::IGNORE_CASE));
    static OTHER_FIELD: LazyLock<Pattern> =
        LazyLock::new(|| anywhere(&format!(r"{START}(?:{FIELDS})[ \t]*="), Flags::IGNORE_CASE));
    if !ANY_PASSWORD.is_match(&text)? {
        return Ok(text);
    }
    let mut changed = String::with_capacity(text.len());
    for line in lines_with_ends(&text) {
        if ANY_PASSWORD.is_match(line)? && OTHER_FIELD.is_match(line)? {
            redact_line(line, is_program, &mut changed)?;
        } else {
            changed.push_str(line);
        }
    }
    Ok(changed)
}

/// How the fields of a line are written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// `Host=db;Password=…`, for .NET, ODBC and JDBC.
    Semicolons,
    /// `host=db password=…`, for PostgreSQL. A value can have a `;`.
    Spaces,
}

fn redact_line(line: &str, is_program: bool, changed: &mut String) -> Result<()> {
    static PASSWORD: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &format!(r"{START}(?:password|pwd)[ \t]*=[ \t]*"),
            Flags::IGNORE_CASE,
        )
    });
    static FIELD_AFTER_SEMICOLON: LazyLock<Pattern> = LazyLock::new(|| {
        anywhere(
            &[
                r";[ \t]*(?:",
                FIELDS,
                r"|password|pwd|driver|encrypt|pooling|",
                r"integrated\s+security|trusted_connection|trustservercertificate|sslmode|ssl\s+mode|",
                r"timeout|connect(?:ion)?\s+timeout|application\s+name|search\s+path)[ \t]*=",
            ]
            .concat(),
            Flags::IGNORE_CASE,
        )
    });
    let form = if FIELD_AFTER_SEMICOLON.is_match(line)? {
        Form::Semicolons
    } else {
        Form::Spaces
    };
    let (mut written, mut scanned) = (0, 0);
    for name in PASSWORD.find_all(line) {
        let name = name?.place(0);
        if name.start < scanned {
            continue;
        }
        let end = name.end + length_of_value(&line[name.end..], form);
        let value = &line[name.end..end];
        // `the pwd= option`: with a space only after the `=`, this is a sentence.
        let is_sentence = form == Form::Spaces
            && line[..name.end].ends_with([' ', '\t'])
            && line[name.clone()]
                .split_once('=')
                .is_some_and(|(before, _)| !before.ends_with([' ', '\t']));
        if value.is_empty() || is_sentence {
            continue;
        }
        scanned = end;
        // A template with the name of another field in it is a password.
        if is_program
            && is_template(value.trim_matches(['"', '\'']), form)?
            && PASSWORD.find(&line[..end], name.end)?.is_none()
        {
            continue;
        }
        changed.push_str(&line[written..name.end]);
        changed.push_str(hidden(value, form));
        written = end;
    }
    changed.push_str(&line[written..]);
    Ok(())
}

/// `{password}`, `${PASSWORD}` or `{0}`. ODBC also writes a password itself in braces.
fn is_template(value: &str, form: Form) -> Result<bool> {
    static SLOT: LazyLock<Pattern> = LazyLock::new(|| {
        whole(
            r"\{\s*+(?:[A-Za-z0-9_](?:[^;{}@$&#!]|![rsa](?=\s*+[:}]))*+)?\}",
            Flags::NONE,
        )
    });
    let is_variable = value.starts_with("${");
    Ok((is_variable || value.starts_with('{'))
        && value.ends_with('}')
        && (is_variable || form == Form::Spaces || SLOT.is_match(value)?))
}

/// The sign for a password, with its quotes.
fn hidden(value: &str, form: Form) -> &'static str {
    let is_in = |quote| value.len() > 1 && value.starts_with(quote) && value.ends_with(quote);
    if form == Form::Semicolons && value.starts_with('{') {
        "{***}"
    } else if is_in('"') {
        "\"***\""
    } else if is_in('\'') {
        "'***'"
    } else {
        "***"
    }
}

/// The length of the value with which a text starts.
fn length_of_value(text: &str, form: Form) -> usize {
    let Some(first) = text.chars().next() else {
        return 0;
    };
    let is_quote = matches!(first, '"' | '\'');
    match form {
        // Two closing signs are one sign in the value.
        Form::Semicolons if is_quote || first == '{' => {
            length_in_quotes(text, if is_quote { first } else { '}' }, Escape::Twice)
        }
        Form::Semicolons => {
            let end = text
                .char_indices()
                .find(|(at, sign)| matches!(sign, ';' | '\r' | '\n') || ends_outer_text(text, *at));
            let value = &text[..end.map_or(text.len(), |(at, _)| at)];
            value.trim_end_matches([' ', '\t']).len()
        }
        Form::Spaces if is_quote => length_in_quotes(text, first, Escape::Backslash),
        Form::Spaces => {
            let mut signs = text.char_indices();
            while let Some((at, sign)) = signs.next() {
                if sign == '\\' {
                    signs.next();
                } else if matches!(sign, ' ' | '\t' | '\r' | '\n') || ends_outer_text(text, at) {
                    return at;
                }
            }
            text.len()
        }
    }
}

/// How a value in quotes can have the quote itself.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Escape {
    Twice,
    Backslash,
}

/// The length of a value in quotes. Without an end, it is the whole text.
fn length_in_quotes(text: &str, end: char, escape: Escape) -> usize {
    let mut signs = text.char_indices().skip(1).peekable();
    while let Some((at, sign)) = signs.next() {
        if escape == Escape::Backslash && sign == '\\' {
            signs.next();
        } else if sign == end {
            let is_twice = signs.peek().is_some_and(|(_, next)| *next == end);
            if escape == Escape::Backslash || !is_twice {
                return at + 1;
            }
            signs.next();
        }
    }
    text.len()
}

/// If a quote at this place ends the text around the whole connection text. Else it is a part of the password.
fn ends_outer_text(text: &str, at: usize) -> bool {
    let mut signs = text[at..].chars();
    matches!(signs.next(), Some('"' | '\''))
        && signs
            .next()
            .is_none_or(|after| " \t\r\n,;)]}>/.+&|".contains(after))
}
