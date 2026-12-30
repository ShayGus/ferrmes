//! Three-tier cached system-prompt assembly (`stable` -> `context` -> `volatile`).
//!
//! Ported from `agent/system_prompt.py` and `hermes_time.py` of Hermes Agent v1.0.8
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

use jiff::{ZonedDateTime, civil::DateTime as CivilDateTime, tz::TimeZone};

use crate::{
    coding_context::{CodingContextMode, CodingPromptParts, resolve_runtime_mode},
    context_files::{
        ContextFileSource, ContextLoadOptions, TextReader, build_context_files_prompt,
        credential_store_dirs, list_context_file_sources,
    },
    environment::{EnvironmentHintsInput, build_environment_hints, frame_runtime_environment},
    guidance::{
        EXECUTION_GUIDANCE_MODELS, GOOGLE_MODEL_OPERATIONAL_GUIDANCE, HERMES_AGENT_HELP_GUIDANCE,
        HERMES_AGENT_HELP_GUIDANCE_NO_SKILLS, ModelGate, PARALLEL_TOOL_CALL_GUIDANCE,
        PlatformHintContext, PlatformHintOverride, STEER_CHANNEL_NOTE, TASK_COMPLETION_GUIDANCE,
        TOOL_USE_ENFORCEMENT_GUIDANCE, TOOL_USE_ENFORCEMENT_MODELS, execution_guidance_text,
        resolve_full_platform_hint, tool_guidance_block,
    },
    soul::{DEFAULT_AGENT_IDENTITY, load_soul_md},
};

/// Three ordered cache tiers of the assembled system prompt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PromptTiers {
    /// Identity, guidance, and coding operating brief (byte-stable across worktrees and homes).
    pub stable: String,
    /// Caller `system_message`, project context files, and worktree workspace snapshot.
    pub context: String,
    /// Optional skills/memory/plugin blocks, active profile line, date/trailer, runtime environment.
    pub volatile: String,
}

impl PromptTiers {
    /// Join non-empty tiers in `stable -> context -> volatile` order with `\n\n`.
    #[must_use]
    pub fn join_full(&self) -> String {
        [
            self.stable.as_str(),
            self.context.as_str(),
            self.volatile.as_str(),
        ]
        .into_iter()
        .filter(|tier| !tier.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
    }
}

/// Complete system-prompt build outcome.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AssembledPrompt {
    /// Full assembled system prompt text.
    pub full: String,
    /// Individual cache tiers (`stable`, `context`, `volatile`).
    pub tiers: PromptTiers,
    /// Truncation warnings accumulated while loading `SOUL.md` and project context files.
    pub warnings: Vec<String>,
    /// Workspace snapshot block captured (or replayed) during this build, if coding context ran.
    pub captured_workspace_block: Option<String>,
}

/// All inputs required to assemble a deterministic Hermes v1.0.8 system prompt without
/// reaching out to global mutable state, network, or real wall clock.
#[expect(
    clippy::struct_excessive_bools,
    reason = "flat configuration input mirroring Hermes AIAgent prompt assembly flags"
)]
#[derive(Clone, Debug)]
pub struct PromptBuildInput {
    /// Active profile home directory (`~/.hermes` or `~/.hermes/profiles/<name>`).
    pub hermes_home: PathBuf,
    /// Default Hermes root directory (`~/.hermes`).
    pub default_hermes_root: PathBuf,
    /// Model identifier (e.g. `"anthropic/claude-sonnet-4.5"`, `"openai/gpt-5"`).
    pub model: String,
    /// Provider name (e.g. `"custom"`, `"openrouter"`, `"alibaba"`).
    pub provider: String,
    /// Surface platform key (`"cli"`, `"tui"`, `"desktop"`, `"cron"`, etc.).
    pub platform: String,
    /// Optional per-turn reply surface (`"cli"`, `"tui"`, `"desktop"`, or `""` to suppress switch notes).
    pub reply_surface: Option<String>,
    /// Current session ID (may embed `YYYYMMDD_HHMMSS_...`).
    pub session_id: String,
    /// Optional lineage-root session ID (for rotated compaction segments).
    pub lineage_root_session_id: Option<String>,
    /// Whether to include `Session ID: <id>` in the volatile trailer.
    pub pass_session_id: bool,
    /// Enabled tool names in this session (e.g. `read_file`, `write_file`, `patch`, `search_files`, `terminal`).
    pub valid_tool_names: HashSet<String>,
    /// Model context window length in tokens (for dynamic context-file cap scaling).
    pub context_length: Option<usize>,
    /// Optional caller-supplied `system_message` placed at the top of the `context` tier.
    pub system_message: Option<String>,
    /// Skip project context files (`AGENTS.md`, `.hermes.md`, etc.).
    pub skip_context_files: bool,
    /// Load `SOUL.md` even when `skip_context_files` is true (e.g. cron jobs).
    pub load_soul_identity: bool,
    /// True for finite one-shot queries (`hermes -z`, `hermes chat -q`).
    pub is_oneshot: bool,
    /// `agent.task_completion_guidance` (default `true`).
    pub task_completion_guidance: bool,
    /// `agent.parallel_tool_call_guidance` (default `true`).
    pub parallel_tool_call_guidance: bool,
    /// `agent.tool_use_enforcement` (default `Auto`).
    pub tool_use_enforcement: ModelGate,
    /// `agent.execution_guidance` (default `Auto`).
    pub execution_guidance: ModelGate,
    /// `agent.coding_context` mode (default `Auto`).
    pub coding_context_mode: CodingContextMode,
    /// `agent.coding_instructions` normalized text (empty when unset).
    pub coding_instructions: String,
    /// Optional pinned workspace snapshot (`Some("")` = pinned no-workspace, `Some(block)` = replay, `None` = live probe).
    pub pinned_workspace_block: Option<String>,
    /// `agent.environment_probe` line (pre-computed or from `EnvironmentProbeCache`; empty when clean/disabled).
    pub environment_probe_line: String,
    /// `platform_hints` overrides from `config.yaml`.
    pub platform_hint_overrides: HashMap<String, PlatformHintOverride>,
    /// Optional plugin-provided platform hints.
    pub plugin_platform_hints: HashMap<String, String>,
    /// Telegram `rich_messages` opt-in flag.
    pub telegram_rich_messages: bool,
    /// `HERMES_DESKTOP_TERMINAL` truthy flag (adds embedded-pane clarifier to TUI hint).
    pub desktop_terminal: bool,
    /// Delivery destination platform when `platform == "cron"`.
    pub cron_deliver_platform: Option<String>,
    /// Working directory for project context discovery (`None` means fallback to launch dir).
    pub context_cwd: Option<PathBuf>,
    /// Working directory used for coding-context detection and git probing (defaults to `context_cwd` or `environment.cwd`).
    pub coding_cwd: Option<PathBuf>,
    /// Options for context-file loading (`max_chars`, `read_timeout`, `install_tree_root`, `user_home`, `hermes_credential_dirs`).
    pub context_options: ContextLoadOptions,
    /// Optional runtime environment inputs (`None` omits the `# ferrmes runtime environment` block).
    pub environment: Option<EnvironmentHintsInput>,
    /// Current clock time (in the configured or local timezone).
    pub now: ZonedDateTime,
    /// Configured IANA timezone key if explicitly set (`HERMES_TIMEZONE` or `config.yaml` `timezone`); `None` for server-local.
    pub configured_timezone_iana: Option<String>,
    /// Box-local timezone used to attach an offset to naive `YYYYMMDD_HHMMSS` session stamps (defaults to `now`'s timezone).
    pub box_local_timezone: Option<TimeZone>,
    /// Optional explicit session start timestamp (rung 2 after session-id embedded timestamps).
    pub session_start: Option<ZonedDateTime>,
    /// Timeless Bot Chat mode (replaces `Conversation started:` with `Timezone:`).
    pub bot_chat_timeless_prompt: bool,
    /// Optional pre-rendered skills index (empty in the local-agent milestone without skills).
    pub skills_prompt: String,
    /// Optional pre-rendered `skills.auto_load` blocks (empty without skills).
    pub auto_load_skills: Vec<String>,
    /// Optional pre-rendered memory/USER.md blocks (empty without memory).
    pub memory_blocks: Vec<String>,
    /// Enable memory guidance if `"memory"` is in `valid_tool_names` (default `false` in this milestone).
    pub memory_enabled: bool,
    /// Enable user-profile guidance if `"memory"` is in `valid_tool_names` (default `false` in this milestone).
    pub user_profile_enabled: bool,
    /// Optional Kanban worker guidance if `"kanban_show"` is active in a worker.
    pub kanban_worker_guidance: Option<String>,
    /// Optional pre-rendered plugin sections framed for `"after_memory"`.
    pub plugin_sections_after_memory: Vec<String>,
    /// Optional Bot Mode protocol blocks.
    pub bot_mode_parts: Vec<String>,
    /// Optional user-device block.
    pub user_device_block: String,
}

impl PromptBuildInput {
    /// Construct a minimal default input for a CLI session on `hermes_home` at `now`.
    #[must_use]
    pub fn cli_defaults(
        hermes_home: PathBuf,
        default_hermes_root: PathBuf,
        now: ZonedDateTime,
    ) -> Self {
        Self {
            hermes_home,
            default_hermes_root,
            model: String::new(),
            provider: String::new(),
            platform: "cli".to_owned(),
            reply_surface: None,
            session_id: String::new(),
            lineage_root_session_id: None,
            pass_session_id: false,
            valid_tool_names: HashSet::new(),
            context_length: None,
            system_message: None,
            skip_context_files: false,
            load_soul_identity: false,
            is_oneshot: false,
            task_completion_guidance: true,
            parallel_tool_call_guidance: true,
            tool_use_enforcement: ModelGate::Auto,
            execution_guidance: ModelGate::Auto,
            coding_context_mode: CodingContextMode::Auto,
            coding_instructions: String::new(),
            pinned_workspace_block: None,
            environment_probe_line: String::new(),
            platform_hint_overrides: HashMap::new(),
            plugin_platform_hints: HashMap::new(),
            telegram_rich_messages: false,
            desktop_terminal: false,
            cron_deliver_platform: None,
            context_cwd: None,
            coding_cwd: None,
            context_options: ContextLoadOptions::default(),
            environment: None,
            now,
            configured_timezone_iana: None,
            box_local_timezone: None,
            session_start: None,
            bot_chat_timeless_prompt: false,
            skills_prompt: String::new(),
            auto_load_skills: Vec::new(),
            memory_blocks: Vec::new(),
            memory_enabled: false,
            user_profile_enabled: false,
            kanban_worker_guidance: None,
            plugin_sections_after_memory: Vec::new(),
            bot_mode_parts: Vec::new(),
            user_device_block: String::new(),
        }
    }

    /// The options for the files of the project, with the folders and the size of this chat.
    fn resolved_context_options(&self) -> ContextLoadOptions {
        let mut options = self.context_options.clone();
        if options.context_length.is_none() {
            options.context_length = self.context_length;
        }
        if options.home_override.is_none() {
            options.home_override = Some(self.hermes_home.clone());
        }
        if options.user_home.is_none() {
            options.user_home = self
                .environment
                .as_ref()
                .map(|env| env.user_home.clone())
                .filter(|path| !path.as_os_str().is_empty());
        }
        if options.hermes_credential_dirs.is_empty() {
            options.hermes_credential_dirs =
                credential_store_dirs(&self.hermes_home, &self.default_hermes_root);
        }
        options.allow_install_tree_fallback |= matches!(self.platform.as_str(), "cli" | "tui");
        options
    }

    /// Every file of the project that the system text looked at, and `SOUL.md`
    /// (`agent/context_file_sources.py::context_file_sources_for_agent`).
    #[must_use]
    pub fn context_file_sources(&self) -> Vec<ContextFileSource> {
        if self.skip_context_files {
            return Vec::new();
        }
        let options = self.resolved_context_options();
        list_context_file_sources(self.context_cwd.as_deref(), &options, None)
    }
}

/// Resolve `"<root>/profiles/<name>"` -> `"<name>"`, else `"default"`
/// (`agent/system_prompt.py::_profile_name_for_home`).
#[must_use]
pub fn profile_name_for_home(hermes_home: &Path, default_hermes_root: &Path) -> String {
    let resolved_home = fs::canonicalize(hermes_home).unwrap_or_else(|_| hermes_home.to_path_buf());
    let profiles_dir = default_hermes_root.join("profiles");
    let resolved_profiles = fs::canonicalize(&profiles_dir).unwrap_or(profiles_dir);
    let Ok(rel) = resolved_home.strip_prefix(&resolved_profiles) else {
        return "default".to_owned();
    };
    rel.components()
        .next()
        .map(|comp| comp.as_os_str().to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "default".to_owned())
}

/// Render the `Active ferrmes profile:` volatile block (`agent/system_prompt.py::_active_profile_line`).
#[must_use]
pub fn active_profile_line(hermes_home: &Path, default_hermes_root: &Path) -> String {
    let profile = profile_name_for_home(hermes_home, default_hermes_root);
    if profile == "default" {
        return format!(
            "Active ferrmes profile: default. Other profiles (if any) live under \
             {}/profiles/<name>/. Each profile has its own skills/, plugins/, cron/, \
             and memories/ that affect a different session than this one. Do not modify \
             another profile's skills/plugins/cron/memories unless the user explicitly directs you to.",
            default_hermes_root.display()
        );
    }
    format!(
        "Active ferrmes profile: {profile}. This session reads and writes {}/. \
         The default profile's data lives at {root}/skills/, {root}/plugins/, \
         {root}/cron/, {root}/memories/ — those belong to a different session run from a \
         different shell. Do NOT modify another profile's skills/plugins/cron/memories \
         unless the user explicitly directs you to.",
        hermes_home.display(),
        root = default_hermes_root.display()
    )
}

/// Parse an embedded `YYYYMMDD_HHMMSS` prefix from a session ID into a civil datetime.
#[must_use]
pub fn parse_session_id_timestamp(candidate: &str) -> Option<CivilDateTime> {
    let bytes = candidate.as_bytes();
    if bytes.len() < 15 || bytes[8] != b'_' {
        return None;
    }
    if !bytes[0..8].iter().all(u8::is_ascii_digit) || !bytes[9..15].iter().all(u8::is_ascii_digit) {
        return None;
    }
    let year: i16 = candidate[0..4].parse().ok()?;
    let month: i8 = candidate[4..6].parse().ok()?;
    let day: i8 = candidate[6..8].parse().ok()?;
    let hour: i8 = candidate[9..11].parse().ok()?;
    let minute: i8 = candidate[11..13].parse().ok()?;
    let second: i8 = candidate[13..15].parse().ok()?;
    CivilDateTime::new(year, month, day, hour, minute, second, 0).ok()
}

/// Resolve the conversation start timestamp (`agent/system_prompt.py::_session_start_like`):
/// lineage-root session ID stamp -> current session ID stamp -> `session_start` -> `now`.
#[must_use]
pub fn resolve_session_start(
    lineage_root_session_id: Option<&str>,
    session_id: &str,
    session_start: Option<&ZonedDateTime>,
    now: &ZonedDateTime,
    box_local_tz: Option<&TimeZone>,
) -> ZonedDateTime {
    let local_tz = box_local_tz
        .cloned()
        .unwrap_or_else(|| now.time_zone().clone());

    for candidate in [lineage_root_session_id, Some(session_id)]
        .into_iter()
        .flatten()
    {
        if let Some(civil) = parse_session_id_timestamp(candidate)
            && let Ok(local_zoned) = local_tz.to_ambiguous_zoned_datetime(civil).compatible()
        {
            return local_zoned.with_time_zone(now.time_zone().clone());
        }
    }

    if let Some(start) = session_start {
        return start.with_time_zone(now.time_zone().clone());
    }

    now.clone()
}

/// Format IANA key, timezone abbreviation (if distinct), and `UTC±HH:MM` offset matching
/// `agent/system_prompt.py::_zone_bits`.
#[must_use]
pub fn format_zone_bits(now: &ZonedDateTime, configured_iana: Option<&str>) -> Vec<String> {
    let mut bits = Vec::new();
    let iana = configured_iana.filter(|s| !s.is_empty());
    if let Some(key) = iana {
        bits.push(key.to_owned());
    }
    let abbrev = now.strftime("%Z").to_string();
    if !abbrev.is_empty() && Some(abbrev.as_str()) != iana {
        bits.push(abbrev);
    }
    let offset = now.strftime("%z").to_string();
    if offset.len() == 5 {
        bits.push(format!("UTC{}:{}", &offset[..3], &offset[3..]));
    }
    bits
}

/// Render the `Conversation started:` / `Timezone:` block and identity trailer
/// (`agent/system_prompt.py::_timestamp_line`).
#[must_use]
pub fn render_timestamp_line(input: &PromptBuildInput) -> String {
    let bits = format_zone_bits(&input.now, input.configured_timezone_iana.as_deref());
    let zone_suffix = if bits.is_empty() {
        String::new()
    } else {
        format!(" ({})", bits.join(", "))
    };
    let start = resolve_session_start(
        input.lineage_root_session_id.as_deref(),
        &input.session_id,
        input.session_start.as_ref(),
        &input.now,
        input.box_local_timezone.as_ref(),
    );

    let mut line = if input.bot_chat_timeless_prompt {
        if bits.is_empty() {
            String::new()
        } else {
            format!("Timezone: {}", bits.join(", "))
        }
    } else {
        let start_date = start.strftime("%A, %B %d, %Y");
        let mut s = format!("Conversation started: {start_date}{zone_suffix}");
        let now_ymd = input.now.strftime("%Y%m%d").to_string();
        let start_ymd = start.strftime("%Y%m%d").to_string();
        if now_ymd != start_ymd {
            let today_date = input.now.strftime("%A, %B %d, %Y").to_string();
            s.push_str("\nToday's date (as of the last context rebuild): ");
            s.push_str(&today_date);
            s.push_str(
                " — trust this over the start date for what day it is now; query tools for exact time.",
            );
        }
        s
    };

    let trailers: [(&str, Option<&str>); 4] = [
        (
            "Session ID",
            if input.pass_session_id && !input.session_id.is_empty() {
                Some(input.session_id.as_str())
            } else {
                None
            },
        ),
        (
            "Model",
            (!input.model.is_empty()).then_some(input.model.as_str()),
        ),
        (
            "Provider",
            (!input.provider.is_empty()).then_some(input.provider.as_str()),
        ),
        (
            "Platform",
            (!input.platform.is_empty()).then_some(input.platform.as_str()),
        ),
    ];

    for (label, value) in trailers {
        if let Some(val) = value {
            line.push('\n');
            line.push_str(label);
            line.push_str(": ");
            line.push_str(val);
        }
    }
    line
}

fn join_tier(parts: &[String]) -> String {
    parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

fn build_guidance_parts(input: &PromptBuildInput) -> Vec<String> {
    let mut parts = Vec::new();
    let has_tools = !input.valid_tool_names.is_empty();
    if has_tools {
        if input.task_completion_guidance {
            parts.push(TASK_COMPLETION_GUIDANCE.to_owned());
        }
        if input.parallel_tool_call_guidance {
            parts.push(PARALLEL_TOOL_CALL_GUIDANCE.to_owned());
        }
    }
    if let Some(tool_block) = tool_guidance_block(
        &input.valid_tool_names,
        input.memory_enabled,
        input.user_profile_enabled,
        input.kanban_worker_guidance.as_deref(),
    ) {
        parts.push(tool_block);
    }
    if !has_tools {
        return parts;
    }

    if input.platform != "cron" && !input.is_oneshot {
        parts.push(STEER_CHANNEL_NOTE.to_owned());
    }

    if input
        .tool_use_enforcement
        .matches(&input.model, &TOOL_USE_ENFORCEMENT_MODELS)
    {
        parts.push(TOOL_USE_ENFORCEMENT_GUIDANCE.to_owned());
        let lower = input.model.to_lowercase();
        if lower.contains("gemini") || lower.contains("gemma") {
            parts.push(GOOGLE_MODEL_OPERATIONAL_GUIDANCE.to_owned());
        }
    }

    if input
        .execution_guidance
        .matches(&input.model, &EXECUTION_GUIDANCE_MODELS)
    {
        parts.push(execution_guidance_text(Some(&input.valid_tool_names)));
    }

    parts
}

fn alibaba_identity_part(provider: &str, model: &str) -> Option<String> {
    if provider != "alibaba" {
        return None;
    }
    let short = model.rsplit_once('/').map_or(model, |(_, tail)| tail);
    Some(format!(
        "You are powered by the model named {short}. The exact model ID is {model}. \
         When asked what model you are, always answer based on this information, not on any \
         model name returned by the API."
    ))
}

fn build_coding_parts(input: &PromptBuildInput, user_home: Option<&Path>) -> CodingPromptParts {
    if input.valid_tool_names.is_empty() {
        return CodingPromptParts::default();
    }
    let cwd = input
        .coding_cwd
        .as_deref()
        .or(input.context_cwd.as_deref())
        .or_else(|| input.environment.as_ref().and_then(|e| e.cwd.as_deref()));
    let Some(resolved_cwd) = cwd else {
        if input.coding_context_mode != CodingContextMode::On {
            return CodingPromptParts::default();
        }
        let mode = resolve_runtime_mode(
            &input.platform,
            Path::new(""),
            CodingContextMode::On,
            Some(&input.model),
            &input.coding_instructions,
            user_home,
            None,
        );
        let pinned = input.pinned_workspace_block.as_deref().or(Some(""));
        return mode.system_prompt_parts(Some(&input.valid_tool_names), pinned);
    };
    let mode = resolve_runtime_mode(
        &input.platform,
        resolved_cwd,
        input.coding_context_mode,
        Some(&input.model),
        &input.coding_instructions,
        user_home,
        None,
    );
    mode.system_prompt_parts(
        Some(&input.valid_tool_names),
        input.pinned_workspace_block.as_deref(),
    )
}

fn build_post_workspace_parts(input: &PromptBuildInput) -> Vec<String> {
    let mut parts: Vec<String> = Vec::new();
    if !input.environment_probe_line.is_empty() {
        parts.push(input.environment_probe_line.clone());
    }
    parts.extend(input.bot_mode_parts.iter().cloned());
    let platform_hint_text = resolve_full_platform_hint(&PlatformHintContext {
        platform: &input.platform,
        reply_surface: None,
        overrides: &input.platform_hint_overrides,
        plugin_hints: &input.plugin_platform_hints,
        telegram_rich_messages: input.telegram_rich_messages,
        desktop_terminal: input.desktop_terminal,
        cron_deliver_platform: input.cron_deliver_platform.as_deref(),
    });
    if !platform_hint_text.is_empty() {
        parts.push(platform_hint_text);
    }
    if !input.user_device_block.is_empty() {
        parts.push(input.user_device_block.clone());
    }
    parts
}

fn build_volatile_parts(input: &PromptBuildInput) -> Vec<String> {
    let mut volatile_parts: Vec<String> = Vec::new();
    if !input.skills_prompt.is_empty() {
        volatile_parts.push(input.skills_prompt.clone());
    }
    volatile_parts.extend(input.memory_blocks.iter().cloned());
    volatile_parts.extend(input.plugin_sections_after_memory.iter().cloned());
    volatile_parts.push(active_profile_line(
        &input.hermes_home,
        &input.default_hermes_root,
    ));
    volatile_parts.push(render_timestamp_line(input));

    if let Some(env_input) = &input.environment {
        let env_hints = build_environment_hints(env_input);
        let framed = frame_runtime_environment(&env_hints);
        if !framed.is_empty() {
            volatile_parts.push(framed);
        }
    }
    volatile_parts
}

/// Assemble the three ordered prompt tiers (`stable`, `context`, `volatile`) and full prompt
/// matching `agent/system_prompt.py::build_system_prompt_parts` and `build_system_prompt`.
#[must_use]
pub fn build_system_prompt_with_reader(
    input: &PromptBuildInput,
    reader: Option<&Arc<dyn TextReader>>,
) -> AssembledPrompt {
    let mut warnings = Vec::new();
    let ctx_opts = input.resolved_context_options();

    let mut stable_parts: Vec<String> = Vec::new();
    let wants_soul = input.load_soul_identity || !input.skip_context_files;
    let soul_loaded = if wants_soul {
        let soul = load_soul_md(&input.hermes_home, &ctx_opts, reader.cloned());
        warnings.extend(soul.warnings);
        if let Some(content) = soul.content {
            stable_parts.push(content);
            true
        } else {
            stable_parts.push(DEFAULT_AGENT_IDENTITY.to_owned());
            false
        }
    } else {
        stable_parts.push(DEFAULT_AGENT_IDENTITY.to_owned());
        false
    };

    let help_slot = stable_parts.len();
    stable_parts.push(HERMES_AGENT_HELP_GUIDANCE_NO_SKILLS.to_owned());
    stable_parts.extend(build_guidance_parts(input));

    if input.valid_tool_names.contains("skill_view")
        && input.skills_prompt.contains("- hermes-agent:")
    {
        HERMES_AGENT_HELP_GUIDANCE.clone_into(&mut stable_parts[help_slot]);
    }

    if let Some(alibaba) = alibaba_identity_part(&input.provider, &input.model) {
        stable_parts.push(alibaba);
    }
    stable_parts.extend(input.auto_load_skills.iter().cloned());

    let coding = build_coding_parts(input, ctx_opts.user_home.as_deref());
    let captured_workspace_block = coding.workspace.first().cloned();
    stable_parts.extend(coding.prefix);

    let post_workspace_parts = build_post_workspace_parts(input);

    let mut context_parts: Vec<String> = Vec::new();
    if let Some(sys_msg) = &input.system_message {
        context_parts.push(sys_msg.clone());
    }
    if !input.skip_context_files {
        let mut proj_opts = ctx_opts;
        proj_opts.skip_soul = soul_loaded;
        let ctx_res = build_context_files_prompt(input.context_cwd.as_deref(), &proj_opts, reader);
        warnings.extend(ctx_res.warnings);
        if !ctx_res.prompt.is_empty() {
            context_parts.push(ctx_res.prompt);
        }
    }

    if coding.workspace.is_empty() {
        stable_parts.extend(coding.trailing);
        stable_parts.extend(post_workspace_parts);
    } else {
        context_parts.extend(coding.workspace);
        context_parts.extend(coding.trailing);
        context_parts.extend(post_workspace_parts);
    }

    let volatile_parts = build_volatile_parts(input);

    let tiers = PromptTiers {
        stable: join_tier(&stable_parts),
        context: join_tier(&context_parts),
        volatile: join_tier(&volatile_parts),
    };
    let full = tiers.join_full();

    AssembledPrompt {
        full,
        tiers,
        warnings,
        captured_workspace_block,
    }
}

/// Assemble the system prompt using standard filesystem reads.
#[must_use]
pub fn build_system_prompt(input: &PromptBuildInput) -> AssembledPrompt {
    build_system_prompt_with_reader(input, None)
}
