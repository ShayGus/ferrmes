//! The bot speaks in a voice channel: a sound file, a short word while the agent works, and the mixer for both.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE, id,
    tasks::{inner, is_on},
};
use crate::{
    apps::things::result,
    commands::{
        function,
        loose::Float,
        step::{Step, except},
    },
    python::is_true,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner as inside},
        values::{Bytes, Truth},
    },
};

const PLAYED: &str =
    "plugins.platforms.discord.adapter:DiscordAdapter.play_in_voice_channel.<locals>._after";
const MIXED: &str =
    "plugins.platforms.discord.adapter:DiscordAdapter._install_voice_mixer.<locals>._after";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.play_tts",
        |call, chat_id: Value, audio_path: Value, kwargs: Value| async {
            let me = Live::argument(call, "self");
            let bound = me.part("_voice_text_channels").await?;
            let servers: Vec<Value> = me.function("builtins:list", [&bound]).await?;
            for server in servers {
                let channel: Value = bound.call("__getitem__", [&server]).await?;
                let is_there = id(Some(&channel)) == id(Some(&chat_id))
                    && me.call::<Truth>("is_in_voice_channel", [&server]).await?.0;
                if is_there {
                    let name: String = me.field("name").await?;
                    tracing::info!("[{name}] Playing TTS in voice channel (guild={server})");
                    let played: Value = me
                        .call("play_in_voice_channel", (server, audio_path))
                        .await?;
                    return Ok(result(json!({"success": played})));
                }
            }
            let mut named = json!({"chat_id": chat_id, "audio_path": audio_path});
            for (name, value) in kwargs.as_object().into_iter().flatten() {
                named[name] = value.clone();
            }
            me.call_named::<Value>("send_voice", (), named).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._get_ambient_pcm",
        |call| ambient(&Live::argument(&call, "self")).await
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._install_voice_mixer",
        |call, guild_id: Value| async { install(&Live::argument(call, "self"), &guild_id).await }
    ),
    inside!(MIXED, |call, error: Option<Value>, guild_id: Value| async {
        if let Some(error) = error.filter(is_true) {
            tracing::error!(
                "Voice mixer stream error (guild={guild_id}): {}",
                text_of(call, &error).await?
            );
        }
        Step::Ok(())
    }),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._lead_silence_bytes",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let time = lead(&me).await?;
                if time <= 0 {
                    return Ok(Bytes(Vec::new()));
                }
                let bytes: i64 = mixer_part(&me, "BYTES_PER_MS").await?.field("").await?;
                let count = usize::try_from(bytes * time).unwrap_or_default();
                Step::Ok(Bytes(vec![0; count]))
            }
            .await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._speak_on_mixer",
        |call, guild_id: Value| async {
            let me = Live::argument(call, "self");
            let receiver = pause(&me, &guild_id).await?;
            let spoken = speak(&me).await;
            resume(receiver).await?;
            spoken
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.play_ack_in_voice",
        |call, guild_id: Value, phrase: Option<Value>| async {
            say_that_it_works(&Live::argument(call, "self"), &guild_id, phrase).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.voice_mixer_active",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let Some(mixers) = me.child("_voice_mixers").await? else {
                    return Ok(false);
                };
                let mixer = mixers.make("get", [me.given("guild_id")]).await?;
                Step::Ok(mixer.is_some())
            }
            .await
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter.play_in_voice_channel",
        |call, guild_id: Value| async {
            let me = Live::argument(call, "self");
            let client = me.make("_voice_clients.get", [&guild_id]).await?;
            let Some(client) = client else {
                return Ok(false);
            };
            if !client.call::<Truth>("is_connected", ()).await?.0 {
                return Ok(false);
            }
            me.call::<IgnoredAny>("_cancel_voice_timeout", [&guild_id])
                .await?;
            let played = play(&me, &guild_id, &client).await;
            me.call::<IgnoredAny>("_reset_voice_timeout", [&guild_id])
                .await?;
            played?;
            Step::Ok(true)
        }
    ),
    inside!(PLAYED, |call, error: Option<Value>| async {
        if let Some(error) = error.filter(is_true) {
            tracing::error!("Voice playback error: {}", text_of(call, &error).await?);
        }
        let set = Live::argument(call, "done").part("set").await?;
        Live::argument(call, "loop")
            .call::<IgnoredAny>("call_soon_threadsafe", [set])
            .await
            .map(drop)
    }),
];

async fn text_of(call: &crate::rules::Call, value: &Value) -> Step<String> {
    Live::name(call, "builtins:str").call("", [value]).await
}

/// A name of the module with the mixer.
async fn mixer_part<'a>(me: &Live<'a>, name: &str) -> Step<Live<'a>> {
    let module = me.other(&format!("{HERE}_voice_mixer_module"));
    module.part_of("", ()).await?.part(name).await
}

/// How long the bot is silent before it speaks, in milliseconds.
async fn lead(me: &Live<'_>) -> Step<i64> {
    let effects: Option<Value> = me.known_field("_voice_fx_cfg").await?;
    let time = effects.map(|effects| effects["lead_silence_ms"].clone());
    let time = time.filter(is_true).unwrap_or_else(|| 0.into());
    let time = me.function::<i64>("builtins:int", [time]).await;
    Ok(except(time)?.unwrap_or_default())
}

async fn number_of(me: &Live<'_>, name: &str, usual: f64) -> Step<f64> {
    let value: Value = me.call("_voice_fx_cfg.get", (name, usual)).await?;
    let Float(value) = me.function("builtins:float", [value]).await?;
    Ok(value)
}

async fn ambient<'a>(me: &Live<'a>) -> Step<Option<Live<'a>>> {
    if let Some(known) = me.child("_ambient_pcm_cache").await? {
        return Ok(Some(known));
    }
    let effects: Value = me.field("_voice_fx_cfg").await?;
    if !is_true(&effects["ambient_enabled"]) {
        return Ok(None);
    }
    let decode = mixer_part(me, "decode_to_pcm").await?;
    let make = mixer_part(me, "synth_ambient_pcm").await?;
    let path = id(effects.get("ambient_path"));
    let path = crate::python::strip(&path);
    let is_file = me.other(&format!("{HERE}os.path.isfile"));
    let mut sound = None;
    if !path.is_empty() && is_file.call::<bool>("", [path]).await? {
        sound = decode.make("", [path]).await?;
        if !is_there(sound.as_ref()).await? {
            tracing::warn!("Ambient file {path} failed to decode; using synth bed");
        }
    }
    if !is_there(sound.as_ref()).await? {
        sound = make.make("", ()).await?;
    }
    me.set("_ambient_pcm_cache", &sound).await?;
    Ok(sound)
}

/// Whether there is a sound that is not empty.
async fn is_there(sound: Option<&Live<'_>>) -> Step<bool> {
    match sound {
        Some(sound) => sound.is_true().await,
        None => Ok(false),
    }
}

async fn install(me: &Live<'_>, server: &Value) -> Step<()> {
    let client = me.given("vc");
    let gains = json!({
        "ambient_gain": number_of(me, "ambient_gain", 0.18).await?,
        "duck_gain": number_of(me, "duck_gain", 0.06).await?,
        "speech_gain": number_of(me, "speech_gain", 1.0).await?,
    });
    let make = mixer_part(me, "VoiceMixer").await?;
    let mixer = make.part_of_named("", (), gains).await?;
    let mut sound = None;
    if is_true(&me.call("_voice_fx_cfg.get", ["enabled"]).await?) {
        let work = me.part("_get_ambient_pcm").await?;
        let to_thread = format!("{HERE}asyncio.to_thread");
        sound = me.made_by(&to_thread, [work]).await?;
    }
    let has_sound = is_there(sound.as_ref()).await?;
    if has_sound {
        mixer.call::<IgnoredAny>("set_ambient", [sound]).await?;
    }
    if client.call::<Truth>("is_playing", ()).await?.0 {
        client.call::<IgnoredAny>("stop", ()).await?;
    }
    let after = inner(me, MIXED, json!({"guild_id": server}), &["error"]).await?;
    client
        .call_named::<IgnoredAny>("play", [&mixer], json!({"after": after}))
        .await?;
    me.put("_voice_mixers", server, &mixer).await?;
    let has_sound = if has_sound { "True" } else { "False" };
    tracing::info!("Voice mixer installed (guild={server}, ambient={has_sound})");
    Ok(())
}

/// The bot does not listen while it speaks.
async fn pause<'a>(me: &Live<'a>, server: &Value) -> Step<Option<Live<'a>>> {
    let receiver = me.make("_voice_receivers.get", [server]).await?;
    if let Some(receiver) = &receiver {
        receiver.call::<IgnoredAny>("pause", ()).await?;
    }
    Ok(receiver)
}

async fn resume(receiver: Option<Live<'_>>) -> Step<()> {
    if let Some(receiver) = receiver {
        receiver.call::<IgnoredAny>("resume", ()).await?;
    }
    Ok(())
}

async fn speak(me: &Live<'_>) -> Step<()> {
    let (mixer, limit) = (me.given("mixer"), me.given("playback_timeout"));
    let Float(limit) = limit.field("").await?;
    let silence = me.part_of("_lead_silence_bytes", ()).await?;
    let sound = me
        .made_by("operator:add", (silence, me.given("pcm")))
        .await?;
    let gain = number_of(me, "speech_gain", 1.0).await?;
    mixer
        .call_named::<IgnoredAny>("play_speech", [sound], json!({"gain": gain}))
        .await?;
    let clock = me.other(&format!("{HERE}time.monotonic"));
    let sleep = me.other(&format!("{HERE}asyncio.sleep"));
    let Float(start) = clock.call("", ()).await?;
    while is_on(&mixer, "speech_active").await? {
        let Float(now) = clock.call("", ()).await?;
        if now - start > limit {
            tracing::warn!("Mixer speech playback timed out after {limit:.1}s");
            mixer.call::<IgnoredAny>("stop_speech", ()).await?;
            break;
        }
        sleep.call::<IgnoredAny>("", [0.05]).await?;
    }
    Ok(())
}

async fn play(me: &Live<'_>, server: &Value, client: &Live<'_>) -> Step<()> {
    let path = me.given("audio_path");
    let Float(limit) = me.call("_playback_timeout_for_audio", [&path]).await?;
    let mixer = match me.child("_voice_mixers").await? {
        Some(mixers) => mixers.make("get", [server]).await?,
        None => None,
    };
    if let Some(mixer) = mixer {
        let decode = mixer_part(me, "decode_to_pcm").await?;
        let to_thread = format!("{HERE}asyncio.to_thread");
        let sound = me.made_by(&to_thread, (decode, &path)).await?;
        if is_there(sound.as_ref()).await? {
            return me
                .call::<IgnoredAny>("_speak_on_mixer", (server, mixer, sound, limit))
                .await
                .map(drop);
        }
        let path: Value = path.field("").await?;
        tracing::warn!(
            "Mixer decode failed for {}; falling back to legacy playback",
            id(Some(&path))
        );
    }
    let receiver = pause(me, server).await?;
    let played = play_file(me, client, &path, limit).await;
    resume(receiver).await?;
    played
}

/// Plays a file without the mixer.
async fn play_file(me: &Live<'_>, client: &Live<'_>, path: &Live<'_>, limit: f64) -> Step<()> {
    let clock = me.other(&format!("{HERE}time.monotonic"));
    let sleep = me.other(&format!("{HERE}asyncio.sleep"));
    let Float(start) = clock.call("", ()).await?;
    while client.call::<Truth>("is_playing", ()).await?.0 {
        let Float(now) = clock.call("", ()).await?;
        if now - start > limit {
            tracing::warn!("Timed out waiting for previous playback to finish");
            client.call::<IgnoredAny>("stop", ()).await?;
            break;
        }
        sleep.call::<IgnoredAny>("", [0.1]).await?;
    }
    let done = me.other(&format!("{HERE}asyncio.Event"));
    let done = done.part_of("", ()).await?;
    let on = me.other(&format!("{HERE}asyncio.get_running_loop"));
    let on = on.part_of("", ()).await?;
    let known = json!({"loop": on, "done": done});
    let after = inner(me, PLAYED, known, &["error"]).await?;
    let find = me.other(&format!("{HERE}resolve_ffmpeg_executable"));
    let mut options = json!({"executable": find.call::<Value>("", ()).await?});
    let lead = lead(me).await?;
    if lead > 0 {
        options["options"] = format!("-af adelay={lead}:all=1").into();
    }
    let sound = me
        .other(&format!("{HERE}discord.FFmpegPCMAudio"))
        .part_of_named("", [path], options)
        .await?;
    let sound = me
        .other(&format!("{HERE}discord.PCMVolumeTransformer"))
        .part_of_named("", [sound], json!({"volume": 1.0}))
        .await?;
    client
        .call_named::<IgnoredAny>("play", [sound], json!({"after": after}))
        .await?;
    let wait = me.other(&format!("{HERE}asyncio.wait_for"));
    let work = done.later("wait", ()).await?;
    match wait
        .call_named::<IgnoredAny>("", [work], json!({"timeout": limit}))
        .await
    {
        Err(error) if error.class_name() == "TimeoutError" => {
            tracing::warn!("Voice playback timed out after {limit:.1}s");
            client.call::<IgnoredAny>("stop", ()).await.map(drop)
        }
        waited => waited.map(drop),
    }
}

/// Says a short word, such as "one moment", while the agent works.
async fn say_that_it_works(me: &Live<'_>, server: &Value, phrase: Option<Value>) -> Step<bool> {
    let effects: Value = me.field("_voice_fx_cfg").await?;
    if !is_true(&effects["ack_enabled"]) {
        return Ok(false);
    }
    let Some(mixer) = me.make("_voice_mixers.get", [server]).await? else {
        return Ok(false);
    };
    let phrase = match phrase {
        Some(phrase) => phrase,
        None => {
            let phrases = match effects.get("ack_phrases").filter(|own| is_true(own)) {
                Some(own) => own.clone(),
                None => {
                    let usual = me.other(&format!("{HERE}_default_voice_ack_phrases"));
                    usual.call("", ()).await?
                }
            };
            me.function("random:choice", [phrases]).await?
        }
    };
    let folder: String = me
        .function(&format!("{HERE}tempfile.gettempdir"), ())
        .await?;
    let number: String = me
        .other("uuid:uuid4")
        .part_of("", ())
        .await?
        .field("hex")
        .await?;
    let folder = std::path::Path::new(&folder).join("hermes_voice");
    let path = folder.join(format!("ack_{}.mp3", number.get(..12).unwrap_or(&number)));
    let (folder, path) = (folder.to_string_lossy(), path.to_string_lossy());
    me.other(&format!("{HERE}os.makedirs"))
        .call_named::<IgnoredAny>("", [&folder], json!({"exist_ok": true}))
        .await?;
    let mut file = Value::Null;
    let said = except(say_phrase(me, server, &mixer, (&phrase, &path), &mut file).await);
    for path in [json!(path), file] {
        let is_file = me.other(&format!("{HERE}os.path.isfile"));
        if is_true(&path) && is_file.call::<bool>("", [&path]).await? {
            let gone = me.function::<IgnoredAny>(&format!("{HERE}os.unlink"), [&path]);
            if let Err(error) = except(gone.await)? {
                tracing::debug!("Cannot delete a voice file: {}", error.text());
            }
        }
    }
    Ok(said?.unwrap_or_else(|error| {
        tracing::debug!("play_ack_in_voice failed: {}", error.text());
        false
    }))
}

/// `file` gets the place where the speech is.
async fn say_phrase(
    me: &Live<'_>,
    server: &Value,
    mixer: &Live<'_>,
    (phrase, path): (&Value, &str),
    file: &mut Value,
) -> Step<bool> {
    let to_thread = me.other(&format!("{HERE}asyncio.to_thread"));
    let make = me.other("tools.tts_tool:text_to_speech_tool");
    let named = json!({"text": phrase, "output_path": path});
    let made: String = to_thread.call_named("", [make], named).await?;
    let made: Value = me.function("json:loads", [made]).await?;
    *file = made
        .get("file_path")
        .cloned()
        .unwrap_or_else(|| path.into());
    let is_file = me.other(&format!("{HERE}os.path.isfile"));
    if !is_true(&made["success"]) || !is_file.call::<bool>("", [&file]).await? {
        return Ok(false);
    }
    let decode = mixer_part(me, "decode_to_pcm").await?;
    let sound = to_thread.make("", (decode, &file)).await?;
    if !is_there(sound.as_ref()).await? {
        return Ok(false);
    }
    let limit: Value = me.call("_playback_timeout_for_audio", [&file]).await?;
    me.call::<IgnoredAny>("_speak_on_mixer", (server, mixer, sound, limit))
        .await?;
    me.call::<IgnoredAny>("_reset_voice_timeout", [server])
        .await?;
    Ok(true)
}
