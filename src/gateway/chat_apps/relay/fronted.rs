//! The chat apps behind a relay. Each one keeps its own settings, its own home channel and its own way to show things, and
//! the connection is the one of the relay.
//!
//! The values are those of `PlatformEntry` in `gateway/platform_registry.py` and in the plugins of Hermes Agent v1.0.8
//! (MIT, see test-kit/HERMES-LICENSE).

use std::sync::Arc;

use ferrmes_channels::{Channel, FileCache, Gateway, Platform};

use super::super::{
    app::{App, NoChannel},
    bots::APPS,
    config::{AppProfile, Warned},
    display::{Shown, Thoughts, ToolMode},
    live::LiveProfile,
    variables::Variables,
};

/// A chat app that only a relay connects.
struct Fronted {
    platform: Platform,
    label: &'static str,
    home_variable: &'static str,
    shown: Shown,
    is_pii_safe: bool,
}

const fn app(
    platform: Platform,
    label: &'static str,
    home_variable: &'static str,
    shown: Shown,
) -> Fronted {
    Fronted {
        platform,
        label,
        home_variable,
        shown,
        is_pii_safe: false,
    }
}

/// An app whose ids say who a person is, as a telephone number does.
const fn safe(
    platform: Platform,
    label: &'static str,
    home_variable: &'static str,
    shown: Shown,
) -> Fronted {
    Fronted {
        is_pii_safe: true,
        ..app(platform, label, home_variable, shown)
    }
}

const OF_DISCORD: Shown = Shown {
    thoughts: Thoughts::Small,
    ..Shown::HIGH
};
const OF_SLACK: Shown = Shown {
    tools: ToolMode::Off,
    heartbeats: false,
    busy_detail: false,
    ..Shown::MEDIUM
};

static FRONTED: [Fronted; 21] = [
    app(Platform::A2A, "A2A", "A2A_HOME_CHANNEL", Shown::UNTOLD),
    app(
        Platform::ApiServer,
        "Api_Server",
        "API_SERVER_HOME_CHANNEL",
        Shown::UNTOLD,
    ),
    safe(
        Platform::BlueBubbles,
        "BlueBubbles (iMessage)",
        "BLUEBUBBLES_HOME_CHANNEL",
        Shown::LOW,
    ),
    app(Platform::Buzz, "Buzz", "BUZZ_HOME_CHANNEL", Shown::MEDIUM),
    app(
        Platform::Discord,
        "Discord",
        "DISCORD_HOME_CHANNEL",
        OF_DISCORD,
    ),
    app(
        Platform::GoogleChat,
        "Google Chat",
        "GOOGLE_CHAT_HOME_CHANNEL",
        Shown::UNTOLD,
    ),
    app(Platform::Irc, "IRC", "IRC_HOME_CHANNEL", Shown::UNTOLD),
    app(Platform::Line, "LINE", "LINE_HOME_CHANNEL", Shown::UNTOLD),
    app(
        Platform::Local,
        "Local",
        "LOCAL_HOME_CHANNEL",
        Shown::UNTOLD,
    ),
    app(
        Platform::Matrix,
        "Matrix",
        "MATRIX_HOME_ROOM",
        Shown::MEDIUM,
    ),
    app(
        Platform::Mattermost,
        "Mattermost",
        "MATTERMOST_HOME_CHANNEL",
        Shown::MEDIUM,
    ),
    app(
        Platform::MsGraphWebhook,
        "Msgraph_Webhook",
        "MSGRAPH_WEBHOOK_HOME_CHANNEL",
        Shown::UNTOLD,
    ),
    safe(Platform::Ntfy, "ntfy", "NTFY_HOME_CHANNEL", Shown::UNTOLD),
    safe(
        Platform::Photon,
        "iMessage via Photon",
        "PHOTON_HOME_CHANNEL",
        Shown::LOW,
    ),
    app(Platform::Raft, "Raft", "RAFT_HOME_CHANNEL", Shown::UNTOLD),
    safe(
        Platform::Signal,
        "Signal",
        "SIGNAL_HOME_CHANNEL",
        Shown::LOW,
    ),
    safe(
        Platform::Simplex,
        "SimpleX Chat",
        "SIMPLEX_HOME_CHANNEL",
        Shown::UNTOLD,
    ),
    app(Platform::Slack, "Slack", "SLACK_HOME_CHANNEL", OF_SLACK),
    app(
        Platform::Teams,
        "Microsoft Teams",
        "TEAMS_HOME_CHANNEL",
        Shown::UNTOLD,
    ),
    safe(
        Platform::WhatsApp,
        "WhatsApp",
        "WHATSAPP_HOME_CHANNEL",
        Shown::MEDIUM,
    ),
    app(
        Platform::WhatsAppBusiness,
        "WhatsApp Business (Cloud)",
        "WHATSAPP_CLOUD_HOME_CHANNEL",
        Shown::LOW,
    ),
];

/// The app with the settings for the messages of a platform.
pub(in super::super) fn app_of(platform: Platform) -> &'static dyn App {
    let own = APPS.into_iter().find(|app| app.platform() == platform);
    let fronted = || FRONTED.iter().find(|app| app.platform == platform);
    own.or_else(|| fronted().map(|app| app as &dyn App))
        .unwrap_or(&super::Relay)
}

impl App for Fronted {
    fn platform(&self) -> Platform {
        self.platform
    }

    fn home_variable(&self) -> &'static str {
        self.home_variable
    }

    fn shown(&self) -> Shown {
        self.shown
    }

    /// The relay connects, so no variable turns the app on.
    fn take_variables(&self, _: &mut AppProfile, _: &Variables, _: &Warned) {}

    fn can_connect(&self, _: &AppProfile) -> bool {
        false
    }

    fn channel(
        &self,
        _: &Arc<LiveProfile>,
        _: Arc<dyn Gateway>,
        _: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        Err("only a relay connects this chat app".into())
    }

    fn label(&self) -> &'static str {
        self.label
    }

    fn is_pii_safe(&self) -> bool {
        self.is_pii_safe
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A platform without an entry here would get the settings of the relay.
    #[test]
    fn each_platform_has_its_own_app() {
        let names = [
            "a2a",
            "api_server",
            "bluebubbles",
            "buzz",
            "discord",
            "email",
            "google_chat",
            "irc",
            "line",
            "local",
            "matrix",
            "mattermost",
            "msgraph_webhook",
            "ntfy",
            "photon",
            "raft",
            "relay",
            "signal",
            "simplex",
            "slack",
            "sms",
            "teams",
            "telegram",
            "webhook",
            "whatsapp",
            "whatsapp_cloud",
        ];
        for name in names {
            let platform = Platform::from_name(name).unwrap();
            assert_eq!(app_of(platform).name(), name);
        }
    }
}
