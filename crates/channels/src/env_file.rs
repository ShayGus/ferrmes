//! Changes one variable in the `.env` file of a profile. Every other line stays.
//!
//! Hermes: `save_env_value` and `remove_env_value` in `hermes_cli/config.py`.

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

use regex::{Captures, Regex};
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
    ferrmes_storage::make_profile_dir(home, Some(home)).map_err(io::Error::other)?;
    let target = atomic::publication_target(&home.join(".env"))?;
    let _lock = lock(&target)?;
    let content = text(&target)?;
    let mut lines: Vec<_> = content.lines().map(str::to_owned).collect();
    let line = format!("{key}={}", quote(&writable(value)));
    if let Some(old) = lines.iter_mut().find(|line| defines(line, key)) {
        *old = line;
    } else {
        lines.push(line);
    }
    write(&target, &(lines.join("\n") + "\n"))
}

/// The variables in the `.env` of a folder, as `python-dotenv` reads them. `${NAME}` is the value of an earlier line, and
/// then of `outer`. A line with a mistake is left out.
///
/// # Errors
///
/// If the file is there but cannot be read.
pub fn env_values(
    folder: &Path,
    outer: &BTreeMap<String, String>,
) -> io::Result<BTreeMap<String, String>> {
    let bytes = match fs::read(folder.join(".env")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error),
    };
    // Hermes reads it as Latin-1 then, where each byte is one letter.
    let text = String::from_utf8(bytes)
        .unwrap_or_else(|error| error.into_bytes().into_iter().map(char::from).collect());
    let mut values = BTreeMap::new();
    for part in Assignment::all(text.trim_start_matches('\u{feff}')) {
        let (Some(name), Some(value)) = (part.name, part.value) else {
            continue;
        };
        let value = REFERENCE.replace_all(&value, |found: &Captures<'_>| {
            let known = values.get(&found[1]).or_else(|| outer.get(&found[1]));
            let default = || found.get(2).map_or("", |default| default.as_str());
            known.map_or_else(default, String::as_str).to_owned()
        });
        let value = value.into_owned();
        values.insert(name.to_owned(), value);
    }
    Ok(values)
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
    let text = String::from_utf8_lossy(&bytes)
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    let mut normalized = String::new();
    for line in text.lines() {
        let trimmed = python::strip(line);
        normalized.push_str(if trimmed.is_empty() || trimmed.starts_with('#') {
            line
        } else {
            trimmed
        });
        normalized.push('\n');
    }
    Ok(normalized)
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

/// `normalize_env_value_for_write` for a value that is no key: a line has one value, and no character that ends a line.
fn writable(value: &str) -> Cow<'_, str> {
    let is_wrong = |ch: char| {
        ch < ' ' && ch != '\t' || matches!(ch, '\u{7f}' | '\u{85}' | '\u{2028}' | '\u{2029}')
    };
    if value.contains(is_wrong) {
        Cow::Owned(value.replace(is_wrong, ""))
    } else {
        Cow::Borrowed(value)
    }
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
    let parts = Assignment::all(body);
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

/// One step of the parser of `python-dotenv`: an assignment, or text without one.
struct Assignment<'a> {
    text: &'a str,
    name: Option<&'a str>,
    value: Option<String>,
}

fn at_start(pattern: &str) -> Regex {
    let pattern = pattern.replace("SPACE", r"[^\S\r\n]");
    anywhere(&format!(r"\A(?:{pattern})"))
}

#[expect(clippy::expect_used, reason = "the tests of this module use each one")]
fn anywhere(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a pattern of python-dotenv")
}

static EXPORT: LazyLock<Regex> = LazyLock::new(|| at_start("export(?:SPACE)+"));
static NAME: LazyLock<Regex> = LazyLock::new(|| at_start(r"'([^']+)'|([^=\#\s'][^=\#\s]*)"));
static EQUALS: LazyLock<Regex> = LazyLock::new(|| at_start("SPACE*=SPACE*"));
static VALUE: LazyLock<Regex> = LazyLock::new(|| {
    at_start(r#"(?s:'(?:\\.|[^'\\])*'|"(?:\\.|[^"\\])*")|(?:[^'"\r\n][^\r\n]*)?"#)
});
static END: LazyLock<Regex> =
    LazyLock::new(|| at_start(r"(?:SPACE*#[^\r\n]*)?SPACE*(?:\r\n|\n|\r|\z)"));
static SINGLE: LazyLock<Regex> = LazyLock::new(|| anywhere(r"\\([\\'])"));
static DOUBLE: LazyLock<Regex> = LazyLock::new(|| anywhere(r#"\\([\\'"abfnrtv])"#));
static COMMENT: LazyLock<Regex> = LazyLock::new(|| anywhere(r"\s+#"));
static REFERENCE: LazyLock<Regex> = LazyLock::new(|| anywhere(r"\$\{([^}:]*)(?::-([^}]*))?\}"));
static REST: LazyLock<Regex> = LazyLock::new(|| at_start(r"[^\r\n]*(?:\r\n|\r|\n)?"));

impl<'a> Assignment<'a> {
    fn all(mut text: &'a str) -> Vec<Self> {
        let mut all = vec![];
        while !text.is_empty() {
            let start = python::strip_start(text);
            let lead = text.len() - start.len();
            let (name, value, length) = if start.is_empty() {
                (None, None, 0)
            } else if let Some((name, value, length)) = Self::read(start) {
                (Some(name), value, length)
            } else {
                let rest = REST.find(start).map_or(start.len(), |rest| rest.end());
                (None, None, rest)
            };
            let (part, rest) = text.split_at(lead + length);
            all.push(Self {
                text: part,
                name,
                value,
            });
            text = rest;
        }
        all
    }

    fn read(start: &'a str) -> Option<(&'a str, Option<String>, usize)> {
        let mut rest = start;
        let skip = |pattern: &Regex, rest: &mut &'a str| {
            let (found, after) = rest.split_at(pattern.find(rest)?.end());
            *rest = after;
            Some(found)
        };
        skip(&EXPORT, &mut rest);
        let found = NAME.captures(rest)?;
        let name = found.get(1).or(found.get(2))?.as_str();
        rest = &rest[found.get(0)?.end()..];
        let mut value = None;
        if let Some(equals) = skip(&EQUALS, &mut rest) {
            let is_comment = !equals.ends_with('=') && rest.starts_with('#');
            let raw = skip(&VALUE, &mut rest)?;
            value = Some(if is_comment {
                String::new()
            } else {
                Self::decode(raw)
            });
        }
        skip(&END, &mut rest)?;
        Some((name, value, start.len() - rest.len()))
    }

    fn decode(raw: &str) -> String {
        let unescape = |pattern: &Regex, text: &str| {
            let decoded = pattern.replace_all(text, |found: &Captures<'_>| match &found[1] {
                "a" => "\u{7}".to_owned(),
                "b" => "\u{8}".to_owned(),
                "f" => "\u{c}".to_owned(),
                "n" => "\n".to_owned(),
                "r" => "\r".to_owned(),
                "t" => "\t".to_owned(),
                "v" => "\u{b}".to_owned(),
                sign => sign.to_owned(),
            });
            decoded.into_owned()
        };
        let inside = |quote| raw.strip_prefix(quote)?.strip_suffix(quote);
        if let Some(text) = inside('\'') {
            unescape(&SINGLE, text)
        } else if let Some(text) = inside('"') {
            unescape(&DOUBLE, text)
        } else {
            let end = COMMENT.find(raw).map_or(raw.len(), |found| found.start());
            python::strip(&raw[..end]).to_owned()
        }
    }
}
