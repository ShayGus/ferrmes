//! `/voice`: whether the bot reads its answers aloud, and whether it is in a voice channel.

use serde::Deserialize;
use serde_json::{Value, json};

use super::{command::Place, loose::text, step::Step};
use crate::gateway::rules::{HermesError, Rule, live::Live, values::is_true};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_voice_command",
        voice
    ),
    function!("gateway.slash_commands:_local_audio_status_lines", |call| {
        let source = Live::argument(&call, "source");
        devices(&source).await
    }),
];

async fn voice(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let action = place.args().await?.to_lowercase();
    // The setting belongs to the bot and the chat, so two bots in one chat have two settings.
    let key: Value = place.ask("_voice_key_for_source", [&place.source]).await?;
    let app = place.app().await?;
    let chosen = match action.as_str() {
        "on" | "enable" => Some(("voice_only", "gateway.voice.enabled_voice_only")),
        "off" | "disable" => Some(("off", "gateway.voice.disabled_text")),
        "tts" => Some(("all", "gateway.voice.tts_enabled")),
        _ => None,
    };
    if let Some((mode, answer)) = chosen {
        set_mode(place, &key, app.as_ref(), mode).await?;
        return Ok(place.text(answer, json!({})).await?.into());
    }
    match action.as_str() {
        "channel" | "join" => {
            let event = [place.event()];
            return place.ask("_handle_voice_channel_join", event).await;
        }
        "leave" => {
            let event = [place.event()];
            return place.ask("_handle_voice_channel_leave", event).await;
        }
        _ => {}
    }
    let mode: String = gateway.call("_voice_mode.get", (&key, "off")).await?;
    if action == "status" {
        return Ok(status(place, app.as_ref(), &mode).await?.into());
    }
    let (mode, line) = if mode == "off" {
        ("voice_only", "gateway.voice.enabled_short")
    } else {
        ("off", "gateway.voice.disabled_short")
    };
    set_mode(place, &key, app.as_ref(), mode).await?;
    let line = place.text(line, json!({})).await?;
    let has_channels = match &app {
        Some(app) => app.child("join_voice_channel").await?.is_some(),
        None => false,
    };
    let channels = if has_channels {
        place.text("gateway.voice.help_channels", json!({})).await?
    } else {
        String::new()
    };
    let values = json!({"toggle": line, "channels": channels});
    Ok(place.text("gateway.voice.help", values).await?.into())
}

async fn set_mode(place: &Place<'_>, key: &Value, app: Option<&Live<'_>>, mode: &str) -> Step<()> {
    let gateway = &place.gateway;
    gateway
        .call::<Value>("_voice_mode.__setitem__", (key, mode))
        .await?;
    gateway.call::<Value>("_save_voice_modes", ()).await?;
    let tell = "gateway.session_config:local_voice_transition";
    place.function::<Value>(tell, (&place.source, mode)).await?;
    let Some(app) = app else { return Ok(()) };
    let (method, named) = if mode == "off" {
        ("_set_adapter_auto_tts_disabled", json!({"disabled": true}))
    } else {
        ("_set_adapter_auto_tts_enabled", json!({"enabled": true}))
    };
    let args = (app, &place.from.chat_id);
    gateway.call_named::<Value>(method, args, named).await?;
    Ok(())
}

async fn status(place: &Place<'_>, app: Option<&Live<'_>>, mode: &str) -> Step<String> {
    #[derive(Deserialize)]
    struct Channel {
        #[serde(rename = "channel_name")]
        name: Value,
        member_count: Value,
        members: Vec<Person>,
    }
    #[derive(Deserialize)]
    struct Person {
        display_name: Value,
        #[serde(default)]
        is_speaking: Value,
    }
    let label = if ["off", "voice_only", "all"].contains(&mode) {
        let key = format!("gateway.voice.label_{mode}");
        place.text(&key, json!({})).await?
    } else {
        mode.to_owned()
    };
    let values = json!({"label": label});
    let mut lines = vec![place.text("gateway.voice.status_mode", values).await?];
    let server: Value = place.ask("_get_guild_id", [place.event()]).await?;
    let info = match app {
        Some(app) if is_true(&server) => app.child("get_voice_channel_info").await?,
        _ => None,
    };
    let channel = match info {
        Some(info) => info.call("", [server]).await?,
        None => Value::Null,
    };
    if is_true(&channel) {
        let channel: Channel = serde_json::from_value(channel)
            .map_err(|error| HermesError::new("builtins:KeyError", error.to_string()))?;
        let values = json!({"channel": channel.name});
        lines.push(place.text("gateway.voice.status_channel", values).await?);
        let values = json!({"count": channel.member_count});
        let key = "gateway.voice.status_participants";
        lines.push(place.text(key, values).await?);
        for person in channel.members {
            let status = if is_true(&person.is_speaking) {
                place.text("gateway.voice.speaking", json!({})).await?
            } else {
                String::new()
            };
            let values = json!({"name": person.display_name, "status": status});
            lines.push(place.text("gateway.voice.status_member", values).await?);
        }
    }
    // The question can take long, because it can install a package.
    let find = place
        .gateway
        .other("gateway.slash_commands:_local_audio_status_lines");
    let local: Vec<String> = place.off_loop((find, &place.source)).await?;
    lines.extend(local);
    Ok(lines.join("\n"))
}

/// The microphones and speakers of this computer. The people of a chat app are not here, so they do not get them.
async fn devices(source: &Live<'_>) -> Step<Vec<String>> {
    let app: Option<Value> = source.known_field("platform").await?;
    let app = app.unwrap_or_default();
    if app["$enum"] != "gateway.config:Platform" || app["v"] != "local" {
        return Ok(Vec::new());
    }
    let find = "speech.voice.mode:_describe_audio_devices";
    let devices: Vec<Value> = source.function(find, ()).await?;
    let mut lines: Vec<_> = devices.iter().map(text).collect();
    if !lines.is_empty() {
        lines.insert(0, String::new());
    }
    Ok(lines)
}
