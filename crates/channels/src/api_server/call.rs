//! One request, as the part that answers it gets it.

use axum::{
    body::Body,
    http::{HeaderMap, StatusCode},
    response::Response,
};
use http_body_util::{BodyExt as _, LengthLimitError, Limited};
use serde_json::json;
use std::{path::PathBuf, sync::Arc, time::Duration};

use super::{ApiReservation, ApiRoute, State, http};

/// The largest body of a request.
pub(super) const BODY_LIMIT: usize = 10_000_000;

/// A request whose caller may use its route. The front door checks the key.
pub struct ApiCall {
    pub route: ApiRoute,
    /// The profile of a path `/p/<profile>/…`, if the path names one.
    pub prefix: Option<String>,
    /// The name of the profile that the request is for, and its folder.
    pub profile: String,
    pub home: PathBuf,
    /// The caller showed a grant of a room in place of the key. The front door did not check it.
    pub has_room_grant: bool,
    pub headers: HeaderMap,
    pub server: ApiFront,
    /// Who calls, for the log.
    pub caller: String,
    pub(super) query: String,
    pub(super) body: Body,
}

/// Why there is no body.
#[derive(Debug)]
pub enum BodyError {
    /// The ready answer for a body that is too large.
    TooLarge(Box<Response>),
    /// The connection ended, or the text has an unknown or wrong encoding.
    Unreadable,
}

impl ApiCall {
    /// The first value of a query field.
    #[must_use]
    pub fn query(&self, name: &str) -> Option<String> {
        form_urlencoded::parse(self.query.as_bytes())
            .find(|(field, _)| field == name)
            .map(|(_, value)| value.into_owned())
    }

    /// A header without the spaces around it. An absent one is empty.
    #[must_use]
    pub fn header(&self, name: &str) -> String {
        self.headers.get(name).map_or_else(String::new, |value| {
            String::from_utf8_lossy(value.as_bytes()).into_owned()
        })
    }

    /// The error of Python when it saves a text that begins with `before` and ends with this header, if the header has
    /// bytes that are no text. Python keeps each of them as one half of a surrogate pair (`surrogateescape`).
    #[must_use]
    pub fn unsaved_header(&self, name: &str, before: &str) -> Option<String> {
        let mut place = before.chars().count();
        let mut wrong = Vec::new();
        for chunk in self.headers.get(name)?.as_bytes().utf8_chunks() {
            place += chunk.valid().chars().count();
            for byte in chunk.invalid() {
                wrong.push((place, byte));
                place += 1;
            }
        }
        let (first, byte) = wrong.first()?;
        let in_a_row = (*first..)
            .zip(&wrong)
            .take_while(|(next, (place, _))| next == place);
        let what = match in_a_row.count() {
            1 => format!("character '\\udc{byte:02x}' in position {first}"),
            count => format!("characters in position {first}-{}", first + count - 1),
        };
        Some(format!(
            "'utf-8' codec can't encode {what}: surrogates not allowed"
        ))
    }

    /// Takes the body, as `request.text()` of aiohttp.
    ///
    /// # Errors
    ///
    /// If the body is too large or is no text.
    pub async fn text(&mut self) -> Result<String, BodyError> {
        let body = std::mem::take(&mut self.body);
        let bytes = match Limited::new(body, BODY_LIMIT).collect().await {
            Ok(bytes) => bytes.to_bytes(),
            Err(error) if error.is::<LengthLimitError>() => {
                return Err(BodyError::TooLarge(Box::new(too_large())));
            }
            Err(_) => return Err(BodyError::Unreadable),
        };
        let kind = self.header("content-type");
        let Some(charset) = kind.split(';').skip(1).find_map(charset) else {
            return String::from_utf8(bytes.into()).map_err(|_| BodyError::Unreadable);
        };
        decoded(&bytes, &charset).ok_or(BodyError::Unreadable)
    }
}

/// The text of `bytes` in an encoding, which has the name that Python gives it. Python reads the names without their
/// signs, and its Latin-1 is not that of the browsers.
fn decoded(bytes: &[u8], charset: &str) -> Option<String> {
    let name: String = charset
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    let name = name.to_ascii_lowercase();
    match &*name {
        "latin1" | "iso88591" | "l1" | "latin" | "cp819" | "88591" => {
            return Some(bytes.iter().copied().map(char::from).collect());
        }
        "ascii" | "usascii" if !bytes.is_ascii() => return None,
        _ => {}
    }
    let (encoding, bytes) = match (&*name, bytes) {
        ("utf16", [0xfe, 0xff, rest @ ..]) => (encoding_rs::UTF_16BE, rest),
        ("utf16", [0xff, 0xfe, rest @ ..]) => (encoding_rs::UTF_16LE, rest),
        ("utf8sig", [0xef, 0xbb, 0xbf, rest @ ..]) => (encoding_rs::UTF_8, rest),
        ("utf8sig" | "u8" | "utf", _) => (encoding_rs::UTF_8, bytes),
        _ => {
            let labels = [charset, &name];
            let found = labels.map(|label| encoding_rs::Encoding::for_label(label.as_bytes()));
            (found.into_iter().flatten().next()?, bytes)
        }
    };
    let text = encoding.decode_without_bom_handling_and_without_replacement(bytes)?;
    Some(text.into_owned())
}

fn charset(parameter: &str) -> Option<String> {
    let (name, value) = parameter.split_once('=')?;
    (name.trim().eq_ignore_ascii_case("charset"))
        .then(|| value.trim().trim_matches('"').to_owned())
        .filter(|value| !value.is_empty())
}

/// What the answer to a request needs of the server, also after the request.
#[derive(Clone)]
pub struct ApiFront(pub(super) Arc<State>);

impl ApiFront {
    /// Check the agent concurrency cap after authentication. Health requests
    /// never reserve a slot or consume this limit.
    #[must_use]
    pub fn concurrency_limited_response(&self, reservation: ApiReservation) -> Option<Response> {
        let cap = self.0.settings.max_concurrent_runs;
        if cap == 0 {
            return None;
        }
        let count = self.0.runtime.work().active_agent_work_count();
        let others = match reservation {
            ApiReservation::None => count,
            ApiReservation::Active => count.saturating_sub(1),
        };
        (others >= cap).then(|| http::limit_exceeded(cap))
    }

    /// Publish the usage of a completed agent request. Health checks and
    /// unsuccessful authentication do not increment these counters.
    pub fn record_run(&self, total_tokens: u64, latency: Duration) {
        self.0
            .metrics
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .record((self.0.now)(), total_tokens, latency);
        self.0.publish();
    }
}

pub(super) fn too_large() -> Response {
    http::response(
        StatusCode::PAYLOAD_TOO_LARGE,
        &json!({"error": {
            "message": "Request body too large.", "type": "invalid_request_error",
            "param": null, "code": "body_too_large",
        }}),
    )
}
