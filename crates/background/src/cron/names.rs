//! The names by which the other parts of Hermes call the job list and the list of runs.

use ferrmes_access::access::ask::{Done, ask};
use ferrmes_base::{
    files, python,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, AnyText, HermesPath, Plain, Truth, dumped},
    },
};
use serde_json::{Map, Value, json};

use super::{
    Job, authority, claims, clock, dispatch_hold, due, edit,
    executions::{self, End, Run, Runs},
    health, hold, markers, occurrences, output, record,
    running::to_jobs,
    store::{Paths, Store},
    timing::{self, Times},
};

/// The settings that `create_job` takes.
const NEW_JOB: [&str; 31] = [
    "prompt",
    "schedule",
    "name",
    "repeat",
    "deliver",
    "origin",
    "skill",
    "skills",
    "model",
    "provider",
    "base_url",
    "script",
    "context_from",
    "enabled_toolsets",
    "workdir",
    "no_agent",
    "attach_to_session",
    "monitor_script",
    "monitor_url",
    "reasoning_effort",
    "failure_deliver",
    "catch_up",
    "paused",
    "paused_reason",
    "pinned",
    "interpreter",
    "timezone",
    "grace_minutes",
    "jitter_seconds",
    "wrap_response",
    "_paused_draft",
];

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.jobs:get_hermes_home")
    };
}

fn job(job: Job) -> Plain {
    Plain(Value::Object(job))
}

fn job_or_none(found: Option<Job>) -> Option<Plain> {
    found.map(job)
}

fn runs(runs: Vec<Run>) -> Vec<Plain> {
    runs.into_iter().map(job).collect()
}

fn by_job(runs: Map<String, Value>) -> Plain {
    Plain(Value::Object(runs))
}

/// A job that a caller gives. Another value has no settings.
fn given(Plain(value): Plain) -> Job {
    match value {
        Value::Object(job) => job,
        _ => Job::new(),
    }
}

/// `with use_cron_store(home):` for the part of the caller.
async fn with_store(call: &Call, AnyPath(home): AnyPath) -> Done<()> {
    let near = near!(call);
    let AnyText(home) = ask(&near, "os.path:expanduser", json!([home])).await?;
    let folder = files::resolve(home.as_ref()).join("cron");
    let folder = HermesPath { path: folder };
    let store = near.other("cron.jobs:_CronStorePaths");
    let store = store.part_of("for_dir", [folder]).await?;
    scoped(call, &near.other("cron.jobs:_cron_store_override"), store).await
}

/// `with self_removal_delivery_scope(job_id) as marker:`.
async fn with_marker(call: &Call, id: &str) -> Done<()> {
    let near = near!(call);
    let marker = near
        .other("cron.jobs:_SelfRemovalDelivery")
        .part_of("", [id])
        .await?;
    scoped(
        call,
        &near.other("cron.jobs:_self_removal_delivery"),
        marker,
    )
    .await
}

/// Gives a variable a value while the part of the caller runs.
async fn scoped(call: &Call, variable: &Live<'_>, value: Live<'_>) -> Done<()> {
    let token = variable.part_of("set", [&value]).await?;
    let done = call.give::<serde::de::IgnoredAny>(&value).await;
    variable.call::<Value>("reset", [token]).await?;
    done.map(drop)
}

async fn new_job(call: &Call) -> Done<Plain> {
    let near = near!(call);
    let mut fields = Job::new();
    for name in NEW_JOB {
        let Some(Plain(value)) = call.get(name) else {
            return Err(ferrmes_base::rules::macros::for_python());
        };
        fields.insert(name.to_owned(), value);
    }
    edit::create(&near, &fields).await.map(job)
}

/// `finish_execution(…)`.
async fn finish(
    near: &Live<'_>,
    id: &str,
    end: End<'_>,
    outcome: Option<String>,
) -> Done<Option<Plain>> {
    let run = Runs::open(near)
        .await?
        .finish(id, &end, outcome.as_deref())
        .await?;
    Ok(job_or_none(run))
}

/// `degraded_record(folder)`.
async fn degraded(call: &Call, folder: Option<AnyPath>) -> Done<Option<Live<'_>>> {
    let near = near!(call);
    let folder = folder.map(|AnyPath(path)| path);
    let key = health::key(&near, folder.as_deref()).await?;
    near.other("cron.store_health:_degraded")
        .make("get", [key])
        .await
}

pub static RULES: &[Rule] = &[
    flow!(
        "cron.jobs:use_cron_store",
        |call, home: AnyPath| with_store(call, home)
    ),
    flow!(
        "cron.jobs:self_removal_delivery_scope",
        |call, job_id: String| async { with_marker(call, &job_id).await }
    ),
    flow!(
        "cron.jobs:self_removal_delivery_allowed",
        |call, job_id: String| async {
            let near = near!(call);
            let marker = near
                .other("cron.jobs:_self_removal_delivery")
                .make("get", ())
                .await?;
            let Some(marker) = marker else {
                return Ok(false);
            };
            if marker.field::<String>("job_id").await? != job_id
                || !marker.field::<bool>("removed").await?
            {
                return Ok(false);
            }
            let jobs = due::jobs_of(&near, "cron.jobs:load_jobs").await?;
            Ok(jobs
                .iter()
                .all(|job| super::get(job, "id") != job_id.as_str()))
        }
    ),
    flow!("cron.jobs:get_cron_output_dir", |call| async {
        let paths = Paths::now(&near!(call)).await?;
        Ok(HermesPath { path: paths.output })
    }),
    flow!(
        "cron.jobs:fire_claim_fence",
        |call, job_id: String, expected_owner: String| async {
            let near = near!(call);
            let store = Store::open(&near).await?;
            claims::with_fence(&store, &job_id, async |is_locked| {
                let owns =
                    is_locked && claims::owns_claim(&store, &job_id, &expected_owner).await?;
                call.give::<serde::de::IgnoredAny>(owns).await.map(drop)
            })
            .await
        }
    ),
    plain!("cron.jobs:job_payload_is_empty", &[], |call, job: Plain| {
        record::is_payload_empty(&given(job))
    }),
    plain!("cron.jobs:is_job_runnable", &[], |call, job: Plain| {
        record::is_runnable(&given(job))
    }),
    plain!("cron.jobs:effective_job_state", &[], |call, job: Plain| {
        record::state(&given(job))
    }),
    plain!("cron.jobs:is_terminal_job", &[], |call, job: Plain| {
        record::is_terminal(&given(job))
    }),
    plain!("cron.constants:is_recurring", &[], |call, job: Plain| {
        record::is_recurring(&given(job))
    }),
    flow!("cron.jobs:ensure_dirs", |call| async {
        Store::open(&near!(call)).await?.make_folders().await
    }),
    flow!(
        "cron.jobs:normalize_repeat_value",
        |_call, repeat: Value| async { timing::repeat(&repeat) }
    ),
    flow!("cron.jobs:parse_duration", |_call, s: String| async {
        timing::duration(&s)
    }),
    flow!(
        "cron.jobs:parse_schedule",
        |call, schedule: String, timezone: Plain| async {
            timing::parse(&near!(call), &schedule, &timezone.0)
                .await
                .map(Plain)
        }
    ),
    flow!(
        "cron.jobs:compute_next_run",
        |call, schedule: Plain, last_run_at: Value, timezone: Plain| async {
            let near = near!(call);
            let times = Times::read(&near).await?;
            timing::next_run(&near, &times, &schedule.0, &last_run_at, &timezone.0).await
        }
    ),
    flow!(
        "cron.jobs:record_ticker_heartbeat",
        |call, success: Truth| async { markers::beat(&near!(call), success.0).await }
    ),
    flow!("cron.jobs:ticker_heartbeat_writer_alive", |call| async {
        markers::is_writer_alive(&near!(call)).await
    }),
    flow!("cron.jobs:get_ticker_heartbeat_age", |call| async {
        markers::heartbeat_age(&near!(call)).await
    }),
    flow!("cron.jobs:get_ticker_success_age", |call| async {
        markers::success_age(&near!(call)).await
    }),
    flow!(
        "cron.jobs:record_ticker_error",
        |call, message: String| async { markers::record_error(&near!(call), &message).await }
    ),
    flow!("cron.jobs:clear_ticker_error", |call| async {
        markers::clear_error(&near!(call)).await
    }),
    flow!("cron.jobs:get_ticker_last_error", |call| async {
        markers::last_error(&near!(call)).await
    }),
    flow!("cron.jobs:load_jobs", |call| async {
        Store::open(&near!(call))
            .await?
            .load()
            .await
            .map(due::as_values)
    }),
    flow!(
        "cron.jobs:save_jobs",
        |call, jobs: Vec<Plain>, replace: Truth| async {
            let near = near!(call);
            let removed = match Live::optional(call, "removed_ids") {
                Some(removed) => super::store::ids(&near, json!(removed)).await?,
                None => Vec::new(),
            };
            let jobs = to_jobs(Some(jobs));
            Store::open(&near)
                .await?
                .save(&jobs, &removed, replace.0)
                .await
        }
    ),
    flow!("cron.jobs:create_job", |call| new_job(call)),
    flow!("cron.jobs:get_job", |call, job_id: Value| async {
        match job_id.as_str() {
            Some(id) => edit::find(&near!(call), id).await.map(job_or_none),
            None => Ok(None),
        }
    }),
    flow!(
        "cron.jobs:resolve_job_ref",
        |call, r#ref: Option<String>| async {
            edit::resolve(&near!(call), &r#ref.unwrap_or_default())
                .await
                .map(job_or_none)
        }
    ),
    flow!(
        "cron.jobs:list_jobs",
        |call, include_disabled: Truth| async {
            edit::list(&near!(call), include_disabled.0)
                .await
                .map(due::as_values)
        }
    ),
    flow!(
        "cron.jobs:update_job",
        |call, job_id: String, updates: Plain| async {
            edit::update(&near!(call), &job_id, given(updates))
                .await
                .map(job_or_none)
        }
    ),
    flow!(
        "cron.jobs:pause_job",
        |call, job_id: String, reason: Value, skip_missed: Truth| async {
            edit::pause(&near!(call), &job_id, &reason, skip_missed.0)
                .await
                .map(|job| job.map(Plain))
        }
    ),
    flow!("cron.jobs:resume_job", |call, job_id: String| async {
        edit::resume(&near!(call), &job_id)
            .await
            .map(|job| job.map(Plain))
    }),
    flow!(
        "cron.jobs:trigger_job",
        |call, job_id: String, extra_prompt: Option<String>| async {
            let job = edit::trigger(&near!(call), &job_id, extra_prompt.as_deref()).await?;
            Ok(job.map(Plain))
        }
    ),
    flow!(
        "cron.jobs:rearm_oneshot",
        |call, job_id: String, run_at: Value| async {
            let run_at = python::str_of(&run_at);
            edit::rearm(&near!(call), &job_id, &run_at)
                .await
                .map(job_or_none)
        }
    ),
    flow!("cron.jobs:remove_job", |call, job_id: String| async {
        edit::remove(&near!(call), &job_id).await
    }),
    flow!(
        "cron.jobs:cancel_job_run",
        |call, job_id: Value, reason: Value| async {
            let near = near!(call);
            let cancel = near.other("cron.cancellation:cancel_run");
            cancel
                .call_named::<Plain>("", [job_id], json!({"reason": reason}))
                .await
        }
    ),
    flow!(
        "cron.jobs:mark_preflight_alerted",
        |call, job_id: String| async { claims::set_alerted(&near!(call), &job_id, true).await }
    ),
    flow!(
        "cron.jobs:clear_preflight_alerted",
        |call, job_id: String| async {
            claims::set_alerted(&near!(call), &job_id, false)
                .await
                .map(drop)
        }
    ),
    flow!(
        "cron.jobs:note_fire_forward_failure",
        |call, job_id: String, detail: Value| async {
            claims::note_fire_failure(&near!(call), &job_id, &detail).await
        }
    ),
    flow!(
        "cron.jobs:mark_job_run",
        |call,
         job_id: String,
         success: Truth,
         error: Value,
         delivery_error: Value,
         status: Value,
         expected_fire_owner: Option<String>,
         execution_id: Option<String>,
         model_unreachable: Truth,
         storage_busy: Truth,
         ladder_rung: Truth,
         quota_hold_seconds: Option<f64>,
         recover_consumed_fire: Truth,
         silent: Truth| async {
            let outcome = claims::Outcome {
                is_success: success.0,
                error,
                delivery_error,
                status,
                owner: expected_fire_owner,
                execution: execution_id,
                model_unreachable: model_unreachable.0,
                storage_busy: storage_busy.0,
                is_retry: ladder_rung.0,
                hold_seconds: quota_hold_seconds.unwrap_or_default(),
                recovers: recover_consumed_fire.0,
                is_silent: silent.0,
            };
            claims::mark(&near!(call), &job_id, &outcome).await
        }
    ),
    flow!("cron.jobs:claim_dispatch", |call, job_id: String| async {
        claims::claim_dispatch(&near!(call), &job_id).await
    }),
    flow!(
        "cron.jobs:heartbeat_run_claim",
        |call, job_id: String, expected_owner: String| async {
            claims::beat_run(&near!(call), &job_id, &expected_owner).await
        }
    ),
    flow!(
        "cron.jobs:heartbeat_fire_claim",
        |call, job_id: String, expected_owner: String| async {
            claims::beat_fire(&near!(call), &job_id, &expected_owner).await
        }
    ),
    flow!("cron.jobs:clear_run_claim", |call, job_id: String| async {
        claims::clear_run(&near!(call), &job_id).await
    }),
    flow!("cron.jobs:advance_next_runs", |call| async {
        let near = near!(call);
        let ids = super::store::ids(&near, json!(Live::argument(call, "job_ids"))).await?;
        claims::advance(&near, &ids).await
    }),
    flow!("cron.jobs:advance_next_run", |call, job_id: String| async {
        claims::advance(&near!(call), &[job_id])
            .await
            .map(|count| count > 0)
    }),
    flow!(
        "cron.jobs:claim_job_for_fire",
        |call,
         job_id: String,
         claim_ttl_seconds: f64,
         force: Truth,
         manual: Truth,
         return_job: Truth,
         occurrence: Value| async {
            let how = claims::Claiming {
                ttl: claim_ttl_seconds,
                is_forced: force.0,
                is_manual: manual.0,
                gives_job: return_job.0,
                occurrence,
            };
            claims::claim(&near!(call), &job_id, &how).await.map(Plain)
        }
    ),
    flow!("cron.jobs:get_due_jobs", |call| async {
        due::jobs(&near!(call)).await.map(due::as_values)
    }),
    flow!(
        "cron.jobs:save_job_output",
        |call, job_id: Value, output: String| async {
            output::save(&near!(call), &job_id, &output)
                .await
                .map(|path| HermesPath { path })
        }
    ),
    flow!("cron.jobs:_machine_id", |call| async {
        claims::machine_id(&near!(call)).await
    }),
    flow!("cron.jobs_model_pin:_main_model_pin", |call| async {
        edit::read_main_model(&near!(call)).await
    }),
    flow!(
        "cron.job_definition:retire_paused_drafts",
        |call, jobs: Option<Vec<Plain>>| async {
            let near = near!(call);
            let removed =
                super::store::ids(&near, json!(Live::argument(call, "removed_ids"))).await?;
            let jobs = jobs.map(|jobs| jobs.into_iter().map(|Plain(job)| job).collect::<Vec<_>>());
            edit::retire_drafts(&Store::open(&near).await?, jobs.as_deref(), &removed)
        }
    ),
    flow!(
        "cron.job_definition:create_paused_draft",
        |call, draft_id: String, fields: Plain| async {
            edit::create_draft(&near!(call), &draft_id, &given(fields))
                .await
                .map(job)
        }
    ),
    flow!(
        "cron.jobs_invariants:validate_pause_options",
        |_call, paused: Value, paused_reason: Value| async {
            edit::check_pause(&paused, &paused_reason)
        }
    ),
    flow!(
        "cron.jobs_invariants:validate_schedule_knobs",
        |_call, schedule: Plain, timezone: Value, grace_minutes: Value| async {
            edit::check_knobs(&schedule.0, &timezone, &grace_minutes)
        }
    ),
    flow!(
        "cron.jobs_time:normalize_timezone",
        |_call, value: Value| async { clock::timezone(&value) }
    ),
    flow!(
        "cron.jobs_time:normalize_grace_minutes",
        |_call, value: Value| async { clock::grace_minutes(&value) }
    ),
    flow!(
        "cron.jobs_time:normalize_jitter_seconds",
        |_call, value: Value| async { clock::jitter_seconds(&value) }
    ),
    flow!(
        "cron.jobs_time:grace_seconds_override",
        |call, grace_minutes: Value| async {
            clock::grace_override(&near!(call), &grace_minutes).await
        }
    ),
    flow!(
        "cron.env_settings:cron_env_setting",
        |call, name: String, default: String| async {
            clock::setting(&near!(call), &name, &default).await
        }
    ),
    flow!(
        "cron.missed_runs:job_catches_up",
        |call, job: Plain| async { due::catches_up(&near!(call), &given(job)).await }
    ),
    flow!(
        "cron.executions:touch_execution_progress",
        |call, execution_id: String| async {
            Runs::open(&near!(call)).await?.touch(&execution_id).await
        }
    ),
    flow!(
        "cron.executions:create_execution",
        |call, job_id: String, source: String, scheduled_instant: Value| async {
            let runs = Runs::open(&near!(call)).await?;
            runs.create(&job_id, &source, &scheduled_instant)
                .await
                .map(job)
        }
    ),
    flow!(
        "cron.executions:set_execution_occurrence",
        |call, execution_id: String, instant: Value| async {
            Runs::open(&near!(call))
                .await?
                .set_occurrence(&execution_id, &instant)
                .await
        }
    ),
    flow!(
        "cron.executions:mark_execution_handoff_pending",
        |call, execution_id: String| async {
            Runs::open(&near!(call))
                .await?
                .hand_off(&execution_id)
                .await
                .map(job_or_none)
        }
    ),
    flow!(
        "cron.executions:adopt_claimed_execution",
        |call, execution_id: String| async {
            Runs::open(&near!(call))
                .await?
                .adopt(&execution_id)
                .await
                .map(job_or_none)
        }
    ),
    flow!(
        "cron.executions:mark_execution_running",
        |call, execution_id: String| async {
            Runs::open(&near!(call))
                .await?
                .start(&execution_id)
                .await
                .map(job_or_none)
        }
    ),
    flow!(
        "cron.executions:finish_execution",
        |call,
         execution_id: String,
         success: Truth,
         error: Value,
         delivery_outcome: Option<String>,
         cancelled: Truth| async {
            let (error, is_success) = (&error, success.0);
            let end = match (cancelled.0, is_success) {
                (true, _) => End::Cancelled { is_success, error },
                (false, true) => End::Completed,
                (false, false) => End::Failed { error },
            };
            finish(&near!(call), &execution_id, end, delivery_outcome).await
        }
    ),
    flow!(
        "cron.executions:record_missed_occurrences",
        |call, job_id: String, count: i64, first_instant: Value, detail: String| async {
            let runs = Runs::open(&near!(call)).await?;
            runs.record_missed(&job_id, count, &first_instant, &detail)
                .await
                .map(job_or_none)
        }
    ),
    flow!(
        "cron.executions:recover_receipted_execution",
        |call,
         execution_id: String,
         job_id: String,
         success: Truth,
         error: Value,
         delivery_outcome: Option<String>| async {
            let runs = Runs::open(&near!(call)).await?;
            let outcome = delivery_outcome.as_deref();
            let run = runs
                .recover_receipted(&execution_id, &job_id, success.0, &error, outcome)
                .await?;
            Ok(job_or_none(run))
        }
    ),
    flow!(
        "cron.executions:execution_owner_live",
        |call, execution_id: String, job_id: String| async {
            Runs::open(&near!(call))
                .await?
                .is_owned(&execution_id, &job_id)
                .await
        }
    ),
    flow!(
        "cron.executions:settle_delivery_outcome",
        |call, execution_id: String, outcome: String| async {
            Runs::open(&near!(call))
                .await?
                .settle_delivery(&execution_id, &outcome)
                .await
        }
    ),
    flow!(
        "cron.executions:settle_unstarted_execution",
        |call, execution_id: Value, job_id: Value, error: String| async {
            executions::settle_unstarted(&near!(call), &execution_id, &job_id, &error).await
        }
    ),
    flow!(
        "cron.executions:recover_interrupted_executions",
        |call| async { Runs::open(&near!(call)).await?.recover_interrupted().await }
    ),
    flow!(
        "cron.executions:terminalize_dead_owner",
        |call, execution_id: String, reason: String| async {
            Runs::open(&near!(call))
                .await?
                .end_of_dead_owner(&execution_id, &reason)
                .await
        }
    ),
    flow!(
        "cron.executions:give_up_execution",
        |call, execution_id: String, reason: String| async {
            Runs::open(&near!(call))
                .await?
                .give_up_own(&execution_id, &reason)
                .await
        }
    ),
    flow!(
        "cron.executions:list_executions",
        |call, job_id: Option<String>, limit: i64, before_claimed_at: Option<String>| async {
            let list = Runs::open(&near!(call)).await?;
            list.list(job_id.as_deref(), limit, before_claimed_at.as_deref())
                .await
                .map(runs)
        }
    ),
    flow!(
        "cron.executions:get_execution",
        |call, execution_id: String| async {
            Runs::open(&near!(call))
                .await?
                .get(&execution_id)
                .await
                .map(job_or_none)
        }
    ),
    flow!(
        "cron.executions:latest_execution",
        |call, job_id: String| async {
            let list = Runs::open(&near!(call))
                .await?
                .list(Some(&job_id), 1, None)
                .await?;
            Ok(job_or_none(list.into_iter().next()))
        }
    ),
    flow!(
        "cron.executions:live_inflight_execution",
        |call, job_id: String| async {
            Runs::open(&near!(call))
                .await?
                .in_flight(&job_id)
                .await
                .map(job_or_none)
        }
    ),
    flow!(
        "cron.executions:cancellable_execution",
        |call, job_id: String| async {
            let live = ask(
                &near!(call),
                "cron.executions:live_executions",
                json!([[job_id]]),
            )
            .await?;
            Ok(given(live).remove(&job_id).map(Plain))
        }
    ),
    flow!(
        "cron.executions:live_executions",
        |call, job_ids: Vec<String>| async {
            Runs::open(&near!(call))
                .await?
                .live(job_ids)
                .await
                .map(by_job)
        }
    ),
    flow!("cron.executions:latest_executions", |call,
                                                job_ids: Vec<
        String,
    >| async {
        Runs::open(&near!(call))
            .await?
            .latest(job_ids)
            .await
            .map(by_job)
    }),
    flow!(
        "cron.executions:_owner_is_live",
        |call, pid: i64, started_at: Value| async {
            executions::is_live(&near!(call), pid, &started_at).await
        }
    ),
    flow!(
        "cron.executions:_emit_execution_state",
        |call, record: Option<Plain>, delivery_outcome: Value| async {
            match record {
                Some(Plain(run)) => executions::emit(&near!(call), &run, &delivery_outcome).await,
                None => Ok(()),
            }
        }
    ),
    flow!("cron.store_health:degraded_record", |call,
                                                cron_dir: Option<
        AnyPath,
    >| degraded(
        call, cron_dir
    )),
    flow!("cron.store_health:store_key", |call, home: AnyPath| async {
        health::key(&near!(call), Some(&home.0.join("cron"))).await
    }),
    flow!(
        "cron.store_health:describe_error",
        |_call, exc: HermesError| async { Ok(health::describe(&exc)) }
    ),
    flow!(
        "cron.store_health:note_writable",
        |call, cron_dir: AnyPath| async { health::note_writable(&near!(call), &cron_dir.0).await }
    ),
    // The agent program calls it, when a job that it changes cannot be saved.
    flow!(
        "cron.store_health:note_unwritable",
        |call,
         exc: HermesError,
         consequence: String,
         site: String,
         skipped_jobs: Value,
         cron_dir: Option<AnyPath>| async {
            let skipped = match dumped(skipped_jobs)? {
                Value::Array(jobs) => jobs.into_iter().map(|job| given(Plain(job))).collect(),
                _ => Vec::new(),
            };
            let folder = cron_dir.map(|AnyPath(path)| path);
            let near = near!(call);
            health::note_unwritable(
                &near,
                &exc,
                &consequence,
                &site,
                &skipped,
                folder.as_deref(),
            )
            .await
        }
    ),
    flow!(
        "cron.store_health:probe_report",
        |_call, cron_dir: AnyPath| async {
            health::probe_report(&cron_dir.0)
                .await
                .map(|report| report.map(Plain))
        }
    ),
    flow!(
        "cron.store_health:probe_store",
        |_call, cron_dir: AnyPath| async { health::probe(&cron_dir.0).await }
    ),
    flow!("cron.store_health:recheck_idle", |call| async {
        health::recheck_idle(&near!(call)).await
    }),
    flow!(
        "cron.store_health:end_recovery_window",
        |call, cron_dir: AnyPath| async { health::end_recovery(&near!(call), &cron_dir.0).await }
    ),
    flow!(
        "cron.store_health:outage_covers",
        |call, cron_dir: AnyPath, due_at: f64, grace: f64| async {
            health::outage_covers(&near!(call), &cron_dir.0, due_at, grace).await
        }
    ),
    flow!(
        "cron.occurrences:scheduled_instant",
        |_call, value: Value| async { Ok(clock::instant(&value)) }
    ),
    flow!(
        "cron.occurrences:completed_occurrence",
        |call, job: Plain, instant: Value| async {
            occurrences::is_completed(&near!(call), &given(job), &instant).await
        }
    ),
    flow!(
        "cron.occurrences:get_catch_up_occurrence_count",
        |call| async { Ok(occurrences::caught_up(&Paths::now(&near!(call)).await?)) }
    ),
    flow!(
        "cron.unreachable_retry:will_retry",
        |call, job: Plain| async {
            let near = near!(call);
            let times = Times::read(&near).await?;
            hold::will_retry(&near, &times, &given(job)).await
        }
    ),
    plain!(
        "cron.unreachable_retry:is_retry_run",
        &[],
        |call, job: Plain| hold::is_retry_run(&given(job))
    ),
    flow!("cron.dispatch_hold:note_dispatching", |call| async {
        dispatch_hold::end(&near!(call)).await
    }),
    flow!(
        "cron.scheduler_authority:journal_path",
        |call, job_id: Value, request_id: Value| async {
            let path = authority::journal(&near!(call), &job_id, &request_id).await?;
            Ok(HermesPath { path })
        }
    ),
    flow!(
        "cron.scheduler_authority:replayable_completions",
        |call, job_id: String, completions: Vec<Value>| async {
            authority::replayable(&near!(call), &job_id, &completions).await
        }
    ),
];
