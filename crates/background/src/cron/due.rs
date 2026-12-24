//! Which jobs run now: `get_due_jobs` of `cron/jobs.py`, with the repairs of the file that it makes, and
//! `cron/missed_runs.py`.

use ferrmes_access::access::ask::{Done, ask, except, is_a};
use ferrmes_base::{
    python,
    rules::{live::Live, values::Plain},
    time::Moment,
};
use serde_json::{Value, json};
use uuid::Uuid;

use super::{
    Job, claims, clock, dispatch_hold,
    executions::Runs,
    extra, get, health, hold, log_to, occurrences, output, record,
    store::{Store, place_of},
    timing::{self, ONESHOT_GRACE, Stale, Times, lateness_kind, next_run},
    when::When,
};

const MOST_COUNTED: i64 = 1000;
const RETENTION_DAYS: f64 = 7.0;
const RECENT: usize = 20;
const LOG: &str = "cron.jobs";

/// What the scan does after the file is saved.
enum After {
    CountMissed(Job),
    CountCatchUp,
    Book {
        job: Job,
        count: i64,
        first: Value,
        detail: String,
    },
}

struct Scan<'a> {
    store: Store<'a>,
    times: Times,
    /// The jobs in the file.
    jobs: Vec<Job>,
    is_changed: bool,
    removed: Vec<String>,
    after: Vec<After>,
}

/// A job that has a time, and this time.
struct Planned {
    next: Value,
    raw: Moment,
    time: When,
}

/// `get_due_jobs()`.
pub async fn jobs(near: &Live<'_>) -> Done<Vec<Job>> {
    let store = Store::open(near).await?;
    let scan = async {
        let jobs = store.load().await?;
        let scan = Scan {
            store: Store::open(near).await?,
            times: Times::read(near).await?,
            jobs,
            is_changed: false,
            removed: Vec::new(),
            after: Vec::new(),
        };
        scan.run().await
    };
    store.locked(scan).await
}

/// `job.get("name", job.get("id"))`, for a job that has an id.
fn name(job: &Job) -> String {
    record::label(job)
}

impl Scan<'_> {
    async fn log(&self, level: &str, text: &str) -> Done<()> {
        log_to(&self.store.near, LOG, level, text).await
    }

    /// Changes fields of a job in the file.
    fn persist(&mut self, id: &Value, fields: impl IntoIterator<Item = (&'static str, Value)>) {
        if let Some(place) = place_of(&self.jobs, id) {
            record::update(&mut self.jobs[place], fields);
            self.is_changed = true;
        }
    }

    fn retire(&mut self, id: &Value) {
        if let Some(place) = place_of(&self.jobs, id) {
            self.jobs.remove(place);
            self.removed.push(python::str_of(id));
            self.is_changed = true;
        }
    }

    async fn run(mut self) -> Done<Vec<Job>> {
        self.repair_records();
        let all: Vec<Job> = self.jobs.iter().cloned().map(record::with_skills).collect();
        let run_ttl = claims::oneshot_ttl(&self.store.near).await?;
        self.sweep_completed().await?;
        let mut due = Vec::new();
        for mut job in all {
            if place_of(&self.jobs, get(&job, "id")).is_none()
                || record::is_over(&job)
                || !record::is_enabled(&job)
            {
                continue;
            }
            if record::has_pause_marker(&job) {
                self.disable_half_paused(&job).await?;
                continue;
            }
            match except(self.is_due(&mut job, run_ttl).await)? {
                Ok(true) => due.push(job),
                Ok(false) => {}
                Err(error) => {
                    let known = ["name", "id"].map(|name| get(&job, name));
                    let known = known.into_iter().find(|name| python::is_true(name));
                    let shown = known.map_or_else(|| "'?'".to_owned(), python::repr);
                    let text = format!(
                        "Skipping malformed cron job {shown} during due scan: {}",
                        error.text()
                    );
                    self.log("error", &text).await?;
                }
            }
        }
        let near = self.store.near.clone();
        if self.is_changed {
            let saved = self.store.save(&self.jobs, &self.removed, false).await;
            if let Err(error) = saved {
                if !is_a(&near, &error, &["builtins:OSError"]).await? {
                    return Err(error);
                }
                let consequence = "due-scan repairs not persisted";
                health::note_unwritable(&near, &error, consequence, "scan", &[], None).await?;
                return Ok(due);
            }
        }
        health::end_recovery(&near, &self.store.paths.folder).await?;
        for step in std::mem::take(&mut self.after) {
            self.finish(step).await?;
        }
        Ok(due)
    }

    async fn finish(&self, step: After) -> Done<()> {
        let near = &self.store.near;
        match step {
            After::CountMissed(job) => {
                let args = [Plain(Value::Object(job))];
                near.function::<Value>("cron.jobs:record_cron_missed", args)
                    .await
                    .map(drop)
            }
            After::CountCatchUp => occurrences::count_catch_up(&self.store).await,
            After::Book {
                job,
                count,
                first,
                detail,
            } => {
                let id = python::str_of(get(&job, "id"));
                let book = async {
                    Runs::open(near)
                        .await?
                        .record_missed(&id, count, &first, &detail)
                        .await
                };
                if let Err(error) = except(book.await)? {
                    let text = format!(
                        "Job '{id}': could not book its missed occurrences: {}",
                        error.text()
                    );
                    self.log("warning", &text).await?;
                }
                Ok(())
            }
        }
    }

    /// `_normalize_due_scan_records(jobs)`.
    fn repair_records(&mut self) {
        for job in &mut self.jobs {
            if !python::is_true(get(job, "id")) {
                let old = job.shift_remove("job_id").filter(python::is_true);
                let new = || Uuid::new_v4().simple().to_string()[..12].into();
                job.insert("id".to_owned(), old.unwrap_or_else(new));
                self.is_changed = true;
            }
            if !get(job, "schedule").is_object() {
                job.insert("schedule".to_owned(), json!({}));
                self.is_changed = true;
            }
            for field in ["next_run_at", "last_run_at"] {
                let value = get(job, field);
                let is_time = value
                    .as_str()
                    .is_some_and(|text| Moment::from_iso(text).is_some());
                if !value.is_null() && !is_time {
                    job.shift_remove(field);
                    self.is_changed = true;
                }
            }
        }
    }

    /// `_sweep_completed_oneshots(jobs, now)`: old jobs that ran once go away.
    async fn sweep_completed(&mut self) -> Done<()> {
        let near = self.store.near.clone();
        let days = output::setting(&near, "completed_retention_days").await?;
        let days = match days {
            Some(days) => python::number(&days).unwrap_or(RETENTION_DAYS),
            None => RETENTION_DAYS,
        };
        if days <= 0.0 {
            return Ok(());
        }
        let cutoff = self.times.now.after(-days * 86400.0);
        let mut kept = Vec::with_capacity(self.jobs.len());
        for job in std::mem::take(&mut self.jobs) {
            let last = get(&job, "last_run_at");
            let is_done = get(&job, "state") == "completed" && record::kind(&job) == "once";
            let time = if is_done && last.is_string() {
                clock::parse_aware(&near, last, self.times.home()).await?
            } else {
                None
            };
            if time.is_none_or(|time| time >= cutoff) {
                kept.push(job);
                continue;
            }
            self.is_changed = true;
            self.removed.push(python::str_of(get(&job, "id")));
            let text = format!(
                "Job '{}': pruning completed one-shot record (finished {}, retention {days:.1} days)",
                name(&job),
                python::str_of(last)
            );
            self.log("info", &text).await?;
        }
        self.jobs = kept;
        Ok(())
    }

    /// `_self_disable_half_paused(job)`.
    async fn disable_half_paused(&mut self, job: &Job) -> Done<()> {
        let id = get(job, "id");
        let text = format!(
            "Job '{}' ({}) has pause markers while enabled=true; self-disabling so it cannot fire (pause must be \
             authoritative).",
            name(job),
            python::str_of(id)
        );
        self.log("error", &text).await?;
        let mut fields = vec![("enabled", false.into()), ("state", "paused".into())];
        if !python::is_true(get(job, "paused_at")) {
            fields.push(("paused_at", self.times.now.iso().into()));
        }
        if !python::is_true(get(job, "paused_reason")) {
            let reason = "auto-disabled: enabled+paused contradiction";
            fields.push(("paused_reason", reason.into()));
        }
        self.persist(id, fields);
        Ok(())
    }

    /// The next planned time of a job after now.
    async fn recompute(&self, job: &Job) -> Done<Option<String>> {
        extra::next(&self.store.near, &self.times, job).await
    }

    /// `_restore_unclaimed_slot(job)`.
    async fn restore_unclaimed(&mut self, job: &mut Job) -> Done<Option<Value>> {
        let slot = occurrences::unclaimed(&self.store.near, job, &self.times.now).await?;
        let Some(slot) = slot else {
            return Ok(None);
        };
        let text = format!(
            "Job '{}' ({}): occurrence {slot} was taken off the schedule but never claimed (scheduler stopped before \
             dispatch); restoring it as the due instant (was {}).",
            name(job),
            python::str_of(get(job, "id")),
            python::str_of(get(job, "next_run_at"))
        );
        self.log("warning", &text).await?;
        let id = get(job, "id").clone();
        if let Some(place) = place_of(&self.jobs, &id) {
            self.jobs[place].shift_remove("pending_slot");
        }
        self.persist(&id, [("next_run_at", slot.as_str().into())]);
        job.shift_remove("pending_slot");
        job.insert("next_run_at".to_owned(), slot.as_str().into());
        Ok(Some(slot.into()))
    }

    /// `_recover_missing_next_run(job)`.
    async fn recover_missing(&mut self, job: &mut Job) -> Done<Option<Value>> {
        let near = self.store.near.clone();
        let zone = clock::zone_of_job(&near, job).await?;
        let schedule = get(job, "schedule")
            .as_object()
            .cloned()
            .unwrap_or_default();
        let last = get(job, "last_run_at");
        let once = timing::oneshot_run(&near, &self.times, &schedule, last, zone.as_ref()).await?;
        let (next, kind) = match once {
            Some(next) => (next, "one-shot"),
            None if record::is_recurring(job) => match self.recompute(job).await? {
                Some(next) => (next.into(), record::kind(job)),
                None => return Ok(None),
            },
            None => return Ok(None),
        };
        let text = format!(
            "Job '{}' had no next_run_at; recovering {kind} run at {}",
            name(job),
            python::str_of(&next)
        );
        self.log("info", &text).await?;
        let mut fields = vec![("next_run_at", next.clone())];
        if record::is_recoverable_error(job) {
            fields.push(("state", "scheduled".into()));
        }
        self.persist(&get(job, "id").clone(), fields.clone());
        record::update(job, fields);
        Ok(Some(next))
    }

    /// `_evaluate_due_job(job, run_claim_ttl)`.
    async fn is_due(&mut self, job: &mut Job, run_ttl: f64) -> Done<bool> {
        let near = self.store.near.clone();
        let now = self.times.now.clone();
        let is_once = record::kind(job) == "once";
        if is_once && claims::is_live(&near, get(job, "run_claim"), &now, run_ttl).await? {
            return Ok(false);
        }
        let next = match self.restore_unclaimed(job).await? {
            Some(slot) => slot,
            None if python::is_true(get(job, "next_run_at")) => get(job, "next_run_at").clone(),
            None => match self.recover_missing(job).await? {
                Some(next) => next,
                None => return Ok(false),
            },
        };
        let zone = clock::zone_of_job(&near, job).await?;
        let own_zone = zone.as_ref().unwrap_or(self.times.home());
        let (raw, time) = timing::read_time(&near, &next, own_zone).await?;
        let mut planned = Planned { next, raw, time };
        let is_recurring = record::is_recurring(job);
        let is_manual = *get(job, "manual_run_at") == planned.next;
        let id = get(job, "id").clone();
        if !is_manual && occurrences::is_completed(&near, job, &planned.next).await? {
            if is_recurring && let Some(next) = self.recompute(job).await? {
                self.persist(&id, [("next_run_at", next.into())]);
            }
            return Ok(false);
        }
        let is_cron = record::kind(job) == "cron";
        if is_cron && !is_manual && zone.is_none() && self.repair_shifted(job, &planned).await? {
            return Ok(false);
        }
        planned.time = self.rearm_stale_error(job, &planned).await?;
        if planned.time > now || occurrences::holds(&near, &self.times, job, &planned.time).await? {
            return Ok(false);
        }
        let instant = if is_manual {
            None
        } else {
            clock::instant(get(job, "next_run_at"))
        };
        job.insert("_scheduled_instant".to_owned(), instant.into());
        if is_cron && !is_manual && self.reanchor(job, &planned).await? {
            return Ok(false);
        }
        let minutes = get(job, "grace_minutes");
        let mut grace = timing::grace(&near, &self.times, get(job, "schedule"), minutes).await?;
        let spread = python::whole_number(get(job, "_spread_seconds")).unwrap_or(0);
        if spread != 0 {
            grace = grace.max(spread + 60);
        }
        if is_recurring && !is_manual && self.skip_missed(job, &planned, grace).await? {
            return Ok(false);
        }
        if is_once {
            if self.retire_expired(job, &planned).await? || self.is_used_up(job).await? {
                return Ok(false);
            }
            let by = claims::machine_id_by_name(&near).await?;
            let mut claim = record::claim(&now.iso(), &by);
            if now.since(&planned.time) > ONESHOT_GRACE {
                claim["outage"] = true.into();
            }
            job.insert("run_claim".to_owned(), claim.clone());
            self.persist(&id, [("run_claim", claim)]);
        }
        if is_recurring && !is_manual {
            let late = now.since(&planned.time).max(0.0);
            #[expect(clippy::cast_precision_loss, reason = "both are a day at most")]
            let kind = lateness_kind(late - spread as f64, grace as f64);
            let stamp = json!({
                "scheduled_at": planned.next,
                "dispatched_at": now.iso(),
                "lateness_seconds": rounded(late),
                "kind": kind,
            });
            job.insert("last_dispatch".to_owned(), stamp.clone());
            let slot = occurrences::stamp(&near, &planned.next, &now).await?;
            self.persist(&id, [("last_dispatch", stamp), ("pending_slot", slot)]);
        }
        Ok(true)
    }

    /// `_repair_timezone_shifted_cron(job)`: the clock changed between the plan and now, and it is not the hour yet.
    async fn repair_shifted(&mut self, job: &Job, planned: &Planned) -> Done<bool> {
        let now = self.times.now.clone();
        let Some(raw) = When::from_moment(planned.raw) else {
            return Ok(false);
        };
        let is_shifted = raw.offset_as_text() != now.offset_as_text();
        if planned.time > now || !is_shifted || planned.raw.clock() <= now.clock() {
            return Ok(false);
        }
        let Some(next) = self.recompute(job).await? else {
            return Ok(false);
        };
        let text = format!(
            "Job '{}' next_run_at offset changed ({} -> {}). Recomputing cron run to preserve local wall-clock \
             intent: {next}",
            name(job),
            raw.offset_as_text(),
            now.offset_as_text()
        );
        self.log("info", &text).await?;
        self.persist(get(job, "id"), [("next_run_at", next.into())]);
        Ok(true)
    }

    /// `_job_is_stale_error_recurring(job, schedule, now)`: the job failed and did not start again for a whole period.
    #[expect(clippy::cast_precision_loss, reason = "the grace is two hours at most")]
    async fn is_stuck(&self, job: &Job) -> Done<bool> {
        let near = &self.store.near;
        let now = &self.times.now;
        let id = Some(get(job, "id")).filter(|id| python::is_true(id));
        let id = id.map(python::str_of).unwrap_or_default();
        if get(job, "last_status") != "error"
            || hold::is_held(near, job, now).await?
            || claims::is_running_here(near, &id).await?
            || claims::is_live(near, get(job, "fire_claim"), now, claims::FIRE_CLAIM_TTL).await?
        {
            return Ok(false);
        }
        let read = async |name| clock::parse_aware(near, get(job, name), now.zone()).await;
        let Some(mut last) = read("last_run_at").await? else {
            return Ok(false);
        };
        if let Some(resumed) = read(record::RESUMED_AT).await?
            && resumed > last
        {
            last = resumed;
        }
        let age = now.since(&last);
        let schedule = get(job, "schedule");
        let grace = timing::grace(near, &self.times, schedule, &Value::Null).await? as f64;
        let period = timing::cadence(&self.times, schedule).unwrap_or(grace);
        Ok(age >= 0.0 && age > period + grace)
    }

    /// `_rearm_stale_error_recurring(job)`: the time that counts now.
    async fn rearm_stale_error(&mut self, job: &mut Job, planned: &Planned) -> Done<When> {
        let now = self.times.now.clone();
        let old = planned.time.clone();
        if !record::is_recurring(job) || old <= now || !self.is_stuck(job).await? {
            return Ok(old);
        }
        let next = if record::kind(job) == "interval" {
            Some(now.iso())
        } else {
            self.recompute(job).await?
        };
        let Some(next) = next else {
            return Ok(old);
        };
        let near = self.store.near.clone();
        let next = Value::String(next);
        let time = clock::parse_aware(&near, &next, now.zone()).await?;
        let Some(time) = time.filter(|time| *time < old) else {
            return Ok(old);
        };
        let id = get(job, "id").clone();
        let text = format!(
            "cron.persisted_error.recovered job='{}' id={} — recurring job wedged in stale last_status=error without \
             re-firing for a full cadence; re-arming next_run_at to {} so it re-dispatches without force-run/resume",
            name(job),
            python::str_of(&id),
            python::str_of(&next)
        );
        self.log("warning", &text).await?;
        let entry = json!({
            "job_id": id,
            "name": known_name(job),
            "previous_next_run_at": planned.next,
            "rearmed_at": clock::now(&near).await?.iso(),
        });
        self.remember("persisted_error_recoveries", entry).await?;
        job.insert("next_run_at".to_owned(), next.clone());
        self.persist(&id, [("next_run_at", next)]);
        Ok(time)
    }

    /// `_append_telemetry_record(...)`: a list for a person who looks for the reason of a late run.
    async fn remember(&self, name: &str, entry: Value) -> Done<()> {
        let near = &self.store.near;
        let count = near
            .other(&format!("cron.jobs:_{name}"))
            .field::<i64>("")
            .await?;
        let names = near.other("cron.jobs:__dict__");
        names.put("", format!("_{name}"), count + 1).await?;
        let recent = near.other(&format!("cron.jobs:_{name}_recent"));
        recent.call::<Value>("append", [&entry]).await?;
        if recent.length().await? > RECENT {
            recent.call::<Value>("pop", [0]).await?;
        }
        let line = python::json_dumps(&entry).unwrap_or_default();
        let file = self.store.paths.folder.join(format!("{name}.jsonl"));
        if let Err(error) = append(&file, &line) {
            let text = format!("Could not append {name}.jsonl record: {}", error.text());
            self.log("debug", &text).await?;
        }
        Ok(())
    }

    /// `_reanchor_stale_cron(job)`: whether the time is not one of the schedule any more.
    async fn reanchor(&mut self, job: &Job, planned: &Planned) -> Done<bool> {
        let schedule = get(job, "schedule");
        let (label, id) = (name(job), python::str_of(get(job, "id")));
        let expression = python::repr(&schedule["expr"]);
        let next = python::str_of(&planned.next);
        match timing::why_stale(schedule, &planned.raw, &planned.time) {
            Stale::Fits => Ok(false),
            Stale::Edited => {
                if hold::is_recovery(job, &planned.next) || hold::is_retry(job, &planned.next) {
                    let text = format!(
                        "cron.off_lattice_fire job='{label}' id={id} expr={expression} at={next}"
                    );
                    self.log("info", &text).await?;
                    return Ok(false);
                }
                let new = self.recompute(job).await?;
                let text = format!(
                    "Job '{label}' next_run_at {next} does not match its current cron expression {expression} (direct \
                     jobs.json edit?); re-anchoring to {} without firing.",
                    new.as_deref().unwrap_or("None")
                );
                self.log("info", &text).await?;
                if let Some(new) = new {
                    self.persist(get(job, "id"), [("next_run_at", new.into())]);
                }
                Ok(true)
            }
            Stale::ZoneChanged => {
                let raw = When::from_moment(planned.raw);
                let shown = raw
                    .as_ref()
                    .map_or_else(|| "None".to_owned(), When::offset_as_text);
                let time = planned.time.iso();
                let text = format!(
                    "cron.timezone_migration.catch_up job='{label}' id={id} expr={expression} stored={next} \
                     normalized={time} — stored next_run_at carries a pre-migration UTC offset ({shown}, now {}) and \
                     is a legal occurrence at its own wall clock; firing the due run instead of re-anchoring past it.",
                    self.times.now.offset_as_text()
                );
                self.log("warning", &text).await?;
                let entry = json!({
                    "job_id": get(job, "id"),
                    "name": known_name(job),
                    "expr": schedule["expr"],
                    "stored_next_run_at": raw.map(|raw| raw.iso()),
                    "normalized_next_run_at": time,
                    "fired_at": clock::now(&self.store.near).await?.iso(),
                });
                self.remember("timezone_migration_catchups", entry).await?;
                Ok(false)
            }
        }
    }

    /// `count_missed_slots(schedule, first, now, timezone=job)`.
    async fn count_missed(&self, job: &Job, first: &Value) -> Done<i64> {
        let near = &self.store.near;
        let timezone = get(job, "timezone");
        let (mut count, mut at) = (0, first.clone());
        while python::is_true(&at) && count < MOST_COUNTED {
            let time = clock::parse_aware(near, &at, self.times.home()).await?;
            if time.is_none_or(|time| time > self.times.now) {
                break;
            }
            count += 1;
            let next = next_run(near, &self.times, get(job, "schedule"), &at, timezone).await?;
            let next = Value::from(next);
            if next == at {
                break;
            }
            at = next;
        }
        Ok(count)
    }

    /// `fast_forward_missed_recurring(job, grace)`: whether the missed times do not run at all.
    #[expect(clippy::cast_precision_loss, reason = "the grace is a day at most")]
    async fn skip_missed(&mut self, job: &Job, planned: &Planned, grace: i64) -> Done<bool> {
        let now = self.times.now.clone();
        if now.since(&planned.time) <= grace as f64 {
            return Ok(false);
        }
        let Some(new) = self.recompute(job).await? else {
            return Ok(false);
        };
        self.persist(get(job, "id"), [("next_run_at", new.as_str().into())]);
        let missed = self.count_missed(job, &planned.next).await?;
        let stopped = if missed >= MOST_COUNTED {
            format!("; counting stopped at {MOST_COUNTED}")
        } else {
            String::new()
        };
        let start = format!(
            "Job '{}' missed its scheduled time ({}, grace={grace}s).",
            name(job),
            python::str_of(&planned.next)
        );
        let is_later = When::from_iso(&new).is_some_and(|new| new > now);
        let book = |count, detail: &str| After::Book {
            job: job.clone(),
            count,
            first: planned.next.clone(),
            detail: format!("{detail}{stopped}"),
        };
        if is_later && !catches_up(&self.store.near, job).await? {
            let text = format!(
                "{start} Skipping {missed} missed occurrence(s) because catch-up is off for this job; next run: {new}"
            );
            self.log("info", &text).await?;
            self.after.push(After::CountMissed(job.clone()));
            self.after.push(book(
                missed,
                &format!("skipped, catch-up off; next run {new}"),
            ));
            return Ok(true);
        }
        let text = format!(
            "{start} Running now; next run provisionally set to: {new} (re-anchored on completion)"
        );
        self.log("info", &text).await?;
        self.after.push(After::CountCatchUp);
        if missed > 1 {
            self.after
                .push(book(missed - 1, "collapsed into one catch-up run"));
        }
        Ok(false)
    }

    /// `retire_expired_oneshot(job)`: whether it is too late for a job that runs once.
    async fn retire_expired(&mut self, job: &Job, planned: &Planned) -> Done<bool> {
        let near = self.store.near.clone();
        let now = self.times.now.clone();
        if now.since(&planned.time) <= ONESHOT_GRACE {
            return Ok(false);
        }
        let claim = get(job, "run_claim");
        let is_fired = python::is_true(get(job, "fire_claim"));
        let is_claimed = python::is_true(claim) || is_fired;
        let folder = &self.store.paths.folder;
        let due = planned.time.timestamp();
        let start = if is_claimed {
            due
        } else {
            dispatch_hold::grace_start(folder, due, ONESHOT_GRACE)
        };
        if now.timestamp() - start <= ONESHOT_GRACE {
            return Ok(false);
        }
        let next = python::str_of(&planned.next);
        if catches_up(&near, job).await? {
            let text = format!(
                "Job '{}' missed its one-shot time {next}; firing it once now (catch_up on).",
                name(job)
            );
            self.log("info", &text).await?;
            return Ok(false);
        }
        if health::outage_covers(&near, folder, due, ONESHOT_GRACE).await? {
            return Ok(false);
        }
        if claim.get("outage").is_some_and(python::is_true) && !is_fired {
            return Ok(false);
        }
        if !is_claimed {
            output::write_missed(&near, job, &next).await?;
            self.retire(get(job, "id"));
            self.after.push(After::CountMissed(job.clone()));
            self.after.push(After::Book {
                job: job.clone(),
                count: 1,
                first: planned.next.clone(),
                detail: "one-shot past its grace window; catch-up off".to_owned(),
            });
        }
        Ok(true)
    }

    /// `_oneshot_dispatch_limit_reached(job)`.
    async fn is_used_up(&mut self, job: &Job) -> Done<bool> {
        let Some((completed, most)) =
            record::budget(job).filter(|(completed, most)| completed >= most)
        else {
            return Ok(false);
        };
        let near = self.store.near.clone();
        let label = name(job);
        let count = format!("({completed}/{most})");
        if claims::is_running_here(&near, &python::str_of(get(job, "id"))).await? {
            let text = format!(
                "Job '{label}': dispatch limit reached {count} but its run is still in flight in this process — \
                 keeping entry"
            );
            self.log("info", &text).await?;
            return Ok(true);
        }
        let last = get(job, "last_run_at");
        if last.is_null() {
            let text = format!(
                "Job '{label}': one-shot dispatch limit reached {count} — removing stale due entry"
            );
            self.log("info", &text).await?;
        } else {
            let text = format!(
                "Job '{label}': one-shot dispatch limit reached {count} on a record that already completed a run \
                 (last_run_at={}) — removing it WITHOUT firing. This record was re-armed without a budget reset \
                 (pre-#93615 store or hand edit); re-run it with 'hermes cron resume <job> --run-now' (#93524).",
                python::str_of(last)
            );
            self.log("warning", &text).await?;
        }
        self.retire(get(job, "id"));
        output::write_wedged(&near, job).await?;
        Ok(true)
    }
}

/// `job_catches_up(job)`: whether a missed run runs later.
pub async fn catches_up(near: &Live<'_>, job: &Job) -> Done<bool> {
    if let Value::Bool(chosen) = get(job, "catch_up") {
        return Ok(*chosen);
    }
    if record::kind(job) == "once"
        || clock::grace_override(near, get(job, "grace_minutes"))
            .await?
            .is_some()
    {
        return Ok(false);
    }
    let set = output::setting(near, "catch_up_missed").await?;
    Ok(set.is_none_or(|set| set != false))
}

/// `job.get("name") or job.get("id")`.
fn known_name(job: &Job) -> &Value {
    let name = get(job, "name");
    if python::is_true(name) {
        name
    } else {
        get(job, "id")
    }
}

/// `round(seconds, 1)`.
fn rounded(seconds: f64) -> f64 {
    format!("{seconds:.1}").parse().unwrap_or(seconds)
}

/// Adds a line to a file.
pub fn append(file: &std::path::Path, line: &str) -> Done<()> {
    use std::io::Write;
    if let Some(folder) = file.parent() {
        super::files::make_folder(folder)?;
    }
    let open = std::fs::OpenOptions::new()
        .append(true)
        .create(true)
        .open(file);
    super::files::os_at(open.and_then(|mut file| writeln!(file, "{line}")), file)
}

/// The jobs that a rule gives to Python: a value of the wire in a job of a person must stay a plain value.
pub fn as_values(jobs: Vec<Job>) -> Vec<Plain> {
    jobs.into_iter()
        .map(|job| Plain(Value::Object(job)))
        .collect()
}

/// The jobs from a function of Hermes that a test can replace, such as `cron.scheduler:get_due_jobs`.
pub async fn jobs_of(near: &Live<'_>, name: &str) -> Done<Vec<Job>> {
    let jobs: Vec<Plain> = ask(near, name, json!([])).await?;
    let job = |Plain(job)| match job {
        Value::Object(job) => Some(job),
        _ => None,
    };
    Ok(jobs.into_iter().filter_map(job).collect())
}
