//! Live calls with a voice model in Discord: which call has a controller, and when the gateway stays silent for it.
//!
//! The model talks with the people. It gives work to Hermes, and a controller of the speech part keeps this work. Each
//! bot has its own calls, so the name of a call is its bot and its server.

use serde_json::{Value, json};

use super::{
    channel::{DISCORD, is_discord},
    has,
};
use crate::gateway::{
    delivery::{Result, caught, objects::shown, values::is_true},
    rules::{Rule, live::Live, values::Tuple},
};

/// The field of the gateway with the controllers. It is there only after the first live call.
const CONTROLLERS: &str = "_voice_realtime_controllers";

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.voice_realtime.mixin:_voice_controller_key",
        &[],
        |call| async {
            let adapter = Live::optional(call, "adapter");
            let owner = match &adapter {
                Some(adapter) => adapter.child("_owner_profile").await?,
                None => None,
            };
            let server: Value = Live::argument(call, "guild_id").field("").await?;
            Ok(Tuple {
                items: (owner, server),
            })
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_realtime_controller_map",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            this.part_of("__dict__.setdefault", (CONTROLLERS, json!({})))
                .await
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_realtime_controller",
        &[],
        |call| async {
            let (this, adapter) = (
                Live::argument(call, "self"),
                Live::argument(call, "adapter"),
            );
            let Some(server) = Live::optional(call, "guild_id") else {
                return Ok(None);
            };
            let all = this.part_of("_voice_realtime_controller_map", ()).await?;
            let key = key_of(&adapter, &server).await?;
            let Some(controller) = all.make("get", [&key]).await? else {
                return Ok(None);
            };
            let is_open: Value = controller.field("session.alive").await?;
            if is_true(&is_open) {
                return Ok(Some(controller));
            }
            all.run("pop", (key, ())).await?;
            end(&controller, "Voice session ended.").await?;
            Ok(None)
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._handle_voice_channel_function_call",
        &[],
        |call, guild_id: Value, name: String| async {
            let this = Live::argument(call, "self");
            let about = json!({ "adapter": this.given("adapter") });
            let ensure = "_ensure_voice_realtime_controller";
            let controller = this.make_named(ensure, [&guild_id], about).await;
            // A thread of the call is here, and an error must not stop it.
            let Ok(controller) = caught(controller)? else {
                tracing::warn!("voice realtime controller build failed");
                return Ok(());
            };
            let Some(controller) = controller else {
                let server = shown(&guild_id);
                tracing::warn!(
                    "voice function call {name} dropped: no realtime session for guild {server}"
                );
                return Ok(());
            };
            let work = (name, this.given("call_id"), this.given("args_json"));
            controller.run("on_function_call", work).await
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._ensure_voice_realtime_controller",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let adapter = match Live::optional(call, "adapter") {
                Some(adapter) => Some(adapter),
                None => this.make("adapters.get", [this.other(DISCORD)]).await?,
            };
            match adapter {
                Some(adapter) if has(&adapter, "voice_realtime_session").await? => {
                    ensure(&this, &adapter, &this.given("guild_id")).await
                }
                _ => Ok(None),
            }
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_realtime_config",
        &[],
        |call| async {
            let read = Live::name(call, "gateway.voice_realtime.mixin:load_config_readonly");
            let all = read.make("", ()).await?;
            let own = match &all {
                Some(all) => all.make("get", ["voice"]).await?,
                None => None,
            };
            read.other("gateway.voice_realtime.mixin:load_surface_config")
                .part_of("", [own])
                .await
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._session_realtime_config",
        &[],
        |call| async {
            // A call keeps the settings of its own profile.
            if let Some(session) = Live::optional(call, "session")
                && let Some(settings) = session.child("config").await?
            {
                return Ok(settings);
            }
            let this = Live::argument(call, "self");
            this.part_of("_voice_realtime_config", ()).await
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_discord_text_mirror",
        &[],
        |call, reload: bool| async {
            let this = Live::argument(call, "self");
            let session = match Live::optional(call, "controller") {
                Some(controller) => controller.child("session").await?,
                None => None,
            };
            if !reload {
                let settings = match &session {
                    Some(session) => session.child("config").await?,
                    None => None,
                };
                if settings.is_none() {
                    return Ok(Value::Bool(false));
                }
            }
            let settings = this.part_of("_session_realtime_config", [session]).await?;
            settings.field("discord_text_mirror").await
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_realtime_controller_for_event",
        &[],
        |call| async {
            let (this, event) = (Live::argument(call, "self"), Live::argument(call, "event"));
            if !has_calls(&this).await? {
                return Ok(None);
            }
            let source = event.part("source").await?;
            if !is_discord(&source).await? {
                return Ok(None);
            }
            let kind: Option<Value> = event.known_field("message_type.value").await?;
            let is_spoken = kind.is_some_and(|kind| kind == "voice");
            if !is_spoken && !event.is_on("voice_consult").await? {
                return Ok(None);
            }
            let server: Value = this.call("_get_guild_id", [event]).await?;
            if !is_true(&server) {
                return Ok(None);
            }
            controller_of(&this, &source, &server).await
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_realtime_controller_for_ack",
        &[],
        |call| async {
            let (this, turn) = (Live::argument(call, "self"), Live::argument(call, "ctx"));
            let Some(place) = turn.child("_voice_ack_guild").await? else {
                return Ok(None);
            };
            if !place.is_true().await? {
                return Ok(None);
            }
            let server: Value = place.value(0).await?;
            if server.is_null() {
                return Ok(None);
            }
            let adapter = turn.child("source").await?;
            let adapter = this.make("_adapter_for_source", [adapter]).await?;
            this.make("_voice_realtime_controller", (adapter, server))
                .await
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._notify_voice_realtime_blocked",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let find = "_voice_realtime_controller_for_ack";
            if let Some(controller) = this.make(find, [this.given("ctx")]).await?
                && controller.is_on("consult_active").await?
            {
                controller.run("notify", [this.given("text")]).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_realtime_binding_for_chat",
        &[],
        |call| async {
            let Some(source) = Live::optional(call, "source") else {
                return Ok(None);
            };
            if !is_discord(&source).await? {
                return Ok(None);
            }
            let this = Live::argument(call, "self");
            let Some(adapter) = this.make("_adapter_for_source", [&source]).await? else {
                return Ok(None);
            };
            let chat: Option<Value> = source.known_field("chat_id").await?;
            let chat = chat
                .filter(is_true)
                .as_ref()
                .map_or_else(String::new, shown);
            let Some(channels) = adapter.child("_voice_text_channels").await? else {
                return Ok(None);
            };
            if !channels.is_one_of(&["builtins:dict"]).await? {
                return Ok(None);
            }
            let pairs = channels.part_of("items", ()).await?;
            let pairs: Vec<Tuple<(Value, Value)>> = this.function("builtins:list", [pairs]).await?;
            let mut pairs = pairs.into_iter().map(|pair| pair.items);
            let found = pairs.find(|(_, place)| shown(place) == chat);
            Ok(found.map(|(server, _)| Tuple {
                items: (adapter, server),
            }))
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_realtime_guild_for_chat",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            match binding(&this, &this.given("source")).await? {
                Some((_, server)) => Ok(server),
                None => Ok(Value::Null),
            }
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_supervisor_owns_chat",
        &[],
        |call| async {
            let this = Live::argument(call, "self");
            let Some((adapter, server)) = binding(&this, &this.given("source")).await? else {
                return Ok(false);
            };
            match adapter.method("voice_realtime_session").await? {
                Some(session) => Ok(session.make("", [server]).await?.is_some()),
                None => Ok(false),
            }
        }
    ),
    flow!(
        "gateway.voice_realtime.mixin:GatewayVoiceRealtimeMixin._voice_consult_mark_turn",
        &[],
        |call| async { mark(&Live::argument(call, "self")).await }
    ),
];

async fn key_of(adapter: &Live<'_>, server: &Live<'_>) -> Result<Value> {
    let key = "gateway.voice_realtime.mixin:_voice_controller_key";
    adapter.function(key, (adapter, server)).await
}

/// Whether this gateway had a live call since its start and still has one.
async fn has_calls(this: &Live<'_>) -> Result<bool> {
    match this.child(CONTROLLERS).await? {
        Some(all) => all.is_true().await,
        None => Ok(false),
    }
}

/// Ends the work of a controller, and says why.
async fn end(controller: &Live<'_>, why: &str) -> Result<()> {
    controller.run("fail_active_consult", [why]).await?;
    controller.run("reset", ()).await
}

async fn controller_of<'a>(
    this: &Live<'a>,
    source: &Live<'_>,
    server: &Value,
) -> Result<Option<Live<'a>>> {
    let adapter = this.make("_adapter_for_source", [source]).await?;
    this.make("_voice_realtime_controller", (adapter, server))
        .await
}

/// The bot and the server of the call that belongs to the text channel of a source.
async fn binding<'a>(this: &Live<'a>, source: &Live<'_>) -> Result<Option<(Live<'a>, Value)>> {
    let place = this
        .make("_voice_realtime_binding_for_chat", [source])
        .await?;
    let Some(place) = place else {
        return Ok(None);
    };
    let server: Value = place.value(1).await?;
    Ok(place.item(0).await?.map(|adapter| (adapter, server)))
}

/// The controller of a call. A call that was lost and came back gets a new one.
async fn ensure<'a>(
    this: &Live<'a>,
    adapter: &Live<'a>,
    server: &Live<'a>,
) -> Result<Option<Live<'a>>> {
    let all = this.part_of("_voice_realtime_controller_map", ()).await?;
    let key = key_of(adapter, server).await?;
    let Some(session) = adapter.make("voice_realtime_session", [server]).await? else {
        if let Some(old) = all.make("pop", (key, ())).await? {
            end(&old, "Voice session ended.").await?;
        }
        return Ok(None);
    };
    if let Some(old) = all.make("get", [&key]).await? {
        if let Some(own) = old.child("session").await?
            && own.same(&session).await?
        {
            return Ok(Some(old));
        }
        end(
            &old,
            "Voice session reconnected; the previous task was dropped.",
        )
        .await?;
    }
    let Some(events) = this.child("_gateway_loop").await? else {
        return Ok(None);
    };
    let runner = this.other("gateway.voice_realtime.mixin:DiscordVoiceTurnRunner");
    let runner = runner.part_of("", (this, adapter, server, events)).await?;
    let new = this.other("gateway.voice_realtime.mixin:LiveDelegationController");
    let new = new.part_of("", (session, runner)).await?;
    all.run("__setitem__", (key, &new)).await?;
    Ok(Some(new))
}

/// Notes at the start of a turn whether the voice model asked for it. Then the model speaks the answer, and the text
/// channel stays quiet if the settings do not ask for the text.
async fn mark(this: &Live<'_>) -> Result<()> {
    if !has_calls(this).await? {
        return Ok(());
    }
    let kind = match this.given("message_type").child("").await? {
        Some(kind) => match kind.known_field::<Value>("value").await? {
            Some(name) if !name.is_null() => name,
            _ => kind.field("").await?,
        },
        None => Value::Null,
    };
    if !["voice", "text"].contains(&shown(&kind).to_lowercase().as_str()) {
        return Ok(());
    }
    let turn = this.given("turn_ctx");
    let source = turn.part("source").await?;
    let Some(place) = binding(this, &source).await? else {
        return Ok(());
    };
    let controller = this.make("_voice_realtime_controller", place).await?;
    let Some(controller) = controller else {
        return Ok(());
    };
    let text = turn.child("message").await?;
    if !controller.says("claim_turn", [text]).await? {
        return Ok(());
    }
    turn.set("voice_consult_turn", true).await?;
    let about = json!({ "reload": false });
    let has_text: Value = this
        .call_named("_voice_discord_text_mirror", [controller], about)
        .await?;
    turn.set("voice_consult_silent", !is_true(&has_text)).await
}
