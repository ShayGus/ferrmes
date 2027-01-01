//! Reads `.env` files with the rules of `python-dotenv` 1.2.4, as Hermes Agent v1.0.8 does.
//!
//! Ported from `hermes_cli/dotenv_parser.py` and `hermes_cli/env_loader.py` of
//! Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    ffi::OsString,
    fmt, fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::{LazyLock, Mutex, PoisonError},
};

use regex::{Captures, Regex};
use tempfile::NamedTempFile;
use tracing::warn;

use crate::{
    expand::expand_variables,
    managed::managed_dir,
    python::{strip, strip_start},
};

/// One step of the `python-dotenv` parser: an assignment, a comment/blank span, or an unparseable line.
pub struct Assignment<'a> {
    /// The raw source slice covered by this step, including leading whitespace.
    pub text: &'a str,
    /// The variable name if this step is an assignment.
    pub name: Option<&'a str>,
    /// The decoded (uninterpolated) value, or `None` for a bare key (`KEY` without `=`).
    pub value: Option<String>,
    /// True when a non-empty, non-comment statement could not be parsed.
    pub error: bool,
    /// 1-indexed line number where the statement starts.
    pub line: usize,
}

fn at_start(pattern: &str) -> Regex {
    let pattern = pattern.replace("SPACE", r"[^\S\r\n]");
    anywhere(&format!(r"\A(?:{pattern})"))
}

#[expect(
    clippy::expect_used,
    reason = "the tests of this module exercise every pattern"
)]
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

/// Parses `.env` text into raw `python-dotenv` assignments (uninterpolated, preserving spans).
#[must_use]
pub fn parse_assignments(mut text: &str) -> Vec<Assignment<'_>> {
    let mut all = Vec::new();
    let mut line = 1usize;
    while !text.is_empty() {
        let start = strip_start(text);
        let lead = text.len() - start.len();
        let lead_lines = count_newlines(&text[..lead]);
        let stmt_line = line + lead_lines;
        let (name, value, length, error) = if start.is_empty() {
            (None, None, 0, false)
        } else if start.starts_with('#') {
            let rest = REST.find(start).map_or(start.len(), |found| found.end());
            (None, None, rest, false)
        } else if let Some((name, value, length)) = read_assignment(start) {
            (Some(name), value, length, false)
        } else {
            let rest = REST.find(start).map_or(start.len(), |found| found.end());
            (None, None, rest, true)
        };
        let (part, rest) = text.split_at(lead + length);
        line += count_newlines(part);
        all.push(Assignment {
            text: part,
            name,
            value,
            error,
            line: stmt_line,
        });
        text = rest;
    }
    all
}

fn count_newlines(text: &str) -> usize {
    let bytes = text.as_bytes();
    let mut count = 0;
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' {
            count += 1;
            if bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
        } else if bytes[i] == b'\n' {
            count += 1;
        }
        i += 1;
    }
    count
}

fn read_assignment<'a>(start: &'a str) -> Option<(&'a str, Option<String>, usize)> {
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
            decode_value(raw)
        });
    }
    skip(&END, &mut rest)?;
    Some((name, value, start.len() - rest.len()))
}

fn decode_value(raw: &str) -> String {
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
        strip(&raw[..end]).to_owned()
    }
}

/// Decodes raw `.env` bytes as `decode_dotenv_bytes` in `hermes_cli/dotenv_parser.py` does:
/// UTF-16 BOM, UTF-8 BOM, Latin-1 fallback, and NUL stripping.
pub(crate) fn decode_env_bytes(bytes: &[u8]) -> String {
    if let Some(text) = utf16(bytes) {
        return lines_of(&text).replace('\0', "");
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = str::from_utf8(bytes).map_or_else(
        |_| bytes.iter().copied().map(char::from).collect(),
        str::to_owned,
    );
    text.replace('\0', "")
}

/// `_dotenv_rewrite`: returns normalized UTF-8 text when `.env` needs rewriting (UTF-16, NUL,
/// or padding around assignments), or `None` when the file stays as it is.
pub(crate) fn tidied_env_bytes(bytes: &[u8]) -> Option<String> {
    if is_utf32(bytes) {
        return None;
    }
    if bytes.starts_with(b"\xff\xfe") || bytes.starts_with(b"\xfe\xff") {
        return Some(normalized(&lines_of(&utf16(bytes)?).replace('\0', "")));
    }
    let text = String::from_utf8_lossy(bytes);
    let text = lines_of(text.strip_prefix('\u{feff}').unwrap_or(&text));
    // A replacement character at the start would become part of the first key name.
    if text.starts_with('\u{fffd}') {
        return None;
    }
    Some(normalized(&text.replace('\0', ""))).filter(|tidy| *tidy != text)
}

fn parse_env_text_inner(
    text: &str,
    outer: &BTreeMap<String, String>,
    warn_on_error: bool,
) -> BTreeMap<String, String> {
    let mut values = BTreeMap::new();
    for part in parse_assignments(text) {
        if part.error {
            if warn_on_error {
                warn!(
                    target: "dotenv.main",
                    "python-dotenv could not parse statement starting at line {}",
                    part.line,
                );
            }
            continue;
        }
        let (Some(name), Some(value)) = (part.name, part.value) else {
            continue;
        };
        let value = REFERENCE.replace_all(&value, |found: &Captures<'_>| {
            let known = values.get(&found[1]).or_else(|| outer.get(&found[1]));
            let default = || found.get(2).map_or("", |default| default.as_str());
            known.map_or_else(default, String::as_str).to_owned()
        });
        values.insert(name.to_owned(), value.into_owned());
    }
    values
}

pub(crate) fn parse_env_bytes_inner(
    bytes: &[u8],
    outer: &BTreeMap<String, String>,
    warn_on_error: bool,
) -> BTreeMap<String, String> {
    let text = tidied_env_bytes(bytes).unwrap_or_else(|| decode_env_bytes(bytes));
    parse_env_text_inner(&text, outer, warn_on_error)
}

/// Reads `<folder>/.env` as `python-dotenv` reads it (`dotenv_text_for_load`).
/// Missing files return an empty map.
///
/// # Errors
///
/// Returns an I/O error if the file exists but cannot be read.
pub fn env_values(
    folder: &Path,
    outer: &BTreeMap<String, String>,
) -> io::Result<BTreeMap<String, String>> {
    let bytes = match fs::read(folder.join(".env")) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeMap::new()),
        Err(error) => return Err(error),
    };
    Ok(parse_env_bytes_inner(&bytes, outer, false))
}

/// The values of `<folder>/.env` as they stand there: `${NAME}` stays as it is. A file that is missing or that nobody can
/// read has none (`load_env_file` in `hermes_cli/profile_env.py`).
#[must_use]
pub fn literal_env_values(folder: &Path) -> BTreeMap<String, String> {
    let Ok(bytes) = fs::read(folder.join(".env")) else {
        return BTreeMap::new();
    };
    parse_assignments(&decode_env_bytes(&bytes))
        .into_iter()
        .filter_map(|part| Some((part.name?.to_owned(), part.value?)))
        .collect()
}

/// Rewrites `<folder>/.env` as Hermes does before reading it, if it is UTF-16 or has padding
/// around assignments or NUL bytes. Failures are ignored because [`env_values`] still reads it.
pub fn tidy_env_file(folder: &Path) {
    static WARNED: Mutex<BTreeSet<PathBuf>> = Mutex::new(BTreeSet::new());
    let path = folder.join(".env");
    let Ok(bytes) = fs::read(&path) else {
        return;
    };
    if is_utf32(&bytes) {
        let mut warned = WARNED.lock().unwrap_or_else(PoisonError::into_inner);
        if warned.insert(path.canonicalize().unwrap_or_else(|_| path.clone())) {
            warn!(
                target: "hermes_cli.env_loader",
                "Skipping .env sanitize for {}: UTF-32 BOM detected; leaving file untouched to avoid corruption",
                path.display(),
            );
        }
        return;
    }
    if let Some(text) = tidied_env_bytes(&bytes) {
        publication_target(&path)
            .and_then(|target| write_preserving_mode(&target, &text))
            .ok();
    }
}

/// The variables from the administrator's `.env`, then the user's `.env`, and then the process.
/// Hermes uses the same order (`_apply_managed_env` in `hermes_cli/env_loader.py`).
#[derive(Clone, Default)]
pub struct Environment {
    /// Values from the user profile's `.env`.
    file: BTreeMap<String, String>,
    /// Values from `<managed_dir>/.env`, which override both the user's `.env` and the process.
    managed: BTreeMap<String, String>,
}

impl fmt::Debug for Environment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Environment")
            .field("file_keys", &self.file.keys().collect::<Vec<_>>())
            .field("managed_keys", &self.managed.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl Environment {
    /// Parses `.env` bytes using the current process environment and any administrator `.env`.
    #[must_use]
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let managed_bytes = managed_dir().and_then(|dir| fs::read(dir.join(".env")).ok());
        Self::from_bytes_with_managed(bytes, managed_bytes.as_deref())
    }

    /// Parses `.env` bytes with explicit administrator `.env` bytes (for deterministic tests
    /// and cached callers).
    #[must_use]
    pub fn from_bytes_with_managed(bytes: &[u8], managed_bytes: Option<&[u8]>) -> Self {
        let outer = process_env();
        Self::from_layers(bytes, managed_bytes, &outer)
    }

    /// Parses `.env` text using the current process environment and any administrator `.env`.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        Self::from_bytes(text.as_bytes())
    }

    /// Parses user and administrator `.env` bytes using an explicit fallback environment.
    #[must_use]
    pub fn from_layers(
        bytes: &[u8],
        managed_bytes: Option<&[u8]>,
        outer: &BTreeMap<String, String>,
    ) -> Self {
        let file = parse_env_bytes_inner(bytes, outer, true);
        let managed = match managed_bytes {
            Some(mbytes) => {
                let mut combined = outer.clone();
                combined.extend(file.iter().map(|(k, v)| (k.clone(), v.clone())));
                parse_env_bytes_inner(mbytes, &combined, true)
            }
            None => BTreeMap::new(),
        };
        Self { file, managed }
    }

    /// Trimmed non-empty value from administrator `.env`, user `.env`, or the process environment.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<String> {
        Some(self.value(name)?.trim().to_owned()).filter(|value| !value.is_empty())
    }

    /// The value as it is, including an empty string.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<String> {
        self.managed
            .get(name)
            .or_else(|| self.file.get(name))
            .cloned()
            .or_else(|| env::var(name).ok())
    }

    /// The variable names defined in `.env` (user and administrator).
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.file
            .keys()
            .chain(self.managed.keys())
            .map(String::as_str)
    }

    /// Every variable of the process, followed by user `.env`, followed by administrator `.env`.
    pub fn all(&self) -> impl Iterator<Item = (OsString, OsString)> + '_ {
        env::vars_os()
            .chain(
                self.file
                    .iter()
                    .map(|(name, value)| (OsString::from(name), OsString::from(value))),
            )
            .chain(
                self.managed
                    .iter()
                    .map(|(name, value)| (OsString::from(name), OsString::from(value))),
            )
    }

    /// The parsed user `.env` map alone.
    #[must_use]
    pub fn file_values(&self) -> &BTreeMap<String, String> {
        &self.file
    }

    /// Replaces `${NAME}` and `${env:NAME}` with the two warnings of Hermes.
    #[must_use]
    pub fn expand(&self, text: &str) -> String {
        expand_variables(text, |name| self.value(name))
    }
}

fn process_env() -> BTreeMap<String, String> {
    env::vars_os()
        .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
        .collect()
}

fn is_utf32(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\xff\xfe\0\0") || bytes.starts_with(b"\0\0\xfe\xff")
}

/// `None` if `bytes` is not valid UTF-16 with a BOM.
fn utf16(bytes: &[u8]) -> Option<String> {
    let read: fn([u8; 2]) -> u16 = match bytes.get(..2)? {
        b"\xff\xfe" => u16::from_le_bytes,
        b"\xfe\xff" => u16::from_be_bytes,
        _ => return None,
    };
    let (units, rest) = bytes[2..].as_chunks::<2>();
    let text = char::decode_utf16(units.iter().copied().map(read)).collect::<Result<String, _>>();
    text.ok().filter(|_| rest.is_empty())
}

fn lines_of(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// `_sanitize_env_lines`: strips whitespace around assignments; empty lines and comments stay.
fn normalized(text: &str) -> String {
    let mut out = String::new();
    for line in text.split_terminator('\n') {
        let trimmed = strip(line);
        out.push_str(if trimmed.is_empty() || trimmed.starts_with('#') {
            line
        } else {
            trimmed
        });
        out.push('\n');
    }
    out
}

/// Follows a symlink chain (up to 40 hops) to locate the target file before locking or replacing.
///
/// # Errors
///
/// Returns an I/O error if reading a link fails or the chain exceeds 40 links.
pub fn publication_target(path: &Path) -> io::Result<PathBuf> {
    let mut target = path.to_owned();
    for _ in 0..40 {
        if !target.is_symlink() {
            return Ok(target);
        }
        target = target.with_file_name(fs::read_link(&target)?);
    }
    if target.is_symlink() {
        return Err(io::Error::other("too many symbolic links"));
    }
    Ok(target)
}

fn write_preserving_mode(target: &Path, content: &str) -> io::Result<()> {
    let folder = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut next = NamedTempFile::new_in(folder)?;
    if target.exists() {
        next.as_file()
            .set_permissions(target.metadata()?.permissions())?;
    }
    next.write_all(content.as_bytes())?;
    next.as_file().sync_all()?;
    match next.persist(target) {
        Ok(_) => Ok(()),
        Err(err)
            if matches!(
                err.error.kind(),
                io::ErrorKind::ResourceBusy | io::ErrorKind::CrossesDevices
            ) =>
        {
            let mode = err.file.as_file().metadata()?.permissions();
            let mut dst = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(target)?;
            dst.write_all(content.as_bytes())?;
            drop(dst.set_permissions(mode));
            drop(dst.sync_all());
            err.file.close()
        }
        Err(err) => Err(err.error),
    }
}
