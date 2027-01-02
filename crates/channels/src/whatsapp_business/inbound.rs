//! Messages that Meta brings.

use std::{sync::atomic::Ordering, time::SystemTime};

use serde_json::Value;
use tracing::{debug, error, warn};

use super::{
    Account, LOG, open, taps,
    value::{WrongForm, get, objects, text, word},
};
use crate::{
    MessageEvent, MessageKind, Platform, RawMessage, RepliedMessage, SessionSource,
    python::{json_str, str_repr, truth},
    text::caption_is_command,
    whatsapp::broadcast,
};

/// `repr(value)`.
fn repr(value: &Value) -> String {
    match value {
        Value::String(text) => str_repr(text),
        other => json_str(other),
    }
}

/// Who wrote, as Meta names them, and the number of this account.
struct Delivery<'d> {
    contacts: Vec<(String, String)>,
    metadata: &'d Value,
}

impl Account {
    /// Goes through everything that one call of Meta has (`_dispatch_payload`).
    pub(super) async fn take(&self, payload: &Value) -> Result<(), WrongForm> {
        let kind = get(payload, "object")?;
        if kind != "whatsapp_business_account" {
            debug!(
                target: LOG,
                "[whatsapp_cloud] ignoring non-WABA payload (object={})",
                repr(kind),
            );
            return Ok(());
        }
        for entry in objects(&payload["entry"])? {
            for change in objects(&entry["changes"])? {
                // The other fields are news about the account.
                let value = &change["value"];
                if change["field"] != "messages" || (truth(value) && !value.is_object()) {
                    continue;
                }
                if !self.is_addressed(&entry["id"], value) {
                    continue;
                }
                self.take_messages(value).await?;
            }
        }
        Ok(())
    }

    /// Whether the call is for this number. One app of Meta can have more than one.
    fn is_addressed(&self, business: &Value, value: &Value) -> bool {
        let settings = &self.settings;
        let number = &value["metadata"]["phone_number_id"];
        let is_own = word(number) == settings.phone_number_id
            && (settings.business_id.is_empty() || word(business) == settings.business_id);
        if !is_own {
            let text = format!(
                "[whatsapp_cloud] ignoring signed webhook for waba={} phone_number_id={} (configured waba={} \
                 phone_number_id={})",
                repr(business),
                repr(number),
                match settings.business_id.as_str() {
                    "" => "<any>",
                    id => id,
                },
                str_repr(&settings.phone_number_id),
            );
            // News about a message that another number sent is usual.
            if truth(&value["messages"]) {
                warn!(target: LOG, "{text}");
            } else {
                debug!(target: LOG, "{text}");
            }
        }
        is_own
    }

    async fn take_messages(&self, value: &Value) -> Result<(), WrongForm> {
        let mut contacts = Vec::new();
        for contact in objects(&value["contacts"])? {
            let id = word(&contact["wa_id"]);
            if !id.is_empty() {
                contacts.push((id, word(get(&contact["profile"], "name")?)));
            }
        }
        let delivery = Delivery {
            contacts,
            metadata: &value["metadata"],
        };
        for message in objects(&value["messages"])? {
            self.take_message(message, &delivery).await;
        }
        for status in objects(&value["statuses"])? {
            debug!(
                target: LOG,
                "[whatsapp_cloud] status {} for {}",
                json_str(&status["status"]),
                json_str(&status["id"]),
            );
        }
        Ok(())
    }

    /// Gives one message to the gateway. An error stays here, because Meta would send the whole call again.
    async fn take_message(&self, message: &Value, delivery: &Delivery<'_>) {
        let id = word(&message["id"]);
        if open(&self.seen).is_repeat(&id, SystemTime::now()) {
            self.duplicates.fetch_add(1, Ordering::Relaxed);
            debug!(target: LOG, "[whatsapp_cloud] duplicate wamid {id}, skipping");
            return;
        }
        match self.read(message, delivery).await {
            Ok(Some(event)) => {
                self.accepted.fetch_add(1, Ordering::Relaxed);
                self.gateway.handle_message(event);
            }
            Ok(None) => {}
            Err(error) => error!(
                target: LOG,
                "[whatsapp_cloud] failed to build event for wamid {id}\nAttributeError: {error}",
            ),
        }
    }

    /// `_build_message_event_from_cloud`. `None`: the message does not go to the gateway.
    async fn read(
        &self,
        message: &Value,
        delivery: &Delivery<'_>,
    ) -> Result<Option<MessageEvent>, WrongForm> {
        let kind = match text(message.get("type")).to_lowercase() {
            kind if kind.is_empty() => "text".to_owned(),
            kind => kind,
        };
        let kind = kind.as_str();
        if let "system" | "reaction" | "unsupported" | "unknown" = kind {
            debug!(
                target: LOG,
                "[whatsapp_cloud] skipping contentless {kind} envelope (wamid={})",
                json_str(&message["id"]),
            );
            return Ok(None);
        }
        if kind == "interactive" && self.take_tap(message).await? {
            return Ok(None);
        }
        let content = &message[kind];
        let words = match kind {
            "text" => get(content, "body")?,
            "button" => get(content, "text")?,
            "interactive" => get(taps::chosen(message)?, "title")?,
            _ if is_file(kind) => get(content, "caption")?,
            _ => &Value::Null,
        };
        let mut body = text(Some(words));
        // There are only chats with one person, and the person is the chat.
        let chat = word(&message["from"]);
        let name = delivery.contacts.iter().rfind(|(id, _)| *id == chat);
        let name = name
            .map(|(_, name)| name.clone())
            .filter(|name| !name.is_empty());
        if truth(&message["chat"]) {
            warn!(
                target: LOG,
                "[whatsapp_cloud] received group-shaped message (chat={}, wamid={}) — group support is not yet \
                 implemented; dropping. Use the Baileys whatsapp adapter for group chats.",
                json_str(&message["chat"]),
                json_str(&message["id"]),
            );
            return Ok(None);
        }
        if broadcast(&chat) || !self.settings.takes_messages_of(&chat).await {
            return Ok(None);
        }
        let mut files = Vec::new();
        let mut inlined = Vec::new();
        if is_file(kind) {
            files.extend(self.take_file(kind, content, &mut body).await?);
            if kind == "document" && !files.is_empty() && !caption_is_command(&body) {
                for file in &files {
                    inlined.push(Some(self.put_text_into(&file.path, &mut body).await));
                }
            }
        }
        let quoted = get(&message["context"], "id")?;
        let quoted = Some(word(quoted)).filter(|id| !id.is_empty());
        let reply_to = self
            .reply_context(message, &chat, delivery.metadata, quoted.as_deref())
            .await?;
        let id = text(message.get("id"));
        if !id.is_empty() && !chat.is_empty() {
            open(&self.last_messages).put(chat.clone(), id.clone());
            if !body.is_empty() {
                self.sent.record(&chat, &id, &body).await;
            }
            self.sent.record_media(&chat, &id, &files).await;
        }
        if let Some(id) = &quoted {
            for file in self.sent.lookup_media(&chat, id).await {
                if files.iter().all(|known| known.path != file.path) {
                    files.push(file);
                }
            }
        }
        let mut source = SessionSource {
            chat_name: Some(name.clone().unwrap_or_else(|| chat.clone())),
            user_id: Some(chat.clone()),
            user_name: name,
            message_id: Some(id).filter(|id| !id.is_empty()),
            ..SessionSource::new(Platform::WhatsAppBusiness, chat)
        };
        source.mark_bot(&self.settings.bots);
        let kind = message_kind(kind, content);
        let mut event = MessageEvent::new(source, body, kind, RawMessage::Json(message.clone()));
        event.attachments = files;
        event.media_text_inlined = inlined;
        event.reply_to = reply_to;
        Ok(Some(event))
    }

    async fn reply_context(
        &self,
        message: &Value,
        chat: &str,
        metadata: &Value,
        quoted: Option<&str>,
    ) -> Result<Option<RepliedMessage>, WrongForm> {
        let Some(id) = quoted else {
            return Ok(None);
        };
        let author = word(&message["context"]["from"]);
        let own = get(metadata, "display_phone_number")?;
        Ok(Some(RepliedMessage {
            message_id: Some(id.to_owned()),
            text: self.sent.lookup(chat, id).await,
            is_own: !author.is_empty() && author == word(own),
            ..RepliedMessage::default()
        }))
    }
}

fn message_kind(kind: &str, content: &Value) -> MessageKind {
    match kind {
        "image" | "sticker" => MessageKind::Photo,
        "video" => MessageKind::Video,
        // A file with sound that the person added, and no voice message.
        "audio" if content["voice"] == false => MessageKind::Audio,
        "audio" | "voice" => MessageKind::Voice,
        "document" => MessageKind::Document,
        _ => MessageKind::Text,
    }
}

fn is_file(kind: &str) -> bool {
    matches!(
        kind,
        "image" | "video" | "audio" | "voice" | "document" | "sticker"
    )
}
