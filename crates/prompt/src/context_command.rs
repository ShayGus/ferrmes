//! The answer to `/context`. The texts and the rules are from Hermes (MIT, see `test-kit/HERMES-LICENSE`):
//! `gateway/slash_commands_status.py`, `gateway/session_tui_reads.py`, `agent/context_breakdown.py`,
//! `agent/usage_anchor.py` and `agent/prompt_cache_clock.py`.

use std::collections::HashMap;

use ferrmes_types::{Content, Message, Role, StoredMessage};
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use serde::Serialize;
use serde_json::Value;

use crate::{
    context_files::{
        ContextBreakdown, ContextFileSource, FROM_AN_ESTIMATE, compute_context_breakdown,
        percent_of_window, render_context_category_lines, render_context_file_lines,
    },
    message_tokens::{Thoughts, is_answer, tokens_of_messages},
    prompt_size::compute_toolsets_breakdown,
    system_prompt::PromptTiers,
    tokens::{CHARS_PER_TOKEN, format_commas},
};

const HEADER: &str = "🧠 **Context Window**";
const DETAIL_AFTER_FIRST: &str =
    "_(Full compression and throughput stats available after the first agent response)_";
const UNREADABLE: &str = "⚠️ I can't read this conversation's history right now (your earlier messages exist but \
     cannot be loaded). Run `ferrmes doctor --fix` on the host, or use /new to start fresh.";
const BAR_WIDTH: usize = 24;
/// How many toolsets the table shows.
const TABLE_LIMIT: usize = 15;
/// How long a model server keeps the start of a request after its last use.
const CACHE_LIFETIME: SignedDuration = SignedDuration::from_secs(30 * 60);
/// Where the number of the used tokens is from.
const FROM_THE_SERVER: &str = "provider_usage";
const FROM_THE_SERVER_AND_AN_ESTIMATE: &str = "provider_usage_plus_estimate";

/// What `/context` tells about a chat.
#[derive(Clone, Debug)]
pub struct ContextChat<'a> {
    pub model: &'a str,
    /// The tokens that the model can read. Zero if nobody knows it.
    pub window: u64,
    pub window_source: WindowSource,
    /// The messages that the model gets with the next question. `None` if the file cannot be read.
    pub messages: Option<&'a [StoredMessage]>,
    /// `None` until the chat has a turn in this gateway.
    pub live: Option<LiveContext<'a>>,
}

/// Where the size of the window is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowSource {
    Known,
    /// `model.context_length` in the settings.
    Settings,
    /// Hermes takes this size for each model that it does not know.
    Fallback,
}

impl WindowSource {
    /// What stands behind the size (`agent/context_pin.py`).
    #[must_use]
    pub const fn mark(self) -> &'static str {
        match self {
            Self::Known => "",
            Self::Settings => " (pinned)",
            Self::Fallback => " (fallback)",
        }
    }
}

/// What only a running chat has.
#[derive(Clone, Debug)]
pub struct LiveContext<'a> {
    pub prompt: &'a PromptTiers,
    pub tools: &'a [Value],
    /// The toolset of each tool.
    pub toolsets: &'a HashMap<String, String>,
    pub files: &'a [ContextFileSource],
    /// The first answer of the last turn. The later requests of a turn send thoughts again, and the next turn does not.
    pub first_answer: Option<CountedAnswer>,
    pub last_answer: Option<CountedAnswer>,
    /// `None` if the chat never gets shorter.
    pub compression: Option<CompressionStart>,
    pub totals: SessionTotals,
    /// `None` until an answer used the cache of the model server.
    pub cache: Option<PromptCache>,
    pub now: ZonedDateTime,
}

/// What the model server counted for one answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountedAnswer {
    pub prompt_tokens: u64,
    pub completion_tokens: u64,
    /// How many of the messages the request had. A note of the program (`session_meta`) is none. The number is only right
    /// while these messages stay as they were.
    pub messages: usize,
}

/// When Hermes makes a chat shorter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompressionStart {
    pub tokens: u64,
    /// The part of the window, from 0 to 1.
    pub share: f64,
}

/// What the chat used since it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionTotals {
    pub answers: u64,
    /// Without the tokens from the cache.
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
    pub total_tokens: u64,
}

/// The cache of the model server.
#[derive(Clone, Debug)]
pub struct PromptCache {
    /// When the program sent the last request whose answer used the cache.
    pub used_at: Timestamp,
    /// A server on the same computer does not say how long it keeps the cache.
    pub is_local: bool,
}

/// A chat that has no turn in this gateway yet, as the file has it.
#[derive(Clone, Copy, Debug)]
pub struct SavedContext<'a> {
    /// The system text of the last request. `None` before the first one.
    pub prompt: Option<&'a str>,
    pub tools: &'a [Value],
    pub messages: &'a [StoredMessage],
    /// `None` if the chat does not begin with the messages of its request any more.
    pub last_answer: Option<CountedAnswer>,
    /// The tokens that the model can read. Zero if nobody knows it.
    pub window: u64,
}

/// What `/context` shows, for a program that draws it itself.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ContextPage<'a> {
    #[serde(flatten)]
    usage: ContextBreakdown,
    prompt_cache: Option<CacheWindow>,
    /// Hermes knows them only for a chat with a turn.
    #[serde(skip_serializing_if = "Option::is_none")]
    context_files: Option<&'a [ContextFileSource]>,
}

/// Until when the model server keeps the start of the chat. The times are seconds since 1970.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct CacheWindow {
    guaranteed_until: f64,
    /// A server on the same computer does not say it.
    estimated_until: Option<f64>,
    tier: &'static str,
    confidence: &'static str,
    reason: &'static str,
    refreshed_at: f64,
    coverage: HashMap<&'static str, f64>,
    /// Hermes can send requests that only keep the cache. This port sends none, so it also learns nothing about servers.
    warming_off: bool,
    learned: Option<&'static str>,
    tier_pending: bool,
}

impl ContextPage<'_> {
    /// The page of a chat with a turn in this gateway.
    ///
    /// Hermes: `live_context_breakdown` in `agent/context_breakdown.py`.
    #[must_use]
    pub fn of_live<'a>(
        chat: &ContextChat<'_>,
        live: &LiveContext<'a>,
        messages: &[StoredMessage],
    ) -> ContextPage<'a> {
        ContextPage {
            usage: usage(chat, live, &without_notes(messages)),
            prompt_cache: live.cache.as_ref().map(PromptCache::window),
            context_files: Some(live.files),
        }
    }

    /// The page of a chat that has no turn in this gateway yet.
    ///
    /// Hermes: `_stored_breakdown` and `_idle_gauge` in `gateway/session_tui_reads.py`.
    #[must_use]
    pub fn of_saved(chat: &SavedContext<'_>) -> Self {
        let messages = without_notes(chat.messages);
        let tokens = tokens_of_messages(&messages, Thoughts::All);
        let mut usage = match chat.prompt.filter(|prompt| !prompt.is_empty()) {
            Some(prompt) => compute_context_breakdown(
                prompt,
                "",
                "",
                chat.tools,
                tokens,
                whole(chat.window),
                "",
            ),
            None => ContextBreakdown {
                context_max: whole(chat.window),
                ..ContextBreakdown::default()
            },
        };
        let counted = chat
            .last_answer
            .and_then(|answer| answer.with_newer_messages(&messages, Thoughts::All));
        if let Some((used, source)) = counted {
            usage.set_used(used, source);
        } else if usage.estimated_total == 0 || usage.context_max == 0 {
            usage.set_used(0, FROM_THE_SERVER);
        }
        if usage.context_used == 0 {
            usage.context_max = 0;
        }
        Self {
            usage,
            prompt_cache: None,
            context_files: None,
        }
    }
}

fn without_notes(messages: &[StoredMessage]) -> Vec<StoredMessage> {
    let of_model = messages.iter().filter(|message| !is_note(message));
    of_model.cloned().collect()
}

/// About how many tokens the questions and answers of a chat are, and how many of them there are
/// (`_transcript_estimate`).
#[must_use]
pub fn estimate_of_messages(messages: &[StoredMessage]) -> (usize, usize) {
    let said = messages.iter().filter(|message| says_something(message));
    let said: Vec<StoredMessage> = said.cloned().collect();
    (tokens_of_messages(&said, Thoughts::All), said.len())
}

/// The answer in a chat. `words` is what the person wrote after `/context`.
#[must_use]
pub fn context_answer(chat: &ContextChat<'_>, words: &str) -> String {
    let last_answer = chat.live.as_ref().and_then(|live| live.last_answer);
    let used = last_answer.map_or(0, |answer| answer.prompt_tokens);
    if let Some(live) = &chat.live
        && used > 0
        && chat.window > 0
    {
        return gauge(chat, live, used, wants_details(words));
    }
    let Some(messages) = chat.messages else {
        return UNREADABLE.to_owned();
    };
    if messages.is_empty() {
        return "No context data available yet. Send a message to start a session.".to_owned();
    }
    let (tokens, count) = estimate_of_messages(messages);
    let tokens = format_commas(tokens as u64);
    let estimate = format!("Estimated context: ~{tokens} tokens across {count} messages");
    [HEADER, "", &estimate, DETAIL_AFTER_FIRST].join("\n")
}

/// The answer in the program with the full screen, whose chats have the source `tui`. `shown` has the role of each message
/// that the program shows.
#[must_use]
pub fn context_answer_in_terminal<'a>(
    chat: &ContextChat<'_>,
    shown: impl IntoIterator<Item = &'a str>,
    words: &str,
) -> String {
    const ROLES: [&str; 4] = ["user", "assistant", "tool", "system"];
    let shown: Vec<&str> = shown.into_iter().collect();
    let count = |role: &str| shown.iter().filter(|shown| **shown == role).count();
    let mut lines = vec![match shown.len() {
        0 => "Conversation is empty (no messages yet).".to_owned(),
        messages => format!("Conversation: {messages} messages"),
    }];
    lines.push(format!(
        "  {}",
        ROLES
            .map(|role| format!("{role}: {}", count(role)))
            .join(", ")
    ));
    if !chat.model.is_empty() {
        lines.push(format!("Model: {}", chat.model));
    }
    lines.push("Provider: auto".to_owned());
    let Some(live) = &chat.live else {
        return lines.join("\n");
    };
    if let Some(messages) = chat.messages {
        let messages = without_notes(messages);
        lines.push(String::new());
        lines.extend(breakdown(chat, live, &messages, wants_details(words)));
    } else if let Some(answer) = live.last_answer.filter(|answer| answer.prompt_tokens > 0) {
        let used = format_commas(answer.prompt_tokens);
        lines.push(if chat.window > 0 {
            let percent = percent(answer.prompt_tokens, chat.window);
            let window = format_commas(chat.window);
            format!("Context usage: {used} / {window} tokens ({percent:.1}%)")
        } else {
            format!("Context usage: {used} tokens")
        });
    }
    lines.join("\n")
}

/// Whether the message is one that Hermes wrote for itself.
fn is_note(stored: &StoredMessage) -> bool {
    matches!(&stored.body, Message::Other(note) if note.role.as_str() == "session_meta")
}

fn wants_details(words: &str) -> bool {
    matches!(
        words.trim().to_lowercase().as_str(),
        "all" | "full" | "details"
    )
}

/// Whether the message counts for the estimate of a chat that does not run.
fn says_something(stored: &StoredMessage) -> bool {
    let content = match &stored.body {
        Message::User(message) => &message.content,
        Message::Assistant(message) => &message.content,
        Message::Other(message) if matches!(message.role, Role::User | Role::Assistant) => {
            &message.content
        }
        _ => return false,
    };
    match content {
        Content::Empty => false,
        Content::Text(text) => !text.is_empty(),
        Content::Bytes(bytes) => !bytes.is_empty(),
        Content::Json(json) => !matches!(json.as_str(), "[]" | "{}"),
    }
}

/// The answer for a chat without a turn in this gateway, whose last turn before had `used` tokens. `used` and `window`
/// are above zero.
#[must_use]
pub fn context_answer_of_saved(
    model: &str,
    window: u64,
    window_source: WindowSource,
    used: u64,
) -> String {
    let mut lines = fill(model, window, window_source, used);
    lines.push(DETAIL_AFTER_FIRST.to_owned());
    lines.join("\n")
}

/// How full the window is.
fn fill(model: &str, window: u64, window_source: WindowSource, used: u64) -> Vec<String> {
    let percent = percent(used, window).min(100.0);
    let filled = blocks(percent);
    let source = window_source.mark();
    let model = if model.is_empty() { "?" } else { model };
    let (in_use, whole) = (format_commas(used), format_commas(window));
    vec![
        HEADER.to_owned(),
        String::new(),
        format!("Model: `{model}`"),
        format!("Window: {whole} tokens{source}"),
        format!("In use: {in_use} / {whole} ({percent:.0}%)"),
        "█".repeat(filled) + &"░".repeat(BAR_WIDTH - filled),
        format!(
            "Headroom to limit: {} tokens",
            format_commas(window.saturating_sub(used))
        ),
        String::new(),
    ]
}

fn gauge(chat: &ContextChat<'_>, live: &LiveContext<'_>, used: u64, has_details: bool) -> String {
    let mut lines = fill(chat.model, chat.window, chat.window_source, used);
    lines.extend(live.compression.map(|start| start.line(used)));
    lines.push("Compressions this session: 0".to_owned());
    lines.extend(live.totals.lines());
    lines.push(String::new());
    let Some(messages) = chat.messages else {
        lines.push(UNREADABLE.to_owned());
        return lines.join("\n");
    };
    lines.extend(breakdown(chat, live, messages, has_details));
    let files = render_context_file_lines(live.files);
    if !files.is_empty() {
        lines.push(String::new());
        lines.extend(files);
    }
    lines.join("\n")
}

impl CompressionStart {
    fn line(self, used: u64) -> String {
        let start = format_commas(self.tokens);
        let percent = self.share * 100.0;
        if used >= self.tokens {
            format!("⚠️ **Over auto-compression threshold ({start}, {percent:.0}%)**")
        } else {
            let left = format_commas(self.tokens - used);
            format!("Auto-compresses at: {start} ({percent:.0}%) — {left} to go")
        }
    }
}

impl SessionTotals {
    fn lines(self) -> [String; 5] {
        let [input, output, reasoning, total] = [
            self.input_tokens,
            self.output_tokens,
            self.reasoning_tokens,
            self.total_tokens,
        ]
        .map(format_commas);
        [
            String::new(),
            format!(
                "Session totals (cumulative across {} API calls)",
                self.answers
            ),
            format!("Input {input} · Output {output} · Reasoning {reasoning}"),
            format!("Total billed: {total}"),
            "_Throughput, not context size — each call re-sends the window above._".to_owned(),
        ]
    }
}

/// What fills the window, by kind.
fn usage(
    chat: &ContextChat<'_>,
    live: &LiveContext<'_>,
    messages: &[StoredMessage],
) -> ContextBreakdown {
    let mut usage = compute_context_breakdown(
        &live.prompt.stable,
        &live.prompt.context,
        &live.prompt.volatile,
        live.tools,
        tokens_of_messages(messages, Thoughts::All),
        whole(chat.window),
        chat.model,
    );
    let after_first = live
        .first_answer
        .and_then(|answer| answer.with_newer_messages(messages, Thoughts::OfTheLastAnswer));
    let after_last = || {
        live.last_answer?
            .with_newer_messages(messages, Thoughts::All)
    };
    let measured = || {
        let tokens = whole(live.last_answer?.prompt_tokens);
        (tokens > 0).then_some((tokens, FROM_THE_SERVER))
    };
    if let Some((used, source)) = after_first.or_else(after_last).or_else(measured) {
        usage.set_used(used, source);
    }
    usage
}

/// The text about what fills the window.
fn breakdown(
    chat: &ContextChat<'_>,
    live: &LiveContext<'_>,
    messages: &[StoredMessage],
    has_details: bool,
) -> Vec<String> {
    let usage = usage(chat, live, messages);
    let mut lines = render_context_category_lines(&usage);
    if usage.context_max > 0 {
        lines.extend(window_lines(&usage));
    }
    lines.extend(live.cache.as_ref().map(|cache| cache.line(&live.now)));
    if !has_details {
        let hint = "Use /context all for per-skill and per-toolset costs.";
        lines.extend([String::new(), hint.to_owned()]);
    } else if !live.tools.is_empty() {
        lines.push(String::new());
        lines.extend(toolset_lines(live));
    }
    lines
}

fn window_lines(usage: &ContextBreakdown) -> [String; 3] {
    let source = match usage.context_source.as_str() {
        FROM_THE_SERVER => "provider usage",
        FROM_THE_SERVER_AND_AN_ESTIMATE => "provider usage + estimated new messages",
        FROM_AN_ESTIMATE => "local estimate",
        other => other,
    };
    let mark = if usage.context_estimated { "~" } else { "" };
    let percent = usage.context_percent;
    let [used, max] =
        [usage.context_used, usage.context_max].map(|tokens| format_commas(tokens as u64));
    [
        String::new(),
        format!("Context window: {mark}{used} / {max} tokens ({mark}{percent}%)"),
        format!("Source: {source}; category counts are local estimates."),
    ]
}

impl ContextBreakdown {
    fn set_used(&mut self, used: usize, source: &str) {
        self.context_used = if self.context_max > 0 {
            used.min(self.context_max)
        } else {
            used
        };
        self.context_percent = percent_of_window(self.context_used, self.context_max);
        self.context_estimated = source != FROM_THE_SERVER;
        source.clone_into(&mut self.context_source);
    }
}

impl CountedAnswer {
    /// The tokens of the chat, and where the number is from. The model server counted the request and the answer, so only
    /// the messages after them need an estimate.
    fn with_newer_messages(
        self,
        messages: &[StoredMessage],
        thoughts: Thoughts,
    ) -> Option<(usize, &'static str)> {
        if self.prompt_tokens == 0 || self.messages == 0 {
            return None;
        }
        let (in_request, newer) = messages.split_at_checked(self.messages)?;
        // As in Hermes, a note among the messages means that these are not those of the request.
        if in_request.iter().any(is_note) {
            return None;
        }
        let newer = match newer {
            [answer, newer @ ..] if is_answer(&answer.body) => newer,
            newer => newer,
        };
        let counted = whole(self.prompt_tokens.saturating_add(self.completion_tokens));
        Some(if newer.is_empty() {
            (counted, FROM_THE_SERVER)
        } else {
            let estimate = tokens_of_messages(newer, thoughts);
            (
                counted.saturating_add(estimate),
                FROM_THE_SERVER_AND_AN_ESTIMATE,
            )
        })
    }
}

impl PromptCache {
    fn end(&self) -> Timestamp {
        let end = self.used_at.saturating_add(CACHE_LIFETIME);
        end.unwrap_or(self.used_at)
    }

    /// Whether the server still has the cache, for `/usage`. `None`: a server on the same computer does not say it.
    ///
    /// Hermes: `render_prompt_cache_state` in `agent/prompt_cache_clock.py`.
    #[must_use]
    pub fn state(&self, now: &ZonedDateTime) -> Option<String> {
        if self.is_local {
            return None;
        }
        let end = self.end();
        let left = end.duration_since(now.timestamp());
        Some(if left.is_positive() {
            let until = end
                .to_zoned_datetime(now.time_zone().clone())
                .strftime("%H:%M");
            format!("live, {} left (until {until})", duration(left))
        } else {
            "cold (the next message re-processes the full prompt)".to_owned()
        })
    }

    /// Hermes: `cache_window_payload` in `agent/prompt_cache_clock.py`.
    fn window(&self) -> CacheWindow {
        const TIER: &str = "30m";
        let seconds = |time: Timestamp| time.as_duration().as_secs_f64();
        let end = seconds(self.end());
        CacheWindow {
            guaranteed_until: end,
            estimated_until: (!self.is_local).then_some(end),
            tier: TIER,
            confidence: "declared",
            reason: "openai_spec_30m",
            refreshed_at: seconds(self.used_at),
            coverage: HashMap::from([(TIER, end)]),
            warming_off: false,
            learned: None,
            tier_pending: false,
        }
    }

    fn line(&self, now: &ZonedDateTime) -> String {
        let end = self.end();
        let left = end.duration_since(now.timestamp());
        if left.is_positive() {
            let until = end
                .to_zoned_datetime(now.time_zone().clone())
                .strftime("%H:%M");
            let left = duration(left);
            format!("Prompt cache: warm until {until} ({left} left; 30m, declared).")
        } else if self.is_local {
            "Prompt cache: unknown (this provider does not publish its cache retention).".to_owned()
        } else {
            let ago = duration(left.abs());
            format!(
                "Prompt cache: expired {ago} ago (30m, declared); the next message re-processes the full prompt."
            )
        }
    }
}

fn duration(time: SignedDuration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    match (hours, minutes, seconds % 60) {
        (0, 0, seconds) => format!("{seconds}s"),
        (0, minutes, 0) => format!("{minutes}m"),
        (0, minutes, seconds) => format!("{minutes}m {seconds}s"),
        (hours, 0, _) => format!("{hours}h"),
        (hours, minutes, _) => format!("{hours}h {minutes}m"),
    }
}

fn toolset_lines(live: &LiveContext<'_>) -> Vec<String> {
    let toolsets = compute_toolsets_breakdown(live.tools, live.toolsets);
    let mut lines = vec!["Toolsets by schema cost (largest first)".to_owned()];
    lines.extend(toolsets.iter().take(TABLE_LIMIT).map(|toolset| {
        let tokens = format_commas(toolset.json_bytes.div_ceil(CHARS_PER_TOKEN) as u64);
        let (name, count) = (&toolset.toolset, toolset.tool_count);
        format!("  {name:<24} {count:>3} tools ~{tokens:>8} tokens")
    }));
    if toolsets.len() > TABLE_LIMIT {
        lines.push(format!("  … and {} more", toolsets.len() - TABLE_LIMIT));
    }
    lines
}

fn whole(tokens: u64) -> usize {
    usize::try_from(tokens).unwrap_or(usize::MAX)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "no chat has so many tokens that it matters"
)]
fn percent(used: u64, window: u64) -> f64 {
    used as f64 / window as f64 * 100.0
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the percentage is between 0 and 100"
)]
fn blocks(percent: f64) -> usize {
    (percent / 100.0 * 24.0).round_ties_even() as usize
}
