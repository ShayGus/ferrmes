//! The Telegram typing and draft quotas are shared by all topics of a chat.

use std::sync::Arc;

use tokio::sync::Mutex;

use super::{
    Api, Error, Form, Kind, LIMIT, MARKDOWN, Ordering, Outbound, Recipient, SendError, SendResult,
    Sent, flood, markdown, rich, sleep,
};
use crate::{
    TextUnit, split,
    telegram::{route::Route, settings::Drafts},
};

impl Outbound {
    pub fn rearm_typing(&self, api: &Arc<Api>, to: &Recipient, peer: Arc<Mutex<flood::Chat>>) {
        let Some(delay) = self.options.typing_cooldown else {
            return;
        };
        let client = Arc::clone(api);
        let to = to.clone();
        api.spawn(async move {
            typing(&client, &to, &peer, delay).await;
        });
    }

    pub async fn typing(&self, api: &Api, to: &Recipient) {
        let Some(delay) = self.options.typing_cooldown else {
            return;
        };
        if self.traffic.remaining(&to.chat_id).await.is_none() {
            typing(api, to, &self.traffic.chat(&to.chat_id), delay).await;
        }
    }

    pub async fn draft(&self, api: &Api, to: &Recipient, id: i64, text: &str) -> SendResult {
        let chat = &to.chat_id;
        if let Some(wait) = self.traffic.remaining(chat).await {
            return Ok(skipped(wait));
        }
        let peer = self.traffic.chat(chat);
        let route = Route::media(to, &self.options)?;
        let options = self.options.rich;
        if !self.rich_disabled.load(Ordering::Relaxed)
            && !self.rich_drafts_disabled.load(Ordering::Relaxed)
            && let Some(parts) = rich::parts(text, options, true)
        {
            if let Some(wait) = peer.lock().await.action() {
                return Ok(skipped(wait));
            }
            let mut form = Form::chat(chat);
            form.set("draft_id", id.to_string());
            form.set_json("rich_message", &rich::payload(&parts[0]));
            route.address(&mut form);
            match api.call("sendRichMessageDraft", &form).await {
                Ok(result) if result.as_bool() != Some(false) => return Ok(Sent::default()),
                Err(Error {
                    kind: Kind::Flood(wait),
                    ..
                }) => {
                    self.traffic.flood(chat, wait).await;
                    return Ok(skipped(wait.clamp(
                        std::time::Duration::from_secs(1),
                        std::time::Duration::from_secs(300),
                    )));
                }
                Err(err) if err.capability() => {
                    self.rich_drafts_disabled.store(true, Ordering::Relaxed);
                    tracing::debug!(target: crate::telegram::runtime::LOG, "[Telegram] sendRichMessageDraft unsupported ({err}) — using legacy drafts");
                }
                Err(err) => {
                    tracing::debug!(target: crate::telegram::runtime::LOG, "[Telegram] sendRichMessageDraft transient failure ({err}) — legacy draft this frame");
                }
                Ok(_) => (),
            }
        }
        let clipped;
        let text = if text.encode_utf16().count() <= LIMIT {
            text
        } else if options.drafts == Drafts::Plain {
            prefix(text)
        } else {
            clipped = split(text, LIMIT, TextUnit::Utf16);
            clipped.first().map_or(text, String::as_str)
        };
        let mut styled = options.drafts != Drafts::Plain
            && !(options.enabled && options.drafts != Drafts::Rich && rich::needs_rich(text));
        loop {
            if let Some(wait) = peer.lock().await.action() {
                return Ok(skipped(wait));
            }
            let mut form = Form::chat(chat);
            form.set("draft_id", id.to_string());
            if styled {
                form.set("text", markdown::format(text));
            } else {
                form.set("text", text);
            }
            route.address(&mut form);
            if styled {
                form.set("parse_mode", MARKDOWN);
            }
            match api.call("sendMessageDraft", &form).await {
                Ok(result) if result.as_bool() == Some(true) => return Ok(Sent::default()),
                Ok(_) => return Err(SendError::new("draft_rejected")),
                Err(err) if styled && err.kind == Kind::BadRequest => styled = false,
                Err(Error {
                    kind: Kind::Flood(wait),
                    ..
                }) => {
                    self.traffic.flood(chat, wait).await;
                    return Ok(skipped(wait.clamp(
                        std::time::Duration::from_secs(1),
                        std::time::Duration::from_secs(300),
                    )));
                }
                Err(err) => return Err(SendError::new(err.text)),
            }
        }
    }

    pub async fn delete(
        self: &Arc<Self>,
        api: &Arc<Api>,
        chat: &str,
        id: &str,
        confirmed: bool,
    ) -> bool {
        let Ok(message) = id.parse::<i64>() else {
            return false;
        };
        for _ in 0..=4 {
            let Some(wait) = self.traffic.remaining(chat).await else {
                return self.remove(api, chat, message).await;
            };
            if wait > flood::INLINE {
                if confirmed {
                    return false;
                }
                let (output, client, chat) = (Arc::clone(self), Arc::clone(api), chat.to_owned());
                api.spawn(async move {
                    for _ in 0..=4 {
                        let Some(delay) = output.traffic.remaining(&chat).await else {
                            output.remove(&client, &chat, message).await;
                            return;
                        };
                        sleep(delay).await;
                    }
                });
                return true;
            }
            sleep(wait).await;
        }
        false
    }

    pub(super) async fn remove(&self, api: &Api, chat: &str, message: i64) -> bool {
        let mut form = Form::chat(chat);
        form.set("message_id", message.to_string());
        match api.call("deleteMessage", &form).await {
            Ok(_) => true,
            Err(err) => {
                if let Kind::Flood(wait) = err.kind {
                    self.traffic.flood(chat, wait).await;
                }
                false
            }
        }
    }
}

fn skipped(wait: std::time::Duration) -> Sent {
    Sent {
        retry_after: Some(wait),
        raw_response: Some(Box::new(serde_json::json!({"skipped":true}))),
        ..Sent::default()
    }
}

fn prefix(text: &str) -> &str {
    let mut count = 0;
    for (i, c) in text.char_indices() {
        count += c.len_utf16();
        if count > LIMIT {
            return &text[..i];
        }
    }
    text
}

async fn typing(
    api: &Api,
    to: &Recipient,
    peer: &Mutex<flood::Chat>,
    cooldown: std::time::Duration,
) {
    let Ok(mut budget) = peer.try_lock() else {
        return;
    };
    if !budget.typing() {
        return;
    }
    drop(budget);
    let mut form = Form::chat(&to.chat_id);
    form.set("action", "typing");
    if let Some(id) = to.thread_id.as_deref().filter(|s| !s.is_empty()) {
        let Ok(id) = id.parse::<i64>() else {
            return;
        };
        form.set("message_thread_id", id.to_string());
    }
    let mut result = api.call("sendChatAction", &form).await;
    if result.is_err()
        && to.thread_id.is_some()
        && to
            .telegram
            .as_ref()
            .is_some_and(|route| route.dm_topic_reply_fallback)
        && peer.lock().await.action().is_none()
    {
        form.fields.retain(|(key, _)| key != "message_thread_id");
        result = api.call("sendChatAction", &form).await;
    }
    if let Err(err) = result
        && matches!(
            err.kind,
            Kind::Unsent | Kind::Uncertain | Kind::Server | Kind::Flood(_)
        )
    {
        let wait = if let Kind::Flood(wait) = err.kind {
            wait.max(cooldown)
        } else {
            cooldown
        };
        peer.lock().await.cooldown(wait);
    }
}
