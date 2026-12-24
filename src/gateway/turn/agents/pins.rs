//! The instructions of a chat stay the same, letter by letter. Then the provider knows them already, and an answer
//! costs less.

use serde::Serialize;
use serde_json::{Value, json};

use super::{
    super::tools::{attributes, inside, or_nothing, set_in},
    signature::hex,
};
use crate::gateway::{
    access::{
        ask::{Done, except, must},
        dictionary::Dictionary,
        steps::member,
    },
    busy::{NONE, fields, made},
    python::{repr, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Truth, Tuple, is_true},
    },
};

const PEEK: &str = "_peek_session_state";
/// The text about the chat, with the key of its facts and whether it hides names.
const TEXT: &str = "ephemeral_pin";
/// The text for the channel, and the channel above it.
const CHANNEL: &str = "channel_pin";
const LOOK: &str = "get_voice_channel_context";

type Text = Tuple<(Value, Value, Value)>;
type Channel = Tuple<(Value, Value)>;

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._set_pending_turn_sidecar_notes",
        |call, session_key: Value, notes: Value| async {
            if !is_true(&session_key) || !is_true(&notes) {
                return Ok(());
            }
            let run = Live::argument(call, "self");
            let state = run.part_of("_session_state", [session_key]).await?;
            let new = made("builtins:list", &[notes]);
            set_in(&state, "conversation", &[("sidecar_notes", new)]).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._consume_pending_turn_sidecar_notes",
        |call, session_key: Value| async {
            let Some(state) = state_of(&Live::argument(call, "self"), &session_key).await? else {
                return Ok(json!([]));
            };
            let notes: Value = state.field("conversation.sidecar_notes").await?;
            let new = [("sidecar_notes", json!([]))];
            set_in(&state, "conversation", &new).await?;
            Ok(if notes.is_array() { notes } else { json!([]) })
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._voice_channel_sidecar_note",
        |call, session_key: Value| async {
            let run = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            if member(&source, "platform").await? != "discord" {
                return Ok(None);
            }
            let adapter = run.make("_delivery_adapter_for", [&source]).await?;
            let args = (Live::argument(call, "event"), &source, &adapter);
            let guild: Value = run.call("_voice_call_guild_for", args).await?;
            let Some(adapter) = adapter.filter(|_| is_true(&guild)) else {
                return Ok(None);
            };
            if adapter.child(LOOK).await?.is_none() {
                return Ok(None);
            }
            let Ok(now) = except(adapter.call::<Value>(LOOK, [guild]).await)? else {
                tracing::debug!("voice-channel context read failed");
                return Ok(None);
            };
            let now = or_nothing(&now);
            let mut before = Value::Null;
            if is_true(&session_key) {
                let state = run.part_of("_session_state", [session_key]).await?;
                before = state.field("conversation.vc_last").await?;
                let new = [("vc_last", now.as_str().into())];
                set_in(&state, "conversation", &new).await?;
            }
            if before == now.as_str() || (before.is_null() && now.is_empty()) {
                return Ok(None);
            }
            let now = Some(now).filter(|now| !now.is_empty());
            let now = now.unwrap_or_else(|| "not connected to a voice channel".to_owned());
            Ok(Some(format!("[Voice channel now: {now}]")))
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._rehydrate_prompt_pins",
        |call, session_key: Value, expected_session_id: Value| async {
            let run = Live::argument(call, "self");
            Box::pin(load(&run, &session_key, expected_session_id)).await
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._persist_prompt_pins",
        |call, session_key: Value, expected_session_id: Value| async {
            let run = Live::argument(call, "self");
            let Some(state) = state_of(&run, &session_key).await? else {
                return Ok(());
            };
            let pins = [TEXT, CHANNEL].map(|pin| format!("conversation.{pin}"));
            let pins = [pins[0].as_str(), &pins[1]];
            let pins: (Option<Text>, Option<Channel>) = fields(&state, &pins).await?;
            let (Some(text), Some(channel)) = pins else {
                return Ok(());
            };
            let version = "gateway.run_agent_cache:PROMPT_PIN_VERSION";
            let version: Value = run.other(version).field("").await?;
            let pin = json!({
                "version": version,
                "context_key": text.items.0,
                "context_prompt": text.items.1,
                "redact_pii": text.items.2,
                "channel_prompt": channel.items.0,
                "parent_chat_id": channel.items.1,
            });
            let named = json!({"expected_session_id": expected_session_id});
            let save = "async_session_store.set_prompt_pin";
            let saved = run.call_named::<Value>(save, (&session_key, pin), named);
            if except(saved.await)?.is_err() {
                let key = str_of(&session_key);
                tracing::debug!("Failed to persist prompt pin for {key}");
            }
            Ok(())
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._pinned_session_context_prompt",
        |call, redact_pii: Value, session_key: Value, internal: Truth| async {
            let run = Live::argument(call, "self");
            let context = Live::argument(call, "context");
            let state = state_of(&run, &session_key).await?;
            let mut old: Option<Text> = match &state {
                Some(state) => state.field(&format!("conversation.{TEXT}")).await?,
                None => None,
            };
            // A text with names is no text for a chat that hides names.
            old = old.filter(|old| old.items.2 == redact_pii);
            let same = |state: &Option<Live<'_>>| {
                let pin = state.as_ref();
                let pin = pin.map(|state| inside(state, &format!("conversation.{TEXT}")));
                made("operator:getitem", &(pin, 1))
            };
            if internal.0 && old.is_some() {
                return Ok(same(&state));
            }
            let key = "_ephemeral_change_key";
            let key: Value = run.call(key, (&context, &redact_pii)).await?;
            if old.is_some_and(|old| old.items.0 == key) {
                return Ok(same(&state));
            }
            let write = run.other("gateway.run_agent_cache:build_session_context_prompt");
            let named = json!({"redact_pii": redact_pii});
            let text: Value = write.call_named("", [context], named).await?;
            if !is_true(&session_key) {
                return Ok(text);
            }
            let state = run.part_of("_session_state", [session_key]).await?;
            let items = (key, text, redact_pii);
            let new = [(TEXT, json!(Tuple { items }))];
            set_in(&state, "conversation", &new).await?;
            Ok(same(&Some(state)))
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._pinned_channel_inputs",
        |call, session_key: Value, channel_prompt: Value, internal: Truth| async {
            let run = Live::argument(call, "self");
            let source = Live::argument(call, "source");
            if !is_true(&session_key) {
                return Ok(Tuple {
                    items: (channel_prompt, source),
                });
            }
            let parent: Value = source.field("parent_chat_id").await?;
            if !internal.0 {
                let state = run.part_of("_session_state", [session_key]).await?;
                let items = (&channel_prompt, parent);
                let new = [(CHANNEL, json!(Tuple { items }))];
                set_in(&state, "conversation", &new).await?;
                return Ok(Tuple {
                    items: (channel_prompt, source),
                });
            }
            let old: Option<Tuple<(Value, Value)>> = match state_of(&run, &session_key).await? {
                Some(state) => state.field(&format!("conversation.{CHANNEL}")).await?,
                None => None,
            };
            let Some(Tuple {
                items: (text, old_parent),
            }) = old
            else {
                return Ok(Tuple {
                    items: (channel_prompt, source),
                });
            };
            let source = if is_true(&old_parent) && !is_true(&parent) {
                let new = run.other("gateway.session_identity:replace_source");
                let named = json!({"parent_chat_id": old_parent});
                new.part_of_named("", [source], named).await?
            } else {
                source
            };
            Ok(Tuple {
                items: (text, source),
            })
        }
    ),
    turn!(
        "gateway.run_agent_cache:GatewayAgentCacheMixin._ephemeral_change_key",
        |call, redact_pii: Truth| async {
            let context = Live::argument(call, "context");
            Box::pin(key_of(&context, redact_pii.0)).await
        }
    )
    .keeps(&["context"]),
];

async fn state_of<'a>(run: &Live<'a>, key: &Value) -> Done<Option<Live<'a>>> {
    if !is_true(key) {
        return Ok(None);
    }
    run.make(PEEK, [key]).await
}

/// After a restart, the text comes from the disk.
async fn load(run: &Live<'_>, key: &Value, session: Value) -> Done<()> {
    let text = format!("conversation.{TEXT}");
    if let Some(state) = run.make(PEEK, [key]).await?
        && state.child(&text).await?.is_some()
    {
        return Ok(());
    }
    let read = async {
        let named = json!({"expected_session_id": session});
        let read = "async_session_store.get_prompt_pin";
        let pin: Value = run.call_named(read, [key], named).await?;
        let check = "gateway.run_agent_cache:sanitize_prompt_pin";
        run.function::<Value>(check, [pin]).await
    };
    let Ok(pin) = except(read.await)? else {
        let key = str_of(key);
        tracing::debug!("Failed to read persisted prompt pin for {key}");
        return Ok(());
    };
    let Some(pin) = Dictionary::of(&pin) else {
        return Ok(());
    };
    let part = |name| pin.value(name);
    let state = run.part_of("_session_state", [key]).await?;
    let items = ["context_key", "context_prompt", "redact_pii"].map(part);
    let mut new = vec![(TEXT, json!(Tuple { items }))];
    let channel = format!("conversation.{CHANNEL}");
    if state.child(&channel).await?.is_none() {
        let items = ["channel_prompt", "parent_chat_id"].map(part);
        new.push((CHANNEL, json!(Tuple { items })));
    }
    set_in(&state, "conversation", &new).await
}

fn tuple(items: impl Serialize) -> Value {
    json!(Tuple { items })
}

/// The sum of all facts in the text about the chat. The disk keeps it, so it is the same as in Hermes.
async fn key_of(context: &Live<'_>, hides_names: bool) -> Done<String> {
    let source = context.part("source").await?;
    let app = source.child("platform").await?;
    let app = match &app {
        Some(app) if app.is_true().await? => app.field("value").await?,
        _ => Value::from(""),
    };
    let names = [
        "chat_id",
        "thread_id",
        "chat_type",
        "chat_name",
        "chat_topic",
        "user_name",
        "user_id",
        "guild_id",
        "parent_chat_id",
    ];
    let facts: Vec<Value> = fields(&source, &names).await?;
    let mut facts: Vec<String> = facts.iter().map(or_nothing).collect();
    let above = facts.split_off(7);
    let profile: Option<Value> = source.known_field("profile").await?;
    let loaded = async |name: &str| {
        let is_loaded = source.other(&format!("gateway.session:_{name}_tools_loaded"));
        let is_loaded = is_loaded.says("", NONE).await?;
        Done::Ok(if is_loaded { "1" } else { "0" })
    };
    let (mut places, mut discord, mut slack) = (tuple(NONE), "", "");
    if app == "discord" {
        discord = loaded("discord").await?;
        places = tuple([&above[0], &above[1], &facts[1], &facts[0]]);
    }
    if app == "slack" {
        slack = loaded("slack").await?;
    }
    let home = "hermes_constants:display_hermes_home";
    let home = context.made_by("builtins:str", [made(home, &NONE)]).await;
    let home = match except(home)?.ok().flatten() {
        Some(home) => home.field::<String>("").await?,
        None => String::new(),
    };
    let value = made("operator:attrgetter", &["value"]);
    let list = async |all: Value| -> Done<Vec<Value>> {
        let all = made("builtins:map", &(&value, all));
        context.function("builtins:list", [all]).await
    };
    let apps = json!(context.part("connected_platforms").await?);
    let apps = list(apps).await?;
    let homes = must(context.child("home_channels").await?)?;
    let home_apps = list(json!(homes)).await?;
    let mut home_chats = Vec::new();
    let rooms = homes.make("values", ()).await?;
    let rooms = must(rooms)?.items().await?;
    for (app, room) in home_apps.into_iter().zip(rooms) {
        let names = ["name", "chat_id"];
        let [name, chat] = attributes(&room, names).await?;
        home_chats.push(tuple((app, or_nothing(&name), or_nothing(&chat))));
    }
    let is_shared: Value = context.field("shared_multi_user_session").await?;
    let mut all = vec![app];
    all.extend(facts.into_iter().map(Value::from));
    all.extend([
        or_nothing(&profile.unwrap_or_default()).into(),
        is_true(&is_shared).into(),
        places,
        discord.into(),
        slack.into(),
        tuple(apps),
        tuple(home_chats),
        hides_names.into(),
        home.into(),
    ]);
    Ok(hex(repr(&tuple(all)).as_bytes()))
}
