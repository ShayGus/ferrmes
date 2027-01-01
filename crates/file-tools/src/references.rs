//! `@file:` and `@folder:` in the message of a person: the model gets the file, or the names in the folder, after the
//! message.
//!
//! Ported from `agent/context_references.py` of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`). The text can
//! come from another person through a chat app, so a path outside the folder of the chat and a file with a secret are
//! refused.

use std::{
    fmt::Write as _,
    fs::{self, File},
    io::{self, BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

use ferrmes_prompt::estimate_tokens_rough;
use ferrmes_redact::python::is_word;
use ferrmes_settings::utf8_error;

use crate::{
    FileTools,
    places::Places,
    posix::{extension, is_inside, join, name, os, real, text, try_real},
    python::{
        decimal_digit, first_chars, is_space, length, lines, number_of_digits, os_error, shown,
        strip, strip_end,
    },
    safety::{HOME_FOLDERS, deny_key, is_denied_below, windows_namespace_error},
};

/// `_MAX_EXPANDED_REFERENCES`
const MOST_REFERENCES: usize = 16;
const CHARS_PER_TOKEN: u64 = 4;
/// `_LINE_COUNT_MAX_BYTES`: a larger file in a folder shows its size and not its lines.
const MOST_BYTES_TO_COUNT: u64 = 4 * 1024 * 1024;
/// `_MAX_QUIET_OUTPUT_BYTES`
const MOST_OUTPUT: u64 = 4 * 1024 * 1024;
const TIME_FOR_RIPGREP: Duration = Duration::from_secs(10);
/// How many entries a folder shows.
const MOST_ENTRIES: usize = 200;
/// `_SENSITIVE_HOME_FILES`
const HOME_FILES: [&str; 13] = [
    ".ssh/authorized_keys",
    ".ssh/id_rsa",
    ".ssh/id_ed25519",
    ".ssh/config",
    ".bashrc",
    ".zshrc",
    ".profile",
    ".bash_profile",
    ".zprofile",
    ".netrc",
    ".pgpass",
    ".npmrc",
    ".pypirc",
];
/// `_TEXT_EXTENSIONS`
const TEXTS: [&str; 9] = [
    ".py", ".md", ".txt", ".json", ".yaml", ".yml", ".toml", ".js", ".ts",
];
/// `_CACHE_DIRS`: where a gateway keeps what it got for the agent, and the name that an older Hermes had.
const CACHES: [(&str, &str); 13] = [
    ("cache/documents", "document_cache"),
    ("cache/images", "image_cache"),
    ("cache/audio", "audio_cache"),
    ("cache/videos", "video_cache"),
    ("cache/screenshots", "browser_screenshots"),
    ("cache/web", "web_cache"),
    ("cache/delegation", "delegation_cache"),
    ("cache/spillover", "cache/spillover"),
    ("cache/pruned", "cache/pruned"),
    ("cache/generated", "cache/generated"),
    ("images", "images"),
    ("attachments", "attachments"),
    ("composer-pastes", "composer-pastes"),
];

/// The chat of a message with references.
pub struct ChatOfReferences<'c> {
    pub hermes_home: &'c Path,
    /// The folder where the commands of the chat run. A reference cannot leave it.
    pub folder: &'c str,
    /// How many tokens the model takes.
    pub context_length: u64,
    /// The databases that this process has open. When it closes a file, it loses all its locks on that file.
    pub open_databases: &'c [PathBuf],
    /// `mimetypes.guess_type(name)[0]`
    pub media_type: &'c (dyn Fn(&str) -> Option<String> + Sync),
}

/// What came of the references in a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Attached {
    /// The message has no reference.
    Nothing,
    /// The text to put after the message.
    Text(String),
    /// The files are too large, so the message gets no answer. The person reads this.
    Refused(String),
}

impl FileTools {
    /// Reads what the references in `message` name. It works on the disk and can wait for ripgrep.
    #[must_use]
    pub fn attach(&self, message: &str, chat: &ChatOfReferences<'_>) -> Attached {
        let references = references_in(message);
        if references.is_empty() {
            return Attached::Nothing;
        }
        let places = Places::new(chat.hermes_home, &*self.variables);
        let folder = places.expand_user(chat.folder);
        let folder = if folder.starts_with('/') {
            folder
        } else {
            // Without a folder of its own, nothing is in it.
            let here = std::env::current_dir().map_or_else(|_| "/".to_owned(), |here| text(&here));
            join(&here, &folder)
        };
        let reader = Reader {
            chat,
            home: real(&places.expand_user("~")),
            hermes_home: real(&text(chat.hermes_home)),
            folder: real(&folder),
            places,
            ripgrep: self.ripgrep.as_deref().unwrap_or("rg"),
            most_tokens: (chat.context_length / 2).max(1),
        };
        reader.attach(&references)
    }
}

// --- The references in a text ------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    File,
    Folder,
    /// `@diff`, `@staged`, `@git:` and `@url:`
    NotBuilt,
}

#[derive(Debug, PartialEq, Eq)]
struct Reference<'m> {
    raw: &'m str,
    kind: Kind,
    target: &'m str,
    /// The first and the last line of a part of the file.
    part: Option<(u64, u64)>,
}

/// `parse_context_references`
fn references_in(message: &str) -> Vec<Reference<'_>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = message[from..].find('@').map(|at| from + at) {
        from = at + 1;
        let before = message[..at].chars().next_back();
        if before.is_some_and(|before| before == '/' || is_word(before)) {
            continue;
        }
        if let Some(reference) = reference_at(&message[at..]) {
            from = at + reference.raw.len();
            found.push(reference);
        }
    }
    found
}

/// The reference at the start of `text`, which is an `@`.
fn reference_at(text: &str) -> Option<Reference<'_>> {
    let rest = &text[1..];
    for word in ["diff", "staged"] {
        if let Some(after) = rest.strip_prefix(word)
            && !after.starts_with(is_word)
        {
            return Some(Reference {
                raw: &text[..=word.len()],
                kind: Kind::NotBuilt,
                target: "",
                part: None,
            });
        }
    }
    let (word, value) = rest.split_once(':')?;
    let kind = match word {
        "file" => Kind::File,
        "folder" => Kind::Folder,
        "git" | "url" => Kind::NotBuilt,
        _ => return None,
    };
    let end = end_of_quoted(value).unwrap_or_else(|| value.find(is_space).unwrap_or(value.len()));
    let value = &value[..end];
    if value.is_empty() {
        return None;
    }
    let raw = &text[..=word.len() + 1 + value.len()];
    let value = without_punctuation(value);
    let (target, part) = match kind {
        Kind::File => target_of_file(value),
        _ => (without_quotes(value), None),
    };
    Some(Reference {
        raw,
        kind,
        target,
        part,
    })
}

/// The end of a value in quotes, with the lines after it.
fn end_of_quoted(value: &str) -> Option<usize> {
    let quote = value.chars().next().filter(|sign| "`\"'".contains(*sign))?;
    let inside = value[1..].find([quote, '\n'])?;
    let end = 1 + inside + 1;
    (inside > 0 && value[1 + inside..].starts_with(quote))
        .then(|| end + length_of_part(&value[end..]))
}

/// How much of the text is a part such as `:3` or `:3-5`.
fn length_of_part(text: &str) -> usize {
    let is_no_digit = |sign| decimal_digit(sign).is_none();
    let digits = |text: &str| text.find(is_no_digit).unwrap_or(text.len());
    let Some(rest) = text.strip_prefix(':') else {
        return 0;
    };
    let first = digits(rest);
    if first == 0 {
        return 0;
    }
    let last = rest[first..].strip_prefix('-').map_or(0, digits);
    1 + first + if last == 0 { 0 } else { 1 + last }
}

/// `_strip_trailing_punctuation`: a bracket at the end stays if the value opens it too.
fn without_punctuation(value: &str) -> &str {
    let mut value = value.trim_end_matches([',', '.', ';', '!', '?']);
    while let Some(close) = value.chars().next_back() {
        let open = match close {
            ')' => '(',
            ']' => '[',
            '}' => '{',
            _ => break,
        };
        if value.matches(close).count() <= value.matches(open).count() {
            break;
        }
        value = &value[..value.len() - 1];
    }
    value
}

/// `_strip_reference_wrappers`
fn without_quotes(value: &str) -> &str {
    ['`', '"', '\'']
        .into_iter()
        .find_map(|quote| value.strip_prefix(quote)?.strip_suffix(quote))
        .unwrap_or(value)
}

/// `_parse_file_reference_value`: the path, and the lines after it.
fn target_of_file(value: &str) -> (&str, Option<(u64, u64)>) {
    let part = value
        .rfind(':')
        .filter(|at| *at > 0 && length_of_part(&value[*at..]) == value.len() - at);
    let Some(at) = part else {
        return (without_quotes(value), None);
    };
    // No file has so many lines that the number does not fit.
    let number = |digits: &str| {
        let digits = number_of_digits(digits).ok().flatten();
        digits.map_or(u64::MAX, |digits| digits.parse().unwrap_or(u64::MAX))
    };
    let (path, part) = (&value[..at], &value[at + 1..]);
    let (first, last) = part.split_once('-').unwrap_or((part, part));
    let path = Some(without_quotes(path)).filter(|path| !path.is_empty());
    (
        path.unwrap_or(&value[..at]),
        Some((number(first), number(last))),
    )
}

// --- What a reference names --------------------------------------------------------------------------------------------

/// A note for the model, or what the reference names.
enum Found {
    Warning(String),
    Block(String),
}

struct Reader<'r> {
    chat: &'r ChatOfReferences<'r>,
    places: Places,
    /// `~`
    home: String,
    hermes_home: String,
    /// The folder of the chat.
    folder: String,
    ripgrep: &'r str,
    /// How many tokens all files of a message can have.
    most_tokens: u64,
}

impl Reader<'_> {
    /// `preprocess_context_references_async`
    fn attach(&self, references: &[Reference<'_>]) -> Attached {
        let mut warnings = Vec::new();
        let mut blocks = Vec::new();
        for reference in references.iter().take(MOST_REFERENCES) {
            match self.read(reference) {
                Ok(Found::Block(block)) => blocks.push(block),
                Ok(Found::Warning(warning)) => {
                    warnings.push(format!("{}: {warning}", reference.raw));
                }
                Err(problem) => warnings.push(format!("{}: {problem}", reference.raw)),
            }
        }
        warnings.extend(references.iter().skip(MOST_REFERENCES).map(|reference| {
            format!(
                "{}: not expanded (maximum {MOST_REFERENCES} @-references per message)",
                reference.raw
            )
        }));
        let tokens: u64 = blocks.iter().map(|block| tokens_of(block)).sum();
        let (most, many) = (self.most_tokens, (self.chat.context_length / 4).max(1));
        if tokens > most {
            warnings.push(format!(
                "@ context injection refused: {tokens} tokens exceeds the 50% hard limit ({most})."
            ));
            return Attached::Refused(shown(&warnings.join("\n")));
        }
        if tokens > many {
            warnings.push(format!(
                "@ context injection warning: {tokens} tokens exceeds the 25% soft limit ({many})."
            ));
        }
        let mut attached = String::new();
        if !warnings.is_empty() {
            attached.push_str("\n\n--- Context Warnings ---");
            for warning in &warnings {
                attached.push_str("\n- ");
                attached.push_str(warning);
            }
        }
        if !blocks.is_empty() {
            attached.push_str("\n\n--- Attached Context ---\n\n");
            attached.push_str(&blocks.join("\n\n"));
        }
        Attached::Text(shown(strip_end(&attached)))
    }

    /// `_expand_path_reference`
    fn read(&self, reference: &Reference<'_>) -> Result<Found, String> {
        let warn = |text: &str| Ok(Found::Warning(text.to_owned()));
        let is_folder = match reference.kind {
            Kind::File => false,
            Kind::Folder => true,
            Kind::NotBuilt => return warn("not available in ferrmes yet"),
        };
        let path = self.resolve(reference.target)?;
        self.refuse_secrets(&path)?;
        let kind = if is_folder { "folder" } else { "file" };
        let Ok(found) = fs::metadata(os(&path)) else {
            return Ok(Found::Warning(format!("{kind} not found")));
        };
        if !(if is_folder {
            found.is_dir()
        } else {
            found.is_file()
        }) {
            return Ok(Found::Warning(format!("path is not a {kind}")));
        }
        let raw = reference.raw;
        if is_folder {
            let listing = self.listing(&path);
            let tokens = tokens_of(&listing);
            return Ok(Found::Block(format!(
                "📁 {raw} ({tokens} tokens)\n{listing}"
            )));
        }
        if self.is_open_database(&path) {
            return Ok(Found::Block(on_disk(
                raw,
                &path,
                "live SQLite database file",
                "not previewed: raw access would cancel SQLite's POSIX locks.",
                "Do not open this file directly while its database connection is live.",
            )));
        }
        if self
            .is_binary(&path)
            .map_err(|error| os_error(&error, &path))?
        {
            let media_type = (self.chat.media_type)(name(&path));
            return Ok(Found::Block(on_disk(
                raw,
                &path,
                media_type.as_deref().unwrap_or("application/octet-stream"),
                "binary file, not inlined as text.",
                "Use your tools to work with it (read or convert it, extract its text, or view/render it as needed); do not tell the user the file type is unsupported.",
            )));
        }
        let most_chars = self.most_tokens.saturating_mul(CHARS_PER_TOKEN);
        let content = match reference.part {
            Some(part) => read_part(&path, part, most_chars)?,
            None => read_whole(&path, most_chars)?,
        };
        let content = content.and_then(|content| {
            let tokens = tokens_of(&content);
            if tokens > self.most_tokens {
                Err(tokens)
            } else {
                Ok((content, tokens))
            }
        });
        Ok(Found::Block(match content {
            Ok((content, tokens)) => format!(
                "📄 {raw} ({tokens} tokens)\n```{}\n{content}\n```",
                language(&path)
            ),
            Err(tokens) => on_disk(
                raw,
                &path,
                &format!("text file, approximately {tokens} tokens"),
                "too large to inline safely.",
                "Use read_file with a narrow line range, search_files, or terminal/code tools to inspect only the relevant parts; do not load the entire file into context.",
            ),
        }))
    }

    /// `_resolve_path`
    fn resolve(&self, target: &str) -> Result<String, String> {
        // Before anything looks for the path, see `windows_namespace_error`.
        if windows_namespace_error(target, "Read").is_some() {
            return Err(
                "path uses a Windows NT/device namespace prefix and cannot be attached".to_owned(),
            );
        }
        let path = try_real(&join(&self.folder, &self.places.expand_user(target)))?;
        let mut pastes = self.places.hermes_dirs.iter();
        let is_allowed = is_inside(&path, &self.folder)
            || pastes.any(|home| is_inside(&path, &join(home, "composer-pastes")))
            || self.is_in_cache(&path);
        if is_allowed {
            Ok(path)
        } else {
            Err("path is outside the allowed workspace".to_owned())
        }
    }

    /// `_agent_staged_path`. As in Hermes, it makes the folders that are missing.
    fn is_in_cache(&self, path: &str) -> bool {
        let mut is_in = false;
        for (usual, old) in CACHES {
            let home = self.chat.hermes_home;
            let has_old =
                fs::read_dir(home.join(old)).is_ok_and(|mut entries| entries.next().is_some());
            let folder = home.join(if has_old { old } else { usual });
            // A home without the permission to write has no such folder.
            if folder.is_dir() || fs::create_dir_all(&folder).is_ok() {
                is_in |= is_inside(path, &real(&text(&folder)));
            }
        }
        is_in
    }

    /// `_ensure_reference_path_allowed`
    fn refuse_secrets(&self, path: &str) -> Result<(), String> {
        let is = |file: String| deny_key(path) == deny_key(&file);
        let is_below = |folder: String| is_denied_below(path, &folder);
        if HOME_FILES.iter().any(|file| is(join(&self.home, file)))
            || is(join(&self.hermes_home, ".env"))
        {
            return Err("path is a sensitive credential file and cannot be attached".to_owned());
        }
        let is_secret = HOME_FOLDERS
            .iter()
            .any(|folder| is_below(join(&self.home, folder)))
            || is_below(join(&self.hermes_home, "skills/.hub"))
            || self.places.read_denied(path).is_some();
        if is_secret {
            return Err(
                "path is a sensitive credential or internal ferrmes path and cannot be attached"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// `_live_main_key`: the database itself, or one of the files that `SQLite` locks with it.
    fn is_open_database(&self, path: &str) -> bool {
        let mut open = self.chat.open_databases.iter();
        open.any(|database| {
            let rest = path.strip_prefix(&*real(&text(database)));
            rest.is_some_and(|rest| ["", "-wal", "-shm"].contains(&rest))
        })
    }

    /// `_is_binary_file`
    fn is_binary(&self, path: &str) -> io::Result<bool> {
        let name = name(path);
        let media_type = (self.chat.media_type)(name);
        if media_type.is_some_and(|kind| !kind.starts_with("text/"))
            && !TEXTS.iter().any(|ending| name.ends_with(ending))
        {
            return Ok(true);
        }
        let mut sample = Vec::new();
        File::open(os(path))?.take(4096).read_to_end(&mut sample)?;
        Ok(sample.contains(&0))
    }

    // --- The names in a folder ---------------------------------------------------------------------------------------

    /// `_build_folder_listing`
    fn listing(&self, path: &str) -> String {
        let below = if path == self.folder {
            Some(".")
        } else {
            let inside = path.strip_prefix(self.folder.trim_end_matches('/'));
            inside.and_then(|inside| inside.strip_prefix('/'))
        };
        let mut listing = format!("{}/", below.unwrap_or(path));
        let entries = self.entries(path);
        for entry in &entries {
            let below = entry.strip_prefix(path).unwrap_or_default();
            let below = below.trim_start_matches('/');
            let depth = below.matches('/').count();
            let (indent, name) = ("  ".repeat(depth), name(entry));
            if os(entry).is_dir() {
                write!(listing, "\n{indent}- {name}/").ok();
            } else {
                write!(listing, "\n{indent}- {name} ({})", self.size_of(entry)).ok();
            }
        }
        if entries.len() >= MOST_ENTRIES {
            listing.push_str("\n- ...");
        }
        listing
    }

    /// `_iter_visible_entries`: what ripgrep shows, because it knows the files that nobody wants to see. Without ripgrep:
    /// all but the hidden ones.
    fn entries(&self, path: &str) -> Vec<String> {
        let Some(found) = self.files_of_ripgrep(path) else {
            let mut entries = Vec::new();
            walk(path, &mut entries);
            return entries;
        };
        let found = lines(&found).map(strip).filter(|line| !line.is_empty());
        let mut entries: Vec<String> = Vec::new();
        for file in found.take(MOST_ENTRIES) {
            let file = join(&self.folder, file);
            let folders = file.rmatch_indices('/').map(|(at, _)| &file[..at.max(1)]);
            entries.extend(
                folders
                    .take_while(|folder| is_inside(folder, path))
                    .map(str::to_owned),
            );
            entries.push(file);
        }
        entries.retain(|entry| os(entry).exists());
        entries.sort_by_cached_key(|entry| (!os(entry).is_dir(), entry.clone()));
        entries.dedup();
        entries
    }

    /// The output of `rg --files`, if it has files and ends well.
    fn files_of_ripgrep(&self, path: &str) -> Option<String> {
        let mut ripgrep = Command::new(self.ripgrep)
            .arg("--files")
            .arg(os(path))
            .current_dir(os(&self.folder))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let output = ripgrep.stdout.take()?;
        let (send, receive) = mpsc::channel();
        thread::spawn(move || {
            let mut bytes = Vec::new();
            let read = output.take(MOST_OUTPUT + 1).read_to_end(&mut bytes);
            // Nobody waits for a late output.
            send.send(read.map(|_| bytes)).ok();
        });
        let bytes = receive.recv_timeout(TIME_FOR_RIPGREP);
        let bytes = bytes.ok().and_then(Result::ok);
        let bytes = bytes.filter(|bytes| bytes.len() as u64 <= MOST_OUTPUT);
        if bytes.is_none() {
            // It can be over at this moment.
            ripgrep.kill().ok();
        }
        let status = ripgrep.wait().ok()?;
        let bytes = bytes.filter(|_| status.success())?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// `_file_metadata`
    fn size_of(&self, path: &str) -> String {
        let Ok(found) = fs::metadata(os(path)) else {
            return "unknown size".to_owned();
        };
        let size = found.len();
        let count = || {
            // A pipe would wait for its other end without a limit.
            let is_long = !found.is_file() || size > MOST_BYTES_TO_COUNT;
            if self.is_open_database(path) || is_long || self.is_binary(path).ok()? {
                return None;
            }
            line_feeds(path).ok()
        };
        count().map_or_else(
            || format!("{size} bytes"),
            |count| format!("{} lines", count + 1),
        )
    }
}

fn line_feeds(path: &str) -> io::Result<usize> {
    let mut file = BufReader::with_capacity(1 << 16, File::open(os(path))?);
    let mut count = 0;
    loop {
        let piece = file.fill_buf()?;
        if piece.is_empty() {
            return Ok(count);
        }
        count += piece.split(|byte| *byte == b'\n').count() - 1;
        let read = piece.len();
        file.consume(read);
    }
}

/// `os.walk` with the first [`MOST_ENTRIES`] entries: the folders before the files, both in the order of their names.
/// It goes into no link, and a folder that nobody can read is empty.
fn walk(path: &str, entries: &mut Vec<String>) {
    let mut found: Vec<(bool, String)> = Vec::new();
    for entry in fs::read_dir(os(path)).into_iter().flatten().flatten() {
        let name = text(Path::new(&entry.file_name()));
        let is_folder = entry.path().is_dir();
        let is_hidden = name.starts_with('.') || (is_folder && name == "__pycache__");
        if !is_hidden {
            found.push((!is_folder, name));
        }
    }
    found.sort_unstable();
    let room = MOST_ENTRIES - entries.len();
    entries.extend(found.iter().take(room).map(|(_, name)| join(path, name)));
    for (_, folder) in found.iter().take_while(|(is_file, _)| !is_file) {
        if entries.len() == MOST_ENTRIES {
            return;
        }
        let folder = join(path, folder);
        if !os(&folder).is_symlink() {
            walk(&folder, entries);
        }
    }
}

fn tokens_of(text: &str) -> u64 {
    estimate_tokens_rough(text) as u64
}

/// `_FENCE_LANGUAGES`
fn language(path: &str) -> &'static str {
    match &*extension(path) {
        ".py" => "python",
        ".js" => "javascript",
        ".ts" => "typescript",
        ".tsx" => "tsx",
        ".jsx" => "jsx",
        ".json" => "json",
        ".md" => "markdown",
        ".sh" => "bash",
        ".yml" | ".yaml" => "yaml",
        ".toml" => "toml",
        _ => "",
    }
}

/// `_on_disk_reference_block`: the model learns where the file is and what to do with it.
fn on_disk(raw: &str, path: &str, what: &str, why: &str, advice: &str) -> String {
    let size = fs::metadata(os(path)).map_or_else(
        |_| "unknown size".to_owned(),
        |found| format_bytes(found.len()),
    );
    format!("📎 {raw} ({what}, {size}) — {why} It is available on disk at `{path}`. {advice}")
}

/// `format_bytes`
fn format_bytes(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "the size has one digit after the point"
    )]
    let mut size = bytes as f64 / 1024.0;
    let mut units = ["KB", "MB", "GB"].into_iter();
    loop {
        match units.next() {
            Some(unit) if size < 1024.0 => return format!("{size:.1} {unit}"),
            Some(_) => size /= 1024.0,
            None => return format!("{size:.1} TB"),
        }
    }
}

// --- The text of a file ------------------------------------------------------------------------------------------------

/// The text, or about how many tokens it has if they are too many.
type Content = Result<String, u64>;

/// `read_text(encoding="utf-8-sig")`
fn read_whole(path: &str, most_chars: u64) -> Result<Content, String> {
    const MARK: &[u8] = b"\xef\xbb\xbf";
    let error = |error: io::Error| os_error(&error, path);
    let mut file = File::open(os(path)).map_err(error)?;
    let size = file.metadata().map_err(error)?.len();
    if size > most_chars {
        return Ok(Err(size / CHARS_PER_TOKEN));
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(error)?;
    let bytes = match bytes.strip_prefix(MARK) {
        Some(bytes) => bytes,
        // Python drops a file that has only the start of the mark.
        None if MARK.starts_with(&bytes) => &[],
        None => &bytes,
    };
    let text = std::str::from_utf8(bytes).map_err(|error| utf8_error(bytes, error))?;
    Ok(Ok(with_line_feeds(text)))
}

/// Reads up to the last line that the reference names, and no further: a log can be very long.
fn read_part(path: &str, (first, last): (u64, u64), most_chars: u64) -> Result<Content, String> {
    let mut file = Lines::open(path)?;
    // Hermes reads a last line of 0 as no last line.
    let last = if last == 0 { first } else { last };
    for _ in 1..first {
        if !file.skip()? {
            break;
        }
    }
    let mut part = String::new();
    let mut chars = 0;
    for _ in first..=last {
        let line = file.next(most_chars.saturating_add(1))?;
        if line.is_empty() {
            break;
        }
        chars += length(&line) as u64;
        if chars > most_chars {
            return Ok(Err(chars / CHARS_PER_TOKEN));
        }
        part.push_str(&line);
    }
    Ok(Ok(part))
}

/// The lines of a file as `open(path, encoding="utf-8")` of Python gives them. It decodes the file in pieces, so bytes
/// that are not UTF-8 are an error only near the lines that somebody reads.
struct Lines<'p> {
    path: &'p str,
    file: File,
    /// The start of a character at the end of a piece.
    cut: Vec<u8>,
    /// A `\r` at the end of a piece: a `\n` can follow.
    has_return: bool,
    text: String,
    /// Where the next line starts in `text`.
    at: usize,
}

impl<'p> Lines<'p> {
    /// `TextIOWrapper._CHUNK_SIZE`
    const PIECE: u64 = 8192;

    fn open(path: &'p str) -> Result<Self, String> {
        Ok(Self {
            path,
            file: File::open(os(path)).map_err(|error| os_error(&error, path))?,
            cut: Vec::new(),
            has_return: false,
            text: String::new(),
            at: 0,
        })
    }

    /// Goes behind the next line. False at the end of the file.
    fn skip(&mut self) -> Result<bool, String> {
        let mut has_line = false;
        while self.has_text()? {
            has_line = true;
            if let Some(end) = self.text[self.at..].find('\n') {
                self.at += end + 1;
                break;
            }
            self.at = self.text.len();
        }
        Ok(has_line)
    }

    /// The next line with its end, or the first `most` characters of a longer one. Empty at the end of the file.
    fn next(&mut self, most: u64) -> Result<String, String> {
        let mut line = String::new();
        let mut room = usize::try_from(most).unwrap_or(usize::MAX);
        while room > 0 && !line.ends_with('\n') && self.has_text()? {
            let rest = &self.text[self.at..];
            let end = rest.find('\n').map_or(rest.len(), |at| at + 1);
            let part = first_chars(&rest[..end], room);
            line.push_str(part);
            room -= length(part);
            self.at += part.len();
        }
        Ok(line)
    }

    /// Reads the next piece if there is no text left. False at the end of the file.
    fn has_text(&mut self) -> Result<bool, String> {
        while self.at == self.text.len() {
            let mut bytes = std::mem::take(&mut self.cut);
            let before = bytes.len();
            let piece = (&self.file).take(Self::PIECE).read_to_end(&mut bytes);
            piece.map_err(|error| os_error(&error, self.path))?;
            let is_end = bytes.len() == before;
            let mut text = match String::from_utf8(bytes) {
                Ok(text) => text,
                Err(error) => {
                    let (at, kind) = (error.utf8_error().valid_up_to(), error.utf8_error());
                    let mut bytes = error.into_bytes();
                    if is_end || kind.error_len().is_some() {
                        return Err(utf8_error(&bytes, kind));
                    }
                    self.cut = bytes.split_off(at);
                    String::from_utf8_lossy(&bytes).into_owned()
                }
            };
            if self.has_return && (is_end || !text.is_empty()) {
                text.insert(0, '\r');
                self.has_return = false;
            }
            if !is_end && text.ends_with('\r') {
                text.pop();
                self.has_return = true;
            }
            self.text = with_line_feeds(&text);
            self.at = 0;
            if is_end {
                break;
            }
        }
        Ok(self.at < self.text.len())
    }
}

/// The universal newlines of Python.
fn with_line_feeds(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}
