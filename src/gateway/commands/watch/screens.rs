//! The screens of the bots. Another program can start or stop a screen or take it over, and then its files change.

use std::path::Path;

use serde_json::{Map, Value, json};

use super::{files, hermes, put, server, sessions_of_program};
use crate::gateway::{
    commands::{
        loose::{dict, text},
        step::{Step, except},
    },
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "tui_gateway.methods_display_watch:_lease_event_payload",
        |call| {
            let key: Value = call.get("profile_key")?;
            message(&key, &Live::argument(&call, "lease")).await
        }
    ),
    function!(
        "tui_gateway.methods_display_watch:_watched_lease_homes",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_hermes_home");
            homes(&any).await.map(|homes| json!(homes))
        }
    ),
    function!("tui_gateway.methods_display:_display_snapshot", |call| {
        state(&Live::name(&call, "bots.desktop.runtime:status")).await
    }),
    function!(
        "tui_gateway.methods_display:_install_lease_listener",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_lease_listener_installed");
            listen(&any).await.map(|()| Value::Null)
        }
    ),
    function!(ON_CHANGE, |call| {
        let (key, lease): (Value, _) = (call.get("profile_key")?, Live::argument(&call, "lease"));
        let tell = server(&lease, "_broadcast_global_event");
        match message(&key, &lease).await {
            Ok(message) => tell.call::<Value>("", ("display.lease", message)).await,
            Err(error) => Err(error),
        }
    }),
    function!("tui_gateway.methods_display:_.display.status", |call| {
        let (id, any): (Value, _) = (call.get("rid")?, Live::argument(&call, "params"));
        show(&any, &id).await
    }),
    Rule::plain("tui_gateway.methods_display_watch:_mtime", &[], |call| {
        let path: HermesPath = call.get("path")?;
        Some(files::changed(&path.path).into())
    }),
    function!(
        "tui_gateway.methods_display_watch:_notify_agents_of_screen_change",
        |call| {
            let any = Live::name(&call, "tui_gateway.server:_sessions");
            tell_agents(
                &any,
                &call.get::<String>("profile_key")?,
                call.get("payload")?,
            )
            .await
        }
    ),
    function!(
        "tui_gateway.methods_display_watch:_poll_runtime_files",
        |call| { look_at_screens(&Live::name(&call, "tui_gateway.server:_runtime_marks")).await }
    ),
    function!(
        "tui_gateway.methods_display_watch:_poll_idle_screens",
        |call| { stop_idle(&Live::name(&call, "tui_gateway.server:_last_idle_check")).await }
    ),
    function!(
        "tui_gateway.methods_display_watch:_poll_lease_files",
        |call| { look_at_leases(&Live::name(&call, "tui_gateway.server:_lease_mtimes")).await }
    ),
];

const ON_CHANGE: &str = "tui_gateway.methods_display:_install_lease_listener.<locals>._on_change";

/// The screen of the bot in this profile, and who has it.
async fn state(status: &Live<'_>) -> Step<Value> {
    let state: Map<String, Value> = status.part_of("", ()).await?.call("as_dict", ()).await?;
    let lease = status
        .other("bots.desktop.lease:get")
        .part_of("", ())
        .await?;
    let lease: Value = status
        .function("bots.desktop.lease:public_view", [lease])
        .await?;
    let key: Value = status
        .function("hermes_constants:hermes_home_key", ())
        .await?;
    let mut state = Value::Object(state);
    state["lease"] = lease;
    state["profile_key"] = key;
    Ok(state)
}

/// Tells the clients when a person or a bot takes the screen.
async fn listen(installed: &Live<'_>) -> Step<()> {
    if installed.call("is_set", ()).await? {
        return Ok(());
    }
    let names = ["profile_key", "lease"];
    let tell = installed.callback(ON_CHANGE, json!({}), &names).await?;
    installed
        .function::<Value>("bots.desktop.lease:on_change", [tell])
        .await?;
    // It is set only now. After a failed import the next request tries again.
    installed.call("set", ()).await
}

async fn show(any: &Live<'_>, id: &Value) -> Step<Value> {
    server(any, "_install_lease_listener")
        .call::<Value>("", ())
        .await?;
    let state = server(any, "_display_snapshot").call::<Value>("", ()).await;
    Ok(match except(state)? {
        Ok(state) => json!({"jsonrpc": "2.0", "id": id, "result": state}),
        Err(error) => {
            let code: i64 = server(any, "_DISPLAY_ERR").field("").await?;
            json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": error.text()}})
        }
    })
}

async fn homes(any: &Live<'_>) -> Step<Vec<HermesPath>> {
    let own: Value = server(any, "_hermes_home").field("").await?;
    let mut homes = vec![any.function("pathlib:Path", [own]).await?];
    homes.extend(files::served(any).await?);
    Ok(homes)
}

/// Who has the screen of a bot. The clients get the same message when this program changes it.
async fn message(profile: &Value, lease: &Live<'_>) -> Step<Value> {
    let shown: Value = lease
        .function("bots.desktop.lease:public_view", [lease])
        .await?;
    Ok(json!({"profile_key": profile, "lease": shown}))
}

async fn key(any: &Live<'_>, home: &Path) -> Step<String> {
    any.function("hermes_constants:hermes_home_key", [hermes(home)])
        .await
}

/// The work with this home as the home of Hermes.
async fn in_home<T>(any: &Live<'_>, home: &Path, work: impl Future<Output = Step<T>>) -> Step<T> {
    let enter = any.other("hermes_constants:set_hermes_home_override");
    let token = enter.part_of("", [hermes(home)]).await?;
    let done = work.await;
    any.function::<Value>("hermes_constants:reset_hermes_home_override", [token])
        .await?;
    done
}

/// The model learns of the change with the next message. Its first text stays as it is, because a new one costs more.
async fn tell_agents(any: &Live<'_>, profile: &str, state: Value) -> Step<Value> {
    let lease = dict(&state["lease"]);
    let holder = lease
        .and_then(|lease| lease.get("holder"))
        .map_or_default(text);
    let note = any.function::<Option<String>>(
        "agent.prompt_builder:bot_screen_note",
        (is_true(&state["running"]), &state["display"], holder),
    );
    let Ok(Some(note)) = except(note.await)? else {
        return Ok(Value::Null);
    };
    if note.is_empty() {
        return Ok(Value::Null);
    }
    let own = "tui_gateway.server:get_process_hermes_home";
    let mut agents = Vec::new();
    for (id, session) in sessions_of_program(any).await? {
        let is_chat: bool = session.is_one_of(&["builtins:dict"]).await?;
        if !is_chat {
            continue;
        }
        let Some(agent) = session.make("get", ["agent"]).await? else {
            continue;
        };
        let mut home: Value = session.call("get", ["profile_home"]).await?;
        if !is_true(&home) {
            home = any.function(own, ()).await?;
        }
        let its_profile: String = any
            .function("hermes_constants:hermes_home_key", [home])
            .await?;
        if its_profile == profile {
            agents.push((id, agent));
        }
    }
    let notes = "_gateway_turn_context_notes";
    for (id, agent) in agents {
        let add = async {
            let before: Option<Value> = agent.known_field(notes).await?;
            let before = before.map_or_default(|before| text(&before));
            let all = if before.is_empty() {
                note.clone()
            } else {
                format!("{before}\n\n{note}")
            };
            agent.set(notes, all).await
        };
        if let Err(error) = except(add.await)? {
            let why = error.text();
            tracing::debug!("could not stage Bot Screen note on session {id}: {why}");
        }
    }
    Ok(Value::Null)
}

/// Tells the clients that a screen started or ended elsewhere, also when its program just died.
async fn look_at_screens(any: &Live<'_>) -> Step<Value> {
    let marks = server(any, "_runtime_marks");
    for home in homes(any).await? {
        let key = key(any, &home.path).await?;
        let state = in_home(any, &home.path, async {
            let folder = home.path.join("bot-desktop");
            let program: Value = any
                .function("bots.desktop.runtime:_launcher_pid", ())
                .await?;
            let items = (
                files::changed(&folder.join("env")),
                files::changed(&folder.join("launcher.pid")),
                !program.is_null(),
            );
            let mark = json!(Tuple { items });
            let before: Value = marks.call("get", [&key]).await?;
            if before == mark {
                return Ok(None);
            }
            marks.put("", &key, mark).await?;
            if before.is_null() {
                return Ok(None);
            }
            let state: Value = server(any, "_display_snapshot").call("", ()).await?;
            Ok(Some(state))
        });
        if let Some(state) = state.await? {
            server(any, "_broadcast_global_event")
                .call::<Value>("", ("display.status", &state))
                .await?;
            server(any, "_notify_agents_of_screen_change")
                .call::<Value>("", (key, state))
                .await?;
        }
    }
    Ok(Value::Null)
}

/// Stops the screens that nobody used for a long time.
async fn stop_idle(any: &Live<'_>) -> Step<Value> {
    let now = async || server(any, "time.monotonic").call::<f64>("", ()).await;
    let last: f64 = server(any, "_last_idle_check").field("").await?;
    if now().await? - last < server(any, "_IDLE_CHECK_S").field("").await? {
        return Ok(Value::Null);
    }
    put(any, "_last_idle_check", now().await?).await?;
    for home in homes(any).await? {
        let stop = any.function::<Value>("bots.desktop.runtime:stop_if_idle", ());
        in_home(any, &home.path, stop).await?;
    }
    Ok(Value::Null)
}

/// Tells the clients that another person or program has a screen now.
async fn look_at_leases(any: &Live<'_>) -> Step<Value> {
    let (times, numbers) = (server(any, "_lease_mtimes"), server(any, "_lease_epochs"));
    for home in homes(any).await? {
        let key = key(any, &home.path).await?;
        let time = files::changed(&home.path.join("bot-desktop/lease.json"));
        let before: Value = times.call("get", (&key, 0)).await?;
        if before == json!(time) {
            continue;
        }
        times.put("", &key, time).await?;
        let path = home.path.to_string_lossy();
        let lease = any
            .other("bots.desktop.lease:get")
            .part_of("", [path])
            .await?;
        let (number, before): (Value, Value) = (
            lease.field("epoch").await?,
            numbers.call("get", [&key]).await?,
        );
        if before == number {
            continue;
        }
        numbers.put("", &key, number).await?;
        // The first look tells nothing, because a new client asks for the state.
        if !before.is_null() {
            let message = server(any, "_lease_event_payload");
            let message: Value = message.call("", (&key, &lease)).await?;
            server(any, "_broadcast_global_event")
                .call::<Value>("", ("display.lease", message))
                .await?;
        }
    }
    Ok(Value::Null)
}
