//! While the agent works or speaks, a person can speak too, and that stops the agent. One microphone listens for this,
//! and it belongs to one turn at a time. A newer turn takes it: the old listener ends, and then the next one starts
//! with the settings and the keys of the new turn.

use serde_json::{Value, json};

use super::{LISTENER_LOCK, SPEAKER_LOCK, Server, VOICE_LOCK, imported};
use crate::{
    commands::step::{Step, except, is_a},
    python::{number, str_of, strip, whole_number},
    rules::{
        Rule,
        live::Live,
        macros::inner,
        values::{Tuple, is_true},
    },
    turn::tools::quiet,
};

const LISTEN: &str = "tui_gateway.methods_voice_listener:_full_duplex_listener";
const MUST_STOP: &str =
    "tui_gateway.methods_voice_listener:_full_duplex_listener.<locals>._should_stop";
const HEARD: &str = "tui_gateway.methods_voice_listener:_full_duplex_listener.<locals>._on_trigger";
const SPEAK: &str = "tui_gateway.methods_voice_listener:_speak_text_with_barge.<locals>._speak";

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.methods_voice_listener:_fd_owner_from_context",
        |call| async {
            let server = Server::of(call);
            let chat = server
                .name("_current_runtime_session_record.get")
                .make("", ())
                .await?;
            let (mut id, mut turn) = (Value::from(""), None);
            if let Some(chat) = &chat {
                id = server.name("_lifecycle_own_sid").call("", [chat]).await?;
                if !is_true(&id) {
                    let own: Value = chat.call("get", ["_sid"]).await?;
                    id = if is_true(&own) {
                        str_of(&own)
                    } else {
                        String::new()
                    }
                    .into();
                }
                let key: Value = server.name("stream_segments.SESSION_KEY").field("").await?;
                turn = chat.make("get", [key]).await?;
            }
            let client = server.name("current_transport").make("", ()).await?;
            let context = server
                .0
                .other("contextvars:copy_context")
                .part_of("", ())
                .await?;
            Ok(
                json!({"sid": id, "session": chat, "turn": turn, "transport": client, "ctx": context}),
            )
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_fd_spawn_listener",
        |call, r#gen: i64| async {
            let server = Server::of(call);
            spawn(&server, Live::argument(call, "owner"), r#gen).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_arm_full_duplex_listener",
        |call, claim: Value| async {
            let server = Server::of(call);
            let owner = server
                .name("_fd_owner_from_context")
                .part_of("", ())
                .await?;
            let take = take(&server, &owner, is_true(&claim));
            match server.name(LISTENER_LOCK).hold("", take).await? {
                Some(number) => server.tell("_fd_spawn_listener", (owner, number)).await,
                None => Ok(()),
            }
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_fd_next_owner",
        |call, r#gen: i64| async {
            let server = Server::of(call);
            let next = async {
                let number = server.number("_fd_gen").await?;
                let owner = server.state("_fd_owner").await?;
                if number == r#gen || owner.is_none() || !server.is("_voice_mode_enabled").await? {
                    server
                        .set(json!({"_fd_listener_active": false, "_fd_owner": null}))
                        .await?;
                    return Ok(None);
                }
                Ok(Some(Tuple {
                    items: (owner, number),
                }))
            };
            server.name(LISTENER_LOCK).hold("", next).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_fd_listener_exit",
        |call, r#gen: i64| async {
            let server = Server::of(call);
            match server.name("_fd_next_owner").make("", [r#gen]).await? {
                Some(next) => {
                    let args = (next.item(0).await?, next.value::<i64>(1).await?);
                    server.tell("_fd_spawn_listener", args).await
                }
                None => Ok(()),
            }
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_release_fd_listener_owner",
        |call| async {
            let server = Server::of(call);
            let close = server.set(json!({"_fd_owner": null, "_fd_closed": true}));
            server.name(LISTENER_LOCK).hold("", close).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_arm_barge_listener_if_enabled",
        |call, claim: Value| async {
            let server = Server::of(call);
            if server.is("_voice_mode_enabled").await? {
                let settings = server.name("_voice_cfg_dict").part_of("", ()).await?;
                if settings.says("get", ("barge_in", true)).await? {
                    server.tell("_arm_full_duplex_listener", [claim]).await?;
                }
            }
            Ok(())
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_fd_tts_pending",
        |call| async { is_speaking(&Server::of(call)).await }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_fd_scope_missing",
        |call| async {
            let server = Server::of(call);
            let scope = async |name: &str| {
                let name = format!("agent.secret_scope:{name}");
                imported(&server.0, &name).await
            };
            Ok(scope("is_multiplex_active").await?.says("", ()).await?
                && scope("current_secret_scope")
                    .await?
                    .make("", ())
                    .await?
                    .is_none())
        }
    ),
    inner!(LISTEN, |call, r#gen: i64| async {
        let server = Server::of(call);
        let owner = Live::argument(call, "owner");
        if let Err(error) = except(listen(&server, &owner, r#gen).await)? {
            let named = json!({"exc_info": error});
            server
                .name("logger")
                .call_named::<()>("debug", ["full-duplex listener failed"], named)
                .await?;
        }
        server.tell("_fd_listener_exit", [r#gen]).await
    }),
    inner!(MUST_STOP, |call, r#gen: i64| async {
        let server = Server::of(call);
        if is_taken(&server, r#gen).await? || !server.is("_voice_mode_enabled").await? {
            return Ok(true);
        }
        let is_running = match Live::optional(call, "session") {
            Some(chat) => chat.says("get", ["running"]).await?,
            None => false,
        };
        Ok(!is_running
            && !server.is("_fd_tts_pending").await?
            && !Live::argument(call, "is_playing").says("", ()).await?)
    }),
    inner!(HEARD, |call, r#gen: i64, phase: String| async {
        let server = Server::of(call);
        if is_taken(&server, r#gen).await? {
            let line = "full-duplex listener: trip after the mic moved; dropped";
            return server.log("debug", [line]).await;
        }
        Live::argument(call, "tripped")
            .call::<()>("set", ())
            .await?;
        server
            .tell("_fd_trip", (phase, Live::argument(call, "owner")))
            .await
    }),
    inner!(
        "tui_gateway.methods_voice_listener:_fd_barge_params",
        |call| async {
            let settings = Live::argument(call, "cfg");
            let factor: Value = settings
                .call("get", ["barge_in_threshold_multiplier"])
                .await?;
            let factor = Some(factor)
                .filter(is_true)
                .and_then(|factor| number(&factor));
            let wait: Value = settings
                .call("get", ("barge_in_grace_seconds", 0.5))
                .await?;
            let wait = number(&wait).and_then(|wait| whole_number(&json!(wait * 1000.0)));
            Ok(Tuple {
                items: (factor.unwrap_or_default(), wait.unwrap_or(500).max(0)),
            })
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_fd_trip",
        |call, phase: String| async {
            stop_agent(&Server::of(call), &Live::argument(call, "owner"), &phase).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_fd_emit",
        |call, event: String| async {
            let server = Server::of(call);
            let owner = Live::argument(call, "owner");
            let payload = Live::optional(call, "payload");
            let chat: Value = owner.call("__getitem__", ["sid"]).await?;
            if !is_true(&chat) {
                return server.tell("_voice_emit", (event, payload)).await;
            }
            let client = owner.make("__getitem__", ["transport"]).await?;
            server
                .tell("_emit_on", (client, event, chat, payload))
                .await
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_deliver_fd_transcript",
        |call, text: String| async {
            deliver(&Server::of(call), &Live::argument(call, "owner"), &text).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice_listener:_speak_text_with_barge",
        |call| async {
            let server = Server::of(call);
            let speak = imported(&server.0, "hermes_cli.voice:speak_text").await?;
            let event = server.name("threading.Event");
            let (stop, done) = (event.part_of("", ()).await?, event.part_of("", ()).await?);
            let row = server
                .0
                .other("builtins:tuple")
                .part_of("", [json!([stop, done])])
                .await?;
            let add = server.name("_fd_speak_pipelines").call::<()>("add", [&row]);
            server.name(LISTENER_LOCK).hold("", add).await?;
            let known = json!({
                "speak": speak, "text": Live::optional(call, "text"), "stop": stop, "done": done, "row": row,
            });
            let work = server.0.callback(SPEAK, known, &[]).await?;
            server.start("voice-tts-speak", work, json!([])).await?;
            // The loudspeaker never takes the microphone from a turn.
            server
                .tell_named(
                    "_arm_barge_listener_if_enabled",
                    (),
                    json!({"claim": false}),
                )
                .await
        }
    ),
    inner!(SPEAK, |call| async {
        let server = Server::of(call);
        let speak = Live::argument(call, "speak");
        let text = Live::optional(call, "text");
        let mut spoken = speak
            .call::<Value>("", (&text, Live::argument(call, "stop")))
            .await;
        if let Err(error) = &spoken
            && is_a(&server.0, error, &["builtins:TypeError"]).await?
        {
            // An older engine cannot stop in the middle.
            spoken = speak.call("", [text]).await;
        }
        Live::argument(call, "done").call::<()>("set", ()).await?;
        let row = [Live::argument(call, "row")];
        let drop_it = server
            .name("_fd_speak_pipelines")
            .call::<()>("discard", row);
        server.name(LISTENER_LOCK).hold("", drop_it).await?;
        spoken.map(drop)
    }),
];

/// The replies that the loudspeaker reads as a whole: the event that stops each one, and the event of its end. The
/// caller has the lock.
pub(super) async fn replies<'a>(server: &Server<'a>) -> Step<Vec<(Live<'a>, Live<'a>)>> {
    let mut rows = Vec::new();
    for row in server.name("_fd_speak_pipelines").items().await? {
        let event = async |index: usize| row.part_of("__getitem__", [index]).await;
        rows.push((event(0).await?, event(1).await?));
    }
    Ok(rows)
}

/// Starts the listener of a turn. When that does not work, the next turn that waits for the microphone gets it.
async fn spawn(server: &Server<'_>, mut owner: Live<'_>, mut number: i64) -> Step<()> {
    loop {
        let context = owner.part_of("__getitem__", ["ctx"]).await?;
        let args = Tuple {
            items: (server.name("_full_duplex_listener"), number, &owner),
        };
        let named = json!({
            "target": context.part("run").await?, "args": args, "daemon": true, "name": "voice-full-duplex",
        });
        let start = async {
            let thread = server
                .name("threading.Thread")
                .part_of_named("", (), named)
                .await?;
            thread.call::<()>("start", ()).await
        };
        let error = match start.await {
            Ok(()) => return Ok(()),
            Err(error) => error,
        };
        if !is_a(&server.0, &error, &["builtins:RuntimeError"]).await? {
            return Err(error);
        }
        let line =
            "full-duplex listener thread could not start; handing the mic on or releasing it";
        let named = json!({"exc_info": error});
        server
            .name("logger")
            .call_named::<()>("warning", [line], named)
            .await?;
        let Some(next) = server.name("_fd_next_owner").make("", [number]).await? else {
            return Ok(());
        };
        owner = next.part_of("__getitem__", [0]).await?;
        number = next.value(1).await?;
    }
}

async fn part<'a>(of: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    of.make("__getitem__", [name]).await
}

/// Takes the microphone for a turn. A number means that its listener must start now. The caller has the lock.
async fn take(server: &Server<'_>, owner: &Live<'_>, is_claim: bool) -> Step<Option<i64>> {
    if server.is_on("_fd_closed").await? {
        return Ok(None);
    }
    let next = server.number("_fd_gen").await? + 1;
    if !server.is_on("_fd_listener_active").await? {
        let names = json!({"_fd_gen": next, "_fd_owner": owner, "_fd_listener_active": true});
        server.set(names).await?;
        return Ok(Some(next));
    }
    if is_claim
        && part(owner, "session").await?.is_some()
        && let Some(current) = server.state("_fd_owner").await?
    {
        let mut is_other = false;
        for name in ["session", "turn"] {
            let args = (part(&current, name).await?, part(owner, name).await?);
            is_other |= server.0.function::<bool>("operator:is_not", args).await?;
        }
        if is_other {
            // The listener that works now sees the new number, and gives the microphone away.
            server
                .set(json!({"_fd_gen": next, "_fd_owner": owner}))
                .await?;
        }
    }
    Ok(None)
}

/// Whether the loudspeaker still speaks an answer.
async fn is_speaking(server: &Server<'_>) -> Step<bool> {
    let state = server.state("_tts_stream_state");
    let state = server.name(SPEAKER_LOCK).hold("", state).await?;
    let mut all = Vec::new();
    if let Some(state) = state {
        all.push(state.part_of("__getitem__", ["done"]).await?);
    }
    let rows = server.name(LISTENER_LOCK).hold("", replies(server)).await?;
    all.extend(rows.into_iter().map(|(_, done)| done));
    for done in all {
        if !done.says("is_set", ()).await? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Whether a newer turn has the microphone, or the program ends.
async fn is_taken(server: &Server<'_>, number: i64) -> Step<bool> {
    let look = async {
        Ok(server.number("_fd_gen").await? != number || server.is_on("_fd_closed").await?)
    };
    server.name(LISTENER_LOCK).hold("", look).await
}

/// Listens until the turn ends or a person speaks. The words go to the chat of the turn.
async fn listen(server: &Server<'_>, owner: &Live<'_>, number: i64) -> Step<()> {
    let is_closed = server.is_on("_fd_closed");
    if server.name(LISTENER_LOCK).hold("", is_closed).await? {
        return Ok(());
    }
    if server.is("_fd_scope_missing").await? {
        let line = "full-duplex listener: no profile scope for the owning turn; mic not opened";
        return server.log("warning", [line]).await;
    }
    let voice = async |name: &str| imported(&server.0, &format!("speech.voice.mode:{name}")).await;
    let (listen, is_playing, write_down) = (
        voice("full_duplex_listen").await?,
        voice("is_audio_output_active").await?,
        voice("transcribe_recording").await?,
    );
    let tripped = server.name("threading.Event").part_of("", ()).await?;
    let chat = owner.make("__getitem__", ["session"]).await?;
    let known = json!({"gen": number, "session": chat, "is_playing": is_playing});
    let must_stop = server.0.callback(MUST_STOP, known, &[]).await?;
    let known = json!({"gen": number, "owner": owner, "tripped": tripped});
    let heard = server.0.callback(HEARD, known, &["phase"]).await?;
    let settings = server.name("_voice_cfg_dict").part_of("", ()).await?;
    let limits: Tuple<(f64, i64)> = server.name("_fd_barge_params").call("", [settings]).await?;
    let (factor, wait) = limits.items;
    let named = json!({
        "is_playing": is_playing, "on_trigger": heard, "multiplier": Some(factor).filter(|factor| *factor != 0.0),
        "grace_ms": wait,
    });
    let file = listen.make_named("", [must_stop], named).await?;
    let Some(file) = file else {
        return Ok(());
    };
    if !file.is_true().await? {
        return Ok(());
    }
    let done = async {
        // Another turn got the microphone in the meantime, and the words belong to nobody.
        if !tripped.says("is_set", ()).await? {
            return Ok(());
        }
        let result = write_down.part_of("", [&file]).await?;
        if result.says("get", ["success"]).await? {
            let words: Option<String> = result.call("get", ["transcript"]).await?;
            let words = words.unwrap_or_default();
            let words = strip(&words);
            if !words.is_empty() {
                server
                    .tell("_deliver_fd_transcript", (words, owner))
                    .await?;
            }
        }
        Ok(())
    };
    let done = done.await;
    let removed = server.name("os.unlink").call::<()>("", [&file]).await;
    if let Err(error) = removed
        && !is_a(&server.0, &error, &["builtins:OSError"]).await?
    {
        return Err(error);
    }
    done
}

/// A person spoke. The loudspeaker stops first, and then the turn, if the agent still works on it.
async fn stop_agent(server: &Server<'_>, owner: &Live<'_>, phase: &str) -> Step<()> {
    let any = &server.0;
    let mark = imported(any, "speech.synthesis.streaming:mark_speech_interrupted").await?;
    let player = imported(any, "speech.voice.mode:stop_playback").await?;
    mark.call::<()>("", ()).await?;
    let is_playback = phase == "playback";
    let line = if is_playback {
        "TTS CUT: full-duplex listener tripped during playback"
    } else {
        "full-duplex listener tripped during generation — interrupting running turn(s)"
    };
    server.log("debug", [line]).await?;
    server
        .tell_named("_tts_stream_stop", (), json!({"user_barge": true}))
        .await?;
    let stop = async {
        for (stop, _) in replies(server).await? {
            stop.call::<()>("set", ()).await?;
        }
        Ok(())
    };
    server.name(LISTENER_LOCK).hold("", stop).await?;
    player.call::<()>("", ()).await?;
    if !is_playback
        && let Some(chat) = owner.make("__getitem__", ["session"]).await?
        && chat.says("get", ["running"]).await?
        && let Some(agent) = chat.make("get", ["agent"]).await?
        && any
            .function("builtins:hasattr", (&agent, "interrupt"))
            .await?
    {
        quiet(agent.call::<Value>("interrupt", ()).await)?;
    }
    server.tell("_fd_emit", (owner, "voice.interrupted")).await
}

/// Gives the words of the person to the chat. Words such as "stop" also end the voice mode of the chat.
async fn deliver(server: &Server<'_>, owner: &Live<'_>, text: &str) -> Step<()> {
    let ask = async {
        let is_stop = "speech.voice_mode_transcript:is_voice_stop_phrase";
        imported(&server.0, is_stop).await?.says("", [text]).await
    };
    let is_stop = quiet(ask.await)?.unwrap_or_default();
    if is_stop {
        let mut chat: Value = owner.call("__getitem__", ["sid"]).await?;
        if !is_true(&chat) {
            let last = server.text("_voice_event_sid");
            chat = server.name(VOICE_LOCK).hold("", last).await?.into();
        }
        let named = json!({"stop_loop": true, "stop_tts": false});
        server
            .tell_named("_end_session_voice_chat", [chat], named)
            .await?;
    }
    let words = if is_stop {
        json!({"stop_phrase": true, "text": text})
    } else {
        json!({"text": text})
    };
    server
        .tell("_fd_emit", (owner, "voice.transcript", words))
        .await
}
