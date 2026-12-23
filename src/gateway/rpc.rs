//! The requests of a connected client: JSON-RPC 2.0, with the method names of Hermes.

use std::{borrow::Cow, sync::Arc};

use axum::extract::ws::Utf8Bytes;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{
    Value, json,
    value::{RawValue, to_raw_value},
};
use sha2::{Digest, Sha256};

use super::{
    Gateway,
    config::Config,
    ids::{AdmissionId, Generation, ProfileId, SessionId, SubmissionId, SubscriptionId},
    session::{About, NewMessage, Outbox, Session},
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
    #[expect(dead_code, reason = "the client sends it, so it must not be refused")]
    end_reason: Option<String>,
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

/// The last five options are about tools and about a turn that already runs. This port has no tools,
/// and a new message always waits for the running turn.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    dead_code,
    reason = "the client sends these options, so they must not be refused"
)]
struct SubmitParams {
    session_id: SessionId,
    /// The two clients of Hermes use different names for it.
    #[serde(alias = "input_id")]
    submission_id: SubmissionId,
    text: WireText,
    /// The text for the model, if it is not the text of the person.
    api_text: Option<WireText>,
    finite: Option<bool>,
    unattended: Option<bool>,
    hermes_launched: Option<bool>,
    clarify_batch: Option<bool>,
    queued: Option<bool>,
}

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
            "session.create" => self.create(request.params()?).await?.watch(&self.outbox),
            "session.resume" => {
                let ChatParams { session_id } = request.params()?;
                self.gateway.session(&session_id)?.watch(&self.outbox)
            }
            "session.detach" => {
                let DetachParams {
                    session_id,
                    subscription_id,
                    ..
                } = request.params()?;
                let detached = self.gateway.session(&session_id)?.leave(&subscription_id);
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
    async fn create(&self, params: CreateParams) -> Result<Arc<Session>, Refusal> {
        let identity = &self.gateway.identity;
        let id = session_id(&identity.profile_id, &params.request_id)?;
        if let Ok(session) = self.gateway.session(&id) {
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
            gateway: Arc::clone(identity),
            source: params.source,
            cwd: params.cwd,
            route,
        };
        Ok(self.gateway.add_session(about))
    }

    fn submit(&self, request: &Request<'_>) -> Result<(Arc<Session>, Box<RawValue>), Refusal> {
        let params: SubmitParams = request.params()?;
        let session = self.gateway.session(&params.session_id)?;
        let message = NewMessage {
            submission_id: params.submission_id,
            text: params.text,
            text_for_model: params.api_text,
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
