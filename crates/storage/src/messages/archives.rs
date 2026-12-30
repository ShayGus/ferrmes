//! The messages that name a file with the whole text of a long output.

use rusqlite::types::ValueRef;

use crate::{Reader, StoreError};

impl Reader {
    /// Calls `see` for the texts of each message that names such a file, also of messages that a chat does not show any
    /// more. After an error that ends by itself, `see` gets some texts again.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn each_text_with_archive(&self, mut see: impl FnMut(&str)) -> Result<(), StoreError> {
        self.read(|conn| {
            let mut query = conn.prepare(
                "SELECT content, api_content FROM messages
                 WHERE instr(content, 'spillover') > 0 OR instr(api_content, 'spillover') > 0
                    OR instr(content, 'cache/pruned/') > 0 OR instr(api_content, 'cache/pruned/') > 0",
            )?;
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
