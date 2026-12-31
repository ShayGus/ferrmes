//! `/model`: another model for the next turn, for this conversation or for all.
//!
//! The rules and the texts are from `hermes_cli/model_switch_args.py` and `gateway/slash_commands_model.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::sync::{LazyLock, PoisonError};

use ferrmes_prompt::{WindowSource, format_commas, settings_file::Leaf};
use ferrmes_storage::ChosenServer;
use ferrmes_tools::json_fmt::python_int;
use ferrmes_yaml::Yaml;
use regex::Regex;
use reqwest::Url;
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tracing::{debug, warn};

use super::{
    cards::{Does, Shows},
    chats,
    commands::{CommandError, Order, Reply, saved_id},
    config::is_placeholder,
    saving::{Change, save_by},
    strip,
    talk::{ChosenKey, Once},
};
use crate::gateway::{
    agent::context::UNKNOWN_WINDOW,
    catalog::{Listed, Server},
    config::{NO_KEY, Route, RouteError},
    stopping::whole_number,
};

const LOG: &str = "gateway.run";
/// The only provider that ferrmes has: the server of `model.base_url`.
const CUSTOM: &str = "custom";
const NOT_FOR_AGENTS: &str = "Nous Research Hermes 3 & 4 models are NOT agentic and are not designed for use with ferrmes. They lack the tool-calling capabilities required for agent workflows. Consider using an agentic model instead (Claude, GPT, Gemini, DeepSeek, etc.).";
const TRAINS_ON_DATA: &str = "!!! CONTRIBUTOR TIER — TRAINS ON YOUR DATA !!!\n\nThis is Meta's contributor tier. Selecting it permits Meta to use your\nprompts and completions to train future Meta models.\n\nSee current pricing and rate limits for the Meta Model API here:\n  https://dev.meta.ai/docs/pricing-rate-limits/\n\nIt lowers the barrier to entry for prototyping, testing integrations, and\nscaling experiments where training on your data is acceptable. Do NOT use it\nfor confidential, proprietary, personal, or otherwise sensitive data. For the\nsame model with no training on your data, select the standard variant\n(without the -contributor suffix).\n\nConfirm only if training on your prompts and completions is acceptable.";

const USAGE: &str = "`/model <name>` — switch model\n`/model <name> --provider <slug>` — switch provider\n`/model <name> --global` — persist\n`/model reset` — clear this session's override";

/// `_NOUS_HERMES_NON_AGENTIC_RE`
static OLD_HERMES: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "the pattern is part of the program")]
    Regex::new(r"(?i)(?:^|[/:])hermes[-_ ]?[34](?:[-_.:]|$)").expect("the pattern is right")
});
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

/// The first models as a text, for a chat without the card (`_model_provider_listing_lines`).
fn text_list(models: &[String]) -> String {
    const MOST: usize = 5;
    let shown: Vec<_> = models
        .iter()
        .take(MOST)
        .map(|model| format!("`{model}`"))
        .collect();
    let mut text = format!("**{}** `--provider {CUSTOM}` (current):\n", label(CUSTOM));
    if !shown.is_empty() {
        let hidden = models.len() - shown.len();
        let hidden = if hidden > 0 {
            format!(" (+{hidden} more)")
        } else {
            String::new()
        };
        text.extend(["  ", &*shown.join(", "), &*hidden, "\n"]);
    }
    text.push('\n');
    text
}

/// What a card of models needs to know when a tap comes.
pub(super) struct Pick {
    request: Request,
    /// The model of the conversation when the card came.
    before: String,
    /// The key of the conversation when the card came.
    key: ChosenKey,
}

/// A model for the conversation, after all checks.
#[derive(Clone)]
pub(super) struct Choice {
    request: Request,
    route: Route,
    /// `custom` or `auto`, as the person or the settings say.
    provider: String,
    before: String,
    warnings: Vec<String>,
    key: ChosenKey,
    is_tap: bool,
}

/// What a person must say yes to before the conversation gets the model.
pub(super) struct Question {
    pub(super) title: String,
    pub(super) text: String,
    pub(super) choice: Box<Choice>,
}

impl Choice {
    /// The answer when the person does not want the model.
    pub(super) fn refused(&self) -> String {
        let before = or_unknown(&self.before);
        format!("🟡 Model switch cancelled. Current model unchanged ({before}).")
    }
}

fn or_unknown(model: &str) -> &str {
    if model.is_empty() { "unknown" } else { model }
}

/// `get_label`
fn label(provider: &str) -> &str {
    if provider == CUSTOM {
        "Custom endpoint"
    } else {
        provider
    }
}

/// What the person must know before the model answers for the first time, whatever the conversation is.
pub(super) fn warning(model: &str) -> Option<(String, String)> {
    warning_of([price_warning(model), training_warning(model), None])
}

type Warning = (&'static str, String);

/// `combined_selection_warning`
fn warning_of(all: [Option<Warning>; 3]) -> Option<(String, String)> {
    let mut all: Vec<_> = all.into_iter().flatten().collect();
    if all.len() > 1 {
        let texts: Vec<_> = all.into_iter().map(|(_, text)| text).collect();
        return Some(("Model Selection Warning".to_owned(), texts.join("\n\n")));
    }
    let (title, text) = all.pop()?;
    Some((title.to_owned(), text))
}

/// `expensive_model_warning`, without the list of prices.
fn price_warning(model: &str) -> Option<Warning> {
    let model = strip(model);
    model.eq_ignore_ascii_case("openai/gpt-5.5-pro").then(|| {
        let text = format!(
            "!!! EXPENSIVE MODEL WARNING !!!\n\n{model} has known pricing above ferrmes' safety threshold.\nInput \
             tokens: unknown\nOutput tokens: unknown\nThreshold: more than $20/M input tokens or more than $100/M \
             output tokens.\ndid you mean to select openai/gpt-5.5?\nConfirm only if you intend to use this model."
        );
        ("Expensive Model Warning", text)
    })
}

/// `data_training_warning`
fn training_warning(model: &str) -> Option<Warning> {
    let name = strip(model).to_lowercase();
    let is_contributor =
        name.ends_with("-contributor") || name.split('-').any(|part| part == "contributor");
    is_contributor.then(|| ("Data-Training Tier Warning", TRAINS_ON_DATA.to_owned()))
}

/// `_context_cache_guard`: a server keeps what it read for one model, so another one reads the whole chat again.
fn size_warning(model: &str, now: &str, tokens: u64, settings: &Value) -> Option<Warning> {
    // `int()` of Python takes all of these.
    let set = match &settings["model"]["switch_context_confirm_tokens"] {
        Value::Bool(is_set) => Some(i128::from(*is_set)),
        Value::String(text) => python_int(text),
        number => whole_number(number).map(i128::from),
    };
    let most = set.map_or(100_000, |most| {
        u64::try_from(most.max(0)).unwrap_or(u64::MAX)
    });
    let is_large = tokens > 0 && most > 0 && tokens >= most;
    (is_large && model != now).then(|| {
        let text = format!(
            "!!! LARGE CONTEXT MODEL SWITCH !!!\n\nThis session holds ~{} tokens of context.\nSwitching to {model} \
             makes the next reply re-read all of it uncached (providers key prompt caches per model) — a one-time \
             full-price input cost.\n\nThreshold: model.switch_context_confirm_tokens (currently {}; 0 disables this \
             check).\nConfirm only if you intend to switch now.",
            format_commas(tokens),
            format_commas(most)
        );
        ("Large Context Switch Warning", text)
    })
}

/// `normalize_route_base_url`: two addresses with the same text here are the same server.
fn server_name(address: &str) -> String {
    let Ok(mut url) = Url::parse(address) else {
        return address.to_owned();
    };
    if address.chars().any(|letter| letter <= ' ') {
        return address.to_owned();
    }
    url.set_fragment(None);
    let text = url.to_string();
    let has_query = url.query().is_some();
    match text.strip_suffix('/').filter(|_| !has_query) {
        Some(text) => text.to_owned(),
        None => text,
    }
}

/// `model_selection_config_updates`: the model with its server, and without what belongs to the old one.
fn changes_for<'c>(file: &Yaml, choice: &'c Choice) -> Vec<Change<'c>> {
    let route = &choice.route;
    let old = |key: &str| {
        let value = file.get("model")?.get(key)?;
        (*value != Yaml::Null).then(|| value.to_text())
    };
    let has = |key: &str| {
        file.get("model")
            .is_some_and(|model| model.get(key).is_some())
    };
    let text = |key: &str| strip(&old(key).unwrap_or_default()).to_owned();
    let mut changes: Vec<Change<'_>> = vec![
        (vec!["model", "default"], Leaf::Text(&route.model)),
        (vec!["model", "provider"], Leaf::Text(&choice.provider)),
        (vec!["model", "base_url"], Leaf::Text(&route.base_url)),
        (vec!["model", "api_mode"], Leaf::Text("chat_completions")),
    ];
    let is_other_provider = text("provider").to_lowercase() != choice.provider;
    let is_other_server =
        server_name(&old("base_url").unwrap_or_default()) != server_name(&route.base_url);
    let is_other_route = is_other_provider || is_other_server;
    let model = Some(text("default")).filter(|name| !name.is_empty());
    let model = model.unwrap_or_else(|| text("model"));
    let size_is_of_another = !model.is_empty() && model != route.model
        || if text("base_url").is_empty() {
            !text("provider").is_empty() && is_other_provider
        } else {
            is_other_server
        };
    let stale = [
        ("context_length", size_is_of_another),
        ("api_key", is_other_route || choice.provider != CUSTOM),
        ("api", is_other_route || choice.provider != CUSTOM),
        ("key_env", is_other_route),
        ("api_key_env", is_other_route),
    ];
    let stale = stale
        .into_iter()
        .filter(|(key, is_stale)| *is_stale && has(key));
    changes.extend(stale.map(|(key, _)| (vec!["model", key], Leaf::Absent)));
    changes
}

impl Order<'_> {
    pub(super) async fn model(&self, words: &str) -> Result<Reply, CommandError> {
        let request = match Request::parse(words) {
            Ok(request) => request,
            Err(problem) => return Ok(format!("❌ {problem}").into()),
        };
        // Two commands at once must not mix what they save.
        let _switching = self.bot.desk.switching.lock().await;
        if request.is_refresh {
            self.gateway.catalog.forget().await;
        }
        let entry = chats::entry(self.gateway, self.place).await?;
        let entry = entry.unwrap_or_default();
        if request.is_reset() {
            return Ok(self.reset_model(&entry).await?.into());
        }
        let now = self.current_route(&entry).await;
        let provider = self.current_provider(&entry).await;
        if request.model.is_empty() && request.provider.is_none() {
            return Ok(self.models(request, &entry, now, provider).await);
        }
        let pick = Pick {
            key: self.current_key(&entry),
            before: now.map_or_default(|route| route.model),
            request,
        };
        let (name, named) = (&pick.request.model, pick.request.provider.as_deref());
        let choice = match self.choose(&pick, name, named, &provider, &entry).await {
            Ok(choice) => choice,
            Err(problem) => return Ok(format!("Error: {problem}").into()),
        };
        let model = &choice.route.model;
        let size = self.size_warning(model, &entry);
        if let Some((title, text)) =
            warning_of([price_warning(model), training_warning(model), size])
        {
            return Ok(Reply::Question(Question {
                text: format!(
                    "⚠️ **{title}**\n\n{text}\n\n_Text fallback: reply `/approve` to switch or `/cancel` to keep \
                     the current model._"
                ),
                title,
                choice: Box::new(choice),
            }));
        }
        Ok(self.switch(&choice).await?.into())
    }

    /// A tap on the card.
    pub(super) async fn pick_model(
        &self,
        pick: &Pick,
        value: &str,
        provider: Option<&str>,
    ) -> Result<String, CommandError> {
        let _switching = self.bot.desk.switching.lock().await;
        let entry = chats::entry(self.gateway, self.place).await?;
        let entry = entry.unwrap_or_default();
        let provider = provider.unwrap_or(CUSTOM);
        let choice = self
            .choose(pick, value, Some(provider), provider, &entry)
            .await;
        match choice {
            Ok(choice) => {
                self.switch(&Choice {
                    is_tap: true,
                    ..choice
                })
                .await
            }
            Err(problem) => Ok(format!("Error: {problem}")),
        }
    }

    /// The yes to the question before a model.
    pub(super) async fn switch_after_question(&self, choice: &Choice) -> String {
        let _switching = self.bot.desk.switching.lock().await;
        let done = self.switch(choice).await;
        done.unwrap_or_else(|problem| format!("Error: {problem}"))
    }

    /// The provider of the next turn, as the person or the settings name it.
    async fn current_provider(&self, entry: &Value) -> String {
        let once = self.talk.once.lock();
        let once = once.unwrap_or_else(PoisonError::into_inner).clone();
        if let Some(once) = once {
            return once.provider;
        }
        let own = chats::own_model(entry).and(entry.pointer("/model_override/provider"));
        if let Some(own) = own.and_then(Value::as_str) {
            return own.to_owned();
        }
        let room = self.room();
        if let Some(provider) = room.provider.filter(|_| room.model.is_some()) {
            return strip(&provider).to_lowercase();
        }
        let settings = self.gateway.read_settings().await.ok();
        let provider = settings.and_then(|settings| settings.provider());
        // ferrmes has no other server for a model without a provider.
        provider.unwrap_or_else(|| CUSTOM.to_owned())
    }

    /// `/model` without a name: the card with the models of the server.
    async fn models(
        &self,
        request: Request,
        entry: &Value,
        now: Result<Route, String>,
        provider: String,
    ) -> Reply {
        let before = now.as_ref().map_or_default(|route| route.model.clone());
        let head = format!(
            "Current: `{}` on {}\n\n",
            or_unknown(&before),
            label(&provider)
        );
        // The settings can name a server and no model yet.
        let server = match now {
            Ok(route) => Ok(route),
            Err(_) => chats::route_for(self.gateway, Some("unknown"), None).await,
        };
        let Some(server) = server.ok().filter(|_| provider == CUSTOM) else {
            return format!("{head}{USAGE}").into();
        };
        // Hermes uses this key only for the list, and never for a turn.
        let key = self.now.variable("CUSTOM_API_KEY").map(strip);
        let key = key.filter(|key| !is_placeholder(key));
        let server = Server::of(&server, &self.now.choices.settings).or_key(key);
        let listed = self.gateway.catalog.for_card(&server).await;
        let models = match listed {
            Some(Listed { mut models, .. }) if !models.is_empty() => {
                if !before.is_empty() && !models.contains(&before) {
                    models.insert(0, before.clone());
                }
                models
            }
            Some(listed) if listed.is_native => Vec::new(),
            _ => Some(before.clone())
                .filter(|model| !model.is_empty())
                .into_iter()
                .collect(),
        };
        let text = text_list(&models);
        let shows = Shows::Models {
            providers: vec![json!({
                "slug": CUSTOM, "name": label(CUSTOM), "is_current": true, "total_models": models.len(),
                "models": models,
            })],
            model: before.clone(),
            provider,
        };
        let pick = Pick {
            request,
            before,
            key: self.current_key(entry),
        };
        let text = format!("{head}{text}{USAGE}");
        Reply::Card(Box::new(self.card(shows, Does::Switch(pick), text)))
    }

    /// The key of the model that the next turn uses. The one of the settings counts only after a choice.
    fn current_key(&self, entry: &Value) -> ChosenKey {
        let once = self.talk.once.lock();
        let once = once.unwrap_or_else(PoisonError::into_inner);
        let once = once.as_ref().map(|once| once.key);
        let own = chats::own_model(entry).map(|_| self.talk.key());
        once.or(own).unwrap_or(ChosenKey::Missing)
    }

    fn has_once(&self) -> bool {
        let once = self.talk.once.lock();
        once.unwrap_or_else(PoisonError::into_inner).is_some()
    }

    /// Finds the model and asks its server about it (`switch_model`). `named` is the provider that the person named.
    async fn choose(
        &self,
        pick: &Pick,
        name: &str,
        named: Option<&str>,
        current: &str,
        entry: &Value,
    ) -> Result<Choice, String> {
        let named = named.map(|name| strip(name).to_lowercase());
        // It is a setting, and not the name of a server.
        if named.as_deref() == Some("auto") {
            return Err(RouteError::Provider("auto".to_owned()).to_string());
        }
        let name = strip(name);
        // Without a name, the provider of the conversation stays.
        let has_own = chats::own_model(entry).is_some() || self.has_once();
        let of_room = || self.room().provider.filter(|_| !has_own);
        let provider = named.clone().or_else(of_room);
        let wanted = if name.is_empty() { "unknown" } else { name };
        let mut route = chats::route_for(self.gateway, Some(wanted), provider.as_deref()).await?;
        let settings = &self.now.choices.settings;
        let server = Server::of(&route, settings);
        let catalog = &self.gateway.catalog;
        if name.is_empty() {
            let Some(only) = catalog.only_model(&server).await else {
                return Err(format!(
                    "No model detected on Custom endpoint ({}). Specify the model explicitly: /model <model-name> \
                     --provider custom",
                    route.base_url
                ));
            };
            route = chats::route_for(self.gateway, Some(&only), provider.as_deref()).await?;
        }
        let model = &route.model;
        if catalog.draws(model) {
            return Err(format!(
                "`{model}` is a generation model and cannot be used for chat. Pick a chat model, or use image \
                 generation for image models."
            ));
        }
        let mut key = pick.key;
        // Hermes keeps the key of the conversation when the person names the provider, and for an Ollama.
        if named.is_none() {
            if !catalog.is_ollama(&server.clone().without_key()).await {
                key = ChosenKey::Settings;
            } else if key == ChosenKey::Missing {
                key = ChosenKey::NotNeeded;
            }
        }
        let server = match key {
            ChosenKey::Settings => server.with_key(route.key.secret()),
            ChosenKey::Missing => server.without_key(),
            ChosenKey::NotNeeded => server.with_key(NO_KEY),
        };
        let mut warnings: Vec<_> = catalog.check(&server, model).await?.into_iter().collect();
        if OLD_HERMES.is_match(model) {
            warnings.push(NOT_FOR_AGENTS.to_owned());
        }
        Ok(Choice {
            request: pick.request.clone(),
            provider: named.unwrap_or_else(|| current.to_owned()),
            before: pick.before.clone(),
            route,
            warnings,
            key,
            is_tap: false,
        })
    }

    /// The size of the chat counts only while this gateway has it open.
    fn size_warning(&self, model: &str, entry: &Value) -> Option<Warning> {
        let id = entry["session_id"].as_str()?;
        let session = self.gateway.any_session(&id.to_owned().into())?;
        let now = session.model().unwrap_or_default();
        size_warning(
            model,
            now,
            session.size_of_last_request(),
            &self.now.choices.settings,
        )
    }

    /// Gives the model to the conversation (`_commit_model_switch_locked`). The caller holds `switching`.
    async fn switch(&self, choice: &Choice) -> Result<String, CommandError> {
        let Choice {
            request,
            route,
            provider,
            before,
            ..
        } = choice;
        let is_for_all = request.is_for_all(&self.now.choices.settings);
        let mut failure = None;
        let server = (provider.clone(), Some(route.base_url.clone()));
        self.note_model(&route.model, Some(server)).await?;
        if !choice.is_tap {
            // The person set the new chat up, so the next turn does not say that it is new, and it keeps the choice.
            // After a tap, that turn takes the choice away, as in Hermes (`_record_model_switch`).
            let change = |entry: &mut Map<String, Value>| {
                entry.insert("was_auto_reset".to_owned(), false.into());
            };
            chats::change_entry(self.gateway, self.place, change).await?;
        }
        if is_for_all && let Err(problem) = self.save_model(choice).await {
            warn!(target: LOG, "Failed to persist model switch: {problem}");
            failure = Some(problem);
        }
        let is_saved = is_for_all && failure.is_none();
        self.keep_choice(choice, is_saved).await?;
        let only_once = if request.is_once {
            "This override applies to the next turn only. "
        } else {
            ""
        };
        self.tell_the_model(format!(
            "[Note: model was just switched from {before} to {} via {}. {only_once}Adjust your self-identification accordingly.]",
            route.model, label(provider)
        ));
        let mark = match choice.window.source {
            _ if choice.is_pinned => " (pinned)",
            WindowSource::Fallback => " (fallback)",
            _ => "",
        };
        let tokens = format_commas(choice.window.tokens);
        let mut lines = vec![
            format!("Model switched to `{}`", route.model),
            format!("Provider: {}", label(provider)),
        ];
        let (tokens, source) = match route.context_length {
            Some(tokens) => (tokens, "pinned"),
            None => (UNKNOWN_WINDOW, "fallback"),
        };
        lines.push(format!(
            "Context: {} tokens ({source})",
            format_commas(tokens)
        ));
        if !choice.warnings.is_empty() {
            lines.push(format!("Warning: {}", choice.warnings.join(" | ")));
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
        if let Some(effort) = request.effort.as_deref().filter(|_| !request.is_once) {
            lines.push(self.think(effort, is_saved).await);
        }
        Ok(lines.join("\n"))
    }

    /// The model of the next turns.
    async fn keep_choice(&self, choice: &Choice, is_saved: bool) -> Result<(), CommandError> {
        let Choice {
            request,
            route,
            provider,
            ..
        } = choice;
        let one = Once {
            model: route.model.clone(),
            provider: provider.clone(),
            key: choice.key,
        };
        // After a model for one turn, the older one comes back, also when a tap changed the one of this turn.
        let is_for_one = request.is_once || choice.is_tap && !is_saved && self.has_once();
        *self
            .talk
            .once
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = is_for_one.then_some(one);
        let entry = chats::entry(self.gateway, self.place).await?;
        self.end_agent(entry.as_ref());
        let has_own = entry.as_ref().and_then(chats::own_model).is_some();
        if request.is_once || is_for_one && has_own {
            return Ok(());
        }
        // A chat with settings of its own does not follow the model of all.
        let is_kept = !is_saved || self.room().is_known;
        self.talk.keep_key(if is_kept {
            choice.key
        } else {
            ChosenKey::Settings
        });
        self.keep_model(is_kept.then(
            || json!({"model": route.model, "provider": provider, "base_url": route.base_url}),
        ))
        .await
    }

    /// `_evict_cached_agent`: the next turn opens the chat again.
    fn end_agent(&self, entry: Option<&Value>) {
        let id = entry.and_then(|entry| entry["session_id"].as_str());
        let Some(id) = id.map(|id| id.to_owned().into()) else {
            return;
        };
        let Some(session) = self.gateway.any_session(&id) else {
            return;
        };
        if session.has_work(|_| false) {
            session.leave_server();
        } else {
            self.gateway.remove_session(&id);
        }
    }

    async fn save_model(&self, choice: &Choice) -> Result<(), String> {
        let home = self.gateway.home.path().to_owned();
        let choice = choice.clone();
        let saved = spawn_blocking(move || save_by(&home, |file| changes_for(file, &choice)));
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
        let (model, provider) = config.map_or_default(|config| config.usual_model());
        let provider = provider.filter(|name| name.to_lowercase() != "auto");
        (model, provider)
    }

    async fn reset_model(&self, entry: &Value) -> Result<String, CommandError> {
        let once = self.talk.once.lock();
        let once = once.unwrap_or_else(PoisonError::into_inner).take();
        let old = once.map(|once| once.model);
        let old = old.or_else(|| chats::own_model(entry).map(str::to_owned));
        let (model, provider) = self.usual_model().await;
        let usual = model.as_deref().unwrap_or("unknown");
        let Some(old) = old.and_then(|old| old.model) else {
            return Ok(format!(
                "No session model override is active — already using `{usual}` (the channel/global default)."
            ));
        };
        self.keep_model(None).await?;
        self.talk.keep_key(ChosenKey::Settings);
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

    /// `_context_cache_guard` of Hermes. `test-kit/telegram_commands_oracle.py` recorded the answers.
    #[test]
    fn a_large_chat_gets_the_question_of_hermes() {
        let file = include_str!("../../../tests/gateway/hermes/telegram_commands.json");
        let file: Value = serde_json::from_str(file).unwrap();
        let cases = file["sizes"].as_array().unwrap();
        assert_eq!(cases.len(), 14);
        for case in cases {
            let text = |name: &str| case[name].as_str().unwrap();
            let settings = ferrmes_yaml::safe_load(text("config")).unwrap().to_json();
            let tokens = case["tokens"].as_u64().unwrap();
            let question = size_warning("big", text("now"), tokens, &settings);
            assert_eq!(json!(question), case["expected"], "{case}");
        }
    }
}
