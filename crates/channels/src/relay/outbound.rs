//! Outbound routing and chat-specific hints. A send can supply a logical
//! destination explicitly without changing the last inbound route for a chat.

use super::{
    RelayChannel,
    context::Route,
    event::optional,
    settings::{flag, nonempty, text},
};
use crate::{
    DeliveryIds, Recipient, SendError, SendResult, Sent, SessionSource,
    python::{strip, truth},
};
use serde_json::{Value, json};

pub(super) fn recipient_metadata(to: &Recipient, metadata: Value) -> Value {
    let mut all = to.metadata.clone();
    if let Value::Object(own) = metadata {
        all.extend(own);
    }
    let mut add = |name: &str, value: Value| {
        if !all.contains_key(name) {
            all.insert(name.to_owned(), value);
        }
    };
    if let Some(thread) = &to.thread_id {
        add("thread_id", json!(thread));
    }
    if to.notify == Some(true) {
        add("notify", json!(true));
    }
    if let Some(route) = &to.telegram {
        if route.dm_topic_reply_fallback {
            add("telegram_dm_topic_reply_fallback", json!(true));
        }
        if let Some(topic) = &route.direct_messages_topic_id {
            add("direct_messages_topic_id", json!(topic));
        }
        if let Some(message) = &route.reply_to_message_id {
            add("telegram_reply_to_message_id", json!(message));
        }
        if route.expect_edits {
            add("expect_edits", json!(true));
        }
    }
    all.into()
}

pub(super) fn send_result(result: Value, default_id: Option<&str>, raw: bool) -> SendResult {
    let id = optional(&result["message_id"]);
    let id = if id.as_deref().is_none_or(str::is_empty) && default_id.is_some() {
        default_id.map(String::from)
    } else {
        id
    };
    if truth(&result["success"]) {
        return Ok(Sent {
            message_id: id,
            raw_response: raw.then(|| Box::new(result)),
            ..Sent::default()
        });
    }
    let mut error = SendError::new(if declined(&result) && !truth(&result["error"]) {
        "relay egress declined".into()
    } else {
        text(&result["error"])
    });
    if id.is_some() {
        error.ids = Some(Box::new(DeliveryIds {
            message_id: id,
            continuation_message_ids: Vec::new(),
        }));
    }
    error.raw_response = raw.then(|| Box::new(result));
    Err(error)
}

pub(super) fn unsupported(platform: &str) -> SendError {
    SendError::new(format!("relay does not front platform {platform}"))
}

fn anchored(metadata: &Value) -> bool {
    truth(&metadata["thread_id"]) || truth(&metadata["thread_ts"])
}

fn profile(session_key: &str) -> Option<&str> {
    let mut slots = session_key.split(':');
    if slots.next()? != "agent" {
        return None;
    }
    match slots.next()? {
        "" | "main" | "default" => None,
        "main~" => Some("main"),
        name => Some(name),
    }
}

impl RelayChannel {
    /// What goes to the connector with a message for this place.
    #[must_use]
    pub fn metadata(to: &Recipient) -> Value {
        recipient_metadata(to, json!({}))
    }

    /// The place of the last answer of a turn. It names the person of that turn, because somebody else can have written
    /// in the chat since then (`_final_delivery_metadata`).
    #[must_use]
    pub fn answer_place(&self, source: &SessionSource, mut to: Recipient) -> Recipient {
        let relay = source.relay.as_ref();
        for (name, id) in [
            ("scope_id", relay.and_then(|relay| relay.scope_id.as_ref())),
            ("user_id", source.user_id.as_ref()),
            ("profile", relay.and_then(|relay| relay.profile.as_ref())),
        ] {
            if let Some(id) = id.filter(|id| !id.is_empty()) {
                let slot = to.metadata.entry(name);
                slot.or_insert_with(|| id.as_str().into());
            }
        }
        let route = self.context.route(&to.chat_id);
        let mut metadata = Value::Object(to.metadata);
        route.scope(&to.chat_id, &mut metadata, None);
        to.metadata = metadata.as_object().cloned().unwrap_or_default();
        to
    }

    fn format_hints(&self, metadata: &mut Value, platform: &str, supported: bool) {
        if !supported || metadata.get("format_hints").is_some() {
            return;
        }
        let settings = self.context.settings.extra(&platform.to_lowercase());
        let mut hints = json!({});
        for option in ["rich_blocks", "markdown_blocks"] {
            if flag(&settings[option], false) {
                hints[option] = Value::Bool(true);
            }
        }
        if truth(&hints) {
            metadata["format_hints"] = hints;
        }
    }

    pub(super) fn text_metadata(&self, route: &Route, chat: &str, metadata: &mut Value) {
        let descriptor = self.descriptor_for_chat(chat);
        let platform = route.platform.as_deref().unwrap_or(&descriptor.platform);
        self.format_hints(metadata, platform, descriptor.supports_block_formatting);
        route.scope(chat, metadata, None);
    }

    pub(super) fn unfurl(&self, platform: &str, metadata: &mut Value) {
        if !platform.eq_ignore_ascii_case("slack") {
            return;
        }
        let settings = self.context.settings.extra("slack");
        for key in ["unfurl_links", "unfurl_media"] {
            let value = &settings[key];
            if let Some(flag) = value.as_bool() {
                metadata[key] = json!(flag);
            } else if let Some(s) = value.as_str() {
                match strip(s).to_ascii_lowercase().as_str() {
                    "1" | "true" | "yes" | "on" => metadata[key] = Value::Bool(true),
                    "0" | "false" | "no" | "off" => metadata[key] = Value::Bool(false),
                    _ => {}
                }
            }
        }
    }

    pub(super) fn slack_reply<'a>(
        &self,
        route: &Route,
        to: &'a Recipient,
        metadata: &mut Value,
    ) -> Option<&'a str> {
        let mut reply = to.reply_to.as_deref();
        if let Some(id) = reply
            && route.is_slack()
            && !anchored(metadata)
        {
            if route.slack_dm()
                && !flag(
                    &self.context.settings.extra("slack")["reply_in_thread"],
                    true,
                )
            {
                reply = None;
                if let Some(map) = metadata.as_object_mut() {
                    map.remove("reply_to_message_id");
                }
            } else {
                metadata["thread_id"] = json!(id);
            }
        }
        if let Some(platform) = &route.platform {
            self.unfurl(platform, metadata);
        } else {
            self.unfurl(&self.descriptor().platform, metadata);
        }
        reply
    }

    /// Send with a platform-specific metadata dictionary.
    ///
    /// # Errors
    /// Returns the connector's refusal or the transport outcome.
    pub async fn send_with_metadata(
        &self,
        to: &Recipient,
        content: &str,
        metadata: Value,
    ) -> SendResult {
        let mut metadata = recipient_metadata(to, metadata);
        if let Some(fields) = metadata.as_object_mut()
            && let Some(platform) = fields.remove("_relay_logical_platform").filter(truth)
        {
            return self
                .send_for_platform(&text(&platform), to, content, metadata, false)
                .await;
        }
        let chat = &to.chat_id;
        if let Some(result) = self.absorb(chat, content, &mut metadata, None).await {
            return result;
        }
        let route = self.context.route(chat);
        let reply = self.slack_reply(&route, to, &mut metadata);
        self.text_metadata(&route, chat, &mut metadata);
        let action = json!({"op":"send","chat_id":chat,"content":content,"reply_to":reply,"metadata":metadata});
        let result = self.request(action, route.platform).await;
        if truth(&result["thread_id"]) && truth(&result["auto_thread_name"]) {
            let mut state = self.context.routing();
            state.threads.insert(
                chat.clone(),
                (
                    text(&result["thread_id"]),
                    text(&result["auto_thread_name"]),
                ),
            );
            if state.threads.len() > 256 {
                state.threads.shift_remove_index(0);
            }
        }
        let mut state = self.context.routing();
        if let Some(waiter) = state.waiters.remove(chat) {
            waiter.send_replace(state.threads.get(chat).cloned());
        }
        send_result(result, None, false)
    }

    pub async fn wait_for_auto_thread_info(
        &self,
        chat: &str,
        timeout: std::time::Duration,
    ) -> Option<(String, String)> {
        let mut receiver = {
            let mut state = self.context.routing();
            if let Some(info) = state.threads.get(chat) {
                return Some(info.clone());
            }
            state.waiters.retain(|_, tx| tx.receiver_count() > 0);
            state
                .waiters
                .entry(chat.to_owned())
                .or_insert_with(|| tokio::sync::watch::Sender::new(None))
                .subscribe()
        };
        tokio::time::timeout(timeout, receiver.changed())
            .await
            .ok()?
            .ok()?;
        receiver.borrow_and_update().clone()
    }

    pub async fn create_thread(&self, chat: &str, name: &str) -> Option<String> {
        if !self.descriptor_for_chat(chat).supports_op("thread_create") {
            return None;
        }
        let route = self.context.route(chat);
        let mut md = json!({});
        route.scope(chat, &mut md, None);
        let name = if name.trim().is_empty() {
            "handoff"
        } else {
            name.trim()
        };
        let result=self.request(json!({"op":"thread_create","chat_id":chat,"metadata":md,"thread_name":crate::text::first_characters(name,100)}),route.platform).await;
        if !truth(&result["success"]) {
            return None;
        }
        optional(&result["thread_id"])
            .filter(|s| !s.is_empty())
            .or_else(|| optional(&result["message_id"]))
    }

    pub async fn rename_thread(
        &self,
        thread: &str,
        name: &str,
        current: Option<&str>,
        created: bool,
        parent: Option<&str>,
    ) -> bool {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        let chat = parent.filter(|s| !s.is_empty()).unwrap_or(thread);
        if name.is_empty()
            || thread.is_empty()
            || !self.descriptor_for_chat(chat).supports_op("thread_rename")
        {
            return false;
        }
        let route = self.context.route(chat);
        let mut md = json!({});
        route.scope(chat, &mut md, None);
        let mut action = json!({"op":"thread_rename","chat_id":chat,"message_id":thread,"metadata":md,"thread_name":crate::text::first_characters(&name,100)});
        if created {
            action["only_if_connector_created"] = json!(true);
        } else if let Some(current) = current {
            action["only_if_current_name"] = json!(current);
        }
        truth(
            &self
                .request(
                    action,
                    route
                        .platform
                        .or_else(|| self.context.route(thread).platform),
                )
                .await["success"],
        )
    }

    /// A replay already carries the scope captured on its original delivery.
    ///
    /// # Errors
    /// An unknown logical platform fails before any frame is written.
    pub async fn send_for_platform(
        &self,
        platform: &str,
        to: &Recipient,
        content: &str,
        metadata: Value,
        replay: bool,
    ) -> SendResult {
        if !self.fronts_platform(platform) {
            return Err(unsupported(platform));
        }
        let mut metadata = recipient_metadata(to, metadata);
        if replay {
            if let Some(fields) = metadata.as_object_mut() {
                fields.remove("_interim_send");
            }
        } else if let Some(result) = self
            .absorb(&to.chat_id, content, &mut metadata, Some(platform))
            .await
        {
            return result;
        }
        self.unfurl(platform, &mut metadata);
        let descriptor = self
            .descriptor_for_platform(platform)
            .unwrap_or_else(|| self.descriptor());
        self.format_hints(
            &mut metadata,
            platform,
            descriptor.platform == platform && descriptor.supports_block_formatting,
        );
        if !replay {
            self.context
                .route(&to.chat_id)
                .scope(&to.chat_id, &mut metadata, Some(platform));
        }
        let action = json!({"op":"send","chat_id":to.chat_id,"content":content,"reply_to":to.reply_to,"metadata":metadata});
        send_result(
            self.request(action, Some(platform.to_owned())).await,
            None,
            true,
        )
    }

    /// # Errors
    /// Returns a refused edit or a transport failure along with the original id.
    pub async fn edit_with_metadata(
        &self,
        chat: &str,
        message_id: &str,
        content: &str,
        mut metadata: Value,
    ) -> SendResult {
        if !metadata.is_object() {
            metadata = json!({});
        }
        let route = self.context.route(chat);
        self.text_metadata(&route, chat, &mut metadata);
        let action = json!({"op":"edit","chat_id":chat,"message_id":message_id,"content":content,"metadata":metadata});
        send_result(
            self.request(action, route.platform).await,
            Some(message_id),
            true,
        )
    }

    /// # Errors
    /// Returns the connector's follow-up refusal or a transport error.
    pub async fn send_follow_up(
        &self,
        session_key: &str,
        kind: &str,
        content: &str,
        mut metadata: Value,
    ) -> SendResult {
        if !metadata.is_object() {
            metadata = json!({});
        }
        if !truth(&metadata["profile"])
            && let Some(profile) = profile(session_key)
        {
            metadata["profile"] = json!(profile);
        }
        let platform = kind
            .split_once('.')
            .and_then(|(prefix, _)| nonempty(prefix))
            .filter(|p| self.fronts_platform(p));
        let action = json!({"op":"follow_up","session_key":session_key,"kind":kind,"content":content,"metadata":metadata});
        send_result(self.request(action, platform).await, None, true)
    }

    /// Slack uses an empty status line to stop typing. Other platforms omit
    /// content for a typing bubble.
    pub async fn typing(&self, to: &Recipient, phrase: Option<&str>) {
        let route = self.context.route(&to.chat_id);
        let mut metadata = recipient_metadata(to, json!({}));
        if route.slack_dm()
            && !anchored(&metadata)
            && let Some(anchor) = &route.last_inbound
        {
            metadata["thread_id"] = json!(anchor);
        }
        route.scope(&to.chat_id, &mut metadata, None);
        let mut action = json!({"op":"typing","chat_id":to.chat_id,"metadata":metadata});
        if let Some(phrase) = phrase {
            action["content"] = json!(phrase);
        }
        self.request(action, route.platform).await;
    }
}

pub(crate) fn declined(result: &Value) -> bool {
    !truth(&result["success"])
        && !truth(&result["ambiguous"])
        && (result["code"] == "egress_declined"
            || text(&result["error"])
                .to_lowercase()
                .contains("egress declined:"))
}
