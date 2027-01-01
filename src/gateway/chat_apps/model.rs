//! `/model`: another model for the next turn, for this conversation or for all.
//!
//! The rules and the texts are from `hermes_cli/model_switch.py` and `gateway/slash_commands_model.py` of Hermes
//! Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    sync::{Arc, LazyLock, PoisonError, atomic::Ordering::Relaxed},
    time::Duration,
};

use ferrmes_prompt::{WindowSource, format_commas, settings_file::Leaf};
use ferrmes_storage::ChosenServer;
use ferrmes_tools::{is_truthy_value, json_fmt::python_int};
use ferrmes_yaml::Yaml;
use regex::Regex;
use reqwest::Url;
use serde_json::{Map, Value, json};
use tokio::task::spawn_blocking;
use tracing::{debug, warn};

use super::{
    chats,
    commands::{CommandError, Order, Reply, saved_id},
    own_model::{CUSTOM, Own, recall},
    saving::{Change, save_by},
    strip,
};
use crate::gateway::{
    config::{ApiKey, Choice, Config, Route, RouteError, Shown, Way},
    dialect::{Thinking, is_host},
    servers::{is_same_address, label},
    session::Session,
    stopping::whole_number,
};

const LOG: &str = "gateway.run";
const NOT_FOR_AGENTS: &str = "Nous Research Hermes 3 & 4 models are NOT agentic and are not designed for use with ferrmes. They lack the tool-calling capabilities required for agent workflows. Consider using an agentic model instead (Claude, GPT, Gemini, DeepSeek, etc.).";
const TRAINS_ON_DATA: &str = "!!! CONTRIBUTOR TIER — TRAINS ON YOUR DATA !!!\n\nThis is Meta's contributor tier. Selecting it permits Meta to use your\nprompts and completions to train future Meta models.\n\nSee current pricing and rate limits for the Meta Model API here:\n  https://dev.meta.ai/docs/pricing-rate-limits/\n\nIt lowers the barrier to entry for prototyping, testing integrations, and\nscaling experiments where training on your data is acceptable. Do NOT use it\nfor confidential, proprietary, personal, or otherwise sensitive data. For the\nsame model with no training on your data, select the standard variant\n(without the -contributor suffix).\n\nConfirm only if training on your prompts and completions is acceptable.";

pub(super) const USAGE: &str = "`/model <name>` — switch model\n`/model <name> --provider <slug>` — switch provider\n`/model <name> --global` — persist\n`/model reset` — clear this session's override";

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

/// What the command found when it came. A tap on its card can come much later.
pub(super) struct Pick {
    request: Request,
    is_for_all: bool,
    /// The choice of the person before the command.
    own: Option<Own>,
    /// What the next turn would use.
    pub(super) current: Own,
}

/// A model for the conversation, after all checks.
#[derive(Clone)]
pub(super) struct Switch {
    request: Request,
    is_for_all: bool,
    is_tap: bool,
    choice: Choice,
    key: ApiKey,
    body: Map<String, Value>,
    /// The model before.
    before: String,
    /// What comes back after a model for one turn.
    restore: Option<Own>,
    warnings: Vec<String>,
}

/// What a person must say yes to before the conversation gets the model.
pub(super) struct Question {
    pub(super) title: String,
    pub(super) text: String,
    pub(super) switch: Box<Switch>,
}

impl Switch {
    /// The answer when the person does not want the model.
    pub(super) fn refused(&self) -> String {
        let before = or_unknown(&self.before);
        format!("🟡 Model switch cancelled. Current model unchanged ({before}).")
    }

    fn own(&self) -> Own {
        Own {
            model: self.choice.model.clone(),
            provider: self.choice.provider.clone(),
            base_url: Some(self.choice.base_url.clone()),
            key: Some(self.key.clone()),
            body: self.body.clone(),
        }
    }
}

/// A server with the key and the other parts that a choice keeps.
#[derive(Clone)]
struct Kept {
    base_url: String,
    key: ApiKey,
    body: Map<String, Value>,
    /// For the question about the name. Each turn looks for them again.
    headers: Vec<(String, String)>,
}

impl From<Route> for Kept {
    fn from(route: Route) -> Self {
        let headers = route.extras.headers.iter().map(|(name, value)| {
            let value = String::from_utf8_lossy(value.as_bytes());
            (name.to_string(), value.into_owned())
        });
        Self {
            headers: headers.collect(),
            base_url: route.base_url,
            key: route.key,
            body: route.extras.body,
        }
    }
}

pub(super) fn or_unknown(model: &str) -> &str {
    if model.is_empty() { "unknown" } else { model }
}

/// Hermes knows only these two names of this computer here.
fn is_this_computer(address: &str) -> bool {
    let url = Url::parse(address).ok();
    let host = url.as_ref().and_then(Url::host_str);
    host.is_some_and(|host| ["localhost", "127.0.0.1"].contains(&host))
}

/// The provider when the settings can name none: ferrmes has no other server for such a model.
pub(super) fn or_custom(provider: &str) -> &str {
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

/// What the `model` section gets for a new choice (`model_selection_config_updates`). `None`: the setting belongs to the
/// old model or to the old server, so it goes. A key must not go to another server.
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
    let is_other_route = !(is_same_provider && is_same_address);
    let has_key_of_its_own = !choice.provider.to_lowercase().starts_with(CUSTOM);
    let stale = [
        ("context_length", !has_same_size),
        ("api_key", is_other_route || has_key_of_its_own),
        ("api", is_other_route || has_key_of_its_own),
        ("key_env", is_other_route),
        ("api_key_env", is_other_route),
    ];
    let stale = stale.into_iter().filter(|(_, is_stale)| *is_stale);
    let stale = stale.filter(|(name, _)| old.get(name).is_some());
    let values = [
        ("default", choice.model.clone()),
        ("provider", choice.provider.clone()),
        ("base_url", choice.base_url.clone()),
        ("api_mode", "chat_completions".to_owned()),
    ];
    let values = values.map(|(name, value)| (name, Some(value)));
    let stale = stale.map(|(name, _)| (name, None));
    values.into_iter().chain(stale).collect()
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
        let config = self.gateway.read_settings().await;
        let own = self.talk.choices().now().cloned();
        let usual = || self.usual_choice(config.as_ref().ok());
        let pick = Pick {
            is_for_all: request.is_for_all(&self.now.choices.settings),
            current: own.clone().unwrap_or_else(usual),
            own,
            request,
        };
        let Request {
            model, provider, ..
        } = &pick.request;
        if model.is_empty() && provider.is_none() {
            return Ok(self.models(pick, config.ok().as_ref()).await);
        }
        let switch = match self.choose(&pick, model, provider.as_deref()).await {
            Ok(switch) => switch,
            Err(problem) => return Ok(format!("Error: {problem}").into()),
        };
        let model = &switch.choice.model;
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
                switch: Box::new(switch),
            }));
        }
        Ok(self.switch(&switch).await.into())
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
            Ok(mut switch) => {
                switch.is_tap = true;
                self.switch(&switch).await
            }
            Err(problem) => format!("Error: {problem}"),
        }
    }

    /// The yes to the question before a model.
    pub(super) async fn switch_after_question(&self, switch: &Switch) -> String {
        let _switching = self.bot.desk.switching.lock().await;
        self.switch(switch).await
    }

    /// The model of the conversation while the person chose none.
    fn usual_choice(&self, config: Option<&Config>) -> Own {
        let room = self.room();
        let (usual, provider) = (room.model, room.provider.as_deref());
        let shown = match config {
            Some(config) => config.shown_place(usual, provider),
            None => Shown {
                model: usual,
                provider: provider.unwrap_or_default().to_owned(),
                base_url: None,
                key: None,
            },
        };
        Own {
            model: shown.model.unwrap_or_default(),
            provider: shown.provider,
            base_url: shown.base_url,
            key: shown.key,
            body: Map::new(),
        }
    }

    /// Finds the model and asks its server about it (`switch_model`). `named` is the provider that the person named.
    async fn choose(&self, pick: &Pick, name: &str, named: Option<&str>) -> Result<Switch, String> {
        let config = self.gateway.read_settings().await;
        let config = config.map_err(|error| error.to_string())?;
        let (choice, kept) = self.place_for(&config, pick, strip(name), named).await?;
        let Kept {
            key, body, headers, ..
        } = kept;
        let catalog = &self.gateway.catalog;
        let model = &choice.model;
        if catalog.draws(model) {
            return Err(format!(
                "`{model}` is a generation model and cannot be used for chat. Pick a chat model, or use image \
                 generation for image models."
            ));
        }
        let (provider, base_url) = (&choice.provider, &choice.base_url);
        let server = config.endpoint(provider, base_url, &key, headers);
        let note = match catalog.check(&server, model).await {
            Err(problem) if config.names_model(model, provider, base_url) => Some(problem),
            note => note?,
        };
        let is_old = OLD_HERMES.is_match(model);
        let old = is_old.then(|| NOT_FOR_AGENTS.to_owned());
        Ok(Switch {
            request: pick.request.clone(),
            is_for_all: pick.is_for_all,
            is_tap: false,
            before: pick.current.model.clone(),
            restore: pick.own.clone(),
            warnings: note.into_iter().chain(old).collect(),
            choice,
            key,
            body,
        })
    }

    /// The server of a new choice, and its key (`_route_explicit_provider`, `_route_from_model_input` and
    /// `_resolve_switch_credentials`).
    async fn place_for(
        &self,
        config: &Config,
        pick: &Pick,
        name: &str,
        named: Option<&str>,
    ) -> Result<(Choice, Kept), String> {
        let (unnamed, problem) = self.unnamed_server(config, pick, name, named).await;
        let address = unnamed.as_ref().map(|server| &*server.base_url);
        let now = or_custom(&pick.current.provider);
        let is_here = pick
            .current
            .base_url
            .as_deref()
            .is_some_and(is_this_computer);
        let is_unnamed = [CUSTOM, "local"].contains(&now) || now.starts_with("custom:");
        let is_free = !(is_here || is_unnamed && self.has_provider(config, pick));
        let choose = |name: &str| config.choose(name, named, Some(now), address, is_free);
        let mut choice = choose(name);
        if let Err(RouteError::NoModelOfServer { address, .. }) = &choice
            && let Some(only) = self.gateway.catalog.only_model(address).await
        {
            choice = choose(&only);
        }
        let current = || Self::kept_now(pick);
        let (choice, way) = match choice {
            Ok(choice) => choice,
            // The settings do not have the server of the conversation any more.
            Err(RouteError::UnknownChoice(lost) | RouteError::NotConnected { name: lost, .. })
                if named.is_none()
                    && lost.eq_ignore_ascii_case(now)
                    && let Some(kept) = current() =>
            {
                let (name, now) = (name.to_owned(), now.to_owned());
                let choice = config.choice_at(name, now.clone(), label(&now), &kept.base_url);
                return Ok((choice, kept));
            }
            Err(problem) => return Err(problem.to_string()),
        };
        let has_no_entry = match way {
            Way::Same => true,
            Way::Entry(_) => false,
            Way::Name => named.is_some(),
        };
        if has_no_entry && [CUSTOM, "auto"].contains(&&*choice.provider) {
            let kept = unnamed.ok_or_else(|| {
                let problem =
                    problem.unwrap_or_else(|| RouteError::NoCredentials(CUSTOM.to_owned()));
                problem.to_string()
            })?;
            return Ok((choice, kept));
        }
        let found = match config.route_of(&choice, &way) {
            Ok(route) => Ok(Kept::from(route)),
            Err(
                problem @ (RouteError::Off(_)
                | RouteError::Unknown(_)
                | RouteError::NoEndpoint(_)
                | RouteError::NoCredentials(_)),
            ) => Err(problem),
            Err(problem) => return Err(problem.to_string()),
        };
        let nothing = || Kept {
            base_url: choice.base_url.clone(),
            key: ApiKey::unknown(),
            body: Map::new(),
            headers: Vec::new(),
        };
        let kept = match (found, way) {
            (Ok(kept), _) => kept,
            // A person can choose a server that is off. Each turn without a key of its own then says so.
            (Err(_), Way::Entry(server)) => Kept {
                key: config.key_of_entry(&server).unwrap_or_else(ApiKey::unknown),
                headers: server.headers,
                ..nothing()
            },
            (Err(_), Way::Same) => current().unwrap_or_else(nothing),
            (Err(problem), Way::Name) => {
                let Choice {
                    label, provider, ..
                } = choice;
                let problem = RouteError::NotConnected {
                    label,
                    name: provider,
                    reason: problem.to_string(),
                };
                return Err(problem.to_string());
            }
        };
        let Choice {
            model,
            provider,
            label,
            ..
        } = choice;
        let choice = config.choice_at(model, provider, label, &kept.base_url);
        Ok((choice, kept))
    }

    /// Without the name of a provider in the settings or from a person, Hermes is not on `custom`.
    fn has_provider(&self, config: &Config, pick: &Pick) -> bool {
        let has_own = pick.own.is_some() || self.room().provider.is_some();
        has_own || config.usual_model().1.is_some()
    }

    fn kept_now(pick: &Pick) -> Option<Kept> {
        let Own {
            base_url,
            key,
            body,
            ..
        } = &pick.current;
        Some(Kept {
            base_url: base_url.clone()?,
            key: key.clone().unwrap_or_else(ApiKey::unknown),
            body: body.clone(),
            headers: Vec::new(),
        })
    }

    /// The server without a name for a choice. A person who names `custom` stays on the one of the conversation, and so
    /// does one on an Ollama. Any other name goes to the server of the settings.
    async fn unnamed_server(
        &self,
        config: &Config,
        pick: &Pick,
        name: &str,
        named: Option<&str>,
    ) -> (Option<Kept>, Option<RouteError>) {
        let now = or_custom(&pick.current.provider);
        let current = Self::kept_now(pick);
        let has_name = self.has_provider(config, pick);
        let is_here = has_name && now.eq_ignore_ascii_case(CUSTOM);
        if is_here && let Some(mut kept) = current.clone() {
            if named.is_some() {
                return (Some(kept), None);
            }
            let server = config.endpoint(CUSTOM, &kept.base_url, &kept.key, Vec::new());
            if self.gateway.catalog.is_ollama(&server).await {
                if kept.key.is_unknown() {
                    kept.key = ApiKey::none();
                }
                return (Some(kept), None);
            }
        }
        let wanted = match named {
            Some(_) => Some(CUSTOM),
            None => has_name.then_some(now),
        };
        match config.route_to(Some(name), wanted, None) {
            Ok(route) => {
                let mut kept = Kept::from(route);
                // Hermes asks a server without a name only with its key.
                if !wanted.is_some_and(|name| config.has_server(name)) {
                    kept.headers.clear();
                }
                (Some(kept), None)
            }
            Err(problem) => (current, Some(problem)),
        }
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
    async fn switch(&self, switch: &Switch) -> String {
        let Switch {
            request, choice, ..
        } = switch;
        let (model, provider) = (short(&choice.model), &*choice.label);
        let server = (choice.provider.clone(), Some(choice.base_url.clone()));
        if let Err(problem) = self
            .note_model(&choice.model, Some(server), !switch.is_tap)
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
            short(&switch.before)
        ));
        let failure = self.keep_choice(switch).await;
        let is_saved = switch.is_for_all && failure.is_none();
        let mark = match choice.window.source {
            _ if choice.is_pinned => " (pinned)",
            WindowSource::Fallback => " (fallback)",
            _ => "",
        };
        let mut lines = vec![
            format!("Model switched to `{model}`"),
            format!("Provider: {provider}"),
            format!(
                "Context: {} tokens{mark}",
                format_commas(choice.window.tokens)
            ),
        ];
        let is_cached = choice.model.to_lowercase().contains("claude")
            && Url::parse(&choice.base_url).is_ok_and(|url| is_host(&url, "openrouter.ai"));
        if is_cached && !switch.is_tap {
            lines.push("Prompt caching: enabled".to_owned());
        }
        if !switch.warnings.is_empty() {
            lines.push(format!("Warning: {}", switch.warnings.join(" | ")));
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
    async fn keep_choice(&self, switch: &Switch) -> Option<String> {
        let Switch {
            request, choice, ..
        } = switch;
        {
            let mut choices = self.talk.choices();
            choices.put(switch.own());
            if request.is_once {
                choices.comes_back(switch.restore.clone());
            } else if !switch.is_tap {
                choices.stays();
            }
        }
        let mut failure = None;
        if switch.is_for_all
            && let Err(problem) = self.save_model(choice).await
        {
            warn!(target: LOG, "Failed to persist model switch: {problem}");
            failure = Some(format!("config.yaml not updated ({problem})"));
        }
        // A chat with settings of its own does not follow the model of all.
        if switch.is_for_all && failure.is_none() && !self.room().is_known {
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
                "model": choice.model, "provider": choice.provider, "base_url": choice.base_url,
            });
            if let Err(problem) = self.keep_model(Some(saved)).await {
                debug!(target: LOG, "Failed to persist session model override: {problem}");
            }
        }
        self.leave_model(&choice.model).await;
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
        self.talk.has_new_model.store(true, Relaxed);
        self.end_agent().await;
    }

    async fn save_model(&self, choice: &Choice) -> Result<(), String> {
        let home = self.gateway.home.path().to_owned();
        let choice = choice.clone();
        let saved = spawn_blocking(move || {
            let mut values = Vec::new();
            save_by(&home, |file| {
                let old = file.get("model").map_or(Value::Null, Yaml::to_json);
                values = saved_choice(&old, &choice);
                let changes = values.iter().map(|(name, value)| {
                    let value = value.as_deref().map_or(Leaf::Absent, Leaf::Text);
                    (vec!["model", *name], value)
                });
                changes.collect::<Vec<Change<'_>>>()
            })
        });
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
        let config = self.gateway.read_settings().await;
        let (model, provider) = config.map_or_default(|config| config.usual_model());
        let provider = provider.filter(|name| name.to_lowercase() != "auto");
        (model.unwrap_or_default(), provider)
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

    /// The arguments of `/model` in Hermes: `hermes_cli/model_switch.py`.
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
