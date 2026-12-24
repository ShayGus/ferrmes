//! `/voice join` and `/voice leave`: the bot comes into a voice channel of Discord, or goes.

use serde_json::{Value, json};

use super::has;
use crate::gateway::{
    delivery::{
        Result, caught,
        objects::{shown, translated},
        values::is_true,
    },
    rules::{Rule, live::Live, values::Tuple},
};

const MODE: &str =
    "gateway.run_voice:GatewayVoiceMixin._handle_voice_channel_join.<locals>.<lambda>";
pub(super) const DISCORD: &str = "gateway.config:Platform.DISCORD";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._bind_voice_input_callback",
        &[],
        |call| async {
            let (this, adapter) = (
                Live::argument(call, "self"),
                Live::argument(call, "adapter"),
            );
            if has(&adapter, "_voice_input_callback").await? {
                let hear = later(&this, "_handle_voice_channel_input", &adapter).await?;
                adapter.set("_voice_input_callback", hear).await?;
            }
            // A live call with a voice model. It stays when the bot joins again.
            if let Some(transport) = adapter.child("voice_call_transport").await?
                && adapter.child("_voice_live_calls").await?.is_none()
            {
                let ask = later(&this, "_handle_voice_channel_function_call", &adapter).await?;
                let calls = this.other("gateway.run_voice:GrokVoiceCalls");
                let calls = calls.part_of("", (transport, ask)).await?;
                adapter.set("_voice_live_calls", calls).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._raw_guild_id",
        &[],
        |call| async { server_of(&Live::argument(call, "event")).await }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._get_guild_id",
        &[],
        |call| async {
            let event = Live::argument(call, "event");
            let server: Option<Value> = event.given("cls").call("_raw_guild_id", [&event]).await?;
            if server.is_some() {
                return Ok(server);
            }
            let Some(source) = event.child("source").await? else {
                return Ok(None);
            };
            let place: Option<Value> = source.known_field("scope_id").await?;
            let place = place
                .filter(is_true)
                .map_or_else(String::new, |place| shown(&place));
            let is_number = !place.is_empty() && place.bytes().all(|digit| digit.is_ascii_digit());
            if !is_number || !is_discord(&source).await? {
                return Ok(None);
            }
            event.function("builtins:int", [place]).await
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._voice_call_guild_for",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let (event, source) = (this.given("event"), this.given("source"));
            let server: Option<Value> = this.call("_raw_guild_id", [&event]).await?;
            if server.is_some() || !is_discord(&source).await? {
                return Ok(server);
            }
            // A call belongs to one text channel. An answer for another channel must not be spoken in it.
            let channels = this.given("adapter").child("_voice_text_channels").await?;
            let Some(channels) = channels else {
                return Ok(None);
            };
            if !channels.is_one_of(&["builtins:dict"]).await? {
                return Ok(None);
            }
            let (chat, parent): (Value, Value) = (
                source.field("chat_id").await?,
                source.field("parent_chat_id").await?,
            );
            let chats: Vec<_> = [chat, parent]
                .iter()
                .filter(|id| is_true(id))
                .map(shown)
                .collect();
            let pairs = channels.part_of("items", ()).await?;
            let pairs: Vec<Tuple<(Value, Value)>> = this.function("builtins:list", [pairs]).await?;
            for Tuple {
                items: (server, chat),
            } in pairs
            {
                if chats.contains(&shown(&chat)) {
                    return this.function("builtins:int", [server]).await;
                }
            }
            Ok(None)
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._handle_voice_channel_join",
        &[],
        |call| async {
            join(
                &Live::argument(call, "self"),
                &Live::argument(call, "event"),
            )
            .await
        }
    ),
    inner!(MODE, &[], |call| async {
        let this = Live::argument(call, "self");
        let chat: Value = this.given("chat_id").field("").await?;
        let bot = json!({ "profile": this.given("voice_profile") });
        let place = (this.other(DISCORD), shown(&chat));
        let key: Value = this.call_named("_voice_key", place, bot).await?;
        this.call::<Value>("_voice_mode.get", (key, "off")).await
    }),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._handle_voice_channel_leave",
        &[],
        |call| async {
            leave(
                &Live::argument(call, "self"),
                &Live::argument(call, "event"),
            )
            .await
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._voice_ack_guild_for",
        &[],
        |call| async {
            let (this, source) = (Live::argument(call, "self"), Live::argument(call, "source"));
            if !is_discord(&source).await? {
                return Ok(None);
            }
            // The bot that answers this chat has the call, and not always the first bot.
            let place = this
                .make("_voice_realtime_binding_for_chat", [source])
                .await?;
            let Some(place) = place else {
                return Ok(None);
            };
            let Some(adapter) = place.item(0).await? else {
                return Ok(None);
            };
            let server: Value = place.value(1).await?;
            let has_mixer = has(&adapter, "voice_mixer_active").await?
                && adapter.says("voice_mixer_active", [&server]).await?;
            let live = "_voice_realtime_controller";
            let is_there = has_mixer || this.make(live, (&adapter, &server)).await?.is_some();
            Ok(is_there.then_some(server))
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._handle_voice_timeout_cleanup",
        &[],
        |call| async { end(&Live::argument(call, "self")).await }
    ),
];

/// `functools.partial(self.method, adapter=adapter)`.
async fn later<'a>(this: &Live<'a>, method: &str, adapter: &Live<'a>) -> Result<Live<'a>> {
    let method = this.part(method).await?;
    let make = this.other("functools:partial");
    make.part_of_named("", [method], json!({ "adapter": adapter }))
        .await
}

pub(super) async fn is_discord(source: &Live<'_>) -> Result<bool> {
    let app: Option<Value> = source.known_field("platform.value").await?;
    Ok(app.is_some_and(|app| app == "discord"))
}

/// The server that the event of Discord itself names.
async fn server_of(event: &Live<'_>) -> Result<Option<Value>> {
    let Some(raw) = event.child("raw_message").await? else {
        return Ok(None);
    };
    let server: Option<Value> = raw.known_field("guild_id").await?;
    if let Some(server) = server.filter(is_true) {
        return event.function("builtins:int", [server]).await.map(Some);
    }
    match raw.child("guild").await? {
        Some(server) if server.is_true().await? => server.field("id").await,
        _ => Ok(None),
    }
}

async fn join(this: &Live<'_>, event: &Live<'_>) -> Result<String> {
    let say = async |key: &str, about: Value| {
        translated(this, &format!("gateway.voice.{key}"), about).await
    };
    let source = event.part("source").await?;
    let adapter = this.make("_delivery_adapter_for", [&source]).await?;
    let nothing = json!({});
    let Some(adapter) = adapter else {
        return say("channel_unsupported", nothing).await;
    };
    if !has(&adapter, "join_voice_channel").await? {
        return say("channel_unsupported", nothing).await;
    }
    let server: Value = this.call("_get_guild_id", [event]).await?;
    if !is_true(&server) {
        return say("channel_guild_only", nothing).await;
    }
    let person = source.child("user_id").await?;
    let channel = adapter
        .make("get_user_voice_channel", (&server, person))
        .await?;
    let Some(channel) = channel else {
        return say("channel_not_in_voice", nothing).await;
    };
    // First the way back, and then the call: the first words come at once.
    this.run("_bind_voice_input_callback", [&adapter]).await?;
    let bot = this.make("_adapter_profile_for_source", [&source]).await?;
    if has(&adapter, "_on_voice_disconnect").await? {
        let end = later(this, "_handle_voice_timeout_cleanup", &adapter).await?;
        adapter.set("_on_voice_disconnect", end).await?;
    }
    if has(&adapter, "_voice_mode_getter").await? {
        let known = json!({"self": this, "voice_profile": bot});
        let mode = this.callback(MODE, known, &["chat_id"]).await?;
        adapter.set("_voice_mode_getter", mode).await?;
    }
    match caught(adapter.says("join_voice_channel", [&channel]).await)? {
        Ok(true) => {}
        Ok(false) => {
            adapter.set("_voice_input_callback", ()).await?;
            return say("channel_join_permissions", nothing).await;
        }
        Err(error) => {
            let text: String = this.function("builtins:str", [json!(error)]).await?;
            tracing::warn!("Failed to join voice channel: {text}");
            adapter.set("_voice_input_callback", ()).await?;
            let lower = text.to_lowercase();
            if !["pynacl", "nacl", "davey"]
                .iter()
                .any(|part| lower.contains(part))
            {
                return say("channel_join_failed", json!({ "error": text })).await;
            }
            let hint = "gateway.run_voice:install_hint";
            let hint: Value = this.function(hint, ["discord"]).await?;
            return say("channel_deps_missing", json!({ "hint": hint })).await;
        }
    }
    connect(this, &adapter, &source, &server).await?;
    let is_live = match adapter.method("voice_realtime_session").await? {
        Some(session) => session.make("", [&server]).await?.is_some(),
        None => false,
    };
    let kind = if is_live { "supervisor" } else { "classic" };
    let kind = say(&format!("channel_pipeline_{kind}"), nothing).await?;
    let name = channel.part("name").await?;
    let joined = say("channel_joined", json!({ "name": name })).await?;
    let (joined, usage) = joined.split_once('\n').unwrap_or((&joined, ""));
    let parts = [joined, &kind, usage]
        .into_iter()
        .filter(|part| !part.is_empty());
    Ok(parts.collect::<Vec<_>>().join("\n"))
}

/// Connects the call with the text channel of the command.
async fn connect(
    this: &Live<'_>,
    adapter: &Live<'_>,
    source: &Live<'_>,
    server: &Value,
) -> Result<()> {
    let chat: Value = source.field("chat_id").await?;
    let channel: Value = this.function("builtins:int", [&chat]).await?;
    let channels = adapter.part("_voice_text_channels").await?;
    let old: Value = channels.call("get", [server]).await?;
    // Words for the old text channel must not come into the new one.
    let drop = "discard_pending_voice_input";
    if !old.is_null() && old != channel && has(adapter, drop).await? {
        adapter.run(drop, [server]).await?;
    }
    channels.run("__setitem__", (server, channel)).await?;
    if has(adapter, "_voice_sources").await? {
        let copy = source.part_of("to_dict", ()).await?;
        adapter
            .run("_voice_sources.__setitem__", (server, copy))
            .await?;
    }
    let key: Value = this.call("_voice_key_for_source", [source]).await?;
    this.run("_apply_voice_mode", (adapter, key, chat, "all"))
        .await
}

async fn leave(this: &Live<'_>, event: &Live<'_>) -> Result<String> {
    let source = event.part("source").await?;
    let adapter = this.make("_delivery_adapter_for", [&source]).await?;
    let server: Value = this.call("_get_guild_id", [event]).await?;
    let mut joined = None;
    if let Some(adapter) = adapter.filter(|_| is_true(&server))
        && has(&adapter, "leave_voice_channel").await?
        && has(&adapter, "is_in_voice_channel").await?
        && adapter.says("is_in_voice_channel", [&server]).await?
    {
        joined = Some(adapter);
    }
    let Some(adapter) = joined else {
        return translated(this, "gateway.voice.channel_not_joined", json!({})).await;
    };
    if let Err(error) = caught(adapter.run("leave_voice_channel", [&server]).await)? {
        let error = error.text();
        tracing::warn!("Error leaving voice channel: {error}");
    }
    let key = "gateway.run_voice:_voice_controller_key";
    let key: Value = this.function(key, (&adapter, &server)).await?;
    let live = this.part_of("_voice_realtime_controller_map", ()).await?;
    live.run("pop", (key, ())).await?;
    let key: Value = this.call("_voice_key_for_source", [&source]).await?;
    let chat = source.child("chat_id").await?;
    this.run("_apply_voice_mode", (&adapter, key, chat, "off"))
        .await?;
    if has(&adapter, "_voice_input_callback").await? {
        adapter.set("_voice_input_callback", ()).await?;
    }
    translated(this, "gateway.voice.channel_left", json!({})).await
}

/// The adapter ended a call because nobody spoke.
async fn end(this: &Live<'_>) -> Result<()> {
    let discord = this.other(DISCORD);
    let adapter = match this.given("adapter").child("").await? {
        Some(adapter) => Some(adapter),
        None => this.make("adapters.get", [&discord]).await?,
    };
    let owner: Value = match &adapter {
        Some(adapter) => adapter
            .known_field("_owner_profile")
            .await?
            .unwrap_or_default(),
        None => Value::Null,
    };
    let chat = this.given("chat_id");
    let bot = json!({ "profile": owner });
    let key: Value = this.call_named("_voice_key", (discord, &chat), bot).await?;
    this.run("_apply_voice_mode", (&adapter, key, chat, "off"))
        .await?;
    // The live calls that ended with it.
    let live = this.part_of("_voice_realtime_controller_map", ()).await?;
    let Some(adapter) = adapter else {
        return Ok(());
    };
    let session = adapter.child("voice_realtime_session").await?;
    let keys: Vec<Tuple<(Value, Value)>> = this.function("builtins:list", [&live]).await?;
    for key in keys {
        if key.items.0 != owner {
            continue;
        }
        let is_open = match &session {
            Some(session) => session.make("", [&key.items.1]).await?.is_some(),
            None => false,
        };
        if !is_open {
            live.run("pop", (key, ())).await?;
        }
    }
    Ok(())
}
