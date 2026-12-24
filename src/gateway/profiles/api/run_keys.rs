//! The keys of the requests that start a run. A second request with the same key gets the same run.
//!
//! The table has only check sums and the public state of a run, never a request or a secret.

use std::{path::PathBuf, time::Duration};

use rusqlite::{OptionalExtension, Row, Transaction, TransactionBehavior, params};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::database::{Problem, open};
use crate::gateway::{
    profiles::secrets::is_same,
    python::{NoValue, json_dumps_compact, parse, sorted},
    rules::{
        Answer, Call, Rule,
        values::{Plain, Tuple},
    },
};

const PATH: &str = "_db_path";
const KEEP: &str = "RETENTION_SECONDS";
const KEEP_SEEN: &str = "ACKNOWLEDGED_RETENTION_SECONDS";
const LONGEST_GRANT: &str = "gateway.hosted_room_peer:MAX_STATUS_GRANT_TTL_SECONDS";
const NOW: &str = "time:time()";
const NEEDS: &[&str] = &[PATH, KEEP, KEEP_SEEN, LONGEST_GRANT, NOW];

/// A key with this check sum never starts a run.
const CLOSED: &str = "closed";
const FIELDS: &str = "fingerprint, run_id, status_json, owner_pid, owner_started, updated_at";

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore.reserve",
        NEEDS,
        |call| {
            let request = Request::of(call)?;
            let run = Run {
                id: call.get("run_id")?,
                state: call.get::<Plain>("status")?.0,
                owner: call.get::<Option<i64>>("owner_pid")?.unwrap_or_default(),
                owner_started: call
                    .get::<Option<i64>>("owner_started")?
                    .unwrap_or_default(),
                changed: 0.0,
            };
            change(call, |store| store.reserve(&request, run))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore.lookup",
        NEEDS,
        |call| {
            let request = Request::of(call)?;
            change(call, |store| {
                store.keep_key(&request.scope, &request.key, &request.sum, request.until)?;
                store.remove_old()?;
                match store.find(&request.scope, &request.key)? {
                    Some(saved) => saved.outcome(&request.sum),
                    None => Ok(pair("missing", Value::Null)),
                }
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore.find_or_close",
        NEEDS,
        |call| {
            let (scope, key): (String, String) = (call.get("scope")?, call.get("key")?);
            let longest: f64 = call.need(LONGEST_GRANT)?;
            change(call, |store| store.find_or_close(&scope, &key, longest))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore.status_for_run",
        NEEDS,
        |call| {
            let (scope, id): (String, String) = (call.get("scope")?, call.get("run_id")?);
            let until = until(call, "retention_until")?;
            change(call, |store| {
                store.keep_run(&scope, &id, until)?;
                let query =
                    format!("SELECT {FIELDS} FROM run_idempotency WHERE scope=? AND run_id=?");
                let saved = store.change.query_row(&query, [&scope, &id], Saved::read);
                let Some(saved) = saved.optional()? else {
                    return Ok(Value::Null);
                };
                let mut run = saved.run()?;
                run.remove("run_id");
                Ok(Plain(run.into()).into())
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore.extend_retention",
        NEEDS,
        |call| {
            let (scope, id): (String, String) = (call.get("scope")?, call.get("run_id")?);
            let until = until(call, "until")?;
            change(call, |store| Ok(store.keep_run(&scope, &id, until)?))
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore.owns_run",
        NEEDS,
        |call| {
            let (scope, id): (String, String) = (call.get("scope")?, call.get("run_id")?);
            change(call, |store| {
                let query = "SELECT 1 FROM run_idempotency WHERE scope=? AND run_id=?";
                Ok(store.change.prepare(query)?.exists([&scope, &id])?)
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore.update_status",
        NEEDS,
        |call| {
            let id: String = call.get("run_id")?;
            let Plain(state) = call.get("status")?;
            change(call, |store| {
                store.change.execute(
                    "UPDATE run_idempotency SET status_json=?, updated_at=? WHERE run_id=?",
                    params![json_dumps_compact(&sorted(state))?, store.now, id],
                )?;
                Ok(())
            })
        },
    ),
    Rule::plain(
        "gateway.platforms.api_server_run_idempotency:RunIdempotencyStore.forget",
        NEEDS,
        |call| {
            let (scope, key): (String, String) = (call.get("scope")?, call.get("key")?);
            change(call, |store| Ok(store.forget(&scope, &key)?))
        },
    ),
];

/// A time until which a key must stay. Nothing, and a time before 1970, is no such time.
fn until(call: &Call, name: &str) -> Option<f64> {
    let until: Option<f64> = call.get(name)?;
    Some(until.unwrap_or_default().max(0.0))
}

/// Runs one change. It is saved as a whole, or not at all. `None` is a store that is only in the memory of Python.
/// `gateway.platforms.api_server_run_idempotency:RunIdempotencyStore._immediate_txn` of Hermes.
fn change<T: Into<Value>>(
    call: &Call,
    work: impl FnOnce(&Store<'_>) -> Result<T, Problem>,
) -> Option<Answer> {
    let path: PathBuf = call.need::<Option<PathBuf>>(PATH)??;
    let (keep, keep_seen): (f64, f64) = (call.need(KEEP)?, call.need(KEEP_SEEN)?);
    let now: f64 = call.need(NOW)?;
    let run = || -> Result<T, Problem> {
        let mut base = open(&path, Duration::from_secs(30))?;
        let store = Store {
            change: base.transaction_with_behavior(TransactionBehavior::Immediate)?,
            keep,
            keep_seen,
            now,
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

fn pair(outcome: &str, run: Value) -> Value {
    json!(Tuple {
        items: (outcome, run)
    })
}

/// A request that wants to start a run. The scope is the client, and the check sum is of the request.
struct Request {
    scope: String,
    key: String,
    sum: String,
    until: f64,
}

impl Request {
    fn of(call: &Call) -> Option<Self> {
        Some(Self {
            scope: call.get("scope")?,
            key: call.get("key")?,
            sum: call.get("fingerprint")?,
            until: until(call, "retention_until")?,
        })
    }
}

/// The public state of a run, and the program that runs it.
struct Run {
    id: String,
    state: Value,
    owner: i64,
    owner_started: i64,
    changed: f64,
}

impl Run {
    fn fields(self) -> Map<String, Value> {
        let run = json!({
            "run_id": self.id, "status": self.state, "owner_pid": self.owner,
            "owner_started": self.owner_started, "updated_at": self.changed,
        });
        match run {
            Value::Object(fields) => fields,
            _ => Map::new(),
        }
    }
}

/// A row of the table.
struct Saved {
    sum: String,
    state: String,
    run: Run,
}

impl Saved {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            sum: row.get(0)?,
            state: row.get(2)?,
            run: Run {
                id: row.get(1)?,
                state: Value::Null,
                owner: row.get::<_, Option<i64>>(3)?.unwrap_or_default(),
                owner_started: row.get::<_, Option<i64>>(4)?.unwrap_or_default(),
                changed: row.get::<_, Option<f64>>(5)?.unwrap_or_default(),
            },
        })
    }

    /// `gateway.platforms.api_server_run_idempotency:_record` of Hermes.
    fn run(self) -> Result<Map<String, Value>, Problem> {
        let state = parse(&self.state).map_err(|_: NoValue| Problem::OnlyPython)?;
        Ok(Run { state, ..self.run }.fields())
    }

    /// Whether the key belongs to the same request.
    /// `gateway.platforms.api_server_run_idempotency:_outcome` of Hermes.
    fn outcome(self, sum: &str) -> Result<Value, Problem> {
        let is_same = is_same(self.sum.as_bytes(), sum.as_bytes());
        let outcome = if is_same { "reused" } else { "conflict" };
        Ok(pair(outcome, Plain(self.run()?.into()).into()))
    }
}

/// The database `runs_idempotency.db` in one change.
struct Store<'a> {
    change: Transaction<'a>,
    keep: f64,
    keep_seen: f64,
    now: f64,
}

impl Store<'_> {
    fn find(&self, scope: &str, key: &str) -> rusqlite::Result<Option<Saved>> {
        let query =
            format!("SELECT {FIELDS} FROM run_idempotency WHERE scope=? AND idempotency_key=?");
        let saved = self.change.query_row(&query, [scope, key], Saved::read);
        saved.optional()
    }

    fn keep_key(&self, scope: &str, key: &str, sum: &str, until: f64) -> rusqlite::Result<()> {
        if until > 0.0 {
            self.change.execute(
                "UPDATE run_idempotency SET retention_until=MAX(retention_until, ?) WHERE scope=? AND \
                 idempotency_key=? AND fingerprint=?",
                params![until, scope, key, sum],
            )?;
        }
        Ok(())
    }

    fn keep_run(&self, scope: &str, id: &str, until: f64) -> rusqlite::Result<bool> {
        if until <= 0.0 {
            return Ok(false);
        }
        let changed = self.change.execute(
            "UPDATE run_idempotency SET retention_until=MAX(retention_until, ?) WHERE scope=? AND run_id=?",
            params![until, scope, id],
        )?;
        Ok(changed == 1)
    }

    fn add(&self, request: &Request, run: &Run) -> Result<(), Problem> {
        self.change.execute(
            "INSERT INTO run_idempotency(scope,idempotency_key,fingerprint,run_id,status_json,owner_pid,\
             owner_started,retention_until,created_at,updated_at) VALUES(?,?,?,?,?,?,?,?,?,?)",
            params![
                request.scope,
                request.key,
                request.sum,
                run.id,
                json_dumps_compact(&sorted(run.state.clone()))?,
                run.owner,
                run.owner_started,
                request.until,
                self.now,
                self.now,
            ],
        )?;
        Ok(())
    }

    fn reserve(&self, request: &Request, run: Run) -> Result<Value, Problem> {
        self.remove_old()?;
        if let Some(saved) = self.find(&request.scope, &request.key)? {
            self.keep_key(&request.scope, &request.key, &request.sum, request.until)?;
            return saved.outcome(&request.sum);
        }
        self.add(request, &run)?;
        let changed = self.now;
        let run = Run { changed, ..run }.fields();
        Ok(pair("created", Plain(run.into()).into()))
    }

    /// Finds the run of a key. A key without a run is closed in the same change, so it never starts one later.
    fn find_or_close(&self, scope: &str, key: &str, longest: f64) -> Result<Value, Problem> {
        // Another grant can be valid for a longer time than the one of this request.
        let until = self.now + longest;
        self.remove_old()?;
        match self.find(scope, key)? {
            Some(saved) if saved.sum != CLOSED => {
                return Ok(pair("found", Plain(saved.run()?.into()).into()));
            }
            Some(_) => self.keep_key(scope, key, CLOSED, until)?,
            None => {
                let request = Request {
                    scope: scope.to_owned(),
                    key: key.to_owned(),
                    sum: CLOSED.to_owned(),
                    until,
                };
                let run = Run {
                    id: format!("closed_{}", Uuid::new_v4().simple()),
                    state: json!({"status": "cancelled"}),
                    owner: 0,
                    owner_started: 0,
                    changed: self.now,
                };
                self.add(&request, &run)?;
            }
        }
        Ok(pair("closed", Value::Null))
    }

    /// Removes the old keys of runs that are over. A long run can live longer than its key.
    /// `gateway.platforms.api_server_run_idempotency:RunIdempotencyStore._prune_stale_terminal_locked` of Hermes.
    fn remove_old(&self) -> Result<(), Problem> {
        let mut old = self.change.prepare(
            "SELECT scope, idempotency_key, status_json FROM run_idempotency WHERE acknowledged_at <= ? OR \
             (retention_until > 0 AND retention_until <= ?) OR (retention_until <= 0 AND updated_at < ?)",
        )?;
        let limits = params![self.now - self.keep_seen, self.now, self.now - self.keep];
        let old = old.query_map(limits, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        let old: Vec<(String, String, String)> = old.collect::<rusqlite::Result<_>>()?;
        for (scope, key, state) in old {
            let state = parse(&state).unwrap_or_default();
            let state = state.get("status").and_then(Value::as_str);
            let ends = ["completed", "failed", "cancelled", "interrupted"];
            if state.is_some_and(|state| ends.contains(&state)) {
                self.forget(&scope, &key)?;
            }
        }
        Ok(())
    }

    fn forget(&self, scope: &str, key: &str) -> rusqlite::Result<()> {
        let remove = "DELETE FROM run_idempotency WHERE scope=? AND idempotency_key=?";
        self.change.execute(remove, [scope, key]).map(drop)
    }
}
