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
use ferrmes_storage::{
    CallUid, Message, ModelConfig, NewMessage, NewSession, Role, Session, SessionId, Source, Store,
    StoreError,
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
    fn chat(self) -> NewSession {
        NewSession {
            id: name(self.session_id),
            source: Source::new(self.source).unwrap(),
            user_id: self.user_id,
            session_key: self.session_key,
            chat_id: self.chat_id,
            chat_type: self.chat_type,
            thread_id: self.thread_id,
            display_name: self.display_name,
            origin: self.origin,
            model: self.model,
            model_config: self.model_config,
            system_prompt: self.system_prompt,
            cwd: self.cwd,
            git_repo_root: self.git_repo_root,
            profile_name: self.profile_name,
            transport_profile: self.transport_profile,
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
    token_count: Option<i64>,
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
    tool_call_uids: HashMap<String, UidStep>,
    tool_call_uid: Option<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum UidStep {
    One(String),
    Each(Vec<String>),
}

impl MessageStep {
    fn message(self) -> NewMessage {
        let uids = self.tool_call_uids.into_iter().map(|(id, uid)| {
            let uid = match uid {
                UidStep::One(uid) => CallUid::One(uid),
                UidStep::Each(uids) => CallUid::Each(uids),
            };
            (id, uid)
        });
        NewMessage {
            role: Role::new(self.role).unwrap(),
            content: self.content,
            timestamp: self.timestamp,
            tool_calls: self.tool_calls,
            tool_call_id: self.tool_call_id,
            tool_name: self.tool_name,
            effect_disposition: self.effect_disposition,
            token_count: self.token_count,
            finish_reason: self.finish_reason,
            reasoning: self.reasoning,
            reasoning_content: self.reasoning_content,
            reasoning_details: self.reasoning_details,
            codex_reasoning_items: self.codex_reasoning_items,
            codex_message_items: self.codex_message_items,
            platform_message_id: self.platform_message_id,
            observed: self.observed,
            compressed_summary: self.compressed_summary,
            api_content: self.api_content,
            display_kind: self.display_kind,
            display_metadata: self.display_metadata,
            message_uid: self.message_uid,
            data_use: self.data_use,
            absorbed_message_uids: self.absorbed_message_uids,
            tool_call_uids: uids.collect(),
            tool_call_uid: self.tool_call_uid,
        }
    }
}

fn name(text: String) -> SessionId {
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
        let strict = Config::new(CompareMode::Strict);
        if let Err(difference) = assert_json_matches_no_panic(&of_rust, of_hermes, strict) {
            differences.push(format!(
                "# {name} (left: Rust, right: Hermes)\n{difference}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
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
            let id = name(id);
            let messages = store.messages(&id).unwrap();
            json!({
                "chat": store.session(&id).unwrap().map(shown_chat),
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
    let done = match step {
        Step::Create(chat) => store.create_session(&chat.chat()),
        Step::Append { chat, message } => store.append(&name(chat), message.message()).map(|_| ()),
        Step::AppendBatch { chat, messages } => {
            let messages: Vec<_> = messages.into_iter().map(MessageStep::message).collect();
            store.append_batch(&name(chat), &messages).map(|_| ())
        }
        Step::Sql(statement) => {
            let base = Connection::open(path).unwrap();
            base.execute(&statement, []).unwrap();
            Ok(())
        }
    };
    match done {
        Ok(()) => None,
        Err(StoreError::NoSession(_)) => Some("SessionRowMissing"),
        Err(StoreError::Retired(_)) => Some("RetiredSessionError"),
        Err(StoreError::ClosedByCompression(_)) => Some("CompressionClosed"),
        Err(error) => panic!("{error:?}"),
    }
}

/// The rows as they are in the file. A value that is NULL is left out.
fn stored(path: &Path) -> Value {
    let base = Connection::open(path).unwrap();
    let rows = |(table, order): (&str, &str)| {
        let mut rows = base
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

fn shown_chat(chat: Session) -> Value {
    let (config, is_damaged) = match chat.model_config {
        ModelConfig::Known(config) => (config, false),
        ModelConfig::Damaged => (Map::new(), true),
    };
    filled(json!({
        "source": chat.source.as_str(),
        "created_source": chat.created_source,
        "user_id": chat.user_id,
        "session_key": chat.session_key,
        "chat_id": chat.chat_id,
        "chat_type": chat.chat_type,
        "thread_id": chat.thread_id,
        "display_name": chat.display_name,
        "origin": chat.origin,
        "model": chat.model,
        "model_config": config,
        "model_config_corrupt": is_damaged,
        "system_prompt": chat.system_prompt,
        "cwd": chat.cwd,
        "git_repo_root": chat.git_repo_root,
        "profile_name": chat.profile_name,
        "transport_profile": chat.transport_profile,
        "started_at": chat.started_at,
        "ended_at": chat.ended_at,
        "end_reason": chat.end_reason,
        "message_count": chat.message_count,
        "tool_call_count": chat.tool_call_count,
    }))
}

fn shown_message(message: &Message) -> Value {
    filled(json!({
        "id": message.id.get(),
        "role": message.role.as_str(),
        "content": message.content,
        "timestamp": message.timestamp,
        "tool_call_id": message.tool_call_id,
        "tool_calls": message.tool_calls,
        "tool_name": message.tool_name,
        "effect_disposition": message.effect_disposition,
        "token_count": message.token_count,
        "finish_reason": message.finish_reason,
        "reasoning": message.reasoning,
        "reasoning_content": message.reasoning_content,
        "reasoning_details": message.reasoning_details,
        "codex_reasoning_items": message.codex_reasoning_items,
        "codex_message_items": message.codex_message_items,
        "platform_message_id": message.platform_message_id,
        "observed": message.observed,
        "compressed_summary": message.compressed_summary,
        "api_content": message.api_content,
        "display_kind": message.display_kind,
        "display_metadata": message.display_metadata,
        "message_uid": message.message_uid,
        "absorbed_message_uids": message.absorbed_message_uids,
        "tool_call_uids": message.tool_call_uids,
        "tool_call_uid": message.tool_call_uid,
    }))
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
        let is_part_of_word = |letter: char| letter.is_alphanumeric() || letter == '_';
        let mut settled = String::new();
        for word in text.split_inclusive(|letter| !is_part_of_word(letter)) {
            let (word, end) = match word.char_indices().next_back() {
                Some((place, letter)) if !is_part_of_word(letter) => word.split_at(place),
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
