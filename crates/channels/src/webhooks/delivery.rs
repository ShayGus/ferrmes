//! A chat key names one immutable producer input. Only fields consumed
//! by the selected sender may travel with the durable destination.

use super::{
    Adapter, Incoming, LOG, Route, WebhookRuntime, pattern,
    prompt::Prompt,
    routes,
    settings::known_platform,
    silence,
    value::{integer, repr, text, truth},
};
use crate::{Recipient, SendError, SendResult, Sent, python::strip, wire_json};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::{Map, Value, json};
use std::{sync::LazyLock, time::Duration};
use tokio::{process::Command, time::timeout};
use tracing::{debug, error, info, warn};

static REPO: LazyLock<regex::Regex> =
    LazyLock::new(|| pattern(r"\A[A-Za-z0-9._-]+/[A-Za-z0-9._-]+\z"));

pub(super) fn chat_key(profile: Option<&str>, route: &str, id: &str) -> String {
    let tuple = json!([profile.unwrap_or("default"), route, id]);
    format!(
        "webhook:v2:{}",
        URL_SAFE_NO_PAD.encode(wire_json::utf8(&tuple, true))
    )
}

pub(super) fn route_from_chat(chat: &str) -> Option<String> {
    if let Some(token) = chat.strip_prefix("webhook:v2:") {
        let bytes = URL_SAFE_NO_PAD.decode(token.trim_end_matches('=')).ok()?;
        let [_, name, _] = serde_json::from_slice::<[Value; 3]>(&bytes).ok()?;
        Some(text(&name))
    } else {
        chat.split(':').nth(1).map(str::to_owned)
    }
}

pub(super) fn targets(deliver: &Value) -> Option<Vec<String>> {
    let values = match deliver {
        Value::String(_) => std::slice::from_ref(deliver),
        Value::Array(names) => names.as_slice(),
        _ => return None,
    };
    let mut targets = Vec::new();
    for value in values {
        let name = strip(value.as_str()?).to_lowercase();
        if !name.is_empty() && name != "log" && !targets.contains(&name) {
            targets.push(name);
        }
    }
    Some(targets)
}

pub(super) fn validate(runtime: &dyn WebhookRuntime, data: &Value) -> Result<Value, &'static str> {
    validate_with(data, |target| known_platform(target, runtime))
}

/// The bridge has no Python plugin registry. Leave calls that need it unanswered.
#[cfg(feature = "test-kit")]
#[must_use]
pub fn validate_builtin_destination(data: &Value) -> Option<Result<Value, &'static str>> {
    let mut available = true;
    let result = validate_with(data, |target| {
        available = super::settings::builtin_platform(target);
        available
    });
    available.then_some(result)
}

fn validate_with(data: &Value, known: impl FnOnce(&str) -> bool) -> Result<Value, &'static str> {
    let invalid = "invalid_params";
    let target = data["deliver"].as_str().ok_or(invalid)?;
    let extra = data["deliver_extra"].as_object().ok_or(invalid)?;
    if data.as_object().is_none_or(|m| {
        m.keys().any(|k| {
            !matches!(
                k.as_str(),
                "deliver" | "deliver_extra" | "profile" | "mirror" | "route"
            )
        })
    }) || data.get("mirror").is_some_and(|m| !m.is_boolean())
        || ["profile", "route"]
            .iter()
            .any(|key| !data[*key].is_null() && !data[*key].is_string())
    {
        return Err(invalid);
    }
    let fields: &[&str] = match target {
        "log" => &[],
        "github_comment" => {
            let number = &data["deliver_extra"]["pr_number"];
            if !extra
                .get("repo")
                .and_then(Value::as_str)
                .is_some_and(|repo| REPO.is_match(repo))
                || !text(number).chars().all(char::is_numeric)
                || !integer(number).is_ok_and(|n| n > 0)
            {
                return Err(invalid);
            }
            &["repo", "pr_number"]
        }
        _ if known(target) => &["chat_id", "message_thread_id", "thread_id"],
        _ => return Err(invalid),
    };
    let subset: Map<_, _> = fields
        .iter()
        .filter_map(|&k| extra.get(k).map(|value| (k.to_owned(), value.clone())))
        .collect();
    let mut saved = json!({"deliver":target,"deliver_extra":subset});
    if truth(&data["profile"]) {
        saved["profile"] = data["profile"].clone();
    }
    if data["mirror"] == true {
        saved["mirror"] = json!(true);
        if truth(&data["route"]) {
            saved["route"] = data["route"].clone();
        }
    }
    Ok(saved)
}

impl Incoming {
    pub(super) fn destination(&self) -> Value {
        let route = &self.route;
        let target = route
            .config
            .get("deliver")
            .cloned()
            .unwrap_or_else(|| json!("log"));
        let prompt = Prompt {
            payload: &self.payload,
            event: &json!(""),
            name: "",
        };
        json!({"deliver":target,"profile":route.profile,"route":route.name,"mirror":route.config["mirror_to_session"]==true,
            "deliver_extra":prompt.extra(&route.config["deliver_extra"])})
    }
}

impl Route {
    pub(super) fn chat_id(&self, id: &str) -> String {
        chat_key(self.profile.as_deref(), &self.name, id)
    }
}

impl Adapter {
    async fn destination(&self, chat: &str) -> Option<Value> {
        let candidate = if let Some(saved) = self.runtime.retained_webhook(chat).await {
            let (digest, destination) = saved.ok()?;
            let name = route_from_chat(chat)?;
            let route = self.route(&name).await?;
            if routes::digest(&route) != digest {
                return None;
            }
            destination
        } else {
            self.memory().destinations.get(chat)?.1.clone()
        };
        validate(self.runtime.as_ref(), &candidate).ok()
    }

    pub(super) async fn reply(&self, chat: &str, content: &str) -> SendResult {
        if silence::silent(content) {
            info!(target:LOG,"[webhook] Response for {chat} is a silence marker — not delivering");
            return Ok(Sent::default());
        }
        let Some(destination) = self.destination(chat).await else {
            warn!(target:LOG,"[webhook] Destination unavailable for {chat}");
            return Err(SendError::new(
                "Webhook destination unavailable or unauthorized",
            ));
        };
        self.deliver(content, &destination, Some(chat)).await
    }

    pub(super) async fn deliver(
        &self,
        content: &str,
        destination: &Value,
        chat: Option<&str>,
    ) -> SendResult {
        match destination["deliver"].as_str().unwrap_or_default() {
            "log" => {
                let count = content.chars().count();
                if let Some(chat) = chat {
                    info!(target:LOG,"[webhook] Response for {chat} ({count} chars)");
                    debug!(target:LOG,"[webhook] Response text for {chat}: {content}");
                } else {
                    info!(target:LOG,"[webhook] direct-deliver log-only ({count} chars)");
                    debug!(target:LOG,"[webhook] direct-deliver log-only text: {content}");
                }
                Ok(Sent::default())
            }
            "github_comment" => self.comment(content, destination).await,
            target => {
                self.cross(target, content, destination, chat.is_none())
                    .await
            }
        }
    }

    async fn cross(
        &self,
        target: &str,
        content: &str,
        destination: &Value,
        direct: bool,
    ) -> SendResult {
        let profile = destination["profile"].as_str();
        let Some(adapter) = self
            .runtime
            .webhook_target(target, profile)
            .map_err(SendError::new)?
        else {
            if !self.runtime.platform_registered(target)
                && let Some(plugin) = super::moved::plugin(target)
            {
                let home = match profile.map(|p| self.runtime.webhook_profile(p)) {
                    Some(super::WebhookProfile::Served(home)) => home,
                    _ => self.settings.home.clone(),
                };
                let hint = plugin.hint(&home, profile).await;
                return Err(SendError::new(format!(
                    "Unknown platform: {target}. {hint}"
                )));
            }
            if !known_platform(target, self.runtime.as_ref()) {
                return Err(SendError::new(format!("Unknown platform: {target}")));
            }
            return Err(SendError::new(format!("Platform {target} not connected")));
        };
        let extra = &destination["deliver_extra"];
        let chat = if truth(&extra["chat_id"]) {
            text(&extra["chat_id"])
        } else {
            self.runtime
                .home_chat(target, profile)
                .ok_or_else(|| SendError::new(format!("No chat_id or home channel for {target}")))?
        };
        let thread = match &extra["message_thread_id"] {
            thread if truth(thread) => thread,
            _ => &extra["thread_id"],
        };
        // The copy looks for an empty thread, and the chat app gets none.
        let copied = Some(thread).filter(|thread| !thread.is_null()).map(text);
        let thread = copied.clone().filter(|_| truth(thread));
        if !self
            .runtime
            .target_allowed(target, profile, &chat, thread.as_deref())
        {
            return Err(SendError::new(format!(
                "{target}:{chat} is not routed to profile {}",
                profile.unwrap_or("None")
            )));
        }
        let mut to = Recipient::chat(chat);
        to.thread_id = thread;
        let sent = self
            .runtime
            .send_webhook_target(adapter.as_ref(), &to, content, direct)
            .await?;
        if destination["mirror"] == true {
            let name = destination["route"]
                .as_str()
                .filter(|s| !s.is_empty())
                .unwrap_or("webhook");
            let mirrored = format!("[Webhook delivery: {name}]\n{content}");
            if self
                .runtime
                .mirror_webhook(target, profile, &to.chat_id, copied.as_deref(), &mirrored)
                .await
            {
                info!(target:LOG,"[webhook] Route '{name}' delivery mirrored into {target}:{} session",to.chat_id);
            } else {
                debug!(target:LOG,"[webhook] Route '{name}' delivery not mirrored into {target}:{} session",to.chat_id);
            }
        }
        Ok(sent)
    }

    async fn comment(&self, content: &str, destination: &Value) -> SendResult {
        let extra = &destination["deliver_extra"];
        let repo = &extra["repo"];
        let number = &extra["pr_number"];
        if !truth(repo) || !truth(number) {
            error!(target:LOG,"[webhook] github_comment delivery missing repo or pr_number");
            return Err(SendError::new("Missing repo or pr_number"));
        }
        let Some(id) = integer(number).ok().filter(|n| *n > 0) else {
            error!(target:LOG,"[webhook] invalid pr_number: {}",repr(number));
            return Err(SendError::new("Invalid pr_number"));
        };
        let Some(repository) = repo.as_str().filter(|s| REPO.is_match(s)) else {
            error!(target:LOG,"[webhook] invalid repo format: {}",repr(repo));
            return Err(SendError::new("Invalid repo format"));
        };
        let mut command = Command::new(&self.github);
        #[cfg(test)]
        command.env_clear().env("TMPDIR", &self.settings.home);
        command.envs(self.runtime.variables());
        command.kill_on_drop(true).args([
            "pr",
            "comment",
            &id.to_string(),
            "--repo",
            repository,
            "--body",
            content,
        ]);
        if let Some(profile) = destination["profile"]
            .as_str()
            .filter(|name| !name.is_empty() && *name != "default")
        {
            for key in ["GH_TOKEN", "GITHUB_TOKEN"] {
                command.env_remove(key);
                if let Some(value) = self
                    .runtime
                    .github_secret(profile, key)
                    .filter(|s| !s.is_empty())
                {
                    command.env(key, value);
                }
            }
        }
        let output = match timeout(Duration::from_secs(30), command.output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(e)) if e.kind() == std::io::ErrorKind::NotFound => {
                error!(target:LOG,"[webhook] 'gh' CLI not found — install GitHub CLI for github_comment delivery");
                return Err(SendError::new("gh CLI not installed"));
            }
            result => {
                let reason = match result {
                    Ok(Err(e)) => e.to_string(),
                    _ => "gh pr comment timed out after 30 seconds".to_owned(),
                };
                error!(target:LOG,"[webhook] github_comment delivery error: {reason}");
                return Err(SendError::new(reason));
            }
        };
        if output.status.success() {
            info!(target:LOG,"[webhook] Posted comment on {repository}#{}",text(number));
            Ok(Sent::default())
        } else {
            let reason = String::from_utf8_lossy(&output.stderr);
            error!(target:LOG,"[webhook] gh pr comment failed: {reason}");
            Err(SendError::new(reason.into_owned()))
        }
    }
}
