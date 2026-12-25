//! Sends a chat to a model server in the "chat completions" form and reads the answer as it comes.

use std::{error::Error, io, sync::Arc, time::Duration};

use chrono::{DateTime, NaiveDateTime, Utc};
use futures_util::StreamExt;
use reqwest::{Client, Response, StatusCode, Url, header};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::{Value, value::RawValue};
use sse_stream::SseByteStream;
use tokio::time::{Instant, timeout_at};

use super::{config::Route, network::Network, repetition::Watch, text, usage::TokenUsage};
use crate::with_causes;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest silence of a model server, as in Hermes.
const SILENCE: Duration = Duration::from_mins(3);
/// A model on this computer can need more time to read a long chat, as in Hermes.
const SILENCE_ON_THIS_COMPUTER: Duration = Duration::from_mins(15);
const LONGEST_ERROR_BODY: usize = 64 * 1024;
const LONGEST_ERROR_TEXT: usize = 300;
/// About 30 years. A server that asks for a longer pause has a mistake.
const LONGEST_RETRY_AFTER: Duration = Duration::from_secs(1_000_000_000);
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
    pub(super) form: AnswerForm,
}

/// How the answer comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum AnswerForm {
    /// In parts. At the end, the server says how many tokens the answer has, if it knows this option.
    Stream {
        with_usage: bool,
    },
    Whole,
}

impl Question {
    /// The body of the request.
    pub(super) fn to_json(&self, model: &str) -> serde_json::Result<Vec<u8>> {
        serde_json::to_vec(&Request {
            model,
            messages: &self.messages,
            stream: self.form != AnswerForm::Whole,
            stream_options: (self.form == AnswerForm::Stream { with_usage: true }).then_some(
                StreamOptions {
                    include_usage: true,
                },
            ),
            max_tokens: self.max_tokens,
        })
    }
}

#[derive(Serialize)]
struct Request<'a> {
    model: &'a str,
    messages: &'a [Message],
    #[serde(skip_serializing_if = "std::ops::Not::not")]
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

/// What a chunk of a stream has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part<'a> {
    Text(&'a str),
    /// The model still thinks.
    Thoughts,
    Other,
}

/// What came back for one question.
#[derive(Debug)]
pub(super) struct Answered {
    pub(super) text: String,
    pub(super) ending: Ending,
    /// The word of the server for the end, such as `stop`.
    pub(super) reason: String,
    /// Not each model server sends it.
    pub(super) usage: Option<TokenUsage>,
    pub(super) has_thoughts: bool,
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

/// A request that gave no answer. The text is the one that Hermes has for it (MIT, see test-kit/HERMES-LICENSE).
#[derive(Debug, thiserror::Error)]
pub(super) enum LlmError {
    #[error("{summary}")]
    Refused {
        status: StatusCode,
        summary: String,
        retry_after: Option<Duration>,
        /// The server does not know the option that asks for the number of tokens.
        rejects_usage: bool,
    },
    /// The server did not begin an answer.
    #[error("{reason}")]
    Unanswered {
        reason: &'static str,
        /// Whether there was a connection to the server.
        was_connected: bool,
        is_timeout: bool,
    },
    #[error("{}", .0.text())]
    Broken(Break),
    #[error(
        "Provider returned an empty stream with no finish_reason (possible upstream error or malformed SSE \
         response)."
    )]
    Empty,
    /// The server describes a problem in the stream.
    #[error("{0}")]
    Reported(String),
    /// The server sent this text, which is not JSON.
    #[error("{0}")]
    NotJson(String),
    /// A part of the stream has no text at all.
    #[error("Provider stream returned an empty SSE data frame (keepalive with no payload).")]
    EmptyFrame,
}

/// How a connection ended before the answer was complete.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Break {
    Closed,
    Reset,
    Silent,
}

impl Break {
    fn text(self) -> &'static str {
        match self {
            Self::Closed => {
                "peer closed connection without sending complete message body (incomplete chunked read)"
            }
            Self::Reset => "[Errno 104] Connection reset by peer",
            Self::Silent => "Request timed out waiting for the provider to respond",
        }
    }
}

/// The kind of a problem. The names are those of Hermes, and clients get them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reason {
    Auth,
    Billing,
    FormatError,
    ModelNotFound,
    Overloaded,
    RateLimit,
    ServerError,
    Timeout,
    Unknown,
}

impl Reason {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::Billing => "billing",
            Self::FormatError => "format_error",
            Self::ModelNotFound => "model_not_found",
            Self::Overloaded => "overloaded",
            Self::RateLimit => "rate_limit",
            Self::ServerError => "server_error",
            Self::Timeout => "timeout",
            Self::Unknown => "unknown",
        }
    }

    /// Whether the same request can work later.
    pub(super) fn can_retry(self) -> bool {
        self.is_temporary() || matches!(self, Self::RateLimit | Self::Unknown)
    }

    /// Whether the server should be back soon.
    pub(super) fn is_temporary(self) -> bool {
        matches!(self, Self::Overloaded | Self::ServerError | Self::Timeout)
    }
}

/// Words of a server that lost its own connection.
const LOST_CONNECTION: [&str; 10] = [
    "connection lost",
    "connection reset",
    "connection closed",
    "connection terminated",
    "network error",
    "network connection",
    "terminated",
    "peer closed",
    "broken pipe",
    "upstream connect error",
];

impl LlmError {
    pub(super) fn reason(&self) -> Reason {
        match self {
            Self::Refused {
                status, summary, ..
            } => match status.as_u16() {
                401 | 403 => Reason::Auth,
                402 => Reason::Billing,
                400 | 404 if names_missing_model(&summary.to_lowercase()) => Reason::ModelNotFound,
                404 => Reason::Unknown,
                408 => Reason::Timeout,
                429 => Reason::RateLimit,
                503 | 529 => Reason::Overloaded,
                400..500 => Reason::FormatError,
                500..600 => Reason::ServerError,
                _ => Reason::Unknown,
            },
            Self::Unanswered { .. } | Self::Broken(_) => Reason::Timeout,
            Self::Reported(_) if self.is_lost_connection() => Reason::Timeout,
            Self::Empty | Self::Reported(_) | Self::NotJson(_) | Self::EmptyFrame => {
                Reason::Unknown
            }
        }
    }

    /// Whether the server says that it lost its own connection.
    pub(super) fn is_lost_connection(&self) -> bool {
        let Self::Reported(text) = self else {
            return false;
        };
        let text = text.to_lowercase();
        LOST_CONNECTION.iter().any(|words| text.contains(words))
    }

    pub(super) fn status(&self) -> Option<StatusCode> {
        match self {
            Self::Refused { status, .. } => Some(*status),
            _ => None,
        }
    }

    pub(super) fn is_server_error(&self) -> bool {
        self.status().is_some_and(|status| status.is_server_error())
    }

    pub(super) fn is_timeout(&self) -> bool {
        matches!(
            self,
            Self::Broken(Break::Silent)
                | Self::Unanswered {
                    is_timeout: true,
                    ..
                }
        )
    }

    /// Whether the connection to the server is the problem, and not the server.
    pub(super) fn is_of_connection(&self) -> bool {
        matches!(self, Self::Unanswered { .. } | Self::Broken(_))
    }

    /// Whether there was no connection. Then this computer can be without a network.
    pub(super) fn has_no_connection(&self) -> bool {
        matches!(
            self,
            Self::Unanswered {
                was_connected: false,
                ..
            }
        )
    }

    /// The name that Hermes shows for a stream that ended too early. Such a stream is opened again at once.
    pub(super) fn name_of_drop(&self) -> Option<&'static str> {
        match self {
            Self::Broken(Break::Closed) => Some("RemoteProtocolError"),
            Self::Broken(Break::Reset) => Some("ReadError"),
            Self::Broken(Break::Silent) => Some("ReadTimeout"),
            Self::Empty => Some("EmptyStreamError"),
            Self::Reported(_) if self.is_lost_connection() => Some("APIError"),
            _ => None,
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

    /// Whether the server says that it has no streams.
    pub(super) fn rejects_streams(&self) -> bool {
        let text = self.to_string().to_lowercase();
        text.contains("stream") && text.contains("not supported")
    }

    /// `error` came before the start of an answer.
    fn unanswered(error: &reqwest::Error) -> Self {
        const NO_NETWORK: [&str; 6] = [
            "temporary failure in name resolution",
            "name or service not known",
            "nodename nor servname provided, or not known",
            "getaddrinfo failed",
            "no address associated with hostname",
            "network is unreachable",
        ];
        let causes = with_causes(error).to_lowercase();
        let (is_timeout, was_connected) = (error.is_timeout(), !error.is_connect());
        Self::Unanswered {
            reason: if NO_NETWORK.iter().any(|words| causes.contains(words)) {
                "Hermes can't reach the model provider. You may be offline. Check your internet connection and \
                 try again."
            } else if is_timeout && was_connected {
                Break::Silent.text()
            } else if is_timeout {
                "Connection to the provider timed out before it was established (check the base_url and network \
                 path)"
            } else {
                "Connection error."
            },
            was_connected: is_timeout && was_connected,
            is_timeout,
        }
    }

    /// `error` came during an answer.
    fn broken(error: &(dyn Error + 'static)) -> Self {
        let mut kind = Break::Closed;
        let mut cause = Some(error);
        while let Some(error) = cause {
            if error
                .downcast_ref::<reqwest::Error>()
                .is_some_and(reqwest::Error::is_timeout)
            {
                kind = Break::Silent;
            } else if error
                .downcast_ref::<io::Error>()
                .is_some_and(|error| error.kind() == io::ErrorKind::ConnectionReset)
            {
                kind = Break::Reset;
            }
            cause = error.source();
        }
        Self::Broken(kind)
    }
}

/// Whether a server says, in small letters, that it does not have the model.
fn names_missing_model(text: &str) -> bool {
    const WORDS: [&str; 11] = [
        "is not a valid model",
        "invalid model",
        "model not found",
        "model_not_found",
        "does not exist",
        "no such model",
        "unknown model",
        "unsupported model",
        "no endpoints found that support tool use",
        "openrouter catalog",
        "is no longer free",
    ];
    // Such as "model 'small' not found".
    let is_quoted = |text: &str| {
        let text = text.trim_start();
        let name = text.strip_prefix(['\'', '"', '`'])?;
        let (_, rest) = name.split_once(['\'', '"', '`'])?;
        let rest = rest.trim_start();
        let rest = rest.strip_prefix("was ").unwrap_or(rest).trim_start();
        rest.strip_prefix("not")
            .map(|rest| rest.trim_start().starts_with("found"))
    };
    WORDS.iter().any(|words| text.contains(words))
        || text
            .match_indices("model ")
            .any(|(place, model)| is_quoted(&text[place + model.len()..]) == Some(true))
}

/// The connections to model servers. All chats share them.
pub(super) struct LlmClient {
    through_proxy: Client,
    on_this_computer: Client,
    network: Network,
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
            network: Network::new(),
        })
    }

    /// Sends a question that wants a stream, and gives the content of each chunk to `on_part`.
    pub(super) async fn answer(
        &self,
        route: &Route,
        question: Vec<u8>,
        mut on_part: impl FnMut(Part<'_>),
    ) -> Result<Answered, LlmError> {
        let response = self.send(route, question).await?;
        let mut events = SseByteStream::new(response.bytes_stream());
        let mut text = String::new();
        let mut refusal = String::new();
        let mut reason = String::new();
        let mut usage = None;
        let mut watches = Watches::new();
        let silence = longest_silence(&route.url);
        let mut heard = Instant::now();
        // A server can send signs of life without a part of the answer. They do not count.
        while let Some(event) = timeout_at(heard + silence, events.next())
            .await
            .map_err(|_| LlmError::Broken(Break::Silent))?
        {
            let event = event.map_err(|error| {
                tracing::debug!(target: "agent.stream_diag", "Stream broke off: {}", with_causes(&error));
                LlmError::broken(&error)
            })?;
            let Some(data) = event.data else { continue };
            heard = Instant::now();
            if data == DONE {
                break;
            }
            if data.trim().is_empty() {
                return Err(LlmError::EmptyFrame);
            }
            let chunk: Chunk = serde_json::from_str(&data)
                .map_err(|_| LlmError::NotJson(shorten(&route.key.redact(&data))))?;
            if let Some(problem) = chunk.error {
                return Err(reported(route, &problem));
            }
            let choice = chunk.choices.into_iter().next();
            let new = choice.map(|choice| (choice.delta.read_part(), choice.finish_reason));
            if let Some(what) = new
                .as_ref()
                .and_then(|(said, _)| watches.find_repeats(said))
            {
                // The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
                tracing::warn!(
                    target: "agent.chat_completion_helpers",
                    parent: None,
                    "Stream cut: the {what} turned into a runaway repetition loop (model={}, provider={}).",
                    route.model,
                    route.provider
                );
                return Ok(Answered {
                    text,
                    ending: Ending::RepeatedItself,
                    reason,
                    usage,
                    has_thoughts: watches.saw_thoughts(),
                });
            }
            on_part(match &new {
                Some((said, _)) if !said.text.is_empty() => Part::Text(&said.text),
                Some((said, _)) if said.has_thoughts() => Part::Thoughts,
                _ => Part::Other,
            });
            if let Some((said, new_reason)) = new {
                text += &said.text;
                refusal += &said.refusal;
                if let Some(new) = new_reason.filter(|reason| !reason.is_empty()) {
                    reason = new;
                }
            } else if reason.is_empty()
                && [true.into(), 1.into(), "true".into()].contains(&chunk.last_one)
            {
                "stop".clone_into(&mut reason);
            }
            usage = chunk.usage.or(usage);
        }
        let has_thoughts = watches.saw_thoughts();
        let is_broken = reason.is_empty();
        if is_broken && text.is_empty() && refusal.is_empty() && !has_thoughts {
            return Err(LlmError::Empty);
        }
        // The number of tokens comes after the last part of the answer.
        let ending = if is_broken && usage.is_none() && (!text.is_empty() || has_thoughts) {
            Ending::BrokenOff
        } else {
            Ending::from_reason(&reason)
        };
        Ok(Answered {
            text,
            ending,
            reason,
            usage,
            has_thoughts,
        }
        .or_refused(refusal))
    }

    /// Sends a question that wants the whole answer at once. `on_text` gets its text, but as in Hermes not a text
    /// that comes in blocks.
    pub(super) async fn whole_answer(
        &self,
        route: &Route,
        question: Vec<u8>,
        on_text: impl FnOnce(&str),
    ) -> Result<Answered, LlmError> {
        let response = self.send(route, question).await?;
        let body = response
            .bytes()
            .await
            .map_err(|error| LlmError::broken(&error))?;
        let not_json = || {
            let body = String::from_utf8_lossy(&body);
            LlmError::NotJson(shorten(&route.key.redact(&body)))
        };
        let answer: WholeAnswer = serde_json::from_slice(&body).map_err(|_| not_json())?;
        let choice = answer.choices.into_iter().next().ok_or_else(not_json)?;
        let reason = choice.finish_reason.unwrap_or_default();
        let content = choice.message.content.as_deref();
        let is_plain = content.is_some_and(|content| content.get().starts_with('"'));
        let said = choice.message.read("\n");
        let answered = Answered {
            ending: Ending::from_reason(&reason),
            reason,
            usage: answer.usage,
            has_thoughts: said.has_thoughts(),
            text: said.text,
        }
        .or_refused(said.refusal);
        if is_plain && answered.ending != Ending::Refused {
            on_text(&answered.text);
        }
        Ok(answered)
    }

    pub(super) fn network(&self) -> &Network {
        &self.network
    }

    /// The host and the port of the first connection on the way to the server.
    pub(super) fn first_address(&self, route: &Route) -> String {
        let uses_proxy = !is_this_computer(&route.url);
        let address = self.network.first_address(&route.url, uses_proxy);
        address.unwrap_or_else(|| route.url.to_string())
    }

    async fn send(&self, route: &Route, question: Vec<u8>) -> Result<Response, LlmError> {
        let client = if is_this_computer(&route.url) {
            &self.on_this_computer
        } else {
            &self.through_proxy
        };
        let response = client
            .post(route.url.clone())
            .bearer_auth(route.key.secret())
            .header(header::CONTENT_TYPE, "application/json")
            .body(question)
            .send()
            .await
            .map_err(|error| {
                let error = error.without_url();
                tracing::debug!(target: "agent.stream_diag", "No answer: {}", with_causes(&error));
                LlmError::unanswered(&error)
            })?;
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(refusal(route, response).await)
        }
    }
}

impl Answered {
    /// `refusal` is the reason of a model that did not want to answer. It counts only without another text.
    fn or_refused(mut self, refusal: String) -> Self {
        if self.text.trim().is_empty() && !refusal.trim().is_empty() {
            self.text = refusal;
            if self.ending == Ending::Finished {
                self.ending = Ending::Refused;
            }
        }
        self
    }
}

fn longest_silence(url: &Url) -> Duration {
    if is_this_computer(url) {
        SILENCE_ON_THIS_COMPUTER
    } else {
        SILENCE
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

async fn refusal(route: &Route, response: Response) -> LlmError {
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
    let code = status.as_u16();
    let summary = if let Some(title) = title_of_page(&route.key.redact(&body)) {
        format!("HTTP {code} — {title}")
    } else {
        let message = match (&json["error"]["message"], &json["message"]) {
            (Value::String(message), _) | (_, Value::String(message)) if !message.is_empty() => {
                message.clone()
            }
            _ if body.trim().is_empty() => format!("Error code: {code}"),
            _ => body.trim().to_owned(),
        };
        format!("HTTP {code}: {}", shorten(&route.key.redact(&message)))
    };
    LlmError::Refused {
        status,
        summary,
        retry_after: retry_after_header
            .or_else(|| retry_after_in(&json["error"]))
            .or_else(|| retry_after_in(&json)),
        rejects_usage: matches!(code, 400 | 422) && rejects_usage(&body),
    }
}

/// The title of an error page, such as those of a proxy in front of the server.
fn title_of_page(body: &str) -> Option<String> {
    if !body.contains("<!DOCTYPE") && !body.contains("<html") {
        return None;
    }
    // Small letters of ASCII keep the places in the text.
    let small = body.to_ascii_lowercase();
    let title = small.find("<title").and_then(|start| {
        let start = start + small[start..].find('>')? + 1;
        let end = start + small[start..].find('<')?;
        small[end..]
            .starts_with("</title>")
            .then(|| body[start..end].trim())
    });
    let title = title.unwrap_or("HTML error page (title not found)");
    Some(shorten(title))
}

/// A problem that the server describes in the stream. It can have the status of an error.
fn reported(route: &Route, problem: &Value) -> LlmError {
    let summary = shorten(&route.key.redact(&text_of(problem)));
    let code = problem["code"]
        .as_u64()
        .or_else(|| problem["code"].as_str()?.parse().ok());
    let status = code
        .and_then(|code| StatusCode::from_u16(u16::try_from(code).ok()?).ok())
        .filter(|status| status.is_client_error() || status.is_server_error());
    match status {
        Some(status) => LlmError::Refused {
            status,
            summary,
            retry_after: retry_after_in(problem),
            rejects_usage: false,
        },
        None => LlmError::Reported(summary),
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
    /// A text, or a list of blocks.
    content: Option<Box<RawValue>>,
    /// Google marks the thoughts of its models here. They come in `content`.
    extra_content: Value,
    /// The thoughts of the model. Servers have three names for them.
    reasoning_content: Value,
    reasoning: Value,
    reasoning_details: Value,
    /// The reason of a model that does not want to answer.
    #[serde(deserialize_with = "readable_or_null")]
    refusal: String,
}

/// The body of an answer that is not a stream.
#[derive(Deserialize)]
struct WholeAnswer {
    choices: Vec<WholeChoice>,
    usage: Option<TokenUsage>,
}

#[derive(Deserialize)]
struct WholeChoice {
    message: Delta,
    finish_reason: Option<String>,
}

/// What a model says in one part of an answer, or in the whole one.
struct Said {
    text: String,
    thoughts: String,
    detailed_thoughts: String,
    refusal: String,
}

impl Said {
    fn has_thoughts(&self) -> bool {
        !(self.thoughts.is_empty() && self.detailed_thoughts.is_empty())
    }
}

impl Delta {
    /// Reads a part of a stream.
    fn read_part(self) -> Said {
        let extra = &self.extra_content;
        let google = Some(&extra["google"]).filter(|google| google.is_object());
        let is_thought = google.unwrap_or(extra)["thought"] == true;
        let mut said = self.read("");
        if is_thought {
            said.thoughts += &std::mem::take(&mut said.text);
        }
        said
    }

    /// Reads all of it. A text can come in blocks, with `between` between them.
    fn read(self, between: &str) -> Said {
        let content = self.content.as_deref();
        Said {
            text: content.map_or_else(String::new, |content| text::flatten(content, between)),
            thoughts: self.thoughts().to_owned(),
            detailed_thoughts: self.detailed_thoughts().collect(),
            refusal: self.refusal,
        }
    }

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

    fn saw_thoughts(&self) -> bool {
        !(self.thoughts.is_empty() && self.detailed_thoughts.is_empty())
    }

    /// The name of the text that repeats itself now.
    fn find_repeats(&mut self, said: &Said) -> Option<&'static str> {
        if self.thoughts.add(&said.thoughts) || self.detailed_thoughts.add(&said.detailed_thoughts)
        {
            return Some("reasoning");
        }
        self.content.add(&said.text).then_some("content")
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

    /// `_stale_elapsed` in Hermes: only a part of the answer ends the silence, not a comment in the stream.
    #[tokio::test(start_paused = true)]
    async fn a_server_that_sends_only_signs_of_life_is_silent() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let route = Route {
            url: Url::parse(&format!("http://{address}/v1")).unwrap(),
            ..Route::example()
        };
        tokio::spawn(async move {
            let (mut client, _) = listener.accept().await.unwrap();
            client.read_u8().await.unwrap();
            let head =
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n";
            client.write_all(head.as_bytes()).await.unwrap();
            while client.write_all(b": wait\n\n").await.is_ok() {
                tokio::time::sleep(Duration::from_secs(10)).await;
            }
        });
        let began = Instant::now();
        let client = LlmClient::new().unwrap();
        let answered = client.answer(&route, b"{}".to_vec(), |_| {}).await;
        assert!(matches!(answered, Err(LlmError::Broken(Break::Silent))));
        let silence = began.elapsed().as_secs();
        assert!((900..=915).contains(&silence), "{silence}");
    }

    /// The cases are from `tests/agent/test_retry_utils.py` in Hermes.
    #[test]
    fn a_pause_is_a_number_of_seconds_or_a_date() {
        let seconds = |value: &str| retry_after(value).map(|pause| pause.as_secs_f64());
        assert_eq!(seconds("120"), Some(120.0));
        assert_eq!(seconds(" 4.5 "), Some(4.5));
        assert_eq!(seconds("86400"), Some(86400.0));
        assert_eq!(seconds("1e300"), Some(1e9));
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
                Some(86_400_000),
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
                (Some("86400"), 86400),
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
            // The first day of a month in about a year.
            let days = error.retry_after().unwrap().as_secs() / 86_400;
            assert!((335..=370).contains(&days), "{date}: {days}");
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
            // The first day of a month in about a year.
            let days = error.retry_after().unwrap().as_secs() / 86_400;
            assert!((335..=370).contains(&days), "{body}: {days}");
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
