//! Sends a chat to a model server in the "chat completions" form and reads the answer as it comes.

use std::{ops::AddAssign, sync::Arc, time::Duration};

use futures_util::StreamExt;
use reqwest::{Client, StatusCode, Url, header};
use serde::{Deserialize, Deserializer, Serialize};
use sse_stream::SseByteStream;

use super::{config::Route, text};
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
}

#[derive(Serialize)]
struct Request<'a> {
    model: &'a str,
    messages: &'a [Message],
    stream: bool,
    stream_options: StreamOptions,
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

/// The tokens that one answer used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(super) struct TokenUsage {
    pub(super) prompt_tokens: u64,
    pub(super) completion_tokens: u64,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) prompt_tokens_details: PromptDetails,
    #[serde(deserialize_with = "null_as_default")]
    pub(super) completion_tokens_details: CompletionDetails,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(super) struct PromptDetails {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) cached_tokens: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub(super) struct CompletionDetails {
    #[serde(deserialize_with = "null_as_default")]
    pub(super) reasoning_tokens: u64,
}

impl TokenUsage {
    pub(super) fn total(self) -> u64 {
        self.prompt_tokens + self.completion_tokens
    }
}

impl AddAssign for TokenUsage {
    fn add_assign(&mut self, other: Self) {
        self.prompt_tokens += other.prompt_tokens;
        self.completion_tokens += other.completion_tokens;
        self.prompt_tokens_details.cached_tokens += other.prompt_tokens_details.cached_tokens;
        self.completion_tokens_details.reasoning_tokens +=
            other.completion_tokens_details.reasoning_tokens;
    }
}

/// How a complete answer ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ending {
    /// The model said all that it wanted to say.
    Finished,
    /// The model reached its limit for one answer.
    CutAtLimit,
}

#[derive(Debug, thiserror::Error)]
pub(super) enum LlmError {
    #[error("HTTP {code}: {message}", code = .status.as_u16())]
    Refused {
        status: StatusCode,
        message: String,
        retry_after: Option<Duration>,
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

    /// Sends the chat and gives each new part of the answer to `on_text`.
    pub(super) async fn answer(
        &self,
        route: &Route,
        messages: &[Message],
        mut on_text: impl FnMut(&str),
    ) -> Result<(Ending, TokenUsage), LlmError> {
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
                messages,
                stream: true,
                stream_options: StreamOptions {
                    include_usage: true,
                },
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
        let mut ending = None;
        let mut usage = TokenUsage::default();
        while let Some(event) = events.next().await {
            let event = event.map_err(|error| broken(with_causes(&error)))?;
            let Some(data) = event.data else { continue };
            if data == DONE {
                ending = ending.or(Some(Ending::Finished));
                break;
            }
            let chunk: Chunk = serde_json::from_str(&data)
                .map_err(|error| LlmError::NotAnAnswer(error.to_string()))?;
            if let Some(problem) = chunk.error {
                return Err(LlmError::Reported(shorten(
                    &route.key.redact(&problem.text()),
                )));
            }
            if let Some(choice) = chunk.choices.into_iter().next() {
                if !choice.delta.content.is_empty() {
                    on_text(&choice.delta.content);
                }
                ending = match choice.finish_reason.as_deref() {
                    None => ending,
                    Some("length") => Some(Ending::CutAtLimit),
                    Some(_) => Some(Ending::Finished),
                };
            }
            usage = chunk.usage.unwrap_or(usage);
        }
        match ending {
            Some(ending) => Ok((ending, usage)),
            None => Err(broken("the server closed it".to_owned())),
        }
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
    let retry_after = response
        .headers()
        .get(header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok()?.trim().parse().ok())
        .map(|seconds| Duration::from_secs(seconds).min(LONGEST_RETRY_AFTER));
    let mut body = Vec::new();
    let mut parts = response.bytes_stream();
    // The status is the important part. A body that breaks off gives a shorter message.
    while let Some(Ok(part)) = parts.next().await {
        body.extend_from_slice(&part);
        if body.len() >= LONGEST_ERROR_BODY {
            break;
        }
    }
    let message = match serde_json::from_slice::<ErrorBody>(&body) {
        Ok(ErrorBody {
            error: Some(problem),
            ..
        }) => problem.text(),
        Ok(ErrorBody {
            message: Some(message),
            ..
        }) => message,
        _ => String::from_utf8_lossy(&body).trim().to_owned(),
    };
    let message = match shorten(&route.key.redact(&message)) {
        empty if empty.is_empty() => status.canonical_reason().unwrap_or("no reason").to_owned(),
        message => message,
    };
    LlmError::Refused {
        status,
        message,
        retry_after,
    }
}

fn shorten(text: &str) -> String {
    text.chars().take(LONGEST_ERROR_TEXT).collect()
}

#[derive(Deserialize)]
struct ErrorBody {
    error: Option<Problem>,
    message: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Problem {
    Details { message: String },
    Other(serde_json::Value),
}

impl Problem {
    fn text(self) -> String {
        match self {
            Self::Details { message } | Self::Other(serde_json::Value::String(message)) => message,
            Self::Other(other) => other.to_string(),
        }
    }
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default)]
    choices: Vec<Choice>,
    usage: Option<TokenUsage>,
    error: Option<Problem>,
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
