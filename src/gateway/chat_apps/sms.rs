//! What the gateway does for SMS and for no other chat app.
//!
//! Ported from `plugins/platforms/sms/gateway_env.py` and `register` in `plugins/platforms/sms/adapter.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::Arc;

use ferrmes_channels::{Channel, FileCache, Platform, SmsChannel, SmsSettings};
use serde_json::Value;

use super::{
    app::{App, NoChannel},
    config::{AppProfile, Found, Warned},
    display::Shown,
    live::LiveProfile,
    port::Port,
    variables::{Variables, is_blank},
};

const ACCOUNT: &str = "TWILIO_ACCOUNT_SID";
const TOKEN: &str = "TWILIO_AUTH_TOKEN";
/// The variables of Twilio that make Hermes look at SMS (`requires_env` in `plugin.yaml`).
const OF_TWILIO: [&str; 3] = [ACCOUNT, TOKEN, "TWILIO_PHONE_NUMBER"];

pub(crate) struct Sms;

impl App for Sms {
    fn platform(&self) -> Platform {
        Platform::Sms
    }

    fn home_variable(&self) -> &'static str {
        "SMS_HOME_CHANNEL"
    }

    fn shown(&self) -> Shown {
        Shown::MINIMAL
    }

    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned) {
        let has_text = |name: &str| variables.value(name).is_some_and(|value| !is_blank(value));
        let account = variables.filled(ACCOUNT);
        // An account of spaces is enough to start, as in Hermes. Only a token must have a text.
        profile.found = if account.is_some() && has_text(TOKEN) {
            Found::All
        } else if has_text(ACCOUNT) {
            Found::Part
        } else {
            Found::Nothing
        };
        let has_own_text = |(name, value): (&String, &String)| {
            name.to_uppercase().starts_with("SMS_") && !is_blank(value)
        };
        let is_named = profile.is_known
            || OF_TWILIO.into_iter().any(has_text)
            || variables.all().iter().any(has_own_text);
        if !is_named || account.is_none() {
            return;
        }
        profile.turn_on(self, ACCOUNT, warned);
        profile.set_api_key(variables.value(TOKEN).unwrap_or_default());
    }

    fn can_connect(&self, profile: &AppProfile) -> bool {
        profile.found != Found::Nothing || profile.has_key()
    }

    fn can_start(&self, profile: &AppProfile) -> bool {
        profile.found == Found::All
    }

    fn install_hint(&self) -> &'static str {
        " (pip install aiohttp)"
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        _files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        let profile = live.profile();
        let bots = profile.extra.get("bot_users").unwrap_or(&Value::Null);
        let settings = SmsSettings::read(|name| live.variable(name), bots)?;
        Ok(Arc::new(SmsChannel::new(settings, gateway)))
    }

    fn label(&self) -> &'static str {
        "SMS (Twilio)"
    }

    fn other_variables(&self) -> Option<&'static str> {
        Some("TWILIO_")
    }

    fn tells_its_end(&self) -> bool {
        false
    }
}
