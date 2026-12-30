//! `read_file` (`read_file_tool` in `tools/builtin/files/tool.py`).

use std::{collections::HashSet, fs, os::unix::fs::FileTypeExt};

use ferrmes_redact::Options;
use ferrmes_tools::{ToolError, expired_archive_fields};
use serde_json::{Map, Value};

use crate::{
    answer::{ascii_json, blocked, error, json},
    arguments::Arguments,
    guards::UNCHANGED,
    kinds, listing,
    pages::Page,
    posix::{PathError, extension, is_absolute, join, normal, os, parent, real, text},
    python::{first_chars, forward, length, no_path, shown, with_commas},
    safety::{is_blocked_device, windows_namespace_error},
    secret_file::holds_keys,
    state::{self, Finder, Region},
    task::Task,
    version::Fingerprint,
};

/// The count of lines without a `limit`.
pub(crate) const LIMIT: i64 = 2000;
/// A file with more bytes than this gives the advice to read only a part.
const LARGE_FILE: u64 = 512_000;

/// Which lines the model wants.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Lines<'a> {
    pub(crate) offset: i64,
    /// The offset as the model wrote it, if it is larger than 64 bits can hold.
    large_offset: Option<&'a str>,
    pub(crate) limit: i64,
    /// The last lines of the file, for a negative offset. Then `offset` counts only after the size of the file is known.
    pub(crate) last: Option<i64>,
}

impl<'a> Lines<'a> {
    /// `normalize_read_pagination` and `tail_request`. A value that is no number counts as not given.
    fn new(
        offset: Option<i64>,
        large_offset: Option<&'a str>,
        limit: Option<i64>,
        most_lines: usize,
    ) -> Self {
        let offset = offset.unwrap_or(1);
        let most = i64::try_from(most_lines).unwrap_or(i64::MAX);
        let limit = limit.unwrap_or(LIMIT).min(most).max(1);
        let last = (offset < 0).then(|| offset.saturating_neg());
        Self {
            offset: offset.max(1),
            large_offset,
            limit: last.map_or(limit, |last| last.min(limit)),
            last,
        }
    }

    /// `tail_start`
    pub(crate) fn start(&self, total_lines: i64) -> i64 {
        self.last
            .map_or(self.offset, |last| (total_lines - last + 1).max(1))
    }
}

#[expect(clippy::unnecessary_wraps, reason = "all file tools have one type")]
pub(crate) fn read_file(task: &Task<'_>, arguments: &Arguments) -> Result<String, ToolError> {
    let path = match arguments.get("path") {
        None => "",
        Some(Value::String(path)) => path,
        Some(other) => return Ok(error(&no_path(other))),
    };
    let large_offset = arguments.digits_of_large("offset");
    let answer = || {
        let lines = Lines::new(
            arguments.whole_number("offset")?,
            large_offset.as_deref(),
            arguments.whole_number("limit")?,
            task.ctx.output_limits.max_lines,
        );
        task.read(path, lines)
    };
    Ok(answer().unwrap_or_else(|message: String| error(&message)))
}

impl Task<'_> {
    /// # Errors
    ///
    /// The text of the refusal or of the error.
    fn read(&self, path: &str, lines: Lines<'_>) -> Result<String, String> {
        // First of all, see `windows_namespace_error`.
        if let Some(error) = windows_namespace_error(path, "Read") {
            return Err(error);
        }
        self.places.try_expand(path)?;
        if path.starts_with('~') && self.places.expand_user(path).starts_with('~') {
            return Err("Could not determine home directory.".to_owned());
        }
        if self.leads_to_device(path)? {
            return Err(format!(
                "Cannot read '{path}': this is a device file that would block or produce infinite output."
            ));
        }
        let resolved = self.try_resolve(path)?;
        self.open_shell()?;
        if let Some(kind) = special_kind(&resolved) {
            let mut answer = Map::new();
            answer.insert("success".to_owned(), false.into());
            answer.insert(
                "note".to_owned(),
                shown(&format!(
                    "'{path}' is {kind}, not a regular file — reading it would block indefinitely, so no read was \
                     attempted. Use terminal utilities if you need to interact with it."
                ))
                .into(),
            );
            return Ok(ascii_json(answer));
        }
        // Before the documents, or the text of a protected database would come out.
        if let Some(denied) = self.places.read_denied(&resolved) {
            return Err(denied);
        }
        if os(&resolved).is_dir() {
            return listing::of_folder(&resolved, self.settings.max_read_chars).map(json);
        }
        if let Some(answer) = self.read_document(path, &resolved, lines) {
            return answer.map(json);
        }
        if kinds::is_binary(&resolved) {
            return Err(format!(
                "Cannot read binary file '{path}' ({}). Use vision_analyze for images, or terminal to inspect binary \
                 files.",
                extension(&resolved)
            ));
        }
        self.read_text(path, &resolved, lines)
    }

    fn read_text(&self, path: &str, resolved: &str, lines: Lines<'_>) -> Result<String, String> {
        if let Some(answer) = self.state.known_missing(Finder::Read, resolved, &self.id) {
            return Ok(answer);
        }
        let limit = lines.limit;
        let mut offset = if lines.last.is_some() {
            lines.start(self.read_page(resolved, 1, 1).total_lines)
        } else {
            lines.offset
        };
        let region = |offset| Region {
            path: resolved.to_owned(),
            offset,
            large_offset: lines.large_offset.map(str::to_owned),
            limit,
        };
        let before = Fingerprint::read(resolved);
        if let Some(count) = self.state.unchanged(&self.id, &region(offset), before) {
            return Ok(unchanged(path, count));
        }

        let mut page = self.read_page(resolved, offset, limit);
        // The file changed after its lines were counted.
        if lines.last.is_some() && page.error.is_none() && lines.start(page.total_lines) != offset {
            offset = lines.start(page.total_lines);
            page = self.read_page(resolved, offset, limit);
            if page.error.is_none() && !page.is_binary && lines.start(page.total_lines) != offset {
                return Err(
                    "File changed during tail read; retry with the same negative offset."
                        .to_owned(),
                );
            }
        }
        if let (Some(hint), Some(digits)) = (&mut page.hint, lines.large_offset) {
            *hint = hint.replacen(&i64::MAX.to_string(), digits, 1);
        }
        if page.error.is_some() || page.is_binary {
            return Ok(self.without_content(path, resolved, page));
        }
        Ok(self.answer(path, &region(offset), page, before))
    }

    fn without_content(&self, path: &str, resolved: &str, page: Page) -> String {
        let is_missing = page
            .error
            .as_ref()
            .is_some_and(|error| error.starts_with("File not found:"));
        let mut answer = page.into_map();
        if is_missing {
            answer.extend(expired_archive_fields(path));
        }
        let answer = json(answer);
        if is_missing {
            self.state
                .record_missing(Finder::Read, resolved, &self.id, &answer);
        }
        answer
    }

    fn answer(
        &self,
        path: &str,
        region: &Region,
        page: Page,
        before: Option<Fingerprint>,
    ) -> String {
        let Region { offset, limit, .. } = *region;
        let (total_lines, file_size, version) = (page.total_lines, page.file_size, page.version);
        let mut answer = page.into_map();
        let budget = limit_chars(
            &mut answer,
            offset,
            total_lines,
            self.settings.max_read_chars,
        );
        let is_redacted = self.hide_keys(&mut answer, &region.path);
        let content = text_of(&answer).to_owned();

        let conflicts = count_conflicts(&content);
        if conflicts > 0 {
            answer.insert("conflict_blocks".to_owned(), conflicts.into());
            answer.insert("_hint".to_owned(), format!(
                "{conflicts} unresolved git merge-conflict block(s) (<<<<<<< / ======= / >>>>>>>) in this range. Resolve \
                 them (keep one side or combine, delete the markers) before editing around them."
            ).into());
        }
        let is_true =
            |answer: &Map<String, Value>, key: &str| answer.get(key) == Some(&Value::Bool(true));
        let is_partial = is_true(&answer, "truncated");
        if file_size > LARGE_FILE && limit > 200 && is_partial {
            answer.entry("_hint").or_insert_with(|| {
                format!(
                    "This file is large ({} bytes). Consider reading only the section you need with offset and limit to \
                     keep context usage efficient.",
                    with_commas(file_size)
                )
                .into()
            });
        }

        let shown_page = state::Page {
            content: &content,
            first: offset,
            last: budget.unwrap_or_else(|| {
                let end = offset.saturating_add(limit).saturating_sub(1);
                if total_lines > 0 {
                    end.min(total_lines)
                } else {
                    end
                }
            }),
            total_lines,
            partial: offset > 1 || is_partial,
            redacted: is_redacted || is_true(&answer, "truncated_lines"),
        };
        let repeats = self
            .state
            .record_read(&self.id, path, region, &shown_page, before, version);
        match repeats {
            0..=2 => {}
            3 => {
                answer.insert("_warning".to_owned(), "You have read this exact file region 3 times consecutively. Use \
                    the content returned by this read. If you are stuck in a loop, stop reading and proceed with writing \
                    or responding.".into());
            }
            count => {
                return blocked(
                    &format!(
                        "BLOCKED: You have read this exact file region {count} times in a row. No content is returned \
                         for this repeated request. STOP re-reading and proceed with your task."
                    ),
                    [("path", shown(path).into()), ("already_read", count.into())],
                );
            }
        }
        json(answer)
    }

    /// Hides the keys in the content of an answer. True if there was one.
    pub(crate) fn hide_keys(&self, answer: &mut Map<String, Value>, resolved: &str) -> bool {
        let content = text_of(answer);
        if content.is_empty() {
            return false;
        }
        let hidden = self.hide_keys_in(content, resolved);
        let is_redacted = hidden != content;
        answer.insert("content".to_owned(), hidden.into());
        is_redacted
    }

    /// A model can write the text of a file back, so a key becomes a mark that nobody can take for a key.
    pub(crate) fn hide_keys_in(&self, content: &str, resolved: &str) -> String {
        let secret_file = holds_keys(resolved, &self.places);
        self.ctx.redact(
            content,
            Options {
                file_read: true,
                secret_file,
                ..Options::default()
            },
        )
    }

    /// `_is_blocked_device`: the path itself, one of the links that it follows, or its end.
    fn leads_to_device(&self, path: &str) -> Result<bool, String> {
        let path = normal(&join(&self.folder, &self.places.expand(path)));
        if is_blocked_device(&path) {
            return Ok(true);
        }
        PathError::check(&path, "readlink: embedded null character in path")?;
        let mut seen = HashSet::new();
        let mut current = path.clone();
        while seen.len() < 20
            && let Ok(target) = fs::read_link(os(&current))
        {
            let target = text(&target);
            let target = normal(&if is_absolute(&target) {
                target
            } else {
                join(parent(&current), &target)
            });
            if is_blocked_device(&target) {
                return Ok(true);
            }
            if !seen.insert(target.clone()) {
                break;
            }
            current = target;
        }
        Ok(is_blocked_device(&real(&path)))
    }
}

pub(crate) fn text_of(answer: &Map<String, Value>) -> &str {
    answer
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// `_special_file_kind`
fn special_kind(path: &str) -> Option<&'static str> {
    let kind = fs::metadata(os(path)).ok()?.file_type();
    Some(if kind.is_file() || kind.is_dir() {
        return None;
    } else if kind.is_fifo() {
        "a FIFO (named pipe)"
    } else if kind.is_socket() {
        "a socket"
    } else if kind.is_char_device() {
        "a character device"
    } else if kind.is_block_device() {
        "a block device"
    } else {
        "a special (non-regular) file"
    })
}

/// `_dedup_stub_or_block`: the chat has this content already. Some models ask again and again, so the second time is an
/// error.
fn unchanged(path: &str, count: u32) -> String {
    let path = shown(path);
    if count >= 2 {
        let count = count + 1;
        return blocked(
            &format!(
                "BLOCKED: You have called read_file on this exact region {count} times and the file has NOT changed. STOP \
                 calling read_file for this path — the content from your earlier read_file result in this conversation is \
                 still current. Proceed with your task using the information you already have."
            ),
            [("path", path.into()), ("already_read", count.into())],
        );
    }
    let mut answer = Map::new();
    let mut put = |key: &str, value: Value| answer.insert(key.to_owned(), value);
    put("status", "unchanged".into());
    put("message", UNCHANGED.into());
    put("path", path.into());
    put("dedup", true.into());
    put("content_returned", false.into());
    json(answer)
}

/// `_apply_char_budget`: cuts a content with more than `most_chars` after a whole line, and says where to go on. Gives back
/// the last line that stays, or nothing if the content is short enough.
pub(crate) fn limit_chars(
    answer: &mut Map<String, Value>,
    offset: i64,
    total_lines: i64,
    most_chars: usize,
) -> Option<i64> {
    let content = text_of(answer);
    let end = forward(content, 0, most_chars);
    if end == content.len() {
        return None;
    }
    let first_line = content.split('\n').next().unwrap_or_default();
    // A line that ends exactly at the limit is whole.
    let kept = if content[end..].starts_with('\n') {
        &content[..end]
    } else {
        content[..end]
            .rfind('\n')
            .map_or_else(|| first_chars(first_line, most_chars), |at| &content[..at])
    };
    let is_line_cut = length(first_line) > most_chars;
    let kept = kept.to_owned();
    let count = i64::try_from(kept.split('\n').count()).unwrap_or(i64::MAX);
    let next = offset.saturating_add(count);
    let has_more = next <= total_lines;
    let mut hint = format!(
        "Output truncated at the {}-char read budget after {count} line(s) (showing lines {offset}-{} of {total_lines}).",
        with_commas(most_chars),
        next - 1
    );
    answer.insert("content".to_owned(), kept.into());
    answer.insert("truncated".to_owned(), true.into());
    answer.insert("truncated_by".to_owned(), "bytes".into());
    if has_more {
        hint.extend([" Use offset=", &next.to_string(), " to continue."]);
    }
    if is_line_cut {
        hint.push_str(
            " Note: the first line alone exceeded the budget and was clamped mid-line; its remainder is not retrievable \
             via offset.",
        );
    }
    answer.insert("hint".to_owned(), hint.into());
    if has_more {
        answer.insert("next_offset".to_owned(), next.into());
    }
    if is_line_cut {
        answer.insert("truncated_lines".to_owned(), true.into());
    }
    Some(if has_more { next - 1 } else { total_lines })
}

/// `count_conflict_blocks`: the conflicts of a merge in a content with the numbers of its lines.
fn count_conflicts(content: &str) -> usize {
    let count = |marker: &str| {
        content
            .split('\n')
            .filter(|line| {
                line.split_once('|')
                    .is_some_and(|(_, line)| line.starts_with(marker))
            })
            .count()
    };
    count("<<<<<<< ").min(count(">>>>>>> "))
}
