//! What the owner set for one account of the Cloud API.

use std::{path::PathBuf, sync::Arc, time::Duration};

use serde_json::{Map, Value};
use tokio::task::spawn_blocking;

use super::value::text;
use crate::{
    Platform, PortError, WhatsAppPeople, WhatsAppRules,
    httpx::platform_limits,
    python::{as_integer, json_str, json_type, parse_int, strip},
    whatsapp::{
        legacy_or,
        settings::{lets_all_in, mention_patterns},
    },
};

/// The longest text of one message, in characters.
const LONGEST_TEXT: usize = 4096;
/// Each of these variables lets everybody write, if the policy is `open`.
const LET_ALL_IN: [&str; 3] = [
    "GATEWAY_ALLOW_ALL_USERS",
    "WHATSAPP_ALLOW_ALL_USERS",
    "WHATSAPP_CLOUD_ALLOW_ALL_USERS",
];

type Variables = dyn Fn(&str) -> Option<String> + Send + Sync;

/// Settings of one `WhatsApp` Business account.
#[derive(Clone)]
pub struct WhatsAppBusinessSettings {
    pub(super) home: PathBuf,
    /// The folder for the files that people send.
    pub(super) media: PathBuf,
    pub(super) phone_number_id: String,
    pub(super) access_token: String,
    pub(super) app_id: String,
    /// The key of the signature below each message of Meta.
    pub(super) app_secret: String,
    /// The account that a message must name. Without it, each account counts.
    pub(super) business_id: String,
    pub(super) verify_token: String,
    /// `None`: each address of this computer.
    pub(super) host: Option<String>,
    pub(super) port: String,
    pub(super) path: String,
    pub(super) health_path: String,
    pub(super) api_version: String,
    /// The address of the Graph API, without its version.
    pub(super) graph: String,
    /// The longest part of a long text.
    pub(super) part_length: usize,
    /// The ids of other bots.
    pub(super) bots: Vec<String>,
    /// Resolved path of `ffmpeg`, when found on `PATH`.
    pub(super) ffmpeg: Option<PathBuf>,
    pub(super) max_idle: usize,
    pub(super) keep_alive: Duration,
    rules: WhatsAppRules,
    people: WhatsAppPeople,
    variable: Arc<Variables>,
}

impl WhatsAppBusinessSettings {
    /// Reads `platforms.whatsapp_cloud.extra` of a profile. The channel asks for some variables again with each message,
    /// because a pairing changes them. This reads files, so call it where a thread may block.
    ///
    /// # Errors
    ///
    /// If the port is not a number.
    pub fn read(
        home: PathBuf,
        extra: &Map<String, Value>,
        variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Result<Self, PortError> {
        let words = |name| strip(&text(extra.get(name))).to_owned();
        let or_usual = |name: &str, usual: &str| {
            extra
                .get(name)
                .map_or_else(|| usual.to_owned(), |value| text(Some(value)))
        };
        // The prefix takes room in a message, but Hermes never puts it there.
        let prefix = extra.get("reply_prefix").and_then(Value::as_str);
        let prefix = prefix.map_or(0, |prefix| prefix.replace("\\n", "\n").chars().count());
        let (max_idle, keep_alive) = platform_limits(&variable);
        // Group messages never come this far, so only the log shows these words.
        mention_patterns(Platform::WhatsAppBusiness, extra, &variable);
        Ok(Self {
            media: legacy_or(
                &home,
                "whatsapp_cloud/media",
                "platforms/whatsapp_cloud/media",
            ),
            phone_number_id: words("phone_number_id"),
            access_token: words("access_token"),
            app_id: words("app_id"),
            app_secret: words("app_secret"),
            business_id: words("waba_id"),
            verify_token: words("verify_token"),
            host: Some(text(extra.get("webhook_host"))).filter(|host| !host.is_empty()),
            port: port(extra.get("webhook_port"))?,
            path: path(&or_usual("webhook_path", "/whatsapp/webhook")),
            health_path: path(&or_usual("health_path", "/health")),
            graph: "https://graph.facebook.com".to_owned(),
            api_version: extra
                .get("api_version")
                .map_or_else(|| "v20.0".to_owned(), json_str),
            part_length: LONGEST_TEXT.saturating_sub(prefix).max(1024),
            bots: crate::event::bot_users(extra.get("bot_users").unwrap_or(&Value::Null)),
            ffmpeg: find_on_path("ffmpeg", variable("PATH").as_deref()),
            max_idle,
            keep_alive,
            rules: WhatsAppRules::read_business(extra, &variable),
            people: WhatsAppPeople::of_home(&home),
            variable: Arc::new(variable),
            home,
        })
    }

    /// Whether the gateway gets a direct message of this person. A stranger can come this far to ask for a pairing
    /// (`_is_dm_intake_allowed`).
    pub(super) async fn takes_messages_of(&self, sender: &str) -> bool {
        let sender = strip(sender);
        !sender.is_empty() && (self.rules.direct == "pairing" || self.lets_in(sender).await)
    }

    /// Whether the person may use the bot now, as far as this channel knows (`_is_dm_allowed`).
    pub(super) async fn lets_in(&self, sender: &str) -> bool {
        match self.rules.direct.as_str() {
            "open" => lets_all_in(&*self.variable, &LET_ALL_IN),
            "allowlist" => {
                let rules = self.rules.with_list_of_now(&*self.variable);
                let (people, sender) = (self.people.clone(), sender.to_owned());
                match spawn_blocking(move || rules.name(&people, &sender)).await {
                    Ok(is_named) => is_named,
                    Err(error) => std::panic::resume_unwind(error.into_panic()),
                }
            }
            _ => false,
        }
    }
}

/// `int(value)`.
fn port(value: Option<&Value>) -> Result<String, PortError> {
    match value {
        None => Ok("8090".to_owned()),
        Some(Value::String(text)) => parse_int(text).map_err(PortError),
        Some(value @ (Value::Number(_) | Value::Bool(_))) => {
            Ok(as_integer(value).map_or_else(|| json_str(value), |number| number.to_string()))
        }
        Some(other) => Err(PortError(format!(
            "int() argument must be a string, a bytes-like object or a real number, not '{}'",
            json_type(other),
        ))),
    }
}

/// `_normalize_path`.
fn path(text: &str) -> String {
    let text = strip(text);
    if text.starts_with('/') {
        text.to_owned()
    } else {
        format!("/{text}")
    }
}

/// `shutil.which(name)`.
fn find_on_path(name: &str, folders: Option<&str>) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let folders = folders.unwrap_or("/bin:/usr/bin");
    std::env::split_paths(folders).find_map(|folder| {
        let candidate = folder.join(name);
        let file = candidate.metadata().ok()?;
        (file.is_file() && file.permissions().mode() & 0o111 != 0).then_some(candidate)
    })
}
