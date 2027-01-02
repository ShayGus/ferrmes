//! What the gateway does for a business account of `WhatsApp` and for no other chat app.
//!
//! Ported from `plugins/platforms/whatsapp_cloud/gateway_env.py` and `register` in
//! `plugins/platforms/whatsapp_cloud/adapter.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{path::Path, sync::Arc};

use ferrmes_channels::{
    Channel, FileCache, Platform, WhatsAppBusinessChannel, WhatsAppBusinessSettings,
    WhatsAppPeople, WhatsAppRules, python_int,
};
use serde_json::Value;

use super::{
    app::{App, NoChannel},
    config::{AppProfile, Found, Warned},
    display::{Shown, is_true},
    live::{LiveProfile, reading},
    port::Port,
    variables::{Variables, is_blank},
};

const NUMBER: &str = "WHATSAPP_CLOUD_PHONE_NUMBER_ID";
const TOKEN: &str = "WHATSAPP_CLOUD_ACCESS_TOKEN";
const OTHERS: [(&str, &str); 7] = [
    ("app_id", "WHATSAPP_CLOUD_APP_ID"),
    ("app_secret", "WHATSAPP_CLOUD_APP_SECRET"),
    ("waba_id", "WHATSAPP_CLOUD_WABA_ID"),
    ("verify_token", "WHATSAPP_CLOUD_VERIFY_TOKEN"),
    ("webhook_host", "WHATSAPP_CLOUD_WEBHOOK_HOST"),
    ("webhook_path", "WHATSAPP_CLOUD_WEBHOOK_PATH"),
    ("api_version", "WHATSAPP_CLOUD_API_VERSION"),
];

/// A business account that is connected through the servers of Meta.
pub(crate) struct WhatsAppBusiness;

impl App for WhatsAppBusiness {
    fn platform(&self) -> Platform {
        Platform::WhatsAppBusiness
    }

    fn home_variable(&self) -> &'static str {
        "WHATSAPP_CLOUD_HOME_CHANNEL"
    }

    fn shown(&self) -> Shown {
        Shown::LOW
    }

    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned) {
        let has_text = |name: &str| variables.value(name).is_some_and(|value| !is_blank(value));
        if has_text(NUMBER) && has_text(TOKEN) {
            profile.found = Found::All;
        }
        let (Some(number), Some(token)) = (variables.filled(NUMBER), variables.filled(TOKEN))
        else {
            return;
        };
        // Values of spaces do not make Hermes look at this app.
        let prefix = self.variable("");
        let has_own_text = |(name, value): (&String, &String)| {
            name.to_uppercase().starts_with(&prefix) && !is_blank(value)
        };
        if !profile.is_known && !variables.all().iter().any(has_own_text) {
            return;
        }
        let named: Vec<_> = [NUMBER, TOKEN]
            .into_iter()
            .filter(|name| has_text(name))
            .collect();
        let named = if named.is_empty() {
            vec![NUMBER, TOKEN]
        } else {
            named
        };
        profile.turn_on(self, &named.join(", "), warned);
        let mut put = |name: &str, value: Value| profile.extra.insert(name.to_owned(), value);
        put("phone_number_id", number.into());
        put("access_token", token.into());
        for (name, variable) in OTHERS {
            if let Some(value) = variables.filled(variable) {
                put(name, value.into());
            }
        }
        let port = variables.filled("WHATSAPP_CLOUD_WEBHOOK_PORT");
        if let Some(port) = port.and_then(|port| python_int(port).ok()?.parse::<i64>().ok()) {
            put("webhook_port", port.into());
        }
    }

    fn can_connect(&self, profile: &AppProfile) -> bool {
        let has = |name: &str| profile.extra.get(name).is_some_and(is_true);
        profile.found == Found::All
            || profile.has_key()
            || (has("phone_number_id") && has("access_token"))
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        _files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        let settings = reading(|| {
            let extra = live.profile().extra.clone();
            let live = Arc::clone(live);
            let home = live.home().to_owned();
            WhatsAppBusinessSettings::read(home, &extra, move |name| live.variable(name))
        })?;
        Ok(Arc::new(WhatsAppBusinessChannel::new(settings, gateway)))
    }

    fn label(&self) -> &'static str {
        "WhatsApp Business (Cloud)"
    }

    fn own_rules(&self, profile: &AppProfile, variables: &Variables) -> Option<WhatsAppRules> {
        let variable = |name: &str| variables.value(name).map(str::to_owned);
        Some(WhatsAppRules::read_business(&profile.extra, variable))
    }

    fn people(
        &self,
        home: &Path,
        _profile: &AppProfile,
        _user_home: Option<&str>,
    ) -> Option<WhatsAppPeople> {
        Some(WhatsAppPeople::of_home(home))
    }
}
