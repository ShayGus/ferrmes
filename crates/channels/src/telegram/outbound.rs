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

pub use metadata::wav_frames;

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

const SPLIT_CAP: usize = 8;

pub(super) fn cuts_off(text: &str) -> bool {
    markdown::chunks(&markdown::format(text), LIMIT).len() > SPLIT_CAP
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
    fn standalone_sent(mut self) -> Sent {
        let raw_response =
            (self.ids.len() > 1).then(|| Box::new(json!({"delivered_message_ids":self.ids})));
        Sent {
            message_id: self.ids.pop(),
            continuation_message_ids: self.ids,
            raw_response,
            ..Sent::default()
        }
    }

    fn standalone_error(&self, mut error: SendError, ambiguous: bool) -> SendError {
        if ambiguous || !self.ids.is_empty() {
            error.is_retryable = false;
            error.is_final = true;
            let raw = error
                .raw_response
                .get_or_insert_with(|| Box::new(json!({})));
            if ambiguous {
                raw["delivery_uncertain"] = json!(true);
            }
            if !self.ids.is_empty() {
                raw["delivered_message_ids"] = json!(self.ids);
                error.ids = Some(Box::new(crate::DeliveryIds {
                    message_id: self.ids.last().cloned(),
                    continuation_message_ids: self.ids[..self.ids.len() - 1].to_vec(),
                }));
            }
        }
        error
    }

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
        if self.ids.len() > 1 && !self.editing {
            tracing::info!(target: rich::LOG, "Telegram: delivered an oversized rich message in {} parts", self.ids.len());
        }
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
            continuation_message_ids: if self.editing {
                ids.collect()
            } else {
                Vec::new()
            },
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
        self.send_attempt(api, to, text, None).await
    }

    pub(super) async fn send_attempt(
        &self,
        api: &Arc<Api>,
        to: &Recipient,
        text: &str,
        file_attempted: Option<&mut bool>,
    ) -> SendResult {
        if markdown::invisible(text) {
            return Ok(Sent::default());
        }
        let peer = self.traffic.chat(&to.chat_id);
        let mut budget = peer.lock().await;
        if let Some(wait) = self.traffic.remaining(&to.chat_id).await {
            warn!(target:super::runtime::LOG,"[Telegram] Telegram flood control still active for chat {} ({:.0}s left); refusing locally without an API call",to.chat_id,wait.as_secs_f64());
            return Err(flood::refused(wait, false));
        }
        budget.wait(&to.chat_id).await;
        budget.reserve();
        let result = self.send_locked(api, to, text, file_attempted).await;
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

    async fn send_locked(
        &self,
        api: &Api,
        to: &Recipient,
        text: &str,
        file_attempted: Option<&mut bool>,
    ) -> SendResult {
        let preflight = file_attempted.is_some();
        let mut direct = false;
        let file_attempted = file_attempted.unwrap_or(&mut direct);
        let mut landed = Landed::default();
        if !to.telegram.as_ref().is_some_and(|route| route.expect_edits)
            && let Some(parts) = self.rich_parts(text)
        {
            if preflight
                && let Some(file) = self
                    .handoff(api, to, text, parts.len(), &landed, file_attempted)
                    .await
            {
                return Ok(file);
            }
            let sent = self
                .rich_parts_into(api, to, &parts, &mut landed, false)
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
                    .send_chunks(api, to, text, &chunks, landed, file_attempted)
                    .await
                    .map_err(|e| partial::prefix(e, text, &parts, sent, false));
            }
        }
        let chunks = markdown::chunks(&markdown::format(text), LIMIT);
        self.send_chunks(api, to, text, &chunks, landed, file_attempted)
            .await
    }

    async fn send_chunks(
        &self,
        api: &Api,
        to: &Recipient,
        text: &str,
        chunks: &[String],
        landed: Landed,
        file_attempted: &mut bool,
    ) -> SendResult {
        if let Some(sent) = self
            .handoff(api, to, text, chunks.len(), &landed, file_attempted)
            .await
        {
            return Ok(sent);
        }
        self.legacy(api, to, chunks, landed).await
    }

    async fn handoff(
        &self,
        api: &Api,
        to: &Recipient,
        text: &str,
        count: usize,
        landed: &Landed,
        file_attempted: &mut bool,
    ) -> Option<Sent> {
        if *file_attempted || count + landed.ids.len() <= SPLIT_CAP {
            return None;
        }
        *file_attempted = true;
        let Some(sent) = self.as_document(api, to, text).await else {
            warn!(target:"gateway.platforms.helpers","Long reply could not be sent as a file; sending it as messages");
            return None;
        };
        for id in &landed.ids {
            if let Ok(message) = id.parse()
                && !self.remove(api, &to.chat_id, message).await
            {
                warn!("Long reply: could not delete earlier part {id}");
            }
        }
        Some(sent)
    }

    /// How long a text that grows may become, so that an answer that fits into one rich message is not split.
    pub(super) fn streaming_overflow_limit(&self) -> Option<usize> {
        let can_send = self.options.rich.enabled && !self.rich_disabled.load(Ordering::Relaxed);
        can_send.then_some(rich::LIMIT)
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

    fn rejected_rich(
        &self,
        error: &Error,
        standalone: bool,
        operation: &str,
        fallback: &str,
    ) -> bool {
        let capability = error.capability();
        if capability && !standalone {
            self.rich_disabled.store(true, Ordering::Relaxed);
        }
        if capability
            || error.kind == Kind::BadRequest
            || error.has(&["unsupported", "not implemented"])
        {
            tracing::debug!(target: super::runtime::LOG, "[Telegram] {operation} rejected ({error}) — falling back to {fallback}");
            true
        } else {
            warn!(target: super::runtime::LOG, "[Telegram] {operation} transient failure (no legacy resend): {error}");
            false
        }
    }

    async fn rich_parts_into(
        &self,
        api: &Api,
        to: &Recipient,
        parts: &[String],
        landed: &mut Landed,
        standalone: bool,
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
            let id = match api.call("sendRichMessage", &form).await {
                Ok(value) => message_id(&value, "sendRichMessage").map_err(|error| {
                    warn!(target: "plugins.platforms.telegram.telegram_send_errors", "[Telegram] sendRichMessage for chat {} returned no message_id", to.chat_id);
                    landed.partial(error.delivery(&to.chat_id), &parts[position..], true)
                })?,
                Err(error) if self.rejected_rich(&error, standalone, "sendRichMessage", MARKDOWN) => {
                    if !landed.ids.is_empty() {
                        warn!(target: rich::LOG, "Telegram: a rich part was refused after {} part(s) landed; sending the rest as MarkdownV2", landed.ids.len());
                    }
                    return Ok(position);
                },
                Err(error) => {
                    let kind = error.kind;
                    let retry_after = error.rich_retry_after();
                    let mut failure = error.delivery(&to.chat_id);
                    failure.retry_after = retry_after;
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
        self.formatted_chunks(api, to, chunks, landed, None).await
    }

    pub(super) async fn standalone_text(
        &self,
        api: &Api,
        to: &Recipient,
        text: &str,
        formatted: &str,
        html: bool,
        allow_rich: bool,
    ) -> SendResult {
        let mut landed = Landed::default();
        let rich = allow_rich
            .then(|| rich::parts(text, self.options.rich, false))
            .flatten();
        let count = if allow_rich && text.len() > LIMIT {
            rich.as_ref().map_or_else(
                || {
                    let formatted = if html {
                        std::borrow::Cow::Owned(markdown::format(text))
                    } else {
                        std::borrow::Cow::Borrowed(formatted)
                    };
                    crate::text::split(&formatted, LIMIT, crate::text::TextUnit::Utf16).len()
                },
                Vec::len,
            )
        } else {
            0
        };
        let mut file_attempted = false;
        if let Some(sent) = self
            .handoff(api, to, text, count, &landed, &mut file_attempted)
            .await
        {
            return Ok(sent);
        }
        if let Some(parts) = rich {
            let sent = self
                .rich_parts_into(api, to, &parts, &mut landed, true)
                .await
                .map_err(|error| {
                    let ambiguous = error
                        .raw_response
                        .as_deref()
                        .is_none_or(|raw| raw["never_sent"] != true);
                    landed.standalone_error(error, ambiguous)
                })?;
            if sent == parts.len() {
                return Ok(landed.rich_sent());
            }
            if sent > 0 {
                let chunks =
                    markdown::chunks(&markdown::format(&parts[sent..].join("\n\n")), LIMIT);
                if let Some(file) = self
                    .handoff(api, to, text, chunks.len(), &landed, &mut file_attempted)
                    .await
                {
                    return Ok(file);
                }
                let mut target = to.clone();
                target.reply_to = None;
                return self
                    .resume_legacy(api, &target, &chunks, landed)
                    .await
                    .map_err(|mut error| {
                        error.is_retryable = false;
                        error.is_final = true;
                        error
                    });
            }
        }
        let (chunks, mode) = if html {
            (
                crate::text::split(formatted, LIMIT, crate::text::TextUnit::Utf16),
                "HTML",
            )
        } else {
            (markdown::chunks(formatted, LIMIT), MARKDOWN)
        };
        self.formatted_chunks(api, to, &chunks, landed, Some(mode))
            .await
    }

    pub(super) async fn missing_caption(
        &self,
        api: &Api,
        to: &Recipient,
        text: &str,
        html: bool,
    ) -> SendResult {
        let route = Route::new(to, &self.options, 0, 1)?;
        self.standalone_post(
            api,
            to,
            text,
            route,
            Some(if html { "HTML" } else { MARKDOWN }),
            &mut false,
        )
        .await
        .map(Sent::new)
        .map_err(|error| error.delivery(&to.chat_id))
    }

    async fn standalone_chunk(
        &self,
        api: &Api,
        to: &Recipient,
        chunk: &str,
        mut route: Route,
        landed: &mut Landed,
        initial: &str,
    ) -> Result<String, SendError> {
        let mut mode = Some(initial);
        let mut text = std::borrow::Cow::Borrowed(chunk);
        let mut ambiguous = false;
        loop {
            let error = match self
                .standalone_post(api, to, &text, route, mode, &mut ambiguous)
                .await
            {
                Ok(id) => return Ok(id),
                Err(error) => error,
            };
            if mode == Some(initial)
                && let Some(Topic::Thread(thread)) = route.topic
                && error.thread_not_found()
                && !to
                    .telegram
                    .as_ref()
                    .is_some_and(|route| route.dm_topic_created_for_send)
            {
                warn!(
                    "Thread {thread} not found in _send_telegram, retrying without message_thread_id"
                );
                route.clear_topic(&to.chat_id);
                landed.lost_thread = true;
                return self
                    .standalone_post(api, to, chunk, route, mode, &mut ambiguous)
                    .await
                    .map_err(|e| landed.standalone_error(e.delivery(&to.chat_id), ambiguous));
            }
            if mode.is_some() && error.bad_format() {
                if mode == Some(initial) {
                    warn!(
                        "Parse mode {initial} failed in _send_telegram, falling back: {}",
                        error.text
                    );
                }
                if mode == Some("HTML") {
                    let md = markdown::format(chunk);
                    if md.encode_utf16().count() <= LIMIT {
                        mode = Some(MARKDOWN);
                        text = std::borrow::Cow::Owned(md);
                        continue;
                    }
                }
                mode = None;
                text = if initial == "HTML" {
                    std::borrow::Cow::Borrowed(chunk)
                } else {
                    std::borrow::Cow::Owned(markdown::plain(chunk))
                };
                continue;
            }
            return Err(landed.standalone_error(error.delivery(&to.chat_id), ambiguous));
        }
    }

    async fn standalone_post(
        &self,
        api: &Api,
        to: &Recipient,
        text: &str,
        route: Route,
        mode: Option<&str>,
        ambiguous: &mut bool,
    ) -> Result<String, Error> {
        let mut attempt = 0;
        loop {
            let error = match self.post(api, to, text, route, mode).await {
                Ok(id) => return Ok(id),
                Err(error) => error,
            };
            *ambiguous |= matches!(error.kind, Kind::Server | Kind::Uncertain);
            let wait = match error.kind {
                Kind::Flood(wait) if attempt < 2 => Some(wait),
                Kind::Server | Kind::Unsent => send_delay(attempt),
                _ => None,
            };
            if let Some(wait) = wait {
                warn!(
                    "Transient Telegram send failure (attempt {}/3), retrying in {:.1}s: {}",
                    attempt + 1,
                    wait.as_secs_f64(),
                    error.text
                );
                sleep(wait).await;
                attempt += 1;
                continue;
            }
            return Err(error);
        }
    }

    async fn formatted_chunks(
        &self,
        api: &Api,
        to: &Recipient,
        chunks: &[String],
        mut landed: Landed,
        standalone: Option<&str>,
    ) -> SendResult {
        let count = landed.ids.len() + chunks.len();
        for (position, chunk) in chunks.iter().enumerate() {
            let index = landed.ids.len();
            let mut route = Route::new(to, &self.options, index, count)
                .map_err(|err| landed.partial(err, &chunks[position..], false))?;
            if landed.lost_thread {
                route.clear_topic(&to.chat_id);
            }
            let id = if let Some(mode) = standalone {
                self.standalone_chunk(api, to, chunk, route, &mut landed, mode)
                    .await
            } else {
                self.chunk(api, to, chunk, route, &mut landed.lost_thread)
                    .await
            }
            .map_err(|err| landed.partial(err, &chunks[position..], false))?;
            if standalone.is_none() {
                self.record(&to.chat_id, &id, &markdown::quotable(chunk, true))
                    .await;
            }
            landed.ids.push(id);
        }
        Ok(if standalone.is_some() {
            landed.standalone_sent()
        } else if landed.editing {
            landed.rich_sent()
        } else {
            landed.legacy_sent(to)
        })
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
    ) -> Result<String, SendError> {
        let mut thread_tried = false;
        let mut attempt = 0;
        loop {
            let mut result = self.post(api, to, chunk, route, Some(MARKDOWN)).await;
            if let Err(error) = &result
                && error.bad_format()
            {
                warn!(target:super::runtime::LOG,"[Telegram] MarkdownV2 parse failed, falling back to plain text: {}",error.text);
                let plain = markdown::plain(chunk);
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
                if !thread_tried && let Some(Topic::Thread(id)) = route.topic {
                    warn!(target:super::runtime::LOG,"[Telegram] Thread {id} not found, retrying once with same thread_id");
                    thread_tried = true;
                } else {
                    if !super::api::is_private(&to.chat_id)
                        && let Some(Topic::Thread(id)) = route.topic
                    {
                        warn!(target:super::runtime::LOG,"[Telegram] Thread {id} not found, retrying without message_thread_id");
                    }
                    self.prune(to, true);
                    route.clear_topic(&to.chat_id);
                    *lost_thread = true;
                }
                continue;
            }
            if route.anchor.is_some() && error.missing_anchor() {
                warn!(target:super::runtime::LOG,"[Telegram] Reply target deleted, retrying without reply_to: {}",error.text);
                route.anchor = None;
                continue;
            }
            let wait = match error.kind {
                Kind::Flood(wait) if wait > flood::INLINE || attempt >= 2 => {
                    if wait > flood::INLINE {
                        warn!(target:super::runtime::LOG,"[Telegram] Telegram flood control on send (retry_after={:.1}s > {:.0}s); failing closed instead of sleeping: {}",wait.as_secs_f64(),flood::INLINE.as_secs_f64(),error.text);
                    } else {
                        warn!(target:super::runtime::LOG,"[Telegram] Telegram flood control on send persisted across {} attempts; failing closed so the delivery ledger owns the wait: {}",attempt+1,error.text);
                    }
                    return Err(self.traffic.flood(&to.chat_id, wait).await);
                }
                Kind::Flood(wait) => {
                    warn!(target:super::runtime::LOG,"[Telegram] Telegram flood control on send (attempt {}/3), retrying in {:.1}s: {}",attempt+1,wait.as_secs_f64(),error.text);
                    wait
                }
                Kind::Unsent | Kind::Server => {
                    let Some(delay) = send_delay(attempt) else {
                        return Err(error.delivery(&to.chat_id));
                    };
                    warn!(target:super::runtime::LOG,"[Telegram] Network error on send (attempt {}/3), retrying in {}s: {}",attempt+1,delay.as_secs(),error.text);
                    delay
                }
                _ => return Err(error.delivery(&to.chat_id)),
            };
            sleep(wait).await;
            attempt += 1;
        }
    }
}
