//! What the gateway does for Telegram and for no other chat app.

pub(super) mod observed;
pub(super) mod settings;
pub(super) mod topics;

use std::{any::Any, sync::Arc, time::Duration};

use ferrmes_channels::{Channel, FileCache, Gateway, Platform, SettingsError, TelegramChannel};
use serde_json::{Map, Value};

use super::{
    app::{App, NoChannel},
    config::{AppProfile, Bridge, Warned},
    connection::Connection,
    display::{Shown, ToolMode},
    live::LiveProfile,
    variables::{Variables, is_blank},
};

pub(crate) struct Telegram;

/// The connection with what no other chat app has.
fn of_telegram(connection: &Connection) -> Option<&TelegramChannel> {
    let channel: &dyn Any = &*connection.channel;
    channel.downcast_ref()
}

impl App for Telegram {
    fn platform(&self) -> Platform {
        Platform::Telegram
    }

    fn home_variable(&self) -> &'static str {
        settings::HOME_CHANNEL
    }

    fn shown(&self) -> Shown {
        Shown {
            tools: ToolMode::Off,
            busy_detail: false,
            ..Shown::HIGH
        }
    }

    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned) {
        settings::take_variables(self, profile, variables, warned);
    }

    fn can_connect(&self, profile: &AppProfile) -> bool {
        let token = profile.token.as_deref();
        token.is_some_and(|token| !is_blank(token))
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<dyn Gateway>,
        files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        let settings = settings::of(live);
        Ok(Arc::new(TelegramChannel::new(settings, gateway, files)))
    }

    fn token_variable(&self) -> Option<&'static str> {
        Some(settings::TOKEN)
    }

    fn own_keys(&self) -> &'static [&'static str] {
        &settings::OWN_KEYS
    }

    fn bridge(
        &self,
        bridge: &mut Bridge,
        yaml: &Value,
        block: &Map<String, Value>,
    ) -> Result<Map<String, Value>, SettingsError> {
        settings::bridge(bridge, yaml, block)
    }

    fn bridge_top(
        &self,
        bridge: &mut Bridge,
        yaml: &Value,
        platforms: &mut Map<String, Value>,
    ) -> Result<(), SettingsError> {
        settings::bridge_top(bridge, yaml, platforms)
    }

    fn has_group_lists(&self) -> bool {
        true
    }

    fn allow_from_covers_groups(&self) -> bool {
        true
    }

    fn has_live_lists(&self) -> bool {
        true
    }

    fn can_allow_bots(&self) -> bool {
        true
    }

    /// The start does not hold up the gateway for the whole time that Telegram gets later.
    fn times_to_connect(&self) -> (Duration, Duration) {
        (Duration::from_secs(45), Duration::from_secs(180))
    }

    fn followup_grace(&self) -> Option<(&'static str, f64)> {
        Some(("HERMES_TELEGRAM_FOLLOWUP_GRACE_SECONDS", 3.0))
    }
}
