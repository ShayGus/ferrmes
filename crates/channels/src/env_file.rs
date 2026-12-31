//! Changes one variable in the `.env` file of a profile. Every other line stays.
//!
//! Reading and parsing `.env` lives in `ferrmes_settings`.
//! Hermes: `save_env_value` and `remove_env_value` in `hermes_cli/config.py`.

use std::{
    borrow::Cow,
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Write as _},
    path::Path,
    thread,
    time::{Duration, Instant},
};

use ferrmes_settings::{Assignment, parse_assignments};
pub use ferrmes_settings::{env_values, tidy_env_file};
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
