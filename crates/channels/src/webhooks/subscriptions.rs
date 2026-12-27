//! Dynamic subscriptions and route control from Hermes Agent v1.0.8,
//! `hermes_cli/webhook.py`. See test-kit/HERMES-LICENSE for the MIT notice.

mod config;
mod display;
mod post;
pub(super) mod profile;
pub use profile::{
    default_channel_home, is_live_profile, is_profile_name, live_profiles, normalize_profile,
    profile_layout, select_profile,
};
mod transport;

use super::{routes::FILE, settings::builtin_platform, store};
use crate::python::{float, parse_int, str_repr, strip};
use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::Utc;
use serde_json::{Value, json};
use std::{
    io,
    path::{Path, PathBuf},
    process::ExitCode,
};
use tokio::task::spawn_blocking;

/// The editable fields of a subscription. Omission of the profile or provider
/// preserves the old binding. Other options replace the corresponding fields.
#[derive(Default)]
pub struct WebhookSubscription {
    pub name: String,
    pub prompt: String,
    pub events: String,
    pub description: String,
    pub skills: String,
    pub deliver: String,
    pub deliver_chat_id: String,
    pub secret: String,
    pub route_profile: Option<String>,
    pub deliver_only: bool,
    pub mirror_to_session: bool,
    pub script: String,
    pub cron_job: String,
    signature: Option<String>,
    batch_max: Option<String>,
    batch_window: Option<f64>,
}

#[derive(Debug, thiserror::Error)]
enum CommandError {
    #[error("{0}")]
    Input(String),
    #[error(transparent)]
    Write(#[from] io::Error),
}

impl From<String> for CommandError {
    fn from(text: String) -> Self {
        Self::Input(text)
    }
}

impl From<&str> for CommandError {
    fn from(text: &str) -> Self {
        Self::Input(text.to_owned())
    }
}

fn values(items: &str) -> Vec<&str> {
    if items.is_empty() {
        vec![]
    } else {
        items.split(',').map(strip).collect()
    }
}

fn known(target: &str, registered: &dyn Fn(&str) -> bool) -> bool {
    matches!(target, "log" | "github_comment") || builtin_platform(target) || registered(target)
}

impl WebhookSubscription {
    /// Parse a signature pin without changing the old one when absent.
    ///
    /// # Errors
    /// Returns the command parser's diagnostic for an unknown provider.
    pub fn set_signature(&mut self, scheme: String) -> Result<(), String> {
        if !matches!(scheme.as_str(), "generic" | "github" | "gitlab" | "linear") {
            return Err(format!(
                "invalid choice: {} (choose from 'generic', 'github', 'gitlab', 'linear')",
                str_repr(&scheme)
            ));
        }
        self.signature = Some(scheme);
        Ok(())
    }

    /// Parse the batch quiet window, in seconds.
    ///
    /// # Errors
    /// Returns a parser diagnostic for a nonnumeric argument. Range checks
    /// happen at command execution, after checking platform enablement.
    pub fn set_window(&mut self, value: &str) -> Result<(), String> {
        self.batch_window =
            Some(float(value).ok_or_else(|| format!("invalid float value: {}", str_repr(value)))?);
        Ok(())
    }

    /// Parse a maximum pending event count.
    ///
    /// # Errors
    /// Returns a parser diagnostic for a noninteger argument.
    pub fn set_maximum(&mut self, value: &str) -> Result<(), String> {
        self.batch_max =
            Some(parse_int(value).map_err(|_| format!("invalid int value: {}", str_repr(value)))?);
        Ok(())
    }

    fn batch(&self) -> Result<Option<Value>, String> {
        const RANGE: &str = "--batch-window must be positive and --batch-max between 1 and 200.";
        if self.batch_window.is_none() && self.batch_max.is_none() {
            return Ok(None);
        }
        if strip(&self.cron_job).is_empty() {
            return Err("--batch-window/--batch-max queue events for one cron job run; they need --cron-job.".into());
        }
        let mut batch = json!({});
        if let Some(window) = self.batch_window {
            if !window.is_finite() || window <= 0.0 {
                return Err(RANGE.into());
            }
            batch["window_seconds"] = json!(window);
        }
        if let Some(maximum) = &self.batch_max {
            let limit = maximum
                .parse::<u8>()
                .ok()
                .filter(|n| (1..=200).contains(n))
                .ok_or(RANGE)?;
            batch["max_events"] = json!(limit);
        }
        Ok(Some(batch))
    }

    fn route(&self, home: &Path, old: Option<&Value>) -> Result<Value, String> {
        let existing = old.unwrap_or(&Value::Null);
        let previous = existing
            .get("profile")
            .cloned()
            .unwrap_or_else(|| json!("default"));
        let profile = match &self.route_profile {
            Some(name) => Value::String(profile::select(home, name)?),
            None => previous.clone(),
        };
        let changed = old.is_some() && previous != profile;
        if changed && !self.secret.is_empty() && existing["secret"] == self.secret {
            return Err("Rebinding a webhook route requires a new HMAC secret. Omit --secret to generate one automatically, or provide a different secret.".into());
        }
        let secret = if !self.secret.is_empty() {
            self.secret.clone()
        } else if !changed
            && let Some(secret) = existing["secret"].as_str().filter(|s| !s.is_empty())
        {
            secret.to_owned()
        } else {
            URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
        };
        let mut route = json!({
            "description":self.description,
            "events":values(&self.events),
            "secret":secret,
            "prompt":self.prompt,
            "skills":values(&self.skills),
            "deliver":self.deliver,
            "profile":profile,
        });
        // Dropping a false or invalid stored pin would enable other schemes.
        if let Some(scheme) = &self.signature {
            route["signature"] = json!(scheme);
        } else if old.is_none() {
            route["signature"] = json!("generic");
        } else if let Some(pin) = existing.get("signature") {
            route["signature"] = pin.clone();
        }
        route["created_at"] = json!(Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string());
        Ok(route)
    }

    fn save(
        mut self,
        home: &Path,
        registered: &dyn Fn(&str) -> bool,
    ) -> Result<(String, Value, bool), CommandError> {
        let batch = self.batch()?;
        self.name = strip(&self.name).to_lowercase().replace(' ', "-");
        if !profile::valid_name(&self.name) {
            return Err(format!(
                "Invalid name '{}'. Use lowercase alphanumeric with hyphens/underscores.",
                self.name
            )
            .into());
        }
        if self.deliver.is_empty() {
            self.deliver = "log".into();
        }
        if !known(&self.deliver, registered) {
            return Err(format!(
                "Unknown delivery target '{}'. Use a platform name such as 'telegram'; pass its chat ID separately with --deliver-chat-id.",
                self.deliver
            ).into());
        }
        if self.description.is_empty() {
            self.description = format!("Agent-created subscription: {}", self.name);
        }
        let subs = store::object(&home.join(FILE));
        let old = subs.get(&self.name);
        let mut route = self.route(home, old)?;
        if self.deliver_only {
            if !self.cron_job.is_empty() {
                return Err("--deliver-only and --cron-job are mutually exclusive. --deliver-only pushes the rendered template as a message; --cron-job fires an existing cron job (which handles its own delivery).".into());
            }
            if self.deliver == "log" {
                return Err("--deliver-only requires --deliver to be a real target (telegram, discord, slack, github_comment, etc.) — not 'log'.".into());
            }
            route["deliver_only"] = Value::Bool(true);
        }
        if self.mirror_to_session {
            route["mirror_to_session"] = Value::Bool(true);
        }
        let job = strip(&self.cron_job);
        if !job.is_empty() {
            let profile = route["profile"]
                .as_str()
                .ok_or("profile name must be a string")?;
            route["cron_job"] = Value::String(profile::job_id(home, profile, job)?);
        }
        if let Some(batch) = batch {
            route["batch"] = batch;
        }
        let script = strip(&self.script);
        if !script.is_empty() {
            route["script"] = json!(script);
        }
        if !self.deliver_chat_id.is_empty() {
            route["deliver_extra"] = json!({"chat_id":self.deliver_chat_id});
        }
        let saved = store::replace(home, &self.name, route, old)?;
        Ok((self.name, saved, old.is_some()))
    }
}

/// Operations on the launch profile's webhook subscriptions.
pub enum WebhookSubscriptions {
    Subscribe(Box<WebhookSubscription>),
    List,
    Remove(String),
    Test { name: String, payload: String },
    Pending(String),
    Flush(String),
}

impl WebhookSubscriptions {
    pub async fn run(self, home: PathBuf) -> ExitCode {
        self.run_with_plugins(home, |_| false).await
    }

    /// Discover additional platform targets when a name is unknown to core.
    /// Filesystem access and plugin discovery run on a blocking worker.
    pub async fn run_with_plugins(
        self,
        home: PathBuf,
        registered: impl Fn(&str) -> bool + Send + 'static,
    ) -> ExitCode {
        let command_home = home.clone();
        let request = spawn_blocking(move || {
            let settings = config::settings(&home);
            let base = config::base_url(&home, &settings).map_err(CommandError::from)?;
            self.prepare(&home, &base, &registered)
        })
        .await;
        match request {
            Ok(Ok(None)) => ExitCode::SUCCESS,
            Ok(Ok(Some(post))) => post.send().await,
            Ok(Err(CommandError::Write(error)))
                if ferrmes_storage::disk_space::no_space_error(&error) =>
            {
                let notice = ferrmes_storage::disk_space::disk_notice(
                    &command_home,
                    "This command could not finish.",
                    Some(&command_home),
                );
                eprintln!("Error: {notice}");
                ExitCode::FAILURE
            }
            Ok(Err(CommandError::Write(error))) => {
                println!("Error: {error}");
                ExitCode::FAILURE
            }
            Ok(Err(message)) => {
                println!("{message}");
                ExitCode::FAILURE
            }
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        }
    }

    fn prepare(
        self,
        home: &Path,
        base: &str,
        registered: &dyn Fn(&str) -> bool,
    ) -> Result<Option<post::Post>, CommandError> {
        match self {
            Self::Subscribe(options) => {
                let (name, route, updated) =
                    options
                        .save(home, registered)
                        .map_err(|error| match error {
                            CommandError::Input(text) => {
                                CommandError::Input(format!("Error: {text}"))
                            }
                            CommandError::Write(error) => CommandError::Write(error),
                        })?;
                display::saved(home, base, &name, &route, updated);
            }
            Self::List => display::list(base, &store::object(&home.join(FILE)), registered),
            Self::Remove(name) => {
                let name = strip(&name).to_lowercase();
                if store::remove(home, &name)? {
                    println!("  Removed webhook subscription: {name}");
                } else {
                    println!("  No subscription named '{name}'.");
                    println!("  Note: Static routes from config.yaml cannot be removed here.");
                }
            }
            Self::Test { name, payload } => {
                return post::Post::prepare(home, base, &name, post::Action::Test(payload))
                    .map_err(CommandError::from);
            }
            Self::Pending(name) => {
                return post::Post::prepare(home, base, &name, post::Action::Pending)
                    .map_err(CommandError::from);
            }
            Self::Flush(name) => {
                return post::Post::prepare(home, base, &name, post::Action::Flush)
                    .map_err(CommandError::from);
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    #[tokio::test]
    async fn discover_only_unregistered_delivery_targets() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        fs::write(
            home.join("config.yaml"),
            "platforms:\n  webhook:\n    enabled: true\n",
        )
        .unwrap();
        let dir = home.join("plugins/custom_chat");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("plugin.yaml"),
            "name: custom_chat-platform\nkind: platform\n",
        )
        .unwrap();
        for name in ["teams", "custom_chat"] {
            let command = WebhookSubscriptions::Subscribe(Box::new(WebhookSubscription {
                name: name.into(),
                deliver: name.into(),
                ..WebhookSubscription::default()
            }));
            assert_eq!(command.run(home.to_owned()).await, ExitCode::FAILURE);
            assert!(!home.join(FILE).exists());
        }
        for name in [
            "telegram",
            "github_comment",
            "qqbot",
            "custom_chat",
            "teams",
        ] {
            let options = WebhookSubscription {
                name: name.into(),
                deliver: name.into(),
                ..WebhookSubscription::default()
            };
            let command = WebhookSubscriptions::Subscribe(Box::new(options));
            let result = command
                .run_with_plugins(home.to_owned(), |target| {
                    assert!(matches!(target, "custom_chat" | "teams"));
                    true
                })
                .await;
            assert_eq!(result, ExitCode::SUCCESS);
            assert_eq!(store::object(&home.join(FILE))[name]["deliver"], name);
        }
    }

    #[test]
    fn hermes_repairs_legacy_jobs_during_lookup() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        fs::create_dir(home.join("cron")).unwrap();
        let path = home.join("cron/jobs.json");
        for old in [
            json!([{"id":"a","name":"daily"}]),
            json!({"jobs":{"a":{"name":"daily"}}}),
        ] {
            fs::write(&path, old.to_string()).unwrap();
            assert_eq!(profile::job_id(home, "default", "daily").unwrap(), "a");
            let repaired: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
            assert_eq!(repaired["jobs"], json!([{"id":"a","name":"daily"}]));
            assert!(repaired["updated_at"].is_string());
        }
    }

    #[test]
    fn cron_id_precedes_disabled_and_ambiguous_names() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let cron = home.join("cron");
        fs::create_dir(&cron).unwrap();
        fs::write(
            cron.join("jobs.json"),
            json!({"jobs":[
                {"id":"other","name":"daily"},
                {"id":"daily","name":"Report","enabled":false},
                {"id":"third","name":"daily"},
            ]})
            .to_string(),
        )
        .unwrap();
        assert_eq!(profile::job_id(home, "default", "daily").unwrap(), "daily");
        assert_eq!(profile::job_id(home, "default", "REPORT").unwrap(), "daily");
        assert!(profile::job_id(home, "default", "Daily").is_err());
    }

    #[test]
    fn reject_empty_and_tombstoned_profile_directories() {
        let dir = tempdir().unwrap();
        let home = dir.path();
        let root = home.join("profiles");
        let team = root.join("team");
        fs::create_dir_all(&team).unwrap();
        assert!(profile::select(home, "team").is_err());
        std::os::unix::fs::symlink("missing", team.join(".env")).unwrap();
        assert_eq!(profile::select(home, " Team ").unwrap(), "team");
        fs::create_dir(root.join(".deleted")).unwrap();
        fs::write(root.join(".deleted/team"), "deleted\n").unwrap();
        assert!(profile::select(home, "team").is_err());
    }
}
