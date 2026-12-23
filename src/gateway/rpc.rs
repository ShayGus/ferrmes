//! The requests of a connected client: JSON-RPC 2.0, with the method names of Hermes.

use std::{borrow::Cow, ops::ControlFlow, path::Path, sync::Arc};

use axum::extract::ws::Utf8Bytes;
use rusqlite::Transaction;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{
    Map, Value, json,
    value::{RawValue, to_raw_value},
};
use sha2::{Digest, Sha256};
use tokio::sync::oneshot;

use super::{
    Gateway, Identity,
    config::{Config, ConfigError},
    ids::{AdmissionId, Generation, SessionId, SubmissionId, SubscriptionId},
    policy::{self, Choices},
    session::{Outbox, Session},
    store::{
        StoreError,
        chats::{self, NewChat},
        queue::{CliTurn, Input},
    },
    text::WireText,
    unix_seconds,
    wire::Source,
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
    /// As many messages wait as can wait.
    #[error("queue_full")]
    QueueFull,
    /// The gateway ended during the last turn, and the person did not decide about it yet.
    #[error("unknown_execution")]
    UnknownExecution,
    #[error("invalid_params")]
    WrongFolder(&'static str, &'static str),
    #[error("storage_unavailable")]
    Storage(#[from] StoreError),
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
        let message = self.to_string();
        let (code, reason) = match self {
            Self::NotARequest => (-32600, message.as_str()),
            Self::UnknownMethod(_) => (-32601, "unknown_method"),
            Self::NotWritten(_) => (-32603, message.as_str()),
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
            Self::WrongFolder(field, detail) => {
                data["field"] = (*field).into();
                data["detail"] = (*detail).into();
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
    /// The folder of the chat in the list of chats. It is empty if the chat belongs to no folder.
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
    /// Why the person left.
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
/// The longest name of a request for a chat, in characters, as in Hermes.
const LONGEST_REQUEST_ID: usize = 256;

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
        match &*request.method {
            "prompt.submit" => match request.params() {
                Ok(params) => return self.take_work(id, Work::Message(params)).await,
                Err(refusal) => self.answer(id, Err(refusal)),
            },
            "prompt.resolve_unknown" => match request.params() {
                Ok(params) => return self.take_work(id, Work::LostTurn(params)).await,
                Err(refusal) => self.answer(id, Err(refusal)),
            },
            _ => {
                let answer = self.read_or_control(&request).await;
                self.answer(id, answer);
            }
        }
        ControlFlow::Continue(())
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
                session.work(Arc::clone(&client.gateway.llm)).await;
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

    async fn read_or_control(&self, request: &Request<'_>) -> Answer {
        match &*request.method {
            "runtime.describe" => {
                let NoParams {} = request.params()?;
                self.describe()
            }
            "session.create" => self.create(request).await?.watch(&self.outbox).await,
            "session.resume" => {
                let ChatParams { session_id } = request.params()?;
                let session = self.gateway.session(&session_id).await?;
                session.watch(&self.outbox).await
            }
            "session.detach" => {
                let params: DetachParams = request.params()?;
                let is_good_new_chat = params.reset_to_session_id.as_ref().is_none_or(|new| {
                    *new != params.session_id
                        && self
                            .gateway
                            .known_session(new)
                            .is_some_and(|session| session.is_watched_by(&self.outbox))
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
                    .known_session(&session_id)
                    .is_some_and(|session| session.leave(&self.outbox, &subscription_id));
                Ok(to_raw_value(&json!({
                    "session_id": session_id, "subscription_id": subscription_id, "detached": detached,
                }))?)
            }
            "session.stats" => {
                let ChatParams { session_id } = request.params()?;
                self.gateway.session(&session_id).await?.stats()
            }
            "session.interrupt" => {
                let InterruptParams {
                    session_id,
                    execution_generation,
                } = request.params()?;
                let session = self.gateway.session(&session_id).await?;
                session.interrupt(execution_generation)
            }
            "prompt.receipt" => {
                let ReceiptParams {
                    session_id,
                    admission_id,
                    include_result,
                } = request.params()?;
                let session = self.gateway.session(&session_id).await?;
                session.receipt_of(admission_id, include_result).await
            }
            method => Err(Refusal::UnknownMethod(method.to_owned())),
        }
    }

    fn describe(&self) -> Answer {
        let identity = &self.gateway.identity;
        Ok(to_raw_value(&json!({
            "instance_id": identity.instance_id,
            "profile_id": identity.profile_id,
            "authority_epoch": self.gateway.store().epoch(),
            "capabilities": [],
            "session_create": {
                "sources": [Source::Cli, Source::Oneshot],
                "parameters": CREATE_PARAMETERS,
            },
        }))?)
    }

    /// Makes a chat. The same request a second time gives the same chat.
    async fn create(&self, request: &Request<'_>) -> Result<Arc<Session>, Refusal> {
        match self.stage_create(request).await? {
            ControlFlow::Break(session) => Ok(session),
            ControlFlow::Continue(staged) => self.commit_create(staged).await,
        }
    }

    async fn stage_create(
        &self,
        request: &Request<'_>,
    ) -> Result<ControlFlow<Arc<Session>, StagedChat>, Refusal> {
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
        let id = session_id(identity, &params.request_id)?;
        match self.gateway.session(&id).await {
            Ok(session) => {
                session.check_request(&request)?;
                return Ok(ControlFlow::Break(session));
            }
            Err(Refusal::NotFound) => {}
            Err(refusal) => return Err(refusal),
        }
        let (cwd, folder) = folders(params.cwd, params.row_cwd).await?;
        let config = Config::read(self.gateway.home.path()).await;
        let model = params.model.as_deref();
        let settings = config
            .as_ref()
            .map_or_else(|_| json!({}), |config| config.for_a_chat(model));
        let choices = Choices {
            chat: &id,
            profile: &identity.profile_id,
            request: &request,
            source: params.source.name(),
            cwd: &cwd,
            config: settings,
        };
        let policy = policy::policy(choices)?;
        Ok(ControlFlow::Continue(StagedChat {
            chat: NewChat {
                id,
                principal: identity.principal_id.clone(),
                profile_id: identity.profile_id.clone(),
                profile_name: identity.profile_name.clone(),
                request_id: params.request_id,
                source: params.source.name(),
                folder,
                policy,
                created_at: unix_seconds(),
            },
            request,
            config,
        }))
    }

    async fn commit_create(&self, staged: StagedChat) -> Result<Arc<Session>, Refusal> {
        let StagedChat {
            chat,
            request,
            config,
        } = staged;
        let _arrivals = self.gateway.arrivals.lock().await;
        // Another connection can make the chat while this one reads the settings.
        let session = if let Some(session) = self.gateway.known_session(&chat.id) {
            session
        } else {
            let job = move |change: &Transaction<'_>| chats::create(change, &chat);
            let chat = self.gateway.store().write(job).await?;
            self.gateway.add_session(chat, &config)
        };
        session.check_request(&request)?;
        Ok(session)
    }
}

/// A chat that is not in the database yet.
struct StagedChat {
    chat: NewChat,
    request: Map<String, Value>,
    /// The settings that the chat got.
    config: Result<Config, ConfigError>,
}

/// Checks the folder in which the chat works, and the folder for the list of chats.
async fn folders(
    cwd: Option<String>,
    row_cwd: Option<String>,
) -> Result<(String, Option<String>), Refusal> {
    // The texts are from Hermes (MIT, see test-kit/HERMES-LICENSE).
    const WRONG_CWD: Refusal =
        Refusal::WrongFolder("cwd", "must be an absolute path to an existing directory");
    const WRONG_ROW_CWD: Refusal =
        Refusal::WrongFolder("row_cwd", "must be an absolute path when set");
    let cwd = match cwd {
        Some(cwd) => cwd,
        None => match std::env::current_dir() {
            Ok(folder) => folder.to_string_lossy().into_owned(),
            Err(_) => return Err(WRONG_CWD),
        },
    };
    let path = Path::new(&cwd);
    let is_folder = tokio::fs::metadata(path)
        .await
        .is_ok_and(|found| found.is_dir());
    if !path.is_absolute() || !is_folder {
        return Err(WRONG_CWD);
    }
    let folder = match row_cwd {
        None => Some(cwd.clone()),
        Some(folder) if folder.is_empty() => None,
        Some(folder) if Path::new(&folder).is_absolute() => Some(folder),
        Some(_) => return Err(WRONG_ROW_CWD),
    };
    Ok((cwd, folder))
}

/// Makes the name of a chat from the profile, the user and the request, as Hermes does. A client that
/// got no answer sends the request again, and then gets the same chat.
fn session_id(identity: &Identity, request_id: &str) -> serde_json::Result<SessionId> {
    let Identity {
        profile_id,
        principal_id,
        ..
    } = identity;
    let origin = serde_json::to_vec(&(profile_id, principal_id, request_id))?;
    let digest = base16ct::lower::encode_string(&Sha256::digest(origin));
    Ok(SessionId::from(format!("local-{digest}")))
}

#[cfg(test)]
mod tests {
    use std::{path::Path, sync::Mutex, time::Duration};

    use axum::{
        Router,
        body::Bytes,
        http::{HeaderMap, Uri},
        routing::post,
    };
    use tokio::{net::TcpListener, sync::mpsc};
    use tokio_util::sync::CancellationToken;

    use super::*;
    use crate::gateway::{
        home::{HomeSources, ProfileHome},
        llm::LlmClient,
        rights::Rights,
    };

    async fn gateway(path: &Path) -> Arc<Gateway> {
        let home = ProfileHome::open(HomeSources {
            profile: None,
            hermes_home: Some(path.to_owned()),
            user_home: None,
            rights: Rights::default(),
        })
        .unwrap();
        let llm = Arc::new(LlmClient::new().unwrap());
        Arc::new(Gateway::new(home, String::new(), llm).await.unwrap())
    }

    fn client(gateway: &Arc<Gateway>) -> (Client, mpsc::Receiver<Utf8Bytes>) {
        let (frames, receiver) = mpsc::channel(64);
        (
            Client::new(
                Arc::clone(gateway),
                Outbox::new(frames, CancellationToken::new()),
            ),
            receiver,
        )
    }

    async fn model() -> (String, Arc<Mutex<Vec<Value>>>, tokio::task::JoinHandle<()>) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let received = Arc::clone(&requests);
        let router = Router::new().route("/{route}/v1/chat/completions", post(
            move |uri: Uri, headers: HeaderMap, body: Bytes| {
                let body: Value = serde_json::from_slice(&body).unwrap();
                received.lock().unwrap().push(json!({
                    "path": uri.path(), "authorization": headers["authorization"].to_str().unwrap(),
                    "body": body,
                }));
                async { ([(axum::http::header::CONTENT_TYPE, "text/event-stream")],
                    "data: {\"choices\":[{\"delta\":{\"content\":\"Winner.\"},\"finish_reason\":\"stop\"}]}\n\ndata: [DONE]\n\n") }
            },
        ));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let server = tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
        (endpoint, requests, server)
    }

    async fn ask(client: &Client, session: &Session, model: &str) {
        let snapshot: Value =
            serde_json::from_str(session.watch(&client.outbox).await.unwrap().get()).unwrap();
        assert_eq!(snapshot["info"]["model"], model);
        let message =
            json!({"session_id": snapshot["session_id"], "input_id": "a", "text": "Hello?"});
        let message = Work::Message(serde_json::from_str(&message.to_string()).unwrap());
        let (session, receipt) = client.start_work(message).await.unwrap();
        let receipt: Value = serde_json::from_str(receipt.get()).unwrap();
        tokio::time::timeout(
            Duration::from_secs(20),
            Arc::clone(&session).work(Arc::clone(&client.gateway.llm)),
        )
        .await
        .unwrap();
        let receipt = session
            .receipt_of(
                serde_json::from_value(receipt["admission_id"].clone()).unwrap(),
                true,
            )
            .await
            .unwrap();
        let receipt: Value = serde_json::from_str(receipt.get()).unwrap();
        assert_eq!(receipt["outcome"], "completed");
        assert_eq!(receipt["result"]["final_response"], "Winner.");
    }

    async fn overlapping_creates(selected_model: Option<&str>, conflicts: bool, second_wins: bool) {
        let (endpoint, requests, server) = model().await;
        let folder = tempfile::tempdir().unwrap();
        let gateway = gateway(folder.path()).await;
        std::fs::write(folder.path().join("config.yaml"),
            "model: {provider: custom, default: small, base_url: '${OVERLAP_URL}', api_key: '${OVERLAP_KEY}'}\n").unwrap();
        let rotate = |name| {
            std::fs::write(
                folder.path().join(".env"),
                format!("OVERLAP_URL={endpoint}/{name}/v1\nOVERLAP_KEY=synthetic-{name}\n"),
            )
            .unwrap();
        };
        let (first, _first_frames) = client(&gateway);
        let (second, _second_frames) = client(&gateway);
        let mut params = json!({"request_id": "overlap", "source": "cli"});
        if let Some(model) = selected_model {
            params["model"] = model.into();
        }
        let first_json = json!({"method": "session.create", "params": params}).to_string();
        if conflicts {
            params["model"] = "other".into();
        }
        let second_json = json!({"method": "session.create", "params": params}).to_string();
        let first_request = serde_json::from_str(&first_json).unwrap();
        let second_request = serde_json::from_str(&second_json).unwrap();
        rotate("old");
        let ControlFlow::Continue(first_staged) = first.stage_create(&first_request).await.unwrap()
        else {
            panic!("not staged")
        };
        rotate("new");
        let ControlFlow::Continue(second_staged) =
            second.stage_create(&second_request).await.unwrap()
        else {
            panic!("not staged")
        };
        let mut staged = [
            (&first, &first_request, first_staged),
            (&second, &second_request, second_staged),
        ];
        if second_wins {
            staged.swap(0, 1);
        }
        let [
            (winner, winning_request, winning_staged),
            (loser, _, losing_staged),
        ] = staged;
        let route = if second_wins { "new" } else { "old" };
        let model = if second_wins && conflicts {
            "other"
        } else {
            selected_model.unwrap_or("small")
        };
        let session = winner.commit_create(winning_staged).await.unwrap();
        let retried = loser.commit_create(losing_staged).await;
        if conflicts {
            let Err(refusal) = retried else {
                panic!("changed model accepted")
            };
            assert_eq!(
                refusal.to_json(),
                json!({"code": 4001, "message": "invalid_params", "data": {
                    "reason": "invalid_params", "field": "request_id",
                    "detail": "a resumed request_id must carry the same frozen request; changed: model",
                }})
            );
        } else {
            assert!(Arc::ptr_eq(&session, &retried.unwrap()));
        }
        assert_eq!(gateway.sessions().len(), 1);
        assert!(Arc::ptr_eq(
            &session,
            &loser.create(winning_request).await.unwrap()
        ));
        ask(winner, &session, model).await;
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["path"], format!("/{route}/v1/chat/completions"));
        assert_eq!(
            requests[0]["authorization"],
            format!("Bearer synthetic-{route}")
        );
        assert_eq!(requests[0]["body"]["model"], model);
        server.abort();
    }

    /// Hermes `test_exact_alias_retry_after_an_endpoint_rotation_returns_the_original` and
    /// `test_a_different_alias_or_model_under_one_request_id_is_refused` in `test_local_create_alias_retry.py`.
    #[tokio::test]
    async fn overlapping_chat_creates_keep_the_winning_route_and_request() {
        for selected_model in [None, Some("large")] {
            for conflicts in [false, true] {
                for second_wins in [false, true] {
                    overlapping_creates(selected_model, conflicts, second_wins).await;
                }
            }
        }
    }
}
