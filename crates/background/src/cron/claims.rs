//! Who runs a job now: the claims in `jobs.json`, and what a run leaves in its job.

use std::{collections::BTreeSet, fs::File};

use ferrmes_access::access::ask::{Done, ask, except, is_a, variable};
use ferrmes_base::{
    files, python,
    rules::{HermesError, live::Live},
};
use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    Job, authority, clock, errors, extra, get,
    hold::{self, Cause},
    log_to, occurrences, output, record,
    store::{Store, open_lock, place_of},
    timing::{Times, next_run},
    when::When,
};

pub const FIRE_CLAIM_TTL: f64 = 300.0;
const FIRE_CLAIM_SKEW: f64 = 60.0;
const ONESHOT_CLAIM_TTL: f64 = 1800.0;
const CLAIM_HEADROOM: f64 = 3.0;
const INACTIVITY_TIMEOUT: f64 = 600.0;

/// Changes one job in the file. The work says its result and whether the file changes. `None` means that there is no
/// such job.
macro_rules! change {
    ($store:expr, $id:expr, |$jobs:ident, $place:ident| $work:expr) => {
        $store.locked(async {
            let mut jobs = $store.load().await?;
            let Some($place) = place_of(&jobs, &$id.into()) else {
                return Ok(None);
            };
            let $jobs = &mut jobs;
            let done: Done<(bool, bool)> = async { $work }.await;
            let (done, is_changed) = done?;
            if is_changed {
                $store.save(&jobs, &[], false).await?;
            }
            Ok(Some(done))
        })
    };
}

/// `_machine_id()`: the name of this program for the other ones.
pub async fn machine_id(near: &Live<'_>) -> Done<String> {
    let chosen = variable(near, "HERMES_MACHINE_ID")
        .await?
        .unwrap_or_default();
    let chosen = python::strip(&chosen);
    if !chosen.is_empty() {
        return Ok(chosen.to_owned());
    }
    let pid: i64 = ask(near, "os:getpid", json!([])).await?;
    Ok(format!("{}:{pid}", host_name()))
}

fn host_name() -> String {
    rustix::system::uname()
        .nodename()
        .to_string_lossy()
        .into_owned()
}

/// `_claim_owner_is_dead(claim)`: whether the program of a claim is surely gone.
pub async fn is_owner_dead(near: &Live<'_>, claim: &Value) -> Done<bool> {
    let by = [claim.get("adopted_by"), claim.get("by")];
    let by = by.into_iter().flatten().find(|by| python::is_true(by));
    let by = by.map(python::str_of).unwrap_or_default();
    let mut parts = by.split(':');
    let (Some(host), Some(pid)) = (parts.next(), parts.next()) else {
        return Ok(false);
    };
    let pid = Some(pid)
        .filter(|pid| pid.chars().all(char::is_numeric))
        .and_then(python::integer);
    let Some(pid) = pid.filter(|_| host == host_name()) else {
        return Ok(false);
    };
    let exists = crate::sqlite::truth(near, "gateway.status:_pid_exists", json!([pid])).await;
    Ok(except(exists)?.is_ok_and(|exists| !exists))
}

/// `_claim_is_live(claim, now, ttl)`.
pub async fn is_live(near: &Live<'_>, claim: &Value, now: &When, ttl: f64) -> Done<bool> {
    let Some(at) = claim.get("at").filter(|at| python::is_true(at)) else {
        return Ok(false);
    };
    let Some(at) = clock::parse_aware(near, at, now.zone()).await? else {
        return Ok(false);
    };
    if !(0.0..ttl).contains(&now.since(&at)) {
        return Ok(false);
    }
    Ok(!is_owner_dead(near, claim).await?)
}

/// `_oneshot_run_claim_ttl_seconds()`.
pub async fn oneshot_ttl(near: &Live<'_>) -> Done<f64> {
    let set = clock::setting(near, "HERMES_CRON_TIMEOUT", "").await?;
    let timeout = match python::strip(&set) {
        "" => INACTIVITY_TIMEOUT,
        text => python::number(&text.into()).unwrap_or(INACTIVITY_TIMEOUT),
    };
    Ok(if timeout <= 0.0 {
        ONESHOT_CLAIM_TTL
    } else {
        (timeout * CLAIM_HEADROOM).max(ONESHOT_CLAIM_TTL)
    })
}

/// `_job_running_in_this_process(id)`: in doubt the job runs.
pub async fn is_running_here(near: &Live<'_>, id: &str) -> Done<bool> {
    match except(ask::<bool>(near, "cron.scheduler:is_job_running", json!([id])).await)? {
        Ok(is_running) => Ok(is_running),
        Err(error) => {
            let text = format!(
                "Cron running-set liveness check failed for job {}; keeping the entry to avoid deleting a possibly \
                 live one-shot run: {}",
                python::quoted(id),
                error.text()
            );
            log_to(near, "cron.jobs", "warning", &text).await?;
            Ok(true)
        }
    }
}

/// The name of the lock that belongs to one job of one store.
pub fn fence_key(store: &Store<'_>, id: &str) -> String {
    format!("{}::{id}", files::resolve(&store.paths.folder).display())
}

/// `with _fire_job_lock(id) as acquired`: only one program works on the claim of this job. The work gets whether the
/// lock is there.
pub async fn with_fence<T>(
    store: &Store<'_>,
    id: &str,
    work: impl AsyncFnOnce(bool) -> Done<T>,
) -> Done<T> {
    let near = &store.near;
    let key = fence_key(store, id);
    let new = super::store::made(near, "threading:RLock").await?;
    let threads = near
        .other("cron.jobs:_fire_fence_locks")
        .part_of("setdefault", (&key, new))
        .await?;
    let limit = store.lock_timeout().await?;
    if !threads
        .call_named::<bool>("acquire", (), json!({"timeout": limit}))
        .await?
    {
        let text = format!("Timed out waiting for local fire fence {key}; failing closed");
        log_to(near, "cron.jobs", "error", &text).await?;
        return work(false).await;
    }
    let done = fenced(store, id, &key, work).await;
    threads.call::<Value>("release", ()).await?;
    done
}

async fn fenced<T>(
    store: &Store<'_>,
    id: &str,
    key: &str,
    work: impl AsyncFnOnce(bool) -> Done<T>,
) -> Done<T> {
    let near = &store.near;
    let state = near.other("cron.jobs:_fire_fence_lock_state");
    let held: Option<Map<String, Value>> = state.known_field("held").await?;
    if held.is_none() {
        state.set("held", json!({})).await?;
    }
    // A part inside another one has the answer of that one.
    if let Some(is_locked) = held.and_then(|held| held.get(key).map(python::is_true)) {
        return work(is_locked).await;
    }
    store.make_folders().await?;
    let name = Uuid::new_v5(&Uuid::NAMESPACE_URL, key.as_bytes()).simple();
    let path = store.paths.folder.join(format!(".fire-{name}.lock"));
    let locked = async {
        let file = open_lock(&path)?;
        Ok(if store.wait_for(&file).await? {
            Some(file)
        } else {
            None
        })
    };
    let (file, problem): (Option<File>, _) = match locked.await {
        Ok(Some(file)) => (Some(file), None),
        Ok(None) => {
            let text = format!(
                "Timed out waiting for fire fence {}; failing closed",
                path.display()
            );
            (None, Some(text))
        }
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => {
            let text = format!("Cron fire fence unavailable for {id}: {}", error.text());
            (None, Some(text))
        }
        Err(error) => return Err(error),
    };
    if let Some(text) = problem {
        log_to(near, "cron.jobs", "error", &text).await?;
    }
    state.put("held", key, file.is_some()).await?;
    let done = work(file.is_some()).await;
    state.call::<Value>("held.pop", (key, Value::Null)).await?;
    drop(file);
    done
}

/// Who owns the claim of a job.
fn owner(job: &Job, name: &str) -> Option<String> {
    Some(get(job, name).get("by")?.as_str()?.to_owned())
}

/// The question inside of `fire_claim_fence(id, expected_owner=...)`: whether the claim is still the one of this run.
pub async fn owns_claim(store: &Store<'_>, id: &str, expected: &str) -> Done<bool> {
    store
        .locked(async {
            let jobs = store.load().await?;
            match place_of(&jobs, &id.into()) {
                Some(place) => Ok(owner(&jobs[place], "fire_claim").as_deref() == Some(expected)),
                None => {
                    let allowed = "cron.jobs:self_removal_delivery_allowed";
                    crate::sqlite::truth(&store.near, allowed, json!([id])).await
                }
            }
        })
        .await
}

/// How `claim_job_for_fire` claims.
#[derive(Clone, Debug)]
pub struct Claiming {
    pub ttl: f64,
    /// Also a paused job.
    pub is_forced: bool,
    pub is_manual: bool,
    pub gives_job: bool,
    /// The planned time that another program wants to run.
    pub occurrence: Value,
}

/// `claim_job_for_fire(id, ...)`: `False`, `True`, or the job with its claim.
pub async fn claim(near: &Live<'_>, id: &str, how: &Claiming) -> Done<Value> {
    let store = Store::open(near).await?;
    with_fence(&store, id, async |is_locked| {
        if !is_locked {
            return Ok(false.into());
        }
        store
            .locked(async {
                let mut jobs = store.load().await?;
                match place_of(&jobs, &id.into()) {
                    Some(place) => claim_place(&store, &mut jobs, place, how).await,
                    None => Ok(false.into()),
                }
            })
            .await
    })
    .await
}

async fn claim_place(
    store: &Store<'_>,
    jobs: &mut [Job],
    place: usize,
    how: &Claiming,
) -> Done<Value> {
    let near = &store.near;
    let job = &mut jobs[place];
    if record::is_over(job) || (!how.is_forced && !record::is_runnable(job)) {
        return Ok(false.into());
    }
    let times = Times::read(near).await?;
    let now = &times.now;
    if is_live(near, get(job, "fire_claim"), now, how.ttl).await? {
        return Ok(false.into());
    }
    let is_manual =
        how.is_forced || how.is_manual || get(job, "manual_run_at") == get(job, "next_run_at");
    let instant = if is_manual {
        None
    } else {
        clock::instant(get(job, "next_run_at"))
    };
    let is_near = |instant: &String| {
        When::from_iso(instant).is_some_and(|instant| instant.since(now) < FIRE_CLAIM_SKEW)
    };
    let instant = instant.filter(is_near);
    if !is_manual
        && occurrences::is_redelivered(near, job, &how.occurrence, instant.as_deref()).await?
    {
        return Ok(false.into());
    }
    if let Some(instant) = &instant
        && occurrences::is_completed(near, job, &instant.as_str().into()).await?
    {
        if record::is_recurring(job)
            && let Some(next) = extra::next(near, &times, job).await?
        {
            job.insert("next_run_at".to_owned(), next.into());
            store.save(jobs, &[], false).await?;
        }
        return Ok(false.into());
    }
    if how.is_forced {
        record::activate(job);
    }
    let by = format!(
        "{}:{}",
        machine_id_by_name(near).await?,
        Uuid::new_v4().simple()
    );
    job.insert("fire_claim".to_owned(), record::claim(&now.iso(), &by));
    let undo = extra::claim_slot(near, &times, job, is_manual).await?;
    let mut claimed = job.clone();
    store.save(jobs, &[], false).await?;
    if !how.gives_job {
        return Ok(true.into());
    }
    claimed.insert("_scheduled_instant".to_owned(), instant.into());
    if how.is_manual {
        claimed.insert("_unstarted_undo".to_owned(), undo.into());
    }
    Ok(claimed.into())
}

/// The name of this program. A test gives it another one.
pub async fn machine_id_by_name(near: &Live<'_>) -> Done<String> {
    ask(near, "cron.jobs:_machine_id", json!([])).await
}

/// `release_unstarted_manual_claim(job)`: a run that a person asked for did not start.
pub async fn release_unstarted(near: &Live<'_>, claimed: &Job) -> Done<bool> {
    let claim = get(claimed, "fire_claim");
    let Value::Object(before) = get(claimed, "_unstarted_undo") else {
        return Ok(false);
    };
    if !claim.get("by").is_some_and(python::is_true)
        || python::is_true(get(claimed, "execution_id"))
    {
        return Ok(false);
    }
    let id = python::str_of(get(claimed, "id"));
    let store = Store::open(near).await?;
    with_fence(&store, &id, async |is_locked| {
        if !is_locked {
            return Ok(false);
        }
        change!(store, id.as_str(), |jobs, place| {
            let job = &mut jobs[place];
            if get(job, "fire_claim") != claim {
                return Ok((false, false));
            }
            job.insert("fire_claim".to_owned(), Value::Null);
            if extra::is_same_plan(job, claimed) {
                extra::undo(job, before);
            }
            Ok((true, true))
        })
        .await
        .map(Option::unwrap_or_default)
    })
    .await
}

/// `_refresh_claim(jobs, claim, expected_owner)`.
async fn refresh(near: &Live<'_>, job: &mut Job, name: &str, expected: &str) -> Done<(bool, bool)> {
    if owner(job, name).as_deref() != Some(expected) {
        return Ok((false, false));
    }
    let now = clock::now(near).await?.iso();
    if let Some(Value::Object(claim)) = job.get_mut(name) {
        claim.insert("at".to_owned(), now.into());
    }
    Ok((true, true))
}

/// `heartbeat_run_claim(id, expected_owner=...)`.
pub async fn beat_run(near: &Live<'_>, id: &str, expected: &str) -> Done<bool> {
    let store = Store::open(near).await?;
    let done = change!(store, id, |jobs, place| {
        if record::kind(&jobs[place]) != "once" {
            return Ok((false, false));
        }
        refresh(near, &mut jobs[place], "run_claim", expected).await
    });
    Ok(done.await?.unwrap_or(false))
}

/// `heartbeat_fire_claim(id, expected_owner=...)`.
pub async fn beat_fire(near: &Live<'_>, id: &str, expected: &str) -> Done<bool> {
    let store = Store::open(near).await?;
    let done = change!(store, id, |jobs, place| {
        refresh(near, &mut jobs[place], "fire_claim", expected).await
    });
    Ok(done.await?.unwrap_or(false))
}

/// `clear_run_claim(id)`.
pub async fn clear_run(near: &Live<'_>, id: &str) -> Done<bool> {
    let store = Store::open(near).await?;
    let done = change!(store, id, |jobs, place| {
        let job = &mut jobs[place];
        let claim = get(job, "run_claim");
        let outage = json!({"outage": true});
        if record::kind(job) != "once" || claim.is_null() || *claim == outage {
            return Ok((false, false));
        }
        let was_out = claim.get("outage").is_some_and(python::is_true);
        let left = if was_out { outage } else { Value::Null };
        job.insert("run_claim".to_owned(), left);
        Ok((true, true))
    });
    Ok(done.await?.unwrap_or(false))
}

/// `advance_next_runs(ids)`: gives the jobs their next time before they run. So a crash does not start them again.
pub async fn advance(near: &Live<'_>, ids: &[String]) -> Done<usize> {
    let ids: BTreeSet<&String> = ids.iter().collect();
    if ids.is_empty() {
        return Ok(0);
    }
    let store = Store::open(near).await?;
    store
        .locked(async {
            let mut jobs = store.load().await?;
            let times = Times::read(near).await?;
            let mut advanced = 0;
            for job in &mut jobs {
                let Some(id) = job.get("id") else {
                    return Err(HermesError::new("builtins:KeyError", "id"));
                };
                if !ids.contains(&python::str_of(id))
                    || record::is_over(job)
                    || !record::is_recurring(job)
                    || extra::is_queued(job)
                {
                    continue;
                }
                if let Some(next) = extra::next(near, &times, job).await?
                    && *get(job, "next_run_at") != *next
                {
                    job.insert("next_run_at".to_owned(), next.into());
                    advanced += 1;
                }
            }
            if advanced > 0 {
                store.save(&jobs, &[], false).await?;
            }
            Ok(advanced)
        })
        .await
}

/// `claim_dispatch(id)`: counts the run of a job that runs only once, before it starts.
pub async fn claim_dispatch(near: &Live<'_>, id: &str) -> Done<bool> {
    let store = Store::open(near).await?;
    store
        .locked(async {
            let mut jobs = store.load().await?;
            let Some(place) = place_of(&jobs, &id.into()) else {
                let text = format!(
                    "claim_dispatch: job_id {id} not in store — proceeding without claim (handed-in job dict; nothing \
                     to persist a claim against)"
                );
                log_to(near, "cron.jobs", "debug", &text).await?;
                return Ok(true);
            };
            let job = &mut jobs[place];
            let budget = record::budget(job).filter(|_| record::kind(job) == "once");
            let Some((completed, most)) = budget.filter(|_| !extra::is_extra(job)) else {
                return Ok(true);
            };
            let label = record::label(job);
            if completed < most {
                record::set_completed(job, completed + 1);
                store.save(&jobs, &[], false).await?;
                let text = format!("Job '{label}': claimed dispatch {}/{most}", completed + 1);
                log_to(near, "cron.jobs", "debug", &text).await?;
                return Ok(true);
            }
            let limit = format!("Job '{label}': dispatch limit reached ({completed}/{most}) — ");
            if get(job, "last_run_at").is_null() {
                let job = jobs.remove(place);
                store.save(&jobs, &[id.to_owned()], false).await?;
                output::write_wedged(near, &job).await?;
                log_to(near, "cron.jobs", "info", &format!("{limit}removing")).await?;
            } else {
                record::complete(job);
                store.save(&jobs, &[], false).await?;
                log_to(near, "cron.jobs", "info", &format!("{limit}marking completed")).await?;
            }
            Ok(false)
        })
        .await
}

/// How a run ended, for its job.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub is_success: bool,
    pub error: Value,
    pub delivery_error: Value,
    pub status: Value,
    /// The claim that the run had.
    pub owner: Option<String>,
    pub execution: Option<String>,
    pub model_unreachable: bool,
    pub storage_busy: bool,
    /// This run was an extra start after a failure, so it does not count.
    pub is_retry: bool,
    pub hold_seconds: f64,
    pub recovers: bool,
    pub is_silent: bool,
}

/// `mark_job_run(id, ...)`: writes the end of a run into its job, and plans the next one.
pub async fn mark(near: &Live<'_>, id: &str, outcome: &Outcome) -> Done<bool> {
    let store = Store::open(near).await?;
    with_fence(&store, id, async |is_locked| {
        if !is_locked {
            return Ok(false);
        }
        let marked = change!(store, id, |jobs, place| {
            let marked = mark_job(near, id, &mut jobs[place], outcome).await?;
            if marked == (true, true) {
                for job in jobs.iter_mut() {
                    errors::scrub(near, job).await?;
                }
            }
            Ok(marked)
        });
        if let Some(marked) = marked.await? {
            return Ok(marked);
        }
        let text = format!("mark_job_run: job_id {id} not found, skipping save");
        log_to(near, "cron.jobs", "warning", &text).await?;
        Ok(false)
    })
    .await
}

async fn mark_job(
    near: &Live<'_>,
    id: &str,
    job: &mut Job,
    outcome: &Outcome,
) -> Done<(bool, bool)> {
    let completions = get(job, "canonical_completions")
        .as_array()
        .cloned()
        .unwrap_or_default();
    if let Some(execution) = &outcome.execution
        && completions.iter().any(|known| *known == **execution)
    {
        return Ok((true, false));
    }
    if let Some(expected) = &outcome.owner
        && owner(job, "fire_claim").as_ref() != Some(expected)
    {
        let text = format!(
            "mark_job_run: job_id {id} fire claim owner changed; discarding stale completion"
        );
        log_to(near, "cron.jobs", "warning", &text).await?;
        return Ok((false, false));
    }
    let times = Times::read(near).await?;
    let is_extra = extra::is_extra(job);
    let held = if is_extra {
        extra::held(job)
    } else {
        Map::new()
    };
    write_outcome(near, job, outcome, &times.now.iso()).await?;
    job.extend(held);
    if let Some(execution) = &outcome.execution {
        let mut live = authority::replayable(near, id, &completions).await?;
        live.push(execution.as_str().into());
        job.insert("canonical_completions".to_owned(), live.into());
    }
    if is_extra {
        extra::settle(near, &times, job).await?;
    } else {
        plan_next(near, &times, job, outcome.is_retry).await?;
    }
    let is_failed = !outcome.is_success && !record::is_terminal(job);
    if is_failed && (outcome.model_unreachable || outcome.storage_busy) {
        let cause = if outcome.storage_busy {
            Cause::StorageBusy
        } else {
            Cause::ModelUnreachable
        };
        hold::plan_retry(near, &times, job, cause).await?;
    } else {
        hold::clear_retry(job);
    }
    if is_failed && !record::is_terminal(job) && outcome.hold_seconds != 0.0 {
        hold::plan_hold(near, &times, job, outcome.hold_seconds, outcome.recovers).await?;
    } else {
        hold::clear_hold(job);
    }
    Ok((true, true))
}

/// `_record_run_outcome(job, ...)`.
async fn write_outcome(near: &Live<'_>, job: &mut Job, outcome: &Outcome, now: &str) -> Done<()> {
    let is_success = outcome.is_success;
    record::update(
        job,
        [
            ("last_run_at", now.into()),
            ("last_run_silent", outcome.is_silent.into()),
        ],
    );
    for name in [
        "manual_run_at",
        "manual_run_restore_at",
        "manual_run_prompt",
    ] {
        job.shift_remove(name);
    }
    let is_lost = outcome
        .delivery_error
        .as_str()
        .is_some_and(|error| !python::strip(error).is_empty());
    let status = if python::is_true(&outcome.status) {
        outcome.status.clone()
    } else if !is_success {
        "error".into()
    } else if is_lost {
        "delivery_failed".into()
    } else {
        "ok".into()
    };
    job.insert("last_status".to_owned(), status);
    let is_cancelled = outcome.status == "cancelled";
    let error = if is_success || is_cancelled {
        Value::Null
    } else {
        errors::sanitize(near, &outcome.error).await?
    };
    if is_success {
        job.shift_remove("preflight_alerted");
        job.shift_remove("last_fire_error");
        job.insert("failure_streak".to_owned(), 0.into());
    } else if !is_cancelled {
        let streak = python::whole_number(get(job, "failure_streak")).unwrap_or(0) + 1;
        let detail = [&error, &outcome.status]
            .into_iter()
            .find(|detail| python::is_true(detail));
        let detail = detail.cloned().unwrap_or_else(|| "run failed".into());
        let failure = json!({"at": now, "detail": detail});
        job.insert("failure_streak".to_owned(), streak.into());
        job.insert("last_failure".to_owned(), failure);
    }
    job.insert("last_error".to_owned(), error);
    if is_lost || !(outcome.is_silent || outcome.status == "delivery_queued") {
        let error = errors::sanitize(near, &outcome.delivery_error).await?;
        job.insert("last_delivery_error".to_owned(), error);
    }
    job.insert("fire_claim".to_owned(), Value::Null);
    job.shift_remove("pending_slot");
    if !get(job, "run_claim").is_null() {
        job.insert("run_claim".to_owned(), Value::Null);
    }
    Ok(())
}

/// `_advance_after_run(job, now, ladder_rung=...)`.
async fn plan_next(near: &Live<'_>, times: &Times, job: &mut Job, is_retry: bool) -> Done<()> {
    let kind = record::kind(job).to_owned();
    let budget = record::budget(job);
    if python::is_true(get(job, "repeat")) {
        let mut completed = get(job, "repeat").get("completed");
        completed = completed.filter(|completed| !completed.is_null());
        let mut completed = completed.and_then(python::whole_number).unwrap_or(0);
        // The run of a job that runs once was counted at its start.
        let is_counted = kind == "once" && budget.is_some() && completed > 0;
        if !is_retry && !is_counted {
            completed += 1;
            record::set_completed(job, completed);
        }
        if budget.is_some_and(|(_, most)| completed >= most) {
            record::complete(job);
            return Ok(());
        }
    }
    let now = Value::String(times.now.iso());
    let next = next_run(
        near,
        times,
        get(job, "schedule"),
        &now,
        get(job, "timezone"),
    )
    .await?;
    let has_next = next.is_some();
    job.insert("next_run_at".to_owned(), next.into());
    if has_next {
        if get(job, "state") != "paused" {
            job.insert("state".to_owned(), "scheduled".into());
        }
    } else if matches!(kind.as_str(), "cron" | "interval") {
        job.insert("state".to_owned(), "error".into());
        if !python::is_true(get(job, "last_error")) {
            let text = "Failed to compute next run for recurring schedule (is the 'croniter' package installed in the \
                        gateway's Python env?)";
            job.insert("last_error".to_owned(), text.into());
        }
        let text = format!(
            "Job '{}' ({kind}) could not compute next_run_at; leaving enabled and marking state=error so the job is \
             not silently disabled.",
            record::label(job)
        );
        log_to(near, "cron.jobs", "error", &text).await?;
    } else {
        record::complete(job);
    }
    Ok(())
}

/// `_set_alert_flag(id, "preflight_alerted", value)`: whether the flag was there.
pub async fn set_alerted(near: &Live<'_>, id: &str, value: bool) -> Done<bool> {
    const NAME: &str = "preflight_alerted";
    let store = Store::open(near).await?;
    let done = change!(store, id, |jobs, place| {
        let job = &mut jobs[place];
        let before = python::is_true(get(job, NAME));
        if value {
            job.insert(NAME.to_owned(), true.into());
        } else {
            job.shift_remove(NAME);
        }
        Ok((before, before != value))
    });
    Ok(done.await?.unwrap_or(false))
}

/// `note_fire_forward_failure(id, detail)`.
pub async fn note_fire_failure(near: &Live<'_>, id: &str, detail: &Value) -> Done<bool> {
    let store = Store::open(near).await?;
    let done = change!(store, id, |jobs, place| {
        let now = clock::now(near).await?.iso();
        let detail = if python::is_true(detail) {
            errors::sanitize(near, &python::str_of(detail).into()).await?
        } else {
            "".into()
        };
        let detail = python::str_of(&detail);
        let error = json!({"at": now, "detail": python::first_letters(&detail, 500)});
        jobs[place].insert("last_fire_error".to_owned(), error);
        Ok((true, true))
    });
    Ok(done.await?.unwrap_or(false))
}
