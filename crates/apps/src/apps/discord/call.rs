//! The bot joins a voice channel, listens there, and leaves it when nobody speaks for a long time.

use serde::{Serialize, de::IgnoredAny};
use serde_json::{Value, json};

use super::{
    HERE, say,
    tasks::{is_on, log, start, start_method},
};
use crate::{
    commands::{
        function,
        loose::Float,
        step::{Step, except},
    },
    python::{is_true, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Bytes, Truth},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.join_voice_channel",
        |call| async {
            let me = Live::argument(call, "self");
            let is_there = me.other(&format!("{HERE}DISCORD_AVAILABLE"));
            if !is_on(&me, "_client").await? || !is_there.is_true().await? {
                return Ok(false);
            }
            let server: Value = me.given("channel").field("guild.id").await?;
            let work = join(&me, &server);
            lock(&me, &server).await?.hold("", work).await?;
            Step::Ok(true)
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.leave_voice_channel",
        |call, guild_id: Value| async {
            let me = Live::argument(call, "self");
            let work = leave(&me, &guild_id);
            lock(&me, &guild_id).await?.hold("", work).await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.get_user_voice_channel",
        |call, guild_id: Value, user_id: Value| async {
            let me = Live::argument(call, "self");
            if !is_on(&me, "_client").await? {
                return Ok(None);
            }
            let Some(server) = me.make("_client.get_guild", [&guild_id]).await? else {
                return Ok(None);
            };
            let user: Value = me.function("builtins:int", [&user_id]).await?;
            let Some(member) = server.make("get_member", [user]).await? else {
                return Ok(None);
            };
            match member.child("voice").await? {
                Some(voice) => voice.child("channel").await,
                None => Step::Ok(None),
            }
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._cancel_voice_timeout",
        |call| {
            let me = Live::argument(&call, "self");
            cancel(&me, "_voice_timeout_tasks", &me.given("guild_id")).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._reset_voice_timeout",
        |call| {
            let me = Live::argument(&call, "self");
            let server: Value = call.get("guild_id")?;
            async {
                me.call::<IgnoredAny>("_cancel_voice_timeout", [&server])
                    .await?;
                let limit: i64 = me.call("_voice_timeout_limit", ()).await?;
                if limit <= 0 {
                    tracing::debug!("Voice inactivity timeout disabled (guild={server})");
                    return Ok(());
                }
                let work = me.later("_voice_timeout_handler", (&server, limit)).await?;
                let task = start(&me, work).await?;
                Step::Ok(me.put("_voice_timeout_tasks", &server, task).await?)
            }
            .await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._voice_timeout_handler",
        |call, guild_id: Value, timeout: Option<Value>| async {
            let me = Live::argument(call, "self");
            time_is_over(&me, &guild_id, timeout).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.is_in_voice_channel",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let client = me
                    .make("_voice_clients.get", [me.given("guild_id")])
                    .await?;
                match client {
                    Some(client) => client.call::<Value>("is_connected", ()).await,
                    None => Step::Ok(false.into()),
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.discard_pending_voice_input",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let server = [me.given("guild_id")];
                if let Some(receiver) = me.make("_voice_receivers.get", server).await? {
                    receiver.call::<IgnoredAny>("discard_pending", ()).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._voice_listen_loop",
        |call, guild_id: Value| async {
            let me = Live::argument(call, "self");
            let listened = match me.make("_voice_receivers.get", [&guild_id]).await? {
                Some(receiver) => listen(&me, &guild_id, &receiver).await,
                None => Ok(()),
            };
            match listened {
                Err(error) if error.class_name() == "CancelledError" => Step::Ok(()),
                listened => match except(listened)? {
                    Ok(()) => Ok(()),
                    Err(error) => {
                        let text = format!("Voice listen loop error: {}", error.text());
                        log(&me, "error", &text, &error).await
                    }
                },
            }
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._process_voice_input",
        |call| async { understand(&Live::argument(call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.voice_realtime_session",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                match me.child("_voice_live_calls").await? {
                    Some(calls) => calls.make("session", [me.given("guild_id")]).await,
                    None => Step::Ok(None),
                }
            }
            .await
        }
    ),
];

/// `task = self.tasks.pop(server, None)`, and the end of the task.
async fn cancel(me: &Live<'_>, tasks: &str, server: impl Serialize) -> Step<()> {
    let task = me
        .later(&format!("{tasks}.pop"), (server, None::<()>))
        .await?;
    if let Some(task) = task {
        task.call::<IgnoredAny>("cancel", ()).await?;
    }
    Ok(())
}

/// Only one join or goodbye at a time for a server.
async fn lock<'a>(me: &Live<'a>, server: &Value) -> Step<Live<'a>> {
    let new = me.made_by(&format!("{HERE}asyncio.Lock"), ()).await?;
    me.part_of("_voice_locks.setdefault", (server, new)).await
}

async fn forget(me: &Live<'_>, server: &Value, fields: &[&str]) -> Step<()> {
    for field in fields {
        me.call::<IgnoredAny>(&format!("{field}.pop"), (server, None::<()>))
            .await?;
    }
    Ok(())
}

async fn join(me: &Live<'_>, server: &Value) -> Step<()> {
    let channel = me.given("channel");
    let (text_channel, source) = (me.given("text_channel_id"), me.given("source"));
    let known = me.make("_voice_clients.get", [server]).await?;
    if let Some(known) = known
        && known.call::<bool>("is_connected", ()).await?
    {
        if known.field::<Value>("channel.id").await? != channel.field::<Value>("id").await? {
            known.call::<IgnoredAny>("move_to", [&channel]).await?;
        }
        me.call::<IgnoredAny>("_reset_voice_timeout", [server])
            .await?;
        let args = (server, text_channel, source);
        return me
            .call::<IgnoredAny>("_bind_voice_text_channel", args)
            .await
            .map(drop);
    }
    let client = channel.part_of("connect", ()).await?;
    me.put("_voice_clients", server, &client).await?;
    me.call::<IgnoredAny>("_reset_voice_timeout", [server])
        .await?;
    me.call::<IgnoredAny>("_bind_voice_text_channel", (server, text_channel, source))
        .await?;
    let receiver = me
        .other(&format!("{HERE}VoiceReceiver"))
        .part_of_named(
            "",
            [&client],
            json!({"allowed_user_ids": me.given("self._allowed_user_ids")}),
        )
        .await?;
    if let Err(error) = except(receiver.call::<IgnoredAny>("start", ()).await)? {
        tracing::warn!(
            "Voice receiver failed to start (guild={server}): {}",
            error.text()
        );
        receiver.call::<IgnoredAny>("stop", ()).await?;
        forget(me, server, &["_voice_clients"]).await?;
        me.call::<IgnoredAny>("_cancel_voice_timeout", [server])
            .await?;
        forget(me, server, &["_voice_text_channels", "_voice_sources"]).await?;
        client
            .call_named::<IgnoredAny>("disconnect", (), json!({"force": true}))
            .await?;
        return Err(error);
    }
    me.put("_voice_receivers", server, &receiver).await?;
    let listening = start_method(me, "_voice_listen_loop", [server]).await?;
    me.put("_voice_listen_tasks", server, listening).await?;
    // The live voice of Grok, if the owner switched it on.
    let calls = me.child("_voice_live_calls").await?;
    let live = match &calls {
        Some(calls) => {
            let load = calls.part("load_config").await?;
            me.made_by("asyncio:to_thread", [load]).await?
        }
        None => None,
    };
    let effects: Option<Value> = me.known_field("_voice_fx_cfg").await?;
    let is_enabled = effects.is_some_and(|effects| is_true(&effects["enabled"]));
    if is_enabled || live.is_some() {
        let installed = me
            .call::<IgnoredAny>("_install_voice_mixer", (server, &client))
            .await;
        if let Err(error) = except(installed)? {
            tracing::warn!("Voice mixer failed to start: {}", error.text());
        }
    }
    if let (Some(calls), Some(live)) = (calls, live)
        && me.make("_voice_receivers.get", [server]).await?.is_some()
    {
        if me.make("_voice_mixers.get", [server]).await?.is_none() {
            tracing::warn!(
                "Grok Voice needs the voice mixer, which is not installed (guild={server}); using the classic voice \
                 pipeline instead"
            );
        } else {
            calls.call::<IgnoredAny>("start", (server, live)).await?;
        }
    }
    Ok(())
}

async fn leave(me: &Live<'_>, server: &Value) -> Step<()> {
    if let Some(calls) = me.child("_voice_live_calls").await?
        && calls.call::<Truth>("has_session", [server]).await?.0
    {
        let stop = calls.part("stop").await?;
        me.function::<IgnoredAny>("asyncio:to_thread", (stop, server))
            .await?;
    }
    let receiver = me
        .make("_voice_receivers.pop", (server, None::<()>))
        .await?;
    let last_words = match receiver {
        Some(receiver) => {
            let last_words = receiver.make("flush_pending", ()).await?;
            receiver.call::<IgnoredAny>("stop", ()).await?;
            last_words
        }
        None => None,
    };
    cancel(me, "_voice_listen_tasks", server).await?;
    let place: Value = me.call("_voice_text_channels.get", [server]).await?;
    if let Some(last_words) = last_words {
        for index in 0..last_words.length().await? {
            if let Some(speech) = last_words.item(index).await? {
                take_speech(me, server, &speech, &place, false).await?;
            }
        }
    }
    if me.child("_voice_mixers").await?.is_some() {
        forget(me, server, &["_voice_mixers"]).await?;
    }
    let client = me.make("_voice_clients.pop", (server, None::<()>)).await?;
    if let Some(client) = client
        && client.call::<bool>("is_connected", ()).await?
    {
        let quiet = async {
            if client.call::<bool>("is_playing", ()).await? {
                client.call::<IgnoredAny>("stop", ()).await?;
            }
            Step::Ok(())
        };
        except(quiet.await)?.unwrap_or_default();
        client.call::<IgnoredAny>("disconnect", ()).await?;
    }
    cancel(me, "_voice_timeout_tasks", server).await?;
    forget(me, server, &["_voice_text_channels", "_voice_sources"]).await
}

/// Gives what somebody said to the agent, if the bot may hear this person.
async fn take_speech(
    me: &Live<'_>,
    server: &Value,
    speech: &Live<'_>,
    place: &Value,
    is_in_call: bool,
) -> Step<()> {
    let speaker: Value = speech.value(0).await?;
    let guild = match me.child("_client").await? {
        Some(client) => client.make("get_guild", [server]).await?,
        None => None,
    };
    let is_allowed: Truth = me
        .call_named(
            "_is_allowed_user",
            [me.function::<String>("builtins:str", [&speaker]).await?],
            json!({"guild": guild, "is_dm": false}),
        )
        .await?;
    if !is_allowed.0 {
        return Ok(());
    }
    if is_in_call {
        me.call::<IgnoredAny>("_reset_voice_timeout", [server])
            .await?;
    }
    let sound = speech.item(1).await?;
    me.call::<IgnoredAny>("_process_voice_input", (server, speaker, sound, place))
        .await
        .map(drop)
}

async fn time_is_over(me: &Live<'_>, server: &Value, limit: Option<Value>) -> Step<()> {
    let limit: i64 = match limit {
        Some(limit) => me.function("builtins:int", [limit]).await?,
        None => me.call("_voice_timeout_limit", ()).await?,
    };
    if limit <= 0 {
        return Ok(());
    }
    let sleep = me.other(&format!("{HERE}asyncio.sleep"));
    match sleep.call::<IgnoredAny>("", [limit]).await {
        Err(error) if error.class_name() == "CancelledError" => return Ok(()),
        slept => drop(slept?),
    }
    let place: Value = me.call("_voice_text_channels.get", [server]).await?;
    let place_text: String = me.function("builtins:str", [&place]).await?;
    if !place.is_null()
        && let Some(mode) = me.child("_voice_mode_getter").await?
    {
        let mode = except(mode.call::<Value>("", [&place_text]).await)?;
        if mode.is_ok_and(|mode| mode == "off") {
            return Ok(());
        }
    }
    me.call::<IgnoredAny>("leave_voice_channel", [server])
        .await?;
    if !is_true(&place) {
        return Ok(());
    }
    if let Some(tell) = me.child("_on_voice_disconnect").await? {
        let told = except(tell.call::<IgnoredAny>("", [&place_text]).await)?;
        if let Err(error) = told {
            tracing::debug!(
                "Cannot tell that the bot left a voice channel: {}",
                error.text()
            );
        }
    }
    let Some(client) = me.child("_client").await? else {
        return Ok(());
    };
    if let Some(channel) = client.make("get_channel", [&place]).await? {
        let said = async {
            let text = say(me, "platform.discord.voice.left_inactivity", json!({})).await?;
            channel.call::<IgnoredAny>("send", [text]).await
        };
        if let Err(error) = except(said.await)? {
            tracing::debug!(
                "Cannot say that the bot left a voice channel: {}",
                error.text()
            );
        }
    }
    Ok(())
}

async fn listen(me: &Live<'_>, server: &Value, receiver: &Live<'_>) -> Step<()> {
    let clock = me.other(&format!("{HERE}time.monotonic"));
    let sleep = me.other(&format!("{HERE}asyncio.sleep"));
    let Float(mut last_sign) = clock.call("", ()).await?;
    while is_on(receiver, "_running").await? {
        let mut live = me.child("_voice_live_calls").await?;
        if let Some(calls) = &live {
            let has_session: Truth = calls.call("has_session", [server]).await?;
            if !has_session.0 {
                live = None;
            } else if calls.make("session", [server]).await?.is_none() {
                let stop = calls.part("stop").await?;
                me.function::<IgnoredAny>("asyncio:to_thread", (stop, server))
                    .await?;
                live = None;
            }
        }
        let pause = if live.is_some() { 0.05 } else { 0.2 };
        sleep.call::<IgnoredAny>("", [pause]).await?;
        let Float(now) = clock.call("", ()).await?;
        let Float(interval) = me.field("_KEEPALIVE_INTERVAL").await?;
        if now - last_sign >= interval {
            last_sign = now;
            except(sign_of_life(me, server).await)?.unwrap_or_default();
        }
        if live.is_some() {
            let transport = me.part("voice_call_transport").await?;
            transport
                .call::<IgnoredAny>("feed", (server, receiver))
                .await?;
            continue;
        }
        let done = receiver.part_of("check_silence", ()).await?;
        let place: Value = me.call("_voice_text_channels.get", [server]).await?;
        for index in 0..done.length().await? {
            if let Some(speech) = done.item(index).await? {
                take_speech(me, server, &speech, &place, true).await?;
            }
        }
    }
    Ok(())
}

/// A silent packet, so that the way to the voice server stays open.
async fn sign_of_life(me: &Live<'_>, server: &Value) -> Step<()> {
    if let Some(client) = me.make("_voice_clients.get", [server]).await?
        && client.call::<bool>("is_connected", ()).await?
    {
        let silence = Bytes(vec![0xf8, 0xff, 0xfe]);
        client
            .call::<IgnoredAny>("_connection.send_packet", [silence])
            .await?;
    }
    Ok(())
}

async fn understand(me: &Live<'_>) -> Step<()> {
    let named = json!({"suffix": ".wav", "prefix": "vc_listen_", "delete": false});
    let file = me
        .other(&format!("{HERE}tempfile.NamedTemporaryFile"))
        .part_of_named("", (), named)
        .await?;
    let path: Value = file.field("name").await?;
    file.call::<IgnoredAny>("close", ()).await?;
    let done = match except(make_text(me, &path).await) {
        Ok(Err(error)) => tell_failure(me, &error).await,
        done => done.and_then(|done| done),
    };
    let gone = me
        .function::<IgnoredAny>(&format!("{HERE}os.unlink"), [&path])
        .await;
    if let Err(error) = gone {
        tracing::debug!("Cannot delete the sound of a voice input: {}", error.text());
    }
    done
}

async fn make_text(me: &Live<'_>, path: &Value) -> Step<()> {
    let (server, speaker) = (me.given("guild_id"), me.given("user_id"));
    let make = me.other(&format!("{HERE}VoiceReceiver.pcm_to_wav"));
    let to_thread = me.other(&format!("{HERE}asyncio.to_thread"));
    to_thread
        .call::<IgnoredAny>("", (make, me.given("pcm_data"), path))
        .await?;
    let read = me.other("speech.transcription.transcriber:transcribe_audio");
    let result: Value = to_thread.call("", (read, path)).await?;
    if !is_true(&result["success"]) {
        return Ok(());
    }
    let text = strip(result["transcript"].as_str().unwrap_or_default()).to_owned();
    let is_nothing = "speech.voice_mode_transcript:is_whisper_hallucination";
    if text.is_empty() || me.function::<Truth>(is_nothing, [&text]).await?.0 {
        return Ok(());
    }
    let speaker_id: Value = speaker.field("").await?;
    tracing::info!(
        "Voice input from user {speaker_id} ({} chars)",
        text.chars().count()
    );
    let places = me.child("_voice_text_channels").await?;
    let place: Value = match places {
        Some(places) => places.call("get", [&server]).await?,
        None => Value::Null,
    };
    if place != me.given("captured_for").field::<Value>("").await? {
        tracing::info!(
            "Dropping voice input from user {speaker_id}: binding moved during transcription"
        );
        return Ok(());
    }
    if let Some(tell) = me.child("_voice_input_callback").await? {
        let named = json!({"guild_id": server, "user_id": speaker, "transcript": text});
        tell.call_named::<IgnoredAny>("", (), named).await?;
    }
    Ok(())
}

async fn tell_failure(me: &Live<'_>, error: &HermesError) -> Step<()> {
    let args = (error, "stderr", None::<()>);
    let said = match me.made_by("builtins:getattr", args).await? {
        Some(said) if said.is_true().await? => {
            if said.is_one_of(&["builtins:bytes"]).await? {
                let Bytes(said) = said.field("").await?;
                String::from_utf8_lossy(&said).into_owned()
            } else {
                said.field("").await?
            }
        }
        _ => String::new(),
    };
    let mut text = format!("Voice input processing failed: {}", error.text());
    if !said.is_empty() {
        text = format!("{text} (ffmpeg: {})", strip(&said));
    }
    log(me, "warning", &text, error).await
}
