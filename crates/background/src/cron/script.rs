//! The script of a timed job: finds it, runs it with a limit, and ends it with all its programs.
//!
//! `cron/scheduler_script.py`. Only the way of Linux and macOS is here, as in the other parts.

use std::path::Path;

use ferrmes_access::access::ask::{Done, ask, except, is_a, make, must};
use ferrmes_base::{
    files, python,
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Plain, Truth, Tuple},
    },
};
use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{clock, files::make_folder, fire::scheduler, get, log_to, quiet, running};

const LOG: &str = "cron.scheduler";
const BEATS: &str =
    "cron.scheduler_script:_run_job_script_with_claim_heartbeat.<locals>._heartbeat_loop";
const NO_BEATS: &str =
    "cron.scheduler_script:_run_job_script_with_claim_heartbeat.<locals>.<lambda>";
const EXPIRED: &str = "subprocess:TimeoutExpired";
const GONE: &[&str] = &["builtins:OSError"];
/// Runs a script as `__main__` in the environment of Hermes. This is Python code of Hermes, for its Python.
const BOOTSTRAP: &str = "cron.scheduler_script:_POSIX_SCRIPT_BOOTSTRAP";

macro_rules! near {
    ($call:expr) => {
        Live::name($call, "cron.scheduler:logger")
    };
}

/// How a setting becomes a number.
#[derive(Clone, Copy)]
enum Number {
    /// `_positive_int`: seconds of at least 1.
    Whole,
    Any,
}

impl Number {
    /// `Err`: it is no number. `Ok(None)`: it is too small.
    fn read(self, value: &Value) -> Done<Option<f64>> {
        let number = python::number(value)
            .ok_or_else(|| super::value_error("could not convert to float"))?;
        match self {
            Self::Any => Ok(Some(number)),
            Self::Whole if number.is_finite() => Ok(Some(number.trunc()).filter(|n| *n > 0.0)),
            Self::Whole => Err(super::value_error("cannot convert float to integer")),
        }
    }
}

/// `_timeout_from_env_or_config(…)`: the variable, then the setting.
async fn limit(
    near: &Live<'_>,
    variable: &str,
    setting: &str,
    number: Number,
    label: &str,
) -> Done<Option<f64>> {
    let setting_of_variable = clock::setting(near, variable, "").await?;
    let given = python::strip(&setting_of_variable);
    if !given.is_empty() {
        match number.read(&given.into()) {
            Ok(Some(number)) => return Ok(Some(number)),
            Ok(None) => {}
            Err(_) => {
                let given = python::quoted(given);
                let text = format!("Invalid {variable}={given}; using config/default");
                log_to(near, LOG, "warning", &text).await?;
            }
        }
    }
    let load = scheduler(near, "load_config").call::<Option<Plain>>("", ());
    let known = async {
        let settings = load.await?.map_or(Value::Null, |Plain(settings)| settings);
        match &settings["cron"][setting] {
            Value::Null => Ok(None),
            value => number.read(value),
        }
    };
    match except(known.await)? {
        Ok(known) => Ok(known),
        Err(error) => {
            let text = format!("Failed to load {label} from config: {}", error.text());
            log_to(near, LOG, "debug", &text).await?;
            Ok(None)
        }
    }
}

/// `_get_script_timeout()`.
async fn script_limit(near: &Live<'_>) -> Done<Value> {
    let Plain(own) = scheduler(near, "_SCRIPT_TIMEOUT").field("").await?;
    let Plain(default) = scheduler(near, "_DEFAULT_SCRIPT_TIMEOUT").field("").await?;
    if own != default {
        match Number::Whole.read(&own) {
            Ok(Some(own)) => return Ok(whole(own)),
            Ok(None) => {}
            Err(_) => {
                let own = python::repr(&own);
                let text =
                    format!("Invalid patched _SCRIPT_TIMEOUT={own}; using env/config/default");
                log_to(near, LOG, "warning", &text).await?;
            }
        }
    }
    let known = limit(
        near,
        "HERMES_CRON_SCRIPT_TIMEOUT",
        "script_timeout_seconds",
        Number::Whole,
        "cron script timeout",
    );
    Ok(known.await?.map_or(default, whole))
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "`trunc` was done before, and no limit is so long"
)]
fn whole(number: f64) -> Value {
    (number as i64).into()
}

/// `_get_media_send_timeout()`.
async fn media_limit(near: &Live<'_>) -> Done<Value> {
    let known = limit(
        near,
        "HERMES_CRON_MEDIA_SEND_TIMEOUT",
        "media_send_timeout_seconds",
        Number::Whole,
        "cron media-send timeout",
    );
    if let Some(known) = known.await? {
        return Ok(whole(known));
    }
    let default = near.other("cron.scheduler_script:_DEFAULT_MEDIA_SEND_TIMEOUT");
    default.field("").await
}

/// `_media_scaled_timeout(base, media_files)`: big files get more time.
pub async fn scaled_limit(near: &Live<'_>, base: &Value, paths: Vec<Value>) -> Done<Value> {
    let count = "gateway.platforms.helpers:media_upload_seconds";
    let seconds: Value = ask(near, count, json!([paths])).await?;
    let scale = "gateway.platforms.helpers:scaled_upload_deadline";
    ask(near, scale, json!([base, seconds])).await
}

/// What a file of a job is: the program that can run it, or a text that says why not.
type Found<T> = Result<T, String>;

/// `_resolve_script_path(script_path)`: only a file in the folder `scripts` of this profile.
async fn find_script(near: &Live<'_>, given: &str) -> Done<Found<HermesPath>> {
    let HermesPath { path: home } = running::home(near).await?;
    let folder = home.join("scripts");
    make_folder(&folder)?;
    let folder = files::resolve(&folder);
    let shown = python::quoted(given);
    if given.contains('\0') {
        let text = format!("Blocked: script path contains a NUL byte: {shown}");
        return Ok(Err(text));
    }
    let path = match except(expand_user(near, given).await)? {
        Ok(path) => path,
        Err(_) => {
            let text = format!("Blocked: script path is not a valid filesystem path: {shown}");
            return Ok(Err(text));
        }
    };
    // A path that begins with `/` takes the place of the folder.
    let path = files::resolve(&folder.join(path.path));
    let shown_folder = folder.display();
    if !path.starts_with(&folder) {
        return Ok(Err(format!(
            "Blocked: script path resolves outside the scripts directory ({shown_folder}): {shown}"
        )));
    }
    if !path.exists() {
        return Ok(Err(format!(
            "Script not found: {}. Cron scripts are looked up only in this profile's folder \
             ({shown_folder}); if the job was copied from another profile, copy the script there too, or edit the job \
             with `hermes cron edit`.",
            path.display()
        )));
    }
    if !path.is_file() {
        let text = format!("Script path is not a file: {}", path.display());
        return Ok(Err(text));
    }
    Ok(Ok(HermesPath { path }))
}

/// `Path(text).expanduser()`. Python knows the homes of other users.
async fn expand_user(near: &Live<'_>, given: &str) -> Done<HermesPath> {
    if !given.starts_with('~') {
        return Ok(HermesPath {
            path: Path::new(given).to_owned(),
        });
    }
    let path = must(make(near, "pathlib:Path", json!([given])).await?)?;
    path.call("expanduser", ()).await
}

/// Whether it is the name of a Python program, such as `python3.12`.
fn is_python(name: &str) -> bool {
    let name = name.strip_suffix(".exe").unwrap_or(name);
    let Some(version) = name.strip_prefix("python") else {
        return false;
    };
    version.is_empty()
        || version
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|letter| letter.is_ascii_digit()))
}

/// `_resolve_cron_interpreter(interpreter)`.
async fn find_python(near: &Live<'_>, given: &str) -> Done<Found<String>> {
    let given = python::strip(given);
    let shown = python::quoted(given);
    let path = match except(expand_user(near, given).await)? {
        Ok(HermesPath { path }) => path,
        Err(error) => {
            let text = format!(
                "Unable to resolve interpreter path {shown}: {}",
                error.text()
            );
            return Ok(Err(text));
        }
    };
    if !path.is_absolute() {
        return Ok(Err(format!(
            "Interpreter must be an absolute or ~-prefixed path (got {shown}). Bare names like 'python3' are not \
             stable across PATH changes."
        )));
    }
    let kind = match path.metadata() {
        Ok(kind) => kind,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(Err(format!("Interpreter not found: {given}")));
        }
        Err(error) => {
            let error = HermesError::os(&error).with("filename", path.to_string_lossy());
            let error = error.text();
            let text = format!("Unable to resolve interpreter path {shown}: {error}");
            return Ok(Err(text));
        }
    };
    let text = path.display();
    if !kind.is_file() {
        return Ok(Err(format!("Interpreter path is not a file: {text}")));
    }
    if std::os::unix::fs::PermissionsExt::mode(&kind.permissions()) & 0o111 == 0 {
        return Ok(Err(format!("Interpreter is not executable: {text}")));
    }
    let name = |path: &Path| {
        let name = path.file_name().unwrap_or_default();
        name.to_string_lossy().to_lowercase()
    };
    if ![name(&path), name(&files::resolve(&path))]
        .iter()
        .all(|name| is_python(name))
    {
        return Ok(Err(format!(
            "Interpreter must be a Python executable (python, python3, python3.12, ...): {text}"
        )));
    }
    Ok(Ok(text.to_string()))
}

/// `_posix_cron_script_argv(script)`: a script gets the libraries of Hermes.
async fn own_python(near: &Live<'_>, script: &str) -> Done<(Vec<String>, Map<String, Value>)> {
    let root: String = ask(near, "cron.scheduler_script:project_root_str", json!([])).await?;
    let repo = HermesPath {
        path: Path::new(&root).to_owned(),
    };
    let store = make(
        near,
        "hermes_cli._launchers:resolve_store_python",
        json!([repo]),
    )
    .await?;
    if store.is_none() {
        let python: String = near.other("sys:executable").field("").await?;
        return Ok((vec![python, script.to_owned()], Map::new()));
    }
    let HermesPath { path: python } =
        ask(near, "pm.environments:project_python", json!([repo])).await?;
    let python = python.display();
    if !Path::new(&python.to_string()).is_file() {
        return Err(HermesError::new(
            "builtins:RuntimeError",
            format!("dependency environment interpreter is missing: {python}"),
        ));
    }
    let bootstrap: String = near.other(BOOTSTRAP).field("").await?;
    let command = vec![
        python.to_string(),
        "-c".to_owned(),
        bootstrap,
        root,
        script.to_owned(),
    ];
    let more = [("HERMES_DISABLE_LAZY_INSTALLS".to_owned(), "1".into())];
    Ok((command, more.into_iter().collect()))
}

/// `_script_argv(path, interpreter)`.
async fn command_of(
    near: &Live<'_>,
    path: &Path,
    interpreter: &Value,
) -> Done<Found<(Vec<String>, Map<String, Value>)>> {
    let script = path.to_string_lossy().into_owned();
    let end = path.extension().unwrap_or_default().to_string_lossy();
    if ["sh", "bash"].contains(&end.to_lowercase().as_str()) {
        let bash: Option<String> = ask(near, "shutil:which", json!(["bash"])).await?;
        let bash = bash.filter(|bash| !bash.is_empty()).or_else(|| {
            Path::new("/bin/bash")
                .is_file()
                .then(|| "/bin/bash".to_owned())
        });
        let Some(bash) = bash else {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            return Ok(Err(format!(
                "Cannot run .sh/.bash script {}: bash not found on PATH. On Windows, install Git for Windows (which \
                 ships Git Bash) or rewrite the script as Python (.py).",
                python::quoted(&name)
            )));
        };
        return Ok(Ok((vec![bash, script], Map::new())));
    }
    if let Some(interpreter) = interpreter.as_str()
        && !python::strip(interpreter).is_empty()
    {
        let python = find_python(near, interpreter).await?;
        return Ok(python.map(|python| (vec![python, script], Map::new())));
    }
    own_python(near, &script).await.map(Ok)
}

/// Whether the program ended, also when the clock of the call was over before.
async fn waited(done: Done<Value>) -> Done<bool> {
    match except(done)? {
        Err(error) if error.is(EXPIRED) => Ok(false),
        done => done.map(|_| true),
    }
}

async fn wait(process: &Live<'_>, seconds: f64) -> Done<bool> {
    let named = json!({"timeout": seconds});
    waited(process.call_named("wait", (), named).await).await
}

/// `contextlib.suppress(OSError)`.
async fn unless_gone(near: &Live<'_>, done: Done<Value>) -> Done<bool> {
    match except(done)? {
        Ok(_) => Ok(true),
        Err(error) if is_a(near, &error, GONE).await? => Ok(false),
        Err(error) => Err(error),
    }
}

/// `_terminate_process_group(proc)`: asks all programs of the group to end, then ends them.
async fn end_group(near: &Live<'_>, process: &Live<'_>) -> Done<()> {
    let pid: Value = process.field("pid").await?;
    let group = match except(ask::<Value>(near, "os:getpgid", json!([pid])).await)? {
        Ok(group) => group,
        Err(error) if is_a(near, &error, GONE).await? => return Ok(()),
        Err(error) => return Err(error),
    };
    let signal = async |name: &str| {
        let number: Value = match name {
            "" => 0.into(),
            name => near.other(name).field("").await?,
        };
        unless_gone(near, ask(near, "os:killpg", json!([group, number])).await).await
    };
    if !signal("signal:SIGTERM").await? {
        return Ok(());
    }
    wait(process, 1.0).await?;
    if signal("").await? {
        signal("signal:SIGKILL").await?;
    }
    Ok(())
}

async fn has_ended(process: &Live<'_>) -> Done<bool> {
    let code: Value = process.call("poll", ()).await?;
    Ok(!code.is_null())
}

/// `_terminate_cron_script_process(proc)`.
async fn end_process(near: &Live<'_>, process: &Live<'_>) -> Done<()> {
    if has_ended(process).await? {
        return Ok(());
    }
    end_group(near, process).await?;
    if !wait(process, 1.0).await? {
        process.call::<Value>("kill", ()).await?;
        let named = json!({"timeout": 1.0});
        process.call_named::<Value>("wait", (), named).await?;
    }
    Ok(())
}

/// `_terminate_cron_script_tree(proc)`: also the programs that left the group.
async fn end_tree(near: &Live<'_>, process: &Live<'_>) -> Done<()> {
    if has_ended(process).await? {
        return Ok(());
    }
    let pid: Value = match except(process.field("pid").await)? {
        Ok(pid) => pid,
        Err(_) => Value::Null,
    };
    let reason = if pid.as_i64().is_some_and(|pid| pid > 0) {
        let kill = ask::<Truth>(near, "agent.deadline:kill_process_tree", json!([pid]));
        let pid = python::str_of(&pid);
        match except(kill.await)? {
            Ok(Truth(true)) => return Ok(()),
            Ok(_) => format!("Cron script tree-kill reported no signal for pid {pid}"),
            Err(_) => format!("Cron script tree-kill failed for pid {pid}"),
        }
    } else {
        let pid = python::repr(&pid);
        format!("Cron script tree-kill received invalid pid {pid}")
    };
    let text = format!("{reason}; falling back to process-group termination");
    log_to(near, LOG, "warning", &text).await?;
    end_process(near, process).await
}

/// `_drain_script_pipes(proc)`: a program that lives on can hold the pipes open.
async fn drain(near: &Live<'_>, process: &Live<'_>) -> Done<()> {
    let named = json!({"timeout": 5.0});
    if waited(process.call_named("communicate", (), named).await).await? {
        return Ok(());
    }
    unless_gone(near, process.call("kill", ()).await).await?;
    for name in ["stdout", "stderr"] {
        if let Some(pipe) = process.child(name).await? {
            unless_gone(near, pipe.call("close", ()).await).await?;
        }
    }
    wait(process, 5.0).await.map(drop)
}

/// What the script gets.
struct Script<'a> {
    path: String,
    folder: Value,
    interpreter: Value,
    cancel: Option<Live<'a>>,
}

/// `(success, output)`.
type Ran = (bool, String);

/// `_run_job_script(script_path, …)`.
async fn run(near: &Live<'_>, script: &Script<'_>) -> Done<Ran> {
    let refuse = "tools.context:host_feature_refusal";
    let refusal: Option<String> =
        ask(near, refuse, json!(["cron_scripts", "A cron script"])).await?;
    if let Some(refusal) = refusal.filter(|refusal| !refusal.is_empty()) {
        return Ok((false, refusal));
    }
    let path = match find_script(near, &script.path).await? {
        Ok(path) => path,
        Err(text) => return Ok((false, text)),
    };
    let limit: Value = ask(near, "cron.scheduler_script:_get_script_timeout", json!([])).await?;
    match except(run_file(near, script, &path.path, &limit).await)? {
        Err(error) => Ok((false, format!("Script execution failed: {}", error.text()))),
        done => done,
    }
}

async fn run_file(near: &Live<'_>, script: &Script<'_>, path: &Path, limit: &Value) -> Done<Ran> {
    let (command, more) = match command_of(near, path, &script.interpreter).await? {
        Ok(command) => command,
        Err(text) => return Ok((false, text)),
    };
    let build = near.other("terminal_backends.local:build_subprocess_env");
    let environment = build
        .part_of_named("", (), json!({"strip_launch_profile": true}))
        .await?;
    environment
        .call::<Value>("update", [Plain(more.into())])
        .await?;
    let folder = if python::is_true(&script.folder) {
        script.folder.clone()
    } else {
        let folder = path.parent().unwrap_or(path);
        folder.to_string_lossy().into()
    };
    let named = json!({
        "stdout": -1, "stderr": -1, "text": true, "cwd": folder, "env": environment,
        "start_new_session": true, "errors": "replace",
    });
    let process = near
        .other("subprocess:Popen")
        .part_of_named("", [command], named)
        .await?;
    let seconds = python::number(limit).unwrap_or_default();
    let clock = near.other("time:monotonic");
    let end = clock.call::<f64>("", ()).await? + seconds;
    let (output, errors) = loop {
        if let Some(cancel) = &script.cancel
            && cancel.call::<Truth>("is_set", ()).await?.0
        {
            end_tree(near, &process).await?;
            drain(near, &process).await?;
            let why = "cron.cancellation:cancel_reason";
            let why: Value = ask(near, why, json!([cancel])).await?;
            let why = python::str_of(&why);
            return Ok((false, format!("Script cancelled: {why}")));
        }
        let left = end - clock.call::<f64>("", ()).await?;
        if left <= 0.0 {
            end_tree(near, &process).await?;
            drain(near, &process).await?;
            let (limit, path) = (python::str_of(limit), path.display());
            return Ok((false, format!("Script timed out after {limit}s: {path}")));
        }
        let named = json!({"timeout": left.min(0.1)});
        let texts: Done<Tuple<(Option<String>, Option<String>)>> =
            process.call_named("communicate", (), named).await;
        match except(texts)? {
            Ok(Tuple { items }) => break items,
            Err(error) if error.is(EXPIRED) => {}
            Err(error) => return Err(error),
        }
    };
    let code: i64 = process.field("returncode").await?;
    let [output, errors] =
        [output, errors].map(|text| python::strip(&text.unwrap_or_default()).to_owned());
    let hide = async |text: &str| {
        ask::<String>(near, "agent.redact:redact_sensitive_text", json!([text])).await
    };
    let hidden = async { Ok((hide(&output).await?, hide(&errors).await?)) };
    let (output, errors) = match except(hidden.await)? {
        Ok(hidden) => hidden,
        Err(error) => {
            let text = format!(
                "Failed to redact sensitive text from output: {}",
                error.text()
            );
            log_to(near, LOG, "warning", &text).await?;
            let nothing = "[REDACTED - redaction failed]".to_owned();
            (nothing.clone(), nothing)
        }
    };
    if code == 0 {
        return Ok((true, output));
    }
    let mut parts = vec![format!("Script exited with code {code}")];
    for (name, text) in [("stderr", errors), ("stdout", output)] {
        if !text.is_empty() {
            parts.push(format!("{name}:\n{text}"));
        }
    }
    Ok((false, parts.join("\n")))
}

/// `_run_job_script_with_claim_heartbeat(…)`: a job that runs once says all the time that it still runs.
pub async fn run_with_beats(
    near: &Live<'_>,
    job: &Map<String, Value>,
    path: &Value,
    folder: &Value,
    cancel: Option<&Live<'_>>,
) -> Done<Ran> {
    let run = async || {
        let named = json!({"workdir": folder, "cancel_event": cancel, "interpreter": get(job, "interpreter")});
        let Tuple { items } = near
            .other("cron.scheduler_script:_run_job_script")
            .call_named("", [path], named)
            .await?;
        Ok(items)
    };
    let owner = match &get(job, "run_claim")["by"] {
        by if python::is_true(by) => python::str_of(by),
        _ => String::new(),
    };
    if get(job, "schedule")["kind"] != "once" || owner.is_empty() {
        return run().await;
    }
    let id = match get(job, "id") {
        id if python::is_true(id) => python::str_of(id),
        _ => String::new(),
    };
    let stop = must(make(near, "threading:Event", json!([])).await?)?;
    let known = json!({"job_id": id, "owner": owner, "stop": stop});
    let beats = must(near.callback(BEATS, known, &[]).await?)?;
    let failed = must(
        near.callback(NO_BEATS, json!({"job_id": id}), &["exc"])
            .await?,
    )?;
    let start = near.other("cron.scheduler_script:_start_heartbeat_thread");
    let name = "cron-script-claim-heartbeat";
    let Some(thread) = start.make("", (beats, name, failed)).await? else {
        return run().await;
    };
    let done = run().await;
    stop.call::<Value>("set", ()).await?;
    let named = json!({"timeout": 1.0});
    thread.call_named::<Value>("join", (), named).await?;
    done
}

/// `_start_heartbeat_thread(loop_fn, name, fail_log)`: a thread with the same context.
async fn start_thread<'a>(
    near: &Live<'a>,
    work: &Live<'a>,
    name: &str,
    failed: &Live<'a>,
) -> Done<Option<Live<'a>>> {
    let context = must(make(near, "contextvars:copy_context", json!([])).await?)?;
    let run = context.part("run").await?;
    let args = Tuple { items: [work] };
    let named = json!({"target": run, "args": args, "name": name, "daemon": true});
    let thread = near
        .other("threading:Thread")
        .part_of_named("", (), named)
        .await?;
    if let Err(error) = except(thread.call::<Value>("start", ()).await)? {
        failed.call::<Value>("", [error]).await?;
        return Ok(None);
    }
    Ok(Some(thread))
}

/// `(value, None)`, or `(None, text)`.
fn pair<T: Serialize>(found: Found<T>) -> Tuple<(Option<T>, Option<String>)> {
    let items = match found {
        Ok(value) => (Some(value), None),
        Err(text) => (None, Some(text)),
    };
    Tuple { items }
}

pub static RULES: &[Rule] = &[
    flow!("cron.scheduler_script:_get_script_timeout", |call| async {
        script_limit(&near!(call)).await
    }),
    flow!(
        "cron.scheduler_script:_get_media_send_timeout",
        |call| async { media_limit(&near!(call)).await }
    ),
    flow!(
        "cron.scheduler_script:_media_send_timeout_for",
        |call, media_path: Value| async {
            let near = near!(call);
            let base = media_limit(&near).await?;
            scaled_limit(&near, &base, vec![media_path]).await
        }
    ),
    flow!(
        "cron.scheduler_script:_get_session_db_timeout",
        |call| async {
            let near = near!(call);
            let known = limit(
                &near,
                "HERMES_CRON_SESSION_DB_TIMEOUT",
                "session_db_timeout_seconds",
                Number::Any,
                "cron.session_db_timeout_seconds",
            );
            Done::Ok(known.await?.unwrap_or(10.0))
        }
    ),
    flow!(
        "cron.scheduler_script:_resolve_script_path",
        |call, script_path: String| async {
            find_script(&near!(call), &script_path).await.map(pair)
        }
    ),
    flow!(
        "cron.scheduler_script:_resolve_cron_interpreter",
        |call, interpreter: String| async {
            find_python(&near!(call), &interpreter).await.map(pair)
        }
    ),
    flow!(
        "cron.scheduler_script:_script_argv",
        |call, path: HermesPath, interpreter: Value| async {
            let found = command_of(&near!(call), &path.path, &interpreter).await?;
            let items = match found {
                Ok((command, more)) => (Some(command), more, None),
                Err(text) => (None, Map::new(), Some(text)),
            };
            Done::Ok(Tuple { items })
        }
    ),
    flow!(
        "cron.scheduler_script:_posix_cron_script_argv",
        |call, script: HermesPath| async {
            let script = script.path.to_string_lossy().into_owned();
            let items = own_python(&near!(call), &script).await?;
            Done::Ok(Tuple { items })
        }
    ),
    flow!(
        "cron.scheduler_script:_terminate_cron_script_process",
        |call| async { end_process(&near!(call), &Live::argument(call, "proc")).await }
    ),
    flow!(
        "cron.scheduler_script:_terminate_cron_script_tree",
        |call| async { end_tree(&near!(call), &Live::argument(call, "proc")).await }
    ),
    flow!("cron.scheduler_script:_drain_script_pipes", |call| async {
        drain(&near!(call), &Live::argument(call, "proc")).await
    }),
    flow!(
        "cron.scheduler_script:_run_job_script",
        |call, script_path: String, workdir: Value, interpreter: Value| async {
            let script = Script {
                path: script_path,
                folder: workdir,
                interpreter,
                cancel: Live::optional(call, "cancel_event"),
            };
            let items = run(&near!(call), &script).await?;
            Done::Ok(Tuple { items })
        }
    ),
    flow!(
        "cron.scheduler_script:_start_heartbeat_thread",
        |call, name: String| async {
            let [work, failed] = ["loop_fn", "fail_log"].map(|name| Live::argument(call, name));
            start_thread(&near!(call), &work, &name, &failed).await
        }
    ),
    flow!(
        "cron.scheduler_script:_run_job_script_with_claim_heartbeat",
        |call, job: Plain, script_path: Value, workdir: Value| async {
            let job = job.0.as_object().cloned().unwrap_or_default();
            let cancel = Live::optional(call, "cancel_event");
            let near = near!(call);
            let done = run_with_beats(&near, &job, &script_path, &workdir, cancel.as_ref());
            Done::Ok(Tuple { items: done.await? })
        }
    ),
    inner!(BEATS, |call, job_id: String, owner: String| async {
        let (near, stop) = (near!(call), Live::argument(call, "stop"));
        loop {
            let pause: Value = scheduler(&near, "_RUN_CLAIM_HEARTBEAT_SECONDS")
                .field("")
                .await?;
            if stop.call::<Truth>("wait", [pause]).await?.0 {
                return Done::Ok(());
            }
            let beat = scheduler(&near, "heartbeat_run_claim");
            let named = json!({"expected_owner": owner});
            if except(beat.call_named::<Value>("", [&job_id], named).await)?.is_err() {
                let text = format!("Job '{job_id}': script run_claim heartbeat failed");
                log_to(&near, LOG, "debug", &text).await?;
            }
        }
    }),
    inner!(NO_BEATS, |call, job_id: String| async {
        let text = format!("Job '{job_id}': could not start script run_claim heartbeat");
        quiet(log_to(&near!(call), LOG, "debug", &text).await)
    }),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_python_programs() {
        for name in ["python", "python3", "python3.12", "python3.14.exe"] {
            assert!(is_python(name), "{name}");
        }
        for name in ["pythonw", "bash", "python-config", "python3.", "ipython"] {
            assert!(!is_python(name), "{name}");
        }
    }

    #[test]
    fn a_limit_is_at_least_one_second() {
        let read = |value: Value| Number::Whole.read(&value).ok().flatten();
        assert_eq!(read(json!("12.9")), Some(12.0));
        assert_eq!(read(json!(0.5)), None);
        assert_eq!(read(json!("-3")), None);
        assert!(Number::Whole.read(&json!("soon")).is_err());
    }
}
