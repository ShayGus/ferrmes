//! When a job runs again after a failure that is not its own: `cron/quota_hold.py` and `cron/unreachable_retry.py`.

use ferrmes_access::access::ask::{Done, ask, except, must};
use ferrmes_base::{
    python,
    rules::{live::Live, values::Plain},
};
use serde_json::{Value, json};

use super::{
    Job, clock, extra, get, log_to, record,
    timing::{Times, cadence, next_run},
    when::When,
};

const HOLD: &str = "quota_hold_until";
const HOLD_EXPR: &str = "quota_hold_cron_expr";
const HOLD_SLACK: f64 = 60.0;
const RETRY: &str = "unreachable_retry";
const LOG: &str = "cron.scheduler";

/// `hold_active(job, now)`.
pub async fn is_held(near: &Live<'_>, job: &Job, now: &When) -> Done<bool> {
    let until = clock::parse_aware(near, get(job, HOLD), now.zone()).await?;
    Ok(until.is_some_and(|until| until > *now))
}

pub fn clear_hold(job: &mut Job) {
    job.shift_remove(HOLD);
    job.shift_remove(HOLD_EXPR);
}

/// `is_recovery_fire(job, next_run)`.
pub fn is_recovery(job: &Job, next: &Value) -> bool {
    record::kind(job) == "cron"
        && get(job, HOLD) == next
        && get(job, HOLD_EXPR) == &get(job, "schedule")["expr"]
}

/// The end of the time in which the provider takes no work.
async fn window_end(near: &Live<'_>, seconds: f64) -> Done<When> {
    let now = clock::now_of(near, "cron.quota_hold:_hermes_now").await?;
    Ok(now.after(seconds + HOLD_SLACK))
}

/// `plan_hold(job, seconds, recover_consumed_fire=recover)`.
pub async fn plan_hold(
    near: &Live<'_>,
    times: &Times,
    job: &mut Job,
    seconds: f64,
    recovers: bool,
) -> Done<bool> {
    if !record::is_recurring(job) || get(job, "state") == "paused" {
        clear_hold(job);
        return Ok(false);
    }
    let is_cron = record::kind(job) == "cron";
    let end = window_end(near, seconds).await?;
    let natural = clock::parse_aware(near, get(job, "next_run_at"), times.home()).await?;
    let is_blocked = natural.as_ref().is_none_or(|natural| *natural < end);
    let is_worth_it = natural.is_some_and(|natural| {
        !python::is_true(get(job, HOLD))
            && cadence(times, get(job, "schedule"))
                .is_some_and(|gap| gap != 0.0 && natural.since(&end) >= gap / 2.0)
    });
    let recovers = is_cron && !is_blocked && recovers && is_worth_it;
    if !is_blocked && !recovers {
        clear_hold(job);
        return Ok(false);
    }
    let mut parked = end.iso();
    if is_cron && is_blocked && !extra::is_queued(job) {
        let from = Value::from(parked.as_str());
        let next = next_run(
            near,
            times,
            get(job, "schedule"),
            &from,
            get(job, "timezone"),
        );
        parked = next
            .await?
            .filter(|next| !next.is_empty())
            .unwrap_or(parked);
    }
    if recovers {
        let expression = get(job, "schedule")["expr"].clone();
        job.insert(HOLD_EXPR.to_owned(), expression);
    } else {
        job.shift_remove(HOLD_EXPR);
    }
    extra::reschedule(job, &parked);
    job.insert(HOLD.to_owned(), parked.as_str().into());
    let text = format!(
        "Job '{}': provider usage window closed for {seconds:.0}s — holding fires until {parked} instead of failing on \
         every cadence tick",
        record::label(job)
    );
    log_to(near, LOG, "warning", &text).await?;
    Ok(true)
}

/// `hold_notice(job, hold_seconds)`: the part of the message of a failed run that says when the job goes on.
pub async fn notice(near: &Live<'_>, job: &Job, seconds: &Value) -> Done<String> {
    let Some(seconds) = python::number(seconds).filter(|seconds| *seconds != 0.0) else {
        return Ok(String::new());
    };
    if !record::is_recurring(job) {
        return Ok(String::new());
    }
    let now = must(near.made_by("cron.quota_hold:_hermes_now", ()).await?)?;
    let end = clock::when(&now).await?.after(seconds + HOLD_SLACK);
    let zone = match end.zone_letters() {
        Some(zone) => zone,
        None => now
            .call::<Option<String>>("tzname", ())
            .await?
            .unwrap_or_default(),
    };
    let until = end.clock().format("%Y-%m-%d %H:%M");
    let hours = seconds / 3600.0;
    Ok(format!(
        "\nThe provider's usage window is closed for about {hours:.1}h. This job is held through {until} {zone} and \
         resumes at the first safe opportunity afterwards; no further alerts are sent while the provider is unavailable."
    ))
}

/// Why a run failed before it did anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cause {
    ModelUnreachable,
    StorageBusy,
}

impl Cause {
    /// `_normalize_cause(cause)`.
    pub fn of(cause: &Value) -> Self {
        if cause == "storage_busy" {
            Self::StorageBusy
        } else {
            Self::ModelUnreachable
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::ModelUnreachable => "model_unreachable",
            Self::StorageBusy => "storage_busy",
        }
    }

    /// The seconds before each new start.
    const fn delays(self) -> &'static [u32] {
        match self {
            Self::ModelUnreachable => &[300, 900, 1800],
            Self::StorageBusy => &[60, 300],
        }
    }
}

/// `retry_enabled()`.
pub async fn is_retry_on(near: &Live<'_>) -> Done<bool> {
    let settings = ask::<Plain>(near, "hermes_cli.config:load_config", json!([]));
    Ok(match except(settings.await)? {
        Ok(Plain(settings)) => settings["cron"]["retry_unreachable"] != false,
        Err(_) => true,
    })
}

async fn can_retry(near: &Live<'_>, job: &Job) -> Done<bool> {
    Ok(record::is_recurring(job) && get(job, "state") != "paused" && is_retry_on(near).await?)
}

fn attempt(job: &Job) -> usize {
    let attempt = get(job, RETRY)
        .get("attempt")
        .and_then(python::whole_number);
    attempt
        .and_then(|attempt| usize::try_from(attempt).ok())
        .unwrap_or(0)
}

/// `_ladder_instant(job, natural_next, now, cause)`: the time of the next extra start.
async fn retry_at(
    near: &Live<'_>,
    job: &Job,
    natural: Option<&When>,
    now: &When,
    cause: Cause,
) -> Done<Option<When>> {
    let Some(delay) = cause.delays().get(attempt(job)) else {
        return Ok(None);
    };
    if !can_retry(near, job).await? {
        return Ok(None);
    }
    let at = now.after(f64::from(*delay));
    Ok(Some(at).filter(|at| natural.is_none_or(|natural| natural > at)))
}

/// `will_retry(job)`.
pub async fn will_retry(near: &Live<'_>, times: &Times, job: &Job) -> Done<bool> {
    let counted = i64::from(!is_retry_run(job));
    if record::budget(job).is_some_and(|(completed, most)| completed + counted >= most) {
        return Ok(false);
    }
    let now = clock::now_of(near, "cron.unreachable_retry:_hermes_now").await?;
    let from = Value::String(now.iso());
    let schedule = match get(job, "schedule") {
        Value::Null => &json!({}),
        schedule => schedule,
    };
    let next = next_run(near, times, schedule, &from, get(job, "timezone")).await?;
    let natural = clock::parse_aware(near, &next.into(), now.zone()).await?;
    let Some(natural) = natural else {
        return Ok(false);
    };
    let cause = if python::is_true(get(job, "_session_storage_busy")) {
        Cause::StorageBusy
    } else if python::is_true(get(job, "_model_unreachable")) {
        Cause::ModelUnreachable
    } else {
        Cause::of(get(job, RETRY).get("cause").unwrap_or(&Value::Null))
    };
    Ok(retry_at(near, job, Some(&natural), &now, cause)
        .await?
        .is_some())
}

pub fn clear_retry(job: &mut Job) {
    job.shift_remove(RETRY);
}

/// `is_retry_fire(job, next_run)`.
pub fn is_retry(job: &Job, next: &Value) -> bool {
    let state = get(job, RETRY);
    let expression = get(job, "schedule").get("expr").unwrap_or(&Value::Null);
    state.get("at").unwrap_or(&Value::Null) == next
        && state.get("expr").unwrap_or(&Value::Null) == expression
}

/// `is_retry_run(job)`.
pub fn is_retry_run(job: &Job) -> bool {
    let planned = get(job, RETRY).get("at").and_then(clock::instant);
    let instant = get(job, "_scheduled_instant");
    !instant.is_null() && planned.is_some_and(|planned| *instant == *planned)
}

/// `plan_retry(job, cause=cause)`.
pub async fn plan_retry(near: &Live<'_>, times: &Times, job: &mut Job, cause: Cause) -> Done<bool> {
    let natural = clock::parse_aware(near, get(job, "next_run_at"), times.home()).await?;
    let now = clock::now_of(near, "cron.unreachable_retry:_hermes_now").await?;
    let done = attempt(job);
    let delays = cause.delays();
    let Some(at) = retry_at(near, job, natural.as_ref(), &now, cause).await? else {
        if done >= delays.len() && can_retry(near, job).await? {
            let what = match cause {
                Cause::StorageBusy => "session storage still busy",
                Cause::ModelUnreachable => "model unreachable",
            };
            let text = format!(
                "Job '{}': {what} after {done} automatic re-runs — waiting for the scheduled occurrence at {}",
                record::label(job),
                python::str_of(get(job, "next_run_at"))
            );
            log_to(near, LOG, "warning", &text).await?;
        }
        clear_retry(job);
        return Ok(false);
    };
    let at = at.iso();
    let expression = get(job, "schedule")["expr"].clone();
    let state = json!({"attempt": done + 1, "at": at, "expr": expression, "cause": cause.name()});
    job.insert(RETRY.to_owned(), state);
    job.insert("next_run_at".to_owned(), at.as_str().into());
    if get(job, "state") != "paused" {
        job.insert("state".to_owned(), "scheduled".into());
    }
    let what = match cause {
        Cause::StorageBusy => "session storage busy before any tool ran",
        Cause::ModelUnreachable => "model unreachable with zero API calls",
    };
    let text = format!(
        "Job '{}': {what} — automatic re-run {}/{} in {}s (at {at})",
        record::label(job),
        done + 1,
        delays.len(),
        delays[done]
    );
    log_to(near, LOG, "info", &text).await?;
    Ok(true)
}
