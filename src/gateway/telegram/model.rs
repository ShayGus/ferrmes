//! `/model`: another model for the next turn, for this conversation or for all.
//!
//! The rules and the texts are from `hermes_cli/model_switch_args.py` and `gateway/slash_commands_model.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::PoisonError;

use ferrmes_prompt::{format_commas, settings_file::Leaf};
use ferrmes_storage::ChosenServer;
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tracing::{debug, warn};

use super::{
    chats,
    commands::{CommandError, Order, saved_id},
    saving::{Change, save},
};
use crate::gateway::config::Route;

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
        let now = self.current_route(&entry).await;
        if request.model.is_empty() && request.provider.is_none() {
            let (model, provider) = match &now {
                Ok(route) => (&*route.model, &*route.provider),
                Err(_) => ("unknown", "unknown"),
            };
            return Ok(format!(
                "Current: `{model}` on {provider}\n\n`/model <name>` — switch model\n`/model <name> --provider <slug>` — switch provider\n`/model <name> --global` — persist\n`/model reset` — clear this session's override"
            ));
        }
        // Without a name, the provider of the chat stays.
        let has_own = chats::own_model(&entry).is_some();
        let of_room = || self.room().provider.filter(|_| !has_own);
        let provider = request.provider.clone().or_else(of_room);
        let wanted = Some(request.model.as_str()).filter(|model| !model.is_empty());
        let route = match chats::route_for(self.gateway, wanted, provider.as_deref()).await {
            Ok(route) => route,
            Err(problem) => return Ok(format!("Error: {problem}")),
        };
        let before = now.map_or_default(|route| route.model);
        self.switch(&request, &before, &route).await
    }

    async fn switch(
        &self,
        request: &Request,
        before: &str,
        route: &Route,
    ) -> Result<String, CommandError> {
        let is_for_all = request.is_for_all(&self.now.choices.settings);
        let mut failure = None;
        let server = (route.provider.clone(), Some(route.base_url.clone()));
        self.note_model(&route.model, Some(server)).await?;
        if is_for_all && let Err(problem) = self.save_model(route).await {
            warn!(target: LOG, "Failed to persist model switch: {problem}");
            failure = Some(problem);
        }
        let is_saved = is_for_all && failure.is_none();
        let once = request.is_once.then(|| route.model.clone());
        *self
            .talk
            .once
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = once;
        if !request.is_once {
            // A chat with settings of its own does not follow the model of all.
            let is_kept = !is_saved || self.room().is_known;
            self.keep_model(is_kept.then(|| {
                json!({"model": route.model, "provider": route.provider, "base_url": route.base_url})
            }))
            .await?;
        } else {
            // As in `keep_model`: the note about the model must reach the next turn.
            let change = |entry: &mut Map<String, Value>| {
                entry.insert("was_auto_reset".to_owned(), false.into());
            };
            chats::change_entry(self.gateway, self.place, change).await?;
        }
        let only_once = if request.is_once {
            "This override applies to the next turn only. "
        } else {
            ""
        };
        self.tell_the_model(format!(
            "[Note: model was just switched from {before} to {} via {}. {only_once}Adjust your self-identification accordingly.]",
            route.model, route.provider
        ));
        let mut lines = vec![
            format!("Model switched to `{}`", route.model),
            format!("Provider: {}", route.provider),
        ];
        if let Some(tokens) = route.context_length {
            lines.push(format!("Context: {} tokens", format_commas(tokens)));
        }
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

    /// `persist_model_selection`: the model with its server. The size of the context belongs to the old model.
    async fn save_model(&self, route: &Route) -> Result<(), String> {
        let old = &self.now.choices.settings["model"];
        let name = |key: &str| {
            old[key]
                .as_str()
                .map(str::trim)
                .filter(|name| !name.is_empty())
        };
        let configured = name("default").or_else(|| name("model"));
        let is_other = configured.is_some_and(|model| model != route.model);
        let has_size = old.get("context_length").is_some();
        let home = self.gateway.home.path().to_owned();
        let (model, provider) = (route.model.clone(), route.provider.clone());
        let base_url = route.base_url.clone();
        let saved = spawn_blocking(move || {
            let mut changes: Vec<Change<'_>> = vec![
                (vec!["model", "default"], Leaf::Text(&model)),
                (vec!["model", "provider"], Leaf::Text(&provider)),
                (vec!["model", "base_url"], Leaf::Text(&base_url)),
            ];
            if is_other && has_size {
                changes.push((vec!["model", "context_length"], Leaf::Absent));
            }
            save(&home, &changes)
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
        let usual = chats::route_for(self.gateway, None, None).await;
        let provider = self.now.choices.settings["model"]["provider"].as_str();
        let provider = provider.filter(|name| !name.is_empty() && name.to_lowercase() != "auto");
        (
            usual.ok().map(|route| route.model),
            provider.map(str::to_owned),
        )
    }

    async fn reset_model(&self, entry: &Value) -> Result<String, CommandError> {
        let once = self.talk.once.lock();
        let once = once.unwrap_or_else(PoisonError::into_inner).take();
        let old = once.or_else(|| chats::own_model(entry).map(str::to_owned));
        let (model, provider) = self.usual_model().await;
        let usual = model.as_deref().unwrap_or("unknown");
        let Some(old) = old else {
            return Ok(format!(
                "No session model override is active — already using `{usual}` (the channel/global default)."
            ));
        };
        self.keep_model(None).await?;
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
