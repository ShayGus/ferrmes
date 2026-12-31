//! Counts the tokens and the time that a chat used, and writes them as Hermes does.

use std::{collections::VecDeque, mem, ops::AddAssign, str::FromStr, time::Duration};

use ferrmes_prompt::{CountedAnswer, PromptCache, SessionTotals};
use ferrmes_tools::is_local_endpoint;
use ferrmes_types::Session;
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::Value;

use super::{
    config::Route,
    rate_limits::RateLimits,
    wire::{ContextBar, SessionUsage, StatusBar, Usage},
};

/// How many answers count for the speed of the model.
const RECENT_ANSWERS: usize = 10;
/// Says that the size of the chat is not a guess.
const FROM_THE_MODEL_SERVER: &str = "provider_usage";

/// The tokens that one answer used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "Value")]
#[expect(
    clippy::struct_field_names,
    reason = "these are the names that Hermes uses"
)]
pub(super) struct TokenUsage {
    /// With the tokens that the model server read from its cache or wrote to it.
    pub(super) prompt_tokens: u64,
    pub(super) completion_tokens: u64,
    pub(super) cache_read_tokens: u64,
    pub(super) cache_write_tokens: u64,
    pub(super) reasoning_tokens: u64,
}

impl TokenUsage {
    pub(super) fn total(self) -> u64 {
        self.prompt_tokens.saturating_add(self.completion_tokens)
    }
}

/// Model servers use different names for the same number. The names and their order are those of `normalize_usage` in
/// Hermes. The first number that is not zero counts.
impl From<Value> for TokenUsage {
    fn from(sent: Value) -> Self {
        let first = |names: &[&str]| {
            names
                .iter()
                .filter_map(|name| sent.pointer(name))
                .map(count)
                .find(|&count| count > 0)
                .unwrap_or_default()
        };
        let cache_read_tokens = first(&[
            "/prompt_tokens_details/cached_tokens",
            "/cache_read_input_tokens",
            "/prompt_cache_hit_tokens",
            "/cached_tokens",
        ]);
        let cache_write_tokens = first(&[
            "/prompt_tokens_details/cache_write_tokens",
            "/prompt_tokens_details/cache_creation_input_tokens",
            "/cache_creation_input_tokens",
            "/cache_write_tokens",
        ]);
        Self {
            // Some servers do not count the tokens of the cache here.
            prompt_tokens: first(&["/prompt_tokens", "/input_tokens"])
                .max(cache_read_tokens.saturating_add(cache_write_tokens)),
            completion_tokens: first(&["/completion_tokens", "/output_tokens"]),
            cache_read_tokens,
            cache_write_tokens,
            reasoning_tokens: first(&[
                "/output_tokens_details/reasoning_tokens",
                "/completion_tokens_details/reasoning_tokens",
                "/output_tokens_details/thinking_tokens",
            ]),
        }
    }
}

/// Reads a number of tokens as Hermes does. A wrong number is zero, so it does not break the answer.
fn count(sent: &Value) -> u64 {
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "`as` cuts the fraction off, and makes zero of a number below zero"
    )]
    let whole = |number: f64| number as u64;
    match sent {
        Value::Number(number) => number.as_u64().or_else(|| number.as_f64().map(whole)),
        Value::String(text) => {
            let text = text.trim();
            let digits = text.strip_prefix('+').unwrap_or(text);
            // The largest number stands for all that are too large. What is no number counts as nothing.
            let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
            is_number.then(|| digits.parse().unwrap_or(u64::MAX))
        }
        Value::Bool(is_one) => Some(u64::from(*is_one)),
        _ => None,
    }
    .unwrap_or_default()
}

/// A server can send a wrong number of any size. Then the sum is the largest number.
impl AddAssign for TokenUsage {
    fn add_assign(&mut self, other: Self) {
        let add = |sum: &mut u64, more| *sum = sum.saturating_add(more);
        add(&mut self.prompt_tokens, other.prompt_tokens);
        add(&mut self.completion_tokens, other.completion_tokens);
        add(&mut self.cache_read_tokens, other.cache_read_tokens);
        add(&mut self.cache_write_tokens, other.cache_write_tokens);
        add(&mut self.reasoning_tokens, other.reasoning_tokens);
    }
}

/// What a chat used from its start. Only answers that the model finished count, as in Hermes.
#[derive(Default)]
pub(super) struct ChatUsage {
    tokens: TokenUsage,
    last_answer: TokenUsage,
    answers: u64,
    /// The time and the tokens of the last answers.
    recent: VecDeque<(Duration, u64)>,
    completion_tokens_of_turn: u64,
    has_run: bool,
    /// The first answer of the last turn that has one, and the newest answer.
    first_answer: Option<CountedAnswer>,
    newest_answer: Option<CountedAnswer>,
    /// The turn has no counted answer yet.
    is_new_turn: bool,
    /// When the gateway sent the last request whose answer used the cache of the model server.
    cache_used_at: Option<Timestamp>,
    /// What the server said last about its limits.
    limits: Option<RateLimits>,
}

/// What `/context` shows about the answers of a chat.
pub(super) struct ContextUsage {
    pub(super) first_answer: Option<CountedAnswer>,
    pub(super) last_answer: Option<CountedAnswer>,
    pub(super) totals: SessionTotals,
    cache_used_at: Option<Timestamp>,
}

impl ContextUsage {
    /// The cache of the server at `route`, if an answer used it.
    pub(super) fn cache(&self, route: &Route) -> Option<PromptCache> {
        Some(PromptCache {
            used_at: self.cache_used_at?,
            is_local: is_local_endpoint(&route.base_url),
        })
    }
}

impl ChatUsage {
    pub(super) fn tokens(&self) -> TokenUsage {
        self.tokens
    }

    pub(super) fn has_answers(&self) -> bool {
        self.answers > 0
    }

    pub(super) fn has_limits(&mut self, limits: RateLimits) {
        self.limits = Some(limits);
    }

    pub(super) fn limits(&self) -> Option<&RateLimits> {
        self.limits.as_ref()
    }

    pub(super) fn start_turn(&mut self) {
        self.has_run = true;
        self.completion_tokens_of_turn = 0;
        self.is_new_turn = true;
    }

    /// Adds a finished answer. Some model servers do not say how many tokens it has. `messages` is how many messages
    /// the request had.
    pub(super) fn add(&mut self, answer: Option<TokenUsage>, took: Duration, messages: usize) {
        self.answers += 1;
        let Some(tokens) = answer else { return };
        self.tokens += tokens;
        self.completion_tokens_of_turn = self
            .completion_tokens_of_turn
            .saturating_add(tokens.completion_tokens);
        self.last_answer = tokens;
        let counted = CountedAnswer {
            prompt_tokens: tokens.prompt_tokens,
            completion_tokens: tokens.completion_tokens,
            messages,
        };
        self.newest_answer = Some(counted);
        if mem::take(&mut self.is_new_turn) {
            self.first_answer = Some(counted);
        }
        if tokens.cache_read_tokens > 0 || tokens.cache_write_tokens > 0 {
            self.cache_used_at = Timestamp::now().checked_sub(took).ok();
        }
        self.recent.truncate(RECENT_ANSWERS - 1);
        self.recent.push_front((took, tokens.completion_tokens));
    }

    /// `None` before the first turn.
    pub(super) fn context(&self) -> Option<ContextUsage> {
        let tokens = Usage::from(self.tokens);
        self.has_run.then_some(ContextUsage {
            first_answer: self.first_answer,
            last_answer: self.newest_answer,
            totals: SessionTotals {
                answers: self.answers,
                input_tokens: tokens.input_tokens,
                output_tokens: tokens.output_tokens,
                reasoning_tokens: tokens.reasoning_tokens,
                total_tokens: tokens.total_tokens,
            },
            cache_used_at: self.cache_used_at,
        })
    }

    pub(super) fn stats<'a>(&'a self, route: Option<&'a Route>) -> SessionUsage<'a> {
        // Hermes retains session statistics only after a successful response.
        self.snapshot(route.filter(|_| self.answers > 0))
    }

    /// Live events know the route even when the first answer is refused.
    pub(super) fn snapshot<'a>(&'a self, route: Option<&'a Route>) -> SessionUsage<'a> {
        // Hermes does not know the model before the first turn.
        let route = route.filter(|_| self.has_run);
        let context_length = route.map(|route| route.window.tokens);
        let in_context = self.last_answer.total();
        let time: Duration = self.recent.iter().map(|(took, _)| took).sum();
        let tokens = self
            .recent
            .iter()
            .map(|(_, tokens)| to_f64(*tokens))
            .sum::<f64>();
        let speed = |value: f64| {
            let is_known = 0.0 < value && value < 1e6;
            is_known.then(|| rounded(value, 2)).flatten()
        };
        SessionUsage {
            tokens: self.tokens.into(),
            api_calls: self.answers,
            last_prompt_tokens: self.last_answer.prompt_tokens,
            context_tokens: context_length.map_or(in_context, |length| in_context.min(length)),
            context_length,
            config_context_length: route.and_then(|route| route.window.pinned()),
            context_source: route.map(|_| FROM_THE_MODEL_SERVER),
            compression_count: 0,
            avg_latency_s: speed(time.as_secs_f64() / to_f64(self.recent.len() as u64)),
            tokens_per_s: speed(tokens / time.as_secs_f64()),
            last_turn_tokens: self.completion_tokens_of_turn,
            rate_limit: self.limits.as_ref(),
            active_subagents: 0,
            model: route.map_or("", |route| &route.model),
            provider: route.map_or("", |route| &route.provider),
            fallback_model: None,
        }
    }
}

impl<'a> From<&SessionUsage<'a>> for StatusBar<'a> {
    fn from(stats: &SessionUsage<'a>) -> Self {
        let tokens = &stats.tokens;
        let context = stats
            .context_length
            .filter(|&length| length > 0 && stats.last_prompt_tokens > 0)
            .and_then(|length| {
                let used = stats.last_prompt_tokens.min(length);
                Some(ContextBar {
                    context_used: used,
                    context_max: length,
                    context_percent: percent(used, length)?,
                    context_source: FROM_THE_MODEL_SERVER,
                    context_estimated: false,
                })
            });
        Self {
            model: stats.model,
            input: match tokens.input_tokens {
                0 => wide(tokens.prompt_tokens),
                input => wide(input),
            },
            output: wide(tokens.output_tokens),
            reasoning: wide(tokens.reasoning_tokens),
            prompt: wide(tokens.prompt_tokens),
            completion: wide(tokens.completion_tokens),
            total: wide(tokens.total_tokens),
            calls: wide(stats.api_calls),
            context,
            compressions: stats.context_source.map(|_| stats.compression_count),
            cache_hit_pct: (tokens.cache_read_tokens > 0 && tokens.prompt_tokens > 0)
                .then(|| percent(tokens.cache_read_tokens, tokens.prompt_tokens))
                .flatten(),
            avg_latency_s: stats.avg_latency_s.and_then(|value| rounded(value, 1)),
            avg_tps: stats.tokens_per_s.and_then(|value| rounded(value, 1)),
            active_subagents: Some(stats.active_subagents),
        }
    }
}

/// The numbers of a chat from the file, for a chat whose model did not answer since the start of the gateway.
pub(super) fn saved(chat: &Session) -> StatusBar<'_> {
    let usage = &chat.usage;
    let input = usage.input;
    let output = usage.output;
    let cache_read = usage.cache_read;
    let cache_write = usage.cache_write;
    let prompt = input.saturating_add(cache_read).saturating_add(cache_write);
    StatusBar {
        model: chat.details.model.as_deref().unwrap_or_default(),
        input: if input == 0 { prompt } else { input },
        output,
        reasoning: usage.reasoning,
        prompt,
        completion: output,
        total: input.saturating_add(output),
        calls: usage.calls,
        context: None,
        compressions: None,
        cache_hit_pct: (cache_read > 0 && prompt > 0)
            .then(|| percent(cache_read.unsigned_abs(), prompt.unsigned_abs()))
            .flatten(),
        avg_latency_s: None,
        avg_tps: None,
        active_subagents: None,
    }
}

fn wide(number: u64) -> i64 {
    i64::try_from(number).unwrap_or(i64::MAX)
}

fn percent(part: u64, whole: u64) -> Option<u64> {
    let percent = rounded(to_f64(part) / to_f64(whole) * 100.0, 0);
    percent.map(|percent: u64| percent.min(100))
}

/// Rounds as `round` in Python does: from the exact value, and a half to the even digit.
fn rounded<T: FromStr>(value: f64, decimals: usize) -> Option<T> {
    format!("{value:.decimals$}").parse().ok()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "no chat has so many tokens that it matters"
)]
fn to_f64(count: u64) -> f64 {
    count as f64
}

#[cfg(test)]
mod tests {
    use ferrmes_prompt::WindowSource;
    use serde_json::json;

    use super::*;
    use crate::gateway::windows::Window;

    fn route(context_length: u64) -> Route {
        Route {
            model: "fake-model".to_owned(),
            window: Window {
                tokens: context_length,
                source: WindowSource::Settings,
            },
            ..Route::example()
        }
    }

    /// The numbers are from `tests/gateway/test_local_viewer_usage.py` in Hermes.
    #[test]
    fn the_numbers_are_those_of_hermes() {
        let mut usage = ChatUsage::default();
        usage.start_turn();
        let first: TokenUsage = serde_json::from_value(json!({
            "prompt_tokens": 100, "completion_tokens": 10, "completion_tokens_details": null,
            "prompt_tokens_details": {"cached_tokens": 10, "cache_write_tokens": 5},
        }))
        .unwrap();
        usage.add(Some(first), Duration::from_secs(1), 1);
        let second = TokenUsage {
            prompt_tokens: 900,
            completion_tokens: 30,
            ..TokenUsage::default()
        };
        usage.start_turn();
        usage.add(Some(second), Duration::from_secs(3), 1);
        usage.add(None, Duration::from_secs(50), 1);

        let route = route(128_000);
        let stats = usage.stats(Some(&route));
        assert_eq!(
            serde_json::to_value(&stats).unwrap(),
            json!({
                "input_tokens": 985, "output_tokens": 40, "cache_read_tokens": 10,
                "cache_write_tokens": 5, "prompt_tokens": 1000, "completion_tokens": 40,
                "total_tokens": 1040, "reasoning_tokens": 0, "api_calls": 3,
                "last_prompt_tokens": 900, "context_tokens": 930, "context_length": 128_000,
                "config_context_length": 128_000, "context_source": "provider_usage",
                "compression_count": 0, "avg_latency_s": 2.0, "tokens_per_s": 10.0,
                "last_turn_tokens": 30, "rate_limit": null, "active_subagents": 0,
                "model": "fake-model", "provider": "custom", "fallback_model": null,
            })
        );
        assert_eq!(
            serde_json::to_value(StatusBar::from(&stats)).unwrap(),
            json!({
                "model": "fake-model", "input": 985, "output": 40, "reasoning": 0, "prompt": 1000,
                "completion": 40, "total": 1040, "calls": 3, "context_used": 900,
                "context_max": 128_000, "context_percent": 1, "context_source": "provider_usage",
                "context_estimated": false, "compressions": 0, "cache_hit_pct": 1,
                "avg_latency_s": 2.0, "avg_tps": 10.0, "active_subagents": 0,
            })
        );
    }

    #[test]
    fn numbers_that_nobody_knows_are_not_invented() {
        let route = route(200_000);
        let mut usage = ChatUsage::default();
        let fresh = serde_json::to_value(usage.stats(Some(&route))).unwrap();
        for unknown in ["context_length", "context_source", "avg_latency_s"] {
            assert_eq!(fresh[unknown], Value::Null, "{unknown}");
        }
        assert_eq!(fresh["model"], "");
        usage.start_turn();
        let bar = serde_json::to_value(StatusBar::from(&usage.snapshot(Some(&route)))).unwrap();
        assert_eq!(bar["compressions"], 0);
        for unknown in ["context_used", "cache_hit_pct", "avg_latency_s", "avg_tps"] {
            assert_eq!(bar.get(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn numbers_of_any_size_can_be_added() {
        let mut usage = ChatUsage::default();
        for _ in 0..2 {
            usage.start_turn();
            let text = r#"{"prompt_tokens": 123456789012345678901, "completion_tokens": "123456789012345678901"}"#;
            let answer = serde_json::from_str(text).unwrap();
            usage.add(Some(answer), Duration::from_secs(1), 1);
            let route = route(1_000);
            let stats = usage.stats(Some(&route));
            assert_eq!(stats.tokens.total_tokens, u64::MAX);
            assert_eq!(stats.last_turn_tokens, u64::MAX);
            assert_eq!(StatusBar::from(&stats).total, i64::MAX);
        }
    }

    /// Point 5 of ferrmes-7th.28. The status line shows the stored number, including one below zero.
    #[test]
    fn a_status_line_shows_a_token_number_below_zero() {
        use ferrmes_types::{ModelConfig, SessionDetails, SessionId, SessionUsage, Timestamp};
        let chat = Session {
            id: SessionId::new("s").unwrap(),
            source: None,
            created_source: None,
            details: SessionDetails {
                model: Some("small".to_owned()),
                ..SessionDetails::default()
            },
            model_config: ModelConfig::Known(ferrmes_types::JsonObject::default()),
            started_at: Timestamp::from_secs_f64(1.0),
            ended_at: None,
            end_reason: None,
            message_count: None,
            tool_call_count: None,
            revision: 0,
            generation: 0,
            usage: SessionUsage {
                input: -3,
                output: 1,
                ..SessionUsage::default()
            },
            unusual: ferrmes_types::UnusualValues::default(),
        };
        let bar = saved(&chat);
        assert_eq!(
            (bar.input, bar.output, bar.total, bar.calls),
            (-3, 1, -2, 0)
        );
    }

    #[test]
    fn a_context_is_never_more_than_full() {
        let route = route(1_000);
        let mut usage = ChatUsage::default();
        usage.start_turn();
        let answer = TokenUsage {
            prompt_tokens: 1_200,
            ..TokenUsage::default()
        };
        usage.add(Some(answer), Duration::from_secs(1), 1);
        let stats = usage.stats(Some(&route));
        assert_eq!(stats.context_tokens, 1_000);
        let bar = StatusBar::from(&stats);
        assert_eq!(bar.context.unwrap().context_percent, 100);
    }

    /// The first six are from the `test_normalize_usage_…` tests in `tests/agent/test_usage_pricing.py` of Hermes.
    /// The others come from a run of `normalize_usage` with the same input.
    #[test]
    fn the_names_of_all_model_servers_are_read_as_in_hermes() {
        // The prompt, the answer, read from the cache, written to the cache, and the hidden thinking.
        for (sent, expected) in [
            (
                json!({"prompt_tokens": 1000, "completion_tokens": 200, "prompt_tokens_details": {"cached_tokens": 500},
                    "cache_creation_input_tokens": 300}),
                [1000, 200, 500, 300, 0],
            ),
            (
                json!({"prompt_tokens": 1000, "completion_tokens": 200,
                    "prompt_tokens_details": {"cached_tokens": 100, "cache_creation_input_tokens": 300}}),
                [1000, 200, 100, 300, 0],
            ),
            (
                json!({"prompt_tokens": 1000, "completion_tokens": 200,
                    "prompt_tokens_details": {"cache_creation_input_tokens": 300}}),
                [1000, 200, 0, 300, 0],
            ),
            (
                json!({"prompt_tokens": 1000, "cache_creation_input_tokens": 400, "cache_write_tokens": 500,
                    "prompt_tokens_details": {"cache_write_tokens": 200, "cache_creation_input_tokens": 300}}),
                [1000, 0, 0, 200, 0],
            ),
            (
                json!({"prompt_tokens": 2000, "completion_tokens": 100, "prompt_tokens_details": {"cached_tokens": 900},
                    "cached_tokens": 1200}),
                [2000, 100, 900, 0, 0],
            ),
            (
                json!({"prompt_tokens": 100, "completion_tokens": -5,
                    "prompt_tokens_details": {"cached_tokens": -10, "cache_write_tokens": -20},
                    "completion_tokens_details": {"reasoning_tokens": -3}}),
                [100, 0, 0, 0, 0],
            ),
            (
                json!({"input_tokens": 1000, "output_tokens": 20}),
                [1000, 20, 0, 0, 0],
            ),
            (
                json!({"prompt_tokens": 1000, "completion_tokens": 20, "prompt_cache_hit_tokens": 640}),
                [1000, 20, 640, 0, 0],
            ),
            (
                json!({"prompt_tokens": 1000, "completion_tokens": 20, "cached_tokens": 256}),
                [1000, 20, 256, 0, 0],
            ),
            (
                json!({"prompt_tokens": 100, "cache_read_input_tokens": 400, "cache_creation_input_tokens": 300}),
                [700, 0, 400, 300, 0],
            ),
            (
                json!({"prompt_tokens": 0, "completion_tokens": 5, "input_tokens": 1000, "output_tokens": 20}),
                [1000, 5, 0, 0, 0],
            ),
            (
                json!({"output_tokens_details": {"reasoning_tokens": 9, "thinking_tokens": 8},
                    "completion_tokens_details": {"reasoning_tokens": 4}}),
                [0, 0, 0, 0, 9],
            ),
            (
                json!({"output_tokens_details": {"thinking_tokens": 8},
                    "completion_tokens_details": {"reasoning_tokens": 4}}),
                [0, 0, 0, 0, 4],
            ),
            (
                json!({"output_tokens_details": {"thinking_tokens": 8}}),
                [0, 0, 0, 0, 8],
            ),
        ] {
            assert_eq!(numbers(&sent), expected, "{sent}");
        }
    }

    #[test]
    fn a_wrong_number_does_not_break_the_answer() {
        for (sent, expected) in [
            (
                json!({"prompt_tokens": 1000.0, "completion_tokens": 20.9}),
                [1000, 20],
            ),
            (
                json!({"prompt_tokens": "1000", "completion_tokens": " 20 "}),
                [1000, 20],
            ),
            (
                json!({"prompt_tokens": -5, "completion_tokens": 20}),
                [0, 20],
            ),
            (
                json!({"prompt_tokens": [1], "completion_tokens": {"a": 1}}),
                [0, 0],
            ),
            (
                json!({"prompt_tokens": null, "prompt_tokens_details": 5}),
                [0, 0],
            ),
            (
                json!({"prompt_tokens": true, "input_tokens": 32700, "completion_tokens": false}),
                [1, 0],
            ),
            (
                json!({"prompt_tokens": "184467440737095516160bad", "input_tokens": 7,
                    "completion_tokens": "+8"}),
                [7, 8],
            ),
            (json!({}), [0, 0]),
        ] {
            assert_eq!(numbers(&sent)[..2], expected, "{sent}");
        }
    }

    fn numbers(sent: &Value) -> [u64; 5] {
        let usage = TokenUsage::deserialize(sent).unwrap();
        [
            usage.prompt_tokens,
            usage.completion_tokens,
            usage.cache_read_tokens,
            usage.cache_write_tokens,
            usage.reasoning_tokens,
        ]
    }

    #[test]
    fn a_half_goes_to_the_even_digit() {
        assert_eq!(rounded::<u64>(0.5, 0), Some(0));
        assert_eq!(rounded::<u64>(1.5, 0), Some(2));
        assert_eq!(rounded::<f64>(0.25, 1), Some(0.2));
    }
}
