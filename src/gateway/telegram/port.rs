//! The gateway, as the Telegram connection sees it.

use std::sync::{Mutex, OnceLock, PoisonError, Weak};

use ferrmes_channels::{
    ChannelSettings, ChatKind, ConnectError, MessageEvent, Notices, Platform, Proxies,
    TelegramChannel,
};

use super::runner::{Bot, both};
use crate::gateway::{Gateway, plugins::live_settings};

/// The code of the reason why a live connection receives no messages now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Recovery(pub(super) &'static str);

/// One connection of the bot.
pub(super) struct Port {
    number: u64,
    gateway: Weak<Gateway>,
    bot: Weak<Bot>,
    channel: OnceLock<Weak<TelegramChannel>>,
    recovery: Mutex<Option<Recovery>>,
}

impl Port {
    pub(super) fn new(number: u64, gateway: Weak<Gateway>, bot: Weak<Bot>) -> Self {
        Self {
            number,
            gateway,
            bot,
            channel: OnceLock::new(),
            recovery: Mutex::default(),
        }
    }

    pub(super) fn use_channel(&self, channel: &std::sync::Arc<TelegramChannel>) {
        self.channel
            .get_or_init(|| std::sync::Arc::downgrade(channel));
    }

    pub(super) fn recovery(&self) -> Option<Recovery> {
        *self
            .recovery
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl ferrmes_channels::Gateway for Port {
    fn handle_message(&self, event: MessageEvent) {
        let _ = event;
    }

    fn await_typed_answer(&self, _question_id: &str) {}

    fn settings(&self) -> ChannelSettings {
        let yaml = self.gateway.upgrade().map(|gateway| {
            live_settings()
                .all(gateway.home.path())
                .to_json()
        });
        let language = yaml
            .as_ref()
            .and_then(|yaml| yaml["display"]["language"].as_str())
            .map(|code| code.trim().to_lowercase());
        ChannelSettings {
            notices: language
                .and_then(|code| Notices::in_language(&code))
                .or_else(|| Notices::in_language("en"))
                .expect("the texts have English"),
            shows_warnings: true,
            proxies: Some(Proxies::from_variables(std::env::vars())),
        }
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

    fn notify_fatal_error(&self, error: ConnectError) {
        if let Some((gateway, bot)) = both(&self.gateway, &self.bot) {
            bot.has_failed(gateway, self.number, &error);
        }
    }

    fn set_degraded(&self, _platform: Platform, reason: Option<(&'static str, &str)>) {
        let recovery = reason.map(|(code, _)| Recovery(code));
        *self
            .recovery
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = recovery;
        if let Some((gateway, bot)) = both(&self.gateway, &self.bot) {
            bot.recovery_changed(&gateway, self.number, recovery);
        }
    }
}
