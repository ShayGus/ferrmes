//! Pure per-turn tool-call loop guardrail controller.
//!
//! Ported from Hermes Agent v1.0.8 `agent/tool_guardrails.py` and `session_rules/recovery.py`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt::Write as _;

use ferrmes_types::python_text;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::{
    json_fmt::{
        canonical_json, json_loads, python_int, python_json, python_str, sha256_hex,
        sha256_hex_of_bytes, strip,
    },
    results::{
        GUARDRAIL_REFUSAL_KEY, detect_tool_failure, file_mutation_result_landed, is_rate_limited,
    },
    traits::ToolOutput,
};

/// Tools whose interrupted/dangling execution cannot mutate external or session state.
/// Matches `session_rules/recovery.py::NO_EFFECT_TOOL_NAMES`.
pub const NO_EFFECT_TOOL_NAMES: [&str; 16] = [
    "read_file",
    "search_files",
    "session_search",
    "skill_view",
    "skills_list",
    "web_extract",
    "web_search",
    "vision_analyze",
    "browser_snapshot",
    "browser_get_images",
    "browser_console",
    "read_terminal",
    "read_window_below",
    "kanban_show",
    "kanban_list",
    "kanban_attachments",
];

/// True when `tool_name` may have external or session side effects (unknown/plugin/MCP tools default true).
#[must_use]
pub fn tool_may_have_side_effect(tool_name: &str) -> bool {
    !NO_EFFECT_TOOL_NAMES.contains(&tool_name)
}

/// Default idempotent tool names monitored by the no-progress detector.
pub const IDEMPOTENT_TOOL_NAMES: [&str; 12] = [
    "read_file",
    "search_files",
    "web_search",
    "web_extract",
    "session_search",
    "skill_view",
    "skills_list",
    "browser_snapshot",
    "browser_console",
    "browser_get_images",
    "tool_search",
    "tool_describe",
];

/// Pollers exempt from the identical-call notice/steer.
pub const STALL_GUARD_REPEATABLE_TOOLS: [&str; 1] = ["process_manage"];
const STALL_GUARD_REPEATABLE_SUFFIXES: [&str; 2] = ["_get_result", "_poll"];
/// Nth consecutive identical `(tool, args, result)` call that fires the advisory notice.
pub const STALL_GUARD_IDENTICAL_CALL_THRESHOLD: usize = 3;
const STALL_GUARD_MAX_CYCLE_PERIOD: usize = 4;
const STALL_GUARD_CYCLE_HISTORY: usize = 64;
/// Minimum character count for replacing a byte-identical repeat with a reference stub.
pub const IDENTICAL_RESULT_STUB_MIN_CHARS: usize = 512;
const RESULT_STUB_ARGS_PREVIEW_CHARS: usize = 120;

/// Tools whose failures are normal diagnostic output (`same_tool_failure` never halts these).
pub const FAILURE_TOLERANT_TOOL_NAMES: [&str; 6] = [
    "terminal",
    "execute_code",
    "process_manage",
    "process",
    "browser_navigate",
    "web_extract",
];

/// Tools whose successful execution resets exact-failure streaks and no-progress counters.
pub const PROGRESS_RESET_TOOL_NAMES: [&str; 18] = [
    "write_file",
    "patch",
    "terminal",
    "execute_code",
    "browser_click",
    "browser_type",
    "browser_press",
    "browser_navigate",
    "process_manage",
    "process",
    "delegate_task",
    "send_message",
    "cronjob",
    "cronjob_manage",
    "todo",
    "todo_list",
    "memory",
    "skill_manage",
];

const READ_ONLY_ACTIONS: [&str; 13] = [
    "list", "status", "get", "show", "read", "view", "search", "poll", "wait", "log", "logs",
    "info", "describe",
];

const ATTENDED_PLATFORMS: [&str; 6] = ["cli", "tui", "desktop", "acp", "subagent", "api_server"];

/// Default per-turn caps on runaway-prone tools.
pub const DEFAULT_MAX_WEB_SEARCHES_PER_TURN: usize = 50;
pub const DEFAULT_MAX_SUBAGENTS_PER_TURN: usize = 50;

const IDENTIFIER_KEYS: [&str; 12] = [
    "id",
    "ids",
    "uuid",
    "guid",
    "url",
    "uri",
    "href",
    "link",
    "etag",
    "timestamp",
    "created",
    "updated",
];
const IDENTIFIER_KEY_SUFFIXES: [&str; 10] = [
    "_id", "_ids", "_url", "_uri", "_at", "_ts", "Id", "Ids", "Url", "At",
];

const STEER_CHANGE_COURSE: &str = "Repeating it will not change the outcome. Change your approach \
    (different arguments or a different tool) or answer the user with what you already have.";

/// True when `tool_name` is a poller exempt from identical-call loop notices.
#[must_use]
pub fn is_stall_guard_repeatable(tool_name: &str) -> bool {
    STALL_GUARD_REPEATABLE_TOOLS.contains(&tool_name)
        || STALL_GUARD_REPEATABLE_SUFFIXES
            .iter()
            .any(|sfx| tool_name.ends_with(sfx))
}

fn is_non_interactive_platform(platform: Option<&str>) -> bool {
    let Some(p) = platform.map(strip).filter(|s| !s.is_empty()) else {
        return false;
    };
    !ATTENDED_PLATFORMS.contains(&p.to_lowercase().as_str())
}

/// Per-turn hard ceilings on `web_search` calls and `delegate_task` subagent spawns (`0` disables).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoopCapConfig {
    pub max_web_searches: usize,
    pub max_subagents: usize,
}

impl Default for LoopCapConfig {
    fn default() -> Self {
        Self {
            max_web_searches: DEFAULT_MAX_WEB_SEARCHES_PER_TURN,
            max_subagents: DEFAULT_MAX_SUBAGENTS_PER_TURN,
        }
    }
}

impl LoopCapConfig {
    /// Parses `tool_loop_guardrails.loop_caps` from a JSON object.
    #[must_use]
    pub fn from_json(data: Option<&Value>) -> Self {
        let Some(obj) = data.and_then(Value::as_object) else {
            return Self::default();
        };
        let d = Self::default();
        Self {
            max_web_searches: int_at_least(obj.get("max_web_searches"), d.max_web_searches, 0),
            max_subagents: int_at_least(obj.get("max_subagents"), d.max_subagents, 0),
        }
    }
}

/// Threshold configuration for [`ToolCallGuardrailController`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToolCallGuardrailConfig {
    pub warnings_enabled: bool,
    pub hard_stop_enabled: bool,
    pub non_interactive_hard_stop_enabled: bool,
    pub exact_failure_warn_after: usize,
    pub exact_failure_block_after: usize,
    pub same_tool_failure_warn_after: usize,
    pub same_tool_failure_halt_after: usize,
    pub no_progress_warn_after: usize,
    pub no_progress_block_after: usize,
    pub idempotent_tools: HashSet<String>,
    pub loop_caps: LoopCapConfig,
}

impl Default for ToolCallGuardrailConfig {
    fn default() -> Self {
        Self {
            warnings_enabled: true,
            hard_stop_enabled: false,
            non_interactive_hard_stop_enabled: true,
            exact_failure_warn_after: 2,
            exact_failure_block_after: 5,
            same_tool_failure_warn_after: 3,
            same_tool_failure_halt_after: 8,
            no_progress_warn_after: 2,
            no_progress_block_after: 5,
            idempotent_tools: IDEMPOTENT_TOOL_NAMES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            loop_caps: LoopCapConfig::default(),
        }
    }
}

impl ToolCallGuardrailConfig {
    /// Parses `tool_loop_guardrails` config (nested `warn_after`/`hard_stop_after` win over flat keys).
    #[must_use]
    pub fn from_json(data: Option<&Value>, platform: Option<&str>) -> Self {
        let d = Self::default();
        let Some(obj) = data.and_then(Value::as_object) else {
            let mut cfg = d;
            if cfg.non_interactive_hard_stop_enabled && is_non_interactive_platform(platform) {
                cfg.hard_stop_enabled = true;
            }
            return cfg;
        };
        let warnings_enabled = as_bool(obj.get("warnings_enabled"), d.warnings_enabled);
        let non_interactive_hard_stop_enabled = as_bool(
            obj.get("non_interactive_hard_stop_enabled"),
            d.non_interactive_hard_stop_enabled,
        );
        let mut hard_stop_enabled = as_bool(obj.get("hard_stop_enabled"), d.hard_stop_enabled);
        if non_interactive_hard_stop_enabled && is_non_interactive_platform(platform) {
            hard_stop_enabled = true;
        }

        let threshold = |flat: &str, section: &str, key: &str, default: usize| -> usize {
            let val = obj
                .get(section)
                .and_then(Value::as_object)
                .and_then(|s| s.get(key))
                .or_else(|| obj.get(flat));
            int_at_least(val, default, 1)
        };

        Self {
            warnings_enabled,
            hard_stop_enabled,
            non_interactive_hard_stop_enabled,
            exact_failure_warn_after: threshold(
                "exact_failure_warn_after",
                "warn_after",
                "exact_failure",
                d.exact_failure_warn_after,
            ),
            exact_failure_block_after: threshold(
                "exact_failure_block_after",
                "hard_stop_after",
                "exact_failure",
                d.exact_failure_block_after,
            ),
            same_tool_failure_warn_after: threshold(
                "same_tool_failure_warn_after",
                "warn_after",
                "same_tool_failure",
                d.same_tool_failure_warn_after,
            ),
            same_tool_failure_halt_after: threshold(
                "same_tool_failure_halt_after",
                "hard_stop_after",
                "same_tool_failure",
                d.same_tool_failure_halt_after,
            ),
            no_progress_warn_after: threshold(
                "no_progress_warn_after",
                "warn_after",
                "idempotent_no_progress",
                d.no_progress_warn_after,
            ),
            no_progress_block_after: threshold(
                "no_progress_block_after",
                "hard_stop_after",
                "idempotent_no_progress",
                d.no_progress_block_after,
            ),
            idempotent_tools: d.idempotent_tools,
            loop_caps: LoopCapConfig::from_json(obj.get("loop_caps")),
        }
    }
}

/// Stable, non-reversible identity for a tool name plus canonical arguments.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ToolCallSignature {
    pub tool_name: String,
    pub args_hash: String,
}

impl ToolCallSignature {
    /// Computes the signature for `(tool_name, args)`. The texts of `args` have the form of [`python_text`]: two calls whose
    /// arguments differ only in half of a surrogate pair are two different calls.
    #[must_use]
    pub fn from_call(tool_name: &str, args: &Value) -> Self {
        let canonical = canonical_tool_args(args);
        Self {
            tool_name: tool_name.to_owned(),
            args_hash: sha256_hex_of_bytes(python_text::to_python(&canonical).as_bytes()),
        }
    }
}

/// Guardrail action kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardrailAction {
    #[default]
    Allow,
    Warn,
    Steer,
    Block,
    Halt,
}

impl GuardrailAction {
    /// Wire string representation matching Python `ToolGuardrailDecision.action`.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::Warn => "warn",
            Self::Steer => "steer",
            Self::Block => "block",
            Self::Halt => "halt",
        }
    }
}

/// Decision returned by [`ToolCallGuardrailController`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolGuardrailDecision {
    pub action: GuardrailAction,
    pub code: String,
    pub message: String,
    pub tool_name: String,
    pub count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<ToolCallSignature>,
}

impl ToolGuardrailDecision {
    /// Creates an `allow` decision for `tool_name` and `signature`.
    #[must_use]
    pub fn allow(tool_name: &str, signature: ToolCallSignature) -> Self {
        Self {
            action: GuardrailAction::Allow,
            code: "allow".to_owned(),
            message: String::new(),
            tool_name: tool_name.to_owned(),
            count: 0,
            signature: Some(signature),
        }
    }

    /// True when the tool call is allowed to run (`allow` or `warn`).
    #[must_use]
    pub const fn allows_execution(&self) -> bool {
        matches!(self.action, GuardrailAction::Allow | GuardrailAction::Warn)
    }

    /// True when the decision halts the turn (`block` or `halt`).
    #[must_use]
    pub const fn should_halt(&self) -> bool {
        matches!(self.action, GuardrailAction::Block | GuardrailAction::Halt)
    }

    /// Metadata map matching `ToolGuardrailDecision.to_metadata()`.
    #[must_use]
    pub fn to_metadata(&self) -> Map<String, Value> {
        let mut map = Map::new();
        map.insert(
            "action".to_owned(),
            Value::String(self.action.as_str().to_owned()),
        );
        map.insert("code".to_owned(), Value::String(self.code.clone()));
        map.insert("message".to_owned(), Value::String(self.message.clone()));
        map.insert(
            "tool_name".to_owned(),
            Value::String(self.tool_name.clone()),
        );
        map.insert("count".to_owned(), Value::from(self.count));
        if let Some(ref sig) = self.signature {
            let mut sig_map = Map::new();
            sig_map.insert("tool_name".to_owned(), Value::String(sig.tool_name.clone()));
            sig_map.insert("args_hash".to_owned(), Value::String(sig.args_hash.clone()));
            map.insert("signature".to_owned(), Value::Object(sig_map));
        }
        map
    }
}

/// Output of [`ToolCallGuardrailController::observe_call`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct IdenticalCallObservation {
    pub notice: Option<String>,
    pub stub: Option<String>,
    pub kind: Option<String>,
    pub steer: Option<ToolGuardrailDecision>,
}

/// Sorted compact JSON representation of parsed tool arguments (non-object coerces to `{}`).
#[must_use]
pub fn canonical_tool_args(args: &Value) -> String {
    if args.is_object() {
        canonical_json(args)
    } else {
        "{}".to_owned()
    }
}

/// Per-turn controller for repeated failed, non-progressing, identical, or cycling tool calls.
#[derive(Clone, Debug)]
pub struct ToolCallGuardrailController {
    config: ToolCallGuardrailConfig,
    exact_failure_counts: HashMap<ToolCallSignature, usize>,
    same_tool_failure_sigs: HashMap<String, HashSet<ToolCallSignature>>,
    progress_since_failure: HashMap<ToolCallSignature, bool>,
    no_progress: HashMap<ToolCallSignature, (String, usize)>,
    successful_streak_sig: Option<ToolCallSignature>,
    successful_streak_result: String,
    successful_streak_count: usize,
    halt_decision: Option<ToolGuardrailDecision>,
    identical_streak_sig: Option<ToolCallSignature>,
    identical_streak_result_hash: String,
    identical_streak_count: usize,
    identical_streak_first_call_id: String,
    call_history: VecDeque<(ToolCallSignature, String, bool)>,
    persisted_result_paths: HashMap<String, String>,
    turn_web_search_count: usize,
    turn_subagent_count: usize,
}

impl Default for ToolCallGuardrailController {
    fn default() -> Self {
        Self::new(ToolCallGuardrailConfig::default())
    }
}

impl ToolCallGuardrailController {
    /// Creates a new controller initialized for a fresh turn.
    #[must_use]
    pub fn new(config: ToolCallGuardrailConfig) -> Self {
        Self {
            config,
            exact_failure_counts: HashMap::new(),
            same_tool_failure_sigs: HashMap::new(),
            progress_since_failure: HashMap::new(),
            no_progress: HashMap::new(),
            successful_streak_sig: None,
            successful_streak_result: String::new(),
            successful_streak_count: 0,
            halt_decision: None,
            identical_streak_sig: None,
            identical_streak_result_hash: String::new(),
            identical_streak_count: 0,
            identical_streak_first_call_id: String::new(),
            call_history: VecDeque::with_capacity(STALL_GUARD_CYCLE_HISTORY),
            persisted_result_paths: HashMap::new(),
            turn_web_search_count: 0,
            turn_subagent_count: 0,
        }
    }

    /// Returns the controller's active configuration.
    #[must_use]
    pub const fn config(&self) -> &ToolCallGuardrailConfig {
        &self.config
    }

    /// Resets all per-turn counters and history.
    pub fn reset_for_turn(&mut self) {
        self.exact_failure_counts.clear();
        self.same_tool_failure_sigs.clear();
        self.progress_since_failure.clear();
        self.no_progress.clear();
        self.successful_streak_sig = None;
        self.successful_streak_result.clear();
        self.successful_streak_count = 0;
        self.halt_decision = None;
        self.identical_streak_sig = None;
        self.identical_streak_result_hash.clear();
        self.identical_streak_count = 0;
        self.identical_streak_first_call_id.clear();
        self.call_history.clear();
        self.persisted_result_paths.clear();
        self.turn_web_search_count = 0;
        self.turn_subagent_count = 0;
    }

    /// The first halt/block decision recorded during this turn, if any.
    #[must_use]
    pub const fn halt_decision(&self) -> Option<&ToolGuardrailDecision> {
        self.halt_decision.as_ref()
    }

    /// Remembers the spillover file path for `tool_call_id` so a duplicate-result stub can point at it.
    pub fn record_persisted_result(&mut self, tool_call_id: &str, file_path: &str) {
        if !tool_call_id.is_empty() && !file_path.is_empty() {
            self.persisted_result_paths
                .insert(tool_call_id.to_owned(), file_path.to_owned());
        }
    }

    fn decide(
        &mut self,
        action: GuardrailAction,
        code: &str,
        tool_name: &str,
        count: usize,
        signature: ToolCallSignature,
        message: String,
    ) -> ToolGuardrailDecision {
        let decision = ToolGuardrailDecision {
            action,
            code: code.to_owned(),
            message,
            tool_name: tool_name.to_owned(),
            count,
            signature: Some(signature),
        };
        // The turn ends for the first reason that asked for it (`_set_tool_guardrail_halt`).
        if decision.should_halt() && self.halt_decision.is_none() {
            self.halt_decision = Some(decision.clone());
        }
        decision
    }

    /// Pre-call check: may return `steer` (refuse replay, turn continues), `block` (loop cap),
    /// or `allow`.
    pub fn before_call(&mut self, tool_name: &str, args: &Value) -> ToolGuardrailDecision {
        let signature = ToolCallSignature::from_call(tool_name, args);

        if self.successful_streak_sig.as_ref() != Some(&signature) {
            self.successful_streak_sig = None;
            self.successful_streak_count = 0;
        } else if self.tracks_successful_replay(tool_name, args)
            && self.successful_streak_count >= self.config.no_progress_block_after
        {
            self.successful_streak_count += 1;
            let count = self.successful_streak_count;
            let msg = format!(
                "Not run again: this is attempt {count} of the exact same {tool_name} call with \
                 identical arguments; it already succeeded, so the action is done and running it \
                 again would only duplicate its effect. Take the next step or answer the user."
            );
            return self.decide(
                GuardrailAction::Steer,
                "repeated_successful_call_steer",
                tool_name,
                count,
                signature,
                msg,
            );
        }

        let exact_count = if self
            .progress_since_failure
            .get(&signature)
            .copied()
            .unwrap_or(false)
        {
            0
        } else {
            self.exact_failure_counts
                .get(&signature)
                .copied()
                .unwrap_or(0)
        };
        if exact_count >= self.config.exact_failure_block_after {
            let next = exact_count + 1;
            self.exact_failure_counts.insert(signature.clone(), next);
            let msg = format!(
                "Not run again: this is attempt {next} of the exact same {tool_name} call with \
                 identical arguments, and every run failed the same way. {STEER_CHANGE_COURSE}"
            );
            return self.decide(
                GuardrailAction::Steer,
                "repeated_exact_failure_steer",
                tool_name,
                next,
                signature,
                msg,
            );
        }

        if self.is_idempotent(tool_name)
            && let Some((hash, count)) = self.no_progress.get(&signature).cloned()
            && count >= self.config.no_progress_block_after
        {
            let next = count + 1;
            self.no_progress.insert(signature.clone(), (hash, next));
            let msg = format!(
                "Not run again: this is attempt {next} of the exact same {tool_name} call with \
                 identical arguments, and every run returned the same result (already above). \
                 {STEER_CHANGE_COURSE}"
            );
            return self.decide(
                GuardrailAction::Steer,
                "idempotent_no_progress_steer",
                tool_name,
                next,
                signature,
                msg,
            );
        }

        if let Some(cap_decision) = self.check_loop_cap(tool_name, args, &signature) {
            return cap_decision;
        }
        ToolGuardrailDecision::allow(tool_name, signature)
    }

    /// Post-call check: updates failure/progress/no-progress/successful-replay state and returns
    /// any warning or halt decision.
    pub fn after_call(
        &mut self,
        tool_name: &str,
        args: &Value,
        result: &ToolOutput,
        failed: Option<bool>,
    ) -> ToolGuardrailDecision {
        let signature = ToolCallSignature::from_call(tool_name, args);
        let is_failed = failed.unwrap_or_else(|| detect_tool_failure(tool_name, result).0);
        if is_failed {
            self.after_call_failed(tool_name, result, signature)
        } else {
            self.after_call_succeeded(tool_name, args, result, signature)
        }
    }

    fn after_call_failed(
        &mut self,
        tool_name: &str,
        result: &ToolOutput,
        signature: ToolCallSignature,
    ) -> ToolGuardrailDecision {
        let warnings = self.config.warnings_enabled;
        self.successful_streak_sig = None;
        self.successful_streak_count = 0;
        if self
            .progress_since_failure
            .remove(&signature)
            .unwrap_or(false)
        {
            self.exact_failure_counts.remove(&signature);
        }
        let throttled = result.as_text().is_some_and(is_rate_limited);
        let exact_count = {
            let entry = self
                .exact_failure_counts
                .entry(signature.clone())
                .or_insert(0);
            *entry += 1;
            *entry
        };
        let same_count = {
            let sigs = self
                .same_tool_failure_sigs
                .entry(tool_name.to_owned())
                .or_default();
            sigs.insert(signature.clone());
            sigs.len()
        };
        self.no_progress.remove(&signature);

        if self.config.hard_stop_enabled
            && !FAILURE_TOLERANT_TOOL_NAMES.contains(&tool_name)
            && same_count >= self.config.same_tool_failure_halt_after
        {
            let msg = format!(
                "Stopped {tool_name}: it failed {same_count} times this turn. \
                 Stop retrying the same failing tool path and choose a different approach."
            );
            return self.decide(
                GuardrailAction::Halt,
                "same_tool_failure_halt",
                tool_name,
                same_count,
                signature,
                msg,
            );
        }
        if warnings && !throttled && exact_count >= self.config.exact_failure_warn_after {
            let msg = format!(
                "{tool_name} has failed {exact_count} times with identical arguments. This \
                 looks like a loop; inspect the error and change strategy instead of retrying \
                 it unchanged."
            );
            return self.decide(
                GuardrailAction::Warn,
                "repeated_exact_failure_warning",
                tool_name,
                exact_count,
                signature,
                msg,
            );
        }
        if warnings && same_count >= self.config.same_tool_failure_warn_after {
            let msg = tool_failure_recovery_hint(tool_name, same_count);
            return self.decide(
                GuardrailAction::Warn,
                "same_tool_failure_warning",
                tool_name,
                same_count,
                signature,
                msg,
            );
        }
        ToolGuardrailDecision {
            action: GuardrailAction::Allow,
            code: "allow".to_owned(),
            message: String::new(),
            tool_name: tool_name.to_owned(),
            count: exact_count,
            signature: Some(signature),
        }
    }

    fn after_call_succeeded(
        &mut self,
        tool_name: &str,
        args: &Value,
        result: &ToolOutput,
        signature: ToolCallSignature,
    ) -> ToolGuardrailDecision {
        self.exact_failure_counts.remove(&signature);
        self.same_tool_failure_sigs.remove(tool_name);
        if PROGRESS_RESET_TOOL_NAMES.contains(&tool_name)
            || result
                .as_text()
                .is_some_and(|text| file_mutation_result_landed(tool_name, text))
        {
            for sig in self.exact_failure_counts.keys() {
                self.progress_since_failure.insert(sig.clone(), true);
            }
            self.same_tool_failure_sigs.clear();
            self.no_progress.clear();
        }

        let replay_hash = if self.tracks_successful_replay(tool_name, args) {
            Some(replay_result_hash(result))
        } else {
            None
        };
        match replay_hash {
            None => {
                self.successful_streak_sig = None;
                self.successful_streak_count = 0;
            }
            Some(ref h)
                if self.successful_streak_sig.as_ref() == Some(&signature)
                    && self.successful_streak_result == *h =>
            {
                self.successful_streak_count += 1;
            }
            Some(h) => {
                self.successful_streak_sig = Some(signature.clone());
                self.successful_streak_result = h;
                self.successful_streak_count = 1;
            }
        }

        // Hermes has no fingerprint for a result with pictures: none of its idempotent tools returns one.
        let compared = result.as_text().filter(|_| self.is_idempotent(tool_name));
        let Some(compared) = compared else {
            self.no_progress.remove(&signature);
            return ToolGuardrailDecision::allow(tool_name, signature);
        };

        let res_hash = result_hash(compared, tool_name);
        let repeat_count = match self.no_progress.get(&signature) {
            Some((prev_hash, prev_count)) if *prev_hash == res_hash => prev_count + 1,
            _ => 1,
        };
        self.no_progress
            .insert(signature.clone(), (res_hash, repeat_count));
        if self.config.warnings_enabled && repeat_count >= self.config.no_progress_warn_after {
            let msg = format!(
                "{tool_name} returned the same result {repeat_count} times. Use the result \
                 already provided or change the query instead of repeating it unchanged."
            );
            return self.decide(
                GuardrailAction::Warn,
                "idempotent_no_progress_warning",
                tool_name,
                repeat_count,
                signature,
                msg,
            );
        }
        ToolGuardrailDecision {
            action: GuardrailAction::Allow,
            code: "allow".to_owned(),
            message: String::new(),
            tool_name: tool_name.to_owned(),
            count: repeat_count,
            signature: Some(signature),
        }
    }

    /// Observes a completed call for consecutive identical streaks, multi-call cycles (periods 2..=4),
    /// successful-replay notices, and byte-identical duplicate result reference stubbing.
    pub fn observe_call(
        &mut self,
        tool_name: &str,
        args: &Value,
        result: &ToolOutput,
        tool_call_id: &str,
        failed: bool,
    ) -> IdenticalCallObservation {
        let result = result.as_text();
        let is_plain_str = result.is_some();
        let signature = ToolCallSignature::from_call(tool_name, args);
        let res_hash = result.map_or_else(String::new, |text| result_hash(text, tool_name));
        let count = self.update_identical_streak(is_plain_str, &signature, &res_hash, tool_call_id);

        let (mut notice, mut kind, mut steer) =
            self.evaluate_streak_notice(tool_name, count, &signature);

        if is_plain_str {
            if self.call_history.len() == STALL_GUARD_CYCLE_HISTORY {
                self.call_history.pop_front();
            }
            self.call_history.push_back((
                signature.clone(),
                res_hash,
                is_stall_guard_repeatable(tool_name),
            ));
        } else {
            self.call_history.clear();
        }

        if notice.is_none()
            && is_plain_str
            && let Some((period, laps)) = self.detect_identical_cycle()
        {
            let (cycle_notice, cycle_kind, cycle_steer) =
                self.evaluate_cycle_notice(tool_name, period, laps, &signature);
            notice = Some(cycle_notice);
            kind = Some(cycle_kind);
            steer = cycle_steer;
        }

        let success_count = if self.successful_streak_sig.as_ref() == Some(&signature) {
            self.successful_streak_count
        } else {
            0
        };
        if notice.is_none() && !failed && success_count >= STALL_GUARD_IDENTICAL_CALL_THRESHOLD {
            let ord = ordinal(success_count);
            notice = Some(format!(
                "[ferrmes note: this is the {ord} consecutive call to {tool_name} with identical \
                 arguments, and each one succeeded. The action is already done — repeating it \
                 unchanged only duplicates its effect. Move on to the next step or report back.]"
            ));
            kind = Some("identical_success_streak".to_owned());
        }

        let stub = if let Some(text) = result
            && count >= 2
            && !failed
            && text.chars().count() >= IDENTICAL_RESULT_STUB_MIN_CHARS
        {
            Some(self.build_result_reference_stub(tool_name, args))
        } else {
            None
        };

        if let Some(ref st) = steer {
            notice = Some(toolguard_note(st));
        }

        IdenticalCallObservation {
            notice,
            stub,
            kind,
            steer,
        }
    }

    fn update_identical_streak(
        &mut self,
        is_plain_str: bool,
        signature: &ToolCallSignature,
        res_hash: &str,
        tool_call_id: &str,
    ) -> usize {
        if is_plain_str
            && self.identical_streak_sig.as_ref() == Some(signature)
            && self.identical_streak_result_hash == res_hash
        {
            self.identical_streak_count += 1;
        } else {
            self.identical_streak_sig = if is_plain_str {
                Some(signature.clone())
            } else {
                None
            };
            res_hash.clone_into(&mut self.identical_streak_result_hash);
            self.identical_streak_count = usize::from(is_plain_str);
            tool_call_id.clone_into(&mut self.identical_streak_first_call_id);
        }
        self.identical_streak_count
    }

    fn evaluate_streak_notice(
        &mut self,
        tool_name: &str,
        count: usize,
        signature: &ToolCallSignature,
    ) -> (
        Option<String>,
        Option<String>,
        Option<ToolGuardrailDecision>,
    ) {
        if is_stall_guard_repeatable(tool_name) || count < STALL_GUARD_IDENTICAL_CALL_THRESHOLD {
            return (None, None, None);
        }
        let ord = ordinal(count);
        let notice = format!(
            "[ferrmes note: this is the {ord} consecutive identical call to {tool_name} with \
             identical arguments returning the same result. Do not repeat it — change \
             arguments, use a different tool, or proceed with what you have.]"
        );
        let steer = if count >= self.config.no_progress_block_after {
            let msg = format!(
                "This is the {ord} consecutive identical call to {tool_name}: you have now \
                 made it {count} times in a row with identical arguments and it returned the \
                 same result each time. {STEER_CHANGE_COURSE}"
            );
            Some(self.decide(
                GuardrailAction::Steer,
                "identical_call_streak_steer",
                tool_name,
                count,
                signature.clone(),
                msg,
            ))
        } else {
            None
        };
        (
            Some(notice),
            Some("identical_call_streak".to_owned()),
            steer,
        )
    }

    fn evaluate_cycle_notice(
        &mut self,
        tool_name: &str,
        period: usize,
        laps: usize,
        signature: &ToolCallSignature,
    ) -> (String, String, Option<ToolGuardrailDecision>) {
        let notice = format!(
            "[ferrmes note: the last {laps} rounds repeated the same cycle of {period} tool \
             calls (ending with {tool_name}) with identical arguments and identical results. \
             Do not repeat the batch — change arguments, use a different tool, or proceed \
             with what you have.]"
        );
        let steer = if laps >= self.config.no_progress_block_after {
            let msg = format!(
                "You have now repeated the same cycle of {period} tool calls (ending with \
                 {tool_name}) {laps} times with identical arguments and identical results. \
                 {STEER_CHANGE_COURSE}"
            );
            Some(self.decide(
                GuardrailAction::Steer,
                "identical_cycle_steer",
                tool_name,
                laps,
                signature.clone(),
                msg,
            ))
        } else {
            None
        };
        (notice, "identical_cycle".to_owned(), steer)
    }

    /// Runs the full post-call guardrail observation pipeline (matching `AIAgent._append_guardrail_observation`),
    /// returning `(updated_output, after_decision, observation)`.
    pub fn apply_observation(
        &mut self,
        tool_name: &str,
        args: &Value,
        mut output: ToolOutput,
        failed: bool,
        tool_call_id: &str,
        stall_guards_enabled: bool,
    ) -> (ToolOutput, ToolGuardrailDecision, IdenticalCallObservation) {
        let decision = self.after_call(tool_name, args, &output, Some(failed));
        let observation = if stall_guards_enabled {
            self.observe_call(tool_name, args, &output, tool_call_id, failed)
        } else {
            IdenticalCallObservation::default()
        };

        if let Some(ref stub) = observation.stub
            && matches!(output, ToolOutput::Text(_))
        {
            output = ToolOutput::Text(stub.clone());
        }
        if matches!(
            decision.action,
            GuardrailAction::Warn | GuardrailAction::Halt
        ) {
            output = append_toolguard_guidance(output, &decision);
        }
        if let Some(ref notice) = observation.notice {
            output = append_tool_result_note(output, notice);
        }
        (output, decision, observation)
    }

    fn is_idempotent(&self, tool_name: &str) -> bool {
        self.config.idempotent_tools.contains(tool_name)
    }

    fn tracks_successful_replay(&self, tool_name: &str, args: &Value) -> bool {
        let action_is_readonly = args
            .as_object()
            .and_then(|o| o.get("action"))
            .and_then(Value::as_str)
            .is_some_and(|a| READ_ONLY_ACTIONS.contains(&strip(a).to_lowercase().as_str()));
        !(self.is_idempotent(tool_name)
            || !tool_may_have_side_effect(tool_name)
            || FAILURE_TOLERANT_TOOL_NAMES.contains(&tool_name)
            || is_stall_guard_repeatable(tool_name)
            || drives_live_ui(tool_name)
            || action_is_readonly)
    }

    fn detect_identical_cycle(&self) -> Option<(usize, usize)> {
        let len = self.call_history.len();
        for period in 2..=STALL_GUARD_MAX_CYCLE_PERIOD {
            if len < period * STALL_GUARD_IDENTICAL_CALL_THRESHOLD {
                continue;
            }
            let mut laps = 1usize;
            while let Some(base) = len.checked_sub(period * (laps + 1)) {
                let tail_start = len - period;
                let lap_equal = (0..period).all(|i| {
                    let a = &self.call_history[base + i];
                    let b = &self.call_history[tail_start + i];
                    a.0 == b.0 && a.1 == b.1
                });
                if !lap_equal {
                    break;
                }
                laps += 1;
            }
            if laps >= STALL_GUARD_IDENTICAL_CALL_THRESHOLD {
                let tail_start = len - period;
                if (0..period).all(|i| self.call_history[tail_start + i].2) {
                    continue;
                }
                return Some((period, laps));
            }
        }
        None
    }

    fn build_result_reference_stub(&self, tool_name: &str, args: &Value) -> String {
        let raw_preview = python_text::shown(&canonical_tool_args(args));
        let args_preview = if raw_preview.chars().count() > RESULT_STUB_ARGS_PREVIEW_CHARS {
            let prefix: String = raw_preview
                .chars()
                .take(RESULT_STUB_ARGS_PREVIEW_CHARS)
                .collect();
            format!("{prefix}…")
        } else {
            raw_preview
        };
        let first_id = &self.identical_streak_first_call_id;
        let ref_part = if first_id.is_empty() {
            String::new()
        } else {
            format!(" (tool_call_id {first_id})")
        };
        let mut stub = format!(
            "[ferrmes note: this result is byte-identical to the {tool_name} result earlier this \
             turn{ref_part}. Refer to that result; it has not changed. Args: {args_preview}]"
        );
        if !first_id.is_empty()
            && let Some(spill_path) = self.persisted_result_paths.get(first_id)
        {
            let _written = write!(
                stub,
                "\n[The referenced result was persisted to: {spill_path} — page through it with \
                 read_file if you need the full content.]"
            );
        }
        stub
    }

    fn check_loop_cap(
        &mut self,
        tool_name: &str,
        args: &Value,
        signature: &ToolCallSignature,
    ) -> Option<ToolGuardrailDecision> {
        match tool_name {
            "web_search" => {
                let cap = self.config.loop_caps.max_web_searches;
                let count = self.turn_web_search_count;
                if cap > 0 && count >= cap {
                    let msg = format!(
                        "Blocked web_search: this turn has already made {cap} web searches, the \
                         per-turn limit. This looks like a runaway search loop. Work with the \
                         results you already have and give the user your answer."
                    );
                    return Some(self.decide(
                        GuardrailAction::Block,
                        "loop_web_search_cap",
                        tool_name,
                        count,
                        signature.clone(),
                        msg,
                    ));
                }
                self.turn_web_search_count += 1;
                None
            }
            "delegate_task" => {
                let cap = self.config.loop_caps.max_subagents;
                if cap == 0 {
                    return None;
                }
                let increment = subagent_spawn_count(args);
                let count = self.turn_subagent_count;
                if increment > 0 && count >= cap {
                    let msg = format!(
                        "Blocked delegate_task: this turn has already spawned {count} subagents \
                         (limit {cap}). This looks like a runaway delegation loop. Finish the work \
                         with the results you have and answer the user."
                    );
                    return Some(self.decide(
                        GuardrailAction::Block,
                        "loop_subagent_cap",
                        tool_name,
                        count,
                        signature.clone(),
                        msg,
                    ));
                }
                self.turn_subagent_count += increment;
                None
            }
            _ => None,
        }
    }
}

/// Builds the synthetic JSON tool-result string for a blocked or steered tool call.
#[must_use]
pub fn toolguard_synthetic_result(decision: &ToolGuardrailDecision) -> String {
    let mut body = Map::new();
    let error_text = if decision.action == GuardrailAction::Steer {
        toolguard_note(decision)
    } else {
        decision.message.clone()
    };
    body.insert("error".to_owned(), Value::String(error_text));
    body.insert(
        "guardrail".to_owned(),
        Value::Object(decision.to_metadata()),
    );
    if decision.action == GuardrailAction::Steer {
        body.insert(GUARDRAIL_REFUSAL_KEY.to_owned(), Value::Bool(true));
    }
    python_json(&Value::Object(body))
}

/// Bracketed guidance line added to a tool result by a warn/steer/halt decision.
#[must_use]
pub fn toolguard_note(decision: &ToolGuardrailDecision) -> String {
    let label = match decision.action {
        GuardrailAction::Halt => "Tool loop hard stop",
        GuardrailAction::Steer => "Tool loop steer",
        _ => "Tool loop warning",
    };
    format!(
        "[{label}: {}; count={}; {}]",
        decision.code, decision.count, decision.message
    )
}

/// Appends `note` as its own paragraph to a [`ToolOutput`] (mutating multimodal text part cleanly).
#[must_use]
pub fn append_tool_result_note(output: ToolOutput, note: &str) -> ToolOutput {
    append_text(output, &format!("\n\n{note}"))
}

/// Appends `text` as it is, for a result with pictures to its first text part and to its summary.
pub(crate) fn append_text(output: ToolOutput, text: &str) -> ToolOutput {
    match output {
        ToolOutput::Text(mut before) => {
            before.push_str(text);
            ToolOutput::Text(before)
        }
        ToolOutput::Multimodal {
            mut content,
            mut text_summary,
        } => {
            let mut appended = false;
            for part in &mut content {
                if let Some(obj) = part.as_object_mut()
                    && obj.get("type").and_then(Value::as_str) == Some("text")
                {
                    let prev = obj.get("text").map_or_default(python_str);
                    obj.insert("text".to_owned(), Value::String(format!("{prev}{text}")));
                    appended = true;
                    break;
                }
            }
            if !appended {
                let mut part = Map::new();
                part.insert("type".to_owned(), Value::String("text".to_owned()));
                part.insert("text".to_owned(), Value::String(text.to_owned()));
                content.insert(0, Value::Object(part));
            }
            if !text_summary.is_empty() {
                text_summary.push_str(text);
            }
            ToolOutput::Multimodal {
                content,
                text_summary,
            }
        }
    }
}

/// Appends runtime guardrail guidance to `output` when `decision` is `warn` or `halt`.
#[must_use]
pub fn append_toolguard_guidance(
    output: ToolOutput,
    decision: &ToolGuardrailDecision,
) -> ToolOutput {
    if !matches!(
        decision.action,
        GuardrailAction::Warn | GuardrailAction::Halt
    ) || decision.message.is_empty()
    {
        return output;
    }
    append_tool_result_note(output, &toolguard_note(decision))
}

/// User-facing reply produced when a guardrail hard-stops the turn (matches `AIAgent._toolguard_controlled_halt_response`).
#[must_use]
pub fn toolguard_controlled_halt_response(decision: &ToolGuardrailDecision) -> String {
    let tool = if decision.tool_name.is_empty() {
        "the same tool"
    } else {
        decision.tool_name.as_str()
    };
    format!(
        "I stopped retrying because I kept running {tool} {} times without making progress. \
         The last result above shows what blocked it. Tell me how you'd like to proceed, or send \
         `continue` and I'll try a different approach.",
        decision.count
    )
}

fn tool_failure_recovery_hint(tool_name: &str, count: usize) -> String {
    let common = format!(
        "{tool_name} has failed {count} times this turn. This looks like a loop. \
         Do not switch to text-only replies; keep using tools, but diagnose before retrying. \
         First inspect the latest error/output and verify your assumptions. "
    );
    if tool_name == "terminal" {
        format!(
            "{common}For terminal failures, run a small diagnostic such as `pwd && ls -la` \
             in the same tool, then try an absolute path, a simpler command, a different \
             working directory, or a different tool such as read_file/write_file/patch."
        )
    } else {
        format!(
            "{common}Try different arguments, a narrower query/path, an absolute path when relevant, \
             or a different tool that can make progress. If the blocker is external, report \
             the blocker after one diagnostic attempt instead of repeating the same failing path."
        )
    }
}

fn ordinal(count: usize) -> String {
    let rem100 = count % 100;
    let suffix = if (11..=13).contains(&rem100) {
        "th"
    } else {
        match count % 10 {
            1 => "st",
            2 => "nd",
            3 => "rd",
            _ => "th",
        }
    };
    format!("{count}{suffix}")
}

fn drives_live_ui(tool_name: &str) -> bool {
    if tool_name == "computer_use" {
        return true;
    }
    let tail = tool_name
        .rsplit_once("__")
        .map_or(tool_name, |(_, right)| right);
    tail.starts_with("browser_")
}

fn without_execute_code_metadata(parsed: &Value) -> Value {
    let Some(obj) = parsed.as_object() else {
        return parsed.clone();
    };
    let mut cleaned = Map::with_capacity(obj.len());
    for (k, v) in obj {
        if k == "duration_seconds" {
            continue;
        }
        if k == "kernel"
            && let Some(kernel_obj) = v.as_object()
        {
            let mut next_kernel = Map::with_capacity(kernel_obj.len());
            for (kk, kv) in kernel_obj {
                if kk != "execution_count" {
                    next_kernel.insert(kk.clone(), kv.clone());
                }
            }
            cleaned.insert(k.clone(), Value::Object(next_kernel));
        } else {
            cleaned.insert(k.clone(), v.clone());
        }
    }
    Value::Object(cleaned)
}

fn is_identifier_key(key: &str) -> bool {
    IDENTIFIER_KEYS.contains(&key.to_lowercase().as_str())
        || IDENTIFIER_KEY_SUFFIXES.iter().any(|sfx| key.ends_with(sfx))
}

fn without_identifiers(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut out = Map::with_capacity(map.len());
            for (k, v) in map {
                if !is_identifier_key(k) {
                    out.insert(k.clone(), without_identifiers(v));
                }
            }
            Value::Object(out)
        }
        Value::Array(items) => Value::Array(items.iter().map(without_identifiers).collect()),
        other => other.clone(),
    }
}

fn replay_result_hash(result: &ToolOutput) -> String {
    let parsed = match result {
        ToolOutput::Text(text) => match json_loads(text) {
            Ok(parsed) if !parsed.is_null() => parsed,
            _ => return sha256_hex(text),
        },
        ToolOutput::Multimodal { .. } => result.to_wire_value(),
    };
    sha256_hex(&canonical_json(&without_identifiers(&parsed)))
}

fn result_hash(text: &str, tool_name: &str) -> String {
    match json_loads(text) {
        Ok(parsed) if !parsed.is_null() => {
            let compared = if tool_name == "execute_code" {
                without_execute_code_metadata(&parsed)
            } else {
                parsed
            };
            sha256_hex(&canonical_json(&compared))
        }
        _ => sha256_hex(text),
    }
}

fn subagent_spawn_count(args: &Value) -> usize {
    let Some(obj) = args.as_object() else {
        return 1;
    };
    if let Some(action) = obj.get("action").and_then(Value::as_str)
        && matches!(
            strip(action).to_lowercase().as_str(),
            "list" | "steer" | "stop"
        )
    {
        return 0;
    }
    if let Some(tasks) = obj.get("tasks").and_then(Value::as_array)
        && !tasks.is_empty()
    {
        return tasks.len();
    }
    1
}

fn as_bool(value: Option<&Value>, default: bool) -> bool {
    let Some(v) = value else {
        return default;
    };
    match v {
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => match strip(s).to_lowercase().as_str() {
            "1" | "true" | "yes" | "on" | "enabled" => true,
            "0" | "false" | "no" | "off" | "disabled" => false,
            _ => default,
        },
        _ => default,
    }
}

fn int_at_least(value: Option<&Value>, default: usize, minimum: i128) -> usize {
    let Some(v) = value else {
        return default;
    };
    let parsed: Option<i128> = match v {
        Value::Number(n) => n
            .as_i64()
            .map(i128::from)
            .or_else(|| n.as_u64().map(i128::from))
            .or_else(|| {
                n.as_f64().filter(|f| f.is_finite()).map(|f| {
                    #[expect(
                        clippy::cast_possible_truncation,
                        reason = "matches Python int(float) truncation"
                    )]
                    let truncated = f as i128;
                    truncated
                })
            }),
        Value::Bool(b) => Some(i128::from(*b)),
        Value::String(s) => python_int(s),
        _ => None,
    };
    match parsed {
        // A number of Python has no upper end, and no turn has more calls than `usize::MAX`.
        Some(number) if number >= minimum => usize::try_from(number).unwrap_or(usize::MAX),
        _ => default,
    }
}
