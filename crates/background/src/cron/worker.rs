//! A timed job in a program of its own: it goes on when the gateway of a systemd service starts again.
//!
//! `cron/scheduler.py` (`_launch_external_cron_worker` and what waits for it), `scheduler_adoption.py`,
//! `scheduler_diagnostics.py`, `scheduler_worker_env.py`, `scheduler_worker_failure.py` and
//! `scheduler_detached_worker.py`.

use std::{
    fs::{self, OpenOptions, Permissions},
    io::Write,
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
    time::Duration,
};

use ferrmes_access::access::ask::{Done, ask, except, make};
use ferrmes_base::{
    files, python,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, HermesPath, Plain, Truth},
    },
};
use serde_json::{Value, json};

use super::{
    Job, executions,
    files::{make_folder, os_at, read_text, remove},
    fire::{Ways, fields_of, scheduler},
    get, log_to, quiet, running,
};

const LOG: &str = "cron.scheduler";
const NEVER: &str = "cron.scheduler_adoption:WorkerNeverAdoptedError";
const AFTER: &str = "cron.scheduler:_ExternalWorkerPostHandoffError";
const RUNTIME: &str = "builtins:RuntimeError";

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

/// `external_worker_exited_reason(returncode)`.
fn ended(code: &Value) -> String {
    let code = python::str_of(code);
    format!(
        "Restart-safe cron worker exited with status {code} after adopting this execution, without writing a durable \
         terminal state; whether side effects ran is unknown."
    )
}

/// `external_worker_stderr_tail(path)`: the last words of the program.
async fn last_words(near: &Live<'_>, path: &Path) -> Done<String> {
    const MOST: usize = 1500;
    let Ok(text) = fs::read(path) else {
        return Ok(String::new());
    };
    let text = String::from_utf8_lossy(&text);
    let text = python::strip(text.strip_prefix('\u{feff}').unwrap_or(&text));
    if text.is_empty() {
        return Ok(String::new());
    }
    let count = text.chars().count();
    let mut tail: String = text.chars().skip(count.saturating_sub(MOST)).collect();
    if count > MOST {
        tail.insert(0, '…');
    }
    let named = json!({"force": true, "redact_url_credentials": true});
    let tail: String = near
        .other("cron.scheduler_diagnostics:redact_sensitive_text")
        .call_named("", [tail], named)
        .await?;
    Ok(format!("; worker stderr: {tail}"))
}

/// The files that this program and the other one use.
struct Files {
    order: PathBuf,
    answer: PathBuf,
    errors: PathBuf,
}

/// The program of a job.
struct Worker<'a> {
    near: Live<'a>,
    process: Live<'a>,
    run: String,
    errors: Option<PathBuf>,
}

impl Worker<'_> {
    async fn record(&self) -> Done<Option<Value>> {
        let find = scheduler(&self.near, "get_execution");
        let record: Option<Plain> = find.call("", [&self.run]).await?;
        Ok(record.map(|Plain(record)| record))
    }

    /// `process.poll()`.
    async fn code(&self) -> Done<Value> {
        self.process.call("poll", ()).await
    }

    /// `_wait_for_external_cron_worker_body(…)`: waits until the program ended, or until it wrote the end of the job.
    async fn wait(&self) -> Done<bool> {
        loop {
            let named = json!({"timeout": 1.0});
            let code = match except(self.process.call_named("wait", (), named).await)? {
                Ok(code) => code,
                Err(error) if error.is("subprocess:TimeoutExpired") => {
                    let is_over = |record: Value| executions::is_over(&record["status"]);
                    if !self.record().await?.is_some_and(is_over) {
                        continue;
                    }
                    let code = self.code().await?;
                    if code.is_null() {
                        reap(&self.near, &self.process).await?;
                        return Ok(true);
                    }
                    code
                }
                Err(error) => return Err(error),
            };
            return self.settle(&code).await;
        }
    }

    async fn settle(&self, code: &Value) -> Done<bool> {
        let is_done = |record: &Option<Value>| {
            let status = record.as_ref().map(|record| &record["status"]);
            status.is_some_and(executions::is_finished)
        };
        let record = self.record().await?;
        if is_done(&record) {
            return Ok(true);
        }
        let words = match &self.errors {
            Some(path) => last_words(&self.near, path).await?,
            None => String::new(),
        };
        if let Some(record) = &record {
            check_adopted(record, code, &words)?;
        }
        let reason = ended(code);
        let end = scheduler(&self.near, "terminalize_dead_owner");
        let named = json!({"reason": reason});
        let Truth(is_ended) = end.call_named("", [&self.run], named).await?;
        if !is_ended {
            let recover = scheduler(&self.near, "recover_interrupted_executions");
            recover.call::<Value>("", ()).await?;
            if is_done(&self.record().await?) {
                return Ok(true);
            }
        }
        Err(HermesError::new(RUNTIME, format!("{reason}{words}")))
    }

    /// `_wait_for_external_cron_worker(…)`: an error of the wait is not an error of the start.
    async fn wait_to_end(&self, job: Option<&str>, old: &[PathBuf]) -> Done<bool> {
        let done = match self.wait().await {
            Err(error) if !error.is_cancel() && !error.is(NEVER) => {
                Err(HermesError::new(AFTER, error.text()).because(&error))
            }
            done => done,
        };
        if let Some(job) = job {
            running::forget_worker(&self.near, job, true).await?;
        }
        for path in old {
            quiet(remove(path))?;
        }
        done
    }
}

/// `raise_if_never_adopted(record, returncode, stderr_tail)`.
fn check_adopted(record: &Value, code: &Value, words: &str) -> Done<()> {
    if record["status"] == "claimed" && python::is_true(&record["handoff_pending"]) {
        let code = python::str_of(code);
        let text = format!(
            "cron external worker exited before ownership acknowledgement (exit {code}){words}"
        );
        return Err(HermesError::new(NEVER, text));
    }
    Ok(())
}

/// `reap_terminal_worker_in_background(process)`.
async fn reap(near: &Live<'_>, process: &Live<'_>) -> Done<()> {
    let pid = match except(process.field::<Value>("pid").await)? {
        Ok(pid) => python::str_of(&pid),
        Err(_) => "?".to_owned(),
    };
    let named = json!({
        "target": process.part("wait").await?, "name": format!("cron-worker-reap-{pid}"), "daemon": true,
    });
    let thread = near
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    thread.call::<Value>("start", ()).await.map(drop)
}

/// `pin_hermes_tree_on_pythonpath(env, root)`: the other program must have the code of this Hermes.
async fn with_own_code(near: &Live<'_>, environment: &Live<'_>, root: &str) -> Done<()> {
    let installed = async {
        let paths: Dict = ask(near, "sysconfig:get_paths", json!([])).await?;
        Ok(paths.0.get("purelib").map(python::str_of))
    };
    if let Ok(Some(installed)) = except(installed.await)?
        && files::resolve(Path::new(&installed)) == files::resolve(Path::new(root))
    {
        return Ok(());
    }
    let mut paths = vec![root.to_owned()];
    let packages = async {
        let repo = HermesPath {
            path: Path::new(root).to_owned(),
        };
        let find = "pm.environments:committed_venv";
        let Some(place) = make(near, find, json!([repo])).await? else {
            return Ok(None);
        };
        let find = "pm.environments:site_packages";
        let HermesPath { path } = ask(near, find, json!([place])).await?;
        Ok(path.is_dir().then(|| path.to_string_lossy().into_owned()))
    };
    match except(packages.await)? {
        Ok(folder) => paths.extend(folder),
        Err(error) => {
            let error = error.text();
            let text = format!(
                "cron worker: could not read the committed dependency environment: {error}"
            );
            log_to(near, "cron.scheduler_worker_env", "warning", &text).await?;
        }
    }
    let known: String = environment.call("get", ["PYTHONPATH", ""]).await?;
    for path in known.split(':').filter(|path| !path.is_empty()) {
        if !paths.iter().any(|known| known == path) {
            paths.push(path.to_owned());
        }
    }
    environment.put("", "PYTHONPATH", paths.join(":")).await
}

/// The environment of the other program: the logins of its profile, and nothing of this gateway.
async fn environment<'a>(
    near: &Live<'a>,
    home: &Path,
    serves_many: bool,
    root: &str,
) -> Done<Live<'a>> {
    let home = home.to_string_lossy();
    let named = json!({
        "scrub_secrets": serves_many, "inherit_profile_home": true, "extra": Plain(json!({"HERMES_HOME": home})),
    });
    let build = async {
        let all = near
            .other("terminal_backends.local:build_subprocess_env")
            .part_of_named("", (), named)
            .await?;
        near.other("terminal_backends.local:strip_launch_profile_env")
            .part_of("", [all])
            .await
    };
    let environment = scheduler(near, "_fire_secret_scope")
        .within("", (), build)
        .await?;
    let environment = near
        .other("gateway.systemd_scope:systemd_user_bus_env")
        .part_of("", [environment])
        .await?;
    for name in [
        "HERMES_INTERACTIVE",
        "HERMES_GATEWAY_SESSION",
        "HERMES_EXEC_ASK",
    ] {
        environment
            .call::<Value>("pop", (name, Value::Null))
            .await?;
    }
    with_own_code(near, &environment, root).await?;
    let marker: String = near
        .other("cron.worker_bootstrap:WORKER_MARKER")
        .field("")
        .await?;
    environment.put("", marker, "1").await?;
    Ok(environment)
}

/// Writes the job into a file that only this user can read.
fn write_order(path: &Path, order: &Value) -> Done<()> {
    let write = || {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?;
        let text = python::json_dumps(order)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()
    };
    let is_new = !path.exists();
    let written = os_at(write(), path);
    if written.is_err() && is_new {
        quiet(remove(path))?;
    }
    written
}

/// Starts the program. Its errors go into a file.
async fn start<'a>(
    near: &Live<'a>,
    command: &Live<'a>,
    folder: &str,
    environment: &Live<'a>,
    errors: &Path,
) -> Done<Live<'a>> {
    let flags = async |names: &[&str]| {
        let mut flags = 0;
        for name in names {
            flags |= near.other(name).field::<i64>("").await?;
        }
        Done::Ok(flags)
    };
    let flags = flags(&["os:O_WRONLY", "os:O_CREAT", "os:O_TRUNC"]).await?;
    let errors = HermesPath {
        path: errors.to_owned(),
    };
    let file: i64 = near
        .other("os:open")
        .call("", (errors, flags, 0o600))
        .await?;
    let named = json!({
        "cwd": folder, "env": environment, "stdin": -3, "stdout": -3, "stderr": file, "start_new_session": true,
        "creationflags": 0,
    });
    let process = near
        .other("subprocess:Popen")
        .part_of_named("", [command], named)
        .await;
    ask::<Value>(near, "os:close", json!([file])).await?;
    process
}

/// `_launch_external_cron_worker(job)`. `false`: the job must run in this program.
async fn launch(near: &Live<'_>, job: &Live<'_>) -> Done<bool> {
    let fields = fields_of(job).await?;
    let [run, id] = ["execution_id", "id"].map(|name| python::str_of(get(&fields, name)));
    let HermesPath { path: home } = running::home(near).await?;
    let folder = home.join("cron/external-workers");
    let place = |end: &str| folder.join(format!("{run}.{end}"));
    let files = Files {
        order: place("json"),
        answer: place("ready"),
        errors: place("stderr"),
    };
    let python: String = near.other("sys:executable").field("").await?;
    let command = json!([
        python,
        "-m",
        "cron.scheduler",
        "--external-worker-file",
        files.order.to_string_lossy(),
        "--ack-file",
        files.answer.to_string_lossy()
    ]);
    let is_multiplex = "agent.secret_scope:is_multiplex_active";
    let serves_many = ask::<Truth>(near, is_multiplex, json!([])).await?.0
        || ask::<Truth>(
            near,
            "cron.scheduler_provider:routed_profile_fire",
            json!([]),
        )
        .await?
        .0;
    let settings = scheduler(near, "load_config_readonly").call::<Plain>("", ());
    let must_be_safe = match except(settings.await)? {
        Ok(Plain(settings)) => python::is_true(&settings["cron"]["require_restart_safe_scope"]),
        Err(_) => false,
    };
    let named = json!({
        "unit_suffix": format!("cron-{id}-exec-{run}"), "require_restart_safe_scope": must_be_safe,
    });
    let dispatch = near
        .other("gateway.systemd_scope:restart_safe_gateway_child_argv")
        .part_of_named("", [command], named)
        .await?;
    let mode: String = dispatch.field("mode").await?;
    if mode == "in_process" {
        return Ok(false);
    }
    let hand_off = scheduler(near, "mark_execution_handoff_pending");
    if hand_off.call::<Option<Plain>>("", [&run]).await?.is_none() {
        let text = "cron execution claim changed before external worker handoff";
        return Err(HermesError::new(RUNTIME, text));
    }
    make_folder(&folder)?;
    drop(fs::set_permissions(&folder, Permissions::from_mode(0o700)));
    let home = files::resolve(&home);
    let order = json!({
        "job": fields, "profile_home": home.to_string_lossy(), "multiplex_active": serves_many,
    });
    write_order(&files.order, &order)?;
    let root: String = scheduler(near, "project_root_str").call("", ()).await?;
    let environment = environment(near, &home, serves_many, &root).await?;
    let argv = dispatch.part("argv").await?;
    let process = match start(near, &argv, &root, &environment, &files.errors).await {
        Ok(process) => process,
        Err(error) => {
            remove(&files.order)?;
            remove(&files.errors)?;
            return Err(error);
        }
    };
    let is_scoped = mode == "scoped";
    let is_safe = is_scoped && python::is_true(get(&fields, "no_agent"));
    scheduler(near, "_note_restart_safe_waiter")
        .call_named::<Value>("", [&id], json!({"restart_safe": is_safe}))
        .await?;
    let worker = Worker {
        near: near.other("cron.scheduler:logger"),
        process,
        run,
        errors: Some(files.errors.clone()),
    };
    let started = Started {
        id,
        mode,
        fields,
        environment,
    };
    adopted(&worker, &files, started).await
}

/// What the start of a program knows of its job.
struct Started<'a> {
    id: String,
    mode: String,
    fields: Job,
    environment: Live<'a>,
}

/// Waits until the program says that it has the job, and then until the end of the job.
async fn adopted(worker: &Worker<'_>, files: &Files, started: Started<'_>) -> Done<bool> {
    let (near, id, run) = (&worker.near, started.id.as_str(), &worker.run);
    let grace: f64 = scheduler(near, "HANDOFF_ADOPTION_GRACE_SECONDS")
        .field("")
        .await?;
    let clock = near.other("time:monotonic");
    let end = clock.call::<f64>("", ()).await? + grace;
    let old = [files.order.clone(), files.errors.clone()];
    while clock.call::<f64>("", ()).await? < end {
        if files.answer.exists() {
            let answer = read_text(&files.answer)
                .ok()
                .and_then(|text| python::parse(&text).ok());
            remove(&files.answer)?;
            let trouble = match &answer {
                None => Some((
                    "exception",
                    format!(
                        "Cron external worker {run} published an unreadable acknowledgement; treating handoff as \
                         ownership-uncertain"
                    ),
                )),
                Some(answer) if answer["execution_id"] != run.as_str() => Some((
                    "error",
                    format!(
                        "Cron external worker acknowledgement mismatch for {run}; treating handoff as \
                         ownership-uncertain"
                    ),
                )),
                Some(answer) => {
                    note_start(worker, &started, answer).await?;
                    None
                }
            };
            if let Some((level, text)) = trouble {
                log_to(near, LOG, level, &text).await?;
            }
            return worker.wait_to_end(Some(id), &old).await;
        }
        let code = worker.code().await?;
        if !code.is_null() && !files.answer.exists() {
            return Err(never_began(worker, files, &started, &code).await?);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let text = format!(
        "Cron external worker for job '{id}' did not acknowledge within {grace:.0}s; leaving the durable execution \
         claim untouched"
    );
    log_to(near, LOG, "warning", &text).await?;
    let [order, errors] = old;
    let old = [order, files.answer.clone(), errors];
    worker.wait_to_end(Some(id), &old).await
}

async fn note_start(worker: &Worker<'_>, started: &Started<'_>, answer: &Value) -> Done<()> {
    let near = &worker.near;
    let (id, mode, run) = (&started.id, &started.mode, &worker.run);
    let has_agent = !python::is_true(get(&started.fields, "no_agent"));
    let place = if has_agent {
        "gateway (a restart ends this fire)"
    } else {
        "worker"
    };
    let pid = python::str_of(&answer["pid"]);
    let text = format!(
        "Cron job '{id}' handed to external worker pid={pid} execution={run} dispatch={mode} work={place}"
    );
    log_to(near, LOG, "info", &text).await?;
    let pid = match &answer["pid"] {
        pid if python::is_true(pid) => pid.clone(),
        _ => worker.process.field("pid").await?,
    };
    let named = json!({"scope_isolated": mode == "scoped", "executes_in_worker": !has_agent});
    scheduler(near, "_record_external_cron_worker")
        .call_named::<Value>("", (id, pid), named)
        .await
        .map(drop)
}

/// The program ended before it had the job. The text says why, when Hermes knows it.
async fn never_began(
    worker: &Worker<'_>,
    files: &Files,
    started: &Started<'_>,
    code: &Value,
) -> Done<HermesError> {
    let near = &worker.near;
    running::forget_worker(near, &started.id, false).await?;
    remove(&files.order)?;
    let words = last_words(near, &files.errors).await?;
    remove(&files.errors)?;
    if started.mode == "scoped" {
        let is_bus_gone = near
            .other("gateway.systemd_scope:scoped_spawn_lost_user_bus")
            .call::<Truth>("", [&started.environment])
            .await?
            .0;
        if is_bus_gone {
            let user: i64 = ask(near, "os:getuid", json!([])).await?;
            let text = format!(
                "restart-safe systemd scope could not be created: the user D-Bus session at /run/user/{user}/bus \
                 disappeared after the gateway started. On a system-level service install, run `sudo loginctl \
                 enable-linger <gateway-user>`; the next fire dispatches without scope isolation."
            );
            return Ok(HermesError::new(RUNTIME, text));
        }
    }
    let code = python::str_of(code);
    let text = format!(
        "cron external worker exited before ownership acknowledgement (exit {code}){words}"
    );
    Ok(HermesError::new(RUNTIME, text))
}

/// `record_unknown_worker_outcome(job, …)`: nobody knows how the job ended. The chat gets a message.
async fn record_unknown(
    near: &Live<'_>,
    job: &Live<'_>,
    error: Value,
    ways: Ways<'_, '_>,
) -> Done<bool> {
    let fields = fields_of(job).await?;
    let run = python::str_of(get(&fields, "execution_id"));
    let record: Option<Plain> = scheduler(near, "get_execution").call("", [run]).await?;
    let Some(Plain(record)) = record.filter(|Plain(record)| record["status"] == "unknown") else {
        return Ok(false);
    };
    let owner = &get(&fields, "fire_claim")["by"];
    if !python::is_true(owner) {
        return Ok(false);
    }
    let (owner, id) = (python::str_of(owner), get(&fields, "id"));
    let fence = scheduler(near, "fire_claim_fence");
    let scope = fence
        .open("", [id], json!({"expected_owner": owner}))
        .await?;
    let work = async {
        if !scope.object()?.is_true().await? {
            return Ok(());
        }
        let error = if python::is_true(&error) {
            error
        } else {
            record["error"].clone()
        };
        let shown = (python::str_of(id), python::str_of(&error));
        let text = format!("Job '{}': {}", shown.0, shown.1);
        log_to(near, LOG, "error", &text).await?;
        let secrets = scheduler(near, "_install_fire_secret_scope")
            .part_of("", ())
            .await?;
        let sent = scheduler(near, "_deliver_crash_failure")
            .part_of_named("", (job, &error), ways.named())
            .await;
        let sent = match sent {
            Ok(sent) => sent.value::<Value>(0).await,
            Err(error) => Err(error),
        };
        scheduler(near, "_reset_fire_secret_scope")
            .call::<Value>("", [secrets])
            .await?;
        let is_retry = "cron.unreachable_retry:is_retry_run";
        let mut named = json!({
            "delivery_error": sent.as_ref().ok(), "expected_fire_owner": owner,
        });
        if near.other(is_retry).call::<Truth>("", [job]).await?.0 {
            named["ladder_rung"] = true.into();
        }
        scheduler(near, "mark_job_run")
            .call_named::<Value>("", (id, false, error), named)
            .await?;
        sent.map(drop)
    };
    let done = work.await;
    scope.leave(done).await?;
    Ok(true)
}

pub static RULES: &[Rule] = &[
    plain!(
        "cron.scheduler_worker_failure:external_worker_exited_reason",
        &[],
        |call, returncode: Value| ended(&returncode)
    ),
    flow!(
        "cron.scheduler_worker_failure:record_unknown_worker_outcome",
        |call, error: Value| async {
            let near = near!(call);
            let (adapters, on) = (
                Live::optional(call, "adapters"),
                Live::optional(call, "loop"),
            );
            let ways = Ways {
                adapters: adapters.as_ref(),
                on: on.as_ref(),
            };
            record_unknown(&near, &Live::argument(call, "job"), error, ways).await
        }
    ),
    flow!(
        "cron.scheduler_diagnostics:external_worker_stderr_tail",
        |call, path: HermesPath| async { last_words(&near!(call), &path.path).await }
    ),
    flow!(
        "cron.scheduler_adoption:raise_if_never_adopted",
        |_call, record: Plain, returncode: Value, stderr_tail: String| async {
            check_adopted(&record.0, &returncode, &stderr_tail)
        }
    ),
    flow!(
        "cron.scheduler_detached_worker:reap_terminal_worker_in_background",
        |call| async { reap(&near!(call), &Live::argument(call, "process")).await }
    ),
    flow!(
        "cron.scheduler_worker_env:pin_hermes_tree_on_pythonpath",
        |call, repo_root: HermesPath| async {
            let environment = Live::argument(call, "worker_env");
            let root = repo_root.path.to_string_lossy();
            with_own_code(&near!(call), &environment, &root).await?;
            Done::Ok(environment)
        }
    ),
    flow!(
        "cron.scheduler:_wait_for_external_cron_worker",
        |call,
         execution_id: String,
         job_id: Option<String>,
         handoff_files: Vec<HermesPath>,
         stderr_path: Option<HermesPath>| async {
            let worker = Worker {
                near: near!(call),
                process: Live::argument(call, "process"),
                run: execution_id,
                errors: stderr_path.map(|path| path.path),
            };
            let old: Vec<_> = handoff_files.into_iter().map(|path| path.path).collect();
            worker.wait_to_end(job_id.as_deref(), &old).await
        }
    ),
    flow!(
        "cron.scheduler:_launch_external_cron_worker",
        |call| async { launch(&near!(call), &Live::argument(call, "job")).await }
    ),
];
