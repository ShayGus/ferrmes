//! The start and the end of the bridge. A bridge that already runs for the same session with the same settings goes on.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::{
    process::{SUM_FILE, code_sum, settings_sum, sum_of_file, time_of},
    state::died,
    token::headers,
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{adapters::text, ask::is_a},
    apps::{
        kit::{is_set, read_text, say, text_of},
        whatsapp::version::{set_version, version},
    },
    commands::step::{Step, except, log_error},
    python::{str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyPath, Dict, HermesPath, Items, Object, Truth, Tuple, is_true, members},
    },
};

/// A function of the chat app.
macro_rules! app {
    ($name:literal, |$bot:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("plugins.platforms.whatsapp.adapter:WhatsAppAdapter.", $name),
            |call $(, $param: $type)*| async move {
                let $bot = &Live::argument(call, "self");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_ensure_bridge_deps", |bot, bridge_dir: HermesPath| {
        install(bot, &bridge_dir.path)
    }),
    app!("_attach_to_bridge", |bot, managed_process: Value| async {
        bot.set("_bridge_process", managed_process).await?;
        let token: String = bot.field("_bridge_token").await?;
        let named = json!({"headers": headers(&token)});
        let session = bot
            .other("aiohttp:ClientSession")
            .part_of_named("", (), named)
            .await?;
        bot.set("_http_session", session).await?;
        let poll = bot.later("_poll_messages", ()).await?;
        let task = bot.other(CREATE_TASK).later("", [poll]).await?;
        bot.set("_poll_task", task).await
    }),
    app!("_bridge_package_hash", |bot| async {
        Ok(sum_of_file(
            &script(bot).await?.with_file_name("package.json"),
        ))
    }),
    app!("_adopted_config_matches", |bot| async {
        let session: HermesPath = bot.field("_session_path").await?;
        let noted = read_text(&session.path.join(SUM_FILE)).unwrap_or_default();
        let noted = strip(&noted);
        if noted.is_empty() {
            return Ok(false);
        }
        let env: Dict = bot.call("_bridge_env", ()).await?;
        Ok(noted == sum_of_settings(bot, &env.0).await?)
    }),
    app!("_reuse_running_bridge", |bot, bridge_path: AnyPath| {
        go_on(bot, &bridge_path.0)
    }),
    app!("_bridge_env", |bot| variables(bot)),
    app!("_poll_bridge_health", |bot, died_msg: String| async {
        let (is_connected, is_there, state) = watch(bot, &died_msg).await?;
        let items = (is_connected, is_there, state);
        Ok(Tuple { items })
    }),
    app!("_wait_for_bridge", |bot| wait(bot)),
    app!("_preflight", |bot| is_ready(bot)),
    app!("_mint_bridge_token", |bot, rotate: Value| async {
        let session: Value = bot.field("_session_path").await?;
        let make = Object::name("plugins.platforms.whatsapp.adapter:_load_or_create_bridge_token");
        let named = json!({"rotate": rotate});
        let work = bot
            .other(TO_THREAD)
            .later_named("", (make, session), named)
            .await?;
        let events = "plugins.platforms.whatsapp.adapter:asyncio.get_running_loop";
        let events = bot.other(events).part_of("", ()).await?;
        let work = events.later("create_task", [work]).await?;
        let token = bot.function::<Value>("asyncio:shield", [&work]).await;
        match token {
            Err(error) if error.class_name() == "CancelledError" => {
                // The thread still writes. The session must stay locked until it is ready.
                if let Some(work) = work {
                    let all =
                        json!({(NEW.as_str()): "builtins:set", "args": [[work]], "named": {}});
                    bot.other("asyncio:wait").make("", [all]).await?;
                    work.make("exception", ()).await?;
                }
                Err(error)
            }
            token => token,
        }
    }),
    app!("connect", |bot| connect(bot)),
    app!("_unidentified_holder_remains", |bot| is_held(bot)),
    app!("_wait_bridge_port_free", |bot| wait_for_port(bot)),
    app!("_terminate_bridge", |bot, force: Truth| async {
        let program = bot.part("_bridge_process").await?;
        let end = "plugins.platforms.whatsapp.adapter:_terminate_bridge_process";
        let named = json!({"force": force.0});
        let done = bot
            .other(end)
            .call_named::<Value>("", [&program], named)
            .await;
        let classes = ["builtins:ProcessLookupError", "builtins:PermissionError"];
        match done {
            Err(error) if is_a(bot, &error, &classes).await? => {
                let end = if force.0 { "kill" } else { "terminate" };
                program.call::<Value>(end, ()).await.map(drop)
            }
            done => done.map(drop),
        }
    }),
    app!("disconnect", |bot| disconnect(bot)),
];

const CREATE_TASK: &str = "plugins.platforms.whatsapp.adapter:asyncio.create_task";
const TO_THREAD: &str = "plugins.platforms.whatsapp.adapter:asyncio.to_thread";
const SLEEP: &str = "plugins.platforms.whatsapp.adapter:asyncio.sleep";
const READ: &str = "plugins.platforms.whatsapp.adapter:_wenv";
/// The bridge reads these variables of the profile.
const PASSED: &str = "plugins.platforms.whatsapp.adapter:_BRIDGE_PASSTHROUGH_ENV";
/// The seconds that a new bridge has for its first answer, and then again for its connection.
const TRIES: usize = 15;

async fn name_of(bot: &Live<'_>) -> Step<String> {
    bot.field("name").await
}

async fn script(bot: &Live<'_>) -> Step<PathBuf> {
    let AnyPath(script) = bot.field("_bridge_script").await?;
    Ok(script)
}

/// Says why the app does not work. It tries again later only when this can help.
async fn refuse(bot: &Live<'_>, code: &str, why: &str, can_help: bool) -> Step<()> {
    let named = json!({"retryable": can_help});
    bot.call_named("_set_fatal_error", (code, why), named).await
}

async fn in_thread(bot: &Live<'_>, function: Value, args: &[Value]) -> Step<Value> {
    let mut all = vec![function];
    all.extend_from_slice(args);
    bot.function(TO_THREAD, all).await
}

/// The checksum of all that the bridge reads only at its start.
async fn sum_of_settings(bot: &Live<'_>, env: &Map<String, Value>) -> Step<String> {
    let packages: String = bot.call("_bridge_package_hash", ()).await?;
    let keys = bot.other("plugins.platforms.whatsapp.adapter:_BRIDGE_CONSUMED_ENV");
    let keys: Items<String> = keys.field("").await?;
    Ok(settings_sum(env, &packages, &keys.0))
}

/// Installs the packages of the bridge when they are missing or old. All profiles have the same folder, so only one of
/// them does it at a time.
async fn install(bot: &Live<'_>, folder: &Path) -> Step<bool> {
    const FAILED: &str = "whatsapp_npm_install_failed";
    let place = |name: &str| HermesPath {
        path: folder.join(name),
    };
    let open = bot.other("builtins:open");
    let file = open
        .open("", (place(".hermes-npm-install.lock"), "a+b"), json!({}))
        .await;
    let file = match file {
        Err(error) if is_a(bot, &error, &["builtins:OSError"]).await? => Err(error),
        file => Ok(file?),
    };
    let work = async {
        let Ok(file) = &file else {
            return packages(bot, folder, file.as_ref().err()).await;
        };
        let lock = bot.other("plugins.platforms.whatsapp.adapter:_bridge_token_lock");
        let lock = match lock.open("", [file.object()?], json!({})).await {
            Err(error) if is_a(bot, &error, &["builtins:OSError"]).await? => {
                let why = format!(
                    "Cannot lock WhatsApp bridge dependencies in {}: {}",
                    folder.display(),
                    error.text()
                );
                refuse(bot, FAILED, &why, true).await?;
                return Ok(false);
            }
            lock => lock?,
        };
        let done = packages(bot, folder, None).await;
        lock.leave(done).await
    };
    let done = work.await;
    match file {
        Ok(file) => file.leave(done).await,
        Err(_) => done,
    }
}

async fn packages(bot: &Live<'_>, folder: &Path, locked: Option<&HermesError>) -> Step<bool> {
    const FAILED: &str = "whatsapp_npm_install_failed";
    let note = folder.join("node_modules/.hermes-pkg-hash");
    let sum = sum_of_file(&folder.join("package.json"));
    if !sum.is_empty() && read_text(&note).is_ok_and(|noted| strip(&noted) == sum) {
        return Ok(true);
    }
    if let Some(error) = locked {
        let why = format!("Cannot open WhatsApp bridge install lock: {}", error.text());
        refuse(bot, FAILED, &why, false).await?;
        return Ok(false);
    }
    let name = name_of(bot).await?;
    say(
        bot,
        &format!("[{name}] Installing WhatsApp bridge dependencies..."),
    )
    .await?;
    let why = match except(run_npm(bot, folder).await)? {
        Ok((Value::Number(code), _)) if code.as_i64() == Some(0) => {
            say(bot, &format!("[{name}] Dependencies installed")).await?;
            if !sum.is_empty() {
                // Without this note the next start only installs the packages again.
                std::fs::write(&note, &sum).ok();
            }
            return Ok(true);
        }
        Ok((_, problem)) => {
            say(
                bot,
                &format!(
                    "[{name}] npm install failed: {}",
                    text(bot, &problem).await?
                ),
            )
            .await?;
            let problem = text_of(Some(&problem));
            if problem.is_empty() {
                problem
            } else {
                format!(" ({})", last_letters(strip(&problem)))
            }
        }
        Err(error) => {
            say(
                bot,
                &format!("[{name}] Failed to install dependencies: {}", error.text()),
            )
            .await?;
            format!(" ({})", error.text())
        }
    };
    let why = format!(
        "WhatsApp bridge npm install failed{why}. Run `hermes whatsapp`, then restart `hermes gateway`."
    );
    refuse(bot, FAILED, &why, false).await?;
    Ok(false)
}

/// The last 500 letters of a text.
fn last_letters(text: &str) -> &str {
    let start = text.char_indices().rev().nth(499);
    &text[start.map_or(0, |(start, _)| start)..]
}

async fn run_npm(bot: &Live<'_>, folder: &Path) -> Step<(Value, Value)> {
    let npm: Tuple<(Value, Value)> = bot.function("pm:npm_command", ()).await?;
    let (npm, env) = npm.items;
    let limit = "plugins.platforms.whatsapp.adapter:env_int";
    // A slow computer needs some minutes.
    let limit: Value = bot
        .function(limit, ("WHATSAPP_NPM_INSTALL_TIMEOUT", 300))
        .await?;
    let named = json!({
        "cwd": folder.to_string_lossy(), "timeout": limit, "env": env, "check": false, "capture_output": true,
        "text": true, "encoding": "utf-8", "errors": "replace",
        "stdin": bot.other("plugins.platforms.whatsapp.adapter:subprocess.DEVNULL"),
    });
    let run = bot.other("plugins.platforms.whatsapp.adapter:subprocess.run");
    let done = run
        .part_of_named("", [json!([npm, "install", "--silent"])], named)
        .await?;
    Ok((done.field("returncode").await?, done.field("stderr").await?))
}

/// Takes a bridge that already runs, when it has the same code, the same session and the same settings. It notes why it
/// did not take one.
async fn go_on(bot: &Live<'_>, bridge: &Path) -> Step<bool> {
    for field in ["_foreign_bridge_session", "_session_desync_message"] {
        bot.set(field, Value::Null).await?;
    }
    for field in ["_bridge_probe_timed_out", "_bridge_holder_unproven"] {
        bot.set(field, false).await?;
    }
    let no_listener = [
        "builtins:ConnectionRefusedError",
        "aiohttp:ClientConnectorError",
    ];
    match except(join(bot, bridge).await)? {
        Err(error) if is_a(bot, &error, &["builtins:TimeoutError"]).await? => {
            bot.set("_bridge_probe_timed_out", true).await?;
        }
        Err(error) if is_a(bot, &error, &no_listener).await? => {}
        // Something is there that did not show the secret. Nobody may end it only because it has the port.
        Err(_) => bot.set("_bridge_holder_unproven", true).await?,
        Ok(is_taken) => return Ok(is_taken),
    }
    Ok(false)
}

async fn join(bot: &Live<'_>, bridge: &Path) -> Step<bool> {
    let answer: Tuple<(Truth, Value)> = bot.call("_probe_bridge_health", ()).await?;
    let (is_right, state) = answer.items;
    if !is_right.0 {
        bot.set("_bridge_holder_unproven", true).await?;
        return Ok(false);
    }
    if state.is_null() {
        return Ok(false);
    }
    let wrong = || HermesError::new("builtins:AttributeError", "the state is no dictionary");
    let state = state.as_object().ok_or_else(wrong)?;
    let session: Value = bot.field("_session_path").await?;
    let session = text(bot, &session).await?;
    let theirs = state.get("session").filter(|theirs| is_true(theirs));
    if let Some(theirs) = theirs.filter(|theirs| **theirs != session.as_str()) {
        bot.set("_foreign_bridge_session", theirs).await?;
        return Ok(false);
    }
    let name = name_of(bot).await?;
    let unknown = json!("unknown");
    let status = str_of(state.get("status").unwrap_or(&unknown));
    if status != "connected" {
        let line =
            format!("[{name}] Bridge found but not connected (status: {status}), restarting");
        say(bot, &line).await?;
        return Ok(false);
    }
    let (running, on_disk) = (text_of(state.get("scriptHash")), code_sum(bridge));
    let has_same_code = !running.is_empty() && running == on_disk;
    let receipts: Value = bot.field("_send_read_receipts").await?;
    let has_same_receipts = is_set(state, "sendReadReceipts") == is_true(&receipts);
    let is_same = has_same_code
        && has_same_receipts
        && bot.call::<Truth>("_adopted_config_matches", ()).await?.0;
    if is_same {
        let time = Some(time_of(state.get("uptime").unwrap_or(&Value::Null)));
        let time = time
            .filter(|time| !time.is_empty())
            .unwrap_or_else(|| "unknown".into());
        let line = format!("[{name}] Using existing bridge (status: {status}, uptime: {time})");
        say(bot, &line).await?;
        // This comes first, because the next step already shows the status of the app.
        let health = state.get("decrypt").unwrap_or(&Value::Null);
        bot.call::<()>("_apply_session_health", [health]).await?;
        bot.call::<Value>("_mark_connected", ()).await?;
        bot.call::<Value>("_attach_to_bridge", [Value::Null])
            .await?;
        bot.call::<Value>("_wire_plugin_handlers", [Value::Null])
            .await?;
        return Ok(true);
    }
    let why = if !has_same_code {
        let running = if running.is_empty() {
            "unversioned"
        } else {
            &running
        };
        format!("running={running}, disk={on_disk}")
    } else if !has_same_receipts {
        "send_read_receipts config changed".to_owned()
    } else {
        "config changed".to_owned()
    };
    say(
        bot,
        &format!("[{name}] Running bridge is stale ({why}), restarting"),
    )
    .await?;
    Ok(false)
}

/// The variables of the bridge. It gets no key of Hermes. The rules of the profile go to it too, because the bridge
/// already leaves out messages before the gateway sees them.
async fn variables<'a>(bot: &Live<'a>) -> Step<Live<'a>> {
    let clean = bot
        .other("terminal_backends.local:hermes_subprocess_env")
        .part_of("", ())
        .await?;
    let with_node = "plugins.platforms.whatsapp.adapter:with_hermes_node_path";
    let env = bot.other(with_node).part_of("", [clean]).await?;
    let read = bot.other(READ);
    let mut new: Vec<(String, Option<Value>)> = Vec::new();
    let own: Value = read.call("", ["WHATSAPP_REPLY_PREFIX"]).await?;
    let normal: Value = bot.field("_reply_prefix").await?;
    let words = if is_true(&own) { own } else { normal };
    new.push((
        "WHATSAPP_REPLY_PREFIX".into(),
        Some(words).filter(|words| !words.is_null()),
    ));
    let receipts = is_true(&bot.field("_send_read_receipts").await?);
    let receipts = if receipts { "true" } else { "false" };
    new.push(("WHATSAPP_SEND_READ_RECEIPTS".into(), Some(receipts.into())));
    let token: Value = bot.field("_bridge_token").await?;
    new.push(("HERMES_WHATSAPP_BRIDGE_TOKEN".into(), Some(token)));
    let mode: Value = read.call("", ("WHATSAPP_MODE", "self-chat")).await?;
    new.push(("WHATSAPP_MODE".into(), Some(mode).filter(is_true)));
    let names: Items<String> = bot.other(PASSED).field("").await?;
    for name in names.0 {
        let value: Value = read.call("", [&name]).await?;
        new.push((name, Some(value).filter(is_true)));
    }
    for (name, field) in [
        ("WHATSAPP_DM_POLICY", "_dm_policy"),
        ("WHATSAPP_GROUP_POLICY", "_group_policy"),
    ] {
        new.push((name.into(), Some(bot.field(field).await?)));
    }
    for (name, field) in [
        ("WHATSAPP_ALLOWED_USERS", "_allow_from"),
        ("WHATSAPP_GROUP_ALLOWED_USERS", "_group_allow_from"),
    ] {
        let people: Value = bot.field(field).await?;
        let people = members(&people)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str);
        let mut people: Vec<_> = people.collect();
        people.sort_unstable();
        new.push((name.into(), Some(people.join(",").into()).filter(is_true)));
    }
    let folders = bot.other("plugins.platforms.whatsapp.adapter:_cache_dirs");
    let folders: Tuple<[Value; 4]> = folders.call("", ()).await?;
    let [images, sounds, _, documents] = &folders.items;
    for (name, folder) in [
        ("HERMES_IMAGE_CACHE_DIR", images),
        ("HERMES_AUDIO_CACHE_DIR", sounds),
        ("HERMES_DOCUMENT_CACHE_DIR", documents),
    ] {
        new.push((name.into(), Some(text(bot, folder).await?.into())));
    }
    // A later value of the same variable wins.
    let all: Map<String, Value> = new
        .iter()
        .map(|(name, value)| (name.clone(), value.clone().unwrap_or_default()))
        .collect();
    let (gone, there): (Map<_, _>, Map<_, _>) =
        all.into_iter().partition(|(_, value)| value.is_null());
    for name in gone.keys() {
        env.call::<Value>("pop", (name, ())).await?;
    }
    env.call::<()>("update", [there]).await?;
    set_version(&env, &bot.field("_web_version_pin").await?).await?;
    Ok(env)
}

/// Asks the bridge once in a second. The answer has three parts: whether it has its connection to WhatsApp (`None` when
/// the time is over), whether it answered at all, and its last state.
async fn watch(bot: &Live<'_>, end: &str) -> Step<(Option<bool>, bool, Value)> {
    let (mut is_there, mut state) = (false, json!({}));
    for _ in 0..TRIES {
        bot.function::<Value>(SLEEP, [1]).await?;
        let program = bot.part("_bridge_process").await?;
        if !program.call::<Value>("poll", ()).await?.is_null() {
            // This number can soon belong to another program.
            let session: Value = bot.field("_session_path").await?;
            let note = bot
                .other("operator:truediv")
                .call::<Value>("", (session, "bridge.pid"))
                .await?;
            let forget = "plugins.platforms.whatsapp.adapter:_unlink_quietly";
            bot.function::<Value>(forget, [note]).await?;
            let code: Value = program.field("returncode").await?;
            let why = end.replace("{code}", &text(bot, &code).await?);
            let is_connected: Value = bot.call("_bridge_died", [why]).await?;
            return Ok((Some(is_true(&is_connected)), is_there, state));
        }
        let answer = bot
            .call::<Tuple<(Truth, Value)>>("_probe_bridge_health", ())
            .await;
        let Ok(Tuple {
            items: (Truth(true), new),
        }) = except(answer)?
        else {
            continue;
        };
        is_there = true;
        if new.is_null() {
            continue;
        }
        state = new;
        if state
            .get("status")
            .is_some_and(|status| status == "connected")
        {
            let name = name_of(bot).await?;
            say(bot, &format!("[{name}] Bridge ready (status: connected)")).await?;
            return Ok((Some(true), is_there, state));
        }
    }
    Ok((None, is_there, state))
}

/// Waits for the first answer of the bridge, and then for its connection to WhatsApp. Without a connection it goes on,
/// because the bridge tries it again and again.
async fn wait(bot: &Live<'_>) -> Step<bool> {
    let ask = async |end: &str| {
        let answer: Tuple<(Option<bool>, Truth, Value)> =
            bot.call("_poll_bridge_health", [end]).await?;
        Ok::<_, HermesError>(answer.items)
    };
    let (is_connected, is_there, state) = ask("Bridge process died (exit code {code})").await?;
    if is_connected == Some(false) {
        return Ok(false);
    }
    if !is_there.0 {
        died(
            bot,
            "Bridge HTTP server did not start in 15s",
            "whatsapp_bridge_timeout",
        )
        .await?;
        return Ok(false);
    }
    if state
        .get("status")
        .is_some_and(|status| status == "connected")
    {
        return Ok(true);
    }
    let name = name_of(bot).await?;
    say(
        bot,
        &format!("[{name}] Bridge HTTP ready, waiting for WhatsApp connection..."),
    )
    .await?;
    let (is_connected, _, _) = ask("Bridge process died during connection").await?;
    if is_connected.is_none() {
        let log: Value = bot.field("_bridge_log").await?;
        let log = text(bot, &log).await?;
        for line in [
            "⚠ WhatsApp not connected after 30s",
            &format!("  Bridge log: {log}"),
            "  If session expired, re-pair: hermes whatsapp",
        ] {
            say(bot, &format!("[{name}] {line}")).await?;
        }
    }
    Ok(is_connected != Some(false))
}

/// Whether all is there that the bridge needs. It names what is missing.
async fn is_ready(bot: &Live<'_>) -> Step<bool> {
    let bridge = script(bot).await?;
    let session: HermesPath = bot.field("_session_path").await?;
    let keys = session.path.join("creds.json");
    let name = name_of(bot).await?;
    let pin: Value = bot.field("_web_version_pin").await?;
    let check = "plugins.platforms.whatsapp.adapter:apply_web_version_env";
    if version(&pin).is_err()
        && let Err(error) = bot.function::<Value>(check, (json!({}), &pin)).await
    {
        if !is_a(bot, &error, &["builtins:ValueError"]).await? {
            return Err(error);
        }
        tracing::warn!("[{name}] {}", error.text());
        refuse(bot, "whatsapp_web_version_invalid", &error.text(), false).await?;
        return Ok(false);
    }
    // A program that only was too slow is there, so the gateway tries it again.
    let slow = bot.other("plugins.platforms.whatsapp.adapter:_node_probe_tls");
    slow.set("timed_out", false).await?;
    let ask = "plugins.platforms.whatsapp.adapter:check_whatsapp_requirements";
    if !bot.function::<Truth>(ask, ()).await?.0 {
        if slow
            .known_field::<Truth>("timed_out")
            .await?
            .unwrap_or_default()
            .0
        {
            tracing::warn!("[{name}] Node.js version probe timed out; will retry.");
            let why = "Node.js version check timed out — retrying automatically.";
            refuse(bot, "whatsapp_node_probe_timeout", why, true).await?;
        } else {
            tracing::warn!("[{name}] Node.js not found. WhatsApp requires Node.js.");
            let why = "Node.js is not installed — install Node.js and re-run `hermes gateway`.";
            refuse(bot, "whatsapp_node_missing", why, false).await?;
        }
        return Ok(false);
    }
    let exists = async |path: &Path| {
        let path = HermesPath { path: path.into() };
        Ok::<_, HermesError>(
            bot.function::<Truth>("pathlib:Path.exists", [path])
                .await?
                .0,
        )
    };
    if !exists(&bridge).await? {
        let place = bridge.display();
        tracing::warn!("[{name}] Bridge script not found: {place}");
        let why = format!("WhatsApp bridge script missing at {place}.");
        refuse(bot, "whatsapp_bridge_missing", &why, false).await?;
        return Ok(false);
    }
    if !exists(&keys).await? {
        tracing::warn!(
            "[{name}] WhatsApp is enabled but not paired (no creds.json at {}). Pair from the dashboard or run `hermes \
             whatsapp`; remove WHATSAPP_ENABLED from your .env to disable.",
            keys.display()
        );
        let why =
            "WhatsApp enabled but not paired — pair from the dashboard or run `hermes whatsapp`.";
        refuse(bot, "whatsapp_not_paired", why, false).await?;
        return Ok(false);
    }
    let missing = "plugins.platforms.whatsapp.adapter:ensure_aiohttp";
    let missing: Option<Tuple<(String, bool)>> = bot.function(missing, ()).await?;
    if let Some(Tuple {
        items: (why, can_help),
    }) = missing
    {
        let why = format!(
            "aiohttp is unavailable ({why}); the WhatsApp bridge client needs it. Run `hermes pm install --extra sms` \
             (it ships aiohttp; `hermes pm repair` for a damaged install), then restart `hermes gateway`."
        );
        tracing::warn!("[{name}] {why}");
        refuse(bot, "whatsapp_aiohttp_missing", &why, can_help).await?;
        return Ok(false);
    }
    tracing::info!("[{name}] Bridge found at {}", bridge.display());
    Ok(true)
}

/// Whether the profile is not the first one of this gateway. Then it has its own port, and it only touches its own
/// bridge.
async fn is_second(bot: &Live<'_>) -> Step<bool> {
    let key = bot
        .known_field::<Truth>("_runtime_status_platform_key")
        .await?;
    Ok(key.unwrap_or_default().0)
}

/// Starts the bridge, or takes the one that runs, and waits until it works.
async fn connect(bot: &Live<'_>) -> Step<bool> {
    let node = "plugins.platforms.whatsapp.adapter:find_node_executable";
    if bot.function::<Value>(node, ["node"]).await?.is_null() {
        let install = json!(Object::name("pm:ensure"));
        match in_thread(bot, install, &["node".into()]).await {
            Err(error) if is_a(bot, &error, &["pm:InstallError"]).await? => {
                refuse(bot, "whatsapp_node_missing", &error.text(), false).await?;
                return Ok(false);
            }
            done => done?,
        };
    }
    let is_second = is_second(bot).await?;
    let mut is_own = false;
    if is_second {
        match own_port(bot).await {
            Err(error)
                if is_a(bot, &error, &["builtins:OSError", "builtins:ValueError"]).await? =>
            {
                let why = format!(
                    "{}. Set platforms.whatsapp.extra.bridge_port to a distinct free port; or stop the process \
                     holding it.",
                    error.text()
                );
                refuse(bot, "whatsapp_bridge_conflict", &why, false).await?;
                return Ok(false);
            }
            owner => is_own = owner?,
        }
    }
    let check = json!(bot.part("_preflight").await?);
    if !is_true(&in_thread(bot, check, &[]).await?) {
        return Ok(false);
    }
    let session: Value = bot.field("_session_path").await?;
    let lock = (
        "whatsapp-session",
        text(bot, &session).await?,
        "WhatsApp session",
    );
    let is_locked = match except(bot.call::<Truth>("_acquire_platform_lock", lock).await)? {
        Ok(Truth(false)) => return Ok(false),
        Ok(Truth(true)) => true,
        Err(error) => {
            let name = name_of(bot).await?;
            tracing::warn!(
                "[{name}] Could not acquire session lock (non-fatal): {}",
                error.text()
            );
            false
        }
    };
    let home: Value = bot.field("_profile_home").await?;
    bot.call::<Value>("_register_lid_mapping_dir", (home, &session))
        .await?;
    let done = match start(bot, is_second, is_own).await {
        Err(error) if !error.is_cancel() => {
            let name = name_of(bot).await?;
            let line = format!("[{name}] Failed to start bridge: {}", error.text());
            log_error(
                bot,
                "plugins.platforms.whatsapp.adapter",
                "error",
                &line,
                &error,
            )
            .await
            .map(|()| false)
        }
        done => done,
    };
    if !bot.field::<Truth>("_running").await?.0 {
        if is_locked {
            bot.call::<Value>("_release_platform_lock", ()).await?;
        }
        bot.call::<Value>("_close_bridge_log", ()).await?;
    }
    done
}

/// Finds the port of the profile, and says whether its own bridge already has it.
async fn own_port(bot: &Live<'_>) -> Step<bool> {
    let home: Value = bot.field("_profile_home").await?;
    let given: Value = bot.call("config.extra.get", ["bridge_port"]).await?;
    let find = "plugins.platforms.whatsapp.bridge_ownership:secondary_bridge_port";
    let port: Value = bot.function(find, (home, given)).await?;
    bot.set("_bridge_port", &port).await?;
    let session: Value = bot.field("_session_path").await?;
    let ask = "plugins.platforms.whatsapp.bridge_ownership:check_secondary_ownership";
    Ok(bot.function::<Value>(ask, (session, port)).await? == "ours")
}

async fn start(bot: &Live<'_>, is_second: bool, is_own: bool) -> Step<bool> {
    let bridge = script(bot).await?;
    let folder = bridge.parent().unwrap_or(Path::new("/"));
    let folder = json!(HermesPath {
        path: folder.into()
    });
    let install = json!(bot.part("_ensure_bridge_deps").await?);
    if !is_true(&in_thread(bot, install, &[folder]).await?) {
        return Ok(false);
    }
    // The folder has the keys of the account, and the log has the code that connects a phone.
    let home: Value = bot.field("_profile_home").await?;
    let session = bot.part("_session_path").await?;
    let close = bot.other("plugins.platforms.whatsapp.adapter:ensure_private_store");
    let mask: i64 = close
        .call_named("", [&session], json!({"home": home}))
        .await?;
    let is_private = json!({"private": mask >= 0});
    let token: Value = bot.call("_mint_bridge_token", ()).await?;
    bot.set("_bridge_token", token).await?;
    let place: HermesPath = session.field("").await?;
    let log = HermesPath {
        path: place.path.with_file_name("bridge.log"),
    };
    let tighten = bot.other("plugins.platforms.whatsapp.adapter:_tighten_bridge_log");
    tighten
        .call_named::<Value>("", [&log], is_private.clone())
        .await?;
    let bridge = HermesPath { path: bridge };
    let may_touch = !is_second || is_own;
    if may_touch
        && bot
            .call::<Truth>("_reuse_running_bridge", [&bridge])
            .await?
            .0
    {
        return Ok(true);
    }
    let port: Value = bot.field("_bridge_port").await?;
    let foreign: Value = bot.field("_foreign_bridge_session").await?;
    if is_true(&foreign) {
        let foreign = text(bot, &foreign).await?;
        let why = format!(
            "Port {port} is already served by a WhatsApp bridge for a different session ({foreign}). Give this \
             profile its own port via platforms.whatsapp.extra.bridge_port (one distinct bridge_port per profile); \
             nothing on port {port} was stopped."
        );
        refuse(bot, "whatsapp_bridge_foreign_session", &why, false).await?;
        return Ok(false);
    }
    if !free(bot, &session, &port, is_second, may_touch).await? {
        return Ok(false);
    }
    let token = bot
        .call_named::<Value>("_mint_bridge_token", (), json!({"rotate": true}))
        .await?;
    bot.set("_bridge_token", token).await?;
    bot.set("_bridge_log", &log).await?;
    let open = bot.other("plugins.platforms.whatsapp.adapter:_open_bridge_log");
    let file = open.make_named("", [log], is_private).await?;
    bot.set("_bridge_log_fh", &file).await?;
    let node = "plugins.platforms.whatsapp.adapter:find_node_executable";
    let node: Value = bot.function(node, ["node"]).await?;
    if node.is_null() {
        let why = "Node.js is no longer available; run `hermes pm install`";
        return Err(HermesError::new("builtins:RuntimeError", why));
    }
    let env = bot.part_of("_bridge_env", ()).await?;
    let mode: Value = bot.function(READ, ("WHATSAPP_MODE", "self-chat")).await?;
    let line = json!([
        node,
        text(bot, &json!(bridge)).await?,
        "--port",
        text(bot, &port).await?,
        "--session",
        text(bot, &json!(place)).await?,
        "--mode",
        mode,
    ]);
    let run = bot.other("plugins.platforms.whatsapp.adapter:_spawn_bridge_process");
    let program = run.make("", (line, file, &env, mask)).await?;
    bot.set("_bridge_process", &program).await?;
    let pid: Value = bot.field("_bridge_process.pid").await?;
    let write = "plugins.platforms.whatsapp.adapter:_write_bridge_pidfile";
    bot.function::<Value>(write, (&session, pid, port.clone()))
        .await?;
    let env: Dict = env.field("").await?;
    let sum = sum_of_settings(bot, &env.0).await?;
    let write = "plugins.platforms.whatsapp.adapter:_write_bridge_fingerprint";
    bot.function::<Value>(write, (&session, sum)).await?;
    if !bot.call::<Truth>("_wait_for_bridge", ()).await?.0 {
        return Ok(false);
    }
    bot.call::<Value>("_attach_to_bridge", [program]).await?;
    bot.call::<Value>("_mark_connected", ()).await?;
    let name = name_of(bot).await?;
    say(bot, &format!("[{name}] Bridge started on port {port}")).await?;
    bot.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

/// Ends an old bridge, so that the port is free. It never ends a program that could belong to somebody else.
async fn free(
    bot: &Live<'_>,
    session: &Live<'_>,
    port: &Value,
    is_second: bool,
    may_touch: bool,
) -> Step<bool> {
    if may_touch {
        let end = Object::name("plugins.platforms.whatsapp.adapter:_kill_stale_bridge_by_pidfile");
        in_thread(bot, json!(end), &[json!(session)]).await?;
    }
    if !is_second {
        let is_unknown = bot.field::<Truth>("_bridge_probe_timed_out").await?.0
            || bot.field::<Truth>("_bridge_holder_unproven").await?.0;
        if is_unknown {
            if bot
                .call::<Truth>("_unidentified_holder_remains", ())
                .await?
                .0
            {
                return Ok(false);
            }
        } else {
            let end = Object::name("plugins.platforms.whatsapp.adapter:_kill_port_process");
            in_thread(bot, json!(end), std::slice::from_ref(port)).await?;
        }
    }
    Ok(bot.call::<Truth>("_wait_bridge_port_free", ()).await?.0)
}

/// Whether a program still has the port that did not say who it is.
async fn is_held(bot: &Live<'_>) -> Step<bool> {
    bot.function::<Value>(SLEEP, [1]).await?;
    let port: Value = bot.field("_bridge_port").await?;
    let list = "plugins.platforms.whatsapp.adapter:_port_listener_pids";
    let no_list = [
        "builtins:OSError",
        "subprocess:SubprocessError",
        "builtins:ValueError",
    ];
    let is_held = match bot.function::<Value>(list, [&port]).await {
        Err(error) if is_a(bot, &error, &no_list).await? => true,
        pids => is_true(&pids?),
    };
    if !is_held {
        return Ok(false);
    }
    if bot.field::<Truth>("_bridge_probe_timed_out").await?.0 {
        let why = format!(
            "Port {port} is held by a process that did not answer /health in time, so Hermes cannot tell whose \
             WhatsApp bridge it is; nothing on port {port} was stopped. Stop that process, or give this profile its \
             own port via platforms.whatsapp.extra.bridge_port."
        );
        refuse(bot, "whatsapp_bridge_unresponsive", &why, true).await?;
    } else {
        let why = format!(
            "Port {port} is held by a WhatsApp bridge (or another process) that cannot prove this session's token, \
             most likely another profile's bridge; nothing on port {port} was stopped. Give this profile its own port \
             via platforms.whatsapp.extra.bridge_port (one distinct bridge_port per profile)."
        );
        refuse(bot, "whatsapp_bridge_foreign_session", &why, false).await?;
    }
    Ok(true)
}

/// Waits for a short time until the old bridge gives the port back.
async fn wait_for_port(bot: &Live<'_>) -> Step<bool> {
    let now = async || bot.function::<f64>("time:monotonic", ()).await;
    let limit = bot.other("plugins.platforms.whatsapp.adapter:_BRIDGE_PORT_FREE_TIMEOUT_S");
    let limit: f64 = limit.field("").await?;
    let end = now().await? + limit;
    let ask = "plugins.platforms.whatsapp.bridge_ownership:port_is_free";
    loop {
        let port: Value = bot.field("_bridge_port").await?;
        if bot.function::<Truth>(ask, [&port]).await?.0 {
            return Ok(true);
        }
        if now().await? < end {
            bot.function::<Value>(SLEEP, [0.2]).await?;
            continue;
        }
        let list = "plugins.platforms.whatsapp.adapter:_port_listener_pids";
        let pids = except(bot.function::<Value>(list, [&port]).await)?.unwrap_or_default();
        let pids = if is_true(&pids) {
            text(bot, &pids).await?
        } else {
            "unknown".into()
        };
        let why = format!(
            "Port {port} is still held by PID(s) {pids} after the previous bridge was stopped and {limit:.0}s of \
             waiting; no new bridge was spawned. Stop the holder, or set platforms.whatsapp.extra.bridge_port to a \
             free port."
        );
        refuse(bot, "whatsapp_bridge_port_busy", &why, true).await?;
        return Ok(false);
    }
}

/// Ends the bridge and closes all connections to it. A bridge that another program started goes on.
async fn disconnect(bot: &Live<'_>) -> Step<()> {
    // The bridge ends now, and nobody may take that for a fault.
    bot.set("_shutting_down", true).await?;
    let name = name_of(bot).await?;
    let program = bot.child("_bridge_process").await?;
    if let Some(program) = &program {
        if let Err(error) = except(end(bot, program).await)? {
            say(
                bot,
                &format!("[{name}] Error stopping bridge: {}", error.text()),
            )
            .await?;
        }
        let is_windows = bot.other("plugins.platforms.whatsapp.adapter:_IS_WINDOWS");
        if !is_windows.field::<Truth>("").await?.0
            && !program.call::<Value>("poll", ()).await?.is_null()
        {
            let pid: Value = program.field("pid").await?;
            let free = "plugins.platforms.whatsapp.adapter:release_process_group_once_empty";
            bot.other(free)
                .call_named::<Value>("", [pid], json!({"timeout": 0}))
                .await?;
        }
    } else {
        say(
            bot,
            &format!("[{name}] Disconnecting (external bridge left running)"),
        )
        .await?;
    }
    if program.is_some() || !is_second(bot).await? {
        let session: Value = bot.field("_session_path").await?;
        let note = bot
            .other("operator:truediv")
            .call::<Value>("", (session, "bridge.pid"))
            .await?;
        let forget = "plugins.platforms.whatsapp.adapter:_unlink_quietly";
        bot.function::<Value>(forget, [note]).await?;
    }
    let cancel = bot.other("plugins.platforms.whatsapp.adapter:cancel_task");
    let task = bot.later("__getattribute__", ["_poll_task"]).await?;
    cancel.call::<Value>("", [task]).await?;
    if let Some(session) = bot.child("_http_session").await?
        && session.is_true().await?
        && !session.field::<Truth>("closed").await?.0
    {
        session.call::<Value>("close", ()).await?;
    }
    for field in ["_poll_task", "_http_session", "_bridge_process"] {
        bot.set(field, Value::Null).await?;
    }
    for step in [
        "_release_platform_lock",
        "_mark_disconnected",
        "_close_bridge_log",
    ] {
        bot.call::<Value>(step, ()).await?;
    }
    say(bot, &format!("[{name}] Disconnected")).await
}

async fn end(bot: &Live<'_>, program: &Live<'_>) -> Step<()> {
    let end = async |is_hard: bool| {
        let named = json!({"force": is_hard});
        bot.call_named::<Value>("_terminate_bridge", (), named)
            .await
    };
    end(false).await?;
    bot.function::<Value>(SLEEP, [1]).await?;
    if !program.call::<Value>("poll", ()).await?.is_null() {
        return Ok(());
    }
    end(true).await?;
    // The end takes a moment. A new start at once would not get the port.
    let limit = bot.other("plugins.platforms.whatsapp.adapter:_SIGTERM_GRACE_S");
    let limit: Value = limit.field("").await?;
    let wait = json!(program.part("wait").await?);
    match in_thread(bot, wait, &[limit]).await {
        Err(error) if is_a(bot, &error, &["subprocess:TimeoutExpired"]).await? => Ok(()),
        done => done.map(drop),
    }
}
