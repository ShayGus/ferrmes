//! The gateway owns the committed admission, the running channels and jobs.
//! A webhook adapter keeps only short-lived response routing and receipts.

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
};

use async_trait::async_trait;
use serde_json::Value;

use crate::{Admission, Channel, Gateway, MessageEvent, Recipient, SendResult, SessionSource};

/// Resolution of a profile prefix on the launch listener.
pub enum WebhookProfile {
    /// An unknown name or a different profile on a single-profile listener.
    Unknown,
    /// A self-referential prefix when multiplexing is off.
    Launch,
    /// A served secondary or explicitly prefixed default.
    Served(PathBuf),
    /// The profile exists but is temporarily unavailable.
    Parked,
}

/// The producer input. Commit the validated destination and route digest
/// alongside the event. The older key is for matching a pre-upgrade receipt
/// only. It never authorizes new work.
pub struct WebhookDelivery {
    pub event: MessageEvent,
    pub profile: Option<String>,
    pub previous: Option<(String, String)>,
    pub targets: Option<Vec<String>>,
    pub toolsets: Option<Vec<String>>,
    pub destination: Result<Value, &'static str>,
    pub route_digest: String,
    /// Set to the Unix epoch for a stable admission across redeliveries.
    pub timestamp: f64,
}

impl WebhookDelivery {
    /// Freeze the current profile's home chat for a new committed delivery.
    /// Redeliveries use the earlier receipt before looking up current settings.
    ///
    /// # Errors
    /// Returns the authority refusal if the destination is invalid or this
    /// profile has no home channel for the selected platform.
    pub fn snapshot_destination(
        &self,
        runtime: &(impl WebhookRuntime + ?Sized),
    ) -> Result<Value, String> {
        let mut destination = self.destination.clone()?;
        let target = destination["deliver"].as_str().ok_or("invalid_params")?;
        if !matches!(target, "log" | "github_comment")
            && !super::value::truth(&destination["deliver_extra"]["chat_id"])
        {
            let profile = destination["profile"].as_str();
            let chat = runtime.webhook_home(target, profile)?;
            destination["deliver_extra"]["chat_id"] = Value::String(chat);
        }
        Ok(destination)
    }
}

/// The channel consults only the profile selected by the request. Implement
/// synchronous accessors with snapshots. State and service calls are async.
#[async_trait]
pub trait WebhookRuntime: Gateway {
    /// Hand off a delivery and wait for the durable producer's decision.
    ///
    /// # Errors
    /// An authority refusal, with its bounded reason and optional detail.
    async fn admit_webhook(&self, input: WebhookDelivery) -> Result<Admission, String> {
        input.snapshot_destination(self)?;
        Ok(self.admit_message(input.event))
    }

    /// None means this process has no authority and must use its local
    /// destination. With an authority, return the saved route digest and
    /// destination, or an error for missing, changed or unauthorized data.
    async fn retained_webhook(&self, _chat_id: &str) -> Option<Result<(String, Value), String>> {
        None
    }

    fn webhook_profile(&self, name: &str) -> WebhookProfile {
        if name == "default" {
            WebhookProfile::Launch
        } else {
            WebhookProfile::Unknown
        }
    }

    /// Resolve profile routing for a coalesced source before acknowledging it.
    fn coalesced_profile(&self, _source: &SessionSource) -> WebhookProfile {
        WebhookProfile::Launch
    }

    /// Forward another adapter's shared-listener request under its served profile.
    async fn forward_ingress(
        &self,
        _profile: &str,
        _tail: &str,
        _request: axum::extract::Request,
    ) -> axum::response::Response {
        use axum::response::IntoResponse as _;
        (
            axum::http::StatusCode::NOT_FOUND,
            "Unknown or unconfigured profile",
        )
            .into_response()
    }

    fn platform_registered(&self, _name: &str) -> bool {
        false
    }

    /// Return the authorized adapter for the named profile only.
    ///
    /// # Errors
    /// A platform with no loaded implementation can supply its installation hint.
    fn webhook_target(
        &self,
        _platform: &str,
        _profile: Option<&str>,
    ) -> Result<Option<Arc<dyn Channel>>, String> {
        Ok(None)
    }
    fn home_chat(&self, _platform: &str, _profile: Option<&str>) -> Option<String> {
        None
    }

    /// Resolve the launch or explicitly routed profile's own home channel.
    ///
    /// # Errors
    /// A profile's plugin registry may name its own installation command in
    /// a refusal. Never enter a different profile to find a fallback.
    fn webhook_home(&self, platform: &str, profile: Option<&str>) -> Result<String, String> {
        if !self.platform_registered(platform)
            && let Some(plugin) = super::moved::plugin(platform)
        {
            return Err(plugin.refusal(platform, profile));
        }
        self.home_chat(platform, profile)
            .ok_or_else(|| "not_found".to_owned())
    }

    /// Direct deliveries run outside the caller's session. A gateway that
    /// sets per-turn context masks it here while preserving the routed profile.
    ///
    /// # Errors
    /// Forwards the target's send error to the adapter.
    async fn send_webhook_target(
        &self,
        channel: &dyn Channel,
        to: &Recipient,
        text: &str,
        _direct: bool,
    ) -> SendResult {
        channel.send(to, text).await
    }
    fn target_allowed(
        &self,
        _platform: &str,
        _profile: Option<&str>,
        _chat: &str,
        _thread: Option<&str>,
    ) -> bool {
        true
    }
    /// Mirror as a user message with source label "webhook".
    async fn mirror_webhook(
        &self,
        _platform: &str,
        _profile: Option<&str>,
        _chat: &str,
        _thread: Option<&str>,
        _text: &str,
    ) -> bool {
        false
    }

    /// Runs off the request path. Return true once the scheduler claims the batch.
    ///
    /// # Errors
    /// An unclaimed run reports the scheduler's diagnostic.
    async fn run_webhook_job(
        &self,
        _profile: Option<&str>,
        _route: &str,
        _job: &str,
        _context: &str,
    ) -> Result<bool, String> {
        Ok(false)
    }

    /// Resolve a skill in its profile before replay decisions.
    ///
    /// # Errors
    /// If loading fails, the request keeps the original prompt.
    async fn webhook_skill(
        &self,
        _profile: Option<&str>,
        _name: &str,
        _prompt: &str,
    ) -> Result<Option<String>, String> {
        Ok(None)
    }

    /// Profile-scoped secret resolution for a secondary's GitHub client.
    fn github_secret(&self, _profile: &str, _name: &str) -> Option<OsString> {
        None
    }

    /// Provide the scrubbed child environment of the active profile.
    fn script_environment(&self, home: &Path) -> HashMap<OsString, OsString> {
        let mut env = HashMap::new();
        for key in ["PATH", "LANG", "LC_ALL", "TMPDIR", "HOME"] {
            if let Some(value) = std::env::var_os(key) {
                env.insert(OsString::from(key), value);
            }
        }
        env.insert("HERMES_HOME".into(), home.as_os_str().to_owned());
        env
    }

    /// The profile's interpreter for non-shell route scripts.
    fn script_python(&self) -> OsString {
        "python3".into()
    }

    /// Route-script output passes through the gateway's sensitive-text filter.
    /// A failure must redact the whole output, including diagnostic text.
    ///
    /// # Errors
    /// If the profile's redaction service is unavailable.
    fn redact_script_output(&self, text: &str) -> Result<String, String>;
}
