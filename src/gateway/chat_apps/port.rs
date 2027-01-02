//! The gateway, as the connection of a chat app sees it.

use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};

use ferrmes_approval::{AnswerPolicy, Answerer, answer_refusal};
use ferrmes_channels::{
    Admission, ApprovalAnswer, Channel, ChannelSettings, ChatKind, ConnectError, MessageEvent,
    Notices, Platform, Proxies, Recipient, RelayAnswerPolicy, RelayPromptAuthority,
    RelayPromptKind, SessionSource, WebhookRuntime,
};
use ferrmes_tools::BoxFuture;

use serde_json::Value;
use tracing::info;

use super::{
    access::Access,
    config::UnauthorizedDm,
    confirm::Answered,
    connection::Connection,
    display::is_true,
    ledger,
    live::LiveProfile,
    registry,
    runner::{Bot, DEGRADED, both},
    telegram::topics,
};
use crate::gateway::{Gateway, plugins};

/// The code and the text that the state file has while a connection lives and receives no messages.
#[derive(Clone)]
pub(super) struct Degraded {
    pub(super) code: Option<&'static str>,
    pub(super) text: String,
}

/// One connection of the bot.
pub(crate) struct Port {
    number: u64,
    pub(super) gateway: Weak<Gateway>,
    pub(super) bot: Weak<Bot>,
    channel: OnceLock<Weak<Connection>>,
    /// Why the connection receives no messages now, while it lives.
    degraded: Mutex<Option<Degraded>>,
}

impl Port {
    pub(super) fn new(number: u64, gateway: Weak<Gateway>, bot: Weak<Bot>) -> Self {
        Self {
            number,
            gateway,
            bot,
            channel: OnceLock::new(),
            degraded: Mutex::default(),
        }
    }

    pub(super) fn use_channel(&self, channel: &Arc<Connection>) {
        self.channel.get_or_init(|| Arc::downgrade(channel));
    }

    /// The gateway of the bot, until it ends.
    pub(in crate::gateway) fn gateway(&self) -> Option<Arc<Gateway>> {
        self.gateway.upgrade()
    }

    fn channel(&self) -> Option<Arc<Connection>> {
        self.channel.get()?.upgrade()
    }

    /// Whether a message can have a turn now.
    pub(super) fn is_ready(&self) -> bool {
        both(&self.gateway, &self.bot).is_some() && self.channel().is_some()
    }

    pub(super) fn degraded(&self) -> Option<Degraded> {
        let degraded = self.degraded.lock();
        degraded.unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// The variables that say how to reach the internet.
const PROXIES: [&str; 11] = [
    "HTTP_PROXY",
    "HTTPS_PROXY",
    "ALL_PROXY",
    "NO_PROXY",
    "http_proxy",
    "https_proxy",
    "all_proxy",
    "no_proxy",
    "REQUEST_METHOD",
    "NETRC",
    "HOME",
];

/// `gateway.trust_env`: whether the bot uses the proxies of the environment.
fn trusts_environment(setting: &Value) -> bool {
    match setting {
        Value::Null => true,
        Value::String(text) => !["0", "false", "no", "off"].contains(&&*text.trim().to_lowercase()),
        setting => is_true(setting),
    }
}

fn approval_choice(answer: ApprovalAnswer) -> &'static str {
    match answer {
        ApprovalAnswer::Once => "once",
        ApprovalAnswer::Session => "session",
        ApprovalAnswer::Always => "always",
        ApprovalAnswer::Deny => "deny",
    }
}

fn kind_of(name: &str) -> ChatKind {
    [ChatKind::Direct, ChatKind::Channel, ChatKind::Thread]
        .into_iter()
        .find(|kind| kind.as_str() == name)
        .unwrap_or(ChatKind::Group)
}

/// The settings that a channel needs, from the files of a chat app.
fn settings_of(live: &LiveProfile) -> ChannelSettings {
    let now = live.now();
    let settings = &now.choices.settings;
    let language = settings["display"]["language"].as_str();
    let language = language.unwrap_or("en").trim().to_lowercase();
    let proxies = trusts_environment(&settings["gateway"]["trust_env"]).then(|| {
        let set = PROXIES.iter().filter_map(|name| {
            let value = now.variable(name)?;
            Some(((*name).to_owned(), value.to_owned()))
        });
        Proxies::from_variables(set)
    });
    ChannelSettings {
        notices: Notices::in_language_or_english(&language),
        shows_warnings: now.display().shows_warnings(),
        proxies,
    }
}

impl ferrmes_channels::Gateway for Port {
    fn handle_message(&self, event: MessageEvent) {
        if let (Some(bot), Some(channel)) = (self.bot.upgrade(), self.channel()) {
            bot.desk.take(channel, event);
        }
    }

    fn admit_relayed(&self, event: MessageEvent) -> BoxFuture<'static, Admission> {
        let (Some(bot), Some(channel)) = (self.bot.upgrade(), self.channel()) else {
            return Box::pin(async { Admission::Retry });
        };
        let admission = bot.desk.take_relayed(channel, event);
        Box::pin(async move { admission.await.unwrap_or(Admission::Retry) })
    }

    fn observe_message(&self, event: MessageEvent) {
        if let Some(bot) = self.bot.upgrade() {
            bot.desk.observe(event);
        }
    }

    fn set_approval_card_deny_only(&self, session_key: &str, request_id: &str, restricted: bool) {
        if let Some(gateway) = self.gateway.upgrade() {
            gateway
                .agent
                .approvals()
                .restrict_gateway_approval_card_to_deny(session_key, request_id, restricted);
        }
    }

    fn approval_refusal(
        &self,
        session_key: &str,
        request_id: Option<&str>,
        actor: &str,
        answer: ApprovalAnswer,
    ) -> Option<String> {
        let (gateway, bot) = both(&self.gateway, &self.bot)?;
        let waiting = gateway
            .agent
            .approvals()
            .list_gateway_approval_authority(session_key);
        let (_, authority) = waiting
            .into_iter()
            .find(|(id, _)| request_id.is_none_or(|wanted| wanted == id))?;
        let choice = approval_choice(answer);
        if bot.live.app.platform() == Platform::Relay {
            return None;
        }
        let policy = match bot.live.commands(kind_of(&authority.chat_type)) {
            Ok(policy) => policy,
            Err(error) => return Some(error.to_string()),
        };
        let answerer = Answerer {
            actor_id: actor,
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        answer_refusal(&authority, &answerer, choice)
    }

    fn slash_confirm_refusal(&self, session_key: &str, id: &str, actor: &str) -> Option<String> {
        let bot = self.bot.upgrade()?;
        let talk = bot.desk.talks.of(session_key);
        let source = talk.question_source()?;
        let policy = match bot.access.commands(&source) {
            Ok(policy) => policy,
            Err(error) => return Some(error.to_string()),
        };
        let answerer = Answerer {
            actor_id: actor,
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        talk.question_refusal(id, &answerer)
    }

    fn resolve_approval(
        &self,
        session_key: &str,
        request_id: Option<&str>,
        actor: &str,
        answer: ApprovalAnswer,
    ) -> Result<bool, String> {
        let Some((gateway, bot)) = both(&self.gateway, &self.bot) else {
            return Ok(false);
        };
        let Some(request_id) = request_id.filter(|id| !id.is_empty()) else {
            return Ok(false);
        };
        let approvals = gateway.agent.approvals();
        let choice = approval_choice(answer);
        let platform = bot.live.app.platform();
        // The relay asked who may answer, and it knows more about the person.
        let policy = if platform == Platform::Relay {
            None
        } else {
            let waiting = approvals.list_gateway_approval_authority(session_key);
            let Some((_, authority)) = waiting.into_iter().find(|(id, _)| id == request_id) else {
                return Ok(false);
            };
            Some(
                bot.live
                    .commands(kind_of(&authority.chat_type))
                    .map_err(|error| error.to_string())?,
            )
        };
        let answerer = policy.as_ref().map(|policy| Answerer {
            actor_id: actor,
            policy: AnswerPolicy::Chat(policy),
            admitted: true,
        });
        let count = approvals.resolve_gateway_approval_card(
            session_key,
            choice,
            request_id,
            answerer.as_ref(),
        )?;
        if platform == Platform::Telegram {
            info!(
                target: "hermes_plugins.platforms__telegram.adapter",
                "Telegram button resolved {count} approval(s) for session {session_key} (choice={choice}, user={actor})"
            );
        }
        // After a tap in WhatsApp Business, Hermes types no more in this turn (`_handle_approval_tap`).
        if count > 0
            && platform != Platform::WhatsAppBusiness
            && let Some(channel) = self.channel()
            && let Some(talk) = bot.desk.talks.find(session_key)
            && let Some(chat_id) = talk.chat_of_turn()
        {
            channel.resume_typing(&chat_id);
        }
        Ok(count > 0)
    }

    fn resolve_slash_confirm(
        &self,
        session_key: &str,
        id: &str,
        actor: &str,
        answer: ApprovalAnswer,
    ) -> Result<Option<String>, String> {
        let (Some(bot), Some(channel)) = (self.bot.upgrade(), self.channel()) else {
            return Ok(None);
        };
        let talk = bot.desk.talks.of(session_key);
        let Some(source) = talk.question_source() else {
            return Ok(None);
        };
        let policy = bot.access.commands(&source);
        let policy = policy.map_err(|error| error.to_string())?;
        let answerer = Answerer {
            actor_id: actor,
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        match talk.press(id, answer.into(), &answerer) {
            Answered::Nothing => {}
            Answered::Refused(refusal) => return Err(refusal),
            // The command can take longer than the chat app waits for the answer to a button.
            Answered::Run(confirm, said) => bot.desk.confirm(channel, confirm, said),
        }
        Ok(None)
    }

    fn webhook_runtime(self: Arc<Self>) -> Option<Arc<dyn WebhookRuntime>> {
        Some(self)
    }

    /// No tool asks a person a question yet, so no button for an answer is still good.
    fn question_pending(&self, _id: &str) -> bool {
        false
    }

    fn try_await_typed_answer(&self, _id: &str) -> bool {
        false
    }

    fn telegram_topic_recovery<'a>(
        &'a self,
        source: &'a SessionSource,
    ) -> BoxFuture<'a, Option<String>> {
        Box::pin(async move {
            let gateway = self.gateway.upgrade()?;
            topics::last_topic(&gateway, source).await
        })
    }

    fn telegram_topic_transfer<'a>(
        &'a self,
        source: &'a SessionSource,
    ) -> BoxFuture<'a, Option<(String, bool)>> {
        Box::pin(async move {
            let (gateway, bot) = both(&self.gateway, &self.bot)?;
            let channel = self.channel()?;
            topics::topic_for_message(&gateway, &bot, &channel, source).await
        })
    }

    fn prune_telegram_topic(&self, chat: &str, thread: &str, _profile: Option<&str>) {
        if let Some((gateway, bot)) = both(&self.gateway, &self.bot) {
            let forget = topics::forget(gateway, chat.to_owned(), thread.to_owned());
            bot.desk.spawn(forget);
        }
    }

    fn telegram_menu(&self, limit: usize) -> Option<(Vec<(String, String)>, usize)> {
        let bot = self.bot.upgrade()?;
        let extra = Value::Object(bot.live.profile().extra.clone());
        let has_verbose = bot.live.now().display().allows_verbose();
        // As in Hermes, a menu says nothing about plugins that do not work.
        let gateway = self.gateway.upgrade()?;
        let of_plugins = plugins::commands(gateway.home.path()).unwrap_or_default();
        Some(registry::menu(&extra, limit, has_verbose, &of_plugins))
    }

    fn replacement(&self, _profile: Option<&str>) -> Option<Arc<dyn Channel>> {
        let connection = self.bot.upgrade()?.channel()?;
        Some(Arc::clone(&connection.channel))
    }

    fn await_typed_answer(&self, _question_id: &str) {}

    fn settings(&self) -> ChannelSettings {
        let bot = self.bot.upgrade();
        bot.map_or_else(
            || ChannelSettings {
                notices: Notices::in_language_or_english("en"),
                shows_warnings: false,
                proxies: None,
            },
            |bot| settings_of(&bot.live),
        )
    }

    fn settings_for_source(&self, source: &SessionSource) -> ChannelSettings {
        let bot = self.bot.upgrade();
        bot.map_or_else(|| self.settings(), |bot| settings_of(&bot.live_of(source)))
    }

    fn relay_answer_policy(&self, source: &SessionSource) -> Option<RelayAnswerPolicy> {
        let policy = self.bot.upgrade()?.access.commands(source).ok()?;
        Some(RelayAnswerPolicy {
            admins: policy.admin_user_ids.into_iter().collect(),
            allowed_commands: policy.user_allowed_commands.into_iter().collect(),
            enabled: policy.enabled,
        })
    }

    fn relay_prompt_authority(
        &self,
        _source: &SessionSource,
        kind: RelayPromptKind,
        session: &str,
        id: Option<&str>,
        _option: &str,
    ) -> Option<RelayPromptAuthority> {
        let (gateway, bot) = both(&self.gateway, &self.bot)?;
        let (authority, invocation_keys) = match kind {
            RelayPromptKind::Approval => {
                let waiting = gateway
                    .agent
                    .approvals()
                    .list_gateway_approval_authority(session);
                let mut asked = waiting
                    .into_iter()
                    .filter(|(own, _)| id.is_none_or(|id| id == own));
                (asked.next()?.1, Vec::new())
            }
            RelayPromptKind::Slash => bot.desk.talks.of(session).question_authority(id?)?,
            // No tool asks a person a question yet.
            RelayPromptKind::Question => return None,
        };
        Some(RelayPromptAuthority {
            requester_id: authority.requester_id,
            requester_name: authority.requester_name,
            approvers: Some(authority.approvers),
            approvers_only: authority.approvers_only,
            invocation_keys,
        })
    }

    /// Hermes marks the lane of the chat here, and no turn of a relay has that lane. So the turn goes on
    /// (`interrupt_session_activity`).
    fn interrupt_relay(&self, _session_key: &str, chat_id: &str) {
        let (Some(bot), Some(channel)) = (self.bot.upgrade(), self.channel()) else {
            return;
        };
        let chat = chat_id.to_owned();
        bot.desk.spawn(async move {
            channel.stop_typing(&Recipient::chat(chat)).await;
        });
    }

    fn relay_platform_ready(&self, platform: &str) {
        let Some((gateway, bot)) = both(&self.gateway, &self.bot) else {
            return;
        };
        let is_own = bot.channel().zip(self.channel());
        if !is_own.is_some_and(|(now, own)| Arc::ptr_eq(&now, &own)) {
            return;
        }
        let app = platform.to_owned();
        bot.clone().spawn(async move {
            ledger::redeliver_through_relay(&gateway, &bot, &app).await;
        });
    }

    fn has_slack_plugin_command(&self, name: &str) -> bool {
        let Some(gateway) = self.gateway.upgrade() else {
            return false;
        };
        let of_plugins = plugins::commands(gateway.home.path()).unwrap_or_default();
        of_plugins.iter().any(|command| command.name == name)
    }

    fn is_sender_authorized(&self, user: &str, kind: ChatKind, chat: &str) -> Option<bool> {
        let access = &self.bot.upgrade()?.access;
        Some(!user.is_empty() && access.may_press(user, kind, chat, false))
    }

    fn telegram_authorized(
        &self,
        user: &str,
        kind: ChatKind,
        chat: &str,
        bot: bool,
        _thread: Option<&str>,
        _allow_bots: bool,
    ) -> Option<bool> {
        Some(self.bot.upgrade()?.access.may_press(user, kind, chat, bot))
    }

    fn telegram_answers_strangers(&self) -> Option<bool> {
        let now = self.bot.upgrade()?.live.now();
        Some(Access::for_strangers(&now) != UnauthorizedDm::Ignore)
    }

    fn notify_fatal_error(&self, error: ConnectError) {
        if let Some((gateway, bot)) = both(&self.gateway, &self.bot) {
            bot.has_failed(gateway, self.number, &error);
        }
    }

    fn set_degraded(&self, _platform: Platform, reason: Option<(&'static str, &str)>) {
        let Some((gateway, bot)) = both(&self.gateway, &self.bot) else {
            return;
        };
        {
            let mut degraded = self.degraded.lock().unwrap_or_else(PoisonError::into_inner);
            *degraded = reason.map(|(code, text)| {
                if bot.live.app.names_its_trouble() {
                    Degraded {
                        code: Some(code),
                        text: text.to_owned(),
                    }
                } else {
                    Degraded {
                        code: None,
                        text: DEGRADED.to_owned(),
                    }
                }
            });
        }
        bot.receiving_changed(&gateway, self.number);
    }
}
