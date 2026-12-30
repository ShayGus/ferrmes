//! Session prompt caching, runtime identity validation, surface switches, and refresh epochs.
//!
//! Ported from `agent/prompt_refresh.py`, `agent/surface_switch.py`, `agent/conversation_loop.py`
//! (`_restore_or_build_system_prompt`, `_stored_prompt_matches_runtime`), and
//! `agent/system_prompt.py` (`invalidate_system_prompt`, `reconstruct_static_prefix`)
//! of Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

use std::path::Path;

use crate::{
    coding_context::persisted_workspace_block,
    environment::{
        LEGACY_RUNTIME_ENVIRONMENT_END, LEGACY_RUNTIME_ENVIRONMENT_HEADING,
        RUNTIME_ENVIRONMENT_END, RUNTIME_ENVIRONMENT_HEADING,
    },
    guidance::{PlatformHintContext, resolve_full_platform_hint},
    system_prompt::{PromptBuildInput, build_system_prompt},
};

/// Key in `sessions.model_config` recording the refresh epoch satisfied by the stored prompt.
pub const SESSION_EPOCH_KEY: &str = "prompt_refresh_epoch";

const SURFACE_SWITCH_NOTE_PREFIX: &str =
    "[System: This conversation is now being answered on a different interface: ";
const SURFACE_NAME_END: &str = " — any earlier interface guidance";

/// Split a persisted prompt into `(identity, runtime_marker, runtime)` using the renderer-owned
/// runtime boundary delimiters (`agent/surface_switch.py::split_runtime_boundary`).
#[must_use]
pub fn split_runtime_boundary(prompt: &str) -> (&str, &str, &str) {
    // Accept both ferrmes and legacy Hermes v1.0.8 runtime boundary delimiters on read so
    // persisted Hermes sessions continue to detect model/provider/surface changes.
    for (heading, end) in [
        (RUNTIME_ENVIRONMENT_HEADING, RUNTIME_ENVIRONMENT_END),
        (
            LEGACY_RUNTIME_ENVIRONMENT_HEADING,
            LEGACY_RUNTIME_ENVIRONMENT_END,
        ),
    ] {
        if !prompt.ends_with(end) {
            continue;
        }
        let marker = format!("\n\n{heading}\n\n");
        if let Some(pos) = prompt.rfind(&marker) {
            let identity = &prompt[..pos];
            let runtime_marker = &prompt[pos..pos + marker.len()];
            let runtime = &prompt[pos + marker.len()..];
            return (identity, runtime_marker, runtime);
        }
    }
    (prompt, "", "")
}

/// Extract `Label: value` from the host lines of a persisted prompt (`Current working directory`),
/// ignoring decoys in project/memory/embedder text (`agent/surface_switch.py::runtime_host_value`).
#[must_use]
pub fn runtime_host_value(prompt: &str, label: &str) -> String {
    let (_identity, runtime_marker, runtime) = split_runtime_boundary(prompt);
    let prefix = format!("{label}:");
    let source = if runtime_marker.is_empty() {
        prompt
    } else {
        runtime
            .split_once("\n\n")
            .map_or(runtime, |(first, _)| first)
    };
    let lines: Vec<&str> = source.lines().collect();
    for (idx, line) in lines.iter().enumerate() {
        if line.starts_with("User home directory:") {
            let end = (idx + 4).min(lines.len());
            for candidate in &lines[idx + 1..end] {
                if let Some(rest) = candidate.strip_prefix(&prefix) {
                    return rest.trim().to_owned();
                }
            }
        }
    }
    String::new()
}

/// Extract `Label: value` from the trailer paragraph ending the identity portion of a persisted
/// prompt (`agent/surface_switch.py::identity_line_value`).
#[must_use]
pub fn identity_line_value(prompt: &str, label: &str) -> String {
    let prefix = format!("{label}:");
    let (identity, _, _) = split_runtime_boundary(prompt);
    let trailer = identity
        .rsplit_once("\n\n")
        .map_or(identity, |(_, tail)| tail);
    let mut matched = None;
    for line in trailer.lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            matched = Some(rest.trim().to_owned());
        }
    }
    matched.unwrap_or_default()
}

/// Current runtime identity compared against a persisted prompt.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuntimeIdentity<'a> {
    pub model: &'a str,
    pub provider: &'a str,
    pub session_id: &'a str,
    pub pass_session_id: bool,
    pub cwd: Option<&'a str>,
}

/// Return `true` when `prompt`'s persisted runtime identity lines still match `runtime`
/// (`agent/conversation_loop.py::_stored_prompt_matches_runtime`).
///
/// `Platform:` is intentionally NOT checked: a surface switch keeps the cached prompt bytes
/// and delivers a one-shot turn note instead.
#[must_use]
pub fn stored_prompt_matches_runtime(prompt: &str, runtime: &RuntimeIdentity<'_>) -> bool {
    for (label, current) in [("Model", runtime.model), ("Provider", runtime.provider)] {
        let stored = identity_line_value(prompt, label);
        if !stored.is_empty() && stored != current.trim() {
            return false;
        }
    }
    let stored_sid = identity_line_value(prompt, "Session ID");
    if !stored_sid.is_empty() && runtime.pass_session_id && stored_sid != runtime.session_id {
        return false;
    }
    let stored_cwd = runtime_host_value(prompt, "Current working directory");
    if !stored_cwd.is_empty()
        && let Some(current_cwd) = runtime.cwd
        && stored_cwd != current_cwd
    {
        return false;
    }
    true
}

/// Extract the newest surface named by a previous switch note in the transcript (`""` if none).
#[must_use]
pub fn last_announced_surface(user_message_texts: &[&str]) -> String {
    for text in user_message_texts.iter().rev() {
        if let Some((_, tail)) = text.rsplit_once(SURFACE_SWITCH_NOTE_PREFIX) {
            let name = tail
                .split_once(SURFACE_NAME_END)
                .map_or(tail, |(before, _)| before);
            return name.trim().to_owned();
        }
    }
    String::new()
}

/// Build the one-shot surface-switch note when the active surface differs from what the model
/// was last told (`agent/surface_switch.py::stage_surface_switch_note`).
#[must_use]
pub fn build_surface_switch_note(
    prompt: &str,
    current_surface: &str,
    prior_user_texts: &[&str],
    hint_ctx: &PlatformHintContext<'_>,
) -> Option<String> {
    let current = current_surface.trim();
    if current.is_empty() {
        return None;
    }
    let described = identity_line_value(prompt, "Platform");
    let announced = last_announced_surface(prior_user_texts);
    let told = if announced.is_empty() {
        described.as_str()
    } else {
        announced.as_str()
    };
    if told.is_empty() || told == current {
        return None;
    }
    let hint = if described == current {
        String::new()
    } else {
        let mut ctx = hint_ctx.clone();
        ctx.reply_surface = Some(current);
        resolve_full_platform_hint(&ctx)
    };
    let where_text = if hint.is_empty() {
        "the interface section in the system prompt above"
    } else {
        "the guidance below"
    };
    let note = format!(
        "{SURFACE_SWITCH_NOTE_PREFIX}{current}{SURFACE_NAME_END} in this conversation is \
         superseded — follow {where_text} for formatting, file delivery and any interface-specific \
         capability.]"
    );
    if hint.is_empty() {
        Some(note)
    } else {
        Some(format!("{note}\n{hint}"))
    }
}

/// Persisted prompt record loaded from `state.db` for a continuing session.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredSessionPrompt {
    /// Stored `sessions.system_prompt` value (may be `None` or empty).
    pub system_prompt: Option<String>,
    /// Applied `prompt_refresh_epoch` stored in `sessions.model_config` (0 if absent).
    pub applied_refresh_epoch: i64,
}

/// Result of resolving a session's system prompt for a turn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PromptTurnResolution {
    /// Exact cached system prompt bytes to send (before ephemeral overlays).
    pub system_prompt: String,
    /// Reconstructed or freshly built `stable` prefix when prompt caching is enabled and aligned.
    pub static_prefix: Option<String>,
    /// True when the prompt was freshly built or rebuilt this turn (caller should persist it).
    pub rebuilt: bool,
    /// Reason for rebuild, if `rebuilt` is true.
    pub rebuild_reason: Option<RebuildReason>,
    /// Refresh epoch satisfied by `system_prompt` (persist to `model_config[SESSION_EPOCH_KEY]` if > 0).
    pub satisfied_refresh_epoch: i64,
    /// Optional one-shot surface-switch note to attach to the current turn's user message.
    pub surface_switch_note: Option<String>,
    /// Truncation warnings emitted during build (empty when restored verbatim).
    pub warnings: Vec<String>,
}

/// Why a prompt was built or rebuilt on this turn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RebuildReason {
    NewSession,
    StoredMissingOrEmpty,
    StaleRuntime,
    OperatorRefresh,
    Invalidated,
}

/// Per-session prompt cache maintaining byte-stability across turns, workspace snapshot
/// pinning, static-prefix reconstruction memoization, and operator refresh epochs.
#[derive(Clone, Debug, Default)]
pub struct SessionPromptCache {
    cached_prompt: Option<String>,
    cached_static: Option<String>,
    static_rebuild_failed_for: Option<String>,
    prompt_refresh_epoch: Option<i64>,
    frozen_workspace_snapshot: Option<(String, String)>,
}

impl SessionPromptCache {
    /// Create an empty cache for a session.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Currently cached system prompt, if built or restored.
    #[must_use]
    pub fn cached_prompt(&self) -> Option<&str> {
        self.cached_prompt.as_deref()
    }

    /// Currently cached `stable` prefix for prompt caching breakpoints, if known.
    #[must_use]
    pub fn cached_static(&self) -> Option<&str> {
        self.cached_static.as_deref()
    }

    /// Refresh epoch currently satisfied by the cached prompt.
    #[must_use]
    pub const fn applied_refresh_epoch(&self) -> Option<i64> {
        self.prompt_refresh_epoch
    }

    /// Invalidate the cached system prompt (called after context compression or manual refresh).
    ///
    /// Keeps the frozen workspace snapshot pinned to the session's cwd so compaction rebuilds
    /// replay the session-start git snapshot instead of drifting on repo movement.
    pub fn invalidate(&mut self) {
        self.cached_prompt = None;
        self.cached_static = None;
    }

    /// Reset all session state including workspace snapshot pin (session boundary: `/new`, `/reset`).
    pub fn reset_session(&mut self) {
        self.cached_prompt = None;
        self.cached_static = None;
        self.static_rebuild_failed_for = None;
        self.prompt_refresh_epoch = None;
        self.frozen_workspace_snapshot = None;
    }

    /// Seed the workspace pin from an already-persisted session prompt if it was captured for `cwd`.
    pub fn seed_workspace_pin(&mut self, stored_prompt: &str, cwd: &Path) {
        if self.frozen_workspace_snapshot.is_some() || stored_prompt.is_empty() {
            return;
        }
        let key = cwd.to_string_lossy().into_owned();
        let stored_cwd = runtime_host_value(stored_prompt, "Current working directory");
        if !stored_cwd.is_empty() && stored_cwd != key {
            return;
        }
        if let Some(block) = persisted_workspace_block(stored_prompt, cwd)
            && !block.is_empty()
        {
            self.frozen_workspace_snapshot = Some((key, block.to_owned()));
        }
    }

    /// Reconstruct `cached_static` for a restored prompt (`agent/system_prompt.py::reconstruct_static_prefix`).
    ///
    /// Uses the rebuilt `stable` tier ONLY when the stored prompt literally starts with it;
    /// memoizes failures per stored prompt so hot retry loops do not repeat disk I/O.
    pub fn reconstruct_static_prefix(
        &mut self,
        use_prompt_caching: bool,
        input: &PromptBuildInput,
    ) {
        if !use_prompt_caching {
            return;
        }
        let Some(stored) = self.cached_prompt.as_deref() else {
            return;
        };
        if stored.is_empty() {
            return;
        }
        if let Some(existing) = self.cached_static.as_deref()
            && !existing.is_empty()
            && stored.starts_with(existing)
        {
            return;
        }
        if self.static_rebuild_failed_for.as_deref() == Some(stored) {
            return;
        }
        let rebuilt = build_system_prompt(input);
        let static_tier = rebuilt.tiers.stable;
        if !static_tier.is_empty() && stored.starts_with(&static_tier) {
            self.cached_static = Some(static_tier);
            self.static_rebuild_failed_for = None;
        } else {
            self.cached_static = None;
            self.static_rebuild_failed_for = Some(stored.to_owned());
        }
    }

    /// Restore a stored prompt verbatim or rebuild when new, missing, stale, invalidated, or
    /// superseded by `requested_refresh_epoch`.
    pub fn restore_or_build(
        &mut self,
        input: &PromptBuildInput,
        has_conversation_history: bool,
        stored: Option<&StoredSessionPrompt>,
        requested_refresh_epoch: i64,
        use_prompt_caching: bool,
        prior_user_texts: &[&str],
    ) -> PromptTurnResolution {
        let hint_ctx = PlatformHintContext {
            platform: &input.platform,
            reply_surface: None,
            overrides: &input.platform_hint_overrides,
            plugin_hints: &input.plugin_platform_hints,
            telegram_rich_messages: input.telegram_rich_messages,
            desktop_terminal: input.desktop_terminal,
            cron_deliver_platform: input.cron_deliver_platform.as_deref(),
        };

        // 1. Warm in-memory prompt already present: check for an operator refresh request.
        if let Some(warm) = self.cached_prompt.clone() {
            if has_conversation_history
                && let Some(seen) = self.prompt_refresh_epoch
                && requested_refresh_epoch > seen
            {
                return self.rebuild_prompt(
                    input,
                    requested_refresh_epoch,
                    RebuildReason::OperatorRefresh,
                    prior_user_texts,
                    &hint_ctx,
                );
            }
            let current_surface = input.reply_surface.as_deref().unwrap_or(&input.platform);
            let switch_note =
                build_surface_switch_note(&warm, current_surface, prior_user_texts, &hint_ctx);
            return PromptTurnResolution {
                system_prompt: warm,
                static_prefix: self.cached_static.clone(),
                rebuilt: false,
                rebuild_reason: None,
                satisfied_refresh_epoch: self.prompt_refresh_epoch.unwrap_or(0),
                surface_switch_note: switch_note,
                warnings: Vec::new(),
            };
        }

        // 2. Cold restore from persisted session row when conversation history exists.
        if has_conversation_history
            && let Some(row) = stored
            && let Some(raw_stored) = row.system_prompt.as_deref().filter(|s| !s.is_empty())
        {
            return self.restore_from_stored(
                input,
                raw_stored,
                row.applied_refresh_epoch,
                requested_refresh_epoch,
                use_prompt_caching,
                prior_user_texts,
                &hint_ctx,
            );
        }

        let reason = if has_conversation_history {
            if stored.is_some() {
                RebuildReason::StoredMissingOrEmpty
            } else {
                RebuildReason::Invalidated
            }
        } else {
            RebuildReason::NewSession
        };

        self.rebuild_prompt(
            input,
            requested_refresh_epoch,
            reason,
            prior_user_texts,
            &hint_ctx,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "internal helper carrying restore parameters from restore_or_build"
    )]
    fn restore_from_stored(
        &mut self,
        input: &PromptBuildInput,
        raw_stored: &str,
        applied_refresh_epoch: i64,
        requested_refresh_epoch: i64,
        use_prompt_caching: bool,
        prior_user_texts: &[&str],
        hint_ctx: &PlatformHintContext<'_>,
    ) -> PromptTurnResolution {
        let current_cwd = input
            .environment
            .as_ref()
            .and_then(|e| e.cwd.as_deref())
            .or(input.context_cwd.as_deref())
            .map(|p| p.to_string_lossy().into_owned());
        let runtime = RuntimeIdentity {
            model: &input.model,
            provider: &input.provider,
            session_id: &input.session_id,
            pass_session_id: input.pass_session_id,
            cwd: current_cwd.as_deref(),
        };

        if !stored_prompt_matches_runtime(raw_stored, &runtime) {
            return self.rebuild_prompt(
                input,
                requested_refresh_epoch,
                RebuildReason::StaleRuntime,
                prior_user_texts,
                hint_ctx,
            );
        }

        if let Some(cwd_path) = input.coding_cwd.as_deref().or(input.context_cwd.as_deref()) {
            self.seed_workspace_pin(raw_stored, cwd_path);
        }

        if requested_refresh_epoch > 0 && applied_refresh_epoch < requested_refresh_epoch {
            return self.rebuild_prompt(
                input,
                requested_refresh_epoch,
                RebuildReason::OperatorRefresh,
                prior_user_texts,
                hint_ctx,
            );
        }

        self.cached_prompt = Some(raw_stored.to_owned());
        self.prompt_refresh_epoch = Some(requested_refresh_epoch);
        self.reconstruct_static_prefix(use_prompt_caching, input);
        let current_surface = input.reply_surface.as_deref().unwrap_or(&input.platform);
        let switch_note =
            build_surface_switch_note(raw_stored, current_surface, prior_user_texts, hint_ctx);
        PromptTurnResolution {
            system_prompt: raw_stored.to_owned(),
            static_prefix: self.cached_static.clone(),
            rebuilt: false,
            rebuild_reason: None,
            satisfied_refresh_epoch: requested_refresh_epoch,
            surface_switch_note: switch_note,
            warnings: Vec::new(),
        }
    }

    fn rebuild_prompt(
        &mut self,
        input: &PromptBuildInput,
        refresh_epoch: i64,
        reason: RebuildReason,
        prior_user_texts: &[&str],
        hint_ctx: &PlatformHintContext<'_>,
    ) -> PromptTurnResolution {
        let mut effective_input = input.clone();
        if effective_input.pinned_workspace_block.is_none()
            && let Some(cwd_path) = effective_input
                .coding_cwd
                .as_deref()
                .or(effective_input.context_cwd.as_deref())
                .or_else(|| {
                    effective_input
                        .environment
                        .as_ref()
                        .and_then(|e| e.cwd.as_deref())
                })
        {
            let key = cwd_path.to_string_lossy().into_owned();
            if let Some((pinned_key, block)) = &self.frozen_workspace_snapshot
                && pinned_key == &key
            {
                effective_input.pinned_workspace_block = Some(block.clone());
            }
        }

        let built = build_system_prompt(&effective_input);
        if effective_input.pinned_workspace_block.is_none()
            && let Some(cwd_path) = effective_input
                .coding_cwd
                .as_deref()
                .or(effective_input.context_cwd.as_deref())
                .or_else(|| {
                    effective_input
                        .environment
                        .as_ref()
                        .and_then(|e| e.cwd.as_deref())
                })
        {
            let key = cwd_path.to_string_lossy().into_owned();
            let block = built.captured_workspace_block.unwrap_or_default();
            self.frozen_workspace_snapshot = Some((key, block));
        }

        let current_surface = input.reply_surface.as_deref().unwrap_or(&input.platform);
        let switch_note =
            build_surface_switch_note(&built.full, current_surface, prior_user_texts, hint_ctx);
        self.cached_prompt = Some(built.full.clone());
        self.cached_static = Some(built.tiers.stable.clone());
        self.static_rebuild_failed_for = None;
        self.prompt_refresh_epoch = Some(refresh_epoch);

        PromptTurnResolution {
            system_prompt: built.full,
            static_prefix: Some(built.tiers.stable),
            rebuilt: true,
            rebuild_reason: Some(reason),
            satisfied_refresh_epoch: refresh_epoch,
            surface_switch_note: switch_note,
            warnings: built.warnings,
        }
    }
}
