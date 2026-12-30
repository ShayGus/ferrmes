//! `read_file` of a folder: its entries as `ls -la` shows them (`directory_listing` in `tools/builtin/files/models.py`).

use std::{
    fs::{self, FileType, Metadata},
    io,
    os::unix::fs::MetadataExt,
    path::Path,
};

use chrono::{DateTime, Local};
use serde_json::{Map, Value};

use crate::{
    posix::{os, text},
    python::{is_printable, length, os_error, repr, shown},
};

const MOST_ENTRIES: usize = 500;

/// One line for each entry: first the folders, then the rest, both in the order of their names.
///
/// # Errors
///
/// The text of the error of Python for a folder that cannot be read.
pub(crate) fn of_folder(path: &str, most_chars: usize) -> Result<Map<String, Value>, String> {
    let error = |source: io::Error| os_error(&source, path);
    let mut entries: Vec<(bool, String, String)> = Vec::new();
    for entry in fs::read_dir(os(path)).map_err(error)? {
        let entry = entry.map_err(error)?;
        let found = match entry.metadata() {
            // It went away at this moment.
            Err(source) if source.kind() == io::ErrorKind::NotFound => continue,
            found => found.map_err(|source| os_error(&source, &text(&entry.path())))?,
        };
        let name = text(Path::new(&entry.file_name()));
        let row = row(&name, &found, found.file_type(), &entry.path())?;
        entries.push((!found.is_dir(), name, row));
    }
    entries.sort_unstable();

    let folders = entries.iter().filter(|(is_other, ..)| !is_other).count();
    let mut content = format!(
        "{path}: {} entries ({folders} dirs, {} other). size  mtime  name",
        entries.len(),
        entries.len() - folders
    );
    let mut used = length(&content);
    let mut count = 0;
    for (.., row) in entries.iter().take(MOST_ENTRIES) {
        used += 1 + length(row);
        if used > most_chars {
            break;
        }
        content.push('\n');
        content.push_str(row);
        count += 1;
    }

    let mut answer = Map::new();
    let mut put = |key: &str, value: Value| answer.insert(key.to_owned(), value);
    put("path", shown(path).into());
    put("is_directory", true.into());
    put("total_entries", entries.len().into());
    put("content", shown(&content).into());
    if entries.len() > count {
        put("truncated", true.into());
        put("hint", format!(
            "Showing {count} of {} entries. Use search_files with target='files' and a glob to narrow it.",
            entries.len()
        ).into());
    }
    Ok(answer)
}

fn row(name: &str, found: &Metadata, kind: FileType, path: &Path) -> Result<String, String> {
    let mut name = name.to_owned();
    if kind.is_dir() {
        name.push('/');
    } else if kind.is_symlink() {
        let target = fs::read_link(path).map_err(|source| os_error(&source, &text(path)))?;
        name = format!("{name} -> {}", text(&target));
    }
    // A name can have a line feed, and an entry has one line.
    if !is_printable(&name) {
        name = repr(&name);
    }
    let modified = DateTime::from_timestamp(found.mtime(), 0)
        .unwrap_or_default()
        .with_timezone(&Local);
    Ok(format!(
        "{:>10}  {}  {name}",
        found.size(),
        modified.format("%Y-%m-%d %H:%M")
    ))
}
