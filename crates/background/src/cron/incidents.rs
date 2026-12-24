//! The troubles of the timed jobs, so that one trouble gives one message: a table in `cron/executions.db`.

use std::{path::PathBuf, sync::LazyLock, time::Duration};

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{
    files, python,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, Plain, Tuple},
    },
};
use regex::Regex;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{Job, clock, files::make_folder};
use crate::sqlite::{Database, Step, add_column, first, record};

const STATES: [&str; 4] = ["detected", "alerted", "resolved", "closed"];
/// The kind of a trouble with the message of a job. A good run does not end it, only a message that arrives.
const DELIVERY: &str = "delivery_failed";
const MOST_LETTERS: usize = 500;
const MOST_KEY_LETTERS: usize = 200;
const WAIT: Duration = Duration::from_secs(30);

/// The words of each kind of trouble, in the order in which they count.
const KINDS: [(&str, &str); 7] = [
    ("rate_limit", r"\b429\b|rate limit|usage limit|quota"),
    ("timeout", "timeout|timed out"),
    ("auth", r"\b401\b|unauthorized|authentication|auth"),
    ("delivery", "deliver"),
    ("config", "config|validation"),
    ("script", "script|no_agent"),
    ("agent", "agent|model|provider|inference"),
];

static KIND_WORDS: LazyLock<Vec<(&str, Regex)>> = LazyLock::new(|| {
    KINDS
        .iter()
        .map(|(kind, words)| (*kind, python::pattern(words)))
        .collect()
});
static DURATIONS: LazyLock<Regex> = LazyLock::new(|| {
    python::pattern(r"\b\d+(?:\.\d+)?\s*(?:ms|s|secs?|seconds?|m|mins?|minutes?|h|hrs?|hours?)\b")
});

fn simple(error: &str) -> String {
    python::words(error)
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// `_error_signature(job_id, error)`: two errors with other times are the same trouble.
fn signature(job: &str, error: &str) -> String {
    let text = simple(error);
    let text = DURATIONS.replace_all(&text, "#s");
    let mut key = Sha256::new();
    key.update(job.as_bytes());
    key.update(python::first_letters(&text, MOST_KEY_LETTERS).as_bytes());
    key.finalize()
        .iter()
        .take(6)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// `_classify_failure_type(error)`.
fn kind_of(error: &str) -> &'static str {
    let text = simple(error);
    let kind = KIND_WORDS.iter().find(|(_, words)| words.is_match(&text));
    kind.map_or("unknown", |(kind, _)| *kind)
}

fn make_tables(base: &Connection) -> Step<()> {
    base.execute_batch(
        "CREATE TABLE IF NOT EXISTS cron_incidents (
             id            TEXT PRIMARY KEY,
             job_id        TEXT NOT NULL,
             error_sig     TEXT NOT NULL,
             state         TEXT NOT NULL,
             failure_type  TEXT NOT NULL DEFAULT 'unknown',
             first_seen_at TEXT NOT NULL,
             last_seen_at  TEXT NOT NULL,
             acked_at      TEXT,
             alerted_at    TEXT,
             closed_at     TEXT,
             error         TEXT NOT NULL,
             output_file   TEXT
           )",
    )?;
    add_column(base, "cron_incidents", "alerted_at TEXT")?;
    base.execute_batch(
        "CREATE INDEX IF NOT EXISTS idx_cron_incidents_job ON cron_incidents(job_id);
         CREATE INDEX IF NOT EXISTS idx_cron_incidents_state ON cron_incidents(state)",
    )?;
    Ok(())
}

async fn database(near: &Live<'_>) -> Done<Database> {
    let mut path: Option<PathBuf> = None;
    for name in [
        "cron.executions:EXECUTIONS_FILE",
        "cron.incidents:EXECUTIONS_FILE",
    ] {
        if path.is_none() {
            let chosen: Option<AnyPath> = near.other(name).field("").await?;
            path = chosen.map(|AnyPath(path)| path);
        }
    }
    let path = match path {
        Some(path) => path,
        None => {
            let AnyPath(home) = ask(near, "cron.incidents:get_hermes_home", json!([])).await?;
            files::resolve(&home).join("cron/executions.db")
        }
    };
    if let Some(folder) = path.parent() {
        make_folder(folder)?;
    }
    let database = Database::new(near, path, "cron/executions.db").await?;
    Ok(database.wait(WAIT).full().initialize(make_tables))
}

async fn now(near: &Live<'_>) -> Done<String> {
    Ok(clock::now_of(near, "cron.incidents:_hermes_now")
        .await?
        .iso())
}

fn state_of(base: &Connection, id: &str) -> Step<Option<String>> {
    let state = "SELECT state FROM cron_incidents WHERE id=?";
    Ok(base.query_row(state, [id], |row| row.get(0)).optional()?)
}

/// What `upsert_incident` writes.
pub struct Trouble<'a> {
    pub job: &'a str,
    pub error: &'a str,
    pub kind: Option<&'a str>,
    pub output: Option<String>,
}

/// `upsert_incident(job_id, error, …)`: the id, and whether the trouble is new.
pub async fn note(near: &Live<'_>, trouble: Trouble<'_>) -> Done<(String, bool)> {
    let signature = signature(trouble.job, trouble.error);
    let redact = near.other("agent.redact:redact_sensitive_text");
    let shown = redact
        .call_named::<String>("", [trouble.error], json!({"force": true}))
        .await;
    let shown = except(shown)?.unwrap_or_else(|_| trouble.error.to_owned());
    let shown = python::first_letters(&shown, MOST_LETTERS).to_owned();
    let id = format!("{}_{signature}", python::first_letters(trouble.job, 6));
    let kind = trouble
        .kind
        .filter(|kind| !kind.is_empty())
        .unwrap_or_else(|| kind_of(trouble.error))
        .to_owned();
    let (job, output, now) = (trouble.job.to_owned(), trouble.output, now(near).await?);
    let write = move |base: &Connection| {
        if let Some(state) = state_of(base, &id)? {
            base.execute(
                "UPDATE cron_incidents
                   SET last_seen_at=?, error=?, failure_type=?, output_file=?,
                       state=CASE WHEN state='resolved' THEN 'detected' ELSE state END,
                       alerted_at=CASE WHEN state='resolved' THEN NULL ELSE alerted_at END,
                       closed_at=CASE WHEN state='resolved' THEN NULL ELSE closed_at END
                   WHERE id=?",
                params![now, shown, kind, output, id],
            )?;
            return Ok((id, state == "resolved"));
        }
        base.execute(
            "INSERT INTO cron_incidents
               (id, job_id, error_sig, state, failure_type,
                first_seen_at, last_seen_at, error, output_file)
               VALUES (?, ?, ?, 'detected', ?, ?, ?, ?, ?)",
            params![id, job, signature, kind, now, now, shown, output],
        )?;
        Ok((id, true))
    };
    database(near).await?.transaction(near, write).await
}

/// `set_incident_state(id, state)`.
pub async fn set_state(near: &Live<'_>, id: &str, state: &str) -> Done<bool> {
    let Some(state) = STATES.into_iter().find(|known| *known == state) else {
        return Ok(false);
    };
    let (id, now) = (id.to_owned(), now(near).await?);
    let write = move |base: &Connection| {
        let before = match state_of(base, &id)? {
            Some(before) if before != "closed" => before,
            _ => return Ok(false),
        };
        match state {
            "alerted" => {
                let alerted = "UPDATE cron_incidents SET state='alerted', alerted_at=? WHERE id=?";
                base.execute(alerted, [&now, &id])?;
            }
            state if before == state => return Ok(false),
            "closed" => {
                let closed =
                    "UPDATE cron_incidents SET state='closed', closed_at=?, acked_at=? WHERE id=?";
                base.execute(closed, [&now, &now, &id])?;
            }
            state => {
                base.execute("UPDATE cron_incidents SET state=? WHERE id=?", [state, &id])?;
            }
        }
        Ok(true)
    };
    database(near).await?.transaction(near, write).await
}

/// `_resolve_open(job_id, …)`: how many troubles of the job are over.
pub async fn resolve(near: &Live<'_>, job: &str, is_delivery: bool) -> Done<usize> {
    let (job, now) = (job.to_owned(), now(near).await?);
    let compare = if is_delivery { "=" } else { "!=" };
    let write = move |base: &Connection| {
        let statement = format!(
            "UPDATE cron_incidents SET state='resolved', closed_at=? WHERE job_id=? AND state IN ('detected', \
             'alerted') AND failure_type {compare} ?"
        );
        Ok(base.execute(&statement, [&now, &job, DELIVERY])?)
    };
    database(near).await?.transaction(near, write).await
}

/// `get_incident(id)`.
pub async fn get(near: &Live<'_>, id: &str) -> Done<Option<Job>> {
    let id = id.to_owned();
    let read = move |base: &Connection| {
        Ok(first(
            base,
            "SELECT * FROM cron_incidents WHERE id=?",
            [id],
        )?)
    };
    database(near).await?.transaction(near, read).await
}

async fn list(near: &Live<'_>, state: Option<String>) -> Done<Vec<Job>> {
    if state
        .as_ref()
        .is_some_and(|state| !STATES.contains(&state.as_str()))
    {
        return Ok(Vec::new());
    }
    let read = move |base: &Connection| {
        let mut statement = base.prepare(
            "SELECT * FROM cron_incidents WHERE ?1 IS NULL OR state=?1
               ORDER BY julianday(last_seen_at) DESC, last_seen_at DESC, id DESC",
        )?;
        let rows = statement.query_map([state], record)?;
        Ok(rows.collect::<Result<Vec<_>, _>>()?)
    };
    database(near).await?.transaction(near, read).await
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.incidents:_lock")
    };
}

pub static RULES: &[Rule] = &[
    flow!("cron.incidents:upsert_incident", |call,
                                             job_id: Value,
                                             error: Value,
                                             failure_type: Option<
        String,
    >,
                                             output_file: Option<
        AnyPath,
    >| async {
        let text = |value: &Value| {
            let text = Some(value).filter(|value| python::is_true(value));
            text.map(python::str_of).unwrap_or_default()
        };
        let trouble = Trouble {
            job: &text(&job_id),
            error: &text(&error),
            kind: failure_type.as_deref(),
            output: output_file.map(|AnyPath(path)| path.to_string_lossy().into_owned()),
        };
        note(&near!(call), trouble)
            .await
            .map(|items| Tuple { items })
    }),
    flow!(
        "cron.incidents:set_incident_state",
        |call, incident_id: String, state: String| async {
            set_state(&near!(call), &incident_id, &state).await
        }
    ),
    flow!(
        "cron.incidents:ack_incident",
        |call, incident_id: String| async { set_state(&near!(call), &incident_id, "closed").await }
    ),
    flow!(
        "cron.incidents:close_incidents_for_recovered_job",
        |call, job_id: Option<String>| async {
            resolve(&near!(call), &job_id.unwrap_or_default(), false).await
        }
    ),
    flow!(
        "cron.incidents:resolve_delivery_incidents",
        |call, job_id: Option<String>| async {
            resolve(&near!(call), &job_id.unwrap_or_default(), true).await
        }
    ),
    flow!(
        "cron.incidents:get_incident",
        |call, incident_id: String| async {
            let found = get(&near!(call), &incident_id).await?;
            Ok(found.map(|found| Plain(Value::Object(found))))
        }
    ),
    flow!(
        "cron.incidents:list_incidents",
        |call, state: Option<String>| async {
            let found = list(&near!(call), state).await?;
            Ok(found
                .into_iter()
                .map(|found| Plain(Value::Object(found)))
                .collect::<Vec<_>>())
        }
    ),
    flow!(
        "cron.incidents:count_incidents",
        |call, state: Option<String>| async {
            list(&near!(call), state).await.map(|found| found.len())
        }
    ),
];

#[cfg(test)]
mod tests {
    use super::{kind_of, signature};

    #[test]
    fn a_trouble_has_one_name_and_one_kind() {
        assert_eq!(kind_of("HTTP 429"), "rate_limit");
        assert_eq!(kind_of("Script  failed after 3s"), "script");
        assert_eq!(kind_of("14290 things"), "unknown");
        assert_eq!(
            signature("a", "It took 3.5 seconds"),
            signature("a", "it  took 12s")
        );
    }
}
