//! The wake word, such as "Hey Hermes". One client has the detector at a time. When it hears the word, the client opens
//! a chat and starts its own recording, so the detector gives the microphone away for that time.

use serde_json::{Map, Value, json};

use super::{Server, WAKE_LOCK, dictionary_with, imported, talk::read, words_of};
use crate::{
    commands::{
        server::Request,
        step::{Step, except, new},
    },
    python::strip,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Bytes, Object, PlainRef, Tuple, is_true},
    },
    turn::tools::quiet,
};

const HEARD: &str = "tui_gateway.methods_voice:_wake_detect_handler.<locals>._on_detect";
const TRY_AGAIN: &str = "tui_gateway.methods_voice:_wake_resume_if_owner.<locals>._retry";
const LISTENER: &str = "speech.wake_word.listener";
/// Two seconds of sound.
const MOST_BYTES: usize = 64_000;

pub(super) const RULES: &[Rule] = &[
    inner!(
        "tui_gateway.methods_voice:_resume_voice_wake",
        |call| async {
            let server = Server::of(call);
            let take = async {
                let owner = server.state("_voice_wake_owner").await?;
                server.set(json!({"_voice_wake_owner": null})).await?;
                Ok(owner)
            };
            match server.name(super::VOICE_LOCK).hold("", take).await? {
                Some(owner) => server
                    .name("_wake_resume_if_owner")
                    .make("", [owner])
                    .await
                    .map(drop),
                None => Ok(()),
            }
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_wake_owner_snapshot",
        |call| async {
            let server = Server::of(call);
            let look = async {
                let owner = server.state("_wake_owner_transport").await?;
                Ok(Tuple {
                    items: (owner, server.text("_wake_owner_surface").await?),
                })
            };
            server.name(WAKE_LOCK).hold("", look).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_release_wake_for_transport",
        |call| async {
            let server = Server::of(call);
            let client = Live::optional(call, "transport");
            if !take_from(&server, client.as_ref()).await? {
                return Ok(false);
            }
            let stop = async {
                let stop = engine(&server, "stop_listening").await?;
                stop.call_named::<Value>("", (), json!({"owner": client}))
                    .await
            };
            if let Err(error) = except(stop.await)? {
                server
                    .log("debug", ("wake stop failed: %s", error.text()))
                    .await?;
            }
            Ok(true)
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_release_gateway_wake_owner",
        |call| async {
            let server = Server::of(call);
            match owner(&server).await?.0 {
                Some(owner) => {
                    server
                        .name("_release_wake_for_transport")
                        .says("", [owner])
                        .await
                }
                None => Ok(false),
            }
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_wake_resume_if_owner",
        |call, retry_seconds: Value, retry_interval: Value| async {
            let server = Server::of(call);
            let owner = Live::optional(call, "owner");
            let resume = engine(&server, "resume_listening").await?;
            let error = match except(resume.make_named("", (), json!({"owner": owner})).await)? {
                Ok(is_on) => return Ok(is_on.map_or(Value::Null, |is_on| json!(is_on))),
                Err(error) => error,
            };
            server
                .log(
                    "debug",
                    ("wake resume failed (will retry): %s", error.text()),
                )
                .await?;
            let start = async {
                let is_active = server.is_on("_wake_resume_retry_active").await?;
                server
                    .set(json!({"_wake_resume_retry_active": true}))
                    .await?;
                Ok(!is_active)
            };
            if server
                .name("_wake_resume_retry_lock")
                .hold("", start)
                .await?
            {
                let known = json!({
                    "owner": owner, "resume": resume, "seconds": retry_seconds, "interval": retry_interval,
                });
                let work = server.0.callback(TRY_AGAIN, known, &[]).await?;
                let named = json!({"target": work, "daemon": true, "name": "wake-resume-retry"});
                let thread = server
                    .name("threading.Thread")
                    .part_of_named("", (), named)
                    .await?;
                thread.call::<()>("start", ()).await?;
            }
            Ok(false.into())
        }
    ),
    inner!(TRY_AGAIN, |call, seconds: f64, interval: f64| async {
        let server = Server::of(call);
        let named = json!({"owner": Live::optional(call, "owner")});
        let resume = Live::argument(call, "resume");
        let done = resume_later(&server, &resume, &named, seconds, interval).await;
        let end = server.set(json!({"_wake_resume_retry_active": false}));
        server.name("_wake_resume_retry_lock").hold("", end).await?;
        done
    }),
    inner!(
        "tui_gateway.methods_voice:_persist_wake_enabled",
        |call, enabled: bool| async {
            let server = Server::of(call);
            let Err(error) = except(save(&server, enabled).await)? else {
                return Ok(String::new());
            };
            let is_on = if enabled { "True" } else { "False" };
            let line = (
                "wake: failed to persist wake_word.enabled=%s: %s",
                is_on,
                error.text(),
            );
            server.log("warning", line).await?;
            Ok(words_of(&error))
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_saved_wake_enabled",
        |call| async {
            let server = Server::of(call);
            let read = imported(&server.0, "hermes_cli.config:read_user_config_raw").await?;
            let all = read.make("", [settings_file(&server).await?]).await?;
            let section = match all {
                Some(all) if all.is_true().await? => all.make("get", ["wake_word"]).await?,
                _ => None,
            };
            match section {
                Some(section) if section.is_one_of(&["builtins:dict"]).await? => {
                    section.make("get", ["enabled"]).await
                }
                _ => Ok(None),
            }
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_saved_wake_token",
        |call| async {
            let named = json!({"default": Object::name("builtins:str")});
            let value = [Live::optional(call, "value")];
            Live::name(call, "json:dumps")
                .call_named::<String>("", value, named)
                .await
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_settle_enabling_gesture",
        |call| async {
            let server = Server::of(call);
            let (client, saved) = (
                Live::optional(call, "transport"),
                Live::optional(call, "saved"),
            );
            settle(&server, client.as_ref(), saved.as_ref()).await
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_owner_result",
        |call, rid: Value, field: String, ok: Value, extra: Map<String, Value>| async {
            let reason = if is_true(&ok) {
                Value::Null
            } else {
                "not_owner".into()
            };
            let mut result = Map::new();
            result.insert(field, ok);
            result.insert("reason".into(), reason);
            result.extend(extra);
            Server::of(call)
                .name("_ok")
                .call::<Value>("", (PlainRef(&rid), result))
                .await
        }
    ),
    inner!("tui_gateway.methods_voice:_frame_fields", |call| async {
        frame_fields(&Live::argument(call, "frame")).await
    }),
    inner!(
        "tui_gateway.methods_voice:_wake_probe",
        |call, surface: String| async {
            let server = Server::of(call);
            let settings = Live::argument(call, "cfg");
            let is_client = ["gui", "desktop"].contains(&surface.as_str())
                || Live::argument(call, "params")
                    .says("get", ["client_capture"])
                    .await?;
            let mode = engine(&server, "resolve_capture_mode").await?;
            let mode: Value = mode
                .call_named("", [&settings], json!({"prefer_client": is_client}))
                .await?;
            let check = engine(&server, "check_wake_word_requirements").await?;
            let found = check
                .make("", [dictionary_with(settings, &json!({"capture": mode}))])
                .await?;
            Ok(Tuple {
                items: (mode, found),
            })
        }
    ),
    inner!(
        "tui_gateway.methods_voice:_wake_detect_handler",
        |call, sid: String, phrase: Value, new_session: Value| async {
            let client = Live::optional(call, "transport");
            let known = json!({
                "transport": client, "sid": sid, "phrase": phrase, "new_session": new_session,
            });
            Server::of(call).0.callback(HEARD, known, &[]).await
        }
    ),
    inner!(HEARD, |call,
                   sid: String,
                   phrase: Value,
                   new_session: Value| async {
        let server = Server::of(call);
        let client = Live::optional(call, "transport");
        heard(&server, client, &sid, phrase, new_session).await
    }),
    flow!(
        "tui_gateway.methods_voice:_.gateway.capabilities",
        |call| async {
            let request = read(call)?;
            let server = Server::of(call);
            let one_chat = "hermes_cli.active_sessions:PER_SESSION_EXCLUSIVE_SUBMIT";
            let one_chat: Value = server.0.other(one_chat).field("").await?;
            let has_owner: Option<Value> =
                match server.name("_caller_transport").make("", ()).await? {
                    Some(client) => client.known_field("has_session_authority").await?,
                    None => None,
                };
            Ok(request.ok(json!({
                "per_session_exclusive_submit": is_true(&one_chat),
                "resumed_handshake": has_owner.is_some_and(|has| is_true(&has)),
            })))
        }
    ),
    flow!("tui_gateway.methods_voice:_.wake.start", |call| async {
        let request = read(call)?;
        super::start::start(&Server::of(call), &request, &Live::argument(call, "params")).await
    }),
    flow!("tui_gateway.methods_voice:_.wake.stop", |call| async {
        let request = read(call)?;
        let server = Server::of(call);
        let client = server.name("_caller_transport").make("", ()).await?;
        let stopped: Value = server
            .name("_release_wake_for_transport")
            .call("", [client])
            .await?;
        let mut is_saved = false;
        if request.is_set("persist") {
            let look = async {
                let settings = engine(&server, "load_wake_word_config").await?;
                settings
                    .part_of("", ())
                    .await?
                    .says("get", ["enabled"])
                    .await
            };
            let is_on = quiet(look.await)?.unwrap_or(true);
            is_saved = is_on
                && !server
                    .name("_persist_wake_enabled")
                    .says("", [false])
                    .await?;
        }
        let more = json!({"disabled_persisted": is_saved});
        of_owner(&server, &request, "stopped", stopped, more).await
    }),
    flow!("tui_gateway.methods_voice:_.wake.pause", |call| async {
        let request = read(call)?;
        let server = Server::of(call);
        let pause = async {
            let pause = engine(&server, "pause_listening").await?;
            let client = server.name("_caller_transport").make("", ()).await?;
            let paused: Value = pause.call_named("", (), json!({"owner": client})).await?;
            server
                .log("info", ("wake.pause: detector paused=%s", &paused))
                .await?;
            Ok(paused)
        };
        let paused = match except(pause.await)? {
            Ok(paused) => paused,
            Err(error) => {
                server
                    .log("debug", ("wake.pause failed: %s", error.text()))
                    .await?;
                false.into()
            }
        };
        of_owner(&server, &request, "paused", paused, json!({})).await
    }),
    flow!("tui_gateway.methods_voice:_.wake.resume", |call| async {
        let request = read(call)?;
        let server = Server::of(call);
        let client = server.name("_caller_transport").make("", ()).await?;
        let resumed: Value = server
            .name("_wake_resume_if_owner")
            .call("", [client])
            .await?;
        server
            .log("info", ("wake.resume: detector resumed=%s", &resumed))
            .await?;
        of_owner(&server, &request, "resumed", resumed, json!({})).await
    }),
    flow!("tui_gateway.methods_voice:_.wake.status", |call| async {
        let request = read(call)?;
        let server = Server::of(call);
        let params = Live::argument(call, "params");
        match except(super::start::status(&server, &request, &params).await)? {
            Ok(state) => Ok(request.ok(state)),
            Err(error) => Ok(request.no(5026, error.text())),
        }
    }),
    flow!("tui_gateway.methods_voice:_.wake.feed", |call| async {
        let request = read(call)?;
        feed(&Server::of(call), &request).await
    }),
];

/// A function of the engine that listens for the word.
pub(super) async fn engine<'a>(server: &Server<'a>, name: &str) -> Step<Live<'a>> {
    imported(&server.0, &format!("{LISTENER}:{name}")).await
}

/// The client that has the detector, and the kind of the client.
pub(super) async fn owner<'a>(server: &Server<'a>) -> Step<(Option<Live<'a>>, Value)> {
    let row = server.name("_wake_owner_snapshot").part_of("", ()).await?;
    Ok((row.item(0).await?, row.value(1).await?))
}

async fn of_owner(
    server: &Server<'_>,
    request: &Request<'_>,
    field: &str,
    is_ok: Value,
    more: Value,
) -> Step<Value> {
    let answer = server.name("_owner_result");
    answer
        .call_named("", (PlainRef(&request.id), field, is_ok), more)
        .await
}

/// Takes the detector from a client, if it is the owner.
async fn take_from(server: &Server<'_>, client: Option<&Live<'_>>) -> Step<bool> {
    let take = async {
        let owner = server.state("_wake_owner_transport").await?;
        let is_owner = match (&owner, client) {
            (Some(owner), Some(client)) => owner.same(client).await?,
            (owner, client) => owner.is_none() && client.is_none(),
        };
        if is_owner {
            let nobody = json!({"_wake_owner_transport": null, "_wake_owner_surface": ""});
            server.set(nobody).await?;
        }
        Ok(is_owner)
    };
    server.name(WAKE_LOCK).hold("", take).await
}

/// A browser needs some time to give the microphone back, so the detector tries again for a while. An answer of
/// `False` means that another client has the detector, and then nobody tries again.
async fn resume_later(
    server: &Server<'_>,
    resume: &Live<'_>,
    owner: &Value,
    seconds: f64,
    interval: f64,
) -> Step<()> {
    let clock = server.name("time.monotonic");
    let end = clock.call::<f64>("", ()).await? + seconds;
    while clock.call::<f64>("", ()).await? < end {
        server.tell("time.sleep", [interval]).await?;
        let resumed: Step<Value> = resume.call_named("", (), owner.clone()).await;
        if let Some(is_on) = quiet(resumed)? {
            if is_true(&is_on) {
                server
                    .log("info", ["wake: detector resumed after retry"])
                    .await?;
            }
            return Ok(());
        }
    }
    let line = "wake: could not resume detector after voice turn (microphone still busy?) — toggle the wake word \
                to re-arm";
    server.log("warning", [line]).await
}

async fn settings_file<'a>(server: &Server<'a>) -> Step<Live<'a>> {
    let home = imported(&server.0, "hermes_constants:get_hermes_home").await?;
    home.part_of("", ())
        .await?
        .part_of("__truediv__", ["config.yaml"])
        .await
}

async fn save(server: &Server<'_>, is_on: bool) -> Step<()> {
    let backend = async |name: &str| {
        let name = format!("hermes_cli.config_backend:{name}");
        imported(&server.0, &name).await
    };
    let (finish, write) = (
        backend("finish_interactive_config_save").await?,
        backend("write_config_key").await?,
    );
    let path = settings_file(server).await?;
    let make = imported(&server.0, "hermes_constants:mkdir_under_hermes_home").await?;
    make.call::<()>("", [path.part("parent").await?]).await?;
    write
        .call::<()>("", (&path, "wake_word.enabled", is_on))
        .await?;
    finish.call::<()>("", [path]).await
}

/// Writes that the detector is on, but only if the file still says what it said before the client asked. Another
/// client can have switched it since then, and the last choice counts. `None` means that it is off now.
async fn settle(
    server: &Server<'_>,
    client: Option<&Live<'_>>,
    saved: Option<&Live<'_>>,
) -> Step<Option<Value>> {
    let is_on = imported(&server.0, "speech.wake_word.phrases:wake_on").await?;
    let token: Value = server.name("_saved_wake_token").call("", [saved]).await?;
    let unsaved = |error: String| json!({"enabled_persisted": false, "persist_if": token, "persist_error": error});
    let now = match except(server.name("_saved_wake_enabled").make("", ()).await)? {
        Ok(now) => now,
        Err(error) => return Ok(Some(unsaved(words_of(&error)))),
    };
    let is_other: Value = server.0.function("operator:ne", (&now, saved)).await?;
    if is_true(&is_other) {
        if is_on.says("", [&now]).await? {
            return Ok(Some(json!({"enabled_persisted": false})));
        }
        server
            .name("_release_wake_for_transport")
            .call::<Value>("", [client])
            .await?;
        return Ok(None);
    }
    let error: String = server
        .name("_persist_wake_enabled")
        .call("", [true])
        .await?;
    Ok(Some(if error.is_empty() {
        json!({"enabled_persisted": true})
    } else {
        unsaved(error)
    }))
}

pub(super) async fn frame_fields(frame: &Live<'_>) -> Step<Map<String, Value>> {
    let mut fields = Map::new();
    for (name, usual) in [("sample_rate", 16_000), ("frame_length", 1_280)] {
        fields.insert(name.to_owned(), frame.call("get", (name, usual)).await?);
    }
    Ok(fields)
}

/// The engine heard the word. Its client gets the microphone, and an event.
async fn heard(
    server: &Server<'_>,
    client: Option<Live<'_>>,
    chat: &str,
    phrase: Value,
    is_new: Value,
) -> Step<()> {
    let named = json!({"owner": client});
    let last = engine(server, "get_last_match").await?;
    let owns = engine(server, "owns_listener").await?;
    let paused: Value = engine(server, "pause_listening")
        .await?
        .call_named("", (), named)
        .await?;
    if !is_true(&paused) || !owns.says("", [&client]).await? {
        return Ok(());
    }
    if server
        .name("_transport_is_dead")
        .says("", [&client])
        .await?
    {
        return server
            .name("_release_wake_for_transport")
            .call::<Value>("", [client])
            .await
            .map(drop);
    }
    // An engine with more than one phrase says which one it heard, and for which profile.
    let found: Option<Tuple<(Value, Value)>> = last.call("", ()).await?;
    let (heard, profile) = found.map_or_else(|| (phrase.clone(), "".into()), |found| found.items);
    let class = new("builtins:type", [&client], json!({}));
    let class: String = server
        .0
        .function("builtins:getattr", (class, "__name__"))
        .await?;
    let line = "wake.detected: emitting to sid=%r (transport=%s, profile=%r)";
    server.log("info", (line, chat, class, &profile)).await?;
    let bound = server.name("bind_transport").part_of("", [client]).await?;
    let event = json!({
        "phrase": if is_true(&heard) { heard } else { phrase },
        "profile": if is_true(&profile) { profile } else { Value::Null },
        "start_new_session": is_new,
    });
    let sent = server.tell("_emit", ("wake.detected", chat, event)).await;
    server.tell("reset_transport", [bound]).await?;
    sent
}

/// Sound that a client recorded, for the detector on this computer.
async fn feed(server: &Server<'_>, request: &Request<'_>) -> Step<Value> {
    let sound = ["pcm", "pcm_b64"].map(|name| request.get(name));
    let sound = sound.into_iter().find(|sound| is_true(sound));
    let Some(sound) = sound
        .and_then(Value::as_str)
        .filter(|sound| !strip(sound).is_empty())
    else {
        return Ok(request.no(4001, "wake.feed requires base64 pcm"));
    };
    let decode = server.0.other("base64:b64decode");
    let decoded = decode
        .call_named("", [sound], json!({"validate": false}))
        .await;
    let Bytes(sound) = match except(decoded)? {
        Ok(sound) => sound,
        Err(error) => return Ok(request.no(4001, format!("invalid base64 pcm: {}", error.text()))),
    };
    if sound.is_empty() {
        return Ok(request.ok(json!({"fed": false, "reason": "empty"})));
    }
    if sound.len() > MOST_BYTES {
        return Ok(request.no(4001, "pcm frame too large"));
    }
    let rate = request.get("sample_rate");
    if !rate.is_null() && !matches!(request.number("sample_rate", 0)?, 0 | 16_000) {
        return Ok(request.no(4001, "wake.feed only accepts 16 kHz PCM"));
    }
    let feed = async {
        let feed = engine(server, "feed_audio").await?;
        let client = server.name("_caller_transport").make("", ()).await?;
        let named = json!({"owner": client, "pcm_int16": Bytes(sound)});
        feed.call_named::<Value>("", (), named).await
    };
    match except(feed.await)? {
        Ok(is_fed) => {
            let is_fed = is_true(&is_fed).into();
            of_owner(server, request, "fed", is_fed, json!({})).await
        }
        Err(error) => {
            server
                .log("debug", ("wake.feed failed: %s", error.text()))
                .await?;
            Ok(request.no(5026, error.text()))
        }
    }
}
