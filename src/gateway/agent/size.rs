//! What `hermes prompt-size` measures: the start of a new chat that nobody sends.
//!
//! Hermes: `_build_inspection_agent` in `hermes_cli/prompt_size.py`, and what `agent/agent_init.py` makes of it (texts MIT,
//! see test-kit/HERMES-LICENSE).

use std::{
    collections::{HashMap, HashSet},
    env,
    path::{Path, PathBuf},
};

use ferrmes_prompt::{
    PromptSizeBreakdown, PromptSizeInput, compute_prompt_breakdown, format_commas,
    has_telegram_rich_messages, is_truthy_env, plugin_platform_hints,
};
use ferrmes_tools::{SchemaContext, get_tool_definitions};
use ferrmes_types::str_repr;
use ferrmes_yaml::Yaml;
use jiff::Timestamp;

use super::{Agent, names, prompt::Facts, toolsets::Toolsets};

/// The server of the chat that Hermes measures. It gets no request.
const SERVER: &str = "https://openrouter.ai/api/v1";
/// The context window of a model that Hermes does not know. `DEFAULT_FALLBACK_CONTEXT` in `agent/model_metadata.py`.
const USUAL_WINDOW: u64 = 256_000;
/// `MINIMUM_CONTEXT_LENGTH` in the same file.
const SMALLEST_WINDOW: u64 = 64_000;

/// Measures the system text and the tools of a new chat on `platform`. The error is the one that Hermes shows.
pub(crate) fn prompt_size(home: &Path, platform: &str) -> Result<PromptSizeBreakdown, String> {
    let agent = Agent::new(home).map_err(|error| error.to_string())?;
    let settings = agent.settings();
    let has_warnings = shows_warnings(&settings, platform);
    let model = Model::of(&settings);
    let window = model.window(has_warnings)?;
    for channel in plugin_platform_hints(&HashSet::new()).into_keys() {
        agent.registry.register_platform(channel);
    }
    let toolsets = Toolsets::on(platform, &settings, &agent.registry);
    let context = SchemaContext::default();
    let tools = get_tool_definitions(&agent.registry, toolsets.request(), &context, None);
    let mut prompt = agent.prompt_input(Facts {
        settings: &settings,
        platform,
        reply_surface: None,
        model: &model.name,
        provider: "",
        part: "",
        first_part: "",
        started_at: Timestamp::now().as_duration().as_secs_f64(),
        cwd: agent.folder(&settings),
        context_length: Some(window),
        is_one_shot: false,
        tools: names(&tools).map(str::to_owned).collect(),
    });
    prompt.plugin_platform_hints = plugin_platform_hints(&prompt.valid_tool_names);
    prompt.telegram_rich_messages = has_telegram_rich_messages(&settings);
    prompt.desktop_terminal = is_truthy_env(agent.variable("HERMES_DESKTOP_TERMINAL").as_deref());
    prompt.cron_deliver_platform = agent.variable("HERMES_CRON_AUTO_DELIVER_PLATFORM");
    let mut size = compute_prompt_breakdown(&PromptSizeInput {
        prompt,
        tools,
        tool_to_toolset: agent.registry.get_tool_to_toolset_map(),
        memory_block: String::new(),
        user_block: String::new(),
        skill_md_paths: HashMap::new(),
    });
    size.warnings.retain(|_| has_warnings);
    Ok(size)
}

/// Hermes: `warning_notifications_enabled` in `gateway/warning_notifications.py`.
fn shows_warnings(settings: &Yaml, platform: &str) -> bool {
    let display = settings.get("display");
    let of_platform = || display?.get("platforms")?.get(platform);
    let hides = |section: Option<&Yaml>| match section?.get("suppress_warning_notifications")? {
        Yaml::Null => None,
        Yaml::Bool(hides) => Some(*hides),
        Yaml::Text(text) => Some(is_truthy_env(Some(text))),
        _ => Some(false),
    };
    !hides(of_platform())
        .or_else(|| hides(display))
        .unwrap_or_default()
}

/// The section `model` of the settings.
struct Model<'a> {
    name: String,
    provider: String,
    base_url: String,
    window: Option<&'a Yaml>,
}

impl<'a> Model<'a> {
    /// Hermes: `_canonicalize_config` in `hermes_cli/config.py`.
    fn of(settings: &'a Yaml) -> Self {
        let section = settings.get("model");
        let has_value = |value: &&Yaml| !matches!(value, Yaml::Null);
        let field = |name| section?.get(name).filter(has_value);
        let mut provider = field("provider").map_or_else(String::new, trimmed);
        let mut name = String::new();
        for value in ["default", "model"].into_iter().filter_map(field) {
            if !name.is_empty() {
                break;
            }
            let nested = |name| value.get(name).filter(has_value).map(trimmed);
            name = match value {
                Yaml::Map(_) => nested("model")
                    .or_else(|| nested("default"))
                    .unwrap_or_default(),
                name => trimmed(name),
            };
            if let Some(of_name) = nested("provider")
                && (provider.is_empty() || provider == "auto")
            {
                provider = of_name;
            }
        }
        Self {
            name,
            provider,
            base_url: field("base_url").map_or_else(String::new, trimmed),
            window: field("context_length")
                .or_else(|| settings.get("context_length").filter(has_value)),
        }
    }

    /// The context window. The one in the settings counts only for the server that the settings name with it.
    ///
    /// Hermes: `_resolve_context_length` in `agent/agent_init.py`.
    fn window(&self, has_warnings: bool) -> Result<u64, String> {
        let window = self.window.and_then(|value| {
            let window = value.to_integer();
            if window.is_none() {
                warn_of_window(value, has_warnings);
            }
            window
        });
        let is_for_server = if self.base_url.is_empty() {
            self.provider.is_empty() || self.provider.eq_ignore_ascii_case("openrouter")
        } else {
            let url = self.base_url.trim_end_matches('/');
            url.eq_ignore_ascii_case(SERVER)
        };
        let window = window
            .and_then(|window| u64::try_from(window).ok())
            .filter(|window| is_for_server && *window > 0)
            .unwrap_or(USUAL_WINDOW);
        if window >= SMALLEST_WINDOW {
            return Ok(window);
        }
        Err(format!(
            "Model {} has a context window of {} tokens, which is below the minimum 64,000 required by Hermes Agent.  \
             Choose a model with at least 64K context.  If your server reports a window smaller than the model's true \
             window, set model.context_length in config.yaml to the real value (this must be at least 64K).",
            self.name,
            format_commas(window)
        ))
    }
}

fn trimmed(value: &Yaml) -> String {
    value.to_text().trim().to_owned()
}

/// Hermes: `_warn_invalid_config_int` in `agent/agent_init.py`.
fn warn_of_window(value: &Yaml, has_warnings: bool) {
    let shown = match value {
        Yaml::Text(text) => str_repr(text.as_str()),
        value => value.to_text(),
    };
    tracing::warn!(
        target: "run_agent",
        "Invalid model.context_length in config.yaml: {shown} — must be a plain integer (e.g. 256000, not '256K'). \
         Falling back to auto-detection."
    );
    if has_warnings {
        eprintln!(
            "\n⚠ Invalid model.context_length in config.yaml: {shown}\n  Must be a plain integer (e.g. 256000, not \
             '256K').\n  Falling back to auto-detected context window.\n"
        );
    }
}

impl Agent {
    /// The folder in the settings, or nothing for the folder in which the command runs.
    ///
    /// Hermes: `apply_terminal_config_to_env` in `hermes_cli/config.py` and `_resolve_configured_cwd` in
    /// `agent/runtime_cwd.py`.
    fn folder(&self, settings: &Yaml) -> Option<PathBuf> {
        let section = settings.get("terminal");
        let named = section.and_then(|terminal| terminal.get("cwd"));
        let named = named.filter(|name| {
            !matches!(name, Yaml::Null) && ![".", "auto", "cwd"].contains(&name.to_text().trim())
        });
        let named = named
            .map(Yaml::to_text)
            .or_else(|| self.variable("TERMINAL_CWD"))?;
        let named = named.trim();
        if named.is_empty() {
            return None;
        }
        let folder = match named.strip_prefix('~') {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => {
                let mut path = env::home_dir()?.into_os_string();
                path.push(rest);
                path.into()
            }
            _ => PathBuf::from(named),
        };
        if folder.is_dir() {
            return Some(folder);
        }
        tracing::warn!(target: "agent.runtime_cwd", "TERMINAL_CWD does not exist: {named}");
        None
    }
}
