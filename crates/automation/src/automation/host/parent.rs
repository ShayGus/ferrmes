//! What the older server does with the lines of the program beside it: it gives them to the programs that look at the
//! chat, and keeps the question that the program has open, so a program that comes back gets it again.

use serde_json::{Value, json};

use crate::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    busy::{NONE, made},
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true, is_word},
    },
    turn::tools::{given, is_dict, or_nothing, run_in, some, tell},
};

/// The question that the program has open for a chat.
const OPEN: &str = "_compute_host_open_request";
const CHATS: &str = "tui_gateway.server:_sessions";
const FIND: &str = "tui_gateway.server:_get_compute_host_supervisor";
/// A part of a chat that says when the program did something the last time.
const ACTIVITY: &str = "compute_host.activity";

pub(in crate::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.compute_host_bridge:_get_compute_host_supervisor",
        |call, cfg: Value| async {
            let near = Live::name(call, CHATS);
            let settings = if let Some(settings) = some(&cfg).and_then(Dictionary::of) {
                settings
            } else {
                let load = "tui_gateway.server:_load_dashboard_process_isolation_config";
                near.function(load, ()).await?
            };
            near.other("tui_gateway.server:_compute_host_supervisor_lock")
                .hold("", supervisor(&near, &settings))
                .await
        }
    ),
    flow!(
        "tui_gateway.compute_host_bridge:_relay_compute_host_rpc",
        |call, message: Value| async {
            let near = Live::name(call, CHATS);
            if pass(&near, &message).await? {
                return Ok(json!(true));
            }
            near.function("tui_gateway.server:write_json", [message])
                .await
        }
    ),
    flow!(
        "tui_gateway.compute_host_bridge:_compute_host_request_session",
        |call, request_id: Value| async {
            let near = Live::name(call, CHATS);
            let owner = owner_of(&near, &request_id).await?;
            Ok(owner.map(|items| Tuple { items }))
        }
    ),
    flow!(
        "tui_gateway.compute_host_bridge:_relay_compute_host_response",
        |call| async { answer(&Live::argument(call, "frame")).await }
    )
    .keeps(&["frame"]),
    flow!(
        "tui_gateway.compute_host_bridge:_history_lock",
        |call| async {
            let chat = Live::argument(call, "session");
            let new = made("threading:Lock", &NONE);
            chat.make("get", ("history_lock", new)).await
        }
    )
    .keeps(&["session"]),
    flow!(
        "tui_gateway.compute_host_bridge:_session_uses_compute_host",
        |call| async { is_away(&Live::argument(call, "session"), given("cfg")).await }
    )
    .keeps(&["session"]),
    flow!(
        "tui_gateway.compute_host_bridge:_scrub_preview_vault_reply",
        |call, method: Value| async {
            let frame = Live::argument(call, "frame");
            if !["preview.read", "preview.act"]
                .iter()
                .any(|name| is_word(&method, name))
            {
                return Ok(frame);
            }
            let hidden = hide(&Live::argument(call, "session"), &frame).await?;
            Ok(hidden.unwrap_or(frame))
        }
    )
    .keeps(&["session", "frame"]),
];

/// Whether the program of its own does the turns of the chat. A chat that has its agent in this process stays here, and
/// so does a chat that uses the computer of the person: the connection to that computer is here.
async fn is_away(chat: &Live<'_>, settings: Value) -> Done<bool> {
    let is_on = "tui_gateway.server:_turn_isolation_enabled";
    let is_on: Value = chat.function(is_on, [settings]).await?;
    if !is_true(&is_on) {
        return Ok(false);
    }
    let get = |name: &str| run_in(chat, "get", vec![name.into()]);
    if chat
        .function("builtins:bool", [get("_compute_host_active")])
        .await?
    {
        return Ok(true);
    }
    if chat.make("get", ["agent"]).await?.is_some()
        || chat.make("get", ["agent_ready"]).await?.is_none()
    {
        return Ok(false);
    }
    let has_computer = "tui_gateway.server:user_device_sidecar.declares_device";
    let has_computer: Value = chat.function(has_computer, [get("transport")]).await?;
    Ok(!is_true(&has_computer))
}

/// The answer without the passwords of the profile of the chat. `None` when it has none. The text stays in Python.
async fn hide<'a>(chat: &Live<'a>, frame: &Live<'_>) -> Done<Option<Live<'a>>> {
    let Some(result) = frame.make("get", ["result"]).await? else {
        return Ok(None);
    };
    if !is_dict(&result).await? {
        return Ok(None);
    }
    let Some(text) = result.make("get", ["value"]).await? else {
        return Ok(None);
    };
    if !text.is_one_of(&["builtins:str"]).await? {
        return Ok(None);
    }
    let redact = chat.other("tools.browser_vault_preview:redact_preview_result");
    let redact = redact.part_of("", [&text]);
    let scope = chat.other("tui_gateway.server:_session_profile_runtime_scope");
    let hidden = scope.within("", [chat], redact).await?;
    if chat.function("operator:eq", (&hidden, &text)).await? {
        return Ok(None);
    }
    let result = made("operator:or_", &(&result, json!({"value": hidden})));
    let new = (frame, json!({"result": result}));
    chat.other("operator:or_").part_of("", new).await.map(Some)
}

/// The object for the program. The first one who needs it makes it, and that starts the program.
async fn supervisor<'a>(near: &Live<'a>, settings: &Dictionary) -> Done<Live<'a>> {
    let server = Object::name("sys:modules");
    let place = made("operator:getitem", &(server, "tui_gateway.server"));
    let name = "_compute_host_supervisor";
    let known = near.made_by("builtins:getattr", (&place, name)).await?;
    if let Some(known) = known {
        return Ok(known);
    }
    let number = |key: &str, other: i64| match settings.some(key) {
        Some(value) => made("builtins:int", &[value]),
        None => other.into(),
    };
    let named = json!({
        "rpc_sink": Object::name("tui_gateway.server:_relay_compute_host_rpc"),
        "heartbeat_secs": number("compute_host_heartbeat_secs", 15),
        "respawn_max": number("compute_host_respawn_max", 3),
    });
    let new = near.other("tui_gateway.host_supervisor:HostSupervisor");
    let new = new.part_of_named("", (), named).await?;
    near.function::<()>("builtins:setattr", (place, name, &new))
        .await?;
    Ok(new)
}

/// The chat with this id.
async fn chat<'a>(near: &Live<'a>, id: &Value) -> Done<Option<Live<'a>>> {
    near.other(CHATS).make("get", [or_nothing(id)]).await
}

/// Does the work while no other thread changes the messages of the chat.
async fn locked<T>(chat: &Live<'_>, work: impl Future<Output = Done<T>>) -> Done<T> {
    let lock = "tui_gateway.server:_history_lock";
    chat.other(lock).within("", [chat], work).await
}

/// The question that the program has open for the chat.
async fn open_request(chat: &Live<'_>) -> Done<Option<Dictionary>> {
    let open: Value = chat.call("get", [OPEN]).await?;
    Ok(Dictionary::of(&open))
}

async fn forget(chat: &Live<'_>) -> Done<()> {
    tell(chat, "pop", (OPEN, Value::Null)).await
}

/// Keeps what a line says about the questions of the chat. Whether the line ends here.
async fn pass(near: &Live<'_>, message: &Value) -> Done<bool> {
    let Some(message) = Dictionary::of(message) else {
        return Ok(false);
    };
    let method = message.value("method");
    let params = message.named("params").and_then(Dictionary::of);
    if method == ACTIVITY {
        if let Some(params) = &params
            && let Some(chat) = chat(near, &params.value("session_id")).await?
        {
            locked(&chat, keep_activity(&chat, params)).await?;
        }
        return Ok(true);
    }
    if let Some(params) = &params
        && method == "event"
        && params.some("session_id").is_none()
    {
        // The line is for everybody, and this program has the ways to them.
        let args = (or_nothing(&params.value("type")), params.value("payload"));
        let send = near.other("tui_gateway.server:_broadcast_global_event");
        return tell(&send, "", args).await.map(|()| true);
    }
    let Some(params) = params else {
        return Ok(false);
    };
    let is_question = message.value("id").is_string() && !method.is_null() && method != "event";
    if !is_question && params.value("type") != "request.cancel" {
        return Ok(false);
    }
    let Some(chat) = chat(near, &params.value("session_id")).await? else {
        return Ok(false);
    };
    if is_question {
        let again = "tui_gateway.server_requests:can_replay_request";
        let can_come_again: bool = near.function(again, (&method, &params)).await?;
        let mut open = json!({"id": message.value("id"), "method": method});
        if can_come_again {
            open["params"] = params.into();
        } else {
            open["replayable"] = false.into();
        }
        locked(&chat, chat.put("", OPEN, open)).await?;
    } else if let Some(payload) = params.named("payload").and_then(Dictionary::of) {
        let end = async {
            let open = open_request(&chat).await?;
            if open.is_some_and(|open| open.value("id") == payload.value("id")) {
                forget(&chat).await?;
            }
            Ok(())
        };
        locked(&chat, end).await?;
    }
    Ok(false)
}

/// Keeps the time of the last work, if the chat still waits for this turn.
async fn keep_activity(chat: &Live<'_>, params: &Dictionary) -> Done<()> {
    let get = |key| chat.call::<Value>("get", [key]);
    let Some(turn) = params.some("turn_id") else {
        return Ok(());
    };
    if is_true(&get("running").await?) && get("_compute_host_turn_id").await? == *turn {
        let time = params.value("activity_ns");
        chat.put("", "_compute_host_activity_ns", time).await?;
    }
    Ok(())
}

/// The chat with this open question.
async fn owner_of<'a>(near: &Live<'a>, request: &Value) -> Done<Option<(Value, Live<'a>)>> {
    if !is_true(request) {
        return Ok(None);
    }
    let ids: Vec<Value> = near.function("builtins:list", [near.other(CHATS)]).await?;
    for id in ids {
        let Some(chat) = near.other(CHATS).make("get", [&id]).await? else {
            continue;
        };
        let open = locked(&chat, open_request(&chat)).await?;
        if open.is_some_and(|open| open.value("id") == *request) {
            return Ok(Some((id, chat)));
        }
    }
    Ok(None)
}

/// Gives the answer of a person to the program that asked. Whether there is such a question.
async fn answer(frame: &Live<'_>) -> Done<bool> {
    let id: Value = frame.call("get", ["id"]).await?;
    let find = "tui_gateway.server:_compute_host_request_session";
    let Some(owner) = frame.made_by(find, [or_nothing(&id)]).await? else {
        return Ok(false);
    };
    let sid: Value = owner.value(0).await?;
    let chat = owner.part_of("__getitem__", [1]).await?;
    let is_away = "tui_gateway.server:_session_uses_compute_host";
    if !chat.function::<bool>(is_away, [&chat]).await? {
        return Ok(false);
    }
    let take = async {
        let open = open_request(&chat).await?;
        forget(&chat).await?;
        Ok(open.unwrap_or_default().value("method"))
    };
    let method = locked(&chat, take).await?;
    // The program does not know the passwords of this one, so they leave the answer here.
    let hide = "tui_gateway.server:_scrub_preview_vault_reply";
    let frame = frame
        .other(hide)
        .part_of("", (&chat, method, frame))
        .await?;
    let send = async {
        let host = chat.other(FIND).part_of("", ()).await?;
        let frame = json!({"frame": made("builtins:dict", &[frame])});
        tell(&host, "respond", (&sid, frame)).await
    };
    if except(send.await)?.is_err() {
        tracing::debug!(
            "compute-host response relay failed sid={}",
            or_nothing(&sid)
        );
    }
    Ok(true)
}
