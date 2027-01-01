//! The gateway, as the connection of a chat app sees it.

use std::sync::{
    Arc, OnceLock, Weak,
    atomic::{AtomicBool, Ordering::Relaxed},
};

use ferrmes_approval::{AnswerPolicy, Answerer, SlashAccessPolicy, answer_refusal};
use ferrmes_channels::{
    ApprovalAnswer, Channel, ChannelSettings, ChatKind, ConnectError, MessageEvent, Notices,
    Platform, Proxies, SessionSource, WebhookRuntime,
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
    registry,
    runner::{Bot, both},
    telegram::topics,
};
use crate::gateway::{Gateway, plugins};

/// One connection of the bot.
pub(super) struct Port {
    number: u64,
    pub(super) gateway: Weak<Gateway>,
    pub(super) bot: Weak<Bot>,
    channel: OnceLock<Weak<Connection>>,
    /// The connection lives, but receives no messages now.
    is_degraded: AtomicBool,
}

impl Port {
    pub(super) fn new(number: u64, gateway: Weak<Gateway>, bot: Weak<Bot>) -> Self {
        Self {
            number,
            gateway,
            bot,
            channel: OnceLock::new(),
            is_degraded: AtomicBool::new(false),
        }
    }

    pub(super) fn use_channel(&self, channel: &Arc<Connection>) {
        self.channel.get_or_init(|| Arc::downgrade(channel));
    }

    fn channel(&self) -> Option<Arc<Connection>> {
        self.channel.get()?.upgrade()
    }

    pub(super) fn is_degraded(&self) -> bool {
        self.is_degraded.load(Relaxed)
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

fn kind_of(name: &str) -> ChatKind {
    [ChatKind::Direct, ChatKind::Channel, ChatKind::Thread]
        .into_iter()
        .find(|kind| kind.as_str() == name)
        .unwrap_or(ChatKind::Group)
}

fn commands_of(bot: &Bot, kind: ChatKind) -> Result<SlashAccessPolicy, String> {
    bot.access.commands(kind).map_err(|error| error.to_string())
}

impl ferrmes_channels::Gateway for Port {
    fn handle_message(&self, event: MessageEvent) {
        if let (Some(bot), Some(channel)) = (self.bot.upgrade(), self.channel()) {
            bot.desk.take(channel, event);
        }
    }

    fn observe_message(&self, event: MessageEvent) {
        if let Some(bot) = self.bot.upgrade() {
            bot.desk.observe(event);
        }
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
        let approvals = gateway.agent.approvals();
        let waiting = approvals.list_gateway_approval_authority(session_key);
        let asked = waiting
            .into_iter()
            .find(|(id, _)| request_id.is_none_or(|wanted| wanted == id));
        let Some((id, authority)) = asked else {
            return Ok(false);
        };
        let choice = match answer {
            ApprovalAnswer::Once => "once",
            ApprovalAnswer::Session => "session",
            ApprovalAnswer::Always => "always",
            ApprovalAnswer::Deny => "deny",
        };
        let policy = commands_of(&bot, kind_of(&authority.chat_type))?;
        let answerer = Answerer {
            actor_id: actor,
            policy: AnswerPolicy::Chat(&policy),
            admitted: true,
        };
        if let Some(refusal) = answer_refusal(&authority, &answerer, choice) {
            return Err(refusal);
        }
        let count = approvals.resolve_gateway_approval(session_key, choice, false, None, Some(&id));
        info!(
            target: "hermes_plugins.platforms__telegram.adapter",
            "Telegram button resolved {count} approval(s) for session {session_key} (choice={choice}, user={actor})"
        );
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
        let Some(kind) = talk.question_kind() else {
            return Ok(None);
        };
        let policy = commands_of(&bot, kind)?;
        match talk.press(id, answer.into(), actor, &policy) {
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
        let Some(bot) = self.bot.upgrade() else {
            return ChannelSettings {
                notices: Notices::in_language_or_english("en"),
                shows_warnings: false,
                proxies: None,
            };
        };
        let now = bot.live.now();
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
        // Hermes writes no code and no cause (`DEGRADED_STATUS_CODE`).
        self.is_degraded.store(reason.is_some(), Relaxed);
        if let Some((gateway, bot)) = both(&self.gateway, &self.bot) {
            bot.receiving_changed(&gateway, self.number);
        }
    }
}
