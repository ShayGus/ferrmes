use std::{any::Any, sync::Arc, time::Duration};

use async_trait::async_trait;
use futures_util::future::BoxFuture;
use percent_encoding::percent_decode_str;
use sha2::{Digest as _, Sha256};
use tokio::time::sleep;
use tracing::{error, info, warn};

use crate::{
    ChatKind, ConnectError, Connected, MessageEvent, Notices, Platform, Proxies, Recipient,
    ScopedLockOwner, SendError, SendResult, Sent, TextUnit, python::strip, url::url_for_log,
};

/// What the buttons of a card with choices do. The card keeps it, so a tap knows who opened the card and why.
pub trait Picker: Send + Sync {
    /// Why this person may not use the card of somebody else.
    fn refusal(&self, actor: &str) -> Option<String>;

    /// A title and a text that the person must confirm before this model.
    fn warning(&self, _provider: &str, _model: &str) -> Option<(String, String)> {
        None
    }

    /// Applies a choice and gives the text that takes the place of the card. `provider` is set for a model only.
    ///
    /// # Errors
    /// Returns what went wrong if the choice has no result.
    fn pick<'p>(
        &'p self,
        provider: Option<&'p str>,
        value: &'p str,
    ) -> BoxFuture<'p, Result<String, String>>;
}

/// The place of the log lines that Hermes writes for each channel.
pub(crate) const LOG: &str = "gateway.platforms.base";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelayPromptKind {
    Approval,
    Slash,
    Question,
}

#[derive(Default)]
pub struct RelayAnswerPolicy {
    pub admins: Vec<String>,
    pub allowed_commands: Vec<String>,
    pub enabled: bool,
}

#[derive(Default)]
pub struct RelayPromptAuthority {
    pub requester_id: String,
    pub requester_name: String,
    pub approvers: Option<Vec<String>>,
    pub approvers_only: bool,
    pub invocation_keys: Vec<String>,
}

type TopicTransfer<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Option<(String, bool)>> + Send + 'a>>;

type TopicRecovery<'a> =
    std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>>;

/// The gateway, as a channel sees it.
pub trait Gateway: Send + Sync {
    /// Takes a message that came in. It returns at once and works later, because the chat app waits for its answer.
    fn handle_message(&self, event: MessageEvent);

    /// Record a group message without starting a reply.
    fn observe_message(&self, _event: MessageEvent) {}

    fn platform_event(&self, _event: serde_json::Value, _source: crate::SessionSource) -> bool {
        false
    }

    /// The rest of the gateway that only webhooks need.
    fn webhook_runtime(
        self: std::sync::Arc<Self>,
    ) -> Option<std::sync::Arc<dyn crate::WebhookRuntime>> {
        None
    }

    /// Says that the next text of the user can be the answer to this question.
    fn await_typed_answer(&self, question_id: &str);

    /// Mark whether a pending approval card may only deny until its full command has been shown.
    fn set_approval_card_deny_only(
        &self,
        _session_key: &str,
        _request_id: &str,
        _restricted: bool,
    ) {
    }

    /// The localized refusal if this actor cannot answer this pending approval.
    fn approval_refusal(
        &self,
        _session_key: &str,
        _request_id: Option<&str>,
        _actor: &str,
        _answer: ApprovalAnswer,
    ) -> Option<String> {
        None
    }

    /// The localized refusal if this actor cannot answer this pending slash confirmation.
    fn slash_confirm_refusal(&self, _session_key: &str, _id: &str, _actor: &str) -> Option<String> {
        None
    }

    /// Complete an interactive command approval. An error is shown to the actor.
    ///
    /// # Errors
    /// When this actor cannot answer the pending approval.
    fn resolve_approval(
        &self,
        _session_key: &str,
        _request_id: Option<&str>,
        _actor: &str,
        _answer: ApprovalAnswer,
    ) -> Result<bool, String> {
        Ok(false)
    }

    /// Complete a pending slash command and return its confirmation text.
    ///
    /// # Errors
    /// When the gateway refuses this answer.
    fn resolve_slash_confirm(
        &self,
        _session_key: &str,
        _id: &str,
        _actor: &str,
        _answer: ApprovalAnswer,
    ) -> Result<Option<String>, String> {
        Ok(None)
    }

    /// The localized refusal if this actor cannot answer this question.
    fn question_refusal(&self, _id: &str, _actor: &str) -> Option<String> {
        None
    }

    /// Whether a question still accepts selections.
    fn question_pending(&self, _id: &str) -> bool {
        true
    }

    /// Switch to a text reply, returning false if the question has expired.
    fn try_await_typed_answer(&self, id: &str) -> bool {
        self.await_typed_answer(id);
        true
    }

    /// Deliver the selected answer to a pending question.
    fn resolve_question(&self, _session_key: &str, _id: &str, _actor: &str, _answer: &str) -> bool {
        false
    }

    /// The settings of now. The owner can change them while a channel is connected.
    fn settings(&self) -> ChannelSettings;

    fn relay_answer_policy(&self, _source: &crate::SessionSource) -> Option<RelayAnswerPolicy> {
        None
    }

    /// Who may answer a question with buttons. `None`: nothing waits for the answer any more, so nobody is refused.
    fn relay_prompt_authority(
        &self,
        _source: &crate::SessionSource,
        _kind: RelayPromptKind,
        _session: &str,
        _id: Option<&str>,
        _option: &str,
    ) -> Option<RelayPromptAuthority> {
        Some(RelayPromptAuthority::default())
    }

    fn telegram_control_allowed(&self, _actor: &str, _session: &str) -> bool {
        true
    }

    /// A media warning can arrive before the gateway has selected a turn.
    /// Use the receiving profile's current warning and language settings.
    fn settings_for_source(&self, _source: &crate::SessionSource) -> ChannelSettings {
        self.settings()
    }

    /// The sender check can be unavailable while the gateway starts.
    fn is_sender_authorized(
        &self,
        _user_id: &str,
        _chat_kind: ChatKind,
        _chat_id: &str,
    ) -> Option<bool> {
        None
    }

    fn telegram_authorized(
        &self,
        user: &str,
        kind: ChatKind,
        chat: &str,
        _bot: bool,
        _thread: Option<&str>,
        _allow_bots: bool,
    ) -> Option<bool> {
        self.is_sender_authorized(user, kind, chat)
    }

    /// Whether a stranger who writes directly gets an answer, such as a pairing code. `None`: only the settings of the
    /// channel decide.
    fn telegram_answers_strangers(&self) -> Option<bool> {
        None
    }

    fn telegram_topic_transfer<'a>(
        &'a self,
        _source: &'a crate::SessionSource,
    ) -> TopicTransfer<'a> {
        Box::pin(async { None })
    }

    /// The topic for a direct message that came outside the topics of its chat. The channel asks before it joins
    /// messages, because the topic decides which of them belong together.
    fn telegram_topic_recovery<'a>(
        &'a self,
        _source: &'a crate::SessionSource,
    ) -> TopicRecovery<'a> {
        Box::pin(async { None })
    }

    fn telegram_menu(&self, limit: usize) -> Option<(Vec<(String, String)>, usize)> {
        self.telegram_menu_commands(limit).map(|rows| (rows, 0))
    }

    /// Reports a connection that failed after a successful start.
    fn notify_fatal_error(&self, _error: ConnectError) {}

    /// A live connection may temporarily fail to receive messages.
    fn set_degraded(&self, _platform: Platform, _reason: Option<(&'static str, &str)>) {}

    /// Interrupt an active turn for an authenticated relay stop request.
    fn interrupt_relay(&self, _session_key: &str, _chat_id: &str) {}

    /// Whether the current plugin registry exposes this Slack subcommand.
    fn has_slack_plugin_command(&self, _name: &str) -> bool {
        false
    }

    /// A newly connected relay has acknowledged this platform on its socket.
    fn relay_platform_ready(&self, _platform: &str) {}

    fn transcribe_telegram_voice<'a>(
        &'a self,
        _source: &'a crate::SessionSource,
        _path: &'a std::path::Path,
    ) -> std::pin::Pin<Box<dyn std::future::Future<Output = Option<String>> + Send + 'a>> {
        Box::pin(async { None })
    }

    /// Describe a Telegram sticker using the gateway's vision provider.
    fn describe_sticker<'a>(
        &'a self,
        _path: &'a std::path::Path,
        _prompt: &'a str,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<Option<String>, String>> + Send + 'a>,
    > {
        Box::pin(async { Ok(None) })
    }

    /// Localized commands for Telegram's menu, when the registry is ready.
    fn telegram_menu_commands(&self, _max_commands: usize) -> Option<Vec<(String, String)>> {
        None
    }

    /// The connection of now, for a channel that is not connected any more.
    fn replacement(&self, _profile: Option<&str>) -> Option<Arc<dyn Channel>> {
        None
    }

    /// Forget the profile binding for a deleted Telegram topic.
    fn prune_telegram_topic(&self, _chat: &str, _thread: &str, _profile: Option<&str>) {}

    /// Webhooks return the result of admission to the producer before work starts.
    fn admit_message(&self, event: MessageEvent) -> Admission {
        self.handle_message(event);
        Admission::Accepted
    }

    /// Saves a message that is no command, and then the connector of the relay may forget it. The relay calls this for
    /// each message in the order of their arrival and waits for none, because the gateway can send something first.
    fn admit_relayed(&self, event: MessageEvent) -> BoxFuture<'static, Admission> {
        let admission = self.admit_message(event);
        Box::pin(async move { admission })
    }
}

/// The producer can retry an event only when the gateway did not accept it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Admission {
    Accepted,
    Duplicate,
    Retry,
}

/// What `config.yaml` says for a channel.
#[derive(Clone)]
pub struct ChannelSettings {
    pub notices: &'static Notices,
    /// If a chat gets the warnings of ferrmes, for example about a file that did not arrive.
    pub shows_warnings: bool,
    /// The proxies of the computer, if `gateway.trust_env` allows them.
    pub proxies: Option<Proxies>,
}

/// How processing ended, including turns without an ordinary final send.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessingOutcome {
    Success,
    Failure,
    Cancelled,
}

/// A short hash of a secret that a log or a saved message may hold. `None`: the secret is empty
/// (`_adapter_credential_fingerprint` in `gateway/run_adapters.py`).
#[must_use]
pub fn credential_fingerprint(secret: &str) -> Option<String> {
    let secret = Some(strip(secret)).filter(|secret| !secret.is_empty())?;
    let digest = Sha256::digest(format!("hermes-mux:{secret}"));
    Some(base16ct::lower::encode_string(&digest[..8]))
}

/// The connection to one chat app.
///
/// A chat app does not need to have everything. Each method that is here with a body does what Hermes does for a chat
/// app without that thing.
#[async_trait]
pub trait Channel: Any + Send + Sync {
    fn platform(&self) -> Platform;

    fn gateway(&self) -> &dyn Gateway;

    /// Whether the channel has already authenticated and authorized the sender.
    fn authorization_is_upstream(&self) -> bool {
        false
    }

    /// Before the first start: the gateway may end the owner of the lock that this channel needs. `replace` checks the
    /// owner, ends it and says whether it is gone.
    fn allow_takeover(&self, _replace: Box<dyn Fn(&ScopedLockOwner) -> bool + Send + Sync>) {}

    /// Before the start after a lost connection: takes the messages that `previous` has and that the chat app does not
    /// send again.
    fn adopt_held_inbound(&self, _previous: &dyn Channel) {}

    /// The [`credential_fingerprint`] of this account. `None`: the channel has no secret that says which account it is.
    fn token_fingerprint(&self) -> Option<String> {
        None
    }

    /// The tools that the settings of this account name for one sender, instead of the usual ones of the chat app.
    async fn toolsets_for_source(&self, _source: &crate::SessionSource) -> Option<Vec<String>> {
        None
    }

    /// Whether a saved message of the chat can still have its turn. `digest` and `destination` are what the gateway saved
    /// with it, see [`crate::WebhookDelivery`].
    ///
    /// # Errors
    ///
    /// The reason if its route is gone or changed, or if its answer could go nowhere.
    async fn check_delivery(
        &self,
        _chat_id: &str,
        _digest: Option<&str>,
        _destination: &serde_json::Value,
    ) -> Result<(), &'static str> {
        Ok(())
    }

    /// Starts to receive messages. After a lost connection, `is_reconnect` says that no waiting message may get lost.
    async fn connect(&self, is_reconnect: bool) -> Result<Connected, ConnectError>;

    async fn disconnect(&self);

    /// Notify the channel when the gateway starts processing a message.
    async fn on_processing_start(&self, _event: &MessageEvent) {}

    /// Complete a waiting caller after a streamed, failed or cancelled turn.
    async fn on_processing_complete(
        &self,
        _event: &MessageEvent,
        _outcome: ProcessingOutcome,
        _streamed_final: Option<&str>,
    ) {
    }

    /// Sends a text. It can have Markdown and any length.
    async fn send(&self, to: &Recipient, text: &str) -> SendResult;

    async fn send_attempt(
        &self,
        to: &Recipient,
        text: &str,
        _file_attempted: &mut bool,
    ) -> SendResult {
        self.send(to, text).await
    }

    /// Sends only the parts of a text that nobody tried yet. `None`: there are none.
    async fn resume_partial_send(&self, _to: &Recipient, _error: &SendError) -> Option<SendResult> {
        None
    }

    /// Whether [`Self::send`] leaves out the end of this text, because it is too long.
    fn cuts_off(&self, _text: &str) -> bool {
        false
    }

    /// The longest text below a photo, in units of UTF-16, if the line below an answer can stand there
    /// (`media_caption_limit`).
    fn caption_limit(&self) -> Option<usize> {
        None
    }

    /// Takes the place of the last status with this key. Without that, each status is a new message.
    async fn send_or_update_status(&self, to: &Recipient, _key: &str, text: &str) -> SendResult {
        self.send(to, text).await
    }

    /// How a text goes into this chat app while it grows.
    fn streaming(&self) -> Streaming {
        Streaming::default()
    }

    /// Whether a chat of this kind shows a text that grows as a draft.
    fn supports_draft_streaming(&self, _kind: ChatKind) -> bool {
        false
    }

    /// Shows a draft. The same id replaces the last one. The whole text comes later with [`Self::send`].
    async fn send_draft(&self, _to: &Recipient, _id: i64, _text: &str) -> SendResult {
        Err(SendError::not_supported())
    }

    async fn chat_info(&self, chat_id: &str) -> ChatInfo;

    /// Whether [`Self::edit_message`] works. Without it, the chat gets no list of the tools, because each change of the
    /// list would be a new message (`send_progress_messages` in `gateway/run_turn_progress.py`).
    fn can_edit(&self) -> bool {
        false
    }

    /// Changes a message of ferrmes. `is_last` says that the text is complete. A text that is too long for the message
    /// goes on in new messages to `to`.
    async fn edit_message(
        &self,
        _to: &Recipient,
        _message_id: &str,
        _text: &str,
        _is_last: bool,
    ) -> SendResult {
        Err(SendError::not_supported())
    }

    /// Says if the message is gone.
    async fn delete_message(&self, _chat_id: &str, _message_id: &str) -> bool {
        false
    }

    /// The same for a message whose place a new one takes: it says `true` only if the message is gone now.
    async fn delete_message_confirmed(&self, chat_id: &str, message_id: &str) -> bool {
        self.delete_message(chat_id, message_id).await
    }

    /// Shows that an answer comes.
    async fn send_typing(&self, _to: &Recipient) {}

    async fn stop_typing(&self, _to: &Recipient) {}

    /// Sends an image that has a web address.
    async fn send_image(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        self.send(to, &with_caption(caption, url)).await
    }

    /// Sends an image that moves.
    async fn send_animation(&self, to: &Recipient, url: &str, caption: Option<&str>) -> SendResult {
        self.send_image(to, url, caption).await
    }

    async fn send_image_file(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
    ) -> SendResult {
        cannot_send(self, to, Media::Image, path, None, caption).await
    }

    async fn send_voice(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        cannot_send(self, to, Media::Voice, path, None, caption).await
    }

    /// Channels with distinct audio and voice uploads can honor the caller's choice.
    async fn send_audio(
        &self,
        to: &Recipient,
        path: &str,
        caption: Option<&str>,
        _is_voice: bool,
    ) -> SendResult {
        self.send_voice(to, path, caption).await
    }

    async fn send_video(&self, to: &Recipient, path: &str, caption: Option<&str>) -> SendResult {
        cannot_send(self, to, Media::Video, path, None, caption).await
    }

    /// Sends a file. The user sees `file_name`.
    async fn send_document(
        &self,
        to: &Recipient,
        path: &str,
        file_name: Option<&str>,
        caption: Option<&str>,
    ) -> SendResult {
        cannot_send(self, to, Media::Document, path, file_name, caption).await
    }

    /// Sends the images one after another, with a pause before each. It is a success if one of them arrives.
    async fn send_images(&self, to: &Recipient, images: &[Image], pause: Duration) -> SendResult {
        send_images_default(self, to, images, pause).await
    }

    /// If the chat app can show buttons under a question about a command.
    fn has_approval_buttons(&self) -> bool {
        false
    }

    /// Asks with buttons if a command may run.
    async fn send_command_approval(
        &self,
        _to: &Recipient,
        _request: &CommandApproval,
    ) -> SendResult {
        Err(SendError::not_supported())
    }

    /// Asks with buttons if a slash command may run.
    async fn send_slash_confirm(&self, _to: &Recipient, _request: &SlashConfirm) -> SendResult {
        Err(SendError::not_supported())
    }

    /// Sends a card with one button for each choice: `value`, `label` and `is_current`.
    async fn send_choice_picker(
        &self,
        _to: &Recipient,
        _title: &str,
        _choices: Vec<serde_json::Value>,
        _picker: Arc<dyn Picker>,
    ) -> SendResult {
        Err(SendError::not_supported())
    }

    /// Sends the card with the providers and their models. `provider` is the name of the current one, as a person reads
    /// it.
    async fn send_model_picker(
        &self,
        _to: &Recipient,
        _providers: Vec<serde_json::Value>,
        _model: &str,
        _provider: &str,
        _picker: Arc<dyn Picker>,
    ) -> SendResult {
        Err(SendError::not_supported())
    }

    /// Asks the question of an agent. Without buttons, the choices are a list with numbers.
    async fn send_question(&self, to: &Recipient, question: &Question) -> SendResult {
        send_question_default(self, to, question).await
    }
}

/// How a text goes into a chat app while it grows. The usual values are those of `BasePlatformAdapter` in Hermes.
#[derive(Clone, Copy, Debug)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a switch of an adapter of Hermes, and they say nothing about each other"
)]
pub struct Streaming {
    /// The longest text of one message.
    pub longest_message: usize,
    /// How the chat app counts the length of a text.
    pub unit: TextUnit,
    /// How long a text that grows may become, if a whole answer of that length fits into one message.
    pub overflow_limit: Option<usize>,
    /// Whether [`Channel::delete_message`] works.
    pub can_delete: bool,
    /// Whether the last change must come, also if the text stays the same (`REQUIRES_EDIT_FINALIZE`).
    pub needs_last_edit: bool,
    /// Whether the answer comes as a new message when the chat app wants a pause before the last change
    /// (`FALLBACK_ON_FINAL_EDIT_FLOOD`).
    pub falls_back_at_flood: bool,
    /// Whether the whole answer comes again when the last change failed (`RESEND_FINAL_ON_EMPTY_STREAM_FALLBACK`).
    pub resends_last: bool,
}

impl Default for Streaming {
    fn default() -> Self {
        Self {
            longest_message: 4096,
            unit: TextUnit::Character,
            overflow_limit: None,
            can_delete: false,
            needs_last_edit: false,
            falls_back_at_flood: false,
            resends_last: false,
        }
    }
}

pub(crate) async fn send_images_default<C: Channel + ?Sized>(
    channel: &C,
    to: &Recipient,
    images: &[Image],
    pause: Duration,
) -> SendResult {
    if images.is_empty() {
        return Err(SendError::new("no images to send"));
    }
    let name = channel.platform().log_name();
    let mut has_arrived = false;
    let mut shown = false;
    for Image { url, caption } in images {
        if !pause.is_zero() {
            sleep(pause).await;
        }
        info!(
            target: LOG,
            "[{name}] Sending image: {} (alt={} chars)",
            url_for_log(url, 80),
            caption.chars().count(),
        );
        let caption = (!caption.is_empty()).then_some(caption.as_str());
        let sent = if let Some(path) = url.strip_prefix("file://") {
            let path = percent_decode_str(path).decode_utf8_lossy();
            channel.send_image_file(to, &path, caption).await
        } else if is_animation(url) {
            channel.send_animation(to, url, caption).await
        } else {
            channel.send_image(to, url, caption).await
        };
        match sent {
            Ok(sent) => {
                has_arrived |= !sent.link_fallback;
                shown = true;
            }
            Err(error) => {
                shown |= error
                    .raw_response
                    .as_deref()
                    .is_some_and(|raw| crate::python::truth(&raw["failure_notice_sent"]));
                error!(target: LOG, "[{name}] Failed to send image: {error}");
            }
        }
    }
    if has_arrived {
        Ok(Sent::default())
    } else {
        Err(SendError {
            link_fallback: shown,
            ..SendError::new("all images failed to send")
        })
    }
}

pub(crate) async fn send_question_default<C: Channel + ?Sized>(
    channel: &C,
    to: &Recipient,
    question: &Question,
) -> SendResult {
    let notices = channel.gateway().settings().notices;
    let mut lines = vec![notices.question(&question.text)];
    if !question.choices.is_empty() {
        let hint = if question.takes_many {
            &notices.many_choices
        } else {
            &notices.one_choice
        };
        let choices = question.choices.iter().zip(1..);
        lines.push(String::new());
        lines.extend(choices.map(|(choice, number)| notices.choice(number, choice)));
        lines.extend([String::new(), hint.clone()]);
        channel.gateway().await_typed_answer(&question.id);
    }
    channel.send(to, &lines.join("\n")).await
}

/// An image with a web address, or with `file://` and a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub url: String,
    pub caption: String,
}

/// A question if a command may run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandApproval {
    pub request_id: Option<String>,
    pub session_key: String,
    pub command: String,
    /// Why ferrmes asks.
    pub reason: String,
    pub answers: Vec<ApprovalAnswer>,
    pub timeout_seconds: u64,
    pub smart_denied: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ApprovalAnswer {
    Once,
    Session,
    Always,
    Deny,
}

/// A question if a slash command may run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlashConfirm {
    pub id: String,
    pub session_key: String,
    pub title: String,
    pub text: String,
}

/// A question that an agent asks during its work.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Question {
    pub id: String,
    pub session_key: String,
    pub text: String,
    /// The answers to choose from. Without them, the user writes a text.
    pub choices: Vec<String>,
    /// If the user can choose more than one.
    pub takes_many: bool,
}

/// What a chat app says about a chat.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatInfo {
    pub name: String,
    pub kind: ChatKind,
    pub host: Option<String>,
    pub port: Option<i64>,
    pub subject: Option<String>,
    pub participants: Option<Vec<String>>,
    pub username: Option<String>,
    pub is_forum: bool,
    pub error: Option<String>,
}

impl ChatInfo {
    #[must_use]
    pub fn new(name: impl Into<String>, kind: ChatKind) -> Self {
        Self {
            name: name.into(),
            kind,
            host: None,
            port: None,
            subject: None,
            participants: None,
            username: None,
            is_forum: false,
            error: None,
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Media {
    Image,
    Voice,
    Video,
    Document,
}

/// Sends a text in place of a file that the chat app cannot take. The text never has the path, because it says how the
/// folders of this computer are named.
pub(crate) async fn cannot_send<C: Channel + ?Sized>(
    channel: &C,
    to: &Recipient,
    media: Media,
    path: &str,
    file_name: Option<&str>,
    caption: Option<&str>,
) -> SendResult {
    media_notice(channel, media, path, file_name, caption, async |body| {
        channel.send(to, body).await
    })
    .await
}

pub(crate) async fn media_notice<C: Channel + ?Sized>(
    channel: &C,
    media: Media,
    path: &str,
    file_name: Option<&str>,
    caption: Option<&str>,
    send: impl AsyncFnOnce(&str) -> SendResult,
) -> SendResult {
    let settings = channel.gateway().settings();
    let notices = settings.notices;
    let (method, kind, shown_kind) = match media {
        Media::Image => ("send_image_file", "image", &notices.image),
        Media::Voice => ("send_voice", "audio", &notices.audio),
        Media::Video => ("send_video", "video", &notices.video),
        Media::Document => ("send_document", "file", &notices.file),
    };
    let name = channel.platform().log_name();
    warn!(target: LOG, "[{name}] {method} fallback: native {kind} send unavailable for {path}");
    let notice = notices.media_failed(shown_kind, file_name);
    if settings.shows_warnings {
        return send(&with_caption(caption, &notice)).await;
    }
    if let Some(caption) = caption.filter(|caption| !caption.is_empty()) {
        // The file is lost, also when its caption arrives.
        if let Err(error) = send(caption).await
            && error.is_final
        {
            return Err(error);
        }
    }
    Err(SendError::new(notice))
}

pub(crate) fn with_caption(caption: Option<&str>, text: &str) -> String {
    match caption {
        Some(caption) if !caption.is_empty() => format!("{caption}\n{text}"),
        _ => text.to_owned(),
    }
}

fn is_animation(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or_default();
    path.to_lowercase().ends_with(".gif")
}

#[cfg(test)]
mod tests {
    use tokio::time::Instant;

    use super::*;
    use crate::testing::ScriptedChannel;

    #[tokio::test(start_paused = true)]
    async fn many_images_go_out_one_after_another() {
        let channel = ScriptedChannel::new([Ok(Sent::default()), Ok(Sent::default())]);
        let image = |url: &str, caption: &str| Image {
            url: url.to_owned(),
            caption: caption.to_owned(),
        };
        let images = [
            image("https://a/gif.png?a.gif", ""),
            image("https://a/2.GIF?x=1", "two"),
        ];
        let start = Instant::now();
        let to = Recipient::chat("chat");
        channel
            .send_images(&to, &images, Duration::from_secs(3))
            .await
            .unwrap();
        assert_eq!(start.elapsed().as_secs(), 6);
        let sent = channel.sent.into_inner().unwrap().into_iter();
        let sent: Vec<_> = sent.map(|(_, text)| text).collect();
        assert_eq!(
            sent,
            [
                "https://a/gif.png?a.gif",
                "animation: two\nhttps://a/2.GIF?x=1"
            ]
        );
    }
}

#[cfg(test)]
mod image_tests {
    use serde_json::{Value, json};

    use super::*;
    use crate::testing::{ScriptedChannel, read_json};

    #[tokio::test]
    async fn hermes_failed_image_link_is_neither_delivered_nor_shown() {
        let result = crate::send::link(Err(SendError::new("failed")));
        assert!(result.as_ref().unwrap_err().link_fallback);
        let channel = ScriptedChannel::new([result]);
        let image = Image {
            url: "https://example.test/a.png".into(),
            caption: String::new(),
        };
        let error = channel
            .send_images(&Recipient::chat("chat"), &[image], Duration::ZERO)
            .await
            .unwrap_err();
        assert!(!error.link_fallback);
    }

    #[tokio::test]
    async fn a_link_does_not_count_as_a_delivered_image() {
        let cases = read_json::<Value>("support_cases.json");
        let mut outcomes = Vec::new();
        for batch in cases["batches"].as_array().unwrap() {
            let batch = batch.as_array().unwrap();
            let results = batch.iter().map(|item| match item.as_str().unwrap() {
                "link" => Ok(Sent {
                    link_fallback: true,
                    ..Sent::default()
                }),
                "delivered" => Ok(Sent::default()),
                "error" => Err(SendError::new("failed")),
                "notice" => Err(SendError {
                    raw_response: Some(Box::new(serde_json::json!({"failure_notice_sent":true}))),
                    ..SendError::new("failed")
                }),
                label => panic!("Unknown outcome {label}"),
            });
            let channel = ScriptedChannel::new(results);
            let images = vec![
                Image {
                    url: "https://one.test/photo.jpg".to_owned(),
                    caption: String::new()
                };
                batch.len()
            ];
            outcomes.push(
                match channel
                    .send_images(&Recipient::chat("chat"), &images, Duration::ZERO)
                    .await
                {
                    Ok(sent) => json!([true, null, sent.link_fallback]),
                    Err(error) => json!([false, error.text, error.link_fallback]),
                },
            );
        }
        assert_eq!(
            json!(outcomes),
            read_json::<Value>("support_answers.json")["batches"]
        );
    }
}
