//! The settings for calls in Discord, and how long the bot waits while a sound plays. The sound itself stays in Python.

use serde_json::{Map, Value, json};

use super::id;
use crate::gateway::{
    commands::{
        function,
        loose::dict,
        step::{Step, except},
    },
    python::{is_true, number, strip},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._load_voice_fx_config",
        |call| { effects(&Live::name(&call, "hermes_cli.config:read_raw_config")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._load_discord_int_config",
        |call| {
            let (key, default): (String, Value) = (call.get("key")?, call.get("default")?);
            let least: i64 = call.get("minimum")?;
            let any = Live::name(&call, "hermes_cli.config:read_raw_config");
            async {
                let read = async {
                    let own = section(&any)
                        .await?
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| default.clone());
                    let own: i64 = any.function("builtins:int", [own]).await?;
                    Step::Ok(own.max(least))
                };
                Step::Ok(match except(read.await)? {
                    Ok(own) => own.into(),
                    Err(error) => {
                        tracing::debug!("Could not load discord.{key} config: {}", error.text());
                        default
                    }
                })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._load_voice_timeout",
        |call| {
            let me = Live::argument(&call, "self");
            let args = (
                "voice_channel_inactivity_timeout_seconds",
                me.given("self.VOICE_TIMEOUT"),
            );
            me.call_named::<Value>("_load_discord_int_config", args, json!({"minimum": 0}))
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._load_playback_timeout",
        |call| {
            let me = Live::argument(&call, "self");
            let args = (
                "voice_playback_timeout_seconds",
                me.given("self.PLAYBACK_TIMEOUT"),
            );
            me.call_named::<Value>("_load_discord_int_config", args, json!({"minimum": 1}))
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._voice_timeout_limit",
        |call| {
            limit(
                &Live::argument(&call, "self"),
                "_voice_timeout_seconds",
                "VOICE_TIMEOUT",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._playback_timeout_limit",
        |call| {
            limit(
                &Live::argument(&call, "self"),
                "_playback_timeout_seconds",
                "PLAYBACK_TIMEOUT",
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._probe_audio_duration_seconds",
        |call| {
            let any = Live::name(&call, "plugins.platforms.discord.adapter:subprocess");
            length_of(&any, &call.get("audio_path")?).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._playback_timeout_for_audio",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let least: f64 = me
                    .call::<Value>("_playback_timeout_limit", ())
                    .await?
                    .as_f64()
                    .unwrap_or_default();
                let probe = me.part("_probe_audio_duration_seconds").await?;
                let length: Option<f64> = me
                    .function("asyncio:to_thread", (probe, me.given("audio_path")))
                    .await?;
                let Some(length) = length.filter(|length| *length > 0.0) else {
                    return Ok(least);
                };
                let more: f64 = me.field("PLAYBACK_TIMEOUT_PADDING").await?;
                Step::Ok(least.max(length + more))
            }
            .await
        }
    ),
];

/// The part of the settings file for Discord.
async fn section(any: &Live<'_>) -> Step<Map<String, Value>> {
    let settings: Value = any
        .function("hermes_cli.config:read_raw_config", ())
        .await?;
    let own = dict(&settings)
        .and_then(|settings| settings.get("discord"))
        .and_then(dict);
    Ok(own.cloned().unwrap_or_default())
}

/// The sounds in a call besides the voice of the bot. They are off until the owner switches them on.
async fn effects(any: &Live<'_>) -> Step<Value> {
    let mut all = json!({
        "enabled": false,
        "ambient_enabled": true,
        "ambient_path": "",
        "ambient_gain": 0.18,
        "duck_gain": 0.06,
        "speech_gain": 1.0,
        "lead_silence_ms": 200,
        "ack_enabled": true,
        "ack_phrases": null,
    });
    match except(section(any).await)? {
        Ok(section) => {
            for (name, value) in section.get("voice_fx").and_then(dict).into_iter().flatten() {
                if let Some(known) = all.get_mut(name)
                    && !value.is_null()
                {
                    *known = value.clone();
                }
            }
        }
        Err(error) => tracing::debug!("Could not load discord.voice_fx config: {}", error.text()),
    }
    Ok(all)
}

async fn limit(me: &Live<'_>, own: &str, usual: &str) -> Step<Value> {
    let usual: Value = me.field(usual).await?;
    let seconds: Value = me.function("builtins:getattr", (me, own, usual)).await?;
    me.function("builtins:int", [seconds]).await
}

/// The length of a sound in seconds, or `None` when nothing on this computer can tell it.
async fn length_of(any: &Live<'_>, path: &Value) -> Step<Option<f64>> {
    let read = async {
        let sound = any
            .function::<Value>("importlib:import_module", ["mutagen"])
            .await;
        drop(sound?);
        let sound = any.other("mutagen:File").make("", [path]).await?;
        match sound {
            Some(sound) => sound.known_field::<Value>("info.length").await,
            None => Ok(None),
        }
    };
    if let Ok(Some(length)) = except(read.await)?
        && is_true(&length)
        && let Some(length) = number(&length)
    {
        return Ok(Some(length));
    }
    let ask = async {
        let line = json!([
            "ffprobe",
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
            path,
        ]);
        let named = json!({
            "check": false, "capture_output": true, "text": true, "timeout": 5,
            "stdin": any.other("subprocess:DEVNULL"),
        });
        let done = any.part_of_named("run", [line], named).await?;
        if done.field::<i64>("returncode").await? != 0 {
            return Ok(None);
        }
        let text = id(Some(&done.field("stdout").await?));
        Step::Ok(number(&strip(&text).into()))
    };
    Ok(except(ask.await)?.unwrap_or(None))
}
