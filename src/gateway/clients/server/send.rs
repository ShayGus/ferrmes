//! What the older server sends: the answers, the events, and the last line of a program that broke.

use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::Path,
};

use serde_json::{Value, json};

use super::own;
use crate::gateway::{
    busy::NONE,
    commands::{
        loose::split_lines,
        step::{Step, except},
    },
    python::{is_true, strip},
    rules::{
        Rule,
        live::Live,
        log::blocking,
        macros::{flow, inner, plain},
        values::{HermesPath, Object},
    },
};

const REAPER: &str = "tui_gateway.server:_start_idle_reaper.<locals>._loop";

pub(super) const RULES: &[Rule] = &[
    plain!("tui_gateway.server:_ok", &[], |call, rid: Value| json!({
        "jsonrpc": "2.0", "id": rid, "result": Object::argument("result"),
    }))
    .keeps(&["result"]),
    plain!(
        "tui_gateway.server:_err",
        &[],
        |call, rid: Value, data: Value| {
            let mut error =
                json!({"code": Object::argument("code"), "message": Object::argument("msg")});
            if !data.is_null() {
                error["data"] = Object::argument("data").into();
            }
            json!({"jsonrpc": "2.0", "id": rid, "error": error})
        }
    )
    .keeps(&["data"]),
    flow!("tui_gateway.server:_event_frame", |call| async {
        let event = Live::argument(call, "event");
        let payload = event.given_or_none("payload");
        own(&event, "_contracts")
            .call::<Value>("check_payload", (&event, &payload))
            .await?;
        let mut params = json!({"type": event, "session_id": event.given("sid")});
        if let Some(payload) = payload {
            params["payload"] = json!(payload);
        }
        Ok(json!({"jsonrpc": "2.0", "method": "event", "params": params}))
    })
    .keeps(&["payload"]),
    flow!("tui_gateway.server:_emit", |call| async {
        let event = Live::argument(call, "event");
        let (chat, payload) = (event.given("sid"), event.given("payload"));
        let is_muted = event.other("agent.notification_presentation:event_presentation_muted");
        if is_muted
            .part_of("", (&event, &chat))
            .await?
            .is_true()
            .await?
        {
            return Ok(Value::Bool(false));
        }
        let state = own(&event, "_sessions").make("get", [&chat]).await?;
        let payload = own(&event, "stream_segments.stamp_session_frame")
            .make("", (state, &event, payload))
            .await?;
        let frame = own(&event, "_event_frame")
            .part_of("", (&event, chat, payload))
            .await?;
        own(&event, "write_json").call("", [frame]).await
    })
    .keeps(&["payload"]),
    flow!("tui_gateway.server:write_json", |call| async {
        write(&Live::argument(call, "obj")).await
    })
    .keeps(&["obj"]),
    flow!("tui_gateway.server:register_live_transport", |call| async {
        let Some(client) = Live::optional(call, "transport") else {
            return Ok(());
        };
        let add = own(&client, "_live_transports.add");
        own(&client, "_live_transports_lock")
            .hold("", add.call("", [client]))
            .await
    }),
    flow!(
        "tui_gateway.server:unregister_live_transport",
        |call| async {
            let client = Live::argument(call, "transport");
            let forget = own(&client, "_live_transports.discard");
            own(&client, "_live_transports_lock")
                .hold("", forget.call::<()>("", [&client]))
                .await?;
            own(&client, "_server_requests.forget")
                .call::<()>("", [&client])
                .await
        }
    ),
    flow!("tui_gateway.server:_broadcast_global_event", |call| async {
        tell_all(&Live::argument(call, "event")).await
    })
    .keeps(&["payload"]),
    flow!("tui_gateway.server:_ask", |call, timeout: Value| async {
        let method = Live::argument(call, "method");
        let known = (&method, method.given("sid"), method.given("params"));
        let named = json!({"timeout": timeout, "transport": method.given("transport")});
        let answer = method
            .other("tui_gateway.server_requests:send")
            .make_named("", known, named)
            .await?;
        let Some(answer) = answer else {
            return Ok(json!(""));
        };
        if !answer.is_true().await? {
            return Ok(json!(""));
        }
        let value: Value = answer.call("get", ("value", "")).await?;
        if value.is_string() || value.get("$codes").is_some() {
            return Ok(value);
        }
        let named = json!({"ensure_ascii": false});
        own(&method, "json.dumps")
            .call_named("", [value], named)
            .await
    }),
    flow!("tui_gateway.server:broadcast_session_info", |call| async {
        let chats = Live::name(call, "tui_gateway.server:_sessions");
        let list = async {
            let items = chats.part_of("items", NONE).await?;
            chats.other("builtins:list").part_of("", [items]).await
        };
        let all = own(&chats, "_sessions_lock").hold("", list).await?;
        let tell = own(&chats, "_emit_session_info_for_session");
        for row in all.items().await? {
            let args = (row.item(0).await?, row.item(1).await?);
            tell.call::<Value>("", args).await?;
        }
        Ok(())
    }),
    plain!("tui_gateway.server:_DropTransport.write", &[], || false),
    plain!("tui_gateway.server:_DropTransport.close", &[], || ()),
    flow!("tui_gateway.server:_shutdown_sessions", |call| async {
        let chats = Live::name(call, "tui_gateway.server:_sessions");
        // The messages go to the disk first. A service manager can end this program before the rest is done.
        for step in [
            "_release_fd_listener_owner",
            "_flush_sessions_before_exit",
            "_release_gateway_wake_owner",
            "_stop_turns_before_exit",
        ] {
            let _result = except(own(&chats, step).call::<Value>("", NONE).await)?;
        }
        let list = chats.function::<Vec<String>>("builtins:list", [&chats]);
        let ids = own(&chats, "_sessions_lock").hold("", list).await?;
        for id in ids {
            own(&chats, "_close_session_by_id")
                .call_named::<Value>("", [id], json!({"end_reason": "tui_shutdown"}))
                .await?;
        }
        Ok(())
    }),
    flow!("tui_gateway.server:_start_idle_reaper", |call| async {
        let thread = Live::name(call, "tui_gateway.server:threading.Thread");
        let run = thread.callback(REAPER, json!({}), &[]).await?;
        let named = json!({"target": run, "daemon": true});
        let thread = thread.part_of_named("", NONE, named).await?;
        thread.call::<()>("start", NONE).await
    }),
    inner!(REAPER, |call| async {
        let wait = Live::name(call, "tui_gateway.server:time.sleep");
        loop {
            let pause: Value = own(&wait, "_REAPER_SCAN_S").field("").await?;
            wait.call::<()>("", [pause]).await?;
            let end = own(&wait, "_reap_idle_sessions");
            let _result = except(end.call::<Value>("", NONE).await)?;
        }
        #[expect(unreachable_code, reason = "it gives the loop its type")]
        Step::Ok(())
    }),
    flow!(
        "tui_gateway.server:_record_crash",
        &[":_CRASH_LOG"],
        |call, kind: String, thread_name: Option<String>| async {
            let error = Live::argument(call, "exc_value");
            let path: Option<PathText> = call.need(":_CRASH_LOG");
            crash(&error, kind, thread_name, path.map(PathText::into_text)).await
        }
    ),
    flow!("tui_gateway.server:_panic_hook", |call| async {
        let error = Live::argument(call, "exc_type");
        let known =
            [&error, &error.given("exc_value"), &error.given("exc_tb")].map(|part| json!(part));
        let [class, value, trace] = known.clone();
        own(&error, "_record_crash")
            .call::<Value>("", ("unhandled exception", class, value, trace))
            .await?;
        // Python ends the program as always.
        own(&error, "sys.__excepthook__")
            .call::<()>("", known)
            .await
    }),
];

/// The place of the file. It is a text in Hermes and can be a `Path` in a test.
#[derive(serde::Deserialize)]
#[serde(untagged)]
enum PathText {
    Text(String),
    Path(HermesPath),
}

impl PathText {
    fn into_text(self) -> String {
        match self {
            Self::Text(text) => text,
            Self::Path(path) => path.path.to_string_lossy().into_owned(),
        }
    }
}

/// Sends a message to the client of its chat, else to the client of the present request, else to the program that
/// started this one.
async fn write(frame: &Live<'_>) -> Step<Value> {
    let line = frame
        .other("tui_gateway.event_replay:_stamp_event")
        .make("", [frame])
        .await?;
    let params = frame.make("get", ["params"]).await?;
    let is_of_a_chat = frame.call::<Value>("get", ["method"]).await? == "event"
        || (frame.call::<Value>("get", ["id"]).await?.is_string()
            && frame.call("__contains__", ["method"]).await?);
    let send = own(frame, "write_stamped");
    if is_of_a_chat {
        let chats = own(frame, "_sessions");
        // The older server has no client for the hidden chat of a member of a room.
        frame
            .other("tui_gateway.hosted_room_member_activity:project_room_member_activity")
            .call::<Value>("", (frame, &chats))
            .await?;
        if let Some(params) = params
            && params.is_one_of(&["builtins:dict"]).await?
            && let id = params.call::<Value>("get", ["session_id"]).await?
            && is_true(&id)
            && let Some(chat) = chats.make("get", [id]).await?
            && chat.is_true().await?
            && let Some(client) = chat.make("get", ["transport"]).await?
        {
            return send.call("", (client, frame, line)).await;
        }
    }
    let client = match own(frame, "current_transport").make("", NONE).await? {
        Some(client) if client.is_true().await? => client,
        _ => own(frame, "_stdio_transport"),
    };
    send.call("", (client, frame, line)).await
}

/// Sends an event that belongs to no chat to each client.
async fn tell_all(event: &Live<'_>) -> Step<()> {
    let skip = event.given("skip");
    let find = async {
        let mut found = Vec::new();
        for client in own(event, "_live_transports").items().await? {
            if !skip.call("__contains__", [&client]).await? {
                found.push(client);
            }
        }
        Ok(found)
    };
    let clients = own(event, "_live_transports_lock").hold("", find).await?;
    let payload = event.given("payload");
    let log = own(event, "logger");
    if clients.is_empty() && !skip.is_true().await? {
        if own(event, "_stdio_is_rpc_channel").is_true().await? {
            let emit = own(event, "_emit");
            return emit.call::<Value>("", (event, "", payload)).await.map(drop);
        }
        let form = "global-event broadcast dropped (no connected client) type=%s";
        return log.call("debug", (form, event)).await;
    }
    let frame = own(event, "_event_frame")
        .part_of("", (event, "", payload))
        .await?;
    for client in clients {
        // One client that does not read must not stop the others.
        if let Err(error) = except(client.call::<Value>("write", [&frame]).await)? {
            let form = "global-event broadcast write failed type=%s";
            let named = json!({"exc_info": error});
            log.call_named::<()>("debug", (form, event), named).await?;
        }
    }
    Ok(())
}

/// Writes the error of a program that broke to a file, and its first line to the client.
async fn crash(
    error: &Live<'_>,
    kind: String,
    thread: Option<String>,
    path: Option<String>,
) -> Step<()> {
    let class = error.given("exc_type");
    let args = (&class, error, error.given("exc_tb"));
    let lines: Vec<String> = error.function("traceback:format_exception", args).await?;
    let name: String = class.field("__name__").await?;
    let now: String = own(error, "time.strftime")
        .call("", ["%Y-%m-%d %H:%M:%S"])
        .await?;
    let end = thread.as_ref().map(|name| format!(" · thread={name}"));
    let mut text = format!("\n=== {kind} · {now}{} ===\n", end.unwrap_or_default());
    text.extend(lines);
    if let Some(path) = path {
        // The rest must work without the file too.
        let _written = blocking(move || append(Path::new(&path), &text)).await;
    }
    let about: String = error.function("builtins:str", [error]).await?;
    let lines = split_lines(strip(&about));
    let first = lines.first().copied().filter(|line| !line.is_empty());
    let first = first.unwrap_or(&name);
    let who = thread.map(|thread| format!("thread {thread} raised "));
    let line = format!("[gateway-crash] {}{name}: {first}", who.unwrap_or_default());
    let named = json!({"file": own(error, "sys.stderr"), "flush": true});
    error
        .other("builtins:print")
        .call_named("", [line], named)
        .await
}

fn append(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(text.as_bytes())
}
