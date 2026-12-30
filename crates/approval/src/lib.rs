//! Permissions, dangerous-command detection, approval gates, and sensitive file write guards.
//!
//! Ported from Hermes Agent v1.0.8 `approval/`, `approval/detection/`, `tools/write_approval.py`,
//! `agent/file_safety.py`, `agent/runtime_self_protection.py`, and `tools/builtin/files/guards.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

pub mod approval_actor;
pub mod commands;
pub mod config;
pub mod detection;
pub mod file_safety;
pub mod floors;
pub mod fnmatch;
pub mod gate;
mod homes;
pub mod pending;
pub mod prompt;
pub mod provenance;
pub mod python_path;
mod re;
pub mod smart;
pub mod threat_patterns;
pub mod tool_gate;
pub mod write_approval;
pub mod yolo;

pub use approval_actor::{AnswerPolicy, Answerer, SamePrincipal, SlashAccessPolicy, may_answer};
pub use config::{
    ApprovalConfig, ApprovalContext, ApprovalMode, ApprovalTransport, BinaryApprovalMode,
    DEFAULT_APPROVAL_TIMEOUT_S, DEFAULT_DENIAL_BREAKER_THRESHOLD, MAX_SAFE_TIMEOUT_S,
    UnattendedTurnOrigin, format_approval_window, format_timeout_notice,
    normalize_approval_mode_str, normalize_approval_mode_yaml, parse_binary_mode_str,
    parse_binary_mode_yaml, raw_config_may_declare_deny,
};
pub use detection::{
    CONTENT_RULE_DESCRIPTIONS, CREDENTIAL_UPLOAD_DESCRIPTION, DEV_TCP_REDIRECT_DESCRIPTION,
    DOWNLOAD_THEN_RUN_DESCRIPTION, DetectionEnv, FALLBACK_MATCH_SUFFIX,
    GATEWAY_LIFECYCLE_SPLICE_DESCRIPTION, GH_API_WRITE_DESCRIPTION, GH_PR_MERGE_DESCRIPTION,
    GH_RELEASE_DESCRIPTION, GH_RELEASE_EDIT_DESCRIPTION, GIT_PUSH_ALL_DESCRIPTION,
    GIT_PUSH_DEFAULT_BRANCH_DESCRIPTION, INVISIBLE_UNICODE_DESCRIPTION, MALFORMED_EXEC_DESCRIPTION,
    OSASCRIPT_OPAQUE_DESCRIPTION, OSASCRIPT_RISKY_DESCRIPTION, OsFamily, PARSER_LIMIT_DESCRIPTION,
    PIPE_REMOTE_TO_SHELL_DESCRIPTION, PS_PIPE_ALIAS_DESCRIPTION, SCAN_INCOMPLETE_DESCRIPTION,
    SHELL_RC_FILES, SMART_MANUAL_ONLY_DESCRIPTIONS, SSH_REMOTE_POWER_DESCRIPTION,
    SUDO_STDIN_DESCRIPTION, WMIC_SHADOW_DELETE_DESCRIPTION, approval_key_aliases,
    check_sudo_stdin_guard, detect_content_rule_keys, detect_dangerous_command,
    detect_hardline_command, detect_remote_writes, hardline_scan_incomplete,
    normalize_command_for_detection,
};
pub use file_safety::{
    CREDENTIAL_NAME_GLOBS, FileSafetyConfig, GOOGLE_WORKSPACE_CREDENTIAL_FILES,
    HOME_CREDENTIAL_DIRS, HOME_CREDENTIAL_FILES, PROTECTED_INSTRUCTION_BASENAMES, WriteDenialKind,
    check_approval_required_write, check_protected_instruction_write, check_sensitive_path,
    classify_write_denial, deny_key, deny_path_under, get_nt_namespace_error, get_read_block_error,
    get_write_denied_error, is_blocked_device_path, is_credential_name, is_nt_namespace_path,
    is_project_env_basename, is_pseudo_filesystem_write_path, is_write_approval_required,
    is_write_denied, local_drive_spelling, name_key, protected_instruction_reason,
    unicode_casefold, write_approval_key,
};
pub use floors::{
    DenyRules, FloorBlock, POLICY_UNVERIFIED_DESCRIPTION, command_matches_permanent_allowlist,
    hardline_block_result, has_allowlist_shell_operator, match_user_deny_rule,
    matching_permanent_allowlist_entry, save_blocked_payload, sudo_stdin_block_result,
    user_deny_block_result,
};
pub use gate::{
    ActionGateRequest, AllowlistSaver, ApprovalDecision, ApprovalState, GatewayNotifyCb,
    GuardParams, SettleObserver, check_all_command_guards, check_dangerous_command,
    check_preconfirmed_command_guards, request_tool_approval, run_approval_gate,
    should_skip_container_guards, user_summary,
};
pub use pending::{
    PendingPrompts, PromptAnswer, PromptRefusal, PromptUpdate, reconcile_prompts_at_boot,
};
pub use prompt::{
    ApprovalChoice, ApprovalPrompter, CONSENT_ANSWERS, GatewayApprovalRequest, GatewayDecision,
    PromptAuthority, PromptRequest, canonical_approval_choice, cli_choice_confirmation,
    format_cli_prompt, identity_digest, parse_canonical_choice, parse_cli_choice,
    redact_approval_display, same_answerers,
};
pub use provenance::{PreApprovalEntry, PreApprovalScope, preapproval_note};
pub use smart::{
    SYSTEM_PROMPT, SmartReviewRequest, SmartReviewer, SmartVerdict, build_smart_review_request,
    parse_smart_verdict, smart_approve, strip_line_comment, strip_shell_comments,
};
pub use threat_patterns::{
    MAX_SCAN_CHARS, ThreatScope, first_threat_message, is_invisible_threat_char,
    mask_negated_forget, scan_for_threats,
};
pub use tool_gate::{ConfigReader, ToolGate, ToolGateParts};
pub use write_approval::{
    CONFIG_KEY as WRITE_APPROVAL_CONFIG_KEY, GateDecision, PendingWriteRecord, WriteApprovalError,
    WriteGateContext, WriteOrigin, WriteSubsystem, discard_pending, evaluate_gate,
    frontmatter_description, get_pending, list_pending, normalize_enabled_str,
    normalize_enabled_yaml, pending_count, pending_dir, pending_path, skill_gist, stage_write,
    write_approval_enabled,
};
pub use yolo::{
    apply_launch_yolo, restore_gateway_yolo, restore_session_yolo, toggle_session_yolo,
    transfer_session_yolo, with_session_yolo,
};
