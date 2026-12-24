//! The same steps on Hermes and on this package must give the same rows and the same reads.
//!
//! `test-kit/store_oracle.py` does the steps of `hermes/steps.json` on Hermes v1.0.8 and writes `hermes/answers.json`.
//! This test does the same steps on this package. So it needs no Python and no Hermes.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

use std::{
    collections::HashMap,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use ferrmes_storage::{Store, StoreError};
use ferrmes_types::{
    BatchMessage, Content, Effect, Message, MessageDetails, MessageLinks, MessageUid, ModelConfig,
    NewMessage, NewSession, OtherMessage, PlatformMessageId, ProviderJson, Reasoning, Role, Route,
    Session, SessionDetails, SessionId, Source, StoredMessage, Timestamp, ToolCall, ToolCallId,
    ToolCallUid,
};
use rusqlite::{Connection, types::ValueRef};
use serde::Deserialize;
use serde_json::{Map, Value, json};

const TABLES: [(&str, &str); 3] = [
    ("system_prompts", "hash"),
    ("sessions", "id"),
    ("messages", "id"),
];

#[derive(Deserialize)]
struct Scenario {
    name: String,
    steps: Vec<Step>,
    read: Vec<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Step {
    Create(Box<SessionStep>),
    Append {
        chat: String,
        message: Box<MessageStep>,
    },
    AppendBatch {
        chat: String,
        messages: Vec<MessageStep>,
    },
    Sql(String),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionStep {
    session_id: String,
    source: String,
    user_id: Option<String>,
    session_key: Option<String>,
    chat_id: Option<String>,
    chat_type: Option<String>,
    thread_id: Option<String>,
    display_name: Option<String>,
    #[serde(default)]
    origin: Map<String, Value>,
    model: Option<String>,
    #[serde(default)]
    model_config: Map<String, Value>,
    system_prompt: Option<String>,
    cwd: Option<String>,
    git_repo_root: Option<String>,
    profile_name: Option<String>,
    transport_profile: Option<String>,
}

impl SessionStep {
    fn into_session(self) -> NewSession {
        NewSession {
            id: session_id(self.session_id),
            source: Source::new(self.source).unwrap(),
            details: SessionDetails {
                route: Route {
                    session_key: self.session_key,
                    user_id: self.user_id,
                    chat_id: self.chat_id,
                    chat_type: self.chat_type,
                    thread_id: self.thread_id,
                    display_name: self.display_name,
                    origin: self.origin,
                    transport_profile: self.transport_profile,
                },
                model: self.model,
                system_prompt: self.system_prompt,
                cwd: self.cwd,
                git_repo_root: self.git_repo_root,
                profile_name: self.profile_name,
            },
            model_config: self.model_config,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MessageStep {
    role: String,
    content: Value,
    timestamp: Option<f64>,
    #[serde(default)]
    tool_calls: Vec<Value>,
    tool_call_id: Option<String>,
    tool_name: Option<String>,
    effect_disposition: Option<String>,
    token_count: Option<u64>,
    finish_reason: Option<String>,
    reasoning: Option<String>,
    reasoning_content: Option<String>,
    reasoning_details: Option<Value>,
    codex_reasoning_items: Option<Value>,
    codex_message_items: Option<Value>,
    platform_message_id: Option<String>,
    #[serde(default)]
    observed: bool,
    #[serde(default)]
    compressed_summary: bool,
    api_content: Option<String>,
    display_kind: Option<String>,
    #[serde(default)]
    display_metadata: Map<String, Value>,
    message_uid: Option<String>,
    #[serde(default)]
    data_use: Vec<String>,
    #[serde(default)]
    absorbed_message_uids: Vec<String>,
    #[serde(default)]
    tool_call_uids: Map<String, Value>,
    tool_call_uid: Option<String>,
}

/// The values that Hermes takes as missing cannot exist in the types of Rust, so they become `None` here: an empty id, and
/// a time that makes no sense.
impl MessageStep {
    fn into_batch_message(self) -> BatchMessage {
        let message = OtherMessage {
            role: Role::from(self.role),
            content: Content::from(self.content),
            tool_calls: self.tool_calls.into_iter().map(Into::into).collect(),
            reasoning: Reasoning {
                text: self.reasoning,
                content: self.reasoning_content,
                details: self.reasoning_details.map(provider_json),
                codex_reasoning_items: self.codex_reasoning_items.map(provider_json),
                codex_message_items: self.codex_message_items.map(provider_json),
            },
            finish_reason: self.finish_reason,
            token_count: self.token_count,
            call_id: self.tool_call_id.map(Into::into),
            tool_name: self.tool_name,
            effect: self.effect_disposition.map(Effect::from),
        };
        let tool_call_uids = self.tool_call_uids.into_iter();
        BatchMessage {
            message: NewMessage {
                body: message.into_role_type(),
                timestamp: self
                    .timestamp
                    .and_then(|time| Timestamp::try_from(time).ok()),
                uid: self.message_uid.and_then(|uid| MessageUid::new(uid).ok()),
                details: MessageDetails {
                    platform_message_id: self
                        .platform_message_id
                        .and_then(|id| PlatformMessageId::new(id).ok()),
                    observed: self.observed,
                    compressed_summary: self.compressed_summary,
                    api_content: self.api_content,
                    display_kind: self.display_kind,
                    display_metadata: self.display_metadata,
                },
            },
            links: MessageLinks {
                absorbed: self
                    .absorbed_message_uids
                    .into_iter()
                    .filter_map(|uid| MessageUid::new(uid).ok())
                    .collect(),
                tool_calls: tool_call_uids
                    .filter_map(|(id, uids)| Some((id.into(), serde_json::from_value(uids).ok()?)))
                    .collect(),
                answered_call: self
                    .tool_call_uid
                    .and_then(|uid| ToolCallUid::new(uid).ok()),
            },
            data_use: self.data_use,
        }
    }
}

/// Hermes takes a text as JSON that is written already.
fn provider_json(value: Value) -> ProviderJson {
    match value {
        Value::String(text) => ProviderJson::Text(text),
        value => ProviderJson::Value(value),
    }
}

fn session_id(text: String) -> SessionId {
    SessionId::new(text).unwrap()
}

#[test]
fn each_step_stores_and_reads_the_same_as_in_hermes() {
    let scenarios: Vec<Scenario> = serde_json::from_str(include_str!("hermes/steps.json")).unwrap();
    let answers: Vec<Value> = serde_json::from_str(include_str!("hermes/answers.json")).unwrap();
    assert_eq!(scenarios.len(), answers.len());
    let mut differences = Vec::new();
    for (scenario, of_hermes) in scenarios.into_iter().zip(&answers) {
        let name = scenario.name.clone();
        let of_rust = answer(scenario);
        let of_hermes = parsed_json(of_hermes.clone());
        let strict = Config::new(CompareMode::Strict);
        if let Err(difference) = assert_json_matches_no_panic(&of_rust, &of_hermes, strict) {
            differences.push(format!(
                "# {name} (left: Rust, right: Hermes)\n{difference}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}

/// Hermes gives links and provider JSON as stored text, while Rust parses their values.
/// The exact text is compared in the rows under `stored`.
fn parsed_json(mut of_hermes: Value) -> Value {
    let chats = of_hermes["read"].as_array_mut().unwrap();
    for message in chats
        .iter_mut()
        .flat_map(|chat| chat["messages"].as_array_mut().unwrap())
    {
        for name in [
            "absorbed_message_uids",
            "tool_call_uids",
            "reasoning_details",
            "codex_reasoning_items",
            "codex_message_items",
        ] {
            if let Some(text) = message.get_mut(name) {
                let parsed = serde_json::from_str(text.as_str().unwrap());
                if matches!(name, "absorbed_message_uids" | "tool_call_uids") {
                    *text = parsed.unwrap();
                } else if let Ok(value) = parsed {
                    *text = value;
                }
            }
        }
    }
    of_hermes
}

fn answer(scenario: Scenario) -> Value {
    let home = tempfile::tempdir().unwrap();
    let path = home.path().join("state.db");
    let mut store = Store::open(&path, None).unwrap();
    let start = now();
    let errors: Vec<_> = scenario
        .steps
        .into_iter()
        .map(|step| step_error(&mut store, &path, step))
        .collect();
    let read: Vec<_> = scenario
        .read
        .into_iter()
        .map(|id| {
            let id = session_id(id);
            let messages = store.messages(&id).unwrap();
            json!({
                "chat": store.session(&id).unwrap().map(shown_session),
                "messages": messages.iter().map(shown_message).collect::<Vec<_>>(),
            })
        })
        .collect();
    let answer = json!({
        "name": scenario.name, "errors": errors, "stored": stored(&path), "read": read,
    });
    Settle {
        start,
        end: now(),
        names: HashMap::new(),
    }
    .settle(answer)
}

/// Does a step. Returns the name that Hermes has for the error.
fn step_error(store: &mut Store, path: &Path, step: Step) -> Option<&'static str> {
    let result = match step {
        Step::Create(session) => store.create_session(&session.into_session()),
        Step::Append { chat, message } => {
            // `append` of Hermes drops the values that only a group stores. Its type in Rust has no place for them.
            let message = message.into_batch_message().message;
            store.append(&session_id(chat), &message).map(|_| ())
        }
        Step::AppendBatch { chat, messages } => {
            let messages: Vec<_> = messages
                .into_iter()
                .map(MessageStep::into_batch_message)
                .collect();
            store.append_batch(&session_id(chat), &messages).map(|_| ())
        }
        Step::Sql(statement) => {
            let conn = Connection::open(path).unwrap();
            conn.execute(&statement, []).unwrap();
            Ok(())
        }
    };
    match result {
        Ok(()) => None,
        Err(StoreError::NoSession(_)) => Some("SessionRowMissing"),
        Err(StoreError::Retired(_)) => Some("RetiredSessionError"),
        Err(StoreError::ClosedByCompression(_)) => Some("CompressionClosed"),
        Err(error) => panic!("{error:?}"),
    }
}

/// The rows as they are in the file. A value that is NULL is left out.
fn stored(path: &Path) -> Value {
    let conn = Connection::open(path).unwrap();
    let rows = |(table, order): (&str, &str)| {
        let mut rows = conn
            .prepare(&format!("SELECT * FROM {table} ORDER BY {order}"))
            .unwrap();
        let columns: Vec<String> = rows.column_names().map(str::to_owned).collect();
        let rows = rows.query_map([], |row| {
            let mut values = Map::new();
            for (place, column) in columns.iter().enumerate() {
                let value = match row.get_ref(place)? {
                    ValueRef::Null => continue,
                    ValueRef::Integer(number) => number.into(),
                    ValueRef::Real(number) => number.into(),
                    ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
                    ValueRef::Blob(bytes) => {
                        use std::fmt::Write as _;
                        let mut digits = String::new();
                        for byte in bytes {
                            write!(digits, "{byte:02x}").unwrap();
                        }
                        digits.into()
                    }
                };
                values.insert(column.clone(), value);
            }
            Ok(Value::Object(values))
        });
        let rows: Value = rows.unwrap().map(Result::unwrap).collect();
        (table.to_owned(), rows)
    };
    TABLES.map(rows).into_iter().collect()
}

/// Leaves out what has no value. Only an empty content is a value of its own.
fn filled(mut values: Value) -> Value {
    if let Value::Object(values) = &mut values {
        values.retain(|name, value| {
            let is_empty = match &*value {
                Value::Null => true,
                Value::Array(items) => name != "content" && items.is_empty(),
                Value::Object(items) => name != "content" && items.is_empty(),
                _ => false,
            };
            !is_empty
        });
    }
    values
}

fn shown_session(session: Session) -> Value {
    let (config, is_damaged) = match session.model_config {
        ModelConfig::Known(config) => (config, false),
        ModelConfig::Damaged => (Map::new(), true),
    };
    let SessionDetails {
        route,
        model,
        system_prompt,
        cwd,
        git_repo_root,
        profile_name,
    } = session.details;
    filled(json!({
        "source": session.source,
        "created_source": session.created_source,
        "user_id": route.user_id,
        "session_key": route.session_key,
        "chat_id": route.chat_id,
        "chat_type": route.chat_type,
        "thread_id": route.thread_id,
        "display_name": route.display_name,
        "origin": route.origin,
        "model": model,
        "model_config": config,
        "model_config_corrupt": is_damaged,
        "system_prompt": system_prompt,
        "cwd": cwd,
        "git_repo_root": git_repo_root,
        "profile_name": profile_name,
        "transport_profile": route.transport_profile,
        // Hermes has no value for a damaged start, so it gives 0.
        "started_at": session.started_at.map_or(0.0, Timestamp::as_secs_f64),
        "ended_at": session.ended_at.map(Timestamp::as_secs_f64),
        "end_reason": session.end_reason,
        "message_count": session.message_count,
        "tool_call_count": session.tool_call_count,
    }))
}

fn shown_message(stored: &StoredMessage) -> Value {
    let StoredMessage { details, links, .. } = stored;
    let mut shown = json!({
        "id": stored.id.get(),
        "timestamp": stored.timestamp.map(Timestamp::as_secs_f64),
        "platform_message_id": details.platform_message_id,
        "observed": details.observed,
        "compressed_summary": details.compressed_summary,
        "api_content": details.api_content,
        "display_kind": details.display_kind,
        "display_metadata": details.display_metadata,
        "message_uid": stored.uid,
        "absorbed_message_uids": links.absorbed,
        "tool_call_uids": links.tool_calls,
        "tool_call_uid": links.answered_call,
    });
    let (role, content, of_role) = match &stored.body {
        Message::System(message) => ("system", &message.content, vec![]),
        Message::User(message) => ("user", &message.content, vec![]),
        Message::Assistant(message) => (
            "assistant",
            &message.content,
            vec![shown_answer(
                &message.tool_calls,
                &message.reasoning,
                message.finish_reason.as_deref(),
                message.token_count,
            )],
        ),
        Message::Tool(message) => (
            "tool",
            &message.content,
            vec![shown_result(
                message.call_id.as_ref(),
                message.tool_name.as_deref(),
                message.effect.as_ref(),
            )],
        ),
        Message::Other(message) => (
            message.role.as_str(),
            &message.content,
            vec![
                shown_answer(
                    &message.tool_calls,
                    &message.reasoning,
                    message.finish_reason.as_deref(),
                    message.token_count,
                ),
                shown_result(
                    message.call_id.as_ref(),
                    message.tool_name.as_deref(),
                    message.effect.as_ref(),
                ),
            ],
        ),
    };
    shown["role"] = role.into();
    shown["content"] = json!(content);
    for values in of_role {
        shown
            .as_object_mut()
            .unwrap()
            .extend(values.as_object().unwrap().clone());
    }
    filled(shown)
}

fn shown_answer(
    tool_calls: &[ToolCall],
    reasoning: &Reasoning,
    finish_reason: Option<&str>,
    token_count: Option<u64>,
) -> Value {
    json!({
        "tool_calls": tool_calls,
        "reasoning": reasoning.text,
        "reasoning_content": reasoning.content,
        "reasoning_details": shown_provider_json(reasoning.details.as_ref()),
        "codex_reasoning_items": shown_provider_json(reasoning.codex_reasoning_items.as_ref()),
        "codex_message_items": shown_provider_json(reasoning.codex_message_items.as_ref()),
        "finish_reason": finish_reason,
        "token_count": token_count,
    })
}

fn shown_result(
    call_id: Option<&ToolCallId>,
    tool_name: Option<&str>,
    effect: Option<&Effect>,
) -> Value {
    json!({
        "tool_call_id": call_id,
        "tool_name": tool_name,
        "effect_disposition": effect.map(Effect::as_str),
    })
}

fn shown_provider_json(json: Option<&ProviderJson>) -> Option<Value> {
    Some(match json? {
        ProviderJson::Text(text) => Value::String(text.clone()),
        ProviderJson::Value(value) => value.clone(),
    })
}

fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs_f64()
}

/// Replaces what is different in each run, in the same way as `store_oracle.py`: the time of the run, and random names
/// in the order of their use.
struct Settle {
    start: f64,
    end: f64,
    names: HashMap<String, String>,
}

impl Settle {
    fn settle(&mut self, value: Value) -> Value {
        match value {
            Value::Object(values) => {
                let mut values: Map<_, _> = values
                    .into_iter()
                    .map(|(name, value)| (name, self.settle(value)))
                    .collect();
                if values.get("timestamp") == Some(&"now".into())
                    && let Some(identity) = values.get_mut("display_identity")
                {
                    *identity = "from now".into();
                }
                Value::Object(values)
            }
            Value::Array(items) => items.into_iter().map(|item| self.settle(item)).collect(),
            Value::Number(number)
                if number.is_f64()
                    && number
                        .as_f64()
                        .is_some_and(|number| (self.start..=self.end + 1.0).contains(&number)) =>
            {
                "now".into()
            }
            Value::String(text) => self.settle_names(&text).into(),
            value => value,
        }
    }

    fn settle_names(&mut self, text: &str) -> String {
        let is_part_of_word = |ch: char| ch.is_alphanumeric() || ch == '_';
        let mut settled = String::new();
        for word in text.split_inclusive(|ch| !is_part_of_word(ch)) {
            let (word, end) = match word.char_indices().next_back() {
                Some((place, ch)) if !is_part_of_word(ch) => word.split_at(place),
                _ => (word, ""),
            };
            let is_random = word.len() == 32
                && word
                    .bytes()
                    .all(|digit| matches!(digit, b'0'..=b'9' | b'a'..=b'f'));
            if is_random {
                let next = format!("random-{}", self.names.len() + 1);
                settled.push_str(self.names.entry(word.to_owned()).or_insert(next));
            } else {
                settled.push_str(word);
            }
            settled.push_str(end);
        }
        settled
    }
}
