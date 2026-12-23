//! In which chats Hermes speaks its answers. The command `/voice` changes it, and a file keeps it for the next start.

use std::fs;

use serde_json::{Map, Value, json};

use super::has;
use crate::gateway::{
    delivery::{Result, caught, objects::shown, python_text::strip, values::is_true},
    files::read_object,
    python::{json_dumps_pretty, repr},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Dict, HermesPath, Set},
    },
};

const MODES: [&str; 3] = ["off", "voice_only", "all"];
/// The chats of an adapter where it never speaks, and where it always does.
const OFF: &str = "_auto_tts_disabled_chats";
const ON: &str = "_auto_tts_enabled_chats";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_voice:_is_platform_name",
        &[],
        |call, segment: String| async { is_app(&Live::argument(call, "segment"), &segment).await }
    ),
    flow!(
        "gateway.run_voice:_is_legacy_voice_key",
        &[],
        |call, key: String| async { is_old(&Live::argument(call, "key"), &key).await }
    ),
    flow!(
        "gateway.run_voice:_owner_voice_config",
        &[],
        |call, owner_profile: Value| async {
            settings(&Live::argument(call, "owner_profile"), &owner_profile).await
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._voice_key",
        &[],
        |call, chat_id: Value, profile: Option<Value>| async {
            let app: Value = Live::argument(call, "platform").field("value").await?;
            let place = format!("{}:{}", shown(&app), shown(&chat_id));
            let profile = profile.as_ref().and_then(Value::as_str).map(strip);
            // Two bots in one chat have two modes. The first bot keeps the old name.
            Ok(match profile.unwrap_or_default() {
                "" | "default" => place,
                profile => format!("{profile}:{place}"),
            })
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._voice_key_for_source",
        &[],
        |call| async {
            let (this, source) = (Live::argument(call, "self"), Live::argument(call, "source"));
            let bot: Value = this.call("_adapter_profile_for_source", [&source]).await?;
            let place = (
                source.part("platform").await?,
                source.child("chat_id").await?,
            );
            this.call_named::<Value>("_voice_key", place, json!({ "profile": bot }))
                .await
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._load_voice_modes",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let HermesPath { path } = this.field("_VOICE_MODE_PATH").await?;
            let mut modes = Map::new();
            for (name, mode) in read_object(&path).unwrap_or_default() {
                let Some(known) = mode.as_str().filter(|mode| MODES.contains(mode)) else {
                    continue;
                };
                let shown = repr(&name.clone().into());
                // A name without `:` is from an old Hermes, which did not write the app.
                if name.contains(':') {
                    modes.insert(name, mode);
                } else if known == "off" {
                    tracing::info!(
                        "Keeping legacy unprefixed voice mode key {shown} (off) as an auto-TTS \
                         suppression fallback; any /voice command on that chat writes a prefixed \
                         entry that wins."
                    );
                    modes.insert(name, mode);
                } else {
                    tracing::warn!(
                        "Skipping legacy unprefixed voice mode key {shown} (mode={known}) during \
                         migration. Re-enable voice mode on that chat to rebuild the prefixed key."
                    );
                }
            }
            Ok(modes)
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._save_voice_modes",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let HermesPath { path } = this.field("_VOICE_MODE_PATH").await?;
            let modes: Dict = this.field("_voice_mode").await?;
            let folder = path.parent().map_or(Ok(()), fs::create_dir_all);
            let text = json_dumps_pretty(&modes.0).unwrap_or_default();
            if let Err(error) = folder.and_then(|()| fs::write(&path, text)) {
                let error: String = this
                    .function("builtins:str", [json!(HermesError::os(&error))])
                    .await?;
                tracing::warn!("Failed to save voice modes: {error}");
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._toggle_adapter_auto_tts_set",
        &[],
        |call, chat_id: Value, on: Value, enable: bool| async {
            let adapter = Live::argument(call, "adapter");
            let (own, other) = if enable { (ON, OFF) } else { (OFF, ON) };
            let Some(own) = chats(&adapter, own).await? else {
                return Ok(());
            };
            if !is_true(&on) {
                return own.run("discard", [chat_id]).await;
            }
            own.run("add", [&chat_id]).await?;
            if let Some(other) = chats(&adapter, other).await? {
                other.run("discard", [chat_id]).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._set_adapter_auto_tts_disabled",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let args = ["adapter", "chat_id", "disabled"].map(|name| this.given(name));
            let named = json!({"enable": false});
            this.run_named("_toggle_adapter_auto_tts_set", args, named)
                .await
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._set_adapter_auto_tts_enabled",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let args = ["adapter", "chat_id", "enabled"].map(|name| this.given(name));
            let named = json!({"enable": true});
            this.run_named("_toggle_adapter_auto_tts_set", args, named)
                .await
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._apply_voice_mode",
        &[],
        |call, mode: Value| async {
            let this = Live::argument(call, "self");
            let key = this.given("voice_key");
            this.run("_voice_mode.__setitem__", (key, &mode)).await?;
            this.run("_save_voice_modes", ()).await?;
            let args = (this.given("adapter"), this.given("chat_id"), true);
            let named = json!({"enable": mode != "off"});
            this.run_named("_toggle_adapter_auto_tts_set", args, named)
                .await
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._sync_voice_mode_state_to_adapter",
        &[],
        |call| async {
            sync(
                &Live::argument(call, "self"),
                &Live::argument(call, "adapter"),
            )
            .await
        }
    ),
];

/// One of the two sets of chats. A test can use an adapter without them.
async fn chats<'a>(adapter: &Live<'a>, name: &str) -> Result<Option<Live<'a>>> {
    let Some(chats) = adapter.child(name).await? else {
        return Ok(None);
    };
    Ok(chats.is_one_of(&["builtins:set"]).await?.then_some(chats))
}

async fn is_app(any: &Live<'_>, name: &str) -> Result<bool> {
    match any
        .other("gateway.config:Platform")
        .part_of("", [name])
        .await
    {
        Err(error) if error.is("builtins:ValueError") => Ok(false),
        app => app.map(|_| true),
    }
}

/// Whether a name in the file is only the number of a chat. Such a number can have a `:` in it.
async fn is_old(any: &Live<'_>, name: &str) -> Result<bool> {
    let parts: Vec<&str> = name.splitn(3, ':').collect();
    if is_app(any, parts[0]).await? {
        return Ok(false);
    }
    Ok(parts.len() < 3 || !is_app(any, parts[1]).await?)
}

/// The part `voice` of the settings of the profile that has the bot.
async fn settings(any: &Live<'_>, profile: &Value) -> Result<Map<String, Value>> {
    let read = async {
        let all = any
            .other("hermes_cli.config:load_config")
            .part_of("", ())
            .await?;
        let own: Option<Dict> = all.call("get", ["voice"]).await?;
        Ok(own.map_or_else(Map::new, |own| own.0))
    };
    if !profile.is_string() {
        return read.await;
    }
    let folder = any.other("hermes_cli.profiles:get_profile_dir");
    let folder = folder.part_of("", [profile]).await?;
    let scope = any.other("gateway.run:_profile_runtime_scope");
    scope
        .within_named("", [folder], json!({"hydrate_secrets": false}), read)
        .await
}

/// Gives the saved modes and the settings to an adapter that starts.
async fn sync(this: &Live<'_>, adapter: &Live<'_>) -> Result<()> {
    let Some(app) = adapter.child("platform").await? else {
        return Ok(());
    };
    if !app.is_one_of(&["gateway.config:Platform"]).await? {
        return Ok(());
    }
    let (off, on) = (chats(adapter, OFF).await?, chats(adapter, ON).await?);
    if off.is_none() && on.is_none() {
        return Ok(());
    }
    let owner = adapter.child("_owner_profile").await?;
    let load = async {
        let settings = "gateway.run_voice:_owner_voice_config";
        let Dict(settings) = this.function(settings, [&owner]).await?;
        Ok((
            settings.get("auto_tts").is_some_and(is_true),
            settings
                .get("auto_tts_mode")
                .map_or_else(|| "all".to_owned(), shown),
        ))
    };
    let (speaks, mode) = caught(load.await)?.unwrap_or_else(|_| {
        tracing::warn!("Failed to load global voice settings");
        (false, "all".to_owned())
    });
    let mut mode = strip(&mode).to_lowercase();
    if mode != "all" && mode != "voice_only" {
        let bad = repr(&mode.into());
        tracing::warn!("Invalid voice.auto_tts_mode={bad}; falling back to 'all'");
        mode = "all".into();
    }
    let name: String = app.field("value").await?;
    if has(adapter, "_auto_tts_default").await? {
        // Another agent reads the answers there, and it does not listen.
        adapter
            .set("_auto_tts_default", speaks && name != "a2a")
            .await?;
    }
    if has(adapter, "_auto_tts_mode").await? {
        adapter.set("_auto_tts_mode", mode).await?;
    }
    let start = json!({ "profile": owner });
    let start: String = this.call_named("_voice_key", (app, ""), start).await?;
    let Dict(modes) = this.field("_voice_mode").await?;
    let own = |wanted: &[&str]| {
        let own = modes
            .iter()
            .filter(|(_, mode)| mode.as_str().is_some_and(|mode| wanted.contains(&mode)));
        let own = own.filter_map(|(name, _)| name.strip_prefix(&start));
        own.map(str::to_owned).collect::<Vec<_>>()
    };
    if let Some(chats) = off {
        let mut own = own(&["off"]);
        // Only the first bot can have a name from an old Hermes.
        if start == format!("{name}:") {
            for (name, mode) in &modes {
                let is_known = modes.contains_key(&format!("{start}{name}"));
                if mode == "off" && !is_known && is_old(this, name).await? {
                    own.push(name.clone());
                }
            }
        }
        fill(&chats, own).await?;
    }
    if let Some(chats) = on {
        fill(&chats, own(&["voice_only", "all"])).await?;
    }
    Ok(())
}

async fn fill(chats: &Live<'_>, items: Vec<String>) -> Result<()> {
    chats.run("clear", ()).await?;
    chats
        .run(
            "update",
            [Set {
                items,
                is_frozen: false,
            }],
        )
        .await
}
