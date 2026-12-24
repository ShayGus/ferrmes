//! One request to another gateway, and what its refusal means. Python opens the connection, because it has the proxies,
//! the certificates and the rule that no permit follows a redirect to another place.

use rustix::io::Errno;
use serde_json::{Value, json};

use crate::gateway::rules::values::NEW;
use crate::gateway::{
    access::{
        ask::{Done, except, is_a},
        dictionary::Dictionary,
    },
    automation::rooms::links::catalog::Catalog,
    python::{NoValue, first_letters, json_dumps_compact, parse},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Bytes, Record},
    },
    turn::tools::{attributes, or_nothing},
};

pub(in crate::gateway::automation::rooms) const ERROR: &str =
    "tui_gateway.hosted_room_peer_http:PeerRunsHTTPError";
/// The path that starts a turn.
pub(super) const START: &str = "/v1/runs";
const READ: &str = "tui_gateway.hosted_room_peer_http:_read_bounded_response";
const TOO_LARGE: &str = "tui_gateway.hosted_room_peer_http:_PeerResponseTooLarge";
const TOO_LATE: &str = "tui_gateway.hosted_room_peer_http:_PeerResponseDeadlineExceeded";
const HTTP_ERROR: &str = "urllib.error:HTTPError";
const NO_WAY: &str = "urllib.error:URLError";
/// A page of old events can be large.
const MOST_BYTES: usize = 16 * 1024 * 1024;
const MOST_BYTES_OF_ERROR: usize = 16 * 1024;
const LETTERS_OF_ERROR: usize = 500;

const WRONG_PERMIT: &str = "invalid_room_grant";
const NEW_PERMIT: &str = "room_reauthorization_required";
const OTHER_POLICY: &str = "room_execution_policy_changed";
const OTHER_CATALOG: &str = "room_capability_catalog_changed";
const POLICY_TEXT: &str = "peer room execution policy needs reauthorization";
const CATALOG_TEXT: &str = "peer room capabilities need reauthorization";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._request",
        |call,
         path: String,
         method: String,
         body: Option<Value>,
         headers: Option<Dictionary>,
         room_grant: Option<String>| async {
            let request = Request {
                path,
                method,
                body,
                headers,
                permit: room_grant.filter(|permit| !permit.is_empty()),
            };
            request.send(&Live::argument(call, "self")).await
        }
    ),
    plain!(
        "tui_gateway.hosted_room_peer_http:digest_reauthorization_error",
        &[],
        |_call,
         catalog: Record<Catalog>,
         capability_digest: Option<String>,
         execution_policy_digest: Option<String>| {
            let policy = execution_policy_digest.as_deref();
            changed(&catalog.fields, capability_digest.as_deref(), policy)
        }
    ),
];

/// Why another gateway did not take a request. The fields decide if the turn can start again.
#[derive(Clone, Default)]
pub(super) struct Refusal {
    /// The same request can work later.
    pub(super) is_retryable: bool,
    /// Perhaps the other gateway did the work.
    pub(super) is_ambiguous: bool,
    /// The other gateway did not start the turn.
    pub(super) never_started: bool,
    pub(super) status: Option<u16>,
    pub(super) code: Option<String>,
}

impl Refusal {
    pub(super) fn error(&self, text: impl Into<String>) -> HermesError {
        let codes = [WRONG_PERMIT, NEW_PERMIT, OTHER_POLICY, OTHER_CATALOG];
        let code = self.code.as_deref();
        let needs_permit = matches!(self.status, Some(401 | 403))
            && code.is_some_and(|code| codes.contains(&code));
        HermesError::new(ERROR, text.into())
            .with("retryable", self.is_retryable)
            .with("ambiguous", self.is_ambiguous)
            .with("not_admitted", self.never_started)
            .with("status_code", self.status)
            .with("error_code", code)
            .with("needs_reauthorization", needs_permit)
    }
}

/// An error of this side, before or after a request.
pub(super) fn refused(text: &str) -> HermesError {
    Refusal::default().error(text)
}

/// The error for a way that went away with its room. The turn did not go out.
pub(in crate::gateway::automation::rooms) fn dropped() -> HermesError {
    let refusal = Refusal {
        never_started: true,
        ..Refusal::default()
    };
    refusal.error("peer room route was dropped")
}

/// The error for a gateway that is not the same as at the time of the permit.
pub(in crate::gateway::automation::rooms) fn changed(
    now: &Catalog,
    catalog: Option<&str>,
    policy: Option<&str>,
) -> Option<HermesError> {
    let pairs = [
        (policy, now.policy_digest(), OTHER_POLICY, POLICY_TEXT),
        (catalog, &now.catalog_digest, OTHER_CATALOG, CATALOG_TEXT),
    ];
    let mut wrong = pairs
        .into_iter()
        .filter(|(expected, now, ..)| expected.is_some_and(|expected| expected != *now));
    wrong.next().map(|(_, _, code, text)| {
        let refusal = Refusal {
            never_started: true,
            status: Some(403),
            code: Some(code.to_owned()),
            ..Refusal::default()
        };
        refusal.error(text)
    })
}

struct Request {
    path: String,
    method: String,
    body: Option<Value>,
    headers: Option<Dictionary>,
    permit: Option<String>,
}

impl Request {
    async fn send(&self, client: &Live<'_>) -> Done<Dictionary> {
        let names = ["base_url", "api_key", "timeout_seconds", "total_deadline"];
        let [address, key, seconds, is_limited] = attributes(client, names).await?;
        let now = "tui_gateway.hosted_room_peer_http:time.monotonic";
        let now: f64 = client.function(now, ()).await?;
        let deadline = now + seconds.as_f64().unwrap_or_default();
        let request = self.for_python(&address, &key)?;
        let open = if is_limited == true {
            "tui_gateway.hosted_room_peer_deadline:open_peer_url"
        } else {
            "hermes_cli.urllib_security:open_credentialed_url"
        };
        let is_ambiguous = self.is_post();
        let refusal = Refusal {
            is_ambiguous,
            ..Refusal::default()
        };
        let answer = async {
            let open = client.other(open);
            let scope = open.open("", [request], json!({"timeout": seconds}));
            let scope = scope.await?;
            let text = async {
                let response = json!(scope.object()?);
                let answer = Answer {
                    response,
                    most: MOST_BYTES,
                    deadline,
                    kind: "",
                };
                answer.text(client, &refusal).await
            };
            let text = text.await;
            scope.leave(text).await
        };
        let error = match except(answer.await)? {
            Ok(text) => return self.content(client, &text).await,
            Err(error) => error,
        };
        if error.is(ERROR) {
            return Err(error);
        }
        if is_a(client, &error, &[HTTP_ERROR]).await? {
            return Err(self
                .refusal(client, &error, deadline)
                .await?
                .because(&error));
        }
        let no_way = [NO_WAY, "builtins:TimeoutError", "builtins:OSError"];
        if !is_a(client, &error, &no_way).await? {
            return Err(error);
        }
        let never_started = is_ambiguous && never_arrived(client, &error).await?;
        let refusal = Refusal {
            is_retryable: true,
            is_ambiguous: is_ambiguous && !never_started,
            never_started,
            ..Refusal::default()
        };
        let text = "peer RoomLink endpoint is unreachable";
        Err(refusal.error(text).because(&error))
    }

    fn is_post(&self) -> bool {
        self.method == "POST"
    }

    /// The request for the function that opens it.
    fn for_python(&self, address: &Value, key: &Value) -> Done<Value> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
        let access = match &self.permit {
            Some(permit) => format!("HermesRoom {permit}"),
            None => format!("Bearer {}", text(key)),
        };
        let mut headers = Dictionary::default();
        headers.put("Authorization", access);
        headers.put("Content-Type", "application/json");
        headers.put("User-Agent", "Hermes-RoomLink/1.0");
        headers.update(self.headers.clone().unwrap_or_default());
        let body = self.body.as_ref().map(json_dumps_compact).transpose();
        let body = body.map_err(|error| HermesError::new("builtins:TypeError", error.to_string()));
        let named = json!({
            "method": self.method,
            "data": body?.map(|body| Bytes(body.into_bytes())),
            "headers": headers,
        });
        let address = format!("{}{}", text(address), self.path);
        Ok(json!({(NEW.as_str()): "urllib.request:Request", "args": [address], "named": named}))
    }

    /// The dictionary in the answer.
    async fn content(&self, near: &Live<'_>, text: &str) -> Done<Dictionary> {
        let refusal = Refusal {
            is_retryable: self.is_post(),
            is_ambiguous: self.is_post(),
            ..Refusal::default()
        };
        let content = match parse(text) {
            Ok(content) => content,
            Err(why) => {
                let read = "json:loads";
                let error = match why {
                    NoValue::OnlyPython => match except(near.function(read, [text]).await)? {
                        Ok(content) => return Ok(content),
                        Err(error) => error,
                    },
                    NoValue::Broken => HermesError::new("builtins:ValueError", "no JSON"),
                };
                return Err(refusal.error("peer returned non-JSON data").because(&error));
            }
        };
        let content = Dictionary::of(&content);
        content.ok_or_else(|| refusal.error("peer returned a non-object response"))
    }

    /// What an answer with an error status means.
    ///
    /// A status of 4xx refuses the turn before it starts. Only 409 with the code of a known key says that a turn runs
    /// under this key already, and a 409 without a code can mean that too.
    /// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._raise_http_error` of Hermes.
    async fn refusal(
        &self,
        near: &Live<'_>,
        error: &HermesError,
        deadline: f64,
    ) -> Done<HermesError> {
        let status = error.field("code").as_u64();
        let status = status.and_then(|status| u16::try_from(status).ok());
        let number = status.unwrap_or_default();
        let is_start = self.is_post() && self.path == START;
        let refusal = |has_turn: bool| Refusal {
            is_retryable: false,
            is_ambiguous: self.is_post() && (number >= 500 || has_turn),
            never_started: is_start && (400..500).contains(&number) && !has_turn,
            status,
            code: None,
        };
        let answer = Answer {
            response: json!(error),
            most: MOST_BYTES_OF_ERROR,
            deadline,
            kind: " error",
        };
        // Before the code is there, nobody knows about a 409.
        let refusal_of_answer = refusal(is_start && number == 409);
        let text = match except(answer.text(near, &refusal_of_answer).await)? {
            Ok(text) => text,
            Err(error) if error.is(ERROR) => return Ok(error),
            Err(_) => String::new(),
        };
        let code = code_of(first_letters(&text, LETTERS_OF_ERROR));
        let code = code.as_deref();
        let has_turn =
            is_start && number == 409 && matches!(code, None | Some("idempotency_key_conflict"));
        let shown = code.unwrap_or("no-code");
        tracing::debug!("Peer RoomLink request returned HTTP {number} ({shown})");
        let text = match (number, code) {
            (401 | 403, Some(WRONG_PERMIT | NEW_PERMIT)) => {
                "peer room authorization needs renewal".to_owned()
            }
            (403, Some(OTHER_POLICY)) => POLICY_TEXT.to_owned(),
            (403, Some(OTHER_CATALOG)) => CATALOG_TEXT.to_owned(),
            _ => format!(
                "peer rejected {} {} with HTTP {number}",
                self.method, self.path
            ),
        };
        let refusal = Refusal {
            is_retryable: matches!(number, 408 | 425 | 429) || number >= 500,
            code: code.map(str::to_owned),
            ..refusal(has_turn)
        };
        Ok(refusal.error(text))
    }
}

/// An answer that Python did not read yet.
struct Answer {
    response: Value,
    most: usize,
    deadline: f64,
    kind: &'static str,
}

impl Answer {
    /// The text of the answer. The other gateway cannot make it too large or too slow.
    /// `tui_gateway.hosted_room_peer_http:_read_body` of Hermes.
    async fn text(&self, near: &Live<'_>, refusal: &Refusal) -> Done<String> {
        let read = near.other(READ);
        let named = json!({"max_bytes": self.most, "deadline": self.deadline});
        let body: Done<Bytes> = read.call_named("", [&self.response], named).await;
        let (limit, error) = match body {
            Ok(body) => return Ok(String::from_utf8_lossy(&body.0).into_owned()),
            Err(error) if error.is(TOO_LARGE) => ("size limit", error),
            Err(error) if error.is(TOO_LATE) => ("time budget", error),
            Err(error) => return Err(error),
        };
        let refusal = Refusal {
            is_retryable: error.is(TOO_LATE),
            ..refusal.clone()
        };
        let text = format!("peer{} response exceeded the RoomLink {limit}", self.kind);
        Err(refusal.error(text).because(&error))
    }
}

/// Whether the request surely did not reach the other gateway.
/// `tui_gateway.hosted_room_peer_http:_is_proven_pre_admission_failure` of Hermes.
async fn never_arrived(near: &Live<'_>, error: &HermesError) -> Done<bool> {
    let mut reason = error.clone();
    while is_a(near, &reason, &[NO_WAY]).await? {
        match serde_json::from_value(reason.field("reason").clone()) {
            Ok(inner) => reason = inner,
            Err(_) => return Ok(false),
        }
    }
    if is_a(near, &reason, &["socket:gaierror"]).await? {
        return Ok(true);
    }
    let refused = [
        Errno::CONNREFUSED,
        Errno::NETDOWN,
        Errno::NETUNREACH,
        Errno::HOSTDOWN,
        Errno::HOSTUNREACH,
    ];
    let number = reason.field("errno").as_i64();
    let is_refused = refused
        .iter()
        .any(|refused| number == Some(refused.raw_os_error().into()));
    Ok(is_refused && is_a(near, &reason, &["builtins:OSError"]).await?)
}

/// The code of a refusal. An older gateway has only a text for some of them.
/// `tui_gateway.hosted_room_peer_http:_response_error_code` of Hermes.
fn code_of(text: &str) -> Option<String> {
    // `tui_gateway.hosted_room_peer_http:_valid_code` of Hermes.
    let valid = |code: &str| {
        let is_right = code.starts_with(|first: char| first.is_ascii_lowercase())
            && code.len() <= 64
            && code
                .bytes()
                .all(|sign| matches!(sign, b'a'..=b'z' | b'0'..=b'9' | b'_'));
        is_right.then(|| code.to_owned())
    };
    let content = parse(text).ok()?;
    let error = &content["error"];
    let Some(code) = error["code"].as_str() else {
        return content["code"].as_str().and_then(valid);
    };
    if code == "invalid_room_dispatch" {
        let message = or_nothing(&error["message"]).to_lowercase();
        let known = [
            ("room grant", WRONG_PERMIT),
            ("capability catalog changed", OTHER_CATALOG),
            ("execution policy changed", OTHER_POLICY),
        ];
        let known = known.iter().find(|(text, _)| message.contains(text));
        if let Some((_, code)) = known {
            return Some((*code).to_owned());
        }
    }
    valid(code)
}

/// A permit for one room. Without one, a request would use the key of the whole gateway.
/// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._require_room_grant` of Hermes.
pub(super) fn permit(value: &Value) -> Done<String> {
    let permit = or_nothing(value);
    if matches!(permit.as_str(), "" | "compat" | "compatibility-only") {
        return Err(refused("a scoped room grant is required"));
    }
    Ok(permit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_only_a_short_word() {
        let code = |content: Value| code_of(&content.to_string());
        assert_eq!(code(json!({"code": "busy"})).as_deref(), Some("busy"));
        assert_eq!(code(json!({"code": "Bearer secret"})), None);
        assert_eq!(code(json!({"error": {"code": "a".repeat(65)}})), None);
        assert_eq!(code(json!([1])), None);
        assert_eq!(code_of("{\"code\": "), None);
        let old = |message: &str| {
            code(json!({"error": {"code": "invalid_room_dispatch", "message": message}}))
        };
        assert_eq!(old("The Room Grant is old").as_deref(), Some(WRONG_PERMIT));
        assert_eq!(old("other").as_deref(), Some("invalid_room_dispatch"));
    }
}
