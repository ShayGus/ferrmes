//! The statements of a search. They are those of `search.py` and `uid_projection.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`), so that `SQLite` chooses the same rows in the same order.
//!
//! A long answer can be in the file more than one time: a chat that gets shorter keeps the old rows and copies the last
//! ones. A search shows each message one time, with the time at which it first came.

use ferrmes_types::{MessageId, Role};
use rusqlite::{Connection, params_from_iter, types::Value};

use crate::{StoreError, columns::Cells};

use super::{MessageSearch, SearchHit};

const ANY_COLUMN: &str = r"(m.content LIKE ? ESCAPE '\' OR m.tool_name LIKE ? ESCAPE '\' OR m.tool_calls LIKE ? ESCAPE '\')";
/// `NOT` of a comparison with an empty cell is not true.
const ANY_FILLED_COLUMN: &str = r"(COALESCE(m.content, '') LIKE ? ESCAPE '\' OR COALESCE(m.tool_name, '') LIKE ? ESCAPE '\' OR COALESCE(m.tool_calls, '') LIKE ? ESCAPE '\')";

/// A message that is no longer in its chat, and whose text the copy in the chat does not have.
const SUPERSEDED: &str = "(m.active = 0 AND m.compacted = 0 AND m.message_uid IS NOT NULL AND EXISTS (SELECT 1 FROM messages twin WHERE twin.session_id = m.session_id AND twin.message_uid = m.message_uid AND twin.id <> m.id AND (twin.active = 1 OR twin.compacted = 1) AND twin.content IS NOT m.content))";

/// A message with its cells in the types of Rust, and its id as it is in the file.
pub(super) struct Found {
    pub(super) id: Value,
    pub(super) hit: SearchHit,
}

/// A term with its values.
#[derive(Default)]
pub(super) struct Term {
    pub(super) sql: String,
    values: Vec<Value>,
}

impl Term {
    pub(super) fn has(text: &str) -> Self {
        Self::like(ANY_COLUMN.to_owned(), text)
    }

    pub(super) fn part(text: &str, is_excluded: bool) -> Self {
        let not = if is_excluded { "NOT " } else { "" };
        Self::like(format!("{not}{ANY_FILLED_COLUMN}"), text)
    }

    fn like(sql: String, text: &str) -> Self {
        let mut pattern = String::from("%");
        for sign in text.chars() {
            if matches!(sign, '\\' | '%' | '_') {
                pattern.push('\\');
            }
            pattern.push(sign);
        }
        pattern.push('%');
        Self {
            sql,
            values: vec![pattern.into(); 3],
        }
    }

    pub(super) fn ids(after: i64, up_to: i64) -> Self {
        Self {
            sql: "m.id > ? AND m.id <= ?".to_owned(),
            values: vec![after.into(), up_to.into()],
        }
    }

    /// The terms in brackets, with `AND` or `OR` between them.
    pub(super) fn join(terms: impl IntoIterator<Item = Self>, between: &str) -> Self {
        let mut all = Self::default();
        for term in terms {
            let before = if all.sql.is_empty() { "(" } else { between };
            all.sql += before;
            all.sql += &term.sql;
            all.values.extend(term.values);
        }
        all.sql.push(')');
        all
    }
}

pub(super) struct Statement<'a> {
    snippet: String,
    from: String,
    terms: Vec<String>,
    values: Vec<Value>,
    order: &'a str,
    /// Each message one time. Other searches want each row.
    is_displayed: bool,
}

impl<'a> Statement<'a> {
    pub(super) fn of_index(
        table: &str,
        query: &str,
        search: &MessageSearch,
        order: &'a str,
    ) -> Self {
        let mut statement = Self {
            snippet: format!("snippet({table}, -1, '>>>', '<<<', '...', 40)"),
            from: format!("{table} JOIN messages m ON m.id = {table}.rowid"),
            terms: vec![format!("{table} MATCH ?")],
            values: vec![query.to_owned().into()],
            order,
            is_displayed: false,
        };
        statement.filter(search);
        statement.page(search.limit, search.offset);
        statement
    }

    /// Reads the messages themselves. The snippet starts near `anchor`.
    pub(super) fn of_messages(
        anchor: &str,
        terms: impl IntoIterator<Item = Term>,
        search: &MessageSearch,
        order: &'a str,
        (limit, offset): (i64, i64),
    ) -> Self {
        let mut statement = Self {
            snippet: "substr(m.content, max(1, instr(m.content, ?) - 40), 120)".to_owned(),
            from: "messages m".to_owned(),
            terms: Vec::new(),
            values: vec![anchor.to_owned().into()],
            order,
            is_displayed: false,
        };
        for term in terms {
            statement.terms.push(term.sql);
            statement.values.extend(term.values);
        }
        statement.filter(search);
        statement.page(limit, offset);
        statement
    }

    fn term<V: Into<Value>>(
        &mut self,
        sql: impl Into<String>,
        values: impl IntoIterator<Item = V>,
    ) {
        self.terms.push(sql.into());
        self.values.extend(values.into_iter().map(Into::into));
    }

    fn list<V: Into<Value>>(&mut self, start: &str, values: Vec<V>) {
        let places = vec!["?"; values.len()].join(",");
        self.term(format!("{start} ({places})"), values);
    }

    fn filter(&mut self, search: &MessageSearch) {
        if let Some(chat) = &search.compacted_in {
            self.term(
                format!("m.session_id = ? AND (m.compacted = 1 OR {SUPERSEDED})"),
                [chat.to_string()],
            );
        } else if !search.with_inactive {
            self.is_displayed = true;
            self.terms
                .push("(m.active = 1 OR m.compacted = 1)".to_owned());
        }
        self.terms
            .push("COALESCE(m.display_kind, '') <> 'hidden'".to_owned());
        if let Some(sources) = &search.sources {
            self.list("s.source IN", sources.clone());
        }
        if let Some(sources) = &search.without_sources {
            self.list("s.source NOT IN", sources.clone());
        }
        if !search.roles.is_empty() {
            let roles = search.roles.iter().map(|role| role.as_str().to_owned());
            self.list("m.role IN", roles.collect());
        }
        if let Some(from) = search.started_from {
            self.term("s.started_at >= ?", [from]);
        }
        if let Some(before) = search.started_before {
            self.term("s.started_at < ?", [before]);
        }
        if let Some(chats) = &search.sessions {
            self.list(
                "m.session_id IN",
                chats.iter().map(ToString::to_string).collect(),
            );
        }
    }

    fn page(&mut self, limit: i64, offset: i64) {
        self.values.extend([limit.into(), offset.into()]);
    }

    pub(super) fn run(&self, conn: &Connection) -> Result<Vec<Found>, StoreError> {
        let mut terms = self.terms.join(" AND ");
        let mut time = "m.timestamp".to_owned();
        let mut join = String::new();
        if self.is_displayed {
            let projection = Projection {
                has_index: has_uid_index(conn)?,
            };
            (time, join) = projection.time();
            terms += " AND ";
            terms += &projection.representative();
        }
        let Self {
            snippet,
            from,
            order,
            values,
            ..
        } = self;
        let mut statement = conn.prepare_cached(&format!(
            "SELECT m.id, m.session_id, m.role, {snippet} AS snippet, {time} AS timestamp, m.tool_name, s.source,
                    s.model, s.started_at AS session_started
             FROM {from}{join} JOIN sessions s ON s.id = m.session_id WHERE {terms} ORDER BY {order} LIMIT ? OFFSET ?"
        ))?;
        let mut rows = statement.query(params_from_iter(values))?;
        let mut found = Vec::new();
        while let Some(row) = rows.next()? {
            let mut cells = Cells::new(row)?;
            found.push(Found {
                id: row.get("id")?,
                hit: SearchHit {
                    id: cells.integer("id")?.map(MessageId::new),
                    session_id: cells.id("session_id")?,
                    role: Role::from(cells.text("role")?.unwrap_or_default()),
                    snippet: cells.text("snippet")?,
                    timestamp: cells.time("timestamp")?,
                    tool_name: cells.text("tool_name")?,
                    source: cells.text("source")?,
                    model: cells.text("model")?,
                    session_started: cells.time("session_started")?,
                    context: Vec::new(),
                    unusual: cells.into_unusual(),
                },
            });
        }
        Ok(found)
    }
}

/// An old file can lack this index, and then it takes too long to look up each message.
pub(crate) fn has_uid_index(conn: &Connection) -> rusqlite::Result<bool> {
    conn.prepare_cached(
        "SELECT 1 FROM sqlite_master WHERE type = 'index' AND name = 'idx_messages_session_any_uid'",
    )?
    .exists([])
}

/// Which row of a message a search shows, and with which time.
struct Projection {
    has_index: bool,
}

/// `f` is a row with the same uid as the found row `m`.
const SAME: &str = "f.session_id = m.session_id AND f.message_uid = m.message_uid";

impl Projection {
    fn time(&self) -> (String, String) {
        let copies = copies();
        let (first, join) = if self.has_index {
            let first = format!(
                "(SELECT CASE WHEN SUM(f.active) <= 1 THEN MIN(f.timestamp) END FROM messages f WHERE {SAME} AND {copies})"
            );
            (first, String::new())
        } else {
            let join = format!(
                " LEFT JOIN (SELECT f.session_id, f.message_uid, MIN(f.timestamp) AS earliest FROM messages f \
                 WHERE {copies} GROUP BY f.session_id, f.message_uid HAVING SUM(f.active) <= 1) clocks \
                 ON clocks.session_id = m.session_id AND clocks.message_uid = m.message_uid"
            );
            ("clocks.earliest".to_owned(), join)
        };
        let copy = is_copy("m");
        let time =
            format!("CASE WHEN {copy} THEN COALESCE({first}, m.timestamp) ELSE m.timestamp END");
        (time, join)
    }

    fn representative(&self) -> String {
        let copies = copies();
        let first = if self.has_index {
            format!("m.id = (SELECT MIN(f.id) FROM messages f WHERE {SAME} AND {copies})")
        } else {
            format!(
                "m.id IN (SELECT MIN(f.id) FROM messages f WHERE {copies} GROUP BY f.session_id, f.message_uid)"
            )
        };
        format!(
            "{for_people} AND (m.active = 1 OR COALESCE(m.display_order, m.id) <= m.id) AND (m.active = 1 OR NOT ({copy}) \
             OR ({first} AND NOT EXISTS (SELECT 1 FROM messages f WHERE {SAME} AND f.active = 1 AND {copies}))) \
             AND {original}",
            for_people = is_for_people("m"),
            copy = is_copy("m"),
            original = is_no_later_copy("m"),
        )
    }
}

fn copies() -> String {
    format!("{} AND {}", is_copy("f"), is_no_later_copy("f"))
}

pub(crate) fn is_for_people(row: &str) -> String {
    format!(
        "COALESCE(json_extract((CASE WHEN json_valid({row}.display_metadata) THEN {row}.display_metadata \
         ELSE json_object() END), '$.model_only'), 0) = 0"
    )
}

/// A row that can be one of the copies of a message.
pub(crate) fn is_copy(row: &str) -> String {
    let for_people = is_for_people(row);
    format!(
        "{row}.message_uid IS NOT NULL AND {row}.message_uid != '' AND {row}._compressed_summary = 0 \
         AND ({row}.active = 1 OR {row}.compacted = 1) AND {for_people} \
         AND instr(COALESCE({row}.display_metadata, ''), 'compaction_inflight_task_restatement') = 0 \
         AND (typeof({row}.content) != 'text' OR instr(substr({row}.content, 1, 353), '[STILL IN PROGRESS') = 0)"
    )
}

/// Not a copy with a small change, for example without the spaces at the ends.
pub(crate) fn is_no_later_copy(row: &str) -> String {
    let for_people = is_for_people("original");
    format!(
        "NOT ({row}.role IN ('tool', 'user', 'assistant') AND {row}.message_uid IS NOT NULL AND {row}.message_uid != '' \
         AND EXISTS (SELECT 1 FROM messages AS original WHERE original.session_id = {row}.session_id \
         AND original.timestamp = {row}.timestamp AND original.message_uid = {row}.message_uid \
         AND original.role = {row}.role AND original.active = 0 AND original.compacted = 1 \
         AND +original.display_order < {row}.display_order AND {for_people} AND (original.role = 'tool' \
         OR (original.display_kind IS {row}.display_kind AND original.display_kind IS NOT 'steer' \
         AND original._compressed_summary = 0 AND {row}._compressed_summary = 0 AND original.tool_calls IS NULL \
         AND {row}.tool_calls IS NULL AND original.content != {row}.content AND trim(original.content, \
         char(9,10,11,12,13,28,29,30,31,32,133,160,5760,8192,8193,8194,8195,8196,8197,8198,8199,8200,8201,8202,8232,8233,\
         8239,8287,12288)) = {row}.content))))"
    )
}
