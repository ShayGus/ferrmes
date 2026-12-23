//! The last answer of a turn goes into the list of `ledger.rs`, then to the chat, and the list gets the result.
//! It is all of `gateway/platforms/base_delivery_ledger.py` of Hermes.

use serde_json::{Value, json};

use super::{
    Result, caught,
    failures::{is_chat_gone, waits_for_connection},
    ledger,
    objects::{in_thread, in_thread_named, shown},
    python_text::{len, lstrip},
    values::{Text, is_true},
};
use crate::gateway::rules::{
    Call, HermesError, Rule,
    live::Live,
    values::{AnyText, Tuple},
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.platforms.base_delivery_ledger:ledger_bracket",
        &[],
        |call, metadata: Option<Value>, is_ephemeral_response: Value| async {
            let answer = Final::of(call, "text_content", metadata, is_ephemeral_response);
            let sending = answer.start().await?;
            let send = Live::argument(call, "send");
            let args = (&sending.to, &sending.id, &sending.metadata);
            let result = send.make("", args).await?;
            answer.end(sending, result).await
        }
    ),
    flow!(
        "gateway.platforms.base_delivery_ledger:send_ledgered_final",
        &[],
        |call,
         text_content: String,
         metadata: Option<Value>,
         reply_to: Value,
         is_ephemeral_response: Value| async {
            let answer = Final::of(call, "text_content", metadata, is_ephemeral_response);
            let sending = answer.start().await?;
            let to = &sending.to;
            let chat: Value = answer.event.field("source.chat_id").await?;
            let name: String = to.field("name").await?;
            let (size, shown) = (len(&text_content), shown(&chat));
            tracing::info!("[{name}] Sending response ({size} chars) to {shown}");
            if !sending.id.is_null() {
                // From now on, the list brings the answer back after a crash.
                let release = "_release_turn_marker";
                let _: Value = answer.adapter.call(release, [&answer.event]).await?;
            }
            let message = json!({
                "chat_id": chat,
                "content": text_content,
                "reply_to": reply_to,
                "metadata": sending.metadata,
            });
            let result = to.make_named("_send_with_retry", (), message).await?;
            let stop = "gateway.platforms.base_delivery_ledger:stop_reply_clock";
            let _: Value = to.function(stop, (to, chat, &result)).await?;
            answer.end(sending, result).await
        }
    ),
    flow!(
        "gateway.platforms.base_delivery_ledger:ledger_attempted",
        &[],
        |call, session_key: String, error: Value| async {
            let answer = Final::of(call, "text", None, false.into());
            let sending = answer.start().await?;
            let is_saved = is_true(&sending.id);
            if is_saved {
                tracing::warn!(
                    "Final for session {session_key} may not have landed; the delivery ledger redelivers it with the \
                     duplicate marker"
                );
            }
            let failed = json!({"success": false, "error": error});
            let result = Live::name(call, "gateway.platforms.base:SendResult");
            let result = result.make_named("", (), failed).await?;
            answer.end(sending, result).await?;
            Ok(is_saved)
        }
    ),
    flow!(
        "gateway.platforms.base_delivery_ledger:reply_is_private",
        &[],
        |call| is_private(
            Live::argument(call, "adapter"),
            Live::argument(call, "event")
        )
    ),
    flow!(
        "gateway.platforms.base_delivery_ledger:record_final_obligation",
        &[],
        |call,
         session_key: String,
         text_content: String,
         is_ephemeral_response: Value,
         routing_metadata: Value| async {
            let adapter = Live::argument(call, "adapter");
            let event = Live::argument(call, "event");
            if is_true(&is_ephemeral_response)
                || is_private(adapter.clone(), event.clone()).await?
                || is_command(&adapter, &event).await?
            {
                return Ok(None);
            }
            let saved = save(call, &session_key, &text_content, routing_metadata).await;
            Ok(caught(saved)?.unwrap_or_else(|_| {
                tracing::debug!("delivery ledger record failed");
                None
            }))
        }
    ),
    flow!(
        "gateway.platforms.base_delivery_ledger:finalize_final_obligation",
        &[],
        |call, obligation_id: Value| async {
            if caught(note_result(call, &obligation_id).await)?.is_err() {
                tracing::debug!("delivery ledger update failed");
            }
            Ok(())
        }
    ),
];

/// The last answer of a turn.
struct Final<'a> {
    call: &'a Call,
    adapter: Live<'a>,
    event: Live<'a>,
    /// The argument with the text.
    text: &'static str,
    metadata: Value,
    is_ephemeral: Value,
}

impl<'a> Final<'a> {
    fn of(
        call: &'a Call,
        text: &'static str,
        metadata: Option<Value>,
        is_ephemeral: Value,
    ) -> Self {
        Self {
            call,
            adapter: Live::argument(call, "adapter"),
            event: Live::argument(call, "event"),
            text,
            metadata: metadata.filter(is_true).unwrap_or_else(|| json!({})),
            is_ephemeral,
        }
    }

    /// Writes the answer into the list, before it goes out.
    async fn start(&self) -> Result<Sending<'a>> {
        let source = self.event.part("source").await?;
        let to = self
            .adapter
            .part_of("_final_delivery_adapter", [&source])
            .await?;
        let metadata = to
            .part_of("_final_delivery_metadata", (source, &self.metadata))
            .await?;
        let text = Live::argument(self.call, self.text);
        let session = Live::argument(self.call, "session_key");
        let answer = (&self.event, session, text, &to, &self.is_ephemeral);
        let named = json!({"routing_metadata": metadata});
        let id = self
            .adapter
            .call_named("_record_delivery_obligation", answer, named)
            .await?;
        Ok(Sending { to, id, metadata })
    }

    /// Writes the result into the list. Returns it with the adapter that sent the answer.
    async fn end(
        &self,
        sending: Sending<'a>,
        result: Option<Live<'a>>,
    ) -> Result<Tuple<(Option<Live<'a>>, Live<'a>)>> {
        let Sending { to, id, .. } = sending;
        if !id.is_null() {
            let args = (id, &result, &self.event, &to);
            let end = "_finalize_delivery_obligation";
            let _: Value = self.adapter.call(end, args).await?;
        }
        Ok(Tuple {
            items: (result, to),
        })
    }
}

/// An answer that goes out now.
struct Sending<'a> {
    /// The adapter of this moment, because the bot can have a new connection since the question.
    to: Live<'a>,
    /// The name of the answer in the list. `None` when the list does not have it.
    id: Value,
    metadata: Live<'a>,
}

/// Whether only the person who wrote sees the answer, in a way that ends with this program. Then nothing can send it
/// again later.
async fn is_private(adapter: Live<'_>, event: Live<'_>) -> Result<bool> {
    if let Some(Value::Bool(is_private)) = event.known_field("_reply_private").await? {
        return Ok(is_private);
    }
    let check = async {
        Ok(match adapter.child("reply_is_private").await? {
            Some(check) => is_true(&check.call("", json!([event])).await?),
            None => false,
        })
    };
    if let Ok(is_private) = caught(check.await)? {
        return Ok(is_private);
    }
    let name: String = adapter.field("__class__.__name__").await?;
    tracing::warn!("{name}.reply_is_private failed; this turn gets no restart recovery");
    Ok(true)
}

async fn is_command(adapter: &Live<'_>, event: &Live<'_>) -> Result<bool> {
    let AnyText(text) = event.field("text").await?;
    let AnyText(prefix) = adapter.field("typed_command_prefix").await?;
    let prefix = if prefix.is_empty() { "!" } else { &prefix };
    let text = lstrip(&text);
    Ok(text.starts_with('/') || text.starts_with(prefix))
}

/// Writes the answer into the list. Returns its name there.
async fn save(call: &Call, session: &str, answer: &str, metadata: Value) -> Result<Option<String>> {
    let is_on: Value = in_thread(call, "gateway.delivery_ledger:ledger_enabled", json!([])).await?;
    if !is_true(&is_on) {
        return Ok(None);
    }
    let event = Live::argument(call, "event");
    // After several messages in a row, the answer belongs to the last one.
    let message = match event.known_field("ledger_message_id").await? {
        Some(message) => message,
        None => event.known_field("message_id").await?.unwrap_or_default(),
    };
    let AnyText(message) = message;
    let id = ledger::id(session, &message, answer);
    let platform: Option<Value> = event.known_field("source.platform.value").await?;
    let platform = match platform {
        Some(platform) => platform,
        None => event.field("source.platform").await?,
    };
    let platform: Text = serde_json::from_value(platform)
        .map_err(|error| HermesError::new("builtins:TypeError", error.to_string()))?;
    let profile = Live::argument(call, "delivery_adapter");
    let profile: Option<Value> = profile.known_field("_owner_profile").await?;
    let entry = json!({
        "obligation_id": id,
        "session_key": session,
        "platform": platform.0,
        "chat_id": event.field::<Value>("source.chat_id").await?,
        "thread_id": event.known_field::<Value>("source.thread_id").await?,
        "content": answer,
        "adapter_profile": profile,
        "routing_metadata": metadata,
    });
    let name = "gateway.delivery_ledger:record_obligation";
    let _: Value = in_thread_named(call, name, json!([]), entry).await?;
    let name = "gateway.delivery_ledger:mark_attempting";
    let _: Value = in_thread(call, name, json!([id])).await?;
    Ok(Some(id))
}

/// Writes into the list whether the chat got the answer. When not, it goes out again later.
async fn note_result(call: &Call, id: &Value) -> Result<()> {
    let result = Live::argument(call, "result");
    let is_sent = result.known_field("success").await?;
    if is_sent.is_some_and(|is_sent: Value| is_true(&is_sent)) {
        let name = "gateway.delivery_ledger:mark_delivered";
        return in_thread::<Value>(call, name, json!([id])).await.map(drop);
    }
    let AnyText(error) = result.known_field("error").await?.unwrap_or_default();
    let name = "gateway.delivery_ledger:mark_failed";
    let _: Value = in_thread(call, name, json!([id, error])).await?;
    let adapter = Live::argument(call, "adapter");
    let old = Live::argument(call, "delivery_adapter");
    let event = Live::argument(call, "event");
    let is_waiting = waits_for_connection(&error);
    let method = if is_waiting {
        // The new connection can be there already. Its own look at the list came before this error.
        let source = event.part("source").await?;
        let new = adapter
            .part_of("_final_delivery_adapter", json!([source]))
            .await?;
        if new.same(&old).await? {
            return Ok(());
        }
        "_redeliver_failed_obligations_for_platform"
    } else if is_chat_gone(&error).is_none() {
        "_schedule_flood_redelivery"
    } else {
        return Ok(());
    };
    let Some(runner) = adapter.child("gateway_runner").await? else {
        return Ok(());
    };
    if let Some(again) = runner.method(method).await? {
        let profile: Option<Value> = old.known_field("_owner_profile").await?;
        let named = json!({"profile": profile});
        let args = json!([event.part("source.platform").await?]);
        let _: Value = again.call_named("", args, named).await?;
    }
    Ok(())
}
