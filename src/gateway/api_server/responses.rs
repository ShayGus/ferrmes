//! `/v1/responses`: a program sends its newest messages, and the server keeps the rest of the chat.
//!
//! Ported from `gateway/platforms/api_server_openai_routes.py` and `api_server_response_admissions.py` of Hermes Agent
//! v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

use axum::{http::StatusCode, response::Response};
use ferrmes_channels::{ApiCall, api_json, ascii_json, python_text};
use ferrmes_storage::{
    API_PRINCIPAL, AdmissionStatus, DatabaseSettings, is_compaction_summary, is_paraphrased_summary,
};
use ferrmes_tools::json_fmt::{json_loads, json_to_value, python_repr, sha256_hex};
use ferrmes_types::{Content, SessionId as SavedId};
use serde_json::{Map, Value, json};
use tokio::{runtime::Handle, sync::OnceCell, task::spawn_blocking};
use tracing::{debug, error, warn};
use uuid::Uuid;

use super::{
    Api, LOG, Place,
    chat::SESSION,
    crash, crash_by, lock,
    reply::{Kind, Refused, events, invalid_request, put_header, put_name},
    request::{field, has_sound, is_on, is_visible, normalized, read_body},
    response_store::{Ended, ItemIds, KEYED, Responses, Snapshot, durable_response_id, is_settled},
    runs::CONVERSATION,
    saved_header,
    turns::{Admitted, ApiRefusal, ApiResult, NewTurn, TurnSettings, drop_sounds_of_history, now},
};
use crate::gateway::{
    Gateway, config::Config, ids::random_hex, is_python_truthy, session::Wants, text::strip,
};

/// How many messages of the chat stay with `"truncation": "auto"` (`RESPONSES_AUTO_TRUNCATION_HISTORY_LIMIT`).
const MOST_MESSAGES: usize = 100;
/// The parts of a request that make it the same one.
const FINGERPRINT: [&str; 9] = [
    "input",
    "instructions",
    "previous_response_id",
    "conversation",
    "conversation_history",
    "model",
    "provider",
    "model_options",
    "tools",
];

/// `response_store.db` of one connection.
#[derive(Default)]
pub(super) struct ResponseFile {
    opened: OnceCell<Arc<Mutex<Responses>>>,
    /// One request with a key at a time, so that two of the same find one turn.
    naming: tokio::sync::Mutex<()>,
}

/// A request with an `Idempotency-Key`.
#[derive(Clone, Debug)]
pub(super) struct Key {
    /// The name of its record in `response_store.db`.
    pub(super) name: String,
    pub(super) fingerprint: String,
    /// The fingerprint together with the conversation that the caller declared.
    binding: String,
    /// The name of the request in `state.db`.
    request: String,
    /// The chat of the request, if the request names none.
    session: String,
}

impl Key {
    fn of(scope: &str, name: &str, body: &Map<String, Value>, conversation: Option<&str>) -> Self {
        let truncation = Some("truncation").filter(|truncation| !field(body, truncation).is_null());
        let parts = FINGERPRINT.into_iter().chain(truncation);
        let parts = parts.map(|name| (name.to_owned(), field(body, name).clone()));
        let fingerprint = sha256_hex(&python_repr(&Value::Object(parts.collect())));
        let binding = json!({"request": fingerprint, "declared_session_key": conversation});
        Self {
            name: format!("{KEYED}{scope}:{name}"),
            binding: sha256_hex(&python_repr(&binding)),
            fingerprint,
            request: format!("responses:{scope}:{name}"),
            session: format!("response-{}", sha256_hex(&format!("{scope}\0{name}"))),
        }
    }
}

/// The turn of a request.
enum Work {
    New(Box<NewTurn>),
    /// `state.db` has it already.
    Accepted(Box<Admitted>),
}

/// A request after its checks (`prepare_context`).
struct Prepared {
    session: String,
    question: Value,
    /// The chat before the question.
    history: Vec<Value>,
    instructions: Value,
    work: Work,
    /// The same request came before.
    is_replay: bool,
}

/// What a response says about its request, and what the file keeps with it.
pub(super) struct Asked {
    pub(super) id: String,
    created: i64,
    model: Value,
    question: Value,
    history: Vec<Value>,
    instructions: Value,
    /// The name of the chat.
    conversation: Option<String>,
    pub(super) is_saved: bool,
    session: String,
    pub(super) key: Option<Key>,
    pub(super) is_replay: bool,
}

/// `_response_status`
pub(super) fn status_of(result: &Map<String, Value>) -> &'static str {
    let is_set = |name: &str| is_python_truthy(field(result, name));
    if is_set("interrupted") {
        "cancelled"
    } else if is_set("failed") || is_set("error") {
        "failed"
    } else if result.get("completed") == Some(&Value::Bool(false)) {
        "incomplete"
    } else {
        "completed"
    }
}

/// `_responses_usage_payload`
pub(super) fn usage_of(usage: &Map<String, Value>) -> Value {
    let count = |name: &str| usage.get(name).cloned().unwrap_or_else(|| 0.into());
    json!({
        "input_tokens": count("input_tokens"), "output_tokens": count("output_tokens"),
        "total_tokens": count("total_tokens"),
    })
}

/// A part of a response that is a message (`_message_item`).
pub(super) fn message_item(text: &str) -> Value {
    json!({
        "type": "message", "role": "assistant", "content": [{"type": "output_text", "text": text}],
    })
}

/// The beginning of a long text, and how much is missing (`_cap_text`). `None`: the text is not longer than `most`.
pub(super) fn capped(text: &str, most: usize, keep: usize) -> Option<String> {
    let length = text.chars().count();
    let start = super::reply::first_characters(text, keep);
    (length > most).then(|| format!("{start}...[{} more chars]", length - keep))
}

/// Makes the long results and arguments of tools in a saved chat shorter (`_cap_history_tool_outputs`).
fn cap_tool_outputs(history: &mut [Value], most: usize) {
    if most == 0 {
        return;
    }
    for message in history {
        if message["role"] == "tool"
            && let Some(text) = message["content"]
                .as_str()
                .and_then(|text| capped(text, most, most))
        {
            message["content"] = text.into();
        }
        if message["role"] != "assistant" {
            continue;
        }
        let Some(calls) = message.get_mut("tool_calls").and_then(Value::as_array_mut) else {
            continue;
        };
        for call in calls {
            let arguments = call["function"]["arguments"].as_str();
            let Some(arguments) = arguments.filter(|text| text.chars().count() > most) else {
                continue;
            };
            let Ok(Value::Object(mut arguments)) = json_loads(arguments) else {
                continue;
            };
            for value in arguments.values_mut() {
                if let Some(text) = value.as_str().and_then(|text| capped(text, most, most)) {
                    *value = text.into();
                }
            }
            call["function"]["arguments"] = ascii_json(&arguments.into()).into();
        }
    }
}

/// Keeps the newest messages, and each summary of a chat that became shorter (`_auto_truncate_response_history`).
fn newest(history: Vec<Value>) -> Vec<Value> {
    if history.len() <= MOST_MESSAGES {
        return history;
    }
    // Only the model writes the summary again in its own words. With calls, its answer is part of the work.
    let is_echo = |message: &Value, content: &Content| {
        message["role"] == "assistant"
            && !is_python_truthy(&message["tool_calls"])
            && is_paraphrased_summary(content)
    };
    let is_summary = |message: &Value| {
        let content = Content::from(message["content"].clone());
        is_python_truthy(&message["_compressed_summary"])
            || is_compaction_summary(&content)
            || is_echo(message, &content)
    };
    let summaries: BTreeSet<usize> = (0..history.len())
        .filter(|place| is_summary(&history[*place]))
        .collect();
    let mut kept: BTreeSet<usize> = summaries.iter().copied().take(MOST_MESSAGES).collect();
    let others = (0..history.len()).rev();
    let others = others.filter(|place| !summaries.contains(place));
    kept.extend(others.take(MOST_MESSAGES - kept.len()));
    let history = history.into_iter().enumerate();
    history
        .filter(|(place, _)| kept.contains(place))
        .map(|(_, message)| message)
        .collect()
}

/// A part of the answer of the model before (`_is_reasoning_input_item`). Programs send it back.
fn is_thought(item: &Value) -> bool {
    item["type"] == "reasoning"
}

/// The value as `SQLite` compares it with a text.
pub(super) fn as_name(value: &Value) -> Result<String, Refused> {
    match value {
        Value::Bool(value) => Ok(u8::from(*value).to_string()),
        Value::Array(_) | Value::Object(_) => Err(crash()),
        other => Ok(python_text(other)),
    }
}

impl Asked {
    /// `envelope`
    pub(super) fn envelope(&self, status: &str) -> Value {
        json!({
            "id": self.id, "object": "response", "status": status, "created_at": self.created, "model": self.model,
        })
    }

    /// The chat with its question, without the sounds.
    pub(super) fn with_question(&self) -> Vec<Value> {
        let question = json!({"role": "user", "content": self.question});
        let mut history = Value::from([&self.history[..], &[question]].concat());
        drop_sounds_of_history(&mut history);
        match history {
            Value::Array(history) => history,
            _ => Vec::new(),
        }
    }

    /// The chat after the turn, for a later response (`_build_response_conversation_history`). The saved result has only
    /// the messages of its turn.
    pub(super) fn with_answer(
        &self,
        result: &Map<String, Value>,
        answer: &str,
        most: usize,
    ) -> Vec<Value> {
        let messages = field(result, "messages").as_array();
        let messages = messages.filter(|messages| !messages.is_empty());
        let mut history = match messages {
            Some(messages) if is_python_truthy(field(result, "_compressed")) => messages.clone(),
            messages => {
                let question = match field(result, "_turn_user_row") {
                    row @ Value::Object(_) => row.clone(),
                    _ => json!({"role": "user", "content": self.question}),
                };
                let answer = [json!({"role": "assistant", "content": answer})];
                let rest = messages.map_or(&answer[..], Vec::as_slice);
                [&self.history[..], &[question], rest].concat()
            }
        };
        cap_tool_outputs(&mut history, most);
        let mut history = Value::from(history);
        drop_sounds_of_history(&mut history);
        match history {
            Value::Array(history) => history,
            _ => Vec::new(),
        }
    }

    pub(super) fn snapshot(
        &self,
        response: &Value,
        history: &[Value],
        session: Option<&str>,
    ) -> Snapshot {
        let session = session.filter(|session| !session.is_empty());
        Snapshot {
            id: self.id.clone(),
            data: json!({
                "response": response, "conversation_history": history, "instructions": self.instructions,
                "session_id": session.unwrap_or(&self.session),
            }),
            conversation: self.conversation.clone(),
            is_replay: self.is_replay,
        }
    }
}

impl ResponseFile {
    /// The file with the settings of now.
    async fn open(&self, gateway: &Arc<Gateway>) -> Result<&Arc<Mutex<Responses>>, String> {
        let open = || async {
            let settings = gateway.read_settings().await;
            let home = gateway.home.path().to_owned();
            let settings = settings.map_or_else(
                |_| DatabaseSettings::unreadable(),
                |settings| Config::database(&settings, &home),
            );
            let (gateway, runtime) = (Arc::downgrade(gateway), Handle::current());
            let ended: Ended = Box::new(move |ids| {
                let gateway = gateway.upgrade()?;
                let read = gateway.storage.read(move |db| db.terminal_admissions(&ids));
                let ended = runtime.block_on(read);
                ended
                    .inspect_err(|problem| {
                        debug!(
                            target: LOG,
                            "Responses identity settlement skipped: the store is unreadable: {}", problem.log_message()
                        );
                    })
                    .ok()
            });
            let opened = spawn_blocking(move || Responses::open(&home, &settings, ended)).await;
            let opened = opened.map_err(|problem| problem.to_string())?;
            opened
                .map(|responses| Arc::new(Mutex::new(responses)))
                .map_err(|problem| problem.to_string())
        };
        self.opened.get_or_try_init(open).await
    }
}

impl Api {
    /// Opens `response_store.db`.
    pub(super) async fn open_responses(&self) -> Result<(), String> {
        self.runs.responses.open(&self.gateway).await.map(drop)
    }

    /// Works with `response_store.db`. No other work comes between the statements of `work`.
    pub(super) async fn unit<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Responses) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, String> {
        let responses = Arc::clone(self.runs.responses.open(&self.gateway).await?);
        let done = spawn_blocking(move || work(&lock(&responses))).await;
        let done = done.map_err(|problem| problem.to_string())?;
        done.map_err(|problem| problem.to_string())
    }

    /// The same for a request that ends when the file fails.
    async fn with_responses<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Responses) -> rusqlite::Result<T> + Send + 'static,
    ) -> Result<T, Refused> {
        self.unit(work).await.map_err(crash_by)
    }

    /// A saved response with its chat.
    pub(super) async fn saved_response(
        &self,
        id: &str,
    ) -> Result<Option<Map<String, Value>>, Refused> {
        let id = id.to_owned();
        self.with_responses(move |file| file.get(&id)).await
    }

    fn no_response(&self, id: &str) -> Refused {
        let message = format!("Response not found: {id}");
        self.refuse(StatusCode::NOT_FOUND, &message, Kind::default())
    }

    /// `GET /v1/responses/{response_id}`
    pub(super) async fn get_response(&self, id: &str) -> Result<Response, Refused> {
        let saved = self.saved_response(id).await?;
        let saved = saved.ok_or_else(|| self.no_response(id))?;
        let response = saved.get("response").ok_or_else(crash)?;
        Ok(api_json(StatusCode::OK, response))
    }

    /// `DELETE /v1/responses/{response_id}`
    pub(super) async fn delete_response(&self, id: &str) -> Result<Response, Refused> {
        let name = id.to_owned();
        if !self.with_responses(move |file| file.delete(&name)).await? {
            return Err(self.no_response(id));
        }
        let body = json!({"id": id, "object": "response", "deleted": true});
        Ok(api_json(StatusCode::OK, &body))
    }

    /// `POST /v1/responses`
    pub(super) async fn create_response(
        self: &Arc<Self>,
        mut call: ApiCall,
    ) -> Result<Response, Refused> {
        let place = self.take_place()?;
        Self::check_limit(&call)?;
        let caller = Self::conversation_key(&call)?;
        let body = read_body(&mut call).await;
        let body = body.ok_or_else(|| invalid_request("Invalid JSON in request body"))?;
        let Value::Object(body) = body else {
            return Err(crash());
        };
        if field(&body, "input").is_null() {
            return Err(self.bad_request("Missing 'input' field", ""));
        }
        let is_set = |name: &str| is_python_truthy(field(&body, name));
        let is_saved = is_on(field(&body, "store"), true);
        if is_set("conversation") && is_set("previous_response_id") {
            let message = "Cannot use both 'conversation' and 'previous_response_id'";
            return Err(self.bad_request(message, ""));
        }
        let streams = is_on(field(&body, "stream"), false);
        let scope = self.scope(&call);
        let name = saved_header(&call, "idempotency-key")?;
        let unsaved = saved_header(&call, CONVERSATION).err();
        drop(call);
        let key = (!name.is_empty()).then(|| Key::of(&scope, &name, &body, caller.as_deref()));
        if let Some(key) = &key
            && let Some(record) = self.record_of(key).await?
        {
            return Ok(if streams {
                replay_events(&record, place)
            } else {
                replay(&record)
            });
        }
        let named = (caller.as_deref(), unsaved);
        let prepared = self.prepare(&body, named, key.as_ref()).await?;
        let model = body.get("model").cloned();
        let model = model.unwrap_or_else(|| self.own_name().into());
        #[expect(clippy::cast_possible_truncation, reason = "whole seconds")]
        let (mut id, mut created, mut model) =
            (format!("resp_{}", &random_hex()[..28]), now() as i64, model);
        if let Some(key) = &key {
            id = durable_response_id(&key.name);
            let name = key.name.clone();
            (created, model) = self
                .with_responses(move |file| {
                    let created = file.request_created_at(&name)?;
                    Ok((
                        created.unwrap_or_default(),
                        file.request_model(&name, model)?,
                    ))
                })
                .await?;
        }
        let conversation = match field(&body, "conversation") {
            name if is_python_truthy(name) => Some(as_name(name)?),
            _ => None,
        };
        let asked = Asked {
            id,
            created,
            model,
            question: prepared.question,
            history: prepared.history,
            instructions: prepared.instructions,
            conversation,
            is_saved,
            session: prepared.session,
            key,
            is_replay: prepared.is_replay,
        };
        if !streams {
            return self.answer_response(asked, prepared.work, caller).await;
        }
        let (events, mut response) = events();
        let headers = headers_of(&asked.session, caller.as_deref());
        put_headers(&mut response, &headers);
        let api = Arc::clone(self);
        let (steps, seen) = tokio::sync::mpsc::unbounded_channel();
        let turn = tokio::spawn({
            let api = Arc::clone(self);
            async move {
                let end = match prepared.work {
                    Work::New(turn) => api.follow(*turn, None, &steps).await,
                    Work::Accepted(turn) => api.follow_admitted(*turn, None, &steps).await,
                };
                // The caller can be gone.
                end.is_some_and(|end| steps.send(super::turns::Seen::End(end)).is_ok())
            }
        });
        tokio::spawn(async move {
            api.stream_response(asked, headers, seen, &events).await;
            drop(events);
            if let Err(problem) = turn.await {
                error!(target: LOG, "The turn of a response failed: {problem}");
            }
            drop(place);
        });
        Ok(response)
    }

    /// The record of the same request before this one (`_responses_durable_replay`).
    async fn record_of(&self, key: &Key) -> Result<Option<Map<String, Value>>, Refused> {
        let refuse = |reason: &str| self.refuse(StatusCode::CONFLICT, reason, Kind::code(reason));
        let (name, binding) = (key.name.clone(), key.binding.clone());
        let found = self.with_responses(move |file| {
            Ok(if file.request_key_matches(&name, &binding)? {
                Some(file.get(&name)?)
            } else {
                None
            })
        });
        let Some(record) = found.await? else {
            return Err(refuse("admission_conflict"));
        };
        let Some(record) = record else {
            return Ok(None);
        };
        if field(&record, "fingerprint") != key.fingerprint.as_str() {
            return Err(refuse("admission_conflict"));
        }
        if !is_settled(&record) {
            // The request before this one can have run.
            return Err(refuse("unknown_execution"));
        }
        Ok(Some(record))
    }

    /// The messages of the request (`_parse_responses_input`).
    fn messages_of(&self, input: &Value, takes_sound: bool) -> Result<Vec<Value>, Refused> {
        let items = match input {
            Value::String(_) => return Ok(vec![json!({"role": "user", "content": input})]),
            Value::Array(items) => items,
            _ => return Err(self.bad_request("'input' must be a string or array", "")),
        };
        let mut messages = Vec::new();
        let (user, nothing) = (Value::from("user"), Value::from(""));
        for (place, item) in items.iter().enumerate() {
            if item.is_string() {
                messages.push(json!({"role": "user", "content": item}));
                continue;
            }
            let Some(item) = item.as_object().filter(|_| !is_thought(item)) else {
                continue;
            };
            let role = item.get("role").unwrap_or(&user);
            let content = item.get("content").unwrap_or(&nothing);
            let content = normalized(content, takes_sound && role == "user");
            let content = content
                .map_err(|problem| self.wrong_part(&problem, &format!("input[{place}].content")))?;
            messages.push(json!({"role": role, "content": content}));
        }
        Ok(messages)
    }

    /// The chat that the request brings (`_parse_conversation_history`).
    fn brought_history(&self, history: &Value) -> Result<Vec<Value>, Refused> {
        if !is_python_truthy(history) {
            return Ok(Vec::new());
        }
        let messages = history.as_array().ok_or_else(|| {
            let message = "'conversation_history' must be an array of message objects";
            self.bad_request(message, "")
        })?;
        let mut history = Vec::new();
        for (place, message) in messages.iter().enumerate() {
            if is_thought(message) {
                continue;
            }
            let (Some(role), Some(content)) = (message.get("role"), message.get("content")) else {
                let message =
                    format!("conversation_history[{place}] must have 'role' and 'content' fields");
                return Err(self.bad_request(&message, ""));
            };
            let content = normalized(content, false).map_err(|problem| {
                self.wrong_part(&problem, &format!("conversation_history[{place}].content"))
            })?;
            history.push(json!({"role": python_text(role), "content": content}));
        }
        Ok(history)
    }

    /// Checks a new request. The same request again gets its turn of before. The caller's name comes with the reason why
    /// `state.db` cannot look it up.
    async fn prepare(
        self: &Arc<Self>,
        body: &Map<String, Value>,
        (caller, unsaved): (Option<&str>, Option<Refused>),
        key: Option<&Key>,
    ) -> Result<Prepared, Refused> {
        if let Some(key) = key
            && let Some(admitted) = self.admission_of(key).await?
        {
            return Ok(accepted(admitted, true));
        }
        let mut previous = field(body, "previous_response_id").clone();
        let conversation = field(body, "conversation");
        if is_python_truthy(conversation) {
            let name = as_name(conversation)?;
            let newest = self.with_responses(move |file| file.get_conversation(&name));
            previous = newest.await?.into();
        }
        let mut messages = self.messages_of(field(body, "input"), true)?;
        let mut history = self.brought_history(field(body, "conversation_history"))?;
        let mut instructions = field(body, "instructions").clone();
        let (mut stored, mut root) = (None, None);
        if history.is_empty() && is_python_truthy(&previous) {
            let mut saved = self.previous_response(&previous).await?;
            if let Some(Value::Array(before)) = saved.remove("conversation_history") {
                history = before;
            }
            root = self.owner_of(field(&saved, "session_id").as_str()).await?;
            let request = key.map(|key| key.request.as_str());
            stored = self.continued(root.as_deref(), request).await?;
            if instructions.is_null() {
                instructions = field(&saved, "instructions").clone();
            }
        }
        let has_sound = has_sound(&messages);
        let question = messages.pop().map(|mut message| message["content"].take());
        history.extend(messages);
        let question = question
            .filter(is_visible)
            .ok_or_else(|| self.bad_request("No user message found in input", ""))?;
        if field(body, "truncation") == "auto" {
            history = newest(history);
        }
        let declared = caller.filter(|_| stored.is_none());
        let session = match (&stored, caller, key) {
            (Some(stored), ..) => stored.clone(),
            (None, None, Some(key)) => key.session.clone(),
            (None, caller, _) => {
                unsaved.map_or(Ok(()), Err)?;
                let named = self.declared_chat(caller).await?;
                named.unwrap_or_else(|| Uuid::new_v4().to_string())
            }
        };
        let takes_any_model = self.settings.takes_any_model();
        let chat = caller.or(Some(&session));
        let chosen = self.select_route(body, field(body, "model"), takes_any_model, chat);
        let (route, overrides) = chosen.await?;
        if has_sound {
            // The agent of ferrmes cannot give a sound to the model yet, so each model is one that takes none.
            self.messages_of(field(body, "input"), false)?;
        }
        let turn = NewTurn {
            session: Some(session.clone()),
            declared_key: declared.map(str::to_owned),
            caller_key: caller.map(str::to_owned),
            walked_from: root
                .filter(|_| stored.is_some())
                .filter(|root| *root != session),
            text: question.clone(),
            history: Some(history.clone()),
            settings: TurnSettings {
                system_prompt: Some(instructions.clone())
                    .filter(|instructions| !instructions.is_null()),
                requested_model: overrides.model,
                requested_provider: overrides.provider,
                model_options: overrides.model_options,
                route,
                route_source: Some("global".to_owned()),
                history_delivery: Some(String::new()),
                ..TurnSettings::default()
            },
            relay_metadata: Some(field(body, "metadata"))
                .filter(|metadata| metadata.is_object() && is_python_truthy(metadata))
                .cloned(),
            request_key: key.map(|key| key.request.clone()),
            ..NewTurn::default()
        };
        if let Some(key) = key {
            let model = body.get("model").cloned();
            let model = model.unwrap_or_else(|| self.own_name().into());
            let (admitted, is_replay) = self.admit_named(key, turn, model).await?;
            return Ok(accepted(admitted, is_replay));
        }
        if turn.walked_from.is_some() {
            // A stream says 200 before its turn is accepted, so a chain that moved has to be known before.
            let bound = self.bind_ahead(&session, &turn).await;
            bound.map_err(|refusal| self.not_bound(&session, &refusal))?;
        }
        Ok(Prepared {
            session,
            question,
            history,
            instructions,
            work: Work::New(turn.into()),
            is_replay: false,
        })
    }

    fn not_bound(&self, session: &str, refusal: &ApiRefusal) -> Refused {
        if let ApiRefusal::Store { log, .. } = refusal {
            warn!(
                target: "gateway.platforms.api_server_response_admissions",
                { python.details = log.as_str() },
                "pre-stream bind of {session} failed"
            );
        }
        self.not_accepted(refusal)
    }

    /// The response that a request goes on from.
    async fn previous_response(&self, id: &Value) -> Result<Map<String, Value>, Refused> {
        let saved = self.saved_response(&as_name(id)?).await?;
        saved.ok_or_else(|| {
            let message = format!("Previous response not found: {}", python_text(id));
            self.refuse(StatusCode::NOT_FOUND, &message, Kind::default())
        })
    }

    /// The first chat of a chain. A chat that was made shorter goes on in another one.
    async fn owner_of(&self, session: Option<&str>) -> Result<Option<String>, Refused> {
        let Some(id) = session.and_then(|session| SavedId::new(session).ok()) else {
            return Ok(None);
        };
        let owner = self
            .gateway
            .storage
            .read(move |db| db.logical_owner(&id))
            .await;
        let owner = owner.map_err(|problem| Self::broken(&problem))?;
        Ok(Some(owner.to_string()))
    }

    /// The chat of the conversation that the caller declared.
    async fn declared_chat(&self, caller: Option<&str>) -> Result<Option<String>, Refused> {
        let Some(name) = caller.map(strip).filter(|name| !name.is_empty()) else {
            return Ok(None);
        };
        let name = name.to_owned();
        let named = self
            .gateway
            .storage
            .read(move |db| db.declared_session(&name));
        named.await.map_err(|problem| Self::broken(&problem))
    }

    /// The turn that the same request got before, also if its chat is gone (`find_admission`).
    async fn admission_of(self: &Arc<Self>, key: &Key) -> Result<Option<Admitted>, Refused> {
        let refuse = |reason: &str| self.not_accepted(&ApiRefusal::because(reason));
        let name = key.name.clone();
        let (pointer, created) = self
            .with_responses(move |file| {
                Ok((
                    file.request_admission(&name)?,
                    file.request_created_at(&name)?,
                ))
            })
            .await?;
        let request = key.request.clone();
        let is_known = pointer.is_some();
        let rows = self.gateway.storage.read(move |db| match pointer {
            Some(id) => Ok(db.get_session_admission(&id)?.into_iter().collect()),
            None => db.api_admissions(&request),
        });
        let mut rows = rows.await.map_err(|problem| Self::broken(&problem))?;
        let row = match rows.pop() {
            Some(row) if rows.is_empty() => row,
            None if !is_known => return Ok(None),
            _ => return Err(refuse("admission_conflict")),
        };
        if row.principal_id != API_PRINCIPAL || row.request_id != key.request {
            return Err(refuse("permission_denied"));
        }
        let (name, id) = (key.name.clone(), row.admission_id.clone());
        let is_bound = self.with_responses(move |file| file.bind_request_admission(&name, &id));
        if created.is_none() || !is_bound.await? {
            return Err(refuse("admission_conflict"));
        }
        let session = SavedId::new(row.target_session_id.as_str());
        let session = session.map_err(|_| refuse("admission_conflict"))?;
        if matches!(
            row.status,
            AdmissionStatus::Queued | AdmissionStatus::Started
        ) {
            self.check_admission(&session, &row.payload)
                .await
                .map_err(|refusal| self.not_accepted_or_broken(&refusal))?;
        }
        Ok(Some(Admitted { session, row }))
    }

    /// Accepts a request with a key. Returns whether it is an old one (`_admit_steps`).
    async fn admit_named(
        self: &Arc<Self>,
        key: &Key,
        turn: NewTurn,
        model: Value,
    ) -> Result<(Admitted, bool), Refused> {
        let _one = self.runs.responses.naming.lock().await;
        let refuse = || self.not_accepted(&ApiRefusal::because("admission_conflict"));
        let (name, binding) = (key.name.clone(), key.binding.clone());
        let is_ours =
            self.with_responses(move |file| file.bind_request_key(&name, &binding, &model));
        if !is_ours.await? {
            return Err(refuse());
        }
        if let Some(admitted) = self.admission_of(key).await? {
            return Ok((admitted, true));
        }
        let name = key.name.clone();
        let admitted = match self.admit(turn).await {
            Ok(admitted) => admitted,
            Err(refusal) => {
                // The key stays if nobody can say that the request has no turn.
                if self.admission_of(key).await?.is_none() {
                    self.with_responses(move |file| file.forget_unadmitted_request(&name))
                        .await?;
                }
                return Err(self.not_accepted_or_broken(&refusal));
            }
        };
        let id = admitted.row.admission_id.clone();
        let is_bound = self.with_responses(move |file| file.bind_request_admission(&name, &id));
        if is_bound.await? {
            Ok((admitted, false))
        } else {
            Err(refuse())
        }
    }

    /// The answer of a turn, or why it has none.
    pub(super) fn answer_or_error(&self, result: &Map<String, Value>) -> String {
        match field(result, "final_response").as_str() {
            Some(answer) if !answer.is_empty() => answer.to_owned(),
            _ => {
                let problem = result.get("error").map(python_text);
                self.redact(problem.as_deref().unwrap_or("(No response generated)"))
            }
        }
    }

    /// Why a failed turn failed.
    pub(super) fn error_of(&self, result: &Map<String, Value>) -> String {
        let problem = Some(field(result, "error")).filter(|problem| is_python_truthy(problem));
        let problem = problem.map(python_text);
        self.redact(problem.as_deref().unwrap_or("The admitted turn failed."))
    }

    /// The parts of a response: what the model thought, its calls, their results and its answer
    /// (`_extract_output_items`). `id`: the response of a request with a key, whose parts get the same ids each time.
    pub(super) fn output_of(&self, result: &Map<String, Value>, id: Option<&str>) -> Vec<Value> {
        let id_with = |prefix: &str| format!("{prefix}_{}", &random_hex()[..24]);
        let empty = Value::from("");
        let of = |object: &Value, name: &str| object.get(name).unwrap_or(&empty).clone();
        let mut items = Vec::new();
        for message in field(result, "messages").as_array().into_iter().flatten() {
            if message["role"] == "tool" {
                items.push(json!({
                    "id": id_with("fco"), "type": "function_call_output", "status": "completed",
                    "call_id": of(message, "tool_call_id"), "output": of(message, "content"),
                }));
            }
            if message["role"] != "assistant" {
                continue;
            }
            let thoughts = message["reasoning"].as_str();
            if let Some(thoughts) = thoughts.filter(|thoughts| !strip(thoughts).is_empty()) {
                items.push(json!({
                    "id": id_with("rs"), "type": "reasoning", "status": "completed",
                    "summary": [{"type": "summary_text", "text": thoughts}],
                }));
            }
            for call in message["tool_calls"].as_array().into_iter().flatten() {
                let function = &call["function"];
                items.push(json!({
                    "id": id_with("fc"), "type": "function_call", "status": "completed",
                    "name": of(function, "name"), "arguments": of(function, "arguments"), "call_id": of(call, "id"),
                }));
            }
        }
        items.push(message_item(&self.answer_or_error(result)));
        if let Some(id) = id {
            ItemIds::name_all(id, &mut items);
        }
        items
    }

    /// Runs the turn and answers with the whole response.
    async fn answer_response(
        self: &Arc<Self>,
        asked: Asked,
        work: Work,
        caller: Option<String>,
    ) -> Result<Response, Refused> {
        let turn = match work {
            Work::New(turn) => self.whole_turn(*turn).await,
            Work::Accepted(turn) => match self.watch(*turn, Wants::TheEnd).await {
                Ok(turn) => turn.end().await,
                Err(refusal) => Err(refusal),
            },
        };
        let turn = turn.map_err(|refusal| self.no_answer("responses", &refusal))?;
        let key = asked.key.clone();
        if let Some(Key { name, .. }) = key.clone()
            && let Some(record) = self.saved_response(&name).await?
            && is_settled(&record)
        {
            return Ok(replay(&record));
        }
        let ApiResult { result, usage } = &turn;
        let answer = self.with_pictures(turn.response()).await;
        let answer = if answer.is_empty() {
            self.answer_or_error(result)
        } else {
            answer
        };
        let history = asked.with_answer(result, &answer, self.settings.longest_saved_tool_output());
        let status = status_of(result);
        let session = turn
            .text("session_id")
            .filter(|session| !session.is_empty());
        let mut response = asked.envelope(status);
        let mut output = self.output_of(result, key.as_ref().map(|_| &*asked.id));
        if let Some(Key { name, .. }) = key.clone() {
            output = self
                .with_responses(move |file| file.order_output(&name, output))
                .await?;
        }
        response["output"] = output.into();
        response["usage"] = usage_of(usage);
        if status == "failed" {
            response["error"] = json!({"code": "agent_error", "message": self.error_of(result)});
        }
        let headers = headers_of(session.unwrap_or(&asked.session), caller.as_deref());
        let snapshot = asked
            .is_saved
            .then(|| asked.snapshot(&response, &history, session));
        let record = key.map(|key| {
            let record = json!({
                "fingerprint": key.fingerprint, "response": response, "headers": headers,
            });
            (key.name, record)
        });
        self.with_responses(move |file| {
            if let Some(snapshot) = &snapshot {
                file.save(snapshot)?;
            }
            record.map_or(Ok(()), |(name, record)| file.put(&name, &record))
        })
        .await?;
        let mut answer = api_json(StatusCode::OK, &response);
        put_headers(&mut answer, &headers);
        Ok(answer)
    }
}

/// The turn of a request that `state.db` has (`admitted_context`).
fn accepted(admitted: Admitted, is_replay: bool) -> Prepared {
    let mut payload = json_to_value(&admitted.row.payload);
    let data = &mut payload["api_turn_v1"];
    let history = match data["history"].take() {
        Value::Array(history) => history,
        _ => Vec::new(),
    };
    Prepared {
        session: admitted.session.to_string(),
        history,
        instructions: data["settings"]["ephemeral_system_prompt"].take(),
        question: payload["text"].take(),
        is_replay: is_replay || admitted.row.status == AdmissionStatus::Terminal,
        work: Work::Accepted(admitted.into()),
    }
}

/// The names of the chat and of the conversation, as the record of a request keeps them.
fn headers_of(session: &str, caller: Option<&str>) -> Value {
    let mut headers = json!({"X-Hermes-Session-Id": session});
    if let Some(caller) = caller {
        headers["X-Hermes-Session-Key"] = caller.into();
    }
    headers
}

fn put_headers(response: &mut Response, headers: &Value) {
    let filled = |name: &str| headers[name].as_str().filter(|value| !value.is_empty());
    if let Some(session) = filled("X-Hermes-Session-Id") {
        put_header(response, SESSION, session);
    }
    if let Some(name) = filled("X-Hermes-Session-Key") {
        put_name(response, CONVERSATION, name);
    }
}

/// The saved answer of a request.
fn replay(record: &Map<String, Value>) -> Response {
    let mut response = api_json(StatusCode::OK, field(record, "response"));
    put_headers(&mut response, field(record, "headers"));
    response
}

/// The same as a stream (`_replay_sse_responses`). A record without events has only the first and the last one.
fn replay_events(record: &Map<String, Value>, place: Place) -> Response {
    let (events, mut response) = events();
    put_headers(&mut response, field(record, "headers"));
    let saved = field(record, "events").as_array();
    let saved = saved.filter(|events| !events.is_empty()).cloned();
    let saved = saved.unwrap_or_else(|| {
        let whole = field(record, "response");
        let created = json!({
            "id": whole["id"], "object": whole["object"], "created_at": whole["created_at"], "model": whole["model"],
            "status": "in_progress", "output": [],
        });
        let last = format!("response.{}", whole["status"].as_str().unwrap_or_default());
        vec![
            json!(["response.created", {
                "type": "response.created", "response": created, "sequence_number": 0,
            }]),
            json!([last, {"type": last, "response": whole, "sequence_number": 1}]),
        ]
    });
    tokio::spawn(async move {
        for event in &saved {
            let name = event[0].as_str().unwrap_or_default();
            if events.event(name, &event[1]).await.is_err() {
                break;
            }
        }
        drop(place);
    });
    response
}
