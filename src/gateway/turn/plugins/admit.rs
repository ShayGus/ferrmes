//! The message of a plugin goes into the queue of the chat, or to the app when the chat has no queue.

use serde_json::{Value, json};

use super::{super::tools::or_nothing, may::restored};
use crate::gateway::{
    access::{
        ask::{Done, is_a},
        steps::member,
    },
    python::{json_dumps_compact, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, is_true},
    },
};

/// The first part of the id of each message of a plugin.
pub(super) const PLUGIN: &str = "plugin";
const AUTHORITY: &str = "gateway.session_authorities:active_authority";
const MAY: &str = "gateway.run_plugin_injection:GatewayPluginInjectionMixin.\
                   _dispatch_plugin_message_injection.<locals>.<lambda>";

pub(in crate::gateway::turn) const RULES: &[Rule] = &[
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._dispatch_plugin_message_injection",
        |call| async { Box::pin(to_session(&Live::argument(call, "self"))).await }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._dispatch_plugin_origin_injection",
        |call| async { Box::pin(to_chat(&Live::argument(call, "self"))).await }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._dispatch_plugin_local_injection",
        |call| async {
            let run = Live::argument(call, "self");
            let [source, home] = ["source", "plugin_home"].map(Object::argument);
            let key = Object::argument("entry.session_key");
            let named = json!({"plugin_home": home, "plugin_id": Object::argument("plugin_id")});
            let live = run.make_named("_plugin_local_session", (&source, key), named);
            let Some(live) = live.await? else {
                return Ok(false);
            };
            let work = async {
                let source = live.child("source").await?;
                let adapter = run.make("_adapter_for_source", [&source]).await?;
                let entry = run.given("entry");
                let took = admit(&run, adapter.as_ref(), source.as_ref(), &entry).await?;
                Ok(took.is_some_and(|took| is_true(&took)))
            };
            run.within("_plugin_injection_scope", (&source, &home), work)
                .await
        }
    ),
    turn!(
        "gateway.run_plugin_injection:GatewayPluginInjectionMixin._admit_plugin_injection",
        |call| async { Box::pin(into_queue(&Live::argument(call, "self"))).await }
    ),
    inner!(MAY, |call, target: String| async {
        let run = Live::argument(call, "self");
        let source = [Object::argument("source")];
        let named = json!({"plugin_id": Object::argument("plugin_id"), "target": target});
        let may = "_plugin_injection_authorized";
        run.call_named::<Value>(may, source, named).await
    }),
];

/// Asks for the place of a message in the queue. `None` means that this chat has no queue.
async fn admit(
    run: &Live<'_>,
    adapter: Option<&Live<'_>>,
    source: Option<&Live<'_>>,
    entry: &Live<'_>,
) -> Done<Option<Value>> {
    let named = json!({
        "session_key": entry.field::<Value>("session_key").await?,
        "session_id": entry.field::<Value>("session_id").await?,
        "content": Object::argument("content"),
        "plugin_id": Object::argument("plugin_id"),
    });
    run.call_named("_admit_plugin_injection", (adapter, source), named)
        .await
}

/// The rules of the gateway decide again, because the plugin can hold an old chat.
async fn may_write(run: &Live<'_>, source: &Live<'_>, target: &str) -> Done<bool> {
    let known = json!({
        "self": run, "source": source, "plugin_id": Object::argument("plugin_id"), "target": target,
    });
    let decide = run.callback(MAY, known, &[]).await?;
    run.says("_authorize_source_prepared", (source, decide))
        .await
}

/// The message of a plugin, as an app gives a message of a person. It cannot give an order to the gateway.
async fn event_of<'a>(
    run: &Live<'a>,
    source: &Live<'_>,
    id: Option<&str>,
    metadata: Value,
) -> Done<Live<'a>> {
    let mut named = json!({
        "text": Object::argument("content"),
        "message_type": Object::name("gateway.platforms.event:MessageType.TEXT"),
        "source": source,
        "internal": true,
        "allow_gateway_control": false,
        "metadata": metadata,
    });
    if let Some(id) = id {
        named["message_id"] = id.into();
    }
    let new = run.other("gateway.run_plugin_injection:MessageEvent");
    new.part_of_named("", (), named).await
}

async fn to_session(run: &Live<'_>) -> Done<bool> {
    let accepting = "_plugin_injection_accepting";
    if !run.says(accepting, ()).await? {
        return Ok(false);
    }
    let [key, plugin] = ["session_key", "plugin_id"].map(Object::argument);
    let find = "async_session_store.lookup_by_session_key";
    let Some(entry) = run.make(find, [&key]).await? else {
        return Ok(false);
    };
    if entry.child("origin").await?.is_none() || !run.says(accepting, ()).await? {
        return Ok(false);
    }
    let home = Object::argument("plugin_home");
    let source = restored(run, &entry).await?;
    if member(&source, "platform").await? == "local" {
        let named = json!({
            "content": Object::argument("content"), "plugin_id": plugin, "plugin_home": home,
        });
        let send = "_dispatch_plugin_local_injection";
        let took: Value = run.call_named(send, (&source, &entry), named).await?;
        return Ok(is_true(&took));
    }
    let named = json!({"plugin_home": home, "plugin_id": plugin});
    let owned = "_plugin_messaging_session_owned";
    if !is_true(&run.call_named(owned, [&key], named).await?) {
        return Ok(false);
    }
    let name = str_of(&run.given("session_key").field("").await?);
    if !may_write(run, &source, &format!("session={name}")).await? {
        return Ok(false);
    }
    let Some(adapter) = run.make("_delivery_adapter_for", [&source]).await? else {
        return Ok(false);
    };
    let session: Value = entry.field("session_id").await?;
    let metadata = json!({
        "hermes_plugin_id": plugin,
        "hermes_plugin_injection": true,
        "gateway_session_key": key,
        "gateway_session_id": session,
        "gateway_session_strict": true,
    });
    let event = event_of(run, &source, None, metadata).await?;
    // Both ways below answer through this adapter.
    let prime = "gateway.run_plugin_injection:prime_revived_egress";
    run.function::<Value>(prime, (&adapter, &event)).await?;
    let work = async {
        let named = json!({
            "session_key": key,
            "session_id": session,
            "content": Object::argument("content"),
            "plugin_id": plugin,
        });
        let admit = "_admit_plugin_injection";
        let took: Option<Value> = run.call_named(admit, (&adapter, &source), named).await?;
        if took.is_none() {
            adapter.call::<Value>("handle_message", [&event]).await?;
        }
        Ok(took)
    };
    let took = run.within("_plugin_injection_scope", [&source], work);
    if let Some(took) = took.await? {
        return Ok(is_true(&took));
    }
    let plugin = str_of(&run.given("plugin_id").field("").await?);
    let session = str_of(&session);
    tracing::info!(
        "Plugin message injection dispatched: plugin={plugin} session={name} session_id={session}"
    );
    Ok(true)
}

async fn to_chat(run: &Live<'_>) -> Done<bool> {
    let source = run.given("source");
    let app = member(&source, "platform").await?;
    let chat = str_of(&source.field("chat_id").await?);
    let target = format!("origin={app}/{chat}");
    if !run.says("_plugin_injection_accepting", ()).await? {
        return Ok(false);
    }
    let Some(adapter) = run.make("_delivery_adapter_for", [&source]).await? else {
        tracing::warn!("Plugin message injection: adapter for {target} went away before dispatch");
        return Ok(false);
    };
    if !may_write(run, &source, &target).await? {
        return Ok(false);
    }
    let key: Value = run.call("_session_key_for_source", [&source]).await?;
    let plugin = str_of(&run.given("plugin_id").field("").await?);
    let work = async {
        if run.made_by(AUTHORITY, [run]).await?.is_some() {
            // The queue takes a plugin only in a chat where a person already wrote.
            let find = "async_session_store.lookup_by_session_key";
            let Some(entry) = run.make(find, [&key]).await? else {
                tracing::warn!(
                    "Plugin message injection refused: plugin={plugin} {target} has no session under the session \
                     authority yet"
                );
                return Ok(Some(false));
            };
            let named = json!({
                "session_key": key,
                "session_id": entry.field::<Value>("session_id").await?,
                "content": Object::argument("content"),
                "plugin_id": plugin,
            });
            let admit = "_admit_plugin_injection";
            let took: Value = run.call_named(admit, (&adapter, &source), named).await?;
            return Ok(Some(is_true(&took)));
        }
        let metadata = json!({
            "hermes_plugin_id": plugin,
            "hermes_plugin_injection": true,
            "gateway_session_key": key,
        });
        let event = event_of(run, &source, None, metadata).await?;
        adapter.call::<Value>("handle_message", [event]).await?;
        Ok(None)
    };
    let took = run.within("_plugin_injection_scope", [&source], work);
    if let Some(took) = took.await? {
        return Ok(took);
    }
    let key = str_of(&key);
    tracing::info!("Plugin message injection dispatched: plugin={plugin} {target} session={key}");
    Ok(true)
}

/// Writes the message into the queue of the chat. `None` means that this chat has no queue.
async fn into_queue(run: &Live<'_>) -> Done<Option<bool>> {
    let Some(owner) = run.made_by(AUTHORITY, [run]).await? else {
        return Ok(None);
    };
    let [plugin, key, session] =
        ["plugin_id", "session_key", "session_id"].map(|name| run.given(name));
    let plugin: Value = plugin.field("").await?;
    let key: Value = key.field("").await?;
    let session: Value = session.field("").await?;
    let number: String = run
        .other("uuid:uuid4")
        .part_of("", ())
        .await?
        .field("hex")
        .await?;
    let id = json_dumps_compact(&json!([PLUGIN, plugin, key, number]));
    let id = id.map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    let metadata = json!({"gateway_session_key": key, "gateway_session_id": session});
    let event = event_of(run, &run.given("source"), Some(&id), metadata).await?;
    let args = (Object::argument("adapter"), event, &id);
    let took = owner.call::<Value>("admit_automation", args).await;
    let [plugin, key, session] = [&plugin, &key, &session].map(str_of);
    if let Err(error) = took {
        let refused = "persistence.core.errors:AuthorityRefusal";
        if !is_a(run, &error, &[refused]).await? {
            return Err(error);
        }
        let why = or_nothing(error.field("reason"));
        let why = if why.is_empty() { error.text() } else { why };
        tracing::warn!(
            "Plugin message injection refused by the session authority: plugin={plugin} session={key} ({why})"
        );
        return Ok(Some(false));
    }
    tracing::info!(
        "Plugin message injection admitted: plugin={plugin} session={key} session_id={session}"
    );
    Ok(Some(true))
}
