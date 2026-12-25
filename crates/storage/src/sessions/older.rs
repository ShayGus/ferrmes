//! Values that an older Hermes did not save with a chat. The parts of Hermes that know them fill them later.

use crate::{Store, StoreError, schema::meta};

impl Store {
    /// Fills the folder of the chats from an editor (ACP). Before, it was only in the settings of the chat. A folder that
    /// is there stays. Returns the number of the changed chats.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn fill_editor_folders(&mut self) -> Result<usize, StoreError> {
        self.write(|tx| {
            Ok(tx.execute(
                "UPDATE sessions SET cwd = json_extract(model_config, '$.cwd')
                 WHERE source = 'acp' AND COALESCE(cwd, '') = '' AND json_valid(model_config)
                     AND COALESCE(json_extract(model_config, '$.cwd'), '') != ''",
                [],
            )?)
        })
    }

    /// Marks the chats of the workers of a task board, which looked like chats of a person. `folder` is the one with the
    /// workspaces of the board. This happens one time for each folder. Returns the number of the changed chats.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn mark_board_chats(&mut self, folder: &str) -> Result<usize, StoreError> {
        let folder = folder.trim_end_matches(['/', '\\']);
        if folder.is_empty() {
            return Ok(0);
        }
        let key = format!("kanban_worker_source_retagged:{folder}");
        let done = self.read(|conn| Ok(meta::get(conn, &key)?))?;
        if done.as_deref() == Some("1") {
            return Ok(0);
        }
        let start = like_pattern(folder);
        self.write(|tx| {
            let marked = tx.execute(
                "UPDATE sessions SET source = 'kanban' WHERE source = 'cli'
                     AND (cwd = ? OR cwd LIKE ? ESCAPE '\\' OR cwd LIKE ? ESCAPE '\\')",
                (folder, format!("{start}/%"), format!("{start}\\\\%")),
            )?;
            meta::set(tx, &key, "1")?;
            Ok(marked)
        })
    }
}

/// The text for `LIKE … ESCAPE '\'`, so that its signs have no special meaning.
pub(crate) fn like_pattern(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}
