//! An outbound relay connection fronts multiple logical chat platforms.
//! Provisioning lives on [`RelaySettings`] so the gateway can retry it even
//! when no channel is connected. Connect once per registered profile.
//! Port of Hermes Agent v1.0.8 gateway/relay (MIT, see `hermes/relay_LICENSE`).

mod auth;
mod cards;
mod context;
mod descriptor;
mod diagnostics;
mod discord;
mod driver;
pub(super) mod event;
pub(super) mod http;
mod line;
mod link;
mod media;
mod outbound;
mod prompts;
pub(super) mod provision;
mod send_media;
mod settings;
mod socket;
#[cfg(test)]
mod tests;
mod transport;

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

use self::{
    context::Context,
    transport::{Running, Wire},
};
pub use self::{
    descriptor::RelayDescriptor,
    link::RelayLinkError,
    provision::RelayProvision,
    settings::{RelayIdentity, RelayIdentityProvider, RelaySettings},
};
use crate::{
    Channel, ChatInfo, ChatKind, ConnectError, Connected, Gateway, MessageEvent, Platform,
    Recipient, SendResult, Streaming, TextUnit, channel::Media,
};
pub(crate) use outbound::declined;
const LOG: &str = "gateway.relay";
const ADAPTER_LOG: &str = "gateway.relay.adapter";
const INTERACTION_LOG: &str = "gateway.relay.adapter_discord_interaction";
const SOCKET_LOG: &str = "gateway.relay.ws_transport";

/// The registered adapter retains routing hints and replay history across
/// short disconnects. Only the socket driver can write frames.
pub struct RelayChannel {
    context: Arc<Context>,
    running: Arc<Mutex<Option<Running>>>,
    lifecycle: Mutex<CancellationToken>,
    startup: tokio::sync::Mutex<()>,
}

impl RelayChannel {
    #[must_use]
    pub fn new(settings: RelaySettings, gateway: Arc<dyn Gateway>) -> Self {
        Self {
            context: Arc::new(Context::new(settings, gateway)),
            running: Arc::default(),
            lifecycle: Mutex::default(),
            startup: tokio::sync::Mutex::const_new(()),
        }
    }

    fn wire(&self) -> Option<Wire> {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .filter(|run| !run.cancel.is_cancelled())
            .map(|run| run.wire.clone())
    }

    #[must_use]
    pub fn settings(&self) -> &RelaySettings {
        &self.context.settings
    }

    #[must_use]
    pub fn fronts_platform(&self, platform: &str) -> bool {
        !platform.is_empty()
            && self.settings().url().is_some()
            && self.context.bot(platform).is_some()
    }

    #[must_use]
    pub fn is_platform_ready(&self, platform: &str) -> bool {
        self.wire()
            .is_some_and(|wire| wire.progress.borrow().ready(platform))
    }

    /// Names the account of the relay that serves this chat app, and does not tell its secret. A saved message keeps
    /// the name, so that no other account answers it. `None` while no connection proves the account.
    #[must_use]
    pub fn connector(&self, platform: &str) -> Option<String> {
        if !self.is_platform_ready(platform) {
            return None;
        }
        self.context.bot(platform)?;
        let account = self.settings().credentials()?;
        let url = socket::dial_url(&self.settings().url()?);
        let bots = self.context.identities.iter();
        let bots: Vec<_> = bots.map(|bot| json!([bot.platform, bot.bot_id])).collect();
        Some(account.sign(json!([url, account.gateway_id, bots])))
    }

    /// Binds a saved message to the sender that the relay vouched for.
    #[must_use]
    pub fn seal(&self, binding: Value) -> Option<String> {
        Some(self.settings().credentials()?.sign(binding))
    }

    /// If a message of this sender came through the relay before. The relay lets everybody press a button, so such a
    /// press alone does not prove that the person may use the bot.
    #[must_use]
    pub fn is_admitted(&self, user_id: &str) -> bool {
        self.context.settings.admitted.has(user_id)
    }

    #[must_use]
    pub fn descriptor(&self) -> RelayDescriptor {
        self.wire()
            .and_then(|wire| wire.progress.borrow().primary.clone())
            .unwrap_or_else(|| self.context.initial.clone())
    }

    #[must_use]
    pub fn descriptor_for_platform(&self, platform: &str) -> Option<RelayDescriptor> {
        self.wire()?
            .progress
            .borrow()
            .descriptors
            .get(platform)
            .cloned()
    }

    #[must_use]
    pub fn descriptor_for_chat(&self, chat_id: &str) -> RelayDescriptor {
        self.context
            .route(chat_id)
            .platform
            .as_deref()
            .and_then(|name| self.descriptor_for_platform(name))
            .unwrap_or_else(|| self.descriptor())
    }

    /// What a text that grows in this chat can do. The chat app behind the relay decides.
    #[must_use]
    pub fn streaming_in(&self, chat_id: &str) -> Streaming {
        let app = self.descriptor_for_chat(chat_id);
        Streaming {
            longest_message: app.max_message_length(),
            unit: if app.len_unit == "utf16" {
                TextUnit::Utf16
            } else {
                TextUnit::Character
            },
            can_delete: true,
            ..Streaming::default()
        }
    }

    /// Whether each message in a chat of Slack opens a thread of its own (`_effective_reply_in_thread`).
    #[must_use]
    pub fn replies_in_thread(&self) -> bool {
        settings::flag(&self.settings().extra("slack")["reply_in_thread"], true)
    }

    /// Whether the line "typing…" shows a text. The first chat app of the relay decides, as in Hermes.
    #[must_use]
    pub fn shows_status_text(&self) -> bool {
        self.descriptor().platform == "slack"
    }

    /// The place of the line "typing…" of one turn. A message in a direct chat of Slack has it below itself, and a later
    /// message must not move it (`status_metadata_for_turn`).
    #[must_use]
    pub fn typing_place(&self, mut to: Recipient) -> Recipient {
        if to.thread_id.is_none() && self.context.route(&to.chat_id).slack_dm() {
            to.thread_id.clone_from(&to.reply_to);
        }
        to
    }

    /// Recover routing after restart without overwriting newer live observations.
    pub fn prime_routing_cache(&self, event: &MessageEvent) {
        self.context.routing().capture(event, true);
    }

    #[must_use]
    pub fn auto_thread_info_for_chat(&self, chat_id: &str) -> Option<(String, String)> {
        self.context.routing().threads.get(chat_id).cloned()
    }

    /// The runner parks redial only while brokering a suspend.
    pub fn hold_redial(&self) -> bool {
        self.wire().is_some_and(|wire| wire.hold(true))
    }
    pub fn release_redial(&self) -> bool {
        self.wire().is_some_and(|wire| wire.hold(false))
    }

    pub async fn go_dormant(&self) -> bool {
        if let Some(wire) = self.wire() {
            return wire.idle(true, Duration::from_secs(10)).await;
        }
        false
    }

    /// A local counter of attempted writes. Never infer a missing write from
    /// connector-provided metadata.
    #[must_use]
    pub fn write_attempts(&self) -> u64 {
        self.wire().as_ref().map_or(0, Wire::write_attempts)
    }

    pub async fn send_interrupt(&self, session_key: &str, reason: Option<&str>) -> bool {
        if let Some(wire) = self.wire() {
            return wire.interrupt(session_key, reason).await;
        }
        false
    }

    async fn request(&self, action: Value, platform: Option<String>) -> Value {
        let Some(wire) = self.wire() else {
            return if self
                .lifecycle
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_cancelled()
            {
                transport::closed()
            } else {
                transport::disconnected()
            };
        };
        let operation = if action["op"] == "draft" && action["final"] == true {
            "draft_seal".into()
        } else {
            settings::text(&action["op"])
        };
        let is_rename = action["op"] == "thread_rename";
        let about = if is_rename {
            &action["message_id"]
        } else {
            &action["chat_id"]
        };
        let subject = event::first(&[about, &action["session_key"]]).unwrap_or_default();
        let response = wire.request(&self.context, action, platform).await;
        if outbound::declined(&response) {
            let detail = event::first(&[&response["error"]])
                .unwrap_or_else(|| "relay egress declined".into());
            tracing::warn!(target:"gateway.relay.egress","relay {operation} DECLINED for {subject}: {detail}");
        } else if !settings::truth(&response["success"]) {
            let detail = crate::python::json_str(&response["error"]);
            match &*operation {
                // The file is perhaps there, and another line says so.
                "send_media" if settings::truth(&response["ambiguous"]) => {}
                "prompt" | "send_media" => {
                    tracing::warn!(target:ADAPTER_LOG,"relay {operation} declined for {subject}: {detail}");
                }
                "thread_create" | "thread_rename" => {
                    tracing::info!(target:ADAPTER_LOG,"relay {operation} declined for {subject}: {detail}");
                }
                _ => {}
            }
        }
        response
    }

    async fn open(&self) -> Result<Connected, ConnectError> {
        let _opening = self.startup.lock().await;
        if self.wire().is_some_and(|wire| {
            let state = wire.progress.borrow();
            !state.closed() && state.primary.is_some()
        }) {
            return Ok(Connected::default());
        }
        let cancellation = CancellationToken::new();
        *self
            .lifecycle
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = cancellation.clone();
        let cancelled = || ConnectError::Connection("relay transport closed".into());
        let start = tokio::select! {
            ()=cancellation.cancelled()=>return Err(cancelled()),
            result=Running::start(Arc::clone(&self.context),Arc::downgrade(&self.running))=>result
        };
        let (running, handshake) = start?;
        let guard = running.cancel.clone().drop_guard();
        {
            let _launch = self
                .lifecycle
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            if cancellation.is_cancelled() {
                return Err(cancelled());
            }
            *self.running.lock().unwrap_or_else(PoisonError::into_inner) = Some(running);
        }
        let handshake = timeout(Duration::from_secs(30), handshake).await;
        let timed_out = handshake.is_err();
        let result = match handshake {
            Err(_) => Err(ConnectError::Connection("relay handshake timed out".into())),
            Ok(Err(_)) => Err(cancelled()),
            Ok(Ok(result)) => result,
        };
        result.inspect_err(|error|{
            if !matches!(error, ConnectError::Fatal{code:"relay_credentials_missing",..}){
                tracing::warn!(target:ADAPTER_LOG,"relay handshake failed: {}",if timed_out {String::new()}else{error.to_string()});
            }
        })?;
        guard.disarm();
        Ok(Connected::default())
    }
}

#[async_trait]
impl Channel for RelayChannel {
    fn platform(&self) -> Platform {
        Platform::Relay
    }
    fn gateway(&self) -> &dyn Gateway {
        self.context.gateway.as_ref()
    }
    fn authorization_is_upstream(&self) -> bool {
        true
    }

    async fn on_processing_start(&self, event: &MessageEvent) {
        self.react(event, None).await;
    }
    async fn on_processing_complete(
        &self,
        event: &MessageEvent,
        outcome: crate::ProcessingOutcome,
        _streamed: Option<&str>,
    ) {
        self.react(event, Some(outcome)).await;
    }
    fn has_approval_buttons(&self) -> bool {
        // Without buttons, [`Self::send_command_approval`] fails, and the question goes out as a text.
        true
    }
    async fn send_command_approval(
        &self,
        to: &Recipient,
        request: &crate::CommandApproval,
    ) -> SendResult {
        self.prompt(to, prompts::Prompt::Command(request.clone()))
            .await
            .unwrap_or_else(prompts::unavailable)
    }
    async fn send_slash_confirm(
        &self,
        to: &Recipient,
        request: &crate::SlashConfirm,
    ) -> SendResult {
        self.prompt(to, prompts::Prompt::Slash(request.clone()))
            .await
            .unwrap_or_else(prompts::unavailable)
    }
    async fn send_question(&self, to: &Recipient, question: &crate::Question) -> SendResult {
        if !question.choices.is_empty()
            && let Some(result) = self
                .prompt(to, prompts::Prompt::Question(question.clone()))
                .await
        {
            return result;
        }
        crate::channel::send_question_default(self, to, question).await
    }
    async fn connect(&self, _is_reconnect: bool) -> Result<Connected, ConnectError> {
        self.open().await
    }

    async fn disconnect(&self) {
        let running = {
            let lifecycle = self
                .lifecycle
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            lifecycle.cancel();
            self.running
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take()
        };
        if let Some(running) = running {
            running.shutdown(&self.context).await;
        }
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        self.send_with_metadata(to, text, json!({})).await
    }

    fn can_edit(&self) -> bool {
        true
    }

    async fn edit_message(
        &self,
        to: &Recipient,
        message_id: &str,
        text: &str,
        _is_last: bool,
    ) -> SendResult {
        let metadata = outbound::recipient_metadata(to, json!({}));
        self.edit_with_metadata(&to.chat_id, message_id, text, metadata)
            .await
    }

    async fn delete_message(&self, chat_id: &str, message_id: &str) -> bool {
        if !self.descriptor_for_chat(chat_id).supports_op("delete") {
            return false;
        }
        let route = self.context.route(chat_id);
        let mut metadata = json!({});
        route.scope(chat_id, &mut metadata, None);
        let action =
            json!({"op":"delete","chat_id":chat_id,"message_id":message_id,"metadata":metadata});
        crate::python::truth(&self.request(action, route.platform).await["success"])
    }

    async fn chat_info(&self, chat_id: &str) -> ChatInfo {
        if !self
            .descriptor_for_chat(chat_id)
            .supports_op("get_chat_info")
        {
            return ChatInfo::new(chat_id, ChatKind::Direct);
        }
        let result = self
            .request(json!({"op":"get_chat_info","chat_id":chat_id}), None)
            .await;
        let info = if crate::python::truth(&result["chat_info"]) {
            &result["chat_info"]
        } else {
            &result
        };
        ChatInfo::new(
            info["name"].as_str().unwrap_or(chat_id),
            ChatKind::from_name(info["type"].as_str().unwrap_or("dm")),
        )
    }

    async fn send_typing(&self, to: &Recipient) {
        self.typing(to, None).await;
    }
    async fn stop_typing(&self, to: &Recipient) {
        if self.context.route(&to.chat_id).is_slack() {
            self.typing(to, Some("")).await;
        }
    }

    async fn send_image(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        self.image_url(to, url, caption).await
    }

    async fn send_image_file(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
    ) -> SendResult {
        self.file(to, Media::Image, path, caption, None).await
    }

    async fn send_voice(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        self.file(to, Media::Voice, path, caption, None).await
    }

    async fn send_video(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        self.file(to, Media::Video, path, caption, None).await
    }

    async fn send_document(
        &self,
        to: &Recipient,
        path: &str,
        file_name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        self.file(to, Media::Document, path, caption, file_name)
            .await
    }
}
