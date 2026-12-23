//! The mark of a turn that runs. After a restart Hermes finds the mark and does the turn again. It is a part of
//! `gateway/run_inbound.py` of Hermes.

use serde_json::{Value, json};

use super::{
    adapters::{Gateway, flag, text},
    ask::{Done, except},
};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Truth, is_true},
};

/// Only this program knows them. They must not go to a chat or into the saved conversation.
const KEY: &str = "_gateway_active_turn_session_key";
const TOKEN: &str = "_gateway_active_turn_token";

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.run_inbound:GatewayInboundMixin._reply_is_private",
        &[],
        |call| {
            let event = Live::optional(&call, "event");
            is_private(&Gateway::of(&call), event.as_ref()).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._running_turn_reply_is_private",
        &[],
        |call| {
            let gateway = Gateway::of(&call);
            running_is_private(&gateway, &call.get("session_key")?).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._mark_durable_active_turn",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            mark(&Gateway::of(&call), &event, &call.get("session_key")?).await
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._clear_durable_active_turn",
        &[],
        |call| {
            let event = Live::argument(&call, "event");
            let done = clear(&Gateway::of(&call), &event).await;
            forget(&event).await.and(done)
        }
    ),
    function!(
        "gateway.run_inbound:GatewayInboundMixin._echo_stt_transcripts",
        &[],
        |call| {
            let bot = Live::argument(&call, "adapter");
            let what: String = call.get("log_context")?;
            echo(&bot, call.get("transcripts")?, &what).await
        }
    ),
];

/// Whether only this program can send the answer, for example into a private window of the chat. Then nobody can do
/// the turn again after a restart.
async fn is_private(gateway: &Gateway<'_>, event: Option<&Live<'_>>) -> Done<Value> {
    let source = match event {
        Some(event) => event.child("source").await?,
        None => None,
    };
    let find = "_delivery_adapter_for";
    let bot = gateway.this.make(find, [source]).await?;
    let ask = gateway.name("gateway.run_inbound:reply_is_private");
    ask.call("", (bot, event)).await
}

async fn running_is_private(gateway: &Gateway<'_>, key: &Value) -> Done<Value> {
    let Some(state) = gateway.state(key).await? else {
        return Ok(false.into());
    };
    let turn = state.part("turn").await?;
    let event = turn.make("running_event", ()).await?;
    gateway.this.call("_reply_is_private", [event]).await
}

async fn mark(gateway: &Gateway<'_>, event: &Live<'_>, key: &Value) -> Done<bool> {
    let Truth(is_private) = gateway.this.call("_reply_is_private", [event]).await?;
    if is_private {
        return Ok(false);
    }
    let write = "async_session_store.mark_turn_active";
    let token = match except(gateway.this.call::<Value>(write, [key]).await)? {
        Ok(token) => token,
        Err(error) => {
            let key = text(event, key).await?;
            let error = error.text();
            tracing::warn!("Could not persist active-turn marker for {key}: {error}");
            return Ok(false);
        }
    };
    if !is_true(&token) {
        return Ok(false);
    }
    event.set(KEY, key).await?;
    event.set(TOKEN, token).await?;
    Ok(true)
}

/// Takes the mark away. It tries three times, and an old mark has a time limit. So a mistake does not stop the end of
/// the turn.
async fn clear(gateway: &Gateway<'_>, event: &Live<'_>) -> Done<bool> {
    let key: Value = event.known_field(KEY).await?.unwrap_or_default();
    let token: Value = event.known_field(TOKEN).await?.unwrap_or_default();
    if !is_true(&key) || !is_true(&token) {
        return Ok(false);
    }
    let shown = text(event, &key).await?;
    let mut last = String::new();
    for attempt in 1..=3 {
        let remove = "async_session_store.clear_turn_active";
        match except(gateway.this.call(remove, (&key, &token)).await)? {
            Ok(Truth(is_done)) => return Ok(is_done),
            Err(error) => last = error.text(),
        }
        if attempt < 3 {
            tracing::debug!(
                "Retrying active-turn marker cleanup for {shown} ({attempt}/3): {last}"
            );
        }
    }
    tracing::warn!("Could not clear active-turn marker for {shown} after 3 attempts: {last}");
    Ok(false)
}

async fn forget(event: &Live<'_>) -> Done<()> {
    for name in [KEY, TOKEN] {
        let is_there: bool = event.function("builtins:hasattr", (event, name)).await?;
        if is_there {
            event.call::<Value>("__delattr__", [name]).await?;
        }
    }
    Ok(())
}

/// Shows the person the words that Hermes understood in a voice message. Returns the number of the sent texts.
async fn echo(bot: &Live<'_>, heard: Vec<Value>, what: &str) -> Done<u64> {
    let source = bot.given("source");
    let may_tell = "gateway.bot_peer_notices:automatic_notices_allowed";
    let Truth(may_tell) = bot.function(may_tell, [&source]).await?;
    let mut count = 0;
    if !may_tell {
        return Ok(count);
    }
    for words in heard {
        let work = async {
            let say = bot.other("gateway.run_inbound:t");
            let named = json!({"text": words});
            let chat: Value = source.field("chat_id").await?;
            let shown = say.call_named::<Value>("", ["gateway.voice.transcript_echo_short"], named);
            let named = json!({"metadata": bot.given("metadata")});
            bot.make_named("send", (chat, shown.await?), named).await
        };
        let answer = match except(work.await)? {
            Ok(answer) => answer,
            Err(error) => {
                let error = error.text();
                tracing::debug!("{what} echo failed (non-fatal): {error}");
                continue;
            }
        };
        let mut reason = Value::Null;
        if let Some(answer) = &answer {
            if flag(answer, "success").await? {
                count += 1;
                continue;
            }
            reason = answer.known_field("error").await?.unwrap_or_default();
        }
        let reason = text(bot, &reason).await?;
        tracing::debug!("{what} echo refused: {reason}");
    }
    Ok(count)
}
