//! What the gateway does for email and for no other chat app.
//!
//! Ported from `plugins/platforms/email/gateway_env.py` and `register` in `plugins/platforms/email/adapter.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::{Arc, LazyLock};

use ferrmes_channels::{
    Channel, EmailAccounts, EmailChannel, EmailConfig, EmailSettings, FileCache, Platform,
};
use ferrmes_tools::is_truthy_value;
use serde::Deserialize as _;
use serde_json::Value;
use tracing::error;

use super::{
    app::{App, NoChannel},
    config::{AppProfile, Found, Warned},
    display::Shown,
    live::LiveProfile,
    port::Port,
    variables::{Variables, is_blank},
};

const ADDRESS: &str = "EMAIL_ADDRESS";
const PASSWORD: &str = "EMAIL_PASSWORD";
const IMAP_HOST: &str = "EMAIL_IMAP_HOST";
const SMTP_HOST: &str = "EMAIL_SMTP_HOST";
/// Email starts only if the variables have all of them.
const NEEDED: [&str; 4] = [ADDRESS, PASSWORD, IMAP_HOST, SMTP_HOST];
/// The needed variables that the settings of the connection show too.
const SHOWN: [(&str, &str); 3] = [
    ("address", ADDRESS),
    ("imap_host", IMAP_HOST),
    ("smtp_host", SMTP_HOST),
];

/// Which letters of each mailbox an older connection saw. A new one goes on from there.
static ACCOUNTS: LazyLock<EmailAccounts> = LazyLock::new(EmailAccounts::default);

pub(crate) struct Email;

impl App for Email {
    fn platform(&self) -> Platform {
        Platform::Email
    }

    fn home_variable(&self) -> &'static str {
        "EMAIL_HOME_ADDRESS"
    }

    fn shown(&self) -> Shown {
        Shown::MINIMAL
    }

    fn take_variables(&self, profile: &mut AppProfile, variables: &Variables, warned: &Warned) {
        let has_text = |name: &&str| variables.value(name).is_some_and(|value| !is_blank(value));
        let with_text: Vec<_> = NEEDED.into_iter().filter(has_text).collect();
        profile.found = if with_text.len() == NEEDED.len() {
            Found::All
        } else if with_text.contains(&ADDRESS) {
            Found::Part
        } else {
            Found::Nothing
        };
        // Here a text of spaces counts as set, as in Hermes, but email does not start with it. Hermes does not look at an
        // app that no file names and that has nothing but spaces.
        let has_own_text = |(name, value): (&String, &String)| {
            name.to_uppercase().starts_with("EMAIL_") && !is_blank(value)
        };
        let is_named = profile.is_known || variables.all().iter().any(has_own_text);
        if !is_named || NEEDED.iter().any(|name| variables.filled(name).is_none()) {
            return;
        }
        let named = if with_text.is_empty() {
            &NEEDED
        } else {
            &*with_text
        };
        profile.turn_on(self, &named.join(", "), warned);
        for (setting, variable) in SHOWN {
            let value = variables.filled(variable).unwrap_or_default();
            profile.extra.insert(setting.to_owned(), value.into());
        }
    }

    fn can_connect(&self, profile: &AppProfile) -> bool {
        let has_address = || profile.extra.get("address").is_some_and(is_truthy_value);
        profile.found != Found::Nothing || profile.has_key() || has_address()
    }

    fn can_start(&self, profile: &AppProfile) -> bool {
        profile.found == Found::All
    }

    fn install_hint(&self) -> &'static str {
        " (Email uses the Python stdlib (smtplib/imaplib) — no extra deps)"
    }

    fn channel(
        &self,
        live: &Arc<LiveProfile>,
        gateway: Arc<Port>,
        files: FileCache,
    ) -> Result<Arc<dyn Channel>, NoChannel> {
        let extra = Value::Object(live.profile().extra.clone());
        let config = EmailConfig::deserialize(extra).unwrap_or_else(|problem| {
            error!(target: "gateway.config", "The settings of email cannot be read: {problem}");
            EmailConfig::default()
        });
        let live = Arc::clone(live);
        let settings = EmailSettings::read(move |name| live.variable(name), config);
        let accounts = ACCOUNTS.clone();
        Ok(Arc::new(EmailChannel::new(
            settings, gateway, accounts, files,
        )))
    }

    fn ignores_strangers(&self) -> bool {
        true
    }

    fn tells_its_end(&self) -> bool {
        false
    }
}
