//! The chats as a program lists them, with what the API server of Hermes says about each.
//!
//! The statements and the rules are those of `_store/sessions.py`, `_store/session_list.py` and `_store/local.py` of
//! Hermes (MIT, see `test-kit/HERMES-LICENSE`).

use std::sync::LazyLock;

use ferrmes_types::{Json, JsonObject, ModelConfig, SessionId};
use rusqlite::{Connection, ToSql, types::Value};

use super::{compression, preview, read, restarts};
use crate::{
    Reader, StoreError,
    columns::is_truthy,
    messages::cells::Row,
    schema::marks::{self, DELEGATE_FROM},
};

/// The chats that a program asks for.
#[derive(Clone, Debug, Default)]
pub struct ChatList {
    pub source: Option<String>,
    /// A part of a title or of an id.
    pub search: String,
    /// Also the chats of helpers, and each part of a chat that got shorter.
    pub with_children: bool,
    pub with_hidden: bool,
    pub limit: u32,
    pub offset: u32,
}

static COLUMNS: LazyLock<String> =
    LazyLock::new(|| include_str!("list_columns.sql").replace("/*preview*/", preview::SQL));
const FROM: &str = "FROM sessions s LEFT JOIN system_prompts sp ON sp.hash = s.system_prompt_hash";

impl Reader {
    /// The chats with the last activity first. The pinned ones that are not on the page follow it, also if they are in
    /// the archive. A chat that got shorter has the id, the title and the numbers of its last part.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn chats(&self, list: &ChatList) -> Result<Vec<JsonObject>, StoreError> {
        self.read(|conn| {
            let replaced = if list.with_children {
                Vec::new()
            } else {
                restarts::replaced_starts(conn)?
            };
            let replaced = serde_json::Value::from(replaced).to_string();
            let query = Query { list, replaced };
            let mut rows = query.page(conn)?;
            for pinned in query.pinned(conn)? {
                if !rows.iter().any(|row| row.text("id") == pinned.text("id")) {
                    rows.push(pinned);
                }
            }
            let listed = rows.into_iter().map(|mut row| {
                let first = if list.with_children {
                    None
                } else {
                    show_last_part(conn, &mut row)?
                };
                record(&row, Some(Listed { first }))
            });
            listed.collect()
        })
    }

    /// What a program sees of one chat, or nothing if there is no such chat.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn chat_record(&self, id: &SessionId) -> Result<Option<JsonObject>, StoreError> {
        self.read(|conn| {
            let row = one(conn, "s.id = ?", id.as_str())?;
            row.map(|row| record(&row, None)).transpose()
        })
    }

    /// A chat that a person started again, by the title of its first part. The list shows only the newest part, which has
    /// no title. Nothing if the chat is in the archive.
    ///
    /// # Errors
    ///
    /// If the file does not work.
    pub fn restarted_chat(
        &self,
        title: &str,
        source: Option<&str>,
        with_hidden: bool,
    ) -> Result<Option<JsonObject>, StoreError> {
        self.read(|conn| {
            let Some(row) = one(conn, "s.title = ?", title)? else {
                return Ok(None);
            };
            let fits = row.text("end_reason") == Some("session_reset")
                && !row.is("archived")
                && (with_hidden || !row.is("hidden"))
                && source.is_none_or(|source| row.text("source").unwrap_or_default() == source);
            let is_restarted = fits
                && restarts::parts_of_chat(conn, row.text("id").unwrap_or_default())?.len() > 1;
            is_restarted.then(|| record(&row, None)).transpose()
        })
    }
}

/// A chat without the texts of a list.
fn one(conn: &Connection, filter: &str, value: &str) -> Result<Option<Row>, StoreError> {
    let sql = format!(
        "SELECT s.*, COALESCE(sp.prompt, s.system_prompt) AS _system_prompt_resolved {FROM} WHERE {filter}"
    );
    Ok(Row::all(conn, &sql, [value])?.into_iter().next())
}

struct Query<'a> {
    list: &'a ChatList,
    /// The ids, as a JSON list.
    replaced: String,
}

impl Query<'_> {
    fn filters(&self) -> Vec<String> {
        let mut filters = Vec::new();
        if !self.list.with_children {
            filters.push(format!(
                "(s.parent_session_id IS NULL OR {} OR {})",
                marks::is_branch("s"),
                marks::is_after_reset("s")
            ));
            filters.push(format!("{} IS NULL", marks::mark("s", DELEGATE_FROM)));
            filters.push("s.id NOT IN (SELECT value FROM json_each(:replaced))".to_owned());
        }
        if self.list.source.is_some() {
            filters.push("s.source = :source".to_owned());
        }
        if !self.list.with_hidden {
            filters.push("s.hidden = 0".to_owned());
        }
        filters
    }

    /// The values of [`Self::filters`].
    fn values(&self) -> Vec<(&'static str, &dyn ToSql)> {
        let mut values: Vec<(&'static str, &dyn ToSql)> = Vec::new();
        if !self.list.with_children {
            values.push((":replaced", &self.replaced));
        }
        if let Some(source) = &self.list.source {
            values.push((":source", source));
        }
        values
    }

    fn page(&self, conn: &Connection) -> Result<Vec<Row>, StoreError> {
        let mut filters = self.filters();
        filters.push("s.archived = 0".to_owned());
        let mut values = self.values();
        values.push((":limit", &self.list.limit));
        values.push((":offset", &self.list.offset));
        let search = Search::of(&self.list.search);
        let seed = if search.is_some() {
            filters.join(" AND ")
        } else {
            // A chat without a next part has its own time, and `SQLite` is fast with the few others.
            format!(
                "{} AND EXISTS (SELECT 1 FROM sessions _seed_c WHERE _seed_c.parent_session_id = s.id)",
                filters.join(" AND ")
            )
        };
        if let Some(search) = &search {
            filters.push(search.sql());
            search.add_values(&mut values);
        }
        let sql = include_str!("list_page.sql")
            .replace("/*is_next_part*/", compression::IS_NEXT_PART)
            .replace("/*columns*/", &COLUMNS)
            .replace("/*seed*/", &format!("WHERE {seed}"))
            .replace("/*where*/", &format!("WHERE {}", filters.join(" AND ")));
        Ok(Row::all(conn, &sql, &*values)?)
    }

    fn pinned(&self, conn: &Connection) -> Result<Vec<Row>, StoreError> {
        let mut filters = self.filters();
        filters.push("s.pinned = 1".to_owned());
        let sql = format!(
            "{} {FROM} WHERE {} ORDER BY s.started_at DESC",
            *COLUMNS,
            filters.join(" AND ")
        );
        Ok(Row::all(conn, &sql, &*self.values())?)
    }
}

/// The text that a title or an id has somewhere in any part of the chat.
struct Search {
    text: String,
    /// Without signs, so `an94` finds `AN-94`. `None`: nothing is left.
    letters: Option<String>,
}

impl Search {
    fn of(text: &str) -> Option<Self> {
        let text = text
            .trim_matches(crate::hermes_format::is_whitespace)
            .to_lowercase();
        if text.is_empty() {
            return None;
        }
        let letters: String = text.chars().filter(|sign| sign.is_alphanumeric()).collect();
        let pattern = |text: &str| format!("%{}%", super::older::like_pattern(text));
        Some(Self {
            letters: (!letters.is_empty()).then(|| pattern(&letters)),
            text: pattern(&text),
        })
    }

    fn sql(&self) -> String {
        let letters = if self.letters.is_some() {
            r" OR REPLACE(REPLACE(REPLACE(REPLACE(LOWER(COALESCE(cs.title, '')), '-', ''), '_', ''), '.', ''), ' ', '') LIKE :letters ESCAPE '\'"
        } else {
            ""
        };
        format!(
            r"EXISTS (SELECT 1 FROM chain cq JOIN sessions cs ON cs.id = cq.cur_id
                 WHERE cq.root_id = s.id AND (LOWER(COALESCE(cs.title, '')) LIKE :text ESCAPE '\'
                     OR LOWER(cq.cur_id) LIKE :text ESCAPE '\'{letters}))"
        )
    }

    fn add_values<'a>(&'a self, values: &mut Vec<(&'static str, &'a dyn ToSql)>) {
        values.push((":text", &self.text));
        if let Some(letters) = &self.letters {
            values.push((":letters", letters));
        }
    }
}

/// Puts the last part of a chat that got shorter in place of the first one. The time of the start and the tokens stay
/// those of the first part. Returns the id of the first part.
fn show_last_part(conn: &Connection, row: &mut Row) -> Result<Option<String>, StoreError> {
    let Some(first) = row.text("id").map(str::to_owned) else {
        return Ok(None);
    };
    if row.text("end_reason") != Some("compression") {
        return Ok(None);
    }
    let Ok(id) = SessionId::new(first.as_str()) else {
        return Ok(None);
    };
    let parts = compression::parts(conn, &id)?;
    let [earlier @ .., last] = &*parts else {
        return Ok(None);
    };
    if earlier.is_empty() {
        return Ok(None);
    }
    let sql = format!("{} {FROM} WHERE s.id = ?", *COLUMNS);
    let Some(last) = Row::all(conn, &sql, [last.as_str()])?.into_iter().next() else {
        return Ok(None);
    };
    for name in [
        "id",
        "ended_at",
        "end_reason",
        "message_count",
        "tool_call_count",
        "last_active",
        "_preview_raw",
        "model",
        "_system_prompt_resolved",
    ] {
        row.set(
            name,
            Value::try_from(last.cell(name)).map_err(rusqlite::Error::from)?,
        );
    }
    // A program can stop before it gives the title to the new part.
    let mut title = last.text("title").map(str::to_owned);
    for part in earlier.iter().rev() {
        if title.is_some() {
            break;
        }
        title = one(conn, "s.id = ?", part.as_str())?
            .and_then(|part| part.filled("title").map(str::to_owned));
    }
    if let Some(title) = title {
        row.set("title", title);
    }
    Ok(Some(first))
}

/// What only a chat of a list shows.
struct Listed {
    first: Option<String>,
}

/// What a program sees of a chat (`_session_response` of Hermes). The system prompt and the settings stay here. A chat
/// of a list also has its last activity, its preview and the id of its first part.
fn record(row: &Row, listed: Option<Listed>) -> Result<JsonObject, StoreError> {
    let id = row.text("id").unwrap_or_default();
    let config = match read::model_config(row.cell("model_config"))? {
        ModelConfig::Known(config) => config,
        ModelConfig::Damaged => JsonObject::default(),
    };
    let time = |name| {
        let time = read::time(row.cell(name), name, id);
        time.map(ferrmes_types::Timestamp::as_secs_f64)
    };
    let mut record = JsonObject::default();
    record.insert("id", id.into());
    record.insert("source", row.text("source").unwrap_or_default().into());
    for name in ["user_id", "model", "title"] {
        record.insert(name, row.json(name)?);
    }
    record.insert("started_at", time("started_at").unwrap_or_default().into());
    record.insert("ended_at", time("ended_at").map_or_else(null, Into::into));
    for name in [
        "end_reason",
        "message_count",
        "tool_call_count",
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "reasoning_tokens",
        "estimated_cost_usd",
        "actual_cost_usd",
        "api_call_count",
        "parent_session_id",
    ] {
        record.insert(name, row.json(name)?);
    }
    if let Some(Listed { first }) = listed {
        record.insert("last_active", row.json("last_active")?);
        let start = row.text("_preview_raw").unwrap_or_default();
        record.insert("preview", preview::preview(start).as_str().into());
        if let Some(first) = first {
            record.insert("_lineage_root_id", first.as_str().into());
        }
    }
    for name in ["pinned", "archived", "hidden"] {
        record.insert(name, row.is(name).into());
    }
    let has_prompt = is_truthy(row.cell("_system_prompt_resolved"));
    record.insert("has_system_prompt", has_prompt.into());
    record.insert("has_model_config", (!config.is_empty()).into());
    let is_of_helper = config
        .get(DELEGATE_FROM)
        .is_some_and(|mark| !mark.is_null());
    record.insert("is_internal_child", is_of_helper.into());
    Ok(record)
}

fn null() -> Json {
    serde_json::Value::Null.into()
}
