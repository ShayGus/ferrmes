use super::{
    RelayChannel,
    context::Context,
    event::first,
    outbound::{declined, recipient_metadata, send_result},
};
use crate::{
    MessageEvent, ProcessingOutcome, Recipient, SendError, SendResult, Sent, python::truth,
};
use indexmap::IndexMap;
use serde_json::{Value, json};

fn turn(md: &Value) -> Option<String> {
    first(&[&md["message_id"], &md["reply_to_message_id"]])
}
fn anchor(md: &Value) -> Option<String> {
    first(&[&md["thread_ts"], &md["thread_id"]])
}
fn key(chat: &str, md: &Value) -> String {
    turn(md).map_or_else(
        || format!("{chat}:{}", anchor(md).unwrap_or_default()),
        |id| format!("{chat}:turn:{id}"),
    )
}
fn remember(map: &mut IndexMap<String, i64>, key: String, id: i64) {
    map.insert(key, id);
    if map.len() > 512 {
        map.shift_remove_index(0);
    }
}
struct Seal<'a> {
    context: &'a Context,
    key: String,
    id: i64,
    finished: bool,
}
impl Drop for Seal<'_> {
    fn drop(&mut self) {
        if !self.finished {
            let mut state = self.context.routing();
            if state.sealed.get(&self.key) == Some(&self.id) {
                state.sealed.shift_remove(&self.key);
                if !state.drafts.contains_key(&self.key) {
                    remember(&mut state.drafts, self.key.clone(), self.id);
                }
            }
        }
    }
}
fn failure(result: Value, fallback: &str) -> SendResult {
    send_result(result, None, true).map_err(|mut error| {
        if error.text.is_empty() {
            fallback.clone_into(&mut error.text);
        }
        error
    })
}

impl RelayChannel {
    pub(super) async fn react(&self, event: &MessageEvent, outcome: Option<ProcessingOutcome>) {
        let chat = &event.source.chat_id;
        let id = if event.message_id.is_empty() {
            event.source.message_id.as_deref().unwrap_or_default()
        } else {
            &event.message_id
        };
        if id.is_empty() || chat.is_empty() {
            return;
        }
        let route = self.context.route(chat);
        let platform = if event.source.platform == crate::Platform::Relay {
            route.platform.clone()
        } else {
            Some(event.source.platform.as_str().to_owned())
        };
        let desc = platform
            .as_deref()
            .and_then(|p| self.descriptor_for_platform(p))
            .unwrap_or_else(|| self.descriptor());
        if !desc.supports_op("react") {
            return;
        }
        let telegram = platform.as_deref().unwrap_or(&desc.platform) == "telegram";
        let mut metadata = json!({});
        route.scope(chat, &mut metadata, None);
        let mut action = json!({"op":"react","chat_id":chat,"message_id":id,"emoji":"👀","remove":outcome.is_some(),"metadata":metadata});
        self.request(action.clone(), platform.clone()).await;
        action["emoji"] = json!(match outcome {
            Some(ProcessingOutcome::Success) =>
                if telegram {
                    "👍"
                } else {
                    "✅"
                },
            Some(ProcessingOutcome::Failure) =>
                if telegram {
                    "👎"
                } else {
                    "❌"
                },
            _ => return,
        });
        action["remove"] = json!(false);
        self.request(action, platform).await;
    }
    #[must_use]
    pub fn supports_draft_streaming(&self, chat: &str) -> bool {
        let desc = self.descriptor_for_chat(chat);
        let mut hints = Value::Null;
        self.unfurl(
            self.context
                .route(chat)
                .platform
                .as_deref()
                .unwrap_or(&desc.platform),
            &mut hints,
        );
        desc.supports_draft_streaming && desc.supports_op("draft") && hints.is_null()
    }

    #[must_use]
    pub fn prefers_fresh_final_streaming(
        &self,
        content: &str,
        metadata: &Value,
        chat: Option<&str>,
    ) -> bool {
        let platform = chat
            .and_then(|id| self.context.route(id).platform)
            .or_else(|| metadata["platform"].as_str().map(str::to_owned))
            .unwrap_or_else(|| self.descriptor().platform);
        let mut hints = Value::Null;
        self.unfurl(&platform, &mut hints);
        (hints["unfurl_links"] == true || hints["unfurl_media"] == true)
            && [
                "http://", "https://", "<http:", "<https:", "](http:", "](https:",
            ]
            .iter()
            .any(|url| content.contains(url))
    }
    #[must_use]
    pub fn supports_native_task_cards(&self) -> bool {
        self.descriptor().supports_op("task_card")
    }
    #[must_use]
    pub fn native_task_card_destination_supported(&self, to: &Recipient, metadata: &Value) -> bool {
        if self.descriptor_for_chat(&to.chat_id).platform != "slack" {
            return true;
        }
        let md = recipient_metadata(to, metadata.clone());
        if !md["thread_id"].is_null() {
            return md["thread_id"].is_string();
        }
        md.get("thread_ts").map_or_else(
            || to.reply_to.as_ref().is_some_and(|s| !s.is_empty()),
            Value::is_string,
        )
    }
    /// Update the draft for this turn unless it has already been sealed.
    ///
    /// # Errors
    /// Returns an error if drafts are unavailable or the relay fails to confirm the update.
    pub async fn send_draft(
        &self,
        chat: &str,
        id: i64,
        content: &str,
        mut metadata: Value,
    ) -> SendResult {
        let desc = self.descriptor_for_chat(chat);
        if !self.supports_draft_streaming(chat) {
            return Err(SendError::new(
                "connector does not advertise the 'draft' relay op",
            ));
        }
        if !metadata.is_object() {
            metadata = json!({});
        }
        let key = key(chat, &metadata);
        {
            let mut state = self.context.routing();
            if state.sealed.get(&key) == Some(&id) {
                if !state.swallowed.contains_key(&key) {
                    remember(&mut state.swallowed, key.clone(), id);
                    tracing::warn!(target: super::ADAPTER_LOG, "relay: draft frame for {key} swallowed by post-seal tombstone (draft_id={id}) — expected for a straggler; a live stream freezing NOW means something sealed it mid-flight");
                }
                return Ok(Sent::default());
            }
            if desc.platform == "slack" {
                remember(&mut state.drafts, key.clone(), id);
            }
        }
        let route = self.context.route(chat);
        self.text_metadata(&route, chat, &mut metadata);
        let action = json!({"op":"draft","chat_id":chat,"draft_id":id,"content":content,"final":false,"metadata":metadata});
        let answer = self.request(action, route.platform).await;
        if truth(&answer["success"]) {
            return Ok(Sent::default());
        }
        let ambiguous = truth(&answer["ambiguous"]);
        if !ambiguous {
            let mut state = self.context.routing();
            if state.drafts.get(&key) == Some(&id) {
                state.drafts.shift_remove(&key);
            }
        }
        failure(
            answer,
            if ambiguous {
                "draft ack lost"
            } else {
                "draft failed"
            },
        )
    }

    /// Whether the stream is the message in this chat, and no message of its own comes at its end.
    #[must_use]
    pub fn stream_is_message(&self, chat: &str) -> bool {
        self.descriptor_for_chat(chat)
            .platform
            .eq_ignore_ascii_case("slack")
    }

    /// Seal the matching draft with the supplied content. No open draft is a success.
    ///
    /// # Errors
    /// Returns an error if the relay refuses the seal or fails to confirm it after a retry.
    pub async fn abandon_open_draft(
        &self,
        chat: &str,
        content: &str,
        metadata: Value,
    ) -> SendResult {
        let metadata = if metadata.is_object() {
            metadata
        } else {
            json!({})
        };
        self.seal_open_draft(chat, content, &metadata)
            .await
            .unwrap_or_else(|| Ok(Sent::default()))
    }

    pub(super) async fn absorb(
        &self,
        chat: &str,
        content: &str,
        md: &mut Value,
        target: Option<&str>,
    ) -> Option<SendResult> {
        if md
            .as_object_mut()?
            .remove("_interim_send")
            .is_some_and(|v| truth(&v))
        {
            return None;
        }
        if target.is_some_and(|p| p != self.descriptor_for_chat(chat).platform) {
            return None;
        }
        let result = self.seal_open_draft(chat, content, md).await?;
        if let Err(error) = &result {
            if error.raw_response.as_deref().is_some_and(declined) {
                tracing::warn!(
                    target: super::ADAPTER_LOG,
                    "relay draft seal DECLINED for {chat} — not falling back to a plain send (the destination is not approved for this connection)"
                );
            } else {
                tracing::warn!(target: super::ADAPTER_LOG, "relay seal failed ({error}); delivering turn-final as plain send");
                return None;
            }
        }
        Some(result)
    }

    async fn seal_open_draft(&self, chat: &str, content: &str, md: &Value) -> Option<SendResult> {
        let route = self.context.route(chat);
        let mut key = key(chat, md);
        let mut seal = {
            let mut state = self.context.routing();
            if !state.drafts.contains_key(&key) && turn(md).is_none() {
                let prefix = format!("{chat}:");
                let mut keys = state.drafts.keys().filter(|k| k.starts_with(&prefix));
                key = keys.next()?.clone();
                if keys.next().is_some() {
                    return None;
                }
                tracing::info!(target: super::ADAPTER_LOG, "relay: absorbing identity-less send into the single open stream {key} (single-open-stream fallback)");
            }
            let id = state.drafts.shift_remove(&key)?;
            remember(&mut state.sealed, key.clone(), id);
            Seal {
                context: &self.context,
                key,
                id,
                finished: false,
            }
        };
        let mut metadata = md.clone();
        self.text_metadata(&route, chat, &mut metadata);
        let action = json!({"op":"draft","chat_id":chat,"draft_id":seal.id,"content":content,"final":true,"metadata":metadata});
        for _ in 0..2 {
            let result = self.request(action.clone(), route.platform.clone()).await;
            if !truth(&result["ambiguous"]) {
                seal.finished = true;
                return Some(if truth(&result["success"]) {
                    send_result(result, None, false)
                } else {
                    failure(result, "draft seal failed")
                });
            }
            tracing::warn!(
                target: super::ADAPTER_LOG,
                "relay seal ack lost (ambiguous): {}",
                super::settings::text(&result["error"])
            );
        }
        seal.finished = true;
        Some(Err(SendError {
            raw_response: Some(Box::new(json!({"success":false,"ambiguous":true}))),
            ..SendError::new("draft seal ambiguous after retry (transport ack lost)")
        }))
    }
    /// Publish the current task list on the turn's native card.
    ///
    /// # Errors
    /// Returns an error if the connector lacks task cards or fails to confirm the update.
    pub async fn send_native_task_card_progress(
        &self,
        to: &Recipient,
        tasks: &[Value],
        metadata: Value,
    ) -> SendResult {
        self.card(to, Some(tasks), metadata).await
    }
    /// Stop progress updates on the turn's native task card.
    ///
    /// # Errors
    /// Returns an error if the connector lacks task cards or fails to confirm the stop.
    pub async fn stop_native_task_card_progress(
        &self,
        to: &Recipient,
        metadata: Value,
    ) -> SendResult {
        self.card(to, None, metadata).await
    }
    async fn card(&self, to: &Recipient, tasks: Option<&[Value]>, metadata: Value) -> SendResult {
        if !self.supports_native_task_cards() {
            return Err(SendError::new("connector does not advertise task_card"));
        }
        let mut md = recipient_metadata(to, metadata);
        let reply = to.reply_to.clone().filter(|s| !s.is_empty());
        if tasks.is_some()
            && md.get("thread_ts").is_none()
            && let Some(id) = &reply
        {
            md["thread_ts"] = json!(id);
        }
        let id = reply
            .or_else(|| turn(&md))
            .or_else(|| anchor(&md))
            .unwrap_or_else(|| "root".into());
        let route = self.context.route(&to.chat_id);
        route.scope(&to.chat_id, &mut md, None);
        let mut action = json!({"op":"task_card_stop","chat_id":to.chat_id,"card_id":format!("turn:{id}"),"metadata":md});
        if let Some(tasks) = tasks {
            action["op"] = json!("task_card");
            action["chunks"] = json!(tasks);
        }
        let result = self.request(action, route.platform).await;
        if tasks.is_some() {
            if truth(&result["success"]) {
                return Ok(Sent::default());
            }
            return failure(result, "task_card failed");
        }
        send_result(result, None, true)
    }
}

#[test]
fn hermes_relay_draft_fifo_drops_abandoned_turn() {
    let mut map = IndexMap::new();
    for id in 0..513 {
        remember(&mut map, id.to_string(), id);
    }
    assert_eq!(map.len(), 512);
    assert!(!map.contains_key("0"));
    assert_eq!(map.first().unwrap().1, &1);
}
