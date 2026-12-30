//! The patch format V4A: `*** Begin Patch` … `*** End Patch` (`tools/builtin/files/v4a.py`).
//!
//! All operations of a patch are tried on texts first. Only if each one fits, the files change.

use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};

use regex::Regex;
use serde_json::{Map, Value};

use crate::{
    difflib, fuzzy,
    fuzzy::{Endings, NotReplaced, Strategy},
    line_endings,
    python::{backward, forward, lines_with_ends, repr, shown, strip},
    regex,
    results::{FailureKind, PatchResult, WriteRecord},
    task::Task,
};

/// The answer for a call that is no edit of one of the two kinds.
pub(crate) const SHAPE_ERROR: &str = "patch takes one of two shapes: path + old_string + new_string (find-and-replace), or \
    patch alone (a V4A '*** Begin Patch' ... '*** End Patch' body). Send one and leave the other's fields out.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineKind {
    Context,
    Removed,
    Added,
}

#[derive(Debug, Default)]
pub(crate) struct Hunk {
    hint: Option<String>,
    lines: Vec<(LineKind, String)>,
}

#[derive(Debug)]
pub(crate) enum Operation {
    Update { path: String, hunks: Vec<Hunk> },
    Add { path: String, lines: Vec<String> },
    Delete { path: String },
    Move { from: String, to: String },
}

impl Operation {
    /// The path of the operation, for a move the old one.
    pub(crate) fn path(&self) -> &str {
        match self {
            Self::Update { path, .. } | Self::Add { path, .. } | Self::Delete { path } => path,
            Self::Move { from, .. } => from,
        }
    }

    fn verb(&self) -> &'static str {
        match self {
            Self::Update { .. } => "update",
            Self::Add { .. } => "add",
            Self::Delete { .. } => "delete",
            Self::Move { .. } => "move",
        }
    }
}

impl Hunk {
    /// The lines that have to be in the file, and the lines that take their place.
    fn split(&self) -> (Vec<&str>, Vec<&str>) {
        let without = |kind| {
            let lines = self.lines.iter().filter(move |line| line.0 != kind);
            lines.map(|line| line.1.as_str()).collect()
        };
        (without(LineKind::Added), without(LineKind::Removed))
    }

    /// For each new line, the old line that it keeps. So the ending of the right one of two equal lines stays.
    fn kept_lines(&self) -> Vec<Option<usize>> {
        let mut kept = Vec::new();
        let mut old = 0;
        for (kind, _) in &self.lines {
            if *kind != LineKind::Removed {
                kept.push((*kind == LineKind::Context).then_some(old));
            }
            old += usize::from(*kind != LineKind::Added);
        }
        kept
    }
}

/// `parse_v4a_patch`. A marker has to be the whole line, so that a line such as `+*** End Patch` is content.
///
/// `place` gives the path on the disk for a path of the patch. It gets true for a delete and a move, which are for a link
/// and not for its file.
///
/// # Errors
///
/// The text about the operations that are not complete.
pub(crate) fn parse(
    text: &str,
    place: impl Fn(&str, bool) -> Result<String, String>,
) -> Result<Vec<Operation>, String> {
    static BEGIN: LazyLock<Regex> = LazyLock::new(|| regex(r"^\*\*\*\s*Begin\s+Patch\s*$"));
    static END: LazyLock<Regex> = LazyLock::new(|| regex(r"^\*\*\*\s*End\s+Patch\s*$"));
    static FILE: LazyLock<Regex> =
        LazyLock::new(|| regex(r"^\*\*\*\s*(Update|Add|Delete)\s+File:\s*(.+)"));
    static MOVE: LazyLock<Regex> =
        LazyLock::new(|| regex(r"^\*\*\*\s*Move\s+File:\s*(.+?)\s*->\s*(.+)"));
    static HINT: LazyLock<Regex> = LazyLock::new(|| regex(r"^@@\s*(.+?)\s*@@"));

    let lines: Vec<_> = text
        .split('\n')
        .map(|line| line.strip_suffix('\r').unwrap_or(line))
        .collect();
    let end = lines
        .iter()
        .position(|line| END.is_match(line))
        .unwrap_or(lines.len());
    let start = lines[..end]
        .iter()
        .rposition(|line| BEGIN.is_match(line))
        .map_or(0, |at| at + 1);

    let resolve = |raw: &str, is_entry: bool| -> Result<String, String> {
        let stripped = strip(raw);
        if stripped.is_empty() {
            Ok(String::new())
        } else {
            place(stripped, is_entry)
        }
    };

    let mut operations: Vec<Operation> = Vec::new();
    // After a delete or a move, the lines up to the next operation belong to nothing.
    for line in &lines[start..end] {
        if let Some(found) = MOVE.captures(line) {
            operations.push(Operation::Move {
                from: resolve(&found[1], true)?,
                to: resolve(&found[2], true)?,
            });
        } else if let Some(found) = FILE.captures(line) {
            let kind = &found[1];
            let path = resolve(&found[2], kind == "Delete")?;
            operations.push(match kind {
                "Update" => Operation::Update {
                    path,
                    hunks: Vec::new(),
                },
                "Add" => Operation::Add {
                    path,
                    lines: Vec::new(),
                },
                _ => Operation::Delete { path },
            });
        } else if let Some(Operation::Update { hunks, .. }) = operations.last_mut() {
            if line.starts_with("@@") {
                let hint = HINT.captures(line).map(|found| found[1].to_owned());
                hunks.push(Hunk {
                    hint,
                    lines: Vec::new(),
                });
            } else if let Some(line) = hunk_line(line) {
                if hunks.is_empty() {
                    hunks.push(Hunk::default());
                }
                hunks
                    .last_mut()
                    .into_iter()
                    .for_each(|hunk| hunk.lines.push(line.clone()));
            }
        } else if let Some(Operation::Add { lines, .. }) = operations.last_mut()
            && let Some((LineKind::Added, line)) = hunk_line(line)
        {
            lines.push(line);
        }
    }

    let mut errors = Vec::new();
    for operation in &mut operations {
        if operation.path().is_empty() {
            errors.push("Operation with empty file path".to_owned());
        }
        match operation {
            Operation::Update { path, hunks } => {
                hunks.retain(|hunk| !hunk.lines.is_empty());
                if hunks.is_empty() {
                    errors.push(format!("UPDATE {}: no hunks found", repr(path)));
                }
            }
            Operation::Move { from, to } if to.is_empty() => errors.push(format!(
                "MOVE {}: missing destination path (expected 'src -> dst')",
                repr(from)
            )),
            _ => {}
        }
    }
    if errors.is_empty() {
        Ok(operations)
    } else {
        Err(format!("Parse error: {}", errors.join("; ")))
    }
}

fn hunk_line(line: &str) -> Option<(LineKind, String)> {
    let kind = match line.bytes().next()? {
        b'+' => LineKind::Added,
        b'-' => LineKind::Removed,
        b' ' => LineKind::Context,
        // `\ No newline at end of file`
        b'\\' => return None,
        _ => return Some((LineKind::Context, line.to_owned())),
    };
    Some((kind, line[1..].to_owned()))
}

/// How often `hint` is in the text. Places that overlap count too.
fn occurrences(text: &str, hint: &str) -> usize {
    text.char_indices()
        .filter(|(at, _)| text[*at..].starts_with(hint))
        .count()
}

/// `_overlay_key`: one key for `x`, `./x` and `<cwd>/x`. A `..` stays, because it can go through a symlink.
fn overlay_key(path: &str, ops: &Task<'_>) -> String {
    let full = ops.absolute(&ops.expand(strip(path)));
    let is_directory = matches!(full.rsplit('/').next(), Some("" | "."));
    let mut key = String::new();
    for segment in full
        .split('/')
        .filter(|segment| !matches!(*segment, "" | "."))
    {
        key.push('/');
        key.push_str(segment);
    }
    if is_directory && !key.is_empty() {
        key.push('/');
    }
    key
}

/// The files as they are after the operations that were tried.
struct Overlay<'o> {
    ops: &'o Task<'o>,
    pending: HashMap<String, String>,
    removed: HashSet<String>,
}

impl Overlay<'_> {
    fn read(&self, path: &str) -> Result<String, (String, FailureKind)> {
        let key = overlay_key(path, self.ops);
        if let Some(content) = self.pending.get(&key) {
            return Ok(content.clone());
        }
        if self.removed.contains(&key) {
            return Err(("file not found".to_owned(), FailureKind::Missing));
        }
        let file = self.ops.read_raw(path);
        file.map(|file| file.content)
            .map_err(|failure| (failure.message, failure.kind))
    }

    /// Nothing if the path is free. A read that failed for another reason does not say that it is.
    fn taken(&self, path: &str) -> Option<Taken> {
        match self.read(path) {
            Ok(_) => Some(Taken::Exists),
            Err((_, FailureKind::Missing)) => None,
            Err((error, _)) => Some(Taken::Unclear(format!(
                "could not confirm the path is free — {error}"
            ))),
        }
    }

    fn put(&mut self, path: &str, content: String) {
        let key = overlay_key(path, self.ops);
        self.removed.remove(&key);
        self.pending.insert(key, content);
    }

    fn remove(&mut self, path: &str) {
        let key = overlay_key(path, self.ops);
        self.pending.remove(&key);
        self.removed.insert(key);
    }
}

enum Taken {
    Exists,
    Unclear(String),
}

/// `_validate_operations`: tries each operation without a change on the disk. Empty if all of them fit.
fn validate(operations: &[Operation], ops: &Task<'_>) -> Result<Vec<String>, String> {
    let mut errors = Vec::new();
    let mut has_change = false;
    let mut overlay = Overlay {
        ops,
        pending: HashMap::new(),
        removed: HashSet::new(),
    };
    for operation in operations {
        if let Operation::Update { path, hunks } = operation {
            has_change |= validate_update(path, hunks, &mut overlay, &mut errors)?;
            continue;
        }
        has_change = true;
        let refusal = match operation {
            Operation::Delete { path } => ops.entry_write_denied(path, "Delete"),
            Operation::Move { from, to } => ops
                .entry_write_denied(from, "Move")
                .or_else(|| ops.entry_write_denied(to, "Move")),
            _ => None,
        };
        if let Some(refusal) = refusal {
            errors.push(refusal);
            continue;
        }
        match operation {
            // A file that is too large to read is there, and a delete needs no content.
            Operation::Delete { path } => match overlay.read(path) {
                Ok(_) | Err((_, FailureKind::TooLarge)) => overlay.remove(path),
                Err(_) => errors.push(format!("{path}: file not found for deletion")),
            },
            Operation::Move { from, to } => {
                let source = overlay.read(from);
                if source.is_err() {
                    errors.push(format!("{from}: source file not found for move"));
                }
                match (overlay.taken(to), source) {
                    (Some(Taken::Exists), _) => {
                        errors.push(format!(
                            "{to}: destination already exists — move would overwrite"
                        ));
                    }
                    (Some(Taken::Unclear(error)), _) => errors.push(format!("{to}: {error}")),
                    (None, Ok(content)) => {
                        overlay.put(to, content);
                        overlay.remove(from);
                    }
                    (None, Err(_)) => {}
                }
            }
            // To add a file that is there would replace it with the few lines of the patch.
            Operation::Add { path, lines } => match overlay.taken(path) {
                Some(Taken::Exists) => {
                    errors.push(format!(
                        "{path}: file already exists — use Update File, not Add File"
                    ));
                }
                Some(Taken::Unclear(error)) => errors.push(format!("{path}: {error}")),
                None => overlay.put(path, lines.join("\n")),
            },
            Operation::Update { .. } => {}
        }
    }
    if errors.is_empty() && !has_change {
        errors.push("Patch contains no changes (only context lines were provided)".to_owned());
    }
    Ok(errors)
}

/// Gives back whether the hunks have a change, or an error that Python raises.
fn validate_update(
    path: &str,
    hunks: &[Hunk],
    overlay: &mut Overlay<'_>,
    errors: &mut Vec<String>,
) -> Result<bool, String> {
    let mut content = match overlay.read(path) {
        Ok(content) => content,
        Err((error, _)) => {
            errors.push(format!("{path}: {error}"));
            return Ok(false);
        }
    };
    let mut has_change = false;
    for (at, hunk) in hunks.iter().enumerate() {
        let (search, replace) = hunk.split();
        if search == replace {
            has_change |= hunk.lines.iter().any(|line| line.0 != LineKind::Context);
            continue;
        }
        has_change = true;
        if search.is_empty() {
            if let Some(hint) = &hunk.hint {
                match occurrences(&content, hint) {
                    0 => errors.push(format!("{path}: addition-only hunk context hint '{hint}' not found")),
                    1 => {}
                    count => errors.push(format!(
                        "{path}: addition-only hunk context hint '{hint}' is ambiguous ({count} occurrences)"
                    )),
                }
            }
            continue;
        }
        let (search, replace) = (search.join("\n"), replace.join("\n"));
        let kept = hunk.kept_lines();
        let endings = Endings::KeepLines(&kept);
        match fuzzy::find_and_replace(&content, &search, &replace, false, endings, &mut Vec::new())
        {
            Ok(replaced) => content = replaced.content,
            Err(NotReplaced::Raised(error)) => return Err(error),
            Err(_) if fuzzy::is_already_applied(&content, &search, &replace) => {}
            Err(NotReplaced::Because(error)) => {
                let label = hunk
                    .hint
                    .as_ref()
                    .map_or("(no hint)".to_owned(), |hint| format!("'{hint}'"));
                errors.push(format!(
                    "{path}: hunk {} {label} not found — {error}{}",
                    at + 1,
                    fuzzy::no_match_hint(&error, &search, &content)
                ));
            }
        }
    }
    overlay.put(path, content);
    Ok(has_change)
}

/// What one operation did.
struct Applied {
    diff: String,
    lint: Map<String, Value>,
    write: Option<WriteRecord>,
    notes: Vec<String>,
}

impl Applied {
    fn without_write(diff: String) -> Self {
        Self {
            diff,
            lint: Map::new(),
            write: None,
            notes: Vec::new(),
        }
    }
}

/// `apply_v4a_operations`
///
/// # Errors
///
/// An error that Python raises.
pub(crate) fn apply(operations: &[Operation], ops: &Task<'_>) -> Result<PatchResult, String> {
    let bullets = |errors: &[String]| {
        let rows: Vec<_> = errors.iter().map(|error| format!("  • {error}")).collect();
        rows.join("\n")
    };
    let mut errors = validate(operations, ops)?;
    if !errors.is_empty() {
        return Ok(PatchResult::failed(format!(
            "Patch validation failed (no files were modified):\n{}",
            bullets(&errors)
        )));
    }
    let mut result = PatchResult::default();
    let mut diffs = Vec::new();
    let mut notes: Vec<String> = Vec::new();
    for operation in operations {
        let path = operation.path();
        let applied = match operation {
            Operation::Add { path, lines } => apply_add(path, lines, ops),
            Operation::Delete { path } => apply_delete(path, ops),
            Operation::Move { from, to } => apply_move(from, to, ops),
            Operation::Update { path, hunks } => apply_update(path, hunks, ops),
        };
        let applied = match applied {
            Ok(applied) => applied,
            Err(error) => {
                errors.push(format!("Failed to {} {path}: {error}", operation.verb()));
                continue;
            }
        };
        match operation {
            Operation::Add { .. } => result.files_created.push(path.to_owned()),
            Operation::Delete { .. } => result.files_deleted.push(path.to_owned()),
            Operation::Move { from, to } => result.files_modified.push(format!("{from} -> {to}")),
            Operation::Update { .. } => result.files_modified.push(path.to_owned()),
        }
        diffs.push(applied.diff);
        result.writes.extend(applied.write);
        for note in applied.notes {
            if !notes.contains(&note) {
                notes.push(note);
            }
        }
        if !applied.lint.is_empty() {
            result.lint.insert(shown(path), applied.lint.into());
        }
    }
    result.success = errors.is_empty();
    if !errors.is_empty() {
        result.error = Some(format!(
            "Apply phase failed (state may be inconsistent — run `git diff` to assess):\n{}",
            bullets(&errors)
        ));
    }
    result.diff = diffs.join("\n");
    result.note = (!notes.is_empty()).then(|| notes.join("\n"));
    Ok(result)
}

/// The path was free when the patch was tried, so a file that is there now came from somebody else.
fn apply_add(path: &str, lines: &[String], ops: &Task<'_>) -> Result<Applied, String> {
    match ops.read_raw(path) {
        Ok(_) => {
            return Err(format!(
                "{path}: file already exists — use Update File, not Add File"
            ));
        }
        Err(failure) if failure.kind != FailureKind::Missing => {
            return Err(format!(
                "{path}: could not confirm the path is free — {}",
                failure.message
            ));
        }
        Err(_) => {}
    }
    let written = ops.write_file(path, &lines.join("\n"), None)?;
    let rows: Vec<_> = lines.iter().map(|line| format!("+{line}")).collect();
    Ok(Applied {
        diff: format!("--- /dev/null\n+++ b/{path}\n{}", rows.join("\n")),
        lint: written.lint,
        write: Some(WriteRecord {
            path: path.to_owned(),
            read_sha256: Some(String::new()),
            written_sha256: written.sha256,
        }),
        notes: Vec::new(),
    })
}

fn apply_delete(path: &str, ops: &Task<'_>) -> Result<Applied, String> {
    let content = match ops.read_raw(path) {
        Ok(file) => file.content,
        Err(failure) if failure.kind == FailureKind::TooLarge => String::new(),
        Err(_) => return Err(format!("Cannot delete {path}: file not found")),
    };
    ops.delete_file(path)?;
    let lines: Vec<_> = lines_with_ends(&content).collect();
    let diff = difflib::unified_diff(&lines, &[], &format!("a/{path}"), "/dev/null");
    Ok(Applied::without_write(if diff.is_empty() {
        format!("# Deleted: {path}")
    } else {
        diff
    }))
}

/// Looks at the destination again: the operations before this one changed files, and a move replaces what is there.
fn apply_move(from: &str, to: &str, ops: &Task<'_>) -> Result<Applied, String> {
    match ops.read_raw(to) {
        Ok(_) => {
            return Err(format!(
                "{to}: destination already exists — move would overwrite"
            ));
        }
        Err(failure) if failure.kind != FailureKind::Missing => {
            return Err(format!(
                "{to}: could not confirm the destination is free — {}",
                failure.message
            ));
        }
        Err(_) => {}
    }
    ops.move_file(from, to)?;
    Ok(Applied::without_write(format!("# Moved: {from} -> {to}")))
}

/// `_insert_addition_only`: the new lines go after the line of the hint, or to the end of the file.
fn insert_lines(content: &str, hint: Option<&str>, lines: &[&str]) -> Result<String, String> {
    if let Some(hint) = hint {
        let count = occurrences(content, hint);
        if count > 1 {
            return Err(format!(
                "Addition-only hunk: context hint '{hint}' is ambiguous ({count} occurrences) — provide a more \
                 unique hint"
            ));
        }
        if let Some(at) = content.find(hint) {
            let ending = line_endings::of_line_at(content, at).unwrap_or("\n");
            return Ok(match content[at..].find('\n') {
                None => format!("{content}{ending}{}", lines.join(ending)),
                Some(line_feed) => {
                    let (before, after) = content.split_at(at + line_feed + 1);
                    format!("{before}{}{ending}{after}", lines.join(ending))
                }
            });
        }
    }
    let ending = line_endings::of_line_at(content, content.len()).unwrap_or("\n");
    let separator = if content.is_empty() || content.ends_with('\n') {
        ""
    } else {
        ending
    };
    Ok(format!(
        "{content}{separator}{}{ending}",
        lines.join(ending)
    ))
}

fn apply_update(path: &str, hunks: &[Hunk], ops: &Task<'_>) -> Result<Applied, String> {
    let file = ops
        .read_raw(path)
        .map_err(|failure| format!("Cannot read file: {}", failure.message))?;
    let mut content = file.content.clone();
    let mut notes = Vec::new();
    let mut strategies = Vec::new();
    for hunk in hunks {
        let (search, replace) = hunk.split();
        if search.is_empty() {
            content = insert_lines(&content, hunk.hint.as_deref(), &replace)?;
        } else if search != replace {
            let (changed, strategy) = apply_hunk(&content, hunk, &search, &replace, &mut notes)?;
            content = changed;
            strategies.extend(strategy);
        }
    }
    let written = ops.write_file(path, &content, Some(&file.content))?;
    let (old, new): (Vec<_>, Vec<_>) = (
        lines_with_ends(&file.content).collect(),
        lines_with_ends(&content).collect(),
    );
    notes.extend(fuzzy::boundary_note(
        &strategies,
        "the hunk's",
        &format!(" in {path}"),
    ));
    Ok(Applied {
        diff: difflib::unified_diff(&old, &new, &format!("a/{path}"), &format!("b/{path}")),
        lint: written.lint,
        write: Some(WriteRecord {
            path: path.to_owned(),
            read_sha256: file.sha256,
            written_sha256: written.sha256,
        }),
        notes,
    })
}

/// Applies one hunk to the whole file, or else near its hint. No strategy for a hunk that is in the file already.
fn apply_hunk(
    content: &str,
    hunk: &Hunk,
    search: &[&str],
    replace: &[&str],
    notes: &mut Vec<String>,
) -> Result<(String, Option<Strategy>), String> {
    let (search, replace) = (search.join("\n"), replace.join("\n"));
    let kept = hunk.kept_lines();
    let mut edit = |text: &str| {
        fuzzy::find_and_replace(
            text,
            &search,
            &replace,
            false,
            Endings::KeepLines(&kept),
            notes,
        )
    };
    let mut error = match edit(content) {
        Ok(replaced) => return Ok((replaced.content, Some(replaced.strategy))),
        Err(error) => error,
    };
    if let Some(at) = hunk
        .hint
        .as_ref()
        .and_then(|hint| content.find(hint.as_str()))
    {
        let (start, end) = (backward(content, at, 500), forward(content, at, 2000));
        match edit(&content[start..end]) {
            Ok(replaced) => {
                let changed = format!(
                    "{}{}{}",
                    &content[..start],
                    replaced.content,
                    &content[end..]
                );
                return Ok((changed, Some(replaced.strategy)));
            }
            Err(near) => error = near,
        }
    }
    if fuzzy::is_already_applied(content, &search, &replace) {
        return Ok((content.to_owned(), None));
    }
    // An error that Python raises has ended the patch before, in `validate`.
    let (NotReplaced::Because(error) | NotReplaced::Raised(error)) = error;
    let hint = fuzzy::no_match_hint(&error, &search, content);
    Err(format!("Could not apply hunk: {error}{hint}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mimics `patch_tool.rs`: only non-empty paths collected by `Paths::add_headers` are known.
    fn checked_place<'a>(
        known: &'a [&'a str],
    ) -> impl Fn(&str, bool) -> Result<String, String> + 'a {
        move |path, _is_entry| {
            if known.contains(&path) {
                Ok(path.to_owned())
            } else {
                Err(format!("unchecked patch path: {}", repr(path)))
            }
        }
    }

    #[test]
    fn empty_update_path_returns_hermes_parse_error() {
        let patch = "*** Begin Patch\n*** Update File: \n@@\n-a\n+b\n*** End Patch\n";
        let err = parse(patch, checked_place(&[])).expect_err("empty path must fail");
        assert_eq!(err, "Parse error: Operation with empty file path");
    }

    #[test]
    fn empty_move_destination_returns_hermes_parse_error() {
        let patch = "*** Begin Patch\n*** Move File: a -> \n*** End Patch\n";
        let err = parse(patch, checked_place(&["a"])).expect_err("empty destination must fail");
        assert_eq!(
            err,
            "Parse error: MOVE 'a': missing destination path (expected 'src -> dst')"
        );
    }

    #[test]
    fn non_empty_unchecked_path_is_still_refused() {
        let patch = "*** Begin Patch\n*** Update File: hidden.txt\n@@\n-a\n+b\n*** End Patch\n";
        let err = parse(patch, checked_place(&[])).expect_err("unchecked path must fail");
        assert_eq!(err, "unchecked patch path: 'hidden.txt'");
    }
}
