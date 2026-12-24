//! What a tool can do in the window of the terminal or of the desktop app: read it, click in it, show a theme or a tour.
//! The turn of a chat gives these ways to its agent, and takes them back at its end. A question goes to each window of
//! the chat, and the first answer counts.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, must, set_name},
    busy::made,
    python::{is_true, str_of, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_word},
    },
    turn::tools::{all_of, each_of, given, inside, is_dict, or_nothing, set_all, tell, with_all},
};

macro_rules! window {
    ($name:literal) => {
        concat!("gateway.local_desktop_ui:", $name)
    };
}

const LOCK: &str = window!("_lock");
const TURNS: &str = window!("_turns");
const PROCESSES: &str = window!("_process_routes");
const WORKSPACES: &str = window!("_workspace_routes");
const PREVIEWS: &str = window!("_preview_bridge");
const TOURS: &str = window!("_tour_bridge");
const NO_TOUR: &str = window!("_TOUR_BRIDGE_UNAVAILABLE");
const NO_PREVIEW: &str = window!("_PREVIEW_ACTION_BRIDGE_UNAVAILABLE");
const PAUSE: &str = window!("_PREVIEW_ACTION_REPROBE_COOLDOWN_S");
const PUBLISH_PROCESS: &str = window!("_publish_process");
const ASK: &str = window!("_ask");
const CLOCK: &str = window!("time.monotonic");
/// The mark of a function that this file put there.
const OWN: &str = "_local_desktop_ui";
const STOPPED: &str = "_interrupt_requested";
const ITEM: &str = "operator:getitem";

const OUTPUT: &str = window!("_install_process_sinks.<locals>.on_output");
const CLOSE: &str = window!("_install_process_sinks.<locals>.on_close");
const CHANGE: &str = window!("_install_connection_hook.<locals>.on_change");
const MOVE: &str = window!("_install_workspace_hook.<locals>.move");
const IS_STOPPED: &str = window!("_ask.<locals>.cancelled");
const READ: &str = window!("_read_block.<locals>.read");
const ACT: &str = window!("wire.<locals>.act");
const LOOK: &str = window!("wire.<locals>.look");
const CONNECT: &str = window!("wire.<locals>.connect");

const KEPT: &[&str] = &[
    "session",
    "turn",
    "agent",
    "params",
    "payload",
    "token",
    "operation",
    "change",
    "snapshot",
    "previous",
    "chunk",
    "publish",
    "args",
    "kwargs",
];

pub(super) const RULES: &[Rule] = &[
    flow!(window!("_emit"), |call, sid: Value| async {
        let turns = Live::name(call, TURNS);
        let own = "gateway.session_context:get_session_env";
        let own: Value = turns.function(own, ("HERMES_SESSION_ID", "")).await?;
        let find = async {
            for key in [or_nothing(&sid), str_of(&own)] {
                if !key.is_empty()
                    && let Some(publish) = turns.make("get", [key]).await?
                {
                    return Ok(Some(publish));
                }
            }
            Ok(None)
        };
        let Some(publish) = turns.other(LOCK).hold("", find).await? else {
            return Err(error("no Hermes desktop window is attached to this turn"));
        };
        let payload = dict(&turns).await?;
        publish.make("", (given("event"), payload)).await.map(drop)
    })
    .keeps(KEPT),
    flow!(window!("_install_emitter"), |call| async {
        let is_done = window!("_emitter_installed");
        let near = Live::name(call, is_done);
        if near.field("").await? {
            return Ok(());
        }
        let emit = Object::name(window!("_emit"));
        near.made_by("tools.desktop_ui:set_emitter", [emit]).await?;
        set_name(&near, is_done, &true.into()).await
    }),
    flow!(PUBLISH_PROCESS, |call| process(call)).keeps(KEPT),
    flow!(window!("_install_process_sinks"), |call| async {
        let is_done = window!("_process_sinks_installed");
        let near = Live::name(call, is_done);
        if near.field("").await? {
            return Ok(());
        }
        let registry = "terminal_backends.process_registry:process_registry";
        let registry = near.other(registry);
        for (field, name, given) in [("on_output", OUTPUT, "chunk"), ("on_close", CLOSE, "pid")] {
            if registry.child(field).await?.is_none() {
                let show = near.callback(name, json!({}), &["session", given]).await?;
                registry.set(field, show).await?;
            }
        }
        set_name(&near, is_done, &true.into()).await
    }),
    inner!(OUTPUT, |call| async {
        let show = Live::name(call, PUBLISH_PROCESS);
        let content = json!({"process_id": given("session.id"), "chunk": given("chunk")});
        let args = (given("session"), "agent.terminal.output", content);
        show.make("", args).await.map(drop)
    })
    .keeps(KEPT),
    inner!(CLOSE, |call| async {
        let show = Live::name(call, PUBLISH_PROCESS);
        let content = json!({"process_id": given("pid")});
        let args = (given("session"), "terminal.close", content);
        show.make("", args).await.map(drop)
    })
    .keeps(KEPT),
    flow!(window!("_install_connection_hook"), |call| async {
        let class = Live::name(call, "tools.connectors.operation:ConnectionOperation");
        let previous = class.child("on_change").await?;
        if is_own(previous.as_ref()).await? {
            return Ok(());
        }
        let known = json!({"previous": previous});
        let names = ["operation", "change", "snapshot"];
        let change = must(class.callback(CHANGE, known, &names).await?)?;
        change.set(OWN, true).await?;
        let change = made("builtins:staticmethod", &[change]);
        let set = "builtins:setattr";
        class
            .function::<()>(set, (&class, "on_change", change))
            .await
    }),
    inner!(CHANGE, |call| connection(call)).keeps(KEPT),
    flow!(window!("_move_workspace"), |call| move_chat(call)),
    flow!(window!("_install_workspace_hook"), |call| async {
        let get = Live::name(call, "tools.project_tools:get_project_workspace_callback");
        let previous = get.make("", ()).await?;
        if is_own(previous.as_ref()).await? {
            return Ok(());
        }
        let known = json!({"previous": previous});
        let go = must(get.callback(MOVE, known, &["*args", "**kwargs"]).await?)?;
        go.set(OWN, true).await?;
        let set = "tools.project_tools:set_project_workspace_callback";
        get.made_by(set, [go]).await.map(drop)
    }),
    inner!(MOVE, |call| async {
        let near = Live::name(call, window!("_move_workspace"));
        let mut args = each_of(&near.given("args")).await?;
        let named = all_of(call, "kwargs").await?;
        for name in ["task_id", "path", "name"].iter().skip(args.len()) {
            args.push(named.some(name).cloned().unwrap_or_else(|| json!("")));
        }
        let moved: Value = near.call("", &args[..2]).await?;
        if !moved.is_null() {
            return Ok(moved);
        }
        match Live::optional(call, "previous") {
            Some(previous) => previous.call("", args).await,
            None => Ok(false.into()),
        }
    })
    .keeps(KEPT),
    flow!(window!("_ask_result"), |call| async {
        let turn = Live::argument(call, "turn");
        let Some((chat, id)) = chat(&turn).await? else {
            return Ok(None);
        };
        let ask = turn.other("gateway.session_server_requests:ask_viewer_result");
        ask.make_named("", question(&chat, &id), limits(call, &turn).await?)
            .await
    })
    .keeps(KEPT),
    flow!(window!("_theme"), |call| theme(call)).keeps(KEPT),
    flow!(window!("_tour"), |call| tour(call)).keeps(KEPT),
    flow!(window!("_setup_beat"), |call| async {
        let limit = Object::name("session_rules.onboarding_flow:CARD_TIMEOUT_S");
        let args = (
            given("turn"),
            given("agent"),
            "setup_beat",
            given("payload"),
            limit,
        );
        Live::name(call, window!("_ask_result"))
            .make("", args)
            .await
    })
    .keeps(KEPT),
    flow!(ASK, |call| async {
        let turn = Live::argument(call, "turn");
        let Some((chat, id)) = chat(&turn).await? else {
            return Ok(String::new());
        };
        // A window that comes back does not get the question again. A second click would do the work two times.
        let named = with_all(limits(call, &turn).await?, json!({"replay": false}));
        let ask = turn.other("gateway.session_server_requests:ask_viewer");
        let answer = ask.make_named("", question(&chat, &id), named).await?;
        let is_text = made(
            "builtins:isinstance",
            &(&answer, Object::name("builtins:str")),
        );
        if turn.function("builtins:bool", [is_text]).await? {
            return turn.function("builtins:str", [answer]).await;
        }
        let whole = json!({"ensure_ascii": false});
        turn.other("json:dumps")
            .call_named("", [answer], whole)
            .await
    })
    .keeps(KEPT),
    inner!(IS_STOPPED, |call| async {
        is_stopped(&Live::argument(call, "agent")).await
    })
    .keeps(KEPT),
    flow!(window!("_read_block"), |call| async {
        let known =
            ["turn", "agent", "method", "timeout"].map(|name| (name.to_owned(), given(name)));
        let known = Value::Object(known.into_iter().collect());
        Live::argument(call, "turn")
            .callback(READ, known, &["start", "count"])
            .await
    })
    .keeps(KEPT),
    inner!(READ, |call| async {
        let mut part = json!({});
        for name in ["start", "count"] {
            if let Some(value) = call.get::<Value>(name).filter(|value| !value.is_null()) {
                part[name] = value;
            }
        }
        let args = (
            given("turn"),
            given("agent"),
            given("method"),
            part,
            given("timeout"),
        );
        Live::name(call, ASK).make("", args).await
    })
    .keeps(KEPT),
    flow!(window!("_preview_action"), |call| preview(call)).keeps(KEPT),
    flow!(window!("wire"), |call| wire(call)).keeps(KEPT),
    inner!(ACT, |call, work: String| async {
        let near = Live::name(call, &work);
        let payload = dict(&near).await?;
        near.make("", (given("turn"), given("agent"), payload))
            .await
    })
    .keeps(KEPT),
    inner!(LOOK, |call| async {
        let limit = Object::name(window!("_WINDOW_READ_TIMEOUT_S"));
        let args = (
            given("turn"),
            given("agent"),
            "window.read",
            json!({}),
            limit,
        );
        Live::name(call, ASK).make("", args).await
    })
    .keeps(KEPT),
    inner!(CONNECT, |call| async {
        // The tool waits for its own work, and the card in the window answers there.
        let publish = Live::argument(call, "publish");
        let payload = made("builtins:dict", &[given("payload")]);
        publish
            .make("", ("connection.request", payload))
            .await
            .map(drop)
    })
    .keeps(KEPT),
    flow!(window!("release"), |call| async {
        let Some(token) = Live::optional(call, "token") else {
            return Ok(());
        };
        if !token.is_true().await? {
            return Ok(());
        }
        let key = made(ITEM, &(&token, 0));
        let publish = token.part_of("__getitem__", [1]).await?;
        let forget = async {
            // A newer turn of the chat can have its own functions there.
            let turns = token.other(TURNS);
            if let Some(own) = turns.make("get", [&key]).await?
                && own.same(&publish).await?
            {
                turns.make("pop", (&key, Value::Null)).await?;
            }
            let places = token.other(WORKSPACES);
            if let Some(row) = places.make("get", [&key]).await?
                && must(row.item(3).await?)?.same(&publish).await?
            {
                places.make("pop", (&key, Value::Null)).await?;
            }
            Ok(())
        };
        token.other(LOCK).hold("", forget).await
    })
    .keeps(KEPT),
];

fn error(text: &str) -> HermesError {
    HermesError::new("builtins:RuntimeError", text)
}

/// `dict(payload or {})`.
async fn dict<'a>(near: &Live<'a>) -> Done<Live<'a>> {
    let new = near.other("builtins:dict");
    match near.given_or_none("payload") {
        Some(payload) if payload.is_true().await? => new.part_of("", [payload]).await,
        _ => new.part_of("", ()).await,
    }
}

async fn is_own(function: Option<&Live<'_>>) -> Done<bool> {
    match function {
        Some(function) => {
            let mark: Option<Value> = function.known_field(OWN).await?;
            Ok(mark.is_some_and(|mark| is_true(&mark)))
        }
        None => Ok(false),
    }
}

async fn is_stopped(agent: &Live<'_>) -> Done<bool> {
    let mark: Option<Value> = agent.known_field(STOPPED).await?;
    Ok(mark.is_some_and(|mark| is_true(&mark)))
}

/// The open chat of this turn and its id, or nothing when the chat is gone.
async fn chat<'a>(turn: &Live<'a>) -> Done<Option<(Live<'a>, Value)>> {
    let owner = turn.part("_approval_owner").await?;
    let (authority, id) = (must(owner.item(0).await?)?, made(ITEM, &(&owner, 1)));
    let chat = authority.make("sessions.get", [&id]).await?;
    Ok(chat.map(|chat| (chat, id)))
}

fn question(chat: &Live<'_>, id: &Value) -> Vec<Value> {
    let params = made("builtins:dict", &[given("params")]);
    vec![
        inside(chat, "event_stream"),
        id.clone(),
        given("method"),
        params,
    ]
}

/// How long a question waits. The person can also stop the turn.
async fn limits(call: &Call, turn: &Live<'_>) -> Done<Value> {
    let known = json!({"agent": Live::argument(call, "agent")});
    let is_stopped = turn.callback(IS_STOPPED, known, &[]).await?;
    Ok(json!({"timeout": given("timeout"), "cancelled": is_stopped}))
}

/// Shows an event of a program in the background, in the chat that started it.
async fn process(call: &Call) -> Done<()> {
    let key: Value = match Live::optional(call, "session") {
        Some(program) => program
            .known_field("session_key")
            .await?
            .unwrap_or_default(),
        None => Value::Null,
    };
    let (key, routes) = (or_nothing(&key), Live::name(call, PROCESSES));
    let route = if key.is_empty() {
        None
    } else {
        let find = routes.make("get", [key]);
        routes.other(LOCK).hold("", find).await?
    };
    let Some(route) = route else {
        return Err(error("no Hermes desktop window owns this process"));
    };
    let (owner, id) = (must(route.item(0).await?)?, made(ITEM, &(&route, 1)));
    let Some(chat) = owner.make("sessions.get", [&id]).await? else {
        return Err(error(
            "the session that owns this process is no longer live",
        ));
    };
    let kind = json!({"event_type": given("event_type")});
    let args = (id, given("payload"));
    chat.make_named("event_stream.publish", args, kind)
        .await
        .map(drop)
}

/// A step of a sign-in that a tool started. One of another program goes to the function from before.
async fn connection(call: &Call) -> Done<()> {
    let work = Live::argument(call, "operation");
    let routes = work.other(PROCESSES);
    let find = routes.make("get", [inside(&work, "session_key")]);
    let route = routes.other(LOCK).hold("", find).await?;
    let own = match &route {
        Some(route) => {
            let owner = must(route.item(0).await?)?;
            let id = made(ITEM, &(route, 1));
            match owner.make("sessions.get", [&id]).await? {
                Some(chat) => {
                    let key = made(
                        "hermes_constants:hermes_home_key",
                        &[inside(&owner, "profile_id")],
                    );
                    let is_same = (key, inside(&work, "profile_key"));
                    let is_same: bool = work.function("operator:eq", is_same).await?;
                    is_same.then_some((chat, id))
                }
                None => None,
            }
        }
        None => None,
    };
    let Some((chat, id)) = own else {
        if let Some(previous) = Live::optional(call, "previous") {
            let args = [given("operation"), given("change"), given("snapshot")];
            previous.make("", args).await?;
        }
        return Ok(());
    };
    let content = work
        .other("builtins:dict")
        .part_of("", [given("snapshot")])
        .await?;
    let is_settled = content.make("get", ["settled_at"]).await?.is_some();
    content.put("", "settled", is_settled).await?;
    if let Some(change) = Live::optional(call, "change")
        && change.is_true().await?
    {
        tell(&content, "update", [change]).await?;
    }
    let owner = json!({"type": "session", "session_id": id});
    content.put("", "owner", owner).await?;
    let content = made(
        "tui_gateway.connector_payload:connector_ui_payload",
        &[content],
    );
    let kind = json!({"event_type": "connection.update"});
    chat.make_named("event_stream.publish", (id, content), kind)
        .await
        .map(drop)
}

/// A tool moves the chat to another folder. The move happens at the end of the turn, so the turn keeps its folder.
/// `None` means that this chat is not of this program.
async fn move_chat(call: &Call) -> Done<Value> {
    let routes = Live::name(call, WORKSPACES);
    let key = or_nothing(&call.get("task_id").unwrap_or_default());
    // Only the turn of the chat itself. An agent that helps never moves the chat.
    let find = routes.make("get", [key]);
    let Some(route) = routes.other(LOCK).hold("", find).await? else {
        return Ok(Value::Null);
    };
    let (owner, id) = (must(route.item(0).await?)?, made(ITEM, &(&route, 1)));
    let Some(chat) = owner.make("sessions.get", [id]).await? else {
        return Ok(false.into());
    };
    let app: Value = chat.field("source.platform").await?;
    if !is_word(&app, "local") {
        // Only a chat on this computer can move. A chat of an app keeps its folder.
        return Ok(Value::Null);
    }
    let path = made(
        "os.path:expanduser",
        &[made("builtins:str", &[given("path")])],
    );
    let folder: Value = chat.function("os.path:abspath", [path]).await?;
    if !chat.function("os.path:isdir", [&folder]).await? {
        let text = format!("folder does not exist: {}", str_of(&folder));
        return Err(HermesError::new("builtins:FileNotFoundError", text));
    }
    let apps = "gateway.session_local_recovery:local_adapter_map";
    let apps = chat.other(apps).part_of("", [&owner]).await?;
    let local = Object::name("gateway.config:Platform.LOCAL");
    let adapter = apps.part_of("__getitem__", [local]).await?;
    let now = adapter.make("policies.get", [inside(&chat, "source.chat_id")]);
    if let Some(now) = now.await? {
        let source: Value = now.field("source").await?;
        if source != "gui" && source != "tui" {
            // A chat of the command line keeps its folder. Only the project changes.
            return Ok(Value::Null);
        }
        let real = |path: &Value| made("os.path:realpath", &[path]);
        let same = (real(&inside(&now, "cwd")), real(&folder));
        if chat.function("operator:eq", same).await? {
            // The chat is there already, so an earlier move that still waits goes away.
            chat.set("pending_workspace", Value::Null).await?;
            return Ok(true.into());
        }
    }
    chat.set("pending_workspace", folder).await?;
    Ok("pending".into())
}

/// Shows a theme, or a card where the person takes one.
async fn theme(call: &Call) -> Done<Value> {
    let payload = Live::argument(call, "payload");
    let ask = |method: &str, limit: &str| {
        let limit = Object::name(limit);
        (
            given("turn"),
            given("agent"),
            method.to_owned(),
            given("payload"),
            limit,
        )
    };
    if !payload.call("__contains__", ["picker"]).await? {
        let limit = window!("_THEME_TIMEOUT_S");
        let answer: String = payload.function(ASK, ask("theme.apply", limit)).await?;
        if answer.is_empty() {
            let nothing = [Object::name(window!("_THEME_UNANSWERED"))];
            return Ok(made("builtins:dict", &nothing));
        }
        return match payload.made_by("json:loads", [&answer]).await {
            Ok(answer) => Ok(json!(answer)),
            Err(error) if error.class_name() == "JSONDecodeError" => {
                Ok(json!({"success": true, "text": answer}))
            }
            Err(error) => Err(error),
        };
    }
    let start: f64 = payload.function(CLOCK, ()).await?;
    let limit = window!("_THEME_PICK_TIMEOUT_S");
    let answer = payload
        .made_by(window!("_ask_result"), ask("theme.pick", limit))
        .await?;
    let Some(answer) = answer else {
        let now: f64 = payload.function(CLOCK, ()).await?;
        let limit: f64 = payload.other(limit).field("").await?;
        let is_late = now - start >= limit;
        return Ok(if is_late {
            json!({"timed_out": true})
        } else {
            json!({"cancelled": true})
        });
    };
    if let Some(picked) = answer.make("get", ["picked"]).await?
        && is_dict(&picked).await?
    {
        return Ok(json!({"success": true, "picked": picked}));
    }
    let said: Value = answer.call("get", ["said"]).await?;
    let said = said.as_str().map(strip).filter(|said| !said.is_empty());
    Ok(said.map_or_else(|| json!({"cancelled": true}), |said| json!({"said": said})))
}

/// Shows the tour. An old window does not know it, so the first question has a short limit, and without an answer there
/// is no second one in this chat.
async fn tour(call: &Call) -> Done<Value> {
    let turn = Live::argument(call, "turn");
    let id = made(ITEM, &(inside(&turn, "_approval_owner"), 1));
    let (tours, lock) = (turn.other(TOURS), turn.other(LOCK));
    let state: Value = lock
        .hold("", async { tours.call("get", [&id]).await })
        .await?;
    if state == "unanswered" {
        return Ok(json!(Object::name(NO_TOUR)));
    }
    let limit = if state == "answered" {
        window!("_TOUR_TIMEOUT_S")
    } else {
        window!("_TOUR_PROBE_TIMEOUT_S")
    };
    let args = (
        given("turn"),
        given("agent"),
        "tour",
        given("payload"),
        Object::name(limit),
    );
    let answer: String = turn.function(ASK, args).await?;
    let keep = async {
        if !answer.is_empty() {
            return tours.put("", &id, "answered").await;
        }
        if state != "answered" && !is_stopped(&turn.given("agent")).await? {
            return tours.put("", &id, "unanswered").await;
        }
        Ok(())
    };
    lock.hold("", keep).await?;
    Ok(or_unavailable(answer, NO_TOUR))
}

fn or_unavailable(answer: String, other: &str) -> Value {
    if answer.is_empty() {
        json!(Object::name(other))
    } else {
        answer.into()
    }
}

/// Clicks or types in the page of the preview. The first question has a short limit. After one without an answer, the
/// next ones end at once for some time.
async fn preview(call: &Call) -> Done<Value> {
    let turn = Live::argument(call, "turn");
    let id = made(ITEM, &(inside(&turn, "_approval_owner"), 1));
    let lock = turn.other(LOCK);
    let pause: f64 = turn.other(PAUSE).field("").await?;
    let now: f64 = turn.function(CLOCK, ()).await?;
    let read = async {
        let window = turn
            .other(PREVIEWS)
            .part_of("setdefault", (&id, json!({})))
            .await?;
        let state: Value = window.call("get", ["state"]).await?;
        let mut can_ask = true;
        if state == "unanswered" {
            can_ask = now >= window.call::<f64>("get", ("retry_at", 0)).await?;
            if can_ask {
                window.put("", "retry_at", now + pause).await?;
            }
        }
        Ok((window, state, can_ask))
    };
    let (window, state, can_ask) = lock.hold("", read).await?;
    if !can_ask {
        return Ok(json!(Object::name(NO_PREVIEW)));
    }
    let limit = if state == "answered" {
        window!("_PREVIEW_ACTION_TIMEOUT_S")
    } else {
        window!("_PREVIEW_ACTION_PROBE_TIMEOUT_S")
    };
    let limit = Object::name(limit);
    let args = (
        given("turn"),
        given("agent"),
        "preview.act",
        given("payload"),
        limit,
    );
    let answer: String = turn.function(ASK, args).await?;
    let keep = async {
        if !answer.is_empty() {
            return window.put("", "state", "answered").await;
        }
        let state: Value = window.call("get", ["state"]).await?;
        if state != "answered" && !is_stopped(&turn.given("agent")).await? {
            let now: f64 = turn.function(CLOCK, ()).await?;
            window.put("", "state", "unanswered").await?;
            window.put("", "retry_at", now + pause).await?;
        }
        Ok(())
    };
    lock.hold("", keep).await?;
    Ok(or_unavailable(answer, NO_PREVIEW))
}

/// Gives the agent of a turn its ways to the window. The result is the mark for `release`.
async fn wire(call: &Call) -> Done<Option<Value>> {
    let (turn, agent) = (Live::argument(call, "turn"), Live::argument(call, "agent"));
    let Some(owner) = turn.child("_approval_owner").await? else {
        return Ok(None);
    };
    // The turn runs also without a window.
    let install = async {
        for step in [
            window!("_install_emitter"),
            window!("_install_process_sinks"),
            window!("_install_connection_hook"),
            window!("_install_workspace_hook"),
        ] {
            turn.made_by(step, ()).await?;
        }
        Ok(())
    };
    if let Err(error) = except(install.await)? {
        tracing::warn!("Desktop UI sink install failed: {}", error.text());
    }
    let context = turn.part("_ctx").await?;
    let (authority, id) = (made(ITEM, &(&owner, 0)), made(ITEM, &(&owner, 1)));
    let known: Option<Value> = context.known_field("session_id").await?;
    let key = match known.filter(is_true) {
        Some(known) => str_of(&known),
        None => str_of(&owner.value(1).await?),
    };
    let publish = turn.part("_publish_execution").await?;
    let programs: Option<Value> = context.known_field("session_key").await?;
    let programs = or_nothing(&programs.unwrap_or_default());
    let publish_routes = async {
        turn.other(TURNS).put("", &key, &publish).await?;
        let route = Tuple {
            items: (&authority, &id, &programs, &publish),
        };
        turn.other(WORKSPACES).put("", &key, route).await?;
        if !programs.is_empty() {
            let route = Tuple {
                items: (&authority, &id),
            };
            turn.other(PROCESSES).put("", &programs, route).await?;
        }
        Ok(())
    };
    turn.other(LOCK).hold("", publish_routes).await?;
    let read = |method: &str, limit: &str| {
        let args = (&turn, &agent, method, Object::name(limit));
        made(window!("_read_block"), &args)
    };
    let act = async |work: &str| {
        let known = json!({"turn": turn, "agent": agent, "work": work});
        Ok::<_, HermesError>(json!(turn.callback(ACT, known, &["payload"]).await?))
    };
    let both = json!({"turn": turn, "agent": agent});
    let connect = json!({"publish": publish});
    let rows = [
        (
            "read_terminal_callback",
            read("terminal.read", window!("_TERMINAL_READ_TIMEOUT_S")),
        ),
        (
            "read_preview_callback",
            read("preview.read", window!("_PREVIEW_READ_TIMEOUT_S")),
        ),
        (
            "drive_preview_callback",
            act(window!("_preview_action")).await?,
        ),
        (
            "read_window_below_callback",
            json!(turn.callback(LOOK, both, &[]).await?),
        ),
        ("theme_callback", act(window!("_theme")).await?),
        ("tour_callback", act(window!("_tour")).await?),
        ("setup_beat_callback", act(window!("_setup_beat")).await?),
        (
            "connection_callback",
            json!(turn.callback(CONNECT, connect, &["payload"]).await?),
        ),
    ];
    set_all(&agent, &rows).await?;
    Ok(Some(json!(Tuple {
        items: (key, publish)
    })))
}
