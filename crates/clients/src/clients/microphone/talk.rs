//! `/voice`: whether a person speaks to the agent, and whether the agent speaks its answers. For a chat of this gateway
//! the chat itself has the mode. The older terminal server has it in two variables of its environment.

use serde_json::{Map, Value, json};

use super::{SPEAKER_LOCK, STOP_RECORDING, Server, imported};
use crate::{
    commands::{
        server::Request,
        step::{Step, except, is_a},
    },
    python::str_of,
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, for_python, inner},
        values::{PlainRef, is_true},
    },
    turn::tools::quiet,
};

const MODE: &str = "HERMES_VOICE";
const SPEECH: &str = "HERMES_VOICE_TTS";
const LEASE: &str = "tui_gateway.methods_voice:_tts_lease_async.<locals>._run";
const NO_MODULE: &[&str] = &["builtins:ImportError"];

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.methods_voice:_caller_transport",
        |call| async {
            let server = Server::of(call);
            let own = server.name("current_transport").make("", ()).await?;
            match own {
                Some(own) if own.is_true().await? => Ok(Some(own)),
                _ => server.state("_stdio_transport").await,
            }
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_voice_emit",
        |call, event: String| async {
            let server = Server::of(call);
            let lock = server.name(super::VOICE_LOCK);
            let target = async {
                Ok((
                    server.text("_voice_event_sid").await?,
                    server.state("_voice_event_transport").await?,
                ))
            };
            let (chat, client) = lock.hold("", target).await?;
            server
                .tell(
                    "_emit_on",
                    (client, event, chat, Live::optional(call, "payload")),
                )
                .await
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_emit_on",
        |call, event: String, sid: Value| async {
            let server = Server::of(call);
            let bound = match Live::optional(call, "transport") {
                Some(client) => Some(server.name("bind_transport").part_of("", [client]).await?),
                None => None,
            };
            let sent = server
                .tell("_emit", (event, sid, Live::optional(call, "payload")))
                .await;
            if let Some(bound) = bound {
                server.tell("reset_transport", [bound]).await?;
            }
            sent
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_voice_mode_enabled",
        |call| async { Server::of(call).is_switch_on(MODE).await }
    ),
    inner!(
        "tui_gateway.methods_voice:_voice_tts_enabled",
        |call| async { Server::of(call).is_switch_on(SPEECH).await }
    ),
    inner!(
        "tui_gateway.methods_voice:_session_voice_enabled",
        |call| async {
            let server = Server::of(call);
            let find = "gateway.session_config:local_voice_enabled";
            let own = of_chat(&server, find, [call.get::<Value>("session_id")]).await?;
            match own {
                None | Some(Value::Null) => server.is("_voice_mode_enabled").await.map(Value::from),
                Some(own) => Ok(own),
            }
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_set_session_voice_off",
        |call| async {
            let server = Server::of(call);
            let set = "gateway.session_config:set_local_voice_mode";
            let args = (call.get::<Value>("session_id"), "off");
            Ok(of_chat(&server, set, args).await? == Some(Value::Bool(true)))
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_end_voice_chat",
        |call, stop_loop: bool, stop_tts: bool| async {
            let server = Server::of(call);
            server.switch(SPEECH, false).await?;
            server.switch(MODE, false).await?;
            if stop_loop {
                server.stop_recording().await?;
            }
            if stop_tts {
                quiet(server.stop_speaking().await)?;
            }
            Ok(())
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_end_session_voice_chat",
        |call, stop_loop: bool, stop_tts: bool| async {
            let server = Server::of(call);
            let chat = [call.get::<Value>("session_id")];
            if !server.name("_set_session_voice_off").says("", chat).await? {
                let named = json!({"stop_loop": stop_loop, "stop_tts": stop_tts});
                server.tell_named("_end_voice_chat", (), named).await?;
            } else if stop_tts {
                quiet(server.stop_speaking().await)?;
            }
            Ok(())
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_tts_lease_async",
        |call, lease: String, active: Value| async {
            let server = Server::of(call);
            let known = json!({"lease": lease, "active": active});
            let work = server.0.callback(LEASE, known, &[]).await?;
            server
                .start(&format!("tts-lease-{lease}"), work, json!([]))
                .await
        }
    ),
    inner!(LEASE, |call, lease: String, active: Value| async {
        let server = Server::of(call);
        let engine = if is_true(&active) {
            "acquire"
        } else {
            "release"
        };
        let engine = format!("speech.synthesis.lifecycle:{engine}_tts_lease");
        let done = async {
            imported(&server.0, &engine)
                .await?
                .call::<()>("", [&lease])
                .await
        };
        if let Err(error) = except(done.await)? {
            let line = (
                "voice: tts lease %s active=%s failed: %s",
                lease,
                active,
                error.text(),
            );
            server.log("debug", line).await?;
        }
        Ok(())
    }),
    inner!(
        "tui_gateway.methods_voice:_running_sessions",
        |call| async {
            let server = Server::of(call);
            running(&server).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_any_session_running",
        |call| async {
            let server = Server::of(call);
            Ok(quiet(server.is("_running_sessions").await)?.unwrap_or_default())
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_tts_stream_stop",
        |call, user_barge: Value| async {
            stop_speech(&Server::of(call), is_true(&user_barge)).await
        }
    ),
    inner!("tui_gateway.methods_voice:_voice_cfg_dict", |call| async {
        let server = Server::of(call);
        let dictionary = &["builtins:dict"];
        if let Some(all) = server.name("_load_cfg").make("", ()).await?
            && all.is_one_of(dictionary).await?
            && let Some(voice) = all.make("get", ["voice"]).await?
            && voice.is_one_of(dictionary).await?
        {
            return Ok(json!(voice));
        }
        Ok(json!({}))
    }),
    inner!(
        "tui_gateway.methods_voice:_voice_cfg_number",
        |call| async {
            if let Some(value) = Live::optional(call, "value")
                && value.is_one_of(&["builtins:int", "builtins:float"]).await?
                && !value.is_one_of(&["builtins:bool"]).await?
            {
                return Ok(Some(value));
            }
            Ok(Live::optional(call, "default"))
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_voice_status_payload",
        |call, extra: Map<String, Value>| async {
            let server = Server::of(call);
            let settings = server.name("_voice_cfg_dict").part_of("", ()).await?;
            let key: Value = settings.call("get", ["record_key"]).await?;
            let key = key.as_str().filter(|key| !key.is_empty());
            let mut answer = Map::new();
            answer.insert(
                "enabled".into(),
                server.is("_voice_mode_enabled").await?.into(),
            );
            answer.insert("record_key".into(), key.unwrap_or("ctrl+b").into());
            answer.insert("tts".into(), server.is("_voice_tts_enabled").await?.into());
            answer.extend(extra);
            Ok(answer)
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_voice_toggle_status",
        |call| async { status(&read(call)?).await }
    ),
    inner!(
        "tui_gateway.methods_voice:_voice_toggle_mode",
        |call| async { switch_mode(&read(call)?).await }
    ),
    inner!(
        "tui_gateway.methods_voice:_set_voice_tts",
        |call, on: Value| async {
            let server = Server::of(call);
            server.switch(SPEECH, is_true(&on)).await?;
            if !is_true(&on) {
                server.stop_speaking().await?;
            }
            server.tell("_tts_lease_async", ("tui:voice-tts", on)).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_voice_toggle_tts",
        |call| async {
            let request = read(call)?;
            let server = Server::of(call);
            if !server.is("_voice_mode_enabled").await? {
                return Ok(request.no(4014, "enable voice mode first: /voice on"));
            }
            let is_on = server.is("_voice_tts_enabled").await?;
            server.tell("_set_voice_tts", [!is_on]).await?;
            let state: Value = server.name("_voice_status_payload").call("", ()).await?;
            Ok(request.ok(state))
        }
    ),
    flow!("tui_gateway.methods_voice:_.voice.toggle", |call| async {
        let request = read(call)?;
        let server = Server::of(call);
        let action = request.field_or("action", "status");
        let work = match &action {
            Value::String(action) => {
                let all = server.name("_VOICE_TOGGLE_ACTIONS");
                all.make("get", [action]).await?
            }
            _ => None,
        };
        match work {
            Some(work) => {
                work.call("", (&request.id, Live::argument(call, "params")))
                    .await
            }
            None => Ok(request.no(4013, format!("unknown voice action: {}", str_of(&action)))),
        }
    }),
    flow!("tui_gateway.methods_voice:_.voice.tts", |call| async {
        let request = read(call)?;
        let server = Server::of(call);
        if request.is_set("stop") {
            server.stop_speaking().await?;
            return Ok(request.ok(json!({"status": "stopped"})));
        }
        if !is_true(&request.field_or("text", "")) {
            return Ok(request.no(4020, "text required"));
        }
        let engine = server
            .0
            .other("importlib:import_module")
            .part_of("", ["hermes_cli.voice"]);
        if let Err(error) = except(engine.await)? {
            let is_missing = is_a(&server.0, &error, NO_MODULE).await?;
            let text = if is_missing {
                "voice module not available".to_owned()
            } else {
                error.text()
            };
            return Ok(request.no(5026, text));
        }
        let speak = server.name("_speak_text_with_barge");
        server
            .start(
                "voice-tts-rpc",
                speak,
                json!([PlainRef(request.get("text"))]),
            )
            .await?;
        Ok(request.ok(json!({"status": "speaking"})))
    }),
];

pub(super) fn read(call: &Call) -> Step<Request<'_>> {
    Request::of(call).ok_or_else(for_python)
}

/// Asks the gateway about the mode of a chat. `None` means that there is no such gateway here.
async fn of_chat(
    server: &Server<'_>,
    name: &str,
    args: impl serde::Serialize,
) -> Step<Option<Value>> {
    let asked = async { imported(&server.0, name).await?.call("", args).await };
    match asked.await {
        Ok(answer) => Ok(Some(answer)),
        Err(error) if is_a(&server.0, &error, NO_MODULE).await? => Ok(None),
        Err(error) => Err(error),
    }
}

/// The chats where the agent works now.
async fn running<'a>(server: &Server<'a>) -> Step<Vec<Live<'a>>> {
    let all = server.name("_sessions");
    let lock = server.name("_sessions_lock");
    let find = async {
        let mut running = Vec::new();
        let values = all.part_of("values", ()).await?;
        for chat in all
            .other("builtins:list")
            .part_of("", [values])
            .await?
            .items()
            .await?
        {
            if chat.says("get", ["running"]).await? {
                running.push(chat);
            }
        }
        Ok(running)
    };
    lock.hold("", find).await
}

/// Stops the reply that the loudspeaker reads. The next turn tells the model when a person spoke over it.
async fn stop_speech(server: &Server<'_>, is_person: bool) -> Step<()> {
    let state = async {
        let state = server.state("_tts_stream_state").await?;
        server.set(json!({"_tts_stream_state": null})).await?;
        Ok(state)
    };
    let state = server.name(SPEAKER_LOCK).hold("", state).await?;
    let find = async {
        let mut reading = Vec::new();
        for (stop, done) in super::listener::replies(server).await? {
            if !done.says("is_set", ()).await? {
                reading.push(stop);
            }
        }
        Ok(reading)
    };
    let reading = server.name(super::LISTENER_LOCK).hold("", find).await?;
    if state.is_none() && reading.is_empty() {
        return Ok(());
    }
    for stop in &reading {
        stop.call::<()>("set", ()).await?;
    }
    let is_cut = match &state {
        _ if !reading.is_empty() => true,
        Some(state) => {
            let done = state.part_of("__getitem__", ["done"]).await?;
            !done.says("is_set", ()).await?
        }
        None => false,
    };
    if is_person && is_cut {
        let place: Vec<String> = server.0.function("traceback:format_stack", ()).await?;
        let line = "TTS CUT: _tts_stream_stop(user_barge=True) — new turn or interrupt cutting in-flight TTS\n%s";
        server.log("debug", (line, place.concat())).await?;
        let mark = "speech.synthesis.streaming:mark_speech_interrupted";
        imported(&server.0, mark).await?.call::<()>("", ()).await?;
    }
    if let Some(state) = state {
        state
            .part_of("__getitem__", ["stop"])
            .await?
            .call::<()>("set", ())
            .await?;
    }
    let player = async {
        imported(&server.0, "speech.voice.mode:stop_playback")
            .await?
            .call::<()>("", ())
            .await
    };
    quiet(player.await).map(drop)
}

/// The mode, and why speech does not work here.
async fn status(request: &Request<'_>) -> Step<Value> {
    let server = Server(request.any.other("tui_gateway.server:__dict__"));
    let mut answer: Map<String, Value> = server.name("_voice_status_payload").call("", ()).await?;
    let look = async {
        let check = imported(&server.0, "speech.voice.mode:check_voice_requirements").await?;
        let found = check
            .part_of_named("", (), json!({"list_devices": true}))
            .await?;
        let mut parts = Map::new();
        for name in ["available", "audio_available", "stt_available"] {
            parts.insert(name.into(), found.says("get", [name]).await?.into());
        }
        let details: Value = found.call("get", ["details"]).await?;
        parts.insert(
            "details".into(),
            if is_true(&details) {
                details
            } else {
                "".into()
            },
        );
        Ok(parts)
    };
    match except(look.await)? {
        Ok(parts) => answer.extend(parts),
        Err(error) => {
            let line = "voice.toggle status: requirements probe failed: %s";
            server.log("warning", (line, error.text())).await?;
        }
    }
    Ok(request.ok(answer))
}

async fn switch_mode(request: &Request<'_>) -> Step<Value> {
    let server = Server(request.any.other("tui_gateway.server:__dict__"));
    let is_on = request.get("action") == "on";
    server.switch(MODE, is_on).await?;
    let mut hint = Value::from("");
    if is_on {
        let words = async {
            let find = "speech.voice_mode_transcript:voice_stop_hint";
            imported(&server.0, find).await?.call::<Value>("", ()).await
        };
        if let Some(words) = quiet(words.await)? {
            hint = words;
        }
        if server.is("_voice_tts_enabled").await? {
            // The engine gets ready now, not at the first answer.
            server
                .tell("_tts_lease_async", ("tui:voice-tts", true))
                .await?;
        } else {
            let settings = server.name("_voice_cfg_dict").part_of("", ()).await?;
            let speaks: Value = settings.call("get", ["auto_tts"]).await?;
            let is_on = server.name("is_truthy_value");
            let is_on = is_on
                .part_of_named("", [speaks], json!({"default": false}))
                .await?;
            if is_on.is_true().await? {
                server.tell("_set_voice_tts", [true]).await?;
            }
        }
    } else {
        let stop = async {
            imported(&server.0, STOP_RECORDING)
                .await?
                .call::<()>("", ())
                .await
        };
        if let Err(error) = except(stop.await)?
            && !is_a(&server.0, &error, NO_MODULE).await?
        {
            let line = "voice: stop_continuous failed during toggle off: %s";
            server.log("warning", (line, error.text())).await?;
        }
        server.tell("_set_voice_tts", [false]).await?;
    }
    let state = server.name("_voice_status_payload");
    let state: Value = state.call_named("", (), json!({"stop_hint": hint})).await?;
    Ok(request.ok(state))
}
