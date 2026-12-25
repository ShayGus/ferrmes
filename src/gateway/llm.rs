//! Sends a chat to a model server in the "chat completions" form and reads the answer as it comes.

use std::{sync::Arc, time::Duration};

use chrono::{DateTime, NaiveDateTime, Utc};
use futures_util::StreamExt;
use reqwest::{Client, StatusCode, Url, header};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use sse_stream::SseByteStream;

use super::{config::Route, repetition::Watch, text, usage::TokenUsage};
use crate::with_causes;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest silence of a model server, as in Hermes.
const SILENCE: Duration = Duration::from_mins(3);
/// A model on this computer can need more time to read a long chat, as in Hermes.
const SILENCE_ON_THIS_COMPUTER: Duration = Duration::from_mins(15);
const LONGEST_ERROR_BODY: usize = 64 * 1024;
const LONGEST_ERROR_TEXT: usize = 300;
const LONGEST_RETRY_AFTER: Duration = Duration::from_mins(10);
/// Marks the end of the answer in the stream.
const DONE: &str = "[DONE]";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Role {
    User,
    Assistant,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(super) struct Message {
    pub(super) role: Role,
    pub(super) content: Arc<str>,
    /// Tells a client that a person does not see the message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) display_kind: Option<&'static str>,
}

impl Message {
    pub(super) fn new(role: Role, content: &str) -> Self {
        Self {
            role,
            content: content.into(),
            display_kind: None,
        }
    }

    /// Stands for an answer that nobody should see again. The model gets a note in its place.
    pub(super) fn hidden() -> Self {
        Self {
            display_kind: Some("hidden"),
            ..Self::new(Role::Assistant, "")
        }
    }

    pub(super) fn append(&mut self, more: &str) {
        if !more.is_empty() {
            self.content = [&*self.content, more].concat().into();
        }
    }
}

/// What the model server gets for one answer.
pub(super) struct Question {
    pub(super) messages: Vec<Message>,
    /// The longest answer. Without it, the model server uses its own limit.
    pub(super) max_tokens: Option<u32>,
    /// Whether the model server must say how many tokens the answer has.
    pub(super) with_usage: bool,
}

#[derive(Serialize)]
struct Request<'a> {
    model: &'a str,
    messages: &'a [Message],
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<StreamOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

/// What came back for one question.
#[derive(Debug)]
pub(super) struct Answered {
    pub(super) text: String,
    pub(super) ending: Ending,
    /// Not each model server sends it.
    pub(super) usage: Option<TokenUsage>,
}

/// How an answer ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ending {
    /// The model said all that it wanted to say.
    Finished,
    /// The model reached its limit for one answer.
    CutAtLimit,
    /// The server closed the connection, and nothing says that the answer is complete.
    BrokenOff,
    /// The gateway stopped the answer, because the model only repeated itself.
    RepeatedItself,
    /// The model did not want to answer. The text is its reason.
    Refused,
}

impl Ending {
    /// Some servers use other names or capital letters. The other names are those that Hermes knows.
    fn from_reason(reason: &str) -> Self {
        match reason.to_ascii_lowercase().as_str() {
            "length" | "max_tokens" => Self::CutAtLimit,
            "content_filter" => Self::Refused,
            _ => Self::Finished,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub(super) enum LlmError {
    #[error("HTTP {code}: {message}", code = .status.as_u16())]
    Refused {
        status: StatusCode,
        message: String,
        retry_after: Option<Duration>,
        /// The server does not know the option that asks for the number of tokens.
        rejects_usage: bool,
    },
    #[error("{0}")]
    Unreachable(String),
    #[error("the connection ended before the answer was complete: {0}")]
    Broken(String),
    #[error("the model server reported a problem: {0}")]
    Reported(String),
    #[error("the model server sent something that is not a chat answer: {0}")]
    NotAnAnswer(String),
}

impl LlmError {
    /// Whether the same request can work later.
    pub(super) fn can_retry(&self) -> bool {
        match self {
            Self::Refused { status, .. } => {
                status.is_server_error()
                    || matches!(
                        *status,
                        StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS
                    )
            }
            Self::Unreachable(_) | Self::Broken(_) | Self::Reported(_) => true,
            Self::NotAnAnswer(_) => false,
        }
    }

    pub(super) fn retry_after(&self) -> Option<Duration> {
        match self {
            Self::Refused { retry_after, .. } => *retry_after,
            _ => None,
        }
    }

    /// Whether the same request works without the question for the number of tokens.
    pub(super) fn rejects_usage(&self) -> bool {
        matches!(
            self,
            Self::Refused {
                rejects_usage: true,
                ..
            }
        )
    }
}

/// The connections to model servers. All chats share them.
pub(super) struct LlmClient {
    through_proxy: Client,
    on_this_computer: Client,
}

impl LlmClient {
    pub(super) fn new() -> Result<Self, reqwest::Error> {
        let client = || Client::builder().connect_timeout(CONNECT_TIMEOUT);
        Ok(Self {
            through_proxy: client().read_timeout(SILENCE).build()?,
            on_this_computer: client()
                .read_timeout(SILENCE_ON_THIS_COMPUTER)
                .no_proxy()
                .build()?,
        })
    }

    /// Sends the question and gives the text of each chunk to `on_text`. It is empty when the chunk has another
    /// content, such as the thoughts of the model.
    pub(super) async fn answer(
        &self,
        route: &Route,
        question: &Question,
        mut on_text: impl FnMut(&str),
    ) -> Result<Answered, LlmError> {
        let client = if is_this_computer(&route.url) {
            &self.on_this_computer
        } else {
            &self.through_proxy
        };
        let response = client
            .post(route.url.clone())
            .bearer_auth(route.key.secret())
            .json(&Request {
                model: &route.model,
                messages: &question.messages,
                stream: true,
                stream_options: question.with_usage.then_some(StreamOptions {
                    include_usage: true,
                }),
                max_tokens: question.max_tokens,
            })
            .send()
            .await
            .map_err(|error| {
                LlmError::Unreachable(route.key.redact(&with_causes(&error.without_url())))
            })?;
        if !response.status().is_success() {
            return Err(refusal(route, response).await);
        }

        let broken = |reason: String| LlmError::Broken(route.key.redact(&reason));
        let mut events = SseByteStream::new(response.bytes_stream());
        let mut text = String::new();
        let mut refusal = String::new();
        let mut ending = None;
        let mut usage = None;
        let mut watches = Watches::new();
        while let Some(event) = events.next().await {
            let event = event.map_err(|error| broken(with_causes(&error)))?;
            let Some(data) = event.data else { continue };
            if data == DONE {
                break;
            }
            let chunk: Chunk = serde_json::from_str(&data)
                .map_err(|error| LlmError::NotAnAnswer(error.to_string()))?;
            if let Some(problem) = chunk.error {
                return Err(LlmError::Reported(shorten(
                    &route.key.redact(&text_of(&problem)),
                )));
            }
            let new = chunk.choices.first().map(|choice| &choice.delta);
            if let Some(what) = new.and_then(|delta| watches.find_repeats(delta)) {
                // The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
                tracing::warn!(
                    target: "agent.chat_completion_helpers",
                    "Stream cut: the {what} turned into a runaway repetition loop (model={}, provider={}).",
                    route.model,
                    route.provider
                );
                ending = Some(Ending::RepeatedItself);
                break;
            }
            on_text(new.map_or_default(|delta| &*delta.content));
            if let Some(Choice {
                delta,
                finish_reason,
            }) = chunk.choices.into_iter().next()
            {
                text += &delta.content;
                refusal += &delta.refusal;
                if let Some(reason) = finish_reason.filter(|reason| !reason.is_empty()) {
                    ending = Some(Ending::from_reason(&reason));
                }
            } else if [true.into(), 1.into(), "true".into()].contains(&chunk.last_one) {
                ending = ending.or(Some(Ending::Finished));
            }
            usage = chunk.usage.or(usage);
        }
        let mut ending = match ending {
            Some(ending) => ending,
            None if text.is_empty() && refusal.is_empty() => {
                return Err(broken("the server closed it".to_owned()));
            }
            // The number of tokens comes after the last part of the answer.
            None if text.is_empty() || usage.is_some() => Ending::Finished,
            None => Ending::BrokenOff,
        };
        if text.trim().is_empty() && !refusal.trim().is_empty() {
            text = refusal;
            if ending == Ending::Finished {
                ending = Ending::Refused;
            }
        }
        Ok(Answered {
            text,
            ending,
            usage,
        })
    }
}

fn is_this_computer(url: &Url) -> bool {
    match url.host_str() {
        Some("localhost" | "[::1]") => true,
        Some(host) => host
            .parse::<std::net::Ipv4Addr>()
            .is_ok_and(|address| address.is_loopback()),
        None => false,
    }
}

async fn refusal(route: &Route, response: reqwest::Response) -> LlmError {
    let status = response.status();
    let retry_after_header = response
        .headers()
        .get(header::RETRY_AFTER)
        .and_then(|value| retry_after(value.to_str().ok()?));
    let mut body = Vec::new();
    let mut parts = response.bytes_stream();
    // The status is the important part. A body that breaks off gives a shorter message.
    while let Some(Ok(part)) = parts.next().await {
        body.extend_from_slice(&part);
        if body.len() >= LONGEST_ERROR_BODY {
            break;
        }
    }
    let body = String::from_utf8_lossy(&body);
    // The person sees a body that is not JSON as it is.
    let json: Value = serde_json::from_str(&body).unwrap_or_default();
    let message = match (&json["error"], &json["message"]) {
        (Value::Null, Value::String(message)) => message.clone(),
        (Value::Null, _) => body.trim().to_owned(),
        (problem, _) => text_of(problem),
    };
    let message = match shorten(&route.key.redact(&message)) {
        empty if empty.is_empty() => status.canonical_reason().unwrap_or("no reason").to_owned(),
        message => message,
    };
    LlmError::Refused {
        status,
        message,
        retry_after: retry_after_header
            .or_else(|| retry_after_in(&json["error"]))
            .or_else(|| retry_after_in(&json)),
        rejects_usage: matches!(status.as_u16(), 400 | 422) && rejects_usage(&body),
    }
}

/// Reads the pause that a server asks for: a number of seconds, or a date. HTTP has two older forms of a date.
fn retry_after(value: &str) -> Option<Duration> {
    let value = value.trim();
    let seconds = value.parse().or_else(|_| {
        let old_form = |form| NaiveDateTime::parse_from_str(value, form).map(|then| then.and_utc());
        DateTime::parse_from_rfc2822(value)
            .map(|then| then.to_utc())
            .or_else(|_| old_form("%A, %d-%b-%y %T GMT"))
            .or_else(|_| old_form("%a %b %e %T %Y"))
            .map(|then| (then - Utc::now()).as_seconds_f64())
    });
    // A pause of zero, and a date in the past, say nothing.
    let seconds = seconds
        .ok()
        .filter(|seconds: &f64| *seconds > 0.0 && seconds.is_finite())?;
    Duration::try_from_secs_f64(seconds.min(LONGEST_RETRY_AFTER.as_secs_f64())).ok()
}

fn retry_after_in(body: &Value) -> Option<Duration> {
    match &body["retry_after"] {
        Value::String(value) => retry_after(value),
        value => retry_after(&value.to_string()),
    }
}

/// Whether a server that checks all fields of a request does not know `stream_options`.
fn rejects_usage(body: &str) -> bool {
    let body = body.to_lowercase();
    // The words are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    body.contains("stream_options")
        && [
            "extra",
            "not supported",
            "unrecognized",
            "unexpected",
            "unknown",
        ]
        .iter()
        .any(|word| body.contains(word))
}

/// The text of a problem that a server describes in JSON.
fn text_of(problem: &Value) -> String {
    match (problem, &problem["message"]) {
        (Value::String(message), _) | (_, Value::String(message)) => message.clone(),
        _ => problem.to_string(),
    }
}

fn shorten(text: &str) -> String {
    text.chars().take(LONGEST_ERROR_TEXT).collect()
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default, deserialize_with = "null_as_default")]
    choices: Vec<Choice>,
    usage: Option<TokenUsage>,
    error: Option<Value>,
    /// Some servers mark the last chunk with it, and send no reason for the end.
    #[serde(default, rename = "lastOne")]
    last_one: Value,
}

#[derive(Deserialize)]
struct Choice {
    #[serde(default, deserialize_with = "null_as_default")]
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Delta {
    #[serde(deserialize_with = "readable_or_null")]
    content: String,
    /// The thoughts of the model. Servers have three names for them.
    reasoning_content: Value,
    reasoning: Value,
    reasoning_details: Value,
    /// The reason of a model that does not want to answer.
    #[serde(deserialize_with = "readable_or_null")]
    refusal: String,
}

impl Delta {
    fn thoughts(&self) -> &str {
        let thoughts = [&self.reasoning_content, &self.reasoning];
        let mut thoughts = thoughts.into_iter().filter_map(Value::as_str);
        thoughts.find(|text| !text.is_empty()).unwrap_or_default()
    }

    fn detailed_thoughts(&self) -> impl Iterator<Item = &str> {
        let details = self.reasoning_details.as_array().into_iter().flatten();
        details.filter_map(|detail| match detail["type"].as_str()? {
            "reasoning.text" => detail["text"].as_str(),
            "reasoning.summary" => detail["summary"].as_str(),
            _ => None,
        })
    }
}

/// One watch for each text that a model sends.
struct Watches {
    content: Watch,
    thoughts: Watch,
    detailed_thoughts: Watch,
}

impl Watches {
    fn new() -> Self {
        Self {
            content: Watch::new(),
            thoughts: Watch::new(),
            detailed_thoughts: Watch::new(),
        }
    }

    /// The name of the text that repeats itself now.
    fn find_repeats(&mut self, delta: &Delta) -> Option<&'static str> {
        let details: String = delta.detailed_thoughts().collect();
        if self.thoughts.add(delta.thoughts()) || self.detailed_thoughts.add(&details) {
            return Some("reasoning");
        }
        self.content.add(&delta.content).then_some("content")
    }
}

fn null_as_default<'de, D: Deserializer<'de>, T: Default + Deserialize<'de>>(
    deserializer: D,
) -> Result<T, D::Error> {
    Ok(Option::deserialize(deserializer)?.unwrap_or_default())
}

fn readable_or_null<'de, D: Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    #[derive(Deserialize)]
    #[serde(transparent)]
    struct Readable(#[serde(deserialize_with = "text::readable")] String);

    Ok(Option::<Readable>::deserialize(deserializer)?.map_or_else(String::new, |text| text.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Datelike, TimeDelta};

    /// The cases are from `tests/agent/test_retry_utils.py` in Hermes.
    #[test]
    fn a_pause_is_a_number_of_seconds_or_a_date() {
        let seconds = |value: &str| retry_after(value).map(|pause| pause.as_secs_f64());
        assert_eq!(seconds("120"), Some(120.0));
        assert_eq!(seconds(" 4.5 "), Some(4.5));
        assert_eq!(seconds("86400"), Some(600.0));
        for nothing in ["0", "-1", "nan", "inf", "soon", ""] {
            assert_eq!(seconds(nothing), None, "{nothing}");
        }
        let date = |offset: i64| {
            let then = Utc::now() + TimeDelta::seconds(offset);
            then.format("%a, %d %b %Y %H:%M:%S GMT").to_string()
        };
        let pause = seconds(&date(90)).unwrap();
        assert!((80.0..=91.0).contains(&pause), "{pause}");
        assert_eq!(seconds(&date(-90)), None);
    }

    async fn pause_from_response(header: Option<&str>, body: &Value) -> Option<Duration> {
        let mut response = axum::http::Response::builder().status(429);
        if let Some(header) = header {
            response = response.header(header::RETRY_AFTER, header);
        }
        refusal(
            &Route::example(),
            response.body(body.to_string()).unwrap().into(),
        )
        .await
        .retry_after()
    }

    /// Hermes `test_numeric_value`, `test_429_sdk_unwrap_keeps_sibling_wait_and_header_precedence`,
    /// and `test_invalid_retry_after_does_not_mask_a_usable_outer_wait`.
    #[tokio::test]
    async fn a_pause_can_be_in_the_body() {
        use serde_json::json;

        for (body, milliseconds) in [
            (json!({"retry_after": 1.5}), Some(1500)),
            (json!({"retry_after": "2"}), Some(2000)),
            (json!({"retry_after": 45}), Some(45000)),
            (json!({"retry_after": 3.25}), Some(3250)),
            (
                json!({"error": {"retry_after": "3.25"}, "retry_after": 19}),
                Some(3250),
            ),
            (
                json!({"error": {"retry_after": 86400}, "retry_after": 19}),
                Some(600_000),
            ),
            (json!({"retry_after": null}), None),
            (json!({"retry_after": true}), None),
            (json!("retry_after"), None),
            (json!({}), None),
        ] {
            assert_eq!(
                pause_from_response(None, &body).await,
                milliseconds.map(Duration::from_millis),
                "{body}"
            );
        }
        for (inner, fallback) in [
            (json!({"message": "rate limit exceeded"}), 19),
            (json!("rate limit exceeded"), 19),
            (json!({"retry_after": 7}), 7),
        ] {
            let body = json!({"error": inner, "retry_after": 19});
            for (header, expected) in [
                (None, fallback),
                (Some("3"), 3),
                (Some("0"), fallback),
                (Some("-1"), fallback),
                (Some("Sun, 06 Nov 1994 08:49:37 GMT"), fallback),
                (Some("NaN"), fallback),
                (Some("inf"), fallback),
                (Some("soon"), fallback),
                (Some(""), fallback),
                (Some("86400"), 600),
            ] {
                assert_eq!(
                    pause_from_response(header, &body).await,
                    Some(Duration::from_secs(expected)),
                    "{header:?}: {body}"
                );
            }
        }
        for invalid in [
            json!("inf"),
            json!("NaN"),
            json!(0),
            json!(-1),
            json!(null),
            json!(true),
            json!([]),
            json!({}),
            json!(""),
        ] {
            assert_eq!(
                pause_from_response(
                    None,
                    &json!({"error": {"retry_after": invalid}, "retry_after": 19})
                )
                .await,
                Some(Duration::from_secs(19)),
                "{invalid}"
            );
            assert_eq!(
                pause_from_response(None, &json!({"error": {"retry_after": invalid}})).await,
                None,
                "{invalid}"
            );
        }
    }

    /// The date cases of `tests/agent/test_retry_utils.py` in Hermes.
    #[tokio::test]
    async fn retry_dates_in_headers_and_bodies_use_all_http_date_forms() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(
            folder.path().join("config.yaml"),
            "model: {provider: custom, default: small, base_url: 'http://127.0.0.1:1/v1', api_key: test-key}",
        )
        .unwrap();
        let route = crate::gateway::config::Config::read(folder.path())
            .await
            .unwrap()
            .route(None)
            .unwrap();
        let then = (Utc::now() + TimeDelta::days(370)).with_day(1).unwrap();
        let dates = [
            then.format("%a, %d %b %Y %H:%M:%S GMT").to_string(),
            then.format("%A, %d-%b-%y %H:%M:%S GMT").to_string(),
            then.format("%a %b %e %H:%M:%S %Y").to_string(),
            then.format("%a %b %-d %H:%M:%S %Y").to_string(),
            then.with_timezone(&chrono::FixedOffset::east_opt(7200).unwrap())
                .to_rfc2822(),
        ];
        for date in &dates {
            let response = axum::http::Response::builder()
                .status(429)
                .header(header::RETRY_AFTER, date)
                .body(String::new())
                .unwrap();
            let error = refusal(&route, response.into()).await;
            assert_eq!(
                error.retry_after(),
                Some(Duration::from_secs(600)),
                "{date}"
            );
        }
        for body in [
            serde_json::json!({"error": {"retry_after": dates[2]}}),
            serde_json::json!({"retry_after": dates[3]}),
        ] {
            let response = axum::http::Response::builder()
                .status(429)
                .body(body.to_string())
                .unwrap();
            let error = refusal(&route, response.into()).await;
            assert_eq!(
                error.retry_after(),
                Some(Duration::from_secs(600)),
                "{body}"
            );
        }
    }

    #[test]
    fn only_a_server_that_does_not_know_the_option_rejects_it() {
        assert!(rejects_usage(
            r#"{"detail": [{"type": "extra_forbidden", "loc": ["body", "stream_options"]}]}"#
        ));
        assert!(!rejects_usage(r#"{"error": "stream_options is too long"}"#));
        assert!(!rejects_usage(r#"{"error": "unknown model"}"#));
    }
}
