//! System prompt assembly, identity, personality, environment hints, project context files,
//! coding context, refresh epochs, and `prompt-size` diagnostics matching Hermes Agent v1.0.8.
//!
//! Texts and behavior ported from Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`):
//! `hermes_cli/default_soul.py`, `hermes_cli/personality.py`, `hermes_cli/cli_config_load.py`,
//! `hermes_cli/prompt_size.py`, `agent/prompt_builder.py`, `agent/system_prompt.py`,
//! `agent/environment_probe.py`, `agent/prompt_refresh.py`, `agent/surface_switch.py`,
//! `agent/context_file_sources.py`, `agent/context_breakdown.py`, `agent/coding_context.py`,
//! `agent/subdirectory_hints.py`, and `approval/threat_patterns.py`.

pub mod coding_context;
pub mod context_command;
pub mod context_files;
pub mod env_probe;
pub mod environment;
pub mod guidance;
mod message_tokens;
pub mod personality;
pub mod prompt_size;
pub mod refresh;
pub mod settings_file;
pub mod soul;
pub mod subdirectory_hints;
pub mod system_prompt;
pub mod threats;
pub mod tokens;

pub use coding_context::{
    CODING_AGENT_GUIDANCE, CODING_TOOLSET, CodingContextMode, CodingPromptParts, EditFormatFamily,
    GitStatusSummary, INTERACTIVE_CODING_PLATFORMS, NON_CODING_SKILL_CATEGORIES, PostureKind,
    ProjectFacts, RuntimeMode, WORKSPACE_BLOCK_HEADER, build_coding_workspace_block,
    build_coding_workspace_block_in, detect_project_facts, is_coding_context, model_edit_family,
    parse_coding_instructions, parse_git_status_porcelain, persisted_workspace_block,
    resolve_runtime_mode,
};
pub use context_command::{
    CompressionStart, ContextChat, ContextPage, CountedAnswer, LiveContext, PromptCache,
    SavedContext, SessionTotals, WindowSource, context_answer, context_answer_in_terminal,
    context_answer_of_saved, estimate_of_messages,
};
pub use context_files::{
    CONTEXT_FILE_MAX_CHARS, CONTEXT_TRUNCATE_HEAD_RATIO, CONTEXT_TRUNCATE_TAIL_RATIO,
    ContextBreakdown, ContextCandidate, ContextCategory, ContextFileSource, ContextFileStatus,
    ContextFilesResult, ContextKind, ContextLoadOptions, DEFAULT_READ_TIMEOUT_SECS, TextReader,
    build_context_files_prompt, compute_context_breakdown, containment_root, credential_store_dirs,
    discover_context_files, dynamic_context_file_max_chars, effective_context_file_max_chars,
    find_git_root, find_hermes_md, is_nt_namespace_path, is_project_env_basename,
    is_read_blocked_path, list_context_file_sources, omitted_headings, read_text_with_arc_timeout,
    read_text_with_timeout, relpath, render_context_category_lines, render_context_file_lines,
    render_context_grid, resolved_hint_target, strip_yaml_frontmatter, truncate_content,
};
pub use env_probe::{
    EnvironmentProbeCache, REMOTE_TERMINAL_BACKENDS, ToolchainSnapshot, format_probe_line,
    is_remote_backend, parse_pip_python_version, probe_local_toolchain,
};
pub use environment::{
    EnvironmentHintsInput, RUNTIME_ENVIRONMENT_END, RUNTIME_ENVIRONMENT_HEADING,
    WINDOWS_BASH_SHELL_HINT, WSL_ENVIRONMENT_HINT, backend_fallback_description, bot_screen_note,
    build_environment_hints, detect_host_label, detect_is_wsl, format_backend_probe_output,
    frame_runtime_environment, resolve_embedder_environment_hint,
};
pub use guidance::{
    DESKTOP_REPLY_HINT, DEVELOPER_ROLE_MODELS, EXECUTION_GUIDANCE_MODELS,
    GOOGLE_MODEL_OPERATIONAL_GUIDANCE, HERMES_AGENT_HELP_GUIDANCE,
    HERMES_AGENT_HELP_GUIDANCE_NO_SKILLS, ModelGate, OPENAI_MODEL_EXECUTION_GUIDANCE,
    PARALLEL_TOOL_CALL_GUIDANCE, PlatformHintContext, PlatformHintOverride,
    SESSION_SEARCH_GUIDANCE, SKILLS_GUIDANCE, STEER_CHANNEL_NOTE, STEER_MARKER_CLOSE,
    STEER_MARKER_OPEN, TASK_COMPLETION_GUIDANCE, TELEGRAM_RICH_MESSAGES_HINT,
    TOOL_USE_ENFORCEMENT_GUIDANCE, TOOL_USE_ENFORCEMENT_MODELS, TUI_EMBEDDED_PANE_CLARIFIER,
    build_memory_guidance, builtin_platform_hint, execution_guidance_text, format_steer_marker,
    has_telegram_rich_messages, is_truthy_env, parse_platform_hint_overrides,
    plugin_platform_hints, resolve_full_platform_hint, resolve_platform_hint, tool_guidance_block,
    uses_developer_role,
};
pub use personality::{
    BUILTIN_PERSONALITIES, NEUTRAL_PERSONALITY_NAMES, PersonalityAnswer, UnknownPersonalityError,
    active_personality_name, apply_ephemeral_and_prefill, available_personalities,
    combine_effective_system_prompt, describe_personality, load_prefill_messages,
    normalize_personality_name, persist_personality, personality_answer, prompt_text,
    render_personality_list, render_personality_prompt, resolve_ephemeral_system_prompt,
    resolve_ephemeral_system_prompt_with_env, resolve_personality, resolve_prefill_messages_file,
};
pub use prompt_size::{
    PromptSizeBreakdown, PromptSizeInput, SkillBreakdownEntry, TextSize, ToolSchemasSize,
    ToolsetBreakdownEntry, compute_prompt_breakdown, compute_skills_breakdown,
    compute_toolsets_breakdown, render_breakdown,
};
pub use refresh::{
    PromptTurnResolution, RebuildReason, RuntimeIdentity, SESSION_EPOCH_KEY, SessionPromptCache,
    StoredSessionPrompt, build_surface_switch_note, identity_line_value, last_announced_surface,
    runtime_host_value, split_runtime_boundary, stored_prompt_matches_runtime,
};
pub use soul::{
    DEFAULT_AGENT_IDENTITY, DEFAULT_SOUL_MD, LoadedSoul, ensure_default_soul_md,
    is_legacy_template_soul, is_soul_user_authored, load_soul_md, strip_legacy_protocol,
};
pub use subdirectory_hints::SubdirectoryHints;
pub use system_prompt::{
    AssembledPrompt, PromptBuildInput, PromptTiers, active_profile_line, build_system_prompt,
    build_system_prompt_with_reader, format_zone_bits, parse_session_id_timestamp,
    profile_name_for_home, render_timestamp_line, resolve_session_start,
};
pub use threats::{
    MAX_SCAN_CHARS, ThreatScope, first_threat_message, is_invisible_threat_char,
    mask_negated_forget, scan_context_content, scan_for_threats,
};
pub use tokens::{
    CHARS_PER_TOKEN, estimate_tokens_rough, format_commas, format_kb, python_json_dumps,
    python_repr,
};
