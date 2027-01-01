//! Profile-bound settings for the connector. A rotating identity or secret is
//! resolved inside the launching profile, never through process-wide mutation.
//! Port of Hermes Agent v1.0.8 gateway/relay (MIT, see `hermes/relay_LICENSE`).

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use async_trait::async_trait;
use serde_json::{Value, json};
use tokio::sync::{Mutex, watch};

use super::auth::Credentials;
use crate::python::{json_str, strip};

/// The gateway's ordinary account login. Resolve in the launch profile even
/// when a request happens inside another user's runtime scope.
#[async_trait]
pub trait RelayIdentityProvider: Send + Sync {
    /// # Errors
    /// Return the same diagnostic as the profile's account provider.
    async fn resolve_nous_access_token(&self, home: &Path) -> Result<String, String>;

    /// Stored routing metadata only. A profile-scoped operator override takes precedence.
    async fn portal_base_url(&self, _home: &Path) -> Option<String> {
        None
    }
}

/// One hello frame is sent for each advertised platform, in declaration order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayIdentity {
    pub platform: String,
    pub bot_id: String,
}

type Variable = dyn Fn(&str) -> Option<String> + Send + Sync;

/// A profile may be waiting for self-provisioning. Nothing derived from
/// connector secrets is included in the configuration's debug output.
#[derive(Clone)]
pub struct RelaySettings {
    pub(super) home: PathBuf,
    pub(super) config: Arc<Value>,
    /// The YAML that turns the relay off. It is empty when the gateway cannot use the files.
    switch: Arc<Value>,
    pub(super) extra: Value,
    variable: Arc<Variable>,
    pub(super) session_authority: bool,
    pub(super) identity: Option<Arc<dyn RelayIdentityProvider>>,
    pub(super) hostname: String,
    pub(super) branding: Option<String>,
    pub(super) provision: Arc<Mutex<()>>,
    pub(super) admitted: super::context::Admitted,
    pub(super) auth: watch::Sender<Option<Credentials>>,
    pub(super) problem: watch::Sender<Option<String>>,
}

impl RelaySettings {
    /// Read the merged YAML of the launch profile. The variable lookup is
    /// retained so operator changes and retries use the current profile values.
    #[must_use]
    pub fn read(
        home: PathBuf,
        config: &Value,
        variable: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        let hostname = rustix::system::uname()
            .nodename()
            .to_string_lossy()
            .trim()
            .to_owned();
        Self {
            home,
            config: Arc::new(config.clone()),
            switch: Arc::new(config.clone()),
            extra: extra_of(config),
            variable: Arc::new(variable),
            identity: None,
            hostname,
            branding: None,
            session_authority: false,
            provision: Arc::default(),
            admitted: super::context::Admitted::default(),
            auth: watch::Sender::new(None),
            problem: watch::Sender::new(None),
        }
    }

    /// The same settings with a newer YAML. The credentials that the connector gave stay.
    #[must_use]
    pub fn reread(&self, config: &Value, switch: Value) -> Self {
        Self {
            config: Arc::new(config.clone()),
            switch: Arc::new(switch),
            extra: extra_of(config),
            ..self.clone()
        }
    }

    #[must_use]
    pub fn with_identity_provider(mut self, provider: Arc<dyn RelayIdentityProvider>) -> Self {
        self.identity = Some(provider);
        self
    }

    /// Enable when the gateway performs durable session admission itself.
    #[must_use]
    pub fn with_session_authority(mut self, enabled: bool) -> Self {
        self.session_authority = enabled;
        self
    }

    /// Optional branding from the active skin.
    #[must_use]
    pub fn with_agent_name(mut self, name: &str) -> Self {
        self.branding = nonempty(strip(name));
        self
    }

    pub(super) fn variable(&self, name: &str) -> Option<String> {
        (self.variable)(name)
    }

    pub(super) fn env(&self, name: &str) -> String {
        self.variable(name)
            .map_or_else(String::new, |s| strip(&s).to_owned())
    }

    pub(super) fn setting(&self, key: &str) -> String {
        let override_value = self.env(&format!("GATEWAY_{}", key.to_ascii_uppercase()));
        if override_value.is_empty() {
            clean(&self.config["gateway"][key])
        } else {
            override_value
        }
    }

    #[must_use]
    pub fn disabled(&self) -> bool {
        blocks(&self.switch)
            .into_iter()
            .rev()
            .find_map(|block| block.get("enabled"))
            .is_some_and(|value| {
                if value.is_string() {
                    !flag(value, false)
                } else {
                    !truth(value)
                }
            })
    }

    #[must_use]
    pub fn url(&self) -> Option<String> {
        if self.disabled() {
            return None;
        }
        nonempty(self.setting("relay_url").trim_end_matches('/'))
    }

    #[must_use]
    pub fn identities(&self) -> Vec<RelayIdentity> {
        let platforms = csv(&self.env("GATEWAY_RELAY_PLATFORMS"));
        if platforms.is_empty() {
            return vec![RelayIdentity {
                platform: "relay".into(),
                bot_id: String::new(),
            }];
        }
        let ids = self.bot_map();
        platforms
            .into_iter()
            .map(|platform| {
                let bot_id = ids[&platform]
                    .get("botId")
                    .map_or_else(String::new, |id| strip(&json_str(id)).to_owned());
                RelayIdentity { platform, bot_id }
            })
            .collect()
    }

    pub(super) fn bot_map(&self) -> Value {
        let data = self.env("GATEWAY_RELAY_BOT_IDS");
        if data.is_empty() {
            return Value::Null;
        }
        if let Ok(value) = serde_json::from_str(&data) {
            value
        } else {
            tracing::warn!(target:super::LOG,"GATEWAY_RELAY_BOT_IDS is not valid JSON; treating as empty");
            Value::Null
        }
    }

    pub(super) fn credentials(&self) -> Option<Credentials> {
        if let Some(credentials) = self.auth.borrow().clone() {
            return Some(credentials);
        }
        Credentials::new(
            self.setting("relay_id"),
            self.setting("relay_secret"),
            self.env("GATEWAY_RELAY_DELIVERY_KEY"),
        )
    }

    pub(super) fn route_keys(&self) -> Vec<String> {
        let value = self.env("GATEWAY_RELAY_ROUTE_KEYS");
        if value.is_empty() {
            match &self.config["gateway"]["relay_route_keys"] {
                keys @ Value::Array(_) => list(keys),
                // A single number in the YAML is a key too.
                key => csv(&text(key)),
            }
        } else {
            csv(&value)
        }
    }

    pub(super) fn display_name(&self) -> Option<String> {
        let name = self.setting("relay_display_name");
        let value = if name.is_empty() {
            self.branding
                .as_deref()
                .filter(|name| *name != "ferrmes" && *name != "Hermes Agent")?
        } else {
            &name
        };
        Some(value.chars().take(64).collect())
    }

    pub(super) fn answer_policy(&self, source: &crate::SessionSource) -> crate::RelayAnswerPolicy {
        if flag(&self.config["multiplex_profiles"], false)
            && source
                .relay
                .as_ref()
                .and_then(|r| r.profile.as_deref())
                .is_some_and(|name| !name.is_empty() && name != "default")
        {
            return crate::RelayAnswerPolicy {
                enabled: true,
                ..Default::default()
            };
        }
        let platform = source.platform.as_str();
        let extra = &self.config["platforms"][platform]["extra"];
        match source.chat_kind {
            crate::ChatKind::Direct => scoped_policy(extra, true),
            crate::ChatKind::Ambiguous => {
                let mut dm = scoped_policy(extra, true);
                let group = scoped_policy(extra, false);
                if !dm.enabled {
                    return group;
                }
                if group.enabled {
                    dm.admins.retain(|id| group.admins.contains(id));
                    dm.allowed_commands
                        .retain(|key| group.allowed_commands.contains(key));
                }
                dm
            }
            _ => scoped_policy(extra, false),
        }
    }

    pub(super) fn extra(&self, platform: &str) -> &Value {
        self.extra
            .get(platform)
            .filter(|v| v.is_object())
            .unwrap_or(&self.extra)
    }

    pub(super) fn disconnect_grace(&self, elapsed: Duration) -> Duration {
        let total = crate::python::float(&self.env("HERMES_GATEWAY_ADAPTER_DISCONNECT_TIMEOUT"))
            .unwrap_or(5.0)
            .max(0.0);
        Duration::from_secs_f64((total - elapsed.as_secs_f64() - 3.5).clamp(0.0, 5.0))
    }

    pub(super) async fn pool_unclaimed(&self) -> bool {
        if self.env("HERMES_POOL_CLAIM_SECRET").chars().count() < 32 {
            return false;
        }
        match tokio::fs::try_exists(self.home.join(".pool_claimed")).await {
            Ok(claimed) => !claimed,
            Err(error) => {
                tracing::warn!(target:super::LOG,"Cannot check pool claim marker: {error}");
                true
            }
        }
    }

    /// The connector leaves its previous policy in place when none is declared.
    #[must_use]
    pub fn relevance_policy(&self, platform: &str) -> Option<Value> {
        if platform.is_empty() || platform == "relay" {
            return None;
        }
        let cfg = &self.config;
        let platform_cfg = [
            &cfg[platform],
            &cfg["gateway"]["platforms"][platform],
            &cfg["platforms"][platform],
        ]
        .into_iter()
        .find(|v| v.is_object())
        .unwrap_or(&Value::Null);
        let mention = platform_cfg
            .get("require_mention")
            .unwrap_or(&cfg["require_mention"]);
        let scopes = list(
            platform_cfg
                .get("free_response_channels")
                .filter(|v| !v.is_null())
                .unwrap_or(&cfg["free_response_channels"]),
        );
        let bots = matches!(
            self.env(&format!("{}_ALLOW_BOTS", platform.to_uppercase()))
                .to_ascii_lowercase()
                .as_str(),
            "all" | "mentions"
        );
        if mention.is_null() && scopes.is_empty() && !bots {
            return None;
        }
        Some(
            json!({"platform":platform,"requireAddress":truth(mention),"freeResponseScopes":scopes,"allowOtherBots":bots}),
        )
    }
}

fn extra_of(config: &Value) -> Value {
    let mut extra = json!({});
    for block in blocks(config) {
        if let Some(values) = block["extra"].as_object() {
            for (key, value) in values {
                extra[key] = value.clone();
            }
        }
        if let Some(values) = block.as_object() {
            for (key, value) in values {
                if !matches!(key.as_str(), "extra" | "enabled" | "token" | "api_key") {
                    extra[key] = value.clone();
                }
            }
        }
    }
    extra
}

fn blocks(config: &Value) -> [&Value; 4] {
    [
        &config["gateway"]["platforms"]["relay"],
        &config["platforms"]["relay"],
        &config["gateway"]["relay"],
        &config["relay"],
    ]
}

pub(super) fn nonempty(value: &str) -> Option<String> {
    (!value.is_empty()).then(|| value.to_owned())
}

pub(super) use crate::python::truth;

pub(super) fn flag(value: &Value, default: bool) -> bool {
    if value.is_null() {
        return default;
    }
    matches!(
        strip(&json_str(value)).to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "on"
    )
}

pub(super) fn text(value: &Value) -> String {
    if truth(value) {
        json_str(value)
    } else {
        String::new()
    }
}

pub(super) fn clean(value: &Value) -> String {
    strip(&text(value)).to_owned()
}

fn csv(value: &str) -> Vec<String> {
    value
        .split(',')
        .filter_map(|s| nonempty(strip(s)))
        .collect()
}

fn list(value: &Value) -> Vec<String> {
    match value {
        Value::String(s) => csv(s),
        Value::Array(values) => values
            .iter()
            .filter_map(|v| nonempty(strip(&json_str(v))))
            .collect(),
        _ => Vec::new(),
    }
}

fn policy_list(value: &Value) -> Vec<String> {
    match value {
        Value::Null | Value::String(_) | Value::Array(_) => list(value),
        _ => vec![strip(&json_str(value)).to_owned()],
    }
}

fn commands(value: &Value) -> Vec<String> {
    policy_list(value)
        .into_iter()
        .filter_map(|item| {
            let name = item.trim_start_matches('/').to_lowercase();
            Some(match name.replace('_', "-").as_str() {
                "" => return None,
                "subgoal" => "goal-add".into(),
                "codex-runtime" => "model-runtime".into(),
                "egress" => "status-egress".into(),
                "commands" => "help-pages".into(),
                "topup" => "billing".into(),
                "reload-mcp" => "reload-mcp".into(),
                "reload-skills" => "reload-skills".into(),
                _ => name,
            })
        })
        .collect()
}

fn scoped_policy(extra: &Value, dm: bool) -> crate::RelayAnswerPolicy {
    let key = if dm {
        "allow_admin_from"
    } else {
        "group_allow_admin_from"
    };
    let admins = policy_list(&extra[key]);
    let mut allowed = if dm {
        commands(&extra["user_allowed_commands"])
    } else {
        Vec::new()
    };
    if allowed.is_empty() {
        allowed = commands(&extra["group_user_allowed_commands"]);
    }
    crate::RelayAnswerPolicy {
        enabled: !admins.is_empty(),
        admins,
        allowed_commands: allowed,
    }
}
