//! `/model`: another model for the next turn, for this conversation or for all.
//!
//! The rules and the texts are from `hermes_cli/model_switch_args.py` and `gateway/slash_commands_model.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    sync::{PoisonError, atomic::Ordering::Relaxed},
    time::Duration,
};

use ferrmes_prompt::{WindowSource, format_commas, settings_file::Leaf};
use ferrmes_storage::ChosenServer;
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tracing::{debug, warn};

use super::{
    chats::{self, Wanted},
    commands::{CommandError, Order, saved_id},
    saving::{Change, save},
};
use crate::gateway::{
    config::{Choice, Config, RouteError},
    servers::is_same_address,
};

const LOG: &str = "gateway.run";
const EFFORTS: [&str; 9] = [
    "none",
    "minimal",
    "low",
    "medium",
    "high",
    "xhigh",
    "max",
    "ultra",
    "persistent",
];

/// What a person asks for with `/model`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is an option of the command, and the message for two at once names both"
)]
struct Request {
    model: String,
    provider: Option<String>,
    effort: Option<String>,
    is_global: bool,
    is_session: bool,
    is_once: bool,
    is_refresh: bool,
}

impl Request {
    fn parse(words: &str) -> Result<Self, &'static str> {
        let mut request = Self::default();
        let mut model = Vec::new();
        let words: Vec<_> = words.split_whitespace().map(with_hyphens).collect();
        let mut rest = words.iter();
        while let Some(word) = rest.next() {
            match &**word {
                "--global" => request.is_global = true,
                "--session" => request.is_session = true,
                "--once" => request.is_once = true,
                "--refresh" => request.is_refresh = true,
                flag @ ("--provider" | "--reasoning") => match rest.next() {
                    None => model.push(flag),
                    Some(value) if flag == "--provider" => request.provider = Some(value.clone()),
                    Some(value) => request.effort = Some(value.to_lowercase()),
                },
                word => model.push(word),
            }
        }
        request.model = model.join(" ");
        let has_target = !request.model.is_empty() || request.provider.is_some();
        let has_flags = request
            != Self {
                model: request.model.clone(),
                is_refresh: request.is_refresh,
                ..Self::default()
            };
        let effort = request.effort.as_deref();
        if request.is_once && request.is_global {
            Err("/model --once cannot be combined with --global")
        } else if request.is_once && !has_target {
            Err("/model --once requires a model or provider.")
        } else if effort.is_some_and(|effort| !EFFORTS.contains(&effort)) {
            Err(
                "/model --reasoning takes none, minimal, low, medium, high, xhigh, max, ultra or persistent.",
            )
        } else if request.is_reset() && has_flags {
            Err(
                "/model reset takes no flags — it clears this session's model override so the configured default applies again.",
            )
        } else {
            Ok(request)
        }
    }

    fn is_reset(&self) -> bool {
        self.model.eq_ignore_ascii_case("reset")
    }

    /// Whether `config.yaml` gets the model too (`resolve_persist_behavior`).
    fn is_for_all(&self, settings: &Value) -> bool {
        if self.is_once || self.is_session {
            return false;
        }
        let model = &settings["model"];
        let is_set = |value: &Value| value.as_str().is_some_and(|text| !text.trim().is_empty());
        let has_own = is_set(model) || is_set(&model["default"]) || is_set(&model["provider"]);
        self.is_global || !has_own || settings["model"]["persist_switch_by_default"] == true
    }
}

/// Phones write two hyphens as one long line.
fn with_hyphens(word: &str) -> String {
    const NAMES: [&str; 6] = [
        "provider",
        "reasoning",
        "global",
        "session",
        "refresh",
        "once",
    ];
    let name = word.strip_prefix(['\u{2012}', '\u{2013}', '\u{2014}', '\u{2015}']);
    match name.filter(|name| NAMES.contains(name)) {
        Some(name) => format!("--{name}"),
        None => word.to_owned(),
    }
}

/// What the `model` section gets for a new choice (`model_selection_config_updates`). `None`: the setting belongs to the old
/// model or to the old server, so it goes. A key must not go to another server.
pub(super) fn saved_choice(old: &Value, choice: &Choice) -> Vec<(&'static str, Option<String>)> {
    let text = |name: &str| old[name].as_str().unwrap_or_default().trim();
    let (address, provider) = (text("base_url"), text("provider").to_lowercase());
    let is_same_provider = provider == choice.provider.to_lowercase();
    let is_same_address = is_same_address(address, &choice.base_url);
    let configured = ["default", "model"].map(text);
    let configured = configured.into_iter().find(|name| !name.is_empty());
    let has_same_size = configured.is_none_or(|model| model == choice.model)
        && if address.is_empty() {
            provider.is_empty() || is_same_provider
        } else {
            is_same_address
        };
    let of_model = (!has_same_size).then_some("context_length");
    let of_server = ["api_key", "api", "key_env", "api_key_env"];
    let of_server = of_server
        .into_iter()
        .filter(|_| !(is_same_provider && is_same_address));
    let stale = of_model.into_iter().chain(of_server);
    let stale = stale.filter(|name| old.get(name).is_some());
    let values = [
        ("default", choice.model.clone()),
        ("provider", choice.provider.clone()),
        ("base_url", choice.base_url.clone()),
        ("api_mode", "chat_completions".to_owned()),
    ];
    let values = values.map(|(name, value)| (name, Some(value)));
    values
        .into_iter()
        .chain(stale.map(|name| (name, None)))
        .collect()
}

/// `_auto_detect_local_model`: the model of a server that has only one.
async fn only_model_at(address: &str) -> Option<String> {
    let address = address.trim_end_matches('/');
    let version = if address.ends_with("/v1") { "" } else { "/v1" };
    let client = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(2))
        .read_timeout(Duration::from_secs(3))
        .build()
        .ok()?;
    let answer = client.get(format!("{address}{version}/models")).send();
    let models = async { answer.await?.error_for_status()?.json::<Value>().await };
    let models = models.await.inspect_err(|problem| {
        debug!(target: "hermes_cli.runtime_provider", "Auto-detect model from {address} failed: {problem}");
    });
    match &models.ok()?["data"].as_array()?[..] {
        [model] => {
            let name = model["id"].as_str().filter(|name| !name.is_empty())?;
            Some(name.to_owned())
        }
        _ => None,
    }
}

async fn choice(config: &Config, request: &Request, now: &Wanted) -> Result<Choice, RouteError> {
    let choose = |model: &str| {
        let (wanted, now, address) = (&request.provider, &now.provider, &now.base_url);
        config.choose(model, wanted.as_deref(), now.as_deref(), address.as_deref())
    };
    let choice = choose(&request.model);
    if let Err(RouteError::NoModelOfServer { address, .. }) = &choice
        && let Some(model) = only_model_at(address).await
    {
        return choose(&model);
    }
    choice
}

impl Order<'_> {
    pub(super) async fn model(&self, words: &str) -> Result<String, CommandError> {
        let request = match Request::parse(words) {
            Ok(request) => request,
            Err(problem) => return Ok(format!("❌ {problem}")),
        };
        if request.effort.is_some() {
            return Ok("`/model --reasoning` is not available in ferrmes yet.".to_owned());
        }
        let entry = chats::entry(self.gateway, self.place).await?;
        let entry = entry.unwrap_or_default();
        if request.is_reset() {
            return self.reset_model(&entry).await;
        }
        let config = match self.gateway.read_settings().await {
            Ok(config) => config,
            Err(problem) => return Ok(format!("Error: {problem}")),
        };
        let own = self.own_wanted(&entry);
        let now = own.unwrap_or_else(|| {
            let room = self.room();
            let (model, provider) = config.shown_route(room.model, room.provider.as_deref());
            Wanted {
                model,
                provider,
                base_url: None,
            }
        });
        let before = now.model.as_deref().unwrap_or("unknown");
        if request.model.is_empty() && request.provider.is_none() {
            let provider = now.provider.as_deref().unwrap_or("custom");
            return Ok(format!(
                "Current: `{before}` on {provider}\n\n`/model <name>` — switch model\n`/model <name> --provider <slug>` — switch provider\n`/model <name> --global` — persist\n`/model reset` — clear this session's override"
            ));
        }
        match choice(&config, &request, &now).await {
            Ok(choice) => self.switch(&request, before, &choice).await,
            Err(problem) => Ok(format!("Error: {problem}")),
        }
    }

    async fn switch(
        &self,
        request: &Request,
        before: &str,
        choice: &Choice,
    ) -> Result<String, CommandError> {
        let is_for_all = request.is_for_all(&self.now.choices.settings);
        let mut failure = None;
        let server = (choice.provider.clone(), Some(choice.base_url.clone()));
        self.note_model(&choice.model, Some(server)).await?;
        if is_for_all && let Err(problem) = self.save_model(choice).await {
            warn!(target: LOG, "Failed to persist model switch: {problem}");
            failure = Some(problem);
        }
        let is_saved = is_for_all && failure.is_none();
        let wanted = Wanted {
            model: Some(choice.model.clone()),
            provider: Some(choice.provider.clone()),
            base_url: Some(choice.base_url.clone()),
        };
        *self
            .talk
            .once
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = request.is_once.then_some(wanted);
        self.talk.has_new_model.store(true, Relaxed);
        if request.is_once {
            // As in `keep_model`: the note about the model must reach the next turn.
            let change = |entry: &mut Map<String, Value>| {
                entry.insert("was_auto_reset".to_owned(), false.into());
            };
            chats::change_entry(self.gateway, self.place, change).await?;
        } else {
            // A chat with settings of its own does not follow the model of all.
            let is_kept = !is_saved || self.room().is_known;
            self.keep_model(is_kept.then(|| {
                json!({"model": choice.model, "provider": choice.provider, "base_url": choice.base_url})
            }))
            .await?;
        }
        let only_once = if request.is_once {
            "This override applies to the next turn only. "
        } else {
            ""
        };
        self.tell_the_model(format!(
            "[Note: model was just switched from {before} to {} via {}. {only_once}Adjust your self-identification accordingly.]",
            choice.model, choice.label
        ));
        let mark = match choice.window.source {
            _ if choice.is_pinned => " (pinned)",
            WindowSource::Fallback => " (fallback)",
            _ => "",
        };
        let tokens = format_commas(choice.window.tokens);
        let mut lines = vec![
            format!("Model switched to `{}`", choice.model),
            format!("Provider: {}", choice.label),
            format!("Context: {tokens} tokens{mark}"),
        ];
        let session_only = "_(session only — add `--global` to persist)_";
        if let Some(problem) = failure {
            lines.push(format!("Warning: config.yaml not updated ({problem})"));
            lines.push(session_only.to_owned());
        } else if is_saved {
            lines.push("Saved to config.yaml (`--global`)".to_owned());
        } else if request.is_once {
            lines.push("    (next turn only — restores after one response)".to_owned());
        } else {
            lines.push(session_only.to_owned());
        }
        Ok(lines.join("\n"))
    }

    /// `persist_model_selection`: the model with its server.
    async fn save_model(&self, choice: &Choice) -> Result<(), String> {
        let values = saved_choice(&self.now.choices.settings["model"], choice);
        let home = self.gateway.home.path().to_owned();
        let saved = spawn_blocking(move || {
            let changes = values.iter().map(|(name, value)| {
                let value = value.as_deref().map_or(Leaf::Absent, Leaf::Text);
                (vec!["model", *name], value)
            });
            save(&home, &changes.collect::<Vec<Change<'_>>>())
        });
        let saved = saved.await;
        saved.unwrap_or_else(|problem| Err(problem.to_string()))
    }

    /// `state.db` shows the chosen model at once, before a turn uses it.
    async fn note_model(
        &self,
        model: &str,
        server: Option<(String, Option<String>)>,
    ) -> Result<(), CommandError> {
        let entry = chats::enter(self.gateway, self.place, &self.event.source).await?;
        let id = saved_id(&entry)?;
        let model = model.to_owned();
        let noted = self.gateway.storage.write(move |store| {
            let server = server.as_ref().map(|(provider, base_url)| ChosenServer {
                provider,
                base_url: base_url.as_deref(),
                api_mode: base_url.is_some().then_some("chat_completions"),
            });
            store.choose_model(&id, &model, server)
        });
        if let Err(problem) = noted.await {
            debug!(target: LOG, "Failed to persist model switch to DB: {problem}");
        }
        Ok(())
    }

    /// Saves the model of this conversation, or takes it away.
    async fn keep_model(&self, model: Option<Value>) -> Result<(), CommandError> {
        let change = {
            let model = model.clone();
            move |entry: &mut Map<String, Value>| {
                entry.insert("model_override".to_owned(), model.unwrap_or_default());
                // The person set the new chat up, so the next turn does not say that it is new.
                entry.insert("was_auto_reset".to_owned(), false.into());
            }
        };
        let is_kept = chats::change_entry(self.gateway, self.place, change).await?;
        if !is_kept && let Some(model) = model {
            // The model comes before the first message, so the conversation gets its chat now.
            self.chat().await?;
            let change = move |entry: &mut Map<String, Value>| {
                entry.insert("model_override".to_owned(), model);
            };
            chats::change_entry(self.gateway, self.place, change).await?;
        }
        Ok(())
    }

    fn tell_the_model(&self, note: String) {
        *self
            .talk
            .note
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(note);
    }

    /// `_channel_default_route`: the model without one of this conversation, and its provider. A provider of the place
    /// counts only beside a model of the place.
    async fn usual_model(&self) -> (Option<String>, Option<String>) {
        let room = self.room();
        if room.model.is_some() {
            return (room.model, room.provider);
        }
        let config = self.gateway.read_settings().await;
        let (model, provider) = config
            .map(|config| config.usual_model())
            .unwrap_or_default();
        let provider = provider.filter(|name| name.to_lowercase() != "auto");
        (model, provider)
    }

    async fn reset_model(&self, entry: &Value) -> Result<String, CommandError> {
        let once = self.talk.once.lock();
        let once = once.unwrap_or_else(PoisonError::into_inner).take();
        let old = once.or_else(|| Wanted::of_chat(entry));
        let (model, provider) = self.usual_model().await;
        let usual = model.as_deref().unwrap_or("unknown");
        let Some(old) = old.and_then(|old| old.model) else {
            return Ok(format!(
                "No session model override is active — already using `{usual}` (the channel/global default)."
            ));
        };
        self.keep_model(None).await?;
        self.talk.has_new_model.store(true, Relaxed);
        let server = provider.map(|provider| (provider, None));
        self.note_model(model.as_deref().unwrap_or_default(), server)
            .await?;
        self.tell_the_model(format!(
            "[Note: the session model override was cleared; model changed from {old} back to the default {usual}. Adjust your self-identification accordingly.]"
        ));
        Ok(format!(
            "Session model override cleared — now using `{usual}` (the channel/global default). Conversation history kept."
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The arguments of `/model` in Hermes: `hermes_cli/model_switch_args.py`.
    #[test]
    fn the_words_after_the_command_are_a_model_and_flags() {
        let request = Request::parse("big-model —global --provider custom").unwrap();
        assert_eq!(request.model, "big-model");
        assert_eq!(request.provider.as_deref(), Some("custom"));
        assert!(request.is_global);
        // Without a value, the last flag is a part of the name.
        assert_eq!(
            Request::parse("big --provider").unwrap().model,
            "big --provider"
        );
        let problems = [
            (
                "big --once --global",
                "/model --once cannot be combined with --global",
            ),
            ("--once", "/model --once requires a model or provider."),
            (
                "big --reasoning huge",
                "/model --reasoning takes none, minimal, low, medium, high, xhigh, max, ultra or persistent.",
            ),
            (
                "Reset --global",
                "/model reset takes no flags — it clears this session's model override so the configured default applies again.",
            ),
        ];
        for (words, problem) in problems {
            assert_eq!(Request::parse(words), Err(problem), "{words}");
        }
    }

    /// `resolve_persist_behavior` of Hermes.
    #[test]
    fn a_model_is_for_all_only_when_the_person_or_the_settings_say_so() {
        let is_for_all =
            |words: &str, settings: Value| Request::parse(words).unwrap().is_for_all(&settings);
        let configured = json!({"model": {"default": "small"}});
        assert!(!is_for_all("big", configured.clone()));
        assert!(!is_for_all("big", json!({"model": "small"})));
        assert!(is_for_all("big --global", configured));
        assert!(is_for_all(
            "big",
            json!({"model": {"base_url": "http://127.0.0.1/v1"}})
        ));
        assert!(!is_for_all("big --session", json!({})));
        let by_default = json!({"model": {"default": "small", "persist_switch_by_default": true}});
        assert!(is_for_all("big", by_default.clone()));
        assert!(!is_for_all("big --once", by_default));
    }
}
