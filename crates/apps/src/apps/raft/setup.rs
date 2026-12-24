//! The settings of the app, the start and the end of the bot, the program of Raft beside it, and what Hermes must know
//! about Raft.

use std::{
    net::{Ipv4Addr, SocketAddr, TcpStream},
    time::Duration,
};

use serde_json::{Value, json};

use super::HERE;
use crate::{
    apps::kit::{Fields, constructor, extra_of, new, platform},
    apps::text::text_of,
    commands::step::{Step, except, is_a, log_error},
    python::{str_of, strip},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Dict, Object, Truth, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.raft.adapter:_resolve_raft_profile",
        |call| async { profile(&Live::name(call, RAFT_PROFILE)).await }
    ),
    flow!(
        "plugins.platforms.raft.adapter:check_raft_requirements",
        |call| async {
            let find = Live::name(call, "plugins.platforms.raft.adapter:shutil.which");
            let program: Value = find.call("", ["raft"]).await?;
            Ok(is_true(&program))
        }
    ),
    constructor!(
        "plugins.platforms.raft.adapter:RaftAdapter.__init__",
        platform("raft"),
        |me| fields(me)
    ),
    flow!(
        "plugins.platforms.raft.adapter:RaftAdapter.connect",
        |call| async { connect(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.raft.adapter:RaftAdapter.disconnect",
        |call| async {
            let me = Live::argument(call, "self");
            me.call::<Value>("_stop_bridge", ()).await?;
            if let Some(server) = me.child("_runner").await?
                && server.is_true().await?
            {
                server.call::<Value>("cleanup", ()).await?;
                me.set("_runner", Value::Null).await?;
            }
            let bots = me.other(&format!("{HERE}_ACTIVE_ADAPTERS"));
            bots.call::<Value>("discard", [&me]).await?;
            me.call::<Value>("_mark_disconnected", ()).await?;
            tracing::info!("[raft] Disconnected");
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.raft.adapter:RaftAdapter._spawn_bridge",
        |call, port: Value| async { start(&Live::argument(call, "self"), &port).await }
    ),
    flow!(
        "plugins.platforms.raft.adapter:RaftAdapter._stop_bridge",
        |call| async { stop(&Live::argument(call, "self")).await }
    ),
    flow!(
        "plugins.platforms.raft.adapter:RaftAdapter._authorized",
        |call| async {
            let me = Live::argument(call, "self");
            let name = me.other(&format!("{HERE}BRIDGE_TOKEN_HEADER"));
            let given: Value = me.given("request").call("headers.get", (name, "")).await?;
            let args = (given, me.given("self._bridge_token"));
            me.function::<bool>(&format!("{HERE}secrets_match"), args)
                .await
        }
    ),
    flow!(
        "plugins.platforms.raft.adapter:_is_connected",
        |call| async {
            let extra = extra_of(&Live::argument(call, "config")).await?;
            let has = |name: &str| extra.get(name).is_some_and(is_true);
            Ok(has("enabled") || has("bridge_token"))
        }
    ),
    flow!(
        "plugins.platforms.raft.adapter:_env_enablement",
        |call| async {
            let name: Value = Live::name(call, RAFT_PROFILE).call("", ()).await?;
            Ok(is_true(&name).then(|| json!({"enabled": true})))
        }
    ),
    flow!("plugins.platforms.raft.adapter:register", |call| async {
        register(&Live::argument(call, "ctx")).await
    }),
];

/// Gives the name of the profile at Raft.
const RAFT_PROFILE: &str = "plugins.platforms.raft.adapter:_resolve_raft_profile";
const HOST: &str = "127.0.0.1";
const PATH: &str = "/wake";

/// The name of the profile at Raft for this profile of Hermes. The environment of the program belongs to the first
/// profile, so another profile has only its own file.
async fn profile(any: &Live<'_>) -> Step<String> {
    let scoped: Truth = any.function(&format!("{HERE}_profile_scoped"), ()).await?;
    let name: Value = if scoped.0 {
        let read = any.function("agent.secret_scope:get_secret", ["RAFT_PROFILE"]);
        except(read.await)?.unwrap_or_default()
    } else {
        any.function(&format!("{HERE}os.environ.get"), ("RAFT_PROFILE", ""))
            .await?
    };
    Ok(strip(&text_of(Some(&name))).to_owned())
}

async fn fields(me: &Live<'_>) -> Step<Fields> {
    let extra = extra_of(&me.given("config")).await?;
    let word = |name: &str, usual: &str| extra.get(name).map_or_else(|| usual.to_owned(), str_of);
    let or = |text: String, usual: &str| {
        if text.is_empty() {
            usual.to_owned()
        } else {
            text
        }
    };
    let number = async |name: &str, usual: u32| {
        let value = extra.get(name).cloned().unwrap_or(usual.into());
        me.function::<Value>("builtins:int", [value]).await
    };
    let mut all = Fields::default();
    all.set("_host", word("host", HOST));
    all.set("_port", number("port", 0).await?);
    let path = or(strip(&text_of(extra.get("path"))).to_owned(), PATH);
    let slash = if path.starts_with('/') { "" } else { "/" };
    all.set("_path", format!("{slash}{path}"));
    // Without a word here the bot makes a new one at its start.
    all.set(
        "_bridge_token",
        strip(&text_of(extra.get("bridge_token"))).to_owned(),
    );
    let session = or(text_of(extra.get("runtime_session")), "default");
    all.set("_runtime_session", session);
    all.set("_max_body_bytes", number("max_body_bytes", 16_384).await?);
    all.all(["_runner", "_bridge_process"], &Value::Null);
    all.set("_activity_queue", new(&format!("{HERE}ActivityQueue")));
    Ok(all)
}

/// Whether another program has this port already.
fn is_taken(port: u16) -> bool {
    let place = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    TcpStream::connect_timeout(&place, Duration::from_secs(1)).is_ok()
}

/// Starts the web server that the program of Raft calls, and then this program.
async fn connect(me: &Live<'_>) -> Step<bool> {
    if me.field::<String>("_bridge_token").await?.is_empty() {
        let word: String = me
            .function(&format!("{HERE}secrets.token_hex"), [32])
            .await?;
        me.set("_bridge_token", word).await?;
        tracing::info!("[raft] Auto-generated bridge token");
    }
    let size = json!({"client_max_size": me.given("self._max_body_bytes")});
    let app = me.other(&format!("{HERE}web.Application"));
    let app = app.part_of_named("", (), size).await?;
    let path: Value = me.field("_path").await?;
    for (add, path, answer) in [
        ("add_get", json!("/health"), "_handle_health"),
        ("add_post", path.clone(), "_handle_wake"),
        ("add_post", json!("/activity"), "_handle_activity"),
        (
            "add_get",
            json!("/activity/drain"),
            "_handle_activity_drain",
        ),
    ] {
        let answer = me.part(answer).await?;
        app.make(&format!("router.{add}"), (path, answer)).await?;
    }
    let port: u16 = me.field("_port").await?;
    if port != 0 && is_taken(port) {
        tracing::error!(
            "[raft] Port {port} already in use. Set platforms.raft.extra.port in config"
        );
        return Ok(false);
    }
    let server = me.other(&format!("{HERE}web.AppRunner"));
    let server = server.part_of("", [app]).await?;
    me.set("_runner", &server).await?;
    server.call::<Value>("setup", ()).await?;
    let host: Value = me.field("_host").await?;
    let listener = me.other(&format!("{HERE}web.TCPSite"));
    let listener = listener.part_of("", (&server, &host, port)).await?;
    listener.call::<Value>("start", ()).await?;
    let mut own = port;
    if port == 0 {
        // The computer took a port that is free.
        let places: Vec<Tuple<Vec<Value>>> = server.field("addresses").await?;
        let place = places
            .first()
            .and_then(|place| place.items.get(1)?.as_u64());
        own = place.and_then(|port| u16::try_from(port).ok()).unwrap_or(0);
    }
    me.call::<Value>("_mark_connected", ()).await?;
    let bots = me.other(&format!("{HERE}_ACTIVE_ADAPTERS"));
    bots.call::<Value>("add", [me]).await?;
    let (host, path) = (str_of(&host), str_of(&path));
    tracing::info!("[raft] Raft channel listening on {host}:{own}{path}");
    me.call::<Value>("_spawn_bridge", [own]).await?;
    me.call::<Value>("_wire_plugin_handlers", [Value::Null])
        .await?;
    Ok(true)
}

/// Starts the program of Raft. It calls the bot when new messages wait.
async fn start(me: &Live<'_>, port: &Value) -> Step<()> {
    let program: Value = me
        .function(&format!("{HERE}shutil.which"), ["raft"])
        .await?;
    if !is_true(&program) {
        tracing::warn!(
            "[raft] raft CLI not found in PATH; bridge not spawned — wake-only polling mode"
        );
        return Ok(());
    }
    let name: String = me.function(RAFT_PROFILE, ()).await?;
    if name.is_empty() {
        tracing::warn!("[raft] RAFT_PROFILE not set; bridge not spawned");
        return Ok(());
    }
    let (host, path): (Value, Value) = (me.field("_host").await?, me.field("_path").await?);
    let address = format!("http://{}:{}{}", str_of(&host), str_of(port), str_of(&path));
    let command = json!([
        program,
        "--profile",
        name,
        "agent",
        "bridge",
        "--wake-adapter",
        "wake-channel",
        "--wake-channel-endpoint",
        address
    ]);
    // The program gets its own word and no key of Hermes.
    let Dict(mut around) = me
        .function("terminal_backends.local:hermes_subprocess_env", ())
        .await?;
    around.insert("RAFT_PROFILE".to_owned(), name.clone().into());
    let token: Value = me.field("_bridge_token").await?;
    around.insert("RAFT_CHANNEL_TOKEN".to_owned(), token);
    // The login of the program is in the folder of the person.
    let home = around.get("HERMES_REAL_HOME").cloned().unwrap_or_default();
    around.insert("HOME".to_owned(), home);
    let named = json!({
        "purpose": "raft-bridge", "env": around, "stdin": me.other("subprocess:DEVNULL"),
    });
    let work = async {
        // The program ends together with the gateway, also after a crash.
        let start = me.other(&format!("{HERE}spawn_owned"));
        let program = start.part_of_named("", [command], named).await?;
        me.set("_bridge_process", &program).await?;
        let id: Value = program.field("pid").await?;
        let id = str_of(&id);
        tracing::info!("[raft] Spawned bridge pid={id} profile={name} endpoint={address}");
        Step::Ok(())
    };
    if let Err(error) = except(work.await)? {
        let what = "[raft] Failed to spawn bridge";
        log_error(me, HERE.trim_end_matches(':'), "error", what, &error).await?;
    }
    Ok(())
}

async fn stop(me: &Live<'_>) -> Step<()> {
    let program = me.child("_bridge_process").await?;
    me.set("_bridge_process", Value::Null).await?;
    let Some(program) = program else {
        return Ok(());
    };
    let id: Value = program.field("pid").await?;
    let shown = str_of(&id);
    let work = async {
        program.call::<Value>("terminate", ()).await?;
        program
            .call_named::<Value>("wait", (), json!({"timeout": 5}))
            .await?;
        tracing::info!("[raft] Bridge process terminated (pid={shown})");
        Step::Ok(())
    };
    match except(work.await)? {
        Err(error) if is_a(me, &error, &["subprocess:TimeoutExpired"]).await? => {
            program.call::<Value>("kill", ()).await?;
            tracing::warn!("[raft] Bridge process killed after timeout (pid={shown})");
        }
        Err(error) => {
            let what = "[raft] Error stopping bridge";
            log_error(me, HERE.trim_end_matches(':'), "error", what, &error).await?;
        }
        Ok(()) => {}
    }
    let end: Value = program.call("poll", ()).await?;
    if !end.is_null() {
        // A program that this one started can still run. The gateway does not wait for it here.
        let free = me.other(&format!("{HERE}release_process_group_once_empty"));
        let named = json!({"proc": program, "timeout": 0});
        free.call_named::<Value>("", [id], named).await?;
    }
    Ok(())
}

async fn register(gateway: &Live<'_>) -> Step<()> {
    let own = |name: &str| Object::name(&format!("{HERE}{name}"));
    let name: String = gateway.function(RAFT_PROFILE, ()).await?;
    let name = if name.is_empty() {
        "your-agent-profile"
    } else {
        &name
    };
    let hint = format!(
        "You are connected to Raft via an external-agent channel. Run `raft --profile {name} profile show` to \
         confirm which agent profile is active. Run `raft --profile {name} manual get raft-cli-overview` to learn \
         available Raft commands. Always pass `--profile {name}` to every raft CLI call."
    );
    let about = json!({
        "name": "raft",
        "dashboard_description": "Join a Raft workspace as an external agent.",
        "docs_url": "https://hermes-agent.nousresearch.com/docs/user-guide/messaging/raft",
        "label": "Raft",
        "adapter_factory": own("RaftAdapter"),
        "check_fn": own("check_raft_requirements"),
        "is_connected": own("_is_connected"),
        "required_env": ["RAFT_PROFILE"],
        "install_hint": "Install the Raft CLI from https://raft.build",
        "setup_fn": own("interactive_setup"),
        "env_enablement_fn": own("_env_enablement"),
        "emoji": "🔔",
        "platform_hint": hint,
    });
    gateway
        .call_named::<Value>("register_platform", (), about)
        .await?;
    for when in [
        "on_session_start",
        "pre_llm_call",
        "pre_tool_call",
        "post_tool_call",
        "post_llm_call",
        "on_session_end",
        "on_session_finalize",
    ] {
        let name = when.strip_prefix("on_").unwrap_or(when);
        let report = own(&format!("_on_{name}"));
        gateway
            .call::<Value>("register_hook", (when, report))
            .await?;
    }
    Ok(())
}
