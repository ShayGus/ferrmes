//! What the gateway does for Relay and for no other chat app.
//!
//! A relay is one connection to a connector, which brings the messages of many chat apps. Each message keeps the platform
//! that it comes from, so the chat, the settings and the texts are those of that platform, see [`fronted`].
//!
//! Ported from `_relay` in `gateway/config_env.py`, `gateway/relay/__init__.py` and the relay parts of
//! `gateway/run_startup.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

mod fronted;
mod receipt;
pub(super) mod threads;

use std::sync::{Arc, Weak};

use ferrmes_channels::{
    Channel, FileCache, Platform, RelayChannel, RelaySettings, SettingsError, python_text,
};
use ferrmes_tools::is_truthy_value;
use serde_json::{Map, Value};
use tracing::info;

use super::{
    app::{App, NoChannel},
    config::{AppProfile, Bridge, Warned, section},
    display::Shown,
    live::LiveProfile,
    port::Port,
    runner::Bot,
    strip,
    variables::Variables,
};
use crate::{
    brand,
    gateway::{self, plugins::live_settings},
};

pub(super) use {
    fronted::app_of,
    receipt::{Receipt, Taken},
};

const URL: &str = "GATEWAY_RELAY_URL";
/// The code of a connector that took the credentials back. Nobody has to repair this.
pub(super) const DISABLED: &str = "relay_disabled";

pub(crate) struct Relay;

impl App for Relay {
    fn platform(&self) -> Platform {
        Platform::Relay
    }

    fn home_variable(&self) -> &'static str {
        "RELAY_HOME_CHANNEL"
    }

    fn shown(&self) -> Shown {
        Shown::UNTOLD
    }

    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned) {
        let of_env = variables.value(URL).map_or_default(strip);
        let in_file = profile
            .extra
            .get("relay_url")
            .filter(|url| is_truthy_value(url));
        let in_file = in_file.map_or_default(python_text);
        let url = if of_env.is_empty() {
            strip(&in_file)
        } else {
            of_env
        };
        if url.is_empty() {
            return;
        }
        if of_env.is_empty() {
            profile.turn_on(self, URL, warned);
        } else {
            // The log has this case already, because it turns all other apps off.
            profile.switch_on();
        }
        let url = url.trim_end_matches('/');
        profile.extra.insert("relay_url".to_owned(), url.into());
    }

    fn can_connect(&self, profile: &AppProfile) -> bool {
        let mut urls = ["relay_url", "url"]
            .into_iter()
            .filter_map(|name| profile.extra.get(name));
        urls.any(is_truthy_value)
    }

    fn is_registered(&self, live: &Arc<LiveProfile>) -> bool {
        settings(live).url().is_some()
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        _files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        Ok(Arc::new(RelayChannel::new(settings(live), gateway)))
    }

    fn other_variables(&self) -> Option<&'static str> {
        Some("GATEWAY_RELAY_")
    }

    /// The policy for the connector reads these variables, and each of the three apps puts its setting there.
    fn bridge_top(
        &self,
        bridge: &mut Bridge,
        yaml: &Value,
        _platforms: &mut Map<String, Value>,
    ) -> Result<(), SettingsError> {
        for (name, variable) in [
            ("telegram", "TELEGRAM_ALLOW_BOTS"),
            ("discord", "DISCORD_ALLOW_BOTS"),
            ("slack", "SLACK_ALLOW_BOTS"),
        ] {
            let block = section(yaml, name).map(|(block, _)| block);
            if let Some(bots) = block.and_then(|block| block.get("allow_bots")) {
                bridge.set_lower(variable, bots)?;
            }
        }
        Ok(())
    }

    fn tells_its_end(&self) -> bool {
        false
    }
}

/// The settings of the connection, as the files have them now.
pub(super) fn settings(live: &Arc<LiveProfile>) -> RelaySettings {
    let yaml = live_settings().all(live.home());
    let settings = live.relay.get_or_init(|| {
        let lookup: Weak<LiveProfile> = Arc::downgrade(live);
        let home = live.home().to_owned();
        RelaySettings::read(home, &Value::Null, move |name| {
            lookup.upgrade()?.variable(name)
        })
        .with_session_authority(true)
    });
    let skin = brand::resolve_skin_for(live.home(), &yaml);
    let name = skin["branding"]["agent_name"].as_str().unwrap_or_default();
    settings
        .reread(&yaml.to_json(), live.usable_yaml())
        .with_agent_name(name)
}

/// Gets the credentials from the connector and tells it which messages it may bring, before the first connection
/// (`_start_register_plugins_relay_hooks` and `_start_relay_provision_retry`).
pub(super) async fn register(gateway: &Arc<gateway::Gateway>, bots: &[Arc<Bot>]) {
    let is_relay = |bot: &&Arc<Bot>| bot.live.app.platform() == Platform::Relay;
    let Some(bot) = bots.iter().find(is_relay) else {
        return;
    };
    let settings = settings(&bot.live);
    settings.self_provision().await;
    let Some(url) = settings.url() else {
        return;
    };
    info!(target: "gateway.run", "relay adapter registered (connector at {url})");
    let fronted = settings.identities().into_iter();
    bot.access
        .get_to_know(fronted.filter_map(|app| Platform::from_name(&app.platform)));
    settings.send_policy().await;
    if !settings.provision_pending().await {
        return;
    }
    let (again, drain) = (Arc::clone(bot), gateway.drain.clone());
    bot.spawn(async move {
        if settings.retry_self_provision(&drain).await {
            again.retry_now();
        }
    });
}
