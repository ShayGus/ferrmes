//! Moves chats to the file of their profile.
//!
//! A move is a copy and then a delete. After a crash between them, both files have the chat, and the next repair deletes
//! the old one. The other order would lose the chat.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;
use rusqlite::{Connection, OptionalExtension, Row, params_from_iter, types::Value};
use tracing::warn;

use super::{
    Counts, LOG,
    store::{ProfileStore, columns_of, ledgered_chats},
};
use crate::{
    StoreError,
    sessions::{delete_unused_prompts, save_prompt},
};

const LONGEST_TITLE: usize = 100;
/// The number of digits in the name of a saved prompt.
const PROMPT_NAME: usize = 64;

type Cells = IndexMap<String, Value>;

/// Everything that the new file needs.
#[derive(Debug)]
struct MovedChat {
    id: String,
    parent: Option<String>,
    cells: Cells,
    prompt: Option<String>,
    /// The list of tools, if the chat names a saved one.
    tools: Option<String>,
    messages: Vec<Cells>,
    usage: Vec<Cells>,
}

impl ProfileStore {
    fn export(&self, chat: &str) -> Result<Option<MovedChat>, StoreError> {
        self.read(|conn| {
            let cells = conn
                .query_row("SELECT * FROM sessions WHERE id = ?", [chat], cells)
                .optional()?;
            let Some(cells) = cells else { return Ok(None) };
            let saved = |name| {
                let Some(hash) = filled(&cells, name) else {
                    return Ok(None);
                };
                conn.query_row(
                    "SELECT prompt FROM system_prompts WHERE hash = ?",
                    [hash],
                    |row| row.get(0),
                )
                .optional()
            };
            let all = |sql| {
                conn.prepare(sql)?
                    .query_map([chat], self::cells)?
                    .collect::<rusqlite::Result<Vec<_>>>()
            };
            let moved = MovedChat {
                id: chat.to_owned(),
                parent: filled(&cells, "parent_session_id").map(str::to_owned),
                prompt: saved("system_prompt_hash")?,
                tools: saved("tool_names")?,
                messages: all("SELECT * FROM messages WHERE session_id = ? ORDER BY id")?,
                usage: all("SELECT * FROM session_model_usage WHERE session_id = ?")?,
                cells,
            };
            // The gateway can have worked for the chat since the plan, and its record stops the delete.
            if ledgered_chats(conn)?.contains(chat) {
                return Err(StoreError::Ledgered(chat.to_owned()));
            }
            Ok(Some(moved))
        })
    }

    /// Returns `false` if the chat is there already.
    fn import(&self, chat: &MovedChat, profile: &str) -> Result<bool, StoreError> {
        self.open()?.write(|tx| {
            let has_chat = |id: &str| {
                tx.prepare("SELECT 1 FROM sessions WHERE id = ?")?
                    .exists([id])
            };
            if has_chat(&chat.id)? {
                return Ok(false);
            }
            let mut cells = chat.cells.clone();
            let mut set = |name: &str, value: Option<String>| {
                cells.insert(name.to_owned(), value.map_or(Value::Null, Value::Text));
            };
            set("profile_name", Some(profile.to_owned()));
            if let Some(parent) = &chat.parent
                && !has_chat(parent)?
            {
                set("parent_session_id", None);
            }
            if let Some(Value::Text(title)) = chat.cells.get("title")
                && tx
                    .prepare("SELECT 1 FROM sessions WHERE title = ?")?
                    .exists([title])?
            {
                set("title", Some(second_title(title, &chat.id)));
            }
            let save = |text: &Option<String>| {
                let text = text.as_deref();
                text.map(|text| save_prompt(tx, text)).transpose()
            };
            set("system_prompt_hash", save(&chat.prompt)?);
            let names_a_prompt = filled(&chat.cells, "tool_names")
                .is_some_and(|names| names.chars().count() == PROMPT_NAME);
            if chat.tools.is_some() || names_a_prompt {
                set("tool_names", save(&chat.tools)?);
            }
            insert(tx, "sessions", &[cells], &[])?;
            // The id is the one of the old file, and `display_order` names such an id. A trigger makes a new one.
            insert(tx, "messages", &chat.messages, &["id", "display_order"])?;
            insert(tx, "session_model_usage", &chat.usage, &[])?;
            Ok(true)
        })
    }

    /// Returns `false` if the chat is not there.
    fn delete(&self, chat: &str) -> Result<bool, StoreError> {
        self.open()?.write(|tx| {
            if !tx
                .prepare("SELECT 1 FROM sessions WHERE id = ?")?
                .exists([chat])?
            {
                return Ok(false);
            }
            for sql in [
                "UPDATE sessions SET parent_session_id = NULL WHERE parent_session_id = ?",
                "DELETE FROM messages WHERE session_id = ?",
                "DELETE FROM session_model_usage WHERE session_id = ?",
                "DELETE FROM sessions WHERE id = ?",
            ] {
                tx.execute(sql, [chat])?;
            }
            delete_unused_prompts(tx)?;
            Ok(true)
        })
    }
}

fn cells(row: &Row<'_>) -> rusqlite::Result<Cells> {
    let names = row.as_ref().column_names();
    let cell = |(place, name): (usize, &str)| Ok((name.to_owned(), row.get(place)?));
    names.into_iter().enumerate().map(cell).collect()
}

fn filled<'a>(cells: &'a Cells, name: &str) -> Option<&'a str> {
    match cells.get(name) {
        Some(Value::Text(text)) if !text.is_empty() => Some(text),
        _ => None,
    }
}

/// Two chats of one file cannot have the same title, and the chat that was there first keeps it.
fn second_title(title: &str, id: &str) -> String {
    let start = id.char_indices().rev().nth(11).map_or(0, |(at, _)| at);
    let end = format!(" ({})", &id[start..]);
    let room = LONGEST_TITLE - end.chars().count();
    title.chars().take(room).chain(end.chars()).collect()
}

/// A column that this file does not have is left out.
fn insert(conn: &Connection, table: &str, rows: &[Cells], skip: &[&str]) -> rusqlite::Result<()> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut columns = columns_of(conn, table)?;
    columns.retain(|name| rows[0].contains_key(name) && !skip.contains(&name.as_str()));
    let marks = vec!["?"; columns.len()].join(", ");
    let sql = format!(
        "INSERT INTO {table} ({}) VALUES ({marks})",
        columns.join(", ")
    );
    let mut statement = conn.prepare(&sql)?;
    for row in rows {
        statement.execute(params_from_iter(columns.iter().map(|name| &row[name])))?;
    }
    Ok(())
}

/// All chats that go from one file to another one. They move together, so that a moved chat keeps its moved parent.
///
/// A chat that fails stays with its relatives for the next repair, and the others move.
#[derive(Debug)]
pub(super) struct Batch {
    pub(super) from: usize,
    pub(super) to: usize,
    pub(super) chats: Vec<String>,
    is_done: bool,
    outcomes: HashMap<String, Counts>,
    errors: HashMap<String, (String, String)>,
}

impl Batch {
    pub(super) fn new(from: usize, to: usize) -> Self {
        Self {
            from,
            to,
            chats: Vec::new(),
            is_done: false,
            outcomes: HashMap::new(),
            errors: HashMap::new(),
        }
    }

    /// What happened to one chat. The first call moves all of them. `names` are the profiles of the two files.
    pub(super) fn outcome(
        &mut self,
        stores: &[ProfileStore],
        names: [&str; 2],
        chat: &str,
    ) -> Result<Counts, (String, String)> {
        if !self.is_done {
            self.run(&stores[self.from], &stores[self.to], names)
                .map_err(|error| (error.in_python(), error.in_python_log()))?;
            self.is_done = true;
        }
        if let Some(error) = self.errors.get(chat) {
            return Err(error.clone());
        }
        Ok(self.outcomes.get(chat).cloned().unwrap_or_else(missing))
    }

    fn run(
        &mut self,
        from: &ProfileStore,
        to: &ProfileStore,
        [from_name, to_name]: [&str; 2],
    ) -> Result<(), StoreError> {
        self.outcomes.clear();
        let mut chats = Vec::new();
        for id in &self.chats {
            match from.export(id) {
                Ok(Some(chat)) => chats.push(chat),
                Ok(None) => {
                    self.outcomes.insert(id.clone(), missing());
                }
                Err(error @ StoreError::Ledgered(_)) => {
                    self.errors
                        .insert(id.clone(), (error.in_python(), error.in_python_log()));
                }
                Err(error) => return Err(error),
            }
        }
        let chats = parents_first(chats);
        for chat in &chats {
            let id = &chat.id;
            if let Some(parent) = &chat.parent
                && self.errors.contains_key(parent)
            {
                // Without its parent, the chat would never get the link to it back.
                let error = format!(
                    "RuntimeError: its parent {parent} did not move; kept in the {from_name} store with it"
                );
                self.errors.insert(id.clone(), (error.clone(), error));
                continue;
            }
            let is_new = match to.import(chat, to_name) {
                Ok(is_new) => is_new,
                Err(error) => {
                    self.errors
                        .insert(id.clone(), (error.in_python(), error.in_python_log()));
                    continue;
                }
            };
            let outcome = if to.message_count(id)? < chat.messages.len() {
                warn!(
                    target: LOG,
                    "repair-profiles: {id} copied into {to_name} with fewer messages than the source; source row kept",
                );
                "copied_incomplete"
            } else if is_new {
                "imported"
            } else {
                "present"
            };
            self.outcomes.insert(id.clone(), vec![(outcome, 1)]);
        }
        // A delete takes the parent away from each chat that is still in the file.
        let awaited: HashSet<_> = chats
            .iter()
            .filter(|chat| self.errors.contains_key(&chat.id))
            .filter_map(|chat| chat.parent.as_ref())
            .collect();
        for chat in &chats {
            let Some(outcome) = self.outcomes.get_mut(&chat.id) else {
                continue;
            };
            if awaited.contains(&chat.id) || outcome[0].0 == "copied_incomplete" {
                continue;
            }
            match from.delete(&chat.id) {
                Ok(true) => outcome.push(("moved", 1)),
                Ok(false) => {}
                Err(error) => {
                    self.errors
                        .insert(chat.id.clone(), (error.in_python(), error.in_python_log()));
                }
            }
        }
        Ok(())
    }
}

fn missing() -> Counts {
    vec![("missing", 1)]
}

/// Chats that are parents of each other keep their order.
fn parents_first(mut waiting: Vec<MovedChat>) -> Vec<MovedChat> {
    let mut ordered = Vec::with_capacity(waiting.len());
    while !waiting.is_empty() {
        let ids: HashSet<String> = waiting.iter().map(|chat| chat.id.clone()).collect();
        let is_ready = |chat: &MovedChat| {
            chat.parent
                .as_ref()
                .is_none_or(|parent| !ids.contains(parent))
        };
        let (ready, later): (Vec<_>, Vec<_>) = waiting.into_iter().partition(is_ready);
        if ready.is_empty() {
            ordered.extend(later);
            break;
        }
        ordered.extend(ready);
        waiting = later;
    }
    ordered
}
