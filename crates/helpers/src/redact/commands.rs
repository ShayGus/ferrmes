//! Commands: secrets in their options, files with secrets that they read, and how a person sees them before a yes.

use std::sync::LazyLock;

use super::{
    assign::whole,
    keys::named,
    masks::{Mask, is_number},
    names::has_opaque_part,
    patterns::{
        APPROVAL_BLANK, APPROVAL_NON_ASCII, APPROVAL_PAD, CLI_LOGIN_GATE, CLI_LOGIN_P,
        CLI_SECRET_ARGV, CLI_SECRET_FLAG, CLI_SECRET_FLAG_GATE, CONNSTR_GATE, CONNSTR_SECRET_KEY,
        FLAG_PLACEHOLDER, PASSWORD_KEY, PS_COLON_PARAM, REDACTION_MARKER,
    },
};
use crate::{
    pattern::{Captures, Pattern, group, place},
    python::{strip, words},
};

/// Where an option was found.
#[derive(Clone, Copy, PartialEq)]
enum Form {
    /// `--token value`
    Flag,
    /// `["--token", "value"]`
    List,
    Other,
}

/// It is `agent.redact:_mask_flag_value` of Hermes.
fn flag_value(text: &str, found: &Captures<'_>, form: Form, mask: Mask<'_>) -> String {
    let Some(value) = found.name("value") else {
        return whole(found);
    };
    let stripped = value.as_str().trim_matches(['\'', '"']);
    // It is `agent.redact:_is_redaction_marker` of Hermes.
    let is_marker = |shown: &str| {
        if shown == "[REDACTED" {
            return text[value.end()..].starts_with(" PRIVATE KEY]");
        }
        REDACTION_MARKER.fits(shown).is_some()
    };
    if stripped.is_empty()
        || is_marker(strip(stripped))
        || stripped.starts_with(['$', '<', '{', '%'])
        || is_number(stripped)
    {
        return whole(found);
    }
    if form != Form::Other {
        let word = if form == Form::List {
            stripped
        } else {
            value.as_str()
        };
        let has_equals = named(found, "sep").unwrap_or_default().contains('=');
        // It is `agent.redact:_is_flag_placeholder` of Hermes.
        let is_example = !word.starts_with(['\'', '"']) && FLAG_PLACEHOLDER.fits(word).is_some();
        if (!has_equals && is_example)
            || is_path(named(found, "flag").unwrap_or_default(), stripped)
        {
            return whole(found);
        }
    }
    let start = place(found).start;
    let (before, after) = (value.start() - start, value.end() - start);
    format!(
        "{}{}{}",
        &found[0][..before],
        mask(stripped),
        &found[0][after..]
    )
}

/// It is `agent.redact:_is_flag_path_reference` of Hermes.
fn is_path(flag: &str, value: &str) -> bool {
    !PASSWORD_KEY.is_in(flag)
        && ["/", "~", "./", "../"]
            .iter()
            .any(|start| value.starts_with(start))
        && !has_opaque_part(value)
}

/// It is `agent.redact:_redact_cli_secrets` of Hermes.
pub(super) fn hide_flags(text: String, mask: Mask<'_>) -> String {
    let mut text = text;
    let hide = |pattern: &Pattern, text: &str, form| {
        pattern.replace(text, |found| flag_value(text, found, form, mask))
    };
    if text.contains(['=', ' ']) {
        if CLI_SECRET_FLAG_GATE.is_in(&text) {
            text = hide(&CLI_SECRET_FLAG, &text, Form::Flag);
        }
        if CLI_LOGIN_GATE.is_in(&text) {
            text = hide(&CLI_LOGIN_P, &text, Form::Other);
        }
    }
    if text.contains(',') && CLI_SECRET_FLAG_GATE.is_in(&text) {
        text = hide(&CLI_SECRET_ARGV, &text, Form::List);
    }
    if CONNSTR_GATE.is_in(&text) {
        text = hide(&CONNSTR_SECRET_KEY, &text, Form::Other);
    }
    text
}

/// The commands of one line, without what is between them (`|`, `;`, `&`).
/// It is `agent.redact_command_segments:_command_segments` of Hermes.
pub(super) fn segments(command: &str) -> Vec<&str> {
    let mut quote = None;
    let is_end = |letter: char| {
        if let Some(open) = quote {
            if letter == open {
                quote = None;
            }
            return false;
        }
        if matches!(letter, '\'' | '"') {
            quote = Some(letter);
        }
        matches!(letter, '|' | ';' | '&')
    };
    let parts = command.split(is_end).map(strip);
    parts.filter(|part| !part.is_empty()).collect()
}

/// Whether the command prints the variables of the environment.
/// It is `agent.redact:is_env_dump_command` of Hermes.
pub(super) fn prints_variables(command: &str) -> bool {
    const PRINTERS: [&str; 5] = ["env", "printenv", "set", "export", "declare"];
    segments(command).into_iter().any(|segment| {
        // For Python, `#` is a letter here and no remark.
        let first = match shlex::split(segment) {
            Some(_) if segment.starts_with('#') => None,
            Some(words) => words.into_iter().next(),
            None => words(segment).next().map(str::to_owned),
        };
        first.is_some_and(|word| PRINTERS.contains(&word.as_str()))
    })
}

const READERS: [&str; 17] = [
    "cat",
    "head",
    "tail",
    "type",
    "bat",
    "less",
    "more",
    "nl",
    "zcat",
    "tac",
    "view",
    "batcat",
    "grep",
    "awk",
    "sed",
    "get-content",
    "gc",
];
/// These have a search pattern in front of the files.
const SEARCHERS: [&str; 3] = ["grep", "awk", "sed"];

/// What a command reads.
pub(super) enum Reads {
    /// A file with secrets.
    Secrets,
    /// This file has secrets when it is in the folder of Hermes.
    Settings(String),
    Other,
}

/// The files that the command reads and that can have secrets.
/// It is `agent.redact:_command_reads_secret_file` of Hermes.
pub(super) fn files_read(command: &str) -> Vec<Reads> {
    let mut files = Vec::new();
    for segment in segments(command) {
        let mut parts = words(segment);
        let Some(first) = parts.next() else { continue };
        let reader = first.rsplit('/').next().unwrap_or(first).to_lowercase();
        if !READERS.contains(&reader.as_str()) {
            continue;
        }
        let searches = SEARCHERS.contains(&reader.as_str());
        let given = parts.filter_map(|part| {
            if !part.starts_with('-') {
                return Some(part);
            }
            let found = (!searches).then(|| PS_COLON_PARAM.fits(part)).flatten()?;
            group(&found, 1)
        });
        files.extend(given.skip(usize::from(searches)).map(kind_of_file));
    }
    files
}

/// It is `agent.redact:_is_secret_file_arg` of Hermes.
fn kind_of_file(given: &str) -> Reads {
    const NAMES: [&str; 21] = [
        ".env",
        ".env.local",
        ".env.development",
        ".env.production",
        ".env.test",
        ".env.staging",
        ".envrc",
        ".bashrc",
        ".bash_profile",
        ".bash_login",
        ".profile",
        ".zshrc",
        ".zprofile",
        ".zlogin",
        ".zshenv",
        ".netrc",
        "_netrc",
        ".pgpass",
        ".npmrc",
        ".pypirc",
        ".git-credentials",
    ];
    let given = given.trim_matches(['"', '\'']).replace('\\', "/");
    let without = |path: &str, starts: [&str; 2]| {
        let rest = starts
            .into_iter()
            .find_map(|start| path.strip_prefix(start));
        rest.map(str::to_owned)
    };
    let below = without(&given, ["$HERMES_HOME/", "${HERMES_HOME}/"]);
    let is_of_hermes = below.is_some();
    let path = below.unwrap_or(given);
    let path = without(&path, ["$HOME/", "${HOME}/"]).unwrap_or(path);
    let parts = path.split('/').filter(|part| !part.is_empty());
    let parts: Vec<String> = parts.map(str::to_lowercase).collect();
    let Some((name, folders)) = parts.split_last().filter(|_| !path.contains('$')) else {
        return Reads::Other;
    };
    let is_of_aws = matches!(name.as_str(), "credentials" | "config")
        && folders.last().is_some_and(|folder| folder == ".aws");
    if is_of_aws || NAMES.contains(&name.as_str()) {
        return Reads::Secrets;
    }
    let is_settings = name == "config.yaml"
        || name.starts_with("config.yaml.good.")
        || name.starts_with("config.yaml.corrupt.");
    if !is_settings {
        return Reads::Other;
    }
    if is_of_hermes || folders.iter().any(|folder| folder == ".hermes") {
        return Reads::Secrets;
    }
    Reads::Settings(path)
}

/// Signs that show nothing. It is `agent.redact_approval_display:_APPROVAL_BLANK_GLYPHS` of Hermes.
fn is_blank_glyph(letter: char) -> bool {
    matches!(
        letter,
        '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180d}'
            | '\u{180f}' | '\u{2800}' | '\u{3164}' | '\u{ffa0}' | '\u{fe00}'..='\u{fe0f}'
            | '\u{e0100}'..='\u{e01ef}'
    )
}

/// `letter.encode("unicode_escape")`
fn escaped(letter: char) -> String {
    match (letter, u32::from(letter)) {
        ('\r', _) => r"\r".to_owned(),
        (_, number @ ..0x100) => format!(r"\x{number:02x}"),
        (_, number @ ..0x1_0000) => format!(r"\u{number:04x}"),
        (_, number) => format!(r"\U{number:08x}"),
    }
}

/// Signs that a person cannot see, as their numbers.
/// It is `agent.redact_approval_display:_escape_approval_run` of Hermes.
fn show_signs(run: &str, is_prose: bool) -> String {
    static NO_SIGN: LazyLock<Pattern> = LazyLock::new(|| Pattern::new(r"\p{C}", ""));
    let mut result = String::new();
    let letters: Vec<char> = run.chars().collect();
    for same in letters.chunk_by(|a, b| a == b) {
        let letter = same[0];
        let is_line_end = matches!(letter, '\u{2028}' | '\u{2029}');
        let is_hidden = if is_prose {
            is_line_end
                || letter.is_control()
                || matches!(letter, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        } else {
            is_line_end || is_blank_glyph(letter) || NO_SIGN.is_in(letter.encode_utf8(&mut [0; 4]))
        };
        if !is_hidden {
            result.extend(same);
        } else if same.len() >= 4 {
            result += &format!("⟨{} ×{}⟩", escaped(letter), same.len());
        } else {
            result += &escaped(letter).repeat(same.len());
        }
    }
    result
}

/// A command as a person sees it before a yes: nothing in it is hidden by signs or by a long space.
/// It is `agent.redact_approval_display:sanitize_command_for_display` of Hermes.
pub(super) fn shown(text: &str, is_prose: bool) -> String {
    let text = APPROVAL_NON_ASCII.replace(text, |found| show_signs(&found[0], is_prose));
    let text = APPROVAL_BLANK.replace(&text, |found| {
        let lines = found[0].matches('\n').count() - 1;
        format!("\n⟨+{lines} blank lines⟩\n")
    });
    APPROVAL_PAD.replace(&text, |found| {
        format!(" ⟨+{} whitespace chars⟩ ", found[0].chars().count())
    })
}
