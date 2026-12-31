//! Gateway streaming consumer with Hermes v1.0.8 parity.
//!
//! Ported from `gateway/stream_consumer.py`, `gateway/stream_consumer_transport.py`,
//! `gateway/stream_consumer_fallback.py`, `gateway/stream_consumer_fences.py`,
//! `gateway/stream_consumer_think.py`, `gateway/stream_consumer_redact.py`,
//! `gateway/response_filters.py`, and `gateway/config.py::StreamingConfig`
//! (MIT, see `test-kit/HERMES-LICENSE`).

use std::{
    collections::HashSet,
    future::Future,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, AtomicI64, Ordering},
    },
    time::Duration,
};

use ferrmes_channels::{
    ChatKind, DeliveryIds, Recipient, SendError, SendResult, Sent, TelegramChannel, TelegramRoute,
    TextUnit,
};
use ferrmes_redact::{KnownSecrets, Redactor};
use ferrmes_yaml::Yaml;
use regex::Regex;
use tokio::{
    sync::{mpsc, oneshot},
    time::{Instant, sleep},
};
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};
use unicode_general_category::{GeneralCategory, get_general_category};
use uuid::Uuid;

use super::media_extract::{
    MediaPolicy, has_pending_media_directive, strip_image_tags_for_display,
    strip_media_directives_for_display,
};

const LOG: &str = "gateway.stream_consumer";

/// Default streaming edit interval in seconds (Telegram ~1 edit/s envelope).
pub const DEFAULT_STREAMING_EDIT_INTERVAL: f64 = 0.8;
/// Default streaming buffer threshold in characters.
pub const DEFAULT_STREAMING_BUFFER_THRESHOLD: usize = 24;
/// Default streaming cursor suffix.
pub const DEFAULT_STREAMING_CURSOR: &str = " ▉";
/// Default fresh-final threshold in seconds (`0.0` disables fresh-final replacement).
pub const DEFAULT_FRESH_FINAL_AFTER_SECONDS: f64 = 0.0;
/// Default placeholder when closing an empty native stream at an approval boundary.
pub const DEFAULT_BOUNDARY_PLACEHOLDER: &str = "⏸ 等待审批中...";

const MAX_FLOOD_STRIKES: u32 = 3;
const MAX_EDIT_BACKOFF_SECS: f64 = 30.0;
const MAX_FALLBACK_FLOOD_RETRY_SECS: f64 = 5.0;
const MIN_NEW_MSG_CHARS: usize = 4;
const NO_EDIT_SENTINEL: &str = "__no_edit__";
const MARKER_LENGTH_CAP: usize = 64;

/// Global monotonic draft-id counter (49-bit random seed stays inside JS 2^53).
static DRAFT_ID_COUNTER: LazyLock<AtomicI64> = LazyLock::new(|| {
    let seed = i64::try_from(fastrand::u64(1..(1u64 << 49))).unwrap_or(1);
    AtomicI64::new(seed)
});

fn next_draft_id() -> i64 {
    DRAFT_ID_COUNTER.fetch_add(1, Ordering::Relaxed) + 1
}

/// Canonical streaming transport selection (`auto | draft | edit | off`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum StreamTransport {
    #[default]
    Auto,
    Draft,
    Edit,
    Off,
    Other(String),
}

impl StreamTransport {
    /// Normalize a YAML/string transport token as in Hermes `_normalize_transport_token`.
    #[must_use]
    pub fn from_yaml(value: Option<&Yaml>) -> Self {
        match value {
            None | Some(Yaml::Null | Yaml::Bool(true)) => Self::Auto,
            Some(Yaml::Bool(false)) => Self::Off,
            Some(other) => Self::parse(&other.to_text()),
        }
    }

    /// Normalize a raw string transport token.
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Self::Auto,
            "draft" => Self::Draft,
            "edit" => Self::Edit,
            "off" => Self::Off,
            other => Self::Other(other.to_owned()),
        }
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        match self {
            Self::Auto => "auto",
            Self::Draft => "draft",
            Self::Edit => "edit",
            Self::Off => "off",
            Self::Other(s) => s.as_str(),
        }
    }
}

/// Gateway-level streaming configuration parsed from `config.yaml` (`streaming:` section).
///
/// Mirrors `gateway/config.py::StreamingConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamingConfig {
    pub enabled: bool,
    pub transport: StreamTransport,
    pub edit_interval: f64,
    pub buffer_threshold: usize,
    pub cursor: String,
    pub fresh_final_after_seconds: f64,
}

impl Default for StreamingConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            transport: StreamTransport::Auto,
            edit_interval: DEFAULT_STREAMING_EDIT_INTERVAL,
            buffer_threshold: DEFAULT_STREAMING_BUFFER_THRESHOLD,
            cursor: DEFAULT_STREAMING_CURSOR.to_owned(),
            fresh_final_after_seconds: DEFAULT_FRESH_FINAL_AFTER_SECONDS,
        }
    }
}

impl StreamingConfig {
    /// Parse `StreamingConfig` from the `streaming` YAML mapping.
    #[must_use]
    pub fn from_yaml(data: Option<&Yaml>) -> Self {
        let Some(Yaml::Map(entries)) = data else {
            return Self::default();
        };
        if entries.is_empty() {
            return Self::default();
        }
        let map = data.unwrap_or(&Yaml::Null);
        let raw_transport = map.get("transport");
        let raw_mode = map.get("mode");
        let enabled = if let Some(raw_enabled) = map.get("enabled") {
            gateway_bool(raw_enabled, false)
        } else {
            raw_mode.is_some_and(|m| {
                !matches!(m, Yaml::Null)
                    && StreamTransport::from_yaml(Some(m)) != StreamTransport::Off
            })
        };
        let transport_src = raw_transport
            .filter(|v| !matches!(v, Yaml::Null))
            .or(raw_mode);
        let transport = StreamTransport::from_yaml(transport_src);
        let edit_interval = coerce_float(map.get("edit_interval"), DEFAULT_STREAMING_EDIT_INTERVAL);
        let buffer_threshold = coerce_usize(
            map.get("buffer_threshold"),
            DEFAULT_STREAMING_BUFFER_THRESHOLD,
        );
        let cursor = match map.get("cursor") {
            None => DEFAULT_STREAMING_CURSOR.to_owned(),
            Some(Yaml::Null) => String::new(),
            Some(other) => other.to_text(),
        };
        let fresh_final_after_seconds = coerce_float(
            map.get("fresh_final_after_seconds"),
            DEFAULT_FRESH_FINAL_AFTER_SECONDS,
        );
        Self {
            enabled,
            transport,
            edit_interval,
            buffer_threshold,
            cursor,
            fresh_final_after_seconds,
        }
    }

    /// The `streaming.enabled` master switch (`transport: off` also disables).
    #[must_use]
    pub fn globally_enabled(&self) -> bool {
        self.enabled && self.transport != StreamTransport::Off
    }

    /// Effective streaming for one platform (`None` follows global).
    /// A per-platform override can only narrow the global switch, never enable it on its own.
    #[must_use]
    pub fn enabled_for(&self, platform_override: Option<bool>) -> bool {
        self.globally_enabled() && platform_override.unwrap_or(true)
    }

    /// Effective streaming for `platform` given the full `config.yaml` root, applying Hermes
    /// `display.platforms.<platform>.streaming` defaults (`telegram: true`, `discord: false`,
    /// `slack: false`).
    #[must_use]
    pub fn enabled_for_platform(&self, root_config: Option<&Yaml>, platform: &str) -> bool {
        let override_val = platform_streaming_override(root_config, platform);
        self.enabled_for(override_val)
    }
}

/// Resolve `display.platforms.<platform>.streaming` with Hermes defaults.
#[must_use]
pub fn platform_streaming_override(root_config: Option<&Yaml>, platform: &str) -> Option<bool> {
    let explicit = root_config
        .and_then(|cfg| cfg.get("display"))
        .and_then(|display| display.get("platforms"))
        .and_then(|platforms| platforms.get(platform))
        .and_then(|plat| plat.get("streaming"))
        .filter(|val| !matches!(val, Yaml::Null));
    if let Some(val) = explicit {
        return Some(gateway_bool(val, false));
    }
    match platform.to_ascii_lowercase().as_str() {
        "telegram" => Some(true),
        "discord" | "slack" => Some(false),
        _ => None,
    }
}

/// Runtime config for a single [`StreamConsumer`] instance.
///
/// Mirrors `gateway/stream_consumer.py::StreamConsumerConfig`.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamConsumerConfig {
    pub edit_interval: f64,
    pub buffer_threshold: usize,
    pub cursor: String,
    pub buffer_only: bool,
    pub fresh_final_after_seconds: f64,
    pub transport: StreamTransport,
    pub chat_type: ChatKind,
    pub keeps_phone_numbers: bool,
}

impl Default for StreamConsumerConfig {
    fn default() -> Self {
        Self {
            edit_interval: DEFAULT_STREAMING_EDIT_INTERVAL,
            buffer_threshold: DEFAULT_STREAMING_BUFFER_THRESHOLD,
            cursor: DEFAULT_STREAMING_CURSOR.to_owned(),
            buffer_only: false,
            fresh_final_after_seconds: DEFAULT_FRESH_FINAL_AFTER_SECONDS,
            transport: StreamTransport::Edit,
            chat_type: ChatKind::Direct,
            keeps_phone_numbers: false,
        }
    }
}

impl StreamConsumerConfig {
    /// Build a consumer config from a parsed [`StreamingConfig`] and originating chat kind.
    #[must_use]
    pub fn from_streaming(cfg: &StreamingConfig, chat_type: ChatKind) -> Self {
        Self {
            edit_interval: cfg.edit_interval,
            buffer_threshold: cfg.buffer_threshold,
            cursor: cfg.cursor.clone(),
            buffer_only: false,
            fresh_final_after_seconds: cfg.fresh_final_after_seconds,
            transport: cfg.transport.clone(),
            chat_type,
            keeps_phone_numbers: false,
        }
    }
}

// ── Code-fence helpers (gateway/stream_consumer_fences.py) ───────────────────

static FENCED_REGION_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "compile-time constant regex literal")]
    Regex::new(r"(?s)```.*?```").expect("fenced region")
});

static TRAILING_FENCE_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "compile-time constant regex literal")]
    Regex::new(r"```[^`]*$").expect("trailing fence")
});

/// Replace each ```` ``` ```` with ```` \`\`\` ```` so text can be wrapped in an outer fence.
#[must_use]
pub fn escape_code_fences_for_display(text: &str) -> String {
    text.replace("```", "\\`\\`\\`")
}

/// `(start, end)` byte range of the opening ```` ``` ```` line left open by `text[..upto]`.
#[must_use]
pub fn open_code_fence_span(text: &str, upto: usize) -> Option<(usize, usize)> {
    let upto = floor_char_boundary(text, upto);
    let head = &text[..upto];
    if head.matches("```").count().is_multiple_of(2) {
        return None;
    }
    let start = head.rfind("```")?;
    let end = text[start..]
        .find('\n')
        .map_or(text.len(), |offset| start + offset);
    Some((start, end))
}

/// Append a closing ```` ``` ```` and/or `` ` `` if `text` has orphaned code markers.
#[must_use]
pub fn ensure_closed_code_fences(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let mut out = text.to_owned();
    if out.matches("```").count() % 2 == 1 {
        let trimmed = out.trim_end_matches('\n');
        out = format!("{trimmed}\n```");
    }
    let without_fences = FENCED_REGION_RE.replace_all(&out, "");
    let without_fences = TRAILING_FENCE_RE.replace_all(&without_fences, "");
    if without_fences.matches('`').count() % 2 == 1 {
        out.push('`');
    }
    out
}

/// Newline-preferred fence-balanced chunking (`split_text_fence_aware(..., prefer_paragraphs=False,
/// balance_fences=True)`).
#[must_use]
pub fn split_text_fence_aware(text: &str, limit: usize) -> Vec<String> {
    split_by(text, limit, TextUnit::Character)
}

fn split_by(text: &str, limit: usize, unit: TextUnit) -> Vec<String> {
    if text.is_empty() {
        return Vec::new();
    }
    balance_fences_across_chunks(chunk_newline_preferred(text, limit.max(1), unit))
}

fn length(text: &str, unit: TextUnit) -> usize {
    match unit {
        TextUnit::Character => text.chars().count(),
        TextUnit::Utf16 => text.encode_utf16().count(),
    }
}

/// The number of characters at the start of `text` that fit into `budget` (`_custom_unit_to_cp`).
fn characters_within(text: &str, budget: usize, unit: TextUnit) -> usize {
    let mut used = 0;
    let fits = |sign: &char| {
        used += match unit {
            TextUnit::Character => 1,
            TextUnit::Utf16 => sign.len_utf16(),
        };
        used <= budget
    };
    text.chars().take_while(fits).count()
}

/// The place in bytes where a part of at most `budget` ends: at a line break of its second half, or at the budget.
fn place_to_split(text: &str, budget: usize, unit: TextUnit) -> usize {
    let characters = characters_within(text, budget, unit);
    let most = nth_char_byte_offset(text, characters);
    let half = nth_char_byte_offset(text, characters / 2);
    let line_end = text[..most].rfind('\n');
    line_end.filter(|&place| place >= half).unwrap_or(most)
}

fn chunk_newline_preferred(text: &str, limit: usize, unit: TextUnit) -> Vec<String> {
    if length(text, unit) <= limit {
        return vec![text.to_owned()];
    }
    let split_limit = if text.contains("```") {
        limit.saturating_sub(16).max(limit / 2).max(1)
    } else {
        limit
    };
    let mut chunks = Vec::new();
    let mut remaining = text;
    while length(remaining, unit) > split_limit {
        // A sign that is wider than a very small limit still has to go into a part.
        let split_at = place_to_split(remaining, split_limit, unit).max(
            remaining
                .chars()
                .next()
                .map_or(remaining.len(), char::len_utf8),
        );
        chunks.push(remaining[..split_at].to_owned());
        remaining = remaining[split_at..].trim_start_matches('\n');
    }
    if !remaining.is_empty() {
        chunks.push(remaining.to_owned());
    }
    chunks
}

fn balance_fences_across_chunks(chunks: Vec<String>) -> Vec<String> {
    if chunks.len() <= 1 {
        return chunks;
    }
    let mut out = Vec::with_capacity(chunks.len());
    let mut carry_lang: Option<String> = None;
    for chunk in chunks {
        let body = match &carry_lang {
            Some(lang) => format!("```{lang}\n{chunk}"),
            None => chunk.clone(),
        };
        let (in_code, lang) = fence_state_after(
            &chunk,
            carry_lang.is_some(),
            carry_lang.as_deref().unwrap_or(""),
        );
        carry_lang = in_code.then_some(lang);
        if in_code {
            out.push(format!("{body}\n```"));
        } else {
            out.push(body);
        }
    }
    out
}

fn fence_state_after(chunk: &str, mut in_code: bool, initial_lang: &str) -> (bool, String) {
    let mut lang = initial_lang.to_owned();
    for line in chunk.split('\n') {
        if let Some(after) = line.trim().strip_prefix("```") {
            if in_code {
                in_code = false;
                lang.clear();
            } else {
                in_code = true;
                after
                    .split_whitespace()
                    .next()
                    .unwrap_or_default()
                    .clone_into(&mut lang);
            }
        }
    }
    (in_code, lang)
}

// ── Think-block filter (gateway/stream_consumer_think.py) ────────────────────

const THINK_OPEN_TAGS: &[&str] = &[
    "<think>",
    "<thinking>",
    "<reasoning>",
    "<thought>",
    "<reasoning_scratchpad>",
    "<思考>",
    "<反思>",
    "<推理>",
    "<推敲>",
    "<mm:think>",
];

const THINK_CLOSE_TAGS: &[&str] = &[
    "</think>",
    "</thinking>",
    "</reasoning>",
    "</thought>",
    "</reasoning_scratchpad>",
    "</思考>",
    "</反思>",
    "</推理>",
    "</推敲>",
    "</mm:think>",
];

static ORPHAN_CLOSE_TAG_RE: LazyLock<Regex> = LazyLock::new(|| {
    let alt = THINK_CLOSE_TAGS
        .iter()
        .map(|tag| regex::escape(tag))
        .collect::<Vec<_>>()
        .join("|");
    #[expect(clippy::expect_used, reason = "compile-time constant regex literal")]
    Regex::new(&format!(r"(?i)(?:{alt})[ \t\n\r]*")).expect("orphan close tag")
});

/// Stateful progressive `<think>`-block filter matching `StreamThinkFilterMixin`.
#[derive(Clone, Debug, Default)]
pub struct ThinkFilter {
    in_think_block: bool,
    think_buffer: String,
}

impl ThinkFilter {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn reset(&mut self) {
        self.in_think_block = false;
        self.think_buffer.clear();
    }

    /// Feed a delta, returning visible text to append to `accumulated`.
    pub fn feed(&mut self, delta: &str, accumulated_ends_boundary: bool) -> String {
        let mut buf = if self.think_buffer.is_empty() {
            delta.to_owned()
        } else {
            let mut combined = std::mem::take(&mut self.think_buffer);
            combined.push_str(delta);
            combined
        };
        let mut out = String::new();
        let mut acc_boundary = accumulated_ends_boundary;

        while !buf.is_empty() {
            if self.in_think_block {
                if let Some((idx, len)) = find_first_tag_ci(&buf, THINK_CLOSE_TAGS) {
                    self.in_think_block = false;
                    buf = buf.split_off(idx + len);
                } else {
                    let max_chars = THINK_CLOSE_TAGS
                        .iter()
                        .map(|t| t.chars().count())
                        .max()
                        .unwrap_or(0);
                    let char_len = buf.chars().count();
                    if char_len > max_chars {
                        let start = nth_char_byte_offset(&buf, char_len - max_chars);
                        self.think_buffer = buf[start..].to_owned();
                    } else {
                        self.think_buffer = buf;
                    }
                    return out;
                }
            } else if let Some((idx, len)) = earliest_open_tag(&buf, acc_boundary) {
                let prefix = &buf[..idx];
                if !prefix.is_empty() {
                    out.push_str(prefix);
                    acc_boundary = out.ends_with('\n');
                }
                self.in_think_block = true;
                buf = buf.split_off(idx + len);
            } else {
                let held_bytes = max_partial_suffix_bytes(&buf, THINK_OPEN_TAGS);
                if held_bytes > 0 {
                    let split = buf.len() - held_bytes;
                    let emit = &buf[..split];
                    if !emit.is_empty() {
                        out.push_str(emit);
                    }
                    self.think_buffer = buf[split..].to_owned();
                } else {
                    out.push_str(&strip_orphan_close_tags(&buf));
                }
                return out;
            }
        }
        out
    }

    /// Flush held-back text at stream end if not inside an unterminated think block.
    pub fn flush(&mut self) -> String {
        if self.think_buffer.is_empty() || self.in_think_block {
            return String::new();
        }
        let held = std::mem::take(&mut self.think_buffer);
        strip_orphan_close_tags(&held)
    }
}

/// Remove close tags with no matching open plus trailing whitespace.
#[must_use]
pub fn strip_orphan_close_tags(text: &str) -> String {
    if text.contains("</") {
        ORPHAN_CLOSE_TAG_RE.replace_all(text, "").into_owned()
    } else {
        text.to_owned()
    }
}

fn at_block_boundary(buf: &str, idx: usize, acc_boundary: bool) -> bool {
    if idx == 0 {
        return acc_boundary;
    }
    let preceding = &buf[..idx];
    match preceding.rfind('\n') {
        None => acc_boundary && preceding.trim().is_empty(),
        Some(last_nl) => preceding[last_nl + 1..].trim().is_empty(),
    }
}

fn find_first_tag_ci(buf: &str, tags: &[&str]) -> Option<(usize, usize)> {
    // Map lowercase byte offsets back safely for ASCII + CJK tags (all tags have equal byte
    // lengths in lowercase and original form for ASCII/CJK; handle general Unicode via char scan).
    let mut best: Option<(usize, usize)> = None;
    for (byte_idx, _) in buf.char_indices() {
        let tail = &buf[byte_idx..];
        for &tag in tags {
            if starts_with_ci(tail, tag) {
                let matched_len = ci_prefix_byte_len(tail, tag);
                if best.is_none_or(|(b_idx, _)| byte_idx < b_idx) {
                    best = Some((byte_idx, matched_len));
                }
            }
        }
        if best.is_some_and(|(b_idx, _)| b_idx == byte_idx) {
            break;
        }
    }
    best
}

fn earliest_open_tag(buf: &str, acc_boundary: bool) -> Option<(usize, usize)> {
    let mut best: Option<(usize, usize)> = None;
    for (byte_idx, _) in buf.char_indices() {
        if !at_block_boundary(buf, byte_idx, acc_boundary) {
            continue;
        }
        let tail = &buf[byte_idx..];
        for &tag in THINK_OPEN_TAGS {
            if starts_with_ci(tail, tag) {
                let matched_len = ci_prefix_byte_len(tail, tag);
                if best.is_none_or(|(b_idx, _)| byte_idx < b_idx) {
                    best = Some((byte_idx, matched_len));
                }
            }
        }
        if best.is_some() {
            break;
        }
    }
    best
}

fn max_partial_suffix_bytes(buf: &str, tags: &[&str]) -> usize {
    let max_tag_chars = tags.iter().map(|t| t.chars().count()).max().unwrap_or(0);
    if max_tag_chars <= 1 {
        return 0;
    }
    let char_positions: Vec<usize> = buf.char_indices().map(|(i, _)| i).collect();
    let total_chars = char_positions.len();
    let max_check = total_chars.min(max_tag_chars - 1);
    for len in (1..=max_check).rev() {
        let start = char_positions[total_chars - len];
        let suffix = &buf[start..];
        let suffix_lower = suffix.to_lowercase();
        if tags
            .iter()
            .any(|tag| tag.chars().count() > len && tag.starts_with(&suffix_lower))
        {
            return buf.len() - start;
        }
    }
    0
}

fn starts_with_ci(haystack: &str, needle_lower: &str) -> bool {
    let mut h_chars = haystack.chars();
    for n_ch in needle_lower.chars() {
        let Some(h_ch) = h_chars.next() else {
            return false;
        };
        if h_ch.to_lowercase().next() != Some(n_ch) {
            return false;
        }
    }
    true
}

fn ci_prefix_byte_len(haystack: &str, needle_lower: &str) -> usize {
    let count = needle_lower.chars().count();
    nth_char_byte_offset(haystack, count)
}

// ── Intentional silence markers (gateway/response_filters.py) ────────────────

const LIVE_GATEWAY_SILENT_MARKERS: &[&str] = &[
    "[SILENT]", "SILENT", "NO_REPLY", "NO REPLY", "[静默]", "静默", "[沉默]", "沉默", "[审核]",
    "审核",
];

static BRACKET_LEFT_WS_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "compile-time constant regex literal")]
    Regex::new(r"\[\s+").expect("bracket left ws")
});

static BRACKET_RIGHT_WS_RE: LazyLock<Regex> = LazyLock::new(|| {
    #[expect(clippy::expect_used, reason = "compile-time constant regex literal")]
    Regex::new(r"\s+\]").expect("bracket right ws")
});

fn strip_format_characters(text: &str) -> String {
    text.chars()
        .filter(|&ch| get_general_category(ch) != GeneralCategory::Format)
        .collect()
}

fn strip_bracket_padding(text: &str) -> String {
    let left = BRACKET_LEFT_WS_RE.replace_all(text, "[");
    BRACKET_RIGHT_WS_RE.replace_all(&left, "]").into_owned()
}

fn canonical_silence_candidate(text: &str) -> String {
    let cleaned = strip_format_characters(text);
    let upper = cleaned.trim().to_uppercase();
    let collapsed = upper.split_whitespace().collect::<Vec<_>>().join(" ");
    strip_bracket_padding(&collapsed)
}

fn is_edge_punctuation(ch: char) -> bool {
    if matches!(ch, '[' | ']') {
        return false;
    }
    matches!(
        get_general_category(ch),
        GeneralCategory::ConnectorPunctuation
            | GeneralCategory::DashPunctuation
            | GeneralCategory::OpenPunctuation
            | GeneralCategory::ClosePunctuation
            | GeneralCategory::InitialPunctuation
            | GeneralCategory::FinalPunctuation
            | GeneralCategory::OtherPunctuation
    )
}

fn strip_edge_silence_punctuation(text: &str) -> &str {
    text.trim_matches(is_edge_punctuation).trim()
}

fn canonical_silence_candidates(text: &str) -> Vec<String> {
    let stripped = text.trim();
    let char_len = stripped.chars().count();
    if char_len == 0 || char_len > MARKER_LENGTH_CAP {
        return Vec::new();
    }
    let depunctuated = strip_edge_silence_punctuation(stripped);
    if depunctuated == stripped {
        vec![canonical_silence_candidate(stripped)]
    } else {
        vec![
            canonical_silence_candidate(stripped),
            canonical_silence_candidate(depunctuated),
        ]
    }
}

/// True only when `response` is exactly an intentional silence marker (`NO_REPLY`, `[SILENT]`, etc.).
#[must_use]
pub fn is_intentional_silence_response(response: &str) -> bool {
    canonical_silence_candidates(response)
        .iter()
        .any(|c| LIVE_GATEWAY_SILENT_MARKERS.contains(&c.as_str()))
}

/// True while streamed `text` could still resolve to a silence marker.
#[must_use]
pub fn is_partial_silence_marker(text: &str) -> bool {
    canonical_silence_candidates(text).iter().any(|c| {
        !c.is_empty()
            && LIVE_GATEWAY_SILENT_MARKERS
                .iter()
                .any(|marker| marker.starts_with(c.as_str()))
    })
}

fn split_trailing_line(text: &str) -> (&str, &str) {
    let trimmed = text.trim_end();
    match trimmed.rsplit_once('\n') {
        Some((head, tail)) => (head.trim_end(), tail),
        None => ("", trimmed),
    }
}

/// Drop a silence marker that closes a real reply on its own line.
#[must_use]
pub fn strip_trailing_silence_marker(response: &str) -> String {
    let (head, tail) = split_trailing_line(response);
    if !head.trim().is_empty() && is_intentional_silence_response(tail) {
        head.to_owned()
    } else {
        response.to_owned()
    }
}

/// True while a streamed reply's last line could still become a trailing silence marker.
#[must_use]
pub fn ends_with_partial_silence_marker(text: &str) -> bool {
    let (head, tail) = split_trailing_line(text);
    !head.trim().is_empty() && is_partial_silence_marker(tail)
}

// ── Adapter trait ────────────────────────────────────────────────────────────

/// Platform adapter seam for [`StreamConsumer`].
///
/// Implemented for [`TelegramChannel`] and for deterministic test doubles.
pub trait StreamAdapter: Send + Sync {
    /// Whether this adapter supports ephemeral draft streaming for `(chat_id, chat_type)`.
    fn supports_draft_streaming(&self, _chat_id: &str, _chat_type: ChatKind) -> bool {
        false
    }

    /// Emit an ephemeral draft frame (`sendMessageDraft` in Telegram DMs).
    fn send_draft(
        &self,
        _to: &Recipient,
        _draft_id: i64,
        _text: &str,
    ) -> impl Future<Output = SendResult> + Send {
        async { Err(SendError::not_supported()) }
    }

    /// Send a new message (first send, fresh-final, commentary, or fallback chunk).
    fn send(&self, to: &Recipient, text: &str) -> impl Future<Output = SendResult> + Send;

    /// Edit an existing message in place (with topic/thread metadata and `finalize` flag).
    fn edit_in_topic(
        &self,
        to: &Recipient,
        message_id: &str,
        text: &str,
        finalize: bool,
    ) -> impl Future<Output = SendResult> + Send;

    /// Best-effort delete of a stale preview message.
    fn delete_message(
        &self,
        _chat_id: &str,
        _message_id: &str,
    ) -> impl Future<Output = bool> + Send {
        async { false }
    }

    /// Delete a message whose place a whole answer takes: `true` only once it is gone.
    fn delete_message_confirmed(
        &self,
        chat_id: &str,
        message_id: &str,
    ) -> impl Future<Output = bool> + Send {
        self.delete_message(chat_id, message_id)
    }

    /// Whether `delete_message` is genuinely supported (gates first-word fragment replacement).
    fn supports_delete(&self) -> bool {
        false
    }

    /// Per-chat maximum message length in Unicode scalar values.
    fn max_message_length(&self, _chat_id: &str) -> usize {
        4096
    }

    /// How the platform measures a text (`message_len_fn`).
    fn text_unit(&self) -> TextUnit {
        TextUnit::Character
    }

    /// The most that the text may grow to before it goes into more messages, if that is more than
    /// [`Self::max_message_length`].
    fn streaming_overflow_limit(&self) -> Option<usize> {
        None
    }

    /// Splits a text that is too long for its first message (`truncate_message`).
    fn split_first(&self, text: &str, limit: usize) -> Vec<String> {
        split_by(text, limit, self.text_unit())
    }

    /// Whether unchanged text still requires a `finalize=true` edit.
    fn requires_edit_finalize(&self) -> bool {
        false
    }

    /// Optional adapter hook overriding fresh-final replacement (`None` = no hook).
    fn prefers_fresh_final_streaming(&self, _text: &str, _chat_id: &str) -> Option<bool> {
        None
    }

    /// Whether a turn-final edit flood should enter fallback immediately without waiting for 3 strikes.
    fn fallback_on_final_edit_flood(&self) -> bool {
        false
    }

    /// Whether Telegram-style empty fallback should commit a fresh final send.
    fn resend_final_on_empty_stream_fallback(&self) -> bool {
        false
    }

    /// Whether draft frames must stay prefix-stable (skip synthetic closing code fences mid-stream).
    fn draft_stream_prefix_stable(&self) -> bool {
        false
    }

    /// Whether this chat's draft stream IS the final message (append-only cumulative transport).
    fn stream_is_message(&self, _chat_id: &str) -> bool {
        false
    }

    /// Best-effort seal of an abandoned open draft on turn death.
    fn abandon_open_draft(&self, _chat_id: &str, _text: &str) -> impl Future<Output = ()> + Send {
        async {}
    }

    /// Resume only unattempted tail chunks after an uncertain partial send.
    fn resume_partial_send(
        &self,
        _to: &Recipient,
        _error: &SendError,
    ) -> impl Future<Output = Option<SendResult>> + Send {
        async { None }
    }

    /// Whether the adapter supports native frame streaming (e.g. `WeCom`).
    fn supports_native_streaming(&self, _chat_type: ChatKind) -> bool {
        false
    }

    /// Send one native-stream frame; returns `true` if accepted.
    fn send_stream_frame(
        &self,
        _chat_id: &str,
        _text: &str,
        _finalize: bool,
        _reply_to: Option<&str>,
        _turn_id: &str,
    ) -> impl Future<Output = bool> + Send {
        async { false }
    }
}

impl StreamAdapter for TelegramChannel {
    fn supports_draft_streaming(&self, _chat_id: &str, chat_type: ChatKind) -> bool {
        Self::supports_draft_streaming(self, chat_type)
    }

    fn send_draft(
        &self,
        to: &Recipient,
        draft_id: i64,
        text: &str,
    ) -> impl Future<Output = SendResult> + Send {
        Self::send_draft(self, to, draft_id, text)
    }

    async fn send(&self, to: &Recipient, text: &str) -> SendResult {
        ferrmes_channels::Channel::send(self, to, text).await
    }

    fn edit_in_topic(
        &self,
        to: &Recipient,
        message_id: &str,
        text: &str,
        finalize: bool,
    ) -> impl Future<Output = SendResult> + Send {
        Self::edit_in_topic(self, to, message_id, text, finalize)
    }

    async fn delete_message(&self, chat_id: &str, message_id: &str) -> bool {
        ferrmes_channels::Channel::delete_message(self, chat_id, message_id).await
    }

    fn delete_message_confirmed(
        &self,
        chat_id: &str,
        message_id: &str,
    ) -> impl Future<Output = bool> + Send {
        Self::delete_message_confirmed(self, chat_id, message_id)
    }

    fn supports_delete(&self) -> bool {
        true
    }

    fn text_unit(&self) -> TextUnit {
        TextUnit::Utf16
    }

    fn streaming_overflow_limit(&self) -> Option<usize> {
        Self::streaming_overflow_limit(self)
    }

    fn split_first(&self, text: &str, limit: usize) -> Vec<String> {
        ferrmes_channels::split(text, limit, TextUnit::Utf16)
    }

    fn requires_edit_finalize(&self) -> bool {
        true
    }

    fn fallback_on_final_edit_flood(&self) -> bool {
        true
    }

    fn resend_final_on_empty_stream_fallback(&self) -> bool {
        true
    }

    fn resume_partial_send(
        &self,
        to: &Recipient,
        error: &SendError,
    ) -> impl Future<Output = Option<SendResult>> + Send {
        Self::resume_partial_send(self, to, error)
    }
}

// ── Queue items and thread-safe handle ───────────────────────────────────────

enum QueueItem {
    Delta(String),
    SegmentBreak,
    Commentary(String),
    ToolProgress(String),
    FinalText(String),
    Flush(oneshot::Sender<()>),
    ApprovalBoundary {
        placeholder: String,
        reason: String,
        reopen: bool,
        done: oneshot::Sender<bool>,
    },
    ReopenSeed,
    Done,
}

/// Thread-safe handle used by the agent worker to feed deltas and control signals into a running
/// [`StreamConsumer`].
#[derive(Clone)]
pub struct StreamHandle {
    tx: mpsc::UnboundedSender<QueueItem>,
    native_active: Arc<AtomicBool>,
    reopen_pending: Arc<AtomicBool>,
    cancelled: CancellationToken,
}

impl StreamHandle {
    /// Queue a text delta from the model stream.
    pub fn on_delta(&self, text: &str) {
        if !text.is_empty() {
            self.tx.send(QueueItem::Delta(text.to_owned())).ok();
        }
    }

    /// Finalize the current segment at a tool boundary and start a fresh message for subsequent text.
    pub fn on_segment_break(&self) {
        self.tx.send(QueueItem::SegmentBreak).ok();
    }

    /// Queue a completed interim assistant commentary message.
    pub fn on_commentary(&self, text: &str) {
        if !text.is_empty() {
            self.tx.send(QueueItem::Commentary(text.to_owned())).ok();
        }
    }

    /// Overlay a tool-progress line in a native-stream bubble until the next text delta.
    pub fn on_tool_progress(&self, line: &str) {
        if !line.is_empty() {
            self.tx.send(QueueItem::ToolProgress(line.to_owned())).ok();
        }
    }

    /// Queue an approval or clarify boundary. Resolves `true` once the consumer has closed cleanly.
    #[must_use]
    pub fn close_for_approval_prompt(
        &self,
        placeholder: Option<&str>,
        reason: &str,
        reopen: bool,
    ) -> oneshot::Receiver<bool> {
        let (tx, rx) = oneshot::channel();
        if !self.native_active.load(Ordering::Acquire) {
            tx.send(true).ok();
            return rx;
        }
        let item = QueueItem::ApprovalBoundary {
            placeholder: placeholder
                .filter(|s| !s.is_empty())
                .unwrap_or(DEFAULT_BOUNDARY_PLACEHOLDER)
                .to_owned(),
            reason: if reason.is_empty() {
                "Approval".to_owned()
            } else {
                reason.to_owned()
            },
            reopen,
            done: tx,
        };
        if self.tx.send(item).is_err() {
            // Consumer already exited.
        }
        rx
    }

    /// Request an eager native re-seed after a clarify answer (no-op unless reopen-pending).
    pub fn request_reopen_seed(&self) {
        if self.reopen_pending.load(Ordering::Acquire) {
            self.tx.send(QueueItem::ReopenSeed).ok();
        }
    }

    /// Barrier: resolves once all items queued before this call have been processed and flushed.
    #[must_use]
    pub fn flush_pending(&self) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        self.tx.send(QueueItem::Flush(tx)).ok();
        rx
    }

    /// Signal stream completion, optionally supplying the authoritative completed `final_text`.
    pub fn finish(&self, final_text: Option<String>) {
        if let Some(text) = final_text {
            self.tx.send(QueueItem::FinalText(text)).ok();
        }
        self.tx.send(QueueItem::Done).ok();
    }

    /// Ends the stream now. A last edit shows what came so far, and [`StreamConsumer::run`] still returns its outcome.
    pub fn cancel(&self) {
        self.cancelled.cancel();
    }
}

// ── Outcome and final delivery reconciliation ────────────────────────────────

/// Reconcilable summary returned when [`StreamConsumer::run`] completes.
#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors GatewayStreamConsumer's independent turn-final delivery flags"
)]
#[derive(Clone, Debug)]
pub struct StreamOutcome {
    pub already_sent: bool,
    pub final_response_sent: bool,
    pub final_content_delivered: bool,
    pub delivery_uncertain: bool,
    pub message_id: Option<String>,
    delivered_final_text: Option<String>,
    turn_split_delivery: bool,
    delivery_ambiguous: bool,
    has_doubtful_preview: bool,
    visible_prefix: String,
    delivered_commentary_texts: Vec<String>,
    delivered_segment_texts: Vec<String>,
    redactor: Arc<Redactor>,
    known_secrets: Arc<KnownSecrets>,
    keeps_phone_numbers: bool,
    media_policy: MediaPolicy,
}

impl StreamOutcome {
    /// Tri-state reconciliation of the recorded turn-final payload against `final_text`.
    ///
    /// - `Some(true)`: recorded payload (or an earlier segment/commentary) matches.
    /// - `Some(false)`: payload differs or payload-less split; gateway should send the final.
    /// - `None`: nothing recorded on a legacy/ambiguous path (caller trusts flags).
    #[must_use]
    pub fn delivered_final_matches(&self, final_text: &str) -> Option<bool> {
        let target = self.display_payload(final_text);
        if target.is_empty() {
            return None;
        }
        if let Some(delivered) = &self.delivered_final_text {
            return Some(delivered.trim() == target || self.has_delivered_text(final_text));
        }
        if self.turn_split_delivery {
            return Some(false);
        }
        if self.already_sent && self.has_delivered_text(final_text) {
            return Some(true);
        }
        if self.delivery_ambiguous {
            None
        } else {
            Some(false)
        }
    }

    /// True if `text` was already delivered as visible chat content.
    #[must_use]
    pub fn has_delivered_text(&self, text: &str) -> bool {
        let target = self.display_payload(text);
        if target.is_empty() {
            return false;
        }
        std::iter::once(self.visible_prefix.as_str())
            .chain(self.delivered_commentary_texts.iter().map(String::as_str))
            .chain(self.delivered_segment_texts.iter().map(String::as_str))
            .any(|sent| self.display_payload(sent) == target)
    }

    /// Like [`Self::has_delivered_text`], restricted to durable deliveries (excludes ephemeral drafts).
    #[must_use]
    pub fn has_durably_delivered_text(&self, text: &str) -> bool {
        let target = self.display_payload(text);
        if target.is_empty() {
            return false;
        }
        let prefix = self.already_sent.then_some(self.visible_prefix.as_str());
        prefix
            .into_iter()
            .chain(self.delivered_commentary_texts.iter().map(String::as_str))
            .chain(self.delivered_segment_texts.iter().map(String::as_str))
            .any(|sent| self.display_payload(sent) == target)
    }

    /// The answer went out in more than one message.
    #[must_use]
    pub const fn is_split(&self) -> bool {
        self.turn_split_delivery
    }

    /// The one message that holds the answer so far, if no other message can hold a part of it. An edit of this message
    /// never shows the answer twice (`owns_reconcilable_preview`).
    #[must_use]
    pub fn own_preview(&self) -> Option<&str> {
        let is_doubtful = self.turn_split_delivery
            || self.delivery_ambiguous
            || self.delivery_uncertain
            || self.has_doubtful_preview;
        self.editable_message().filter(|_| !is_doubtful)
    }

    /// The last message of the answer, if it can change.
    #[must_use]
    pub fn editable_message(&self) -> Option<&str> {
        let id = self.message_id.as_deref();
        id.filter(|id| !id.is_empty() && *id != NO_EDIT_SENTINEL)
    }

    /// The text as the chat shows it while it grows.
    #[must_use]
    pub fn for_display(&self, text: &str) -> String {
        clean_for_display(
            text,
            &self.redactor,
            &self.known_secrets,
            self.keeps_phone_numbers,
            &self.media_policy,
        )
    }

    fn display_payload(&self, text: &str) -> String {
        let cleaned = self.for_display(text);
        ensure_closed_code_fences(&cleaned).trim().to_owned()
    }
}

// ── Tick state ───────────────────────────────────────────────────────────────

#[expect(
    clippy::struct_excessive_bools,
    reason = "mirrors GatewayStreamConsumer's per-tick control flags"
)]
struct Tick {
    got_done: bool,
    got_segment_break: bool,
    got_flush: bool,
    flush_tx: Option<oneshot::Sender<()>>,
    got_reopen_seed: bool,
    approval_boundary: Option<(String, String, bool, oneshot::Sender<bool>)>,
    commentary_text: Option<String>,
    update_visible: bool,
    draft_final_fresh_send: bool,
}

impl Tick {
    fn new() -> Self {
        Self {
            got_done: false,
            got_segment_break: false,
            got_flush: false,
            flush_tx: None,
            got_reopen_seed: false,
            approval_boundary: None,
            commentary_text: None,
            update_visible: false,
            draft_final_fresh_send: false,
        }
    }

    const fn is_interim(&self) -> bool {
        !self.got_done && !self.got_segment_break && self.commentary_text.is_none()
    }
}

struct SegmentDelivery {
    message_id: String,
    created_at: Option<Instant>,
    prior_text: String,
    prior_ids: HashSet<String>,
}

// ── StreamConsumer ───────────────────────────────────────────────────────────

/// Async streaming consumer driving DM drafts (`send_draft`) and progressive edits
/// (`edit_in_topic`) with mandatory egress redaction, fence closing, think filtering,
/// flood backoff, segment breaks, approval boundaries, fresh-final replacement, and
/// final delivery reconciliation.
#[expect(
    clippy::struct_excessive_bools,
    reason = "ports GatewayStreamConsumer's independent transport and delivery state flags directly"
)]
pub struct StreamConsumer<A: StreamAdapter> {
    adapter: Arc<A>,
    recipient: Recipient,
    cfg: StreamConsumerConfig,
    redactor: Arc<Redactor>,
    known_secrets: Arc<KnownSecrets>,
    media_policy: MediaPolicy,
    turn_id: String,
    run_still_current: Arc<dyn Fn() -> bool + Send + Sync>,
    on_new_message: Arc<dyn Fn() + Send + Sync>,
    cancelled: CancellationToken,
    rx: mpsc::UnboundedReceiver<QueueItem>,
    native_active_flag: Arc<AtomicBool>,
    reopen_pending_flag: Arc<AtomicBool>,

    safe_limit: usize,
    preview_message_ids: HashSet<String>,
    already_sent: bool,
    edit_supported: bool,
    last_edit_time: Option<Instant>,
    last_edit_overflowed: bool,
    flood_strikes: u32,
    current_edit_interval: f64,
    delivered_commentary_texts: Vec<String>,
    delivered_segment_texts: Vec<String>,
    last_segment_delivery: Option<SegmentDelivery>,
    superseded_reply_ids: HashSet<String>,
    think: ThinkFilter,

    // Per-message (segment) state.
    message_id: Option<String>,
    message_created_at: Option<Instant>,
    accumulated: String,
    stream_ledger: String,
    redacted_prefix: String,
    settled_for: String,
    last_sent_text: String,
    fallback_final_send: bool,
    fallback_prefix: String,
    fallback_preserve_partial_messages: bool,
    segment_preview_message_ids: HashSet<String>,
    preview_uncertain: bool,
    tool_progress_lines: Vec<String>,
    tool_progress_active: bool,
    fragment_cut: Option<usize>,

    // Turn-final delivery flags.
    final_response_sent: bool,
    final_content_delivered: bool,
    delivered_final_text: Option<String>,
    turn_split_delivery: bool,
    delivery_ambiguous: bool,
    delivery_uncertain: bool,

    // Transport state.
    use_draft_streaming: bool,
    draft_id: Option<i64>,
    draft_failures: u32,
    draft_retry_until: Option<Instant>,
    egress_declined: bool,
    use_native_streaming: bool,
    native_stream_opened: bool,
    awaiting_reopen_after_boundary: bool,
    reopen_seeded_eagerly: bool,
}

impl<A: StreamAdapter> StreamConsumer<A> {
    /// Create a consumer and its thread-safe [`StreamHandle`].
    #[must_use]
    pub fn new(
        adapter: Arc<A>,
        recipient: Recipient,
        cfg: StreamConsumerConfig,
        redactor: Arc<Redactor>,
        known_secrets: Arc<KnownSecrets>,
        media_policy: MediaPolicy,
    ) -> (Self, StreamHandle) {
        let (tx, rx) = mpsc::unbounded_channel();
        let native_active_flag = Arc::new(AtomicBool::new(false));
        let reopen_pending_flag = Arc::new(AtomicBool::new(false));
        let edit_interval = cfg.edit_interval;
        let cancelled = CancellationToken::new();
        let handle = StreamHandle {
            tx,
            cancelled: cancelled.clone(),
            native_active: Arc::clone(&native_active_flag),
            reopen_pending: Arc::clone(&reopen_pending_flag),
        };
        let consumer = Self {
            adapter,
            recipient,
            cfg,
            redactor,
            known_secrets,
            media_policy,
            turn_id: Uuid::new_v4().to_string(),
            run_still_current: Arc::new(|| true),
            on_new_message: Arc::new(|| ()),
            cancelled,
            rx,
            native_active_flag,
            reopen_pending_flag,
            safe_limit: 4000,
            preview_message_ids: HashSet::new(),
            already_sent: false,
            edit_supported: true,
            last_edit_time: None,
            last_edit_overflowed: false,
            flood_strikes: 0,
            current_edit_interval: edit_interval,
            delivered_commentary_texts: Vec::new(),
            delivered_segment_texts: Vec::new(),
            last_segment_delivery: None,
            superseded_reply_ids: HashSet::new(),
            think: ThinkFilter::new(),
            message_id: None,
            message_created_at: None,
            accumulated: String::new(),
            stream_ledger: String::new(),
            redacted_prefix: String::new(),
            settled_for: String::new(),
            last_sent_text: String::new(),
            fallback_final_send: false,
            fallback_prefix: String::new(),
            fallback_preserve_partial_messages: false,
            segment_preview_message_ids: HashSet::new(),
            preview_uncertain: false,
            tool_progress_lines: Vec::new(),
            tool_progress_active: false,
            fragment_cut: None,
            final_response_sent: false,
            final_content_delivered: false,
            delivered_final_text: None,
            turn_split_delivery: false,
            delivery_ambiguous: false,
            delivery_uncertain: false,
            use_draft_streaming: false,
            draft_id: None,
            draft_failures: 0,
            draft_retry_until: None,
            egress_declined: false,
            use_native_streaming: false,
            native_stream_opened: false,
            awaiting_reopen_after_boundary: false,
            reopen_seeded_eagerly: false,
        };
        (consumer, handle)
    }

    /// Attach a turn-validity predicate (returns `false` after `/new` or `/stop`).
    #[must_use]
    pub fn with_run_still_current(
        mut self,
        check: impl Fn() -> bool + Send + Sync + 'static,
    ) -> Self {
        self.run_still_current = Arc::new(check);
        self
    }

    /// Hears of each new message with a text of the model, so that a list of tool calls goes on below it.
    #[must_use]
    pub fn with_on_new_message(mut self, hear: impl Fn() + Send + Sync + 'static) -> Self {
        self.on_new_message = Arc::new(hear);
        self
    }

    /// Drive the streaming loop until `finish()`, `cancel()` or channel close, returning [`StreamOutcome`].
    pub async fn run(mut self) -> StreamOutcome {
        let cancelled = self.cancelled.clone();
        if cancelled.run_until_cancelled(self.stream()).await.is_none() {
            self.on_cancelled().await;
        }
        self.wake_flush_waiters();
        self.into_outcome()
    }

    /// Only an edit that worked confirms the delivery: a part of an answer may be just "Let me search…".
    async fn on_cancelled(&mut self) {
        if self.message_id.is_none() {
            self.abandon_native_stream().await;
            return;
        }
        if self.accumulated.is_empty() {
            return;
        }
        let shown = self.accumulated.clone();
        if self.send_or_edit(&shown, true, false, false).await && !self.final_response_sent {
            self.mark_final_delivered(Some(&shown));
        }
    }

    async fn stream(&mut self) {
        let raw_limit = self.adapter.max_message_length(&self.recipient.chat_id);
        let raw_limit = raw_limit.max(self.adapter.streaming_overflow_limit().unwrap_or(0));
        let cursor_len = length(&self.cfg.cursor, self.adapter.text_unit());
        self.safe_limit = raw_limit.saturating_sub(cursor_len + 100).max(500);
        self.start_transports().await;

        loop {
            if self.turn_reset() {
                self.abandon_native_stream().await;
                break;
            }
            let mut tick = self.drain_queue();

            if let Some((placeholder, reason, reopen, done)) = tick.approval_boundary.take() {
                self.handle_approval_boundary(&placeholder, &reason, reopen, done)
                    .await;
                continue;
            }
            if tick.got_reopen_seed {
                self.eager_reopen_seed().await;
                continue;
            }

            if tick.got_done {
                let flushed = self.think.flush();
                self.append_accumulated(&flushed);
                if is_intentional_silence_response(&self.clean_for_display(&self.accumulated)) {
                    self.suppress_silence_marker().await;
                    break;
                }
                self.accumulated = strip_trailing_silence_marker(&self.accumulated);
            }

            if self.should_edit(&tick)
                && (!self.accumulated.is_empty()
                    || (self.use_native_streaming && self.tool_progress_active))
            {
                let sent_heads = self
                    .seal_overflow_heads(tick.got_done, self.tick_ends_text(&tick))
                    .await;
                if sent_heads && self.turn_reset() {
                    self.abandon_native_stream().await;
                    break;
                }
                if !self.use_native_streaming && self.first_send_overflows() {
                    if self.split_first_send(&tick).await {
                        break;
                    }
                    if self.turn_reset() {
                        self.abandon_native_stream().await;
                        break;
                    }
                }
                if !self.use_native_streaming && self.first_send_overflows() {
                    signal_flush(tick.flush_tx.take());
                    sleep(Duration::from_millis(50)).await;
                    continue;
                }
                self.push_update(&mut tick).await;
                if self.turn_reset() {
                    self.abandon_native_stream().await;
                    break;
                }
            }

            if tick.got_done {
                self.finalize_turn(&tick).await;
                break;
            }

            if let Some(commentary) = tick.commentary_text.take() {
                self.deliver_commentary(&commentary).await;
            }
            if tick.got_segment_break {
                self.end_segment(&tick).await;
            }
            if tick.got_flush {
                signal_flush(tick.flush_tx.take());
            }

            sleep(Duration::from_millis(50)).await;
        }
    }

    fn into_outcome(self) -> StreamOutcome {
        let visible_prefix = self.visible_prefix();
        StreamOutcome {
            already_sent: self.already_sent,
            final_response_sent: self.final_response_sent,
            final_content_delivered: self.final_content_delivered,
            delivery_uncertain: self.delivery_uncertain,
            message_id: self.message_id,
            delivered_final_text: self.delivered_final_text,
            turn_split_delivery: self.turn_split_delivery,
            delivery_ambiguous: self.delivery_ambiguous,
            has_doubtful_preview: self.preview_uncertain
                || self.egress_declined
                || self.use_native_streaming,
            visible_prefix,
            delivered_commentary_texts: self.delivered_commentary_texts,
            delivered_segment_texts: self.delivered_segment_texts,
            redactor: self.redactor,
            known_secrets: self.known_secrets,
            keeps_phone_numbers: self.cfg.keeps_phone_numbers,
            media_policy: self.media_policy,
        }
    }

    fn turn_reset(&self) -> bool {
        !(self.run_still_current)()
    }

    fn sync_flags(&self) {
        self.native_active_flag
            .store(self.use_native_streaming, Ordering::Release);
        self.reopen_pending_flag
            .store(self.reopen_seed_pending(), Ordering::Release);
    }

    fn reopen_seed_pending(&self) -> bool {
        self.use_native_streaming
            && self.awaiting_reopen_after_boundary
            && !self.native_stream_opened
    }

    fn reset_message_state(&mut self) {
        self.message_id = None;
        self.message_created_at = None;
        self.accumulated.clear();
        self.stream_ledger.clear();
        self.redacted_prefix.clear();
        self.settled_for.clear();
        self.last_sent_text.clear();
        self.fallback_final_send = false;
        self.fallback_prefix.clear();
        self.fallback_preserve_partial_messages = false;
        self.segment_preview_message_ids.clear();
        self.preview_uncertain = false;
        self.tool_progress_lines.clear();
        self.tool_progress_active = false;
        self.fragment_cut = None;
        self.clear_turn_final_flags();
    }

    fn clear_turn_final_flags(&mut self) {
        self.final_response_sent = false;
        self.final_content_delivered = false;
        self.delivered_final_text = None;
        self.turn_split_delivery = false;
        self.delivery_ambiguous = false;
        self.delivery_uncertain = false;
    }

    async fn start_transports(&mut self) {
        if self.adapter.supports_native_streaming(self.cfg.chat_type) {
            self.use_native_streaming = true;
            debug!(
                target: LOG,
                "Stream consumer using native-stream transport (chat={})",
                self.recipient.chat_id
            );
            if self
                .adapter
                .send_stream_frame(
                    &self.recipient.chat_id,
                    "",
                    false,
                    self.recipient.reply_to.as_deref(),
                    &self.turn_id,
                )
                .await
            {
                self.native_stream_opened = true;
                self.use_draft_streaming = false;
                self.sync_flags();
                return;
            }
            self.use_native_streaming = false;
        }
        self.use_draft_streaming = self.resolve_draft_streaming();
        if self.use_draft_streaming {
            self.draft_id = Some(next_draft_id());
            debug!(
                target: LOG,
                "Stream consumer using native-draft transport (chat={} draft_id={:?})",
                self.recipient.chat_id,
                self.draft_id
            );
        }
        self.sync_flags();
    }

    fn resolve_draft_streaming(&self) -> bool {
        if matches!(
            self.cfg.transport,
            StreamTransport::Edit | StreamTransport::Off
        ) {
            return false;
        }
        let supported = self
            .adapter
            .supports_draft_streaming(&self.recipient.chat_id, self.cfg.chat_type);
        if !supported && self.cfg.transport == StreamTransport::Draft {
            debug!(
                target: LOG,
                "Draft streaming requested but unsupported (chat={}, type={:?}) — falling back to edit",
                self.recipient.chat_id,
                self.cfg.chat_type
            );
        }
        supported
    }

    fn drain_queue(&mut self) -> Tick {
        let mut tick = Tick::new();
        loop {
            match self.rx.try_recv() {
                Ok(QueueItem::Done) | Err(mpsc::error::TryRecvError::Disconnected) => {
                    tick.got_done = true;
                    return tick;
                }
                Ok(QueueItem::SegmentBreak) => {
                    tick.got_segment_break = true;
                    return tick;
                }
                Ok(QueueItem::ReopenSeed) => {
                    tick.got_reopen_seed = true;
                    return tick;
                }
                Ok(QueueItem::FinalText(final_raw)) => {
                    self.adopt_final_text(&final_raw);
                }
                Ok(QueueItem::ToolProgress(line)) => {
                    if self.use_native_streaming {
                        self.tool_progress_lines.push(line);
                        self.tool_progress_active = true;
                    }
                }
                Ok(QueueItem::ApprovalBoundary {
                    placeholder,
                    reason,
                    reopen,
                    done,
                }) => {
                    tick.approval_boundary = Some((placeholder, reason, reopen, done));
                    return tick;
                }
                Ok(QueueItem::Commentary(text)) => {
                    tick.commentary_text = Some(text);
                    return tick;
                }
                Ok(QueueItem::Flush(tx)) => {
                    tick.got_flush = true;
                    tick.got_segment_break = true;
                    tick.flush_tx = Some(tx);
                    return tick;
                }
                Ok(QueueItem::Delta(delta)) => {
                    let boundary = self.accumulated.is_empty() || self.accumulated.ends_with('\n');
                    let visible = self.think.feed(&delta, boundary);
                    self.append_accumulated(&visible);
                }
                Err(mpsc::error::TryRecvError::Empty) => return tick,
            }
        }
    }

    fn append_accumulated(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if !self.tool_progress_lines.is_empty() {
            self.tool_progress_lines.clear();
            self.tool_progress_active = false;
        }
        self.accumulated.push_str(text);
        self.stream_ledger.push_str(text);
    }

    fn adopt_recovered_reply(&mut self, final_raw: &str) -> bool {
        if self.message_id.is_some()
            || self.cumulative_transport()
            || self.last_segment_delivery.is_none()
            || !is_intentional_silence_response(&self.clean_for_display(&self.accumulated))
            || is_intentional_silence_response(&self.clean_for_display(final_raw))
        {
            return false;
        }
        let Some(prior) = self.last_segment_delivery.take() else {
            return false;
        };
        if prior.prior_ids.len() == 1
            && self.display_payload(&prior.prior_text) == self.display_payload(final_raw)
        {
            self.accumulated.clear();
            self.stream_ledger.clear();
            self.mark_final_delivered(Some(final_raw));
            return true;
        }
        let msg_id = prior.message_id;
        self.message_id = Some(msg_id.clone());
        self.message_created_at = prior.created_at;
        self.last_sent_text = prior.prior_text;
        self.already_sent = true;
        self.segment_preview_message_ids = HashSet::from([msg_id.clone()]);
        self.preview_message_ids = prior.prior_ids.clone();
        self.superseded_reply_ids = prior
            .prior_ids
            .into_iter()
            .filter(|id| id != &msg_id)
            .collect();
        self.delivered_segment_texts.pop();
        final_raw.clone_into(&mut self.accumulated);
        final_raw.clone_into(&mut self.stream_ledger);
        true
    }

    fn adopt_final_text(&mut self, final_raw: &str) {
        if self.accumulated.is_empty()
            && self.message_id.is_none()
            && self.last_sent_text.is_empty()
        {
            return;
        }
        if self.adopt_recovered_reply(final_raw) {
            return;
        }
        if !self.turn_split_delivery {
            let final_payload = self.clean_for_display(final_raw);
            if !final_payload.is_empty()
                && final_payload != self.clean_for_display(&self.accumulated)
            {
                final_raw.clone_into(&mut self.accumulated);
                final_raw.clone_into(&mut self.stream_ledger);
            }
            return;
        }
        if !self.stream_ledger.is_empty()
            && final_raw.starts_with(&self.stream_ledger)
            && final_raw.len() > self.stream_ledger.len()
        {
            self.accumulated
                .push_str(&final_raw[self.stream_ledger.len()..]);
            final_raw.clone_into(&mut self.stream_ledger);
        }
    }

    fn tick_ends_text(&self, tick: &Tick) -> bool {
        tick.got_done
            || tick.got_segment_break
            || (tick.commentary_text.is_some() && !self.cumulative_transport())
    }

    fn cumulative_transport(&self) -> bool {
        (self.use_draft_streaming && self.adapter.stream_is_message(&self.recipient.chat_id))
            || self.use_native_streaming
    }

    fn should_push_draft(&self) -> bool {
        if self.accumulated.is_empty() {
            return false;
        }
        let now = Instant::now();
        if self.draft_retry_until.is_some_and(|until| now < until) {
            return false;
        }
        self.last_edit_time.is_none_or(|last| {
            now.saturating_duration_since(last).as_secs_f64() >= self.current_edit_interval
        })
    }

    fn should_edit(&mut self, tick: &Tick) -> bool {
        if !tick.is_interim() {
            return true;
        }
        if self.cfg.buffer_only {
            return false;
        }
        let ready = if self.use_native_streaming {
            !self.accumulated.is_empty() || self.tool_progress_active
        } else if self.use_draft_streaming {
            self.should_push_draft()
        } else {
            let elapsed = self
                .last_edit_time
                .map_or(f64::INFINITY, |last| last.elapsed().as_secs_f64());
            (elapsed >= self.current_edit_interval && !self.accumulated.is_empty())
                || (self.accumulated.chars().count() >= self.cfg.buffer_threshold
                    && self.flood_strikes == 0)
        };
        if !ready {
            return false;
        }
        let cleaned = self.display_text(&self.accumulated);
        let settled = self.redact_settled_text(false);
        let frame = self.display_text(&self.accumulated[..settled]);
        !is_partial_silence_marker(&cleaned)
            && !ends_with_partial_silence_marker(&self.accumulated)
            && !has_pending_media_directive(&cleaned)
            && !has_pending_media_directive(&frame)
    }

    fn redact_settled_text(&mut self, done: bool) -> usize {
        if !done && self.accumulated == self.settled_for {
            return self.redacted_prefix.len();
        }
        let growing = self
            .redactor
            .outgoing(self.cfg.keeps_phone_numbers)
            .redact_growing(&self.accumulated, &self.redacted_prefix, done);
        let settled_raw = &growing.text[..growing.clear];
        let known_redacted = self.known_secrets.redact(settled_raw);
        let tail = &growing.text[growing.clear..];
        let new_clear = known_redacted.len();
        let combined = format!("{known_redacted}{tail}");
        self.accumulated = combined;
        self.redacted_prefix = known_redacted;
        self.settled_for = if done {
            String::new()
        } else {
            self.accumulated.clone()
        };
        new_clear
    }

    fn overflows(&self) -> bool {
        length(&self.accumulated, self.adapter.text_unit()) > self.safe_limit
    }

    fn first_send_overflows(&self) -> bool {
        self.message_id.is_none() && self.overflows()
    }

    async fn seal_overflow_heads(&mut self, final_tick: bool, done: bool) -> bool {
        let mut sent = false;
        while self.overflows() && self.message_id.is_some() && self.edit_supported {
            if sent && self.turn_reset() {
                break;
            }
            let settled = self.redact_settled_text(done || final_tick);
            let unit = self.adapter.text_unit();
            let split_at = place_to_split(&self.accumulated, self.safe_limit, unit).min(settled);
            if self.accumulated[..split_at].trim().is_empty() {
                break;
            }
            let chunk = self.accumulated[..split_at].to_owned();
            let ok = self.send_or_edit(&chunk, true, false, false).await;
            sent = true;
            if self.fallback_final_send || !ok {
                break;
            }
            let remainder = self.accumulated[split_at..]
                .trim_start_matches('\n')
                .to_owned();
            self.accumulated = remainder;
            self.redacted_prefix.clear();
            self.settled_for.clear();
            self.message_id = None;
            self.last_sent_text.clear();
            self.turn_split_delivery = true;
        }
        sent
    }

    async fn split_first_send(&mut self, tick: &Tick) -> bool {
        let settled = self.redact_settled_text(self.tick_ends_text(tick));
        let head = self.accumulated[..settled].to_owned();
        let pending_tail = self.accumulated[settled..].to_owned();
        if head.trim().is_empty() {
            return false;
        }
        let unit = self.adapter.text_unit();
        let chunks = if length(&head, unit) > self.safe_limit {
            self.adapter.split_first(&head, self.safe_limit)
        } else {
            vec![head, String::new()]
        };
        let mut reply_to = self.recipient.reply_to.clone();
        let mut heads_delivered = chunks.len() > 1;
        for (index, chunk) in chunks[..chunks.len().saturating_sub(1)].iter().enumerate() {
            if index > 0 && self.turn_reset() {
                return false;
            }
            let new_id = self
                .send_new_chunk(chunk, reply_to.as_deref(), tick.got_done, index == 0)
                .await;
            if new_id.as_deref() == Some("__partial__") {
                if tick.got_done {
                    let full = self.accumulated.clone();
                    self.send_fallback_final(&full).await;
                }
                return tick.got_done;
            }
            if new_id.is_none() || new_id == reply_to {
                heads_delivered = false;
                break;
            }
            reply_to = if new_id.as_deref() == Some(NO_EDIT_SENTINEL) {
                None
            } else {
                new_id
            };
        }

        if heads_delivered {
            let tail = chunks.last().map_or("", String::as_str);
            let indicator = format!(" ({}/{})", chunks.len(), chunks.len());
            let clean_tail = tail.strip_suffix(&indicator).unwrap_or(tail);
            self.accumulated = format!("{clean_tail}{pending_tail}");
            self.redacted_prefix.clear();
            self.settled_for.clear();
            self.turn_split_delivery = true;
        }
        self.message_id = None;
        self.message_created_at = None;
        self.last_sent_text.clear();
        self.last_edit_time = Some(Instant::now());
        if chunks.len() > 1 && self.turn_reset() {
            return false;
        }
        if tick.got_done {
            let tail = self.accumulated.clone();
            let tail_delivered =
                tail.is_empty() || self.send_or_edit(&tail, true, true, false).await;
            self.final_response_sent = heads_delivered && tail_delivered;
            if self.final_response_sent {
                self.turn_split_delivery = true;
                self.mark_final_delivered(Some(&tail));
            }
            return true;
        }
        if tick.got_segment_break {
            self.fallback_final_send = false;
            self.fallback_prefix.clear();
        }
        false
    }

    async fn push_update(&mut self, tick: &mut Tick) {
        let settled = self.redact_settled_text(self.tick_ends_text(tick));
        let mut display_text = self.accumulated[..settled].to_owned();
        if tick.is_interim() {
            if self.use_native_streaming {
                display_text = self.compose_frame_content(&display_text);
                if !display_text.is_empty() && !self.cfg.cursor.is_empty() {
                    display_text.push_str(&self.cfg.cursor);
                }
            } else {
                display_text.push_str(&self.cfg.cursor);
            }
        }
        tick.draft_final_fresh_send =
            tick.got_done && self.use_draft_streaming && self.message_id.is_none();
        tick.update_visible = self
            .send_or_edit(
                &display_text,
                tick.got_done || tick.got_segment_break,
                tick.got_done,
                true,
            )
            .await;
        self.last_edit_time = Some(Instant::now());
        self.tool_progress_active = false;
    }

    async fn finalize_turn(&mut self, tick: &Tick) {
        if self.reopen_seed_pending() && self.accumulated.is_empty() {
            debug!(
                target: LOG,
                "Clarify reopen boundary with no post-prompt content — skipping lone-placeholder finalize (turn={})",
                self.turn_id
            );
        } else if self.reopen_seeded_eagerly
            && self.native_stream_opened
            && self.accumulated.is_empty()
            && !tick.update_visible
        {
            self.close_empty_native_bubble().await;
        } else if self.use_native_streaming {
            if tick.update_visible {
                self.mark_final_delivered(None);
            } else {
                let text = if self.accumulated.is_empty() {
                    "✅".to_owned()
                } else {
                    self.accumulated.clone()
                };
                self.finalize_edit(&text, false).await;
            }
        } else if !self.accumulated.is_empty() {
            self.finalize_edit_path(tick).await;
        }
        if self.final_content_delivered && !self.superseded_reply_ids.is_empty() {
            let stale: Vec<String> = self.superseded_reply_ids.drain().collect();
            let skip = self.message_id.clone();
            self.delete_previews(&stale, skip.as_deref(), false).await;
        }
    }

    async fn finalize_edit_path(&mut self, tick: &Tick) {
        let acc = self.accumulated.clone();
        if self.fallback_final_send {
            self.send_fallback_final(&acc).await;
        } else if self.final_response_sent {
            self.mark_final_delivered(Some(&acc));
        } else if tick.update_visible
            && (!self.adapter.requires_edit_finalize()
                || self.last_edit_overflowed
                || tick.draft_final_fresh_send)
        {
            self.mark_skip_redundant_finalize();
        } else if self.message_id.is_some() {
            if !self.finalize_edit(&acc, true).await && self.fallback_final_send {
                self.send_fallback_final(&acc).await;
            }
        } else if !self.already_sent {
            self.finalize_edit(&acc, true).await;
        }
    }

    async fn finalize_edit(&mut self, text: &str, record: bool) -> bool {
        self.final_response_sent = self.send_or_edit(text, true, true, false).await;
        if self.final_response_sent {
            self.mark_final_delivered(record.then_some(text));
        }
        self.final_response_sent
    }

    async fn send_or_edit(
        &mut self,
        text: &str,
        finalize: bool,
        is_turn_final: bool,
        redacted: bool,
    ) -> bool {
        let pre_fence = if redacted && !finalize {
            self.display_text(text)
        } else {
            self.clean_for_display(text)
        };
        let closed = ensure_closed_code_fences(&pre_fence);
        let visible_stripped = if self.cfg.cursor.is_empty() {
            closed.trim().to_owned()
        } else {
            closed.replace(&self.cfg.cursor, "").trim().to_owned()
        };
        if visible_stripped.is_empty() {
            if finalize
                && self.use_native_streaming
                && self.native_stream_opened
                && self
                    .adapter
                    .send_stream_frame(
                        &self.recipient.chat_id,
                        "✅",
                        true,
                        self.recipient.reply_to.as_deref(),
                        &self.turn_id,
                    )
                    .await
            {
                self.mark_final_delivered(None);
            }
            return true;
        }

        let preamble_finalize = finalize && !is_turn_final;
        if self.message_id.is_none()
            && visible_stripped.chars().count() < MIN_NEW_MSG_CHARS
            && (preamble_finalize
                || (!self.cfg.cursor.is_empty() && closed.contains(&self.cfg.cursor)))
        {
            return true;
        }

        if self.use_native_streaming
            && let Some(ok) = self.native_push(&closed, finalize, is_turn_final).await
        {
            return ok;
        }
        if self.use_draft_streaming
            && self.message_id.is_none()
            && let Some(ok) = self
                .draft_push(&closed, &pre_fence, finalize, is_turn_final)
                .await
        {
            return ok;
        }
        self.last_edit_overflowed = false;
        if self.message_id.is_none() {
            if !self.edit_supported && !finalize {
                return false;
            }
            return self.first_send(&closed, finalize, &pre_fence).await;
        }
        if !self.edit_supported {
            return false;
        }
        self.edit_existing(&closed, finalize, is_turn_final).await
    }

    async fn native_push(
        &mut self,
        text: &str,
        finalize: bool,
        is_turn_final: bool,
    ) -> Option<bool> {
        if !self.native_stream_opened && !text.is_empty() {
            if !self
                .adapter
                .send_stream_frame(
                    &self.recipient.chat_id,
                    "",
                    false,
                    self.recipient.reply_to.as_deref(),
                    &self.turn_id,
                )
                .await
            {
                self.use_native_streaming = false;
                self.sync_flags();
                return None;
            }
            self.native_stream_opened = true;
            self.awaiting_reopen_after_boundary = false;
            self.sync_flags();
        }
        let finalize = finalize && is_turn_final;
        if !finalize && text == self.last_sent_text {
            return Some(true);
        }
        if finalize {
            self.mark_final_delivered(Some(text));
        }
        if self
            .adapter
            .send_stream_frame(
                &self.recipient.chat_id,
                text,
                finalize,
                self.recipient.reply_to.as_deref(),
                &self.turn_id,
            )
            .await
        {
            self.already_sent = true;
            text.clone_into(&mut self.last_sent_text);
            if finalize {
                self.mark_final_delivered(None);
            }
            return Some(true);
        }
        if finalize {
            self.final_response_sent = false;
            self.final_content_delivered = false;
            self.delivered_final_text = None;
        }
        self.use_native_streaming = false;
        self.sync_flags();
        if self.native_stream_opened {
            let _ = self
                .adapter
                .send_stream_frame(
                    &self.recipient.chat_id,
                    text,
                    true,
                    self.recipient.reply_to.as_deref(),
                    &self.turn_id,
                )
                .await;
        }
        None
    }

    async fn draft_push(
        &mut self,
        text: &str,
        pre_fence: &str,
        finalize: bool,
        is_turn_final: bool,
    ) -> Option<bool> {
        let stream_is_msg = self.adapter.stream_is_message(&self.recipient.chat_id);
        if finalize && (!stream_is_msg || is_turn_final) {
            return None;
        }
        let preserve_prefix = stream_is_msg || self.adapter.draft_stream_prefix_stable();
        let mut frame_text = pre_fence.to_owned();
        if !self.cfg.cursor.is_empty()
            && let Some(stripped) = frame_text.strip_suffix(&self.cfg.cursor)
        {
            frame_text = stripped.to_owned();
        }
        if !preserve_prefix && text != pre_fence {
            frame_text = ensure_closed_code_fences(&frame_text);
        }
        if frame_text == self.last_sent_text {
            return Some(true);
        }
        if self.send_draft_frame(&frame_text).await {
            Some(true)
        } else {
            None
        }
    }

    async fn send_draft_frame(&mut self, text: &str) -> bool {
        let Some(draft_id) = self.draft_id else {
            self.use_draft_streaming = false;
            return false;
        };
        let to = self.recipient_for_send(false, false);
        match self.adapter.send_draft(&to, draft_id, text).await {
            Ok(sent) => {
                if is_skipped_sent(&sent) {
                    self.defer_draft_retry(sent.retry_after);
                    return true;
                }
                text.clone_into(&mut self.last_sent_text);
                self.draft_retry_until = None;
                true
            }
            Err(err) => {
                if is_declined_error(&err) {
                    warn!(
                        target: LOG,
                        "send_draft declined by egress guard; suppressing later sends for this run"
                    );
                    self.egress_declined = true;
                } else if self.defer_draft_retry(err.retry_after) {
                    return true;
                }
                debug!(
                    target: LOG,
                    "send_draft failed, disabling draft transport: {}",
                    err.text
                );
                self.draft_failures += 1;
                self.use_draft_streaming = false;
                false
            }
        }
    }

    fn defer_draft_retry(&mut self, retry_after: Option<Duration>) -> bool {
        let Some(delay) = retry_after.filter(|d| !d.is_zero()) else {
            return false;
        };
        let until = Instant::now() + delay;
        self.draft_retry_until = Some(self.draft_retry_until.map_or(until, |prev| prev.max(until)));
        true
    }

    async fn first_send(&mut self, text: &str, finalize: bool, raw_text: &str) -> bool {
        if self.egress_declined {
            warn!(
                target: LOG,
                "suppressing plain-send fallback: destination already declined for this run"
            );
            return false;
        }
        let to = self.recipient_for_send(finalize, !finalize);
        match self.adapter.send(&to, text).await {
            Ok(sent) => {
                self.already_sent = true;
                text.clone_into(&mut self.last_sent_text);
                if let Some(id) = sent.message_id.clone() {
                    self.adopt_message_id(Some(id));
                    self.track_preview_ids_from_sent(&sent);
                } else {
                    let visible = self.visible_prefix();
                    self.enter_fallback_mode(&visible);
                    self.message_id = Some(NO_EDIT_SENTINEL.to_owned());
                }
                (self.on_new_message)();
                true
            }
            Err(err) => {
                if self.uncertain_send_fully_shown(&err).await {
                    return self.hold_ambiguous_first_send(text, raw_text, finalize);
                }
                self.edit_supported = false;
                false
            }
        }
    }

    async fn edit_existing(&mut self, text: &str, finalize: bool, is_turn_final: bool) -> bool {
        if text == self.last_sent_text && !(finalize && self.adapter.requires_edit_finalize()) {
            return true;
        }
        let prefers_hook = self
            .adapter
            .prefers_fresh_final_streaming(text, &self.recipient.chat_id);
        let wants_fresh = match prefers_hook {
            Some(true) => true,
            Some(false) => false,
            None => self.should_send_fresh_final(),
        };
        if finalize
            && self.has_real_preview()
            && wants_fresh
            && self.try_fresh_final(text, is_turn_final).await
        {
            return true;
        }
        let Some(msg_id) = self.message_id.clone() else {
            return false;
        };
        let to = self.recipient_for_send(finalize, false);
        match self
            .adapter
            .edit_in_topic(&to, &msg_id, text, finalize)
            .await
        {
            Ok(sent) => {
                if is_skipped_sent(&sent) {
                    return true;
                }
                self.already_sent = true;
                self.track_preview_ids_from_sent(&sent);
                if !sent.continuation_message_ids.is_empty()
                    && let Some(new_id) = sent.message_id
                    && new_id != msg_id
                {
                    self.last_edit_overflowed = true;
                    self.turn_split_delivery = true;
                    self.adopt_message_id(Some(new_id));
                    self.last_sent_text.clear();
                    (self.on_new_message)();
                } else {
                    text.clone_into(&mut self.last_sent_text);
                }
                self.flood_strikes = 0;
                true
            }
            Err(err) => {
                self.on_edit_failure(&err, text, finalize, is_turn_final)
                    .await
            }
        }
    }

    async fn try_fresh_final(&mut self, text: &str, is_turn_final: bool) -> bool {
        if self.turn_split_delivery {
            return false;
        }
        let mut stale_ids = self.stale_preview_ids(false);
        let to = self.recipient_for_send(true, false);
        let new_message_id = match self.adapter.send(&to, text).await {
            Ok(sent) => sent.message_id,
            Err(err) => {
                if !self.uncertain_send_fully_shown(&err).await {
                    return false;
                }
                warn!(
                    target: LOG,
                    "Fresh-final send may have landed; not re-delivering it by edit"
                );
                self.edit_supported = false;
                self.delivery_ambiguous = is_turn_final;
                stale_ids.clear();
                None
            }
        };
        if !stale_ids.is_empty() {
            self.delete_previews(&stale_ids, new_message_id.as_deref(), false)
                .await;
            self.preview_message_ids.clear();
        }
        self.adopt_message_id(new_message_id);
        self.already_sent = true;
        text.clone_into(&mut self.last_sent_text);
        if is_turn_final {
            self.final_response_sent = true;
            self.record_turn_final_payload(text);
        }
        true
    }

    async fn on_edit_failure(
        &mut self,
        err: &SendError,
        text: &str,
        finalize: bool,
        is_turn_final: bool,
    ) -> bool {
        if is_declined_error(err) {
            warn!(
                target: LOG,
                "edit declined by egress guard; suppressing later sends for this run"
            );
            self.egress_declined = true;
            self.edit_supported = false;
            return false;
        }
        let turn_final = finalize && is_turn_final;
        if turn_final
            && !self.cfg.cursor.is_empty()
            && self.last_sent_text.ends_with(&self.cfg.cursor)
            && self.visible_prefix() == text
        {
            self.final_content_delivered = true;
            self.record_turn_final_payload(text);
        }

        if let Some(raw) = err.raw_response.as_deref()
            && raw
                .get("partial_overflow")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
        {
            if let Some(last_id) = raw
                .get("last_message_id")
                .and_then(serde_json::Value::as_str)
                .or_else(|| err.ids.as_deref().and_then(|ids| ids.message_id.as_deref()))
            {
                self.message_id = Some(last_id.to_owned());
            }
            if raw
                .get("delivery_uncertain")
                .and_then(serde_json::Value::as_bool)
                == Some(true)
            {
                self.delivery_uncertain = true;
                self.preview_uncertain = true;
            }
            if let Some(prefix) = raw
                .get("delivered_prefix")
                .and_then(serde_json::Value::as_str)
                .filter(|s| !s.is_empty())
            {
                prefix.clone_into(&mut self.last_sent_text);
                self.fallback_preserve_partial_messages = text.starts_with(prefix);
                self.enter_fallback_mode(prefix);
            } else {
                self.fallback_preserve_partial_messages = false;
                let visible = self.visible_prefix();
                self.enter_fallback_mode(&visible);
            }
            let has_more = |ids: &DeliveryIds| !ids.continuation_message_ids.is_empty();
            if err.ids.as_deref().is_some_and(has_more) {
                (self.on_new_message)();
            }
            return false;
        }

        let mut immediate_final_fallback = false;
        if is_flood_error(err) {
            self.flood_strikes += 1;
            let mut backoff = (self.current_edit_interval * 2.0).min(10.0);
            if let Some(retry_after) = err.retry_after.filter(|d| !d.is_zero()) {
                backoff = backoff.max(retry_after.as_secs_f64().min(MAX_EDIT_BACKOFF_SECS));
            }
            self.current_edit_interval = backoff;
            debug!(
                target: LOG,
                "Flood control on edit (strike {}/{}), backoff interval -> {:.1}s",
                self.flood_strikes,
                MAX_FLOOD_STRIKES,
                self.current_edit_interval
            );
            immediate_final_fallback = turn_final && self.adapter.fallback_on_final_edit_flood();
            if self.flood_strikes < MAX_FLOOD_STRIKES && !immediate_final_fallback {
                self.last_edit_time = Some(Instant::now());
                return false;
            }
        }

        let visible = self.visible_prefix();
        self.enter_fallback_mode(&visible);
        if !immediate_final_fallback {
            self.try_strip_cursor().await;
        }
        false
    }

    fn hold_ambiguous_first_send(&mut self, text: &str, raw_text: &str, finalize: bool) -> bool {
        warn!(
            target: LOG,
            "Stream send may have landed (timed out); treating it as shown instead of sending again"
        );
        text.clone_into(&mut self.last_sent_text);
        if finalize {
            self.delivery_ambiguous = true;
        } else {
            self.preview_uncertain = true;
            let raw = if self.cfg.cursor.is_empty() {
                raw_text
            } else {
                raw_text.strip_suffix(&self.cfg.cursor).unwrap_or(raw_text)
            };
            self.enter_fallback_mode(raw);
        }
        self.edit_supported = false;
        self.already_sent = true;
        self.message_id = Some(NO_EDIT_SENTINEL.to_owned());
        true
    }

    fn enter_fallback_mode(&mut self, prefix: &str) {
        prefix.clone_into(&mut self.fallback_prefix);
        self.fallback_final_send = true;
        self.edit_supported = false;
        self.already_sent = true;
    }

    async fn send_new_chunk(
        &mut self,
        text: &str,
        reply_to: Option<&str>,
        final_send: bool,
        first: bool,
    ) -> Option<String> {
        let cleaned = self.clean_for_display(text);
        if cleaned.trim().is_empty() {
            return reply_to.map(str::to_owned);
        }
        let mut to = self.recipient_for_send(final_send, !final_send);
        to.reply_to = reply_to.map(str::to_owned);
        match self.adapter.send(&to, &cleaned).await {
            Ok(sent) => {
                if let Some(id) = sent.message_id.clone() {
                    self.message_id = Some(id.clone());
                    self.track_preview_ids_from_sent(&sent);
                    self.already_sent = true;
                    self.last_sent_text = cleaned;
                    (self.on_new_message)();
                    Some(id)
                } else {
                    self.edit_supported = false;
                    reply_to.map(str::to_owned)
                }
            }
            Err(err) => {
                if self.uncertain_send_fully_shown(&err).await {
                    self.already_sent = true;
                    self.last_sent_text = cleaned;
                    return Some(NO_EDIT_SENTINEL.to_owned());
                }
                if first && self.adopt_partial_head(&err, &cleaned) {
                    return Some("__partial__".to_owned());
                }
                self.edit_supported = false;
                reply_to.map(str::to_owned)
            }
        }
    }

    fn adopt_partial_head(&mut self, err: &SendError, text: &str) -> bool {
        let Some(raw) = err.raw_response.as_deref() else {
            return false;
        };
        if raw
            .get("partial_overflow")
            .and_then(serde_json::Value::as_bool)
            != Some(true)
        {
            return false;
        }
        let Some(prefix) = raw
            .get("delivered_prefix")
            .and_then(serde_json::Value::as_str)
            .filter(|s| !s.trim().is_empty() && text.starts_with(*s))
        else {
            return false;
        };
        let last_id = raw
            .get("last_message_id")
            .and_then(serde_json::Value::as_str)
            .or_else(|| err.ids.as_deref().and_then(|ids| ids.message_id.as_deref()))
            .unwrap_or(NO_EDIT_SENTINEL);
        self.message_id = Some(last_id.to_owned());
        self.track_preview_id(Some(last_id));
        prefix.clone_into(&mut self.last_sent_text);
        self.fallback_preserve_partial_messages = true;
        self.enter_fallback_mode(prefix);
        (self.on_new_message)();
        true
    }

    async fn send_fallback_final(&mut self, text: &str) {
        if self.egress_declined || self.turn_reset() {
            return;
        }
        let final_text = ensure_closed_code_fences(&self.clean_for_display(text));
        self.fragment_cut = None;
        let mut continuation = self.continuation_text(&final_text);
        let mut stale_message_id = self.message_id.clone();
        if let Some(cut) = self.fragment_cut
            && let Some(stale_id) = stale_message_id.clone()
        {
            if self.delete_fragment_preview(&stale_id).await {
                stale_message_id = None;
            } else {
                continuation = final_text[cut..].trim_start().to_owned();
            }
            if self.turn_reset() {
                return;
            }
        }
        self.fallback_final_send = false;
        if continuation.trim().is_empty() {
            let Some(next) = self.fallback_when_nothing_unseen(&final_text).await else {
                return;
            };
            continuation = next;
        }

        let raw_limit = self.adapter.max_message_length(&self.recipient.chat_id);
        let limit = raw_limit.saturating_sub(100).max(500);
        let chunks = split_by(&continuation, limit, self.adapter.text_unit());
        let mut last_message_id: Option<String> = None;
        let mut last_successful_chunk = String::new();
        let mut sent_any_chunk = false;
        let anchor = (continuation == final_text)
            .then(|| self.recipient.reply_to.clone())
            .flatten();

        for chunk in &chunks {
            if self.turn_reset() {
                return;
            }
            let reply_to = if sent_any_chunk {
                None
            } else {
                anchor.as_deref()
            };
            match self.send_with_flood_retry(chunk, reply_to).await {
                Ok(sent) => {
                    sent_any_chunk = true;
                    last_successful_chunk.clone_from(chunk);
                    if sent.message_id.is_some() {
                        last_message_id = sent.message_id;
                    }
                    (self.on_new_message)();
                }
                Err(err) => {
                    if self.uncertain_send_fully_shown(&err).await {
                        sent_any_chunk = true;
                        last_successful_chunk.clone_from(chunk);
                        continue;
                    }
                    self.already_sent = sent_any_chunk;
                    self.turn_split_delivery = self.turn_split_delivery || sent_any_chunk;
                    if sent_any_chunk || stale_message_id.is_none() {
                        self.message_id = last_message_id;
                        self.last_sent_text = last_successful_chunk;
                    } else {
                        self.message_id = stale_message_id;
                    }
                    self.fallback_prefix.clear();
                    return;
                }
            }
        }

        if let Some(stale_id) = stale_message_id
            && Some(stale_id.as_str()) != last_message_id.as_deref()
            && !self.fallback_preserve_partial_messages
            && continuation == final_text
        {
            self.delete_previews(&[stale_id], None, true).await;
        }
        self.message_id = last_message_id;
        self.already_sent = true;
        self.mark_final_delivered(Some(&final_text));
        if let Some(last) = chunks.last() {
            self.last_sent_text.clone_from(last);
        }
        self.fallback_prefix.clear();
        self.fallback_preserve_partial_messages = false;
    }

    async fn fallback_when_nothing_unseen(&mut self, final_text: &str) -> Option<String> {
        let visible = self.visible_prefix();
        let shown_whole =
            !final_text.trim().is_empty() && final_text.trim_start() == visible.trim_start();
        if self.preview_uncertain && shown_whole {
            self.already_sent = true;
            self.fallback_prefix.clear();
            self.mark_final_delivered(Some(final_text));
            return None;
        }
        if shown_whole && self.adapter.resend_final_on_empty_stream_fallback() {
            let outcome = self.send_empty_fallback_final(final_text).await;
            if outcome == EmptyFallbackOutcome::Delivered {
                return None;
            }
            self.already_sent = true;
            self.fallback_prefix.clear();
            self.fallback_preserve_partial_messages = false;
            self.final_content_delivered = matches!(
                outcome,
                EmptyFallbackOutcome::Ambiguous | EmptyFallbackOutcome::Preview
            );
            match outcome {
                EmptyFallbackOutcome::Preview => self.record_turn_final_payload(final_text),
                EmptyFallbackOutcome::Ambiguous => self.delivery_ambiguous = true,
                EmptyFallbackOutcome::Failed => self.final_response_sent = false,
                EmptyFallbackOutcome::Delivered => {}
            }
            return None;
        }
        if !final_text.trim().is_empty() && !shown_whole {
            return Some(final_text.to_owned());
        }
        if let Some(msg_id) = self.message_id.clone()
            && !self.cfg.cursor.is_empty()
            && let Some(clean_text) = self.last_sent_text.strip_suffix(&self.cfg.cursor)
        {
            let clean_text = clean_text.to_owned();
            let to = self.recipient_for_send(false, false);
            if self
                .adapter
                .edit_in_topic(&to, &msg_id, &clean_text, false)
                .await
                .is_ok()
            {
                self.last_sent_text = clean_text;
            }
        }
        self.already_sent = true;
        self.mark_final_delivered(Some(final_text));
        None
    }

    async fn send_empty_fallback_final(&mut self, final_text: &str) -> EmptyFallbackOutcome {
        let stale_ids = self.stale_preview_ids(true);
        let reply_to = self.recipient.reply_to.clone();
        match self
            .send_with_flood_retry(final_text, reply_to.as_deref())
            .await
        {
            Ok(sent) => {
                let new_id = sent.message_id;
                self.delete_previews(&stale_ids, new_id.as_deref(), true)
                    .await;
                self.segment_preview_message_ids.clear();
                self.message_id = Some(new_id.unwrap_or_else(|| NO_EDIT_SENTINEL.to_owned()));
                self.already_sent = true;
                self.mark_final_delivered(None);
                self.delivered_final_text = Some(self.display_payload(final_text));
                final_text.clone_into(&mut self.last_sent_text);
                self.fallback_prefix.clear();
                self.fallback_preserve_partial_messages = false;
                (self.on_new_message)();
                EmptyFallbackOutcome::Delivered
            }
            Err(err) => {
                if is_flood_error(&err) {
                    return EmptyFallbackOutcome::Preview;
                }
                if self.uncertain_send_fully_shown(&err).await {
                    EmptyFallbackOutcome::Ambiguous
                } else {
                    EmptyFallbackOutcome::Failed
                }
            }
        }
    }

    async fn send_with_flood_retry(&self, content: &str, reply_to: Option<&str>) -> SendResult {
        let mut to = self.recipient_for_send(true, false);
        to.reply_to = reply_to.map(str::to_owned);
        let mut last = Err(SendError::new("unattempted"));
        for attempt in 0..2 {
            let result = self.adapter.send(&to, content).await;
            match result {
                Ok(sent) => return Ok(sent),
                Err(err) => {
                    let delay = fallback_flood_retry_delay(&err);
                    let is_partial = err
                        .raw_response
                        .as_deref()
                        .and_then(|v| v.get("partial_overflow"))
                        .and_then(serde_json::Value::as_bool)
                        == Some(true);
                    last = Err(err);
                    if attempt > 0 || is_partial {
                        break;
                    }
                    let Some(delay) = delay else {
                        break;
                    };
                    sleep(delay).await;
                }
            }
        }
        last
    }

    async fn uncertain_send_fully_shown(&mut self, err: &SendError) -> bool {
        let mut shown = false;
        let mut current = err.clone();
        while send_failure_may_have_delivered(&current) {
            let has_unattempted = current
                .raw_response
                .as_deref()
                .and_then(|v| v.get("unattempted_chunks"))
                .and_then(serde_json::Value::as_array)
                .is_some_and(|arr| !arr.is_empty());
            if !has_unattempted {
                shown = true;
                break;
            }
            let mut to = self.recipient_for_send(true, false);
            to.reply_to = None;
            match self.adapter.resume_partial_send(&to, &current).await {
                None => {
                    shown = false;
                    break;
                }
                Some(Ok(_)) => {
                    shown = true;
                    break;
                }
                Some(Err(next_err)) => {
                    current = next_err;
                }
            }
        }
        self.delivery_uncertain = self.delivery_uncertain || shown;
        shown
    }

    fn continuation_text(&mut self, final_text: &str) -> String {
        let prefix = if self.fallback_prefix.is_empty() {
            self.visible_prefix()
        } else {
            self.fallback_prefix.clone()
        };
        let prefix = prefix.trim_start();
        let lead = final_text.len() - final_text.trim_start().len();
        if !prefix.is_empty() && final_text[lead..].starts_with(prefix) {
            let mut cut = lead + prefix.len();
            if let Some((start, end)) = open_code_fence_span(final_text, cut) {
                if cut > end {
                    let prev_nl = final_text.as_bytes().get(cut - 1) == Some(&b'\n');
                    let next_nl = final_text.as_bytes().get(cut).is_none_or(|&b| b == b'\n');
                    if !prev_nl && !next_nl {
                        cut = final_text[..cut].rfind('\n').map_or(0, |p| p + 1);
                    }
                }
                let tail = final_text[cut.max(end)..].trim_start_matches('\n');
                if tail.replace("```", "").trim().is_empty() {
                    return String::new();
                }
                return format!("{}\n{tail}", &final_text[start..end]);
            }
            let mut resume = prose_resume_point(final_text, cut);
            if resume <= lead {
                if self.fragment_can_be_replaced() {
                    self.fragment_cut = Some(cut);
                    return final_text.to_owned();
                }
                resume = cut;
            }
            return final_text[resume..].trim_start().to_owned();
        }
        final_text.to_owned()
    }

    fn fragment_can_be_replaced(&self) -> bool {
        self.has_real_preview()
            && !self.fallback_preserve_partial_messages
            && self.adapter.supports_delete()
    }

    async fn delete_fragment_preview(&mut self, message_id: &str) -> bool {
        for attempt in 0..2 {
            if attempt > 0 {
                sleep(Duration::from_secs(1)).await;
            }
            if self
                .adapter
                .delete_message_confirmed(&self.recipient.chat_id, message_id)
                .await
            {
                self.preview_message_ids.remove(message_id);
                return true;
            }
        }
        false
    }

    async fn deliver_commentary(&mut self, commentary_text: &str) {
        let cumulative = self.cumulative_transport();
        if !cumulative {
            self.reset_segment_state(false);
        }
        let cleaned = self.clean_for_display(commentary_text);
        if !cleaned.trim().is_empty() {
            let mut to = self.recipient_for_send(false, false);
            to.reply_to = None;
            if self.adapter.send(&to, &cleaned).await.is_ok() {
                self.delivered_commentary_texts.push(cleaned);
                (self.on_new_message)();
            }
        }
        self.last_edit_time = Some(Instant::now());
        if !cumulative {
            self.reset_segment_state(false);
        }
    }

    async fn end_segment(&mut self, tick: &Tick) {
        if self.cumulative_transport() {
            return;
        }
        if !self.accumulated.is_empty()
            && !tick.update_visible
            && self.message_id.as_deref() != Some(NO_EDIT_SENTINEL)
        {
            self.flush_segment_tail_on_edit_failure().await;
        }
        self.reset_segment_state(true);
    }

    async fn flush_segment_tail_on_edit_failure(&mut self) {
        if self.egress_declined {
            return;
        }
        if !self.fallback_final_send {
            self.try_strip_cursor().await;
        }
        let visible = if self.fallback_prefix.is_empty() {
            self.visible_prefix()
        } else {
            self.fallback_prefix.clone()
        };
        let mut tail = self.clean_for_display(&self.accumulated);
        if !visible.is_empty()
            && let Some(rest) = tail.strip_prefix(&visible)
        {
            tail = rest.trim_start().to_owned();
        }
        if tail.trim().is_empty() {
            return;
        }
        let mut to = self.recipient_for_send(false, false);
        to.reply_to = None;
        if self.adapter.send(&to, &tail).await.is_ok() {
            self.already_sent = true;
        }
    }

    fn reset_segment_state(&mut self, preserve_no_edit: bool) {
        self.delivery_uncertain = false;
        if preserve_no_edit && self.message_id.as_deref() == Some(NO_EDIT_SENTINEL) {
            return;
        }
        let finalized = self
            .clean_for_display(&self.last_sent_text)
            .trim()
            .to_owned();
        if !finalized.is_empty() {
            self.delivered_segment_texts.push(finalized);
            self.last_segment_delivery = None;
            if let Some(msg_id) = self
                .message_id
                .as_deref()
                .filter(|&id| id != NO_EDIT_SENTINEL)
            {
                self.last_segment_delivery = Some(SegmentDelivery {
                    message_id: msg_id.to_owned(),
                    created_at: self.message_created_at,
                    prior_text: self.last_sent_text.clone(),
                    prior_ids: self.stale_preview_ids(true).into_iter().collect(),
                });
            }
        }
        self.reset_message_state();
        if self.use_draft_streaming && !self.adapter.stream_is_message(&self.recipient.chat_id) {
            self.draft_id = Some(next_draft_id());
        }
    }

    async fn handle_approval_boundary(
        &mut self,
        placeholder: &str,
        reason: &str,
        reopen: bool,
        done: oneshot::Sender<bool>,
    ) {
        let mut boundary_ok = true;
        if self.native_stream_opened {
            boundary_ok = self.finalize_boundary_stream(placeholder, reason).await;
        }
        if reopen {
            self.native_stream_opened = false;
            self.awaiting_reopen_after_boundary = true;
        } else {
            self.use_native_streaming = false;
            self.native_stream_opened = false;
            self.cfg.buffer_only = true;
        }
        self.reset_segment_state(false);
        self.sync_flags();
        done.send(boundary_ok).ok();
    }

    async fn finalize_boundary_stream(&self, placeholder: &str, reason: &str) -> bool {
        let cleaned = self.clean_for_display(&self.accumulated);
        let text = if cleaned.is_empty() {
            placeholder.to_owned()
        } else {
            cleaned
        };
        if self
            .adapter
            .send_stream_frame(
                &self.recipient.chat_id,
                &text,
                true,
                self.recipient.reply_to.as_deref(),
                &self.turn_id,
            )
            .await
        {
            return true;
        }
        warn!(
            target: LOG,
            "{reason} boundary: finalize not confirmed, falling back to send() (chat={})",
            self.recipient.chat_id
        );
        let to = self.recipient_for_send(false, false);
        if self.adapter.send(&to, &text).await.is_ok() {
            return true;
        }
        error!(
            target: LOG,
            "{reason} boundary: both finalize and fallback send failed (chat={})",
            self.recipient.chat_id
        );
        false
    }

    async fn eager_reopen_seed(&mut self) {
        if !self.reopen_seed_pending() {
            return;
        }
        if self
            .adapter
            .send_stream_frame(
                &self.recipient.chat_id,
                "",
                false,
                self.recipient.reply_to.as_deref(),
                &self.turn_id,
            )
            .await
        {
            self.native_stream_opened = true;
            self.awaiting_reopen_after_boundary = false;
            self.reopen_seeded_eagerly = true;
        } else {
            self.use_native_streaming = false;
            self.native_stream_opened = false;
            self.cfg.buffer_only = true;
        }
        self.sync_flags();
    }

    async fn close_empty_native_bubble(&mut self) {
        let _ = self
            .adapter
            .send_stream_frame(
                &self.recipient.chat_id,
                "",
                true,
                self.recipient.reply_to.as_deref(),
                &self.turn_id,
            )
            .await;
        self.native_stream_opened = false;
        self.reopen_seeded_eagerly = false;
        self.sync_flags();
    }

    async fn suppress_silence_marker(&mut self) {
        if self.native_stream_opened {
            self.close_empty_native_bubble().await;
        }
        let stale = self.stale_preview_ids(false);
        self.delete_previews(&stale, None, false).await;
        self.preview_message_ids.clear();
        self.message_id = None;
        self.accumulated.clear();
        self.stream_ledger.clear();
        self.last_sent_text.clear();
        self.already_sent = false;
        self.clear_turn_final_flags();
        info!(
            target: LOG,
            "Suppressed streamed intentional-silence marker (chat={})",
            self.recipient.chat_id
        );
    }

    async fn abandon_native_stream(&mut self) {
        if !self.use_draft_streaming {
            if !self.cfg.cursor.is_empty() && self.last_sent_text.contains(&self.cfg.cursor) {
                self.try_strip_cursor().await;
            }
            return;
        }
        let text = if self.last_sent_text.is_empty() {
            self.clean_for_display(&self.accumulated)
        } else {
            self.last_sent_text.clone()
        };
        self.adapter
            .abandon_open_draft(&self.recipient.chat_id, &text)
            .await;
    }

    async fn try_strip_cursor(&mut self) {
        let prefix = self.visible_prefix();
        if !self.has_real_preview() || prefix.trim().is_empty() {
            return;
        }
        let Some(msg_id) = self.message_id.clone() else {
            return;
        };
        let to = self.recipient_for_send(false, false);
        let mut res = self
            .adapter
            .edit_in_topic(&to, &msg_id, &prefix, false)
            .await;
        if let Ok(sent) = &res
            && is_skipped_sent(sent)
        {
            res = self
                .adapter
                .edit_in_topic(&to, &msg_id, &prefix, true)
                .await;
        }
        if let Ok(sent) = res
            && !is_skipped_sent(&sent)
        {
            self.last_sent_text = prefix;
        }
    }

    fn wake_flush_waiters(&mut self) {
        while let Ok(item) = self.rx.try_recv() {
            if let QueueItem::Flush(tx) = item {
                tx.send(()).ok();
            } else if let QueueItem::ApprovalBoundary { done, .. } = item {
                done.send(false).ok();
            }
        }
    }

    fn has_real_preview(&self) -> bool {
        self.message_id
            .as_deref()
            .is_some_and(|id| !id.is_empty() && id != NO_EDIT_SENTINEL)
    }

    fn should_send_fresh_final(&self) -> bool {
        if self.cfg.fresh_final_after_seconds <= 0.0 || !self.has_real_preview() {
            return false;
        }
        self.message_created_at.is_some_and(|created| {
            created.elapsed().as_secs_f64() >= self.cfg.fresh_final_after_seconds
        })
    }

    fn adopt_message_id(&mut self, message_id: Option<String>) {
        if let Some(id) = message_id.filter(|s| !s.is_empty()) {
            self.message_id = Some(id);
            self.message_created_at = Some(Instant::now());
        } else {
            self.message_id = Some(NO_EDIT_SENTINEL.to_owned());
            self.message_created_at = None;
        }
    }

    fn track_preview_id(&mut self, message_id: Option<&str>) {
        if let Some(id) = message_id.filter(|s| !s.is_empty() && *s != NO_EDIT_SENTINEL) {
            self.preview_message_ids.insert(id.to_owned());
            self.segment_preview_message_ids.insert(id.to_owned());
        }
    }

    fn track_preview_ids_from_sent(&mut self, sent: &Sent) {
        self.track_preview_id(sent.message_id.as_deref());
        for id in &sent.continuation_message_ids {
            self.track_preview_id(Some(id));
        }
        if let Some(raw) = sent.raw_response.as_deref()
            && let Some(ids) = raw.get("message_ids").and_then(serde_json::Value::as_array)
        {
            for id in ids {
                if let Some(s) = id.as_str() {
                    self.track_preview_id(Some(s));
                } else if let Some(n) = id.as_i64() {
                    self.track_preview_id(Some(&n.to_string()));
                }
            }
        }
    }

    fn stale_preview_ids(&self, segment_only: bool) -> Vec<String> {
        let mut ids: HashSet<String> = if segment_only {
            self.segment_preview_message_ids.clone()
        } else {
            self.preview_message_ids.clone()
        };
        if let Some(id) = self
            .message_id
            .as_deref()
            .filter(|&id| !id.is_empty() && id != NO_EDIT_SENTINEL)
        {
            ids.insert(id.to_owned());
        }
        let mut out: Vec<String> = ids.into_iter().collect();
        out.sort();
        out
    }

    async fn delete_previews(
        &self,
        stale_ids: &[String],
        skip: Option<&str>,
        retry_on_false: bool,
    ) {
        for stale_id in stale_ids {
            if stale_id.is_empty()
                || stale_id == NO_EDIT_SENTINEL
                || skip == Some(stale_id.as_str())
            {
                continue;
            }
            let deleted = self
                .adapter
                .delete_message(&self.recipient.chat_id, stale_id)
                .await;
            if retry_on_false && !deleted {
                sleep(Duration::from_secs(1)).await;
                let _ = self
                    .adapter
                    .delete_message(&self.recipient.chat_id, stale_id)
                    .await;
            }
        }
    }

    fn recipient_for_send(&self, final_send: bool, expect_edits: bool) -> Recipient {
        let mut to = self.recipient.clone();
        if final_send {
            to.notify = Some(true);
        }
        if expect_edits {
            let route = to.telegram.get_or_insert_with(TelegramRoute::default);
            route.expect_edits = true;
        }
        to
    }

    fn compose_frame_content(&self, text: &str) -> String {
        if self.tool_progress_lines.is_empty() {
            return text.to_owned();
        }
        let joined = self.tool_progress_lines.join("\n");
        let progress = redact_full(
            &joined,
            &self.redactor,
            &self.known_secrets,
            self.cfg.keeps_phone_numbers,
        );
        match (text.is_empty(), progress.is_empty()) {
            (true, true) => String::new(),
            (true, false) => progress,
            (false, true) => text.to_owned(),
            (false, false) => format!("{text}\n\n---\n{progress}"),
        }
    }

    fn visible_prefix(&self) -> String {
        let mut prefix = self.last_sent_text.clone();
        let cursor = &self.cfg.cursor;
        if !cursor.is_empty() {
            if let Some(stripped) = prefix.strip_suffix(cursor) {
                prefix = stripped.to_owned();
            } else if let Some(pos) = prefix.rfind(cursor) {
                let raw = &prefix[..pos];
                if ensure_closed_code_fences(&format!("{raw}{cursor}")) == prefix {
                    prefix = ensure_closed_code_fences(raw);
                }
            }
        }
        self.clean_for_display(&prefix)
    }

    fn mark_skip_redundant_finalize(&mut self) {
        let mut acked = if self.last_sent_text.is_empty() {
            self.accumulated.clone()
        } else {
            self.last_sent_text.clone()
        };
        if !self.cfg.cursor.is_empty()
            && let Some(stripped) = acked.strip_suffix(&self.cfg.cursor)
        {
            acked = stripped.to_owned();
        }
        self.mark_final_delivered(Some(&acked));
    }

    fn mark_final_delivered(&mut self, record: Option<&str>) {
        self.final_response_sent = true;
        self.final_content_delivered = true;
        if let Some(text) = record {
            self.record_turn_final_payload(text);
        }
    }

    fn record_turn_final_payload(&mut self, text: &str) {
        let payload = if self.turn_split_delivery && !self.stream_ledger.is_empty() {
            self.stream_ledger.as_str()
        } else {
            text
        };
        self.delivered_final_text = Some(self.display_payload(payload));
    }

    fn display_payload(&self, text: &str) -> String {
        ensure_closed_code_fences(&self.clean_for_display(text))
            .trim()
            .to_owned()
    }

    fn display_text(&self, text: &str) -> String {
        display_text(text, &self.media_policy)
    }

    fn clean_for_display(&self, text: &str) -> String {
        clean_for_display(
            text,
            &self.redactor,
            &self.known_secrets,
            self.cfg.keeps_phone_numbers,
            &self.media_policy,
        )
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EmptyFallbackOutcome {
    Delivered,
    Preview,
    Ambiguous,
    Failed,
}

// ── Shared helpers ───────────────────────────────────────────────────────────

fn redact_full(
    text: &str,
    redactor: &Redactor,
    known_secrets: &KnownSecrets,
    keeps_phone_numbers: bool,
) -> String {
    let stable = redactor
        .outgoing(keeps_phone_numbers)
        .redact_until_stable(text);
    known_secrets.redact(&stable)
}

fn display_text(text: &str, policy: &MediaPolicy) -> String {
    let media_stripped = strip_media_directives_for_display(text, policy);
    let img_stripped = strip_image_tags_for_display(&media_stripped);
    strip_trailing_silence_marker(&img_stripped)
}

fn clean_for_display(
    text: &str,
    redactor: &Redactor,
    known_secrets: &KnownSecrets,
    keeps_phone_numbers: bool,
    policy: &MediaPolicy,
) -> String {
    redact_full(
        &display_text(text, policy),
        redactor,
        known_secrets,
        keeps_phone_numbers,
    )
}

fn signal_flush(tx: Option<oneshot::Sender<()>>) {
    if let Some(tx) = tx {
        tx.send(()).ok();
    }
}

fn is_skipped_sent(sent: &Sent) -> bool {
    sent.raw_response
        .as_deref()
        .and_then(|v| v.get("skipped"))
        .and_then(serde_json::Value::as_bool)
        == Some(true)
}

fn is_declined_error(err: &SendError) -> bool {
    err.raw_response
        .as_deref()
        .and_then(|v| v.get("egress_declined"))
        .and_then(serde_json::Value::as_bool)
        == Some(true)
}

fn is_flood_error(err: &SendError) -> bool {
    let lower = err.text.to_ascii_lowercase();
    lower.contains("flood") || lower.contains("retry after") || lower.contains("rate")
}

fn fallback_flood_retry_delay(err: &SendError) -> Option<Duration> {
    if !is_flood_error(err) {
        return None;
    }
    let delay = err.retry_after.map_or(3.0, |d| d.as_secs_f64());
    if delay > MAX_FALLBACK_FLOOD_RETRY_SECS {
        debug!(
            target: LOG,
            "Flood control requests {delay:.1}s; leaving final delivery to the gateway"
        );
        return None;
    }
    Some(Duration::from_secs_f64(delay.max(0.0)))
}

fn send_failure_may_have_delivered(err: &SendError) -> bool {
    if err.is_retryable {
        return false;
    }
    if err
        .raw_response
        .as_deref()
        .and_then(|v| v.get("delivery_uncertain"))
        .and_then(serde_json::Value::as_bool)
        == Some(true)
    {
        return true;
    }
    let lower = err.text.to_ascii_lowercase();
    lower.contains("timeout") || lower.contains("timed out")
}

fn prose_resume_point(final_text: &str, cut: usize) -> usize {
    if cut < final_text.len() {
        let next_ws = final_text[cut..]
            .chars()
            .next()
            .is_some_and(char::is_whitespace);
        let prev_ws = final_text[..cut]
            .chars()
            .next_back()
            .is_some_and(char::is_whitespace);
        if !next_ws && !prev_ws {
            let space = final_text[..cut].rfind(' ');
            let nl = final_text[..cut].rfind('\n');
            if let Some(boundary) = space.max(nl) {
                return boundary + 1;
            }
            if final_text[cut..].chars().any(char::is_whitespace) {
                return 0;
            }
        }
    }
    cut
}

fn gateway_bool(value: &Yaml, default: bool) -> bool {
    match value {
        Yaml::Null => default,
        Yaml::Bool(b) => *b,
        Yaml::Integer(digits) => digits != "0",
        Yaml::Float(f) => *f != 0.0,
        Yaml::List(items) => !items.is_empty(),
        Yaml::Map(entries) => !entries.is_empty(),
        Yaml::Text(s) => match s.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => default,
        },
        _ => true,
    }
}

fn coerce_float(value: Option<&Yaml>, default: f64) -> f64 {
    let Some(value) = value else {
        return default;
    };
    if matches!(value, Yaml::Null) {
        return default;
    }
    value.to_float().unwrap_or(default)
}

fn coerce_usize(value: Option<&Yaml>, default: usize) -> usize {
    let Some(value) = value else {
        return default;
    };
    if matches!(value, Yaml::Null) {
        return default;
    }
    value
        .to_integer()
        .map_or(default, |n| usize::try_from(n.max(0)).unwrap_or(usize::MAX))
}

fn floor_char_boundary(text: &str, mut index: usize) -> usize {
    index = index.min(text.len());
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn nth_char_byte_offset(text: &str, n: usize) -> usize {
    text.char_indices()
        .nth(n)
        .map_or(text.len(), |(byte_idx, _)| byte_idx)
}
