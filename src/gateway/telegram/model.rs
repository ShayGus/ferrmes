//! `/model`: another model for the next turn, for this conversation or for all.
//!
//! The rules and the texts are from `hermes_cli/model_switch_args.py` and `gateway/slash_commands_model.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    borrow::Cow,
    sync::{Arc, LazyLock, PoisonError},
    time::Duration,
};

use ferrmes_prompt::{WindowSource, format_commas, settings_file::Leaf};
use ferrmes_storage::ChosenServer;
use ferrmes_tools::{is_truthy_value, json_fmt::python_int};
use ferrmes_yaml::Yaml;
use regex::Regex;
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tracing::{debug, warn};

use super::{
    cards::{Does, Shows},
    chats,
    commands::{CommandError, Order, Reply, saved_id},
    config::is_placeholder,
    own_model::{CUSTOM, Own, recall},
    saving::{Change, save_by},
    strip,
};
use crate::gateway::{
    agent::context::UNKNOWN_WINDOW,
    catalog::{Listed, Server},
    config::{ApiKey, Config, ModelServer, RouteError, server_name},
    dialect::Thinking,
    session::Session,
    stopping::whole_number,
};

const LOG: &str = "gateway.run";
const NOT_FOR_AGENTS: &str = "Nous Research Hermes 3 & 4 models are NOT agentic and are not designed for use with ferrmes. They lack the tool-calling capabilities required for agent workflows. Consider using an agentic model instead (Claude, GPT, Gemini, DeepSeek, etc.).";
const TRAINS_ON_DATA: &str = "!!! CONTRIBUTOR TIER — TRAINS ON YOUR DATA !!!\n\nThis is Meta's contributor tier. Selecting it permits Meta to use your\nprompts and completions to train future Meta models.\n\nSee current pricing and rate limits for the Meta Model API here:\n  https://dev.meta.ai/docs/pricing-rate-limits/\n\nIt lowers the barrier to entry for prototyping, testing integrations, and\nscaling experiments where training on your data is acceptable. Do NOT use it\nfor confidential, proprietary, personal, or otherwise sensitive data. For the\nsame model with no training on your data, select the standard variant\n(without the -contributor suffix).\n\nConfirm only if training on your prompts and completions is acceptable.";

const USAGE: &str = "`/model <name>` — switch model\n`/model <name> --provider <slug>` — switch provider\n`/model <name> --global` — persist\n`/model reset` — clear this session's override";

/// `_NOUS_HERMES_NON_AGENTIC_RE`
static OLD_HERMES: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "the pattern is part of the program")]
    Regex::new(r"(?i)(?:^|[/:])hermes[-_ ]?[34](?:[-_.:]|$)").expect("the pattern is right")
});
/// Phones write two hyphens as one long line.
static LONG_HYPHEN: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "the pattern is part of the program")]
    Regex::new("[\u{2012}-\u{2015}](provider|reasoning|global|session|refresh|once)")
        .expect("the pattern is right")
});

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
        let words = LONG_HYPHEN.replace_all(words, "--$1");
        let mut rest = words.split_whitespace();
        while let Some(word) = rest.next() {
            match word {
                "--global" => request.is_global = true,
                "--session" => request.is_session = true,
                "--once" => request.is_once = true,
                "--refresh" => request.is_refresh = true,
                flag @ ("--provider" | "--reasoning") => match rest.next() {
                    None => model.push(flag),
                    Some(value) if flag == "--provider" => {
                        request.provider = Some(value.to_owned());
                    }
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
        let is_effort = |effort: &str| {
            effort == "persistent"
                || Thinking::from_setting(&Yaml::Text(effort.to_owned())).is_some()
        };
        let effort = request.effort.as_deref();
        if request.is_once && request.is_global {
            Err("/model --once cannot be combined with --global")
        } else if request.is_once && !has_target {
            Err("/model --once requires a model or provider.")
        } else if effort.is_some_and(|effort| !is_effort(effort)) {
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
        let has = |name: &str| is_truthy_value(&model[name]);
        self.is_global
            || if model.is_object() {
                !has("default") && !has("provider") || has("persist_switch_by_default")
            } else {
                !is_truthy_value(model)
            }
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

/// What the command found when it came. A tap on its card can come much later.
pub(super) struct Pick {
    request: Request,
    is_for_all: bool,
    /// The choice of the person before the command.
    own: Option<Own>,
    /// What the next turn would use.
    current: Own,
}

/// A model for the conversation, after all checks.
#[derive(Clone)]
pub(super) struct Choice {
    request: Request,
    is_for_all: bool,
    is_tap: bool,
    own: Own,
    /// The model before.
    before: String,
    /// What comes back after a model for one turn.
    restore: Option<Own>,
    context_length: Option<u64>,
    warnings: Vec<String>,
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

/// The provider when the settings can name none: ferrmes has no other server for such a model.
fn or_custom(provider: &str) -> &str {
    if provider.is_empty() {
        CUSTOM
    } else {
        provider
    }
}

/// `format_model_for_display`: the ids of Palantir begin with a text that says nothing.
fn short(model: &str) -> &str {
    let rest = model.strip_prefix("ri.language-model-service..language-model.");
    rest.filter(|rest| !rest.is_empty()).unwrap_or(model)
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

/// `_agent_cache_idle_ttl`: how long Hermes keeps a chat open without work. Later, its size counts no more.
fn longest_idle(settings: &Value) -> Duration {
    const DEFAULT: Duration = Duration::from_hours(1);
    let seconds = match &settings["agent"]["agent_cache"]["idle_ttl_secs"] {
        Value::Number(seconds) => seconds.as_f64(),
        Value::String(text) => Yaml::Text(text.clone()).to_float(),
        _ => None,
    };
    let seconds = seconds.filter(|seconds| *seconds > 0.0);
    seconds.map_or(DEFAULT, |seconds| {
        Duration::try_from_secs_f64(seconds).unwrap_or(Duration::MAX)
    })
}

/// `model_selection_config_updates`: the model with its server, and without what belongs to the old one.
fn changes_for<'c>(file: &Yaml, choice: &'c Choice) -> Vec<Change<'c>> {
    let Own {
        model: name,
        provider,
        base_url,
        ..
    } = &choice.own;
    let base_url = base_url.as_deref().unwrap_or_default();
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
        (vec!["model", "default"], Leaf::Text(name)),
        (vec!["model", "provider"], Leaf::Text(provider)),
        (vec!["model", "base_url"], Leaf::Text(base_url)),
        (vec!["model", "api_mode"], Leaf::Text("chat_completions")),
    ];
    let is_other_provider = text("provider").to_lowercase() != *provider;
    let is_other_server =
        server_name(&old("base_url").unwrap_or_default()) != server_name(base_url);
    let is_other_route = is_other_provider || is_other_server;
    let model = Some(text("default")).filter(|name| !name.is_empty());
    let model = model.unwrap_or_else(|| text("model"));
    let size_is_of_another = !model.is_empty() && model != *name
        || if text("base_url").is_empty() {
            !text("provider").is_empty() && is_other_provider
        } else {
            is_other_server
        };
    let stale = [
        ("context_length", size_is_of_another),
        ("api_key", is_other_route || provider != CUSTOM),
        ("api", is_other_route || provider != CUSTOM),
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
        if request.is_reset() {
            return Ok(self.reset_model().await?.into());
        }
        let config = self.gateway.read_settings().await.ok();
        let own = self.talk.choices().now().cloned();
        let pick = Pick {
            is_for_all: request.is_for_all(&self.now.choices.settings),
            current: own
                .clone()
                .unwrap_or_else(|| self.usual_choice(config.as_ref())),
            own,
            request,
        };
        let Request {
            model, provider, ..
        } = &pick.request;
        if model.is_empty() && provider.is_none() {
            return Ok(self.models(pick, config.as_ref()).await);
        }
        let choice = match self.choose(&pick, model, provider.as_deref()).await {
            Ok(choice) => choice,
            Err(problem) => return Ok(format!("Error: {problem}").into()),
        };
        let model = &choice.own.model;
        let size = self.size_warning(model).await;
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
        Ok(self.switch(&choice).await.into())
    }

    /// A tap on the card.
    pub(super) async fn pick_model(
        &self,
        pick: &Pick,
        value: &str,
        provider: Option<&str>,
    ) -> String {
        let _switching = self.bot.desk.switching.lock().await;
        let provider = Some(provider.unwrap_or(CUSTOM));
        match self.choose(pick, value, provider).await {
            Ok(mut choice) => {
                choice.is_tap = true;
                self.switch(&choice).await
            }
            Err(problem) => format!("Error: {problem}"),
        }
    }

    /// The yes to the question before a model.
    pub(super) async fn switch_after_question(&self, choice: &Choice) -> String {
        let _switching = self.bot.desk.switching.lock().await;
        self.switch(choice).await
    }

    /// The model of the conversation while the person chose none.
    fn usual_choice(&self, config: Option<&Config>) -> Own {
        let (model, base_url) = config.map_or_default(Config::usual);
        let mut usual = Own {
            model: model.unwrap_or_default().to_owned(),
            provider: config.and_then(Config::provider).unwrap_or_default(),
            base_url: base_url.map(str::to_owned),
            key: None,
        };
        let room = self.room();
        if let Some(model) = room.model {
            usual.model = model;
            if let Some(provider) = room.provider {
                usual.provider = strip(&provider).to_lowercase();
                let server = config.and_then(|config| config.server().ok());
                usual.key = server.map(|server| server.key);
            }
        }
        usual
    }

    /// `/model` without a name: the card with the models of the server.
    async fn models(&self, pick: Pick, config: Option<&Config>) -> Reply {
        let before = pick.current.model.clone();
        let provider = or_custom(&pick.current.provider).to_owned();
        let head = format!(
            "Current: `{}` on {}\n\n",
            or_unknown(&before),
            label(&provider)
        );
        let address = pick.current.base_url.as_deref();
        let (Some(config), Some(address), CUSTOM) = (config, address, &*provider) else {
            return format!("{head}{USAGE}").into();
        };
        // Hermes uses this key only for the list, and never for a turn.
        let other = self.now.variable("CUSTOM_API_KEY").map(strip);
        let other = other.filter(|key| !is_placeholder(key));
        let key = config.key_of_list(address, other);
        let server = Server::at(address, key.as_ref(), &self.now.choices.settings);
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
            model: before,
            provider,
        };
        let text = format!("{head}{text}{USAGE}");
        Reply::Card(Box::new(self.card(
            shows,
            Does::Switch(Box::new(pick)),
            text,
        )))
    }

    /// Finds the model and asks its server about it (`switch_model`). `named` is the provider that the person named.
    async fn choose(&self, pick: &Pick, name: &str, named: Option<&str>) -> Result<Choice, String> {
        let named = named.map(|name| strip(name).to_lowercase());
        let provider = named.as_deref();
        let provider = provider.unwrap_or_else(|| or_custom(&pick.current.provider));
        // `auto` is a setting, and not the name of a server.
        if provider != CUSTOM && (named.is_some() || provider != "auto") {
            return Err(RouteError::Provider(provider.to_owned()).to_string());
        }
        let config = self.gateway.read_settings().await;
        let config = config.map_err(|error| error.to_string())?;
        let (base_url, key) = self.server_for(&config, pick, named.is_some()).await?;
        let settings = &self.now.choices.settings;
        let server = Server::at(&base_url, key.as_ref(), settings);
        let catalog = &self.gateway.catalog;
        let mut name = Cow::Borrowed(strip(name));
        if name.is_empty() {
            let only = catalog.only_model(&server).await;
            name = Cow::Owned(only.ok_or_else(|| {
                format!(
                    "No model detected on Custom endpoint ({base_url}). Specify the model explicitly: /model \
                     <model-name> --provider custom"
                )
            })?);
        }
        if catalog.draws(&name) {
            return Err(format!(
                "`{name}` is a generation model and cannot be used for chat. Pick a chat model, or use image \
                 generation for image models."
            ));
        }
        let route = config.route_to(&name, &base_url, key.clone());
        let route = route.map_err(|error| error.to_string())?;
        let mut warnings: Vec<_> = catalog.check(&server, &name).await?.into_iter().collect();
        if OLD_HERMES.is_match(&name) {
            warnings.push(NOT_FOR_AGENTS.to_owned());
        }
        Ok(Choice {
            request: pick.request.clone(),
            is_for_all: pick.is_for_all,
            is_tap: false,
            own: Own {
                model: name.into_owned(),
                provider: provider.to_owned(),
                base_url: Some(base_url),
                key,
            },
            before: pick.current.model.clone(),
            restore: pick.own.clone(),
            context_length: route.context_length,
            warnings,
        })
    }

    /// The server of a new choice, and its key (`_route_explicit_provider` and `_resolve_switch_credentials`). A
    /// person who names the provider stays on the server of the conversation, and so does one on an Ollama. Any other
    /// name goes to the server of the settings.
    async fn server_for(
        &self,
        config: &Config,
        pick: &Pick,
        is_named: bool,
    ) -> Result<(String, Option<ApiKey>), String> {
        let is_custom = or_custom(&pick.current.provider) == CUSTOM;
        let current = pick.current.base_url.clone();
        let current = current.map(|address| (address, pick.current.key.clone()));
        let usual = match config.server() {
            Ok(server) => Some(server),
            // The conversation can be on a server that the settings do not name any more.
            Err(RouteError::Provider(_)) if pick.own.is_some() => None,
            Err(problem) => return Err(problem.to_string()),
        };
        let usual = if is_named {
            usual.filter(|server| server.is_for_custom && !is_custom)
        } else {
            if is_custom && let Some((address, key)) = &current {
                let server = Server::at(address, None, &self.now.choices.settings);
                if self.gateway.catalog.is_ollama(&server).await {
                    let key = key.clone().unwrap_or_else(ApiKey::none);
                    return Ok((address.clone(), Some(key)));
                }
            }
            usual.filter(|server| server.is_for_custom || pick.own.is_none())
        };
        let usual = usual.map(|ModelServer { base_url, key, .. }| (base_url, Some(key)));
        let found = usual.or(current);
        found.ok_or_else(|| RouteError::Provider(CUSTOM.to_owned()).to_string())
    }

    /// The chat, while this gateway has it open (`_cached_agent_for`).
    async fn open_session(&self) -> Option<Arc<Session>> {
        let entry = chats::entry(self.gateway, self.place).await.ok()??;
        let id = entry["session_id"].as_str()?.to_owned();
        self.gateway.any_session(&id.into())
    }

    /// The size of the chat counts only while this gateway has it open.
    async fn size_warning(&self, model: &str) -> Option<Warning> {
        let session = self.open_session().await?;
        let settings = &self.now.choices.settings;
        let now = session.model().unwrap_or_default();
        let tokens = session.size_of_last_request(longest_idle(settings));
        size_warning(model, now, tokens, settings)
    }

    /// Gives the model to the conversation (`_commit_model_switch_locked`). The caller holds `switching`.
    async fn switch(&self, choice: &Choice) -> String {
        let Choice { request, own, .. } = choice;
        let (model, provider) = (short(&own.model), label(&own.provider));
        let server = (own.provider.clone(), own.base_url.clone());
        if let Err(problem) = self
            .note_model(&own.model, Some(server), !choice.is_tap)
            .await
        {
            debug!(target: LOG, "Failed to persist model switch to DB: {problem}");
        }
        let only_once = if request.is_once {
            "This override applies to the next turn only. "
        } else {
            ""
        };
        self.tell_the_model(format!(
            "[Note: model was just switched from {} to {model} via {provider}. {only_once}Adjust your \
             self-identification accordingly.]",
            short(&choice.before)
        ));
        let failure = self.keep_choice(choice).await;
        let is_saved = choice.is_for_all && failure.is_none();
        let mut lines = vec![
            format!("Model switched to `{model}`"),
            format!("Provider: {provider}"),
        ];
        let (tokens, source) = match choice.context_length {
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
        lines.extend(failure.map(|problem| format!("Warning: {problem}")));
        lines.push(
            if is_saved {
                "Saved to config.yaml (`--global`)"
            } else if request.is_once {
                "    (next turn only — restores after one response)"
            } else {
                "_(session only — add `--global` to persist)_"
            }
            .to_owned(),
        );
        if let Some(effort) = request.effort.as_deref().filter(|_| !request.is_once) {
            lines.push(self.think(effort, is_saved).await);
        }
        lines.join("\n")
    }

    /// The model of the next turns (`_record_model_switch`). Returns why a model for all is not as the person asked.
    async fn keep_choice(&self, choice: &Choice) -> Option<String> {
        let Choice { request, own, .. } = choice;
        {
            let mut choices = self.talk.choices();
            choices.put(own.clone());
            if request.is_once {
                choices.comes_back(choice.restore.clone());
            } else if !choice.is_tap {
                choices.stays();
            }
        }
        let mut failure = None;
        if choice.is_for_all
            && let Err(problem) = self.save_model(choice).await
        {
            warn!(target: LOG, "Failed to persist model switch: {problem}");
            failure = Some(format!("config.yaml not updated ({problem})"));
        }
        // A chat with settings of its own does not follow the model of all.
        if choice.is_for_all && failure.is_none() && !self.room().is_known {
            match self.keep_model(None).await {
                Ok(()) => self.talk.choices().drop_now(),
                Err(problem) => {
                    warn!(target: LOG, "Failed to clear persisted session model override: {problem}");
                    failure = Some(format!(
                        "saved to config.yaml, but the stale session override was not cleared ({problem})"
                    ));
                }
            }
        } else if !request.is_once {
            let saved = json!({
                "model": own.model, "provider": own.provider, "base_url": own.base_url,
            });
            if let Err(problem) = self.keep_model(Some(saved)).await {
                debug!(target: LOG, "Failed to persist session model override: {problem}");
            }
        }
        self.leave_model(&own.model).await;
        failure
    }

    /// `_evict_cached_agent`: the next turn opens the chat again.
    pub(super) async fn end_agent(&self) {
        if let Some(session) = self.open_session().await
            && !session.has_work(|_| false)
        {
            self.gateway.remove_session(session.id());
        }
    }

    /// The same after a choice of `model`, which the title of the turn that runs does not get.
    async fn leave_model(&self, model: &str) {
        if let Some(session) = self.open_session().await {
            session.leave_server(model);
        }
        self.end_agent().await;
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
        is_set_up: bool,
    ) -> Result<(), CommandError> {
        let entry = chats::enter(self.gateway, self.place, &self.event.source).await?;
        if is_set_up && entry["was_auto_reset"] == true {
            // The person set the new chat up, so the next turn does not say that it is new, and it keeps the choice.
            // After a tap, that turn takes the choice away, as in Hermes.
            let change = |entry: &mut Map<String, Value>| {
                entry.insert("was_auto_reset".to_owned(), false.into());
            };
            chats::change_entry(self.gateway, self.place, change).await?;
        }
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
        Ok(noted.await?)
    }

    /// Saves the model of this conversation, or takes it away. A conversation without a chat has no place for it.
    async fn keep_model(&self, model: Option<Value>) -> Result<(), CommandError> {
        let change = move |entry: &mut Map<String, Value>| {
            entry.insert("model_override".to_owned(), model.unwrap_or_default());
        };
        chats::change_entry(self.gateway, self.place, change).await?;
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
    async fn usual_model(&self) -> (String, Option<String>) {
        let room = self.room();
        if let Some(model) = room.model {
            return (model, room.provider);
        }
        let config = self.gateway.read_settings().await.ok();
        let usual = config.as_ref().and_then(|config| config.usual().0);
        let provider = self.now.choices.settings["model"]["provider"].as_str();
        let provider = provider.filter(|name| !name.is_empty() && name.to_lowercase() != "auto");
        (
            usual.unwrap_or_default().to_owned(),
            provider.map(str::to_owned),
        )
    }

    async fn reset_model(&self) -> Result<String, CommandError> {
        let (usual, provider) = self.usual_model().await;
        let entry = chats::entry(self.gateway, self.place).await?;
        let _ = recall(
            self.gateway,
            self.talk,
            self.place,
            &entry.unwrap_or_default(),
        )
        .await;
        let old = self.talk.choices().take();
        if let Err(problem) = self.keep_model(None).await {
            warn!(target: LOG, "Failed to clear persisted session model override: {problem}");
        }
        let Some(old) = old else {
            return Ok(format!(
                "No session model override is active — already using `{}` (the channel/global default).",
                or_unknown(&usual)
            ));
        };
        let server = provider.map(|provider| (provider, None));
        if let Err(problem) = self.note_model(&usual, server, false).await {
            debug!(target: LOG, "Failed to persist model reset to DB: {problem}");
        }
        self.tell_the_model(format!(
            "[Note: the session model override was cleared; model changed from {} back to the default {}. Adjust \
             your self-identification accordingly.]",
            short(&old.model),
            short(&usual)
        ));
        self.leave_model(&usual).await;
        Ok(format!(
            "Session model override cleared — now using `{}` (the channel/global default). Conversation history kept.",
            short(or_unknown(&usual))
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
