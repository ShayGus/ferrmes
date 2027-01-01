//! The answers of the API server: JSON, errors and streams of events.

use axum::{
    body::{Body, Bytes},
    http::{
        HeaderName, HeaderValue, StatusCode,
        header::{CACHE_CONTROL, CONTENT_TYPE, RETRY_AFTER},
    },
    response::Response,
};
use ferrmes_channels::{api_cut_off, api_json, ascii_json};
use ferrmes_redact::Options;
use ferrmes_types::{Json, JsonObject};
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::Api;

/// The answer to a request that starts no work.
/// The answer of a request that ends early.
#[derive(Debug)]
pub(super) struct Refused(pub(super) Box<Response>);

impl From<Response> for Refused {
    fn from(answer: Response) -> Self {
        Self(Box::new(answer))
    }
}

impl Refused {
    pub(super) fn into_response(self) -> Response {
        *self.0
    }
}

pub(super) const INVALID_REQUEST: &str = "invalid_request_error";
pub(super) const SERVER_ERROR: &str = "server_error";

/// How many parts of a stream wait for a slow caller.
const MOST_WAITING: usize = 16;

/// What an error says beside its text.
#[derive(Clone, Copy, Debug)]
pub(super) struct Kind<'k> {
    pub(super) group: &'k str,
    pub(super) param: Option<&'k str>,
    pub(super) code: Option<&'k str>,
}

impl Default for Kind<'_> {
    fn default() -> Self {
        Self {
            group: INVALID_REQUEST,
            param: None,
            code: None,
        }
    }
}

impl<'k> Kind<'k> {
    pub(super) fn code(code: &'k str) -> Self {
        Self {
            code: Some(code),
            ..Self::default()
        }
    }
}

/// `_error_response` for a text that has no key.
fn error(status: StatusCode, message: &str, kind: Kind<'_>) -> Response {
    api_json(status, &envelope(message, kind))
}

fn envelope(message: &str, kind: Kind<'_>) -> Value {
    json!({"error": {
        "message": message, "type": kind.group, "param": kind.param, "code": kind.code,
    }})
}

/// The gateway stops, and takes no more work (`_draining_response`).
pub(super) fn draining() -> Response {
    let message = "Gateway is draining existing work; retry shortly.";
    let kind = Kind::code("gateway_draining");
    with_retry(error(StatusCode::SERVICE_UNAVAILABLE, message, kind))
}

pub(super) fn with_retry(mut response: Response) -> Response {
    let headers = response.headers_mut();
    headers.insert(RETRY_AFTER, HeaderValue::from_static("1"));
    response
}

/// An error without the fields `param` and `code` (`_invalid_request`).
pub(super) fn invalid_request(message: &str) -> Refused {
    let body = json!({"error": {"message": message, "type": INVALID_REQUEST}});
    api_json(StatusCode::BAD_REQUEST, &body).into()
}

/// An answer with values of `state.db`. Some numbers and texts of them exist only in their JSON.
pub(super) fn saved_json(status: StatusCode, body: &JsonObject) -> Response {
    let mut response = Response::new(Body::from(Json::from(body).as_str().to_owned()));
    *response.status_mut() = status;
    let kind = HeaderValue::from_static("application/json; charset=utf-8");
    response.headers_mut().insert(CONTENT_TYPE, kind);
    response
}

/// Puts a header on an answer. A value that no header can have cuts the answer off.
pub(super) fn put_header(response: &mut Response, name: &'static str, value: &str) {
    match HeaderValue::from_bytes(value.as_bytes()) {
        Ok(value) => {
            let name = HeaderName::from_static(name);
            response.headers_mut().insert(name, value);
        }
        // Both refuse the same characters.
        Err(_) => *response = api_cut_off(),
    }
}

/// Puts a name on an answer that came in a header. As aiohttp does, it leaves out the bytes that were no text.
pub(super) fn put_name(response: &mut Response, name: &'static str, value: &str) {
    put_header(
        response,
        name,
        &value.replace(char::REPLACEMENT_CHARACTER, ""),
    );
}

impl Api {
    /// An error text for a caller, without keys (`_redact_api_error_text`).
    pub(super) fn redact(&self, text: &str) -> String {
        let options = Options {
            always: true,
            ..Options::default()
        };
        self.gateway.agent.redactor().redact(text, options)
    }

    /// The body of an error, without keys (`_openai_error`).
    pub(super) fn problem(&self, message: &str, kind: Kind<'_>) -> Value {
        envelope(&self.redact(message), kind)
    }

    /// `_error_response`
    pub(super) fn refuse(&self, status: StatusCode, message: &str, kind: Kind<'_>) -> Refused {
        api_json(status, &self.problem(message, kind)).into()
    }

    /// A request that is wrong. An empty `code` is none.
    pub(super) fn bad_request(&self, message: &str, code: &str) -> Refused {
        let kind = Kind {
            code: Some(code).filter(|code| !code.is_empty()),
            ..Kind::default()
        };
        self.refuse(StatusCode::BAD_REQUEST, message, kind)
    }
}

/// The first `count` characters of a text.
pub(super) fn first_characters(text: &str, count: usize) -> &str {
    text.char_indices()
        .nth(count)
        .map_or(text, |(end, _)| &text[..end])
}

/// The caller went away.
#[derive(Clone, Copy, Debug)]
pub(super) struct Gone;

/// The side of a stream that writes.
pub(super) struct Events {
    parts: mpsc::Sender<Bytes>,
}

/// One event of a stream (`_sse_frame`).
pub(super) fn frame(data: &Value, event: Option<&str>, id: Option<i64>) -> String {
    let id = id.map_or_else(String::new, |id| format!("id: {id}\n"));
    let event = event.map_or_else(String::new, |event| format!("event: {event}\n"));
    format!("{id}{event}data: {}\n\n", ascii_json(data))
}

impl Events {
    pub(super) async fn write(&self, text: String) -> Result<(), Gone> {
        self.parts.send(text.into()).await.map_err(|_| Gone)
    }

    pub(super) async fn data(&self, data: &Value) -> Result<(), Gone> {
        self.write(frame(data, None, None)).await
    }

    pub(super) async fn event(&self, event: &str, data: &Value) -> Result<(), Gone> {
        self.write(frame(data, Some(event), None)).await
    }

    /// Keeps the connection open while nothing else comes.
    pub(super) async fn keep_alive(&self) -> Result<(), Gone> {
        self.write(": keepalive\n\n".to_owned()).await
    }
}

/// A stream of events, and the answer that has it as its body.
pub(super) fn events() -> (Events, Response) {
    let (parts, waiting) = mpsc::channel(MOST_WAITING);
    let parts_of = futures_util::stream::unfold(waiting, |mut waiting| async move {
        let part = waiting.recv().await?;
        Some((Ok::<Bytes, std::convert::Infallible>(part), waiting))
    });
    let mut response = Response::new(Body::from_stream(parts_of));
    let headers = response.headers_mut();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/event-stream"));
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers.insert(
        HeaderName::from_static("x-accel-buffering"),
        HeaderValue::from_static("no"),
    );
    (Events { parts }, response)
}
