//! The requests of a connected client: JSON-RPC 2.0, with the method names of Hermes.

use std::{borrow::Cow, ops::ControlFlow, sync::Arc};

use axum::extract::ws::Utf8Bytes;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{
    Map, Value, json,
    value::{RawValue, to_raw_value},
};
use sha2::{Digest, Sha256};

use super::{
    Gateway,
    config::{Config, ConfigError},
    ids::{AdmissionId, Generation, ProfileId, SessionId, SubmissionId, SubscriptionId},
    outbox::Outbox,
    session::{About, MessageOptions, NewMessage, Session},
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
    /// The settings have a mistake.
    #[error("internal error")]
    Settings(#[from] ConfigError),
}

impl Refusal {
    /// The `error` of a JSON-RPC answer. The client compares the reason and shows the detail.
    fn to_json(&self) -> Value {
        let message = self.to_string();
        if matches!(self, Self::Settings(_)) {
            return json!({"code": -32603, "message": message});
        }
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
    /// The folder for the row in the database. This gateway does not use storage yet.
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
    /// Why the person left. Hermes writes it in the database. This gateway does not use storage yet.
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
        self.outbox.answer(ready.to_string().into());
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
            Ok(frame) => self.outbox.answer(Utf8Bytes::from(frame)),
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
        match self.stage_create(request).await? {
            ControlFlow::Break(session) => Ok(session),
            ControlFlow::Continue(about) => self.commit_create(about),
        }
    }

    async fn stage_create(
        &self,
        request: &Request<'_>,
    ) -> Result<ControlFlow<Arc<Session>, About>, Refusal> {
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
            return Ok(ControlFlow::Break(session));
        }
        let config = Config::read(self.gateway.home.path()).await?;
        // The person sees a problem with the model server as the answer to the first message.
        let route = config
            .route(params.model.as_deref())
            .map_err(|error| error.to_string());
        Ok(ControlFlow::Continue(About {
            id,
            request,
            gateway: Arc::clone(identity),
            source: params.source,
            cwd: params.cwd,
            route,
        }))
    }

    fn commit_create(&self, about: About) -> Result<Arc<Session>, Refusal> {
        // Another connection can make the chat while this one reads the settings.
        let request = about.request.clone();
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

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, path::Path, sync::Mutex, time::Duration};

    use axum::{
        Router,
        body::Bytes,
        http::{HeaderMap, Uri},
        routing::post,
    };
    use tokio::{net::TcpListener, sync::Notify};
    use tokio_util::{sync::CancellationToken, task::TaskTracker};

    use super::*;
    use crate::gateway::{
        Identity,
        home::{HomeSources, ProfileHome},
        ids::random_hex,
        llm::LlmClient,
        ownership::Ownership,
        tickets::Tickets,
    };

    fn gateway(path: &Path) -> Arc<Gateway> {
        let home = ProfileHome::open(HomeSources {
            profile: None,
            hermes_home: Some(path.to_owned()),
            user_home: None,
        })
        .unwrap();
        Arc::new(Gateway {
            identity: Arc::new(Identity {
                instance_id: random_hex().into(),
                profile_id: home.id().clone(),
                profile_name: home.name().to_owned(),
            }),
            ownership: Ownership::claim(&home).unwrap(),
            home,
            is_only_for_chats: false,
            supervisor: None,
            host: String::new(),
            tickets: Tickets::default(),
            llm: Arc::new(LlmClient::new().unwrap()),
            sessions: Mutex::new(HashMap::new()),
            connections: TaskTracker::new(),
            turns: TaskTracker::new(),
            turns_changed: Arc::default(),
            used: Notify::new(),
            ending: std::sync::OnceLock::new(),
            stop: CancellationToken::new(),
            hang_up: CancellationToken::new(),
        })
    }

    /// `hermes gateway status` warns when the file is two minutes old.
    #[tokio::test(start_paused = true)]
    async fn the_state_file_is_written_each_minute() {
        let folder = tempfile::tempdir().unwrap();
        let gateway = gateway(folder.path());
        let state = folder.path().join("gateway_state.json");
        let keeper = tokio::spawn(Arc::clone(&gateway).keep_the_state());
        for _ in 0..2 {
            tokio::time::sleep(Duration::from_secs(59)).await;
            assert!(!state.exists());
            tokio::time::sleep(Duration::from_secs(1)).await;
            // The writer has its own thread.
            while !state.exists() {
                tokio::task::yield_now().await;
            }
            std::fs::remove_file(&state).unwrap();
        }
        gateway.hang_up.cancel();
        keeper.await.unwrap();
    }

    fn client(gateway: &Arc<Gateway>) -> Client {
        Client::new(Arc::clone(gateway), Outbox::default())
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
            serde_json::from_str(session.watch(&client.outbox).unwrap().get()).unwrap();
        assert_eq!(snapshot["info"]["model"], model);
        let submit_json = json!({"method": "prompt.submit", "params": {
            "session_id": snapshot["session_id"], "input_id": "a", "text": "Hello?",
        }})
        .to_string();
        let (session, receipt) = client
            .submit(&serde_json::from_str(&submit_json).unwrap())
            .unwrap();
        let receipt: Value = serde_json::from_str(receipt.get()).unwrap();
        tokio::time::timeout(
            Duration::from_secs(20),
            Arc::clone(&session).work(Arc::clone(&client.gateway.llm)),
        )
        .await
        .unwrap();
        let receipt = session
            .receipt_of(
                &serde_json::from_value(receipt["admission_id"].clone()).unwrap(),
                true,
            )
            .unwrap();
        let receipt: Value = serde_json::from_str(receipt.get()).unwrap();
        assert_eq!(receipt["outcome"], "completed");
        assert_eq!(receipt["result"]["final_response"], "Winner.");
    }

    async fn overlapping_creates(selected_model: Option<&str>, conflicts: bool, second_wins: bool) {
        let (endpoint, requests, server) = model().await;
        let folder = tempfile::tempdir().unwrap();
        let gateway = gateway(folder.path());
        std::fs::write(folder.path().join("config.yaml"),
            "model: {provider: custom, default: small, base_url: '${OVERLAP_URL}', api_key: '${OVERLAP_KEY}'}\n").unwrap();
        let rotate = |name| {
            std::fs::write(
                folder.path().join(".env"),
                format!("OVERLAP_URL={endpoint}/{name}/v1\nOVERLAP_KEY=synthetic-{name}\n"),
            )
            .unwrap();
        };
        let first = client(&gateway);
        let second = client(&gateway);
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
        let session = winner.commit_create(winning_staged).unwrap();
        let retried = loser.commit_create(losing_staged);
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
