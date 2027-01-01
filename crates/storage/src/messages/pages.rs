//! The messages of a chat in pages, for a program that shows it.
//!
//! The statements and the rules are those of `transcript_paging.py`, `messages.py` and `uid_projection.py` of Hermes
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{BTreeSet, HashMap},
    ops::Range,
};

use ferrmes_types::{JsonObject, MessageId, SessionId};
use rusqlite::{Connection, OptionalExtension, ToSql, named_params};

use super::{
    author::STEER,
    cells::Row,
    client::client_message,
    cursor::PageCursor,
    generations::{Group, Shown, distinct, is_copy},
    identity::STEER_LEAD,
    tool_preview, warn_all,
};
use crate::{
    Reader, StoreError,
    search::sql::{self, has_uid_index, is_for_people, is_no_later_copy},
    sessions::leases::parts_to_first,
};

/// Hermes stops here at a chat with many parts.
const MOST_PARTS: usize = 100;
const VISIBLE: &str = "(active = 1 OR compacted = 1)";

/// Which messages of a chat a program wants.
#[derive(Clone, Debug)]
pub struct PageRequest {
    /// Also the messages that only a person still sees, because Hermes made the chat shorter.
    pub with_archived: bool,
    pub limit: usize,
    pub offset: usize,
    /// Counts from the end of the chat.
    pub is_latest: bool,
    /// The messages before this place.
    pub before: Option<PageCursor>,
    /// The characters that stay of a long tool result.
    pub preview: Option<u32>,
}

/// Some messages of a chat, in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MessagePage {
    /// Each one as [`client_message`] gives it.
    pub messages: Vec<JsonObject>,
    pub has_more: bool,
    /// Where the messages before this page end.
    pub next: Option<PageCursor>,
}

/// The rows of a page.
#[derive(Default)]
struct Found {
    rows: Vec<Row>,
    has_more: bool,
    next: Option<PageCursor>,
}

impl Reader {
    /// Reads a page of a chat and of its older parts. A page with [`PageRequest::with_archived`] needs
    /// [`Store::order_messages`](crate::Store::order_messages) first if [`Self::lacks_order`] says so. `None` if the
    /// cursor is the one of another chat.
    ///
    /// # Errors
    ///
    /// If the file is not readable, or if a message is damaged.
    pub fn message_page(
        &self,
        session: &SessionId,
        request: &PageRequest,
    ) -> Result<Option<MessagePage>, StoreError> {
        let page = self.read(|conn| {
            // All reads see the same moment.
            let moment = conn.unchecked_transaction()?;
            let parts = parts(&moment, session)?;
            if let Some(before) = &request.before
                && !before.is_of(&parts)
            {
                return Ok(None);
            }
            let mut warnings = Vec::new();
            let found = match parts.as_slice() {
                _ if request.limit == 0 => Found::default(),
                [part] if request.with_archived => displayed(&moment, part, request)?,
                [part] => live(&moment, part, request)?,
                parts => of_all_parts(&moment, parts, request, &mut warnings)?,
            };
            let messages = found
                .rows
                .iter()
                .map(|row| Ok(client_message(&row.to_json(&mut warnings)?)))
                .collect::<Result<_, StoreError>>()?;
            let page = MessagePage {
                messages,
                has_more: found.has_more,
                next: found.next,
            };
            Ok(Some((page, warnings)))
        })?;
        Ok(page.map(|(page, warnings)| {
            warn_all(warnings);
            page
        }))
    }

    /// One message of a chat or of its older parts, with its whole content. `None` if a person does not see it.
    ///
    /// # Errors
    ///
    /// Those of [`message_page`](Self::message_page).
    pub fn displayed_message(
        &self,
        session: &SessionId,
        message: MessageId,
    ) -> Result<Option<JsonObject>, StoreError> {
        let message = self.read(|conn| {
            let parts = names(&parts(conn, session)?);
            let select = format!(
                "SELECT * FROM messages AS message WHERE id = :message
                     AND session_id IN (SELECT value FROM json_each(:parts)) AND {VISIBLE} AND {}",
                is_for_people("message"),
            );
            let values = named_params! { ":message": message.get(), ":parts": parts };
            let mut warnings = Vec::new();
            let row = Row::all(conn, &select, values)?.into_iter().next();
            let row = row.map(|row| row.to_json(&mut warnings)).transpose()?;
            Ok(row.map(|row| (client_message(&row), warnings)))
        })?;
        Ok(message.map(|(message, warnings)| {
            warn_all(warnings);
            message
        }))
    }
}

/// The parts of the chat, the first one first.
pub(super) fn parts(conn: &Connection, session: &SessionId) -> Result<Vec<String>, StoreError> {
    let mut parts = parts_to_first(conn, session.as_str())?;
    parts.truncate(MOST_PARTS);
    parts.reverse();
    Ok(parts)
}

fn names(parts: &[String]) -> String {
    serde_json::Value::from(parts).to_string()
}

/// The values of a statement, each with its name.
type Values<'a> = Vec<(&'static str, &'a dyn ToSql)>;

fn rows_with_ids(
    conn: &Connection,
    ids: &[i64],
    preview: Option<&u32>,
) -> Result<Vec<Row>, StoreError> {
    let select = format!(
        "SELECT {} FROM messages AS message WHERE message.id IN (SELECT value FROM json_each(:ids))",
        tool_preview::columns(conn, preview.is_some())?,
    );
    let ids = serde_json::Value::from(ids).to_string();
    let mut values: Values<'_> = vec![(":ids", &ids)];
    if let Some(preview) = preview {
        values.push((":preview", preview));
    }
    Ok(Row::all(conn, &select, &*values)?)
}

/// The messages that the model gets. Each row is one.
fn live(conn: &Connection, part: &str, request: &PageRequest) -> Result<Found, StoreError> {
    let (limit, offset) = (request.limit.saturating_add(1), request.offset);
    let before = request.before.as_ref().map(PageCursor::message);
    let mut select = format!(
        "SELECT {} FROM messages AS message WHERE message.session_id = :part AND message.active = 1",
        tool_preview::columns(conn, request.preview.is_some())?,
    );
    let mut values: Values<'_> = vec![(":part", &part), (":limit", &limit), (":offset", &offset)];
    if let Some(before) = &before {
        select += " AND message.id < :before";
        values.push((":before", before));
    }
    if let Some(preview) = &request.preview {
        values.push((":preview", preview));
    }
    let direction = if request.is_latest { "DESC" } else { "ASC" };
    select.extend([
        " ORDER BY message.id ",
        direction,
        " LIMIT :limit OFFSET :offset",
    ]);
    let mut rows = Row::all(conn, &select, &*values)?;
    if request.is_latest {
        rows.reverse();
    }
    let (rows, has_more) = without_probe(rows, request);
    let oldest = rows.first().filter(|_| request.is_latest && has_more);
    let next = oldest.map(|row| PageCursor::new(row.id(), row.id(), false, part));
    Ok(Found {
        rows,
        has_more,
        next,
    })
}

/// The read asks for one message more than the page has, to know if there are more.
fn without_probe(mut rows: Vec<Row>, request: &PageRequest) -> (Vec<Row>, bool) {
    let has_more = rows.len() > request.limit;
    if has_more && request.is_latest {
        rows.drain(..rows.len() - request.limit);
    } else {
        rows.truncate(request.limit);
    }
    (rows, has_more)
}

/// The messages that a person sees, in a chat with one part. `SQLite` chooses them, so a long chat costs no more than its
/// page.
fn displayed(conn: &Connection, part: &str, request: &PageRequest) -> Result<Found, StoreError> {
    let has_index = has_uid_index(conn)?;
    let (limit, offset) = (request.limit.saturating_add(1), request.offset);
    let after = match &request.before {
        Some(before) => {
            Some(place_of(conn, part, before.message(), has_index)?.unwrap_or(before.position()))
        }
        None => None,
    };
    let direction = if request.is_latest { "DESC" } else { "ASC" };
    let filters = |row: &str| {
        format!(
            "({row}.active = 1 OR {row}.compacted = 1) AND {} AND {} AND {}",
            is_for_people(row),
            is_no_later_copy(row),
            takes_place(row, has_index),
        )
    };
    let source = |index: &str, before: &str| {
        format!(
            "SELECT display_order, id AS position FROM messages AS slot INDEXED BY {index}
             WHERE session_id = :part AND {} {before} AND {} = id",
            filters("slot"),
            place("slot"),
        )
    };
    let places = if after.is_some() {
        // An older copy can point to a place after the cursor, and itself be before it.
        format!(
            "{} UNION ALL {}",
            source(
                "idx_messages_display_page",
                "AND display_order < :after AND id < :after"
            ),
            source(
                "idx_messages_session_id",
                "AND display_order >= :after AND id < :after"
            ),
        )
    } else {
        source("idx_messages_session_id", "")
    };
    let select = format!(
        "WITH page AS ({places} ORDER BY position {direction} LIMIT :limit OFFSET :offset)
         SELECT page.position AS display_order, {columns} FROM page
         JOIN messages AS message ON message.id = (
             SELECT candidate.id FROM messages AS candidate
             WHERE candidate.session_id = :part AND candidate.display_order = page.display_order
                 AND {place} = page.position AND {filters}
             ORDER BY CASE WHEN candidate.display_kind = '{STEER}'
                     THEN instr(COALESCE(candidate.content, ''), '{STEER_LEAD}') = 0 ELSE 0 END,
                 candidate.active DESC, candidate.id DESC LIMIT 1
         )
         ORDER BY page.position",
        columns = tool_preview::columns(conn, request.preview.is_some())?,
        place = place("candidate"),
        filters = filters("candidate"),
    );
    let mut values: Values<'_> = vec![(":part", &part), (":limit", &limit), (":offset", &offset)];
    if let Some(after) = &after {
        values.push((":after", after));
    }
    if let Some(preview) = &request.preview {
        values.push((":preview", preview));
    }
    let rows = Row::all(conn, &select, &*values)?;
    let rows = with_live_rows(conn, part, rows, request.preview.as_ref())?;
    let (rows, has_more) = without_probe(rows, request);
    let next = match rows.first() {
        Some(oldest) if request.is_latest && has_more => {
            let position = oldest.integer("display_order").unwrap_or_default();
            let message = first_row_of(conn, part, oldest, position)?;
            Some(PageCursor::new(position, message, true, part))
        }
        _ => None,
    };
    Ok(Found {
        rows,
        has_more,
        next,
    })
}

/// The id of the row at which a message stands in the list. Triggers of an older version gave some rows the place of
/// another message, and then the own id of the row is the place.
fn place(row: &str) -> String {
    format!(
        "CASE WHEN {row}.display_order >= {row}.id THEN COALESCE((
                 SELECT MIN(link.id) FROM messages link INDEXED BY idx_messages_display_page
                 WHERE link.session_id = {row}.session_id AND link.display_order = {row}.display_order
                     AND (link.active = 1 OR link.compacted = 1) AND link.active = 0 AND link.id < link.display_order
             ), {row}.id)
             WHEN {row}.display_order IS NULL OR COALESCE({row}.message_uid, '') = '' THEN {row}.id
             WHEN NOT EXISTS (SELECT 1 FROM messages owner WHERE owner.id = {row}.display_order
                 AND owner.session_id = {row}.session_id AND (owner.active = 1 OR owner.compacted = 1)) THEN {row}.id
             WHEN {row}.message_uid IS NOT NULL AND {row}._compressed_summary = 0
                 AND {row}.display_kind IS NOT '{STEER}'
                 AND EXISTS (SELECT 1 FROM messages anchor WHERE anchor.id = {row}.display_order
                     AND anchor.session_id = {row}.session_id AND anchor.message_uid IS NOT NULL
                     AND (anchor.message_uid != {row}.message_uid OR {row}.active))
                 AND {copy} THEN {row}.id
             ELSE {row}.display_order END",
        copy = sql::is_copy(row),
    )
}

/// Whether the row has a place of its own. See [`Group::choose`].
fn takes_place(row: &str, has_index: bool) -> String {
    let copy = |row: &str| format!("{} AND {}", sql::is_copy(row), is_no_later_copy(row));
    let is_chosen = if has_index {
        let same = format!(
            "f.session_id = {row}.session_id AND f.message_uid IS NOT NULL AND f.message_uid = {row}.message_uid AND {}",
            copy("f"),
        );
        format!(
            "CASE WHEN (SELECT COUNT(*) FROM messages AS f WHERE {same} AND f.active = 1) > 1 THEN {row}.active = 1
                 ELSE {row}.id = (SELECT MIN(f.id) FROM messages AS f WHERE {same}) END"
        )
    } else {
        // One look at all rows of the chat, because an old file lacks the index.
        format!(
            "{row}.id IN (SELECT f.id FROM messages AS f JOIN (
                 SELECT g.message_uid AS uid, MIN(g.id) AS first, SUM(g.active) AS lives FROM messages AS g
                 WHERE g.session_id = :part AND {} GROUP BY g.message_uid
             ) AS same ON f.message_uid = same.uid
             WHERE f.session_id = :part AND {}
                 AND ((same.lives > 1 AND f.active = 1) OR (same.lives <= 1 AND f.id = same.first)))",
            copy("g"),
            sql::is_copy("f"),
        )
    };
    format!("(NOT ({}) OR {is_chosen})", sql::is_copy(row))
}

/// Each place with the live row of its message, and with the time of the first copy.
fn with_live_rows(
    conn: &Connection,
    part: &str,
    rows: Vec<Row>,
    preview: Option<&u32>,
) -> Result<Vec<Row>, StoreError> {
    let mut uids = BTreeSet::new();
    for row in &rows {
        if let Some(uid) = row.text("message_uid")
            && is_copy(row)?
        {
            uids.insert(uid.to_owned());
        }
    }
    if uids.is_empty() {
        return Ok(rows);
    }
    let groups = groups(conn, part, &uids)?;
    let group_of = |row: &Row| groups.get(row.text("message_uid").unwrap_or_default());
    let mut missing = BTreeSet::new();
    for row in &rows {
        if let Some(chosen) = group_of(row).and_then(|group| group.choose(row.id()))
            && is_copy(row)?
            && rows.iter().all(|row| row.id() != chosen)
        {
            missing.insert(chosen);
        }
    }
    let missing = Vec::from_iter(missing);
    let known: HashMap<i64, Row> = rows_with_ids(conn, &missing, preview)?
        .into_iter()
        .chain(rows.iter().cloned())
        .map(|row| (row.id(), row))
        .collect();
    rows.into_iter()
        .map(|row| {
            let Some(group) = group_of(&row).filter(|_| is_copy(&row).unwrap_or_default()) else {
                return Ok(row);
            };
            let chosen = group.choose(row.id()).and_then(|id| known.get(&id));
            let mut shown = match chosen {
                Some(chosen) if chosen.id() != row.id() => with_place(chosen, &row),
                _ => row,
            };
            if let Some(time) = group.earliest.filter(|_| group.live.len() <= 1) {
                shown.set("timestamp", time);
            }
            Ok(shown)
        })
        .collect()
}

fn with_place(chosen: &Row, slot: &Row) -> Row {
    let mut chosen = chosen.clone();
    if let Some(place) = slot.integer("display_order") {
        chosen.set("display_order", place);
    }
    chosen
}

fn groups(
    conn: &Connection,
    part: &str,
    uids: &BTreeSet<String>,
) -> Result<HashMap<String, Group>, StoreError> {
    let uids = serde_json::Value::from_iter(uids.iter().cloned()).to_string();
    let index = if has_uid_index(conn)? {
        "INDEXED BY idx_messages_session_any_uid"
    } else {
        ""
    };
    let mut query = conn.prepare_cached(&format!(
        "SELECT f.message_uid, f.id, f.timestamp, f.active FROM messages AS f {index} WHERE f.session_id = ?
             AND f.message_uid IN (SELECT value FROM json_each(?)) AND {} AND {}",
        sql::is_copy("f"),
        is_no_later_copy("f"),
    ))?;
    let mut rows = query.query((part, &uids))?;
    let mut groups = HashMap::new();
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(1)?;
        groups
            .entry(row.get::<_, String>(0)?)
            .or_insert_with(|| Group::new(id))
            .add(id, row.get(2)?, row.get::<_, i64>(3)? != 0);
    }
    Ok(groups)
}

/// The place at which the message of a cursor stands now. `None` if the message is gone.
fn place_of(
    conn: &Connection,
    part: &str,
    message: i64,
    has_index: bool,
) -> Result<Option<i64>, StoreError> {
    let row = Row::all(
        conn,
        "SELECT display_identity, display_order, active, compacted, message_uid FROM messages
         WHERE id = ? AND session_id = ?",
        (message, part),
    )?;
    let Some(row) = row.into_iter().next() else {
        return Ok(None);
    };
    let is_visible = row.is("active") || row.is("compacted");
    if !is_visible {
        let copy: Option<i64> = conn
            .prepare_cached(
                "SELECT id FROM messages WHERE session_id = ? AND display_order = ? AND display_identity = ?
                     AND active = 1 LIMIT 1",
            )?
            .query_row((part, message, row.cell("display_identity")), |row| row.get(0))
            .optional()?;
        if copy.is_some() {
            return Ok(copy);
        }
    }
    let Some(uid) = row.filled("message_uid") else {
        return Ok(is_visible.then_some(message));
    };
    let shown: Option<i64> = conn
        .prepare_cached(&format!(
            "SELECT {} FROM messages m WHERE m.session_id = :part AND m.message_uid = :uid
                 AND (m.active = 1 OR m.compacted = 1) AND {} AND {} ORDER BY m.id = :message DESC, m.id LIMIT 1",
            place("m"),
            is_for_people("m"),
            takes_place("m", has_index),
        ))?
        .query_row(
            named_params! { ":part": part, ":uid": uid, ":message": message },
            |row| row.get(0),
        )
        .optional()?;
    if shown.is_some() {
        return Ok(shown);
    }
    let summary: Option<i64> = conn
        .prepare_cached(
            "SELECT display_order FROM messages INDEXED BY idx_messages_session_uid WHERE session_id = ?
                 AND message_uid = ? AND active = 1 AND _compressed_summary = 1 AND display_order IS NOT NULL
             ORDER BY id DESC LIMIT 1",
        )?
        .query_row((part, uid), |row| row.get(0))
        .optional()?;
    Ok(summary.or_else(|| row.integer("display_order").filter(|_| is_visible)))
}

/// The first row that the message at a place ever had: also one that is no longer in the list.
fn first_row_of(conn: &Connection, part: &str, row: &Row, place: i64) -> Result<i64, StoreError> {
    let Some(uid) = row.filled("message_uid") else {
        return Ok(place.min(row.id()));
    };
    let same_time: Option<i64> = conn
        .prepare_cached(
            "SELECT MIN(id) FROM messages INDEXED BY idx_messages_session_active
             WHERE session_id = ? AND active = 0 AND timestamp = ? AND message_uid = ?",
        )?
        .query_row((part, row.time(), uid), |row| row.get(0))?;
    if same_time.is_some() {
        let lives: i64 = conn
            .prepare_cached(
                "SELECT COUNT(*) FROM messages WHERE session_id = ? AND active = 1 AND message_uid = ?",
            )?
            .query_row((part, uid), |row| row.get(0))?;
        if lives > 1 {
            return Ok(place);
        }
    }
    let removed: Option<i64> = conn
        .prepare_cached(
            "SELECT old.id FROM messages m JOIN messages old ON old.id = m.display_order
             WHERE m.id = ? AND m.session_id = old.session_id AND old.active = 0 AND old.compacted = 0
                 AND old.display_identity = m.display_identity",
        )?
        .query_row([row.id()], |row| row.get(0))
        .optional()?;
    Ok(place
        .min(same_time.unwrap_or(row.id()))
        .min(removed.unwrap_or(row.id())))
}

/// A chat that Hermes made shorter in a new part: each message of all parts one time.
fn of_all_parts(
    conn: &Connection,
    parts: &[String],
    request: &PageRequest,
    warnings: &mut Vec<&'static str>,
) -> Result<Found, StoreError> {
    // The ids come first, because `SQLite` would sort all columns otherwise.
    let select = |columns: &str, filter: &str| {
        format!(
            "SELECT {columns} FROM messages WHERE id IN (SELECT id FROM messages
                 WHERE session_id IN (SELECT value FROM json_each(:parts)) AND {filter}) ORDER BY id"
        )
    };
    let filter = if request.with_archived {
        VISIBLE
    } else {
        "active = 1"
    };
    let names = names(parts);
    let values = named_params! { ":parts": names };
    let mut rows = Row::all(conn, &select("*", filter), values)?;
    if request.with_archived {
        // A message that the user took back also hides its copies. Its text stays in the file.
        let body = |column| {
            format!(
                "CASE WHEN display_identity IS NULL OR display_kind = '{STEER}' THEN {column} END AS {column}"
            )
        };
        let columns = format!(
            "session_id, id, role, timestamp, tool_call_id, tool_calls, tool_name, display_kind, display_metadata,
             message_uid, absorbed_message_uids, display_identity, active, compacted, {}, {}",
            body("content"),
            body("api_content"),
        );
        rows.extend(Row::all(
            conn,
            &select(&columns, "active = 0 AND compacted = 0"),
            values,
        )?);
        rows.sort_by_key(Row::id);
    }
    let mut messages = distinct(&rows, request.with_archived, warnings)?;
    let page = part_of(&messages, request);
    let has_more = if request.is_latest || request.before.is_some() {
        page.start > 0
    } else {
        page.end < messages.len()
    };
    messages.truncate(page.end);
    messages.drain(..page.start);
    let next = messages
        .first()
        .filter(|_| request.is_latest && has_more)
        .map(|oldest| {
            let first_part = parts.first().map_or("", String::as_str);
            PageCursor::new(
                oldest.position,
                oldest.first,
                request.with_archived,
                first_part,
            )
        });
    let found = messages.iter().map(|message| &rows[message.place]);
    let found: Vec<Row> = if request.preview.is_some() {
        let ids: Vec<i64> = found.map(Row::id).collect();
        let cut = rows_with_ids(conn, &ids, request.preview.as_ref())?;
        let cut: HashMap<i64, Row> = cut.into_iter().map(|row| (row.id(), row)).collect();
        ids.iter().filter_map(|id| cut.get(id).cloned()).collect()
    } else {
        found.cloned().collect()
    };
    let rows = found.into_iter().zip(&messages).map(|(mut row, message)| {
        if let Some(time) = message.time {
            row.set("timestamp", time);
        }
        row
    });
    Ok(Found {
        rows: rows.collect(),
        has_more,
        next,
    })
}

/// The places of the messages that the program wants.
fn part_of(messages: &[Shown], request: &PageRequest) -> Range<usize> {
    let count = messages.len();
    if let Some(before) = &request.before {
        let end = messages
            .iter()
            .position(|message| message.first == before.message())
            .or_else(|| {
                messages
                    .iter()
                    .position(|message| message.position >= before.position())
            })
            .unwrap_or(count);
        return end.saturating_sub(request.limit)..end;
    }
    if request.is_latest {
        let end = count.saturating_sub(request.offset);
        return end.saturating_sub(request.limit)..end;
    }
    let start = request.offset.min(count);
    start..start.saturating_add(request.limit).min(count)
}
