//! Messages that the bot sends to LINE. The first answer to a message is free, and each other message counts.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE,
    words::{MOST_MESSAGES, is_on_the_way, messages},
};
use crate::gateway::{
    apps::things::{failed, result},
    commands::{
        function,
        loose::Float,
        step::{Step, except},
    },
    python::{is_true, str_of},
    rules::{HermesError, Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!("plugins.platforms.line.adapter:LineAdapter.send", |call| {
        let (chat, text): (Value, Option<String>) = (call.get("chat_id")?, call.get("content")?);
        let metadata: Option<Map<String, Value>> = call.get("metadata")?;
        send(
            &Live::argument(&call, "self"),
            &chat,
            &text.unwrap_or_default(),
            &metadata.unwrap_or_default(),
        )
        .await
    }),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._send_text_chunks",
        |call| {
            let (chat, text): (Value, Option<String>) =
                (call.get("chat_id")?, call.get("content")?);
            let must_push: bool = call.get("force_push")?;
            let me = Live::argument(&call, "self");
            as_text(&me, &chat, &text.unwrap_or_default(), must_push).await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._consume_reply_token",
        |call| {
            let chat: Value = call.get("chat_id")?;
            let me = Live::argument(&call, "self");
            async {
                let kept: Option<Tuple<(Value, Float)>> =
                    me.call("_reply_tokens.pop", (chat, Value::Null)).await?;
                if let Some(Tuple {
                    items: (token, end),
                }) = kept
                    && is_true(&token)
                {
                    let now: Float = me.function(&format!("{HERE}time.time"), ()).await?;
                    if now.0 < end.0 {
                        return Ok(json!({"$tuple": [token, true]}));
                    }
                }
                Step::Ok(json!({"$tuple": ["", false]}))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter.send_typing",
        |call| {
            let chat: Value = call.get("chat_id")?;
            let me = Live::argument(&call, "self");
            async {
                if is_true(&chat) && is_connected(&me).await? {
                    me.call::<IgnoredAny>("_client.loading", [chat]).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter.interrupt_session_activity",
        |call| {
            let chat: Value = call.get("chat_id")?;
            let me = Live::argument(&call, "self");
            async {
                let base = "BasePlatformAdapter.interrupt_session_activity";
                let args = (&me, me.given("session_key"), &chat);
                me.function::<IgnoredAny>(&format!("{HERE}{base}"), args)
                    .await?;
                let button: Value = me.call("_pending_buttons.pop", (chat, Value::Null)).await?;
                if is_true(&button) {
                    // The button must not wait for an answer that never comes.
                    let args = (button, me.given("self.interrupted_text"));
                    me.call::<IgnoredAny>("_cache.set_error", args).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.line.adapter:LineAdapter._send_messages",
        |call| {
            let (chat, messages): (Value, Vec<Value>) =
                (call.get("chat_id")?, call.get("messages")?);
            let (must_push, is_text): (bool, bool) = (call.get("force_push")?, call.get("text")?);
            let me = Live::argument(&call, "self");
            deliver(&me, &chat, &messages, must_push, is_text).await
        }
    ),
];

const NOT_CONNECTED: &str = "LINE adapter not connected";

pub(super) async fn is_connected(me: &Live<'_>) -> Step<bool> {
    me.function("builtins:bool", [me.given("self._client")])
        .await
}

/// Sends a text. When a button waits in the chat, the answer stays here until the person presses it.
async fn send(
    me: &Live<'_>,
    chat: &Value,
    text: &str,
    metadata: &Map<String, Value>,
) -> Step<Value> {
    if !is_connected(me).await? {
        return Ok(failed(NOT_CONNECTED));
    }
    let button: Value = me.call("_pending_buttons.get", [chat]).await?;
    if is_true(&button) && !is_on_the_way(text, metadata) {
        if let Some(entry) = me.make("_cache.get", [&button]).await?
            && entry.field::<String>("state.name").await? == "PENDING"
        {
            me.call::<IgnoredAny>("_cache.set_ready", (&button, text))
                .await?;
            return Ok(result(json!({"success": true, "message_id": button})));
        }
        // The button is dead, so an answer behind it would be lost.
        me.call::<IgnoredAny>("_pending_buttons.pop", (chat, Value::Null))
            .await?;
    }
    as_text(me, chat, text, false).await
}

async fn as_text(me: &Live<'_>, chat: &Value, text: &str, must_push: bool) -> Step<Value> {
    let named = json!({"force_push": must_push, "text": true});
    me.part_of_named("_send_messages", (chat, messages(text)), named)
        .await
        .map(|sent| json!(sent))
}

/// The text of a problem. The text of the library can have the address of the proxy with a password in it.
async fn shown(me: &Live<'_>, error: &HermesError) -> Step<String> {
    let trusts: Value = me.function(&format!("{HERE}gateway_trust_env"), ()).await?;
    let ways: Value = me
        .other(&format!("{HERE}env_proxy_for_redaction"))
        .call_named(
            "",
            [me.other(&format!("{HERE}LINE_PUSH_URL"))],
            json!({"trust_env": trusts}),
        )
        .await?;
    let problem: Value = me
        .function(&format!("{HERE}describe_proxy_error"), (error, ways))
        .await?;
    Ok(if is_true(&problem) {
        str_of(&problem)
    } else {
        error.text()
    })
}

/// Sends messages, five in each call. The first call uses the free answer when there is one.
async fn deliver(
    me: &Live<'_>,
    chat: &Value,
    messages: &[Value],
    must_push: bool,
    is_text: bool,
) -> Step<Value> {
    if !is_connected(me).await? {
        return Ok(failed(NOT_CONNECTED));
    }
    let mut calls = messages.chunks(MOST_MESSAGES);
    let Some(first) = calls.next() else {
        return Ok(result(json!({"success": true, "message_id": null})));
    };
    let free: Tuple<(Value, bool)> = me.call("_consume_reply_token", [chat]).await?;
    let (token, is_free) = free.items;
    let mut rest = vec![(true, first)];
    rest.extend(calls.map(|call| (false, call)));
    if is_free && !must_push {
        let sent = me.call::<IgnoredAny>("_client.reply", (&token, first));
        match except(sent.await)? {
            Ok(_) if is_text => {
                return Ok(result(json!({"success": true, "message_id": token})));
            }
            Ok(_) => {
                rest.remove(0);
            }
            Err(error) => tracing::info!(
                "LINE: reply token rejected ({}); falling back to push",
                error.text()
            ),
        }
    }
    for (is_first, call) in rest {
        let sent = me.call::<IgnoredAny>("_client.push", (chat, call)).await;
        if let Err(error) = except(sent)? {
            let shown = shown(me, &error).await?;
            if !is_first {
                tracing::warn!("LINE: push for follow-up batch failed: {shown}");
            } else if is_text {
                tracing::error!("LINE: push send failed: {shown}");
            }
            return Ok(failed(&shown));
        }
    }
    Ok(result(json!({"success": true, "message_id": null})))
}
