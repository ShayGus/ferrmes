//! Profile-scoped settings and startup validation from `gateway/config_env.py`
//! and `gateway/platforms/webhook*.py` in Hermes Agent v1.0.8.

use std::{path::PathBuf, time::Duration};

use serde_json::{Map, Value, json};
use tracing::warn;

use super::{
    LOG, WebhookRuntime,
    value::{integer, repr, sorted, text, truth},
};
use crate::python::{parse_int, strip};

pub(super) const LOCAL: &str = "INSECURE_NO_AUTH";

/// Launch settings for the webhook listener. Profile-local subscriptions
/// are read from the launch home even when a request serves another profile.
pub struct WebhookSettings {
    pub(super) bots: Vec<String>,
    pub enabled: bool,
    pub(super) home: PathBuf,
    pub(super) host: String,
    pub(super) port: i64,
    pub(super) rate_limit: usize,
    pub(super) max_body_bytes: usize,
    pub(super) script_timeout: Duration,
    pub(super) secret: Value,
    pub(super) routes: Map<String, Value>,
}

impl WebhookSettings {
    /// Read the profile's environment and the extra mapping from platforms.webhook.
    /// A missing enabled flag differs from an explicit false.
    ///
    /// # Errors
    /// Returns the setting's conversion error when a configured value
    /// cannot be read. Individual routes are checked at connection time.
    pub fn read(
        variable: impl Fn(&str) -> Option<String>,
        home: PathBuf,
        enabled: Option<bool>,
        extra: &Value,
    ) -> Result<Self, String> {
        let int = |field: &str, default| extra.get(field).map_or(Ok(default), integer);
        let enabled = enabled.unwrap_or_else(|| {
            variable("WEBHOOK_ENABLED").is_some_and(|s| {
                matches!(
                    strip(&s).to_lowercase().as_str(),
                    "true" | "1" | "yes" | "on"
                )
            })
        });
        let port = variable("WEBHOOK_PORT")
            .and_then(|s| parse_int(&s).ok()?.parse().ok())
            .map_or_else(|| int("port", 8644), Ok)?;
        let secret = variable("WEBHOOK_SECRET")
            .filter(|s| !s.is_empty())
            .map_or_else(
                || extra.get("secret").cloned().unwrap_or_else(|| json!("")),
                Value::String,
            );
        let routes = match extra.get("routes") {
            None => Map::new(),
            Some(Value::Object(known)) => known.clone(),
            Some(other) => {
                return Err(format!(
                    "'{}' object is not a mapping",
                    crate::python::json_type(other)
                ));
            }
        };
        Ok(Self {
            bots: crate::event::bot_users(&extra["bot_users"]),
            enabled,
            home,
            host: extra["host"].as_str().unwrap_or_default().to_owned(),
            port,
            rate_limit: usize::try_from(int("rate_limit", 30)?).unwrap_or(0),
            max_body_bytes: usize::try_from(int("max_body_bytes", 1_048_576)?).unwrap_or(0),
            script_timeout: Duration::from_secs(
                int("script_timeout_seconds", 30)?.max(1).unsigned_abs(),
            ),
            secret,
            routes,
        })
    }

    /// Credential identity for a retained webhook. This contains secrets and
    /// must never be logged. Hot-reloaded subscriptions do not change it.
    #[must_use]
    pub fn token(&self) -> String {
        let routes: Map<_, _> = self
            .routes
            .iter()
            .map(|(name, route)| (name.clone(), self.effective_secret(route).clone()))
            .collect();
        sorted(json!([self.secret, routes]), false)
    }

    pub(super) fn effective_secret<'a>(&'a self, route: &'a Value) -> &'a Value {
        route.get("secret").unwrap_or(&self.secret)
    }

    fn host_label(&self) -> &str {
        if self.host.is_empty() {
            "None"
        } else {
            &self.host
        }
    }

    fn local(&self) -> bool {
        matches!(
            strip(&self.host).to_lowercase().as_str(),
            "localhost" | "127.0.0.1" | "::1" | "ip6-localhost" | "ip6-loopback"
        )
    }

    pub(super) fn validate(&self, name: &str, route: &Value) -> Result<(), String> {
        let head = format!("[webhook] Route '{name}'");
        if !route.is_object() {
            return Err(format!(
                "'{}' object has no attribute 'get'",
                crate::python::json_type(route)
            ));
        }
        let Some(secret) = usable(self.effective_secret(route)) else {
            return Err(format!(
                "{head} HMAC secret is missing, blank, or not a string. Set 'secret' on the route or globally. For testing without auth, set secret to '{LOCAL}'."
            ));
        };
        if secret == LOCAL && !self.local() {
            return Err(format!(
                "{head} uses INSECURE_NO_AUTH secret but is bound to non-loopback host '{}'. INSECURE_NO_AUTH is for local testing only. Refusing to start to prevent accidental exposure.",
                self.host_label()
            ));
        }
        check_pin(name, route)?;
        if truth(&route["deliver_only"]) {
            let deliver = route.get("deliver").map_or_else(|| "log".to_owned(), text);
            if deliver == "log" || !truth(&route["deliver"]) {
                return Err(format!(
                    "{head} has deliver_only=true but deliver is '{deliver}'. Direct delivery requires a real target (telegram, discord, slack, github_comment, etc.)."
                ));
            }
            if truth(&route["cron_job"]) {
                return Err(format!(
                    "{head} sets both deliver_only and cron_job. They are mutually exclusive: deliver_only pushes the rendered template as a message, cron_job fires an existing cron job (which handles its own delivery)."
                ));
            }
        }
        validate_timers(name, route)
    }

    pub(super) fn dynamic_allowed(
        &self,
        name: &str,
        route: &Value,
        runtime: &dyn WebhookRuntime,
    ) -> bool {
        let Some(secret) = usable(self.effective_secret(route)) else {
            warn!(target:LOG,"[webhook] Dynamic route '{name}' skipped: 'secret' is missing, blank, or not a string. Set a valid HMAC secret, or use '{LOCAL}' to explicitly disable auth (testing only).");
            return false;
        };
        if secret == LOCAL && !self.local() {
            warn!(target:LOG,"[webhook] Dynamic route '{name}' skipped: INSECURE_NO_AUTH is only allowed on loopback hosts. Current host: '{}'.",self.host_label());
            return false;
        }
        if let Err(error) = check_pin(name, route) {
            warn!(target:LOG,"{error} Dynamic route skipped.");
            return false;
        }
        if let Some(deliver) = route.get("deliver")
            && !deliver.as_str().is_some_and(|s| {
                matches!(s, "log" | "github_comment") || known_platform(s, runtime)
            })
        {
            warn!(target:LOG,"[webhook] Dynamic route '{name}' skipped: unknown delivery target {}. Run \x60ferrmes webhook list\x60 for a repair command that keeps its settings.",repr(deliver));
            return false;
        }
        if let Err(error) = validate_timers(name, route) {
            warn!(target:LOG,"[webhook] Dynamic route '{name}' skipped: {error}");
            return false;
        }
        true
    }
}

/// Keep the secret unchanged if it contains a non-space character.
#[must_use]
pub fn usable(value: &Value) -> Option<&str> {
    value.as_str().filter(|s| !strip(s).is_empty())
}

pub(super) fn check_pin(name: &str, route: &Value) -> Result<(), String> {
    let pin = &route["signature"];
    if pin.is_null()
        || matches!(
            pin.as_str(),
            Some("generic" | "github" | "gitlab" | "linear")
        )
    {
        Ok(())
    } else {
        Err(format!(
            "[webhook] Route '{name}' has signature {}; expected one of generic, github, gitlab, linear (or omit it to accept every supported scheme).",
            repr(pin)
        ))
    }
}

fn validate_timers(name: &str, route: &Value) -> Result<(), String> {
    let head = format!("[webhook] Route '{name}'");
    let group = &route["coalesce"];
    if !group.is_null() {
        for exclusive in ["deliver_only", "cron_job"] {
            if truth(&route[exclusive]) {
                return Err(format!(
                    "{head} combines {exclusive} with coalesce. Coalescing only applies to agent-mode routes."
                ));
            }
        }
        if usable(&group["key"]).is_none() {
            return Err(format!(
                "{head} has a coalesce block without a non-empty string 'key'. Set coalesce.key to a payload field (e.g. 'pull_request.number') or a template (e.g. '{{repository.full_name}}#{{number}}')."
            ));
        }
        validate_delays(&head, "coalesce", group, Value::as_f64)?;
    }
    validate_batch_config(name, route, Value::as_f64)
}

/// Check the batch settings for a cron route at listener startup.
/// The number reader lets the test bridge pass Python's nonfinite floats,
/// which cannot be stored in a JSON number.
///
/// # Errors
/// Returns the first invalid setting in Hermes validation order.
pub fn validate_batch_config(
    name: &str,
    route: &Value,
    seconds: fn(&Value) -> Option<f64>,
) -> Result<(), String> {
    let batch = &route["batch"];
    if batch.is_null() {
        return Ok(());
    }
    let head = format!("[webhook] Route '{name}'");
    if !batch.is_object() {
        return Err(format!(
            "{head} batch must be a mapping (window_seconds, max_wait_seconds, max_events)."
        ));
    }
    if !truth(&route["cron_job"]) {
        return Err(format!(
            "{head} sets batch without cron_job. Batching queues events for one cron job run; agent routes use coalesce instead."
        ));
    }
    validate_delays(&head, "batch", batch, seconds)?;
    let limit = &batch["max_events"];
    if !limit.is_null() && !matches!(limit.as_u64(), Some(1..=200)) {
        return Err(format!(
            "{head} batch.max_events must be an integer from 1 to 200, got {}.",
            repr(limit)
        ));
    }
    Ok(())
}

fn validate_delays(
    head: &str,
    group: &str,
    values: &Value,
    seconds: fn(&Value) -> Option<f64>,
) -> Result<(), String> {
    for key in ["window_seconds", "max_wait_seconds"] {
        let value = &values[key];
        let number = seconds(value);
        if !value.is_null() && !number.is_some_and(|v| v > 0.0 && v.is_finite()) {
            let got = match number {
                Some(n) if !n.is_finite() => n.to_string().to_ascii_lowercase(),
                _ => repr(value),
            };
            return Err(format!(
                "{head} {group}.{key} must be a positive number, got {got}."
            ));
        }
    }
    Ok(())
}

pub(super) fn known_platform(target: &str, runtime: &dyn WebhookRuntime) -> bool {
    builtin_platform(target) || runtime.platform_registered(target)
}

pub(super) fn builtin_platform(target: &str) -> bool {
    matches!(
        target,
        "telegram"
            | "discord"
            | "slack"
            | "signal"
            | "sms"
            | "whatsapp"
            | "matrix"
            | "mattermost"
            | "email"
            | "bluebubbles"
    ) || super::moved::plugin(target).is_some()
}
