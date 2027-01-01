//! What a request looks like for the model and the server of a chat. Servers of the same form differ in a few fields.
//!
//! The rules are those of `agent/reasoning_effort.py`, `agent/error_classifier.py`, `agent/request_compat.py`,
//! `agent/transports/chat_completions.py` and `hermes_constants.py` in Hermes (MIT, see test-kit/HERMES-LICENSE).

use std::{collections::HashSet, sync::LazyLock};

use ferrmes_yaml::Yaml;
use regex::Regex;
use reqwest::Url;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::text::pattern;

/// From the weakest to the strongest.
pub(super) const LEVELS: [&str; 9] = [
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
/// The levels after this one are only for this program.
const LAST_LEVEL_OF_SERVERS: usize = 6;
const DEFAULT_LEVEL: &str = "medium";
/// For a server that refuses a model without thoughts.
pub(super) const LOWEST_LEVEL: &str = "low";

/// How long the model thinks before it answers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Thinking {
    Off,
    /// One of [`LEVELS`], or a name that only this server knows.
    Level(String),
    /// The server does not know the field, so it decides.
    Unsaid,
}

impl Thinking {
    /// `resolve_reasoning_config`: the setting for this model, or the one for all models.
    pub(super) fn from_settings(agent: Option<&Yaml>, model: &str) -> Self {
        Self::set_in(agent, model).unwrap_or_else(|| Self::Level(DEFAULT_LEVEL.to_owned()))
    }

    /// `None`: the settings say nothing about it.
    pub(super) fn set_in(agent: Option<&Yaml>, model: &str) -> Option<Self> {
        let setting = |name| agent?.get(name);
        let of_model = setting("reasoning_overrides").and_then(|all| for_model(all, model));
        let of_all = || {
            let level = setting("reasoning_effort")?;
            let thinking = Self::from_setting(level);
            let text = level.to_text();
            if thinking.is_none() && !matches!(level, Yaml::Null) && !text.trim().is_empty() {
                tracing::warn!(
                    target: "hermes_constants",
                    "Unknown reasoning_effort '{text}', using default (medium)"
                );
            }
            thinking
        };
        of_model.or_else(of_all)
    }

    /// `parse_reasoning_effort`. `None` is no setting, or a wrong one.
    pub(super) fn from_setting(setting: &Yaml) -> Option<Self> {
        if let Yaml::Map(_) = setting {
            if matches!(setting.get("enabled"), Some(Yaml::Bool(false))) {
                return Some(Self::Off);
            }
            let level = setting.get("effort")?;
            let is_empty = match level {
                Yaml::Null | Yaml::Bool(false) => true,
                Yaml::Integer(_) | Yaml::Float(_) => level.to_float() == Some(0.0),
                _ => false,
            };
            let level = level.to_text().trim().to_owned();
            return (!is_empty && !level.is_empty()).then_some(Self::Level(level));
        }
        let level = match setting {
            Yaml::Null | Yaml::Bool(true) => return None,
            Yaml::Bool(false) => return Some(Self::Off),
            setting => setting.to_text().trim().to_lowercase(),
        };
        match level.as_str() {
            "none" | "false" | "disabled" => Some(Self::Off),
            level => LEVELS
                .contains(&level)
                .then(|| Self::Level(level.to_owned())),
        }
    }

    /// What the next request says, after the server refused this one with `problem`, and the line about it for the
    /// person.
    pub(super) fn after_refusal(&self, problem: &str, model: &str) -> (Self, Option<String>) {
        let Self::Level(level) = self else {
            let next = if needs_thoughts(problem) {
                Self::Level(LOWEST_LEVEL.to_owned())
            } else {
                Self::Unsaid
            };
            return (next, None);
        };
        let known = levels_in(problem);
        let nearest = nearest(level, &known);
        if nearest == level {
            let line = format!(
                "⚠️  {model} rejects reasoning effort {level} — using the route's default until the route changes, \
                 retrying..."
            );
            tracing::warn!(
                target: "agent.turn_recovery",
                "Reasoning-effort recovery: dropping reasoning config for {model}"
            );
            return (Self::Unsaid, Some(line));
        }
        let line = format!(
            "⚠️  {model} rejects reasoning effort {level} — using {nearest} (it accepts {}), retrying...",
            known.join(", ")
        );
        (Self::Level(nearest.to_owned()), Some(line))
    }
}

/// `resolve_per_model_reasoning_effort`: people write the name of a model with or without the name of its provider,
/// and with dots or lines.
fn for_model(settings: &Yaml, model: &str) -> Option<Thinking> {
    let Yaml::Map(all) = settings else {
        return None;
    };
    if model.is_empty() {
        return None;
    }
    let names = names_of(model);
    let exact = names
        .iter()
        .find_map(|name| Thinking::from_setting(settings.get(name)?));
    exact.or_else(|| {
        let names: HashSet<_> = names.iter().map(String::as_str).collect();
        all.iter().find_map(|(name, setting)| {
            let Yaml::Text(name) = name else { return None };
            let (_, rest) = name.split_once('/')?;
            let last = rest.rsplit('/').next().unwrap_or(rest);
            let mut others = names_of(last);
            if rest.contains('/') {
                others.extend(names_of(rest));
            }
            let is_same = others.iter().any(|name| names.contains(name.as_str()));
            is_same.then(|| Thinking::from_setting(setting)).flatten()
        })
    })
}

/// `_canonical_model_variants`: the other ways to write the name, the closest ones first.
fn names_of(model: &str) -> Vec<String> {
    const PROVIDERS: [&str; 12] = [
        "anthropic",
        "openai",
        "google",
        "openrouter",
        "groq",
        "mistral",
        "xai",
        "cohere",
        "perplexity",
        "together",
        "fireworks",
        "deepseek",
    ];
    const RESELLERS: [&str; 5] = ["openrouter", "opencode", "fireworks", "groq", "together"];
    static WITH_DASH: LazyLock<Regex> = LazyLock::new(|| pattern(r"(\d)-(\d)"));
    static WITH_DOT: LazyLock<Regex> = LazyLock::new(|| pattern(r"(\d)\.(\d)"));

    fn add(names: &mut Vec<String>, name: String) {
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    fn add_spellings(names: &mut Vec<String>, name: &str) {
        let to_dots = |name: &str| WITH_DASH.replace_all(name, "$1.$2").into_owned();
        let to_dashes = |name: &str| WITH_DOT.replace_all(name, "$1-$2").into_owned();
        let (dashed, dotted) = (name.replace('.', "-"), name.replace('-', "."));
        let numbers = [
            to_dots(name),
            to_dashes(name),
            to_dots(&dashed),
            to_dashes(&dotted),
        ];
        for name in [name.to_owned(), dashed, dotted].into_iter().chain(numbers) {
            add(names, name);
        }
    }
    let mut names = Vec::new();
    add_spellings(&mut names, model);
    if let Some((_, rest)) = model.split_once('/') {
        add_spellings(&mut names, rest.rsplit('/').next().unwrap_or(rest));
        if rest.contains('/') {
            add_spellings(&mut names, rest);
        }
    }
    for (slashes, before) in [(0, &PROVIDERS[..]), (1, &RESELLERS[..])] {
        let known = names.clone();
        for name in known
            .iter()
            .filter(|name| name.matches('/').count() == slashes)
        {
            for provider in before {
                add(&mut names, format!("{provider}/{name}"));
            }
        }
    }
    names
}

/// `clamp_effort`: the next weaker one of the levels, or the weakest one.
fn nearest<'a>(level: &'a str, levels: &[&'a str]) -> &'a str {
    let strength = |level: &str| LEVELS.iter().position(|known| *known == level);
    let asked = level.trim().to_lowercase();
    if levels.contains(&asked.as_str()) {
        return level;
    }
    let Some(asked) = strength(&asked) else {
        return level;
    };
    // No level turns thoughts off that the person asked for.
    let levels = levels.iter().copied().filter(|level| *level != "none");
    let weaker = levels.clone().filter(|level| strength(level) < Some(asked));
    let nearest = weaker.max_by_key(|level| strength(level));
    let weakest = || levels.min_by_key(|level| strength(level));
    nearest.or_else(weakest).unwrap_or(level)
}

/// `effort_display_label`: the level, and what the server gets for one that is only for this program.
pub(super) fn label(level: &str) -> String {
    let level = level.trim().to_lowercase();
    let sent = nearest(&level, &LEVELS[..=LAST_LEVEL_OF_SERVERS]);
    if sent == level {
        return level;
    }
    format!("{level} (sends {sent} on this route)")
}

/// `rejection_listed_efforts`: the levels that the server says it takes.
fn levels_in(problem: &str) -> Vec<&'static str> {
    static LISTS: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        [
            pattern(r"\bsupported levels?\s*:\s*([\w ,-]+)"),
            // As a JSON field. Words without quotes can name the levels that the server refuses.
            pattern(r#"\\?['"]supported\\?['"]\s*:\s*\[([^\]]*)\]"#),
        ]
    });

    let problem = problem.to_lowercase();
    let mut lists = LISTS
        .iter()
        .filter_map(|list| list.captures(&problem)?.get(1));
    let Some(list) = lists.next() else {
        return Vec::new();
    };
    let is_other = |letter: char| !(letter.is_alphanumeric() || matches!(letter, '_' | '-'));
    let mut found = Vec::new();
    for word in list.as_str().split(is_other) {
        // A request never carries the levels that are only for this program.
        let levels = &LEVELS[..=LAST_LEVEL_OF_SERVERS];
        if let Some(level) = levels.iter().find(|level| **level == word)
            && !found.contains(level)
        {
            found.push(*level);
        }
    }
    found
}

/// A name of the field for thoughts. Not a part of the name of a model, and not `reasoning models`.
static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        "reasoning_effort|thinking_config|thinking_budget|enable_thinking|thinkingconfig|thinkingbudget|reasoning|\
         thinking|think",
    )
});
static AFTER_MODELS: LazyLock<Regex> = LazyLock::new(|| pattern(r"^\s+models?\b"));

const NEEDED: [&str; 7] = [
    "mandatory",
    "cannot be disabled",
    "can't be disabled",
    "must be enabled",
    "is required",
    "always enabled",
    "cannot be turned off",
];
const WRONG_LEVEL: [&str; 2] = ["must be one of", "invalid value for"];

/// The places of the names of the field.
fn fields(problem: &str) -> impl Iterator<Item = regex::Match<'_>> {
    let is_of_word = |letter: char| letter.is_alphanumeric() || matches!(letter, '_' | '-' | '/');
    FIELD.find_iter(problem).filter(move |field| {
        let (before, after) = (&problem[..field.start()], &problem[field.end()..]);
        !before.ends_with(is_of_word)
            && !after.starts_with(is_of_word)
            && !AFTER_MODELS.is_match(after)
    })
}

/// Whether one of the words stands near the first name of the field.
fn says_near_field(problem: &str, before: usize, after: usize, words: &[&str]) -> bool {
    let problem = problem.to_lowercase();
    let field = fields(&problem).next();
    field.is_some_and(|field| {
        let near = near(&problem, &field, before, after);
        words.iter().any(|word| near.contains(word))
    })
}

fn near(text: &str, place: &regex::Match<'_>, before: usize, after: usize) -> String {
    let head = text[..place.start()].chars().rev().take(before);
    let head: Vec<_> = head.collect();
    let head = head.into_iter().rev();
    head.chain(text[place.start()..place.end()].chars())
        .chain(text[place.end()..].chars().take(after))
        .collect()
}

/// The names under which a body can say something about thoughts (`PROFILE_REASONING_KEYS`).
pub(super) const FIELDS_OF_THOUGHTS: [&str; 10] = [
    "reasoning",
    "reasoning_effort",
    "thinking",
    "thinking_config",
    "thinkingconfig",
    "thinking_budget",
    "thinkingbudget",
    "enable_thinking",
    "think",
    "verbosity",
];

/// Words of a server that does not know a field.
const UNKNOWN: [&str; 12] = [
    "unsupported parameter",
    "unsupported_parameter",
    "not supported",
    "does not support",
    "doesn't support",
    "is deprecated for this model",
    "unknown parameter",
    "unrecognized request argument",
    "unrecognized parameter",
    "invalid parameter",
    "extra inputs are not permitted",
    "invalid option: expected one of",
];

/// Whether the server refuses the field with this name.
pub(super) fn refuses_field(problem: &str, name: &str) -> bool {
    let problem = problem.to_lowercase();
    problem.contains(name) && UNKNOWN.iter().any(|words| problem.contains(words))
}

/// The `temperature` for a request that wants `wanted`. `None` for a model that decides by itself.
///
/// Hermes: `_fixed_temperature_for_model` in `agent/auxiliary_client.py` and `_forbids_sampling_params` in
/// `agent/anthropic_adapter.py`.
pub(super) fn temperature(model: &str, wanted: Option<u8>) -> Option<Value> {
    /// The models of Anthropic that still take it.
    const CLAUDE: [&str; 19] = [
        "claude-3",
        "claude-opus-4-0",
        "claude-opus-4.0",
        "claude-opus-4-1",
        "claude-opus-4.1",
        "claude-sonnet-4-0",
        "claude-sonnet-4.0",
        "claude-opus-4-2025",
        "claude-sonnet-4-2025",
        "claude-opus-4-5",
        "claude-opus-4.5",
        "claude-sonnet-4-5",
        "claude-sonnet-4.5",
        "claude-haiku-4-5",
        "claude-haiku-4.5",
        "claude-opus-4-6",
        "claude-opus-4.6",
        "claude-sonnet-4-6",
        "claude-sonnet-4.6",
    ];
    static GEMINI: LazyLock<Regex> = LazyLock::new(|| pattern(r"^gemini-(\d+)(?:\.(\d+))?"));

    let model = model.trim().to_lowercase();
    let name = model.rsplit('/').next().unwrap_or_default();
    let is_openai = ["gpt-5", "o1", "o3", "o4"]
        .iter()
        .any(|start| name.starts_with(start));
    let version = GEMINI.captures(name).map(|numbers| {
        let number = |place| {
            numbers
                .get(place)
                .map_or(Ok(0), |text| text.as_str().parse())
        };
        (number(1).unwrap_or(u32::MAX), number(2).unwrap_or(u32::MAX))
    });
    let decides = name == "kimi"
        || name.starts_with("kimi-")
        || (is_openai && !name.starts_with("gpt-5-chat"))
        || name.starts_with("gemini-helium")
        || version.is_some_and(|version| version >= (3, 6))
        || (model.contains("claude") && !CLAUDE.iter().any(|old| model.contains(old)));
    let fixed = (name == "trinity-large-thinking").then(|| 0.5.into());
    fixed
        .or_else(|| wanted.map(Value::from))
        .filter(|_| !decides)
}

/// Whether the server refuses that the model does not think.
///
/// Hermes: `is_reasoning_required_rejection`.
pub(super) fn needs_thoughts(problem: &str) -> bool {
    says_near_field(problem, 48, 96, &NEEDED) || says_near_field(problem, 48, 96, &WRONG_LEVEL)
}

/// Whether the server refuses that the answer must have a form.
///
/// Hermes: `_is_structured_output_rejection` in `agent/auxiliary_client.py`.
pub(super) fn refuses_format(problem: &str) -> bool {
    const FIELDS: [&str; 2] = ["response_format", "output_config"];
    const OF_OTHER_SERVERS: [&str; 6] = [
        "guided_grammar",
        "xgrammar",
        "compile_grammar_error",
        "response mime type",
        "response_schema",
        "response_json_schema",
    ];
    let problem = problem.to_lowercase();
    let has = |words: &str| problem.contains(words);
    OF_OTHER_SERVERS.iter().any(|words| has(words))
        || has(FIELDS[0]) && (has("unavailable") || has("json_schema"))
        || FIELDS.iter().any(|field| refuses_field(&problem, field))
}

/// Whether the server can give no answer the form, and not only this form.
///
/// Hermes: `is_capability_rejection` in `agent/auxiliary_structured_output.py`.
pub(super) fn knows_no_format(problem: &str) -> bool {
    const WORDS: [&str; 10] = [
        "unavailable",
        "does not support",
        "doesn't support",
        "not supported",
        "unsupported parameter",
        "unsupported_parameter",
        "unknown parameter",
        "unrecognized request argument",
        "unrecognized parameter",
        "extra inputs are not permitted",
    ];
    let problem = problem.to_lowercase();
    !problem.contains("invalid schema") && WORDS.iter().any(|words| problem.contains(words))
}

/// Whether the server refuses what the request says about thoughts.
pub(super) fn refuses_thinking(problem: &str) -> bool {
    const CONFLICT: [&str; 4] = [
        "conflicting values",
        "both provided",
        "mutually exclusive",
        "cannot be used together",
    ];
    static NAMES_FIELD: LazyLock<Regex> = LazyLock::new(|| {
        pattern(concat!(
            r#"['"]param['"]\s*:\s*['"](?:reasoning(?:[._]effort)?|thinking(?:_config|_budget)?|enable_thinking)['"]"#,
            "|invalid_reasoning_effort"
        ))
    });

    let problem = problem.to_lowercase();
    if NAMES_FIELD.is_match(&problem) {
        return true;
    }
    if fields(&problem).next().is_none() {
        return false;
    }
    says_near_field(&problem, 32, 32, &["unsupported"])
        || says_near_field(&problem, 48, 96, &WRONG_LEVEL)
        || UNKNOWN.iter().any(|words| problem.contains(words))
        || problem.contains("reasoning is mandatory")
        || fields(&problem).any(|field| {
            let near = near(&problem, &field, 64, 96);
            CONFLICT.iter().any(|words| near.contains(words))
        })
}

/// What a server and a model need.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each one is a rule of its own"
)]
pub(super) struct Dialect {
    /// The model reads its rules under this role, and not as `system`.
    pub(super) has_developer: bool,
    /// The model wants the signatures of its thoughts back with its calls.
    pub(super) keeps_signatures: bool,
    /// The ids of the calls must have nine letters and digits.
    pub(super) has_short_ids: bool,
    /// Without a limit, the server refuses a small question or answers with nothing.
    pub(super) wants_limit: bool,
    always_thinks: bool,
    knows_only_default: bool,
    is_ollama: bool,
}

impl Dialect {
    pub(super) fn new(model: &str, url: &Url) -> Self {
        const MISTRAL: [&str; 8] = [
            "mistral",
            "magistral",
            "mixtral",
            "devstral",
            "codestral",
            "ministral",
            "pixtral",
            "voxtral",
        ];
        const GEMINI: [&str; 2] = [
            "generativelanguage.googleapis.com",
            "aiplatform.googleapis.com",
        ];

        let model = model.to_lowercase();
        let has = |words: &[&str]| words.iter().any(|word| model.contains(word));
        let is_at = |hosts: &[&str]| hosts.iter().any(|host| is_host(url, host));
        let last_name = model.trim().rsplit('/').next().unwrap_or_default();
        Self {
            has_developer: has(&["gpt-5", "codex"]),
            keeps_signatures: has(&["gemini", "gemma"]) || is_at(&GEMINI),
            has_short_ids: has(&MISTRAL) || is_at(&["mistral.ai"]),
            wants_limit: is_at(&["openrouter.ai", "integrate.api.nvidia.com"]),
            always_thinks: ["minimax-m4", "minimax-m3.1-flash"].contains(&last_name),
            knows_only_default: is_at(&["api.groq.com"]),
            is_ollama: url.port() == Some(11434)
                || is_at(&["ollama.com"])
                || url
                    .host_str()
                    .is_some_and(|host| host.split('.').any(|part| part == "ollama")),
        }
    }

    pub(super) fn system_role(self) -> &'static str {
        if self.has_developer {
            "developer"
        } else {
            "system"
        }
    }

    /// The text for `reasoning_effort`.
    pub(super) fn effort(self, thinking: &Thinking) -> Option<&str> {
        match thinking {
            Thinking::Unsaid => None,
            Thinking::Off if self.always_thinks => Some(LOWEST_LEVEL),
            Thinking::Off => Some("none"),
            Thinking::Level(_) if self.knows_only_default => Some("default"),
            Thinking::Level(level) => Some(nearest(level, &LEVELS[..=LAST_LEVEL_OF_SERVERS])),
        }
    }

    /// Ollama looks only at a field of its own for a model that does not think.
    pub(super) fn turns_thoughts_off(self, thinking: &Thinking) -> bool {
        self.is_ollama && *thinking == Thinking::Off
    }
}

pub(super) fn is_host(url: &Url, host: &str) -> bool {
    let name = url.host_str().unwrap_or_default().trim_end_matches('.');
    let before = name.strip_suffix(host);
    before.is_some_and(|before| before.is_empty() || before.ends_with('.'))
}

/// `_mistral_tool_id`: an id with nine letters and digits, always the same one for the same id.
pub(super) fn short_id(id: &str) -> String {
    const LETTERS: &[u8; 62] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    const LENGTH: usize = 9;

    if id.len() == LENGTH && id.bytes().all(|letter| letter.is_ascii_alphanumeric()) {
        return id.to_owned();
    }
    let digest = Sha256::digest(id.as_bytes());
    let mut number = digest
        .iter()
        .take(8)
        .fold(0_u64, |number, byte| number << 8 | u64::from(*byte));
    let letters = (0..LENGTH).map(|_| {
        let letter = LETTERS[usize::try_from(number % 62).unwrap_or_default()];
        number /= 62;
        char::from(letter)
    });
    letters.collect()
}
