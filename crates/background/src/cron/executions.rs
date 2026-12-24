//! The list of the runs of the timed jobs, `cron/executions.db`.

use std::{path::PathBuf, time::Duration};

use ferrmes_access::access::ask::{Done, ask, except};
use ferrmes_base::{
    files, python,
    rules::{
        HermesError,
        live::Live,
        values::{AnyPath, Plain},
    },
};
use rusqlite::{Connection, params, params_from_iter};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{clock, files::make_folder, get, log_to, quiet};
use crate::sqlite::{Database, Problem, Step, add_column, all, first, truth};

const HANDOFF_GRACE: f64 = 30.0;
const WAIT: Duration = Duration::from_secs(30);
/// A run of a program that is still there is given up after this time at the earliest.
const LIVE_OWNER_STALE: f64 = 7200.0;
const CLAIM_HEADROOM: f64 = 3.0;
const FINISHED: &str = "('completed','failed','unknown','cancelled','missed')";
/// The states that the program with the run gave it: nobody may change them later.
const BY_OWNER: [&str; 3] = ["completed", "failed", "cancelled"];
const NEWEST_FIRST: &str = "ORDER BY julianday(claimed_at) DESC, claimed_at DESC, id DESC";

/// What stops a run of a program that is gone.
const OWNER_GONE: &str = "Scheduler restarted after this execution's owner exited before a durable terminal state; \
                          whether side effects ran is unknown.";
const OWNER_WEDGED: &str = "Owner process is still alive but the claim outlived the derived stale bound; treated as \
                            wedged (#115692). The process was not terminated; whether side effects ran is unknown.";

/// A run, as `dict(row)`.
pub type Run = Map<String, Value>;

/// The program that owns a run.
#[derive(Clone, Debug)]
pub struct Owner {
    pub id: String,
    pub pid: i64,
}

/// `status in _TERMINAL_STATES`.
pub fn is_over(status: &Value) -> bool {
    is_finished(status) || *status == "unknown" || *status == "missed"
}

/// `status in FIRER_FINISHED_STATES`.
pub fn is_finished(status: &Value) -> bool {
    status
        .as_str()
        .is_some_and(|status| BY_OWNER.contains(&status))
}

impl Owner {
    pub async fn of(near: &Live<'_>, id: &str) -> Done<Self> {
        Ok(Self {
            id: near.other(id).field("").await?,
            pid: ask(near, "os:getpid", json!([])).await?,
        })
    }
}

/// The time when a program started, or `None` when nobody can say it.
pub async fn started_at(near: &Live<'_>, pid: i64) -> Done<Value> {
    let time = ask(near, "gateway.status:get_process_start_time", json!([pid]));
    Ok(except(time.await)?.unwrap_or(Value::Null))
}

/// `_owner_is_live(pid, started_at)`: whether the program is still the same one. In doubt it is.
pub async fn is_live(near: &Live<'_>, pid: i64, started: &Value) -> Done<bool> {
    let exists = truth(near, "gateway.status:_pid_exists", json!([pid])).await;
    match except(exists)? {
        Ok(true) => {}
        Ok(false) => return Ok(false),
        Err(_) => return Ok(true),
    }
    if started.is_null() {
        let own: i64 = ask(near, "os:getpid", json!([])).await?;
        return Ok(pid == own);
    }
    let current = started_at(near, pid).await?;
    if current.is_null() {
        return Ok(true);
    }
    let same = "gateway.status:start_time_fingerprints_match";
    truth(near, same, json!([started, current])).await
}

/// The same by the name that other parts of Hermes use.
async fn owner_is_live(near: &Live<'_>, run: &Run) -> Done<bool> {
    let args = json!([get(run, "pid"), get(run, "process_started_at")]);
    truth(near, "cron.executions:_owner_is_live", args).await
}

/// The list of the runs of the profile.
pub struct Runs<'a> {
    near: Live<'a>,
    database: Database,
    owner: Owner,
}

impl<'a> Runs<'a> {
    pub async fn open(near: &Live<'a>) -> Done<Self> {
        let chosen: Option<AnyPath> = near
            .other("cron.executions:EXECUTIONS_FILE")
            .field("")
            .await?;
        let path = match chosen {
            Some(AnyPath(path)) => path,
            None => {
                let AnyPath(home) = ask(near, "cron.executions:get_hermes_home", json!([])).await?;
                files::resolve(&home).join("cron/executions.db")
            }
        };
        if let Some(folder) = path.parent() {
            make_folder(folder)?;
        }
        Self::at(near, path).await
    }

    async fn at(near: &Live<'a>, path: PathBuf) -> Done<Self> {
        let database = Database::new(near, path, "cron/executions.db").await?;
        Ok(Self {
            near: near.clone(),
            database: database.wait(WAIT).full().initialize(make_tables),
            owner: Owner::of(near, "cron.executions:_PROCESS_ID").await?,
        })
    }

    async fn now(&self) -> Done<String> {
        Ok(clock::now_of(&self.near, "cron.executions:_hermes_now")
            .await?
            .iso())
    }

    async fn read<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Connection) -> Step<T> + Send + 'static,
    ) -> Done<T> {
        self.database.with(&self.near, |base| work(base)).await
    }

    async fn write<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Connection) -> Step<T> + Send + 'static,
    ) -> Done<T> {
        self.database.transaction(&self.near, work).await
    }

    /// How many finished runs stay in the list.
    async fn limit(&self) -> Done<i64> {
        let limit = self.near.other("cron.executions:MAX_TERMINAL_EXECUTIONS");
        Ok(limit.field::<i64>("").await?.max(0))
    }

    /// Changes one run, and tells the monitoring about its new state. `None` means that no run fits.
    async fn change(
        &self,
        id: &str,
        statement: String,
        values: Vec<Value>,
        outcome: Option<&str>,
        limit: Option<i64>,
    ) -> Done<Option<Run>> {
        let id = id.to_owned();
        let run = self
            .write(move |base| {
                let values = values.iter().map(crate::sqlite::bound);
                if base.execute(&statement, params_from_iter(values))? != 1 {
                    return Ok(None);
                }
                if let Some(limit) = limit {
                    prune(base, limit)?;
                }
                fetch(base, &id)
            })
            .await?;
        if let Some(run) = &run {
            self.tell(run, outcome).await?;
        }
        Ok(run)
    }

    /// `_emit_execution_state(run, delivery_outcome=outcome)`.
    async fn tell(&self, run: &Run, outcome: Option<&str>) -> Done<()> {
        let emit = self.near.other("cron.executions:_emit_execution_state");
        let named = json!({"delivery_outcome": outcome});
        emit.call_named::<Value>("", [Plain(Value::Object(run.clone()))], named)
            .await
            .map(drop)
    }

    /// `create_execution(job_id, source=source, scheduled_instant=instant)`.
    pub async fn create(&self, job: &str, source: &str, instant: &Value) -> Done<Run> {
        let now = self.now().await?;
        let id = Uuid::new_v4().simple().to_string();
        let Owner { id: process, pid } = self.owner.clone();
        let started = crate::sqlite::bound(&started_at(&self.near, pid).await?);
        let instant = clock::instant(instant);
        let (job, source) = (job.to_owned(), source.to_owned());
        let run = self.write(move |base| {
            base.execute(
                "INSERT INTO executions (id, job_id, source, process_id, pid, process_started_at, status, claimed_at, \
                 scheduled_instant) VALUES (?, ?, ?, ?, ?, ?, 'claimed', ?, ?)",
                params![id, job, source, process, pid, started, now, instant],
            )?;
            fetch(base, &id)
        });
        let run = run
            .await?
            .ok_or_else(|| HermesError::new("builtins:AssertionError", ""))?;
        self.tell(&run, None).await?;
        Ok(run)
    }

    /// `record_missed_occurrences(job_id, count=count, first_instant=first, detail=detail)`.
    pub async fn record_missed(
        &self,
        job: &str,
        count: i64,
        first: &Value,
        detail: &str,
    ) -> Done<Option<Run>> {
        if count < 1 {
            return Ok(None);
        }
        let now = self.now().await?;
        let id = Uuid::new_v4().simple().to_string();
        let Owner { id: process, pid } = self.owner.clone();
        let started = crate::sqlite::bound(&started_at(&self.near, pid).await?);
        let instant = clock::instant(first);
        let error = format!("missed ×{count} ({detail})");
        let limit = self.limit().await?;
        let job = job.to_owned();
        let run = self.write(move |base| {
            base.execute(
                "INSERT INTO executions (id, job_id, source, process_id, pid, process_started_at, status, claimed_at, \
                 finished_at, error, scheduled_instant) VALUES (?, ?, 'scheduler', ?, ?, ?, 'missed', ?, ?, ?, ?)",
                params![id, job, process, pid, started, now, now, error, instant],
            )?;
            prune(base, limit)?;
            fetch(base, &id)
        });
        let run = run.await?;
        if let Some(run) = &run {
            self.tell(run, None).await?;
        }
        Ok(run)
    }

    /// `touch_execution_progress(id)`.
    pub async fn touch(&self, id: &str) -> Done<bool> {
        let now = self.now().await?;
        let Owner { id: process, pid } = self.owner.clone();
        let id = id.to_owned();
        self.write(move |base| {
            let count = base.execute(
                "UPDATE executions SET progress_at=? WHERE id=? AND status IN ('claimed','running') AND process_id=? \
                 AND pid=?",
                params![now, id, process, pid],
            )?;
            Ok(count == 1)
        })
        .await
    }

    /// `set_execution_occurrence(id, instant)`.
    pub async fn set_occurrence(&self, id: &str, instant: &Value) -> Done<()> {
        let instant = clock::instant(instant);
        let Owner { id: process, pid } = self.owner.clone();
        let id = id.to_owned();
        self.write(move |base| {
            let count = base.execute(
                "UPDATE executions SET scheduled_instant=? WHERE id=? AND status='claimed' AND handoff_pending=0 AND \
                 process_id=? AND pid=?",
                params![instant, id, process, pid],
            )?;
            if count == 1 {
                return Ok(());
            }
            let text = "Cron occurrence could not be bound before dispatch";
            Err(HermesError::new("builtins:RuntimeError", text).into())
        })
        .await
    }

    /// `mark_execution_handoff_pending(id)`: another program takes the run now.
    pub async fn hand_off(&self, id: &str) -> Done<Option<Run>> {
        let now: f64 = ask(&self.near, "time:time", json!([])).await?;
        let statement = "UPDATE executions SET handoff_pending=1, handoff_started_at=? WHERE id=? AND \
                         status='claimed' AND process_id=? AND pid=?";
        let values = vec![
            now.into(),
            id.into(),
            self.owner.id.clone().into(),
            self.owner.pid.into(),
        ];
        self.change(id, statement.to_owned(), values, None, None)
            .await
    }

    /// `adopt_claimed_execution(id)`: takes a run that another program gives away.
    pub async fn adopt(&self, id: &str) -> Done<Option<Run>> {
        let started = started_at(&self.near, self.owner.pid).await?;
        let now = self.now().await?;
        let statement = "UPDATE executions SET process_id=?, pid=?, process_started_at=?, status='running', \
                         started_at=?, handoff_pending=0, handoff_started_at=NULL WHERE id=? AND status='claimed' AND \
                         handoff_pending=1";
        let owner = &self.owner;
        let values = vec![
            owner.id.clone().into(),
            owner.pid.into(),
            started,
            now.into(),
            id.into(),
        ];
        self.change(id, statement.to_owned(), values, None, None)
            .await
    }

    /// `mark_execution_running(id)`.
    pub async fn start(&self, id: &str) -> Done<Option<Run>> {
        let now = self.now().await?;
        let statement = "UPDATE executions SET status='running', started_at=?, handoff_pending=0, \
                         handoff_started_at=NULL WHERE id=? AND status='claimed' AND handoff_pending=0 AND \
                         process_id=? AND pid=?";
        let values = vec![
            now.into(),
            id.into(),
            self.owner.id.clone().into(),
            self.owner.pid.into(),
        ];
        self.change(id, statement.to_owned(), values, None, None)
            .await
    }

    /// `finish_execution(id, ...)`.
    pub async fn finish(
        &self,
        id: &str,
        end: &End<'_>,
        outcome: Option<&str>,
    ) -> Done<Option<Run>> {
        let now = self.now().await?;
        let status = match end {
            End::Cancelled { .. } => "cancelled",
            End::Completed => "completed",
            End::Failed { .. } => "failed",
        };
        let detail = match end {
            End::Completed
            | End::Cancelled {
                is_success: true, ..
            } => Value::Null,
            End::Failed { error } | End::Cancelled { error, .. } => self.shown(error).await?,
        };
        let statement = "UPDATE executions SET status=?, finished_at=?, error=?, handoff_pending=0, \
                         handoff_started_at=NULL, delivery_outcome=? WHERE id=? AND status IN ('claimed','running') \
                         AND process_id=? AND pid=?";
        let values = vec![
            status.into(),
            now.into(),
            detail,
            outcome.into(),
            id.into(),
            self.owner.id.clone().into(),
            self.owner.pid.into(),
        ];
        let limit = Some(self.limit().await?);
        let run = self
            .change(id, statement.to_owned(), values, outcome, limit)
            .await?;
        self.count_finish(run.as_ref(), outcome).await?;
        Ok(run)
    }

    /// The error of a run without its secrets.
    async fn shown(&self, error: &Value) -> Done<Value> {
        let text = if python::is_true(error) {
            python::str_of(error)
        } else {
            "unknown failure".to_owned()
        };
        super::errors::sanitize(&self.near, &text.into()).await
    }

    async fn count_finish(&self, run: Option<&Run>, outcome: Option<&str>) -> Done<()> {
        let Some(run) = run else {
            return Ok(());
        };
        let args = (Plain(Value::Object(run.clone())), outcome);
        self.near
            .function::<Value>("cron.executions:record_cron_finish", args)
            .await
            .map(drop)
    }

    async fn recoverable(&self, id: &str, job: &str) -> Done<Option<Run>> {
        let (id, job) = (id.to_owned(), job.to_owned());
        self.read(move |base| {
            Ok(first(
                base,
                "SELECT status, process_id, pid, process_started_at FROM executions WHERE id=? AND job_id=? AND \
                 status IN ('claimed','running','unknown')",
                params![id, job],
            )?)
        })
        .await
    }

    /// `_row_owner_live(run)`.
    async fn has_live_owner(&self, run: &Run) -> Done<bool> {
        if *get(run, "process_id") == *self.owner.id {
            return Ok(get(run, "status") != "unknown");
        }
        owner_is_live(&self.near, run).await
    }

    /// `recover_receipted_execution(id, job_id, ...)`: the end of a run that a receipt proves.
    pub async fn recover_receipted(
        &self,
        id: &str,
        job: &str,
        is_success: bool,
        error: &Value,
        outcome: Option<&str>,
    ) -> Done<Option<Run>> {
        let now = self.now().await?;
        let detail = if is_success {
            Value::Null
        } else {
            self.shown(error).await?
        };
        let Some(before) = self.recoverable(id, job).await? else {
            return Ok(None);
        };
        if self.has_live_owner(&before).await? {
            return Ok(None);
        }
        let status = if is_success { "completed" } else { "failed" };
        // Nobody else changed the run since the check of its owner.
        let statement = "UPDATE executions SET status=?, finished_at=?, error=?, handoff_pending=0, \
                         handoff_started_at=NULL, delivery_outcome=? WHERE id=? AND status=? AND process_id=?";
        let values = vec![
            status.into(),
            now.into(),
            detail,
            outcome.into(),
            id.into(),
            get(&before, "status").clone(),
            get(&before, "process_id").clone(),
        ];
        let limit = Some(self.limit().await?);
        let run = self
            .change(id, statement.to_owned(), values, outcome, limit)
            .await?;
        self.count_finish(run.as_ref(), outcome).await?;
        Ok(run)
    }

    /// `execution_owner_live(id, job_id)`.
    pub async fn is_owned(&self, id: &str, job: &str) -> Done<bool> {
        match self.recoverable(id, job).await? {
            Some(run) => self.has_live_owner(&run).await,
            None => Ok(false),
        }
    }

    /// `settle_delivery_outcome(id, outcome)`.
    pub async fn settle_delivery(&self, id: &str, outcome: &str) -> Done<bool> {
        let (id, outcome) = (id.to_owned(), outcome.to_owned());
        self.write(move |base| {
            let count = base.execute(
                "UPDATE executions SET delivery_outcome=? WHERE id=? AND delivery_outcome='queued' AND status IN \
                 ('completed','failed','unknown')",
                params![outcome, id],
            )?;
            Ok(count == 1)
        })
        .await
    }

    /// The time after which a run of a living program counts as stuck. `None` is never.
    async fn stale_after(&self) -> Done<Option<f64>> {
        let inactivity: f64 = ask(
            &self.near,
            "cron.scheduler:_cron_inactivity_seconds",
            json!([]),
        )
        .await?;
        if !inactivity.is_finite() || inactivity <= 0.0 {
            return Ok(None);
        }
        let script: f64 = ask(
            &self.near,
            "cron.scheduler_script:_get_script_timeout",
            json!([]),
        )
        .await?;
        Ok(Some(
            (inactivity * CLAIM_HEADROOM)
                .max(script)
                .max(LIVE_OWNER_STALE),
        ))
    }

    /// Whether another program takes the run just now.
    async fn is_handed_off(&self, run: &Run) -> Done<bool> {
        let Some(since) = get(run, "handoff_started_at").as_f64() else {
            return Ok(false);
        };
        if !python::is_true(get(run, "handoff_pending")) {
            return Ok(false);
        }
        let now: f64 = ask(&self.near, "time:time", json!([])).await?;
        Ok(now - since < HANDOFF_GRACE)
    }

    /// `recover_interrupted_executions()`: closes the runs of programs that are gone.
    pub async fn recover_interrupted(&self) -> Done<usize> {
        let time = clock::now_of(&self.near, "cron.executions:_hermes_now").await?;
        let runs = self
            .read(|base| {
                Ok(all(
                    base,
                    "SELECT id, status, process_id, pid, process_started_at, handoff_pending, handoff_started_at, \
                     claimed_at, progress_at FROM executions WHERE status IN ('claimed','running')",
                    (),
                )?)
            })
            .await?;
        let mut stale_after = None;
        let mut lost = Vec::new();
        for run in runs {
            if *get(&run, "process_id") == *self.owner.id {
                continue;
            }
            let mut reason = OWNER_GONE;
            if owner_is_live(&self.near, &run).await? {
                let limit = match stale_after {
                    Some(limit) => limit,
                    None => *stale_after.insert(self.stale_after().await?),
                };
                let at = Some(get(&run, "progress_at")).filter(|at| python::is_true(at));
                let at = at.unwrap_or_else(|| get(&run, "claimed_at"));
                let Some(limit) = limit else {
                    continue;
                };
                let (_, at) = super::timing::read_time(&self.near, at, time.zone()).await?;
                if time.since(&at) <= limit {
                    continue;
                }
                reason = OWNER_WEDGED;
            }
            if !self.is_handed_off(&run).await? {
                lost.push((run, reason));
            }
        }
        if lost.is_empty() {
            return Ok(0);
        }
        let (now, limit) = (time.iso(), self.limit().await?);
        let recovered = self
            .write(move |base| {
                let mut recovered = Vec::new();
                for (run, reason) in lost {
                    let same = ["id", "status", "process_id", "pid", "handoff_pending",
                        "handoff_started_at", "claimed_at", "progress_at"];
                    let mut values = vec![json!(now), json!(reason)];
                    values.extend(same.map(|name| get(&run, name).clone()));
                    let count = base.execute(
                        "UPDATE executions SET status='unknown', finished_at=?, error=?, handoff_pending=0, \
                         handoff_started_at=NULL WHERE id=? AND status=? AND process_id=? AND pid=? AND \
                         handoff_pending=? AND handoff_started_at IS ? AND claimed_at=? AND progress_at IS ?",
                        params_from_iter(values.iter().map(crate::sqlite::bound)),
                    )?;
                    if count > 0 {
                        recovered.extend(fetch(base, &python::str_of(get(&run, "id")))?);
                    }
                }
                if !recovered.is_empty() {
                    prune(base, limit)?;
                }
                Ok(recovered)
            })
            .await?;
        for run in &recovered {
            self.tell(run, None).await?;
        }
        Ok(recovered.len())
    }

    /// `terminalize_dead_owner(id, reason=reason)`.
    pub async fn end_of_dead_owner(&self, id: &str, reason: &str) -> Done<bool> {
        let now = self.now().await?;
        let Some(run) = self.get(id).await? else {
            return Ok(false);
        };
        let is_open = matches!(get(&run, "status").as_str(), Some("claimed" | "running"));
        if !is_open
            || *get(&run, "process_id") == *self.owner.id
            || owner_is_live(&self.near, &run).await?
            || self.is_handed_off(&run).await?
        {
            return Ok(false);
        }
        let values = vec![
            now.into(),
            reason.into(),
            id.into(),
            get(&run, "status").clone(),
            get(&run, "process_id").clone(),
            get(&run, "pid").clone(),
        ];
        self.give_up(id, "status=? AND process_id=? AND pid=?", values)
            .await
    }

    /// `give_up_execution(id, reason=reason)`.
    pub async fn give_up_own(&self, id: &str, reason: &str) -> Done<bool> {
        let values = vec![
            self.now().await?.into(),
            reason.into(),
            id.into(),
            self.owner.id.clone().into(),
            self.owner.pid.into(),
        ];
        let guard = "status IN ('claimed','running') AND process_id=? AND pid=?";
        self.give_up(id, guard, values).await
    }

    async fn give_up(&self, id: &str, guard: &str, values: Vec<Value>) -> Done<bool> {
        let statement = format!(
            "UPDATE executions SET status='unknown', finished_at=?, error=?, handoff_pending=0, \
             handoff_started_at=NULL WHERE id=? AND {guard}"
        );
        let limit = Some(self.limit().await?);
        Ok(self
            .change(id, statement, values, None, limit)
            .await?
            .is_some())
    }

    /// `list_executions(job_id=job, limit=limit, before_claimed_at=before)`.
    pub async fn list(
        &self,
        job: Option<&str>,
        limit: i64,
        before: Option<&str>,
    ) -> Done<Vec<Run>> {
        let mut guards = Vec::new();
        let mut values = Vec::new();
        if let Some(job) = job {
            guards.push("job_id=?");
            values.push(Value::from(job));
        }
        if let Some(before) = before {
            guards.push("(julianday(claimed_at), claimed_at) < (julianday(?), ?)");
            values.extend([Value::from(before), Value::from(before)]);
        }
        let guard = if guards.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", guards.join(" AND "))
        };
        values.push(limit.clamp(1, 500).into());
        let statement = format!("SELECT * FROM executions{guard} {NEWEST_FIRST} LIMIT ?");
        self.read(move |base| {
            let values = params_from_iter(values.iter().map(crate::sqlite::bound));
            Ok(all(base, &statement, values)?)
        })
        .await
    }

    /// `get_execution(id)`.
    pub async fn get(&self, id: &str) -> Done<Option<Run>> {
        let id = id.to_owned();
        self.read(move |base| Ok(fetch(base, &id)?)).await
    }

    /// `live_inflight_execution(job_id)`.
    pub async fn in_flight(&self, job: &str) -> Done<Option<Run>> {
        let job = job.to_owned();
        let run = self.read(move |base| {
            let statement = format!(
                "SELECT * FROM executions WHERE job_id=? AND status != 'missed' {NEWEST_FIRST} LIMIT 1"
            );
            Ok(first(base, &statement, [job])?)
        });
        let Some(run) = run.await? else {
            return Ok(None);
        };
        let is_open = matches!(get(&run, "status").as_str(), Some("claimed" | "running"));
        Ok(if is_open && owner_is_live(&self.near, &run).await? {
            Some(run)
        } else {
            None
        })
    }

    /// `live_executions(job_ids)`: the newest open run of each job.
    pub async fn live(&self, jobs: Vec<String>) -> Done<Map<String, Value>> {
        let mut live = Map::new();
        if jobs.is_empty() {
            return Ok(live);
        }
        let places = vec!["?"; jobs.len()].join(",");
        let runs = self.read(move |base| {
            let statement = format!(
                "SELECT * FROM executions WHERE job_id IN ({places}) AND status IN ('claimed', 'running') \
                 {NEWEST_FIRST}"
            );
            Ok(all(base, &statement, params_from_iter(jobs))?)
        });
        for run in runs.await? {
            let job = python::str_of(get(&run, "job_id"));
            if !live.contains_key(&job) && self.has_live_owner(&run).await? {
                live.insert(job, Value::Object(run));
            }
        }
        Ok(live)
    }

    /// `latest_executions(job_ids)`: the newest run of each job.
    pub async fn latest(&self, jobs: Vec<String>) -> Done<Map<String, Value>> {
        if jobs.is_empty() {
            return Ok(Map::new());
        }
        let places = vec!["?"; jobs.len()].join(",");
        let runs = self.read(move |base| {
            let statement = format!(
                "SELECT e.* FROM executions e WHERE e.id IN (SELECT id FROM (SELECT id, ROW_NUMBER() OVER (PARTITION \
                 BY job_id {NEWEST_FIRST}) AS rn FROM executions WHERE job_id IN ({places})) WHERE rn=1)"
            );
            Ok(all(base, &statement, params_from_iter(jobs))?)
        });
        let with_job = |run: Run| (python::str_of(get(&run, "job_id")), Value::Object(run));
        Ok(runs.await?.into_iter().map(with_job).collect())
    }

    /// The completed runs of a job for one planned time.
    pub async fn completed_at(&self, job: &str, instant: &str) -> Done<Vec<Run>> {
        let (job, instant) = (job.to_owned(), instant.to_owned());
        self.read(move |base| {
            Ok(all(
                base,
                "SELECT id, finished_at, claimed_at FROM executions WHERE job_id=? AND scheduled_instant=? AND \
                 status='completed'",
                params![job, instant],
            )?)
        })
        .await
    }

    /// Whether a run for this planned time is open.
    pub async fn is_open_at(&self, job: &str, instant: &str) -> Done<bool> {
        let (job, instant) = (job.to_owned(), instant.to_owned());
        self.read(move |base| {
            let found = first(
                base,
                "SELECT 1 FROM executions WHERE job_id=? AND scheduled_instant=? AND status IN \
                 ('claimed','running') LIMIT 1",
                params![job, instant],
            )?;
            Ok(found.is_some())
        })
        .await
    }
}

/// How a run ended.
pub enum End<'a> {
    Completed,
    Failed { error: &'a Value },
    Cancelled { is_success: bool, error: &'a Value },
}

/// `settle_unstarted_execution(id, job_id, error)`: closes a run that never started.
pub async fn settle_unstarted(near: &Live<'_>, id: &Value, job: &Value, error: &str) -> Done<()> {
    let finish = near.other("cron.executions:finish_execution");
    let done = finish
        .call_named::<Value>("", [id], json!({"success": false, "error": error}))
        .await;
    let Err(wrong) = done else {
        return Ok(());
    };
    let known = ["sqlite3:Error", "builtins:OSError"];
    if !ferrmes_access::access::ask::is_a(near, &wrong, &known).await? {
        return Err(wrong);
    }
    let text = format!(
        "Job '{}': failed to close execution receipt {} ({error}): {}",
        python::str_of(job),
        python::str_of(id),
        wrong.text()
    );
    log_to(near, "cron.executions", "error", &text).await
}

/// `_emit_execution_state(run, delivery_outcome=outcome)`: the monitoring must not stop a run.
pub async fn emit(near: &Live<'_>, run: &Value, outcome: &Value) -> Done<()> {
    let emit = near.other("agent.monitoring.cron_health:emit_execution_state");
    let named = json!({"delivery_outcome": outcome});
    quiet(
        emit.call_named::<Value>("", [Plain(run.clone())], named)
            .await,
    )
}

fn fetch(base: &Connection, id: &str) -> Result<Option<Run>, Problem> {
    Ok(first(base, "SELECT * FROM executions WHERE id=?", [id])?)
}

/// `_prune_unlocked(connection)`: only the newest finished runs stay.
fn prune(base: &Connection, limit: i64) -> Step<()> {
    let statement = format!(
        "DELETE FROM executions WHERE id IN (SELECT id FROM executions WHERE status IN {FINISHED} ORDER BY \
         julianday(finished_at) DESC, finished_at DESC, julianday(claimed_at) DESC, claimed_at DESC, id DESC LIMIT -1 \
         OFFSET ?)"
    );
    base.execute(&statement, [limit])?;
    Ok(())
}

/// `_initialize_schema(connection)`.
pub fn make_tables(base: &Connection) -> Step<()> {
    // The text is the one of Hermes with its spaces, because the database keeps it.
    base.execute(
        "CREATE TABLE IF NOT EXISTS executions (
             id TEXT PRIMARY KEY,
             job_id TEXT NOT NULL,
             source TEXT NOT NULL,
             process_id TEXT NOT NULL,
             pid INTEGER NOT NULL,
             process_started_at INTEGER,
             status TEXT NOT NULL CHECK(status IN
               ('claimed','running','completed','failed','unknown','cancelled','missed')),
             handoff_pending INTEGER NOT NULL DEFAULT 0,
             handoff_started_at REAL,
             claimed_at TEXT NOT NULL,
             started_at TEXT,
             finished_at TEXT,
             error TEXT
           )",
        (),
    )?;
    widen_status(base)?;
    let add = |definition: &str| add_column(base, "executions", definition);
    add("handoff_pending INTEGER NOT NULL DEFAULT 0")?;
    add("handoff_started_at REAL")?;
    base.execute(
        "CREATE INDEX IF NOT EXISTS idx_executions_job_claimed ON executions(job_id, claimed_at DESC, id DESC)",
        (),
    )?;
    base.execute(
        "CREATE INDEX IF NOT EXISTS idx_executions_status_claimed ON executions(status, claimed_at DESC, id DESC)",
        (),
    )?;
    add("delivery_outcome TEXT")?;
    add("scheduled_instant TEXT")?;
    add("progress_at TEXT")?;
    base.execute(
        "CREATE INDEX IF NOT EXISTS idx_executions_occurrence ON executions(job_id, scheduled_instant) WHERE \
         status='completed'",
        (),
    )?;
    Ok(())
}

/// `_widen_status_check(connection)`: an old table does not allow the newer states. `SQLite` can only make a new one.
fn widen_status(base: &Connection) -> Step<()> {
    let old = |base: &Connection| -> Step<Option<String>> {
        let table = first(
            base,
            "SELECT sql FROM sqlite_master WHERE type='table' AND name='executions'",
            (),
        )?;
        let text = table.and_then(|table| Some(get(&table, "sql").as_str()?.to_owned()));
        Ok(text.filter(|text| !text.is_empty() && !text.contains("'missed'")))
    };
    if old(base)?.is_none() {
        return Ok(());
    }
    base.execute_batch("BEGIN IMMEDIATE")?;
    let widened = (|| {
        // Another program can be faster.
        let Some(text) = old(base)? else {
            return Ok(());
        };
        let columns = all(base, "PRAGMA table_info(executions)", ())?;
        let columns: Vec<&str> = columns
            .iter()
            .filter_map(|column| get(column, "name").as_str())
            .collect();
        let columns = columns.join(", ");
        let text = text.replacen("'unknown')", "'unknown','cancelled','missed')", 1);
        base.execute_batch(&format!(
            "ALTER TABLE executions RENAME TO executions_pre_widen;
             {text};
             INSERT INTO executions ({columns}) SELECT {columns} FROM executions_pre_widen;
             DROP TABLE executions_pre_widen;"
        ))?;
        Ok(())
    })();
    base.execute_batch(if widened.is_ok() {
        "COMMIT"
    } else {
        "ROLLBACK"
    })?;
    widened
}
