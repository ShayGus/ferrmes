//! One serial send/edit budget per Telegram peer. A refusal may remove a
//! constraint, a lost response must never turn into a duplicate delivery.

mod edits;
pub(super) mod files;
mod hints;
mod metadata;
mod partial;
mod raster;

use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

use frankenstein::types::Chat;
use serde::Deserialize as _;
use serde_json::{Value, json};
use tokio::time::sleep;
use tracing::warn;

use crate::{ChatInfo, ChatKind, Recipient, SendError, SendResult, Sent, rich_sent::SentIndex};

use super::{
    api::{Api, Error, Form, Kind},
    flood::{self, Traffic},
    incoming::chat_kind,
    markdown::{self, rich},
    route::{Route, Topic},
    settings::Output,
};

const LIMIT: usize = 4096;
const MARKDOWN: &str = "MarkdownV2";

pub(super) fn send_delay(attempt: usize) -> Option<Duration> {
    (attempt < 2).then(|| Duration::from_secs(1 << attempt))
}

pub(super) struct Outbound {
    pub options: Output,
    pub gateway: Arc<dyn crate::Gateway>,
    pub index: SentIndex,
    pub traffic: Traffic,
    rich_disabled: AtomicBool,
    rich_drafts_disabled: AtomicBool,
}

/// The ids of landed parts are committed even if a later part fails.
#[derive(Default)]
struct Landed {
    ids: Vec<String>,
    lost_thread: bool,
    editing: bool,
}

impl Landed {
    fn legacy_sent(self, to: &Recipient) -> Sent {
        let thread = to
            .thread_id
            .as_deref()
            .filter(|&value| value != "1")
            .and_then(|value| crate::python::strip(value).parse::<i64>().ok());
        let raw = json!({"message_ids":self.ids,"requested_thread_id":thread,"thread_fallback":self.lost_thread});
        Sent {
            raw_response: Some(Box::new(raw)),
            ..self.sent()
        }
    }

    fn rich_sent(self) -> Sent {
        let raw_response = (self.ids.len() > 1).then(|| Box::new(json!({"message_ids":self.ids})));
        Sent {
            raw_response,
            ..self.sent()
        }
    }

    fn sent(self) -> Sent {
        let mut ids = self.ids.into_iter();
        Sent {
            message_id: ids.next(),
            continuation_message_ids: ids.collect(),
            ..Sent::default()
        }
    }
}

pub(super) fn message_id(message: &Value, method: &str) -> Result<String, Error> {
    message["message_id"]
        .as_i64()
        .or_else(|| message["result"]["message_id"].as_i64())
        .map(|id| id.to_string())
        .ok_or_else(|| Error::new(Kind::Uncertain, format!("{method} returned no message_id")))
}

pub(super) async fn info(api: &Api, chat: &str) -> ChatInfo {
    let answer = api
        .call("getChat", &Form::chat(chat))
        .await
        .and_then(|value| {
            Chat::deserialize(&value).map_err(|error| Error::local(error.to_string()))
        });
    match answer {
        Ok(data) => {
            let forum = data.is_forum == Some(true);
            let kind = chat_kind(&data, forum);
            let name = data
                .title
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    data.first_name.map(|first| {
                        data.last_name
                            .filter(|s| !s.is_empty())
                            .map_or_else(|| first.clone(), |last| format!("{first} {last}"))
                    })
                })
                .unwrap_or_else(|| chat.to_owned());
            ChatInfo {
                username: data.username,
                is_forum: forum,
                ..ChatInfo::new(name, kind)
            }
        }
        Err(error) => ChatInfo {
            error: Some(error.text),
            ..ChatInfo::new(chat, ChatKind::Direct)
        },
    }
}

impl Outbound {
    pub(super) fn prune(&self, to: &Recipient, routed: bool) {
        let Some(thread) = to.thread_id.as_deref() else {
            return;
        };
        let profile = to
            .telegram
            .as_ref()
            .and_then(|v| v.hermes_profile.as_deref())
            .filter(|name| routed && !name.is_empty())
            .or(self.options.profile.as_deref())
            .unwrap_or("default");
        self.gateway
            .prune_telegram_topic(&to.chat_id, thread, Some(profile));
    }

    pub fn new(
        home: &Path,
        token: &str,
        options: Output,
        gateway: Arc<dyn crate::Gateway>,
    ) -> Self {
        Self {
            options,
            gateway,
            index: SentIndex::new(home),
            traffic: Traffic::new(home, token),
            rich_disabled: AtomicBool::new(false),
            rich_drafts_disabled: AtomicBool::new(false),
        }
    }

    async fn record(&self, chat: &str, id: &str, text: &str) {
        if !self.index.record(chat, id, text).await {
            warn!("Failed to index sent Telegram message {id} for quote-reply recovery");
        }
    }

    pub async fn send(&self, api: &Arc<Api>, to: &Recipient, text: &str) -> SendResult {
        if markdown::invisible(text) {
            return Ok(Sent::default());
        }
        let peer = self.traffic.chat(&to.chat_id);
        let mut budget = peer.lock().await;
        if let Some(wait) = self.traffic.remaining(&to.chat_id).await {
            return Err(flood::refused(wait, false));
        }
        budget.wait().await;
        budget.reserve();
        let result = self.send_locked(api, to, text).await;
        if result.is_ok()
            && to.notify != Some(true)
            && to
                .telegram
                .as_ref()
                .and_then(|v| v.job_id.as_ref())
                .is_none_or(String::is_empty)
            && self.options.typing_cooldown.is_some()
            && budget.retrigger(self.options.retrigger)
            && !budget.busy()
        {
            drop(budget);
            self.rearm_typing(api, to, peer);
        }
        result
    }

    async fn send_locked(&self, api: &Api, to: &Recipient, text: &str) -> SendResult {
        let mut landed = Landed::default();
        if !to.telegram.as_ref().is_some_and(|route| route.expect_edits)
            && let Some(parts) = self.rich_parts(text)
        {
            let sent = self
                .rich_parts_into(api, to, &parts, &mut landed)
                .await
                .map_err(|e| partial::prefix(e, text, &parts, landed.ids.len(), false))?;
            if sent == parts.len() {
                return Ok(landed.rich_sent());
            }
            if sent > 0 {
                // Only the missing tail is eligible for the legacy fallback.
                let rest = parts[sent..].join("\n\n");
                let chunks = markdown::chunks(&markdown::format(&rest), LIMIT);
                return self
                    .send_chunks(api, to, text, &chunks, landed)
                    .await
                    .map_err(|e| partial::prefix(e, text, &parts, sent, false));
            }
        }
        let chunks = markdown::chunks(&markdown::format(text), LIMIT);
        self.send_chunks(api, to, text, &chunks, landed).await
    }

    async fn send_chunks(
        &self,
        api: &Api,
        to: &Recipient,
        text: &str,
        chunks: &[String],
        landed: Landed,
    ) -> SendResult {
        if chunks.len() + landed.ids.len() > 8
            && let Some(result) = self.as_document(api, to, text).await
        {
            if result.is_ok() {
                for id in &landed.ids {
                    if let Ok(message) = id.parse() {
                        self.remove(api, &to.chat_id, message).await;
                    }
                }
            }
            return result;
        }
        self.legacy(api, to, chunks, landed).await
    }

    fn rich_parts(&self, text: &str) -> Option<Vec<String>> {
        if self.rich_disabled.load(Ordering::Relaxed) {
            return None;
        }
        rich::parts(text, self.options.rich, false)
    }

    fn rich_form(&self, chat: &str, text: &str) -> Form {
        let mut form = Form::chat(chat);
        form.set_json("rich_message", &rich::payload(text));
        self.options.previews(&mut form);
        form
    }

    fn rejected_rich(&self, error: &Error) -> bool {
        if error.capability() {
            self.rich_disabled.store(true, Ordering::Relaxed);
            return true;
        }
        error.kind == Kind::BadRequest || error.has(&["unsupported", "not implemented"])
    }

    async fn rich_parts_into(
        &self,
        api: &Api,
        to: &Recipient,
        parts: &[String],
        landed: &mut Landed,
    ) -> Result<usize, SendError> {
        for (position, text) in parts.iter().enumerate() {
            let mut route = Route::new(to, &self.options, position, parts.len())?;
            if landed.editing {
                route.anchor = landed.ids.last().and_then(|id| id.parse().ok());
            } else if !landed.ids.is_empty()
                && !to
                    .telegram
                    .as_ref()
                    .is_some_and(|v| v.dm_topic_reply_fallback)
            {
                route.anchor = None;
            }
            let mut form = self.rich_form(&to.chat_id, text);
            route.address(&mut form);
            self.options.silence(&mut form, to);
            route.reply(&mut form);
            let id = match api
                .call("sendRichMessage", &form)
                .await
                .and_then(|value| message_id(&value, "sendRichMessage"))
            {
                Ok(id) => id,
                Err(error) if self.rejected_rich(&error) => return Ok(position),
                Err(error) => {
                    let kind = error.kind;
                    let mut failure = error.delivery(&to.chat_id);
                    if let Kind::Flood(wait) = kind {
                        failure.retry_after = Some(wait);
                    }
                    if matches!(kind, Kind::Unsent | Kind::Flood(_)) {
                        failure.raw_response = Some(Box::new(json!({"never_sent":true})));
                    }
                    return Err(landed.partial(failure, &parts[position..], true));
                }
            };
            self.record(&to.chat_id, &id, text).await;
            landed.ids.push(id);
        }
        Ok(parts.len())
    }

    async fn legacy(
        &self,
        api: &Api,
        to: &Recipient,
        chunks: &[String],
        landed: Landed,
    ) -> SendResult {
        self.formatted_chunks(api, to, chunks, landed, false).await
    }

    pub(super) async fn standalone_text(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        text: &str,
        html: Option<&str>,
    ) -> SendResult {
        if let Some(html) = html {
            let chunks = crate::text::split(html, LIMIT, crate::text::TextUnit::Utf16);
            self.formatted_chunks(api, to, &chunks, Landed::default(), true)
                .await
        } else {
            self.send(api, to, text).await
        }
    }

    async fn formatted_chunks(
        &self,
        api: &Api,
        to: &Recipient,
        chunks: &[String],
        mut landed: Landed,
        html: bool,
    ) -> SendResult {
        let count = landed.ids.len() + chunks.len();
        for (position, chunk) in chunks.iter().enumerate() {
            let index = landed.ids.len();
            let mut route = Route::new(to, &self.options, index, count)
                .map_err(|err| landed.partial(err, &chunks[position..], false))?;
            if landed.lost_thread {
                route.clear_topic(&to.chat_id);
            }
            let id = self
                .chunk(api, to, chunk, route, &mut landed.lost_thread, html)
                .await
                .map_err(|err| landed.partial(err, &chunks[position..], false))?;
            self.record(&to.chat_id, &id, &markdown::quotable(chunk, true))
                .await;
            landed.ids.push(id);
        }
        Ok(landed.legacy_sent(to))
    }

    async fn post(
        &self,
        api: &Api,
        to: &Recipient,
        chunk: &str,
        route: Route,
        mode: Option<&str>,
    ) -> Result<String, Error> {
        let mut form = Form::chat(&to.chat_id);
        form.set("text", chunk);
        self.options.silence(&mut form, to);
        self.options.previews(&mut form);
        route.address(&mut form);
        if let Some(mode) = mode {
            form.set("parse_mode", mode);
        }
        route.reply(&mut form);
        message_id(&api.call("sendMessage", &form).await?, "sendMessage")
    }

    async fn chunk(
        &self,
        api: &Api,
        to: &Recipient,
        chunk: &str,
        mut route: Route,
        lost_thread: &mut bool,
        html: bool,
    ) -> Result<String, SendError> {
        let mut thread_tried = false;
        let mut attempt = 0;
        loop {
            let mut result = self
                .post(
                    api,
                    to,
                    chunk,
                    route,
                    Some(if html { "HTML" } else { MARKDOWN }),
                )
                .await;
            if html && result.as_ref().is_err_and(Error::bad_format) {
                let md = markdown::format(chunk);
                if md.encode_utf16().count() <= LIMIT {
                    result = self.post(api, to, &md, route, Some(MARKDOWN)).await;
                }
            }
            if result.as_ref().is_err_and(Error::bad_format) {
                let plain = if html {
                    chunk.to_owned()
                } else {
                    markdown::plain(chunk)
                };
                result = self.post(api, to, &plain, route, None).await;
            }
            let error = match result {
                Ok(id) => return Ok(id),
                Err(error) => error,
            };
            if error.topic_gone(&to.chat_id)
                && (matches!(route.topic, Some(Topic::Thread(_)))
                    || route.topic.is_some() && super::api::is_private(&to.chat_id))
            {
                if to
                    .telegram
                    .as_ref()
                    .is_some_and(|route| route.dm_topic_created_for_send)
                {
                    return Err(SendError::new(error.text));
                }
                if !thread_tried && matches!(route.topic, Some(Topic::Thread(_))) {
                    thread_tried = true;
                } else {
                    self.prune(to, true);
                    route.clear_topic(&to.chat_id);
                    *lost_thread = true;
                }
                continue;
            }
            if route.anchor.is_some() && error.missing_anchor() {
                route.anchor = None;
                continue;
            }
            let wait = match error.kind {
                Kind::Flood(wait) if wait > flood::INLINE || attempt >= 2 => {
                    return Err(self.traffic.flood(&to.chat_id, wait).await);
                }
                Kind::Flood(wait) => wait,
                Kind::Unsent | Kind::Server => {
                    let Some(delay) = send_delay(attempt) else {
                        return Err(error.delivery(&to.chat_id));
                    };
                    delay
                }
                _ => return Err(error.delivery(&to.chat_id)),
            };
            sleep(wait).await;
            attempt += 1;
        }
    }
}
