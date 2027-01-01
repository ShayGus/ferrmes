//! Sends a chat to a model server in the "chat completions" form and reads the answer as it comes.

use std::{borrow::Cow, collections::BTreeMap, error::Error, io, mem, sync::Arc, time::Duration};

use ferrmes_prompt::python_repr;
use ferrmes_tools::IncomingToolCall;
use futures_util::StreamExt;
use jiff::Timestamp;
use reqwest::{
    Client, Response, StatusCode, Url,
    header::{self, HeaderMap, HeaderName, HeaderValue},
    redirect::Policy,
};
use serde::{
    Deserialize, Deserializer, Serialize, Serializer,
    ser::{SerializeMap, SerializeSeq},
};
use serde_json::{Map, Value, json, value::RawValue};
use sse_stream::SseByteStream;
use tokio::time::{Instant, timeout, timeout_at};

use super::{
    auxiliary::Memory,
    config::Route,
    dialect::{self, Dialect, Thinking},
    limits::{self, Limit, Words},
    network::Network,
    rate_limits::RateLimits,
    reasoning::{self, Carriers, Items, Parts, Received, Shape, Thoughts},
    repetition::Watch,
    text::{self, read_json},
    tool_calls::{self, CallPart, Calls},
    usage::TokenUsage,
};
use crate::with_causes;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
/// The longest silence of a model server, as in Hermes.
const SILENCE: Duration = Duration::from_mins(3);
/// A model on this computer can need more time to read a long chat, as in Hermes.
const SILENCE_ON_THIS_COMPUTER: Duration = Duration::from_mins(15);
/// In a longer error, Hermes does not look at what stands beside the error.
const LONGEST_BODY_OF_A_LIMIT: usize = 64 * 1024;
const LONGEST_ERROR_TEXT: usize = 300;
/// The library of Hermes says this about an error in a stream that has no text.
const UNKNOWN_PROBLEM: &str = "An error occurred during streaming";
/// Some servers refuse a question without the name of the program.
const AGENT: &str = concat!("ferrmes/", env!("CARGO_PKG_VERSION"));
/// How many addresses the library of Hermes goes to for one question, and how often to the same one.
const MOST_ADDRESSES: usize = 10;
const MOST_TIMES_AT_AN_ADDRESS: usize = 4;
/// Marks the end of the answer in the stream.
const DONE: &str = "[DONE]";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum Role {
    User,
    Assistant,
    /// What a tool gave back.
    Tool,
    /// Rules that a program of the API server put among the messages of its chat.
    System,
    /// The newer name of [`System`](Self::System).
    Developer,
    /// The older name of [`Tool`](Self::Tool).
    Function,
    /// A role that no model server knows, so no request has the message.
    Unknown,
}

impl Role {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
            Self::Tool => "tool",
            Self::System => "system",
            Self::Developer => "developer",
            Self::Function => "function",
            Self::Unknown => "unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Message {
    pub(super) role: Role,
    pub(super) content: Arc<str>,
    /// The message has no content. This is not the same as an empty one for a model server.
    pub(super) is_null: bool,
    /// See [`LoggedRow::is_of_wrong_call`](ferrmes_tools::LoggedRow::is_of_wrong_call).
    pub(super) text_is_last: bool,
    /// The calls of an answer, or the call that a result belongs to.
    pub(super) of_tools: Map<String, Value>,
    /// The message is a summary of older messages.
    pub(super) is_summary: bool,
    /// The text in the file, before a saved request to the model replaces it.
    pub(super) stored: Arc<str>,
    /// What the model thought before this answer. `None` for a message that is not from the model.
    pub(super) thoughts: Option<Arc<Thoughts>>,
    pub(super) kind: AnswerKind,
}

/// What happens to an answer when the next message is an answer too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum AnswerKind {
    /// Both become one answer.
    #[default]
    Usual,
    /// The model goes on from it, so it stays as it is, also with a call that has no result.
    Interim,
    /// The model wrote it before a check of its work. The next answer takes its place.
    Candidate,
}

impl AnswerKind {
    /// Hermes: `_is_codex_interim` and `_merge_consecutive_assistants` in `session_rules/turns.py`.
    pub(super) fn of(finish_reason: Option<&str>, items: Items) -> Self {
        match finish_reason {
            _ if items != Items::None => Self::Interim,
            Some("incomplete") => Self::Interim,
            Some("verification_required" | "verify_hook_continue") => Self::Candidate,
            _ => Self::Usual,
        }
    }
}

impl Serialize for Message {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.write(serializer, Shape::default())
    }
}

/// A message with its thoughts, as one server gets it.
pub(super) struct ForServer<'a>(pub(super) &'a Message, pub(super) Carriers);

impl Serialize for ForServer<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let Self(message, carriers) = self;
        message.write(serializer, carriers.shape(message))
    }
}

impl Message {
    pub(super) fn new(role: Role, content: &str) -> Self {
        Self {
            role,
            content: content.into(),
            is_null: false,
            text_is_last: false,
            of_tools: Map::new(),
            is_summary: false,
            stored: content.into(),
            thoughts: None,
            kind: AnswerKind::Usual,
        }
    }

    fn write<S: Serializer>(&self, serializer: S, thoughts: Shape<'_>) -> Result<S::Ok, S::Error> {
        let mut fields = serializer.serialize_map(None)?;
        fields.serialize_entry("role", &self.role)?;
        let content = (!self.is_null).then_some(&*self.content);
        if !self.text_is_last {
            fields.serialize_entry("content", &content)?;
        }
        thoughts.write(&mut fields)?;
        for (name, value) in &self.of_tools {
            fields.serialize_entry(name, value)?;
        }
        if self.text_is_last {
            fields.serialize_entry("content", &content)?;
        }
        thoughts.write_end(&mut fields)?;
        fields.end()
    }

    /// A question. A request that stands alone keeps `api`. Joining it with the question before it uses `stored`.
    pub(super) fn asked(stored: &str, api: Option<&str>) -> Self {
        let shown = api.unwrap_or(stored);
        Self::new(Role::User, shown).with_stored(stored)
    }

    pub(super) fn with_stored(mut self, stored: &str) -> Self {
        self.stored = stored.into();
        self
    }

    pub(super) fn replace_text(&mut self, text: String) {
        self.content = text.into();
    }

    pub(super) fn append(&mut self, more: &str) {
        if !more.is_empty() {
            self.content = [&*self.content, more].concat().into();
        }
    }
}

/// What the model server gets for one answer.
pub(super) struct Question {
    /// The rules for the model. They stand before the messages.
    pub(super) system: Option<Arc<str>>,
    pub(super) messages: Vec<Message>,
    /// What the model can call.
    pub(super) tools: Arc<[Value]>,
    /// The longest answer. Without it, the model server uses its own limit.
    pub(super) max_tokens: Option<u32>,
    pub(super) thinking: Thinking,
    /// The fields for the thoughts of older answers.
    pub(super) carriers: Carriers,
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
    pub(super) fn to_json(&self, route: &Route) -> serde_json::Result<Vec<u8>> {
        let dialect = Dialect::new(&route.model, &route.url);
        let request = Request {
            messages: Messages {
                role: dialect.system_role(),
                system: self.system.as_deref(),
                chat: &self.messages,
                dialect,
                carriers: self.carriers,
            },
            model: &route.model,
            tools: &self.tools,
            reasoning_effort: dialect.effort(&self.thinking),
            think: dialect.turns_thoughts_off(&self.thinking).then_some(false),
            stream: self.form != AnswerForm::Whole,
            stream_options: (self.form == AnswerForm::Stream { with_usage: true }).then_some(
                StreamOptions {
                    include_usage: true,
                },
            ),
            max_tokens: self.max_tokens,
        };
        let fields = route.extras.fields();
        if fields.is_empty() {
            return serde_json::to_vec(&request);
        }
        let mut request = serde_json::to_value(&request)?;
        if let Value::Object(request) = &mut request {
            request.extend(fields);
        }
        serde_json::to_vec(&request)
    }
}

#[derive(Serialize)]
struct Request<'a> {
    messages: Messages<'a>,
    model: &'a str,
    #[serde(skip_serializing_if = "<[Value]>::is_empty")]
    tools: &'a [Value],
    #[serde(skip_serializing_if = "Option::is_none")]
    reasoning_effort: Option<&'a str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    think: Option<bool>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    stream: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    stream_options: Option<StreamOptions>,
    #[serde(skip_serializing_if = "Option::is_none")]
    max_tokens: Option<u32>,
}

struct Messages<'a> {
    role: &'static str,
    system: Option<&'a str>,
    chat: &'a [Message],
    dialect: Dialect,
    carriers: Carriers,
}

impl Serialize for Messages<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(Serialize)]
        struct Rules<'a> {
            role: &'static str,
            content: &'a str,
        }

        let mut list = serializer.serialize_seq(None)?;
        if let Some(content) = self.system {
            let role = self.role;
            list.serialize_element(&Rules { role, content })?;
        }
        for message in self.chat {
            let mut message = message.clone();
            tool_calls::write_for(&mut message, self.dialect);
            list.serialize_element(&ForServer(&message, self.carriers))?;
        }
        list.end()
    }
}

#[derive(Serialize)]
struct StreamOptions {
    include_usage: bool,
}

/// What a chunk of a stream has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Part<'a> {
    /// The server took the question.
    Began(&'a Head),
    Text(&'a str),
    /// The model still thinks. Hermes shows the details of the thoughts when a chunk has both forms.
    Thoughts(&'a str),
    /// The model begins to write a call of the tool with this name.
    Call(&'a str),
    Other,
}

/// What the headers of an answer say.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Head {
    /// The model behind the one of the question, if a proxy names it.
    pub(super) model: Option<String>,
    /// As in Hermes, only an answer that comes as a stream has them.
    pub(super) limits: Option<RateLimits>,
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
    pub(super) thoughts: Received,
    pub(super) calls: Vec<IncomingToolCall>,
    /// The tools of the calls that did not arrive as a whole. Then there are no `calls`.
    pub(super) lost_calls: Vec<String>,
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
    fn from_reason(reason: &str) -> Self {
        match reason {
            "length" => Self::CutAtLimit,
            "content_filter" => Self::Refused,
            _ => Self::Finished,
        }
    }
}

/// The usual word for the end of an answer. Some servers use other words or capital letters.
///
/// Hermes: `normalize_finish_reason` in `agent/message_sanitization.py`.
fn usual_reason(reason: &str) -> String {
    let reason = reason.to_lowercase();
    match &*reason {
        "max_tokens" => "length",
        "end" => "stop",
        "function_call" => "tool_calls",
        _ => return reason,
    }
    .to_owned()
}

/// A request that gave no answer. The text is the one that Hermes has for it (MIT, see test-kit/HERMES-LICENSE).
#[derive(Debug, thiserror::Error)]
pub(super) enum LlmError {
    #[error("{summary}")]
    Refused {
        status: StatusCode,
        reason: Reason,
        summary: String,
        limit: Limit,
        /// The largest request that the server takes, if it says so.
        largest_request: Option<usize>,
        /// The server does not know the option that asks for the number of tokens.
        rejects_usage: bool,
        /// The server does not take what the request says about thoughts.
        refuses_thinking: bool,
        /// All that the server says.
        text: Box<str>,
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

/// Why a question that does not belong to a chat got no answer.
#[derive(Debug, thiserror::Error)]
pub(super) enum Aside {
    /// `text` is all that the server says.
    #[error("{}", said(*status, text))]
    Refused { status: StatusCode, text: String },
    #[error("{0}")]
    NoAnswer(LlmError),
    #[error("the answer is not JSON")]
    NotJson,
}

impl Aside {
    /// Whether the same request can work a moment later.
    pub(super) fn can_pass(&self) -> bool {
        match self {
            Self::Refused { status, text } => match status.as_u16() {
                408 | 503 | 529 => true,
                500..600 => !blames_the_request(text),
                _ => false,
            },
            Self::NoAnswer(_) => true,
            Self::NotJson => false,
        }
    }

    /// The kind of the error in the library that Hermes uses.
    pub(super) fn kind(&self) -> &'static str {
        match self {
            Self::Refused { status, .. } => match status.as_u16() {
                400 => "BadRequestError",
                401 => "AuthenticationError",
                403 => "PermissionDeniedError",
                404 => "NotFoundError",
                409 => "ConflictError",
                422 => "UnprocessableEntityError",
                429 => "RateLimitError",
                500.. => "InternalServerError",
                _ => "APIStatusError",
            },
            Self::NoAnswer(error) if error.is_timeout() => "APITimeoutError",
            Self::NoAnswer(_) => "APIConnectionError",
            Self::NotJson => "APIResponseValidationError",
        }
    }

    /// Returns the Hermes-verbatim log message (`ferrmes-3fk`).
    pub(super) fn log_message(&self) -> String {
        match self {
            Self::NoAnswer(error) => error.log_message(),
            other => other.to_string(),
        }
    }
}

/// The library of Hermes shows an answer in JSON as Python does, and another text alone.
fn said(status: StatusCode, text: &str) -> String {
    let code = format!("Error code: {}", status.as_u16());
    match serde_json::from_str::<Value>(text) {
        Ok(value) => format!("{code} - {}", python_repr(&value)),
        Err(_) if text::strip(text).is_empty() => code,
        Err(_) => text::strip(text).to_owned(),
    }
}

/// Some servers say with the status of their own problem that the request is wrong.
///
/// Hermes: `_REQUEST_VALIDATION_PATTERNS` in `agent/error_classifier.py`.
fn blames_the_request(text: &str) -> bool {
    const WORDS: [&str; 6] = [
        "unknown parameter",
        "unsupported parameter",
        "unrecognized request argument",
        "invalid_request_error",
        "unknown_parameter",
        "unsupported_parameter",
    ];
    let text = text.to_lowercase();
    WORDS.iter().any(|words| text.contains(words))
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
    /// The chat has too many tokens.
    ContextOverflow,
    FormatError,
    ModelNotFound,
    Overloaded,
    /// The request has too many bytes.
    PayloadTooLarge,
    RateLimit,
    ServerError,
    Timeout,
    Unknown,
}

impl Reason {
    /// The kind of a refusal. `text` is all that the server says.
    pub(super) fn new(status: StatusCode, summary: &str, text: &str) -> Self {
        match status.as_u16() {
            401 | 403 => Self::Auth,
            402 => Self::Billing,
            400 | 404 if names_missing_model(&summary.to_lowercase()) => Self::ModelNotFound,
            404 => Self::Unknown,
            408 => Self::Timeout,
            413 => limits::reason_for_size(text),
            429 => Self::RateLimit,
            503 | 529 => Self::Overloaded,
            400..500 => Self::FormatError,
            500..600 => Self::ServerError,
            _ => Self::Unknown,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Auth => "auth",
            Self::Billing => "billing",
            Self::ContextOverflow => "context_overflow",
            Self::FormatError => "format_error",
            Self::ModelNotFound => "model_not_found",
            Self::Overloaded => "overloaded",
            Self::PayloadTooLarge => "payload_too_large",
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

    /// Whether the chat or the question is too large for the server.
    pub(super) fn is_size(self) -> bool {
        matches!(self, Self::ContextOverflow | Self::PayloadTooLarge)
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
            Self::Refused { reason, .. } => *reason,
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

    /// When the server takes requests again.
    pub(super) fn limit(&self) -> Limit {
        match self {
            Self::Refused { limit, .. } => *limit,
            _ => Limit::default(),
        }
    }

    pub(super) fn largest_request(&self) -> Option<usize> {
        match self {
            Self::Refused {
                largest_request, ..
            } => *largest_request,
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

    /// The problem of the server with what the request says about thoughts.
    pub(super) fn refused_thinking(&self) -> Option<&str> {
        match self {
            Self::Refused {
                refuses_thinking: true,
                text,
                ..
            } => Some(text),
            _ => None,
        }
    }

    /// The problem of the server with the request, if it can be a field that the server does not know.
    pub(super) fn problem_with_request(&self) -> Option<&str> {
        match self {
            Self::Refused { status, text, .. } if status.is_client_error() => Some(text),
            Self::Reported(text) => Some(text),
            _ => None,
        }
    }

    /// Whether the server says that it has no streams.
    pub(super) fn rejects_streams(&self) -> bool {
        let text = self.to_string().to_lowercase();
        text.contains("stream") && text.contains("not supported")
    }

    pub(super) const NO_NETWORK_USER: &'static str = "ferrmes can't reach the model provider. You may be offline. Check your internet connection and \
        try again.";
    const NO_NETWORK_LOG: &'static str = "Hermes can't reach the model provider. You may be offline. Check your internet connection and \
        try again.";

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
                Self::NO_NETWORK_USER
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

    /// Returns the Hermes-verbatim log message (`ferrmes-3fk`), while `Display` renders the
    /// ferrmes-branded user-facing message.
    pub(super) fn log_message(&self) -> String {
        if let Self::Unanswered { reason, .. } = self
            && *reason == Self::NO_NETWORK_USER
        {
            return Self::NO_NETWORK_LOG.to_owned();
        }
        self.to_string()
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

/// What came of a stream up to now.
#[derive(Default)]
struct Arrived {
    text: String,
    refusal: String,
    reason: String,
    usage: Option<TokenUsage>,
    thoughts: Received,
    /// The details of the thoughts as a person sees them.
    shown_details: Parts,
    calls: Calls,
}

impl Arrived {
    fn add_thoughts(&mut self, said: &mut Said) {
        self.thoughts.is_seen |= said.has_thoughts();
        if let Cow::Owned(text) = self.thoughts.add_text(&said.thoughts) {
            said.thoughts = text;
        }
        for detail in mem::take(&mut said.details) {
            self.thoughts.add_detail(detail);
        }
        if said.signature.is_some() {
            self.thoughts.signature = said.signature.take();
        }
    }

    /// The answer when no more chunks come.
    fn end(self) -> Result<Answered, LlmError> {
        let Self {
            text,
            refusal,
            reason,
            usage,
            mut thoughts,
            shown_details: _,
            calls,
        } = self;
        thoughts.end(&text);
        let has_thoughts = thoughts.content.is_some();
        let is_broken = reason.is_empty();
        if is_broken && text.is_empty() && refusal.is_empty() && !has_thoughts && calls.is_empty() {
            return Err(LlmError::Empty);
        }
        let names = calls.names();
        let mut calls = calls.finish(!is_broken);
        let mut lost_calls = Vec::new();
        // The number of tokens comes after the last part of the answer.
        let ending = if calls.is_cut && is_broken {
            // The log line is from Hermes (MIT, see test-kit/HERMES-LICENSE).
            tracing::warn!(
                target: "agent.chat_completion_helpers",
                parent: None,
                "Clean EOF, no finish_reason: server ended the stream (no transport exception) while a tool call's \
                 arguments were still incomplete (tools={names:?}). The server or a proxy closed the stream cleanly; \
                 not an output-length truncation."
            );
            calls.calls.clear();
            lost_calls = names;
            Ending::BrokenOff
        } else if calls.is_cut {
            Ending::CutAtLimit
        } else if is_broken
            && usage.is_none()
            && calls.calls.is_empty()
            && (!text.is_empty() || has_thoughts)
        {
            Ending::BrokenOff
        } else {
            Ending::from_reason(&reason)
        };
        if ending == Ending::BrokenOff {
            // As in Hermes, only the text of the thoughts stays.
            thoughts.details.clear();
        }
        Ok(Answered {
            text,
            ending,
            reason,
            usage,
            thoughts,
            calls: calls.calls,
            lost_calls,
        }
        .or_refused(refusal))
    }
}

/// Why a server gave no names of models.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Unlisted {
    Late,
    Failed,
}

impl Unlisted {
    #[expect(
        clippy::needless_pass_by_value,
        reason = "`map_err` gives the error away"
    )]
    fn of(error: reqwest::Error) -> Self {
        if error.is_timeout() {
            Self::Late
        } else {
            Self::Failed
        }
    }
}

/// The connections to model servers. All chats share them.
pub(super) struct LlmClient {
    through_proxy: Client,
    on_this_computer: Client,
    /// The same two for the lists of models, without the way to another address.
    lists_through_proxy: Client,
    lists_on_this_computer: Client,
    network: Network,
    /// For the questions beside the turns.
    memory: Memory,
}

impl LlmClient {
    pub(super) fn new() -> Result<Self, reqwest::Error> {
        let client = || Client::builder().connect_timeout(CONNECT_TIMEOUT);
        let list = || client().redirect(Policy::none());
        Ok(Self {
            through_proxy: client().read_timeout(SILENCE).build()?,
            on_this_computer: client()
                .read_timeout(SILENCE_ON_THIS_COMPUTER)
                .no_proxy()
                .build()?,
            lists_through_proxy: list().build()?,
            lists_on_this_computer: list().no_proxy().build()?,
            network: Network::new(),
            memory: Memory::default(),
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
        let now = Timestamp::now().as_duration().as_secs_f64();
        on_part(Part::Began(&Head {
            model: served_model(response.headers()),
            limits: RateLimits::read(response.headers(), &route.provider, now),
        }));
        let mut events = SseByteStream::new(response.bytes_stream());
        let mut arrived = Arrived::default();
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
                return Err(reported(route, &read_json(problem.get())));
            }
            let choice = chunk.choices.into_iter().next();
            let mut new = choice.map(|choice| (choice.delta.read_part(), choice.finish_reason));
            if let Some((said, _)) = &mut new {
                arrived.add_thoughts(said);
            }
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
                    text: arrived.text,
                    ending: Ending::RepeatedItself,
                    reason: arrived.reason,
                    usage: arrived.usage,
                    thoughts: Received::default(),
                    calls: Vec::new(),
                    lost_calls: Vec::new(),
                });
            }
            match &new {
                Some((said, _)) if said.has_thoughts() || !said.text.is_empty() => {
                    if said.has_thoughts() {
                        let details = arrived.shown_details.part(&said.detailed_thoughts);
                        let has_details = !details.is_empty();
                        on_part(Part::Thoughts(if has_details {
                            &details
                        } else {
                            &said.thoughts
                        }));
                    }
                    if !said.text.is_empty() {
                        on_part(Part::Text(&said.text));
                    }
                }
                _ => on_part(Part::Other),
            }
            if let Some((said, new_reason)) = new {
                arrived.text += &said.text;
                arrived.refusal += &said.refusal;
                for part in said.calls {
                    if let Some(name) = arrived.calls.add(part) {
                        on_part(Part::Call(name));
                    }
                }
                if let Some(new) = new_reason.filter(|reason| !reason.is_empty()) {
                    arrived.reason = usual_reason(&new);
                }
            } else if arrived.reason.is_empty()
                && [true.into(), 1.into(), "true".into()].contains(&chunk.last_one)
            {
                "stop".clone_into(&mut arrived.reason);
            }
            arrived.usage = chunk.usage.or(arrived.usage);
        }
        arrived.end()
    }

    /// Sends a question that wants the whole answer at once. `on_part` gets its text, but as in Hermes not a text
    /// that comes in blocks.
    pub(super) async fn whole_answer(
        &self,
        route: &Route,
        question: Vec<u8>,
        mut on_part: impl FnMut(Part<'_>),
    ) -> Result<Answered, LlmError> {
        let response = self.send(route, question).await?;
        on_part(Part::Began(&Head {
            model: served_model(response.headers()),
            limits: None,
        }));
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
        let reason = usual_reason(&choice.finish_reason.unwrap_or_default());
        let content = choice.message.content.as_deref();
        let is_plain = content.is_some_and(|content| content.get().starts_with('"'));
        let (said, thoughts) = choice.message.read_whole();
        let answered = Answered {
            ending: Ending::from_reason(&reason),
            reason,
            usage: answer.usage,
            thoughts,
            text: said.text,
            calls: tool_calls::of_whole_answer(said.calls),
            lost_calls: Vec::new(),
        }
        .or_refused(said.refusal);
        if is_plain && answered.ending != Ending::Refused {
            on_part(Part::Text(&answered.text));
        }
        Ok(answered)
    }

    /// Sends a question that does not belong to a chat, and waits at most `limit` for its whole answer.
    pub(super) async fn ask_aside(
        &self,
        route: &Route,
        question: Vec<u8>,
        limit: Duration,
    ) -> Result<Value, Aside> {
        let answer = async {
            let response = self.post(route, question).await.map_err(Aside::NoAnswer)?;
            let status = response.status();
            let body = response.bytes().await;
            let body = body.map_err(|error| Aside::NoAnswer(LlmError::broken(&error)))?;
            if status.is_success() {
                serde_json::from_slice(&body).map_err(|_| Aside::NotJson)
            } else {
                let text = route.key.redact(&String::from_utf8_lossy(&body));
                Err(Aside::Refused { status, text })
            }
        };
        let late = || Aside::NoAnswer(LlmError::Broken(Break::Silent));
        timeout(limit, answer).await.unwrap_or_else(|_| Err(late()))
    }

    /// Asks a server for the names of its models. A later header replaces an earlier one with the same name.
    pub(super) async fn list(
        &self,
        url: &str,
        headers: &[(String, String)],
        limit: Duration,
    ) -> Result<Value, Unlisted> {
        let url = Url::parse(url).map_err(|_| Unlisted::Failed)?;
        let mut all = HeaderMap::new();
        all.insert(header::USER_AGENT, HeaderValue::from_static(AGENT));
        for (name, value) in headers {
            let name = HeaderName::try_from(name).map_err(|_| Unlisted::Failed)?;
            let mut value = HeaderValue::try_from(value).map_err(|_| Unlisted::Failed)?;
            value.set_sensitive(true);
            all.insert(name, value);
        }
        let answer = async {
            let answer = self.follow(url, all).await?;
            answer.bytes().await.map_err(Unlisted::of)
        };
        let answer = timeout(limit, answer).await;
        let answer = answer.map_err(|_| Unlisted::Late)??;
        serde_json::from_slice(&answer).map_err(|_| Unlisted::Failed)
    }

    /// Goes to the address that a server names instead of an answer, as `urllib` does for Hermes. Each header of the
    /// settings can be a secret, so another server gets none of them (`SafeCredentialRedirectHandler`).
    async fn follow(&self, mut url: Url, mut headers: HeaderMap) -> Result<Response, Unlisted> {
        let origin = url.origin();
        let mut seen: BTreeMap<String, usize> = BTreeMap::new();
        loop {
            let client = if is_this_computer(&url) {
                &self.lists_on_this_computer
            } else {
                &self.lists_through_proxy
            };
            let question = client.get(url.clone()).headers(headers.clone());
            let answer = question.send().await.map_err(Unlisted::of)?;
            let Some(next) = next_address(&url, &answer) else {
                let is_whole = answer.status().is_success();
                return is_whole.then_some(answer).ok_or(Unlisted::Failed);
            };
            let is_endless = seen.len() >= MOST_ADDRESSES;
            let times = seen.entry(next.to_string()).or_default();
            if is_endless || *times >= MOST_TIMES_AT_AN_ADDRESS {
                return Err(Unlisted::Failed);
            }
            *times += 1;
            if next.origin() != origin {
                let open = [header::ACCEPT, header::USER_AGENT].into_iter();
                let open = open.filter_map(|name| Some((name.clone(), headers.remove(name)?)));
                headers = open.collect();
            }
            url = next;
        }
    }

    fn client(&self, url: &Url) -> &Client {
        if is_this_computer(url) {
            &self.on_this_computer
        } else {
            &self.through_proxy
        }
    }

    pub(super) fn memory(&self) -> &Memory {
        &self.memory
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
        let response = self.post(route, question).await?;
        if response.status().is_success() {
            Ok(response)
        } else {
            Err(refusal(route, response).await)
        }
    }

    async fn post(&self, route: &Route, question: Vec<u8>) -> Result<Response, LlmError> {
        // The headers of the settings come last, because they replace the usual ones, also the key.
        let response = self
            .client(&route.url)
            .post(route.url.clone())
            .bearer_auth(route.key.secret())
            .header(header::CONTENT_TYPE, "application/json")
            .headers(route.extras.headers.clone())
            .body(question)
            .send();
        response.await.map_err(|error| {
            let error = error.without_url();
            tracing::debug!(target: "agent.stream_diag", "No answer: {}", with_causes(&error));
            LlmError::unanswered(&error)
        })
    }
}

impl Answered {
    /// `refusal` is the reason of a model that did not want to answer. It counts only without another text.
    fn or_refused(mut self, refusal: String) -> Self {
        if self.text.trim().is_empty() && !refusal.trim().is_empty() && self.calls.is_empty() {
            self.text = refusal;
            if self.ending == Ending::Finished {
                self.ending = Ending::Refused;
            }
        }
        self
    }
}

/// The model that a proxy really asked: `agent/served_model.py`.
fn served_model(headers: &header::HeaderMap) -> Option<String> {
    let mut values = ["x-litellm-model-id", "x-litellm-model-api-base"]
        .into_iter()
        .filter_map(|name| headers.get(name))
        .filter(|value| !value.is_empty());
    // An HTTP header holds bytes, and `httpx` reads them as UTF-8 or else as Latin-1.
    let bytes = values.next()?.as_bytes();
    let text = str::from_utf8(bytes).map_or_else(
        |_| bytes.iter().copied().map(char::from).collect(),
        str::to_owned,
    );
    Some(text.trim().to_owned())
}

pub(super) fn longest_silence(url: &Url) -> Duration {
    if is_this_computer(url) {
        SILENCE_ON_THIS_COMPUTER
    } else {
        SILENCE
    }
}

/// The other address that an answer names.
fn next_address(url: &Url, answer: &Response) -> Option<Url> {
    if ![301, 302, 303, 307, 308].contains(&answer.status().as_u16()) {
        return None;
    }
    let next = answer.headers().get(header::LOCATION)?.to_str().ok()?;
    let next = url.join(next).ok()?;
    ["http", "https"].contains(&next.scheme()).then_some(next)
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
    let head = response.headers().clone();
    let mut body = Vec::new();
    let mut parts = response.bytes_stream();
    // The status is the important part. A body that breaks off gives a shorter message.
    while let Some(Ok(part)) = parts.next().await {
        body.extend_from_slice(&part);
    }
    let is_long = body.len() > LONGEST_BODY_OF_A_LIMIT;
    let body = String::from_utf8_lossy(&body);
    // The person sees a body that is not JSON as it is.
    let mut json = read_json(&body);
    let code = status.as_u16();
    let summary = if let Some(title) = title_of_page(&route.key.redact(&body)) {
        format!("HTTP {code} — {title}")
    } else {
        let error = &json["error"];
        let places = [limits::details(error), error, &json];
        let message = places.iter().find_map(|place| message_of(place));
        let message = message.unwrap_or_else(|| match body.trim() {
            "" => format!("Error code: {code}"),
            body => body.to_owned(),
        });
        format!("HTTP {code}: {}", shorten(&route.key.redact(&message)))
    };
    let words = Words::of_body(&json, &body);
    if is_long && let Some(error) = json.get("error") {
        json = json!({"error": error});
    }
    LlmError::Refused {
        status,
        reason: Reason::new(status, &summary, &words.all),
        summary,
        limit: Limit::read(status, &head, &json, &words),
        largest_request: limits::largest_request(&words.error),
        rejects_usage: matches!(code, 400 | 422) && rejects_usage(&words.all),
        refuses_thinking: matches!(code, 400 | 422) && dialect::refuses_thinking(&words.all),
        text: words.all.into(),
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
    // As in Hermes, only a number is a status, and only an error in this error has other names for it.
    let inner = limits::details(problem);
    let names = ["status_code", "status", "http_status", "code"];
    let numbers = names.iter().map(|name| &problem["error"][*name]);
    let mut numbers = numbers.chain([&problem["code"]]);
    let status = numbers.find_map(|number| {
        let status = StatusCode::from_u16(u16::try_from(number.as_u64()?).ok()?).ok()?;
        (status.is_client_error() || status.is_server_error()).then_some(status)
    });
    let outer = message_of(problem).unwrap_or_else(|| UNKNOWN_PROBLEM.to_owned());
    let message = message_of(inner).unwrap_or_else(|| outer.clone());
    let summary = shorten(&route.key.redact(&message));
    let Some(status) = status else {
        return LlmError::Reported(summary);
    };
    let words = Words::new(outer, problem);
    LlmError::Refused {
        status,
        reason: Reason::new(status, &summary, &words.all),
        summary,
        limit: Limit::read(
            status,
            &HeaderMap::new(),
            &json!({"error": problem}),
            &words,
        ),
        largest_request: limits::largest_request(&words.error),
        rejects_usage: false,
        refuses_thinking: false,
        text: words.all.into(),
    }
}

fn message_of(error: &Value) -> Option<String> {
    let message = error["message"]
        .as_str()
        .filter(|message| !message.is_empty());
    message.map(str::to_owned)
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

fn shorten(text: &str) -> String {
    text.chars().take(LONGEST_ERROR_TEXT).collect()
}

#[derive(Deserialize)]
struct Chunk {
    #[serde(default, deserialize_with = "null_as_default")]
    choices: Vec<Choice>,
    usage: Option<TokenUsage>,
    error: Option<Box<RawValue>>,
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
    reasoning_content: Option<Box<RawValue>>,
    reasoning: Option<Box<RawValue>>,
    reasoning_details: Option<Box<RawValue>>,
    /// The reason of a model that does not want to answer.
    #[serde(deserialize_with = "readable_or_null")]
    refusal: String,
    #[serde(deserialize_with = "null_as_default")]
    tool_calls: Vec<CallPart>,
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
#[derive(Default)]
struct Said {
    text: String,
    thoughts: String,
    details: Vec<Value>,
    /// The texts in `details`.
    detailed_thoughts: String,
    signature: Option<String>,
    refusal: String,
    calls: Vec<CallPart>,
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
        let names = [&self.reasoning_content, &self.reasoning].into_iter();
        let thoughts = names
            .flatten()
            .map(|text| text::flatten(text, ""))
            .find(|text| !text.is_empty());
        let signature = reasoning::signature_in(extra).map(str::to_owned);
        let details = self.details();
        let mut said = Said {
            thoughts: thoughts.unwrap_or_default(),
            detailed_thoughts: details.iter().filter_map(reasoning::text_in).collect(),
            details,
            signature,
            ..self.read("")
        };
        if is_thought {
            said.thoughts += &mem::take(&mut said.text);
        }
        said
    }

    /// Reads an answer that came at once.
    fn read_whole(self) -> (Said, Received) {
        let flat =
            |text: &Option<Box<RawValue>>| text.as_deref().map(|text| text::flatten(text, ""));
        let content = self.content.as_deref();
        let thoughts = Received {
            text: flat(&self.reasoning).filter(|text| !text.is_empty()),
            content: flat(&self.reasoning_content),
            details: self.details(),
            signature: reasoning::signature_in(&self.extra_content).map(str::to_owned),
            blocks: content.and_then(|content| reasoning::blocks_in(&read_json(content.get()))),
            is_seen: false,
        };
        (self.read("\n"), thoughts)
    }

    fn details(&self) -> Vec<Value> {
        let details = self.reasoning_details.as_deref();
        match details.map(|details| read_json(details.get())) {
            Some(Value::Array(details)) => details.into_iter().filter(Value::is_object).collect(),
            _ => Vec::new(),
        }
    }

    /// Reads what is not a thought. A text can come in blocks, with `between` between them.
    fn read(self, between: &str) -> Said {
        let content = self.content.as_deref();
        Said {
            text: content.map_or_else(String::new, |content| text::flatten(content, between)),
            refusal: self.refusal,
            calls: self.tool_calls,
            ..Said::default()
        }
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

    /// `SafeCredentialRedirectHandler` in Hermes: any header of the settings can be a secret, so another server gets none
    /// of them. `fetch_api_models` of Hermes v1.0.8 did this with two such servers.
    #[tokio::test]
    async fn a_list_on_another_server_gets_no_header_of_the_settings() {
        use axum::{
            Json, Router,
            http::{HeaderMap, StatusCode, Uri},
            response::IntoResponse,
        };

        let listen = || tokio::net::TcpListener::bind("127.0.0.1:0");
        let listeners = [listen().await.unwrap(), listen().await.unwrap()];
        let [one, two] = [0, 1].map(|at: usize| {
            let address = listeners[at].local_addr().unwrap();
            format!("http://{address}")
        });
        let (asked, mut questions) = tokio::sync::mpsc::unbounded_channel();
        for (listener, name) in listeners.into_iter().zip(["one", "two"]) {
            let (asked, one, two) = (asked.clone(), one.clone(), two.clone());
            let answer = async move |address: Uri, headers: HeaderMap| {
                let path = address.path();
                let given = ["authorization", "x-api-key", "user-agent"];
                let given = given.into_iter().filter(|name| headers.contains_key(*name));
                let given: Vec<_> = given.collect();
                asked
                    .send(format!("{name}{path} {}", given.join(" ")))
                    .unwrap();
                let (status, next) = match path {
                    "/own" => (StatusCode::TEMPORARY_REDIRECT, "/last".to_owned()),
                    "/away" => (StatusCode::FOUND, format!("{two}/last")),
                    "/back" => (StatusCode::MOVED_PERMANENTLY, format!("{two}/then")),
                    "/then" => (StatusCode::PERMANENT_REDIRECT, format!("{one}/last")),
                    "/round" => (StatusCode::FOUND, "/round".to_owned()),
                    "/nowhere" => (StatusCode::FOUND, "file:///etc/hosts".to_owned()),
                    _ => return Json(name).into_response(),
                };
                (status, [("location", next)]).into_response()
            };
            let app = Router::new().fallback(answer);
            tokio::spawn(async { axum::serve(listener, app).await });
        }
        let client = LlmClient::new().unwrap();
        let secrets = [("Authorization", "Bearer key"), ("X-Api-Key", "other-key")];
        let secrets = secrets.map(|(name, value)| (name.to_owned(), value.to_owned()));
        let all = "authorization x-api-key user-agent";
        let round = format!("one/round {all}");
        for (path, answer, wanted) in [
            (
                "own",
                Ok(json!("one")),
                vec![format!("one/own {all}"), format!("one/last {all}")],
            ),
            (
                "away",
                Ok(json!("two")),
                vec![format!("one/away {all}"), "two/last user-agent".to_owned()],
            ),
            (
                "back",
                Ok(json!("one")),
                vec![
                    format!("one/back {all}"),
                    "two/then user-agent".to_owned(),
                    "one/last user-agent".to_owned(),
                ],
            ),
            ("round", Err(Unlisted::Failed), vec![round; 5]),
            (
                "nowhere",
                Err(Unlisted::Failed),
                vec![format!("one/nowhere {all}")],
            ),
        ] {
            let url = format!("{one}/{path}");
            let found = client.list(&url, &secrets, Duration::from_secs(30)).await;
            let mut asked = Vec::new();
            while let Ok(question) = questions.try_recv() {
                asked.push(question);
            }
            assert_eq!((found, asked), (answer, wanted), "{path}");
        }
    }

    /// `DEFAULT_ERROR_BODY_MAX_BYTES` in Hermes: what stands beside the error counts only in a body up to 64 KiB.
    #[tokio::test]
    async fn a_large_body_has_the_end_of_a_limit_only_in_its_error() {
        const END: i64 = 4_102_444_800;
        let more = |size| "x".repeat(size);
        let beside =
            |size| json!({"error": {"message": "No", "more": more(size)}, "resets_at": END});
        let inside =
            |size| json!({"error": {"message": "No", "more": more(size), "resets_at": END}});
        for (body, end) in [
            (beside(1), Some(END)),
            (beside(LONGEST_BODY_OF_A_LIMIT), None),
            (inside(LONGEST_BODY_OF_A_LIMIT), Some(END)),
        ] {
            let response = axum::http::Response::builder().status(429);
            let response = response.body(body.to_string()).unwrap();
            let problem = refusal(&Route::example(), response.into()).await;
            assert_eq!(problem.limit().end.map(|end| end.timestamp()), end);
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
    /// The task: the chat keeps the thoughts of an answer that comes at once, as in Hermes (`test-kit/thoughts_oracle.py`).
    #[test]
    fn the_thoughts_of_a_whole_answer_stay_as_in_hermes() {
        let saved = include_str!("../../tests/gateway/hermes/thoughts.json");
        let saved: Value = serde_json::from_str(saved).unwrap();
        let redactor = ferrmes_redact::Redactor::new(true);
        for case in saved["answers"].as_array().unwrap() {
            let message: Delta = serde_json::from_str(&case["message"].to_string()).unwrap();
            let (said, thoughts) = message.read_whole();
            let mut thoughts = thoughts.into_thoughts(&said.text, false);
            thoughts.hide_keys(|text| redactor.redact(text, ferrmes_redact::Options::default()));
            let mut found = Map::new();
            let texts = [
                ("reasoning", thoughts.text),
                ("reasoning_content", thoughts.content),
            ];
            found.extend(
                texts
                    .into_iter()
                    .filter_map(|(name, text)| Some((name.to_owned(), text?.into()))),
            );
            if !thoughts.details.is_empty() {
                found.insert("reasoning_details".to_owned(), thoughts.details.into());
            }
            assert_eq!(
                Value::Object(found),
                case["expected"],
                "{}",
                case["message"]
            );
        }
    }

    #[test]
    fn offline_error_shows_ferrmes_and_logs_hermes() {
        let error = LlmError::Unanswered {
            reason: LlmError::NO_NETWORK_USER,
            was_connected: false,
            is_timeout: false,
        };
        assert_eq!(
            error.to_string(),
            "ferrmes can't reach the model provider. You may be offline. Check your internet connection and try again."
        );
        assert_eq!(
            error.log_message(),
            "Hermes can't reach the model provider. You may be offline. Check your internet connection and try again."
        );
    }
}
