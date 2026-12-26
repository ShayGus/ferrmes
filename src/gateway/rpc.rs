//! The requests of a connected client: JSON-RPC 2.0, with the method names of Hermes.

use std::{collections::HashMap, ops::ControlFlow, path::Path, sync::Arc};

use axum::extract::ws::Utf8Bytes;
use ferrmes_storage::{Store, str_repr};
use ferrmes_types::{
    Json, NewSession as SavedChat, Route as SavedRoute, SessionDetails, SessionId as SavedId,
    Timestamp,
};
use indexmap::IndexMap;
use serde::{
    Deserialize, Deserializer, Serialize,
    de::{DeserializeOwned, IgnoredAny},
};
use serde_aux::prelude::serde_introspect;
use serde_json::{
    Map, Value, json,
    value::{RawValue, to_raw_value},
};
use sha2::{Digest, Sha256};

use super::{
    Gateway, Identity,
    config::{Config, ConfigError, present},
    home_of_the_person,
    ids::{AdmissionId, Generation, SessionId, SubscriptionId, random_hex},
    outbox::Outbox,
    session::{self, About, MessageOptions, NewMessage, Part, Session},
    stopping::whole_number,
    storage::StorageError,
    text::WireText,
    unix_seconds,
    wire::{AUTHORITY_EPOCH, Source},
};

/// The JSON that answers a request, or the reason why there is none.
pub(super) type Answer = Result<Box<RawValue>, Refusal>;

#[derive(Debug, thiserror::Error)]
pub(super) enum Refusal {
    #[error("parse error")]
    NotJson,
    /// JSON that is not a request, for example a list.
    #[error("internal error")]
    NotARequest,
    #[error("unknown method: {0} — not available on this Hermes backend")]
    UnknownMethod(String),
    /// Parameters that are missing, unknown or of a wrong type.
    #[error("invalid_params")]
    WrongParams(Vec<String>),
    /// Each parameter has the right type, but the values do not go together.
    #[error("invalid_params")]
    InvalidValues,
    #[error("invalid_params")]
    InvalidValue {
        parameter: &'static str,
        rule: &'static str,
    },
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
    #[error("storage_unavailable")]
    Storage(#[source] StorageError),
    /// The file works, but this chat in it does not fit, or it changes too fast for a look at it.
    #[error("storage_unavailable")]
    Unavailable,
    #[error("internal_error")]
    NotWritten(#[from] serde_json::Error),
    /// The settings have a mistake.
    #[error("internal error")]
    Settings(#[from] ConfigError),
}

impl From<StorageError> for Refusal {
    fn from(problem: StorageError) -> Self {
        if problem.is_no_chat() {
            Self::NotFound
        } else {
            Self::Storage(problem)
        }
    }
}

impl Refusal {
    /// The `error` of a JSON-RPC answer. The client compares the reason and shows the detail.
    fn to_json(&self) -> Value {
        let message = self.to_string();
        let (code, reason) = match self {
            Self::NotJson => return json!({"code": -32700, "message": message}),
            Self::NotARequest | Self::Settings(_) => {
                return json!({"code": -32603, "message": message});
            }
            Self::UnknownMethod(_) => (-32601, "unknown_method"),
            Self::NotWritten(_) => (-32603, message.as_str()),
            Self::Storage(_) => (5001, message.as_str()),
            _ => (4001, message.as_str()),
        };
        let mut data = json!({"reason": reason});
        match self {
            Self::WrongParams(names) => data["fields"] = json!(names),
            Self::InvalidValue { parameter, rule } => {
                data["field"] = (*parameter).into();
                data["detail"] = (*rule).into();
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
            Self::Storage(problem) if problem.is_disk_full() => {
                data["cause"] = "disk_full".into();
            }
            _ => {}
        }
        json!({"code": code, "message": message, "data": data})
    }
}

/// One request of a client.
pub(super) struct Request {
    id: Option<Box<RawValue>>,
    method: String,
    params: Option<Box<RawValue>>,
    /// The client answers a question of the gateway, and asks for nothing.
    is_response: bool,
}

impl Request {
    /// Reads the text of a frame. For the same name two times, the last value counts, as in Python.
    pub(super) fn read(frame: &str) -> Result<Self, Refusal> {
        let mut parts: HashMap<String, Box<RawValue>> =
            serde_json::from_str(frame).map_err(|_| {
                let is_json = serde_json::from_str::<IgnoredAny>(frame).is_ok();
                if is_json {
                    Refusal::NotARequest
                } else {
                    Refusal::NotJson
                }
            })?;
        let method = parts.remove("method");
        let has = |name| parts.contains_key(name);
        let is_response = method.is_none() && has("id") && (has("result") || has("error"));
        let method = method.map_or(Ok(Value::Null), |method| serde_json::from_str(method.get()));
        Ok(Self {
            id: parts.remove("id"),
            // An unknown method is named as Python writes it.
            method: match method.map_err(|_| Refusal::NotARequest)? {
                Value::String(name) => name,
                Value::Null => "None".to_owned(),
                Value::Bool(true) => "True".to_owned(),
                Value::Bool(false) => "False".to_owned(),
                Value::Number(number) => number.to_string(),
                Value::Array(_) | Value::Object(_) => return Err(Refusal::NotARequest),
            },
            params: parts.remove("params"),
            is_response,
        })
    }

    /// Whether it does not wait for the requests before it.
    pub(super) fn is_done_at_once(&self) -> bool {
        self.method == "gateway.ping" || self.is_response
    }

    /// Whether it gets no answer. The names of the questions of Hermes start with `srq-`.
    pub(super) fn is_for_a_question(&self) -> bool {
        let id = self.id.as_deref().map(RawValue::get);
        let id = id.and_then(|id| serde_json::from_str::<String>(id).ok());
        self.is_response && id.is_some_and(|id| id.starts_with("srq-"))
    }

    /// The method and the name of the request, for the log.
    pub(super) fn label(&self) -> String {
        let id = self.id.as_deref().map_or("None", RawValue::get);
        format!(
            "head_method={} head_id={}",
            self.method,
            id.trim_matches('"')
        )
    }

    /// Whether a person sends it while a turn runs. Such a request does not wait for the others.
    pub(super) fn is_urgent(&self) -> bool {
        self.method == "session.interrupt"
    }

    /// The parameters. The refusal names the `required` ones that are not there and those of a wrong type, in
    /// the order of `T`, and then the unknown ones, in the order of the client.
    fn params<T: DeserializeOwned>(&self, required: &[&str]) -> Result<T, Refusal> {
        let text = self.params.as_deref().map_or("{}", RawValue::get);
        let text = if is_nothing(text) { "{}" } else { text };
        let given: IndexMap<String, &RawValue> =
            serde_json::from_str(text).map_err(|_| Refusal::InvalidValues)?;
        // Not `text`, because it can have the same name two times.
        let params = serde_json::from_str(&serde_json::to_string(&given)?);
        if let Ok(params) = params
            && required.iter().all(|name| given.contains_key(*name))
        {
            return Ok(params);
        }
        let is_wrong = |name: &&str| match given.get(*name) {
            Some(value) => {
                let alone = serde_json::to_string(&HashMap::from([(name, value)]));
                alone.is_ok_and(|alone| serde_json::from_str::<T>(&alone).is_err())
            }
            None => required.contains(name),
        };
        let known = serde_introspect::<T>();
        let given_names = given.keys().map(String::as_str);
        let unknown = given_names.filter(|name| !known.contains(name));
        let wrong = known.iter().copied().chain(unknown).filter(is_wrong);
        Err(Refusal::WrongParams(wrong.map(str::to_owned).collect()))
    }
}

/// Whether Python takes the value as `False`. Hermes reads such parameters as none.
fn is_nothing(value: &str) -> bool {
    match serde_json::from_str(value) {
        Ok(Value::Null | Value::Bool(false)) => true,
        Ok(Value::Number(number)) => number.as_f64() == Some(0.0),
        Ok(Value::String(text)) => text.is_empty(),
        Ok(Value::Array(list)) => list.is_empty(),
        _ => false,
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

/// Reads a name. A value that is no text is the name of nothing.
fn name<'de, D: Deserializer<'de>, T: From<String>>(value: D) -> Result<T, D::Error> {
    let name = match Value::deserialize(value)? {
        Value::String(name) => name,
        _ => String::new(),
    };
    Ok(name.into())
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct NoParams {}

// Each structure takes a request without parameters. The methods say what must be there. The fields have the
// order of Hermes, because a refusal names them in this order.

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct CreateParams {
    request_id: Option<String>,
    source: Source,
    cwd: Option<String>,
    /// The folder for the row in the database, if it is not `cwd`. An empty text means none.
    row_cwd: Option<String>,
    model: Option<String>,
}

/// The options of a new chat that this gateway follows. The client refuses all others.
const CREATE_PARAMETERS: [&str; 5] = ["cwd", "model", "request_id", "row_cwd", "source"];

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ResumeParams {
    session_id: SessionId,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct StatsParams {
    #[serde(deserialize_with = "name")]
    session_id: SessionId,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct DetachParams {
    #[serde(deserialize_with = "name")]
    session_id: SessionId,
    #[serde(deserialize_with = "name")]
    subscription_id: SubscriptionId,
    /// Why the person left. Hermes writes it in the database.
    end_reason: Value,
    /// The new chat of the person, if they left for a new one.
    reset_to_session_id: Value,
}

impl DetachParams {
    /// Whether the reason has the form that Hermes accepts, and stands with a new chat.
    fn has_good_reason(&self) -> bool {
        const LONGEST_REASON: usize = 32;
        match &self.end_reason {
            Value::Null => self.reset_to_session_id.is_null(),
            Value::String(reason) => {
                reason.len() <= LONGEST_REASON
                    && reason.starts_with(|letter: char| letter.is_ascii_lowercase())
                    && reason
                        .chars()
                        .all(|letter| letter.is_ascii_lowercase() || letter == '_')
            }
            _ => false,
        }
    }

    /// The new chat, or a refusal if it is no name of another chat.
    fn new_chat(&self) -> Result<Option<SessionId>, Refusal> {
        match &self.reset_to_session_id {
            Value::Null => Ok(None),
            Value::String(new) => {
                let new = SessionId::from(new.clone());
                (new != self.session_id)
                    .then_some(Some(new))
                    .ok_or(Refusal::InvalidValues)
            }
            _ => Err(Refusal::InvalidValues),
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct InterruptParams {
    session_id: SessionId,
    execution_generation: TurnNumber,
}

/// The number of a turn. In Python, `1.0` and `true` are the same number as 1. No turn has a text or a negative
/// number, but Hermes accepts them.
#[derive(Default, Deserialize)]
#[serde(try_from = "Value")]
struct TurnNumber(Option<Generation>);

impl TryFrom<Value> for TurnNumber {
    type Error = &'static str;

    fn try_from(value: Value) -> Result<Self, Self::Error> {
        let number = match &value {
            Value::Number(number)
                if number.as_f64().is_some_and(|number| number.fract() == 0.0) =>
            {
                whole_number(&value)
            }
            Value::Bool(is_one) => Some(i64::from(*is_one)),
            Value::String(_) if whole_number(&value).is_some() => None,
            _ => return Err("this is no whole number"),
        };
        Ok(Self(serde_json::from_value(number.into()).ok()))
    }
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct ReceiptParams {
    #[serde(deserialize_with = "name")]
    session_id: SessionId,
    #[serde(deserialize_with = "name")]
    admission_id: AdmissionId,
    include_result: Value,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct SubmitParams {
    session_id: SessionId,
    #[serde(deserialize_with = "present")]
    text: Option<WireText>,
    submission_id: Option<String>,
    /// The two clients of Hermes use different names for it.
    input_id: Option<String>,
    /// Whether the message waits for the running turn. In this port, each message waits.
    #[serde(deserialize_with = "present")]
    queued: Option<bool>,
    #[serde(deserialize_with = "present")]
    finite: Option<bool>,
    unattended: bool,
    hermes_launched: bool,
    /// The text for the model, if it is not the text of the person.
    api_text: Option<WireText>,
    clarify_batch: bool,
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
    pub(super) async fn handle(&self, request: &Request) {
        let id = request.id.as_deref();
        if request.method == "prompt.submit" {
            match self.submit(request).await {
                Ok((session, receipt)) => {
                    self.answer(id, Ok(receipt));
                    let llm = Arc::clone(&self.gateway.llm);
                    self.gateway.turns.spawn(session.work(llm));
                }
                Err(refusal) => {
                    self.log(request, &refusal);
                    self.answer(id, Err(refusal));
                }
            }
        } else {
            let answer = self.read_or_control(request).await;
            if let Err(refusal) = &answer {
                self.log(request, refusal);
            }
            self.answer(id, answer);
        }
    }

    /// Writes a refusal to the log, with the levels of Hermes: a warning if it names the check that failed.
    fn log(&self, request: &Request, refusal: &Refusal) {
        let (method, profile) = (&*request.method, &self.gateway.identity.profile_name);
        if let Refusal::Storage(problem) = refusal {
            let chat = request.params::<Map<String, Value>>(&[]);
            let chat = chat
                .ok()
                .and_then(|params| Some(str_repr(params.get("session_id")?.as_str()?)));
            let chat = chat.map_or_else(|| "None".to_owned(), |chat| shorten(&chat));
            tracing::warn!(
                target: "gateway.session_controls",
                "{method} storage failure for profile={profile} session_id={chat}: {problem}"
            );
            return;
        }
        let error = refusal.to_json();
        let part = |name: &str| {
            let text = error["data"][name].as_str();
            text.map_or_else(String::new, |text| format!(" {name}={text}"))
        };
        let line = format!(
            "{method} refused for profile={profile}: {refusal}{}{}",
            part("field"),
            part("detail")
        );
        match refusal {
            Refusal::AdmissionConflict => {
                tracing::info!(target: "gateway.session_controls", "{line}");
            }
            Refusal::InvalidValue { .. } | Refusal::ChangedRequest(_) => {
                tracing::warn!(target: "gateway.session_controls", "{line}");
            }
            // A client can ask again and again, so only the first one is a warning.
            Refusal::NotWatching if self.gateway.is_first_refusal(method) => {
                tracing::warn!(target: "gateway.session_controls", "{line}");
            }
            _ => tracing::debug!(target: "gateway.session_controls", "{line}"),
        }
    }

    /// Answers a frame that is not a request.
    pub(super) fn refuse(&self, refusal: Refusal) {
        self.answer(None, Err(refusal));
    }

    fn answer(&self, id: Option<&RawValue>, answer: Answer) {
        let (result, error) = match answer {
            Ok(result) => (Some(result), None),
            Err(refusal) => (None, Some(refusal.to_json())),
        };
        let response = Response {
            jsonrpc: "2.0",
            id,
            result,
            error,
        };
        match serde_json::to_string(&response) {
            Ok(frame) => self.outbox.answer(Utf8Bytes::from(frame)),
            Err(error) => {
                tracing::error!(target: "tui_gateway.ws", "frame serialization failed error={error}");
            }
        }
    }

    async fn read_or_control(&self, request: &Request) -> Answer {
        match request.method.as_str() {
            "gateway.ping" => Ok(to_raw_value(&json!({"ok": true}))?),
            "runtime.describe" => {
                let NoParams {} = request.params(&[])?;
                self.describe()
            }
            "session.create" => self.create(request).await?.watch(&self.outbox).await,
            "session.resume" => {
                let ResumeParams { session_id } = request.params(&[])?;
                let session_id = self.full_id(session_id).await?;
                let session = self.gateway.open_saved_session(&session_id).await?;
                session.watch(&self.outbox).await
            }
            "session.detach" => {
                let params: DetachParams = request.params(&["session_id", "subscription_id"])?;
                let is_watching = |chat: &SessionId| {
                    let chat = self.gateway.session(chat);
                    chat.is_ok_and(|chat| chat.is_watched_by(&self.outbox))
                };
                if params.session_id == SessionId::default()
                    || params.subscription_id == SubscriptionId::default()
                    || !params.has_good_reason()
                    || params.new_chat()?.is_some_and(|new| !is_watching(&new))
                {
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
                let StatsParams { session_id } = request.params(&["session_id"])?;
                self.gateway.open_session(&session_id).await?.stats()
            }
            "session.interrupt" => {
                let params: InterruptParams = request.params(&[])?;
                let session = self.gateway.open_session(&params.session_id).await?;
                let TurnNumber(generation) = params.execution_generation;
                session.interrupt(generation.ok_or(Refusal::StaleGeneration)?)
            }
            "prompt.receipt" => {
                let params: ReceiptParams = request.params(&["session_id", "admission_id"])?;
                self.gateway
                    .open_session(&params.session_id)
                    .await?
                    .receipt_of(&params.admission_id, params.include_result == true)
            }
            method => {
                // Parameters that are no object come first.
                let _: Map<String, Value> = request.params(&[])?;
                Err(Refusal::UnknownMethod(method.to_owned()))
            }
        }
    }

    /// The hint of the terminal app has only the start of the name of a chat.
    async fn full_id(&self, id: SessionId) -> Result<SessionId, Refusal> {
        const DIGITS: usize = 16;
        let text = id.to_string();
        let is_digit = |digit: u8| matches!(digit, b'0'..=b'9' | b'a'..=b'f');
        let digits = text.strip_prefix("local-").map(str::as_bytes);
        if !digits.is_some_and(|it| it.len() == DIGITS && it.iter().copied().all(is_digit)) {
            return Ok(id);
        }
        let full = self
            .gateway
            .storage
            .read(move |reader| reader.session_id_from(&text));
        Ok(full.await?.map_or(id, |full| full.to_string().into()))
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
    async fn create(&self, request: &Request) -> Result<Arc<Session>, Refusal> {
        match self.stage_create(request).await? {
            ControlFlow::Break(session) => Ok(session),
            ControlFlow::Continue(staged) => self.commit_create(staged).await,
        }
    }

    async fn stage_create(
        &self,
        request: &Request,
    ) -> Result<ControlFlow<Arc<Session>, NewChat>, Refusal> {
        let params: CreateParams = request.params(&[])?;
        // A parameter that is `null` is not one that was left out.
        let mut request: Map<String, Value> = request.params(&[])?;
        let check = |parameter, rule, is_good: bool| {
            (is_good || !request.contains_key(parameter))
                .then_some(())
                .ok_or(Refusal::InvalidValue { parameter, rule })
        };
        let is_absolute = |path: &String| Path::new(path).is_absolute();
        let has_model = params
            .model
            .as_ref()
            .is_some_and(|model| !model.trim().is_empty());
        check("model", "must be a non-empty string", has_model)?;
        let has_folder = match params.cwd.as_ref().filter(|cwd| is_absolute(cwd)) {
            Some(cwd) => tokio::fs::metadata(cwd).await.is_ok_and(|cwd| cwd.is_dir()),
            None => false,
        };
        check(
            "cwd",
            "must be an absolute path to an existing directory",
            has_folder,
        )?;
        let is_folder = |cwd: &String| cwd.is_empty() || is_absolute(cwd);
        let has_folder = params.row_cwd.as_ref().is_some_and(is_folder);
        check("row_cwd", "must be an absolute path when set", has_folder)?;
        let is_name = |id: &String| (1..=LONGEST_REQUEST_ID).contains(&id.chars().count());
        let has_name = params.request_id.as_ref().is_some_and(is_name);
        check(
            "request_id",
            "must be a non-empty string of at most 256 characters",
            has_name,
        )?;
        let request_id = params.request_id.unwrap_or_else(random_hex);
        request.remove("request_id");
        request
            .entry("source")
            .or_insert(serde_json::to_value(Source::default())?);
        let identity = &self.gateway.identity;
        let id = session_id(identity, &request_id);
        match self.gateway.open_session(&id).await {
            Ok(session) => {
                session.check_request(&request)?;
                return Ok(ControlFlow::Break(session));
            }
            Err(Refusal::NotFound) => {}
            Err(refusal) => return Err(refusal),
        }
        let config = Config::read(self.gateway.home.path()).await?;
        // The person sees a problem with the model server as the answer to the first message.
        let route = config
            .route(params.model.as_deref())
            .map_err(|error| error.to_string());
        // As in Hermes, a chat works in the folder of the person if the client names none.
        let cwd = params.cwd.or_else(home_of_the_person);
        let row_cwd = match params.row_cwd {
            Some(folder) => Some(folder).filter(|folder| !folder.is_empty()),
            None => cwd.clone(),
        };
        let saved_id: SavedId = id.to_string().try_into().map_err(|_| Refusal::NotFound)?;
        Ok(ControlFlow::Continue(NewChat {
            request,
            row_cwd,
            about: About {
                id,
                part: Part {
                    id: saved_id.clone(),
                    started_at: unix_seconds(),
                },
                saved_id,
                request: session::Request::Known(Map::new()),
                gateway: Arc::clone(identity),
                source: params.source.name().to_owned(),
                cwd,
                route,
            },
        }))
    }

    /// Saves the chat. Another connection can make the same chat while this one reads the settings.
    async fn commit_create(&self, chat: NewChat) -> Result<Arc<Session>, Refusal> {
        let NewChat {
            request,
            row_cwd,
            mut about,
        } = chat;
        let _one_at_a_time = self.gateway.creates.lock().await;
        if let Ok(session) = self.gateway.session(&about.id) {
            session.check_request(&request)?;
            return Ok(session);
        }
        let route = about.route.as_ref().ok();
        let source = about.source.clone().try_into();
        let source = source.map_err(|_| Refusal::InvalidValues)?;
        let started_at = Timestamp::from_secs_f64(about.part.started_at);
        let session = SavedChat {
            details: SessionDetails {
                route: SavedRoute::local(&about.saved_id, &about.gateway.user),
                model: route.map(|route| route.model.clone()),
                cwd: row_cwd,
                ..SessionDetails::default()
            },
            ..SavedChat::new(about.saved_id.clone(), source)
        };
        let create = move |store: &mut Store| store.create_local_session(&session, started_at);
        if !self.gateway.storage.write(create).await? {
            return Err(Refusal::Unavailable);
        }
        about.request = session::Request::Known(request);
        Ok(self.gateway.add_session(about, 0, 0))
    }

    async fn submit(&self, request: &Request) -> Result<(Arc<Session>, Box<RawValue>), Refusal> {
        let params: SubmitParams = request.params(&[])?;
        let session = self
            .gateway
            .session(&params.session_id)
            .ok()
            .filter(|session| session.is_watched_by(&self.outbox))
            .ok_or(Refusal::NotWatching)?;
        let mut names = [params.submission_id, params.input_id]
            .into_iter()
            .flatten();
        let submission_id = names.find(|name| !name.is_empty());
        let (Some(submission_id), Some(text)) = (submission_id, params.text) else {
            return Err(Refusal::InvalidValues);
        };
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
        let message = NewMessage {
            submission_id: submission_id.into(),
            text,
            text_for_model: api_text,
            options: MessageOptions {
                is_finite: params.finite,
                is_unattended: params.unattended,
                is_from_hermes: params.hermes_launched,
                takes_many_questions: params.clarify_batch,
            },
        };
        let receipt = session.submit(&self.outbox, message).await?;
        Ok((session, receipt))
    }
}

/// A chat that is not in the file yet.
struct NewChat {
    request: Map<String, Value>,
    /// The folder for the list of the chats.
    row_cwd: Option<String>,
    about: About,
}

/// A text for the log. The log of Hermes has only the start of a long one.
fn shorten(text: &str) -> String {
    const LONGEST: usize = 64;
    const START: usize = 48;
    let length = text.chars().count();
    if length <= LONGEST {
        return text.to_owned();
    }
    let start: String = text.chars().take(START).collect();
    format!("{start}… ({length} chars)")
}

/// Makes the name of a chat from the profile, the user and the request, as Hermes does. A client that
/// got no answer sends the request again, and then gets the same chat.
fn session_id(identity: &Identity, request_id: &str) -> SessionId {
    let profile = identity.profile_id.to_string();
    // `Json` writes letters that are not ASCII as Python does.
    let [profile, user, request] = [&*profile, &*identity.user, request_id].map(Json::from);
    let origin = format!("[{profile},{user},{request}]");
    let digest = base16ct::lower::encode_string(&Sha256::digest(origin));
    SessionId::from(format!("local-{digest}"))
}

#[cfg(test)]
mod tests {
    use std::{
        collections::HashMap,
        fs::File,
        path::{Path, PathBuf},
        sync::Mutex,
        time::Duration,
    };

    use axum::{
        Router,
        body::Bytes,
        http::{HeaderMap, Uri},
        routing::post,
    };
    use ferrmes_storage::{StoreError, StoreOptions};
    use rusqlite::Connection;
    use tempfile::TempDir;
    use tokio::{net::TcpListener, sync::Notify};
    use tokio_util::{sync::CancellationToken, task::TaskTracker};
    use tracing::{level_filters::LevelFilter, subscriber::DefaultGuard};

    use super::*;
    use crate::gateway::{
        Identity, Patience,
        home::{HomeSources, ProfileHome},
        ids::random_hex,
        llm::LlmClient,
        ownership::Ownership,
        storage::Storage,
        tickets::Tickets,
    };

    async fn gateway(path: &Path) -> Arc<Gateway> {
        let home = ProfileHome::open(HomeSources {
            profile: None,
            hermes_home: Some(path.to_owned()),
            user_home: None,
        })
        .unwrap();
        let state = home.path().join("state.db");
        let storage = Storage::open(state, StoreOptions::default()).await.unwrap();
        Arc::new(Gateway {
            identity: Arc::new(Identity {
                instance_id: random_hex().into(),
                profile_id: home.id().clone(),
                profile_name: home.name().to_owned(),
                user: "uid:1".to_owned(),
                home: PathBuf::new(),
                shown_home: String::new(),
            }),
            ownership: Ownership::claim(&home).unwrap(),
            home,
            is_only_for_chats: false,
            supervisor: None,
            host: String::new(),
            tickets: Tickets::default(),
            llm: Arc::new(LlmClient::new().unwrap()),
            storage: Arc::new(storage),
            sessions: Mutex::new(HashMap::new()),
            creates: tokio::sync::Mutex::default(),
            connections: TaskTracker::new(),
            turns: TaskTracker::new(),
            turns_changed: Arc::default(),
            refused: Mutex::default(),
            used: Notify::new(),
            ending: std::sync::OnceLock::new(),
            patience: Patience {
                drain: Duration::ZERO,
                restart_warning: Duration::ZERO,
                longest_silence: None,
            },
            drain: CancellationToken::new(),
            halt: Arc::default(),
            hang_up: CancellationToken::new(),
        })
    }

    /// `hermes gateway status` warns when the file is two minutes old.
    /// The names come from `local_session_id` of Hermes.
    #[test]
    fn a_chat_has_the_name_of_hermes() {
        for (profile, request, name) in [
            (
                "/h",
                "1",
                "local-8f5f8cdef4bd7fa0a933a98bf59cd5178b4316781a8673939b0824b646075cce",
            ),
            (
                "/h/\u{5d0}",
                "a \"\u{e9}\u{1f600}",
                "local-3d667daf4d54e0e5fa4cc0a62c2e30a253133aa70b064c26c1c75b05c4210f8a",
            ),
        ] {
            let identity = Identity {
                instance_id: random_hex().into(),
                profile_id: profile.to_owned().into(),
                profile_name: String::new(),
                user: "uid:1".to_owned(),
                home: PathBuf::new(),
                shown_home: String::new(),
            };
            assert_eq!(session_id(&identity, request).to_string(), name);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn the_state_file_is_written_each_minute() {
        let folder = tempfile::tempdir().unwrap();
        let gateway = gateway(folder.path()).await;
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

    /// `interruptible_backoff_sleep` in Hermes: a pause is a sign of life, so a restart waits for the turn.
    #[tokio::test(start_paused = true)]
    async fn a_turn_that_waits_for_the_network_does_not_hang() {
        let folder = tempfile::tempdir().unwrap();
        let settings =
            "model: {provider: custom, default: small, base_url: 'http://127.0.0.1:1/v1'}";
        std::fs::write(folder.path().join("config.yaml"), settings).unwrap();
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let read = |request: Value| Request::read(&request.to_string()).unwrap();
        let create = read(json!({"method": "session.create", "params": {"request_id": "1"}}));
        let session = client.create(&create).await.unwrap();
        session.watch(&client.outbox).await.unwrap();
        let question = json!({"session_id": session.id(), "input_id": "a", "text": "Hello?"});
        client
            .submit(&read(
                json!({"method": "prompt.submit", "params": question}),
            ))
            .await
            .unwrap();
        let work = tokio::spawn(Arc::clone(&session).work(Arc::clone(&gateway.llm)));
        for _ in 0..60 {
            tokio::time::sleep(Duration::from_secs(10)).await;
            assert!(session.has_work(|silence| silence > Duration::from_secs(40)));
            assert!(session.running_for().is_some());
        }
        work.abort();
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
        let submit_json = json!({"method": "prompt.submit", "params": {
            "session_id": snapshot["session_id"], "input_id": "a", "text": "Hello?",
        }})
        .to_string();
        let (session, receipt) = client
            .submit(&Request::read(&submit_json).unwrap())
            .await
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

    /// `test_queued_work_clients_adapters_and_cron_each_keep_it_up` in `tests/gateway/test_unmanaged_idle_exit.py` of
    /// Hermes. This gateway has no messaging platforms and no cron jobs, so these parts are not here.
    #[tokio::test(start_paused = true)]
    async fn work_clients_and_tickets_each_keep_the_gateway_up() {
        let folder = tempfile::tempdir().unwrap();
        let gateway = gateway(folder.path()).await;
        let is_idle = async |window| {
            let idle = gateway.idle(Some(window));
            tokio::time::timeout(window + Duration::from_secs(1), idle)
                .await
                .is_ok()
        };
        let window = Duration::from_millis(200);
        assert!(is_idle(window).await);
        let work = gateway.turns.token();
        assert!(!is_idle(window).await);
        drop(work);
        let client = gateway.connections.token();
        assert!(!is_idle(window).await);
        drop(client);
        let ticket = gateway.tickets.issue().unwrap();
        assert!(!is_idle(window).await);
        assert!(gateway.tickets.redeem(&ticket));
        assert!(is_idle(window).await);
        let window = Duration::from_secs(60);
        assert!(is_idle(window).await);
        let activity = async {
            tokio::time::sleep(window / 2).await;
            gateway.used.notify_one();
        };
        let (is_idle, ()) = tokio::join!(is_idle(window), activity);
        assert!(!is_idle);
    }

    /// Asks a question in a new chat, and returns the chat and the name of the message.
    async fn ask_in_a_new_chat(client: &Client) -> (Arc<Session>, AdmissionId) {
        let read = |request: Value| Request::read(&request.to_string()).unwrap();
        let create = read(json!({"method": "session.create", "params": {"request_id": "1"}}));
        let session = client.create(&create).await.unwrap();
        session.watch(&client.outbox).await.unwrap();
        let question = json!({"session_id": session.id(), "input_id": "a", "text": "Hello?"});
        let submit = read(json!({"method": "prompt.submit", "params": question}));
        let (_, receipt) = client.submit(&submit).await.unwrap();
        let mut receipt: Value = serde_json::from_str(receipt.get()).unwrap();
        let admission = serde_json::from_value(receipt["admission_id"].take()).unwrap();
        (session, admission)
    }

    fn receipt(session: &Session, admission: &AdmissionId) -> Value {
        let receipt = session.receipt_of(admission, true).unwrap();
        serde_json::from_str(receipt.get()).unwrap()
    }

    /// The `state.db` of a gateway that refuses each change of one column of its chats. The log of this thread goes
    /// into a file beside it.
    ///
    /// A thread without a log turns a line off for all threads, if it comes there first. No other test comes to the
    /// lines about a file that refuses a turn.
    struct RefusingFile {
        folder: TempDir,
        file: Connection,
        _log: DefaultGuard,
    }

    impl RefusingFile {
        fn new(folder: TempDir) -> Self {
            let log = File::create(folder.path().join("log")).unwrap();
            let log = tracing_subscriber::fmt()
                .with_max_level(LevelFilter::DEBUG)
                .without_time()
                .with_ansi(false)
                .with_writer(log)
                .finish();
            Self {
                file: Connection::open(folder.path().join("state.db")).unwrap(),
                folder,
                _log: tracing::subscriber::set_default(log),
            }
        }

        fn refuse(&self, column: &str, text: &str) {
            let trigger = format!(
                "CREATE TRIGGER refusal BEFORE UPDATE OF {column} ON sessions
                 BEGIN SELECT RAISE(ABORT, '{text}'); END"
            );
            self.file.execute_batch(&trigger).unwrap();
        }

        fn accept(&self) {
            self.file.execute_batch("DROP TRIGGER refusal").unwrap();
        }

        fn log(&self) -> String {
            std::fs::read_to_string(self.folder.path().join("log")).unwrap()
        }
    }

    /// Asks a question while the disk is too full for a change of this column. The disk has space again during the first
    /// pause of 30 seconds. Returns the level and the pause of each line with this target, and how long the turn took.
    async fn ask_with_a_full_disk(
        column: &str,
        target: &str,
    ) -> (Vec<(String, Option<f64>)>, Duration) {
        let folder = tempfile::tempdir().unwrap();
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let (session, admission) = ask_in_a_new_chat(&client).await;
        let disk = RefusingFile::new(folder);
        disk.refuse(column, "database or disk is full");
        let start = tokio::time::Instant::now();
        let is_free = async {
            while !disk.log().contains("retrying in 30") {
                tokio::time::sleep(Duration::from_secs(1)).await;
            }
            disk.accept();
        };
        // The chat has no model, so its turn ends as soon as the file takes it.
        let work = Arc::clone(&session).work(Arc::clone(&gateway.llm));
        let turn = async { tokio::join!(work, is_free) };
        tokio::time::timeout(Duration::from_mins(5), turn)
            .await
            .unwrap();
        assert_eq!(receipt(&session, &admission)["status"], "terminal");
        let log = disk.log();
        let lines = log.lines().filter_map(|line| {
            let (level, text) = line.split_once(target)?;
            let pause = text.split_once("retrying in ");
            let pause = pause.map(|(_, pause)| pause.split_once('s').unwrap().0.parse().unwrap());
            Some((level.trim().to_owned(), pause))
        });
        (lines.collect(), start.elapsed())
    }

    fn warning(pause: Option<f64>) -> (String, Option<f64>) {
        ("WARN".to_owned(), pause)
    }

    fn debug(pause: f64) -> (String, Option<f64>) {
        ("DEBUG".to_owned(), Some(pause))
    }

    /// `test_claim_retry_backs_off_on_a_full_disk_and_warns_once` in `tests/gateway/test_disk_full_backoff.py` of Hermes.
    #[tokio::test(start_paused = true)]
    async fn a_turn_that_cannot_start_on_a_full_disk_waits_longer_each_time_and_warns_once() {
        let (lines, time) =
            ask_with_a_full_disk("runtime_generation", "gateway.session_authority: ").await;
        let [first, rest @ ..] = &lines[..] else {
            panic!("no line");
        };
        assert_eq!(*first, warning(Some(2.0)));
        assert_eq!(rest, [4.0, 8.0, 16.0, 30.0].map(debug));
        assert_eq!(time.as_secs(), 2 + 4 + 8 + 16 + 30);
    }

    /// `test_recover_failed_settlement_backs_off_to_the_cap_and_warns_once` in `tests/gateway/test_disk_full_backoff.py`
    /// of Hermes. The two tries before it are here too.
    #[tokio::test(start_paused = true)]
    async fn a_turn_that_cannot_end_on_a_full_disk_waits_longer_each_time_and_warns_once() {
        let target = "gateway.session_settlement_recovery: ";
        let (lines, time) = ask_with_a_full_disk("runtime_revision", target).await;
        let (tries, recovery) = lines.split_at(2);
        assert_eq!(tries, [0.5, 2.0].map(|pause| warning(Some(pause))));
        let [first, rest @ ..] = recovery else {
            panic!("no line");
        };
        assert_eq!(*first, warning(None));
        // The first pause has no line.
        assert_eq!(rest, [4.0, 8.0, 16.0, 30.0].map(debug));
        assert_eq!(
            time.as_millis(),
            500 + 2_000 + (2 + 4 + 8 + 16 + 30) * 1_000
        );
    }

    /// `test_storage_lock_during_claim_retries_in_place_and_keeps_waiters` in
    /// `tests/gateway/test_session_authority_cancel_settlement.py` of Hermes. A change waits 20 seconds for a locked file,
    /// and no test can make that shorter. So the file refuses the change at once here.
    #[tokio::test]
    async fn a_turn_that_cannot_start_is_tried_again_in_place_and_keeps_its_question() {
        let (endpoint, requests, server) = model().await;
        let folder = tempfile::tempdir().unwrap();
        let settings = format!(
            "model: {{provider: custom, default: small, base_url: '{endpoint}/a/v1', api_key: a}}"
        );
        std::fs::write(folder.path().join("config.yaml"), settings).unwrap();
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let (session, admission) = ask_in_a_new_chat(&client).await;
        let waited = Duration::from_secs(20);
        assert!(StorageError::from(StoreError::WriteLocked { waited }).can_pass());
        let file = RefusingFile::new(folder);
        file.refuse("runtime_generation", "database is locked");
        let work = tokio::spawn(Arc::clone(&session).work(Arc::clone(&gateway.llm)));
        let is_deferred_twice = async {
            while file.log().matches("claim deferred by storage").count() < 2 {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        };
        tokio::time::timeout(Duration::from_secs(20), is_deferred_twice)
            .await
            .unwrap();
        assert!(!work.is_finished());
        assert_ne!(receipt(&session, &admission)["status"], "terminal");
        file.accept();
        tokio::time::timeout(Duration::from_secs(10), work)
            .await
            .unwrap()
            .unwrap();
        assert_eq!(requests.lock().unwrap().len(), 1);
        let end = receipt(&session, &admission);
        assert_eq!([&end["status"], &end["outcome"]], ["terminal", "completed"]);
        assert_eq!(end["result"]["final_response"], "Winner.");
        server.abort();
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
        let first_request = Request::read(&first_json).unwrap();
        let second_request = Request::read(&second_json).unwrap();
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
