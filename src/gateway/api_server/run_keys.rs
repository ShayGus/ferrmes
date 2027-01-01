//! `runs_idempotency.db`: the runs that a program named with an `Idempotency-Key`. The same request with the same key
//! gets the same run, also after a restart. The file has no request and no key of the server.
//!
//! The table and the statements are those of `gateway/platforms/api_server_run_idempotency.py` of Hermes Agent v1.0.8
//! (MIT, see test-kit/HERMES-LICENSE).

use std::{path::Path, sync::Mutex, time::Duration};

use ferrmes_storage::{
    DatabaseSettings, StoreError, make_small_private, open_small, open_small_in_memory,
};
use ferrmes_tools::json_fmt::{compact_ascii_json, json_loads, sorted_ascii_json};
use ferrmes_types::Json;
use rusqlite::{Connection, OptionalExtension as _, Transaction, TransactionBehavior, params};
use serde_json::{Map, Value};
use tracing::warn;

use super::{LOG, lock, turns::now};

const NAME: &str = "runs_idempotency.db";
const DAY: f64 = 24.0 * 60.0 * 60.0;
/// How long the file keeps a run that ended, in seconds.
pub(super) const RETENTION_SECONDS: u32 = 24 * 60 * 60;
const BUSY_TIMEOUT: Duration = Duration::from_secs(30);

/// The states after which nothing of a run changes.
pub(super) const TERMINAL: [&str; 4] = ["completed", "failed", "cancelled", "interrupted"];

const TABLE: &str = "CREATE TABLE IF NOT EXISTS run_idempotency (
    scope TEXT NOT NULL,
    idempotency_key TEXT NOT NULL,
    fingerprint TEXT NOT NULL,
    run_id TEXT NOT NULL,
    status_json TEXT NOT NULL,
    owner_pid INTEGER NOT NULL DEFAULT 0,
    owner_started INTEGER NOT NULL DEFAULT 0,
    retention_until REAL NOT NULL DEFAULT 0,
    acknowledged_at REAL,
    created_at REAL NOT NULL,
    updated_at REAL NOT NULL,
    PRIMARY KEY (scope, idempotency_key)
)";
/// Columns that came after the first version of the table.
const LATER_COLUMNS: [(&str, &str); 4] = [
    ("owner_pid", "INTEGER NOT NULL DEFAULT 0"),
    ("owner_started", "INTEGER NOT NULL DEFAULT 0"),
    ("retention_until", "REAL NOT NULL DEFAULT 0"),
    ("acknowledged_at", "REAL"),
];
const INDEX: &str =
    "CREATE UNIQUE INDEX IF NOT EXISTS run_idempotency_run_id ON run_idempotency(run_id)";

/// Which program runs, so that a later one knows whether it still does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Owner {
    pub(super) pid: i64,
    /// Zero: the system does not say it.
    pub(super) started: i64,
}

/// A run in the file.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct SavedRun {
    pub(super) run_id: String,
    pub(super) status: Map<String, Value>,
    pub(super) owner: Owner,
}

/// What the file has for a key.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Found {
    Nothing,
    /// The same request came before.
    Same(SavedRun),
    /// The key belongs to another request.
    Other,
}

/// A request with a key.
#[derive(Clone, Debug)]
pub(super) struct Key {
    /// Which callers share their keys.
    pub(super) scope: String,
    pub(super) name: String,
    pub(super) fingerprint: String,
}

pub(super) struct RunKeys {
    conn: Mutex<Connection>,
    /// Whether the keys outlive this program.
    pub(super) is_durable: bool,
}

fn encoded(status: &Map<String, Value>) -> String {
    let status = Json::from(Value::from(status.clone()));
    compact_ascii_json(&sorted_ascii_json(&status))
}

fn decoded(status: &str) -> Map<String, Value> {
    match json_loads(status) {
        Ok(Value::Object(status)) => status,
        _ => Map::new(),
    }
}

/// Whether nothing of a run changes any more.
pub(super) fn is_terminal(status: &Map<String, Value>) -> bool {
    let name = status.get("status").and_then(Value::as_str);
    name.is_some_and(|name| TERMINAL.contains(&name))
}

impl RunKeys {
    /// Opens the file. If this is not possible, the keys live in the memory of this program.
    pub(super) fn open(home: &Path, settings: &DatabaseSettings) -> Result<Self, StoreError> {
        let path = home.join(NAME);
        let opened = open_small(&path, NAME, settings).and_then(|conn| {
            conn.busy_timeout(BUSY_TIMEOUT)?;
            Self::with(conn, true)
        });
        match opened {
            Ok(keys) => {
                make_small_private(&path);
                Ok(keys)
            }
            Err(problem) if !problem.is_of_opening() => Err(problem),
            Err(problem) => {
                warn!(
                    target: LOG,
                    "Run idempotency storage is unavailable; falling back to process memory, so replay will not \
                     survive a restart: {problem}"
                );
                Self::in_memory(settings)
            }
        }
    }

    fn in_memory(settings: &DatabaseSettings) -> Result<Self, StoreError> {
        Self::with(open_small_in_memory(NAME, settings)?, false)
    }

    fn with(conn: Connection, is_durable: bool) -> Result<Self, StoreError> {
        conn.execute(TABLE, [])?;
        for (column, kind) in LATER_COLUMNS {
            if !conn.column_exists(None, "run_idempotency", column)? {
                conn.execute(
                    &format!("ALTER TABLE run_idempotency ADD COLUMN {column} {kind}"),
                    [],
                )?;
            }
        }
        conn.execute(INDEX, [])?;
        Ok(Self {
            conn: Mutex::new(conn),
            is_durable,
        })
    }

    fn change<T>(
        &self,
        work: impl FnOnce(&Transaction<'_>) -> rusqlite::Result<T>,
    ) -> rusqlite::Result<T> {
        let mut conn = lock(&self.conn);
        let change = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let done = work(&change)?;
        change.commit()?;
        Ok(done)
    }

    /// Gives the key to a new run, if no run has it. Returns what had the key before.
    pub(super) fn reserve(
        &self,
        key: &Key,
        run_id: &str,
        status: &Map<String, Value>,
        owner: Owner,
    ) -> rusqlite::Result<Found> {
        let now = now();
        self.change(|change| {
            forget_old(change, now)?;
            let found = find(change, key)?;
            if found == Found::Nothing {
                change.execute(
                    "INSERT INTO run_idempotency(scope, idempotency_key, fingerprint, run_id, status_json, owner_pid, \
                     owner_started, retention_until, created_at, updated_at) VALUES (?, ?, ?, ?, ?, ?, ?, 0, ?, ?)",
                    params![
                        key.scope, key.name, key.fingerprint, run_id, encoded(status), owner.pid, owner.started, now,
                        now
                    ],
                )?;
            }
            Ok(found)
        })
    }

    /// What has the key now.
    pub(super) fn look_up(&self, key: &Key) -> rusqlite::Result<Found> {
        self.change(|change| {
            forget_old(change, now())?;
            find(change, key)
        })
    }

    /// The state of a run of these callers.
    pub(super) fn status_of(
        &self,
        scope: &str,
        run_id: &str,
    ) -> rusqlite::Result<Option<SavedRun>> {
        lock(&self.conn)
            .query_row(
                "SELECT status_json, owner_pid, owner_started FROM run_idempotency WHERE scope = ? AND run_id = ?",
                [scope, run_id],
                |row| {
                    Ok(SavedRun {
                        run_id: run_id.to_owned(),
                        status: decoded(&row.get::<_, String>(0)?),
                        owner: Owner {
                            pid: row.get(1)?,
                            started: row.get(2)?,
                        },
                    })
                },
            )
            .optional()
    }

    pub(super) fn owns(&self, scope: &str, run_id: &str) -> rusqlite::Result<bool> {
        lock(&self.conn)
            .prepare_cached("SELECT 1 FROM run_idempotency WHERE scope = ? AND run_id = ?")?
            .exists([scope, run_id])
    }

    /// Saves the state that `status` has when its turn comes, so an older one never replaces a newer one.
    pub(super) fn update(
        &self,
        run_id: &str,
        status: impl FnOnce() -> Option<Map<String, Value>>,
    ) -> rusqlite::Result<()> {
        let conn = lock(&self.conn);
        if let Some(status) = status() {
            conn.prepare_cached(
                "UPDATE run_idempotency SET status_json = ?, updated_at = ? WHERE run_id = ?",
            )?
            .execute(params![encoded(&status), now(), run_id])?;
        }
        Ok(())
    }

    /// Frees the key of a run that never began.
    pub(super) fn forget(&self, key: &Key) -> rusqlite::Result<()> {
        lock(&self.conn).execute(
            "DELETE FROM run_idempotency WHERE scope = ? AND idempotency_key = ?",
            [&key.scope, &key.name],
        )?;
        Ok(())
    }
}

fn find(conn: &Connection, key: &Key) -> rusqlite::Result<Found> {
    let row = conn
        .query_row(
            "SELECT fingerprint, run_id, status_json, owner_pid, owner_started FROM run_idempotency
             WHERE scope = ? AND idempotency_key = ?",
            [&key.scope, &key.name],
            |row| {
                let run = SavedRun {
                    run_id: row.get(1)?,
                    status: decoded(&row.get::<_, String>(2)?),
                    owner: Owner {
                        pid: row.get(3)?,
                        started: row.get(4)?,
                    },
                };
                Ok((row.get::<_, String>(0)?, run))
            },
        )
        .optional()?;
    Ok(match row {
        None => Found::Nothing,
        Some((fingerprint, run)) if fingerprint == key.fingerprint => Found::Same(run),
        Some(_) => Found::Other,
    })
}

/// A run that still works stays, also when it is older.
fn forget_old(conn: &Connection, now: f64) -> rusqlite::Result<()> {
    let mut query = conn.prepare_cached(
        "SELECT scope, idempotency_key, status_json FROM run_idempotency
         WHERE acknowledged_at <= ?
            OR (retention_until > 0 AND retention_until <= ?)
            OR (retention_until <= 0 AND updated_at < ?)",
    )?;
    let old = query.query_map([now - DAY, now, now - DAY], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
        ))
    })?;
    for row in old.collect::<rusqlite::Result<Vec<_>>>()? {
        let (scope, name, status) = row;
        if is_terminal(&decoded(&status)) {
            conn.execute(
                "DELETE FROM run_idempotency WHERE scope = ? AND idempotency_key = ?",
                [scope, name],
            )?;
        }
    }
    Ok(())
}
