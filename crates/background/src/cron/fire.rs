//! The run of one timed job, from its claim to its result: the middle part of `cron.scheduler`.

use ferrmes_access::access::ask::{Done, ask, except, is_a, make, must, variable};
use ferrmes_base::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner, plain},
        values::{Plain, Truth, Tuple},
    },
};
use serde_json::{Value, json};

use super::{Job, failure, get, hold, log_to, running};

pub const LOG: &str = "cron.scheduler";
const SILENT: &str = "[SILENT]";
const BLOCKED: &str = "[blocked_config]";
const BLOCKED_QUIET: &str = "[blocked_config:silent]";
const LOST: &str = "cron.scheduler:_FireClaimLostDuringSideEffect";
const STOPPED: &str = "Interrupted by shutdown before terminal completion.";
/// The program that runs a job outside of the gateway has the number of the run here.
const WORKER: &str = "_HERMES_CRON_EXTERNAL_WORKER";

/// The errors that a job can have. The others end the program.
const ORDINARY: &[&str] = &[
    "builtins:Exception",
    "cron.scheduler:ConfigBackendUnavailable",
];

/// A name of `cron.scheduler`.
pub fn scheduler<'a>(near: &Live<'a>, name: &str) -> Live<'a> {
    near.other(&format!("{LOG}:{name}"))
}

/// The fields of a job now. The parts of a run change the same job.
pub async fn fields_of(job: &Live<'_>) -> Done<Job> {
    let Plain(fields) = job.field("").await?;
    match fields {
        Value::Object(fields) => Ok(fields),
        _ => Err(HermesError::new(
            "builtins:AttributeError",
            "the job is not a dictionary",
        )),
    }
}

/// `job.get(name)`.
pub async fn field(job: &Live<'_>, name: &str) -> Done<Value> {
    let Plain(value) = job.call("get", [name]).await?;
    Ok(value)
}

/// `str(claim.get("by") or "")` of the claim of a job. `None`: the job has no claim.
fn owner_of(job: &Job) -> Option<String> {
    let claim = get(job, "fire_claim").as_object()?;
    Some(match get(claim, "by") {
        by if python::is_true(by) => python::str_of(by),
        _ => String::new(),
    })
}

/// `mark_job_run(job_id, False, error, …)`.
pub async fn mark_failed(near: &Live<'_>, id: &Value, error: &str, named: Value) -> Done<Value> {
    scheduler(near, "mark_job_run")
        .call_named("", json!([id, false, error]), named)
        .await
}

/// `finish_execution(execution_id, success=False, error=error, …)`.
pub async fn finish_failed(
    near: &Live<'_>,
    run: &Value,
    error: &str,
    outcome: Option<&str>,
) -> Done<Value> {
    let mut named = json!({"success": false, "error": error});
    if let Some(outcome) = outcome {
        named["delivery_outcome"] = outcome.into();
    }
    scheduler(near, "finish_execution")
        .call_named("", [run], named)
        .await
}

/// `self_removal_delivery_allowed(job_id)`: the job removed itself in this run.
pub async fn removed_itself(near: &Live<'_>, id: &Value) -> Done<bool> {
    let Truth(is_removed) = scheduler(near, "self_removal_delivery_allowed")
        .call("", [id])
        .await?;
    Ok(is_removed)
}

async fn beat(near: &Live<'_>, id: &Value, owner: &str) -> Done<bool> {
    let Truth(is_ours) = scheduler(near, "heartbeat_fire_claim")
        .call_named("", [id], json!({"expected_owner": owner}))
        .await?;
    Ok(is_ours)
}

const BEATS: &str = "cron.scheduler:_run_with_fire_claim_heartbeat.<locals>._heartbeat_loop";
const NO_BEATS: &str = "cron.scheduler:_run_with_fire_claim_heartbeat.<locals>.<lambda>";

/// `_run_with_fire_claim_heartbeat(job, run)`: tells the others all the time that this program has the job. `run` gets
/// an event that says when the claim is lost.
async fn with_beats(near: &Live<'_>, job: &Live<'_>, run: &Live<'_>) -> Done<Value> {
    let fields = fields_of(job).await?;
    let owner = owner_of(&fields).unwrap_or_default();
    if owner.is_empty() {
        return run.call("", [Value::Null]).await;
    }
    let id: Value = match get(&fields, "id") {
        id if python::is_true(id) => python::str_of(id),
        _ => String::new(),
    }
    .into();
    let label = python::str_of(&id);
    let run_id = get(&fields, "execution_id").clone();
    let unstarted = async |error: &str| {
        if !python::is_true(&run_id) {
            return Ok(());
        }
        let finish = scheduler(near, "finish_lost_execution");
        let done = finish.call::<Value>("", (&run_id, error)).await;
        if except(done)?.is_err() {
            let text = format!("Job '{label}': failed to close unstarted execution ledger row");
            log_to(near, LOG, "warning", &text).await?;
        }
        Done::Ok(())
    };
    let is_ours = scheduler(near, "heartbeat_fire_claim")
        .call_named::<Value>("", [&id], json!({"expected_owner": owner}))
        .await;
    match except(is_ours)? {
        Err(_) => {
            let text = format!("Job '{label}': initial fire_claim validation failed");
            log_to(near, LOG, "warning", &text).await?;
            unstarted("Fire claim ownership could not be validated before execution started.")
                .await?;
            return Ok(true.into());
        }
        Ok(Value::Bool(false)) => {
            let text =
                format!("Job '{label}': fire claim ownership was already lost before execution");
            log_to(near, LOG, "warning", &text).await?;
            unstarted("Fire claim ownership lost before execution started.").await?;
            return Ok(true.into());
        }
        Ok(_) => {}
    }
    let event = near.other("threading:Event");
    let stop = event.part_of("", ()).await?;
    let lost = event.part_of("", ()).await?;
    let known = json!({"job_id": id, "owner": owner, "stop": stop, "lost_ownership": lost});
    let beats = must(near.callback(BEATS, known, &[]).await?)?;
    let fail = near
        .callback(NO_BEATS, json!({"job_id": id}), &["exc"])
        .await?;
    let thread = scheduler(near, "_start_heartbeat_thread")
        .make("", (beats, "cron-fire-claim-heartbeat", must(fail)?))
        .await?;
    let Some(thread) = thread else {
        unstarted("Fire claim heartbeat could not be started; execution was not run.").await?;
        return Ok(true.into());
    };
    let done = run.call("", [&lost]).await;
    stop.call::<Value>("set", ()).await?;
    let wait = json!({"timeout": 1.0});
    thread.call_named::<Value>("join", (), wait).await?;
    done
}

/// The seconds in a constant of `cron.scheduler`, which a test can change.
async fn seconds(near: &Live<'_>, name: &str) -> Done<f64> {
    scheduler(near, name).field("").await
}

/// The loop of the thread of [`with_beats`].
async fn beats(near: &Live<'_>, id: &Value, owner: &str) -> Done<()> {
    let [stop, lost] = ["stop", "lost_ownership"].map(|name| near.given(name));
    let clock = async || ask::<f64>(near, "time:monotonic", json!([])).await;
    let wait = async |seconds: f64| stop.call::<bool>("wait", [seconds]).await;
    let label = python::str_of(id);
    let mut confirmed = clock().await?;
    while !wait(seconds(near, "_RUN_CLAIM_HEARTBEAT_SECONDS").await?).await? {
        let step = async {
            if beat(near, id, owner).await? {
                return Ok(Some(true));
            }
            if removed_itself(near, id).await? {
                return Ok(Some(false));
            }
            let confirm = seconds(near, "_FIRE_CLAIM_MISS_CONFIRM_SECONDS").await?;
            Ok((wait(confirm).await? || beat(near, id, owner).await?).then_some(true))
        };
        match except(step.await)? {
            Ok(Some(true)) => confirmed = clock().await?,
            Ok(Some(false)) => {}
            Ok(None) => {
                lost.call::<Value>("set", ()).await?;
                let text =
                    format!("Job '{label}': fire claim ownership lost; interrupting stale run");
                return log_to(near, LOG, "warning", &text).await;
            }
            Err(error) => {
                let text = format!("Job '{label}': fire_claim heartbeat failed: {error}");
                log_to(near, LOG, "debug", &text).await?;
                let most = seconds(near, "_FIRE_CLAIM_HEARTBEAT_GRACE_SECONDS").await?;
                if clock().await? - confirmed >= most {
                    lost.call::<Value>("set", ()).await?;
                    let text = format!(
                        "Job '{label}': fire_claim could not be renewed within {most:.1}s; interrupting uncertain run"
                    );
                    return log_to(near, LOG, "warning", &text).await;
                }
            }
        }
    }
    Ok(())
}

/// The bots and the event loop of the gateway, which a run needs for its message.
#[derive(Clone, Copy)]
pub struct Ways<'a, 'b> {
    pub adapters: Option<&'b Live<'a>>,
    pub on: Option<&'b Live<'a>>,
}

impl Ways<'_, '_> {
    pub fn named(self) -> Value {
        json!({"adapters": self.adapters, "loop": self.on})
    }
}

/// `run_one_job(job, …)`.
async fn run_one(near: &Live<'_>, job: &Live<'_>, ways: Ways<'_, '_>) -> Done<Value> {
    let id = field(job, "id").await?;
    if !python::is_true(&field(job, "execution_id").await?) {
        let planned = field(job, "_scheduled_instant").await?;
        let named = json!({"source": "direct", "scheduled_instant": planned});
        let Plain(made) = scheduler(near, "create_execution")
            .call_named("", [&id], named)
            .await?;
        job.put("", "execution_id", &made["id"]).await?;
    }
    let run = python::str_of(&field(job, "execution_id").await?);
    scheduler(near, "note_cron_execution")
        .call::<Value>("", [job])
        .await?;
    let is_worker = variable(near, WORKER).await?.as_deref() == Some(&run);
    if !is_worker {
        let launch = scheduler(near, "_launch_external_cron_worker");
        let handed = launch.call::<Truth>("", [job]).await;
        let unknown = "cron.scheduler_worker_failure:record_unknown_worker_outcome";
        match except(handed)? {
            Ok(Truth(false)) => {}
            Ok(Truth(true)) => {
                let note = near.other(unknown);
                note.call_named::<Value>("", [job], ways.named()).await?;
                return Ok(true.into());
            }
            Err(error) => {
                handoff_failed(near, job, &run, &error, ways).await?;
                return Ok(true.into());
            }
        }
    }
    let mut prompt: Value = near.given("extra_prompt").field("").await?;
    if prompt.is_null() {
        let stamped = field(job, "manual_run_prompt").await?;
        if python::is_true(&stamped) && python::is_true(&field(job, "manual_run_at").await?) {
            prompt = python::str_of(&stamped).into();
        }
    }
    let owner = owner_of(&fields_of(job).await?).unwrap_or_default();
    let token = near.other("builtins:object").part_of("", ()).await?;
    let owned = running::Owned::enter(near, &python::str_of(&id), &owner, &token).await?;
    let known = json!({
        "job": job, "adapters": ways.adapters, "loop": ways.on, "verbose": near.given("verbose"),
        "extra_prompt": prompt, "cancel_event": near.given_or_none("cancel_event"), "execution_token": token,
    });
    let done = async {
        let work = near.callback(RUN_BODY, known, &["lost_ownership"]).await?;
        let scope = scheduler(near, "self_removal_delivery_scope");
        let run = scheduler(near, "_run_with_fire_claim_heartbeat");
        let run = run.call("", (job, must(work)?));
        scope.within("", [&id], run).await
    };
    let done = done.await;
    owned.leave(near).await?;
    done
}

const RUN_BODY: &str = "cron.scheduler:run_one_job.<locals>.<lambda>";

/// The program of a job did not start, or nobody knows what it did.
async fn handoff_failed(
    near: &Live<'_>,
    job: &Live<'_>,
    run: &str,
    error: &HermesError,
    ways: Ways<'_, '_>,
) -> Done<()> {
    let after = "cron.scheduler:_ExternalWorkerPostHandoffError";
    let is_after = is_a(near, error, &[after]).await?;
    let stage = if is_after {
        "failed after handoff"
    } else {
        "dispatch failed"
    };
    let reason = error.text();
    let text = format!("Restart-safe cron worker {stage}: {reason}");
    if is_after {
        let mut named = ways.named();
        named["error"] = reason.into();
        let note = near.other("cron.scheduler_worker_failure:record_unknown_worker_outcome");
        let Truth(is_noted) = note.call_named("", [job], named).await?;
        if is_noted {
            return Ok(());
        }
    }
    let id = field(job, "id").await?;
    let label = python::str_of(&id);
    log_to(near, LOG, "error", &format!("Job '{label}': {text}")).await?;
    let (mut undelivered, mut outcome) = (Value::Null, None);
    let done = async {
        if !is_after {
            let tell = async {
                let tell = scheduler(near, "_deliver_crash_failure");
                let named = ways.named();
                let told = tell.call_named("", (job, &text), named);
                told.await
            };
            let scope = scheduler(near, "_fire_secret_scope");
            let told: Tuple<(Value, Option<String>)> = scope.within("", (), tell).await?;
            (undelivered, outcome) = told.items;
        }
        let fields = fields_of(job).await?;
        let mut named = json!({"delivery_error": undelivered});
        if let Some(owner) = owner_of(&fields).filter(|owner| !owner.is_empty()) {
            named["expected_fire_owner"] = owner.into();
        }
        if hold::is_retry_run(&fields) {
            named["ladder_rung"] = true.into();
        }
        mark_failed(near, &id, &text, named).await
    };
    let done = done.await;
    finish_failed_with(near, &run.into(), &text, &json!(outcome)).await?;
    done.map(drop)
}

/// The same as [`finish_failed`] where Python also names the outcome that nobody knows.
async fn finish_failed_with(
    near: &Live<'_>,
    run: &Value,
    error: &str,
    outcome: &Value,
) -> Done<Value> {
    let named = json!({"success": false, "error": error, "delivery_outcome": outcome});
    scheduler(near, "finish_execution")
        .call_named("", [run], named)
        .await
}

/// `_record_fire_ownership_lost(job, fire_owner, execution_id)`.
async fn claim_lost(near: &Live<'_>, job: &Live<'_>, owner: Option<&str>, run: &Value) -> Done<()> {
    let id = field(job, "id").await?;
    if let Some(owner) = owner
        && beat(near, &id, owner).await?
    {
        let mut named = json!({"expected_fire_owner": owner});
        if hold::is_retry_run(&fields_of(job).await?) {
            named["ladder_rung"] = true.into();
        }
        mark_failed(near, &id, STOPPED, named).await?;
        return finish_failed(near, run, STOPPED, None).await.map(drop);
    }
    scheduler(near, "record_discarded_result")
        .call::<Value>("", (job, run))
        .await
        .map(drop)
}

/// What a person gets after a run, and what the scheduler must know about it.
struct Message {
    text: String,
    is_blocked: bool,
    /// The person knows of this wrong setting.
    is_blocked_quiet: bool,
    is_acked: bool,
    trouble: Option<String>,
}

struct Result<'a> {
    is_good: bool,
    error: &'a Value,
    answer: &'a str,
    /// The file with the output of the run.
    output: Value,
    /// The agent said in its answer that the job failed.
    is_declared: bool,
}

/// `_compose_run_delivery(…)`.
async fn compose(near: &Live<'_>, job: &Live<'_>, result: Result<'_>) -> Done<Message> {
    let fields = fields_of(job).await?;
    let error = if python::is_true(result.error) {
        python::str_of(result.error)
    } else {
        String::new()
    };
    let is_blocked_quiet = !result.is_declared && error.starts_with(BLOCKED_QUIET);
    let is_blocked = is_blocked_quiet || (!result.is_declared && error.starts_with(BLOCKED));
    let mut message = Message {
        text: String::new(),
        is_blocked,
        is_blocked_quiet,
        is_acked: false,
        trouble: None,
    };
    let id = get(&fields, "id");
    let name = Some(get(&fields, "name")).filter(|name| python::is_true(name));
    let name = python::str_of(name.unwrap_or(id));
    let plain_job = Plain(Value::Object(fields.clone()));
    let nudge = async || {
        scheduler(near, "_failure_streak_nudge")
            .call::<String>("", [&plain_job])
            .await
    };
    if is_blocked && !result.is_good {
        let reason = failure::without_marker(&error);
        message.text = failure::blocked(&name, &reason);
    } else if result.is_good {
        result.answer.clone_into(&mut message.text);
        scheduler(near, "_resolve_incidents_for_recovered_job")
            .call::<Value>("", [&plain_job])
            .await?;
    } else {
        let kind = result.is_declared.then_some("agent");
        let named = json!({"output_file": result.output, "failure_type": kind});
        let note = scheduler(near, "_upsert_incident_for_failure");
        let error_or_none = if python::is_true(result.error) {
            result.error.clone()
        } else {
            "".into()
        };
        let Tuple {
            items: (Truth(is_acked), trouble),
        } = note
            .call_named("", (&plain_job, error_or_none), named)
            .await?;
        message.is_acked = is_acked;
        message.trouble = trouble;
        if !is_acked {
            message.text = if result.is_declared {
                let reason = python::strip(&error).trim_end_matches('.');
                let notice = "cron.scheduler_failure_copy:generic_failure_notice";
                let notice: String = ask(near, notice, json!([name, id, reason])).await?;
                notice + &nudge().await?
            } else {
                let tell = scheduler(near, "_summarize_cron_failure_for_delivery");
                let summary: String = tell.call("", (&plain_job, result.error)).await?;
                let summary = summary + &nudge().await?;
                summary + &hold::notice(near, &fields, get(&fields, "_quota_hold_seconds")).await?
            };
        }
    }
    Ok(message)
}

/// `_FireOwnership.lost()`: another program has the job now.
async fn is_lost(this: &Live<'_>) -> Done<bool> {
    if this.call::<Truth>("transport_cancelled", ()).await?.0 {
        return Ok(true);
    }
    let Some(owner) = this.field::<Option<String>>("owner").await? else {
        return Ok(false);
    };
    let job = this.part("job").await?;
    let id: Value = job.call("__getitem__", ["id"]).await?;
    if removed_itself(this, &id).await? {
        return Ok(false);
    }
    let event = this.child("claim_lost").await?;
    let was_lost = match &event {
        Some(event) => event.call::<Truth>("is_set", ()).await?.0,
        None => false,
    };
    match except(beat(this, &id, &owner).await)? {
        Ok(true) => return Ok(false),
        Ok(false) => {}
        Err(error) => {
            let id = python::str_of(&id);
            let text =
                format!("Job '{id}': fire_claim ownership validation failed: {error}");
            log_to(this, LOG, "debug", &text).await?;
            return Ok(was_lost);
        }
    }
    if let Some(event) = event {
        event.call::<Value>("set", ()).await?;
    }
    Ok(true)
}

/// `_FireOwnership.__init__(…)`.
async fn own(this: &Live<'_>) -> Done<()> {
    let job = this.given("job");
    this.set("job", &job).await?;
    let names = ["claim_lost", "transport_cancel", "operator_cancel"];
    let events = names.map(|name| this.given_or_none(name));
    for (name, event) in names.iter().zip(&events) {
        this.set(name, event).await?;
    }
    let both = if events.iter().any(Option::is_some) {
        let combined = scheduler(this, "_CombinedCancelEvent");
        Some(combined.part_of("", events.each_ref()).await?)
    } else {
        None
    };
    this.set("cancel_event", both).await?;
    this.set("owner", owner_of(&fields_of(&job).await?)).await
}

/// Does the work while no other program can take the job. The error says that another one has it.
async fn fenced<T>(fence: &Live<'_>, work: impl Future<Output = Done<T>>) -> Done<T> {
    let scope = fence.open("side_effect_fence", (), json!({})).await?;
    let is_ours = match scope.object() {
        Ok(is_ours) => is_ours.is_true().await,
        Err(_) => Ok(false),
    };
    let done = async {
        if is_ours? {
            work.await
        } else {
            Err(HermesError::new(LOST, ""))
        }
    };
    let done = done.await;
    scope.leave(done).await
}

/// `_save_compose_deliver(d, fence, …)`: keeps the output of a run and sends its message.
async fn save_and_send(delivery: &Live<'_>, fence: &Live<'_>, ways: Ways<'_, '_>) -> Done<()> {
    let near = delivery;
    let job = delivery.part("job").await?;
    let id = field(&job, "id").await?;
    let label = python::str_of(&id);
    let output = fenced(fence, async {
        if removed_itself(near, &id).await? {
            return Ok(Value::Null);
        }
        let save = scheduler(near, "save_job_output");
        save.call("", (&id, near.given("output"))).await
    })
    .await?;
    let Truth(is_verbose) = near.given("verbose").field("").await?;
    if is_verbose && !output.is_null() {
        let output: String = ask(near, "builtins:str", json!([output])).await?;
        log_to(near, LOG, "info", &format!("Output saved to: {output}")).await?;
    }
    let Truth(mut is_good) = delivery.field("success").await?;
    if is_good {
        let token = near.given_or_none("execution_token");
        let Truth(is_stopped) = scheduler(near, "_is_interrupted")
            .call("", (&id, token))
            .await?;
        if is_stopped {
            is_good = false;
            delivery.set("success", false).await?;
            let error = "Interrupted by gateway shutdown before the run finished (tool subprocess was killed mid-flight).";
            delivery.set("error", error).await?;
        }
    }
    let error: Value = delivery.field("error").await?;
    let Truth(is_declared) = delivery.field("agent_declared").await?;
    let answer: Option<String> = near.given("final_response").field("").await?;
    let result = Result {
        is_good,
        error: &error,
        answer: &answer.unwrap_or_default(),
        output,
        is_declared,
    };
    let message = compose(near, &job, result).await?;
    delivery.set("blocked_config", message.is_blocked).await?;
    delivery.set("incident_acked", message.is_acked).await?;
    delivery
        .set("failure_incident_id", &message.trouble)
        .await?;
    let has_text = !python::strip(&message.text).is_empty() && !message.is_blocked_quiet;
    let is_sent = has_text && must_send(near, &job, &message.text, is_good, fence, &label).await?;
    delivery.set("should_deliver", is_sent).await?;
    if !is_sent {
        return Ok(());
    }
    let for_failure = json!({"for_failure": !is_good});
    let Truth(is_nowhere) = scheduler(near, "_origin_unresolved")
        .call_named("", [&job], for_failure.clone())
        .await?;
    delivery.set("unresolved_origin", is_nowhere).await?;
    let run = field(&job, "execution_id").await?;
    if python::is_true(&run) && !python::is_true(&field(&job, "no_agent").await?) {
        if is_nowhere || target_of(near, &job, !is_good).await? == "local" {
            return Ok(());
        }
        let queued = near.other("builtins:dict").part_of("", [&job]).await?;
        if let Some(trouble) = message.trouble.filter(|trouble| !trouble.is_empty()) {
            queued.put("", "_failure_incident_id", trouble).await?;
        }
        let Plain(row) = fenced(fence, async {
            let put = near.other("cron.delivery_queue:enqueue");
            let args = (&run, queued, &message.text);
            let row = put.call_named("", args, for_failure).await?;
            delivery.set("delivery_attempted", true).await?;
            Ok(row)
        })
        .await?;
        let noted = json!({"canonical": {"status": row["status"], "execution_id": run}});
        return job.put("", "last_delivery_queued", Plain(noted)).await;
    }
    let sent = fenced(fence, async {
        delivery.set("delivery_attempted", true).await?;
        let mut named = ways.named();
        named["for_failure"] = (!is_good).into();
        let error: Value = scheduler(near, "_deliver_result")
            .call_named("", (&job, &message.text), named)
            .await?;
        delivery.set("delivery_error", error).await
    })
    .await;
    match sent {
        Err(error) if error.is(LOST) || !is_a(near, &error, &["builtins:Exception"]).await? => {
            Err(error)
        }
        Err(error) => {
            let text = error.text();
            delivery.set("delivery_error", &text).await?;
            let text = format!("Delivery failed for job {label}: {text}");
            log_to(near, LOG, "error", &text).await
        }
        Ok(()) => Ok(()),
    }
}

/// Whether the message of a run goes out now.
async fn must_send(
    near: &Live<'_>,
    job: &Live<'_>,
    text: &str,
    is_good: bool,
    fence: &Live<'_>,
    label: &str,
) -> Done<bool> {
    if !is_good
        && (python::is_true(&field(job, "_model_unreachable").await?)
            || python::is_true(&field(job, "_session_storage_busy").await?))
    {
        let again = near.other("cron.unreachable_retry:will_retry");
        if again.call::<Truth>("", [job]).await?.0 {
            let text =
                format!("Job '{label}': suppressing failure notice — automatic re-run pending");
            log_to(near, LOG, "info", &text).await?;
            return Ok(false);
        }
    }
    if is_good {
        let Truth(is_silent) = scheduler(near, "_is_cron_silence_response")
            .call("", [text])
            .await?;
        if is_silent {
            let text = format!("Job '{label}': agent returned {SILENT} — skipping delivery");
            log_to(near, LOG, "info", &text).await?;
            return Ok(false);
        }
    }
    if fence.call::<Truth>("lost", ()).await?.0 {
        let text = format!("Job '{label}': skipping delivery after fire claim ownership loss");
        log_to(near, LOG, "warning", &text).await?;
        return Ok(false);
    }
    Ok(true)
}

/// `_normalize_deliver_value(_delivery_lane_value(job, for_failure=…))`: where the message of a run goes.
pub async fn target_of(near: &Live<'_>, job: &Live<'_>, for_failure: bool) -> Done<String> {
    let lane: Value = scheduler(near, "_delivery_lane_value")
        .call_named("", [job], json!({"for_failure": for_failure}))
        .await?;
    scheduler(near, "_normalize_deliver_value")
        .call("", [lane])
        .await
}

/// `_deliver_crash_failure(job, err_text, …)`: the error of the delivery, and what became of the message.
async fn send_crash(
    near: &Live<'_>,
    job: &Live<'_>,
    text: &str,
    ways: Ways<'_, '_>,
) -> Done<Tuple<(Value, &'static str)>> {
    let target = target_of(near, job, true).await?;
    let id = python::str_of(&field(job, "id").await?);
    let note = scheduler(near, "_upsert_incident_for_failure");
    let Tuple {
        items: (Truth(is_acked), trouble),
    } = note
        .call::<Tuple<(Truth, Option<String>)>>("", (job, text))
        .await?;
    if is_acked {
        return Ok(Tuple {
            items: (Value::Null, "suppressed_acked"),
        });
    }
    let send = async {
        let tell = scheduler(near, "_summarize_cron_failure_for_delivery");
        let message: String = tell.call("", (job, text)).await?;
        let nudge = scheduler(near, "_failure_streak_nudge");
        let message = message + &nudge.call::<String>("", [job]).await?;
        let mut named = ways.named();
        named["for_failure"] = true.into();
        scheduler(near, "_deliver_result")
            .call_named::<Value>("", (job, message), named)
            .await
    };
    let error = match send.await {
        Ok(error) => error,
        Err(error) if is_a(near, &error, &["builtins:Exception"]).await? => {
            let error = error.text();
            let text = format!("Delivery failed for job {id}: {error}");
            log_to(near, LOG, "error", &text).await?;
            error.into()
        }
        Err(error) => return Err(error),
    };
    let is_nowhere = !python::is_true(&error)
        && scheduler(near, "_origin_unresolved")
            .call_named::<Truth>("", [job], json!({"for_failure": true}))
            .await?
            .0;
    let outcome = Sent {
        error: &error,
        is_sent: true,
        is_nowhere,
        target: &target,
        is_acked: false,
        is_good: false,
        queued: &field(job, "last_delivery_queued").await?,
        is_suppressed: python::is_true(&field(job, "_notification_all_targets_suppressed").await?),
    }
    .outcome();
    if matches!(outcome, "delivered" | "not_configured") {
        scheduler(near, "_mark_incident_alerted")
            .call::<Value>("", [trouble])
            .await?;
    }
    Ok(Tuple {
        items: (error, outcome),
    })
}

/// What happened to the message of a run.
#[expect(
    clippy::struct_excessive_bools,
    reason = "these are the arguments of Hermes"
)]
pub struct Sent<'a> {
    pub error: &'a Value,
    pub is_sent: bool,
    pub is_nowhere: bool,
    pub target: &'a str,
    pub is_acked: bool,
    pub is_good: bool,
    pub queued: &'a Value,
    pub is_suppressed: bool,
}

impl Sent<'_> {
    /// `_classify_delivery_outcome(…)`.
    pub fn outcome(&self) -> &'static str {
        if python::is_true(self.error) {
            "failed"
        } else if self.is_sent && python::is_true(self.queued) {
            "queued"
        } else if self.is_suppressed {
            "suppressed"
        } else if self.is_sent && self.is_nowhere {
            "not_configured"
        } else if self.is_sent && self.target != "local" {
            "delivered"
        } else if self.is_acked && !self.is_good {
            "suppressed_acked"
        } else {
            "suppressed"
        }
    }
}

type Tokens<'a> = (Live<'a>, Option<Live<'a>>);

/// `_install_fire_secret_scope()`: the logins of the profile of this job.
async fn take_secrets<'a>(near: &Live<'a>) -> Done<Tokens<'a>> {
    let home = running::home(near).await?;
    let hydrate = "hermes_cli.env_loader:hydrate_profile_secret_sources";
    ask::<Value>(near, hydrate, json!([home])).await?;
    let secrets = "tui_gateway.launch_profile_policy:owner_secret_scope";
    let secrets = make(near, secrets, json!([home])).await?;
    let folder = json!({"profile_home": home.path.to_string_lossy()});
    let scope = near
        .other("agent.secret_scope:set_secret_scope")
        .part_of_named("", [secrets], folder)
        .await?;
    let routed = "cron.scheduler_provider:routed_profile_fire";
    let Truth(is_routed) = ask(near, routed, json!([])).await?;
    let context = if is_routed {
        make(
            near,
            "agent.secret_scope:set_multiplex_context",
            json!([true]),
        )
        .await?
    } else {
        None
    };
    Ok((scope, context))
}

async fn give_secrets_back(near: &Live<'_>, (scope, context): Tokens<'_>) -> Done<()> {
    if let Some(context) = context {
        let reset = "agent.secret_scope:reset_multiplex_context";
        ask::<Value>(near, reset, json!([context])).await?;
    }
    let reset = "agent.secret_scope:reset_secret_scope";
    ask::<Value>(near, reset, json!([scope])).await.map(drop)
}

/// `_apply_agent_failure_marker(job, success, error, final_response)`.
pub async fn with_marker(
    job: &Live<'_>,
    is_good: bool,
    error: Value,
    answer: &Value,
) -> Done<(bool, Value, bool)> {
    if is_good
        && !python::is_true(&field(job, "no_agent").await?)
        && let Some(error) = failure::marked(answer.as_str().unwrap_or_default())
    {
        return Ok((false, error.into(), true));
    }
    Ok((is_good, error, false))
}

/// `_start_owned_run(job, execution_id)`. `None`: another program has this run.
async fn start_run<'a>(near: &Live<'a>, job: &Live<'a>, run: &Value) -> Done<Option<Live<'a>>> {
    let worker = variable(near, WORKER).await?;
    let is_worker = worker.is_some_and(|worker| *run == worker);
    let find = if is_worker {
        "get_execution"
    } else {
        "mark_execution_running"
    };
    let record: Option<Plain> = scheduler(near, find).call("", [run]).await?;
    if record.is_none() && !is_worker {
        return Ok(None);
    }
    let record = record.unwrap_or(Plain(json!({})));
    scheduler(near, "enter_cron_execution")
        .make("", (job, run, record))
        .await
}

/// One run, after the claim.
struct Fire<'a, 'b> {
    near: &'b Live<'a>,
    job: Live<'a>,
    id: Value,
    run: Value,
    fence: Live<'a>,
    owner: Option<String>,
    ways: Ways<'a, 'b>,
    token: Option<Live<'a>>,
}

/// What a run took and must give back.
#[derive(Default)]
struct Taken<'a> {
    secrets: Option<Tokens<'a>>,
    terminal: Option<Live<'a>>,
    identity: Option<Live<'a>>,
    was_sent: bool,
    delivery_error: Value,
}

impl<'a> Fire<'a, '_> {
    /// `_run_one_job_body(…)`.
    async fn go(&self) -> Done<bool> {
        let near = self.near;
        let mut taken = Taken::default();
        let done = match self.work(&mut taken).await {
            Err(error) => self.failed(error, &taken).await,
            done => done,
        };
        scheduler(near, "clear_cancel")
            .call::<Value>("", [&self.run])
            .await?;
        scheduler(near, "exit_cron_execution")
            .call::<Value>("", [taken.identity])
            .await?;
        if let Some(tokens) = taken.secrets {
            give_secrets_back(near, tokens).await?;
        }
        if let Some(token) = taken.terminal {
            let reset = "terminal_backends.terminal_scope:reset_terminal_scope";
            ask::<Value>(near, reset, json!([token])).await?;
        }
        done
    }

    async fn is_lost(&self) -> Done<bool> {
        let Truth(is_lost) = self.fence.call("lost", ()).await?;
        Ok(is_lost)
    }

    async fn claim_lost(&self) -> Done<bool> {
        claim_lost(self.near, &self.job, self.owner.as_deref(), &self.run).await?;
        Ok(true)
    }

    /// Ends the agents that the run left open.
    async fn end_agents(&self, agents: &Live<'a>) -> Done<()> {
        for index in 0..agents.length().await? {
            let agent = agents.item(index).await?;
            scheduler(self.near, "_teardown_cron_agent")
                .call::<Value>("", (agent, &self.id))
                .await?;
        }
        Ok(())
    }

    /// `run_job_unless_cancelled(…)`. `None`: a person stopped the run.
    async fn run_job(&self, agents: &Live<'a>) -> Done<Option<[Value; 4]>> {
        let near = self.near;
        let mut named = json!({
            "defer_agent_teardown": agents, "extra_prompt": near.given_or_none("extra_prompt"),
            "execution_id": self.run,
        });
        if let Some(event) = self.fence.child("cancel_event").await? {
            named["cancel_event"] = json!(event);
        }
        let done = scheduler(near, "run_job")
            .call_named::<Tuple<[Value; 4]>>("", [&self.job], named)
            .await;
        let is_stopped = async || {
            let Truth(is_stopped) = self.fence.call("operator_cancelled", ()).await?;
            Done::Ok(is_stopped)
        };
        match done {
            Ok(result) if !is_stopped().await? => return Ok(Some(result.items)),
            Ok(_) => self.end_agents(agents).await?,
            Err(error) => {
                self.end_agents(agents).await?;
                if !(is_a(near, &error, &["builtins:Exception"]).await? && is_stopped().await?) {
                    return Err(error);
                }
            }
        }
        near.other("cron.cancellation:finish_cancelled_run")
            .call::<Value>("", (&self.job, &self.run, &self.owner))
            .await?;
        Ok(None)
    }

    async fn work(&self, taken: &mut Taken<'a>) -> Done<bool> {
        let near = self.near;
        let label = python::str_of(&self.id);
        taken.secrets = Some(take_secrets(near).await?);
        let Truth(can_start) = scheduler(near, "claim_dispatch")
            .call("", [&self.id])
            .await?;
        if !can_start {
            let fields = fields_of(&self.job).await?;
            let name = python::str_of(fields.get("name").unwrap_or(&self.id));
            let text = format!("Job '{name}': one-shot dispatch limit reached — skipping");
            log_to(near, LOG, "info", &text).await?;
            let error = "Dispatch claim rejected; execution was not started.";
            finish_failed(near, &self.run, error, None).await?;
            return Ok(true);
        }
        taken.identity = scheduler(near, "_start_owned_run")
            .make("", (&self.job, &self.run))
            .await?;
        if taken.identity.is_none() {
            let text =
                format!("Cron job {label} lost execution ownership before start; skipping");
            log_to(near, LOG, "warning", &text).await?;
            return Ok(true);
        }
        let home = running::home(near).await?;
        let install = "terminal_backends.terminal_scope:install_profile_terminal_scope";
        taken.terminal = make(near, install, json!([home])).await?;
        let agents = near.other("builtins:list").part_of("", ()).await?;
        let Some([is_good, output, answer, error]) = self.run_job(&agents).await? else {
            return Ok(true);
        };
        if self.is_lost().await? {
            self.end_agents(&agents).await?;
            return self.claim_lost().await;
        }
        let mark = scheduler(near, "_apply_agent_failure_marker");
        let args = (&self.job, is_good, error, &answer);
        let Tuple {
            items: [is_good, error, is_declared],
        } = mark.call::<Tuple<[Value; 3]>>("", args).await?;
        let named = json!({
            "job": self.job, "success": is_good, "error": error, "agent_declared": is_declared,
        });
        let delivery = scheduler(near, "_RunDelivery")
            .part_of_named("", (), named)
            .await?;
        let mut named = self.ways.named();
        named["verbose"] = json!(near.given("verbose"));
        named["execution_token"] = json!(self.token);
        let sent = scheduler(near, "_save_compose_deliver")
            .call_named::<Value>("", (&delivery, &self.fence, &answer, output), named)
            .await;
        taken.was_sent = delivery.field::<Truth>("delivery_attempted").await?.0;
        taken.delivery_error = delivery.field("delivery_error").await?;
        self.end_agents(&agents).await?;
        match sent {
            Err(error) if is_a(near, &error, &[LOST]).await? => {
                delivery.set("side_effect_ownership_lost", true).await?;
                return self.claim_lost().await;
            }
            sent => drop(sent?),
        }
        self.end(&delivery, &answer, taken).await
    }

    /// The end of a run whose message is out.
    async fn end(&self, delivery: &Live<'a>, answer: &Value, taken: &Taken<'_>) -> Done<bool> {
        let near = self.near;
        let label = python::str_of(&self.id);
        let empty = "cron.scheduler_bookkeeping:fail_empty_response";
        ask::<Value>(near, empty, json!([delivery, answer])).await?;
        if self.is_lost().await? {
            let Truth(is_cancelled) = self.fence.call("transport_cancelled", ()).await?;
            if taken.was_sent && !python::is_true(&taken.delivery_error) && !is_cancelled {
                let text = format!(
                    "Job '{label}': fire claim ownership lost after completed delivery; recording the delivered run's \
                     terminal status"
                );
                log_to(near, LOG, "warning", &text).await?;
            } else {
                if is_cancelled {
                    let text = format!(
                        "Job '{label}': transport cancellation arrived before terminal completion; recording the \
                         interrupted run"
                    );
                    log_to(near, LOG, "warning", &text).await?;
                }
                return self.claim_lost().await;
            }
        }
        if self.was_interrupted().await? {
            let finish = "cron.scheduler_bookkeeping:finish_interrupted_run";
            let args = json!([self.job, self.run, taken.delivery_error]);
            ask::<Value>(near, finish, args).await?;
            return Ok(true);
        }
        let Truth(is_done) = near
            .other("cron.scheduler_bookkeeping:finish_completed_run")
            .call_named(
                "",
                (delivery, &self.owner, &self.run),
                self.ways.named(),
            )
            .await?;
        Ok(is_done)
    }

    async fn was_interrupted(&self) -> Done<bool> {
        let Truth(was_interrupted) = scheduler(self.near, "_consume_interrupted_flag")
            .call("", (&self.id, &self.token))
            .await?;
        Ok(was_interrupted)
    }

    /// The end of a run with an error.
    async fn failed(&self, error: HermesError, taken: &Taken<'_>) -> Done<bool> {
        let near = self.near;
        let label = python::str_of(&self.id);
        let unknown = "cron.scheduler_authority:CronExecutionUnknown";
        if is_a(near, &error, &[unknown]).await? {
            let reason = super::errors::sanitize(near, &error.text().into()).await?;
            let reason = match &reason {
                reason if python::is_true(reason) => python::str_of(reason),
                _ => "unverified admission".to_owned(),
            };
            let pause = "cron.scheduler_authority:pause_for_unknown";
            ask::<Value>(near, pause, json!([self.id, self.run, reason])).await?;
            near.other("cron.executions:give_up_execution")
                .call_named::<Value>("", [&self.run], json!({"reason": reason}))
                .await?;
            let error = error.text();
            let text = format!("Cron {label} paused with unverified admission: {error}");
            log_to(near, LOG, "error", &text).await?;
            return Ok(false);
        }
        let text = match error.text() {
            text if text.is_empty() => error.class_name().to_owned(),
            text => text,
        };
        let is_ordinary = is_a(near, &error, ORDINARY).await?;
        let line = format!("Error processing job {label}: {text}");
        log_to(near, LOG, "error", &line).await?;
        let mut undelivered = taken.delivery_error.clone();
        let mut outcome = json!("suppressed");
        if is_ordinary
            && !taken.was_sent
            && !is_a(near, &error, &[LOST]).await?
            && !self.is_lost().await?
        {
            let tell = scheduler(near, "_deliver_crash_failure");
            let told: Tuple<(Value, Value)> = tell
                .call_named("", (&self.job, &text), self.ways.named())
                .await?;
            (undelivered, outcome) = told.items;
        }
        let record = async {
            if self.was_interrupted().await? || removed_itself(near, &self.id).await? {
                return Ok(Value::Null);
            }
            let mut named = json!({});
            if let Some(owner) = &self.owner {
                named["expected_fire_owner"] = owner.as_str().into();
            }
            if is_ordinary {
                named["delivery_error"] = undelivered;
            }
            if hold::is_retry_run(&fields_of(&self.job).await?) {
                named["ladder_rung"] = true.into();
            }
            mark_failed(near, &self.id, &text, named).await
        };
        if let Err(error) = except(record.await)? {
            let text = format!("Failed to record interrupted run for job {label}: {error}");
            log_to(near, LOG, "error", &text).await?;
        }
        let finished = finish_failed_with(near, &self.run, &text, &outcome).await;
        if let Err(error) = except(finished)? {
            let text = format!("Failed to finish execution record for job {label}: {error}");
            log_to(near, LOG, "error", &text).await?;
        }
        if is_ordinary { Ok(false) } else { Err(error) }
    }
}

/// `_run_one_job_body(job, …)`.
async fn body(near: &Live<'_>, given: &Live<'_>, ways: Ways<'_, '_>) -> Done<bool> {
    let id = field(given, "id").await?;
    let mut run = field(given, "execution_id").await?;
    if !python::is_true(&run) {
        let planned = field(given, "_scheduled_instant").await?;
        let named = json!({"source": "direct", "scheduled_instant": planned});
        let Plain(made) = scheduler(near, "create_execution")
            .call_named("", [&id], named)
            .await?;
        run = made["id"].clone();
    }
    let job = near
        .other("builtins:dict")
        .part_of_named("", [given], json!({"execution_id": run}))
        .await?;
    let stop = scheduler(near, "CancelRequest").part_of("", [&run]).await?;
    let events = ["claim_lost", "transport_cancel"].map(|name| near.given_or_none(name));
    let [lost, cancel] = events;
    let fence = scheduler(near, "_FireOwnership")
        .part_of("", (&job, lost, cancel, stop))
        .await?;
    let owner = fence.field("owner").await?;
    let fire = Fire {
        near,
        job,
        id,
        run,
        fence,
        owner,
        ways,
        token: near.given_or_none("execution_token"),
    };
    fire.go().await
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

macro_rules! ways {
    ($near:expr, $adapters:ident, $on:ident) => {{
        $adapters = $near.given_or_none("adapters");
        $on = $near.given_or_none("loop");
        Ways {
            adapters: $adapters.as_ref(),
            on: $on.as_ref(),
        }
    }};
}

pub static RULES: &[Rule] = &[
    flow!("cron.scheduler:run_one_job", |call| async {
        let near = near!(call);
        let (adapters, on);
        let ways = ways!(near, adapters, on);
        run_one(&near, &Live::argument(call, "job"), ways).await
    }),
    inner!(
        "cron.scheduler:run_one_job.<locals>.<lambda>",
        |call| async {
            let near = near!(call);
            let named = json!({
                "adapters": near.given_or_none("adapters"), "loop": near.given_or_none("loop"),
                "verbose": near.given("verbose"), "extra_prompt": near.given_or_none("extra_prompt"),
                "claim_lost": near.given_or_none("lost_ownership"),
                "transport_cancel": near.given_or_none("cancel_event"),
                "execution_token": near.given_or_none("execution_token"),
            });
            scheduler(&near, "_run_one_job_body")
                .call_named::<Value>("", [near.given("job")], named)
                .await
        }
    ),
    flow!("cron.scheduler:_run_one_job_body", |call| async {
        let near = near!(call);
        let (adapters, on);
        let ways = ways!(near, adapters, on);
        body(&near, &Live::argument(call, "job"), ways).await
    }),
    flow!(
        "cron.scheduler:_run_with_fire_claim_heartbeat",
        |call| async {
            let [job, run] = ["job", "run"].map(|name| Live::argument(call, name));
            with_beats(&near!(call), &job, &run).await
        }
    ),
    inner!(
        "cron.scheduler:_run_with_fire_claim_heartbeat.<locals>._heartbeat_loop",
        |call, job_id: Value, owner: String| async { beats(&near!(call), &job_id, &owner).await }
    ),
    inner!(
        "cron.scheduler:_run_with_fire_claim_heartbeat.<locals>.<lambda>",
        |call, job_id: Value| async {
            let id = python::str_of(&job_id);
            let error: String = Live::argument(call, "exc").call("__str__", ()).await?;
            let text = format!("Job '{id}': could not start fire_claim heartbeat: {error}");
            log_to(&near!(call), LOG, "warning", &text).await
        }
    ),
    flow!(
        "cron.scheduler:_record_fire_ownership_lost",
        |call, fire_owner: Option<String>, execution_id: Value| async {
            let job = Live::argument(call, "job");
            claim_lost(&near!(call), &job, fire_owner.as_deref(), &execution_id).await
        }
    ),
    flow!(
        "cron.scheduler:_compose_run_delivery",
        |call, success: Truth, error: Value, final_response: Option<String>, agent_declared: Truth| async {
            let result = Result {
                is_good: success.0,
                error: &error,
                answer: &final_response.unwrap_or_default(),
                output: json!(Live::optional(call, "output_file")),
                is_declared: agent_declared.0,
            };
            let job = Live::argument(call, "job");
            let message = compose(&near!(call), &job, result).await?;
            Done::Ok(Tuple {
                items: (
                    message.text,
                    message.is_blocked,
                    message.is_blocked_quiet,
                    message.is_acked,
                    message.trouble,
                ),
            })
        }
    ),
    flow!("cron.scheduler:_FireOwnership.__init__", |call| async {
        own(&Live::argument(call, "self")).await
    })
    .keeps(&["self"]),
    flow!(
        "cron.scheduler:_FireOwnership.transport_cancelled",
        |call| async { is_set(&Live::argument(call, "self"), "transport_cancel").await }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler:_FireOwnership.operator_cancelled",
        |call| async { is_set(&Live::argument(call, "self"), "operator_cancel").await }
    )
    .keeps(&["self"]),
    flow!(
        "cron.scheduler:_FireOwnership.side_effect_fence",
        |call| async {
            let this = Live::argument(call, "self");
            let Some(owner) = this.field::<Option<String>>("owner").await? else {
                return make(&this, "contextlib:nullcontext", json!([true])).await;
            };
            let job = this.part("job").await?;
            let id: Value = job.call("__getitem__", ["id"]).await?;
            scheduler(&this, "fire_claim_fence")
                .make_named("", [id], json!({"expected_owner": owner}))
                .await
        }
    )
    .keeps(&["self"]),
    flow!("cron.scheduler:_FireOwnership.lost", |call| async {
        is_lost(&Live::argument(call, "self")).await
    })
    .keeps(&["self"]),
    flow!("cron.scheduler:_save_compose_deliver", |call| async {
        let near = near!(call);
        let (adapters, on);
        let ways = ways!(near, adapters, on);
        save_and_send(&near.given("d"), &near.given("fence"), ways).await
    }),
    flow!(
        "cron.scheduler:_deliver_crash_failure",
        |call, err_text: String| async {
            let near = near!(call);
            let (adapters, on);
            let ways = ways!(near, adapters, on);
            send_crash(&near, &Live::argument(call, "job"), &err_text, ways).await
        }
    ),
    flow!(
        "cron.scheduler:_install_fire_secret_scope",
        |call| async {
            let items = take_secrets(&near!(call)).await?;
            Done::Ok(Tuple { items })
        }
    ),
    flow!("cron.scheduler:_reset_fire_secret_scope", |call| async {
        let tokens = Live::argument(call, "tokens");
        let scope = must(tokens.item(0).await?)?;
        give_secrets_back(&near!(call), (scope, tokens.item(1).await?)).await
    }),
    flow!("cron.scheduler:_fire_secret_scope", |call| async {
        let near = near!(call);
        let tokens = scheduler(&near, "_install_fire_secret_scope")
            .part_of("", ())
            .await?;
        let done = call.give::<serde::de::IgnoredAny>(Value::Null).await;
        scheduler(&near, "_reset_fire_secret_scope")
            .call::<Value>("", [tokens])
            .await?;
        done.map(drop)
    }),
    flow!(
        "cron.scheduler:_start_owned_run",
        |call, execution_id: Value| async {
            start_run(&near!(call), &Live::argument(call, "job"), &execution_id).await
        }
    ),
    flow!(
        "cron.scheduler:_apply_agent_failure_marker",
        |call, success: Truth, error: Value, final_response: Value| async {
            let job = Live::argument(call, "job");
            let items = with_marker(&job, success.0, error, &final_response).await?;
            Done::Ok(Tuple { items })
        }
    ),
    plain!(
        "cron.scheduler_bookkeeping:_classify_delivery_outcome",
        &[],
        |call,
         delivery_error: Value,
         should_deliver: Truth,
         unresolved_origin: Truth,
         normalized_deliver: String,
         incident_acked: Truth,
         success: Truth,
         delivery_queued: Value,
         notification_suppressed: Truth| {
            Sent {
                error: &delivery_error,
                is_sent: should_deliver.0,
                is_nowhere: unresolved_origin.0,
                target: &normalized_deliver,
                is_acked: incident_acked.0,
                is_good: success.0,
                queued: &delivery_queued,
                is_suppressed: notification_suppressed.0,
            }
            .outcome()
        }
    ),
];

async fn is_set(this: &Live<'_>, event: &str) -> Done<bool> {
    match this.child(event).await? {
        Some(event) => Ok(event.call::<Truth>("is_set", ()).await?.0),
        None => Ok(false),
    }
}
