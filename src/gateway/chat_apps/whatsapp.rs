//! What the gateway does for `WhatsApp` and for no other chat app.
//!
//! Ported from `plugins/platforms/whatsapp/adapter.py`, `plugins/platforms/whatsapp/gateway_env.py` and
//! `gateway/platforms/access_policy_mixin.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{path::Path, sync::Arc};

use ferrmes_channels::{
    Channel, FileCache, Platform, SettingsError, UnusableChannel, WhatsAppChannel, WhatsAppPeople,
    WhatsAppRules, WhatsAppSettings,
};
use serde_json::{Map, Value};

use super::{
    app::{App, NoChannel},
    config::{AppProfile, Bridge, Warned},
    display::Shown,
    live::{LiveProfile, reading},
    port::Port,
    strip,
    variables::Variables,
};
use crate::gateway::config::is_yes;

const ENABLED: &str = "WHATSAPP_ENABLED";

/// A personal account that is linked with a QR code.
pub(crate) struct WhatsApp;

impl App for WhatsApp {
    fn platform(&self) -> Platform {
        Platform::WhatsApp
    }

    fn home_variable(&self) -> &'static str {
        "WHATSAPP_HOME_CHANNEL"
    }

    fn shown(&self) -> Shown {
        Shown::MEDIUM
    }

    /// The account itself is in the files of the session, so a word turns the app on.
    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned) {
        let Some(word) = variables.filled(ENABLED) else {
            return;
        };
        let lower = word.to_lowercase();
        profile.is_on_in_variables = ["true", "1", "yes"].contains(&strip(&lower));
        if profile.is_known && ["false", "0", "no"].contains(&lower.as_str()) {
            profile.enabled = false;
        } else if is_yes(word) {
            profile.turn_on(self, ENABLED, warned);
        }
    }

    fn can_connect(&self, profile: &AppProfile) -> bool {
        profile.is_on_in_variables || !profile.extra.is_empty()
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        let settings = reading(|| {
            let profile = live.profile();
            let mut extra = profile.extra.clone();
            for name in ["group_sessions_per_user", "thread_sessions_per_user"] {
                extra.extend(
                    profile
                        .bot_extra(name)
                        .map(|value| (name.to_owned(), value)),
                );
            }
            let live = Arc::clone(live);
            let home = live.home().to_owned();
            WhatsAppSettings::read(home, &extra, move |name| live.variable(name))
        });
        let channel: Arc<dyn Channel> = match settings {
            Ok(settings) => Arc::new(WhatsAppChannel::with_files(settings, gateway, files)),
            Err(error) => Arc::new(UnusableChannel::new(Platform::WhatsApp, gateway, error)),
        };
        Ok(channel)
    }

    /// `_YAML_BRIDGE`.
    fn bridge(
        &self,
        bridge: &mut Bridge,
        _yaml: &Value,
        block: &Map<String, Value>,
    ) -> Result<Map<String, Value>, SettingsError> {
        let mut extra = Map::new();
        for (name, variable) in [
            ("require_mention", "WHATSAPP_REQUIRE_MENTION"),
            ("dm_policy", "WHATSAPP_DM_POLICY"),
            ("group_policy", "WHATSAPP_GROUP_POLICY"),
        ] {
            if let Some(value) = block.get(name) {
                extra.insert(name.to_owned(), value.clone());
                bridge.set_lower(variable, value)?;
            }
        }
        if let Some(patterns) = block.get("mention_patterns") {
            extra.insert("mention_patterns".to_owned(), patterns.clone());
            bridge.set_text("WHATSAPP_MENTION_PATTERNS", patterns.to_string())?;
        }
        for (name, variable) in [
            ("free_response_chats", "WHATSAPP_FREE_RESPONSE_CHATS"),
            ("allow_from", "WHATSAPP_ALLOWED_USERS"),
            ("group_allow_from", "WHATSAPP_GROUP_ALLOWED_USERS"),
        ] {
            if let Some(list) = block.get(name).filter(|list| !list.is_null()) {
                extra.insert(name.to_owned(), list.clone());
                bridge.set(variable, list)?;
            }
        }
        Ok(extra)
    }

    fn names_its_trouble(&self) -> bool {
        true
    }

    fn has_own_policies(&self) -> bool {
        true
    }

    fn own_rules(&self, profile: &AppProfile, variables: &Variables) -> Option<WhatsAppRules> {
        let variable = |name: &str| variables.value(name).map(str::to_owned);
        Some(WhatsAppRules::read(&profile.extra, variable))
    }

    fn people(
        &self,
        home: &Path,
        profile: &AppProfile,
        user_home: Option<&str>,
    ) -> Option<WhatsAppPeople> {
        // Only a connection tells Hermes of a folder of its own (`register_bridge_session_dir`). Without one, a relay can
        // still bring messages.
        Some(if profile.enabled {
            WhatsAppPeople::of_bot(home, &profile.extra, user_home)
        } else {
            WhatsAppPeople::of_home(home)
        })
    }
}
