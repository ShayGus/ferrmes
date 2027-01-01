//! The password and ports come only from the profile. A few settings in
//! config.yaml deliberately take precedence over its environment variables.

use std::{collections::HashSet, sync::Arc, time::Duration};

use serde::{Deserialize, Deserializer};
use serde_json::Value;

fn tls<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Null => None,
        Value::String(s) => Some(matches!(
            strip(&s).to_lowercase().as_str(),
            "1" | "true" | "yes" | "on"
        )),
        value => Some(crate::python::truth(&value)),
    })
}
/// `str(value or "")`.
fn text<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    let value = Value::deserialize(d)?;
    Ok(if crate::python::truth(&value) {
        crate::python_text(&value)
    } else {
        String::new()
    })
}
fn flag<'de, D: Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(crate::python::truth(&Value::deserialize(d)?))
}
fn auth<'de, D: Deserializer<'de>>(d: D) -> Result<Option<bool>, D::Error> {
    flag(d).map(Some)
}
fn bots<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    Ok(crate::event::bot_users(&Value::deserialize(d)?))
}

use tracing::warn;

use super::LOG;
use crate::{
    ConnectError,
    python::{parse_int, str_repr, strip},
};

const REQUIRED: [&str; 4] = [
    "EMAIL_ADDRESS",
    "EMAIL_PASSWORD",
    "EMAIL_IMAP_HOST",
    "EMAIL_SMTP_HOST",
];

/// Values under `platforms.email` in the gateway configuration.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct EmailConfig {
    #[serde(deserialize_with = "text")]
    pub address: String,
    #[serde(deserialize_with = "text")]
    pub imap_host: String,
    #[serde(deserialize_with = "text")]
    pub smtp_host: String,
    #[serde(deserialize_with = "text")]
    pub imap_security: String,
    #[serde(deserialize_with = "text")]
    pub smtp_security: String,
    #[serde(deserialize_with = "tls")]
    pub imap_tls_verify: Option<bool>,
    #[serde(deserialize_with = "tls")]
    pub smtp_tls_verify: Option<bool>,
    #[serde(deserialize_with = "text")]
    pub authserv_id: String,
    #[serde(deserialize_with = "auth")]
    pub require_authenticated_sender: Option<bool>,
    #[serde(deserialize_with = "text")]
    pub unauthorized_dm_behavior: String,
    #[serde(deserialize_with = "flag")]
    pub skip_attachments: bool,
    #[serde(deserialize_with = "bots")]
    pub bot_users: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Security {
    Tls,
    StartTls,
    Plain,
}

impl Security {
    fn read(value: &str, default: Self) -> Self {
        match strip(value).to_lowercase().replace(['-', '_'], "").as_str() {
            "ssl" | "tls" | "implicit" => Self::Tls,
            "starttls" => Self::StartTls,
            "plain" | "none" => Self::Plain,
            "" => default,
            _ => {
                warn!(target: LOG, "Unknown email security mode {}; using '{}'", str_repr(value), default.as_str());
                default
            }
        }
    }

    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Tls => "tls",
            Self::StartTls => "starttls",
            Self::Plain => "plain",
        }
    }
}

pub(super) struct Server {
    pub host: String,
    // Keep the full number for the connection error, like the common listener.
    pub port: String,
    pub security: Security,
    pub verify: bool,
    pub timeout: Option<Duration>,
}

impl Server {
    pub(super) fn smtp(
        variable: &dyn Fn(&str) -> Option<String>,
        config: &EmailConfig,
        standalone: bool,
    ) -> Self {
        let port = variable("EMAIL_SMTP_PORT")
            .and_then(|s| parse_int(&s).ok())
            .unwrap_or_else(|| "587".into());
        let default = if port == "465" {
            Security::Tls
        } else {
            Security::StartTls
        };
        let security = variable("EMAIL_SMTP_SECURITY").filter(|v| !v.is_empty());
        let host = if standalone && !config.smtp_host.is_empty() {
            config.smtp_host.clone()
        } else {
            variable("EMAIL_SMTP_HOST")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| config.smtp_host.clone())
        };
        let verify = variable("EMAIL_SMTP_TLS_VERIFY").unwrap_or_default();
        Self {
            host: if standalone {
                host
            } else {
                strip(&host).to_owned()
            },
            port,
            security: Security::read(
                security.as_deref().unwrap_or(&config.smtp_security),
                default,
            ),
            verify: match strip(&verify).to_lowercase().as_str() {
                "" => config.smtp_tls_verify.unwrap_or(true),
                "1" | "true" | "yes" | "on" => true,
                _ => false,
            },
            timeout: (!standalone).then_some(super::transport::TIMEOUT),
        }
    }
}

type Variables = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Settings and the secret scope of one email account. No lookup falls
/// through to the process environment when a profile omits a setting.
pub struct EmailSettings {
    pub(super) address: String,
    pub(super) password: String,
    pub(super) imap: Server,
    pub(super) smtp: Server,
    pub(super) interval: Duration,
    pub(super) pin: String,
    pub(super) require_auth: bool,
    pub(super) answer_unknown: bool,
    pub(super) skip_attachments: bool,
    pub(super) bots: Vec<String>,
    variables: Arc<Variables>,
}

pub(super) struct Allowed {
    pub addresses: HashSet<String>,
    pub open: bool,
}

impl EmailSettings {
    /// True when all four required credentials are present in this profile.
    /// The gateway checks this before considering config-only accounts.
    pub fn requirements_met(variable: impl Fn(&str) -> Option<String>) -> bool {
        REQUIRED
            .iter()
            .all(|name| variable(name).is_some_and(|s| !strip(&s).is_empty()))
    }

    /// Read the connection settings once. The sender lists are looked up
    /// again before fetching and before dispatch, as in the Python adapter.
    #[must_use]
    pub fn read(
        variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
        config: EmailConfig,
    ) -> Self {
        let read = |name: &str| variable(name).unwrap_or_default();
        let setting = |name: &str, fallback: String| {
            variable(name).filter(|v| !v.is_empty()).unwrap_or(fallback)
        };
        let integer = |name: &str, fallback: u16| {
            parse_int(&read(name)).unwrap_or_else(|_| fallback.to_string())
        };
        let boolean = |name: &str, fallback: bool| match strip(&read(name)).to_lowercase().as_str()
        {
            "" => fallback,
            "1" | "true" | "yes" | "on" => true,
            _ => false,
        };
        let imap_security = variable("EMAIL_IMAP_SECURITY").filter(|v| !v.is_empty());
        let security = Security::read(
            imap_security.as_deref().unwrap_or(&config.imap_security),
            Security::Tls,
        );
        let smtp = Server::smtp(&variable, &config, false);
        let pin = if config.authserv_id.is_empty() {
            read("EMAIL_AUTHSERV_ID")
        } else {
            config.authserv_id
        };
        let interval = integer("EMAIL_POLL_INTERVAL", 15);
        let seconds = if interval.starts_with('-') {
            0
        } else {
            interval.parse().unwrap_or(u64::MAX)
        };
        Self {
            address: strip(&setting("EMAIL_ADDRESS", config.address)).to_owned(),
            password: read("EMAIL_PASSWORD"),
            imap: Server {
                timeout: Some(super::transport::TIMEOUT),
                host: strip(&setting("EMAIL_IMAP_HOST", config.imap_host)).to_owned(),
                port: integer("EMAIL_IMAP_PORT", 993),
                security,
                verify: boolean(
                    "EMAIL_IMAP_TLS_VERIFY",
                    config.imap_tls_verify.unwrap_or(true),
                ),
            },
            smtp,
            interval: Duration::from_secs(seconds),
            pin: strip(&pin).to_lowercase(),
            require_auth: config
                .require_authenticated_sender
                .unwrap_or_else(|| !boolean("EMAIL_TRUST_FROM_HEADER", false)),
            answer_unknown: matches!(
                strip(&config.unauthorized_dm_behavior)
                    .to_lowercase()
                    .as_str(),
                "pair" | "decline"
            ),
            skip_attachments: config.skip_attachments,
            bots: config
                .bot_users
                .into_iter()
                .map(|id| strip(&id).to_owned())
                .collect(),
            variables: Arc::new(variable),
        }
    }

    /// The home chat, when configured by this account's environment.
    #[must_use]
    pub fn home_address(&self) -> Option<String> {
        (self.variables)("EMAIL_HOME_ADDRESS").filter(|address| !address.is_empty())
    }

    pub(super) fn check(&self) -> Result<(), ConnectError> {
        let values = [
            &self.address,
            &self.password,
            &self.imap.host,
            &self.smtp.host,
        ];
        let missing: Vec<_> = REQUIRED
            .into_iter()
            .zip(values)
            .filter_map(|(name, value)| value.is_empty().then_some(name))
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        let missing = missing.join(", ");
        Err(ConnectError::Fatal {
            code: "email_missing_configuration",
            text: format!(
                "Not configured — missing {missing}. Set it via `hermes gateway setup` (env) or platforms.email in config.yaml."
            ),
            is_retryable: false,
        })
    }

    pub(super) fn allow_all(&self) -> bool {
        ["EMAIL_ALLOW_ALL_USERS", "GATEWAY_ALLOW_ALL_USERS"]
            .iter()
            .any(|name| {
                (self.variables)(name).is_some_and(|v| {
                    matches!(strip(&v).to_lowercase().as_str(), "1" | "true" | "yes")
                })
            })
    }

    pub(super) fn allowed(&self) -> Allowed {
        let raw = (self.variables)("EMAIL_ALLOWED_USERS").unwrap_or_default();
        let global = (self.variables)("GATEWAY_ALLOWED_USERS").unwrap_or_default();
        let mut addresses = HashSet::new();
        let mut add = |value: &str| {
            let value = strip(value);
            if !value.is_empty() {
                addresses.insert(value.to_ascii_lowercase());
            }
        };
        for list in [strip(&raw), &global] {
            if let Ok(items) = serde_json::from_str::<Vec<serde_json::Value>>(list) {
                for item in items {
                    add(&crate::python::json_str(&item));
                }
            } else {
                for address in list.split(',') {
                    add(address);
                }
            }
        }
        Allowed {
            addresses,
            open: strip(&raw).is_empty() && self.allow_all(),
        }
    }
}

#[test]
fn hermes_distinguishes_truthy_strings_tls_tokens_and_explicit_null() {
    let config: EmailConfig = serde_json::from_value(serde_json::json!({
        "imap_tls_verify":"false","smtp_tls_verify":" YES ","require_authenticated_sender":null,
        "skip_attachments":"false","bot_users":" a, b ,,","authserv_id":5,"imap_security":false,"address":null
    }))
    .unwrap();
    assert_eq!(
        [config.authserv_id, config.imap_security, config.address],
        ["5", "", ""]
    );
    assert_eq!(config.imap_tls_verify, Some(false));
    assert_eq!(config.smtp_tls_verify, Some(true));
    assert_eq!(config.require_authenticated_sender, Some(false));
    assert!(config.skip_attachments);
    assert_eq!(config.bot_users, ["a", "b"]);
    let mut source = crate::SessionSource::new(crate::Platform::Email, "a");
    source.user_id = Some("a".into());
    source.mark_bot(&config.bot_users);
    assert!(source.is_bot);
    source.mark_bot(&[]);
    assert!(source.is_bot);
    assert_eq!(
        crate::event::bot_users(&serde_json::json!([222, " a "])),
        ["222", "a"]
    );
}
