//! Clears the marks that an older Hermes saved as the text of an answer, see `clear_marks` in `messages/view.rs`.
//!
//! The rules and the log lines are those of `purge_stale_tool_call_markers` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use std::path::PathBuf;

use chrono::Local;
use rusqlite::{Connection, types::ValueRef};
use tracing::info;

use crate::{
    Store, StoreError,
    files::beside,
    hermes_format::{LOG, is_whitespace, show_path, utf8_error},
    messages::view::is_mark,
};

use super::holder::Writer;

/// What [`Store::clear_marks`] changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClearedMarks {
    pub messages: Vec<i64>,
    pub backup: Option<PathBuf>,
}

impl Store {
    /// The messages with tool calls whose text is only a mark such as `[memory]`.
    ///
    /// # Errors
    ///
    /// If nobody can read the file.
    pub fn marks(&self) -> Result<Vec<i64>, StoreError> {
        self.read_once(find)
    }

    /// Clears the text of these messages. A backup is a second file beside the first one, and there is none if nothing
    /// changes.
    ///
    /// # Errors
    ///
    /// If nobody can write the file or the backup.
    pub fn clear_marks(&self, with_backup: bool) -> Result<ClearedMarks, StoreError> {
        let mut cleared = ClearedMarks {
            messages: self.marks()?,
            backup: None,
        };
        if cleared.messages.is_empty() {
            return Ok(cleared);
        }
        if with_backup {
            let time = Local::now().format("%Y%m%d_%H%M%S");
            let backup = beside(self.path(), &format!(".pre-clean-markers-backup-{time}"));
            self.with_writer(|Writer { conn, .. }| {
                let name = backup.to_str().ok_or_else(|| {
                    StoreError::Backup(format!("{} is no text", show_path(&backup)))
                })?;
                conn.execute("VACUUM INTO ?", [name])?;
                Ok(())
            })?;
            info!(
                target: LOG,
                "Backed up state.db to {} before clean-markers write", show_path(&backup),
            );
            cleared.backup = Some(backup);
        }
        cleared.messages = self.write(|tx| {
            let messages = find(tx)?;
            let mut clear = tx.prepare("UPDATE messages SET content = '' WHERE id = ?")?;
            for message in &messages {
                clear.execute([message])?;
            }
            Ok(messages)
        })?;
        if !cleared.messages.is_empty() {
            info!(
                target: LOG,
                "Permanently cleared {} stale tool-call marker row(s) in state.db (#78148)",
                cleared.messages.len(),
            );
        }
        Ok(cleared)
    }
}

fn find(conn: &Connection) -> Result<Vec<i64>, StoreError> {
    let mut statement = conn.prepare(
        "SELECT id, content FROM messages
         WHERE role = 'assistant' AND tool_calls IS NOT NULL AND tool_calls != ''",
    )?;
    let mut rows = statement.query([])?;
    let mut found = Vec::new();
    while let Some(row) = rows.next()? {
        if let ValueRef::Text(bytes) = row.get_ref(1)? {
            let content = str::from_utf8(bytes)
                .map_err(|error| StoreError::WrongType(utf8_error(bytes, error)))?;
            if is_mark(content.trim_matches(is_whitespace)) {
                found.push(row.get(0)?);
            }
        }
    }
    Ok(found)
}
