//! Changes one variable in the `.env` file of a profile. Every other line stays.
//!
//! Reading and parsing `.env` lives in `ferrmes_settings`.
//! Ported from `save_env_value`, `remove_env_value`, and `normalize_env_value_for_write` in
//! `hermes_cli/config.py` and `hermes_cli/config_credential_values.py` of Hermes Agent v1.0.8
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write as _},
    path::Path,
    sync::LazyLock,
    thread,
    time::{Duration, Instant},
};

use ferrmes_settings::{Assignment, parse_assignments};
pub use ferrmes_settings::{env_values, tidy_env_file};
use regex::Regex;
use tempfile::NamedTempFile;

use crate::{atomic, python};

/// Sets the variable in `.env`. A package manager or an administrator who owns the setting refuses the change: then
/// stderr says why, and the file stays.
///
/// # Errors
///
/// If the file cannot be read or written, or if another program holds its lock.
pub fn save_env_value(home: &Path, key: &str, value: &str) -> io::Result<()> {
    if is_refused(home, "set", key)? {
        return Ok(());
    }
    save(home, key, value)
}

/// Takes the variable out of `.env`, and says if it was there. [`save_env_value`] has the rules for a refusal.
///
/// # Errors
///
/// If the file cannot be read or written, if another program holds its lock, or if it is not UTF-8 and has a value over
/// more than one line.
pub fn remove_env_value(home: &Path, key: &str) -> io::Result<bool> {
    if is_refused(home, "remove", key)? {
        return Ok(false);
    }
    let path = home.join(".env");
    if !path.exists() {
        return Ok(false);
    }
    let target = atomic::publication_target(&path)?;
    let _lock = lock(&target)?;
    if let Some(is_found) = remove_whole(&target, key)? {
        return Ok(is_found);
    }
    let content = text(&target)?;
    let kept: String = content
        .split_inclusive('\n')
        .filter(|line| !defines(line, key))
        .collect();
    let is_found = kept.len() < content.len();
    if is_found {
        write(&target, &kept)?;
    }
    Ok(is_found)
}

pub(crate) fn save(home: &Path, key: &str, value: &str) -> io::Result<()> {
    let value = normalize_value(home, key, value, &mut io::stderr())?;
    ferrmes_storage::make_profile_dir(home, Some(home)).map_err(io::Error::other)?;
    let target = atomic::publication_target(&home.join(".env"))?;
    let _lock = lock(&target)?;
    let content = text(&target)?;
    let mut lines: Vec<_> = content.lines().map(str::to_owned).collect();
    let line = format!("{key}={}", quote(&value));
    if let Some(old) = lines.iter_mut().find(|line| defines(line, key)) {
        *old = line;
    } else {
        lines.push(line);
    }
    write(&target, &(lines.join("\n") + "\n"))
}

fn is_refused(home: &Path, action: &str, key: &str) -> io::Result<bool> {
    if let Some(manager) = atomic::managed(home, std::env::var("HERMES_MANAGED").ok()) {
        eprintln!(
            "Cannot {action} {key}: this ferrmes installation is managed by {manager}.\nUse your package manager to upgrade or reinstall ferrmes."
        );
        return Ok(true);
    }
    let Some(folder) = python::managed_dir() else {
        return Ok(false);
    };
    let is_fixed = env_values(&folder, &BTreeMap::new())?.contains_key(key);
    if is_fixed {
        eprintln!(
            "Cannot {action} {key}: it is managed by your administrator ({}) and cannot be changed.",
            folder.join(".env").display()
        );
    }
    Ok(is_fixed)
}

fn text(path: &Path) -> io::Result<String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(String::new()),
        Err(error) => return Err(error),
    };
    let text = String::from_utf8_lossy(&bytes);
    Ok(normalized(&lines_of(text.trim_start_matches('\u{feff}'))))
}

/// The text with the line ends that Python gives to a reader.
fn lines_of(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `_sanitize_env_lines`: no white space around an assignment. An empty line and a comment stay.
fn normalized(text: &str) -> String {
    let mut normalized = String::new();
    for line in text.split_terminator('\n') {
        let trimmed = python::strip(line);
        normalized.push_str(if trimmed.is_empty() || trimmed.starts_with('#') {
            line
        } else {
            trimmed
        });
        normalized.push('\n');
    }
    normalized
}

/// An existing file keeps its rights, and a new one is only for its owner.
fn write(target: &Path, content: &str) -> io::Result<()> {
    let folder = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut next = NamedTempFile::new_in(folder)?;
    if target.exists() {
        next.as_file()
            .set_permissions(target.metadata()?.permissions())?;
    }
    next.write_all(content.as_bytes())?;
    next.as_file().sync_all()?;
    atomic::replace(next, target)
}

fn lock(target: &Path) -> io::Result<File> {
    let mut name = target.as_os_str().to_os_string();
    name.push(".lock");
    let file = File::options().create(true).append(true).open(name)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(fs::TryLockError::WouldBlock) if start.elapsed() < Duration::from_secs(15) => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(fs::TryLockError::WouldBlock) => {
                return Err(io::Error::other(format!(
                    "Timed out waiting for the environment file lock ({})",
                    target.display()
                )));
            }
            Err(fs::TryLockError::Error(error)) => return Err(error),
        }
    }
}

fn defines(line: &str, key: &str) -> bool {
    let line = python::strip(line);
    let line = line
        .strip_prefix("export ")
        .map_or(line, python::strip_start);
    line.split_once('=')
        .is_some_and(|(name, _)| python::strip(name) == key)
}

/// Registered `OPTIONAL_ENV_VARS` with `password=True` whose names do not end in `_API_KEY`, `_TOKEN`, or `_SECRET`.
const PASSWORD_ENV_VARS: [&str; 7] = [
    "API_SERVER_KEY",
    "BLUEBUBBLES_PASSWORD",
    "GATEWAY_PROXY_KEY",
    "IRC_NICKSERV_PASSWORD",
    "IRC_SERVER_PASSWORD",
    "MATRIX_RECOVERY_KEY",
    "SUDO_PASSWORD",
];

const HEADER_CREDENTIAL_SUFFIXES: [&str; 3] = ["_API_KEY", "_TOKEN", "_SECRET"];
const SECRET_CONFIG_KEYS: [&str; 15] = [
    "api_key",
    "apikey",
    "key",
    "token",
    "access_token",
    "refresh_token",
    "id_token",
    "secret",
    "client_secret",
    "password",
    "passwd",
    "authorization",
    "private_key",
    "bearer",
    "jwt",
];
const SECRET_CONFIG_KEY_SUFFIXES: [&str; 6] = [
    "_api_key",
    "_token",
    "_secret",
    "_password",
    "_key",
    "_access_key",
];
const NON_SECRET_KEY_SUFFIXES: [&str; 6] = ["_url", "_host", "_user", "_id", "_domain", "_scheme"];
const BARE_MASKS: [&str; 4] = ["[redacted]", "<redacted>", "(redacted)", "redacted"];

#[expect(
    clippy::expect_used,
    reason = "all regular expressions are constant and valid"
)]
fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("constant regex is valid")
}

static ELLIPSIS_MASK_RE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^\S{0,8}(?:\.\.\.|…)(?:\S{4})?$"));
static STARS_RE: LazyLock<Regex> = LazyLock::new(|| regex(r"^\*{3,}\S{0,4}$"));
static ENV_REF_RE: LazyLock<Regex> = LazyLock::new(|| regex(r"^\$\{[^}]+\}$"));
static AUTH_SCHEME_RE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?i)^(?:bearer|basic|token|digest)\s+"));
static KEPT_PREFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| regex(r"^(?:\d+:|[A-Za-z][A-Za-z0-9]{0,7}[-_])"));

fn is_ascii_credential_env_name(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    HEADER_CREDENTIAL_SUFFIXES
        .iter()
        .any(|suffix| upper.ends_with(suffix))
        || PASSWORD_ENV_VARS.contains(&upper.as_str())
}

fn is_credential_env_name(key: &str) -> bool {
    if is_ascii_credential_env_name(key) {
        return true;
    }
    let leaf = key
        .rsplit('.')
        .next()
        .unwrap_or(key)
        .to_ascii_lowercase()
        .replace('-', "_");
    if NON_SECRET_KEY_SUFFIXES
        .iter()
        .any(|suffix| leaf.ends_with(suffix))
    {
        return false;
    }
    SECRET_CONFIG_KEYS.contains(&leaf.as_str())
        || SECRET_CONFIG_KEY_SUFFIXES
            .iter()
            .any(|suffix| leaf.ends_with(suffix))
}

fn is_password_name(key: &str) -> bool {
    let leaf = key
        .rsplit('.')
        .next()
        .unwrap_or(key)
        .to_ascii_lowercase()
        .replace('-', "_");
    ["password", "passwd", "passphrase"].iter().any(|word| {
        leaf == *word
            || leaf
                .strip_suffix(word)
                .is_some_and(|head| head.ends_with('_'))
    })
}

fn is_fenced_redacted(candidate: &str) -> bool {
    let Some(first) = candidate.chars().next() else {
        return false;
    };
    if !matches!(first, '*' | '#' | '=' | '_' | '-') {
        return false;
    }
    let lead = candidate.chars().take_while(|&ch| ch == first).count();
    let trail = candidate
        .chars()
        .rev()
        .take_while(|&ch| ch == first)
        .count();
    if lead < 2 || trail < 1 || lead + trail >= candidate.len() {
        return false;
    }
    let inner = &candidate[lead..candidate.len() - trail];
    inner.trim().eq_ignore_ascii_case("redacted")
}

fn is_marker_word(candidate: &str) -> bool {
    let lowered = candidate.to_lowercase();
    BARE_MASKS.contains(&lowered.as_str())
        || lowered.starts_with("«redacted")
        || lowered.starts_with("[redacted")
        || is_fenced_redacted(candidate)
}

fn is_bare_mask(candidate: &str, shapes: bool) -> bool {
    is_marker_word(candidate)
        || (shapes && (STARS_RE.is_match(candidate) || ELLIPSIS_MASK_RE.is_match(candidate)))
}

fn mask_candidate(value: &str) -> &str {
    let mut candidate = python::strip(value).trim_matches(['"', '\'']);
    if let Some(found) = AUTH_SCHEME_RE.find(candidate) {
        candidate = &candidate[found.end()..];
    }
    if ENV_REF_RE.is_match(candidate) {
        ""
    } else {
        candidate
    }
}

fn is_masked_token(candidate: &str, shapes: bool) -> bool {
    if is_bare_mask(candidate, shapes) {
        return true;
    }
    KEPT_PREFIX_RE
        .find(candidate)
        .is_some_and(|prefix| is_bare_mask(&candidate[prefix.end()..], shapes))
}

fn is_redacted_credential_value(value: &str, shapes: bool) -> bool {
    let candidate = mask_candidate(value);
    if candidate.is_empty() {
        return false;
    }
    if is_marker_word(candidate) {
        return true;
    }
    candidate
        .split(python::is_whitespace)
        .filter(|token| !token.is_empty())
        .all(|token| is_masked_token(token, shapes))
}

fn mask_secret(stored: &str, head: usize, tail: usize, floor: usize) -> String {
    let clean: String = stored
        .chars()
        .filter(|&ch| ch >= ' ' && ch != '\u{7f}')
        .collect();
    let count = clean.chars().count();
    if count == 0 {
        String::new()
    } else if count < floor {
        "***".to_owned()
    } else {
        let start: String = clean.chars().take(head).collect();
        let end: String = clean.chars().skip(count - tail).collect();
        format!("{start}...{end}")
    }
}

fn is_mask_write_back(home: &Path, key: &str, value: &str) -> bool {
    if !is_password_name(key) {
        return is_redacted_credential_value(value, true);
    }
    if is_redacted_credential_value(value, false) {
        return true;
    }
    let candidate = mask_candidate(value);
    if candidate.is_empty() {
        return false;
    }
    let stored_env = env_values(home, &BTreeMap::new())
        .ok()
        .and_then(|map| map.get(key).cloned());
    let stored_proc = std::env::var(key).ok();
    [stored_env, stored_proc]
        .into_iter()
        .flatten()
        .filter(|old| !old.is_empty() && old != value && !ENV_REF_RE.is_match(python::strip(old)))
        .any(|old| {
            candidate == "***"
                || candidate == mask_secret(&old, 4, 4, 12)
                || candidate == mask_secret(&old, 6, 4, 18)
        })
}

fn refuse_redacted_env_value(home: &Path, key: &str, value: &str) -> io::Result<()> {
    let may_be_mask = is_redacted_credential_value(value, true)
        || (is_password_name(key) && value.contains("..."));
    if may_be_mask && is_credential_env_name(key) && is_mask_write_back(home, key, value) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "Refusing to save {}: the value is a redacted display mask, not the credential. Enter the real secret (or leave it unchanged).",
                key.to_ascii_uppercase(),
            ),
        ));
    }
    Ok(())
}

/// `normalize_env_value_for_write`: strip unwritable line-break/control chars (plus TAB and non-ASCII with a warning on
/// credential keys) and refuse redacted display masks before non-ASCII stripping can disguise them.
fn normalize_value(
    home: &Path,
    key: &str,
    value: &str,
    warnings: &mut impl io::Write,
) -> io::Result<String> {
    let credential = is_ascii_credential_env_name(key);
    let stripped: String = value
        .chars()
        .filter(|&ch| {
            (ch >= ' ' || (ch == '\t' && !credential))
                && !matches!(ch, '\u{7f}' | '\u{85}' | '\u{2028}' | '\u{2029}')
        })
        .collect();
    refuse_redacted_env_value(home, key, &stripped)?;
    if !credential || stripped.is_ascii() {
        return Ok(stripped);
    }
    let bad: Vec<String> = stripped
        .chars()
        .enumerate()
        .filter(|(_, ch)| !ch.is_ascii())
        .map(|(i, ch)| {
            format!(
                "  position {i}: {} (U+{:04X})",
                python::str_repr(&ch.to_string()),
                u32::from(ch),
            )
        })
        .collect();
    let shown: String = bad
        .iter()
        .take(5)
        .map(|line| format!("  {line}"))
        .collect::<Vec<_>>()
        .join("\n");
    let more = if bad.len() > 5 {
        "\n  ... and more"
    } else {
        ""
    };
    writeln!(
        warnings,
        "\n  Warning: {key} contains non-ASCII characters that will break API requests.\n  This usually happens when copy-pasting from a PDF, rich-text editor,\n  or web page that substitutes lookalike Unicode glyphs for ASCII letters.\n\n{shown}{more}\n\n  The non-ASCII characters have been stripped automatically.\n  If authentication fails, re-copy the key from the provider's dashboard.\n",
    )
    .ok();
    Ok(stripped.chars().filter(char::is_ascii).collect())
}

fn quote(value: &str) -> String {
    if value.contains(['#', '"', '\'']) || value.contains(python::is_whitespace) {
        format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        value.to_owned()
    }
}

/// `remove_whole_dotenv_assignments`: in a file with a quoted value over more than one line, or with the name in
/// quotes, a line alone does not show what it is. `None`: the file has neither.
fn remove_whole(target: &Path, key: &str) -> io::Result<Option<bool>> {
    let bytes = fs::read(target)?;
    let content = String::from_utf8_lossy(&bytes);
    let (mark, body) = content
        .strip_prefix('\u{feff}')
        .map_or(("", &*content), |body| ("\u{feff}", body));
    let parts = parse_assignments(body);
    let is_whole = |part: &Assignment<'_>| {
        part.name.is_some_and(|name| {
            let line = python::strip(part.text);
            let after = line.strip_prefix("export").unwrap_or(line);
            line.contains('\n') || name == key && python::strip_start(after).starts_with('\'')
        })
    };
    if !parts.iter().any(is_whole) {
        return Ok(None);
    }
    let is_found = parts.iter().any(|part| part.name == Some(key));
    if is_found && matches!(content, Cow::Owned(_)) {
        return Err(io::Error::other(format!(
            "{} is not UTF-8 text, so {key} cannot be removed from it safely: remove it there by hand",
            target.display()
        )));
    }
    if is_found {
        let mut kept = mark.to_owned();
        for part in parts {
            if part.name == Some(key) {
                let lead = &part.text[..part.text.len() - python::strip_start(part.text).len()];
                kept.push_str(&lead[..lead.rfind('\n').map_or(0, |end| end + 1)]);
            } else {
                kept.push_str(part.text);
            }
        }
        write(target, &kept)?;
    }
    Ok(Some(is_found))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credential_normalization_matches_hermes() {
        let home = tempfile::tempdir().unwrap();
        let mut warn = Vec::new();
        // TAB and non-ASCII stripped on credential keys with Hermes's warning; kept on non-credentials.
        assert_eq!(
            normalize_value(
                home.path(),
                "WHATSAPP_CLOUD_ACCESS_TOKEN",
                "EAA\tabc\u{2013}xyz\n",
                &mut warn
            )
            .unwrap(),
            "EAAabcxyz"
        );
        let warned = String::from_utf8(warn).unwrap();
        assert!(warned.contains(
            "Warning: WHATSAPP_CLOUD_ACCESS_TOKEN contains non-ASCII characters that will break API requests."
        ));
        assert!(warned.contains("position 6: '–' (U+2013)"));

        let mut warn2 = Vec::new();
        assert_eq!(
            normalize_value(
                home.path(),
                "WHATSAPP_ALLOWED_USERS",
                "123\t café\n",
                &mut warn2
            )
            .unwrap(),
            "123\t café"
        );
        assert_eq!(warn2, b"");

        // Redacted masks refused on credential keys before non-ASCII stripping, while ${VAR} is allowed.
        for mask in [
            "***",
            "EAA...1234",
            "Bearer ***",
            "[REDACTED]",
            "«redacted:sk-…»",
            "****redacted****",
        ] {
            let err = normalize_value(
                home.path(),
                "WHATSAPP_CLOUD_VERIFY_TOKEN",
                mask,
                &mut Vec::new(),
            )
            .unwrap_err();
            assert_eq!(
                err.to_string(),
                "Refusing to save WHATSAPP_CLOUD_VERIFY_TOKEN: the value is a redacted display mask, not the credential. Enter the real secret (or leave it unchanged).",
                "mask={mask:?}"
            );
        }
        assert_eq!(
            normalize_value(
                home.path(),
                "WHATSAPP_CLOUD_VERIFY_TOKEN",
                "${MY_VERIFY_TOKEN}",
                &mut Vec::new()
            )
            .unwrap(),
            "${MY_VERIFY_TOKEN}"
        );
    }
}
