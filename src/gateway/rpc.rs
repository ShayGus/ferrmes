//! The requests of a connected client: JSON-RPC 2.0, with the method names of Hermes.

use std::{borrow::Cow, ops::ControlFlow, sync::Arc};

use axum::extract::ws::Utf8Bytes;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{
    Map, Value, json,
    value::{RawValue, to_raw_value},
};
use tokio::sync::oneshot;

use super::{
    Gateway,
    agent::AgentError,
    ids::{AdmissionId, Generation, SessionId, SubmissionId, SubscriptionId},
    session::{Outbox, Session},
    store::{
        StoreError,
        queue::{CliTurn, Input},
    },
    text::WireText,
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
    /// The place of the chat belongs to another chat.
    #[error("admission_conflict")]
    Taken,
    /// Each parameter has the right type, but the values do not go together.
    #[error("invalid_params")]
    InvalidValues,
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
    /// As many messages wait as can wait.
    #[error("queue_full")]
    QueueFull,
    /// The gateway ended during the last turn, and the person did not decide about it yet.
    #[error("unknown_execution")]
    UnknownExecution,
    #[error("storage_unavailable")]
    Storage(#[from] StoreError),
    /// The agent answers these requests, and it cannot do it now.
    #[error("agent_unavailable")]
    Agent(#[from] AgentError),
    /// The agent refuses it. This is the `error` for the client.
    #[error("the agent refuses it: {0}")]
    ByTheAgent(Value),
    #[error("internal_error")]
    NotWritten(#[from] serde_json::Error),
}

impl From<rusqlite::Error> for Refusal {
    fn from(error: rusqlite::Error) -> Self {
        StoreError::from(error).into()
    }
}

impl Refusal {
    /// The `error` of a JSON-RPC answer. The client compares the reason and shows the detail.
    fn to_json(&self) -> Value {
        if let Self::ByTheAgent(error) = self {
            return error.clone();
        }
        let message = self.to_string();
        let (code, reason) = match self {
            Self::NotARequest => (-32600, message.as_str()),
            Self::UnknownMethod(_) => (-32601, "unknown_method"),
            Self::NotWritten(_) | Self::Agent(_) => (-32603, message.as_str()),
            Self::Storage(StoreError::StaleEpoch) => (4001, "stale_epoch"),
            Self::Storage(_) => (5001, message.as_str()),
            _ => (4001, message.as_str()),
        };
        let mut data = json!({"reason": reason});
        match self {
            Self::InvalidParams(detail) => {
                data["field"] = "parameters".into();
                data["detail"] = detail.as_str().into();
            }
            Self::AdmissionConflict => {
                data["field"] = "request_id".into();
                data["detail"] = "this request id was already admitted with another payload".into();
            }
            Self::Agent(error) => data["detail"] = crate::with_causes(error).into(),
            Self::NotWatching => {
                data["field"] = "subscription".into();
                data["detail"] = "resume required".into();
            }
            _ => {}
        }
        json!({"code": code, "message": message, "data": data})
    }

    /// The answer to the agent that wanted something from the gateway.
    pub(super) fn for_the_agent(&self) -> Value {
        let mut data = self.to_json()["data"].take();
        let reason = data["reason"].take();
        data.as_object_mut().map(|data| data.remove("reason"));
        json!({"refused": reason, "data": data})
    }
}

#[derive(Deserialize)]
struct Request<'a> {
    #[serde(borrow)]
    id: Option<&'a RawValue>,
    /// The answer to a request of the gateway has none.
    #[serde(borrow, default)]
    method: Option<Cow<'a, str>>,
    #[serde(borrow)]
    params: Option<&'a RawValue>,
}

impl Request<'_> {
    fn method(&self) -> &str {
        self.method.as_deref().unwrap_or_default()
    }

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
struct ResolveParams {
    session_id: SessionId,
    admission_id: AdmissionId,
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

/// A request that gives a chat something to do.
enum Work {
    Message(SubmitParams),
    LostTurn(ResolveParams),
}

/// The longest text for the model, in characters, as in Hermes.
const LONGEST_API_TEXT: usize = 1_000_000;

impl SubmitParams {
    fn into_input(self) -> Result<Input, Refusal> {
        let is_finite = self.finite == Some(true);
        let api_text = self.api_text.filter(|text| !text.readable().is_empty());
        let api_length = api_text
            .as_ref()
            .map_or(0, |text| text.readable().chars().count());
        if ((self.unattended || self.hermes_launched) && !is_finite)
            || api_length > LONGEST_API_TEXT
        {
            return Err(Refusal::InvalidValues);
        }
        let of_command = CliTurn {
            api_text,
            clarify_batch: self.clarify_batch,
        };
        Ok(Input {
            cli_turn_v1: (of_command != CliTurn::default()).then_some(of_command),
            finite: self.finite,
            hermes_launched: self.hermes_launched,
            text: self.text,
            unattended: self.unattended,
        })
    }
}

/// One client that is connected.
#[derive(Clone)]
pub(super) struct Client {
    gateway: Arc<Gateway>,
    outbox: Outbox,
}

impl Client {
    pub(super) fn new(gateway: Arc<Gateway>, outbox: Outbox) -> Self {
        gateway.clients().insert(outbox.client, outbox.clone());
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
            session.forget(self.outbox.client);
        }
        self.gateway.clients().remove(&self.outbox.client);
        self.gateway.agent().end(self.outbox.client);
    }

    /// Does what one request asks for, and sends the answer. Returns `Break` if the gateway stops and
    /// takes no more requests. The client sends them to the next gateway.
    pub(super) async fn handle(&self, frame: &str) -> ControlFlow<()> {
        if self.gateway.is_closing() {
            return ControlFlow::Break(());
        }
        let Ok(request) = serde_json::from_str::<Request<'_>>(frame) else {
            self.answer(None, Err(Refusal::NotARequest));
            return ControlFlow::Continue(());
        };
        let id = request.id;
        let work = match request.method() {
            "prompt.submit" => self.message(&request).map(Work::Message),
            "prompt.resolve_unknown" => request.params().ok().map(Work::LostTurn),
            _ => None,
        };
        if let Some(work) = work {
            return self.take_work(id, work).await;
        }
        let answer = match request.method() {
            "session.create" | "session.resume" => self.open(&request).await,
            "session.detach" => self.detach(&request).await,
            "prompt.receipt" => self.receipt(&request).await,
            // The numbers of the events are those of the gateway, so the agent cannot answer it. It is not
            // ported yet.
            method @ "session.events.since" => Err(Refusal::UnknownMethod(method.to_owned())),
            _ => {
                self.ask_the_agent(&request, frame).await;
                return ControlFlow::Continue(());
            }
        };
        self.answer(id, answer);
        ControlFlow::Continue(())
    }

    /// The message of a request that the gateway can take itself. The agent takes the others, and tells the
    /// gateway then.
    fn message(&self, request: &Request<'_>) -> Option<SubmitParams> {
        let params: SubmitParams = request.params().ok()?;
        let session = self.gateway.known_session(&params.session_id);
        session
            .is_none_or(|session| !session.is_held())
            .then_some(params)
    }

    /// Gives a request to the agent, and sends its answer. It can also be the answer of the client to a request
    /// of the agent.
    async fn ask_the_agent(&self, request: &Request<'_>, frame: &str) {
        let frame = serde_json::from_str::<&RawValue>(frame).map_err(AgentError::from);
        let answer = match frame {
            Ok(frame) => self.gateway.agent().call(self.outbox.client, &frame).await,
            Err(error) => Err(error),
        };
        match answer {
            Ok(answer) if answer.get() == "null" => {}
            Ok(answer) => self.outbox.send(answer.get().into()),
            Err(error) => self.answer(request.id, Err(error.into())),
        }
    }

    /// Lets the agent do its part of a request. Returns its result, to which the gateway adds something.
    async fn result_of_the_agent(
        &self,
        method: &str,
        params: Map<String, Value>,
    ) -> Result<Map<String, Value>, Refusal> {
        #[derive(Deserialize)]
        #[serde(rename_all = "lowercase")]
        enum Answer {
            Result(Map<String, Value>),
            Error(Value),
        }
        #[derive(Deserialize)]
        struct Response {
            #[serde(flatten)]
            answer: Answer,
        }
        let frame = json!({"jsonrpc": "2.0", "id": 0, "method": method, "params": params});
        let answer = self
            .gateway
            .agent()
            .call(self.outbox.client, &frame)
            .await?;
        match serde_json::from_str::<Response>(answer.get())?.answer {
            Answer::Result(result) => Ok(result),
            Answer::Error(error) => Err(Refusal::ByTheAgent(error)),
        }
    }

    /// Opens a chat, also a new one, and lets the client watch it.
    async fn open(&self, request: &Request<'_>) -> Answer {
        let mut params: Map<String, Value> = request.params()?;
        let method = request.method();
        // The gateway reads the messages itself, if the client wants them in the normal form.
        let reads_messages = method == "session.resume"
            && params.get("omit_messages") != Some(&true.into())
            && !params.contains_key("display_projection");
        if reads_messages {
            params.insert("omit_messages".to_owned(), true.into());
        }
        let opened = self.result_of_the_agent(method, params).await?;
        let id = opened.get("session_id").unwrap_or(&Value::Null);
        let id: SessionId = serde_json::from_value(id.clone())?;
        let session = self.gateway.session(&id).await?;
        session.watch(&self.outbox, opened, reads_messages).await
    }

    async fn detach(&self, request: &Request<'_>) -> Answer {
        #[derive(Deserialize)]
        struct Params {
            session_id: SessionId,
            subscription_id: SubscriptionId,
        }
        let mut answer = self
            .result_of_the_agent(request.method(), request.params()?)
            .await?;
        let Params {
            session_id,
            subscription_id,
        } = request.params()?;
        let session = self.gateway.known_session(&session_id);
        let has_left = session.is_some_and(|session| session.leave(&self.outbox, &subscription_id));
        answer.insert("detached".to_owned(), has_left.into());
        Ok(to_raw_value(&answer)?)
    }

    async fn receipt(&self, request: &Request<'_>) -> Answer {
        let ReceiptParams {
            session_id,
            admission_id,
            include_result,
        } = request.params()?;
        let session = self.gateway.session(&session_id).await?;
        session.receipt_of(admission_id, include_result).await
    }

    /// Does a request that gives a chat something to do, and sends the answer. The chat then works without the
    /// client. Returns `Break` if the gateway stops.
    async fn take_work(&self, id: Option<&RawValue>, work: Work) -> ControlFlow<()> {
        let (answered, answer_is_sent) = oneshot::channel();
        let (client, id) = (self.clone(), id.map(ToOwned::to_owned));
        let task = async move {
            let done = client.start_work(work).await;
            let (session, answer) = match done {
                Ok((session, answer)) => (Some(session), Ok(answer)),
                Err(refusal) => (None, Err(refusal)),
            };
            client.answer(id.as_deref(), answer);
            // The client reads its next request after this. If it is gone, nobody waits.
            answered.send(()).ok();
            if let Some(session) = session {
                session.work().await;
            }
        };
        {
            // The gateway cannot stop between the check for that and the start of the work.
            let _door = self.gateway.hold_door();
            if self.gateway.is_closing() {
                return ControlFlow::Break(());
            }
            self.gateway.turns.spawn(task);
        }
        // An error says that the task is gone, and then no answer comes.
        answer_is_sent.await.ok();
        ControlFlow::Continue(())
    }

    async fn start_work(&self, work: Work) -> Result<(Arc<Session>, Box<RawValue>), Refusal> {
        match work {
            Work::Message(params) => {
                let (id, name) = (params.session_id.clone(), params.submission_id.clone());
                let input = params.into_input()?;
                let session = self.gateway.session(&id).await?;
                let receipt = session.submit(&self.outbox, name, input).await?;
                Ok((session, receipt))
            }
            Work::LostTurn(params) => {
                let session = self.gateway.session(&params.session_id).await?;
                let receipt = session
                    .resolve_lost_turn(params.admission_id, params.execution_generation)
                    .await?;
                Ok((session, receipt))
            }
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
}
