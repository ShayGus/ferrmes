//! The messages of timed jobs that wait for the gateway: `cron/deliveries.db`.
//!
//! A message goes out at most one time. When the program ends while it sends one, the message stays "unknown".

use std::{fs, io, os::unix::fs::PermissionsExt, path::PathBuf, time::Duration};

use ferrmes_access::access::ask::{Done, ask, except, must};
use ferrmes_base::{
    files, python,
    rules::{
        HermesError, Rule,
        live::Live,
        log::blocking,
        macros::{flow, inner},
        values::{AnyPath, HermesPath, Plain, Truth},
    },
};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde_json::{Map, Value, json};
use tokio::time;

use super::{
    clock,
    executions::{Owner, started_at},
    files::os_at,
};
use crate::sqlite::{Database, Step, add_column, database_error, first, record};

const ENDED: &str = "('delivered','failed','unknown','suppressed')";
const OLDEST_FIRST: &str =
    "ORDER BY julianday(finished_at), finished_at, julianday(created_at), created_at, execution_id";
const SUPPRESSED: &str = "_notification_all_targets_suppressed";

const NOT_WRITTEN: &str =
    "Gateway finished delivery but could not persist its outcome; send was not retried.";
const NOT_KNOWN: &str =
    "Gateway exited during delivery; send outcome is unknown and was not retried.";
const TOO_LATE: &str =
    "timed out while gateway delivery was in progress; outcome is unknown and was not retried";

type Row = Map<String, Value>;

fn text<'a>(row: &'a Row, name: &str) -> &'a str {
    row.get(name).and_then(Value::as_str).unwrap_or_default()
}

fn has_ended(status: &str) -> bool {
    matches!(status, "delivered" | "failed" | "unknown" | "suppressed")
}

fn is_sent(status: &str) -> bool {
    matches!(status, "delivered" | "suppressed")
}

/// `queue_path(home)`.
async fn path(near: &Live<'_>, home: Option<AnyPath>) -> Done<PathBuf> {
    let chosen: Option<AnyPath> = near
        .other("cron.delivery_queue:DELIVERY_DB")
        .field("")
        .await?;
    if let Some(AnyPath(chosen)) = chosen {
        return Ok(chosen);
    }
    let AnyPath(home) = match home {
        Some(home) => home,
        None => ask(near, "cron.delivery_queue:get_hermes_home", json!([])).await?,
    };
    Ok(files::resolve(&home).join("cron/deliveries.db"))
}

/// `_unknown_deliveries(ids)`: the messages for which nobody knows whether they arrived. It never makes the file.
pub async fn unknown(near: &Live<'_>, ids: Vec<String>) -> Done<Vec<String>> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let path = path(near, None).await?;
    let read = move || -> Result<Vec<String>, HermesError> {
        match fs::metadata(&path) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            found => os_at(found, &path)?,
        };
        let find = || -> rusqlite::Result<Vec<String>> {
            let base = Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
            base.busy_timeout(Duration::from_millis(100))?;
            let mut statement = base.prepare(
                "SELECT execution_id FROM deliveries WHERE execution_id = ?1 AND status='unknown'
                   UNION ALL SELECT execution_id FROM delivery_tombstones
                   WHERE execution_id = ?1 AND terminal_status='unknown'",
            )?;
            let mut unknown = Vec::new();
            for id in ids {
                unknown.extend(statement.query_row([id], |row| row.get(0)).optional()?);
            }
            Ok(unknown)
        };
        find().map_err(|error| database_error(&error))
    };
    blocking(read).await?
}

fn make_tables(base: &Connection) -> Step<()> {
    for table in ["deliveries", "delivery_tombstones"] {
        let made = "SELECT sql FROM sqlite_master WHERE type='table' AND name=?";
        let made: Option<String> = base.query_row(made, [table], |row| row.get(0)).optional()?;
        let Some(made) = made.filter(|made| !made.contains("'suppressed'")) else {
            continue;
        };
        let made = made.replace("'unknown'", "'unknown','suppressed'");
        let steps = format!(
            "SAVEPOINT notification_disposition; ALTER TABLE {table} RENAME TO {table}_old; {made}; INSERT INTO \
             {table} SELECT * FROM {table}_old; DROP TABLE {table}_old; RELEASE notification_disposition"
        );
        if let Err(error) = base.execute_batch(&steps) {
            base.execute_batch(
                "ROLLBACK TO notification_disposition; RELEASE notification_disposition",
            )?;
            return Err(error.into());
        }
    }
    base.execute_batch(
        "CREATE TABLE IF NOT EXISTS deliveries (
             execution_id TEXT PRIMARY KEY,
             job_json TEXT NOT NULL,
             content TEXT NOT NULL,
             for_failure INTEGER NOT NULL DEFAULT 0,
             status TEXT NOT NULL CHECK(status IN
               ('pending','delivering','delivered','failed','unknown','suppressed')),
             owner_process_id TEXT,
             owner_pid INTEGER,
             owner_started_at INTEGER,
             created_at TEXT NOT NULL,
             finished_at TEXT,
             error TEXT
           );
         CREATE TABLE IF NOT EXISTS delivery_tombstones (
             execution_id TEXT PRIMARY KEY,
             terminal_status TEXT NOT NULL CHECK(terminal_status IN
               ('delivered','failed','unknown','suppressed')),
             finished_at TEXT
           );",
    )?;
    add_column(base, "deliveries", "for_failure INTEGER NOT NULL DEFAULT 0")?;
    Ok(())
}

/// Takes the content out of the ended messages, and keeps only the newest ones.
fn prune(base: &Connection, keep: i64) -> rusqlite::Result<()> {
    base.execute(
        &format!(
            "UPDATE deliveries SET job_json='{{}}', content='' WHERE status IN {ENDED} AND (job_json != '{{}}' OR \
             content != '')"
        ),
        (),
    )?;
    let count = format!("SELECT COUNT(*) FROM deliveries WHERE status IN {ENDED}");
    let extra = base.query_row(&count, (), |row| row.get::<_, i64>(0))? - keep;
    if extra > 0 {
        let old = format!("FROM deliveries WHERE status IN {ENDED} {OLDEST_FIRST} LIMIT ?");
        base.execute(
            &format!(
                "INSERT OR IGNORE INTO delivery_tombstones (execution_id, terminal_status, finished_at) SELECT \
                 execution_id, status, finished_at {old}"
            ),
            [extra],
        )?;
        base.execute(
            &format!("DELETE FROM deliveries WHERE execution_id IN (SELECT execution_id {old})"),
            [extra],
        )?;
    }
    Ok(())
}

fn fetch(base: &Connection, id: &str) -> rusqlite::Result<Option<Row>> {
    first(base, "SELECT * FROM deliveries WHERE execution_id=?", [id])
}

/// What stays of an old message that is out of the list.
fn tombstone(base: &Connection, id: &str) -> rusqlite::Result<Option<Row>> {
    let statement = "SELECT execution_id, terminal_status AS status, finished_at FROM delivery_tombstones WHERE \
                     execution_id=?";
    first(base, statement, [id])
}

/// The list of the messages of this profile.
pub struct Queue<'a> {
    near: Live<'a>,
    database: Database,
    keep: i64,
}

/// A message that got the end "unknown".
struct Fenced {
    job: Value,
    id: String,
    error: &'static str,
    is_for_failure: bool,
}

impl<'a> Queue<'a> {
    pub async fn open(near: &Live<'a>) -> Done<Self> {
        let AnyPath(path) = ask(near, "cron.delivery_queue:_path", json!([])).await?;
        let database = Database::new(near, path.clone(), "cron/deliveries.db").await?;
        let database = database.full().initialize(make_tables);
        // Only the user reads the messages. A file system without rights refuses this.
        if let Some(folder) = path.parent() {
            os_at(fs::create_dir_all(folder), folder)?;
        }
        let open = fs::OpenOptions::new().append(true).create(true).open(&path);
        if open.is_ok() {
            fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).ok();
        }
        let keep: i64 = near
            .other("cron.delivery_queue:MAX_TERMINAL_DELIVERIES")
            .field("")
            .await?;
        Ok(Self {
            near: near.clone(),
            database,
            keep: keep.max(0),
        })
    }

    async fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Connection) -> Step<T> + Send + 'static,
    ) -> Done<T> {
        self.database.transaction(&self.near, work).await
    }

    async fn now(&self) -> Done<String> {
        Ok(clock::now_of(&self.near, "cron.delivery_queue:_hermes_now")
            .await?
            .iso())
    }

    async fn owner(&self) -> Done<Owner> {
        Owner::of(&self.near, "cron.delivery_queue:_PROCESS_ID").await
    }

    fn active(&self) -> Live<'a> {
        self.near.other("cron.delivery_queue:_ACTIVE_DELIVERIES")
    }

    /// `enqueue(execution_id, job, content, for_failure=…)`.
    async fn add(&self, id: &str, job: &Value, content: &str, is_for_failure: bool) -> Done<Row> {
        let job = python::json_dumps_utf8(&python::sorted(job.clone()))
            .map_err(|error| super::value_error(error.to_string()))?;
        let (id, content, now) = (id.to_owned(), content.to_owned(), self.now().await?);
        self.write(move |base| {
            if let Some(old) = tombstone(base, &id)? {
                return Ok(old);
            }
            base.execute(
                "INSERT OR IGNORE INTO deliveries (execution_id, job_json, content, for_failure, status, created_at) \
                 VALUES (?, ?, ?, ?, 'pending', ?)",
                params![id, job, content, is_for_failure, now],
            )?;
            Ok(fetch(base, &id)?.unwrap_or_default())
        })
        .await
    }

    /// `get_status(execution_id)`.
    async fn status(&self, id: &str) -> Done<Option<Row>> {
        let id = id.to_owned();
        self.write(move |base| {
            if let Some(row) = fetch(base, &id)? {
                return Ok(Some(row));
            }
            let mut old = tombstone(base, &id)?;
            if let Some(old) = &mut old {
                old.insert("error".to_owned(), Value::Null);
            }
            Ok(old)
        })
        .await
    }

    /// `claim_next(execution_id=…)`: the oldest message that waits.
    async fn claim(&self, only: Option<String>) -> Done<Option<Row>> {
        let Owner { id: process, pid } = self.owner().await?;
        let started = crate::sqlite::bound(&started_at(&self.near, pid).await?);
        let row = self
            .write(move |base| {
                let next = "SELECT execution_id FROM deliveries WHERE status='pending' AND (?1 IS NULL OR \
                            execution_id=?1) ORDER BY julianday(created_at), created_at, execution_id LIMIT 1";
                let next: Option<String> = base.query_row(next, [only], |row| row.get(0)).optional()?;
                let Some(id) = next else {
                    return Ok(None);
                };
                let claim = "UPDATE deliveries SET status='delivering', owner_process_id=?, owner_pid=?, \
                             owner_started_at=? WHERE execution_id=? AND status='pending'";
                if base.execute(claim, params![process, pid, started, id])? != 1 {
                    return Ok(None);
                }
                Ok(fetch(base, &id)?)
            })
            .await?;
        let Some(mut row) = row else {
            return Ok(None);
        };
        self.active()
            .call::<Value>("add", [text(&row, "execution_id")])
            .await?;
        let job = row.shift_remove("job_json");
        let job = job.as_ref().and_then(Value::as_str).unwrap_or("{}");
        row.insert("job".to_owned(), read_json(job)?);
        Ok(Some(row))
    }

    /// `_finish(execution_id, error=…, suppressed=…)`.
    async fn finish(&self, id: &str, error: Option<&str>, is_suppressed: bool) -> Done<bool> {
        let status = match error {
            Some(_) => "failed",
            None if is_suppressed => "suppressed",
            None => "delivered",
        };
        let error = match error {
            Some(error) => Some(redacted(&self.near, error).await?),
            None => None,
        };
        let Owner { id: process, pid } = self.owner().await?;
        let (id, now, keep) = (id.to_owned(), self.now().await?, self.keep);
        self.write(move |base| {
            let count = base.execute(
                "UPDATE deliveries SET status=?, finished_at=?, error=? WHERE execution_id=? AND status='delivering' \
                 AND owner_process_id=? AND owner_pid=?",
                params![status, now, error, id, process, pid],
            )?;
            prune(base, keep)?;
            Ok(count == 1)
        })
        .await
    }

    /// `recover_abandoned()`: ends the messages of programs that are gone.
    async fn recover(&self) -> Done<usize> {
        let Owner { id: process, .. } = self.owner().await?;
        let waiting = self
            .database
            .with(&self.near, |base| {
                let statement = "SELECT execution_id, job_json, for_failure, owner_process_id, owner_pid, \
                                 owner_started_at FROM deliveries WHERE status='delivering'";
                let mut statement = base.prepare(statement)?;
                let rows = statement.query_map((), record)?;
                Ok(rows.collect::<rusqlite::Result<Vec<Row>>>()?)
            })
            .await?;
        let mut lost = Vec::new();
        for row in waiting {
            let id = text(&row, "execution_id").to_owned();
            let is_own = text(&row, "owner_process_id") == process;
            let is_active = if is_own {
                self.active().call("__contains__", [&id]).await?
            } else {
                let args = json!([row["owner_pid"], row["owner_started_at"]]);
                ask::<Truth>(&self.near, "cron.delivery_queue:_owner_is_live", args)
                    .await?
                    .0
            };
            if !is_active {
                let job = text(&row, "job_json");
                lost.push(Fenced {
                    job: read_json(if job.is_empty() { "{}" } else { job })?,
                    id,
                    error: if is_own { NOT_WRITTEN } else { NOT_KNOWN },
                    is_for_failure: python::is_true(&row["for_failure"]),
                });
            }
        }
        let (now, keep) = (self.now().await?, self.keep);
        let fenced = self
            .write(move |base| {
                let mut fenced = Vec::new();
                for message in lost {
                    let count = base.execute(
                        "UPDATE deliveries SET status='unknown', finished_at=?, error=? WHERE execution_id=? AND \
                         status='delivering'",
                        params![now, message.error, message.id],
                    )?;
                    if count > 0 {
                        fenced.push(message);
                    }
                }
                prune(base, keep)?;
                Ok(fenced)
            })
            .await?;
        for message in &fenced {
            let how = json!({"for_failure": message.is_for_failure, "uncertain": true});
            record_result(
                &self.near,
                &message.job,
                &message.id,
                Some(message.error),
                how,
            )
            .await?;
            settle(&self.near, message.job.get("id"), &message.id).await?;
        }
        Ok(fenced.len())
    }

    /// `drain(send, limit=…, execution_id=…)`.
    async fn drain(&self, send: &Live<'_>, limit: i64, only: Option<String>) -> Done<i64> {
        ask::<Value>(
            &self.near,
            "cron.delivery_queue:recover_abandoned",
            json!([]),
        )
        .await?;
        let mut count = 0;
        while count < limit {
            let Some(row) = self.claim(only.clone()).await? else {
                break;
            };
            let id = text(&row, "execution_id").to_owned();
            let sent = self.send(send, &row, &id).await;
            self.active().call::<Value>("discard", [&id]).await?;
            sent?;
            count += 1;
        }
        Ok(count)
    }

    async fn send(&self, send: &Live<'_>, row: &Row, id: &str) -> Done<()> {
        let is_for_failure = python::is_true(&row["for_failure"]);
        // The function that sends writes marks into the job.
        let job = self
            .near
            .other("builtins:dict")
            .part_of("", [Plain(row["job"].clone())])
            .await?;
        let error = match send
            .call::<Value>("", (&job, text(row, "content"), is_for_failure))
            .await
        {
            Ok(error) => python::is_true(&error).then(|| python::str_of(&error)),
            Err(error) => Some(format!("{}: {}", error.class_name(), error.text())),
        };
        let Plain(job) = job.field("").await?;
        let is_suppressed = job.get(SUPPRESSED).is_some_and(python::is_true);
        if self.finish(id, error.as_deref(), is_suppressed).await? {
            if error.is_some() || !is_suppressed {
                let how = json!({"for_failure": is_for_failure});
                record_result(&self.near, &job, id, error.as_deref(), how).await?;
            }
            settle(&self.near, job.get("id"), id).await?;
        }
        Ok(())
    }

    /// `_terminalize_wait_timeout(execution_id)`: the error for the caller, or nothing when the message still waits.
    async fn give_up(&self, id: &str) -> Done<Option<String>> {
        let (key, now, keep) = (id.to_owned(), self.now().await?, self.keep);
        let row = self
            .write(move |base| {
                let status = "SELECT status, error FROM deliveries WHERE execution_id=?";
                let row = first(base, status, [&key])?;
                if row.as_ref().is_some_and(|row| text(row, "status") == "pending") {
                    return Ok(row);
                }
                base.execute(
                    "UPDATE deliveries SET status='unknown', finished_at=?, error=? WHERE execution_id=? AND \
                     status='delivering'",
                    params![now, TOO_LATE, key],
                )?;
                let row = first(base, status, [&key])?;
                prune(base, keep)?;
                Ok(row)
            })
            .await?;
        let Some(row) = row else {
            return Ok(Some(
                "timed out waiting for live gateway delivery".to_owned(),
            ));
        };
        if text(&row, "status") == "pending" {
            tracing::warn!(
                "Cron delivery {id}: no live gateway within the wait budget; left queued for the next gateway"
            );
            return Ok(None);
        }
        Ok(error_of(&row))
    }

    /// Waits until the message has an end. The time of the wait is in seconds.
    async fn wait(
        &self,
        id: &str,
        wait: f64,
        stamp: &mut Option<time::Instant>,
    ) -> Done<Option<Row>> {
        let end = time::Instant::now() + Duration::from_secs_f64(wait.max(0.0));
        loop {
            let row = self.status(id).await?;
            let status = row
                .as_ref()
                .map(|row| text(row, "status"))
                .unwrap_or_default();
            if has_ended(status) {
                return Ok(row);
            }
            let now = time::Instant::now();
            if status == "delivering" && stamp.is_none_or(|next| now >= next) {
                *stamp = Some(now + Duration::from_secs(60));
                let touch = "cron.delivery_queue:touch_execution_progress";
                if except(ask::<Value>(&self.near, touch, json!([id])).await)?.is_err() {
                    tracing::debug!("Cron delivery {id}: progress stamp failed");
                }
            }
            let Some(left) = end
                .checked_duration_since(now)
                .filter(|left| !left.is_zero())
            else {
                return Ok(None);
            };
            time::sleep(left.min(Duration::from_secs(1))).await;
        }
    }

    /// `enqueue_and_wait(…)`: the error of the message, or `None`.
    async fn add_and_wait(
        &self,
        id: &str,
        (job, content, is_for_failure): (&Value, &str, bool),
        wait: f64,
        upload_wait: f64,
    ) -> Done<Option<String>> {
        let queued = self.add(id, job, content, is_for_failure).await?;
        if has_ended(text(&queued, "status")) {
            return Ok(error_of(&queued));
        }
        let mut stamp = None;
        let mut row = self.wait(id, wait, &mut stamp).await?;
        if row.is_none() && upload_wait > 0.0 {
            let current = self.status(id).await?;
            if current.is_some_and(|row| text(&row, "status") == "pending") {
                return Ok(None);
            }
            row = self.wait(id, upload_wait, &mut stamp).await?;
        }
        match row {
            Some(row) => Ok(error_of(&row)),
            None => self.give_up(id).await,
        }
    }
}

/// The error of a message with an end.
fn error_of(row: &Row) -> Option<String> {
    let status = text(row, "status");
    if is_sent(status) {
        return None;
    }
    let error = row.get("error").filter(|error| python::is_true(error));
    Some(error.map_or_else(|| format!("delivery {status}"), python::str_of))
}

fn read_json(text: &str) -> Done<Value> {
    python::parse(text).map_err(|_| super::value_error("Expecting value: line 1 column 1 (char 0)"))
}

/// The text without secrets.
pub async fn redacted(near: &Live<'_>, text: &str) -> Done<String> {
    let hide = near.other("agent.redact:redact_sensitive_text");
    let how = json!({"force": true, "redact_url_credentials": true});
    hide.call_named("", [text], how).await
}

async fn record_result(
    near: &Live<'_>,
    job: &Value,
    id: &str,
    error: Option<&str>,
    how: Value,
) -> Done<()> {
    let record = near.other("cron.delivery_outcome:record_delivery_result");
    let args = (Plain(job.clone()), id, error);
    record.call_named::<Value>("", args, how).await.map(drop)
}

async fn settle(near: &Live<'_>, job: Option<&Value>, id: &str) -> Done<()> {
    let settle = "cron.delivery_outcome:settle_quietly";
    ask::<Value>(near, settle, json!([job, id])).await.map(drop)
}

/// `enqueue_worker_delivery(…)`: files need more time.
async fn add_of_worker(
    near: &Live<'_>,
    id: &str,
    job: Plain,
    content: &str,
    how: (bool, f64),
) -> Done<Option<String>> {
    let extract = near.other("gateway.platforms.base:BasePlatformAdapter.extract_media");
    let found = extract.part_of("", [content]).await?;
    let media = must(found.item(0).await?)?;
    let mut named = json!({"for_failure": how.0});
    if media.is_true().await? {
        let filter =
            near.other("gateway.platforms.base:BasePlatformAdapter.filter_media_delivery_paths");
        let paths = filter.part_of("", [media]).await?;
        let mut seconds = 0.0;
        for index in 0..paths.length().await? {
            let path = must(paths.item(index).await?)?.item(0).await?;
            let wait = "cron.scheduler_script:_media_send_timeout_for";
            seconds += ask::<f64>(near, wait, json!([path])).await?;
        }
        named["upload_timeout"] = json!(how.1 * seconds);
    }
    let wait = near.other("cron.delivery_queue:enqueue_and_wait");
    wait.call_named("", (id, job, content), named).await
}

/// `cron.scheduler:drain_delivery_queue(adapters, loop)`.
async fn drain_all(near: &Live<'_>, adapters: &Live<'_>, on: &Live<'_>) -> Done<i64> {
    let AnyPath(path) = ask(near, "cron.delivery_queue:_path", json!([])).await?;
    if !path.exists() {
        return Ok(0);
    }
    let known = json!({"adapters": adapters, "loop": on});
    let send = must(
        near.callback(
            SEND,
            known,
            &["queued_job", "queued_content", "queued_for_failure"],
        )
        .await?,
    )?;
    ask(near, "cron.delivery_queue:drain", json!([send])).await
}

const SEND: &str = "cron.scheduler:drain_delivery_queue.<locals>.send";

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.delivery_queue:_lock")
    };
}

pub static RULES: &[Rule] = &[
    flow!(
        "cron.delivery_queue:queue_path",
        |call, home: Option<AnyPath>| async {
            path(&near!(call), home)
                .await
                .map(|path| HermesPath { path })
        }
    ),
    flow!("cron.delivery_queue:_path", |call| async {
        ask::<Value>(&near!(call), "cron.delivery_queue:queue_path", json!([])).await
    }),
    flow!(
        "cron.delivery_queue:enqueue",
        |call, execution_id: Value, job: Plain, content: Value, for_failure: Truth| async {
            let queue = Queue::open(&near!(call)).await?;
            let [id, content] = [&execution_id, &content].map(python::str_of);
            queue
                .add(&id, &job.0, &content, for_failure.0)
                .await
                .map(|row| Plain(Value::Object(row)))
        }
    ),
    flow!(
        "cron.delivery_queue:get_status",
        |call, execution_id: Value| async {
            let queue = Queue::open(&near!(call)).await?;
            let row = queue.status(&python::str_of(&execution_id)).await?;
            Ok(row.map(|row| Plain(Value::Object(row))))
        }
    ),
    flow!("cron.delivery_queue:claim_next", |call,
                                             execution_id: Option<
        String,
    >| async {
        let row = Queue::open(&near!(call)).await?.claim(execution_id).await?;
        Ok(row.map(|row| Plain(Value::Object(row))))
    }),
    flow!(
        "cron.delivery_queue:_finish",
        |call, execution_id: String, error: Option<String>, suppressed: Truth| async {
            let error = error.filter(|error| !error.is_empty());
            let queue = Queue::open(&near!(call)).await?;
            queue
                .finish(&execution_id, error.as_deref(), suppressed.0)
                .await
        }
    ),
    flow!("cron.delivery_queue:recover_abandoned", |call| async {
        Queue::open(&near!(call)).await?.recover().await
    }),
    flow!("cron.delivery_queue:drain", |call,
                                        limit: i64,
                                        execution_id: Option<
        String,
    >| async {
        let queue = Queue::open(&near!(call)).await?;
        queue
            .drain(&Live::argument(call, "send"), limit, execution_id)
            .await
    }),
    flow!(
        "cron.delivery_queue:_terminalize_wait_timeout",
        |call, execution_id: Value| async {
            let queue = Queue::open(&near!(call)).await?;
            let error = queue.give_up(&python::str_of(&execution_id)).await?;
            Ok(error.unwrap_or_default())
        }
    ),
    flow!(
        "cron.delivery_queue:enqueue_worker_delivery",
        |call,
         execution_id: String,
         job: Plain,
         content: String,
         for_failure: Truth,
         target_count: f64| async {
            add_of_worker(
                &near!(call),
                &execution_id,
                job,
                &content,
                (for_failure.0, target_count),
            )
            .await
        }
    ),
    inner!(
        "cron.delivery_queue:enqueue_and_wait",
        |call,
         execution_id: String,
         job: Plain,
         content: String,
         for_failure: Truth,
         timeout: Option<f64>,
         upload_timeout: f64| async {
            let near = near!(call);
            let wait = match timeout {
                Some(wait) => wait,
                None => {
                    near.other("cron.delivery_queue:DEFAULT_DELIVERY_WAIT_TIMEOUT_SECONDS")
                        .field("")
                        .await?
                }
            };
            let message = (&job.0, content.as_str(), for_failure.0);
            let queue = Queue::open(&near).await?;
            queue
                .add_and_wait(&execution_id, message, wait, upload_timeout)
                .await
        }
    ),
    flow!("cron.scheduler:drain_delivery_queue", |call| async {
        drain_all(
            &near!(call),
            &Live::argument(call, "adapters"),
            &Live::argument(call, "loop"),
        )
        .await
    }),
    inner!(
        "cron.scheduler:drain_delivery_queue.<locals>.send",
        |call, queued_for_failure: Truth| async {
            let near = near!(call);
            let job = Live::argument(call, "queued_job");
            let [adapters, on] = ["adapters", "loop"].map(|name| Live::argument(call, name));
            let how =
                json!({"adapters": adapters, "loop": on, "for_failure": queued_for_failure.0});
            let deliver = near.other("cron.scheduler:_deliver_result");
            let error: Value = deliver
                .call_named("", (&job, Live::argument(call, "queued_content")), how)
                .await?;
            if !python::is_true(&error) && queued_for_failure.0 {
                let is_suppressed: Option<Truth> = job.call("get", [SUPPRESSED]).await?;
                if !is_suppressed.is_some_and(|is_suppressed| is_suppressed.0) {
                    let incident: Value = job.call("get", ["_failure_incident_id"]).await?;
                    ask::<Value>(
                        &near,
                        "cron.scheduler:_mark_incident_alerted",
                        json!([incident]),
                    )
                    .await?;
                }
            }
            Ok(error)
        }
    ),
];
