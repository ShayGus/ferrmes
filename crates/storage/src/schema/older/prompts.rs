//! Before version 25, each chat had its own copy of the system prompt.

use rusqlite::{Connection, types::Value};
use tracing::warn;

use crate::{
    error::{is_operational, sqlite_message},
    hermes_format::LOG,
    sessions::save_prompt,
};

/// Keeps each prompt one time. After an error, the other chats keep their copy, and a read still finds it.
pub(super) fn share(conn: &Connection) -> rusqlite::Result<()> {
    let chats = conn
        .prepare("SELECT id, system_prompt FROM sessions WHERE system_prompt IS NOT NULL")
        .and_then(|mut query| {
            query
                .query_map([], |row| {
                    Ok((row.get::<_, Value>(0)?, row.get::<_, String>(1)?))
                })?
                .collect::<rusqlite::Result<Vec<_>>>()
        });
    let chats = match chats {
        Err(rusqlite::Error::Utf8Error(..)) => return Ok(()),
        Err(error) if is_operational(&error) => return Ok(()),
        chats => chats?,
    };
    for (chat, prompt) in chats {
        let shared = save_prompt(conn, &prompt).and_then(|hash| {
            conn.prepare_cached(
                "UPDATE sessions SET system_prompt_hash = ?, system_prompt = NULL WHERE id = ?",
            )?
            .execute((hash, chat))
        });
        match shared {
            Err(error) if is_operational(&error) => {
                let error = sqlite_message(&error);
                warn!(
                    target: LOG,
                    "v25 prompt dedupe paused after contention ({error}); unmigrated rows keep the legacy inline prompt and \
                     the next schema init resumes the migration.",
                );
                return Ok(());
            }
            shared => shared?,
        };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rusqlite::ErrorCode;

    use super::*;

    #[test]
    fn only_damage_stops_the_look_for_old_prompts() {
        share(&Connection::open_in_memory().unwrap()).unwrap();
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("state.db");
        fs::write(&path, "no database ".repeat(100)).unwrap();
        let error = share(&Connection::open(&path).unwrap()).unwrap_err();
        assert_eq!(error.sqlite_error_code(), Some(ErrorCode::NotADatabase));
    }
}
