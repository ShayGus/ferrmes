//! The columns that each Hermes release gave to the tables of the chats, from the first release on.
//!
//! An upgrade puts each new column at the end of a table, but a new table has it where its declaration has it. So the
//! order of the columns tells which releases opened a file. The list is `_schema_history.py` of Hermes (MIT, see
//! `test-kit/HERMES-LICENSE`).

use Edit::{Add, Remove};

/// What one release changed in the declaration of a table.
pub(super) enum Edit {
    /// The column, and the one before it.
    Add(&'static str, &'static str),
    Remove(&'static str),
}

pub(super) struct History {
    pub(super) first: &'static [&'static str],
    pub(super) releases: &'static [&'static [Edit]],
}

pub(super) const SESSIONS: History = History {
    first: &[
        "id",
        "source",
        "user_id",
        "model",
        "model_config",
        "system_prompt",
        "parent_session_id",
        "started_at",
        "ended_at",
        "end_reason",
        "message_count",
        "tool_call_count",
        "input_tokens",
        "output_tokens",
    ],
    releases: &[
        &[Add("title", "output_tokens")],
        &[
            Add("cache_read_tokens", "output_tokens"),
            Add("cache_write_tokens", "cache_read_tokens"),
            Add("reasoning_tokens", "cache_write_tokens"),
            Add("billing_provider", "reasoning_tokens"),
            Add("billing_base_url", "billing_provider"),
            Add("billing_mode", "billing_base_url"),
            Add("estimated_cost_usd", "billing_mode"),
            Add("actual_cost_usd", "estimated_cost_usd"),
            Add("cost_status", "actual_cost_usd"),
            Add("cost_source", "cost_status"),
            Add("pricing_version", "cost_source"),
        ],
        &[Add("api_call_count", "title")],
        &[
            Add("handoff_pending", "api_call_count"),
            Add("handoff_platform", "handoff_pending"),
        ],
        &[
            Remove("handoff_pending"),
            Add("handoff_state", "api_call_count"),
            Add("handoff_error", "handoff_platform"),
        ],
        &[Add("cwd", "reasoning_tokens")],
        &[Add("rewind_count", "handoff_error")],
        &[Add("archived", "rewind_count")],
        &[Add("git_branch", "cwd"), Add("git_repo_root", "git_branch")],
        &[
            Add("session_key", "user_id"),
            Add("chat_id", "session_key"),
            Add("chat_type", "chat_id"),
            Add("thread_id", "chat_type"),
        ],
        &[
            Add("compression_failure_cooldown_until", "handoff_error"),
            Add(
                "compression_failure_error",
                "compression_failure_cooldown_until",
            ),
        ],
        &[
            Add("display_name", "thread_id"),
            Add("origin_json", "display_name"),
            Add("expiry_finalized", "origin_json"),
        ],
        &[Add(
            "compression_fallback_streak",
            "compression_failure_error",
        )],
        &[Add("profile_name", "compression_fallback_streak")],
        &[Add(
            "compression_ineffective_count",
            "compression_fallback_streak",
        )],
        &[Add("pinned", "archived")],
        &[
            Add("last_activity_at", "title"),
            Add("last_activity_description", "last_activity_at"),
            Add("last_activity_provenance", "last_activity_description"),
        ],
        &[
            Remove("last_activity_at"),
            Remove("last_activity_description"),
            Remove("last_activity_provenance"),
        ],
        &[
            Add("last_activity_at", "title"),
            Add("last_activity_description", "last_activity_at"),
            Add("last_activity_provenance", "last_activity_description"),
        ],
        &[Add("system_prompt_hash", "system_prompt")],
        &[Add("last_read_at", "pinned")],
        &[Add("title_source", "title")],
        &[Add("hidden", "pinned")],
        &[Add("git_metadata_generation", "git_repo_root")],
        &[Add(
            "compression_recovery_deadline",
            "compression_ineffective_count",
        )],
        &[Add("tool_names", "last_read_at")],
        &[Add("transport_profile", "profile_name")],
        &[Add(
            "compression_overload_streak",
            "compression_recovery_deadline",
        )],
        &[Add("created_source", "source")],
        &[Add("auto_archived", "archived")],
        &[
            Add("runtime_revision", "id"),
            Add("runtime_generation", "runtime_revision"),
        ],
        &[Add("transcript_revision", "tool_names")],
        &[Add("prompt_cache_clock", "transcript_revision")],
        &[Add("project_id", "prompt_cache_clock")],
    ],
};

pub(super) const MESSAGES: History = History {
    first: &[
        "id",
        "session_id",
        "role",
        "content",
        "tool_call_id",
        "tool_calls",
        "tool_name",
        "timestamp",
        "token_count",
    ],
    releases: &[
        &[Add("finish_reason", "token_count")],
        &[
            Add("reasoning", "finish_reason"),
            Add("reasoning_details", "reasoning"),
            Add("codex_reasoning_items", "reasoning_details"),
        ],
        &[Add("reasoning_content", "reasoning")],
        &[Add("codex_message_items", "codex_reasoning_items")],
        &[Add("platform_message_id", "codex_message_items")],
        &[Add("observed", "platform_message_id")],
        &[Add("active", "observed")],
        &[Add("anthropic_content_blocks", "reasoning_details")],
        &[Remove("anthropic_content_blocks")],
        &[Add("compacted", "active")],
        &[Add("effect_disposition", "tool_name")],
        &[Add("api_content", "compacted")],
        &[
            Add("display_kind", "api_content"),
            Add("display_metadata", "display_kind"),
        ],
        &[Add("_compressed_summary", "observed")],
        &[
            Add("display_identity", "display_metadata"),
            Add("display_order", "display_identity"),
        ],
        &[
            Add("message_uid", "display_order"),
            Add("absorbed_message_uids", "message_uid"),
            Add("tool_call_uids", "absorbed_message_uids"),
            Add("tool_call_uid", "tool_call_uids"),
        ],
    ],
};

pub(super) const USAGE: History = History {
    first: &[
        "session_id",
        "model",
        "billing_provider",
        "billing_base_url",
        "api_call_count",
        "input_tokens",
        "output_tokens",
        "cache_read_tokens",
        "cache_write_tokens",
        "reasoning_tokens",
        "estimated_cost_usd",
        "first_seen",
        "last_seen",
    ],
    releases: &[
        &[
            Add("billing_mode", "billing_base_url"),
            Add("actual_cost_usd", "estimated_cost_usd"),
            Add("cost_status", "actual_cost_usd"),
            Add("cost_source", "cost_status"),
        ],
        &[Add("task", "billing_mode")],
    ],
};
