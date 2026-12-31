//! How many tokens a model can read.
//!
//! The table and the order of the sources are from `agent/model_metadata.py`, `agent/models_dev.py` and `gateway/run.py`
//! (`_resolve_gateway_model_context`) of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::BTreeSet,
    sync::{LazyLock, Mutex, PoisonError},
};

use ferrmes_prompt::{WindowSource, format_commas};
use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;
use regex::Regex;
use reqwest::Url;
use tracing::warn;

use super::servers::{Server, is_same_address, is_vendor};

/// The context window of a model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Window {
    pub(super) tokens: u64,
    pub(super) source: WindowSource,
}

impl Window {
    /// What Hermes takes for a model that nobody knows.
    pub(super) const UNKNOWN: Self = Self {
        tokens: 256_000,
        source: WindowSource::Fallback,
    };

    /// The size, if the settings of the person have it.
    pub(super) fn pinned(self) -> Option<u64> {
        (self.source == WindowSource::Settings).then_some(self.tokens)
    }
}

/// `model.context_length` with the model and the server that it belongs to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Pin<'a> {
    /// A number that is not above zero still counts as a size of the person, but the table has the number.
    pub(super) tokens: Option<i64>,
    pub(super) model: Option<&'a str>,
    pub(super) base_url: Option<&'a str>,
}

impl Pin<'_> {
    /// The number, if it belongs to this model on this server.
    pub(super) fn of(self, model: &str, base_url: &str) -> Option<i64> {
        let is_of_model = self
            .model
            .is_none_or(|configured| configured == model.trim());
        let is_of_server = || {
            self.base_url
                .is_some_and(|address| is_same_address(address, base_url))
        };
        self.tokens.filter(|_| is_of_model && is_of_server())
    }
}

/// The window of `model` on the server at `base_url`. It asks no server.
pub(super) fn window(
    model: &str,
    base_url: &str,
    pin: Pin<'_>,
    servers: &[Server],
    overrides: Option<&Yaml>,
) -> Window {
    let pinned = pin.of(model, base_url).or_else(|| {
        let own = servers
            .iter()
            .filter(|server| is_same_address(&server.base_url, base_url));
        let of_model = own.clone().find_map(|server| server.window_of(model));
        of_model.or_else(|| own.clone().find_map(|server| server.context_length))
    });
    let from = |source| move |tokens| Window { tokens, source };
    let known = || {
        overridden(model, overrides)
            .or_else(|| of_address(model, base_url))
            .or_else(|| of_name(model))
    };
    match pinned {
        Some(tokens) => u64::try_from(tokens)
            .ok()
            .filter(|tokens| *tokens > 0)
            .or_else(known)
            .map_or_else(
                || from(WindowSource::Settings)(Window::UNKNOWN.tokens),
                from(WindowSource::Settings),
            ),
        None => known().map_or(Window::UNKNOWN, from(WindowSource::Known)),
    }
}

/// Says in the log once for each model that nobody knows its size, or that the size of the person is not the known one
/// (`_warn_context_length_fallback` and `warn_once_on_pin_disagreement`).
pub(super) fn tell_of_window(model: &str, base_url: &str, window: Window) {
    static TOLD: Mutex<BTreeSet<(String, String)>> = Mutex::new(BTreeSet::new());

    let is_new = |detail: &str| {
        let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        told.insert((model.to_owned(), detail.to_owned()))
    };
    let tokens = format_commas(window.tokens);
    match window.source {
        WindowSource::Fallback if is_new(base_url) => {
            let shown = if base_url.is_empty() {
                "default"
            } else {
                base_url
            };
            warn!(
                target: "agent.model_metadata",
                parent: None,
                "Could not determine context length for model {} (base_url={shown}) — falling back to {tokens} tokens. \
                 Set model.context_length in config.yaml to override.",
                str_repr(model)
            );
        }
        WindowSource::Settings => {
            if let Some(known) = of_name(model).filter(|known| *known != window.tokens)
                && is_new(&tokens)
            {
                warn!(
                    target: "agent.context_pin",
                    parent: None,
                    "model.context_length pins {model} at {tokens} tokens but the provider advertises {}; the pin wins. \
                     Remove model.context_length from config.yaml to use the advertised window.",
                    format_commas(known)
                );
            }
        }
        WindowSource::Fallback | WindowSource::Known => {}
    }
}

/// `model_overrides.custom.<model>.context_window`.
fn overridden(model: &str, overrides: Option<&Yaml>) -> Option<u64> {
    // The settings are read for each message, and one mistake needs one line.
    static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());

    let models = overrides?.get("custom")?;
    let of_model = models.get(model).or_else(|| {
        let Yaml::Map(models) = models else {
            return None;
        };
        let is_model = |name: &Yaml| {
            matches!(name, Yaml::Text(name) if name != "_default" && name.to_lowercase() == model.to_lowercase())
        };
        models.iter().find(|(name, _)| is_model(name)).map(|(_, model)| model)
    })?;
    let window = of_model
        .get("context_window")
        .filter(|window| !matches!(window, Yaml::Null))?;
    let tokens = window
        .to_integer()
        .and_then(|tokens| u64::try_from(tokens).ok());
    let tokens = tokens.filter(|tokens| *tokens > 0);
    if tokens.is_none() {
        let shown = match window {
            Yaml::Text(text) => str_repr(text.as_str()),
            window => window.to_text(),
        };
        let mut told = TOLD.lock().unwrap_or_else(PoisonError::into_inner);
        if !told.contains(&shown) {
            warn!(
                target: "agent.models_dev",
                "model_overrides: ignoring invalid context_window value {shown} (expected a positive integer)"
            );
            told.push(shown);
        }
    }
    tokens
}

/// A size that only one server gives to a model.
fn of_address(model: &str, base_url: &str) -> Option<u64> {
    let url = Url::parse(base_url).ok()?;
    let is_plain = url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    let model = model.trim().to_lowercase();
    match (url.host_str()?, url.path().trim_end_matches('/'), &*model) {
        _ if !is_plain => None,
        ("api.kimi.com", "/coding" | "/coding/v1", "k3" | "kimi-k3" | "kimi-k3-cot") => {
            Some(1_048_576)
        }
        ("integrate.api.nvidia.com", "/v1", "deepseek-ai/deepseek-v4-pro") => Some(262_144),
        _ => None,
    }
}

fn of_name(model: &str) -> Option<u64> {
    let model = without_vendor(model).to_lowercase();
    let is_known = |(key, _): &&(&str, u64)| is_of_family(key, &model);
    BY_NAME.iter().find(is_known).map(|(_, tokens)| *tokens)
}

/// `local:model` is `model`, but the end of `qwen:0.5b` is a part of the name.
fn without_vendor(model: &str) -> &str {
    static TAG: LazyLock<Regex> = LazyLock::new(|| {
        pattern(r"(?i)^(\d+\.?\d*b|latest|stable|q\d|fp?\d|instruct|chat|coder|vision|text)")
    });
    match model.split_once(':') {
        Some((vendor, name))
            if !model.starts_with("http")
                && is_vendor(&vendor.trim().to_lowercase())
                && !TAG.is_match(name.trim()) =>
        {
            name
        }
        _ => model,
    }
}

/// `_catalog_key_matches`. The number of a Solar model is a part of its name, so `solar-mini` is not `solar-mini4`.
fn is_of_family(key: &str, model: &str) -> bool {
    static GENERATION: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(solar-[a-z]+)-(\d{1,2})([-:.@]|$)"));
    if !key.starts_with("solar-") {
        return model.contains(key) || model.replace('.', "-").contains(&key.replace('.', "-"));
    }
    let model = GENERATION.replace_all(model, "$1$2$3");
    if key.ends_with('-') {
        let name = model.rsplit('/').next().unwrap_or(&model);
        let rest = name.strip_prefix(key);
        rest.is_some_and(|rest| rest.starts_with(|sign: char| sign.is_ascii_lowercase()))
    } else {
        model.match_indices(key).any(|(start, _)| {
            let rest = &model[start + key.len()..];
            rest.is_empty() || rest.starts_with(['-', ':', '.', '@'])
        })
    }
}

fn pattern(text: &str) -> Regex {
    Regex::new(text).unwrap_or_else(|error| unreachable!("{error}"))
}

/// `DEFAULT_CONTEXT_LENGTHS` with the longest name first, because the first name that fits wins. The names with capital
/// letters are not here: Hermes compares them with a name in small letters, so they never fit.
const BY_NAME: &[(&str, u64)] = &[
    ("mimo-v2.6-pro-ultraspeed", 1_048_576),
    ("nemotron-3.5-lightning", 1_000_000),
    ("nemotron-3.5-super-vl", 1_000_000),
    ("gpt-5.3-codex-spark", 128_000),
    ("deepseek-v4.1-flash", 1_000_000),
    ("glm-5.3-flash:batch", 1_048_576),
    ("claude-sonnet-4-6", 1_000_000),
    ("claude-sonnet-4.6", 1_000_000),
    ("deepseek-v4-flash", 1_000_000),
    ("deepseek-reasoner", 1_000_000),
    ("grok-build-latest", 500_000),
    ("qwen3-coder-plus", 1_000_000),
    ("glm-5.3-flash:us", 1_048_576),
    ("claude-sonnet-5", 1_000_000),
    ("claude-opus-4-8", 1_000_000),
    ("claude-opus-4.8", 1_000_000),
    ("claude-opus-4-7", 1_000_000),
    ("claude-opus-4.7", 1_000_000),
    ("claude-opus-4-6", 1_000_000),
    ("claude-opus-4.6", 1_000_000),
    ("deepseek-v4-pro", 1_000_000),
    ("mimo-v2.6-flash", 1_048_576),
    ("claude-fable-5", 1_000_000),
    ("claude-haiku-5", 1_000_000),
    ("deepseek-flash", 1_000_000),
    ("muse-spark-1.3", 1_048_576),
    ("glm-5.3-flashx", 1_048_576),
    ("grok-code-fast", 256_000),
    ("claude-mythos", 1_000_000),
    ("claude-opus-5", 1_000_000),
    ("gpt-6.3-astra", 1_050_000),
    ("gpt-6.2-astra", 1_050_000),
    ("gpt-6.1-terra", 1_050_000),
    ("gpt-5.6-terra", 1_050_000),
    ("deepseek-chat", 1_000_000),
    ("qwen3.8-flash", 1_000_000),
    ("glm-5.3-flash", 1_048_576),
    ("glm-5.3:batch", 1_048_576),
    ("glm-4.7-flash", 202_752),
    ("grok-composer", 200_000),
    ("grok-2-vision", 8_192),
    ("laguna-xs-2.1", 262_144),
    ("mimo-v2.6-pro", 1_048_576),
    ("mimo-v2.5-pro", 1_048_576),
    ("mimo-v2-flash", 262_144),
    ("claude-fable", 1_000_000),
    ("gpt-5.6-luna", 1_050_000),
    ("gpt-5.4-nano", 400_000),
    ("gpt-5.4-mini", 400_000),
    ("gpt-5.1-chat", 128_000),
    ("qwen3.6-plus", 1_048_576),
    ("qwen3.7-plus", 1_048_576),
    ("glm-5.2:free", 256_000),
    ("glm-5v-turbo", 202_752),
    ("laguna-s-2.1", 262_144),
    ("mimo-v2-omni", 262_144),
    ("gpt-6.2-sol", 1_050_000),
    ("gpt-6-astra", 1_050_000),
    ("gpt-6.1-sol", 1_050_000),
    ("gpt-5.6-sol", 1_050_000),
    ("gemma-4-31b", 256_000),
    ("qwen3.8-max", 1_000_000),
    ("qwen3-coder", 262_144),
    ("glm-5-turbo", 202_752),
    ("grok-4-fast", 2_000_000),
    ("solar-open2", 262_144),
    ("hy4-preview", 1_048_576),
    ("hy3-preview", 262_144),
    ("x-preview-f", 1_048_576),
    ("union-alpha", 262_144),
    ("mimo-v2-pro", 1_048_576),
    ("gpt-6-luna", 1_050_000),
    ("muse-spark", 1_048_576),
    ("minimax-m4", 1_000_000),
    ("minimax-m3", 1_000_000),
    ("glm-5.3:us", 1_048_576),
    ("grok-build", 256_000),
    ("solar-pro3", 131_072),
    ("solar-pro2", 65_536),
    ("solar-mini", 32_768),
    ("gpt-6-sol", 1_050_000),
    ("qwen3-max", 262_144),
    ("grok-4.20", 1_000_000),
    ("mimo-v2.5", 1_048_576),
    ("deepseek", 128_000),
    ("glm-4.6v", 131_072),
    ("grok-4.7", 500_000),
    ("grok-4.6", 500_000),
    ("grok-4.5", 500_000),
    ("grok-4.3", 1_000_000),
    ("ox-alpha", 1_048_576),
    ("nemotron", 131_072),
    ("elephant", 262_144),
    ("gpt-5.6", 1_050_000),
    ("gpt-5.5", 1_050_000),
    ("gpt-5.4", 1_050_000),
    ("gpt-4.1", 1_047_576),
    ("gemma-4", 256_000),
    ("gemma-3", 131_072),
    ("inkling", 1_048_576),
    ("minimax", 204_800),
    ("glm-5.3", 1_048_576),
    ("glm-5.2", 1_048_576),
    ("glm-5.1", 204_800),
    ("glm-4.7", 204_800),
    ("glm-4.6", 204_800),
    ("kimi-k3", 1_048_576),
    ("trinity", 262_144),
    ("claude", 200_000),
    ("gemini", 1_048_576),
    ("gemma4", 256_000),
    ("grok-4", 256_000),
    ("grok-3", 131_072),
    ("grok-2", 131_072),
    ("solar-", 524_288),
    ("ergo-1", 1_048_576),
    ("gpt-5", 400_000),
    ("gpt-4", 128_000),
    ("gemma", 8_192),
    ("llama", 131_072),
    ("glm-5", 204_800),
    ("qwen", 131_072),
    ("grok", 131_072),
    ("kimi", 262_144),
    ("glm", 202_752),
    ("hy3", 262_144),
];
