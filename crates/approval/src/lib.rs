//! Permissions, dangerous-command detection, and approval gates.
//!
//! Ported from Hermes Agent v1.0.8 `approval/`, `approval/detection/`,
//! `agent/runtime_self_protection.py`, and `tools/builtin/files/guards.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

pub mod approval_actor;
pub mod commands;
pub mod config;
pub mod detection;
mod file_safety;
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
pub mod yolo;

pub use approval_actor::{
    AnswerPolicy, Answerer, SamePrincipal, SlashAccessPolicy, answer_refusal, command_refusal,
    may_answer,
};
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
pub use floors::{
    DenyRules, FloorBlock, POLICY_UNVERIFIED_DESCRIPTION, command_matches_permanent_allowlist,
    hardline_block_result, has_allowlist_shell_operator, match_user_deny_rule,
    matching_permanent_allowlist_entry, save_blocked_payload, sudo_stdin_block_result,
    user_deny_block_result,
};
pub use gate::{
    ActionGateRequest, AllowlistSaver, ApprovalDecision, ApprovalState, GatewayNotifyCb,
    GuardParams, SettleObserver, check_all_command_guards, request_tool_approval,
    run_approval_gate, should_skip_container_guards, user_summary,
};
pub use pending::{
    PendingPrompts, PromptAnswer, PromptRefusal, PromptUpdate, reconcile_prompts_at_boot,
};
pub use prompt::{
    ApprovalChoice, ApprovalPrompter, CONSENT_ANSWERS, GatewayApprovalRequest, GatewayDecision,
    PromptAuthority, PromptRequest, canonical_approval_choice, identity_digest,
    parse_canonical_choice, redact_approval_display, same_answerers,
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
pub use yolo::{
    apply_launch_yolo, restore_gateway_yolo, restore_session_yolo, toggle_session_yolo,
    with_session_yolo,
};
