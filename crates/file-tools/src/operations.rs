//! Reads, writes and changes one file (`tools/builtin/files/operations.py` and `native.py`).

use std::{
    fs::{self, File, OpenOptions, Permissions},
    io::{self, Read, Write},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    time::Duration,
};

use base16ct::lower;
use base64::{Engine as _, engine::general_purpose::STANDARD};

use crate::{
    commands::{Finished, quote},
    difflib,
    fuzzy::{
        self, Endings, NotReplaced,
        no_text::{self, Argument},
    },
    kinds, line_endings,
    pages::{Page, numbered},
    posix::{self, extension, join, os, parent, real, split},
    python::{
        decode, encode, length, lines_with_ends, lone_half, os_error, reason, sha256_hex, strip,
        with_commas,
    },
    results::{FailureKind, PatchResult, RawFile, ReadFailure, WriteRecord, Written},
    syntax::{self, Syntax},
    task::Task,
    version::{Version, open_file},
};

/// `read_file_raw` has the whole file in memory.
pub(crate) const MOST_BYTES: u64 = 50 * 1024 * 1024;
const BYTE_ORDER_MARK: char = '\u{feff}';
const PICTURES: [&str; 7] = [".png", ".jpg", ".jpeg", ".gif", ".webp", ".bmp", ".ico"];
/// A file that ends in the middle of a character here is still a text.
const SAMPLE: usize = 1000;

type Decode = fn(&str) -> Option<Vec<u8>>;

/// What is at a path.
pub(crate) enum Found {
    File {
        size: u64,
    },
    /// A folder, a pipe, a device, or a link to nothing. A read of it could wait for ever, and a write to such a link
    /// would make its target.
    NoFile,
    Missing,
}

impl Task<'_> {
    pub(crate) fn absolute(&self, path: &str) -> String {
        join(self.shell_folder(), path)
    }

    pub(crate) fn expand(&self, path: &str) -> String {
        self.places.expand(path)
    }

    /// `_probe_regular_file`
    pub(crate) fn find(&self, path: &str) -> Found {
        let path = os(&self.absolute(path));
        match fs::metadata(&path) {
            Ok(found) if found.is_file() => Found::File { size: found.len() },
            Ok(_) => Found::NoFile,
            Err(_) if fs::symlink_metadata(&path).is_ok_and(|found| found.is_symlink()) => {
                Found::NoFile
            }
            Err(_) => Found::Missing,
        }
    }

    /// `read_file_raw`: the whole file, for an edit. A byte that is not UTF-8 stays as it is.
    pub(crate) fn read_raw(&self, path: &str) -> Result<RawFile, ReadFailure> {
        let path = self.expand(path);
        if let Some(failure) = self.shell_failure() {
            return Err(ReadFailure::other(failure));
        }
        let size = match self.find(&path) {
            Found::Missing => {
                return Err(ReadFailure {
                    message: format!("File not found: {path}"),
                    kind: FailureKind::Missing,
                });
            }
            Found::NoFile => return Err(ReadFailure::other(no_file(&path))),
            Found::File { size } => size,
        };
        let closed = |_| ReadFailure::other(unreadable(&path));
        let mut file = self.open(&path).map_err(closed)?;
        if is_picture(&path) {
            return Ok(RawFile::default());
        }
        let mut bytes = first_bytes(&mut file).map_err(closed)?;
        if kinds::is_binary(&path) || is_binary(&bytes) {
            return Err(ReadFailure::other(describe_binary(&bytes, size)));
        }
        if size > MOST_BYTES {
            return Err(ReadFailure {
                message: format!(
                    "File is too large ({} bytes, limit is {}). Read a range with offset/limit instead.",
                    with_commas(size),
                    with_commas(MOST_BYTES)
                ),
                kind: FailureKind::TooLarge,
            });
        }
        // The file can grow at this moment.
        let read = (&mut file)
            .take(MOST_BYTES + 1 - bytes.len() as u64)
            .read_to_end(&mut bytes);
        if let Err(error) = read {
            return Err(ReadFailure::other(format!(
                "Failed to read file: {}",
                reason(&error)
            )));
        }
        if bytes.len() as u64 > MOST_BYTES {
            return Err(ReadFailure {
                message: format!(
                    "Failed to read file: {path}: file is too large (over {} bytes); read a range with offset/limit",
                    with_commas(MOST_BYTES)
                ),
                kind: FailureKind::TooLarge,
            });
        }
        Ok(RawFile {
            content: without_mark(&decode(&bytes)).to_owned(),
            sha256: Some(sha256_hex(&bytes)),
        })
    }

    /// `_read_exact_bytes`: the bytes of a file, for a patch. The reason of an error is not in the answer of Hermes.
    fn read_bytes(&self, path: &str) -> Option<Vec<u8>> {
        let Some(mut file) = open_file(&self.absolute(path)).ok()? else {
            return self.read_with_shell(path);
        };
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).ok()?;
        Some(bytes)
    }

    /// `_read_exact_shell`: what is no regular file. A named pipe has no bytes before another program writes some, and this
    /// waits for them. Then it waits for the size, so only a second writer with as many bytes lets it go on. The limit of the
    /// shell or a stop of the turn ends the wait.
    fn read_with_shell(&self, path: &str) -> Option<Vec<u8>> {
        const MARK: &str = "__HERMES_BYTES__";
        let path = quote(path);
        let encoders: [(&str, Decode); 2] = [
            ("base64", |text| STANDARD.decode(text).ok()),
            ("od -An -v -tx1", |text| lower::decode_vec(text).ok()),
        ];
        for (encoder, decode) in encoders {
            let command = format!(
                "{{ set +x; }} 2>/dev/null; echo {MARK}; {encoder} < {path}; __hb=$?; echo {MARK}; wc -c < {path}; \
                 echo {MARK}; echo $__hb"
            );
            let read = self.run_in_shell(&command, self.shell_folder(), self.shell_limit());
            let output = read.ok()?.output;
            let parts: Vec<&str> = output.split(MARK).collect();
            let [_, text, size, code] = parts[..] else {
                return None;
            };
            match strip(code) {
                "0" => {
                    let text: String = text.split_whitespace().collect();
                    return decode(&text).filter(|bytes| strip(size).parse() == Ok(bytes.len()));
                }
                // The computer has no such program.
                "127" => {}
                _ => return None,
            }
        }
        None
    }

    pub(crate) fn open(&self, path: &str) -> io::Result<File> {
        open_file(&self.absolute(path))?.ok_or_else(|| io::ErrorKind::InvalidInput.into())
    }

    /// `entry_write_denied`: for a delete or a move, which change the link and not its file.
    pub(crate) fn entry_write_denied(&self, path: &str, verb: &str) -> Option<String> {
        self.places.write_denied(&self.expand(path), verb, true)
    }

    pub(crate) fn write_denied(&self, path: &str) -> Option<String> {
        self.places.write_denied(&self.expand(path), "Write", false)
    }

    /// Writes a whole file. `before` is its text before an edit: then `content` has the right line endings already.
    ///
    /// The file on the disk is always the old one or the new one, never a part.
    pub(crate) fn write_file(
        &self,
        path: &str,
        content: &str,
        before: Option<&str>,
    ) -> Result<Written, String> {
        let path = self.expand(path);
        if let Some(denied) = self.write_denied(&path) {
            return Err(denied);
        }
        if let Some(half) = lone_half(content) {
            return Err(format!(
                "Refusing to write '{path}': content contains a lone surrogate character ({half}) that cannot be encoded \
                 as UTF-8. The file was NOT created or modified."
            ));
        }
        let extension = extension(&path);
        if syntax::must_be_good(&extension)
            && let Syntax::Bad(error) = syntax::check(&extension, content)
        {
            return Err(format!(
                "Refusing to write '{path}': candidate content fails {extension} syntax validation ({error}). The file \
                 was NOT created or modified. Fix the content and retry."
            ));
        }
        let old = self.old_text(&path, before.is_none() && syntax::has_check(&extension));
        let known = before.or(old.text.as_deref());
        if extension == ".json"
            && let Some(constant) = syntax::json_constant(content)
            && known.and_then(syntax::json_constant).is_none()
        {
            return Err(format!(
                "Refusing to write '{path}': candidate content uses {constant}, which is not valid JSON. The file was \
                 NOT created or modified. Use null or a string instead and retry."
            ));
        }
        let mut content = content.to_owned();
        if before.is_none() && old.ending == Some("\r\n") {
            content = line_endings::normalize(&content, "\r\n");
        }
        if old.has_mark && !content.starts_with(BYTE_ORDER_MARK) {
            content.insert(0, BYTE_ORDER_MARK);
        }
        let bytes = encode(&content);
        let target = self.absolute(&path);
        replace_file(&target, &bytes).map_err(|error| format!("Failed to write file: {error}"))?;
        let sha256 = sha256_hex(&bytes);
        let verified = Version::read(&target).map(|version| version.sha256_hex() == sha256);
        if verified == Some(false) {
            return Err(format!(
                "Post-write verification failed for {path}: on-disk content hash differs from the intended write. The \
                 write did not persist correctly — re-read the file and retry."
            ));
        }
        Ok(Written {
            bytes: bytes.len(),
            dirs_created: !parent(&path).is_empty(),
            verified,
            sha256,
            lint: self.lint(&target, known, &content).into_map(),
        })
    }

    /// `native.probe`: the start of the file says which line endings it has, and whether it has a mark for the byte order.
    fn old_text(&self, path: &str, is_wanted: bool) -> OldText {
        let mut bytes = Vec::new();
        let read = self.open(path).and_then(|file| {
            let limit = if is_wanted { u64::MAX } else { 4096 };
            file.take(limit).read_to_end(&mut bytes)
        });
        if read.is_err() {
            return OldText::default();
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        OldText {
            has_mark: text.starts_with(BYTE_ORDER_MARK),
            ending: line_endings::detect(&text),
            text: (is_wanted && !text.is_empty()).then_some(text),
        }
    }

    /// Deletes a file or a link, but never a folder.
    pub(crate) fn delete_file(&self, path: &str) -> Result<(), String> {
        if let Some(denied) = self.entry_write_denied(path, "Delete") {
            return Err(denied);
        }
        let path = self.expand(path);
        let entry = os(&self.absolute(&path));
        if fs::symlink_metadata(&entry).is_ok_and(|found| found.is_dir()) {
            return Err(format!("Failed to delete {path}: is a directory: {path}"));
        }
        match fs::remove_file(&entry) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(format!(
                "Failed to delete {path}: {}",
                os_error(&error, &path)
            )),
            _ => Ok(()),
        }
    }

    /// Hermes runs `mv` too. It also moves a file to another disk and into a folder.
    pub(crate) fn move_file(&self, from: &str, to: &str) -> Result<(), String> {
        if let Some(denied) = self
            .entry_write_denied(from, "Move")
            .or_else(|| self.entry_write_denied(to, "Move"))
        {
            return Err(denied);
        }
        let (from, to) = (self.expand(from), self.expand(to));
        let limit = Duration::from_secs(180);
        let failure = match self.run(
            "mv",
            &[&self.absolute(&from), &self.absolute(&to)],
            self.shell_folder(),
            None,
            limit,
        ) {
            Ok(finished) if finished.code == 0 => return Ok(()),
            Ok(finished) => finished.output,
            Err(error) => reason(&error),
        };
        Err(format!("Failed to move {from} -> {to}: {failure}"))
    }

    /// `patch_replace`
    ///
    /// # Errors
    ///
    /// An error that Python raises.
    pub(crate) fn replace(
        &self,
        path: &str,
        old: &Argument,
        new: &Argument,
        replace_all: bool,
    ) -> Result<PatchResult, String> {
        let path = self.expand(path);
        if let Some(denied) = self.write_denied(&path) {
            return Ok(PatchResult::failed(denied));
        }
        let Some(bytes) = self.read_bytes(&path) else {
            let failure = self.shell_failure();
            return Ok(PatchResult::failed(
                failure.unwrap_or_else(|| format!("Failed to read file: {path}")),
            ));
        };
        let whole = decode(&bytes);
        let content = without_mark(&whole);
        let mut notes = Vec::new();
        let replaced = match (old, new) {
            (Argument::Other(old), new) => Err(no_text::with_other_old(content, old, new)?),
            (Argument::Text(old), Argument::Other(new)) => {
                no_text::with_other_new(content, old, new, replace_all, &mut notes)?
            }
            (Argument::Text(old), Argument::Text(new)) => {
                match fuzzy::find_and_replace(
                    content,
                    old,
                    new,
                    replace_all,
                    Endings::Keep,
                    &mut notes,
                ) {
                    Err(NotReplaced::Because(_))
                        if fuzzy::is_already_applied(content, old, new) =>
                    {
                        return Ok(PatchResult {
                            success: true,
                            no_change: true,
                            note: Some(format!(
                                "File already contains the target text — the edit appears to be already applied to \
                                 {path}. No write performed; do not re-send this patch."
                            )),
                            ..PatchResult::default()
                        });
                    }
                    Err(NotReplaced::Raised(error)) => return Err(error),
                    Err(NotReplaced::Because(error)) => {
                        let hint = fuzzy::no_match_hint(&error, old, content);
                        Err(format!("{error}{hint}"))
                    }
                    Ok(replaced) => Ok(replaced),
                }
            }
        };
        let replaced = match replaced {
            Ok(replaced) => replaced,
            Err(error) => return Ok(PatchResult::failed(error)),
        };
        let written = match self.write_file(&path, &replaced.content, Some(&whole)) {
            Ok(written) => written,
            Err(error) => {
                return Ok(PatchResult::failed(format!(
                    "Failed to write changes: {error}"
                )));
            }
        };
        if let Err(error) = self.check_written(&path, &replaced.content) {
            return Ok(PatchResult::failed(error));
        }
        notes.extend(fuzzy::boundary_note(
            &[replaced.strategy],
            "old_string's",
            "",
        ));
        let (before, after): (Vec<_>, Vec<_>) = (
            lines_with_ends(content).collect(),
            lines_with_ends(&replaced.content).collect(),
        );
        Ok(PatchResult {
            success: true,
            note: (!notes.is_empty()).then(|| notes.join("\n")),
            diff: difflib::unified_diff(
                &before,
                &after,
                &format!("a/{path}"),
                &format!("b/{path}"),
            ),
            files_modified: vec![path.clone()],
            lint: written.lint,
            writes: vec![WriteRecord {
                path,
                read_sha256: Some(sha256_hex(&bytes)),
                written_sha256: written.sha256,
            }],
            ..PatchResult::default()
        })
    }

    /// `_verify_patch_persisted`: another program can write the file at the same moment.
    fn check_written(&self, path: &str, content: &str) -> Result<(), String> {
        let Some(bytes) = self.read_bytes(path) else {
            return Err(format!(
                "Post-write verification failed: could not re-read {path}"
            ));
        };
        let on_disk = line_endings::normalize(without_mark(&decode(&bytes)), "\n");
        let wanted = line_endings::normalize(content, "\n");
        if on_disk == wanted {
            return Ok(());
        }
        Err(format!(
            "Post-write verification failed for {path}: on-disk content differs from intended write (wrote {} chars, \
             read back {} chars after normalizing line endings). The patch did not persist. Re-read the file and try \
             again.",
            length(&wanted),
            length(&on_disk)
        ))
    }

    /// `_try_read_utf16`: the editor and the shell of Windows write such files. The end of a line is a line feed here.
    pub(crate) fn read_utf16(
        &self,
        path: &str,
        size: u64,
        offset: i64,
        limit: i64,
    ) -> Option<Page> {
        const MOST: u64 = 10 * 1024 * 1024;
        // Hermes reads such a file with a program.
        if kinds::is_binary(path) || size > MOST || !self.is_folder_usable() {
            return None;
        }
        let bytes = self
            .read_bytes(path)
            .filter(|bytes| bytes.len() as u64 <= MOST)?;
        let sample = &bytes[..bytes.len().min(512)];
        let zeros = |first: usize| {
            sample
                .iter()
                .skip(first)
                .step_by(2)
                .filter(|byte| **byte == 0)
                .count()
        };
        let is_big = match sample {
            [0xFE, 0xFF, ..] => true,
            [0xFF, 0xFE, ..] => false,
            _ => match (zeros(0), zeros(1)) {
                (0, 2..) => false,
                (2.., 0) => true,
                _ => return None,
            },
        };
        let (pairs, rest) = bytes.as_chunks::<2>();
        let units = pairs.iter().map(|pair| {
            if is_big {
                u16::from_be_bytes(*pair)
            } else {
                u16::from_le_bytes(*pair)
            }
        });
        // Python takes a first half of a pair and the single byte after it for one fault.
        let ends_in_half = units
            .clone()
            .next_back()
            .is_some_and(|unit| (0xD800..0xDC00).contains(&unit));
        let mut text: String = char::decode_utf16(units)
            .map(|ch| ch.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect();
        if !rest.is_empty() && !ends_in_half {
            text.push(char::REPLACEMENT_CHARACTER);
        }
        let text = without_mark(&text).replace("\r\n", "\n");
        let lines: Vec<&str> = text
            .strip_suffix('\n')
            .unwrap_or(&text)
            .split('\n')
            .collect();
        let total = i64::try_from(lines.len()).unwrap_or(i64::MAX);
        let end = offset.saturating_add(limit).saturating_sub(1);
        let place = |line: i64| usize::try_from(line).unwrap_or(usize::MAX).min(lines.len());
        let page = &lines[place(offset - 1)..place(end)];
        let (content, truncated_lines) = numbered(
            page.iter().copied(),
            offset,
            self.ctx.output_limits.max_line_length,
        );
        let mut hint = format!(
            "Transcoded from UTF-16-{} to UTF-8 for display. Text edits via patch/write_file would re-encode as UTF-8.",
            if is_big { "BE" } else { "LE" }
        );
        if total > end {
            hint = format!(
                "{hint} Use offset={} to continue reading (showing {offset}-{end} of {total} lines)",
                end + 1
            );
        }
        Some(Page {
            content,
            total_lines: total,
            file_size: size,
            truncated: total > end,
            truncated_lines,
            hint: Some(hint),
            ..Page::default()
        })
    }
}

#[derive(Default)]
struct OldText {
    has_mark: bool,
    ending: Option<&'static str>,
    /// Only if it was wanted, and if it is not empty.
    text: Option<String>,
}

pub(crate) fn no_file(path: &str) -> String {
    format!(
        "Cannot read '{path}': not a regular file (directory, dangling symlink, FIFO, socket, or device). Reading it \
         could block indefinitely."
    )
}

/// Hermes asks a shell for the size of the file. For a file without the permission to read, the shell gives nothing, and
/// Hermes takes that for a terminal that does not work.
pub(crate) fn unreadable(path: &str) -> String {
    format!(
        "Terminal environment unavailable: could not stat {path} (the sandbox may still be starting or was removed). \
         Retry shortly."
    )
}

pub(crate) fn is_picture(path: &str) -> bool {
    PICTURES.contains(&extension(path).as_str())
}

pub(crate) fn without_mark(text: &str) -> &str {
    text.strip_prefix(BYTE_ORDER_MARK).unwrap_or(text)
}

pub(crate) fn first_bytes(file: &mut File) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(SAMPLE);
    file.take(SAMPLE as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// `_is_likely_binary_bytes`: a zero byte, or bytes that are not UTF-8. The sample can end inside of a character.
pub(crate) fn is_binary(sample: &[u8]) -> bool {
    sample.contains(&0)
        || std::str::from_utf8(sample).is_err_and(|error| error.valid_up_to() + 3 < sample.len())
}

/// `describe_binary_file`
pub(crate) fn describe_binary(sample: &[u8], size: u64) -> String {
    const KINDS: &[(&[u8], &str)] = &[
        (b"\x89PNG\r\n\x1a\n", "PNG image data"),
        (b"\xff\xd8\xff", "JPEG image data"),
        (b"GIF87a", "GIF image data"),
        (b"GIF89a", "GIF image data"),
        (b"RIFF", "RIFF container (WAV/AVI/WebP family)"),
        (b"%PDF-", "PDF document"),
        (b"PK\x03\x04", "ZIP archive (also docx/xlsx/jar/apk)"),
        (b"PK\x05\x06", "ZIP archive (empty)"),
        (b"\x1f\x8b", "gzip compressed data"),
        (b"BZh", "bzip2 compressed data"),
        (b"\xfd7zXZ\x00", "xz compressed data"),
        (b"7z\xbc\xaf\x27\x1c", "7-Zip archive"),
        (b"\x7fELF", "ELF executable"),
        (b"MZ", "Windows PE executable"),
        (b"\xcf\xfa\xed\xfe", "Mach-O executable (64-bit)"),
        (b"\xca\xfe\xba\xbe", "Mach-O universal binary / Java class"),
        (b"SQLite format 3\x00", "SQLite database"),
        (b"OggS", "Ogg container"),
        (b"fLaC", "FLAC audio"),
        (b"ID3", "MP3 audio (ID3 tag)"),
        (b"BM", "BMP image data"),
        (b"II*\x00", "TIFF image data (little-endian)"),
        (b"MM\x00*", "TIFF image data (big-endian)"),
    ];
    let is_film = sample.starts_with(b"\0\0\0") && sample.get(4..8) == Some(b"ftyp");
    let kind = if is_film {
        "ISO media container (MP4/MOV family)"
    } else {
        KINDS
            .iter()
            .find(|(start, _)| sample.starts_with(start))
            .map_or("unknown binary", |(_, kind)| kind)
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "the size has one digit after the point"
    )]
    let bytes = size as f64;
    let size = match size {
        0..1024 => format!("{size} bytes"),
        1024..1_048_576 => format!("{:.1} KB", bytes / 1024.0),
        _ => format!("{:.1} MB", bytes / 1_048_576.0),
    };
    format!("Binary file ({kind}, {size}) — cannot display as text.")
}

/// `atomic_write`: writes a new file beside the old one and puts it in its place. A link stays a link, and the file keeps
/// its permissions. The text of the error is the one of Hermes.
fn replace_file(path: &str, bytes: &[u8]) -> Result<(), String> {
    let is_link = fs::symlink_metadata(os(path)).is_ok_and(|found| found.is_symlink());
    let target = if is_link { real(path) } else { path.to_owned() };
    let folder = parent(&target);
    let error = |error: &io::Error, path: &str| format!("{}: {path}", reason(error));
    make_folders(folder).map_err(|(source, path)| error(&source, &path))?;
    let mode = match fs::metadata(os(&target)) {
        Ok(found) => Some(found.permissions().mode() & 0o7777),
        Err(source) if source.kind() == io::ErrorKind::NotFound => None,
        Err(source) => return Err(error(&source, &target)),
    };
    let temporary = join(
        folder,
        &format!(".hermes-tmp.{:012x}", fastrand::u64(..1 << 48)),
    );
    // Nobody else can read the new text of a private file, not for a moment.
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(if mode.is_some() { 0o600 } else { 0o666 })
        .open(os(&temporary))
        .map_err(|source| error(&source, &temporary))?;
    let written = write_and_swap(&mut file, mode, bytes, &temporary, &target);
    if written.is_err()
        && let Err(source) = fs::remove_file(os(&temporary))
    {
        tracing::debug!(%source, "a temporary file stays");
    }
    written
}

fn write_and_swap(
    file: &mut File,
    mode: Option<u32>,
    bytes: &[u8],
    temporary: &str,
    target: &str,
) -> Result<(), String> {
    if let Some(mode) = mode
        && let Err(source) = file.set_permissions(Permissions::from_mode(mode))
    {
        // Hermes writes the file in this case too, and only its owner can read it then.
        tracing::debug!(%source, "a file loses its permissions");
    }
    file.write_all(bytes)
        .map_err(|source| format!("{}: {target}", reason(&source)))?;
    fs::rename(os(temporary), os(target))
        .map_err(|source| format!("{}: {temporary}", reason(&source)))
}

/// `os.makedirs(path, exist_ok=True)`. The error names the folder that could not be made.
fn make_folders(path: &str) -> Result<(), (io::Error, String)> {
    let (mut above, mut name) = split(path);
    if name.is_empty() {
        (above, name) = split(above);
    }
    if !above.is_empty()
        && !name.is_empty()
        && !os(above).exists()
        && let Err(failure) = make_folders(above)
        && failure.0.kind() != io::ErrorKind::AlreadyExists
    {
        return Err(failure);
    }
    match fs::create_dir(os(path)) {
        Err(error) if !os(path).is_dir() => Err((error, path.to_owned())),
        _ => Ok(()),
    }
}

/// The names in a folder as `ls -1` gives them: without hidden files, and in the order of the language of the person.
pub(crate) fn list_names(task: &Task<'_>, folder: &str) -> Vec<String> {
    let folder = if folder.is_empty() { "." } else { folder };
    let limit = Duration::from_secs(180);
    let list = ["-1", "--", &join(task.shell_folder(), folder)];
    match task.run("ls", &list, task.lookup_folder(), None, limit) {
        Ok(Finished { output, code: 0 }) => output
            .split('\n')
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// The path of a file beside `path`.
pub(crate) fn beside(path: &str, name: &str) -> String {
    posix::join(parent(path), name)
}
