//! One request to the worker of the package tool.
//!
//! The worker (`pm/worker.py`) reads one request as a line of JSON. While it works, it can call a function of its
//! caller, for example to show how far a download is. The last line that it writes is the result.

use std::{path::Path, process::Stdio, time::Duration};

use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::{interval, timeout},
};
use uuid::Uuid;

use crate::{
    Step,
    installed::may_install,
    near::{install_error, install_error_of, repo_root, text},
    packages::{package, walk},
    python, receipt,
    rules::{
        HermesError,
        live::Live,
        values::{HermesPath, Plain, PlainRef, Tuple},
    },
    runtime,
};

/// How long the worker has for its end.
const END: Duration = Duration::from_secs(5);

/// What the worker must do.
pub(crate) enum Task<'a> {
    /// Brings one package.
    Ensure(&'a str),
    /// Brings the Python packages of Hermes.
    SyncVenv,
}

/// The functions of the caller.
#[derive(Default)]
pub(crate) struct Caller<'a> {
    pub(crate) progress: Option<Live<'a>>,
    pub(crate) download_progress: Option<Live<'a>>,
    /// An event that stops the work.
    pub(crate) pause: Option<Live<'a>>,
}

impl Caller<'_> {
    fn names(&self) -> Vec<&'static str> {
        let progress = self.progress.as_ref().map(|_| "progress");
        let download = self.download_progress.as_ref().map(|_| "download_progress");
        progress.into_iter().chain(download).collect()
    }

    pub(crate) async fn is_paused(&self) -> Step<bool> {
        match &self.pause {
            Some(pause) => pause.call("is_set", ()).await,
            None => Ok(false),
        }
    }

    /// Calls the function that the worker asks for.
    async fn call(&self, name: &str, args: &[Value]) -> Step<()> {
        match (name, args) {
            ("progress", args) => {
                let args: Vec<_> = args.iter().map(PlainRef).collect();
                call(self.progress.as_ref(), name, args).await
            }
            ("download_progress", [done, total, Value::Object(ranges)]) => {
                // JSON has no tuples, and the caller gets a pair as one.
                let pairs = |rows: &Value| -> Vec<Tuple<Vec<Plain>>> {
                    let list = |list: &Value| list.as_array().cloned().unwrap_or_default();
                    let pair = |pair| list(&pair).into_iter().map(Plain).collect();
                    let rows = list(rows).into_iter();
                    rows.map(|row| Tuple { items: pair(row) }).collect()
                };
                let ranges: serde_json::Map<String, Value> = ranges
                    .iter()
                    .map(|(name, rows)| Ok((name.clone(), serde_json::to_value(pairs(rows))?)))
                    .collect::<serde_json::Result<_>>()
                    .map_err(|error| worker_error(&error.to_string()))?;
                let args = (PlainRef(done), PlainRef(total), ranges);
                call(self.download_progress.as_ref(), name, args).await
            }
            _ => Err(worker_error("worker made a wrong call")),
        }
    }
}

async fn call(function: Option<&Live<'_>>, name: &str, args: impl serde::Serialize) -> Step<()> {
    let function = function.ok_or_else(|| HermesError::new("builtins:KeyError", name))?;
    function.make("", args).await.map(drop)
}

fn worker_error(cause: &str) -> HermesError {
    install_error("pm", cause, "")
}

/// Sends a request to a new worker and gives its result.
pub(crate) async fn request(
    near: &Live<'_>,
    task: Task<'_>,
    arguments: Value,
    caller: &Caller<'_>,
    project: Option<&Path>,
) -> Step<Value> {
    let repo = repo_root(near).await?;
    let lockfile: HermesPath = near.function("pm.paths:lockfile_path", ()).await?;
    let (operation, name) = match task {
        Task::Ensure(name) => ("ensure", name),
        Task::SyncVenv => ("sync_venv", "venv"),
    };
    let packages = walk(&[name])?;
    let packages: Vec<_> = packages
        .iter()
        .filter_map(|package| package.definition(&repo))
        .collect();
    let id = Uuid::new_v4().simple().to_string();
    let update_id = receipt::update_id(near).await?;
    let project = project.map(std::path::absolute).transpose();
    let project = project.map_err(|error| HermesError::os(&error))?;
    let message = json!({
        "id": id,
        "operation": operation,
        "arguments": arguments,
        "update_id": update_id,
        "callbacks": caller.names(),
        "packages": packages,
        "context": {"repo": text(&project.unwrap_or_else(|| repo.clone())), "lockfile": text(&lockfile.path)},
    });
    let mut worker = start(near, &repo.join("pm/worker.py"), &task, &arguments).await?;
    let answer = match worker.talk(&id, &message, caller).await {
        Ok(answer) => worker.end().await.map(|()| answer),
        Err(error) => Err(error),
    };
    let answer = match answer {
        Ok(answer) => answer,
        Err(error) => {
            worker.stop().await;
            return Err(error);
        }
    };
    let (mut answer, error_of_caller) = answer;
    if let Some(Value::Object(receipt)) = answer.get_mut("receipt").map(Value::take) {
        receipt::accept(near, receipt, update_id).await?;
    }
    if let Some(error) = error_of_caller {
        return Err(error);
    }
    match answer.get("error") {
        Some(error) => Err(error_of(error)),
        None => Ok(answer["result"].take()),
    }
}

/// The error of the worker, with the class that it has there.
fn error_of(error: &Value) -> HermesError {
    let word = |name: &str| error[name].as_str().unwrap_or_default();
    let (class, message) = (word("type"), word("message"));
    if error.get("package").is_some() {
        let class = match class {
            "ResolutionConflict" => "pm.environment:ResolutionConflict",
            _ => "pm.package:InstallError",
        };
        return install_error_of(class, word("package"), word("cause"), word("remedy"));
    }
    let class = match class {
        "DownloadPaused" => "pm.downloader:DownloadPaused",
        "SelectionChanged" => "pm.publication:SelectionChanged",
        "ValueError" => "builtins:ValueError",
        "TypeError" => "builtins:TypeError",
        "KeyError" => "builtins:KeyError",
        "OSError" => "builtins:OSError",
        "FileExistsError" => "builtins:FileExistsError",
        "FileNotFoundError" => "builtins:FileNotFoundError",
        "PermissionError" => "builtins:PermissionError",
        _ => "builtins:RuntimeError",
    };
    HermesError::new(class, message)
}

/// Starts the worker. When nobody asked for this work and lazy installs are off, the worker may only look.
async fn start(near: &Live<'_>, script: &Path, task: &Task<'_>, arguments: &Value) -> Step<Worker> {
    let mut variables = runtime::environment(near).await?;
    let is_true = |name: &str| arguments.get(name).is_some_and(python::is_true);
    let is_state = match task {
        Task::Ensure(name) => package(name)?.is_state,
        Task::SyncVenv => true,
    };
    let is_asked = is_true("explicit") || is_true("repair");
    let may_make = !is_state || is_asked || may_install(near).await?;
    let command = runtime::command(near, script, Vec::new(), may_make, None).await;
    let command = match command {
        Err(error) if !may_make && error.is("pm.package:InstallError") => {
            return Err(refuse(near, error, arguments).await?);
        }
        command => command?,
    };
    if !may_make {
        variables.insert("HERMES_DISABLE_LAZY_INSTALLS".into(), "1".into());
    }
    let [program, args @ ..] = command.as_slice() else {
        return Err(worker_error("worker has no command"));
    };
    let mut child = Command::new(program)
        .args(args)
        .env_clear()
        .envs(runtime::pairs(&variables))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| HermesError::os(&error).with("filename", program.as_str()))?;
    let input = child.stdin.take();
    let output = child.stdout.take();
    let output = output.ok_or_else(|| worker_error("worker has no output"))?;
    let output = BufReader::new(output).lines();
    Ok(Worker {
        child,
        input,
        output,
    })
}

/// Writes down that a worker is missing which nobody may make now, and gives the error for the caller.
async fn refuse(near: &Live<'_>, cold: HermesError, arguments: &Value) -> Step<HermesError> {
    let extras = arguments["extras"].as_array();
    let error = match extras.filter(|extras| !extras.is_empty()) {
        None => cold,
        Some(extras) => {
            let word = |name| cold.field(name).as_str().unwrap_or_default().to_owned();
            let hint = |extra| format!("`hermes pm install --extra {}`", python::str_of(extra));
            let hints: Vec<_> = extras.iter().map(hint).collect();
            let wanted = python::repr(&arguments["extras"]);
            let cause = format!("{} while enabling {wanted}", word("cause"));
            install_error(
                &word("package"),
                &cause,
                &format!("run {}", hints.join(", ")),
            )
        }
    };
    let token = receipt::begin(near, "sync").await?;
    let text = error.text();
    receipt::record_refusal(near, "lazy-install", &text).await?;
    let detail = format!("InstallError: {text}");
    receipt::record_step(near, "dependency-sync", false, &detail).await?;
    receipt::finalize(near, "failed", 1, token).await?;
    Ok(error)
}

struct Worker {
    child: Child,
    /// `None` after the end of the requests, and when the worker is gone.
    input: Option<ChildStdin>,
    output: Lines<BufReader<ChildStdout>>,
}

impl Worker {
    /// Sends the request, and does what the worker asks for until it has a result. An error of the caller does not
    /// end the talk, because the worker must clean up first.
    async fn talk(
        &mut self,
        id: &str,
        message: &Value,
        caller: &Caller<'_>,
    ) -> Step<(Value, Option<HermesError>)> {
        let mut error_of_caller = None;
        let mut is_cancelled = false;
        let mut look = interval(Duration::from_millis(50));
        self.send(id, message.clone(), caller).await?;
        loop {
            let line = tokio::select! {
                line = self.output.next_line() => line,
                _ = look.tick(), if caller.pause.is_some() && !is_cancelled => {
                    if caller.is_paused().await? {
                        is_cancelled = true;
                        self.send(id, json!({"type": "cancel"}), caller).await?;
                    }
                    continue;
                }
            };
            let Ok(Some(line)) = line else {
                let cause = "worker exited without a result";
                return Err(install_error(
                    "pm",
                    cause,
                    "check the worker diagnostics on stderr",
                ));
            };
            let answer = crate::near::json(&line)?;
            if answer["id"] != id {
                return Err(worker_error("worker returned a different request id"));
            }
            if answer["type"] == "result" {
                return Ok((answer, error_of_caller));
            }
            let name = answer["callback"].as_str().unwrap_or_default();
            let args = answer["args"].as_array().map_or(&[][..], Vec::as_slice);
            let mut done =
                json!({"type": "callback_result", "call": answer["call"], "result": null});
            if let Err(error) = caller.call(name, args).await {
                done["error"] = format!("{}: {}", error.class_name(), error.text()).into();
                if let Some(fields) = done.as_object_mut() {
                    fields.shift_remove("result");
                }
                error_of_caller.get_or_insert(error);
            }
            self.send(id, done, caller).await?;
        }
    }

    async fn send(&mut self, id: &str, mut message: Value, caller: &Caller<'_>) -> Step<()> {
        let Some(input) = &mut self.input else {
            return Ok(());
        };
        message["id"] = id.into();
        message["cancel"] = caller.is_paused().await?.into();
        let line = format!("{message}\n");
        if input.write_all(line.as_bytes()).await.is_err() {
            // The worker is gone. The end of its output says the same, and that is the error for the caller.
            self.input = None;
        }
        Ok(())
    }

    /// Tells the worker that nothing more comes, and waits for its end.
    async fn end(&mut self) -> Step<()> {
        self.input = None;
        match timeout(END, self.child.wait()).await {
            Ok(Ok(status)) if status.success() => Ok(()),
            Ok(Ok(_)) => Err(worker_error("worker exited unsuccessfully")),
            Ok(Err(error)) => Err(HermesError::os(&error)),
            Err(_) => Err(HermesError::new(
                "subprocess:TimeoutExpired",
                json!("the worker of the package tool"),
            )
            .with("timeout", END.as_secs())),
        }
    }

    async fn stop(&mut self) {
        let process = self.child.id().and_then(|id| i32::try_from(id).ok());
        if let Some(process) = process.and_then(Pid::from_raw) {
            kill_process(process, Signal::TERM).ok();
        }
        if timeout(END, self.child.wait()).await.is_err() {
            // The worker ignores the friendly signal. `kill` fails only when it is gone.
            self.child.kill().await.ok();
        }
    }
}
