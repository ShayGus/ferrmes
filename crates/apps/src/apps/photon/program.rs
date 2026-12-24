//! The start and the end of the helper program of Photon, and its log.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE,
    packages::{START_ERROR, folder, no_start, said},
    record::own,
};
use crate::{
    commands::step::{Step, except, is_a},
    python::{integer, repr, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Truth},
    },
};

/// A method of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.photon.adapter:PhotonAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

/// A method that needs no bot.
macro_rules! of_class {
    ($name:literal, |$near:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.photon.adapter:PhotonAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $near = &Live::name(call, HERE);
                $work.await
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    of_class!("_quick_stdout", |near| async {
        let named = json!({
            "stdin": own(near, "subprocess.DEVNULL"), "capture_output": true, "text": true, "encoding": "utf-8",
            "errors": "replace", "timeout": 5.0, "check": false,
        });
        let run = own(near, "subprocess.run");
        let classes = ["builtins:OSError", "subprocess:TimeoutExpired"];
        match run.part_of_named("", [near.given("cmd")], named).await {
            Err(error) if is_a(near, &error, &classes).await? => Ok(None),
            done => done?.field::<Option<String>>("stdout").await,
        }
    }),
    of_class!("_find_listener_pids", |near, port: i64| async {
        let args = ["lsof", "-ti", &format!("tcp:{port}"), "-sTCP:LISTEN"];
        let found: Option<String> = near.given("cls").call("_quick_stdout", [args]).await?;
        let found = found.unwrap_or_default();
        let is_number = |word: &&str| word.chars().all(char::is_numeric);
        let found = found.split_whitespace().filter(is_number);
        Ok(found.filter_map(integer).collect::<Vec<_>>())
    }),
    of_class!("_pid_is_sidecar", |near, pid: i64| async {
        let args = ["ps", "-p", &pid.to_string(), "-o", "command="];
        let line: Option<String> = near.given("cls").call("_quick_stdout", [args]).await?;
        Ok(line.is_some_and(|line| line.contains("photon/sidecar/index.mjs")))
    }),
    of_class!("_pid_alive", |near, pid: i64| async {
        signal(near, pid, 0).await
    }),
    app!("_reap_stale_sidecar", |bot| async { end_old(bot).await }),
    inner!(
        "plugins.platforms.photon.adapter:PhotonAdapter._reap_stale_sidecar.<locals>._inspect",
        |call| async {
            let bot = Live::argument(call, "self");
            let port: i64 = bot.field("_sidecar_port").await?;
            let (mut own, mut foreign) = (Vec::new(), Vec::new());
            for pid in bot.call::<Vec<i64>>("_find_listener_pids", [port]).await? {
                let list = if bot.call::<Truth>("_pid_is_sidecar", [pid]).await?.0 {
                    &mut own
                } else {
                    &mut foreign
                };
                list.push(pid);
            }
            Ok(json!([own, foreign]))
        }
    ),
    app!("_ensure_sidecar_deps", |bot| async {
        let work = own(bot, "_ensure_sidecar_deps_blocking");
        own(bot, "asyncio.to_thread")
            .call::<IgnoredAny>("", [work])
            .await
            .map(drop)
    }),
    app!("_apply_spectrum_patch", |bot, hide_flags: Value| async {
        if let Err(error) = except(patch(bot, &hide_flags).await)? {
            tracing::warn!(
                "[photon] failed to apply Spectrum mixed attachment patch: {}",
                error.text()
            );
        }
        Ok(())
    }),
    app!("_start_sidecar", |bot| async { start(bot).await }),
    app!("_supervise_sidecar", |bot| async { listen(bot).await }),
    app!("_stop_sidecar", |bot| async { stop(bot).await }),
];

/// Sends a signal to a program, and says whether the program is there. The signal 0 is only the question.
async fn signal(near: &Live<'_>, pid: i64, signal: impl serde::Serialize) -> Step<bool> {
    let kill = own(near, "os.kill");
    match kill.call::<IgnoredAny>("", (pid, signal)).await {
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => Ok(false),
        done => done.map(|_| true),
    }
}

/// Ends a helper program that an earlier gateway left behind. It has the port, and nobody knows its key any more. Each
/// program shows its command first, because the port can also belong to something else.
async fn end_old(bot: &Live<'_>) -> Step<()> {
    if own(bot, "sys.platform").field::<String>("").await? == "win32" {
        return Ok(());
    }
    if let Err(error) = ask(bot, "/healthz").await {
        // Nothing listens there, as usual.
        return if is_a(bot, &error, &["httpx:RequestError"]).await? {
            Ok(())
        } else {
            Err(error)
        };
    }
    let port: i64 = bot.field("_sidecar_port").await?;
    // This can take 5 seconds for each program, and the other chats must not wait for it.
    let look = bot.callback(
        "plugins.platforms.photon.adapter:PhotonAdapter._reap_stale_sidecar.<locals>._inspect",
        json!({"self": bot}),
        &[],
    );
    let look = look.await?;
    let found = own(bot, "asyncio.to_thread").call("", [look]);
    let (old, foreign): (Vec<i64>, Vec<i64>) = found.await?;
    let list = repr(&json!(foreign));
    let fix = "free it or set PHOTON_SIDECAR_PORT to a different port";
    if old.is_empty() {
        let pids = if foreign.is_empty() { "unknown" } else { &list };
        return Err(broken(format!(
            "port {port} is in use by another process (pids: {pids}, not a Photon sidecar) — {fix}"
        )));
    }
    for pid in &old {
        tracing::warn!("[photon] reaping orphaned sidecar (pid {pid}) on port {port}");
        signal(bot, *pid, own(bot, "signal.SIGTERM")).await?;
    }
    let is_alive = async |pid: i64| {
        let ask = bot.call::<Truth>("_pid_alive", [pid]);
        Ok::<_, HermesError>(ask.await?.0)
    };
    let end = now(bot).await? + 3.0;
    'wait: while now(bot).await? < end {
        for pid in &old {
            if is_alive(*pid).await? {
                sleep(bot, 0.1).await?;
                continue 'wait;
            }
        }
        break;
    }
    for pid in &old {
        if is_alive(*pid).await? {
            signal(bot, *pid, own(bot, "signal.SIGKILL")).await?;
        }
    }
    // The system needs a moment to free the port.
    sleep(bot, 0.2).await?;
    if foreign.is_empty() {
        return Ok(());
    }
    Err(broken(format!(
        "port {port} is also held by non-sidecar processes (pids: {list}) — {fix}"
    )))
}

fn broken(text: String) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

async fn now(bot: &Live<'_>) -> Step<f64> {
    own(bot, "time.time").call("", ()).await
}

pub(super) async fn sleep(bot: &Live<'_>, seconds: f64) -> Step<()> {
    let sleep = own(bot, "asyncio.sleep");
    sleep.call::<IgnoredAny>("", [seconds]).await.map(drop)
}

/// Asks the helper program one time with an own client, and gives the number of the answer.
async fn ask(bot: &Live<'_>, path: &str) -> Step<i64> {
    let client = own(bot, "httpx.AsyncClient");
    let named = json!({"timeout": 2.0, "trust_env": false});
    let scope = client.open("", (), named).await?;
    let done = match scope.object() {
        Ok(client) => ask_with(bot, &client, path).await,
        Err(error) => Err(error),
    };
    scope.leave(done).await
}

async fn ask_with(bot: &Live<'_>, client: &Live<'_>, path: &str) -> Step<i64> {
    let address: Value = bot.call("_sidecar_url", [path]).await?;
    let named = json!({"headers": bot.part_of("_sidecar_headers", ()).await?});
    let answer = client.part_of_named("post", [address], named).await?;
    // A client of a test can give an answer without a number.
    Ok(answer.known_field("status_code").await?.unwrap_or_default())
}

/// Changes the package of Photon, so that a text and its files stay one message.
async fn patch(bot: &Live<'_>, flags: &Value) -> Step<()> {
    let folder = folder(bot).await?.path;
    let words = json!([
        bot.part("_node_bin").await?,
        folder.join("patch-spectrum-mixed-attachments.mjs"),
        folder,
    ]);
    let named = json!({
        "capture_output": true, "text": true, "encoding": "utf-8", "errors": "replace", "timeout": 10,
        "check": false, "creationflags": flags, "env": own(bot, "with_hermes_node_path").part_of("", ()).await?,
    });
    let run = own(bot, "subprocess.run");
    let thread = own(bot, "asyncio.to_thread");
    let done = thread.part_of_named("", (run, words), named).await?;
    if done.field::<i64>("returncode").await? != 0 {
        return Err(broken(said(&done).await?));
    }
    let note: String = done.field("stderr").await?;
    let note = strip(&note);
    if !note.is_empty() {
        tracing::debug!("[photon] {note}");
    }
    Ok(())
}

/// Gets Node when this computer has none.
async fn get_node(bot: &Live<'_>) -> Step<()> {
    let work = async {
        let args = (bot.other("pm:ensure"), "node");
        let thread = own(bot, "asyncio.to_thread");
        thread.call::<IgnoredAny>("", args).await?;
        let package = bot
            .other("pm:installed_package")
            .make("", ["node"])
            .await?;
        let program = match package {
            Some(package) => package.field::<Option<HermesPath>>("binary").await?,
            None => None,
        };
        let Some(program) = program else {
            let why = ("node", "ensured but no selected binary was recorded");
            let error = bot.other("pm:InstallError").part_of("", why).await?;
            return Err(HermesError::made("pm:InstallError", &error));
        };
        bot.set("_node_bin", program.path.to_string_lossy()).await
    };
    match work.await {
        Err(error) if is_a(bot, &error, &["pm:InstallError"]).await? => {
            Err(no_start(error.text(), "SIDECAR_NODE_MISSING", false).because(&error))
        }
        done => done,
    }
}

async fn start(bot: &Live<'_>) -> Step<()> {
    if bot.child("_node_bin").await?.is_none() {
        get_node(bot).await?;
    }
    let flags = bot.other("hermes_cli._subprocess_compat:windows_hide_flags");
    let args = (
        own(bot, "_check_sidecar_node"),
        bot.part("_node_bin").await?,
        flags.call::<Value>("", ()).await?,
    );
    own(bot, "asyncio.to_thread")
        .call::<IgnoredAny>("", args)
        .await?;
    bot.call::<IgnoredAny>("_ensure_sidecar_deps", ()).await?;
    bot.call::<IgnoredAny>("_reap_stale_sidecar", ()).await?;
    let env = own(bot, "with_hermes_node_path").part_of("", ()).await?;
    let port: i64 = bot.field("_sidecar_port").await?;
    let more = json!({
        "PHOTON_PROJECT_ID": bot.part("_project_id").await?,
        "PHOTON_PROJECT_SECRET": bot.part("_project_secret").await?,
        "PHOTON_SIDECAR_PORT": port.to_string(),
        "PHOTON_SIDECAR_BIND": bot.part("_sidecar_bind").await?,
        "PHOTON_SIDECAR_TOKEN": bot.part("_sidecar_token").await?,
        // The program ends when its input ends. So it never stays without a gateway.
        "PHOTON_SIDECAR_WATCH_STDIN": "1",
    });
    env.call::<IgnoredAny>("update", [more]).await?;
    let hidden: Value = flags.call("", ()).await?;
    bot.call::<IgnoredAny>("_apply_spectrum_patch", [&hidden])
        .await?;
    let node = bot.part("_node_bin").await?;
    let words = json!([node, folder(bot).await?.path.join("index.mjs")]);
    let pipe = own(bot, "subprocess.PIPE");
    let is_windows = own(bot, "sys.platform").field::<String>("").await? == "win32";
    let named = json!({
        "stdin": pipe, "stdout": pipe, "stderr": own(bot, "subprocess.STDOUT"), "env": env,
        "start_new_session": !is_windows, "creationflags": hidden,
    });
    let make = own(bot, "subprocess.Popen");
    let program = match make.part_of_named("", [words], named).await {
        Err(error) if is_a(bot, &error, &["builtins:FileNotFoundError"]).await? => {
            let text = format!(
                "node binary not found ({}) — install Node.js 24+ or run `hermes pm install node`: {}",
                repr(&node.field("").await?),
                error.text()
            );
            return Err(no_start(text, "SIDECAR_NODE_MISSING", false).because(&error));
        }
        program => program?,
    };
    bot.set("_sidecar_proc", &program).await?;
    let log = bot.later("_supervise_sidecar", [&program]).await?;
    let events = own(bot, "asyncio.get_event_loop").part_of("", ()).await?;
    let task = events.later("create_task", [log]).await?;
    bot.set("_sidecar_supervisor_task", task).await?;
    let client = own(bot, "httpx.AsyncClient");
    // The limit counts from here, because the start of the program does not wait for the first answer.
    let end = now(bot).await? + 15.0;
    let named = json!({"timeout": 2.0, "trust_env": false});
    let scope = client.open("", (), named).await?;
    let done = match scope.object() {
        Ok(client) => wait(bot, &client, end).await,
        Err(error) => Err(error),
    };
    let last = match scope.leave(done).await? {
        Ready::Yes => return Ok(()),
        Ready::No(last) => last.map_or_else(|| "None".to_owned(), |error| error.text()),
    };
    forget(bot).await?;
    Err(broken(format!(
        "Photon sidecar did not become ready within 15s: {last}"
    )))
}

enum Ready {
    Yes,
    /// The time is over, and this was the last problem.
    No(Option<HermesError>),
}

async fn wait(bot: &Live<'_>, client: &Live<'_>, end: f64) -> Step<Ready> {
    let mut last = None;
    while now(bot).await? < end {
        let program = bot.part("_sidecar_proc").await?;
        if !program.call::<Value>("poll", ()).await?.is_null() {
            forget(bot).await?;
            let code: Value = program.field("returncode").await?;
            return Err(broken(format!(
                "Photon sidecar exited with code {code} before becoming ready"
            )));
        }
        match ask_with(bot, client, "/healthz").await {
            Ok(200) => {
                // Another program of Hermes can now send through this one.
                let args = (
                    bot.part("_sidecar_port").await?,
                    bot.part("_sidecar_token").await?,
                    bot.part("_sidecar_proc.pid").await?,
                );
                own(bot, "_write_runtime_record")
                    .call::<IgnoredAny>("", args)
                    .await?;
                return Ok(Ready::Yes);
            }
            Ok(_) => {}
            Err(error) if is_a(bot, &error, &["httpx:RequestError"]).await? => last = Some(error),
            Err(error) => return Err(error),
        }
        sleep(bot, 0.2).await?;
    }
    Ok(Ready::No(last))
}

pub(super) async fn forget(bot: &Live<'_>) -> Step<()> {
    let forget = own(bot, "_delete_runtime_record");
    forget.call::<IgnoredAny>("", ()).await.map(drop)
}

/// Writes each line of the helper program into the log. When the program ends and nobody asked for it, the gateway
/// connects again.
async fn listen(bot: &Live<'_>) -> Step<()> {
    let program = bot.given("proc");
    let Some(output) = program.child("stdout").await? else {
        return Ok(());
    };
    let work = async {
        let events = own(bot, "asyncio.get_event_loop").part_of("", ()).await?;
        let read = output.part("readline").await?;
        loop {
            let line = events.part_of("run_in_executor", (Value::Null, &read));
            let line = line.await?;
            if !line.is_true().await? {
                return Ok(());
            }
            let line: String = line.call("decode", ("utf-8", "replace")).await?;
            tracing::info!("[photon-sidecar] {}", line.trim_end());
        }
    };
    if let Err(error) = except(work.await)? {
        tracing::warn!("[photon-sidecar] supervisor exited: {}", error.text());
    }
    // When somebody stops the whole computer, the helper program can end first.
    let is_stopped: Option<Truth> = bot
        .known_field("gateway_runner._stop_requested_by_signal")
        .await?;
    let runs: Truth = bot.field("_inbound_running").await?;
    if !runs.0 || is_stopped.unwrap_or_default().0 {
        return Ok(());
    }
    let code: Value = program.call("poll", ()).await?;
    let code = repr(&code);
    tracing::error!(
        "[photon] sidecar exited unexpectedly (code {code}) — triggering reconnect"
    );
    let why = format!("Photon sidecar exited unexpectedly (code {code})");
    bot.call_named::<IgnoredAny>(
        "_set_fatal_error",
        ("SIDECAR_CRASHED", why),
        json!({"retryable": true}),
    )
    .await?;
    bot.call::<IgnoredAny>("_dispatch_fatal_notification", ())
        .await
        .map(drop)
}

async fn stop(bot: &Live<'_>) -> Step<()> {
    let Some(program) = bot.child("_sidecar_proc").await? else {
        return forget(bot).await;
    };
    let ended = end(bot, &program).await;
    bot.set("_sidecar_proc", ()).await?;
    forget(bot).await?;
    if let Some(log) = bot.child("_sidecar_supervisor_task").await? {
        // This work can run inside of that task, when the helper program broke. A task that cancels itself would also
        // stop the gateway before it can connect again.
        let this = own(bot, "asyncio.current_task").make("", ()).await?;
        let is_same = match &this {
            Some(this) => log.same(this).await?,
            None => false,
        };
        if !is_same {
            log.call::<IgnoredAny>("cancel", ()).await?;
        }
        bot.set("_sidecar_supervisor_task", ()).await?;
    }
    ended
}

/// Asks the helper program to end, and ends it when it does not.
async fn end(bot: &Live<'_>, program: &Live<'_>) -> Step<()> {
    if let Some(input) = program.child("stdin").await? {
        except(input.call::<IgnoredAny>("close", ()).await)?.ok();
    }
    if let Some(client) = bot.child("_http_client").await? {
        let ask = async {
            let address: Value = bot.call("_sidecar_url", ["/shutdown"]).await?;
            let head = bot.part_of("_sidecar_headers", ()).await?;
            let named = json!({"headers": head, "timeout": 2.0});
            client.make_named("post", [address], named).await
        };
        except(ask.await)?.ok();
    }
    let ended = async |seconds: f64| {
        let named = json!({"timeout": seconds});
        match program.call_named::<IgnoredAny>("wait", (), named).await {
            Err(error) if is_a(bot, &error, &["subprocess:TimeoutExpired"]).await? => Ok(false),
            done => done.map(|_| true),
        }
    };
    if ended(3.0).await? {
        return Ok(());
    }
    let is_windows = own(bot, "sys.platform").field::<String>("").await? == "win32";
    let group = async {
        let group: i64 = own(bot, "os.getpgid")
            .call("", [program.part("pid").await?])
            .await?;
        let args = (group, own(bot, "signal.SIGTERM"));
        own(bot, "os.killpg").call::<IgnoredAny>("", args).await
    };
    let classes = ["builtins:ProcessLookupError", "builtins:PermissionError"];
    let is_told = !is_windows
        && match group.await {
            Err(error) if is_a(bot, &error, &classes).await? => false,
            done => done.map(|_| true)?,
        };
    if !is_told {
        program.call::<IgnoredAny>("terminate", ()).await?;
    }
    if !ended(2.0).await? {
        program.call::<IgnoredAny>("kill", ()).await?;
    }
    Ok(())
}

/// Tells the gateway why the helper program did not start.
pub(super) async fn no_program(bot: &Live<'_>, error: &HermesError) -> Step<()> {
    let (code, text, can_help) = if is_a(bot, error, &[START_ERROR]).await? {
        let (code, can_help) = (error.field("code"), error.field("retryable"));
        (code.clone(), error.text(), can_help.clone())
    } else {
        let text = format!("failed to start Photon sidecar: {}", error.text());
        ("SIDECAR_FAILED".into(), text, true.into())
    };
    let named = json!({"retryable": can_help});
    bot.call_named("_set_fatal_error", (code, text), named)
        .await
}
