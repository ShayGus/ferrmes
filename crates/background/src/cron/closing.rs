//! What the lists of the timed jobs keep of a run at its end: `cron/scheduler_bookkeeping.py`, and the small parts that
//! a run needs around it.

use ferrmes_access::access::ask::{Done, ask, except, make, variable};
use ferrmes_base::{
    python,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, HermesPath, Plain, Truth},
    },
};
use serde_json::{Value, json};

use super::{
    Job, authority, clock, errors, executions, files, fire,
    fire::{LOG, Sent, Ways, field, fields_of, finish_failed, removed_itself, scheduler},
    get, hold, log_to,
    running::to_jobs,
    store::Store,
};

const EMPTY: &str = "Agent completed but produced empty response (model error, timeout, or misconfiguration)";
const LOST: &str = "Fire claim ownership lost; stale result was discarded.";

/// `fail_empty_response(d, final_response)`.
pub async fn fail_empty(delivery: &Live<'_>, answer: &Value) -> Done<()> {
    let is_empty = !python::is_true(answer) || python::strip(&python::str_of(answer)).is_empty();
    if is_empty && delivery.field::<Truth>("success").await?.0 {
        delivery.set("success", false).await?;
        delivery.set("error", EMPTY).await?;
    }
    Ok(())
}

/// `finish_interrupted_run(job, execution_id, delivery_error)`.
async fn interrupted(near: &Live<'_>, job: &Live<'_>, run: &Value, error: &Value) -> Done<()> {
    if python::is_true(error) {
        let id = field(job, "id").await?;
        let keep = async {
            let error = errors::sanitize(near, error).await?;
            let change = json!([id, {"last_delivery_error": error}]);
            ask::<Value>(near, "cron.jobs:update_job", change).await
        };
        if let Err(error) = except(keep.await)? {
            let id = python::str_of(&id);
            let text =
                format!("Failed recording delivery_error for interrupted job {id}: {error}");
            log_to(near, LOG, "debug", &text).await?;
        }
    }
    let error = "Interrupted by gateway shutdown before terminal completion.";
    finish_failed(near, run, error, None).await.map(drop)
}

/// Takes a word away that one part of a run leaves for the next one.
async fn take(job: &Live<'_>, name: &str) -> Done<Value> {
    let Plain(value) = job.call("pop", (name, Value::Null)).await?;
    Ok(value)
}

/// What the end of a run is.
struct End<'a, 'b> {
    near: &'b Live<'a>,
    delivery: &'b Live<'a>,
    job: Live<'a>,
    id: Value,
    run: &'b Value,
    is_good: bool,
    is_sent: bool,
    error: Value,
    delivery_error: Value,
}

impl End<'_, '_> {
    /// The words with which `mark_job_run` gets this end.
    async fn marks(&self, owner: Option<&str>) -> Done<Value> {
        let mut named = json!({"delivery_error": self.delivery_error});
        let set = |named: &mut Value, name: &str, value: Value| named[name] = value;
        if !python::is_true(&field(&self.job, "no_agent").await?) {
            set(&mut named, "execution_id", self.run.clone());
        }
        // The words stay in the job after a good run, as in Hermes.
        if !self.is_good {
            for (word, name) in [
                ("_model_unreachable", "model_unreachable"),
                ("_session_storage_busy", "storage_busy"),
            ] {
                if python::is_true(&take(&self.job, word).await?) {
                    set(&mut named, name, true.into());
                }
            }
        }
        if hold::is_retry_run(&fields_of(&self.job).await?) {
            set(&mut named, "ladder_rung", true.into());
        }
        let hold = take(&self.job, "_quota_hold_seconds").await?;
        if !self.is_good && python::is_true(&hold) {
            set(&mut named, "quota_hold_seconds", hold);
            let planned = field(&self.job, "_scheduled_instant").await?;
            let is_planned = python::is_true(&planned);
            set(&mut named, "recover_consumed_fire", is_planned.into());
        }
        if self.is_good
            && !python::is_true(&self.delivery_error)
            && self.is_sent
            && python::is_true(&field(&self.job, "last_delivery_queued").await?)
        {
            set(&mut named, "status", "delivery_queued".into());
        }
        if let Some(owner) = owner {
            set(&mut named, "expected_fire_owner", owner.into());
        }
        set(
            &mut named,
            "silent",
            (self.is_good && !self.is_sent).into(),
        );
        if self
            .delivery
            .field::<Truth>("blocked_config")
            .await?
            .0
        {
            set(&mut named, "status", "blocked_config".into());
        }
        Ok(named)
    }

    async fn outcome(&self) -> Done<&'static str> {
        let suppressed = field(&self.job, "_notification_all_targets_suppressed").await?;
        let is_nowhere: Truth = self.delivery.field("unresolved_origin").await?;
        let is_acked: Truth = self.delivery.field("incident_acked").await?;
        Ok(Sent {
            error: &self.delivery_error,
            is_sent: self.is_sent,
            is_nowhere: is_nowhere.0,
            target: &fire::target_of(self.near, &self.job, !self.is_good).await?,
            is_acked: is_acked.0,
            is_good: self.is_good,
            queued: &field(&self.job, "last_delivery_queued").await?,
            is_suppressed: python::is_true(&suppressed),
        }
        .outcome())
    }

    /// Writes the end into the list of the runs. `false`: a recovered run did not take it.
    async fn write(&self, outcome: &str, is_recovered: bool) -> Done<bool> {
        let mut named = json!({
            "success": self.is_good, "error": self.error, "delivery_outcome": outcome,
        });
        if !is_recovered {
            scheduler(self.near, "finish_execution")
                .call_named::<Value>("", [self.run], named)
                .await?;
            return Ok(true);
        }
        named["job_id"] = self.id.clone();
        let done: Option<Plain> = self
            .near
            .other("cron.executions:recover_receipted_execution")
            .call_named("", [self.run], named)
            .await?;
        if done.is_some() {
            return Ok(true);
        }
        let get = "cron.executions:get_execution";
        let now: Option<Plain> = ask(self.near, get, json!([self.run])).await?;
        Ok(now.is_none_or(|Plain(now)| executions::is_finished(&now["status"])))
    }
}

/// `finish_completed_run(d, fire_owner, execution_id, …)`.
async fn completed(
    delivery: &Live<'_>,
    owner: Option<&str>,
    run: &Value,
    is_recovered: bool,
    ways: Ways<'_, '_>,
) -> Done<bool> {
    let near = delivery;
    let job = delivery.part("job").await?;
    let id = field(&job, "id").await?;
    let Truth(is_sent) = delivery.field("should_deliver").await?;
    if !is_sent && python::is_true(&field(&job, "last_delivery_queued").await?) {
        let change = json!([id, {"last_delivery_queued": null}]);
        ask::<Value>(near, "cron.jobs:update_job", change).await?;
        job.put("", "last_delivery_queued", Value::Null).await?;
    }
    let journal = authority::journal(near, &id, run).await?;
    let end = End {
        near,
        delivery,
        id,
        run,
        is_good: delivery.field::<Truth>("success").await?.0,
        is_sent,
        error: delivery.field("error").await?,
        delivery_error: delivery.field("delivery_error").await?,
        job,
    };
    let marks = end.marks(owner).await?;
    let is_marked = removed_itself(near, &end.id).await?
        || scheduler(near, "mark_job_run")
            .call_named::<Truth>("", (&end.id, end.is_good, &end.error), marks)
            .await?
            .0;
    if owner.is_some() && !is_marked {
        let error = "Fire claim ownership lost before terminal completion.";
        finish_failed(near, run, error, None).await?;
        return Ok(true);
    }
    let mut outcome = end.outcome().await?.to_owned();
    if python::is_true(&end.delivery_error) || outcome == "delivered" {
        let is_worker = variable(near, "_HERMES_CRON_EXTERNAL_WORKER")
            .await?
            .is_some_and(|run| !run.is_empty());
        let named = json!({
            "for_failure": !end.is_good, "direct": ways.adapters.is_none() && !is_worker,
        });
        near.other("cron.delivery_outcome:record_delivery_result")
            .call_named::<Value>("", (&end.job, run, &end.delivery_error), named)
            .await?;
    }
    if outcome == "queued" {
        let settled = "cron.delivery_outcome:settled_outcome";
        let settled: Option<String> = ask(near, settled, json!([run])).await?;
        outcome = settled
            .filter(|settled| !settled.is_empty())
            .unwrap_or(outcome);
    }
    if matches!(outcome.as_str(), "delivered" | "not_configured") && !end.is_good {
        let trouble: Value = delivery.field("failure_incident_id").await?;
        scheduler(near, "_mark_incident_alerted")
            .call::<Value>("", [trouble])
            .await?;
    }
    if !end.write(&outcome, is_recovered).await? {
        return Ok(false);
    }
    if python::is_true(&field(&end.job, "last_delivery_queued").await?) {
        let settle = "cron.delivery_outcome:settle_quietly";
        ask::<Value>(near, settle, json!([end.id, run])).await?;
    }
    files::remove(&journal)?;
    Ok(true)
}

/// `record_discarded_result(job, execution_id)`.
async fn discarded(near: &Live<'_>, job: &Live<'_>, run: &str) -> Done<()> {
    let record: Option<Plain> = near
        .other("cron.fire_claim_loss:finish_lost_execution")
        .call("", (run, LOST))
        .await?;
    if record.is_some_and(|Plain(record)| record["status"] == "cancelled") {
        return Ok(());
    }
    scheduler(near, "_upsert_incident_for_failure")
        .call::<Value>("", (job, LOST))
        .await
        .map(drop)
}

/// `enter_cron_execution(job, execution_id, record)`: the parts of the run see which job they belong to.
async fn enter<'a>(near: &Live<'a>, job: &Job, run: &Value, record: &Value) -> Done<Live<'a>> {
    let id = get(job, "id");
    let name = Some(get(job, "name")).filter(|name| python::is_true(name));
    let source = match &record["source"] {
        source if python::is_true(source) => python::str_of(source),
        _ => String::new(),
    };
    let profile = "hermes_cli.profiles:current_profile_name";
    let profile: Option<String> = ask(near, profile, json!(["default"])).await?;
    let profile = profile.filter(|profile| !profile.is_empty());
    let named = json!({
        "job_id": python::str_of(id), "job_name": python::str_of(name.unwrap_or(id)),
        "execution_id": python::str_of(run), "source": source,
        "scheduled_instant": record["scheduled_instant"], "started_at": record["started_at"],
        "profile": profile.as_deref().unwrap_or("default"),
    });
    let execution = near
        .other("cron.execution_identity:CronExecution")
        .part_of_named("", (), named)
        .await?;
    let snapshot = "cron.scheduler_delivery:_snapshot_delivery_job";
    let snapshot = make(
        near,
        snapshot,
        json!([Plain(Value::Object(job.clone()))]),
    )
    .await?;
    let home: String = ask(near, "hermes_constants:hermes_home_key", json!([])).await?;
    let bound = near
        .other("cron.execution_identity:_BoundCronExecution")
        .part_of("", (execution, snapshot, home))
        .await?;
    near.other("cron.execution_identity:_CURRENT")
        .part_of("set", [bound])
        .await
}

const NO_GATEWAY: &str = "the gateway is not running, so agent jobs cannot fire; they run at the next tick once it is \
                          up. Start it with `hermes gateway start` (or `hermes gateway install` for a service).";

/// `_gateway_unavailable(home)`: why a job with an agent cannot run now.
async fn no_gateway(near: &Live<'_>, home: &Value) -> Done<Option<String>> {
    let url = variable(near, "HERMES_TUI_GATEWAY_URL").await?;
    if url.is_some_and(|url| !python::strip(&url).is_empty()) {
        return Ok(None);
    }
    let found = near
        .other("hermes_cli.gateway_runtime:discover_gateway_endpoint")
        .part_of_named("", [home], json!({"timeout": 5.0}))
        .await?;
    let state: String = found.field("state").await?;
    Ok(match state.as_str() {
        "ready" => None,
        "absent" => Some(NO_GATEWAY.to_owned()),
        _ => {
            let why: Value = found.field("reason_code").await?;
            let why = if python::is_true(&why) {
                format!(" ({})", python::str_of(&why))
            } else {
                String::new()
            };
            Some(format!(
                "the gateway is {state}{why}, so agent jobs cannot fire; they run at the next tick once it is ready. \
                 Check it with `hermes gateway status`."
            ))
        }
    })
}

/// `_note_fire_refused(job_ids, detail)`.
async fn note_refused(near: &Live<'_>, ids: &[String], detail: &str) -> Done<()> {
    let store = Store::open(near).await?;
    let change = async {
        let mut jobs = store.load().await?;
        let now = clock::now(near).await?.iso();
        for job in &mut jobs {
            let is_refused = get(job, "id")
                .as_str()
                .is_some_and(|id| ids.iter().any(|refused| refused == id));
            if !is_refused {
                continue;
            }
            let detail = python::first_letters(detail, 500);
            job.insert(
                "last_fire_error".to_owned(),
                json!({"at": now, "detail": detail}),
            );
            job.shift_remove("pending_slot");
            if !get(job, "run_claim").is_null() {
                job.insert("run_claim".to_owned(), Value::Null);
            }
        }
        store.save(&jobs, &[], false).await
    };
    store.locked(change).await.map(drop)
}

/// `refuse_agent_jobs_without_gateway(due_jobs)`: the jobs that can run without a gateway.
async fn without_gateway(near: &Live<'_>, jobs: Vec<Job>) -> Done<Vec<Job>> {
    let has_agent = |job: &Job| !python::is_true(get(job, "no_agent"));
    let ids: Vec<String> = jobs
        .iter()
        .filter(|job| has_agent(job))
        .map(|job| python::str_of(get(job, "id")))
        .collect();
    if ids.is_empty() {
        return Ok(jobs);
    }
    let AnyPath(home) = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
    let path = ferrmes_base::files::resolve(&home);
    let shown = path.to_string_lossy().into_owned();
    let home = json!(HermesPath { path });
    let find = "cron.scheduler_gateway_gate:_gateway_unavailable";
    let Some(why) = ask::<Option<String>>(near, find, json!([home])).await? else {
        return Ok(jobs);
    };
    note_refused(near, &ids, &format!("Skipped: {why}")).await?;
    let text = format!(
        "Cron tick for {shown} skipped {} agent job(s) ({}): {why}",
        ids.len(),
        ids.join(", ")
    );
    log_to(near, "cron.scheduler_gateway_gate", "warning", &text).await?;
    Ok(jobs.into_iter().filter(|job| !has_agent(job)).collect())
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

pub static RULES: &[Rule] = &[
    flow!(
        "cron.scheduler_bookkeeping:fail_empty_response",
        |call, final_response: Value| async {
            fail_empty(&Live::argument(call, "d"), &final_response).await
        }
    ),
    flow!(
        "cron.scheduler_bookkeeping:finish_interrupted_run",
        |call, execution_id: Value, delivery_error: Value| async {
            let job = Live::argument(call, "job");
            interrupted(&near!(call), &job, &execution_id, &delivery_error).await
        }
    ),
    flow!(
        "cron.scheduler_bookkeeping:finish_completed_run",
        |call, fire_owner: Option<String>, execution_id: Value, recovered: Truth| async {
            let given = ["adapters", "loop"].map(|name| Live::optional(call, name));
            let ways = Ways {
                adapters: given[0].as_ref(),
                on: given[1].as_ref(),
            };
            let delivery = Live::argument(call, "d");
            let owner = fire_owner.as_deref();
            completed(&delivery, owner, &execution_id, recovered.0, ways).await
        }
    ),
    flow!(
        "cron.fire_claim_loss:record_discarded_result",
        |call, execution_id: String| async {
            discarded(&near!(call), &Live::argument(call, "job"), &execution_id).await
        }
    ),
    flow!(
        "cron.execution_identity:enter_cron_execution",
        |call, job: Plain, execution_id: Value, record: Plain| async {
            let job = job.0.as_object().cloned().unwrap_or_default();
            enter(&near!(call), &job, &execution_id, &record.0).await
        }
    ),
    flow!(
        "cron.execution_identity:exit_cron_execution",
        |call| async {
            let Some(token) = Live::optional(call, "token") else {
                return Ok(());
            };
            let now = token.other("cron.execution_identity:_CURRENT");
            now.call::<Value>("reset", [token]).await.map(drop)
        }
    ),
    flow!(
        "cron.scheduler_gateway_gate:_gateway_unavailable",
        |call| async {
            let home = json!(Live::argument(call, "home"));
            no_gateway(&near!(call), &home).await
        }
    ),
    flow!(
        "cron.scheduler_gateway_gate:refuse_agent_jobs_without_gateway",
        |call, due_jobs: Vec<Plain>| async {
            let jobs = without_gateway(&near!(call), to_jobs(Some(due_jobs))).await?;
            let jobs = jobs.into_iter().map(|job| Plain(Value::Object(job)));
            Done::Ok(jobs.collect::<Vec<_>>())
        }
    ),
];
