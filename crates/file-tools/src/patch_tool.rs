//! `patch` (`patch_tool` in `tools/builtin/files/tool.py`).

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use ferrmes_tools::{ToolError, batch::PatchShape, batch::patch_shape};
use regex::Regex;
use serde_json::{Map, Value};

use crate::{
    answer::{error, json},
    arguments::Arguments,
    fuzzy::no_text::Argument,
    python::{is_true, no_container, no_path, repr, shown, strip},
    regex,
    results::{PatchResult, WriteRecord},
    task::Task,
    v4a,
    version::Version,
    write_tool::answer_to,
};

/// The paths of a call, as the model wrote them.
#[derive(Debug, Default)]
struct Paths {
    all: Vec<String>,
    /// The files that get a new text.
    written: Vec<String>,
    /// The entries that a delete or a move changes.
    entries: Vec<String>,
}

enum Edit {
    Replace {
        path: String,
        old: Option<Argument>,
        new: Option<Argument>,
        everywhere: bool,
    },
    V4a(String),
}

/// # Errors
///
/// The error of Python for a path that no file can have, or for one that is no text.
pub(crate) fn patch(task: &Task<'_>, arguments: &Arguments) -> Result<String, ToolError> {
    let text = |name: &str| arguments.text(name).map(str::to_owned);
    let argument = |name: &str| match arguments.get(name)? {
        Value::Null => None,
        Value::String(text) => Some(Argument::Text(text.clone())),
        other => Some(Argument::Other(other.clone())),
    };
    let path = text("path").filter(|path| !path.is_empty());
    let mut paths = Paths::default();
    paths.all.extend(path.clone());
    paths.written.extend(path.clone());
    let edit = match patch_shape(arguments.as_map()) {
        None => return Ok(error(v4a::SHAPE_ERROR)),
        Some(PatchShape::Replace) => Edit::Replace {
            path: path.unwrap_or_default(),
            old: argument("old_string"),
            new: argument("new_string"),
            everywhere: arguments.get("replace_all").is_some_and(is_true),
        },
        Some(PatchShape::V4a) => {
            let body = text("patch").unwrap_or_default();
            if let Err(refusal) = paths.add_headers(&body) {
                return Ok(error(&refusal));
            }
            Edit::V4a(body)
        }
    };
    if let Some(path) = arguments
        .get("path")
        .filter(|path| !path.is_string() && is_true(path))
    {
        let message = match path {
            Value::Array(_) | Value::Object(_) => no_path(path),
            _ => no_container(path),
        };
        return Err(ToolError::execution("TypeError", message));
    }
    let all: Vec<_> = paths.all.iter().map(String::as_str).collect();
    let written: Vec<_> = paths.written.iter().map(String::as_str).collect();
    let any_home = arguments.get("cross_profile").is_some_and(is_true);
    if let Err(refusal) = task.check_patch(&all, &written, any_home) {
        return answer_to(refusal);
    }
    Ok(task
        .edit(&paths, &edit)
        .map_or_else(|message| error(&message), json))
}

impl Paths {
    /// `_collect_v4a_header_paths`. A header is part of a text that the model may have copied from somewhere, so it must not
    /// leave the folder through `..`. Scan line by line so an empty header line cannot swallow the next line's path.
    fn add_headers(&mut self, body: &str) -> Result<(), String> {
        static FILE: LazyLock<Regex> =
            LazyLock::new(|| regex(r"^\*\*\*\s*(Update|Add|Delete)\s+File:\s*(.+)$"));
        static MOVE: LazyLock<Regex> =
            LazyLock::new(|| regex(r"^\*\*\*\s*Move\s+File:\s*(.+?)\s*->\s*(.+)$"));
        let mut files = Vec::new();
        let mut moves = Vec::new();
        for raw_line in body.split('\n') {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            if let Some(found) = MOVE.captures(line) {
                let [from, to] = found.extract().1;
                moves.push((from, false));
                moves.push((to, false));
            } else if let Some(found) = FILE.captures(line) {
                let [kind, path] = found.extract().1;
                files.push((path, kind != "Delete"));
            }
        }
        // Keep Hermes's order: Update/Add/Delete headers first, then Move headers.
        for (path, gets_text) in files.into_iter().chain(moves) {
            let path = strip(path);
            if path.is_empty() {
                continue;
            }
            if path.split('/').any(|part| part == "..") {
                return Err(format!(
                    "V4A patch header contains '..' traversal: {}. Use the agent's cwd-relative path (no '..') or an \
                     absolute path in '*** Update File:' / '*** Add File:' / '*** Delete File:' / '*** Move File:' \
                     headers.",
                    repr(path)
                ));
            }
            self.all.push(path.to_owned());
            if gets_text {
                &mut self.written
            } else {
                &mut self.entries
            }
            .push(path.to_owned());
        }
        Ok(())
    }
}

impl Task<'_> {
    /// # Errors
    ///
    /// The text of the error for an argument that is missing or of another type.
    fn edit(&self, paths: &Paths, edit: &Edit) -> Result<Map<String, Value>, String> {
        let resolved: HashMap<&str, String> = paths
            .all
            .iter()
            .map(|path| (path.as_str(), self.resolve(path)))
            .collect();
        let entries: HashMap<&str, String> = paths
            .entries
            .iter()
            .map(|path| (path.as_str(), self.resolve_entry(path)))
            .collect();
        let _locks = self
            .state
            .lock(resolved.values().chain(entries.values()).cloned());
        self.open_shell()?;

        let current: HashMap<&String, Version> = resolved
            .values()
            .filter_map(|path| Some((path, Version::read(path)?)))
            .collect();
        let warnings: Vec<String> = paths
            .all
            .iter()
            .filter_map(|path| {
                let resolved = resolved.get(path.as_str())?;
                self.edit_warning(path, resolved, current.get(resolved))
            })
            .collect();
        // The hash of each file whose whole text the task knows.
        let known: HashMap<String, String> = self.state.ledger(|ledger| {
            current
                .iter()
                .filter(|(path, version)| ledger.has_complete_view(&self.id, path, Some(version)))
                .map(|(path, version)| ((*path).clone(), version.sha256_hex()))
                .collect()
        });

        let result = match edit {
            Edit::Replace { path, .. } if path.is_empty() => return Err("path required".to_owned()),
            Edit::Replace {
                path,
                old: Some(old),
                new: Some(new),
                everywhere,
            } => self.replace(
                resolved.get(path.as_str()).unwrap_or(path),
                old,
                new,
                *everywhere,
            )?,
            Edit::Replace { .. } => return Err("old_string and new_string required".to_owned()),
            Edit::V4a(body) => {
                let place = |path: &str, is_entry| {
                    let known = if is_entry {
                        entries.get(path)
                    } else {
                        resolved.get(path)
                    };
                    known
                        .cloned()
                        .ok_or_else(|| format!("unchecked patch path: {}", repr(path)))
                };
                match v4a::parse(body, place) {
                    Ok(operations) => v4a::apply(&operations, self)?,
                    Err(error) => PatchResult::failed(format!("Failed to parse patch: {error}")),
                }
            }
        };

        let writes = result.writes.clone();
        let failure = result.error.clone();
        let mut answer = result.into_map();
        let mut put = |key: &str, value: Value| answer.insert(key.to_owned(), value);
        if !warnings.is_empty() {
            put("_warning", shown(&warnings.join(" | ")).into());
        }
        let Some(failure) = failure else {
            let changed: Vec<String> = paths
                .all
                .iter()
                .filter_map(|path| {
                    entries
                        .get(path.as_str())
                        .or_else(|| resolved.get(path.as_str()))
                })
                .map(|path| shown(path))
                .collect();
            let only = match changed.as_slice() {
                [path] => Some(path.clone()),
                _ => None,
            };
            put("files_modified", changed.into());
            if let Some(path) = only {
                put("resolved_path", path.into());
            }
            self.record_edit(resolved.values(), &writes, known);
            return Ok(answer);
        };
        if let Some(advice) = self.advice(edit, &resolved, &failure) {
            put("_hint", shown(&advice).into());
        }
        Ok(answer)
    }

    /// What the model can do about a text that is not in the file.
    fn advice(
        &self,
        edit: &Edit,
        resolved: &HashMap<&str, String>,
        failure: &str,
    ) -> Option<String> {
        if !failure.contains("Could not find") {
            return None;
        }
        if let Edit::Replace { path, .. } = edit {
            let resolved = resolved.get(path.as_str()).unwrap_or(path);
            let count = self.state.count_failed_patch(&self.id, resolved);
            if count >= 3 {
                return Some(format!(
                    "This is failure #{count} patching {}. Stop retrying with variations of the same old_string. Either: \
                     (1) re-read the file fresh to verify current content, (2) use a longer / more unique old_string with \
                     surrounding context lines, or (3) re-read the file in full, then use write_file to replace it if \
                     the targeted region is hard to anchor.",
                    repr(path)
                ));
            }
        }
        // The error shows a similar place already.
        (!failure.contains("Did you mean one of these sections?")).then(|| {
            "old_string not found. Use read_file to verify the current content, or search_files to locate the text."
                .to_owned()
        })
    }

    /// `_record_patch_ledger_writes` and `_note_edited`. The task knows the new text only if it knew the text that the edit
    /// read.
    fn record_edit<'p>(
        &self,
        resolved: impl Iterator<Item = &'p String> + Clone,
        writes: &[WriteRecord],
        mut known: HashMap<String, String>,
    ) {
        let mut written: HashMap<&str, &str> = HashMap::new();
        for write in writes {
            let is_known = write
                .read_sha256
                .as_ref()
                .is_some_and(|read| read.is_empty() || known.get(&write.path) == Some(read));
            if is_known {
                known.insert(write.path.clone(), write.written_sha256.clone());
            } else {
                known.remove(&write.path);
            }
            written.insert(&write.path, &write.written_sha256);
        }
        let paths: HashSet<&String> = resolved.collect();
        for path in &paths {
            self.state.forget_reads_of(path, &self.id);
            if let Some(sha256) = written.get(path.as_str()) {
                self.record_write(path, Some(sha256), known.contains_key(*path));
            } else if let Some(version) = Version::read(path) {
                // The edit was in the file before.
                self.state
                    .ledger(|ledger| ledger.wrote(&self.id, path, version));
            }
        }
        let paths: Vec<String> = paths.into_iter().cloned().collect();
        self.state.forget_failed_patches(&self.id, &paths);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_header_line_cannot_hide_second_header_path() {
        let mut paths = Paths::default();
        let body = "*** Begin Patch\n*** Update File:\n*** Update File: ~/.bashrc\n@@\n-old\n+new\n*** End Patch\n";
        paths.add_headers(body).expect("headers parsed");
        assert!(
            paths.all.iter().any(|p| p == "~/.bashrc"),
            "expected ~/.bashrc to be collected for permission checking, got {:?}",
            paths.all
        );
    }

    #[test]
    fn empty_header_line_cannot_hide_dotdot_traversal() {
        let mut paths = Paths::default();
        let body = "*** Begin Patch\n*** Update File:\n*** Update File: ../secret.txt\n@@\n-a\n+b\n*** End Patch\n";
        let err = paths
            .add_headers(body)
            .expect_err(".. traversal hidden after empty header must be rejected");
        assert!(err.contains(".."), "unexpected error: {err}");
    }
}
