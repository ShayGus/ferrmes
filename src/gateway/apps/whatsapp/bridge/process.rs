//! The program of the bridge: its number, its files in the folder of the session, its log, and how an old one ends.
//!
//! A number of a program can go to another program at any time. So nothing here ends a program that cannot show that
//! it is a bridge.

use std::{fs, os::unix::fs::PermissionsExt, path::Path};

use base16ct::lower;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::gateway::{
    access::ask::is_a,
    apps::kit::read_text,
    commands::step::{Step, except},
    delivery::python_text::lines,
    pattern::{Pattern, group},
    python::{integer, number, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Dict, HermesPath, Object, Truth, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "plugins.platforms.whatsapp.adapter:_safe_ints",
        &[],
        |call, tokens: Vec<String>| tokens
            .iter()
            .filter_map(|word| integer(word))
            .collect::<Vec<_>>()
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_listener_pids_on_port",
        |call, port: i64| async { listeners(&Live::name(call, MODULE), port).await }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_port_listener_pids",
        |call, port: Value| async {
            let near = Live::name(call, MODULE);
            let list = if near.field::<Truth>("").await?.0 {
                "plugins.platforms.whatsapp.adapter:_windows_listener_pids"
            } else {
                "plugins.platforms.whatsapp.adapter:_listener_pids_on_port"
            };
            near.function::<Value>(list, [port]).await
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_pid_looks_like_node_bridge",
        |call, pid: Value| async {
            let near = Live::name(call, MODULE);
            let is_node = is_node(&near, &pid).await;
            Ok(except(is_node)?.unwrap_or(false))
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_pids_alive",
        |call, pids: Vec<Value>| async { alive(&Live::name(call, MODULE), pids).await }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_wait_pids_exit",
        |call, pids: Vec<Value>, timeout: Option<f64>| async {
            wait_for_end(&Live::name(call, MODULE), pids, timeout).await
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_kill_port_process",
        &["plugins.platforms.whatsapp.adapter:_IS_WINDOWS"],
        |call, port: Value| async {
            if call.need::<Truth>(MODULE).unwrap_or_default().0 {
                return Err(for_python());
            }
            free_port(&Live::name(call, MODULE), &port).await
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_bridge_pid_is_ours",
        |call, pid: Value, expected_start: Value| async {
            is_ours(&Live::name(call, MODULE), &pid, &expected_start).await
        }
    ),
    plain!(
        "plugins.platforms.whatsapp.adapter:_unlink_quietly",
        &[],
        |call, path: HermesPath| forget(&path.path)
    )
    .alone(),
    plain!(
        "plugins.platforms.whatsapp.adapter:_read_bridge_pidfile",
        &[],
        |call, session_path: HermesPath| Tuple {
            items: Note::read(&session_path.path).map_or((None, None, None), |note| {
                (Some(note.number), note.start, note.port)
            })
        }
    )
    .alone(),
    flow!(
        "plugins.platforms.whatsapp.adapter:_kill_stale_bridge_by_pidfile",
        |call, session_path: HermesPath| async {
            end_old(&Live::name(call, MODULE), &session_path.path).await
        }
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_write_bridge_pidfile",
        |call, session_path: HermesPath, pid: i64, port: Option<i64>| async {
            write_note(&Live::name(call, MODULE), &session_path.path, pid, port).await
        }
    )
    .alone(),
    flow!(
        "plugins.platforms.whatsapp.adapter:_spawn_bridge_process",
        |call| async {
            let near = Live::name(call, MODULE);
            let nothing = near.other("plugins.platforms.whatsapp.adapter:subprocess.DEVNULL");
            let flags = "plugins.platforms.whatsapp.adapter:windows_detach_flags";
            let log = near.given("log_fh");
            let named = json!({
                "purpose": "whatsapp-bridge", "stdin": nothing, "stdout": log, "stderr": log,
                "env": near.given("env"), "creationflags": near.function::<Value>(flags, ()).await?,
                "umask": near.given("umask"),
            });
            let start = near.other("plugins.platforms.whatsapp.adapter:spawn_owned");
            start.make_named("", [near.given("argv")], named).await
        }
    ),
    plain!(
        "plugins.platforms.whatsapp.adapter:_tighten_bridge_log",
        &[],
        |call, path: HermesPath, private: Truth| {
            if private.0 {
                // The log can be missing, and then there is nothing to hide.
                fs::set_permissions(&path.path, fs::Permissions::from_mode(ONLY_OWNER)).ok();
            }
        }
    )
    .alone(),
    flow!(
        "plugins.platforms.whatsapp.adapter:_open_bridge_log",
        &[LARGE_LOG],
        |call, path: HermesPath, private: Truth| async {
            if let Some(most) = call.need(LARGE_LOG) {
                rotate(&path.path, most);
            }
            // Python gives the open file to the bridge, so Python opens it.
            let near = Live::name(call, MODULE);
            let opener = Object::name("plugins.platforms.whatsapp.adapter:_owner_only_opener");
            let opener = private.0.then_some(opener);
            let named = json!({"encoding": "utf-8", "opener": opener});
            near.other("builtins:open")
                .make_named("", (path, "a"), named)
                .await
        }
    ),
    plain!(
        "plugins.platforms.whatsapp.adapter:_bridge_config_fingerprint",
        &["plugins.platforms.whatsapp.adapter:_BRIDGE_CONSUMED_ENV"],
        |call, bridge_env: Dict, package_hash: String| {
            let keys = call.need::<Tuple<Vec<String>>>(
                "plugins.platforms.whatsapp.adapter:_BRIDGE_CONSUMED_ENV",
            )?;
            settings_sum(&bridge_env.0, &package_hash, &keys.items)
        }
    ),
    plain!(
        "plugins.platforms.whatsapp.adapter:_write_bridge_fingerprint",
        &[],
        |call, session_path: HermesPath, fingerprint: String| {
            // Without this note the next gateway starts a new bridge.
            fs::write(session_path.path.join(SUM_FILE), fingerprint).ok();
        }
    )
    .alone(),
    plain!(
        "plugins.platforms.whatsapp.adapter:_fmt_uptime",
        &[],
        |call, seconds: Value| time_of(&seconds)
    ),
    flow!(
        "plugins.platforms.whatsapp.adapter:_terminate_bridge_process",
        &["plugins.platforms.whatsapp.adapter:_IS_WINDOWS"],
        |call, force: Truth| async {
            if call.need::<Truth>(MODULE).unwrap_or_default().0 {
                return Err(for_python());
            }
            end_all(&Live::argument(call, "proc"), force.0).await
        }
    ),
    plain!(
        "plugins.platforms.whatsapp.adapter:_file_content_hash",
        &[],
        |call, path: HermesPath| sum_of_file(&path.path)
    )
    .alone(),
    plain!(
        "plugins.platforms.whatsapp.adapter:_bridge_source_hash",
        &[],
        |call, bridge_path: HermesPath| code_sum(&bridge_path.path)
    )
    .alone(),
    flow!(
        "plugins.platforms.whatsapp.adapter:_cache_dirs",
        |call| async {
            let near = Live::name(call, MODULE);
            let mut items = Vec::new();
            for kind in ["image", "audio", "video", "document"] {
                let folder = format!("gateway.platforms.base:get_{kind}_cache_dir");
                items.push(near.function::<Value>(&folder, ()).await?);
            }
            Ok(Tuple { items })
        }
    ),
];

const MODULE: &str = "plugins.platforms.whatsapp.adapter:_IS_WINDOWS";
const NOTE: &str = "bridge.pid";
pub(super) const SUM_FILE: &str = "bridge.env-fingerprint";
const ONLY_OWNER: u32 = 0o600;
/// The log of an older start stays beside the new one from this size.
const LARGE_LOG: &str = "plugins.platforms.whatsapp.adapter:_BRIDGE_LOG_ROTATE_BYTES";

/// The first 16 letters of a checksum.
fn short(sum: &[u8]) -> String {
    lower::encode_string(&sum[..8])
}

/// The checksum of a file, or an empty text when nobody can read it.
pub(super) fn sum_of_file(path: &Path) -> String {
    fs::read(path).map_or_else(|_| String::new(), |content| short(&Sha256::digest(content)))
}

/// The checksum of the code of the bridge, as `bridge.js` makes it. The part that asks for the token counts too, so a
/// bridge with old code there does not go on.
pub(super) fn code_sum(bridge: &Path) -> String {
    let mut sum = Sha256::new();
    for path in [bridge.to_owned(), bridge.with_file_name("bridge_auth.js")] {
        let (Some(name), Ok(content)) = (path.file_name(), fs::read(&path)) else {
            return String::new();
        };
        sum.update(name.as_encoded_bytes());
        sum.update(b"\0");
        sum.update(content);
        sum.update(b"\0");
    }
    short(&sum.finalize())
}

/// The checksum of all that a bridge reads only at its start: its variables and its packages.
pub(super) fn settings_sum(env: &Map<String, Value>, packages: &str, keys: &[String]) -> String {
    let mut sum = Sha256::new();
    sum.update(b"package.json\0");
    sum.update(packages);
    sum.update(b"\0");
    for key in keys {
        sum.update(key);
        // An empty variable is not the same as none: it means no words before each answer.
        match env.get(key) {
            Some(value) => {
                sum.update(b"\x01");
                sum.update(str_of(value));
            }
            None => sum.update(b"\0"),
        }
        sum.update(b"\0");
    }
    short(&sum.finalize())
}

fn rotate(path: &Path, most: u64) {
    if fs::metadata(path).is_ok_and(|log| log.len() > most) {
        let mut old = path.as_os_str().to_owned();
        old.push(".1");
        // When it does not work, the bridge goes on with the same file.
        fs::rename(path, old).ok();
    }
}

/// `2d 16h` for the seconds since the start, or an empty text when nobody knows them.
pub(super) fn time_of(seconds: &Value) -> String {
    let seconds = match seconds {
        Value::String(text) => strip(text).parse().ok(),
        other => number(other),
    };
    let Some(seconds) = seconds.filter(|seconds: &f64| seconds.is_finite()) else {
        return String::new();
    };
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a time since a start is small"
    )]
    let seconds = (seconds as i64).max(0);
    let (days, hours) = (seconds / 86_400, seconds % 86_400 / 3_600);
    let minutes = seconds % 3_600 / 60;
    if days > 0 {
        format!("{days}d {hours}h")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m")
    } else {
        format!("{seconds}s")
    }
}

/// What the gateway writes about a bridge that it starts.
pub(super) struct Note {
    number: i64,
    /// When the program started, as the kernel says it. With this nobody takes another program for the bridge.
    start: Option<i64>,
    port: Option<i64>,
}

impl Note {
    fn read(session: &Path) -> Option<Self> {
        let text = read_text(&session.join(NOTE)).ok()?;
        let mut lines = text.split('\n').map(strip);
        let number = integer(lines.next()?)?;
        let mut more = lines.map(|line| (!line.is_empty()).then(|| integer(line)));
        let mut next = || match more.next().flatten() {
            Some(None) => Err(()),
            other => Ok(other.flatten()),
        };
        Some(Self {
            number,
            start: next().ok()?,
            port: next().ok()?,
        })
    }
}

fn forget(path: &Path) {
    // A file that is already away is fine too.
    fs::remove_file(path).ok();
}

async fn write_note(near: &Live<'_>, session: &Path, pid: i64, port: Option<i64>) -> Step<()> {
    let start: Value = near
        .function("gateway.status:get_process_start_time", [pid])
        .await?;
    let mut text = pid.to_string();
    if !start.is_null() {
        text.extend(["\n", &str_of(&start)]);
        if let Some(port) = port {
            text.extend(["\n", &port.to_string()]);
        }
    }
    fs::write(session.join(NOTE), text).ok();
    Ok(())
}

/// The programs that listen on the port, and never the ones that only talk to it.
async fn listeners(near: &Live<'_>, port: i64) -> Step<Vec<i64>> {
    let args = ["lsof", "-ti", &format!("tcp:{port}"), "-sTCP:LISTEN"];
    if let Some(text) = output(near, &args).await? {
        let found: Vec<_> = lines(strip(&text))
            .into_iter()
            .filter_map(integer)
            .collect();
        if !found.is_empty() {
            return Ok(found);
        }
    }
    let args = ["ss", "-ltnHp", &format!("sport = :{port}")];
    if let Some(text) = output(near, &args).await? {
        let number = Pattern::new(r"pid=(\d+)", "");
        let found = number
            .all(&text)
            .filter_map(|found| integer(group(&found, 1)?));
        let found: Vec<_> = found.collect();
        if !found.is_empty() {
            return Ok(found);
        }
    }
    // The image of Hermes has neither of the two programs.
    Ok(except(known_listeners(near, port).await)?.unwrap_or_default())
}

/// A `namedtuple` of Python.
#[derive(Deserialize)]
struct Named<T> {
    #[serde(rename = "f")]
    fields: T,
}

/// A connection of the network, as `psutil` tells it.
#[derive(Deserialize)]
struct Connection {
    laddr: Value,
    status: Value,
    pid: Option<i64>,
}

async fn known_listeners(near: &Live<'_>, port: i64) -> Step<Vec<i64>> {
    let named = json!({"kind": "tcp"});
    let all = near.other("psutil:net_connections");
    let all = all.part_of_named("", (), named).await?;
    let all: Vec<Named<Connection>> = all.field("").await?;
    let listens: Value = near.other("psutil:CONN_LISTEN").field("").await?;
    let mut found = Vec::new();
    for Named { fields } in all {
        if fields.status == listens && fields.laddr["f"]["port"] == port {
            found.extend(fields.pid.filter(|pid| *pid != 0));
        }
    }
    Ok(found)
}

/// What a program writes, or nothing if this computer does not have it.
async fn output(near: &Live<'_>, args: &[&str]) -> Step<Option<String>> {
    let named = json!({
        "timeout": 5, "check": false, "capture_output": true, "text": true, "encoding": "utf-8",
        "errors": "replace", "stdin": near.other("plugins.platforms.whatsapp.adapter:subprocess.DEVNULL"),
    });
    let run = near.other("plugins.platforms.whatsapp.adapter:subprocess.run");
    match run.part_of_named("", [args], named).await {
        Err(error) if is_a(near, &error, &["builtins:FileNotFoundError"]).await? => Ok(None),
        result => result?.field("stdout").await.map(Some),
    }
}

async fn is_node(near: &Live<'_>, pid: &Value) -> Step<bool> {
    let program = near.other("psutil:Process").part_of("", [pid]).await?;
    let name: Option<String> = program.call("name", ()).await?;
    if name.unwrap_or_default().to_lowercase().contains("node") {
        return Ok(true);
    }
    let words: Option<Vec<String>> = program.call("cmdline", ()).await?;
    let line = words.unwrap_or_default().join(" ").to_lowercase();
    Ok(line.split(' ').next().unwrap_or_default().contains("node"))
}

/// The programs that still run.
async fn alive(near: &Live<'_>, pids: Vec<Value>) -> Step<Vec<Value>> {
    let mut alive = Vec::new();
    for pid in pids {
        if near
            .function::<Truth>("gateway.status:_pid_exists", [&pid])
            .await?
            .0
        {
            alive.push(pid);
        }
    }
    Ok(alive)
}

/// Waits until the programs ended, and gives the ones that still run after the time.
async fn wait_for_end(near: &Live<'_>, pids: Vec<Value>, limit: Option<f64>) -> Step<Vec<Value>> {
    let limit = match limit {
        Some(limit) => limit,
        None => {
            near.other("plugins.platforms.whatsapp.adapter:_SIGTERM_GRACE_S")
                .field("")
                .await?
        }
    };
    let now = async || near.function::<f64>("time:monotonic", ()).await;
    let end = now().await? + limit;
    let list = async |pids: Vec<Value>| {
        let ask = "plugins.platforms.whatsapp.adapter:_pids_alive";
        near.function::<Vec<Value>>(ask, [pids]).await
    };
    let mut left = list(pids.clone()).await?;
    while !left.is_empty() && now().await? < end {
        near.function::<Value>("time:sleep", [0.1]).await?;
        left = list(pids.clone()).await?;
    }
    Ok(left)
}

async fn wait(near: &Live<'_>, pids: &[Value], limit: Option<f64>) -> Step<Vec<Value>> {
    let wait = near.other("plugins.platforms.whatsapp.adapter:_wait_pids_exit");
    match limit {
        Some(limit) => wait.call_named("", [pids], json!({"timeout": limit})).await,
        None => wait.call("", [pids]).await,
    }
}

/// Sends a signal to a program. It says whether the signal went out.
async fn signal(near: &Live<'_>, pid: &Value, signal: &str) -> Step<bool> {
    let signal = near.other(signal);
    let kill = "plugins.platforms.whatsapp.adapter:os.kill";
    match near.function::<Value>(kill, (pid, signal)).await {
        Err(error) if is_a(near, &error, &["builtins:OSError"]).await? => Ok(false),
        result => result.map(|_| true),
    }
}

const TERM: &str = "plugins.platforms.whatsapp.adapter:signal.SIGTERM";
const KILL: &str = "plugins.platforms.whatsapp.adapter:_SIGKILL";

async fn looks_like_bridge(near: &Live<'_>, pid: &Value) -> Step<bool> {
    let ask = "plugins.platforms.whatsapp.adapter:_pid_looks_like_node_bridge";
    Ok(near.function::<Truth>(ask, [pid]).await?.0)
}

/// Ends each bridge that listens on the port. A bridge can need some seconds for its end, and until then a new one
/// could not use the port.
async fn free_port(near: &Live<'_>, port: &Value) -> Step<()> {
    let mut told = Vec::new();
    let tell = async {
        let list = "plugins.platforms.whatsapp.adapter:_port_listener_pids";
        let pids: Vec<Value> = near.function(list, [port]).await?;
        for pid in pids {
            let is_right = pid.as_i64().is_none_or(|pid| pid > 0);
            if !is_right || !looks_like_bridge(near, &pid).await? {
                tracing::warn!(
                    "[whatsapp] Not killing PID {pid} on port {port}: process is not a node bridge (or identity \
                     unverifiable)"
                );
            } else if signal(near, &pid, TERM).await? {
                told.push(pid);
            }
        }
        Ok(())
    };
    except(tell.await)?.ok();
    if told.is_empty() {
        return Ok(());
    }
    let left = wait(near, &told, None).await?;
    for pid in &left {
        if !looks_like_bridge(near, pid).await? {
            tracing::warn!(
                "[whatsapp] Not SIGKILLing PID {pid} on port {port}: identity no longer verifiable"
            );
        } else if signal(near, pid, KILL).await? {
            tracing::warn!(
                "[whatsapp] SIGKILLed node bridge PID {pid} on port {port} after it ignored SIGTERM"
            );
        }
    }
    wait(near, &left, Some(1.0)).await.map(drop)
}

/// Whether the program with this number is still the one that started at this time. Without the time nobody can say
/// it: a program that only shows the log has the same folder in its command.
async fn is_ours(near: &Live<'_>, pid: &Value, start: &Value) -> Step<bool> {
    if !near
        .function::<Truth>("gateway.status:_pid_exists", [pid])
        .await?
        .0
        || start.is_null()
    {
        return Ok(false);
    }
    let now: Value = near
        .function("gateway.status:get_process_start_time", [pid])
        .await?;
    Ok(now == *start)
}

/// Ends the bridge that an earlier gateway left in this folder.
async fn end_old(near: &Live<'_>, session: &Path) -> Step<()> {
    let file = session.join(NOTE);
    if !file.exists() {
        return Ok(());
    }
    let Some(note) = Note::read(session) else {
        forget(&file);
        return Ok(());
    };
    let (pid, start) = (json!(note.number), json!(note.start));
    let ask = "plugins.platforms.whatsapp.adapter:_bridge_pid_is_ours";
    let is_ours =
        async || Ok::<_, HermesError>(near.function::<Truth>(ask, (&pid, &start)).await?.0);
    if is_ours().await? {
        if signal(near, &pid, TERM).await? {
            tracing::info!("[whatsapp] Killed stale bridge PID {pid} from pidfile");
        }
        let pids = std::slice::from_ref(&pid);
        if !wait(near, pids, None).await?.is_empty() && is_ours().await? {
            if signal(near, &pid, KILL).await? {
                tracing::warn!(
                    "[whatsapp] SIGKILLed stale bridge PID {pid} after it ignored SIGTERM"
                );
            }
            // It can hold the connection of this session on another port.
            wait(near, pids, Some(1.0)).await?;
        }
    } else if near
        .function::<Truth>("gateway.status:_pid_exists", [&pid])
        .await?
        .0
    {
        let reason = if note.start.is_none() {
            "legacy pidfile lacks a start-time fingerprint and cmdline substring evidence can name a stranger"
        } else {
            "it is no longer the bridge (recycled onto an unrelated process)"
        };
        tracing::warn!(
            "[whatsapp] Not killing pidfile PID {pid}: {reason}; skipping to avoid killing a stranger."
        );
    }
    forget(&file);
    Ok(())
}

/// Ends the bridge and all programs that it started.
async fn end_all(program: &Live<'_>, is_hard: bool) -> Step<()> {
    let end = if is_hard { "kill" } else { "terminate" };
    let gone = "psutil:NoSuchProcess";
    let is_gone = async |done: Result<(), HermesError>| match done {
        Err(error) if is_a(program, &error, &[gone]).await? => Ok(()),
        done => done,
    };
    let work = async {
        let pid: Value = program.field("pid").await?;
        let parent = program.other("psutil:Process").part_of("", [pid]).await?;
        let named = json!({"recursive": true});
        let children = parent.part_of_named("children", (), named).await?;
        for index in 0..children.length().await? {
            if let Some(child) = children.item(index).await? {
                is_gone(child.call::<Value>(end, ()).await.map(drop)).await?;
            }
        }
        parent.call::<Value>(end, ()).await.map(drop)
    };
    is_gone(work.await).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_of_a_bridge_has_up_to_three_lines() {
        let folder = tempfile::tempdir().unwrap();
        let read = |text: &str| {
            fs::write(folder.path().join(NOTE), text).unwrap();
            Note::read(folder.path()).map(|note| (note.number, note.start, note.port))
        };
        assert_eq!(read("12"), Some((12, None, None)));
        assert_eq!(read("12\n34\n3000\n"), Some((12, Some(34), Some(3000))));
        assert_eq!(read("12\n\n3000"), Some((12, None, Some(3000))));
        assert_eq!(read("12\nx"), None);
        assert_eq!(read(""), None);
    }

    #[test]
    fn the_time_since_the_start_is_short() {
        for (seconds, text) in [
            (json!(230_400), "2d 16h"),
            (json!("3660"), "1h 1m"),
            (json!(61.5), "1m"),
            (json!(-3), "0s"),
            (json!(null), ""),
            (json!("x"), ""),
        ] {
            assert_eq!(time_of(&seconds), text);
        }
    }

    /// The sums come from `_bridge_config_fingerprint` of Hermes.
    #[test]
    fn an_empty_variable_is_not_the_same_as_none() {
        let keys = ["A".to_owned(), "B".to_owned()];
        let sum = |env: Value| settings_sum(env.as_object().unwrap(), "abc", &keys);
        assert_ne!(sum(json!({"A": ""})), sum(json!({})));
        assert_eq!(sum(json!({"A": "", "B": "x"})), "7d4c3f2236723fe7");
    }
}
