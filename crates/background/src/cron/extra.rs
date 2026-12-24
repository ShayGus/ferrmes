//! A run that a person asked for, between the planned ones: `cron/extra_fire.py`.

use ferrmes_access::access::ask::Done;
use ferrmes_base::{python, rules::live::Live};
use serde_json::{Map, Value};

use super::{
    Job, clock, get, record,
    timing::{Times, next_run},
    when::When,
};

pub const RESTORE: &str = "manual_run_restore_at";
const CLAIMED: &str = "extra_slot";
const SLOT: [&str; 3] = ["next_run_at", "pending_slot", RESTORE];
const MARKERS: [&str; 3] = ["manual_run_at", RESTORE, "manual_run_prompt"];

/// `queued(job)`.
pub fn is_queued(job: &Job) -> bool {
    let marker = get(job, "manual_run_at");
    !marker.is_null() && marker == get(job, "next_run_at") && job.contains_key(RESTORE)
}

/// `restore_target(job)`.
pub fn restore_target(job: &Job) -> &Value {
    get(
        job,
        if is_queued(job) {
            RESTORE
        } else {
            "next_run_at"
        },
    )
}

/// `_future_slot(value, now)`.
async fn future(near: &Live<'_>, value: &Value, now: &When) -> Done<Option<Value>> {
    let time = clock::parse_aware(near, value, now.zone()).await?;
    Ok(time.filter(|time| time > now).map(|_| value.clone()))
}

/// `pending_slot(job, now, manual_fire)`: the planned time that an extra run must not use up.
pub async fn pending(
    near: &Live<'_>,
    job: &Job,
    now: &When,
    is_manual: bool,
) -> Done<Option<Value>> {
    let stored = get(job, "next_run_at");
    if get(job, "manual_run_at") == stored {
        return future(near, get(job, RESTORE), now).await;
    }
    if is_manual {
        future(near, stored, now).await
    } else {
        Ok(None)
    }
}

fn kept(job: &Job, names: &[&str]) -> Map<String, Value> {
    let found = names
        .iter()
        .filter_map(|name| Some(((*name).to_owned(), job.get(*name)?.clone())));
    found.collect()
}

/// `claim_slot(job, now, manual_fire, ...)`: what the claim changes, for the case that the run does not start.
pub async fn claim_slot(
    near: &Live<'_>,
    times: &Times,
    job: &mut Job,
    is_manual: bool,
) -> Done<Map<String, Value>> {
    let before = kept(job, &SLOT);
    job.shift_remove("pending_slot");
    if let Some(slot) = pending(near, job, &times.now, is_manual).await? {
        if let Some(Value::Object(claim)) = job.get_mut("fire_claim") {
            claim.insert(CLAIMED.to_owned(), slot.clone());
        }
        job.insert("next_run_at".to_owned(), slot);
        job.shift_remove(RESTORE);
    } else if record::is_recurring(job)
        && let Some(next) = next(near, times, job).await?
    {
        job.insert("next_run_at".to_owned(), next.into());
    }
    Ok(before)
}

/// The next planned time of a job after now.
pub async fn next(near: &Live<'_>, times: &Times, job: &Job) -> Done<Option<String>> {
    let now = Value::String(times.now.iso());
    next_run(
        near,
        times,
        get(job, "schedule"),
        &now,
        get(job, "timezone"),
    )
    .await
}

/// `is_extra(job)`.
pub fn is_extra(job: &Job) -> bool {
    get(job, "fire_claim")
        .get(CLAIMED)
        .is_some_and(python::is_true)
}

/// `held_markers(job)`.
pub fn held(job: &Job) -> Map<String, Value> {
    if is_queued(job) {
        kept(job, &MARKERS)
    } else {
        Map::new()
    }
}

/// `reschedule(job, at)`.
pub fn reschedule(job: &mut Job, at: &str) {
    if is_queued(job) {
        job.insert("manual_run_at".to_owned(), at.into());
    }
    job.insert("next_run_at".to_owned(), at.into());
}

/// `settle(job, now)`: the planned time stays, when it is still to come.
pub async fn settle(near: &Live<'_>, times: &Times, job: &mut Job) -> Done<()> {
    let stored = get(job, "next_run_at");
    if is_queued(job) || future(near, stored, &times.now).await?.is_some() {
        return Ok(());
    }
    if record::kind(job) == "once" {
        job.insert("next_run_at".to_owned(), times.now.iso().into());
    } else if let Some(next) = next(near, times, job).await? {
        job.insert("next_run_at".to_owned(), next.into());
    } else {
        job.entry("next_run_at").or_insert(Value::Null);
    }
    Ok(())
}

/// Whether nobody changed the plan of the job since the claim.
pub fn is_same_plan(job: &Job, claimed: &Job) -> bool {
    let others = ["schedule", "timezone", "enabled", "state", "manual_run_at"];
    SLOT.iter()
        .chain(&others)
        .all(|name| job.get(*name) == claimed.get(*name))
}

/// Takes back what `claim_slot` changed.
pub fn undo(job: &mut Job, before: &Map<String, Value>) {
    for name in SLOT {
        job.shift_remove(name);
    }
    job.extend(before.clone());
}
