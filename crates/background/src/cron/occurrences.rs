//! The planned times of a job, and which of them already ran: `cron/occurrences.py`.

use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    os::unix::fs::OpenOptionsExt,
};

use ferrmes_access::access::ask::{Done, except};
use ferrmes_base::{python, rules::live::Live, time::Moment};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    Job, claims, clock,
    crontab::Crontab,
    executions::Runs,
    files::read_text,
    get, log_to, record,
    store::{Paths, Store},
    timing::{self, Times},
    when::When,
};

const TICK_SLACK: i64 = 60;
const FIRE_CLAIM_SKEW: f64 = 60.0;
const CAUGHT_UP: &str = "catch_up_occurrences";

/// A secret of the computer. Without it each computer would start its jobs in the same second.
fn salt(paths: &Paths) -> String {
    let path = paths.folder.join("spread_salt");
    let made = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path);
    let written = made.and_then(|mut file| {
        let secret: [u8; 16] = std::array::from_fn(|_| fastrand::u8(..));
        let secret: String = secret.iter().map(|byte| format!("{byte:02x}")).collect();
        file.write_all(secret.as_bytes())
    });
    match written {
        Err(error) if error.kind() != io::ErrorKind::AlreadyExists => String::new(),
        _ => read_text(&path)
            .map(|text| python::strip(&text).to_owned())
            .unwrap_or_default(),
    }
}

/// `_spread_grace_seconds(...)`: how late the job can be at this time of its schedule.
async fn spread_grace(near: &Live<'_>, times: &Times, job: &Job, instant: &str) -> Done<i64> {
    let minutes = get(job, "grace_minutes");
    let schedule = get(job, "schedule");
    if clock::grace_override(near, minutes).await?.is_none()
        && let Some(expression) = schedule["expr"].as_str().filter(|text| !text.is_empty())
        && let Ok(cron) = Crontab::read(expression)
    {
        let raw = clock::parse_aware(near, get(job, "next_run_at"), times.home()).await?;
        let zone = clock::zone_of_job(near, job).await?;
        let anchor = raw
            .or_else(|| When::from_iso(instant))
            .map(|anchor| match &zone {
                Some(zone) => anchor.in_zone(zone),
                None => anchor,
            });
        let gap = anchor.and_then(|anchor| Some(cron.next(&anchor)?.since(&anchor)));
        if let Some(gap) = gap.filter(|gap| *gap > 0.0) {
            return Ok(timing::half(gap));
        }
    }
    timing::grace(near, times, schedule, minutes).await
}

/// `spread_offset_seconds(job, job["next_run_at"])`: how many seconds after its time the job starts.
pub async fn spread(near: &Live<'_>, times: &Times, job: &Job) -> Done<i64> {
    let planned = get(job, "next_run_at");
    let jitter = get(job, "jitter_seconds");
    let Some(instant) = clock::instant(planned).filter(|_| python::is_true(jitter)) else {
        return Ok(0);
    };
    if record::kind(job) != "cron" || get(job, "manual_run_at") == planned {
        return Ok(0);
    }
    let cap = spread_grace(near, times, job, &instant).await? - TICK_SLACK;
    let bound = python::whole_number(jitter).unwrap_or(0).min(cap.max(0));
    let salt = salt(&Paths::now(near).await?);
    let key = format!("{salt}|{}|{instant}", python::str_of(get(job, "id")));
    let hash = Sha256::digest(key.as_bytes());
    let number = hash
        .iter()
        .take(8)
        .fold(0_u64, |number, byte| number << 8 | u64::from(*byte));
    let bound = u64::try_from(bound + 1).unwrap_or(1).max(1);
    Ok(i64::try_from(number % bound).unwrap_or(0))
}

/// `spread_holds(job, due_at, now)`: whether the job still waits for its second.
#[expect(clippy::cast_precision_loss, reason = "an hour at most")]
pub async fn holds(near: &Live<'_>, times: &Times, job: &mut Job, due: &When) -> Done<bool> {
    let offset = spread(near, times, job).await?;
    job.insert("_spread_seconds".to_owned(), offset.into());
    Ok(offset > 0 && times.now.since(due) < offset as f64)
}

/// `completed_occurrence(job, instant)`: whether a run for this planned time is done.
pub async fn is_completed(near: &Live<'_>, job: &Job, instant: &Value) -> Done<bool> {
    let Some(instant) = clock::instant(instant) else {
        return Ok(false);
    };
    let id = python::str_of(get(job, "id"));
    let runs = async { Runs::open(near).await?.completed_at(&id, &instant).await };
    let runs = match except(runs.await)? {
        Ok(runs) => runs,
        Err(error) => {
            let text = format!(
                "Cannot check completed occurrence for job {id}: {}",
                error.text()
            );
            log_to(near, "cron.occurrences", "warning", &text).await?;
            return Ok(false);
        }
    };
    let planned = When::from_iso(&instant);
    for run in runs {
        let at = [get(&run, "finished_at"), get(&run, "claimed_at")];
        let at = at
            .into_iter()
            .find(|at| python::is_true(at))
            .unwrap_or(&Value::Null);
        let done = clock::instant(at).as_deref().and_then(When::from_iso);
        // A run that ended before its time was one that a person asked for.
        let is_early = done
            .zip(planned.as_ref())
            .is_some_and(|(done, planned)| planned.since(&done) > FIRE_CLAIM_SKEW);
        if !is_early {
            let text = format!(
                "Job '{}' ({id}): scheduled occurrence {instant} was already completed by execution {} (finished {}); \
                 skipping the due slot without a new run",
                python::str_of(job.get("name").unwrap_or(get(job, "id"))),
                python::str_of(get(&run, "id")),
                python::str_of(at)
            );
            log_to(near, "cron.occurrences", "warning", &text).await?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// `redelivered_occurrence_taken(job, occurrence, current)`: another program sent this time a second time.
pub async fn is_redelivered(
    near: &Live<'_>,
    job: &Job,
    occurrence: &Value,
    current: Option<&str>,
) -> Done<bool> {
    let Some(instant) = clock::instant(occurrence) else {
        return Ok(false);
    };
    if current == Some(&instant) {
        return Ok(false);
    }
    let id = python::str_of(get(job, "id"));
    if Runs::open(near).await?.is_open_at(&id, &instant).await? {
        return Ok(true);
    }
    is_completed(near, job, &instant.into()).await
}

/// `pending_slot_stamp(next_run, now)`.
pub async fn stamp(near: &Live<'_>, planned: &Value, now: &When) -> Done<Value> {
    let by = claims::machine_id_by_name(near).await?;
    Ok(json!({"scheduled_at": planned, "at": now.iso(), "by": by}))
}

/// `unclaimed_pending_slot(job, now)`: a planned time that nobody ran, because the program stopped before.
pub async fn unclaimed(near: &Live<'_>, job: &Job, now: &When) -> Done<Option<String>> {
    let pending = get(job, "pending_slot");
    let slot = pending.get("scheduled_at").and_then(Value::as_str);
    let Some(slot) = slot.filter(|_| record::is_recurring(job)) else {
        return Ok(None);
    };
    let id = job.get("id").map(python::str_of).unwrap_or_default();
    if Moment::from_iso(slot).is_none() || claims::is_running_here(near, &id).await? {
        return Ok(None);
    }
    let own = claims::machine_id_by_name(near).await?;
    let is_own = pending.get("by").is_some_and(|by| *by == *own);
    if !is_own && claims::is_live(near, pending, now, claims::FIRE_CLAIM_TTL).await? {
        return Ok(None);
    }
    Ok(Some(slot.to_owned()))
}

/// `get_catch_up_occurrence_count()`.
pub fn caught_up(paths: &Paths) -> i64 {
    let text = fs::read_to_string(paths.folder.join(CAUGHT_UP)).unwrap_or_default();
    python::integer(text.trim_start_matches('\u{feff}'))
        .unwrap_or(0)
        .max(0)
}

/// `record_catch_up_occurrence()`.
pub async fn count_catch_up(store: &Store<'_>) -> Done<()> {
    let count = caught_up(&store.paths) + 1;
    store.write_marker(CAUGHT_UP, &count.to_string()).await
}
