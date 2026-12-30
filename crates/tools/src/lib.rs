//! The tools of a chat, as Hermes Agent v1.0.8 runs them: the list of tools and toolsets, their schemas, the repair and
//! the check of the calls of a model, the run of the calls with their limits and guardrails, and the results in the chat.
//!
//! The tools themselves are in other crates. They implement [`ToolHandler`] and join a [`ToolRegistry`]. A turn gives the
//! answer of a model to [`ToolExecutor::run_tool_round`].
//!
//! Many texts and rules are copied from Hermes Agent v1.0.8 (MIT, see `test-kit/HERMES-LICENSE`).

pub mod approval;
pub mod arg_coercion;
pub mod arg_validation;
pub mod batch;
pub mod calls;
pub mod context;
pub mod display;
pub mod events;
pub mod executor;
pub mod failed_edits;
pub mod final_answer;
pub mod guardrails;
pub mod json_fmt;
pub mod persistence;
pub mod registry;
pub mod replay;
pub mod results;
pub mod schema_sanitizer;
pub mod schemas;
pub mod search_policy;
pub mod skill_lock;
pub mod spill_safety;
pub mod spillover;
pub mod toolset_validation;
pub mod toolsets;
pub mod traits;

pub use approval::{
    AllowAllApprovalGate, ApprovalDecision, ApprovalGate, ApprovalKind, ApprovalRequest,
    ApprovalScope, ApprovalSource, AuthorizationGate, Denial, DenyAllApprovalGate, EarlierApproval,
    HumanWaitClock, SerialApprovals,
};
pub use arg_coercion::{coerce_tool_args, coerce_tool_args_with_registry, schema_allows_null};
pub use arg_validation::{ArgCheckResult, check_tool_args, flag_unknown_args};
pub use batch::{
    BatchPlanPolicy, BatchSegment, BatchSegmentKind, DefaultBatchPlanPolicy, PatchShape,
    is_destructive_command, is_untrusted_tool, plan_tool_batch_segments, prune_native_tool_blocks,
    pruned_arguments_block, replace_native_tool_blocks, should_parallelize_tool_batch,
    sync_native_tool_ids, tool_output_risk, wrap_tool_result_output,
};
pub use calls::{
    IncomingToolCall, ToolValidationState, ToolValidationVerdict, VIDEO_READ_TOOL,
    ValidationErrorResult, ValidationLine, accepted_tool_names, arguments_text,
    canonical_tool_name, cap_delegate_task_calls, coalesce_tool_call_id, deduplicate_tool_calls,
    deterministic_call_id, fill_missing_call_ids, fold_tool_name, handle_function_call,
    invalid_name_results, invalid_tool_name_error_content, normalize_provider_tool_call_ids,
    parse_tool_arguments, repair_tool_call_arguments, repair_tool_call_name, suggest_tool_name,
    uniquify_tool_call_ids, validate_tool_calls,
};
pub use context::{
    ActiveModel, ApprovalMode, CallIds, FolderRules, Interrupt, PictureSupport, ThreatScan,
    ToolContext, WorkingDir,
};
pub use events::{
    ChannelEventSink, CompletedView, NoopEventSink, OutputRisk, RecordingEventSink, RiskLevel,
    StartedView, ToolEventSink, ToolLabel, ToolLabelKind, ToolLifecycleEvent,
};
pub use executor::{
    BatchOutcome, ExecutedToolResult, InlineToolRegistry, ToolExecutor, ToolExecutorConfig,
    ToolRound, ToolRoundEnd, ToolRoundVerdict, batch_deadline, deadline_with_floor,
    declared_deadline_floor, extend_tool_timeout,
};
pub use failed_edits::FailedEdits;
pub use final_answer::{
    DroppedCall, ExitFacts, ExitFailure, FinalAnswerRules, FinalAnswerSettings, NO_TURN_LIMIT,
    Next, SUMMARY_REQUEST, ThoughtsOnly, TurnAnswer, TurnEnd, exit_explanation,
    exit_reason_failure, explained_answer, failed_turn_notice, is_local_endpoint,
    limit_exit_reason, limit_notices, limit_summary, resolve_turn_limit, tools_may_have_run,
    without_limit_summary,
};
pub use guardrails::{
    GuardrailAction, IdenticalCallObservation, LoopCapConfig, ToolCallGuardrailConfig,
    ToolCallGuardrailController, ToolCallSignature, ToolGuardrailDecision, append_tool_result_note,
    append_toolguard_guidance, canonical_tool_args, is_stall_guard_repeatable,
    tool_may_have_side_effect, toolguard_controlled_halt_response, toolguard_note,
    toolguard_synthetic_result,
};
pub use persistence::{
    ChatChange, ChatLog, ChatWriter, INTERRUPTED_PLACEHOLDER, LoggedRow,
    close_interrupted_tool_sequence_json, closing_row, tool_calls_row, tool_result_row,
};
pub use registry::{
    CheckFn, Clock, DeadlineFloorFn, DynamicSchemaOverridesFn, RegistryError, ToolEntry,
    ToolRegistration, ToolRegistry, ToolsetAvailability, ToolsetRequirements,
    UnavailableToolsetInfo, bound_error_text, bound_json_error_result, tool_error,
    tool_error_with_extra, tool_result,
};
pub use results::{
    BudgetConfig, TurnToolResult, budget_for_context_window, build_persisted_message,
    classify_tool_failure, detect_tool_failure, enforce_turn_budget, expired_archive_fields,
    extract_persisted_path, file_mutation_result_landed, generate_preview, has_failure_marker,
    head_tail_split, hide_known_secrets, is_guardrail_refusal, is_rate_limited, is_truthy_value,
    maybe_persist_tool_result, pageable_archive_text, redact_tool_args_for_display,
    safe_result_filename, sanitize_tool_error, shape_failure_error, spill_tool_output,
    truncate_head_tail, truncation_notice,
};
pub use schema_sanitizer::{
    collapse_const_unions, normalize_type_array, resolve_local_schema_ref, sanitize_property_key,
    sanitize_tool_schemas, strip_nullable_unions, strip_pattern_and_format, strip_slash_enum,
    unrename_tool_args,
};
pub use schemas::{
    SchemaContext, ToolDefinitionsCache, apply_dynamic_schemas, get_tool_definitions,
};
pub use search_policy::SEARCH_PRUNE_DIR_NAMES;
pub use skill_lock::{
    AncestorScope, RECORD_REFUSAL, SkillLockState, UNLOCK_REFUSAL, discover_skill_dirs,
    extra_skill_dirs_from_config, locked_skill_names_strict, skill_dirs_from_config,
    skill_dirs_from_home, skill_dirs_from_yaml, skill_refusal, unreadable_record_refusal,
    usage_file_path,
};
pub use spillover::Archives;
pub use toolset_validation::{
    PLATFORMS, ToolsetFacts, is_known_platform_bundle, parse_platform_toolsets_value,
    platform_default_toolset, saved_toolset_resolver, toolset_allowed_for_platform,
    validate_platform_toolsets,
};
pub use toolsets::{
    CliSource, CliToolsetSelection, ToolsetDef, ToolsetInfo, ToolsetRequest, ToolsetResolver,
    ToolsetsRefusal, bundle_non_core_tools, enabled_mcp_server_names, get_all_toolsets,
    get_toolset, get_toolset_info, get_toolset_names, parse_cli_toolsets_flag,
    parse_config_string_list, prune_toolsets_stripped_by_disabled, resolve_toolset,
    select_tool_names, session_disabled_toolsets, session_platform_tool_drops, static_toolsets,
    validate_toolset,
};
pub use traits::{
    BoxFuture, SyncToolHandler, ToolError, ToolHandler, ToolOutput, ToolOutputLimits,
};
