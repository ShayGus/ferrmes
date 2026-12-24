//! Push to talk: a person presses a key and speaks. The recording ends when the person is silent, and the words go to
//! the client that started it.

use serde_json::{Value, json};

use super::{STOP_RECORDING, Server, VOICE_LOCK, imported, talk::read};
use crate::{
    commands::{
        server::Request,
        step::{Step, except, is_a},
    },
    python::{number, str_of},
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{PlainRef, is_true},
    },
    turn::tools::quiet,
};

const WHILE_CURRENT: &str = "tui_gateway.methods_voice:_voice_capture_callback.<locals>.call";
const WORDS: &str = "tui_gateway.methods_voice:_.voice.record.<locals>.words";
const PART: &str = "tui_gateway.methods_voice:_.voice.record.<locals>.part";

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.methods_voice:_stop_session_voice_capture",
        |call, session_id: Value| async {
            let server = Server::of(call);
            let end = async {
                let is_ours =
                    is_true(&session_id) && session_id == server.text("_voice_capture_sid").await?;
                if is_ours {
                    let next = server.number("_voice_capture_gen").await? + 1;
                    server.set(json!({"_voice_capture_gen": next})).await?;
                }
                Ok(is_ours)
            };
            if server.name(VOICE_LOCK).hold("", end).await? {
                server.stop_recording().await?;
                server.tell("_resume_voice_wake", ()).await?;
            }
            Ok(())
        }
    ),
    inner!("tui_gateway.methods_voice:_capture_live", |call| async {
        let server = Server::of(call);
        match imported(&server.0, "hermes_cli.voice:is_continuous_active").await {
            Ok(is_active) => is_active.says("", ()).await,
            // An older engine cannot say it.
            Err(error) if is_a(&server.0, &error, &["builtins:ImportError"]).await? => Ok(false),
            Err(error) => Err(error),
        }
    }),
    inner!(
        "tui_gateway.methods_voice:_voice_capture_callback",
        |call| async {
            let server = Server::of(call);
            let number = server.number("_voice_capture_gen");
            let number = server.name(VOICE_LOCK).hold("", number).await?;
            while_current(&server, &json!(Live::argument(call, "fn")), number).await
        }
    ),
    inner!(WHILE_CURRENT, |call, of: i64| async {
        let server = Server::of(call);
        let now = server.number("_voice_capture_gen");
        if server.name(VOICE_LOCK).hold("", now).await? != of {
            return Ok(());
        }
        let work = Live::argument(call, "work");
        match Live::optional(call, "words") {
            Some(words) => work.call("", [words]).await,
            None => work.call("", ()).await,
        }
    }),
    inner!(WORDS, |call| async {
        let words = json!({"text": Live::optional(call, "words")});
        Server::of(call).tell("_vr_transcript", [words]).await
    }),
    inner!(PART, |call| async {
        let words = json!({"text": Live::optional(call, "words")});
        Server::of(call)
            .tell("_voice_emit", ("voice.partial", words))
            .await
    }),
    inner!("tui_gateway.methods_voice:_vr_transcript", |call| async {
        let server = Server::of(call);
        server
            .tell(
                "_voice_emit",
                ("voice.transcript", Live::optional(call, "payload")),
            )
            .await?;
        server.tell("_resume_voice_wake", ()).await
    }),
    inner!(
        "tui_gateway.methods_voice:_vr_on_stop_phrase",
        |call| async {
            let server = Server::of(call);
            let chat = server.text("_voice_capture_sid").await?;
            let named = json!({"stop_loop": false, "stop_tts": true});
            server
                .tell_named("_end_session_voice_chat", [chat], named)
                .await?;
            let words = json!({"stop_phrase": true, "text": Live::optional(call, "t")});
            server.tell("_vr_transcript", [words]).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_vr_on_silent_limit",
        |call| async {
            let server = Server::of(call);
            let chat = server.text("_voice_capture_sid").await?;
            server
                .name("_set_session_voice_off")
                .call::<Value>("", [chat])
                .await?;
            server
                .tell("_vr_transcript", [json!({"no_speech_limit": true})])
                .await
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_vr_on_status",
        |call, state: Value| async {
            let server = Server::of(call);
            server
                .tell("_voice_emit", ("voice.status", json!({"state": state})))
                .await?;
            if state == "idle" {
                server.tell("_resume_voice_wake", ()).await?;
            }
            Ok(())
        }
    ),
    flow!("tui_gateway.methods_voice:_.voice.record", |call| async {
        record(&Server::of(call), &read(call)?).await
    }),
];

/// A function that does nothing any more when the recording ended that it belongs to.
async fn while_current<'a>(
    server: &Server<'a>,
    work: &Value,
    number: i64,
) -> Step<Option<Live<'a>>> {
    let known = json!({"work": work, "of": number});
    server.0.callback(WHILE_CURRENT, known, &["words"]).await
}

async fn record(server: &Server<'_>, request: &Request<'_>) -> Step<Value> {
    let action = request.field_or("action", "start");
    let is_start = action == "start";
    if !is_start && action != "stop" {
        return Ok(request.no(4019, format!("unknown voice action: {}", str_of(&action))));
    }
    let client = server.name("_caller_transport").make("", ()).await?;
    if let Some(owner) = super::wake::owner(server).await?.0 {
        let is_own = match &client {
            Some(client) => owner.same(client).await?,
            None => false,
        };
        if !is_own {
            return Ok(request.ok(json!({"status": "busy", "reason": "wake_owned"})));
        }
    }
    let mut took_word = false;
    let work = if is_start {
        start(server, request, client.as_ref(), &mut took_word).await
    } else {
        stop(server, request, client.as_ref()).await
    };
    let error = match except(work)? {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    if took_word || !is_start {
        server.tell("_resume_voice_wake", ()).await?;
    }
    if is_a(&server.0, &error, &["builtins:ImportError"]).await? {
        let text = "voice module not available — install audio dependencies";
        return Ok(request.no(5025, text));
    }
    Ok(request.no(5025, error.text()))
}

/// The chat that gets the words from now on. An answer means that another chat records now.
async fn target(
    server: &Server<'_>,
    request: &Request<'_>,
    client: Option<&Live<'_>>,
) -> Step<Result<Value, Value>> {
    let chat = request.get("session_id");
    let chat = if is_true(chat) {
        chat.clone()
    } else {
        "".into()
    };
    let current = server.text("_voice_capture_sid").await?;
    if !current.is_empty() && chat != current && server.is("_capture_live").await? {
        return Ok(Err(
            request.no(4016, "voice capture is busy in another session")
        ));
    }
    let set = async {
        if is_true(&chat) {
            server
                .set(json!({"_voice_event_sid": PlainRef(&chat)}))
                .await?;
        }
        server.set(json!({"_voice_event_transport": client})).await
    };
    server.name(VOICE_LOCK).hold("", set).await?;
    Ok(Ok(chat))
}

async fn stop(
    server: &Server<'_>,
    request: &Request<'_>,
    client: Option<&Live<'_>>,
) -> Step<Value> {
    if let Err(answer) = target(server, request, client).await? {
        return Ok(answer);
    }
    let stop = imported(&server.0, STOP_RECORDING).await?;
    stop.call_named::<()>("", (), json!({"force_transcribe": true}))
        .await?;
    server.tell("_resume_voice_wake", ()).await?;
    Ok(request.ok(json!({"status": "stopped"})))
}

async fn start(
    server: &Server<'_>,
    request: &Request<'_>,
    client: Option<&Live<'_>>,
    took_word: &mut bool,
) -> Step<Value> {
    let any = &server.0;
    let own = [PlainRef(request.get("session_id"))];
    if !server.name("_session_voice_enabled").says("", own).await? {
        return Ok(request.no(4015, "voice mode is off — enable with /voice on"));
    }
    let chat = match target(server, request, client).await? {
        Ok(chat) => chat,
        Err(answer) => return Ok(answer),
    };
    // A person who speaks stops the loudspeaker.
    server
        .tell_named("_tts_stream_stop", (), json!({"user_barge": true}))
        .await?;
    let start = imported(any, "hermes_cli.voice:start_continuous").await?;
    let probe = async {
        let set = imported(any, "hermes_cli.voice:set_voice_busy_probe").await?;
        set.call::<()>("", [server.name("_any_session_running")])
            .await
    };
    quiet(probe.await)?;
    let settings = server.name("_voice_cfg_dict").part_of("", ()).await?;
    let setting = async |name: &str, usual: Value| {
        let own = settings.make("get", [name]).await?;
        server
            .name("_voice_cfg_number")
            .call::<Value>("", (own, usual))
            .await
    };
    let most = setting("max_recording_seconds", json!(120.0)).await?;
    // The detector of the wake word gives the microphone away. The end of the recording gives it back.
    let pause = async {
        let pause = super::wake::engine(server, "pause_listening").await?;
        pause
            .call_named::<Value>("", (), json!({"owner": client}))
            .await
    };
    *took_word = quiet(pause.await)?.is_some_and(|paused| is_true(&paused));
    if *took_word {
        let set = server.set(json!({"_voice_wake_owner": client}));
        server.name(VOICE_LOCK).hold("", set).await?;
    }
    let live = async |work: Value| {
        server
            .name("_voice_capture_callback")
            .part_of("", [work])
            .await
    };
    let words = any.callback(WORDS, json!({}), &["words"]).await?;
    let part = any.callback(PART, json!({}), &["words"]).await?;
    let named = json!({
        "on_transcript": live(json!(words)).await?,
        "on_status": server.name("_vr_on_status"),
        "on_silent_limit": live(json!(server.name("_vr_on_silent_limit"))).await?,
        "silence_threshold": setting("silence_threshold", json!(200)).await?,
        "silence_duration": setting("silence_duration", json!(3.0)).await?,
        "auto_restart": false,
        "max_recording_seconds": if number(&most).is_some_and(|most| most > 0.0) { most } else { json!(0.0) },
        "on_stop_phrase": live(json!(server.name("_vr_on_stop_phrase"))).await?,
        "on_partial": live(json!(part)).await?,
    });
    let started: Value = start.call_named("", (), named).await?;
    if started == false {
        server.tell("_resume_voice_wake", ()).await?;
        return Ok(request.ok(json!({"status": "busy"})));
    }
    let set = server.set(json!({"_voice_capture_sid": PlainRef(&chat)}));
    server.name(VOICE_LOCK).hold("", set).await?;
    Ok(request.ok(json!({"status": "recording"})))
}
