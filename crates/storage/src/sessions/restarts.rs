//! A chat that a person starts again keeps its name for the programs, and its messages go on in a new row. A note in
//! `state_meta` has all rows of it.
//!
//! The rules are those of `persistence/sqlite/conversation/_store/local.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use ferrmes_types::Json;
use rusqlite::{Connection, OptionalExtension};

use super::local::POLICY_PREFIX;
use crate::{StoreError, schema::meta};

/// The first row of each start of a chat, without the newest start. A list shows only that one.
pub(super) fn replaced_starts(conn: &Connection) -> Result<Vec<String>, StoreError> {
    let mut query = conn.prepare_cached(
        // `SQLite` uses `idx_state_meta_local_lineage` only for this exact text.
        "SELECT value FROM state_meta WHERE
         (CASE WHEN key GLOB 'gateway.local_policy.v1:*' AND json_valid(value) THEN json_array_length(value, '$.lineage') END) > 1",
    )?;
    let notes = query.query_map([], |row| row.get::<_, String>(0))?;
    let mut replaced = Vec::new();
    for note in notes {
        let note = Json::parse(&note?).ok();
        let Some(rows) = note.as_ref().and_then(rows_if_named) else {
            continue;
        };
        let mut starts = Vec::new();
        for (place, row) in rows.iter().enumerate() {
            let is_start = match place.checked_sub(1).and_then(|before| rows.get(before)) {
                Some(before) => end_reason(conn, before)?.as_deref() == Some("session_reset"),
                None => true,
            };
            if is_start {
                starts.push(row.clone());
            }
        }
        starts.pop();
        replaced.append(&mut starts);
    }
    Ok(replaced)
}

/// The rows in a note. `None` if a name in it is no text.
fn rows_if_named(note: &Json) -> Option<Vec<String>> {
    text(&note.get("session_id")?)?;
    note.get("lineage")?.to_items()?.iter().map(text).collect()
}

fn end_reason(conn: &Connection, id: &str) -> Result<Option<String>, StoreError> {
    let reason = conn
        .prepare_cached("SELECT end_reason FROM sessions WHERE id = ?")?
        .query_row([id], |row| row.get(0))
        .optional()?;
    Ok(reason.flatten())
}

/// All rows of the chat that has this row. The first one is the row that made the chat.
pub(super) fn parts_of_chat(conn: &Connection, id: &str) -> Result<Vec<String>, StoreError> {
    let first = first_row(conn, id)?;
    let Some(rows) = rows_of(conn, &first)? else {
        return Ok(vec![id.to_owned()]);
    };
    let mut parts = vec![first];
    for row in rows.iter().filter_map(text) {
        if !parts.contains(&row) {
            parts.push(row);
        }
    }
    Ok(parts)
}

/// Each later row of a chat has the name of the first one as the place of the chat.
fn first_row(conn: &Connection, id: &str) -> Result<String, StoreError> {
    let place = conn
        .prepare_cached("SELECT chat_id FROM sessions WHERE id = ?")?
        .query_row([id], |row| row.get::<_, Option<String>>(0))
        .optional()?
        .flatten();
    if let Some(place) = place.filter(|place| !place.is_empty() && place != id)
        && let Some(rows) = rows_of(conn, &place)?
        && rows.contains(&id.into())
    {
        return Ok(place);
    }
    Ok(id.to_owned())
}

fn rows_of(conn: &Connection, first: &str) -> Result<Option<Vec<Json>>, StoreError> {
    let note = meta::get(conn, &format!("{POLICY_PREFIX}{first}"))?;
    let note = note.and_then(|note| Json::parse(&note).ok());
    Ok(note.and_then(|note| note.get("lineage")?.to_items()))
}

fn text(json: &Json) -> Option<String> {
    json.to_text()?.into_string().ok()
}
