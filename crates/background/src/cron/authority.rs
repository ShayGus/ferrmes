//! The papers of the runs that the gateway admitted: `cron/scheduler_authority.py`.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use ferrmes_access::access::ask::{Done, ask, except, is_a, make, must};
use ferrmes_base::{
    python,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{AnyPath, HermesPath, Plain, PlainRef, Truth, Tuple, dumped},
    },
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::{
    Job, executions,
    files::{os_at, read_text, remove},
    fire::{field, scheduler},
    get, value_error,
};

const UNKNOWN: &str = "cron.scheduler_authority:CronExecutionUnknown";
const REMOTE: &str = "cron.scheduler_authority:run_canonical_job.<locals>.remote";
const RECOVER: &str = "cron.scheduler_authority:reconcile_pending.<locals>.observe";
const LOG: &str = "cron.scheduler_authority";

/// `journal_path(job_id, request_id)`.
pub async fn journal(near: &Live<'_>, job: &Value, request: &Value) -> Done<PathBuf> {
    let AnyPath(home) = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
    let key = python::json_dumps(&json!([job, request])).unwrap_or_default();
    let key: String = Sha256::digest(key.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    Ok(home.join("cron/admissions").join(format!("{key}.json")))
}

/// `replayable_completions(job_id, completions)`: the runs that still have their paper.
pub async fn replayable(near: &Live<'_>, job: &str, completions: &[Value]) -> Done<Vec<Value>> {
    let mut live = Vec::new();
    for run in completions {
        if journal(near, &job.into(), run).await?.exists() {
            live.push(run.clone());
        }
    }
    Ok(live)
}

/// `atomic_json_write(journal, record, mode=0o600, fsync_dir=True)`.
async fn write(near: &Live<'_>, journal: &Path, paper: &Value) -> Done<()> {
    let path = HermesPath {
        path: journal.to_owned(),
    };
    let named = json!({"mode": 0o600, "fsync_dir": true});
    near.other("utils:atomic_json_write")
        .call_named::<Value>("", (path, PlainRef(paper)), named)
        .await
        .map(drop)
}

fn read(journal: &Path) -> Done<Value> {
    let text = os_at(read_text(journal), journal)?;
    serde_json::from_str(&text)
        .map_err(|error| HermesError::new("json.decoder:JSONDecodeError", error.to_string()))
}

/// `_pause_identity(paused)`: the pause that this paper made, to take only this one away again.
fn pause_of(paused: Option<&Value>) -> Value {
    paused.filter(|paused| python::is_true(paused)).map_or_else(
        || true.into(),
        |paused| json!({"paused_at": paused["paused_at"], "reason": paused["paused_reason"]}),
    )
}

async fn pause(near: &Live<'_>, id: &Value, reason: &str) -> Done<Option<Value>> {
    let paused: Option<Plain> = near
        .other("cron.jobs:pause_job")
        .call_named("", [id], json!({"reason": reason}))
        .await?;
    Ok(paused.map(|Plain(paused)| paused))
}

/// `pause_for_unknown(job_id, execution_id, reason)`: nobody knows if the job ran, so it must not run again alone.
async fn pause_unknown(near: &Live<'_>, id: &Value, run: &Value, reason: &str) -> Done<()> {
    let paused = pause(near, id, reason).await?;
    let journal = journal(near, id, run).await?;
    if paused.as_ref().is_some_and(python::is_true) && journal.exists() {
        let mut paper = read(&journal)?;
        paper["pause_recorded"] = pause_of(paused.as_ref());
        write(near, &journal, &paper).await?;
    }
    Ok(())
}

/// `_lift_pause(job_id, pause)`.
async fn lift_pause(near: &Live<'_>, id: &Value, pause: &Value) -> Done<()> {
    if !pause.is_object() {
        return Ok(());
    }
    let job: Option<Plain> = ask(near, "cron.jobs:get_job", json!([id])).await?;
    let Some(Plain(job)) = job else {
        return Ok(());
    };
    let is_ours = job["state"] == "paused"
        && job["paused_at"] == pause["paused_at"]
        && job["paused_reason"] == pause["reason"];
    if !is_ours {
        return Ok(());
    }
    match ask::<Value>(near, "cron.jobs:resume_job", json!([id])).await {
        Err(error) if !error.is("builtins:ValueError") => Err(error),
        _ => Ok(()),
    }
}

/// `f"{error_type_name(exc)}: {exc}"`.
async fn described(near: &Live<'_>, error: &HermesError) -> Done<String> {
    let name: String = ask(near, "storage_user_copy:error_type_name", json!([error])).await?;
    Ok(format!("{name}: {}", error.text()))
}

/// The result of a job that never ran.
fn refused(id: &Value, error: &str) -> Value {
    let id = python::str_of(id);
    json!([
        false,
        format!("# Cron Job: {id} (FAILED)\n\n{error}\n"),
        "",
        error
    ])
}

/// The gateway that has the chat of a job. This program can be this gateway.
enum Gateway<'a> {
    Here { owner: Live<'a>, on: Live<'a> },
    Other(Live<'a>),
}

impl<'a> Gateway<'a> {
    /// The gateway in this program, for the home of the profile.
    async fn here(near: &Live<'a>) -> Done<Option<Self>> {
        let home: AnyPath = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
        let home = HermesPath { path: home.0 };
        let known = make(near, "gateway.session_cron:owner_for_home", json!([home])).await?;
        let Some(known) = known else {
            return Ok(None);
        };
        Ok(Some(Self::Here {
            owner: must(known.item(0).await?)?,
            on: must(known.item(1).await?)?,
        }))
    }

    /// `call(op, data)`.
    async fn ask(&self, what: &str, data: &Value, seconds: Option<u32>) -> Done<Value> {
        let Plain(answer) = match self {
            Self::Here { owner, on } => {
                let work = owner
                    .other("gateway.session_cron:operation")
                    .later("", (owner, what, PlainRef(data)))
                    .await?;
                let start = owner.other("asyncio:run_coroutine_threadsafe");
                let done = must(start.later("", (work, on)).await?)?;
                let named = match seconds {
                    Some(seconds) => json!({"timeout": seconds}),
                    None => json!({}),
                };
                // The status is a member of an enumeration, as nothing wrote this answer as JSON.
                Plain(dumped(done.call_named("result", (), named).await?)?)
            }
            Self::Other(client) => {
                let data = json!(PlainRef(data));
                let named = Value::Object(data.as_object().cloned().unwrap_or_default());
                let name = format!("cron.{what}");
                client.call_named("rpc", [name], named).await?
            }
        };
        Ok(answer)
    }

    const fn is_here(&self) -> bool {
        matches!(self, Self::Here { .. })
    }
}

/// One run that a gateway must take.
struct Order<'a, 'b> {
    near: &'b Live<'a>,
    job: Live<'a>,
    id: Value,
    run: Value,
    journal: PathBuf,
    params: Value,
    cancel: Option<Live<'a>>,
    pregate: Option<Live<'a>>,
    /// The result of a run that is over already.
    booked: Option<Value>,
}

/// What this program knows of the run.
struct Paper {
    content: Value,
    /// A gateway can have the run already.
    is_asked: bool,
}

/// The result of a run, as the caller of `run_job` gets it.
fn result(items: &Value) -> Value {
    json!(Tuple {
        items: items.as_array().cloned().unwrap_or_default(),
    })
}

impl<'a> Order<'a, '_> {
    async fn save(&self, paper: &Paper) -> Done<()> {
        if let Some(folder) = self.journal.parent() {
            os_at(fs::create_dir_all(folder), folder)?;
        }
        write(self.near, &self.journal, &paper.content).await
    }

    /// The checks before a run that need no agent. `Some`: the run is over.
    async fn check_first(&self, paper: &mut Paper) -> Done<Option<Value>> {
        let Some(gate) = &self.pregate else {
            return Ok(None);
        };
        let Tuple {
            items: (early, prepared),
        } = gate.call::<Tuple<(Value, Plain)>>("", ()).await?;
        if early.is_null() {
            paper.content["prepared"] = prepared.0;
            return Ok(None);
        }
        Ok(Some(early))
    }

    const fn can_check(&self, paper: &Paper) -> bool {
        self.pregate.is_some() && !paper.is_asked && self.booked.is_none()
    }

    /// A gateway in another program: this one says with a file that it did the checks, and the gateway says that it
    /// read the file.
    async fn check_for(&self, gateway: &Gateway<'a>, paper: &mut Paper) -> Done<Option<Value>> {
        let marker = self.journal.with_extension("pregate");
        let word: String = make_word(self.near).await?;
        if let Some(folder) = marker.parent() {
            os_at(fs::create_dir_all(folder), folder)?;
        }
        os_at(fs::write(&marker, &word), &marker)?;
        let probe = gateway.ask("recover", &self.params, None).await;
        remove(&marker)?;
        let probe = probe?;
        if probe["status"] == "missing" && probe["consumes_prepared"] == word {
            return self.check_first(paper).await;
        }
        Ok(None)
    }

    /// `observe(call)`: gives the run to the gateway and waits for its result.
    async fn observe(&self, gateway: &Gateway<'a>, paper: &mut Paper) -> Done<Value> {
        let receipt_of = |state: &Value| json!({"session_id": state["session_id"], "admission_id": state["admission_id"]});
        if let Some(booked) = &self.booked {
            let state = gateway.ask("recover", &self.params, None).await?;
            if state["status"] == "missing" {
                let known = &paper.content["refusal"];
                return Ok(if python::is_true(known) {
                    result(known)
                } else {
                    booked.clone()
                });
            }
            return self.poll(gateway, &receipt_of(&state)).await;
        }
        paper.is_asked = true;
        self.save(paper).await?;
        let receipt = match except(gateway.ask("submit", &self.params, None).await)? {
            Ok(receipt) => receipt,
            Err(error) => {
                let is_refusal = gateway.is_here()
                    || is_a(
                        self.near,
                        &error,
                        &["hermes_cli.gateway_client:GatewayRPCError"],
                    )
                    .await?;
                if !is_refusal {
                    return Err(error);
                }
                let state = gateway.ask("recover", &self.params, None).await?;
                match state["status"].as_str() {
                    Some("missing") => {
                        let error = described(self.near, &error).await?;
                        let refusal = refused(&self.id, &error);
                        paper.content["refusal"] = refusal.clone();
                        let Plain(job) = self.job.field("").await?;
                        paper.content["job"] = job;
                        self.save(paper).await?;
                        return Ok(result(&refusal));
                    }
                    Some("queued" | "started" | "terminal") => receipt_of(&state),
                    _ => return Err(error),
                }
            }
        };
        paper.content["receipt"] = receipt.clone();
        self.save(paper).await?;
        self.poll(gateway, &receipt).await
    }

    /// Asks for the state of the run until it is over.
    async fn poll(&self, gateway: &Gateway<'a>, receipt: &Value) -> Done<Value> {
        let (mut wait, mut progress) = (0.1_f64, Value::Null);
        loop {
            if let Some(cancel) = &self.cancel
                && cancel.call::<Truth>("is_set", ()).await?.0
            {
                gateway.ask("cancel", receipt, None).await?;
            }
            let state = gateway.ask("status", receipt, None).await?;
            let now = &state["progress_at"];
            if !now.is_null() && *now != progress {
                progress = now.clone();
                let touch = "cron.executions:touch_execution_progress";
                ask::<Value>(self.near, touch, json!([self.run])).await?;
            }
            if state["status"] == "terminal" {
                if let Some(flags) = state["job_flags"].as_object() {
                    for (name, value) in flags {
                        self.job.put("", name, PlainRef(value)).await?;
                    }
                }
                self.job
                    .put("", "_run_session_id", &receipt["session_id"])
                    .await?;
                return Ok(result(&state["result"]));
            }
            if state["status"] == "unknown" {
                let text = "unknown_execution: cron admission was not replayed";
                return Err(HermesError::new(UNKNOWN, text));
            }
            tokio::time::sleep(Duration::from_secs_f64(wait)).await;
            wait = (wait * 2.0).min(2.0);
        }
    }

    async fn run_here(&self, gateway: &Gateway<'a>, paper: &mut Paper) -> Done<Value> {
        if let Gateway::Here { on, .. } = gateway {
            let now = self.near.other("asyncio:get_running_loop");
            let now = match now.make("", ()).await {
                Err(error) if error.is("builtins:RuntimeError") => None,
                now => now?,
            };
            if let Some(now) = now
                && now.same(on).await?
            {
                let text = "cron synchronous execution must run off the owner event loop";
                return Err(HermesError::new("builtins:RuntimeError", text));
            }
        }
        if self.can_check(paper)
            && let Some(early) = self.check_first(paper).await?
        {
            return Ok(early);
        }
        self.observe(gateway, paper).await
    }

    /// An error after the question: the gateway can have the run, and nobody knows.
    async fn ended(&self, done: Done<Value>, paper: &Paper) -> Done<Value> {
        let error = match except(done)? {
            Ok(result) => return Ok(result),
            Err(error) => error,
        };
        if paper.is_asked {
            let journal = self.journal.display();
            let text = format!(
                "Cron execution unverified; reconcile {journal}: {}",
                error.text()
            );
            return Err(HermesError::new(UNKNOWN, text).because(&error));
        }
        let error = described(self.near, &error).await?;
        Ok(result(&refused(&self.id, &error)))
    }
}

async fn make_word(near: &Live<'_>) -> Done<String> {
    let number = must(make(near, "uuid:uuid4", json!([])).await?)?;
    number.field("hex").await
}

/// `run_canonical_job(job, …)`: the gateway runs a job with an agent as a turn in the chat of the job.
async fn order<'a, 'b>(near: &'b Live<'a>) -> Done<(Order<'a, 'b>, Paper)> {
    let job = near.given("job");
    let id: Value = job.call("__getitem__", ["id"]).await?;
    let mut run: Value = near.given("execution_id").field("").await?;
    if !python::is_true(&run) {
        run = field(&job, "execution_id").await?;
    }
    if !python::is_true(&run) {
        run = make_word(near).await?.into();
        job.put("", "execution_id", &run).await?;
    }
    let Plain(prompt) = near.given("extra_prompt").field("").await?;
    let params = json!({"job_id": id, "request_id": run, "extra_prompt": prompt});
    let journal = journal(near, &id, &run).await?;
    let is_asked = journal.exists();
    let mut content = json!({"params": params, "receipt": null});
    if is_asked {
        content = read(&journal)?;
        if content["params"] != params {
            return Err(HermesError::new(
                UNKNOWN,
                "cron admission identity conflict",
            ));
        }
    }
    let order = Order {
        near,
        id,
        run,
        journal,
        params,
        cancel: near.given_or_none("cancel_event"),
        pregate: near.given_or_none("pregate"),
        booked: match near.given_or_none("booked") {
            Some(booked) => Some(booked.field("").await?),
            None => None,
        },
        job,
    };
    Ok((order, Paper { content, is_asked }))
}

async fn run_canonical(near: &Live<'_>) -> Done<Value> {
    let (order, mut paper) = order(near).await?;
    let done = match Gateway::here(near).await? {
        Some(gateway) => order.run_here(&gateway, &mut paper).await,
        None => return run_elsewhere(near).await,
    };
    order.ended(done, &paper).await
}

/// The same with a gateway in another program. The connection needs an event loop of its own.
async fn run_elsewhere(near: &Live<'_>) -> Done<Value> {
    let known = json!({
        "job": near.given("job"), "extra_prompt": near.given_or_none("extra_prompt"),
        "cancel_event": near.given_or_none("cancel_event"), "execution_id": near.given_or_none("execution_id"),
        "pregate": near.given_or_none("pregate"), "booked": near.given_or_none("booked"),
    });
    let work = must(near.callback(REMOTE, known, &[]).await?)?;
    let work = work.later("", ()).await?;
    near.function("asyncio:run", [work]).await
}

async fn run_remote(near: &Live<'_>) -> Done<Value> {
    let (order, mut paper) = order(near).await?;
    let done = async {
        let scope = near
            .other("hermes_cli.gateway_client:connect_gateway")
            .open("", (), json!({}))
            .await?;
        let work = async {
            let gateway = Gateway::Other(scope.object()?);
            if order.can_check(&paper)
                && let Some(early) = order.check_for(&gateway, &mut paper).await?
            {
                return Ok(early);
            }
            order.observe(&gateway, &mut paper).await
        };
        let done = work.await;
        scope.leave(done).await
    };
    let done = done.await;
    order.ended(done, &paper).await
}

/// `_retire_deleted_job(state, params, journal)`: the job is gone, so its paper goes too.
async fn retire(near: &Live<'_>, state: &Value, params: &Value, journal: &Path) -> Done<bool> {
    let status = state["status"].as_str();
    if !matches!(status, Some("missing" | "terminal")) {
        return Ok(false);
    }
    let job: Option<Plain> = ask(near, "cron.jobs:get_job", json!([params["job_id"]])).await?;
    if job.is_some() {
        return Ok(false);
    }
    if status == Some("terminal") {
        let error = "Cron job removed before its result was recovered";
        near.other("cron.executions:recover_receipted_execution")
            .call_named::<Value>(
                "",
                json!([params["request_id"], params["job_id"]]),
                json!({"success": false, "error": error}),
            )
            .await?;
    }
    remove(journal)?;
    Ok(true)
}

/// The state of a run that this program did not see to its end. `None`: ask later.
async fn state_of(near: &Live<'_>, paper: &Value, may_connect: bool) -> Done<Option<Value>> {
    if let Some(refusal) = paper.get("refusal") {
        let job = &paper["job"];
        return Ok(Some(
            json!({"status": "terminal", "result": refusal, "job": job}),
        ));
    }
    let params = &paper["params"];
    if let Some(gateway) = Gateway::here(near).await? {
        return gateway.ask("recover", params, Some(20)).await.map(Some);
    }
    if !may_connect {
        return Ok(None);
    }
    let known = json!({"params": PlainRef(params)});
    let work = must(near.callback(RECOVER, known, &[]).await?)?;
    let work = work.later("", ()).await?;
    let Plain(state) = near.function("asyncio:run", [work]).await?;
    Ok(Some(state))
}

/// One paper of a run whose end nobody wrote down.
async fn reconcile(near: &Live<'_>, path: &Path, may_connect: bool) -> Done<()> {
    let mut paper = read(path)?;
    let params = paper["params"].clone();
    let [id, run] = ["job_id", "request_id"].map(|name| params[name].clone());
    if path != journal(near, &id, &run).await? {
        return Err(value_error("cron journal identity conflict"));
    }
    let live = "cron.executions:execution_owner_live";
    if ask::<Truth>(near, live, json!([run, id])).await?.0 {
        return Ok(());
    }
    let row: Option<Plain> = ask(near, "cron.executions:get_execution", json!([run])).await?;
    if row.is_some_and(|Plain(row)| row["job_id"] == id && executions::is_finished(&row["status"]))
    {
        return remove(path);
    }
    let Some(mut state) = state_of(near, &paper, may_connect).await? else {
        return Ok(());
    };
    if retire(near, &state, &params, path).await? {
        return Ok(());
    }
    if state["status"] == "missing" {
        let job: Option<Plain> = ask(near, "cron.jobs:get_job", json!([id])).await?;
        let error = "Cron admission missing: the owner never admitted this fire";
        state = json!({
            "status": "terminal", "job": job.map(|Plain(job)| job), "result": refused(&id, error),
        });
    }
    if state["status"] != "terminal" {
        if state["status"] == "unknown" && !python::is_true(&paper["pause_recorded"]) {
            let reason = "Canonical cron unknown; no automatic re-execution";
            let paused = pause(near, &id, reason).await?;
            paper["pause_recorded"] = pause_of(paused.as_ref());
            write(near, path, &paper).await?;
        }
        return Ok(());
    }
    if finish(near, &id, &run, &state).await? {
        lift_pause(near, &id, &paper["pause_recorded"]).await?;
    }
    Ok(())
}

/// Sends the message of a run that is over, and writes its end down.
async fn finish(near: &Live<'_>, id: &Value, run: &Value, state: &Value) -> Done<bool> {
    let [is_good, output, answer, error] = [0, 1, 2, 3].map(|index| state["result"][index].clone());
    let mut job: Job = state["job"].as_object().cloned().unwrap_or_default();
    if let Some(flags) = state["job_flags"].as_object() {
        job.extend(flags.clone());
    }
    job.insert("execution_id".to_owned(), run.clone());
    job.insert("_run_session_id".to_owned(), state["session_id"].clone());
    if get(&job, "id").is_null() {
        job.insert("id".to_owned(), id.clone());
    }
    let dictionary = near.other("builtins:dict");
    let held = dictionary
        .part_of("", [Plain(Value::Object(job.clone()))])
        .await?;
    let marked: Tuple<[Value; 3]> = scheduler(near, "_apply_agent_failure_marker")
        .call("", (&held, is_good, error, &answer))
        .await?;
    let [is_good, error, is_declared] = marked.items;
    let delivery = scheduler(near, "_RunDelivery")
        .part_of_named(
            "",
            (&held, is_good, error),
            json!({"agent_declared": is_declared}),
        )
        .await?;
    job.insert("fire_claim".to_owned(), Value::Null);
    let unclaimed = dictionary.part_of("", [Plain(Value::Object(job))]).await?;
    let fence = scheduler(near, "_FireOwnership")
        .part_of("", [unclaimed])
        .await?;
    let send = async {
        let named =
            json!({"adapters": null, "loop": null, "verbose": false, "execution_token": null});
        scheduler(near, "_save_compose_deliver")
            .call_named::<Value>("", (&delivery, fence, &answer, output), named)
            .await?;
        near.other("cron.scheduler_bookkeeping:fail_empty_response")
            .call::<Value>("", (&delivery, &answer))
            .await
    };
    scheduler(near, "_fire_secret_scope")
        .within("", (), send)
        .await?;
    let Truth(is_done) = near
        .other("cron.scheduler_bookkeeping:finish_completed_run")
        .call_named(
            "",
            (&delivery, Value::Null, run),
            json!({"recovered": true}),
        )
        .await?;
    Ok(is_done)
}

/// `reconcile_pending(allow_connect=…)`.
async fn reconcile_all(near: &Live<'_>, may_connect: bool) -> Done<()> {
    let AnyPath(home) = ask(near, "hermes_constants:get_hermes_home", json!([])).await?;
    let folder = home.join("cron/admissions");
    let mut journals: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|end| end == "json"))
        .collect();
    journals.sort_unstable();
    for journal in journals {
        if let Err(error) = except(reconcile(near, &journal, may_connect).await)? {
            let journal = journal.display();
            let text = format!("Cron receipt recovery deferred: {journal}: {error}");
            let log = must(make(near, "logging:getLogger", json!([LOG])).await?)?;
            log.call::<Value>("warning", [text]).await?;
        }
    }
    Ok(())
}

fn has_agent(job: &Value) -> bool {
    !python::is_true(&job["no_agent"])
}

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

pub static RULES: &[Rule] = &[
    plain!(
        "cron.scheduler_authority:job_executes_in_gateway",
        &[],
        |call, job: Plain| has_agent(&job.0)
    ),
    plain!(
        "cron.scheduler_authority:external_worker_is_restart_safe",
        &[],
        |call, job: Plain, dispatch_mode: String| dispatch_mode == "scoped" && !has_agent(&job.0)
    ),
    plain!(
        "cron.scheduler_authority:external_worker_work_label",
        &[],
        |call, job: Plain| {
            if has_agent(&job.0) {
                "gateway (a restart ends this fire)"
            } else {
                "worker"
            }
        }
    ),
    flow!(
        "cron.scheduler_authority:pause_for_unknown",
        |call, job_id: Value, execution_id: Value, reason: String| async {
            pause_unknown(&near!(call), &job_id, &execution_id, &reason).await
        }
    ),
    flow!("cron.scheduler_authority:run_canonical_job", |call| async {
        run_canonical(&near!(call)).await
    }),
    flow!(REMOTE, |call| async { run_remote(&near!(call)).await }),
    flow!(
        "cron.scheduler_authority:reconcile_pending",
        |call, allow_connect: Truth| async { reconcile_all(&near!(call), allow_connect.0).await }
    ),
    flow!(RECOVER, |call, params: Plain| async {
        let near = near!(call);
        let scope = near
            .other("hermes_cli.gateway_client:connect_gateway")
            .open("", (), json!({}))
            .await?;
        let work = async {
            let client = Gateway::Other(scope.object()?);
            client.ask("recover", &params.0, None).await
        };
        let done = work.await;
        scope.leave(done).await.map(Plain)
    }),
];
