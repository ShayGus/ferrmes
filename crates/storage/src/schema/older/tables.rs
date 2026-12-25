//! Tables whose primary key was another one in an older Hermes. `SQLite` can add a column, but it cannot change the key.

use rusqlite::{Connection, Transaction, TransactionBehavior};
use tracing::{debug, info};

use crate::{
    error::{if_it_works, is_operational, sqlite_message},
    hermes_format::{LOG, repr::str_repr},
};

const ROUTES: &str = "CREATE TABLE gateway_routing (
    scope TEXT NOT NULL DEFAULT '',
    session_key TEXT NOT NULL,
    entry_json TEXT NOT NULL,
    updated_at REAL NOT NULL,
    PRIMARY KEY (scope, session_key)
)";
const USAGE: &str = "CREATE TABLE session_model_usage (
    session_id TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
    model TEXT NOT NULL,
    billing_provider TEXT NOT NULL DEFAULT '',
    billing_base_url TEXT NOT NULL DEFAULT '',
    billing_mode TEXT NOT NULL DEFAULT '',
    task TEXT NOT NULL DEFAULT '',
    api_call_count INTEGER NOT NULL DEFAULT 0,
    input_tokens INTEGER NOT NULL DEFAULT 0,
    output_tokens INTEGER NOT NULL DEFAULT 0,
    cache_read_tokens INTEGER NOT NULL DEFAULT 0,
    cache_write_tokens INTEGER NOT NULL DEFAULT 0,
    reasoning_tokens INTEGER NOT NULL DEFAULT 0,
    estimated_cost_usd REAL NOT NULL DEFAULT 0,
    actual_cost_usd REAL NOT NULL DEFAULT 0,
    cost_status TEXT,
    cost_source TEXT,
    first_seen REAL,
    last_seen REAL,
    PRIMARY KEY (session_id, model, billing_provider, billing_base_url, billing_mode, task)
)";
const USAGE_INDEXES: &str =
    "CREATE INDEX IF NOT EXISTS idx_session_model_usage_session ON session_model_usage(session_id);
     CREATE INDEX IF NOT EXISTS idx_session_model_usage_model ON session_model_usage(model);";

/// The names of the columns of the primary key, in its order. `None` if the table is missing.
fn key_of(conn: &Connection, table: &str) -> rusqlite::Result<Option<Vec<String>>> {
    let columns = conn
        .prepare("SELECT name, pk FROM pragma_table_info(?) ORDER BY pk")?
        .query_map([table], |row| Ok((row.get(0)?, row.get(1)?)))?
        .collect::<rusqlite::Result<Vec<(String, i64)>>>()?;
    if columns.is_empty() {
        return Ok(None);
    }
    let key = columns.into_iter().filter(|(_, place)| *place > 0);
    Ok(Some(key.map(|(name, _)| name).collect()))
}

/// The list as Python prints it.
fn shown(names: &[String]) -> String {
    let names: Vec<_> = names.iter().map(|name| str_repr(name.as_str())).collect();
    format!("[{}]", names.join(", "))
}

/// A table with its new form.
struct NewForm<'a> {
    table: &'a str,
    /// The name of the old table until its rows are in the new one.
    old_name: &'a str,
    create: &'a str,
    copy: &'a str,
    indexes: &'a str,
}

impl NewForm<'_> {
    /// One transaction. Without it, another program could make the empty table at the wrong moment, and the rows would
    /// stay in the old one.
    fn apply(&self, conn: &Connection) -> rusqlite::Result<()> {
        let tx = Transaction::new_unchecked(conn, TransactionBehavior::Immediate)?;
        let Self {
            table, old_name, ..
        } = self;
        tx.execute_batch(&format!("ALTER TABLE {table} RENAME TO {old_name}"))?;
        tx.execute_batch(self.create)?;
        tx.execute_batch(self.copy)?;
        tx.execute_batch(&format!("DROP TABLE {old_name}"))?;
        tx.execute_batch(self.indexes)?;
        tx.commit()
    }
}

/// The first address table had one gateway in mind, so two of them would delete the addresses of each other. If both have
/// the same address, the newest one stays.
pub(in crate::schema) fn give_scope_to_routes(conn: &Connection) -> rusqlite::Result<()> {
    let key = if_it_works(key_of(conn, "gateway_routing"))?.flatten();
    let Some(key) = key.filter(|key| *key != ["scope", "session_key"]) else {
        return Ok(());
    };
    info!(
        target: LOG,
        "gateway_routing has legacy primary key {}; rebuilding with composite (scope, session_key) key",
        shown(&key),
    );
    NewForm {
        table: "gateway_routing",
        old_name: "gateway_routing_legacy_pk",
        create: ROUTES,
        copy: "INSERT OR REPLACE INTO gateway_routing (scope, session_key, entry_json, updated_at)
               SELECT COALESCE(scope, ''), session_key, entry_json, updated_at
               FROM gateway_routing_legacy_pk ORDER BY updated_at ASC",
        indexes: "",
    }
    .apply(conn)
}

/// Without the task in the key, `SQLite` refuses each new number of tokens.
pub(in crate::schema) fn give_task_to_usage(conn: &Connection) -> rusqlite::Result<()> {
    let key = if_it_works(key_of(conn, "session_model_usage"))?.flatten();
    let Some(mut key) = key.filter(|key| !key.iter().any(|name| name == "task")) else {
        return Ok(());
    };
    key.sort_unstable();
    info!(
        target: LOG,
        "session_model_usage has legacy primary key {} (missing task); rebuilding with composite 6-column key",
        shown(&key),
    );
    // The table can have numbers of a chat that is gone, and they must not stop the copy.
    conn.pragma_update(None, "foreign_keys", false)?;
    let changed = NewForm {
        table: "session_model_usage",
        old_name: "session_model_usage_legacy_pk",
        create: USAGE,
        copy: "INSERT OR IGNORE INTO session_model_usage (
                   session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count, input_tokens,
                   output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd,
                   actual_cost_usd, cost_status, cost_source, first_seen, last_seen)
               SELECT session_id, model, COALESCE(billing_provider, ''), COALESCE(billing_base_url, ''),
                   COALESCE(billing_mode, ''), COALESCE(task, ''), api_call_count, input_tokens, output_tokens,
                   cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd, actual_cost_usd,
                   cost_status, cost_source, first_seen, last_seen
               FROM session_model_usage_legacy_pk",
        indexes: USAGE_INDEXES,
    }
    .apply(conn);
    conn.pragma_update(None, "foreign_keys", true)?;
    log_failure("session_model_usage PK heal", changed)
}

/// The same for a file before version 22, if [`give_task_to_usage`] did not work.
pub(super) fn add_task_to_key(conn: &Connection) -> rusqlite::Result<()> {
    let change = || {
        let has_task = conn
            .prepare("SELECT 1 FROM pragma_table_info('session_model_usage') WHERE name = 'task' AND pk > 0")?
            .exists([])?;
        if has_task {
            return Ok(());
        }
        // `SQLite` keeps the text of the statement, and Hermes has more spaces in this one.
        let create = USAGE
            .replace("\n    ", &format!("\n{:35}", ""))
            .replace("\n)", &format!("\n{:31})", ""));
        NewForm {
            table: "session_model_usage",
            old_name: "session_model_usage_v21",
            create: &create,
            copy: "INSERT INTO session_model_usage (
                       session_id, model, billing_provider, billing_base_url, billing_mode, task, api_call_count,
                       input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens,
                       estimated_cost_usd, actual_cost_usd, cost_status, cost_source, first_seen, last_seen)
                   SELECT session_id, model, billing_provider, billing_base_url, billing_mode, '', api_call_count,
                       input_tokens, output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens,
                       estimated_cost_usd, actual_cost_usd, cost_status, cost_source, first_seen, last_seen
                   FROM session_model_usage_v21",
            indexes: USAGE_INDEXES,
        }
        .apply(conn)
    };
    log_failure("v22 session_model_usage rebuild", change())
}

fn log_failure(name: &str, result: rusqlite::Result<()>) -> rusqlite::Result<()> {
    match result {
        Err(error) if is_operational(&error) => {
            let error = sqlite_message(&error);
            debug!(target: LOG, "{name} skipped: {error}");
            Ok(())
        }
        result => result,
    }
}

/// Before version 20, only the chat had numbers of tokens, and not each model in it.
pub(super) fn count_usage_of_chats(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "INSERT OR IGNORE INTO session_model_usage (
             session_id, model, billing_provider, billing_base_url, billing_mode, api_call_count, input_tokens,
             output_tokens, cache_read_tokens, cache_write_tokens, reasoning_tokens, estimated_cost_usd,
             actual_cost_usd, cost_status, cost_source, first_seen, last_seen)
         SELECT id, COALESCE(model, 'unknown'), COALESCE(billing_provider, ''), COALESCE(billing_base_url, ''),
             COALESCE(billing_mode, ''), COALESCE(api_call_count, 0), COALESCE(input_tokens, 0),
             COALESCE(output_tokens, 0), COALESCE(cache_read_tokens, 0), COALESCE(cache_write_tokens, 0),
             COALESCE(reasoning_tokens, 0), COALESCE(estimated_cost_usd, 0), COALESCE(actual_cost_usd, 0),
             cost_status, cost_source, started_at, COALESCE(ended_at, started_at)
         FROM sessions
         WHERE COALESCE(input_tokens, 0) + COALESCE(output_tokens, 0) + COALESCE(cache_read_tokens, 0)
             + COALESCE(cache_write_tokens, 0) + COALESCE(reasoning_tokens, 0) > 0",
    )
}
