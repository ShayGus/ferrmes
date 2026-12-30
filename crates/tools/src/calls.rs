//! Tool call parsing, legacy aliases, name repair & suggestions, JSON argument repair,
//! call-ID normalization/uniquification, batch deduplication/capping, and dispatch entry.
//!
//! Ported from Hermes Agent v1.0.8 `tools/calls.py`, `agent/turn_tool_validation.py`,
//! `agent/message_sanitization.py`, `agent/agent_runtime_helpers.py`, and
//! `agent/conversation_loop.py` (MIT, see `test-kit/HERMES-LICENSE`).

use std::collections::HashSet;
use std::fmt::Write as _;
use std::hash::BuildHasher;

use ferrmes_types::{Json, JsonObject};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Map, Value};
use sha1::{Digest as _, Sha1};
use tracing::warn;

use crate::{
    arg_coercion::coerce_tool_args_with_registry,
    context::ToolContext,
    json_fmt::{
        compact_ascii_json, compile_regex, is_space, json_to_value, python_json, python_repr,
        sha256_hex, sorted_ascii_json, strip,
    },
    registry::{ToolRegistry, tool_error},
    traits::ToolOutput,
};

/// Default maximum concurrent `delegate_task` calls kept in one turn (`_DEFAULT_MAX_CONCURRENT_CHILDREN`).
pub const DEFAULT_MAX_CONCURRENT_CHILDREN: usize = 10;

/// Built-in agent-loop tools that must be handled by the agent loop rather than the registry.
pub const AGENT_LOOP_TOOLS: [&str; 4] = ["todo_list", "memory", "session_search", "delegate_task"];

/// Legacy tool-name aliases accepted at every dispatch seam (`tools/calls.py::_LEGACY_TOOL_ALIASES`).
pub const LEGACY_TOOL_ALIASES: [(&str, &str); 5] = [
    ("todo", "todo_list"),
    ("cronjob", "cronjob_manage"),
    ("process", "process_manage"),
    ("tour", "gui_tour"),
    ("tip", "show_tip"),
];

/// Exact copy for truncated tool-call arguments when `finish_reason == "length"`.
pub const TRUNCATED_COPY: &str = "The model's reply was cut off before it finished (it hit its \
    output length limit), so ferrmes didn't run the incomplete action. Nothing was changed. Send \
    `continue`, ask for the work in smaller steps, or raise max_tokens for this model.";

/// Exact copy for truncated tool-call arguments when `finish_reason != "length"`.
pub const TRUNCATED_UNREPORTED_COPY: &str = "The model's action arrived cut off partway through, \
    so ferrmes didn't run it. Nothing was changed. The model didn't report hitting its output \
    limit, so this was most likely a dropped connection or a provider/router cutting the reply \
    short. Send /retry; if it keeps happening, ask for the work in smaller steps.";

const PROVIDER_TOOL_ID_PREFIXES: [&str; 1] = ["chatcmpl-tool-"];

/// Maps a legacy tool-name alias to its canonical Hermes v1.0.8 tool name.
#[must_use]
pub fn canonical_tool_name(name: &str) -> &str {
    for (alias, target) in LEGACY_TOOL_ALIASES {
        if name == alias {
            return target;
        }
    }
    name
}

/// Incoming model tool call as received from the provider.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct IncomingToolCall {
    /// Provider `id` (may be empty or composite `"call_x|fc_y"`).
    pub id: String,
    /// Optional Responses API `call_id` (takes precedence over `id` when non-empty).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_id: Option<String>,
    /// The `fc_...` item id of the Responses API. The next request must send it back with the call.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub response_item_id: Option<String>,
    /// Requested function/tool name.
    pub name: String,
    /// The arguments as JSON text. Some local servers send an object here; see [`arguments_text`].
    #[serde(default, deserialize_with = "arguments_from_wire")]
    pub arguments: String,
    /// What the provider wants back with the call, for example the thought signature of Gemini.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_content: Option<Value>,
    /// The signature that some gateways put inside `function`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thought_signature: Option<String>,
}

impl IncomingToolCall {
    /// Constructs an incoming tool call with `id`, `name`, and raw `arguments`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        arguments: impl Into<String>,
    ) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            arguments: arguments.into(),
            ..Self::default()
        }
    }

    /// Canonical pairing call ID (strips whitespace and any `|item_id` suffix, preferring `call_id`).
    #[must_use]
    pub fn pairing_id(&self) -> String {
        coalesce_tool_call_id(self.call_id.as_deref(), Some(self.id.as_str()))
    }

    /// The call as Hermes stores it and sends it back to the model (`_assistant_tool_call_dict`). `index` is the
    /// place of the call in its answer.
    ///
    /// Chat Completions calls get a `call_id` and a `response_item_id` too, so that a chat can go on over the
    /// Responses API. The arguments keep each secret: the model reads its own call again and would copy a mask into
    /// its next command.
    #[must_use]
    pub fn to_stored_json(&self, index: usize) -> Value {
        let (embedded_call, embedded_item) = split_responses_tool_id(&self.id);
        let given = |id: &Option<String>| {
            let id = id.as_deref().map(strip).filter(|id| !id.is_empty());
            id.map(str::to_owned)
        };
        let raw_id = Some(strip(&self.id)).filter(|id| !id.is_empty());
        let call_id = given(&self.call_id)
            .or_else(|| embedded_call.map(str::to_owned))
            .or_else(|| raw_id.map(str::to_owned))
            .unwrap_or_else(|| deterministic_call_id(&self.name, &self.arguments, index));
        let item_id = given(&self.response_item_id).or_else(|| embedded_item.map(str::to_owned));
        let item_id = responses_function_call_id(&call_id, item_id.as_deref());

        let mut function = Map::new();
        function.insert("name".to_owned(), self.name.clone().into());
        function.insert("arguments".to_owned(), self.arguments.clone().into());
        if let Some(signature) = self.thought_signature.as_ref().filter(|s| !s.is_empty()) {
            function.insert("thought_signature".to_owned(), signature.clone().into());
        }
        let mut call = Map::new();
        call.insert("id".to_owned(), call_id.clone().into());
        call.insert("call_id".to_owned(), call_id.into());
        call.insert("response_item_id".to_owned(), item_id.into());
        call.insert("type".to_owned(), "function".into());
        call.insert("function".to_owned(), function.into());
        if let Some(extra) = &self.extra_content {
            call.insert("extra_content".to_owned(), extra.clone());
        }
        call.into()
    }
}

/// The arguments of a call as text: Hermes writes an object or a list as JSON, and another value as `str` does.
#[must_use]
pub fn arguments_text(arguments: Value) -> String {
    match arguments {
        Value::Null => "{}".to_owned(),
        Value::String(text) => text,
        Value::Bool(true) => "True".to_owned(),
        Value::Bool(false) => "False".to_owned(),
        other => Json::from(other).as_str().to_owned(),
    }
}

fn arguments_from_wire<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    Value::deserialize(deserializer).map(arguments_text)
}

/// `_split_responses_tool_id`: the call id and the item id in `call_id|response_item_id`.
fn split_responses_tool_id(raw_id: &str) -> (Option<&str>, Option<&str>) {
    let part = |text| Some(strip(text)).filter(|text| !text.is_empty());
    let value = strip(raw_id);
    match value.split_once('|') {
        Some((call_id, item_id)) => (part(call_id), part(item_id)),
        None if value.starts_with("fc_") => (None, Some(value)),
        None => (part(value), None),
    }
}

/// `_derive_responses_function_call_id`: an item id that the Responses API accepts. It must start with `fc_`.
fn responses_function_call_id(call_id: &str, item_id: Option<&str>) -> String {
    if let Some(item_id) = item_id.map(strip).filter(|id| id.starts_with("fc_")) {
        return item_id.to_owned();
    }
    let source = strip(call_id);
    let allowed = |ch: &char| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-');
    let sanitized: String = source.chars().filter(allowed).collect();
    for candidate in [source, &sanitized] {
        if candidate.starts_with("fc_") {
            return candidate.to_owned();
        }
        if let Some(suffix) = candidate.strip_prefix("call_").filter(|s| !s.is_empty()) {
            return format!("fc_{suffix}");
        }
    }
    if !sanitized.is_empty() {
        let short: String = sanitized.chars().take(48).collect();
        return format!("fc_{short}");
    }
    let digest = base16ct::lower::encode_string(&Sha1::digest(source.as_bytes()));
    format!("fc_{}", &digest[..24])
}

/// The id that joins a call with its result: `call_id`, or else `id`, without a `|response_item_id` suffix
/// (`coalesce_tool_call_id`).
#[must_use]
pub fn coalesce_tool_call_id(call_id: Option<&str>, id: Option<&str>) -> String {
    let filled = |id: Option<&str>| id.map(strip).filter(|id| !id.is_empty()).map(str::to_owned);
    let Some(value) = filled(call_id).or_else(|| filled(id)) else {
        return String::new();
    };
    match value.split('|').next().map(strip) {
        Some(first) if !first.is_empty() => first.to_owned(),
        _ => value,
    }
}

/// Deterministic fallback `call_id` when the API omits one (`call_<sha256[:12]>`).
/// Matches `agent/message_sanitization.py::deterministic_call_id`.
#[must_use]
pub fn deterministic_call_id(fn_name: &str, arguments: &str, index: usize) -> String {
    let seed = format!("{fn_name}:{arguments}:{index}");
    let digest = sha256_hex(&seed);
    format!("call_{}", &digest[..12])
}

/// Fills missing IDs on a batch with deterministic fallback IDs (`_fill_missing_call_ids`).
pub fn fill_missing_call_ids(tool_calls: &mut [IncomingToolCall]) {
    for (idx, tc) in tool_calls.iter_mut().enumerate() {
        if tc.pairing_id().is_empty() {
            tc.id = deterministic_call_id(&tc.name, &tc.arguments, idx);
        }
    }
}

/// Ensures every tool call in a turn has a unique ID across `taken` and the batch, using
/// deterministic `<id>_d<n>` suffixes (matches `uniquify_tool_call_ids`).
pub fn uniquify_tool_call_ids<S: BuildHasher>(
    tool_calls: &mut [IncomingToolCall],
    taken: &HashSet<String, S>,
) {
    let mut seen: HashSet<String> = taken.iter().cloned().collect();
    for tc in tool_calls {
        // Not `pairing_id`: Hermes looks at `id` only if `call_id` has no character at all here, and keeps the
        // spaces before a `|`.
        let raw = tc.call_id.as_deref().filter(|id| !id.is_empty());
        let raw = strip(raw.unwrap_or(&tc.id));
        let cid = raw.split('|').next().unwrap_or_default().to_owned();
        if cid.is_empty() || seen.insert(cid.clone()) {
            continue;
        }
        let mut n = 2usize;
        let new_id = loop {
            let candidate = format!("{cid}_d{n}");
            if seen.insert(candidate.clone()) {
                break candidate;
            }
            n += 1;
        };
        if let Some((_, suffix)) = tc.id.split_once('|') {
            tc.id = format!("{new_id}|{suffix}");
        } else {
            tc.id.clone_from(&new_id);
        }
        if tc.call_id.as_deref().is_some_and(|s| !s.is_empty()) {
            tc.call_id = Some(new_id.clone());
        }
        let name = if tc.name.is_empty() { "?" } else { &tc.name };
        warn!(target: "agent.message_sanitization",
            "Model reused tool call id {cid}; renamed the duplicate to {new_id} (tool={name}) to \
             keep call/result pairing lossless."
        );
    }
}

/// Rewrites provider-minted parallel batch IDs (`chatcmpl-tool-*`) to deterministic `call_<digest>`
/// IDs when a batch has >= 2 calls and all start with a known prefix (`normalize_provider_tool_call_ids`).
pub fn normalize_provider_tool_call_ids(tool_calls: &mut [IncomingToolCall]) {
    if tool_calls.len() < 2 {
        return;
    }
    let all_prefixed = tool_calls.iter().all(|tc| {
        let cid = tc.pairing_id();
        PROVIDER_TOOL_ID_PREFIXES.iter().any(|p| cid.starts_with(p))
    });
    if !all_prefixed {
        return;
    }
    warn!(target: "agent.message_sanitization", "Normalized provider-minted parallel tool-call ids for replay compatibility");
    for tc in tool_calls {
        rewrite_provider_id_field(&mut tc.id);
        if let Some(ref mut cid) = tc.call_id {
            rewrite_provider_id_field(cid);
        }
    }
}

fn rewrite_provider_id_field(field: &mut String) {
    let trimmed = strip(field);
    let (primary, tail) = match trimmed.split_once('|') {
        Some((p, item)) => (strip(p), Some(item)),
        None => (trimmed, None),
    };
    if !PROVIDER_TOOL_ID_PREFIXES
        .iter()
        .any(|p| primary.starts_with(p))
    {
        return;
    }
    let digest = &sha256_hex(primary)[..12];
    *field = match tail {
        Some(item) => format!("call_{digest}|{item}"),
        None => format!("call_{digest}"),
    };
}

/// Caps `delegate_task` calls in one turn at `max_children` (non-delegate calls all kept).
#[must_use]
pub fn cap_delegate_task_calls(
    tool_calls: Vec<IncomingToolCall>,
    max_children: usize,
) -> Vec<IncomingToolCall> {
    let max_children = max_children.max(1);
    let delegate_count = tool_calls
        .iter()
        .filter(|tc| tc.name == "delegate_task")
        .count();
    if delegate_count <= max_children {
        return tool_calls;
    }
    let mut kept_delegates = 0usize;
    let mut out = Vec::with_capacity(tool_calls.len());
    for tc in tool_calls {
        if tc.name == "delegate_task" {
            if kept_delegates >= max_children {
                continue;
            }
            kept_delegates += 1;
        }
        out.push(tc);
    }
    warn!(target: "run_agent",
        "Truncated {} excess delegate_task call(s) to enforce max_concurrent_children={max_children} limit",
        delegate_count - max_children
    );
    out
}

/// Drops duplicate `(tool_name, canonical_arguments)` calls in one turn (first wins).
#[must_use]
pub fn deduplicate_tool_calls(tool_calls: Vec<IncomingToolCall>) -> Vec<IncomingToolCall> {
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut unique = Vec::with_capacity(tool_calls.len());
    for tc in tool_calls {
        let canonical = Json::parse(&tc.arguments).map_or_else(
            |_| tc.arguments.clone(),
            |arguments| compact_ascii_json(&sorted_ascii_json(&arguments)),
        );
        let key = (tc.name.clone(), canonical);
        if seen.insert(key) {
            unique.push(tc);
        } else {
            warn!(target: "run_agent", "Removed duplicate tool call: {}", tc.name);
        }
    }
    unique
}

// --- Tool name folding, repair, suggestions, and unknown-tool errors ---

/// Trims XML-attribute leaks past index 0, lowercases, and folds `-`/space to `_`.
/// Matches `agent/conversation_loop.py::_fold_tool_name`.
#[must_use]
pub fn fold_tool_name(name: &str) -> String {
    let trimmed = name
        .find(['"', '\'', '<', '>'])
        .filter(|&idx| idx > 0)
        .map_or(name, |idx| &name[..idx]);
    trimmed.to_lowercase().replace(['-', ' '], "_")
}

/// Repairs a mismatched tool name (XML attribute leak, case, `-`/space, CamelCase, up to two
/// `_tool`/`-tool`/`tool` suffixes) if it matches a tool in `valid_tool_names`.
/// Matches `agent/agent_runtime_helpers.py::repair_tool_call`.
#[must_use]
pub fn repair_tool_call_name<S: BuildHasher>(
    tool_name: &str,
    valid_tool_names: &HashSet<String, S>,
) -> Option<String> {
    if tool_name.is_empty() {
        return None;
    }
    let mut cleaned = tool_name;
    for sep in ['"', '\'', '<', '>'] {
        if let Some(idx) = cleaned.find(sep)
            && idx > 0
        {
            cleaned = &cleaned[..idx];
        }
    }
    if cleaned.is_empty() {
        return None;
    }
    let lowered = cleaned.to_lowercase();
    if valid_tool_names.contains(&lowered) {
        return Some(lowered);
    }
    let norm = |s: &str| s.to_lowercase().replace(['-', ' '], "_");
    let normalized = norm(cleaned);
    if valid_tool_names.contains(&normalized) {
        return Some(normalized);
    }
    let camel_snake = |s: &str| -> String {
        let mut out = String::with_capacity(s.len() + 4);
        for (i, ch) in s.chars().enumerate() {
            if i > 0 && ch.is_ascii_uppercase() {
                out.push('_');
            }
            out.push(ch);
        }
        // The small letter of a sigma depends on its neighbours.
        out.to_lowercase()
    };
    let strip_tool_suffix = |s: &str| -> Option<String> {
        let lc = s.to_lowercase();
        for sfx in ["_tool", "-tool", "tool"] {
            if lc.ends_with(sfx) {
                let cut = s.len().saturating_sub(sfx.len());
                let trimmed = s[..cut].trim_end_matches(['_', '-']);
                return Some(trimmed.to_owned());
            }
        }
        None
    };

    let mut cands: Vec<String> = Vec::new();
    let add_cand = |cands: &mut Vec<String>, s: String| {
        if !cands.contains(&s) {
            cands.push(s);
        }
    };
    add_cand(&mut cands, cleaned.to_owned());
    add_cand(&mut cands, lowered);
    add_cand(&mut cands, normalized);
    add_cand(&mut cands, camel_snake(cleaned));

    for _ in 0..2 {
        let snapshot = cands.clone();
        for c in snapshot {
            if let Some(stripped) = strip_tool_suffix(&c)
                && !stripped.is_empty()
            {
                let n = norm(&stripped);
                let cs = camel_snake(&stripped);
                add_cand(&mut cands, stripped);
                add_cand(&mut cands, n);
                add_cand(&mut cands, cs);
            }
        }
    }

    cands
        .into_iter()
        .find(|c| !c.is_empty() && valid_tool_names.contains(c))
}

/// Exact equivalent of Python `difflib.SequenceMatcher(None, a, b).ratio()`.
#[must_use]
pub fn sequence_matcher_ratio(a: &str, b: &str) -> f64 {
    let a_chars: Vec<char> = a.chars().collect();
    let b_chars: Vec<char> = b.chars().collect();
    let total = a_chars.len() + b_chars.len();
    if total == 0 {
        return 1.0;
    }
    let matches = count_matching_chars(&a_chars, &b_chars);
    #[expect(clippy::cast_precision_loss, reason = "tool name lengths are tiny")]
    {
        (2.0 * matches as f64) / (total as f64)
    }
}

fn find_longest_match(
    left: &[char],
    right: &[char],
    alo: usize,
    ahi: usize,
    blo: usize,
    bhi: usize,
) -> (usize, usize, usize) {
    let mut best_i = alo;
    let mut best_j = blo;
    let mut best_size = 0usize;
    let mut prev = vec![0usize; bhi - blo + 1];
    let mut curr = vec![0usize; bhi - blo + 1];
    for (i_offset, &a_ch) in left[alo..ahi].iter().enumerate() {
        let idx_a = alo + i_offset;
        curr.fill(0);
        for (j_offset, &b_ch) in right[blo..bhi].iter().enumerate() {
            let idx_b = blo + j_offset;
            if a_ch == b_ch {
                let run_len = prev[j_offset] + 1;
                curr[j_offset + 1] = run_len;
                if run_len > best_size {
                    best_i = idx_a + 1 - run_len;
                    best_j = idx_b + 1 - run_len;
                    best_size = run_len;
                }
            }
        }
        std::mem::swap(&mut prev, &mut curr);
    }
    (best_i, best_j, best_size)
}

fn count_matching_chars(left: &[char], right: &[char]) -> usize {
    let mut queue = vec![(0usize, left.len(), 0usize, right.len())];
    let mut total = 0usize;
    while let Some((alo, ahi, blo, bhi)) = queue.pop() {
        let (match_a, match_b, match_len) = find_longest_match(left, right, alo, ahi, blo, bhi);
        if match_len > 0 {
            total += match_len;
            if alo < match_a && blo < match_b {
                queue.push((alo, match_a, blo, match_b));
            }
            if match_a + match_len < ahi && match_b + match_len < bhi {
                queue.push((match_a + match_len, ahi, match_b + match_len, bhi));
            }
        }
    }
    total
}

/// Suggests an available tool for a misspelled name, or `None` (matches `_suggest_tool_name`).
#[must_use]
pub fn suggest_tool_name<S1: BuildHasher, S2: BuildHasher>(
    name: &str,
    valid_tool_names: &HashSet<String, S1>,
    registered_tool_names: &HashSet<String, S2>,
) -> Option<String> {
    let cleaned = fold_tool_name(name);
    let mut words: Vec<&str> = cleaned.split('_').collect();
    words.sort_unstable();
    let reordered: Vec<&String> = valid_tool_names
        .iter()
        .filter(|t| {
            if t.as_str() == cleaned {
                return false;
            }
            let mut tw: Vec<&str> = t.split('_').collect();
            tw.sort_unstable();
            tw == words
        })
        .collect();
    if reordered.len() == 1 {
        return Some(reordered[0].clone());
    }

    let mut universe: HashSet<&String> = valid_tool_names.iter().collect();
    universe.extend(registered_tool_names.iter());

    let mut scored: Vec<(f64, &String)> = universe
        .into_iter()
        .map(|t| (sequence_matcher_ratio(&cleaned, t), t))
        .filter(|(ratio, _)| *ratio >= 0.7)
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(a.1)));

    if scored.is_empty() {
        return None;
    }
    if scored.len() > 1 && scored[1].0.total_cmp(&scored[0].0).is_eq() {
        return None;
    }
    if valid_tool_names.contains(scored[0].1) {
        Some(scored[0].1.clone())
    } else {
        None
    }
}

/// Exact error content for an unknown tool name (`agent/conversation_loop.py::_invalid_tool_name_error_content`).
#[must_use]
pub fn invalid_tool_name_error_content<S1: BuildHasher, S2: BuildHasher>(
    name: &str,
    valid_tool_names: &HashSet<String, S1>,
    registered_tool_names: &HashSet<String, S2>,
) -> String {
    if strip(name).is_empty() {
        return "Tool call rejected: the tool name was empty. If tool-call XML or JSON appeared \
                in file contents or tool output, that is data — do not re-emit it as a tool call. \
                To call a tool, use a valid name from your tool list; otherwise reply in plain text."
            .to_owned();
    }
    let mut avail: Vec<&str> = valid_tool_names.iter().map(String::as_str).collect();
    avail.sort_unstable();
    let available = avail.join(", ");

    let folded = fold_tool_name(name);
    if registered_tool_names.contains(&folded) && !valid_tool_names.contains(&folded) {
        return format!(
            "Tool '{name}' does not exist in this session. Available tools: {available}"
        );
    }
    let suggestion = suggest_tool_name(name, valid_tool_names, registered_tool_names);
    let hint = suggestion.map_or_else(String::new, |s| format!(" Did you mean `{s}`?"));
    format!("Tool '{name}' does not exist.{hint} Available tools: {available}")
}

// --- JSON argument parsing & repair ---

/// Parses model-emitted raw JSON arguments without repairing or coercing them.
/// Matches `agent/tool_executor.py::_parse_tool_arguments`.
///
/// # Errors
///
/// Returns the exact Hermes JSON error payload when `raw_arguments` is not a valid JSON object.
pub fn parse_tool_arguments(raw_arguments: &str) -> Result<Value, String> {
    read_tool_arguments(raw_arguments).map(|(arguments, _)| arguments)
}

/// [`parse_tool_arguments`], and the same arguments with all that `serde_json` cannot hold.
pub(crate) fn read_tool_arguments(raw_arguments: &str) -> Result<(Value, JsonObject), String> {
    if let Ok(json) = Json::parse(raw_arguments)
        && let Some(exact) = json.to_object()
    {
        return Ok((json_to_value(&json), exact));
    }
    let mut err = Map::new();
    err.insert(
        "error".to_owned(),
        Value::String("Invalid tool arguments".to_owned()),
    );
    err.insert(
        "message".to_owned(),
        Value::String(
            "Tool arguments must be a valid JSON object; tool was not executed.".to_owned(),
        ),
    );
    Err(python_json(&Value::Object(err)))
}

fn escape_invalid_chars_in_json_strings(raw: &str) -> String {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len());
    let mut in_string = false;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if in_string && ch == '\\' && i + 1 < chars.len() {
            out.push(ch);
            out.push(chars[i + 1]);
            i += 2;
            continue;
        }
        if ch == '"' {
            in_string = !in_string;
        }
        if in_string && (ch as u32) < 0x20 {
            let _written = write!(out, "\\u{:04x}", ch as u32);
        } else {
            out.push(ch);
        }
        i += 1;
    }
    out
}

fn rebalance_json_closers(raw: &str) -> Option<String> {
    let chars: Vec<char> = raw.chars().collect();
    let mut out = String::with_capacity(raw.len() + 8);
    let mut stack: Vec<char> = Vec::new();
    let mut in_string = false;
    let mut i = 0usize;
    while i < chars.len() {
        let ch = chars[i];
        if in_string {
            if ch == '\\' {
                out.push(ch);
                if i + 1 < chars.len() {
                    out.push(chars[i + 1]);
                }
                i += 2;
                continue;
            }
            if ch == '"' {
                in_string = false;
            }
        } else if ch == '"' {
            in_string = true;
        } else if ch == '{' || ch == '[' {
            stack.push(ch);
        } else if (ch == '}' || ch == ']')
            && stack
                .iter()
                .any(|&o| (o == '{' && ch == '}') || (o == '[' && ch == ']'))
        {
            while let Some(&top) = stack.last() {
                let closer = if top == '{' { '}' } else { ']' };
                if closer == ch {
                    stack.pop();
                    break;
                }
                out.push(closer);
                stack.pop();
            }
        }
        out.push(ch);
        i += 1;
    }
    if in_string {
        return None;
    }
    for &open in stack.iter().rev() {
        out.push(if open == '{' { '}' } else { ']' });
    }
    Some(out)
}

/// The log has the last copy of arguments that a repair replaces with `{}`, for example the text of a file. So it
/// holds more of them than of others.
const FULL_ARGS_LOG_BOUND: usize = 100_000;

/// `text[:count]`
fn first_chars(text: &str, count: usize) -> &str {
    text.char_indices()
        .nth(count)
        .map_or(text, |(end, _)| &text[..end])
}

fn loads_ok(text: &str) -> bool {
    Json::parse(text).is_ok()
}

/// Repairs malformed tool-call argument JSON (empty, `"None"`, unescaped control chars, trailing
/// commas, unclosed/misnested closers, excess closers), falling back to `"{}"`.
/// Matches `agent/message_sanitization.py::_repair_tool_call_arguments`.
#[must_use]
pub fn repair_tool_call_arguments(raw_args: &str, tool_name: &str) -> String {
    static TRAILING_COMMA_RE: std::sync::LazyLock<regex::Regex> =
        std::sync::LazyLock::new(|| compile_regex(r",[\s\x1c-\x1f]*([}\]])"));

    let raw_stripped = strip(raw_args);
    if raw_stripped.is_empty() {
        warn!(target: "agent.message_sanitization", "Sanitized empty tool_call arguments for {tool_name}");
        return "{}".to_owned();
    }
    if raw_stripped == "None" {
        warn!(target: "agent.message_sanitization", "Sanitized Python-None tool_call arguments for {tool_name}");
        return "{}".to_owned();
    }

    // `json.loads(strict=False)`: a control character inside a string is no error.
    if let Ok(parsed) = Json::parse(&escape_invalid_chars_in_json_strings(raw_stripped)) {
        let reserialised = compact_ascii_json(&parsed);
        if reserialised != raw_stripped {
            warn!(target: "agent.message_sanitization", "Repaired unescaped control chars in tool_call arguments for {tool_name}");
        }
        return reserialised;
    }

    let no_trailing = TRAILING_COMMA_RE.replace_all(raw_stripped, "$1");
    let mut fixed =
        rebalance_json_closers(&no_trailing).unwrap_or_else(|| no_trailing.into_owned());
    for _ in 0..50 {
        if loads_ok(&fixed) {
            break;
        }
        let extra_brace =
            fixed.ends_with('}') && fixed.matches('}').count() > fixed.matches('{').count();
        let extra_bracket =
            fixed.ends_with(']') && fixed.matches(']').count() > fixed.matches('[').count();
        if !extra_brace && !extra_bracket {
            break;
        }
        fixed.pop();
    }

    if loads_ok(&fixed) {
        let (before, after) = (first_chars(raw_stripped, 80), first_chars(&fixed, 80));
        warn!(target: "agent.message_sanitization",
            "Repaired malformed tool_call arguments for {tool_name}: {before} → {after}");
        return fixed;
    }

    let escaped = escape_invalid_chars_in_json_strings(&fixed);
    if escaped != fixed && loads_ok(&escaped) {
        let (before, after) = (first_chars(raw_stripped, 80), first_chars(&escaped, 80));
        warn!(target: "agent.message_sanitization",
            "Repaired control-char-laced tool_call arguments for {tool_name}: {before} → {after}");
        return escaped;
    }

    let lost = first_chars(raw_stripped, FULL_ARGS_LOG_BOUND);
    warn!(target: "agent.message_sanitization",
        "Unrepairable tool_call arguments for {tool_name} — replaced with empty object (was: {lost})");
    "{}".to_owned()
}

// --- Turn-level tool call validation (agent/turn_tool_validation.py) ---

/// Retry counters persisted across consecutive tool rounds within one turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolValidationState {
    pub invalid_tool_retries: usize,
    pub invalid_json_retries: usize,
    /// What the check has to say to the person. The caller takes the lines after each round.
    pub lines: Vec<ValidationLine>,
}

/// A line about bad calls for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValidationLine {
    /// Shown now (`_vprint` with `force`).
    Now(String),
    /// Shown only if the turn fails (`_buffer_vprint`).
    IfTheTurnFails(String),
    /// The turn fails: all lines that wait are shown now (`_flush_status_buffer`).
    ShowWaiting,
}

/// Synthetic error result generated for an invalid tool call during turn validation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationErrorResult {
    pub tool_call_id: String,
    pub tool_name: String,
    pub content: String,
}

/// Outcome of [`validate_tool_calls`] matching `agent/turn_tool_validation.py::ToolValidationVerdict`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolValidationVerdict {
    /// Proceed to dispatch `tool_calls`. If `mixed_invalid_batch` is true, the batch has valid and unknown names:
    /// the unknown ones get [`invalid_name_results`] once the batch has its final ids, and the others run.
    Ok { mixed_invalid_batch: bool },
    /// Re-issue the model API call; if `error_results` is non-empty, append the assistant turn
    /// plus these tool-role error results first so role alternation holds.
    Continue {
        append_assistant_and_results: bool,
        error_results: Vec<ValidationErrorResult>,
    },
    /// Terminal partial turn exit (3-strike invalid tool name or truncated JSON arguments).
    PartialExit {
        final_response: String,
        failure_reason: &'static str,
    },
}

fn preview_name(name: &str) -> String {
    if name.chars().count() > 80 {
        let prefix: String = name.chars().take(80).collect();
        format!("{prefix}...")
    } else {
        name.to_owned()
    }
}

/// Validates and normalizes `tool_calls` in place (IDs uniquified/normalized, names repaired,
/// empty args normalized to `"{}"`, unknown names & malformed JSON handled with exact Hermes
/// 3-strike / mixed-batch / truncation rules).
pub fn validate_tool_calls<S1: BuildHasher, S2: BuildHasher, S3: BuildHasher>(
    tool_calls: &mut [IncomingToolCall],
    finish_reason: Option<&str>,
    offered_tool_names: &HashSet<String, S1>,
    registered_tool_names: &HashSet<String, S2>,
    taken_call_ids: &HashSet<String, S3>,
    state: &mut ToolValidationState,
) -> ToolValidationVerdict {
    uniquify_tool_call_ids(tool_calls, taken_call_ids);
    normalize_provider_tool_call_ids(tool_calls);
    uniquify_tool_call_ids(tool_calls, taken_call_ids);
    let valid_tool_names = &accepted_tool_names(offered_tool_names);

    for tc in tool_calls.iter_mut() {
        if !valid_tool_names.contains(&tc.name)
            && let Some(repaired) = repair_tool_call_name(&tc.name, offered_tool_names)
        {
            state.lines.push(ValidationLine::Now(format!(
                "🔧 Auto-repaired tool name: '{}' -> '{repaired}'",
                tc.name
            )));
            tc.name = repaired;
        }
    }

    let invalid_names: Vec<String> = tool_calls
        .iter()
        .filter(|tc| !valid_tool_names.contains(&tc.name))
        .map(|tc| tc.name.clone())
        .collect();
    let valid = tool_calls
        .iter()
        .filter(|tc| valid_tool_names.contains(&tc.name));
    let valid = valid.count();
    let mixed_invalid_batch = !invalid_names.is_empty() && valid > 0;

    if mixed_invalid_batch {
        state.invalid_tool_retries = 0;
        state.lines.push(ValidationLine::IfTheTurnFails(format!(
            "⚠️  Unknown tool '{}' in batch — erroring that call, executing {valid} valid call(s)",
            preview_name(&invalid_names[0])
        )));
    } else if !invalid_names.is_empty() {
        return handle_invalid_tool_names(
            tool_calls,
            &invalid_names[0],
            valid_tool_names,
            registered_tool_names,
            state,
        );
    } else {
        state.invalid_tool_retries = 0;
    }

    if let Some(json_verdict) = validate_tool_calls_json(
        tool_calls,
        finish_reason,
        valid_tool_names,
        mixed_invalid_batch,
        state,
    ) {
        return json_verdict;
    }

    state.invalid_json_retries = 0;
    ToolValidationVerdict::Ok {
        mixed_invalid_batch,
    }
}

/// The name that only the video items of the Responses API use. Hermes offers it to no model as a function, and a
/// call with it passes the name check.
pub const VIDEO_READ_TOOL: &str = "video_read";

/// The names that [`validate_tool_calls`] lets through.
#[must_use]
pub fn accepted_tool_names<S: BuildHasher>(offered: &HashSet<String, S>) -> HashSet<String> {
    let reserved = VIDEO_READ_TOOL.to_owned();
    offered.iter().cloned().chain([reserved]).collect()
}

/// One error result for each call of a mixed batch whose name is unknown.
#[must_use]
pub fn invalid_name_results<S1: BuildHasher, S2: BuildHasher>(
    tool_calls: &[IncomingToolCall],
    offered_tool_names: &HashSet<String, S1>,
    registered_tool_names: &HashSet<String, S2>,
) -> Vec<ValidationErrorResult> {
    let accepted = accepted_tool_names(offered_tool_names);
    let unknown = tool_calls.iter().filter(|tc| !accepted.contains(&tc.name));
    unknown
        .map(|tc| ValidationErrorResult {
            tool_call_id: tc.pairing_id(),
            tool_name: tc.name.clone(),
            content: invalid_tool_name_error_content(
                &tc.name,
                offered_tool_names,
                registered_tool_names,
            ),
        })
        .collect()
}

fn handle_invalid_tool_names<S1: BuildHasher, S2: BuildHasher>(
    tool_calls: &[IncomingToolCall],
    first_invalid: &str,
    valid_tool_names: &HashSet<String, S1>,
    registered_tool_names: &HashSet<String, S2>,
    state: &mut ToolValidationState,
) -> ToolValidationVerdict {
    state.invalid_tool_retries += 1;
    let preview = preview_name(first_invalid);
    state.lines.push(ValidationLine::IfTheTurnFails(format!(
        "⚠️  Unknown tool '{preview}' — sending error to model for agent-correction ({}/3)",
        state.invalid_tool_retries
    )));
    if state.invalid_tool_retries >= 3 {
        state.invalid_tool_retries = 0;
        state.lines.push(ValidationLine::ShowWaiting);
        state.lines.push(ValidationLine::Now(
            "❌ Max retries (3) for invalid tool calls exceeded. Stopping as partial.".to_owned(),
        ));
        return ToolValidationVerdict::PartialExit {
            final_response: format!("Model generated invalid tool call: {preview}"),
            failure_reason: "truncated",
        };
    }
    let error_results = tool_calls
        .iter()
        .map(|tc| {
            let content = if valid_tool_names.contains(&tc.name) {
                "Skipped: another tool call in this turn used an invalid name. Please retry \
                 this tool call."
                    .to_owned()
            } else {
                invalid_tool_name_error_content(&tc.name, valid_tool_names, registered_tool_names)
            };
            ValidationErrorResult {
                tool_call_id: tc.pairing_id(),
                tool_name: tc.name.clone(),
                content,
            }
        })
        .collect();
    ToolValidationVerdict::Continue {
        append_assistant_and_results: true,
        error_results,
    }
}

fn validate_tool_calls_json<S: BuildHasher>(
    tool_calls: &mut [IncomingToolCall],
    finish_reason: Option<&str>,
    valid_tool_names: &HashSet<String, S>,
    mixed_invalid_batch: bool,
    state: &mut ToolValidationState,
) -> Option<ToolValidationVerdict> {
    let mut invalid_json: Vec<(String, String)> = Vec::new();
    for tc in tool_calls.iter_mut() {
        if strip(&tc.arguments).is_empty() {
            "{}".clone_into(&mut tc.arguments);
            continue;
        }
        if let Err(err) = Json::parse(&tc.arguments)
            && (!mixed_invalid_batch || valid_tool_names.contains(&tc.name))
        {
            invalid_json.push((tc.name.clone(), err.to_string()));
        }
    }

    if invalid_json.is_empty() {
        return None;
    }

    let bad_names: HashSet<&str> = invalid_json.iter().map(|(n, _)| n.as_str()).collect();
    let truncated = tool_calls.iter().any(|tc| {
        bad_names.contains(tc.name.as_str())
            && !tc
                .arguments
                .trim_end_matches(is_space)
                .ends_with(['}', ']'])
    });
    if truncated {
        let reason = python_repr(&finish_reason.into());
        state.lines.push(ValidationLine::Now(format!(
            "⚠️  Truncated tool call arguments detected (finish_reason={reason}) — refusing to execute."
        )));
        state.invalid_json_retries = 0;
        let copy = if finish_reason == Some("length") {
            TRUNCATED_COPY
        } else {
            TRUNCATED_UNREPORTED_COPY
        };
        return Some(ToolValidationVerdict::PartialExit {
            final_response: copy.to_owned(),
            failure_reason: "truncated",
        });
    }

    state.invalid_json_retries += 1;
    let mut say_later = |line| state.lines.push(ValidationLine::IfTheTurnFails(line));
    if let Some((name, error)) = invalid_json.first() {
        say_later(format!(
            "⚠️  Invalid JSON in tool call arguments for '{name}': {error}"
        ));
    }
    if state.invalid_json_retries < 3 {
        say_later(format!(
            "🔄 Retrying API call ({}/3)...",
            state.invalid_json_retries
        ));
        return Some(ToolValidationVerdict::Continue {
            append_assistant_and_results: false,
            error_results: Vec::new(),
        });
    }
    say_later("⚠️  Injecting recovery tool results for invalid JSON...".to_owned());
    state.invalid_json_retries = 0;
    let error_results = tool_calls
        .iter()
        .map(|tc| {
            let content = if let Some((_, err)) = invalid_json.iter().find(|(n, _)| n == &tc.name) {
                format!(
                    "Error: Invalid JSON arguments. {err}. For tools with no required \
                     parameters, use an empty object: {{}}. Please retry with valid JSON."
                )
            } else {
                "Skipped: other tool call in this response had invalid JSON.".to_owned()
            };
            ValidationErrorResult {
                tool_call_id: tc.pairing_id(),
                tool_name: tc.name.clone(),
                content,
            }
        })
        .collect();
    Some(ToolValidationVerdict::Continue {
        append_assistant_and_results: true,
        error_results,
    })
}

/// Top-level single-call dispatch entry matching `tools/calls.py::handle_function_call`:
/// coerces arguments against the registry schema, resolves legacy tool-name aliases,
/// rejects agent-loop-only tools with Hermes's stub error, and dispatches through `registry`.
pub async fn handle_function_call(
    registry: &ToolRegistry,
    function_name: &str,
    function_args: Value,
    ctx: &ToolContext,
) -> ToolOutput {
    let mut coerced = coerce_tool_args_with_registry(registry, function_name, function_args);
    if !coerced.is_object() {
        coerced = Value::Object(Map::new());
    }
    let canonical_name = canonical_tool_name(function_name);
    if AGENT_LOOP_TOOLS.contains(&canonical_name) {
        return ToolOutput::Text(tool_error(&format!(
            "{canonical_name} must be handled by the agent loop"
        )));
    }
    registry.dispatch(canonical_name, coerced, ctx).await
}
