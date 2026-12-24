//! The saved answers of the Responses API: a client continues a chat with `previous_response_id`.
//!
//! An old answer goes away when there are too many. The name of a request with an `Idempotency-Key` stays longer, so
//! that the same request never runs two times.

use std::{
    collections::HashMap,
    fs::{self, Permissions},
    io::ErrorKind,
    os::unix::fs::PermissionsExt,
    path::{Path, PathBuf},
    time::Duration,
};

use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior, params,
};
use serde_json::{Map, Value, json};

use super::{
    database::{Problem, loaded, open, without_tuples},
    identity::durable_response_id,
};
use crate::gateway::{
    profiles::http::{Halt, finish, is_a, or_python, refusal},
    python::{NoValue, json_dumps, parse},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{HermesPath, Object, Plain, Tuple},
    },
};

const PATH: &str = "_db_path";
const MOST: &str = "_max_size";
const MOST_NAMES: &str = "_max_identities";
const NAMES_FOR_ONE: &str = "gateway.platforms.api_server_response_store:IDENTITY_RETENTION_FACTOR";
const NOW: &str = "time:time()";
/// The agent marks the rows of a running turn with these names.
const LIVE_KEYS: [&str; 2] = ["_merged_turn_spans", "_turn_token"];
const NEEDS: &[&str] = &[PATH, MOST, MOST_NAMES, NAMES_FOR_ONE, NOW];
/// The same for a function that gets the store as an argument.
const OF_ARGUMENT: &str = ".store.";
const NEEDS_OF_ARGUMENT: &[&str] = &[
    ".store._db_path",
    ".store._max_size",
    ".store._max_identities",
    NAMES_FOR_ONE,
    NOW,
];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_response_store:_without_live_turn_keys",
        &[],
        |call| {
            let Plain(Value::Object(data)) = call.get("data")? else {
                return None;
            };
            Some(Plain(without_live_keys(data).into()).into())
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.get",
        NEEDS,
        |call| {
            let id: String = call.get("response_id")?;
            change(call, |store| {
                store.answer(&id).map(|text| text.map(|text| loaded(&text)))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.put",
        NEEDS,
        |call| {
            let id: String = call.get("response_id")?;
            let text = text(call.get("data")?)?;
            change(call, |store| store.put(&id, &text))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.bind_request_key",
        NEEDS,
        |call| {
            let (key, sum): (String, String) = (call.get("key")?, call.get("fingerprint")?);
            let Plain(model) = call.get("model")?;
            change(call, |store| store.reserve(&key, &sum, &model))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.request_model",
        NEEDS,
        |call| {
            let key: String = call.get("key")?;
            let Plain(fallback) = call.get("fallback")?;
            change(call, |store| store.model(&key, &fallback))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.output_index",
        NEEDS,
        |call| {
            let (key, item): (String, String) = (call.get("key")?, call.get("item_id")?);
            change(call, |store| Ok(store.place(&key, &item)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.order_output",
        NEEDS,
        |call| {
            let key: String = call.get("key")?;
            let items: Vec<Plain> = call.get("items")?;
            let mut names = Vec::new();
            for Plain(item) in &items {
                names.push(item.get("id")?.as_str()?.to_owned());
            }
            change(call, |store| {
                let mut placed = Vec::new();
                for (name, item) in names.iter().zip(items) {
                    placed.push((store.place(&key, name)?, item));
                }
                placed.sort_by_key(|(place, _)| *place);
                let items = placed.into_iter().map(|(_, item)| Value::from(item));
                Ok(items.collect::<Vec<_>>())
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.request_created_at",
        NEEDS,
        |call| {
            let key: String = call.get("key")?;
            let query = "SELECT created_at FROM response_keys WHERE request_key=?";
            change(call, |store| Ok(store.one::<i64>(query, &key)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.request_key_matches",
        NEEDS,
        |call| {
            let (key, sum): (String, String) = (call.get("key")?, call.get("fingerprint")?);
            change(call, |store| {
                let saved = store.fingerprint(&key)?;
                Ok(saved.is_none_or(|saved| saved == sum))
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.request_admission",
        NEEDS,
        |call| {
            let key: String = call.get("key")?;
            change(call, |store| Ok(store.admission(&key)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.bind_request_admission",
        NEEDS,
        |call| {
            let (key, id): (String, String) = (call.get("key")?, call.get("admission_id")?);
            change(call, |store| store.bind(&key, &id))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.forget_unadmitted_request",
        NEEDS,
        |call| {
            let key: String = call.get("key")?;
            change(call, |store| Ok(store.forget_refused(&key)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.delete",
        NEEDS,
        |call| {
            let id: String = call.get("response_id")?;
            change(call, |store| store.delete(&id))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.get_conversation",
        NEEDS,
        |call| {
            let name: String = call.get("name")?;
            let query = "SELECT response_id FROM conversations WHERE name = ?";
            change(call, |store| Ok(store.one::<String>(query, &name)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.set_conversation",
        NEEDS,
        |call| {
            let (name, id): (String, String) = (call.get("name")?, call.get("response_id")?);
            change(call, |store| Ok(store.name(&name, &id)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore.__len__",
        NEEDS,
        |call| change(call, |store| Ok(store.count()?)),
    ),
    // The next three are for the start, when the rows can be from an older version.
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore._mark_settled",
        NEEDS,
        |call| {
            let which: String = call.get("selector")?;
            let Tuple { items: keys } = call.get::<Tuple<Vec<String>>>("params")?;
            let key = match (which.as_str(), keys.as_slice()) {
                ("1", []) => None,
                ("request_key = ?", [key]) => Some(key.as_str()),
                _ => return None,
            };
            change(call, |store| Ok(store.settle(key)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore._settle_terminal_admissions",
        NEEDS,
        |call| {
            let at: Option<f64> = call.get("at")?;
            change(call, |store| Ok(store.settle_finished(at)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_response_store:ResponseStore._evict_and_commit",
        NEEDS,
        |call| {
            change(call, |store| {
                store.remove_old()?;
                Ok(())
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_openai_routes:_store_nonstream_response",
        NEEDS_OF_ARGUMENT,
        |call| {
            let new = Saved::read(call.get("snapshot")?)?;
            let replay = Saved::read(call.get("replay_record")?)?;
            let chat: Option<String> = call.get("conversation")?;
            let is_replay: bool = call.get("terminal_replay")?;
            change_in(call, OF_ARGUMENT, |store| {
                if let Saved::Pair(id, text) = &new {
                    // An answer that comes again does not take the chat back to an older place.
                    let query = "SELECT response_id FROM conversations WHERE name = ?";
                    let chat = chat.filter(|chat| !chat.is_empty());
                    let is_newest = match &chat {
                        Some(chat) if is_replay => store
                            .one::<String>(query, chat)?
                            .is_none_or(|newest| newest == *id),
                        _ => true,
                    };
                    store.put(id, text)?;
                    if let Some(chat) = chat.filter(|_| is_newest) {
                        store.name(&chat, id)?;
                    }
                }
                if let Saved::Pair(id, text) = &replay {
                    store.put(id, text)?;
                }
                Ok(())
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_response_store:ResponseStore._tighten_file_permissions",
        &[],
        |call| Box::pin(async move { finish(close_to_others(&call).await) }),
    ),
];

/// An answer that goes into the database.
enum Saved {
    Nothing,
    /// The name of the answer and its text.
    Pair(String, String),
}

impl Saved {
    fn read(pair: Value) -> Option<Self> {
        if pair.is_null() {
            return Some(Self::Nothing);
        }
        let Tuple { items: (id, data) } =
            serde_json::from_value::<Tuple<(String, Value)>>(pair).ok()?;
        Some(Self::Pair(id, text(data)?))
    }
}

/// The JSON text of an answer. `None` is an answer that only Python can write.
fn text(data: Value) -> Option<String> {
    let Value::Object(data) = without_tuples(data)? else {
        return None;
    };
    json_dumps(&without_live_keys(data)).ok()
}

/// Makes the files of the database private before `SQLite` opens them. An error means that they are not private, and then
/// the answers stay in the memory.
async fn close_to_others(call: &Call) -> Result<Value, Halt> {
    let HermesPath { path } = or_python(call.get("path"))?;
    let close = "gateway.platforms.api_server_response_store:secure_db_files";
    let close = Live::name(call, close);
    let log = json!({"best_effort_log": Object::name("gateway.platforms.api_server:logger")});
    let mut new = log.clone();
    new["create_main"] = true.into();
    let args = [Object::argument("path")];
    if let Err(error) = close.call_named::<Value>("", &args, new).await {
        if !is_a(call, &error, Object::name("builtins:OSError")).await {
            return Err(error.into());
        }
        // The new file can fail before the others are done.
        close.call_named::<Value>("", args, log).await?;
    }
    let near = |end: &str| {
        let mut name = path.clone().into_os_string();
        name.push(end);
        PathBuf::from(name)
    };
    let journal = near("-journal");
    let is_file = |path: &Path| fs::symlink_metadata(path).map(|about| about.is_file());
    let close = is_file(&journal).and_then(|is_file| {
        let only_owner = Permissions::from_mode(0o600);
        if is_file {
            fs::set_permissions(&journal, only_owner)?;
        }
        Ok(())
    });
    if let Err(error) = close
        && error.kind() != ErrorKind::NotFound
    {
        tracing::debug!("Failed to restrict response store journal permissions: {error}");
    }
    for end in ["", "-wal", "-shm", "-journal"] {
        let file = near(end);
        let about = match fs::symlink_metadata(&file) {
            Err(error) if error.kind() == ErrorKind::NotFound && !end.is_empty() => continue,
            about => about.map_err(|error| HermesError::os(&error))?,
        };
        if !about.is_file() || about.permissions().mode() & 0o077 != 0 {
            let text = format!(
                "Expected owner-only response store file: {}",
                file.display()
            );
            return Err(HermesError::new("builtins:PermissionError", text).into());
        }
    }
    Ok(Value::Null)
}

/// Runs one change. It is saved as a whole, or not at all. `None` is a store that is only in the memory of Python.
fn change<T: Into<Value>>(
    call: &Call,
    work: impl FnOnce(&Store<'_>) -> Result<T, Problem>,
) -> Option<Answer> {
    change_in(call, "", work)
}

/// The same for a store that is not the object of the function.
fn change_in<T: Into<Value>>(
    call: &Call,
    of: &str,
    work: impl FnOnce(&Store<'_>) -> Result<T, Problem>,
) -> Option<Answer> {
    let path: PathBuf = call.need::<Option<PathBuf>>(&format!("{of}{PATH}"))??;
    let most: i64 = call.need(&format!("{of}{MOST}"))?;
    let most_names: Option<i64> = call.need(&format!("{of}{MOST_NAMES}"))?;
    let factor: i64 = call.need(NAMES_FOR_ONE)?;
    // `gateway.platforms.api_server_response_store:ResponseStore._identity_bound` of Hermes.
    let limits = Limits {
        answers: most,
        names: most_names
            .filter(|most| *most != 0)
            .unwrap_or(factor * most),
    };
    let run = || -> Result<T, Problem> {
        let mut base = open(&path, Duration::from_secs(5))?;
        let store = Store {
            change: base.transaction_with_behavior(TransactionBehavior::Immediate)?,
            home: path.parent().unwrap_or(&path),
            limits,
            now: call.need(NOW).unwrap_or_default(),
        };
        let result = work(&store)?;
        store.change.commit()?;
        Ok(result)
    };
    match run() {
        Ok(value) => Some(value.into().into()),
        Err(problem) => problem.answer(),
    }
}

/// The answer without the marks of the running turn. They are only for the memory.
fn without_live_keys(data: Map<String, Value>) -> Map<String, Value> {
    let clean = |value| match value {
        Value::Array(rows) => {
            let rows = rows.into_iter().map(|mut row| {
                if let Value::Object(row) = &mut row {
                    row.retain(|name, _| !LIVE_KEYS.contains(&name.as_str()));
                }
                row
            });
            rows.collect()
        }
        other => other,
    };
    data.into_iter()
        .map(|(name, value)| (name, clean(value)))
        .collect()
}

#[derive(Clone, Copy)]
struct Limits {
    answers: i64,
    names: i64,
}

/// The database `response_store.db` in one change.
struct Store<'a> {
    change: Transaction<'a>,
    home: &'a Path,
    limits: Limits,
    now: f64,
}

/// The names of requests have this start among the answers.
const REPLAY: &str = "idem:";

impl Store<'_> {
    fn one<T: rusqlite::types::FromSql>(
        &self,
        query: &str,
        key: &str,
    ) -> rusqlite::Result<Option<T>> {
        let row = self.change.query_row(query, [key], |row| row.get(0));
        row.optional()
    }

    /// The saved answer. A broken one goes away.
    fn answer(&self, id: &str) -> Result<Option<String>, Problem> {
        let query = "SELECT data FROM responses WHERE response_id = ?";
        let Some(text) = self.one::<String>(query, id)? else {
            return Ok(None);
        };
        if parse(&text) == Err(NoValue::Broken) {
            tracing::warn!("Corrupted JSON in response store for id={id}, evicting entry");
            let remove = "DELETE FROM responses WHERE response_id = ?";
            self.change.execute(remove, [id])?;
            return Ok(None);
        }
        let used = "UPDATE responses SET accessed_at = ? WHERE response_id = ?";
        self.change.execute(used, params![self.now, id])?;
        Ok(Some(text))
    }

    fn put(&self, id: &str, text: &str) -> Result<(), Problem> {
        let is_replay = id.starts_with(REPLAY);
        // The first answer to a request counts.
        let how = if is_replay { "IGNORE" } else { "REPLACE" };
        let add = format!(
            "INSERT OR {how} INTO responses (response_id, data, accessed_at) VALUES (?, ?, ?)"
        );
        self.change.execute(&add, params![id, text, self.now])?;
        if is_replay {
            self.settle(Some(id))?;
        }
        self.remove_old()
    }

    /// The end of a request is saved, so its name can become old. `None` looks at all requests.
    fn settle(&self, key: Option<&str>) -> rusqlite::Result<()> {
        const ANSWER: &str = "json_extract(CASE WHEN json_valid(data) THEN data END, '$.response";
        let settle = format!(
            "UPDATE response_keys SET settled_at=?1, response_id=(SELECT {ANSWER}.id') FROM responses \
             WHERE responses.response_id=request_key) WHERE settled_at IS NULL AND (?2 IS NULL OR request_key = ?2) AND EXISTS \
             (SELECT 1 FROM responses WHERE responses.response_id=request_key AND {ANSWER}') IS NOT NULL)"
        );
        self.change
            .execute(&settle, params![self.now, key])
            .map(drop)
    }

    /// Settles each name whose turn is over, also when nobody saved the answer. For example, the client went away. Without
    /// a time, the name is as old as the request.
    fn settle_finished(&self, at: Option<f64>) -> rusqlite::Result<()> {
        let query = "SELECT a.admission_id, k.request_key FROM response_keys k JOIN response_admissions a ON \
                     a.request_key=k.request_key WHERE k.settled_at IS NULL";
        let mut query = self.change.prepare(query)?;
        let open = query.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        let open: HashMap<String, String> = open.collect::<rusqlite::Result<_>>()?;
        let path = self.home.join("state.db");
        if open.is_empty() || !path.exists() {
            return Ok(());
        }
        let finished = match finished(&path, open.keys()) {
            Ok(finished) => finished,
            Err(error) => {
                // Nothing shows that a turn is over, so each name stays.
                tracing::debug!(
                    "Responses identity settlement skipped: the store of {} is unreadable: {error}",
                    self.home.display()
                );
                return Ok(());
            }
        };
        let mut settle = self.change.prepare(
            "UPDATE response_keys SET settled_at=COALESCE(?, created_at), response_id=COALESCE(response_id, ?) WHERE \
             request_key=? AND settled_at IS NULL",
        )?;
        for key in finished.iter().filter_map(|id| open.get(id)) {
            settle.execute(params![at, durable_response_id(key), key])?;
        }
        Ok(())
    }

    fn remove_old(&self) -> Result<(), Problem> {
        let too_many = self.count()? - self.limits.answers;
        if too_many > 0 {
            let mut old = self
                .change
                .prepare("SELECT response_id FROM responses ORDER BY accessed_at ASC LIMIT ?")?;
            let old = old.query_map([too_many], |row| row.get::<_, String>(0))?;
            for id in old.collect::<rusqlite::Result<Vec<_>>>()? {
                self.remove_answer(&id)?;
            }
        }
        self.settle_finished(Some(self.now))?;
        let names = "SELECT COUNT(*) FROM response_keys WHERE settled_at IS NOT NULL";
        let names: i64 = self.change.query_row(names, [], |row| row.get(0))?;
        let too_many = names - self.limits.names;
        if too_many > 0 {
            self.forget("1 ORDER BY settled_at, rowid LIMIT ?", too_many)?;
            // Somebody who still watched an old request can have added rows for it.
            for table in ["response_output_order", "response_admissions"] {
                let remove = format!(
                    "DELETE FROM {table} WHERE request_key NOT IN (SELECT request_key FROM response_keys)"
                );
                self.change.execute(&remove, [])?;
            }
        }
        Ok(())
    }

    /// Removes an answer, with the chats that continue it.
    fn remove_answer(&self, id: &str) -> rusqlite::Result<bool> {
        let chats = "DELETE FROM conversations WHERE response_id = ?";
        self.change.execute(chats, [id])?;
        let answer = "DELETE FROM responses WHERE response_id = ?";
        Ok(self.change.execute(answer, [id])? > 0)
    }

    /// Removes settled names from each table.
    /// `gateway.platforms.api_server_response_store:ResponseStore._forget_identities` of Hermes.
    fn forget(&self, which: &str, value: impl rusqlite::ToSql) -> rusqlite::Result<bool> {
        let keys = format!(
            "SELECT request_key FROM response_keys WHERE settled_at IS NOT NULL AND {which}"
        );
        for (table, column) in [
            ("response_output_order", "request_key"),
            ("response_admissions", "request_key"),
            ("responses", "response_id"),
        ] {
            let remove = format!("DELETE FROM {table} WHERE {column} IN ({keys})");
            self.change.execute(&remove, [&value])?;
        }
        // This table comes last, because the query reads it.
        let remove = format!("DELETE FROM response_keys WHERE request_key IN ({keys})");
        Ok(self.change.execute(&remove, [&value])? > 0)
    }

    /// Keeps the name of a request before it runs. The result says whether it is the same request as before.
    fn reserve(&self, key: &str, sum: &str, model: &Value) -> Result<bool, Problem> {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "Hermes saves whole seconds"
        )]
        let now = self.now as i64;
        self.change.execute(
            "INSERT OR IGNORE INTO response_keys (request_key,fingerprint,created_at,model_json) VALUES (?,?,?,?)",
            params![key, sum, now, json_dumps(model)?],
        )?;
        Ok(self.fingerprint(key)?.is_some_and(|saved| saved == sum))
    }

    fn fingerprint(&self, key: &str) -> rusqlite::Result<Option<String>> {
        let query = "SELECT fingerprint FROM response_keys WHERE request_key=?";
        self.one(query, key)
    }

    /// The name of the model at the first request.
    fn model(&self, key: &str, fallback: &Value) -> Result<Value, Problem> {
        // An older version did not save it.
        self.change.execute(
            "UPDATE response_keys SET model_json=? WHERE request_key=? AND model_json IS NULL",
            params![json_dumps(fallback)?, key],
        )?;
        let query = "SELECT model_json FROM response_keys WHERE request_key=?";
        let saved: Option<String> = self.one(query, key)?;
        Ok(saved.map_or_else(|| Plain(fallback.clone()).into(), |text| loaded(&text)))
    }

    /// The place of an item in the answer. It is the same for each client that watches the request.
    fn place(&self, key: &str, item: &str) -> rusqlite::Result<i64> {
        self.change.execute(
            "INSERT OR IGNORE INTO response_output_order (request_key,item_id,output_index) SELECT \
             ?1,?2,COALESCE(MAX(output_index)+1,0) FROM response_output_order WHERE request_key=?1",
            [key, item],
        )?;
        let query =
            "SELECT output_index FROM response_output_order WHERE request_key=? AND item_id=?";
        self.change.query_row(query, [key, item], |row| row.get(0))
    }

    /// The message in the queue of the gateway that belongs to a request.
    fn admission(&self, key: &str) -> rusqlite::Result<Option<String>> {
        let query = "SELECT admission_id FROM response_admissions WHERE request_key=?";
        self.one(query, key)
    }

    fn bind(&self, key: &str, id: &str) -> Result<(), Problem> {
        let add = "INSERT OR IGNORE INTO response_admissions VALUES (?,?)";
        self.change.execute(add, [key, id])?;
        if self.admission(key)?.as_deref() == Some(id) {
            return Ok(());
        }
        Err(refusal("admission_conflict", None, None).into())
    }

    fn forget_refused(&self, key: &str) -> rusqlite::Result<()> {
        let remove = "DELETE FROM response_keys WHERE request_key=?1 AND NOT EXISTS (SELECT 1 FROM \
                      response_admissions WHERE request_key=?1)";
        self.change.execute(remove, [key]).map(drop)
    }

    fn delete(&self, id: &str) -> Result<bool, Problem> {
        let is_found = self.remove_answer(id)?;
        self.settle_finished(Some(self.now))?;
        Ok(self.forget("response_id = ?", id)? || is_found)
    }

    fn name(&self, name: &str, id: &str) -> rusqlite::Result<()> {
        let add = "INSERT OR REPLACE INTO conversations (name, response_id) VALUES (?, ?)";
        self.change.execute(add, [name, id]).map(drop)
    }

    fn count(&self) -> rusqlite::Result<i64> {
        self.change
            .query_row("SELECT COUNT(*) FROM responses", [], |row| row.get(0))
    }
}

/// The messages of the queue that are over. An old one is only a note in `state_meta`.
fn finished<'a>(
    path: &Path,
    ids: impl ExactSizeIterator<Item = &'a String> + Clone,
) -> rusqlite::Result<Vec<String>> {
    const NOTE: &str = "gateway.terminal_admission.v1.";
    let base = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    base.busy_timeout(Duration::from_secs(5))?;
    let mut finished = Vec::new();
    let mut live = base.prepare(
        "SELECT admission_id FROM session_admissions WHERE status='terminal' AND admission_id = ?",
    )?;
    let mut old = base.prepare("SELECT key FROM state_meta WHERE key = ?")?;
    for id in ids {
        if live.exists([id])? || old.exists([format!("{NOTE}{id}")])? {
            finished.push(id.clone());
        }
    }
    Ok(finished)
}
