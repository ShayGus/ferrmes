//! The requests of a connected client: JSON-RPC 2.0, with the method names of Hermes.

use std::{borrow::Cow, sync::Arc};

use axum::extract::ws::Utf8Bytes;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{
    Map, Value, json,
    value::{RawValue, to_raw_value},
};
use sha2::{Digest, Sha256};

use super::{
    Gateway,
    config::Config,
    ids::{AdmissionId, Generation, ProfileId, SessionId, SubmissionId, SubscriptionId},
    session::{About, MessageOptions, NewMessage, Outbox, Session},
    text::WireText,
    wire::{AUTHORITY_EPOCH, Source},
};

/// The JSON that answers a request, or the reason why there is none.
pub(super) type Answer = Result<Box<RawValue>, Refusal>;

#[derive(Debug, thiserror::Error)]
pub(super) enum Refusal {
    #[error("invalid_request")]
    NotARequest,
    #[error("unknown method: {0} — not available on this Hermes backend")]
    UnknownMethod(String),
    #[error("invalid_params")]
    InvalidParams(String),
    /// Each parameter has the right type, but the values do not go together.
    #[error("invalid_params")]
    InvalidValues,
    #[error("invalid_params")]
    InvalidRequestId,
    /// A second request for a chat has the name of another request. The text names what is not the same.
    #[error("invalid_params")]
    ChangedRequest(String),
    #[error("not_found")]
    NotFound,
    /// The client must first create or resume the chat on this connection.
    #[error("permission_denied")]
    NotWatching,
    /// A second message has the name of another message.
    #[error("admission_conflict")]
    AdmissionConflict,
    #[error("stale_generation")]
    StaleGeneration,
    #[error("internal_error")]
    NotWritten(#[from] serde_json::Error),
}

impl Refusal {
    /// The `error` of a JSON-RPC answer. The client compares the reason and shows the detail.
    fn to_json(&self) -> Value {
        let message = self.to_string();
        let (code, reason) = match self {
            Self::NotARequest => (-32600, message.as_str()),
            Self::UnknownMethod(_) => (-32601, "unknown_method"),
            Self::NotWritten(_) => (-32603, message.as_str()),
            _ => (4001, message.as_str()),
        };
        let mut data = json!({"reason": reason});
        match self {
            Self::InvalidParams(detail) => {
                data["field"] = "parameters".into();
                data["detail"] = detail.as_str().into();
            }
            Self::InvalidRequestId => {
                data["field"] = "request_id".into();
                data["detail"] = "must be a non-empty string of at most 256 characters".into();
            }
            Self::ChangedRequest(changed) => {
                data["field"] = "request_id".into();
                data["detail"] = format!(
                    "a resumed request_id must carry the same frozen request; changed: {changed}"
                )
                .into();
            }
            Self::AdmissionConflict => {
                data["field"] = "request_id".into();
                data["detail"] = "this request id was already admitted with another payload".into();
            }
            Self::NotWatching => {
                data["field"] = "subscription".into();
                data["detail"] = "resume required".into();
            }
            _ => {}
        }
        json!({"code": code, "message": message, "data": data})
    }
}

#[derive(Deserialize)]
struct Request<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
    #[serde(borrow)]
    method: Cow<'a, str>,
    #[serde(borrow)]
    params: Option<&'a RawValue>,
}

impl Request<'_> {
    fn params<T: DeserializeOwned>(&self) -> Result<T, Refusal> {
        let params = self.params.map_or("{}", RawValue::get);
        serde_json::from_str(params).map_err(|error| Refusal::InvalidParams(error.to_string()))
    }
}

#[derive(Serialize)]
struct Response<'a> {
    jsonrpc: &'static str,
    id: Option<&'a RawValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Box<RawValue>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NoParams {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateParams {
    request_id: String,
    #[serde(default)]
    source: Source,
    cwd: Option<String>,
    /// The folder for the row in the database. This port has no database.
    #[expect(
        dead_code,
        reason = "`hermes chat` always sends it, so it must not be refused"
    )]
    row_cwd: Option<String>,
    model: Option<String>,
}

/// The options of a new chat that this gateway follows. The client refuses all others.
const CREATE_PARAMETERS: [&str; 5] = ["cwd", "model", "request_id", "row_cwd", "source"];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChatParams {
    session_id: SessionId,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DetachParams {
    session_id: SessionId,
    subscription_id: SubscriptionId,
    /// Why the person left. Hermes writes it in the database. This port has no database.
    end_reason: Option<String>,
    /// The new chat of the person, if they left for a new one.
    reset_to_session_id: Option<SessionId>,
}

impl DetachParams {
    /// Whether the reason has the form that Hermes accepts, and stands with a new chat.
    fn has_good_reason(&self) -> bool {
        const LONGEST_REASON: usize = 32;
        let Some(reason) = &self.end_reason else {
            return self.reset_to_session_id.is_none();
        };
        reason.len() <= LONGEST_REASON
            && reason.starts_with(|letter: char| letter.is_ascii_lowercase())
            && reason
                .chars()
                .all(|letter| letter.is_ascii_lowercase() || letter == '_')
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InterruptParams {
    session_id: SessionId,
    execution_generation: Generation,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ReceiptParams {
    session_id: SessionId,
    admission_id: AdmissionId,
    #[serde(default)]
    include_result: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SubmitParams {
    session_id: SessionId,
    /// The two clients of Hermes use different names for it.
    #[serde(alias = "input_id")]
    submission_id: SubmissionId,
    text: WireText,
    /// The text for the model, if it is not the text of the person.
    api_text: Option<WireText>,
    finite: Option<bool>,
    #[serde(default)]
    unattended: bool,
    #[serde(default)]
    hermes_launched: bool,
    #[serde(default)]
    clarify_batch: bool,
    /// Whether the message waits for the running turn. In this port, each message waits.
    #[expect(dead_code, reason = "the client sends it, so it must not be refused")]
    queued: Option<bool>,
}

/// The longest text for the model, in characters, as in Hermes.
const LONGEST_API_TEXT: usize = 1_000_000;
/// The longest name of a request for a chat, in characters, as in Hermes.
const LONGEST_REQUEST_ID: usize = 256;

/// One client that is connected.
pub(super) struct Client {
    gateway: Arc<Gateway>,
    outbox: Outbox,
}

impl Client {
    pub(super) fn new(gateway: Arc<Gateway>, outbox: Outbox) -> Self {
        Self { gateway, outbox }
    }

    /// Sends the first event. The client then knows that the ticket was good.
    pub(super) fn greet(&self) {
        let ready = json!({"jsonrpc": "2.0", "method": "event", "params": {
            "type": "gateway.ready", "payload": {"session_authority": true},
        }});
        self.outbox.send(ready.to_string().into());
    }

    /// The connection has ended, so the client watches no chat.
    pub(super) fn leave_all(&self) {
        for session in self.gateway.sessions() {
            session.forget(&self.outbox);
        }
    }

    /// Does what one request asks for, and sends the answer.
    pub(super) async fn handle(&self, frame: &str) {
        let Ok(request) = serde_json::from_str::<Request<'_>>(frame) else {
            self.answer(None, Err(Refusal::NotARequest));
            return;
        };
        if request.method == "prompt.submit" {
            match self.submit(&request) {
                Ok((session, receipt)) => {
                    self.answer(request.id, Ok(receipt));
                    let llm = Arc::clone(&self.gateway.llm);
                    self.gateway.turns.spawn(session.work(llm));
                }
                Err(refusal) => self.answer(request.id, Err(refusal)),
            }
        } else {
            let answer = self.read_or_control(&request).await;
            self.answer(request.id, answer);
        }
    }

    fn answer(&self, id: Option<&RawValue>, answer: Answer) {
        let (result, error) = match answer {
            Ok(result) => (Some(result), None),
            Err(refusal) => {
                tracing::debug!(?refusal, "a request was refused");
                (None, Some(refusal.to_json()))
            }
        };
        let response = Response {
            jsonrpc: "2.0",
            id,
            result,
            error,
        };
        match serde_json::to_string(&response) {
            Ok(frame) => {
                self.outbox.send(Utf8Bytes::from(frame));
            }
            Err(error) => tracing::error!(%error, "an answer could not be written as JSON"),
        }
    }

    async fn read_or_control(&self, request: &Request<'_>) -> Answer {
        match &*request.method {
            "runtime.describe" => {
                let NoParams {} = request.params()?;
                self.describe()
            }
            "session.create" => self.create(request).await?.watch(&self.outbox),
            "session.resume" => {
                let ChatParams { session_id } = request.params()?;
                self.gateway.session(&session_id)?.watch(&self.outbox)
            }
            "session.detach" => {
                let params: DetachParams = request.params()?;
                let is_good_new_chat = params.reset_to_session_id.as_ref().is_none_or(|new| {
                    *new != params.session_id
                        && self
                            .gateway
                            .session(new)
                            .is_ok_and(|session| session.is_watched_by(&self.outbox))
                });
                let has_no_name = params.subscription_id == String::new().into();
                if has_no_name || !params.has_good_reason() || !is_good_new_chat {
                    return Err(Refusal::InvalidValues);
                }
                let DetachParams {
                    session_id,
                    subscription_id,
                    ..
                } = params;
                let detached = self
                    .gateway
                    .session(&session_id)
                    .is_ok_and(|session| session.leave(&self.outbox, &subscription_id));
                Ok(to_raw_value(&json!({
                    "session_id": session_id, "subscription_id": subscription_id, "detached": detached,
                }))?)
            }
            "session.stats" => {
                let ChatParams { session_id } = request.params()?;
                self.gateway.session(&session_id)?.stats()
            }
            "session.interrupt" => {
                let InterruptParams {
                    session_id,
                    execution_generation,
                } = request.params()?;
                self.gateway
                    .session(&session_id)?
                    .interrupt(execution_generation)
            }
            "prompt.receipt" => {
                let ReceiptParams {
                    session_id,
                    admission_id,
                    include_result,
                } = request.params()?;
                self.gateway
                    .session(&session_id)?
                    .receipt_of(&admission_id, include_result)
            }
            method => Err(Refusal::UnknownMethod(method.to_owned())),
        }
    }

    fn describe(&self) -> Answer {
        let identity = &self.gateway.identity;
        Ok(to_raw_value(&json!({
            "instance_id": identity.instance_id,
            "profile_id": identity.profile_id,
            "authority_epoch": AUTHORITY_EPOCH,
            "capabilities": [],
            "session_create": {
                "sources": [Source::Cli, Source::Oneshot],
                "parameters": CREATE_PARAMETERS,
            },
        }))?)
    }

    /// Makes a chat. The same request a second time gives the same chat.
    async fn create(&self, request: &Request<'_>) -> Result<Arc<Session>, Refusal> {
        let params: CreateParams = request.params()?;
        if !(1..=LONGEST_REQUEST_ID).contains(&params.request_id.chars().count()) {
            return Err(Refusal::InvalidRequestId);
        }
        let mut request: Map<String, Value> = request.params()?;
        request.remove("request_id");
        request
            .entry("source")
            .or_insert(serde_json::to_value(Source::default())?);
        let identity = &self.gateway.identity;
        let id = session_id(&identity.profile_id, &params.request_id)?;
        if let Ok(session) = self.gateway.session(&id) {
            session.check_request(&request)?;
            return Ok(session);
        }
        // The person sees a problem with the settings as the answer to the first message.
        let route = match Config::read(self.gateway.home.path()).await {
            Ok(config) => config
                .route(params.model.as_deref())
                .map_err(|error| error.to_string()),
            Err(error) => Err(crate::with_causes(&error)),
        };
        let about = About {
            id,
            request: request.clone(),
            gateway: Arc::clone(identity),
            source: params.source,
            cwd: params.cwd,
            route,
        };
        // Another connection can make the chat while this one reads the settings.
        let session = self.gateway.add_session(about);
        session.check_request(&request)?;
        Ok(session)
    }

    fn submit(&self, request: &Request<'_>) -> Result<(Arc<Session>, Box<RawValue>), Refusal> {
        let params: SubmitParams = request.params()?;
        let is_finite = params.finite == Some(true);
        let api_text = params.api_text.filter(|text| !text.readable().is_empty());
        let api_length = api_text
            .as_ref()
            .map_or(0, |text| text.readable().chars().count());
        if ((params.unattended || params.hermes_launched) && !is_finite)
            || api_length > LONGEST_API_TEXT
        {
            return Err(Refusal::InvalidValues);
        }
        let session = self.gateway.session(&params.session_id)?;
        let message = NewMessage {
            submission_id: params.submission_id,
            text: params.text,
            text_for_model: api_text,
            options: MessageOptions {
                is_finite: params.finite,
                is_unattended: params.unattended,
                is_from_hermes: params.hermes_launched,
                takes_many_questions: params.clarify_batch,
            },
        };
        let receipt = session.submit(&self.outbox, message)?;
        Ok((session, receipt))
    }
}

/// Makes the name of a chat from the profile, the user and the request, as Hermes does. A client that
/// got no answer sends the request again, and then gets the same chat.
fn session_id(profile_id: &ProfileId, request_id: &str) -> serde_json::Result<SessionId> {
    let user = format!("uid:{}", rustix::process::getuid().as_raw());
    let origin = serde_json::to_vec(&(profile_id, user, request_id))?;
    let digest = base16ct::lower::encode_string(&Sha256::digest(origin));
    Ok(SessionId::from(format!("local-{digest}")))
}
