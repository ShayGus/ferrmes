//! One page of a file with the numbers of its lines (`read_file` in `tools/builtin/files/operations.py`).

use std::{
    borrow::Cow,
    fs::{self, Metadata},
    io::{self, Read},
    sync::LazyLock,
};

use regex::Regex;
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use unicode_general_category::{GeneralCategory, get_general_category};
use unicode_normalization::UnicodeNormalization;

use crate::{
    difflib::SequenceMatcher,
    kinds,
    operations::{
        beside, describe_binary, first_bytes, is_binary, is_picture, list_names, no_file,
        unreadable, without_mark,
    },
    posix::{name, os, parent, split_extension},
    python::{first_chars, forward, lines_with_ends, shown, strip},
    regex,
    task::Task,
    version::{Fingerprint, Version},
};

/// `ReadResult`
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a field of the answer"
)]
#[derive(Clone, Debug, Default)]
pub(crate) struct Page {
    /// Each line has its number and `|` before it.
    pub(crate) content: String,
    pub(crate) total_lines: i64,
    pub(crate) file_size: u64,
    /// The file has more lines after this page.
    pub(crate) truncated: bool,
    /// A line is too long and lost its end.
    pub(crate) truncated_lines: bool,
    pub(crate) hint: Option<String>,
    pub(crate) is_binary: bool,
    pub(crate) is_image: bool,
    pub(crate) error: Option<String>,
    pub(crate) not_found: bool,
    pub(crate) similar_files: Vec<String>,
    /// What the file was at the time of the read. Nothing without a page of the file.
    pub(crate) version: Option<Version>,
}

impl Page {
    pub(crate) fn failed(error: String) -> Self {
        Self {
            error: Some(error),
            ..Self::default()
        }
    }

    /// `ReadResult.to_dict`
    pub(crate) fn into_map(self) -> Map<String, Value> {
        let mut map = Map::new();
        let mut put = |key: &str, value: Value| map.insert(key.to_owned(), value);
        put("content", self.content.into());
        put("total_lines", self.total_lines.into());
        put("file_size", self.file_size.into());
        put("truncated", self.truncated.into());
        if self.truncated_lines {
            put("truncated_lines", true.into());
        }
        if let Some(hint) = self.hint {
            put("hint", shown(&hint).into());
        }
        put("is_binary", self.is_binary.into());
        put("is_image", self.is_image.into());
        if let Some(error) = self.error {
            put("error", shown(&error).into());
        }
        put("not_found", self.not_found.into());
        if !self.similar_files.is_empty() {
            let files: Vec<_> = self.similar_files.iter().map(|path| shown(path)).collect();
            put("similar_files", files.into());
        }
        map
    }
}

impl Task<'_> {
    /// Reads `limit` lines from the line `offset`. Both are 1 or more.
    pub(crate) fn read_page(&self, path: &str, offset: i64, limit: i64) -> Page {
        let path = self.expand(path);
        let full = os(&self.absolute(&path));
        match fs::metadata(&full) {
            Ok(found) if !found.is_file() => Page::failed(no_file(&path)),
            Ok(found) if is_picture(&path) => Page {
                is_image: true,
                is_binary: true,
                file_size: found.len(),
                hint: Some(
                    "Image file detected. Automatically redirected to vision_analyze tool. Use vision_analyze with this \
                     file path to inspect the image contents."
                        .to_owned(),
                ),
                ..Page::default()
            },
            Ok(found) => self
                .read_lines(&path, &found, offset, limit)
                .unwrap_or_else(|_| {
                    Page::failed(self.shell_failure().unwrap_or_else(|| unreadable(&path)))
                }),
            Err(_) if fs::symlink_metadata(&full).is_ok_and(|found| found.is_symlink()) => {
                Page::failed(no_file(&path))
            }
            Err(_) => self.find_similar(&path, offset, limit),
        }
    }

    /// The file is never in memory as a whole, and a very long line is not either.
    fn read_lines(
        &self,
        path: &str,
        found: &Metadata,
        offset: i64,
        limit: i64,
    ) -> io::Result<Page> {
        const CHUNK: usize = 1 << 20;
        let size = found.len();
        let most_chars = self.ctx.output_limits.max_line_length;
        // A character has at most four bytes. One more byte shows that the line is too long.
        let most_bytes = most_chars.saturating_mul(4).saturating_add(1);
        let end = offset.saturating_add(limit).saturating_sub(1);

        let mut file = self.open(path)?;
        let mut chunk = first_bytes(&mut file)?;
        if kinds::is_binary(path) || is_binary(&chunk) {
            return Ok(self
                .read_utf16(path, size, offset, limit)
                .unwrap_or_else(|| Page {
                    is_binary: true,
                    file_size: size,
                    error: Some(describe_binary(&chunk, size)),
                    ..Page::default()
                }));
        }
        let mut page: Vec<u8> = Vec::new();
        let mut line: Vec<u8> = Vec::new();
        let mut number = 1_i64;
        let mut is_open = false;
        let mut hash = Sha256::new();
        while !chunk.is_empty() {
            hash.update(&chunk);
            for part in chunk.split_inclusive(|byte| *byte == b'\n') {
                let text = part.strip_suffix(b"\n");
                if (offset..=end).contains(&number) {
                    let text = text.unwrap_or(part);
                    line.extend_from_slice(&text[..text.len().min(most_bytes - line.len())]);
                }
                is_open = text.is_none();
                if !is_open {
                    if (offset..=end).contains(&number) {
                        page.append(&mut line);
                        page.push(b'\n');
                    }
                    number += 1;
                }
            }
            chunk.clear();
            (&mut file).take(CHUNK as u64).read_to_end(&mut chunk)?;
        }
        let version = Version {
            fingerprint: Fingerprint::of(found),
            sha256: hash.finalize().into(),
        };
        let total = if is_open { number } else { number - 1 };
        if size == 0 {
            return Ok(Page {
                hint: Some("File is empty (0 bytes).".to_owned()),
                version: Some(version),
                ..Page::default()
            });
        }
        if offset > total && total > 0 {
            return Ok(Page {
                total_lines: total,
                file_size: size,
                hint: Some(format!(
                    "Note: offset {offset} is beyond the end of the file ({total} lines total). Retry with offset <= \
                     {total}."
                )),
                version: Some(version),
                ..Page::default()
            });
        }
        page.append(&mut line);
        let text = String::from_utf8_lossy(&page);
        let text = without_terminal_marks(&text);
        let text = if offset == 1 {
            without_mark(&text)
        } else {
            &text
        };
        let lines = text.strip_suffix('\n').unwrap_or(text).split('\n');
        let (content, truncated_lines) = numbered(lines, offset, most_chars);
        Ok(Page {
            content,
            total_lines: total,
            file_size: size,
            truncated: total > end,
            truncated_lines,
            hint: (total > end).then(|| {
                format!(
                    "Use offset={} to continue reading (showing {offset}-{end} of {total} lines)",
                    end + 1
                )
            }),
            version: Some(version),
            ..Page::default()
        })
    }

    /// A model cannot see that a name has another form of the same letter. If one file has such a name, it is the one.
    fn find_similar(&self, path: &str, offset: i64, limit: i64) -> Page {
        let wanted = name(path);
        let names = if self.is_folder_usable() {
            list_names(self, parent(path))
        } else {
            Vec::new()
        };
        let key = name_key(wanted);
        let mut same = names
            .iter()
            .filter(|name| *name != wanted && name_key(name) == key);
        if let (Some(variant), None, false) = (same.next(), same.next(), wanted.is_empty()) {
            let variant = beside(path, variant);
            let mut page = self.read_page(&variant, offset, limit);
            let note = format!(
                "Note: '{path}' not found byte-for-byte; resolved to the unicode-equivalent file '{variant}' (invisible \
                 encoding difference: NFC/NFD or special space/quote characters)."
            );
            page.hint = Some(
                page.hint
                    .map_or(note.clone(), |hint| format!("{note} {hint}")),
            );
            return page;
        }
        // Hermes strips the whole list, so the first name loses its blanks at the start and the last one those at the end.
        let list = names[..names.len().min(50)].join("\n");
        let mut similar: Vec<(u8, &str)> = strip(&list)
            .split('\n')
            .filter(|name| !name.is_empty())
            .map(|name| (likeness(wanted, name), name))
            .filter(|(score, _)| *score > 0)
            .collect();
        similar.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        Page {
            error: Some(format!("File not found: {path}")),
            not_found: true,
            similar_files: similar
                .iter()
                .take(5)
                .map(|(_, name)| beside(path, name))
                .collect(),
            ..Page::default()
        }
    }
}

/// How well a name of the folder fits the one that is missing (`_suggest_similar_files`).
fn likeness(wanted: &str, name: &str) -> u8 {
    let (wanted_stem, kind) = split_extension(wanted);
    let (stem, other_kind) = split_extension(name);
    let is_same_stem = stem.to_lowercase() == wanted_stem.to_lowercase();
    let is_same_kind = !kind.is_empty() && kind.to_lowercase() == other_kind.to_lowercase();
    let (wanted, name) = (wanted.to_lowercase(), name.to_lowercase());
    if name == wanted {
        100
    } else if is_same_stem {
        90
    } else if name.starts_with(&wanted) || wanted.starts_with(&name) {
        70
    } else if name.contains(&wanted) {
        60
    } else if wanted.contains(&name) && name.chars().count() > 2 {
        40
    } else if is_same_kind && share_letters(&wanted, &name) {
        30
    } else {
        let (wanted, name): (Vec<_>, Vec<_>) = (wanted.chars().collect(), name.chars().collect());
        if SequenceMatcher::new(&wanted, &name).ratio() >= 0.8 {
            50
        } else {
            0
        }
    }
}

/// At least 40 percent of the longer name.
fn share_letters(one: &str, other: &str) -> bool {
    let mut common: Vec<char> = one.chars().filter(|ch| other.contains(*ch)).collect();
    common.sort_unstable();
    common.dedup();
    common.len() * 5 >= one.chars().count().max(other.chars().count()) * 2
}

/// `filename_match_key`: names with the same key look the same. macOS puts U+202F into the name of a screenshot.
fn name_key(name: &str) -> String {
    name.nfc()
        .map(|ch| match ch {
            '\u{2018}' | '\u{2019}' => '\'',
            _ if get_general_category(ch) == GeneralCategory::SpaceSeparator => ' ',
            _ => ch,
        })
        .collect()
}

/// `_number_lines`: the lines with their numbers, and true if one of them lost its end.
pub(crate) fn numbered<'l>(
    lines: impl Iterator<Item = &'l str>,
    first: i64,
    most_chars: usize,
) -> (String, bool) {
    let mut is_cut = false;
    let mut out = String::new();
    for (number, line) in (first..).zip(lines) {
        if number != first {
            out.push('\n');
        }
        out.push_str(&number.to_string());
        out.push('|');
        if forward(line, 0, most_chars) < line.len() {
            is_cut = true;
            out.push_str(first_chars(line, most_chars));
            out.push_str("... [truncated]");
        } else {
            out.push_str(line);
        }
    }
    (out, is_cut)
}

/// `_strip_terminal_fence_leaks`: Hermes once read files through a terminal, and it still removes the signs that its
/// terminal adds.
fn without_terminal_marks(text: &str) -> Cow<'_, str> {
    static TITLE: LazyLock<Regex> = LazyLock::new(|| regex(r"\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)"));
    static FENCE: LazyLock<Regex> =
        LazyLock::new(|| regex(r"'?\x07?__HERMES_FENCE_[A-Za-z0-9]+__\x07?'?"));
    let is_marked = |text: &str| text.contains("__HERMES_FENCE_") || text.contains("\x1b]");
    if !is_marked(text) && !text.contains('\x07') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    for line in lines_with_ends(text) {
        let cleaned = FENCE
            .replace_all(&TITLE.replace_all(line, ""), "")
            .replace('\x07', "");
        let is_empty = cleaned
            .trim_matches(['\'', '\r', '\n', '\t', ' '])
            .is_empty();
        if !(is_marked(line) && is_empty) {
            out.push_str(&cleaned);
        }
    }
    Cow::Owned(out)
}
