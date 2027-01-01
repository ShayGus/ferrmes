//! `response_store.db`: the responses that a later one can go on from, the chats that programs named, and the requests
//! with an `Idempotency-Key`. The same request with the same key gets the same response, also after a restart.
//!
//! The tables and the statements are those of `gateway/platforms/api_server_response_store.py` and
//! `api_server_response_identity.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{collections::HashMap, path::Path};

use ferrmes_channels::ascii_json;
use ferrmes_storage::{DatabaseSettings, StoreError, make_private_first, open_small};
use ferrmes_tools::json_fmt::{compact_ascii_json, json_loads, sha256_hex};
use ferrmes_types::Json;
use rusqlite::{
    Connection, OptionalExtension as _, Params, Transaction, TransactionBehavior, params,
    params_from_iter,
};
use serde_json::{Map, Value, json};
use tracing::warn;

use super::{LOG, turns::now};

const NAME: &str = "response_store.db";
/// How many responses the file keeps.
const MOST_RESPONSES: i64 = 100;
/// How many answered requests with a key the file keeps.
const MOST_KEYS: i64 = 10 * MOST_RESPONSES;

/// The answer in a saved record. A damaged record has none.
const ANSWER: &str = "json_extract(CASE WHEN json_valid(data) THEN data END, '$.response";

const TABLES: [&str; 5] = [
    "CREATE TABLE IF NOT EXISTS responses (response_id TEXT PRIMARY KEY, data TEXT NOT NULL, accessed_at REAL NOT NULL)",
    "CREATE TABLE IF NOT EXISTS conversations (name TEXT PRIMARY KEY, response_id TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS response_keys (request_key TEXT PRIMARY KEY, fingerprint TEXT NOT NULL, created_at INTEGER \
     NOT NULL)",
    "CREATE TABLE IF NOT EXISTS response_admissions (request_key TEXT PRIMARY KEY, admission_id TEXT NOT NULL)",
    "CREATE TABLE IF NOT EXISTS response_output_order (request_key TEXT NOT NULL, item_id TEXT NOT NULL, output_index \
     INTEGER NOT NULL, PRIMARY KEY(request_key,item_id), UNIQUE(request_key,output_index))",
];
/// Columns of `response_keys` that came after the first version of the table.
const LATER_COLUMNS: [(&str, &str); 3] = [
    ("model_json", "TEXT"),
    ("settled_at", "REAL"),
    ("response_id", "TEXT"),
];
const INDEXES: [&str; 2] = [
    "CREATE INDEX IF NOT EXISTS response_keys_settled ON response_keys(settled_at)",
    "CREATE INDEX IF NOT EXISTS response_keys_response ON response_keys(response_id)",
];

/// The marker at the start of the name of a request with a key.
pub(super) const KEYED: &str = "idem:";

/// Says which of these accepted requests ended. `None`: nobody knows.
pub(super) type Ended = Box<dyn Fn(Vec<String>) -> Option<Vec<String>> + Send>;

/// The file. Its user holds it for one whole unit of work.
pub(super) struct Responses {
    conn: Connection,
    /// `None`: the responses live in the memory of this program.
    ended: Option<Ended>,
    most_kept: i64,
    most_keys: i64,
}

/// A response with what a later one needs to go on from it.
#[derive(Clone, Debug)]
pub(super) struct Snapshot {
    pub(super) id: String,
    pub(super) data: Value,
    /// The name of the chat that gets this response as its newest one.
    pub(super) conversation: Option<String>,
    /// The request had its answer before. Then the chat can be further already.
    pub(super) is_replay: bool,
}

/// The id of the response to a request with a key.
pub(super) fn durable_response_id(request_key: &str) -> String {
    format!("resp_{}", &sha256_hex(request_key)[..28])
}

/// Gives each part of a response an id that a repeated request gives it too.
#[derive(Default)]
pub(super) struct ItemIds(HashMap<(String, Option<String>, bool), u64>);

impl ItemIds {
    /// `next_item_id`
    pub(super) fn next(
        &mut self,
        response: &str,
        kind: &str,
        call: Option<&str>,
        is_commentary: bool,
    ) -> String {
        let key = (kind.to_owned(), call.map(str::to_owned), is_commentary);
        let count = self.0.entry(key).or_default();
        let parts = json!([response, kind, call, is_commentary, *count]);
        *count += 1;
        let digest = sha256_hex(&compact_ascii_json(&Json::from(parts)));
        let prefix = match kind {
            "function_call" => "fc",
            "function_call_output" => "fco",
            "reasoning" => "rs",
            _ => "msg",
        };
        format!("{prefix}_{}", &digest[..24])
    }

    /// Names all parts of a response anew (`identify_output`).
    pub(super) fn name_all(response: &str, items: &mut [Value]) {
        let mut ids = Self::default();
        for item in items {
            let kind = item["type"].as_str().unwrap_or_default();
            let id = ids.next(
                response,
                kind,
                item["call_id"].as_str(),
                item["phase"] == "commentary",
            );
            item["id"] = id.into();
        }
    }
}

/// Whether a record has the answer to its request.
pub(super) fn is_settled(record: &Map<String, Value>) -> bool {
    record
        .get("response")
        .is_some_and(|answer| !answer.is_null())
}

impl Responses {
    /// Opens the file. If this is not possible, the responses live in the memory of this program.
    pub(super) fn open(
        home: &Path,
        settings: &DatabaseSettings,
        ended: Ended,
    ) -> Result<Self, StoreError> {
        let opened = make_private_first(&home.join(NAME))
            .and_then(|path| open_small(&path, NAME, settings))
            .and_then(|conn| Ok(Self::with(conn, Some(ended))?));
        opened.or_else(|problem| {
            if !problem.is_of_opening() {
                return Err(problem);
            }
            warn!(
                target: LOG,
                "Could not prepare or open response_store.db ({}). Using memory only: prior responses are unavailable \
                 and new ones will not survive a restart.",
                problem.name_in_python()
            );
            Ok(Self::with(Connection::open_in_memory()?, None)?)
        })
    }

    fn with(conn: Connection, ended: Option<Ended>) -> rusqlite::Result<Self> {
        for table in TABLES {
            conn.execute(table, [])?;
        }
        for (column, kind) in LATER_COLUMNS {
            if !conn.column_exists(None, "response_keys", column)? {
                let add = format!("ALTER TABLE response_keys ADD COLUMN {column} {kind}");
                conn.execute(&add, [])?;
            }
        }
        for index in INDEXES {
            conn.execute(index, [])?;
        }
        let responses = Self {
            conn,
            ended,
            most_kept: MOST_RESPONSES,
            most_keys: MOST_KEYS,
        };
        responses.change(|| {
            responses.mark_settled("1", [now()])?;
            responses.settle_ended(None)?;
            responses.evict()
        })?;
        Ok(responses)
    }

    /// Makes one change out of several statements.
    fn change<T>(&self, work: impl FnOnce() -> rusqlite::Result<T>) -> rusqlite::Result<T> {
        let change = Transaction::new_unchecked(&self.conn, TransactionBehavior::Immediate)?;
        let done = work()?;
        change.commit()?;
        Ok(done)
    }

    fn text(&self, query: &str, key: &str) -> rusqlite::Result<Option<String>> {
        let mut query = self.conn.prepare_cached(query)?;
        query.query_row([key], |row| row.get(0)).optional()
    }

    /// A saved response or the record of a request with a key.
    pub(super) fn get(&self, id: &str) -> rusqlite::Result<Option<Map<String, Value>>> {
        let Some(data) = self.text("SELECT data FROM responses WHERE response_id = ?", id)? else {
            return Ok(None);
        };
        self.conn.execute(
            "UPDATE responses SET accessed_at = ? WHERE response_id = ?",
            params![now(), id],
        )?;
        if let Ok(Value::Object(data)) = json_loads(&data) {
            return Ok(Some(data));
        }
        warn!(target: LOG, "Corrupted JSON in response store for id={id}, evicting entry");
        self.conn
            .execute("DELETE FROM responses WHERE response_id = ?", [id])?;
        Ok(None)
    }

    /// Saves a response, or the record of a request with a key. The first record of a request stays.
    pub(super) fn put(&self, id: &str, data: &Value) -> rusqlite::Result<()> {
        let is_record = id.starts_with(KEYED);
        let insert = if is_record {
            "INSERT OR IGNORE"
        } else {
            "INSERT OR REPLACE"
        };
        self.change(|| {
            self.conn.execute(
                &format!(
                    "{insert} INTO responses (response_id, data, accessed_at) VALUES (?, ?, ?)"
                ),
                params![id, ascii_json(data), now()],
            )?;
            if is_record {
                self.mark_settled("request_key = ?", params![now(), id])?;
            }
            self.evict()
        })
    }

    /// A request whose record has its answer can go away when there are too many.
    fn mark_settled(&self, selector: &str, values: impl Params) -> rusqlite::Result<()> {
        self.conn.execute(
            &format!(
                "UPDATE response_keys SET settled_at=?, response_id=(SELECT {ANSWER}.id') FROM responses
                 WHERE responses.response_id=request_key) WHERE settled_at IS NULL AND {selector}
                 AND EXISTS (SELECT 1 FROM responses WHERE responses.response_id=request_key AND {ANSWER}') IS NOT NULL)"
            ),
            values,
        )?;
        Ok(())
    }

    /// The same for a request that ended in `state.db` and has no record, because its caller went away. `None`: the time
    /// of the request counts.
    fn settle_ended(&self, at: Option<f64>) -> rusqlite::Result<()> {
        let Some(ended) = &self.ended else {
            return Ok(());
        };
        let mut query = self.conn.prepare_cached(
            "SELECT a.admission_id, k.request_key FROM response_keys k JOIN response_admissions a
             ON a.request_key=k.request_key WHERE k.settled_at IS NULL",
        )?;
        let open = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let open: HashMap<String, String> = open.collect::<rusqlite::Result<_>>()?;
        if open.is_empty() {
            return Ok(());
        }
        let ended = ended(open.keys().cloned().collect()).unwrap_or_default();
        for key in ended.iter().filter_map(|admission| open.get(admission)) {
            self.conn.execute(
                "UPDATE response_keys SET settled_at=COALESCE(?, created_at), response_id=COALESCE(response_id, ?)
                 WHERE request_key=? AND settled_at IS NULL",
                params![at, durable_response_id(key), key],
            )?;
        }
        Ok(())
    }

    /// Forgets answered requests. Returns how many.
    fn forget_keys(&self, selector: &str, value: &dyn rusqlite::ToSql) -> rusqlite::Result<usize> {
        let keys = format!(
            "SELECT request_key FROM response_keys WHERE settled_at IS NOT NULL AND {selector}"
        );
        for (table, column) in [
            ("response_output_order", "request_key"),
            ("response_admissions", "request_key"),
            ("responses", "response_id"),
        ] {
            self.conn.execute(
                &format!("DELETE FROM {table} WHERE {column} IN ({keys})"),
                [value],
            )?;
        }
        self.conn.execute(
            &format!("DELETE FROM response_keys WHERE request_key IN ({keys})"),
            [value],
        )
    }

    fn count(&self, rows: &str) -> rusqlite::Result<i64> {
        let count = format!("SELECT COUNT(*) FROM {rows}");
        self.conn.query_row(&count, [], |row| row.get(0))
    }

    /// Forgets the oldest responses and requests when there are too many.
    fn evict(&self) -> rusqlite::Result<()> {
        let excess = self.count("responses")? - self.most_kept;
        if excess > 0 {
            let mut query = self.conn.prepare_cached(
                "SELECT response_id FROM responses ORDER BY accessed_at ASC LIMIT ?",
            )?;
            let old = query.query_map([excess], |row| row.get(0))?;
            let old: Vec<String> = old.collect::<rusqlite::Result<_>>()?;
            let places = vec!["?"; old.len()].join(",");
            for table in ["conversations", "responses"] {
                self.conn.execute(
                    &format!("DELETE FROM {table} WHERE response_id IN ({places})"),
                    params_from_iter(&old),
                )?;
            }
        }
        self.settle_ended(Some(now()))?;
        let excess = self.count("response_keys WHERE settled_at IS NOT NULL")? - self.most_keys;
        if excess > 0 {
            self.forget_keys("1 ORDER BY settled_at, rowid LIMIT ?", &excess)?;
            // Somebody who still watches a forgotten request can have made new rows.
            for table in ["response_output_order", "response_admissions"] {
                let orphans = format!(
                    "DELETE FROM {table} WHERE request_key NOT IN (SELECT request_key FROM response_keys)"
                );
                self.conn.execute(&orphans, [])?;
            }
        }
        Ok(())
    }

    /// Gives the key to this request before it can run. `false`: another request has the key.
    pub(super) fn bind_request_key(
        &self,
        key: &str,
        fingerprint: &str,
        model: &Value,
    ) -> rusqlite::Result<bool> {
        #[expect(clippy::cast_possible_truncation, reason = "whole seconds")]
        let created = now() as i64;
        self.conn.execute(
            "INSERT OR IGNORE INTO response_keys (request_key,fingerprint,created_at,model_json) VALUES (?,?,?,?)",
            params![key, fingerprint, created, ascii_json(model)],
        )?;
        self.request_key_matches(key, fingerprint)
    }

    /// The name of the model in the first request with this key.
    pub(super) fn request_model(&self, key: &str, fallback: Value) -> rusqlite::Result<Value> {
        self.conn.execute(
            "UPDATE response_keys SET model_json=? WHERE request_key=? AND model_json IS NULL",
            params![ascii_json(&fallback), key],
        )?;
        let query = "SELECT model_json FROM response_keys WHERE request_key=?";
        let model = self.text(query, key)?;
        Ok(model
            .and_then(|model| json_loads(&model).ok())
            .unwrap_or(fallback))
    }

    /// The place of a part in the response. Each caller that watches the request sees the same one.
    pub(super) fn output_index(&self, key: &str, item: &str) -> rusqlite::Result<u64> {
        self.conn.execute(
            "INSERT OR IGNORE INTO response_output_order (request_key,item_id,output_index)
             SELECT ?,?,COALESCE(MAX(output_index)+1,0) FROM response_output_order WHERE request_key=?",
            [key, item, key],
        )?;
        self.conn.query_row(
            "SELECT output_index FROM response_output_order WHERE request_key=? AND item_id=?",
            [key, item],
            |row| row.get(0),
        )
    }

    /// Puts the parts of a response in the order that its callers saw.
    pub(super) fn order_output(
        &self,
        key: &str,
        items: Vec<Value>,
    ) -> rusqlite::Result<Vec<Value>> {
        let mut placed = Vec::new();
        for item in items {
            let id = item["id"].as_str().unwrap_or_default();
            placed.push((self.output_index(key, id)?, item));
        }
        placed.sort_by_key(|(place, _)| *place);
        Ok(placed.into_iter().map(|(_, item)| item).collect())
    }

    pub(super) fn request_created_at(&self, key: &str) -> rusqlite::Result<Option<i64>> {
        self.conn
            .prepare_cached("SELECT created_at FROM response_keys WHERE request_key=?")?
            .query_row([key], |row| row.get(0))
            .optional()
    }

    /// Whether the key is free or belongs to this request.
    pub(super) fn request_key_matches(
        &self,
        key: &str,
        fingerprint: &str,
    ) -> rusqlite::Result<bool> {
        let query = "SELECT fingerprint FROM response_keys WHERE request_key=?";
        let saved = self.text(query, key)?;
        Ok(saved.is_none_or(|saved| saved == fingerprint))
    }

    /// The accepted request in `state.db`.
    pub(super) fn request_admission(&self, key: &str) -> rusqlite::Result<Option<String>> {
        let query = "SELECT admission_id FROM response_admissions WHERE request_key=?";
        self.text(query, key)
    }

    /// `false`: the key has another one already.
    pub(super) fn bind_request_admission(
        &self,
        key: &str,
        admission: &str,
    ) -> rusqlite::Result<bool> {
        self.conn.execute(
            "INSERT OR IGNORE INTO response_admissions VALUES (?,?)",
            [key, admission],
        )?;
        Ok(self.request_admission(key)?.as_deref() == Some(admission))
    }

    /// Frees the key of a request that nobody accepted.
    pub(super) fn forget_unadmitted_request(&self, key: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "DELETE FROM response_keys WHERE request_key=? AND NOT EXISTS
             (SELECT 1 FROM response_admissions WHERE request_key=?)",
            [key, key],
        )?;
        Ok(())
    }

    /// Deletes a response and the key of its request. `false`: there is none.
    pub(super) fn delete(&self, id: &str) -> rusqlite::Result<bool> {
        self.change(|| {
            self.conn
                .execute("DELETE FROM conversations WHERE response_id = ?", [id])?;
            let deleted = self
                .conn
                .execute("DELETE FROM responses WHERE response_id = ?", [id])?;
            self.settle_ended(Some(now()))?;
            let forgotten = self.forget_keys("response_id = ?", &id)?;
            Ok(deleted + forgotten > 0)
        })
    }

    /// The newest response of a chat that a program named.
    pub(super) fn get_conversation(&self, name: &str) -> rusqlite::Result<Option<String>> {
        let query = "SELECT response_id FROM conversations WHERE name = ?";
        self.text(query, name)
    }

    fn set_conversation(&self, name: &str, response: &str) -> rusqlite::Result<()> {
        self.conn.execute(
            "INSERT OR REPLACE INTO conversations (name, response_id) VALUES (?, ?)",
            [name, response],
        )?;
        Ok(())
    }

    /// Saves a response and makes it the newest one of its chat.
    pub(super) fn save(&self, snapshot: &Snapshot) -> rusqlite::Result<()> {
        let advances = match &snapshot.conversation {
            None => None,
            Some(name) if !snapshot.is_replay => Some(name),
            Some(name) => {
                let newest = self.get_conversation(name)?;
                let is_ours = newest.is_none_or(|newest| newest == snapshot.id);
                is_ours.then_some(name)
            }
        };
        self.put(&snapshot.id, &snapshot.data)?;
        if let Some(name) = advances {
            self.set_conversation(name, &snapshot.id)?;
        }
        Ok(())
    }

    /// Whether the record of the request has its answer.
    pub(super) fn has_answer(&self, key: &str) -> rusqlite::Result<bool> {
        Ok(self.get(key)?.is_some_and(|record| is_settled(&record)))
    }
}
