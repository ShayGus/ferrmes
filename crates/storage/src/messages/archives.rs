//! The messages that name a file with the whole text of a long output.

use std::sync::LazyLock;

use regex::Regex;
use rusqlite::types::ValueRef;

use crate::{Reader, StoreError};

/// Whether a message can name such a file. Hermes: `SPILLOVER_SQL_FILTER`.
pub(crate) const NAMES_AN_ARCHIVE: &str =
    "instr(content, 'spillover') > 0 OR instr(api_content, 'spillover') > 0
     OR instr(content, 'cache/pruned/') > 0 OR instr(api_content, 'cache/pruned/') > 0";

/// Each archive that a text names, as `cache/spillover/<name>` or `cache/pruned/<name>`.
///
/// Hermes: `archive_refs_in_text` in `session_rules/media.py` (MIT, see `test-kit/HERMES-LICENSE`).
pub fn archives_in(text: &str) -> impl Iterator<Item = String> {
    static NAMES: LazyLock<[(&str, Option<Regex>); 2]> = LazyLock::new(|| {
        [
            ("cache/spillover", r"spillover(?:/|\\+)([A-Za-z0-9_.-]+)"),
            ("cache/pruned", r"cache/pruned/([A-Za-z0-9_.-]+)"),
        ]
        .map(|(folder, name)| (folder, Regex::new(name).ok()))
    });
    NAMES.iter().flat_map(move |(folder, name)| {
        let names = name.iter().flat_map(move |name| name.captures_iter(text));
        let names = names.filter_map(|found| found.get(1));
        names.map(move |name| format!("{folder}/{}", name.as_str()))
    })
}

impl Reader {
    /// Calls `see` for the texts of each message that names such a file, also of messages that a chat does not show any
    /// more. After an error that ends by itself, `see` gets some texts again.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn each_text_with_archive(&self, mut see: impl FnMut(&str)) -> Result<(), StoreError> {
        self.read(|conn| {
            let mut query = conn.prepare(&format!(
                "SELECT content, api_content FROM messages WHERE {NAMES_AN_ARCHIVE}"
            ))?;
            let mut rows = query.query([])?;
            while let Some(row) = rows.next()? {
                for column in 0..2 {
                    if let ValueRef::Text(text) = row.get_ref(column)? {
                        see(&String::from_utf8_lossy(text));
                    }
                }
            }
            Ok(())
        })
    }
}
