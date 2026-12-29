//! Tool result budgeting, head/tail truncation, failure classification, error sanitization, and secret redaction.
//!
//! Ported from Hermes Agent v1.0.8 `tools/results.py` and `agent/display.py::_detect_tool_failure`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{collections::HashMap, sync::LazyLock};

use fancy_regex::Regex as FancyRegex;
use ferrmes_redact::KnownSecrets;
use ferrmes_types::{Json, JsonObject, Wtf8};
use regex::Regex;
use serde_json::{Map, Value};
use tracing::info;

use crate::{
    browser_input::mask_typed_browser_text,
    context::ToolContext,
    json_fmt::{
        compile_fancy_regex, compile_regex, format_with_commas, json_loads, lossy,
        python_json_indent_1_sorted, python_json_indent_2, python_str, sha256_hex, strip,
    },
    registry::{MAX_TOOL_ERROR_CHARS, ToolRegistry},
    spillover::{Archives, SPILLOVER_SUBDIR},
    traits::ToolOutput,
};

// --- Budget constants ---

/// Rough characters per token used by Hermes's context budget estimator (`CHARS_PER_TOKEN`).
pub const CHARS_PER_TOKEN: usize = 4;
/// Default single-result threshold in characters (100,000).
pub const DEFAULT_RESULT_SIZE_CHARS: usize = 100_000;
/// Default per-turn aggregate tool output budget in characters (200,000).
pub const DEFAULT_TURN_BUDGET_CHARS: usize = 200_000;
/// Default inline preview length for spilled results (1,500).
pub const DEFAULT_PREVIEW_SIZE_CHARS: usize = 1_500;
/// Tighter default per-result threshold for `mcp_` tools (50,000).
pub const DEFAULT_MCP_RESULT_SIZE_CHARS: usize = 50_000;
/// Prefix identifying MCP tools for tighter budget thresholds.
pub const MCP_TOOL_PREFIX: &str = "mcp_";

const PER_RESULT_WINDOW_FRACTION: f64 = 0.15;
const PER_TURN_WINDOW_FRACTION: f64 = 0.30;
const MIN_RESULT_SIZE_CHARS: usize = 8_000;
const MIN_TURN_BUDGET_CHARS: usize = 16_000;

/// Head fraction for head/tail truncation (40% head / 60% tail).
pub const HEAD_RATIO: f64 = 0.4;

/// Persisted output XML-like tags matching Hermes `tools/results.py`.
pub const PERSISTED_OUTPUT_TAG: &str = "<persisted-output>";
pub const PERSISTED_OUTPUT_CLOSING_TAG: &str = "</persisted-output>";
const BUDGET_TOOL_NAME: &str = "__budget_enforcement__";

const ENVELOPE_METADATA_TAG: &str = "<mcp-result-metadata>";
const ENVELOPE_METADATA_CLOSING_TAG: &str = "</mcp-result-metadata>";
const TOOL_METADATA_TAG: &str = "<tool-result-metadata>";
const TOOL_METADATA_CLOSING_TAG: &str = "</tool-result-metadata>";
const MAX_RESULT_FILENAME_STEM: usize = 120;
const PREVIEW_TAIL_CHARS: usize = 400;
const PREVIEW_MARKER_SLACK: usize = 96;

/// Key set by a harness guardrail refusal so failure classifiers do not count it.
pub const GUARDRAIL_REFUSAL_KEY: &str = "guardrail_refusal";

/// File-mutating tool names whose landed result never counts as a failure.
pub const FILE_MUTATING_TOOL_NAMES: [&str; 2] = ["write_file", "patch"];

/// Tools pinned to infinite per-result threshold (`read_file`, `skill_view`).
pub const PINNED_INFINITE_TOOLS: [&str; 2] = ["read_file", "skill_view"];

static UNSAFE_FILENAME_CHARS: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"[^A-Za-z0-9_.-]+"));
static ARCHIVE_PATH_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?:^|[/\\])(?:spillover|hermes-results|pruned)[/\\][^/\\]+$"));
static PERSISTED_PATH_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?m)^Full output saved to: (.+)$"));
static FAILURE_MARKER_RE: LazyLock<FancyRegex> = LazyLock::new(|| {
    compile_fancy_regex(
        r#"(?i)"(?:error|failed)"(?!\s*:\s*(?:null|false|0|""|\[\]|\{\})\s*(?:[,}\]]|$))"#,
    )
});
static RATE_LIMIT_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?i)rate[\s_-]?limit|too many requests|\b429\b"));
static TOOL_ERROR_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    compile_regex(
        r"(?i)</?(?:tool_call|function_call|result|response|output|input|system|assistant|user)>",
    )
});
static TOOL_ERROR_FENCE_OPEN_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?m)^\s*```(?:json|xml|html|markdown)?\s*"));
static TOOL_ERROR_FENCE_CLOSE_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?m)\s*```\s*$"));
static TOOL_ERROR_CDATA_RE: LazyLock<Regex> =
    LazyLock::new(|| compile_regex(r"(?s)<!\[CDATA\[.*?\]\]>"));

/// Immutable budget constants matching Hermes `tools/results.py::BudgetConfig`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BudgetConfig {
    pub default_result_size: usize,
    pub turn_budget: usize,
    pub preview_size: usize,
    pub mcp_result_size: usize,
    pub tool_overrides: HashMap<String, usize>,
}

impl Default for BudgetConfig {
    fn default() -> Self {
        Self {
            default_result_size: DEFAULT_RESULT_SIZE_CHARS,
            turn_budget: DEFAULT_TURN_BUDGET_CHARS,
            preview_size: DEFAULT_PREVIEW_SIZE_CHARS,
            mcp_result_size: DEFAULT_MCP_RESULT_SIZE_CHARS,
            tool_overrides: HashMap::new(),
        }
    }
}

impl BudgetConfig {
    /// Resolves the per-result character threshold for `tool_name` (or `f64::INFINITY` if pinned/unbounded).
    ///
    /// Priority: pinned (`read_file`, `skill_view`) -> `tool_overrides` -> `mcp_` prefix
    /// (capped at `default_result_size`) -> `registry` per-tool (capped at `default_result_size`
    /// unless infinite) -> `default_result_size`.
    #[must_use]
    pub fn resolve_threshold(&self, tool_name: &str, registry: Option<&ToolRegistry>) -> f64 {
        if PINNED_INFINITE_TOOLS.contains(&tool_name) {
            return f64::INFINITY;
        }
        if let Some(&override_val) = self.tool_overrides.get(tool_name) {
            #[expect(
                clippy::cast_precision_loss,
                reason = "char budget fits well below 2^53"
            )]
            return override_val as f64;
        }
        if tool_name.starts_with(MCP_TOOL_PREFIX) {
            #[expect(
                clippy::cast_precision_loss,
                reason = "char budget fits well below 2^53"
            )]
            return self.mcp_result_size.min(self.default_result_size) as f64;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "char budget fits well below 2^53"
        )]
        let default_f = self.default_result_size as f64;
        let registry_val =
            registry.map_or(default_f, |r| r.get_max_result_size(tool_name, default_f));
        if registry_val.is_infinite() && registry_val.is_sign_positive() {
            return f64::INFINITY;
        }
        registry_val.min(default_f)
    }
}

/// Scales a [`BudgetConfig`] to a model's context window length (in tokens), matching
/// `tools/results.py::budget_for_context_window`.
#[must_use]
pub fn budget_for_context_window(
    context_length: Option<usize>,
    mcp_result_size: Option<usize>,
) -> BudgetConfig {
    let mcp = mcp_result_size
        .filter(|&v| v > 0)
        .unwrap_or(DEFAULT_MCP_RESULT_SIZE_CHARS);
    let Some(ctx_len) = context_length.filter(|&v| v > 0) else {
        return BudgetConfig {
            mcp_result_size: mcp,
            ..BudgetConfig::default()
        };
    };
    let window_chars = ctx_len.saturating_mul(CHARS_PER_TOKEN);
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped positive window char fractions match Python int(window_chars * frac)"
    )]
    let default_result_size = ((window_chars as f64 * PER_RESULT_WINDOW_FRACTION) as usize)
        .clamp(MIN_RESULT_SIZE_CHARS, DEFAULT_RESULT_SIZE_CHARS);
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "clamped positive window char fractions match Python int(window_chars * frac)"
    )]
    let turn_budget = ((window_chars as f64 * PER_TURN_WINDOW_FRACTION) as usize)
        .clamp(MIN_TURN_BUDGET_CHARS, DEFAULT_TURN_BUDGET_CHARS);
    BudgetConfig {
        default_result_size,
        turn_budget,
        preview_size: DEFAULT_PREVIEW_SIZE_CHARS,
        mcp_result_size: mcp,
        tool_overrides: HashMap::new(),
    }
}

// --- Head/tail truncation ---

/// Computes `(head, tail)` character budgets (40% head, 60% tail).
#[must_use]
pub fn head_tail_split(budget: usize) -> (usize, usize) {
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "matches Python int(budget * 0.4)"
    )]
    let head = (budget as f64 * HEAD_RATIO) as usize;
    (head, budget.saturating_sub(head))
}

/// Formats the canonical Hermes truncation notice.
#[must_use]
pub fn truncation_notice(omitted: usize, total: usize, label: &str, unit: &str) -> String {
    format!(
        "\n\n... [{label} TRUNCATED - {} {unit} omitted out of {} total] ...\n\n",
        format_with_commas(omitted),
        format_with_commas(total)
    )
}

/// Returns `text` unchanged if its character count fits `max_chars`; otherwise keeps 40% head
/// and 60% tail around [`truncation_notice`] (kept text equals `max_chars`, notice rides on top).
///
/// A cut through a key would leave a part of it that no later search finds. So the known keys go before the cut.
#[must_use]
pub fn truncate_head_tail(
    text: &str,
    max_chars: usize,
    label: &str,
    secrets: &KnownSecrets,
) -> String {
    if text.chars().count() <= max_chars {
        return text.to_owned();
    }
    let text = secrets.redact(text);
    let total = text.chars().count();
    if total <= max_chars {
        return text;
    }
    let (head, tail) = head_tail_split(max_chars);
    let omitted = total.saturating_sub(head + tail);
    let head_str: String = text.chars().take(head).collect();
    // `text[-0:]` of Python is the whole text.
    let tail = if tail == 0 { total } else { tail };
    let tail_str: String = text.chars().skip(total - tail).collect();
    format!(
        "{head_str}{}{tail_str}",
        truncation_notice(omitted, total, label, "chars")
    )
}

// --- Preview and pageable text ---

/// Truncates `content` at the last newline within `max_chars` (when past halfway), returning `(preview, has_more)`.
#[must_use]
pub fn generate_preview(content: &str, max_chars: usize) -> (String, bool) {
    let total = content.chars().count();
    if total <= max_chars {
        return (content.to_owned(), false);
    }
    let prefix: String = content.chars().take(max_chars).collect();
    if let Some(byte_nl) = prefix.rfind('\n') {
        let char_nl = prefix[..byte_nl].chars().count();
        if char_nl > max_chars / 2 {
            return (prefix[..=byte_nl].to_owned(), true);
        }
    }
    (prefix, true)
}

/// Structured result of decomposing a JSON/MCP tool output for spillover paging.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pageable {
    pub text: String,
    pub lead: String,
    pub trail: String,
    pub command_output: bool,
    pub preview_lead: String,
}

impl Pageable {
    fn plain(text: String) -> Self {
        Self {
            text,
            lead: String::new(),
            trail: String::new(),
            command_output: false,
            preview_lead: String::new(),
        }
    }

    fn content(&self) -> String {
        format!("{}{}{}", self.lead, self.text, self.trail)
    }
}

fn tool_metadata_block(fields: &JsonObject) -> String {
    let metadata = python_json_indent_1_sorted(&Json::from(fields));
    format!("{TOOL_METADATA_TAG}\n{metadata}\n{TOOL_METADATA_CLOSING_TAG}")
}

/// The longest text of a result goes on its own lines. A result where no text is half of the whole stays as it is.
fn pageable_tool_json(content: &str, payload: &JsonObject) -> Pageable {
    let mut longest: Option<(&Wtf8, String, usize)> = None;
    for (name, value) in payload.iter() {
        let Some(text) = value.to_text().map(|text| lossy(&text)) else {
            continue;
        };
        let length = text.chars().count();
        if longest.as_ref().is_none_or(|(_, _, most)| length > *most) {
            longest = Some((name, text, length));
        }
    }
    let content_length = content.chars().count();
    let longest = longest.filter(|(_, text, length)| {
        text.contains('\n') && !text.contains('\0') && length * 2 >= content_length
    });
    let Some((key, text, _)) = longest else {
        return pageable_search_result(content, payload);
    };

    let others = || payload.iter().filter(|(name, _)| *name != key);
    let owned = |(name, value): (&Wtf8, &Json)| (name.to_owned(), value.clone());
    let is_small = |(_, value): &(&Wtf8, &Json)| value.unhashable().is_none();
    let first = std::iter::once(("text_field".into(), Json::from(key)));
    let header = first.chain(others().filter(is_small).map(owned)).collect();
    let trailer: JsonObject = others()
        .filter(|member| !is_small(member))
        .map(owned)
        .collect();
    let trail = if trailer.is_empty() {
        String::new()
    } else {
        format!("\n\n{}\n", tool_metadata_block(&trailer))
    };
    Pageable {
        text,
        lead: format!("{}\n\n", tool_metadata_block(&header)),
        trail,
        command_output: payload.get("exit_code").is_some(),
        preview_lead: String::new(),
    }
}

/// The rows of a `search_files` result hide its counts, so the preview starts with them. The file stays JSON.
fn pageable_search_result(content: &str, payload: &JsonObject) -> Pageable {
    let is_int = |value: &&Json| {
        let mut letters = value.as_str().bytes();
        letters.all(|byte| byte == b'-' || byte.is_ascii_digit())
    };
    let mut page = Pageable::plain(content.to_owned());
    let total = payload.get("total_count").filter(is_int);
    let has_rows = ["files", "counts", "matches"]
        .iter()
        .any(|name| payload.get(name).is_some());
    if let Some(total) = total
        && has_rows
    {
        let mut fields = JsonObject::default();
        fields.insert("total_count", total.clone());
        for flag in ["total_count_is_lower_bound", "truncated"] {
            let value = payload.get(flag);
            if let Some(value) = value.filter(|value| matches!(value.as_str(), "true" | "false")) {
                fields.insert(flag, value.clone());
            }
        }
        page.preview_lead = format!("{}\n\n", tool_metadata_block(&fields));
    }
    page
}

/// Splits a JSON result into the text that `read_file` can page and the metadata around it (`_pageable_text`).
#[must_use]
pub fn pageable_text(content: &str) -> Pageable {
    const ENVELOPE_NAMES: [&str; 3] = ["result", "structuredContent", "_meta"];

    let payload = Json::parse(content).ok().and_then(|json| json.to_object());
    let Some(payload) = payload.filter(|payload| !payload.is_empty()) else {
        return Pageable::plain(content.to_owned());
    };
    let is_known = |name: &Wtf8| {
        name.as_str()
            .is_ok_and(|name| ENVELOPE_NAMES.contains(&name))
    };
    let result = payload.get("result");
    let Some(result) = result.filter(|_| payload.iter().all(|(name, _)| is_known(name))) else {
        return pageable_tool_json(content, &payload);
    };
    let text = result.to_text().filter(|text| !text.is_empty());
    let Some(text) = text.map(|text| lossy(&text)) else {
        return Pageable::plain(content.to_owned());
    };
    let mut extras = payload;
    extras.remove("result");
    let mut page = Pageable::plain(text);
    if !extras.is_empty() {
        let metadata = python_json_indent_1_sorted(&Json::from(&extras));
        page.trail =
            format!("\n\n{ENVELOPE_METADATA_TAG}\n{metadata}\n{ENVELOPE_METADATA_CLOSING_TAG}\n");
    }
    page
}

/// Renders a pageable version of a JSON or text archive (matching `pageable_archive_text`).
#[must_use]
pub fn pageable_archive_text(raw: &str, path: &str, max_line_length: usize) -> (String, bool) {
    let text = if path.strip_suffix(".json").is_some() {
        if strip(raw).starts_with('[')
            && let Ok(items) = Json::parse(raw)
        {
            python_json_indent_2(&items)
        } else {
            pageable_text(raw).content()
        }
    } else {
        raw.to_owned()
    };
    let width = max_line_length.max(1);
    let lines: Vec<&str> = text.split('\n').collect();
    if lines.iter().all(|line| line.chars().count() <= width) {
        return (text, false);
    }
    let mut wrapped = Vec::new();
    for line in lines {
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            wrapped.push(String::new());
        } else {
            for chunk in chars.chunks(width) {
                wrapped.push(chunk.iter().collect());
            }
        }
    }
    (wrapped.join("\n"), true)
}

fn head_tail_preview(page: &Pageable, max_chars: usize) -> Option<(String, bool)> {
    if !page.command_output {
        return None;
    }
    let lead_len = page.lead.chars().count();
    let output_len = page.text.chars().count();
    let avail = max_chars.checked_sub(lead_len)?;
    if output_len <= avail {
        return None;
    }
    let tail_target = output_len.min(PREVIEW_TAIL_CHARS.max(avail / 5));
    let mut tail: String = page.text.chars().skip(output_len - tail_target).collect();
    let tail_chars: Vec<char> = tail.chars().collect();
    if tail_chars.len() > 1
        && let Some(pos) = tail_chars[..tail_chars.len() - 1]
            .iter()
            .position(|&c| c == '\n')
    {
        tail = tail_chars[pos + 1..].iter().collect();
    }
    let tail_len = tail.chars().count();
    let head_budget = max_chars
        .checked_sub(lead_len)?
        .checked_sub(tail_len)?
        .checked_sub(PREVIEW_MARKER_SLACK)?;
    if head_budget == 0 || output_len.saturating_sub(tail_len) <= head_budget {
        return None;
    }
    let mut head: String = page.text.chars().take(head_budget).collect();
    if let Some(byte_nl) = head.rfind('\n') {
        let char_nl = head[..byte_nl].chars().count();
        if char_nl > head_budget / 2 {
            head.truncate(byte_nl + 1);
        }
    }
    let head_len = head.chars().count();
    let hidden = output_len.saturating_sub(head_len + tail_len);
    let marker = format!("\n[... {} chars elided ...]\n", format_with_commas(hidden));
    Some((format!("{}{head}{marker}{tail}", page.lead), false))
}

/// Builds a single safe filename for a tool result id (matching `_safe_result_filename`).
#[must_use]
pub fn safe_result_filename(tool_use_id: &str, ext: &str) -> String {
    let raw_id = if tool_use_id.is_empty() {
        "tool_result"
    } else {
        tool_use_id
    };
    let replaced = UNSAFE_FILENAME_CHARS.replace_all(raw_id, "_");
    let stripped = replaced.trim_matches(['.', '_', '-']);
    let changed = stripped != raw_id;
    let stem = if stripped.is_empty() {
        "tool_result"
    } else {
        stripped
    };
    let final_stem = if changed || stem.chars().count() > MAX_RESULT_FILENAME_STEM {
        let digest = &sha256_hex(raw_id)[..12];
        let clipped: String = stem.chars().take(MAX_RESULT_FILENAME_STEM).collect();
        let trimmed = clipped.trim_end_matches(['.', '_', '-']);
        let base = if trimmed.is_empty() {
            "tool_result"
        } else {
            trimmed
        };
        format!("{base}_{digest}")
    } else {
        stem.to_owned()
    };
    format!("{final_stem}.{ext}")
}

/// Formats the `<persisted-output>` replacement block matching `_build_persisted_message`.
#[must_use]
pub fn build_persisted_message(
    preview: &str,
    has_more: bool,
    original_size: usize,
    file_path: &str,
) -> String {
    #[expect(
        clippy::cast_precision_loss,
        reason = "display KB/MB matches Python float division"
    )]
    let size_kb = original_size as f64 / 1024.0;
    let size_str = if size_kb >= 1024.0 {
        format!("{:.1} MB", size_kb / 1024.0)
    } else {
        format!("{size_kb:.1} KB")
    };
    let more = if has_more { "\n..." } else { "" };
    format!(
        "{PERSISTED_OUTPUT_TAG}\n\
         This tool result was too large ({} characters, {size_str}).\n\
         Full output saved to: {file_path}\n\
         Use the read_file tool with offset and limit to access specific sections of this output.\n\
         Recovery: page through the saved file with read_file (offset/limit) or \
         process it with execute_code — do NOT re-request the same data from the \
         remote API; the archive is kept while this session's transcript references \
         it. If it is missing, inspect the current state before retrying — the call \
         that produced it may already have taken effect.\n\n\
         Preview (first {} chars):\n\
         {preview}{more}\n\
         {PERSISTED_OUTPUT_CLOSING_TAG}",
        format_with_commas(original_size),
        preview.chars().count(),
    )
}

/// Extracts the saved archive path from a `<persisted-output>` block, or `None`.
#[must_use]
pub fn extract_persisted_path(content: &str) -> Option<String> {
    if !content.contains(PERSISTED_OUTPUT_TAG) {
        return None;
    }
    PERSISTED_PATH_RE
        .captures(content)
        .and_then(|c| c.get(1))
        .map(|m| strip(m.as_str()).to_owned())
}

/// Extra `read_file` not-found metadata when `path` looks like an expired spillover/pruned archive.
#[must_use]
pub fn expired_archive_fields(path: &str) -> Map<String, Value> {
    let mut map = Map::new();
    if !ARCHIVE_PATH_RE.is_match(path) {
        return map;
    }
    map.insert("expired".to_owned(), Value::Bool(true));
    map.insert(
        "hint".to_owned(),
        Value::String(
            "This was a persisted tool result archive and it has expired (pruned with its \
             session or by the cache sweep); the full output is no longer recoverable. Inspect \
             the current state before re-running the original tool — the call that produced it \
             may already have taken effect."
                .to_owned(),
        ),
    );
    map
}

fn inline_truncated(preview: &str, tool_name: &str, original_len: usize) -> String {
    info!(target: "tools.results",
        "Inline-truncating large tool result: {tool_name} ({original_len} chars, no sandbox write)"
    );
    format!(
        "{preview}\n\n[Truncated: tool response was {} chars. \
         Full output could not be saved to sandbox.]",
        format_with_commas(original_len)
    )
}

/// Persists an oversized tool result to `$HERMES_HOME/cache/spillover/{safe_id}.txt` and returns
/// the `<persisted-output>` preview block, or falls back to inline truncation if disk write fails.
///
/// Matches Hermes `tools/results.py::maybe_persist_tool_result`. It reads and writes files, so async code calls it on
/// a thread that can wait.
#[must_use]
pub fn maybe_persist_tool_result(
    content: &str,
    tool_name: &str,
    tool_use_id: &str,
    archives: &Archives,
    config: &BudgetConfig,
    registry: Option<&ToolRegistry>,
    threshold_override: Option<f64>,
) -> String {
    let threshold =
        threshold_override.unwrap_or_else(|| config.resolve_threshold(tool_name, registry));
    let raw_len = content.chars().count();
    #[expect(
        clippy::cast_precision_loss,
        reason = "char count fits well below 2^53"
    )]
    if threshold.is_infinite() || (raw_len as f64) <= threshold {
        return content.to_owned();
    }

    let page = pageable_text(content);
    let persisted_content = page.content();
    let persisted_len = persisted_content.chars().count();
    let filename = safe_result_filename(tool_use_id, "txt");
    let (preview, has_more) = head_tail_preview(&page, config.preview_size).unwrap_or_else(|| {
        let combined = format!("{}{}", page.preview_lead, persisted_content);
        generate_preview(&combined, config.preview_size)
    });

    if let Some(path) = archives.write(&persisted_content, &filename, SPILLOVER_SUBDIR, false) {
        let path_str = path.to_string_lossy().into_owned();
        info!(target: "tools.results",
            "Persisted large tool result: {tool_name} ({tool_use_id}, {persisted_len} chars -> {path_str})"
        );
        return build_persisted_message(&preview, has_more, persisted_len, &path_str);
    }

    inline_truncated(&preview, tool_name, raw_len)
}

/// Spills oversized text parts of a [`ToolOutput`] (both `Text` and `Multimodal`).
#[must_use]
pub fn spill_tool_output(
    output: &ToolOutput,
    tool_name: &str,
    tool_use_id: &str,
    archives: &Archives,
    config: &BudgetConfig,
    registry: Option<&ToolRegistry>,
) -> ToolOutput {
    match output {
        ToolOutput::Text(text) => ToolOutput::Text(maybe_persist_tool_result(
            text,
            tool_name,
            tool_use_id,
            archives,
            config,
            registry,
            None,
        )),
        ToolOutput::Multimodal {
            content,
            text_summary,
        } => {
            let mut bounded_parts = Vec::with_capacity(content.len());
            let mut first_replacement: Option<String> = None;
            let mut spilled_count = 0usize;
            for part in content {
                if let Some(obj) = part.as_object()
                    && obj.get("type").and_then(Value::as_str) == Some("text")
                    && let Some(text) = obj.get("text").and_then(Value::as_str)
                {
                    let part_id = if spilled_count == 0 {
                        tool_use_id.to_owned()
                    } else {
                        format!("{tool_use_id}_part{spilled_count}")
                    };
                    let replaced = maybe_persist_tool_result(
                        text, tool_name, &part_id, archives, config, registry, None,
                    );
                    if replaced != text {
                        let mut next_obj = obj.clone();
                        next_obj.insert("text".to_owned(), Value::String(replaced.clone()));
                        if first_replacement.is_none() {
                            first_replacement = Some(replaced);
                        }
                        spilled_count += 1;
                        bounded_parts.push(Value::Object(next_obj));
                        continue;
                    }
                }
                bounded_parts.push(part.clone());
            }
            let Some(first_rep) = first_replacement else {
                return output.clone();
            };
            let threshold = config.resolve_threshold(tool_name, registry);
            #[expect(
                clippy::cast_precision_loss,
                reason = "char count fits well below 2^53"
            )]
            let new_summary = if (text_summary.chars().count() as f64) > threshold {
                first_rep
            } else {
                text_summary.clone()
            };
            ToolOutput::Multimodal {
                content: bounded_parts,
                text_summary: new_summary,
            }
        }
    }
}

/// Entry representing one tool result message for [`enforce_turn_budget`].
#[derive(Clone, Debug, PartialEq)]
pub struct TurnToolResult {
    pub tool_call_id: String,
    pub tool_name: String,
    pub output: ToolOutput,
}

/// Layer 3: spills the largest non-persisted tool results in a turn until aggregate text size
/// fits within `config.turn_budget`. `skill_view` is excluded (matches `enforce_turn_budget`).
pub fn enforce_turn_budget(
    results: &mut [TurnToolResult],
    archives: &Archives,
    config: &BudgetConfig,
) {
    let sizes: Vec<usize> = results
        .iter()
        .map(|msg| {
            if msg.tool_name == "skill_view" {
                0
            } else {
                msg.output.text_char_len()
            }
        })
        .collect();
    let mut total_size: usize = sizes.iter().sum();
    if total_size <= config.turn_budget {
        return;
    }

    let mut candidates: Vec<(usize, usize)> = sizes
        .iter()
        .enumerate()
        .filter(|&(idx, _)| {
            if results[idx].tool_name == "skill_view" {
                return false;
            }
            match &results[idx].output {
                ToolOutput::Multimodal { .. } => true,
                ToolOutput::Text(text) => !text.contains(PERSISTED_OUTPUT_TAG),
            }
        })
        .map(|(idx, &size)| (idx, size))
        .collect();
    candidates.sort_by_key(|item| std::cmp::Reverse(item.1));

    for (idx, size) in candidates {
        if total_size <= config.turn_budget {
            break;
        }
        let tool_use_id = if results[idx].tool_call_id.is_empty() {
            format!("budget_{idx}")
        } else {
            results[idx].tool_call_id.clone()
        };
        match &mut results[idx].output {
            ToolOutput::Multimodal {
                content,
                text_summary,
            } => {
                let spilled =
                    spill_largest_text_part(content, text_summary, &tool_use_id, archives, config);
                if let Some(saved) = spilled {
                    total_size = total_size.saturating_add_signed(-saved);
                    info!(target: "tools.results",
                        "Budget enforcement: persisted a text part of tool result {tool_use_id} ({saved} chars)"
                    );
                }
            }
            ToolOutput::Text(text) => {
                let replacement = maybe_persist_tool_result(
                    text,
                    BUDGET_TOOL_NAME,
                    &tool_use_id,
                    archives,
                    config,
                    None,
                    Some(0.0),
                );
                if replacement != *text {
                    let new_len = replacement.chars().count();
                    total_size = total_size.saturating_sub(size).saturating_add(new_len);
                    *text = replacement;
                    info!(target: "tools.results", "Budget enforcement: persisted tool result {tool_use_id} ({size} chars)");
                }
            }
        }
    }
}

/// Puts the largest text part of a multimodal result into an archive. Returns how many characters the result lost. A
/// short part gets longer, because its message has the path and the advice.
fn spill_largest_text_part(
    parts: &mut [Value],
    text_summary: &mut String,
    tool_use_id: &str,
    archives: &Archives,
    config: &BudgetConfig,
) -> Option<isize> {
    let texts = parts.iter_mut().enumerate().filter_map(|(index, part)| {
        let part = part.as_object_mut()?;
        let is_text = part.get("type").and_then(Value::as_str) == Some("text");
        match part.get_mut("text") {
            Some(Value::String(text)) if is_text && !text.contains(PERSISTED_OUTPUT_TAG) => {
                Some((index, text.chars().count(), text))
            }
            _ => None,
        }
    });
    // `max` of Python takes the first one of equal texts.
    let (index, old_len, text) = texts.rev().max_by_key(|&(_, length, _)| length)?;
    let replacement = maybe_persist_tool_result(
        text,
        BUDGET_TOOL_NAME,
        &format!("{tool_use_id}_part{index}"),
        archives,
        config,
        None,
        Some(0.0),
    );
    let new_len = replacement.chars().count();
    let saved = old_len.cast_signed() - new_len.cast_signed();
    if saved == 0 {
        return None;
    }
    if text_summary == text {
        text_summary.clone_from(&replacement);
    }
    *text = replacement;
    Some(saved)
}

// --- Secrets ---

/// Hides the values that this home got from a password manager. The model and the saved chat get each result after
/// this. A result gets no other search for keys here, because that would change source code that a tool reads
/// (`_redact_secret_source_content`).
#[must_use]
pub fn hide_known_secrets(output: ToolOutput, secrets: &KnownSecrets) -> ToolOutput {
    match output {
        ToolOutput::Text(text) => ToolOutput::Text(secrets.redact_sources(&text)),
        ToolOutput::Multimodal {
            mut content,
            text_summary,
        } => {
            for part in &mut content {
                if part["type"] == "text"
                    && let Some(Value::String(text)) = part.get_mut("text")
                {
                    *text = secrets.redact_sources(text);
                }
            }
            ToolOutput::Multimodal {
                content,
                text_summary: secrets.redact_sources(&text_summary),
            }
        }
    }
}

/// The arguments of a call for a list on the screen or for a log, without what the model types into a page. The tool
/// and the saved chat get the real arguments (`agent/display.py::redact_tool_args_for_display`).
#[must_use]
pub fn redact_tool_args_for_display(
    tool_name: &str,
    args: &Map<String, Value>,
    ctx: &ToolContext,
) -> Map<String, Value> {
    let mut args = args.clone();
    if tool_name == "browser_type"
        && let Some(Value::String(text)) = args.get_mut("text")
    {
        *text = ctx.redact_error(text);
    }
    if tool_name == "browser_exec"
        && let Some(Value::String(code)) = args.get_mut("code")
    {
        *code = ctx.redact_error(&mask_typed_browser_text(code));
    }
    args
}

// --- Failure classification & error sanitization ---

/// True when `result` is a JSON object with `"guardrail_refusal": true`.
#[must_use]
pub fn is_guardrail_refusal(result: &str) -> bool {
    json_loads(strip(result)).is_ok_and(|result| is_refusal(&result))
}

fn is_refusal(result: &Value) -> bool {
    result.get(GUARDRAIL_REFUSAL_KEY) == Some(&Value::Bool(true))
}

/// Last-resort text failure test: non-empty `"error"`/`"failed"` starting in the first 500 chars,
/// or a body starting with `"Error"`. Matches `tools/results.py::has_failure_marker`.
#[must_use]
pub fn has_failure_marker(result: &str) -> bool {
    if result.starts_with("Error") {
        return true;
    }
    let head: String = result.chars().take(600).collect();
    let mut byte_offset = 0usize;
    while byte_offset < head.len() {
        let Ok(Some(m)) = FAILURE_MARKER_RE.find_from_pos(&head, byte_offset) else {
            break;
        };
        let char_pos = head[..m.start()].chars().count();
        if char_pos < 500 {
            return true;
        }
        byte_offset = m.end().max(byte_offset + 1);
    }
    false
}

const RETRY_AFTER_KEYS: [&str; 4] = [
    "retry_after",
    "retryAfter",
    "retry_after_seconds",
    "retry_after_ms",
];

#[must_use]
pub fn is_truthy_value(val: &Value) -> bool {
    match val {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

fn truthy<'a>(data: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    data.get(key).filter(|value| is_truthy_value(value))
}

/// True when a failed result indicates backend rate limiting (429 / `retry_after` / rate-limit text).
#[must_use]
pub fn is_rate_limited(result: &str) -> bool {
    let Ok(parsed) = json_loads(strip(result)) else {
        let head: String = result.chars().take(500).collect();
        return RATE_LIMIT_RE.is_match(&head);
    };
    let Some(data) = parsed.as_object() else {
        return false;
    };
    if RETRY_AFTER_KEYS
        .iter()
        .any(|k| data.get(*k).is_some_and(is_truthy_value))
    {
        return true;
    }
    for status_key in ["status", "status_code", "code"] {
        if data.get(status_key).and_then(Value::as_f64) == Some(429.0) {
            return true;
        }
    }
    let error_text = match data.get("error") {
        Some(Value::Object(error)) => truthy(error, "message").or_else(|| error.get("code")),
        other => other,
    };
    (error_text.and_then(Value::as_str)).is_some_and(|text| RATE_LIMIT_RE.is_match(text))
}

/// Error text when a JSON-object result failed by shape (`status: failed|error`, or non-empty
/// `results` batch where every item has a truthy `error`).
#[must_use]
pub fn shape_failure_error(data: &Map<String, Value>) -> Option<String> {
    if let Some(status) = data.get("status").and_then(Value::as_str) {
        let lower = status.to_lowercase();
        if lower == "failed" || lower == "error" {
            return Some(status.to_owned());
        }
    }
    let items = data.get("results")?.as_array()?;
    if items.is_empty() || !items.iter().all(Value::is_object) {
        return None;
    }
    let errors: Vec<&Value> = items
        .iter()
        .filter_map(|item| {
            item.as_object()?
                .get("error")
                .filter(|v| is_truthy_value(v))
        })
        .collect();
    if errors.len() != items.len() {
        return None;
    }
    let first = errors[0];
    let message = first.as_object().and_then(|error| truthy(error, "message"));
    Some(python_str(message.unwrap_or(first)))
}

/// True when a `write_file` or `patch` result proves the mutation landed on disk.
#[must_use]
pub fn file_mutation_result_landed(tool_name: &str, result: &str) -> bool {
    if !FILE_MUTATING_TOOL_NAMES.contains(&tool_name) {
        return false;
    }
    let Ok(Value::Object(data)) = json_loads(strip(result)) else {
        return false;
    };
    if truthy(&data, "error").is_some() {
        return false;
    }
    match tool_name {
        "write_file" => data.contains_key("bytes_written"),
        "patch" => data.get("success").and_then(Value::as_bool) == Some(true),
        _ => false,
    }
}

/// The longest text of an error at the end of a line on the screen.
const ERROR_SUFFIX_MAX: usize = 48;
/// A terminal that does not work needs its whole reason, with the advice.
const LONG_SUFFIX_MAX: usize = 200;

fn suffix(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return format!(" [{text}]");
    }
    let start: String = text.chars().take(max - 3).collect();
    format!(" [{start}...]")
}

/// The text of an error, or only the name of a file that is missing (`_trim_error`).
fn error_suffix(message: &str) -> String {
    const NO_FILE: &str = "File not found:";

    let message = strip(message);
    let name = message
        .split_once(NO_FILE)
        .and_then(|(_, path)| strip(path).rsplit_once('/'));
    match name {
        Some((_, name)) => suffix(&format!("{NO_FILE} {name}"), ERROR_SUFFIX_MAX),
        None => suffix(message, ERROR_SUFFIX_MAX),
    }
}

fn degraded_suffix(data: &Map<String, Value>) -> String {
    let reason = truthy(data, "reason").or_else(|| truthy(data, "error"));
    let reason = reason.map_or_else(|| "terminal backend unavailable".to_owned(), python_str);
    let reason = strip(&reason);
    let hint = truthy(data, "retry_hint").map_or_else(String::new, python_str);
    match strip(&hint) {
        "" => suffix(reason, LONG_SUFFIX_MAX),
        hint => suffix(&format!("{reason} — {hint}"), LONG_SUFFIX_MAX),
    }
}

/// Tells if a result is a failure, and gives the text for the end of its line on the screen
/// (`agent/display.py::_detect_tool_failure`).
#[must_use]
pub fn classify_tool_failure(tool_name: &str, result: Option<&str>) -> (bool, String) {
    let success = (false, String::new());
    let Some(text) = result else {
        return success;
    };
    if file_mutation_result_landed(tool_name, text) {
        return success;
    }
    let parsed = json_loads(text).ok();
    let data = parsed.as_ref().and_then(Value::as_object);
    if parsed.as_ref().is_some_and(is_refusal) {
        return success;
    }
    // One sentence for the person. The model gets the longer text with `BLOCKED:`.
    if let Some(summary) = data.and_then(|data| truthy(data, "user_summary")) {
        return (true, suffix(&python_str(summary), LONG_SUFFIX_MAX));
    }
    if tool_name == "terminal" {
        // `None` and what is equal to 0 are a success.
        let is_failure = |code: &&Value| {
            !matches!(code, Value::Null | Value::Bool(false)) && code.as_f64() != Some(0.0)
        };
        let exit_code = data.and_then(|data| data.get("exit_code").filter(is_failure));
        let (Some(data), Some(exit_code)) = (data, exit_code) else {
            return success;
        };
        if data.get("status").and_then(Value::as_str) == Some("degraded") {
            return (true, degraded_suffix(data));
        }
        return match truthy(data, "error") {
            Some(error) => (true, error_suffix(&python_str(error))),
            None => (true, format!(" [exit {}]", python_str(exit_code))),
        };
    }
    let Some(data) = data else {
        // A part of a success can also say "error": only a result without a shape is judged by its words.
        let failed = has_failure_marker(text);
        return (failed, if failed { " [error]" } else { "" }.to_owned());
    };
    let failed = data.get("success") == Some(&Value::Bool(false));
    let is_full = |error: &str| error.contains("exceed the limit");
    if tool_name == "memory"
        && failed
        && data
            .get("error")
            .and_then(Value::as_str)
            .is_some_and(is_full)
    {
        return (true, " [full]".to_owned());
    }
    let error = truthy(data, "error").or_else(|| truthy(data, "message"));
    if let Some(error) = error.filter(|_| failed || data.contains_key("error")) {
        return (true, error_suffix(&python_str(error)));
    }
    shape_failure_error(data).map_or(success, |error| (true, error_suffix(&error)))
}

/// Failure detection on a [`ToolOutput`]; multimodal outputs are treated as successes.
#[must_use]
pub fn detect_tool_failure(tool_name: &str, output: &ToolOutput) -> (bool, String) {
    match output {
        ToolOutput::Text(text) => classify_tool_failure(tool_name, Some(text)),
        ToolOutput::Multimodal { .. } => (false, String::new()),
    }
}

/// Strips structural framing tokens (role tags, code fences, CDATA) from tool errors and caps at 2048 chars.
/// Matches `tools/results.py::_sanitize_tool_error`.
#[must_use]
pub fn sanitize_tool_error(error_msg: &str) -> String {
    if error_msg.is_empty() {
        return "[TOOL_ERROR] ".to_owned();
    }
    let s1 = TOOL_ERROR_TAG_RE.replace_all(error_msg, "");
    let s2 = TOOL_ERROR_FENCE_OPEN_RE.replace_all(&s1, "");
    let s3 = TOOL_ERROR_FENCE_CLOSE_RE.replace_all(&s2, "");
    let s4 = TOOL_ERROR_CDATA_RE.replace_all(&s3, "");
    let sanitized = if s4.chars().count() > MAX_TOOL_ERROR_CHARS {
        let prefix: String = s4.chars().take(MAX_TOOL_ERROR_CHARS - 3).collect();
        format!("{prefix}...")
    } else {
        s4.into_owned()
    };
    format!("[TOOL_ERROR] {sanitized}")
}
