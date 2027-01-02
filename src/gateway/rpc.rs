//! The requests of a connected client: JSON-RPC 2.0, with the method names of Hermes.

use std::{collections::HashMap, ops::ControlFlow, path::Path, sync::Arc};

use axum::extract::ws::Utf8Bytes;
use ferrmes_approval::{PromptAnswer, PromptRefusal};
use ferrmes_channels::is_profile_name;
use ferrmes_storage::{NewReceipt, Store, iso_local, str_repr};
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
    agent::Start,
    config::{ConfigError, present},
    home::{DEFAULT_PROFILE, named_profile},
    home_of_the_person,
    ids::{AdmissionId, Generation, SessionId, SubscriptionId, random_hex},
    outbox::Outbox,
    session::{self, About, MessageOptions, NewMessage, Part, Session, TurnAdmission, YoloChange},
    settings_reads::Moment,
    stopping::whole_number,
    storage::StorageError,
    text::WireText,
    unix_seconds,
    wire::Source,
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
    /// The chat cannot have the tools that the client asked for. The text says why.
    #[error("invalid_params")]
    WrongToolsets(String),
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
    /// The saved chat belongs to another person.
    #[error("permission_denied")]
    NotTheOwner,
    #[error("stale_generation")]
    StaleGeneration,
    #[error("storage_unavailable")]
    Storage(#[source] StorageError),
    /// The file works, but this chat in it does not fit, or it changes too fast for a look at it.
    #[error("storage_unavailable")]
    Unavailable,
    /// The gateway is stopping, so it takes no new chat and no new message.
    #[error("runtime_draining")]
    Draining,
    /// The answer to a question about a permission does not count.
    #[error(transparent)]
    Prompt(#[from] PromptRefusal),
    /// The chat has no such command. The text says what the person can do.
    #[error("unsupported_command")]
    UnsupportedCommand(Option<String>),
    /// The command takes no files.
    #[error("invalid_params")]
    TakesNoFiles(&'static str),
    /// Hermes changes the model of a chat only with another request.
    #[error("use_session_mutation_model")]
    ModelIsNoSetting,
    /// The client named another profile than the one of this gateway.
    #[error("profile_mismatch")]
    WrongProfile,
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
            Self::Prompt(refusal) => return refusal.to_error(),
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
            Self::WrongToolsets(why) => {
                data["field"] = "toolsets".into();
                data["detail"] = why.as_str().into();
            }
            Self::UnsupportedCommand(Some(hint)) => data["detail"] = hint.as_str().into(),
            Self::TakesNoFiles(command) => {
                data["field"] = "attachments".into();
                data["detail"] = format!("/{command} does not take attachments").into();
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
    result: Option<Box<RawValue>>,
    error: Option<Box<RawValue>>,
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
            result: parts.remove("result"),
            error: parts.remove("error"),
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
    /// The groups of tools for the chat, in place of those of the settings.
    toolsets: Option<Value>,
    /// The person allows the hooks in their settings.
    accept_hooks: Option<Value>,
}

/// The options of a new chat that this gateway follows. The client refuses all others.
const CREATE_PARAMETERS: [&str; 7] = [
    "accept_hooks",
    "cwd",
    "model",
    "request_id",
    "row_cwd",
    "source",
    "toolsets",
];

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

/// The number of a turn as the client sent it. An answer counts only with a whole number.
#[derive(Deserialize)]
#[serde(try_from = "Value")]
struct TurnNumberAsSent(Value);

impl TryFrom<Value> for TurnNumberAsSent {
    type Error = &'static str;

    fn try_from(value: Value) -> Result<Self, Self::Error> {
        TurnNumber::try_from(value.clone()).map(|_| Self(value))
    }
}

/// The answer to a question about a permission. All of it must be there.
#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct PermissionParams {
    #[serde(deserialize_with = "present")]
    session_id: Option<SessionId>,
    #[serde(deserialize_with = "present")]
    execution_generation: Option<TurnNumberAsSent>,
    #[serde(deserialize_with = "present")]
    prompt_id: Option<String>,
    #[serde(deserialize_with = "present")]
    choice: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct CommandParams {
    #[serde(rename = "session_id")]
    _session_id: String,
    #[serde(rename = "profile")]
    _profile: String,
    command: String,
    #[serde(rename = "ask_owner")]
    _ask_owner: String,
    attachments: Value,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct GetParams {
    #[serde(rename = "profile")]
    _profile: Option<String>,
    key: Option<String>,
    #[serde(rename = "cwd")]
    _cwd: Option<String>,
    #[serde(rename = "session_id")]
    _session_id: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct SetParams {
    #[serde(rename = "profile")]
    _profile: Option<String>,
    #[serde(rename = "session_id")]
    _session_id: Option<String>,
    key: Option<String>,
    value: Value,
    #[serde(rename = "confirm_expensive_model")]
    _confirm_expensive_model: Option<bool>,
    scope: Value,
}

/// Reads the value for `yolo` as Python writes it in a text.
fn yolo_change(value: &Value) -> Result<YoloChange, Refusal> {
    let word = match value {
        Value::Null => return Ok(YoloChange::Switch),
        Value::String(word) => word.trim().to_lowercase(),
        Value::Bool(_) | Value::Number(_) => value.to_string(),
        Value::Array(_) | Value::Object(_) => return Err(Refusal::InvalidValues),
    };
    match word.as_str() {
        "1" | "on" | "true" => Ok(YoloChange::To(true)),
        "0" | "off" | "false" => Ok(YoloChange::To(false)),
        _ => Err(Refusal::InvalidValues),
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
struct DiscardParams {
    #[serde(deserialize_with = "name")]
    session_id: SessionId,
    #[serde(deserialize_with = "name")]
    admission_id: AdmissionId,
    #[serde(deserialize_with = "present")]
    execution_generation: Option<TurnNumberAsSent>,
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
    /// Per-turn reply surface (`cli`, `tui`, `desktop`, `acp`, `hud`, `voice-live`).
    surface: Option<String>,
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
            "type": "gateway.ready", "payload": {"session_authority": true, "reply_surface": true},
        }});
        self.outbox.answer(ready.to_string().into());
    }

    /// Delivers a viewer's JSON-RPC response frame (`srq-*`) to the session that sent the question.
    pub(super) fn answer_question(&self, request: &Request) {
        let Some(id) = request
            .id
            .as_deref()
            .and_then(|raw| serde_json::from_str::<String>(raw.get()).ok())
        else {
            return;
        };
        let error_code = request
            .error
            .as_deref()
            .and_then(|raw| serde_json::from_str::<Value>(raw.get()).ok())
            .and_then(|err| err.get("code").and_then(Value::as_i64));
        let value = if request.error.is_some() {
            String::new()
        } else {
            request
                .result
                .as_deref()
                .and_then(|raw| serde_json::from_str::<Value>(raw.get()).ok())
                .and_then(|res| res.get("value").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_default()
        };
        for session in self.gateway.sessions() {
            if session.is_watched_by(&self.outbox)
                && session.answer_sudo(&self.outbox, &id, value.clone(), error_code)
            {
                return;
            }
        }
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
                    self.work(session);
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

    fn work(&self, session: Arc<Session>) {
        let llm = Arc::clone(&self.gateway.llm);
        self.gateway.turns.spawn(session.work(llm));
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
                "{method} storage failure for profile={profile} session_id={chat}: {}",
                problem.log_message(),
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
            Refusal::InvalidValue { .. }
            | Refusal::UnsupportedCommand(Some(_))
            | Refusal::TakesNoFiles(_)
            | Refusal::Prompt(PromptRefusal { field: Some(_), .. })
            | Refusal::WrongToolsets(_)
            | Refusal::ChangedRequest(_) => {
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
                self.describe().await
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
                {
                    return Err(Refusal::InvalidValues);
                }
                let next = params.new_chat()?;
                if next.as_ref().is_some_and(|new| !is_watching(new)) {
                    return Err(Refusal::InvalidValues);
                }
                let DetachParams {
                    session_id,
                    subscription_id,
                    end_reason,
                    ..
                } = params;
                let session = self.gateway.session(&session_id).ok();
                let session =
                    session.filter(|session| session.leave(&self.outbox, &subscription_id));
                let detached = session.is_some();
                if let Some((session, reason)) = session.zip(end_reason.as_str())
                    && session.close(reason, next.as_ref()).await
                {
                    self.work(session);
                }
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
            "approval.respond" => self.respond(request).await,
            "slash.exec" => self.run_command(request).await,
            "command.observe" => self.observe_command(request).await,
            "config.get" => self.read_setting(request).await,
            "config.set" => self.change_setting(request).await,
            "session.context_breakdown" => self.context_page(request).await,
            "prompt.receipt" => {
                let params: ReceiptParams = request.params(&["session_id", "admission_id"])?;
                self.gateway
                    .open_session(&params.session_id)
                    .await?
                    .receipt_for_client(&params.admission_id, params.include_result == true)
                    .await
            }
            "prompt.resolve_unknown" => {
                let names = ["session_id", "admission_id", "execution_generation"];
                let params: DiscardParams = request.params(&names)?;
                let session = self.gateway.open_session(&params.session_id).await?;
                let generation = params.execution_generation;
                let generation = generation.and_then(|TurnNumberAsSent(number)| number.as_i64());
                let receipt = session.discard(&params.admission_id, generation.map(Into::into));
                let receipt = receipt.await?;
                self.work(session);
                Ok(receipt)
            }
            method => {
                // Parameters that are no object come first.
                let _: Map<String, Value> = request.params(&[])?;
                Err(Refusal::UnknownMethod(method.to_owned()))
            }
        }
    }

    async fn respond(&self, request: &Request) -> Answer {
        let PermissionParams {
            session_id: Some(session_id),
            execution_generation: Some(TurnNumberAsSent(generation)),
            prompt_id: Some(prompt_id),
            choice: Some(choice),
        } = request.params(&[])?
        else {
            return Err(Refusal::InvalidValues);
        };
        let session = self.gateway.open_session(&session_id).await?;
        let answer = PromptAnswer {
            execution_generation: &generation,
            prompt_id: &prompt_id.into(),
            choice: &choice.into(),
        };
        session.respond(&self.outbox, answer).await
    }

    async fn run_command(&self, request: &Request) -> Answer {
        let given: Map<String, Value> = request.params(&[])?;
        let text = |name| given.get(name).and_then(Value::as_str).unwrap_or_default();
        let profile = text("profile");
        if !profile.is_empty() && !is_profile_of(profile, &self.gateway.identity.home) {
            return Err(Refusal::WrongProfile);
        }
        let id = SessionId::from(text("session_id").to_owned());
        let session = self.gateway.open_session(&id).await?;
        let params = request.params(&[]).map_err(|_| Refusal::InvalidValues)?;
        let CommandParams {
            command,
            attachments,
            ..
        } = params;
        session.run_command(&command, !attachments.is_null()).await
    }

    async fn observe_command(&self, request: &Request) -> Answer {
        let given: Map<String, Value> = request.params(&[])?;
        let allowed = ["session_id", "profile", "name", "arg"];
        if given.keys().any(|key| !allowed.contains(&key.as_str()))
            || given
                .values()
                .any(|value| !value.is_null() && !value.is_string())
        {
            return Err(Refusal::InvalidValues);
        }
        let text = |name| given.get(name).and_then(Value::as_str).unwrap_or_default();
        let profile = text("profile");
        if !profile.is_empty() && !is_profile_of(profile, &self.gateway.identity.home) {
            return Err(Refusal::WrongProfile);
        }
        let session_id = text("session_id");
        if session_id.is_empty() {
            return Err(Refusal::InvalidValues);
        }
        let id = SessionId::from(session_id.to_owned());
        let session = self.gateway.open_session(&id).await?;
        let raw_name = text("name").trim().trim_start_matches('/');
        if raw_name.is_empty() || raw_name.split_whitespace().count() != 1 {
            return Err(Refusal::InvalidValues);
        }
        let Some(canonical) = super::plugin_hooks::resolve_canonical_command(raw_name) else {
            return Err(Refusal::UnsupportedCommand(None));
        };
        let is_escape = matches!(canonical, "stop" | "approve" | "deny");
        let queued = if is_escape && session.is_running() {
            false
        } else {
            super::plugin_hooks::queue_local_pre_command(
                &self.gateway.identity.home,
                session_id,
                canonical,
                &raw_name.to_ascii_lowercase(),
                text("arg"),
            )
            .is_some()
        };
        Ok(to_raw_value(&json!({ "queued": queued }))?)
    }

    async fn read_setting(&self, request: &Request) -> Answer {
        let GetParams { key, .. } = request.params(&[])?;
        match key.ok_or(Refusal::InvalidValues)?.as_str() {
            "yolo" => {
                let given = request.params(&[])?;
                self.chat_of_setting(&given, &["session_id", "profile", "key"])
                    .await?
                    .yolo_setting(None)
                    .await
            }
            // ferrmes does not have the others yet (ferrmes-l3j).
            _ => Err(Refusal::UnknownMethod(request.method.clone())),
        }
    }

    async fn change_setting(&self, request: &Request) -> Answer {
        let SetParams {
            key, value, scope, ..
        } = request.params(&[])?;
        match key.ok_or(Refusal::InvalidValues)?.as_str() {
            "model" => Err(Refusal::ModelIsNoSetting),
            // The switch for all chats.
            "yolo" if scope == "global" => Err(Refusal::UnknownMethod(request.method.clone())),
            "yolo" => {
                let given = request.params(&[])?;
                let known = ["session_id", "profile", "key", "value"];
                let change = yolo_change(&value)?;
                self.chat_of_setting(&given, &known)
                    .await?
                    .yolo_setting(Some(change))
                    .await
            }
            // ferrmes does not have the others yet (ferrmes-l3j).
            _ => Err(Refusal::UnknownMethod(request.method.clone())),
        }
    }

    async fn context_page(&self, request: &Request) -> Answer {
        let given = request.params(&[])?;
        let session = self.chat_of_setting(&given, &["session_id", "profile"]);
        session.await?.context_page().await
    }

    /// The chat of a request that takes only the `known` parameters. The profile can be left out or be `null`.
    async fn chat_of_setting(
        &self,
        given: &Map<String, Value>,
        known: &[&str],
    ) -> Result<Arc<Session>, Refusal> {
        let id = given.get("session_id").and_then(Value::as_str);
        let id = id.filter(|id| !id.is_empty() && given.keys().all(|it| known.contains(&&**it)));
        let id = SessionId::from(id.ok_or(Refusal::InvalidValues)?.to_owned());
        let session = self.gateway.open_session(&id).await?;
        match given.get("profile") {
            None | Some(Value::Null) => Ok(session),
            Some(Value::String(name)) => (name.is_empty()
                || is_profile_of(name, &self.gateway.identity.home))
            .then_some(session)
            .ok_or(Refusal::WrongProfile),
            Some(_) => Err(Refusal::InvalidValues),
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

    async fn describe(&self) -> Answer {
        let identity = &self.gateway.identity;
        let home = identity.home.clone();
        let skin = tokio::task::spawn_blocking(move || {
            let effective = super::plugins::live_settings().all(&home);
            crate::brand::resolve_skin_for(&home, &effective)
        })
        .await
        .unwrap_or_else(|_| crate::brand::default_skin_json());
        Ok(to_raw_value(&json!({
            "instance_id": identity.instance_id,
            "profile_id": identity.profile_id,
            "authority_epoch": identity.epoch,
            "capabilities": [],
            "session_create": {
                "sources": [Source::Cli, Source::Oneshot],
                "parameters": CREATE_PARAMETERS,
            },
            "skin": skin,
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
        check_create(&params, &request).await?;
        let request_id = params.request_id.unwrap_or_else(random_hex);
        request.remove("request_id");
        request
            .entry("source")
            .or_insert(serde_json::to_value(Source::default())?);
        // Hermes checks this gate before it looks up a known chat (`session_local.py`).
        if self.gateway.drain.is_cancelled() {
            return Err(Refusal::Draining);
        }
        let identity = &self.gateway.identity;
        let id = session_id(identity, &request_id);
        // A known chat checks a changed request first, then the owner in the file.
        if let Ok(session) = self.gateway.session(&id) {
            session.check_request(&request)?;
            return Ok(ControlFlow::Break(
                self.gateway.open_saved_session(&id).await?,
            ));
        }
        match self.gateway.open_session(&id).await {
            Ok(session) => {
                session.check_request(&request)?;
                return Ok(ControlFlow::Break(session));
            }
            Err(Refusal::NotFound) => {}
            Err(refusal) => return Err(refusal),
        }
        if self.gateway.drain.is_cancelled() {
            return Err(Refusal::Draining);
        }
        let config = match self.gateway.read_settings().await {
            Ok(config) => config,
            Err(error) => {
                self.gateway.reads.at(Moment::NewChat).await;
                return Err(error.into());
            }
        };
        // The person sees a problem with the model server as the answer to the first message.
        let route = config
            .route(params.model.as_deref())
            .map_err(|error| error.to_string());
        let has_named_folder = params.cwd.is_some();
        // As in Hermes, a chat works in the folder of the person if the client names none.
        let cwd = params.cwd.or_else(home_of_the_person);
        let row_cwd = match params.row_cwd {
            Some(folder) => Some(folder).filter(|folder| !folder.is_empty()),
            None => cwd.clone(),
        };
        let saved_id: SavedId = id.to_string().try_into().map_err(|_| Refusal::NotFound)?;
        let source = params.source.name();
        // Also a pick that is `null` is a pick.
        let wanted = request.get("toolsets").cloned();
        let agent = self
            .gateway
            .chat_agent(
                saved_id.clone(),
                source,
                cwd.clone(),
                Start::New {
                    wanted,
                    toolsets: None,
                    has_named_folder,
                },
            )
            .await
            .map_err(Refusal::WrongToolsets)?;
        // Hooks do not run here yet (ferrmes-1ca.11), so nobody can allow them.
        if params.accept_hooks == Some(true.into()) && agent.has_hooks() {
            return Err(Refusal::WrongParams(vec!["accept_hooks".to_owned()]));
        }
        Ok(ControlFlow::Continue(NewChat {
            request,
            request_id,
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
                owner: identity.user.clone(),
                source: source.to_owned(),
                cwd,
                route,
                agent: Some(agent),
            },
        }))
    }

    /// Saves the chat. Another connection can make the same chat while this one reads the settings.
    async fn commit_create(&self, chat: NewChat) -> Result<Arc<Session>, Refusal> {
        let NewChat {
            request,
            request_id,
            row_cwd,
            mut about,
        } = chat;
        let _one_at_a_time = self.gateway.creates.lock().await;
        if self.gateway.drain.is_cancelled() {
            return Err(Refusal::Draining);
        }
        if let Ok(session) = self.gateway.session(&about.id) {
            session.check_request(&request)?;
            return self.gateway.open_saved_session(&about.id).await;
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
        let drain = self.gateway.drain.clone();
        let refused = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let flag = std::sync::Arc::clone(&refused);
        let receipt = creation_receipt(&about, &request_id)?;
        let create = move |store: &mut Store| {
            let new_receipt = NewReceipt {
                receipt: &receipt.receipt,
                route: &receipt.route,
                entry: &receipt.entry,
            };
            store.create_local_session(&session, started_at, Some(&new_receipt), || {
                let stop = drain.is_cancelled();
                if stop {
                    flag.store(true, std::sync::atomic::Ordering::Relaxed);
                }
                stop
            })
        };
        if !self.gateway.storage.write(create).await? {
            if refused.load(std::sync::atomic::Ordering::Relaxed) {
                return Err(Refusal::Draining);
            }
            return Err(Refusal::Unavailable);
        }
        about.request = session::Request::Known(request);
        let turns = Default::default();
        Ok(self.gateway.add_local_session(about, turns, Vec::new()))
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
        let surface = match params.surface {
            Some(ref s)
                if matches!(s.as_str(), "cli" | "tui" | "desktop" | "hud" | "voice-live") =>
            {
                Some(s.clone())
            }
            Some(_) => return Err(Refusal::InvalidValues),
            None => None,
        };
        let message = NewMessage {
            submission_id: submission_id.into(),
            text,
            text_for_model: api_text,
            options: MessageOptions {
                is_finite: params.finite,
                is_unattended: params.unattended,
                is_from_hermes: params.hermes_launched,
                takes_many_questions: params.clarify_batch,
                surface,
                admission: TurnAdmission::Local,
            },
        };
        let receipt = session.submit(&self.outbox, message).await?;
        Ok((session, receipt))
    }
}

/// Whether the person means the profile with this home (`profile_matches_home` in `hermes_cli/profiles.py`).
fn is_profile_of(name: &str, home: &Path) -> bool {
    let name = name.trim().to_lowercase();
    let root = named_profile(home).map_or(home, |(root, _)| root);
    let named = if name == DEFAULT_PROFILE {
        root.to_owned()
    } else if is_profile_name(&name) {
        root.join("profiles").join(name)
    } else {
        return false;
    };
    let real = |path: &Path| path.canonicalize().unwrap_or_else(|_| path.to_owned());
    real(&named) == real(home)
}

/// Whether each parameter of a new chat has a value that it can have.
async fn check_create(params: &CreateParams, request: &Map<String, Value>) -> Result<(), Refusal> {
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
    let is_choice = params.accept_hooks.as_ref().is_some_and(Value::is_boolean);
    check("accept_hooks", "must be a boolean", is_choice)?;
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
    )
}

/// A chat that is not in the file yet.
struct NewChat {
    request: Map<String, Value>,
    request_id: String,
    /// The folder for the list of the chats.
    row_cwd: Option<String>,
    about: About,
}

/// The open record, route key, and route entry written for a new local chat.
struct PreparedReceipt {
    receipt: String,
    route: String,
    entry: String,
}

/// The open record ferrmes keeps for a new local chat so a later open can enforce owner, origin,
/// route, and lineage checks. Migration is one-way (`ferrmes-mma.30`), so `policy` carries the
/// unfrozen marker rather than frozen Hermes settings, and only the choices of the client that the
/// settings do not give again.
fn creation_receipt(about: &About, request_id: &str) -> Result<PreparedReceipt, serde_json::Error> {
    let id = about.saved_id.to_string();
    let key = format!("agent:main:local:dm:{id}");
    let when = iso_local(about.part.started_at);
    let entry = new_entry(&key, &id, &when, &about.gateway.user);
    let profile_id = about.gateway.profile_id.to_string();
    let sorted_entry = sort_value(&entry);
    let mut policy = about
        .agent
        .as_ref()
        .map_or_else(Map::new, |agent| agent.launch().to_policy());
    policy.insert(super::UNFROZEN_POLICY_KEY.to_owned(), true.into());
    let receipt = json!({
        "profile_id": profile_id,
        "principal_id": about.gateway.user,
        "request_id": request_id,
        "session_id": id,
        "route": key,
        "entry": sorted_entry,
        "policy": policy,
    });
    Ok(PreparedReceipt {
        receipt: serde_json::to_string(&sort_value(&receipt))?,
        route: key,
        entry: serde_json::to_string(&sorted_entry)?,
    })
}

fn new_entry(key: &str, id: &str, when: &str, user: &str) -> Value {
    json!({
        "session_key": key,
        "session_id": id,
        "created_at": when,
        "updated_at": when,
        "display_name": null,
        "platform": "local",
        "chat_type": "dm",
        "metadata": {},
        "input_tokens": 0,
        "output_tokens": 0,
        "cache_read_tokens": 0,
        "cache_write_tokens": 0,
        "total_tokens": 0,
        "last_prompt_tokens": 0,
        "estimated_cost_usd": 0.0,
        "cost_status": "unknown",
        "expiry_finalized": false,
        "suspended": false,
        "resume_pending": false,
        "resume_reason": null,
        "yolo": false,
        "yolo_toggle": null,
        "last_resume_marked_at": null,
        "active_turn_token": null,
        "active_turn_started_at": null,
        "is_fresh_reset": false,
        "was_auto_reset": false,
        "auto_reset_reason": null,
        "reset_had_activity": false,
        "prev_session_id": null,
        "origin": {
            "platform": "local",
            "chat_id": id,
            "chat_name": null,
            "chat_type": "dm",
            "user_id": user,
            "user_name": null,
            "thread_id": null,
            "chat_topic": null,
        },
    })
}

fn sort_value(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut keys: Vec<_> = map.keys().cloned().collect();
            keys.sort();
            let mut sorted = Map::new();
            for key in keys {
                if let Some(item) = map.get(&key) {
                    sorted.insert(key, sort_value(item));
                }
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(sort_value).collect()),
        other => other.clone(),
    }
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
    SessionId::from(local_session_id(&profile, &identity.user, request_id))
}

/// `local-` plus the sha256 of the compact JSON array `[profile, user, request]`, as Hermes
/// `local_session_id`. `Json` writes letters that are not ASCII as Python does.
pub(super) fn local_session_id(profile_id: &str, user: &str, request_id: &str) -> String {
    let [profile, user, request] = [profile_id, user, request_id].map(Json::from);
    let origin = format!("[{profile},{user},{request}]");
    let digest = base16ct::lower::encode_string(&Sha256::digest(origin));
    format!("local-{digest}")
}

#[cfg(test)]
pub(super) mod tests {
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
        Ending, Identity, Patience,
        api_server::ApiTurns,
        chat_apps::Bots,
        home::{HomeSources, ProfileHome},
        ids::random_hex,
        llm::LlmClient,
        ownership::Ownership,
        settings_reads::SettingsReads,
        storage::Storage,
        tickets::Tickets,
    };

    pub(in crate::gateway) async fn gateway(path: &Path) -> Arc<Gateway> {
        let home = ProfileHome::open(HomeSources {
            profile: None,
            hermes_home: Some(path.to_owned()),
            user_home: None,
        })
        .unwrap();
        let state = home.path().join("state.db");
        let storage = Storage::open(state, StoreOptions::default()).await.unwrap();
        let llm = Arc::new(LlmClient::new().unwrap());
        Arc::new(Gateway {
            bots: Bots::with_a_mistake(path),
            bot_end: tokio::sync::SetOnce::new(),
            api: ApiTurns::default(),
            last_models: crate::gateway::last_models::LastModels::default(),
            identity: Arc::new(Identity {
                instance_id: random_hex().into(),
                epoch: 1.into(),
                profile_id: home.id().clone(),
                profile_name: home.name().to_owned(),
                user: "uid:1".to_owned(),
                home: PathBuf::new(),
                shown_home: String::new(),
            }),
            ownership: Ownership::claim(&home).unwrap(),
            reads: Arc::new(SettingsReads {
                home: home.path().to_owned(),
                env: Arc::default(),
                is_only_for_chats: false,
                has_idle_exit: false,
                window: None,
            }),
            home,
            is_only_for_chats: false,
            supervisor: None,
            host: String::new(),
            tickets: Tickets::default(),
            llm: Arc::clone(&llm),
            catalog: Arc::new(crate::gateway::catalog::Catalog::new(path, llm)),
            agent: Arc::new(crate::gateway::Agent::new(path).unwrap()),
            storage: Arc::new(storage),
            sessions: Mutex::new(HashMap::new()),
            local_since: std::sync::OnceLock::new(),
            creates: tokio::sync::Mutex::default(),
            connections: TaskTracker::new(),
            turns: TaskTracker::new(),
            turns_changed: Arc::default(),
            refused: Mutex::default(),
            used: Notify::new(),
            ending: std::sync::OnceLock::new(),
            runtime_ready: tokio::sync::SetOnce::new_with(Some(())),
            patience: Patience {
                drain: Duration::ZERO,
                programs: Duration::ZERO,
                restart_warning: Duration::ZERO,
                longest_silence: None,
            },
            drain: CancellationToken::new(),
            halt: Arc::default(),
            hang_up: CancellationToken::new(),
            loop_limits: None,
            active: Arc::new(crate::gateway::active_sessions::ActiveSessions::new(
                path, None,
            )),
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
                epoch: 1.into(),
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
        let (ready, _) = tokio::sync::oneshot::channel();
        let keeper = tokio::spawn(Arc::clone(&gateway).keep_the_state(ready));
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
    /// Hermes. This gateway has no cron jobs, so this part is not here. Its adapter is one with settings that nobody can
    /// read: `busy_reason` of Hermes takes each source that it cannot read for busy.
    #[tokio::test(start_paused = true)]
    async fn work_clients_and_tickets_each_keep_the_gateway_up() {
        let folder = tempfile::tempdir().unwrap();
        let mut gateway = gateway(folder.path()).await;
        let window = Duration::from_millis(200);
        let idle = tokio::time::timeout(window * 2, gateway.idle(Some(window))).await;
        assert!(idle.is_err());
        Arc::get_mut(&mut gateway).unwrap().is_only_for_chats = true;
        let is_idle = async |window| {
            let idle = gateway.idle(Some(window));
            tokio::time::timeout(window + Duration::from_secs(1), idle)
                .await
                .is_ok()
        };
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
        tokio::time::timeout(Duration::from_mins(5), Box::pin(turn))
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

    /// Asks a question that is too long for the model, so the chat starts again after the end of the turn. Hermes counts
    /// this start, but no turn runs any more when a client can see the end.
    #[tokio::test]
    async fn a_turn_ends_together_with_its_receipt_and_its_claim_after_the_new_start() {
        let too_large = || async {
            let error = r#"{"error": {"message": "maximum context length"}}"#;
            (axum::http::StatusCode::PAYLOAD_TOO_LARGE, error)
        };
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let server = axum::serve(listener, Router::new().fallback(too_large));
        let server = tokio::spawn(server.into_future());
        let folder = tempfile::tempdir().unwrap();
        let settings = format!(
            "model: {{provider: custom, default: small, base_url: 'http://{address}/v1', api_key: key-1}}"
        );
        std::fs::write(folder.path().join("config.yaml"), settings).unwrap();
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let (session, admission) = ask_in_a_new_chat(&client).await;
        let mut work = std::pin::pin!(Arc::clone(&session).work(Arc::clone(&gateway.llm)));
        let mut looks_after_the_end = 0;
        let work = std::future::poll_fn(|context| {
            let is_done = work.as_mut().poll(context);
            assert_eq!(session.has_claim(), is_done.is_pending());
            let has_ended = receipt(&session, &admission)["status"] == "terminal";
            assert!(!has_ended || session.running_for().is_none());
            looks_after_the_end += i32::from(has_ended);
            is_done
        });
        tokio::time::timeout(Duration::from_secs(20), work)
            .await
            .unwrap();
        assert!(looks_after_the_end > 1, "the chat did not start again");
        server.abort();
    }

    /// The first cases are from `test_managed_claims_participate_in_zero_and_nonzero_drain` in
    /// `tests/gateway/test_runtime_worker_shutdown.py` of Hermes. Hermes counts the wait for space at the end of a turn,
    /// and not the pause before the next try to start one.
    #[tokio::test(start_paused = true)]
    async fn a_stop_waits_for_the_end_of_a_turn_and_not_for_the_pause_before_it() {
        const WARNING: &str = "with 0 active agent(s), 0 in-flight cron job(s), 0 api_server run(s), and 0 deferred \
                               agent worker(s); interrupting remaining work.";
        let (start, end) = ("runtime_generation", "runtime_revision");
        let (nothing, minute) = (Duration::ZERO, Duration::from_mins(1));
        for (column, patience, has_space, warns) in [
            (end, nothing, false, true),
            (end, minute, false, true),
            (end, minute, true, false),
            (start, nothing, false, false),
            (start, minute, false, false),
        ] {
            let folder = tempfile::tempdir().unwrap();
            let mut gateway = gateway(folder.path()).await;
            Arc::get_mut(&mut gateway).unwrap().patience.drain = patience;
            let client = client(&gateway);
            let (session, _) = ask_in_a_new_chat(&client).await;
            let disk = RefusingFile::new(folder);
            disk.refuse(column, "database or disk is full");
            let work = Arc::clone(&session).work(Arc::clone(&gateway.llm));
            gateway.turns.spawn(work);
            let waits = async {
                while !disk.log().contains(" full; ") {
                    tokio::time::sleep(Duration::from_millis(10)).await;
                }
            };
            tokio::time::timeout(Duration::from_mins(5), waits)
                .await
                .unwrap();
            assert!(!gateway.turns.is_empty());
            if has_space {
                disk.accept();
            }
            let begin = tokio::time::Instant::now();
            gateway.stop(Ending::Signal, std::future::ready(())).await;
            assert!(gateway.turns.is_empty());
            let log = disk.log();
            assert_eq!(log.contains(WARNING), warns, "{log}");
            assert_eq!(
                log.contains("paused: runtime_draining"),
                column == start,
                "{log}"
            );
            assert_eq!(
                begin.elapsed() >= patience,
                warns || patience.is_zero(),
                "{log}"
            );
        }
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

    fn settings(folder: &Path) {
        let config = "model: {provider: custom, default: small, base_url: 'http://127.0.0.1:9/v1', api_key: a}";
        std::fs::write(folder.join("config.yaml"), config).unwrap();
    }

    fn read_request(request: &Value) -> Request {
        Request::read(&request.to_string()).unwrap()
    }

    /// Holds `state.db` so the next write waits, and releases it when dropped.
    struct HeldFile(Connection);

    impl HeldFile {
        fn begin(folder: &Path) -> Self {
            let file = Connection::open(folder.join("state.db")).unwrap();
            file.execute_batch("BEGIN IMMEDIATE").unwrap();
            Self(file)
        }

        fn release(self) {
            self.0.execute_batch("COMMIT").unwrap();
        }
    }

    /// Hermes queues a `prompt.submit` that is waiting on the writer when the stop begins, and the claim
    /// pauses it. Recorded in the gateway of Hermes v1.0.8: status `queued`, no generation, no message.
    #[tokio::test]
    async fn a_message_waiting_on_the_file_when_the_stop_begins_is_queued_and_no_turn_starts() {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "small"}
        }));
        let session = client.create(&create).await.unwrap();
        session.watch(&client.outbox).await.unwrap();
        let held = HeldFile::begin(folder.path());
        let submit = read_request(&json!({
            "method": "prompt.submit",
            "params": {"session_id": session.id(), "input_id": "1", "text": "waiting"}
        }));
        let pending = tokio::spawn({
            let gateway = Arc::clone(&gateway);
            async move { Client::new(gateway, client.outbox).submit(&submit).await }
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!pending.is_finished(), "the write did not wait");
        gateway.drain.cancel();
        held.release();
        let (found, receipt) = pending.await.unwrap().unwrap();
        let receipt: Value = serde_json::from_str(receipt.get()).unwrap();
        assert_eq!(receipt["status"], "queued");
        assert!(receipt["execution_generation"].is_null());
        let log = File::create(folder.path().join("log")).unwrap();
        let log = tracing_subscriber::fmt()
            .with_max_level(LevelFilter::WARN)
            .without_time()
            .with_ansi(false)
            .with_writer(log)
            .finish();
        let _guard = tracing::subscriber::set_default(log);
        Arc::clone(&found).work(Arc::clone(&gateway.llm)).await;
        let log = std::fs::read_to_string(folder.path().join("log")).unwrap();
        let chat = found.id();
        assert!(log.contains(&format!(
            "Session {chat} paused: runtime_draining at _require_admission_open:338"
        )));
        let admission = serde_json::from_value(receipt["admission_id"].clone()).unwrap();
        let again = found.receipt_of(&admission, false).unwrap();
        let again: Value = serde_json::from_str(again.get()).unwrap();
        assert_eq!(again["status"], "queued");
    }

    /// A restart that still waits for its turns has not cancelled the drain token, so a message is accepted.
    #[tokio::test]
    async fn a_message_during_a_restart_that_waits_for_its_turns_is_still_accepted() {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        gateway.ownership.drain();
        let client = client(&gateway);
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "small"}
        }));
        let session = client.create(&create).await.unwrap();
        session.watch(&client.outbox).await.unwrap();
        let submit = read_request(&json!({
            "method": "prompt.submit",
            "params": {"session_id": session.id(), "input_id": "1", "text": "during restart"}
        }));
        let (_, receipt) = client.submit(&submit).await.unwrap();
        let receipt: Value = serde_json::from_str(receipt.get()).unwrap();
        assert_eq!(receipt["status"], "queued");
        assert!(!gateway.drain.is_cancelled());
    }

    /// Hermes refuses `session.create` that is waiting on the writer when the stop begins, and inserts no chat.
    #[tokio::test]
    async fn a_session_create_that_waits_when_the_stop_begins_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let held = HeldFile::begin(folder.path());
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "held", "cwd": "/", "model": "small"}
        }));
        let pending = tokio::spawn({
            let gateway = Arc::clone(&gateway);
            async move {
                Client::new(gateway, Outbox::default())
                    .create(&create)
                    .await
            }
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(!pending.is_finished(), "the write did not wait");
        gateway.drain.cancel();
        held.release();
        let refused = pending.await.unwrap();
        assert!(matches!(refused, Err(Refusal::Draining)));
        let rows = Connection::open(folder.path().join("state.db"))
            .unwrap()
            .query_row("SELECT COUNT(*) FROM sessions", [], |row| {
                row.get::<_, i64>(0)
            })
            .unwrap();
        assert_eq!(rows, 0);
    }

    pub(in crate::gateway) async fn opened_chat(
        folder: &Path,
    ) -> (Arc<Gateway>, Client, Arc<Session>) {
        settings(folder);
        let gateway = gateway(folder).await;
        let client = client(&gateway);
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "small"}
        }));
        let session = client.create(&create).await.unwrap();
        (gateway, client, session)
    }

    fn delete_chat(folder: &Path, id: &str) {
        Connection::open(folder.join("state.db"))
            .unwrap()
            .execute("DELETE FROM sessions WHERE id = ?1", [id])
            .unwrap();
    }

    /// Hermes `test_a_delete_during_the_resume_prepare_answers_not_found`: a chat removed in the open's read window
    /// answers `not_found`.
    #[tokio::test]
    async fn a_chat_removed_between_the_open_and_the_read_answers_not_found() {
        let folder = tempfile::tempdir().unwrap();
        let (gateway, client, session) = opened_chat(folder.path()).await;
        let id = session.id().to_string();
        let path = folder.path().to_owned();
        session.during_read(move || delete_chat(&path, &id));
        let refused = session.watch(&client.outbox).await.unwrap_err();
        assert!(matches!(refused, Refusal::NotFound));
        assert_eq!(gateway.sessions().len(), 1);
    }

    /// A chat that was already gone answers `storage_unavailable` on `session.resume`.
    #[tokio::test]
    async fn a_chat_removed_before_the_open_answers_storage_unavailable() {
        let folder = tempfile::tempdir().unwrap();
        let (gateway, client, session) = opened_chat(folder.path()).await;
        let id = session.id().to_string();
        delete_chat(folder.path(), &id);
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": id}
        }));
        client.handle(&resume).await;
        let frames = client.outbox.take().await;
        let text = frames
            .iter()
            .map(|frame| frame.text.as_str())
            .collect::<String>();
        assert!(text.contains("storage_unavailable"), "{text}");
        let other = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "2", "cwd": "/", "model": "small"}
        }));
        let other = client.create(&other).await.unwrap();
        other.watch(&client.outbox).await.unwrap();
        assert_eq!(gateway.sessions().len(), 2);
    }

    /// Hermes `test_resume_joins_on_its_first_read_while_the_reply_streams_tokens`: parts of an answer do not
    /// make the open read again.
    #[tokio::test]
    async fn an_open_works_at_the_first_read_while_an_answer_comes_in_parts() {
        let folder = tempfile::tempdir().unwrap();
        let (_gateway, client, session) = opened_chat(folder.path()).await;
        let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = std::sync::Arc::clone(&reads);
        let live = std::sync::Arc::clone(&session);
        session.during_read(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            live.advance_answer_part();
        });
        session.watch(&client.outbox).await.unwrap();
        assert_eq!(reads.load(std::sync::atomic::Ordering::Relaxed), 1);
    }

    /// Hermes `test_a_durable_frame_during_the_read_makes_the_resume_read_again`.
    #[tokio::test]
    async fn an_event_during_the_read_makes_the_open_read_again() {
        let folder = tempfile::tempdir().unwrap();
        let (_gateway, client, session) = opened_chat(folder.path()).await;
        let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = std::sync::Arc::clone(&reads);
        let live = std::sync::Arc::clone(&session);
        session.during_read(move || {
            if count.fetch_add(1, std::sync::atomic::Ordering::Relaxed) == 0 {
                live.advance_durable();
            }
        });
        session.watch(&client.outbox).await.unwrap();
        assert_eq!(reads.load(std::sync::atomic::Ordering::Relaxed), 2);
    }

    /// Hermes `test_a_resume_overtaken_on_every_read_answers_storage_unavailable`: eight reads, then it gives up.
    #[tokio::test]
    async fn an_open_with_an_event_during_each_of_eight_reads_gives_storage_unavailable() {
        let folder = tempfile::tempdir().unwrap();
        let (_gateway, client, session) = opened_chat(folder.path()).await;
        let reads = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = std::sync::Arc::clone(&reads);
        let live = std::sync::Arc::clone(&session);
        session.during_read(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            live.advance_durable();
        });
        let refused = session.watch(&client.outbox).await.unwrap_err();
        assert!(matches!(refused, Refusal::Unavailable));
        assert_eq!(reads.load(std::sync::atomic::Ordering::Relaxed), 8);
    }

    /// Point 1 of ferrmes-7th.28. A second create with the same request returns the same chat. A changed
    /// request is refused before the owner check. The owner check then matches a resume.
    #[tokio::test]
    async fn a_known_chat_checks_a_changed_request_before_the_owner() {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let same = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "small"}
        }));
        let first = client.create(&same).await.unwrap();
        let second = client.create(&same).await.unwrap();
        assert_eq!(first.id(), second.id());
        Connection::open(folder.path().join("state.db"))
            .unwrap()
            .execute(
                "UPDATE sessions SET user_id = 'uid:77' WHERE id = ?1",
                [first.id().to_string()],
            )
            .unwrap();
        let changed = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "large"}
        }));
        let Err(refused) = client.create(&changed).await else {
            panic!("a changed request was accepted");
        };
        assert!(matches!(refused, Refusal::ChangedRequest(_)), "{refused}");
        let Err(refused) = client.create(&same).await else {
            panic!("an owner mismatch was accepted");
        };
        assert!(matches!(refused, Refusal::Unavailable), "{refused}");
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": first.id().to_string()}
        }));
        client.handle(&resume).await;
        let frames = client.outbox.take().await;
        let text = frames
            .iter()
            .map(|frame| frame.text.as_str())
            .collect::<String>();
        assert!(text.contains("storage_unavailable"), "{text}");
    }

    /// Point 8 of ferrmes-7th.28. Hermes logs the owner check once, on `gateway.session_local_recovery`.
    /// A chat that still fits its owner writes no such line.
    #[tokio::test]
    async fn a_chat_that_does_not_fit_its_owner_writes_the_hermes_warning_once() {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "small"}
        }));
        let session = client.create(&create).await.unwrap();
        let id = session.id().to_string();
        Connection::open(folder.path().join("state.db"))
            .unwrap()
            .execute(
                "UPDATE sessions SET user_id = 'other' WHERE id = ?1",
                [id.as_str()],
            )
            .unwrap();
        let log_path = folder.path().join("log");
        let log = tracing_subscriber::fmt()
            .with_max_level(LevelFilter::WARN)
            .without_time()
            .with_ansi(false)
            .with_writer(File::create(&log_path).unwrap())
            .finish();
        let _guard = tracing::subscriber::set_default(log);
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": id}
        }));
        client.handle(&resume).await;
        let line = format!(
            "WARN gateway.session_local_recovery: Local session {id} receipt refused: ValueError: stored identity mismatch at _checked_entry:160"
        );
        let text = std::fs::read_to_string(&log_path).unwrap();
        assert_eq!(text.matches(line.as_str()).count(), 1, "{text}");
        let other = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "2", "cwd": "/", "model": "small"}
        }));
        let other = client.create(&other).await.unwrap();
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": other.id().to_string()}
        }));
        client.handle(&resume).await;
        let text = std::fs::read_to_string(&log_path).unwrap();
        assert_eq!(text.matches("receipt refused").count(), 1, "{text}");
    }

    /// The other owner checks of Hermes, from the saved open record. Each names the check that failed.
    #[tokio::test]
    async fn a_saved_chat_refuses_the_other_mismatches() {
        let route = receipt_warning(
            "UPDATE state_meta SET value = json_set(value, '$.route', 'other') WHERE key LIKE 'gateway.local_policy.v1:%'",
        )
        .await;
        assert_eq!(
            route
                .matches("ValueError: route mismatch at _checked_entry:146")
                .count(),
            1,
            "{route}"
        );
        let entry = receipt_warning(
            "UPDATE state_meta SET value = json_set(value, '$.entry.origin.user_id', 'other') WHERE key LIKE 'gateway.local_policy.v1:%'",
        )
        .await;
        assert_eq!(
            entry
                .matches("ValueError: entry mismatch at _checked_entry:157")
                .count(),
            1,
            "{entry}"
        );
        let identity = receipt_warning(
            "UPDATE state_meta SET value = json_set(value, '$.request_id', 'tampered') WHERE key LIKE 'gateway.local_policy.v1:%'",
        )
        .await;
        assert_eq!(
            identity
                .matches("ValueError: identity mismatch at owned_receipt:175")
                .count(),
            1,
            "{identity}"
        );
        let missing =
            receipt_warning("DELETE FROM state_meta WHERE key LIKE 'gateway.local_policy.v1:%'")
                .await;
        assert_eq!(
            missing
                .matches("storage_unavailable at local_receipt:137")
                .count(),
            1,
            "{missing}"
        );
    }

    /// Opening a chat does not hide a prompt that never ran. Continuing an ended chat still does.
    #[tokio::test]
    async fn a_resumed_chat_keeps_a_prompt_that_never_ran() {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "small"}
        }));
        let session = client.create(&create).await.unwrap();
        let id = session.id().to_string();
        Connection::open(folder.path().join("state.db"))
            .unwrap()
            .execute(
                "INSERT INTO messages (session_id, role, content, timestamp, display_metadata, active)
                 VALUES (?1, 'user', 'never ran', 1, '{\"_queued_prompt\":1}', 1)",
                [id.as_str()],
            )
            .unwrap();
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": id}
        }));
        client.handle(&resume).await;
        let frames = client.outbox.take().await;
        let text = frames
            .iter()
            .map(|frame| frame.text.as_str())
            .collect::<String>();
        assert!(text.contains("never ran"), "{text}");
        let active = Connection::open(folder.path().join("state.db"))
            .unwrap()
            .query_row(
                "SELECT active FROM messages WHERE session_id = ?1",
                [id.as_str()],
                |row| row.get::<_, i64>(0),
            )
            .unwrap();
        assert_eq!(active, 1);
    }

    /// A new local chat saves its route entry (matching the Hermes `SessionEntry` shape) and
    /// unfrozen policy marker in `state_meta` and `gateway_routing`, and reopens cleanly on
    /// `session.resume`.
    #[tokio::test]
    async fn a_new_chat_saves_its_open_record_and_reopens() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../tests/gateway/hermes/receipt.json")).unwrap();
        let profile_id = fixture["profile_id"].as_str().unwrap();
        let session_id = fixture["session_id"].as_str().unwrap();
        let create_ts = fixture["create_timestamp"].as_str().unwrap();
        let about = About {
            id: SessionId::from(session_id.to_owned()),
            saved_id: SavedId::new(session_id).unwrap(),
            part: Part {
                id: SavedId::new(session_id).unwrap(),
                started_at: 1000.0,
            },
            request: session::Request::Known(Map::new()),
            gateway: Arc::new(Identity {
                instance_id: super::super::ids::InstanceId::from("inst".to_owned()),
                epoch: 1.into(),
                profile_name: "default".to_owned(),
                profile_id: super::super::ids::ProfileId::from(profile_id.to_owned()),
                user: "uid:1".to_owned(),
                home: PathBuf::from(profile_id),
                shown_home: profile_id.to_owned(),
            }),
            owner: "uid:1".to_owned(),
            source: "cli".to_owned(),
            cwd: Some("/".to_owned()),
            route: Err("unused".to_owned()),
            agent: None,
        };
        let prepared = creation_receipt(&about, "1").unwrap();
        let actual_ts = iso_local(1000.0);
        assert_eq!(
            prepared.entry.replace(&actual_ts, create_ts),
            fixture["create_gateway_routing"].as_str().unwrap()
        );
        let mut expected_receipt: Value =
            serde_json::from_str(fixture["create_state_meta"].as_str().unwrap()).unwrap();
        expected_receipt["policy"] = json!({ super::super::UNFROZEN_POLICY_KEY: true });
        let saved: Value =
            serde_json::from_str(&prepared.receipt.replace(&actual_ts, create_ts)).unwrap();
        assert_eq!(saved, expected_receipt);

        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "row_cwd": "/"}
        }));
        let id = client.create(&create).await.unwrap().id().to_string();
        let conn = Connection::open(folder.path().join("state.db")).unwrap();
        let raw: String = conn
            .query_row(
                "SELECT value FROM state_meta WHERE key = ?1",
                [format!("gateway.local_policy.v1:{id}")],
                |row| row.get(0),
            )
            .unwrap();
        let persisted: Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(
            persisted["policy"],
            json!({ super::super::UNFROZEN_POLICY_KEY: true })
        );
        let route_key = format!("agent:main:local:dm:{id}");
        let route_entry: String = conn
            .query_row(
                "SELECT entry_json FROM gateway_routing WHERE scope = '' AND session_key = ?1",
                [route_key],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&route_entry).unwrap(),
            persisted["entry"]
        );

        gateway.sessions.lock().unwrap().clear();
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": id}
        }));
        client.handle(&resume).await;
        let text: String = client
            .outbox
            .take()
            .await
            .iter()
            .map(|f| f.text.as_str())
            .collect();
        assert!(text.contains("\"message_count\":0"), "{text}");
        assert!(!text.contains("storage_unavailable"), "{text}");
    }

    /// A compressed chat (`end_reason = 'compression'`) answers `not_found` without logging a
    /// false `receipt refused` warning.
    #[tokio::test]
    async fn a_compressed_chat_answers_not_found_without_a_receipt_warning() {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        Connection::open(folder.path().join("state.db"))
            .unwrap()
            .execute(
                "INSERT INTO sessions (id, source, started_at, ended_at, end_reason, session_key, user_id, chat_id, chat_type)
                 VALUES ('shortened', 'local', 1, 2, 'compression', 'agent:main:local:dm:shortened', 'uid:1', 'shortened', 'dm')",
                [],
            )
            .unwrap();
        let log_path = folder.path().join("log");
        let log = tracing_subscriber::fmt()
            .with_max_level(LevelFilter::WARN)
            .without_time()
            .with_ansi(false)
            .with_writer(File::create(&log_path).unwrap())
            .finish();
        let _guard = tracing::subscriber::set_default(log);
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": "shortened"}
        }));
        client.handle(&resume).await;
        let frames = client.outbox.take().await;
        let text = frames
            .iter()
            .map(|frame| frame.text.as_str())
            .collect::<String>();
        assert!(text.contains("not_found"), "{text}");
        let log_text = std::fs::read_to_string(&log_path).unwrap();
        assert!(!log_text.contains("receipt refused"), "{log_text}");
    }

    /// A saved chat whose record names another person answers `permission_denied`.
    #[tokio::test]
    async fn a_chat_of_another_person_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "small"}
        }));
        client.create(&create).await.unwrap();
        let profile = gateway.identity.profile_id.to_string();
        let other = local_session_id(&profile, "uid:9", "other");
        let key = format!("agent:main:local:dm:{other}");
        let file = Connection::open(folder.path().join("state.db")).unwrap();
        let raw: String = file
            .query_row(
                "SELECT value FROM state_meta WHERE key LIKE 'gateway.local_policy.v1:%'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        let mut receipt: Value = serde_json::from_str(&raw).unwrap();
        receipt["principal_id"] = json!("uid:9");
        receipt["request_id"] = json!("other");
        receipt["session_id"] = json!(other);
        receipt["route"] = json!(key);
        receipt["entry"]["session_id"] = json!(other);
        receipt["entry"]["session_key"] = json!(key);
        receipt["entry"]["origin"]["chat_id"] = json!(other);
        receipt["entry"]["origin"]["user_id"] = json!("uid:9");
        file.execute(
            "INSERT INTO sessions (id, source, started_at, session_key, user_id, chat_id, chat_type)
             VALUES (?1, 'cli', 1, ?2, 'uid:9', ?1, 'dm')",
            (other.as_str(), key.as_str()),
        )
        .unwrap();
        file.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, ?2)",
            (
                format!("gateway.local_policy.v1:{other}"),
                receipt.to_string(),
            ),
        )
        .unwrap();
        file.execute(
            "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at) VALUES ('', ?1, ?2, 1)",
            (key.as_str(), receipt["entry"].to_string()),
        )
        .unwrap();
        drop(file);
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": other}
        }));
        client.handle(&resume).await;
        let frames = client.outbox.take().await;
        let text = frames
            .iter()
            .map(|frame| frame.text.as_str())
            .collect::<String>();
        assert!(text.contains("permission_denied"), "{text}");
        assert!(!text.contains("storage_unavailable"), "{text}");
    }

    /// A saved chat from an older Hermes whose owner is a login stamp (`basic:admin`) opens,
    /// answers a turn without overwriting the row's `user_id`, and reopens cleanly afterward.
    #[tokio::test]
    async fn a_chat_owned_by_a_legacy_login_reopens_after_an_answer() {
        let (endpoint, _requests, server) = model().await;
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(
            folder.path().join("config.yaml"),
            format!(
                "model: {{provider: custom, default: small, base_url: '{endpoint}/a/v1', api_key: a}}\n"
            ),
        )
        .unwrap();
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let profile = gateway.identity.profile_id.to_string();
        let sid = local_session_id(&profile, "basic:admin", "legacy-1");
        let key = format!("agent:main:local:dm:{sid}");
        let when = iso_local(1000.0);
        let entry = new_entry(&key, &sid, &when, "basic:admin");
        let receipt = json!({
            "profile_id": profile,
            "principal_id": "basic:admin",
            "request_id": "legacy-1",
            "session_id": sid,
            "route": key,
            "entry": entry,
            "policy": { super::super::UNFROZEN_POLICY_KEY: true },
        });
        let file = Connection::open(folder.path().join("state.db")).unwrap();
        file.execute(
            "INSERT INTO sessions (id, source, started_at, model, session_key, user_id, chat_id, chat_type)
             VALUES (?1, 'cli', 1000, 'small', ?2, 'basic:admin', ?1, 'dm')",
            (sid.as_str(), key.as_str()),
        )
        .unwrap();
        file.execute(
            "INSERT INTO state_meta (key, value) VALUES (?1, ?2)",
            (
                format!("gateway.local_policy.v1:{sid}"),
                receipt.to_string(),
            ),
        )
        .unwrap();
        file.execute(
            "INSERT INTO gateway_routing (scope, session_key, entry_json, updated_at) VALUES ('', ?1, ?2, 1000)",
            (key.as_str(), entry.to_string()),
        )
        .unwrap();
        drop(file);

        let session = gateway
            .open_saved_session(&SessionId::from(sid.clone()))
            .await
            .unwrap();
        ask(&client, &session, "small").await;

        // Drop in-memory session and reopen from state.db: row user_id must still be basic:admin.
        gateway.sessions.lock().unwrap().clear();
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": sid}
        }));
        client.handle(&resume).await;
        let text: String = client
            .outbox
            .take()
            .await
            .iter()
            .map(|f| f.text.as_str())
            .collect();
        server.abort();
        assert!(text.contains("\"message_count\":2"), "{text}");
        assert!(!text.contains("storage_unavailable"), "{text}");
    }

    async fn receipt_warning(sql: &str) -> String {
        let folder = tempfile::tempdir().unwrap();
        settings(folder.path());
        let gateway = gateway(folder.path()).await;
        let client = client(&gateway);
        let create = read_request(&json!({
            "method": "session.create",
            "params": {"request_id": "1", "cwd": "/", "model": "small"}
        }));
        let session = client.create(&create).await.unwrap();
        let id = session.id().to_string();
        Connection::open(folder.path().join("state.db"))
            .unwrap()
            .execute(sql, [])
            .unwrap();
        let log_path = folder.path().join("log");
        let log = tracing_subscriber::fmt()
            .with_max_level(LevelFilter::WARN)
            .without_time()
            .with_ansi(false)
            .with_writer(File::create(&log_path).unwrap())
            .finish();
        let _guard = tracing::subscriber::set_default(log);
        let resume = read_request(&json!({
            "method": "session.resume",
            "params": {"session_id": id}
        }));
        client.handle(&resume).await;
        std::fs::read_to_string(&log_path).unwrap()
    }
}
