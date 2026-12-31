use super::{
    Api, Arc, Core, Form, PoisonError, Recipient, SendError, SendResult, Sent, Value,
    first_characters, html, json, tr,
};
use crate::{TelegramChannel, python::strip};
use indexmap::IndexMap;
use tokio::time::{Duration, Instant, sleep_until};

type Key = (String, String);

struct Reply {
    author: String,
    expires: Instant,
    submit: Box<dyn FnOnce(&str) -> bool + Send>,
    body: String,
}

#[derive(Default)]
pub(super) struct Cards {
    live: IndexMap<Key, Reply>,
    retired: IndexMap<Key, String>,
}

impl Cards {
    fn retire(&mut self, key: &Key) -> Option<Reply> {
        let reply = self.live.shift_remove(key)?;
        self.retired.insert(key.clone(), reply.author.clone());
        if self.retired.len() > 512 {
            self.retired.shift_remove_index(0);
        }
        Some(reply)
    }

    fn answer(&mut self, msg: &Value) -> Option<(Key, Option<Reply>)> {
        let chat = msg["chat"]["id"].as_i64()?.to_string();
        let author = msg["from"]["id"].as_i64()?.to_string();
        let now = Instant::now();
        if let Some(id) = msg["reply_to_message"]["message_id"].as_i64() {
            let key = (chat.clone(), id.to_string());
            if let Some(card) = self.live.get(&key).filter(|r| r.author == author) {
                let reply = if now < card.expires {
                    self.retire(&key)
                } else {
                    None
                };
                return Some((key, reply));
            }
            if self.retired.get(&key) == Some(&author) {
                return Some((key, None));
            }
        }
        if msg["chat"]["type"] != "private" {
            return None;
        }
        let key = self
            .live
            .iter()
            .rev()
            .find(|(k, r)| k.0 == chat && r.author == author && now < r.expires)?
            .0
            .clone();
        let reply = self.retire(&key);
        Some((key, reply))
    }
}

impl TelegramChannel {
    /// Requests a reply from the specified user and expires the request after `timeout`.
    ///
    /// # Errors
    /// Returns an error if a group prompt lacks a numeric user ID, the bot is
    /// offline or Telegram cannot deliver the prompt.
    pub async fn send_vault_code_prompt(
        &self,
        to: &Recipient,
        site: &str,
        hint: &str,
        user_id: &str,
        submit: impl FnOnce(&str) -> bool + Send + 'static,
        timeout: Duration,
    ) -> SendResult {
        let api = self.api()?;
        let lang = self.core.language();
        let title = html(&tr(lang, "vault_code.title").replace("{site}", site));
        let instructions = html(&tr(lang, "vault_code.body").replace("{site}", site));
        let mut body = format!("<b>{title}</b>\n{instructions}");
        if !hint.is_empty() {
            body.push('\n');
            body.push_str(&html(first_characters(hint, 300)));
        }
        if to.chat_id.starts_with('-') {
            let user = user_id
                .parse::<i64>()
                .map_err(|e| SendError::new(e.to_string()))?;
            body = format!("<a href=\"tg://user?id={user}\">\u{2063}</a>{body}");
        }
        let markup = json!({"force_reply":true,"selective":true,"input_field_placeholder":first_characters(tr(lang,"vault_code.input_label"),64)});
        let key = self
            .core
            .output
            .prompt_message(&api, to, &body, Some("HTML"), Some(&markup))
            .await?;
        let sent = Sent::new(key.1.clone());
        let expires = Instant::now() + timeout;
        self.core
            .controls
            .vault
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .live
            .insert(
                key.clone(),
                Reply {
                    author: user_id.into(),
                    expires,
                    submit: Box::new(submit),
                    body,
                },
            );
        let core = Arc::downgrade(&self.core);
        let client = Arc::downgrade(&api);
        tokio::spawn(async move {
            sleep_until(expires).await;
            let Some(core) = core.upgrade() else {
                return;
            };
            let reply = core
                .controls
                .vault
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retire(&key);
            if let (Some(reply), Some(api)) = (reply, client.upgrade()) {
                core.mark_code(&api, &key, &reply.body, false).await;
            }
        });
        Ok(sent)
    }
}

impl Core {
    async fn mark_code(&self, api: &Api, key: &Key, body: &str, accepted: bool) {
        let notice = tr(
            self.language(),
            if accepted {
                "vault_code.submitted_footer"
            } else {
                "vault_code.ended"
            },
        );
        let mut form = Form::chat(&key.0);
        form.set("message_id", key.1.clone());
        form.set("text", format!("{body}\n\n{notice}"));
        form.set("parse_mode", "HTML");
        if api.call("editMessageText", &form).await.is_err() {
            tracing::debug!(target:crate::telegram::runtime::LOG,"[Telegram] vault code card edit failed");
        }
    }

    pub(in crate::telegram) async fn consume_vault_code_reply(
        &self,
        api: &Arc<Api>,
        msg: &Value,
    ) -> bool {
        if msg["text"].is_null() && msg["rich_message"].is_null() {
            return false;
        }
        let Some((key, reply)) = self
            .controls
            .vault
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answer(msg)
        else {
            return false;
        };
        let deleted = self
            .output
            .delete(api, &key.0, &msg["message_id"].to_string(), true)
            .await;
        let mut accepted = false;
        if let Some(reply) = reply {
            let code = strip(msg["text"].as_str().unwrap_or_default());
            accepted = !code.is_empty() && (reply.submit)(code);
            self.mark_code(api, &key, &reply.body, accepted).await;
        }
        for (needed, notice) in [
            (!deleted, "vault_code.delete_failed"),
            (!accepted, "vault_code.ended"),
        ] {
            if needed {
                let mut form = Form::chat(&key.0);
                form.set("reply_to_message_id", key.1.clone());
                form.set("text", tr(self.language(), notice));
                if api.call("sendMessage", &form).await.is_err() {
                    tracing::debug!(target:crate::telegram::runtime::LOG,"[Telegram] vault code notice failed");
                }
            }
        }
        true
    }
}
