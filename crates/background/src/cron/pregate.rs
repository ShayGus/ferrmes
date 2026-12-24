//! What happens before the agent of a timed job: the watched page and the script say whether the agent runs. A job
//! without an agent has only its script.
//!
//! `cron/scheduler_pregate.py`, `run_job` of `cron/scheduler.py` and a part of `cron/scheduler_prompt.py`.

use ferrmes_access::access::ask::{Done, ask, except, must};
use ferrmes_base::{
    python,
    rules::{
        Rule,
        live::Live,
        macros::{flow, for_python, inner, plain},
        values::{Plain, Tuple},
    },
};
use ferrmes_delivery::delivery::python_text::lines;
use serde_json::{Value, json};

use super::{
    Job, authority, clock, executions,
    files::read_text,
    fire::{fields_of, scheduler},
    get, log_to, monitor, record,
};

const LOG: &str = "cron.scheduler";
const SILENT: &str = "[SILENT]";
const NO_SCRIPT: &str = "cron.jobs_invariants:NO_AGENT_WITHOUT_SCRIPT_ERROR";
const EMPTY: &str = "cron.jobs:EMPTY_PAYLOAD_ERROR";
const GATE: &str = "cron.scheduler_pregate:pregate_and_submit.<locals>.<lambda>";

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

/// The result of a job: `(success, output, final_response, error)`.
#[derive(Clone)]
pub struct Ran {
    is_good: bool,
    output: String,
    answer: String,
    error: Option<String>,
}

impl Ran {
    /// The job is over, and nobody gets a message.
    fn silent(output: impl Into<String>) -> Self {
        Self {
            is_good: true,
            output: output.into(),
            answer: SILENT.to_owned(),
            error: None,
        }
    }

    fn failed(output: String, answer: String, error: &str) -> Self {
        Self {
            is_good: false,
            output,
            answer,
            error: Some(error.to_owned()),
        }
    }

    fn tuple(self) -> Tuple<(bool, String, String, Option<String>)> {
        Tuple {
            items: (self.is_good, self.output, self.answer, self.error),
        }
    }
}

/// `_parse_wake_gate(script_output)`: the last line of a script can say that the agent does not run.
fn wakes(output: &str) -> bool {
    let last = lines(output)
        .into_iter()
        .rfind(|line| !python::strip(line).is_empty());
    let Some(gate) = last.and_then(|line| python::parse(python::strip(line)).ok()) else {
        return true;
    };
    gate.get("wakeAgent") != Some(&false.into())
}

/// `_job_doc_header(job_name, job_id, now_iso, mode)`.
fn header(name: &str, id: &str, now: &str, mode: &str) -> String {
    format!("# Cron Job: {name}\n\n**Job ID:** {id}\n**Run Time:** {now}\n**Mode:** {mode}\n")
}

async fn now(near: &Live<'_>) -> Done<String> {
    let now = clock::now_of(near, "cron.scheduler:_hermes_now").await?;
    Ok(now.clock().format("%Y-%m-%d %H:%M:%S").to_string())
}

/// `_block_and_pause_job(job_id, job_name, reason)`: this job can never run.
async fn block(near: &Live<'_>, id: &str, name: &str, reason: &str) -> Done<Ran> {
    log_to(near, LOG, "error", &format!("Job '{id}': {reason}")).await?;
    let why = format!("Auto-paused by scheduler: {reason}");
    if except(ask::<Value>(near, "cron.jobs:pause_job", json!([id, why])).await)?.is_err() {
        let text = format!("Job '{id}': failed to auto-pause unrunnable job");
        log_to(near, LOG, "exception", &text).await?;
    }
    let now = now(near).await?;
    let output = format!(
        "# Cron Job: {name}\n\n**Job ID:** {id}\n**Run Time:** {now}\n**Status:** blocked (unrunnable job) — \
         auto-paused\n\n{reason}\n"
    );
    let answer = format!("⚠ Cron job '{name}' was auto-paused\n\n{reason}");
    Ok(Ran::failed(output, answer, reason))
}

/// `_resolve_job_workdir(job, job_id)`.
async fn folder_of(near: &Live<'_>, job: &Job, id: &str) -> Done<Value> {
    let folder = python::strip(get(job, "workdir").as_str().unwrap_or_default());
    if folder.is_empty() {
        return Ok(Value::Null);
    }
    if std::path::Path::new(folder).is_dir() {
        return Ok(folder.into());
    }
    let folder = python::quoted(folder);
    let text =
        format!("Job '{id}': configured workdir {folder} no longer exists — running without it");
    log_to(near, LOG, "warning", &text).await?;
    Ok(Value::Null)
}

/// `note_cron_skipped(job)`.
async fn note_skipped(near: &Live<'_>, job: &Live<'_>) -> Done<()> {
    scheduler(near, "note_cron_skipped")
        .call::<Value>("", [job])
        .await
        .map(drop)
}

/// A job, with its names in the texts.
struct Run<'a, 'b> {
    near: &'b Live<'a>,
    job: &'b Live<'a>,
    fields: Job,
    id: String,
    name: String,
    cancel: Option<Live<'a>>,
}

impl<'a, 'b> Run<'a, 'b> {
    async fn new(near: &'b Live<'a>, job: &'b Live<'a>, cancel: Option<Live<'a>>) -> Done<Self> {
        let fields = fields_of(job).await?;
        let id = python::str_of(get(&fields, "id"));
        let name = ["name", "prompt", "id"]
            .iter()
            .map(|name| get(&fields, name))
            .find(|value| python::is_true(value))
            .map_or_else(|| "cron job".to_owned(), python::str_of);
        Ok(Self {
            near,
            job,
            fields,
            id,
            name,
            cancel,
        })
    }

    async fn info(&self, text: &str) -> Done<()> {
        log_to(self.near, LOG, "info", text).await
    }

    async fn run_script(&self, path: &Value) -> Done<(bool, String)> {
        let folder = folder_of(self.near, &self.fields, &self.id).await?;
        let named = json!({"workdir": folder, "cancel_event": self.cancel});
        let Tuple { items } = scheduler(self.near, "_run_job_script_with_claim_heartbeat")
            .call_named("", (self.job, path), named)
            .await?;
        Ok(items)
    }

    /// `_run_no_agent_job(…)`.
    async fn run_alone(&self) -> Done<Ran> {
        let (near, id, name) = (self.near, &self.id, &self.name);
        scheduler(near, "prepare_no_agent_delivery")
            .call::<Value>("", (self.job, id))
            .await?;
        let path = get(&self.fields, "script");
        if !python::is_true(path) || python::strip(&python::str_of(path)).is_empty() {
            let reason: String = near.other(NO_SCRIPT).field("").await?;
            return block(near, id, name, &reason).await;
        }
        let (is_good, output) = match except(self.run_script(path).await)? {
            Ok(ran) => ran,
            Err(error) => {
                let text = format!("Job '{id}': script execution raised unexpectedly");
                log_to(near, LOG, "exception", &text).await?;
                let text = format!("Script execution failed: {}", error.text());
                (false, text)
            }
        };
        let now = now(near).await?;
        let header = header(name, id, &now, "no_agent (script)");
        if !is_good {
            let answer =
                format!("⚠ Cron watchdog '{name}' script failed\n\n{output}\n\nTime: {now}");
            let text = format!("{header}**Status:** script failed\n\n{output}\n");
            return Ok(Ran::failed(text, answer, &output));
        }
        if !wakes(&output) {
            let text = format!("Job '{id}' (no_agent): wakeAgent=false gate — silent run");
            self.info(&text).await?;
            let text = format!("{header}**Status:** silent (wakeAgent=false)\n");
            return Ok(Ran::silent(text));
        }
        if python::strip(&output).is_empty() {
            let text = format!("Job '{id}' (no_agent): empty stdout — silent run");
            self.info(&text).await?;
            let text = format!("{header}**Status:** silent (empty output)\n");
            return Ok(Ran::silent(text));
        }
        Ok(Ran {
            is_good,
            output: format!("{header}\n---\n\n{output}\n"),
            answer: output,
            error: None,
        })
    }

    /// `_apply_monitor_gate(…)`: the end of the job, or what the agent gets, and the new state of the page.
    async fn look(&self, is_written_now: bool) -> Done<Look> {
        if !monitor::has(&self.fields) {
            return Ok(Look::default());
        }
        let (near, id, name) = (self.near, &self.id, &self.name);
        let look = monitor::check(near, &self.fields, is_written_now).await?;
        let now = now(near).await?;
        let header = header(name, id, &now, "monitor");
        let end = if !look.is_good {
            let error = look.error.unwrap_or_default();
            let text = format!("Job '{id}': monitor source failed: {error}");
            log_to(near, LOG, "error", &text).await?;
            let answer = format!("⚠ Cron monitor '{name}' source failed\n\n{error}\n\nTime: {now}");
            let text = format!("{header}**Status:** monitor source failed\n\n{error}\n");
            Some(Ran::failed(text, answer, &error))
        } else if look.is_changed {
            None
        } else {
            let text = format!("Job '{id}': monitor output unchanged — suppressing agent run");
            self.info(&text).await?;
            let text = format!("{header}**Status:** no_change (agent run suppressed)\n");
            Some(Ran::silent(text))
        };
        Ok(Look {
            end,
            text: look.text,
            staged: look.staged,
        })
    }

    /// `run_pre_agent_gates(…)` of the program that starts the run. The agent has not run yet, so the new state of
    /// the page is written down by the gateway that gets this.
    async fn check(&self) -> Done<Checked> {
        let (near, id, name) = (self.near, &self.id, &self.name);
        let require = "hermes_cli.config:require_parseable_user_config";
        if let Err(error) = except(ask::<Value>(near, require, json!([])).await)? {
            if !error.is("hermes_cli.config:InvalidUserConfigError") {
                return Err(error);
            }
            let error = error.text();
            let text = format!("Job '{id}': refusing to run — {error}");
            log_to(near, LOG, "error", &text).await?;
            let output = format!("# Cron Job: {name}\n\nError: {error}\n");
            return Ok(Checked::Over(Ran::failed(output, String::new(), &error)));
        }
        if record::is_payload_empty(&self.fields) {
            let reason: String = near.other(EMPTY).field("").await?;
            return block(near, id, name, &reason).await.map(Checked::Over);
        }
        let look = self.look(false).await?;
        if let Some(end) = look.end {
            return Ok(Checked::Over(end));
        }
        let path = get(&self.fields, "script");
        let mut ran = None;
        if python::is_true(path) {
            let (is_good, output) = self.run_script(path).await?;
            if is_good && let Some(end) = self.after_script(&output, look.staged.as_ref()).await? {
                return Ok(Checked::Over(end));
            }
            ran = Some(json!([is_good, output]));
        }
        let kept = json!({
            "monitor_context": look.text, "monitor_state": look.staged, "claim_by": self.claim(),
            "gate_inputs": inputs(&self.fields), "prerun_script": ran,
        });
        Ok(Checked::Ready(kept))
    }

    fn claim(&self) -> &Value {
        &get(&self.fields, "fire_claim")["by"]
    }

    /// A script that ran well can say that the agent does not run.
    async fn after_script(&self, output: &str, staged: Option<&Value>) -> Done<Option<Ran>> {
        let wakes = wakes(output);
        if wakes && !output.is_empty() {
            return Ok(None);
        }
        let (near, id, name) = (self.near, &self.id, &self.name);
        if let Some(staged) = staged {
            monitor::commit(near, id, staged, self.claim()).await?;
        }
        if wakes {
            let text = format!("Job '{name}': script produced no output, skipping AI call.");
            self.info(&text).await?;
            note_skipped(near, self.job).await?;
            return Ok(Some(Ran::silent("")));
        }
        let text = format!("Job '{name}' (ID: {id}): wakeAgent=false, skipping agent run");
        self.info(&text).await?;
        note_skipped(near, self.job).await?;
        let now = now(near).await?;
        Ok(Some(Ran::silent(format!(
            "# Cron Job: {name}\n\n**Job ID:** {id}\n**Run Time:** {now}\n\nScript gate returned `wakeAgent=false` — \
             agent skipped.\n"
        ))))
    }
}

/// What a look at the page of a job says.
#[derive(Default)]
struct Look {
    end: Option<Ran>,
    text: Option<String>,
    staged: Option<Value>,
}

/// What the checks before the agent say.
enum Checked {
    /// The job is over without an agent.
    Over(Ran),
    /// The gateway gets this for the agent.
    Ready(Value),
}

/// `_gate_inputs(job)`: a job that changed since the checks needs them again.
fn inputs(job: &Job) -> Value {
    let fields = |names: &[&str]| -> Job {
        let field = |name: &&str| ((*name).to_owned(), get(job, name).clone());
        names.iter().map(field).collect()
    };
    json!({
        "monitor": fields(&["monitor_script", "monitor_url", "interpreter", "workdir"]),
        "script": fields(&["script", "interpreter", "workdir"]),
    })
}

/// `pregate_and_submit(job, …)`: the gateway runs the agent, and this program does the checks before it.
async fn submit(near: &Live<'_>, job: &Live<'_>, given: Given<'_>) -> Done<Value> {
    let fields = fields_of(job).await?;
    let run = match &given.run {
        run if python::is_true(run) => run.clone(),
        _ => get(&fields, "execution_id").clone(),
    };
    let mut named = json!({
        "extra_prompt": given.prompt, "cancel_event": given.cancel, "execution_id": given.run,
    });
    let has_run = python::is_true(&run);
    let is_admitted = has_run
        && authority::journal(near, get(&fields, "id"), &run)
            .await?
            .exists();
    let row: Option<Plain> = if has_run {
        let find = "cron.scheduler_pregate:get_execution";
        ask(near, find, json!([run])).await?
    } else {
        None
    };
    let has_script = !python::strip(get(&fields, "script").as_str().unwrap_or_default()).is_empty();
    match row {
        Some(Plain(row)) if executions::is_finished(&row["status"]) => {
            let is_good = row["status"] == "completed";
            let answer = if is_good { SILENT } else { "" };
            named["booked"] = json!(Tuple {
                items: (is_good, "", answer, &row["error"]),
            });
        }
        _ if !is_admitted && (monitor::has(&fields) || has_script) => {
            let known = json!({
                "job": job, "extra_prompt": given.prompt, "cancel_event": given.cancel,
            });
            let gate = must(near.callback(GATE, known, &[]).await?)?;
            named["pregate"] = json!(gate);
        }
        _ => {}
    }
    near.other("cron.scheduler_authority:run_canonical_job")
        .call_named("", [job], named)
        .await
}

struct Given<'a> {
    prompt: Value,
    cancel: Option<Live<'a>>,
    run: Value,
}

/// Whether the gateway asks for the agent of this run now, in its own thread.
async fn is_for_agent(near: &Live<'_>, id: &Value, run: &Value) -> Done<bool> {
    let current = near
        .made_by("gateway.session_cron:current_execution", ())
        .await?;
    let Some(current) = current else {
        return Ok(false);
    };
    let [job, execution] = [current.value(2).await?, current.value(3).await?];
    let same: [Value; 2] = [job, execution];
    Ok(same == [id.clone(), run.clone()])
}

/// `run_job(job, …)`.
async fn run_job(near: &Live<'_>, job: &Live<'_>, given: Given<'_>) -> Done<Value> {
    let fields = fields_of(job).await?;
    if is_for_agent(near, get(&fields, "id"), &given.run).await? {
        // The agent runs in Python, and so does all that belongs to it.
        return Err(for_python());
    }
    if !python::is_true(get(&fields, "no_agent")) {
        let submit = near.other("cron.scheduler_pregate:pregate_and_submit");
        let named = json!({
            "extra_prompt": given.prompt, "cancel_event": given.cancel, "execution_id": given.run,
        });
        return submit.call_named("", [job], named).await;
    }
    let run = Run::new(near, job, given.cancel).await?;
    run.run_alone().await.map(|ran| json!(ran.tuple()))
}

/// `owner_prepared(…)`: what the program that started this run checked already.
async fn prepared(near: &Live<'_>, run: &Value, job: &Job, prompt: &Value) -> Done<Option<Value>> {
    let id = get(job, "id");
    let journal = authority::journal(near, id, run).await?;
    let Some(paper) = read_text(&journal)
        .ok()
        .and_then(|text| python::parse(&text).ok())
    else {
        return Ok(None);
    };
    let params = json!({"job_id": id, "request_id": run, "extra_prompt": prompt});
    let kept = &paper["prepared"];
    if paper["params"] != params || !is_valid(kept) {
        return Ok(None);
    }
    let (then, now) = (&kept["gate_inputs"], inputs(job));
    let script = if then["script"] == now["script"] {
        kept["prerun_script"].clone()
    } else {
        Value::Null
    };
    Ok(Some(json!({
        "monitor_context": kept["monitor_context"], "monitor_state": kept["monitor_state"],
        "claim_by": kept["claim_by"], "prerun_script": script, "monitor_ok": then["monitor"] == now["monitor"],
    })))
}

/// `_valid_prepared(prepared)`: the file can be from another version.
fn is_valid(kept: &Value) -> bool {
    let is_text = |value: &Value| value.is_null() || value.is_string();
    let (state, script) = (&kept["monitor_state"], &kept["prerun_script"]);
    let is_state = state.is_null()
        || state["hash"].is_string() && state["output"].is_string() && is_text(&state["baseline"]);
    let is_script = script.is_null()
        || script
            .as_array()
            .is_some_and(|script| matches!(script.as_slice(), [Value::Bool(_), Value::String(_)]));
    kept.is_object()
        && is_text(&kept["claim_by"])
        && is_text(&kept["monitor_context"])
        && is_state
        && is_script
}

pub static RULES: &[Rule] = &[
    plain!(
        "cron.scheduler_prompt:_parse_wake_gate",
        &[],
        |call, script_output: Option<String>| wakes(&script_output.unwrap_or_default())
    ),
    plain!(
        "cron.scheduler_prompt:_job_doc_header",
        &[],
        |call, job_name: String, job_id: String, now_iso: String, mode: String| {
            header(&job_name, &job_id, &now_iso, &mode)
        }
    ),
    flow!(
        "cron.scheduler_prompt:_block_and_pause_job",
        |call, job_id: Value, job_name: String, reason: String| async {
            let id = python::str_of(&job_id);
            let ran = block(&near!(call), &id, &job_name, &reason).await?;
            Done::Ok(ran.tuple())
        }
    ),
    flow!(
        "cron.scheduler:_resolve_job_workdir",
        |call, job: Plain, job_id: Value| async {
            let job = job.0.as_object().cloned().unwrap_or_default();
            folder_of(&near!(call), &job, &python::str_of(&job_id)).await
        }
    ),
    flow!("cron.scheduler:_run_no_agent_job", |call| async {
        let (near, job) = (near!(call), Live::argument(call, "job"));
        let cancel = Live::optional(call, "cancel_event");
        let ran = Run::new(&near, &job, cancel).await?.run_alone().await?;
        Done::Ok(ran.tuple())
    }),
    flow!(
        "cron.scheduler:run_job",
        |call, extra_prompt: Value, execution_id: Value| async {
            let given = Given {
                prompt: extra_prompt,
                cancel: Live::optional(call, "cancel_event"),
                run: execution_id,
            };
            run_job(&near!(call), &Live::argument(call, "job"), given).await
        }
    ),
    flow!(
        "cron.scheduler_pregate:pregate_and_submit",
        |call, extra_prompt: Value, execution_id: Value| async {
            let given = Given {
                prompt: extra_prompt,
                cancel: Live::optional(call, "cancel_event"),
                run: execution_id,
            };
            submit(&near!(call), &Live::argument(call, "job"), given).await
        }
    ),
    inner!(GATE, |call| async {
        let gate = near!(call).other("cron.scheduler_pregate:_firer_gates");
        let args = ["job", "extra_prompt", "cancel_event"].map(|name| Live::optional(call, name));
        gate.call::<Value>("", args).await
    }),
    flow!("cron.scheduler_pregate:_firer_gates", |call| async {
        let (near, job) = (near!(call), Live::argument(call, "job"));
        let cancel = Live::optional(call, "cancel_event");
        let run = Run::new(&near, &job, cancel).await?;
        let items = match run.check().await? {
            Checked::Over(ran) => (Some(ran.tuple()), None),
            Checked::Ready(kept) => (None, Some(Plain(kept))),
        };
        Done::Ok(Tuple { items })
    }),
    flow!(
        "cron.scheduler_pregate:owner_prepared",
        |call, job: Plain, extra_prompt: Value| async {
            let Some(execution) = Live::optional(call, "owner_execution") else {
                return Done::Ok(None);
            };
            let run: Value = execution.value(3).await?;
            let job = job.0.as_object().cloned().unwrap_or_default();
            let prepared = prepared(&near!(call), &run, &job, &extra_prompt).await?;
            Ok(prepared.map(Plain))
        }
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_line_of_a_script_can_stop_the_agent() {
        assert!(wakes(""));
        assert!(wakes("all is well"));
        assert!(wakes("{\"wakeAgent\": true}"));
        assert!(wakes("{\"wakeAgent\": 0}"));
        assert!(wakes("{\"wakeAgent\": false}\nmore"));
        assert!(!wakes("text\n{\"wakeAgent\": false}\n\n"));
    }

    #[test]
    fn a_paper_of_another_version_does_not_count() {
        let kept = json!({"monitor_context": null, "prerun_script": [true, "text"]});
        assert!(is_valid(&kept));
        assert!(!is_valid(&json!({"prerun_script": [1, "text"]})));
        assert!(!is_valid(&json!({"monitor_state": {"hash": "a"}})));
        assert!(!is_valid(&json!("text")));
    }
}
