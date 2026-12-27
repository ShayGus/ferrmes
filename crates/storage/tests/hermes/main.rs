//! The same steps on Hermes and on this package must give the same rows and the same reads.
//!
//! The default test runs the steps in `steps.json` on Rust and checks the results against `answers.json` without Python.
//! The ignored random test runs Hermes directly. See `test-kit/README.md` for instructions.

#![expect(
    clippy::unwrap_used,
    clippy::panic,
    reason = "a test stops at the first fault, and so do the functions that it uses"
)]

mod oracle;
mod random;

use std::{
    collections::HashMap,
    fs::{self, File},
    num::NonZeroUsize,
    path::Path,
    process::Command,
    sync::Mutex,
};

use assert_json_diff::{CompareMode, Config, assert_json_matches_no_panic};
use ferrmes_storage::{
    Appended, CanonicalRow, RowDisposition, SqliteProblem, Store, StoreError, StoreOptions,
};
use ferrmes_types::{
    BatchMessage, BatchReplay, CallUids, Content, Effect, Json, JsonError, JsonObject, Message,
    MessageDetails, MessageId, MessageLinks, MessageUid, ModelConfig, NewMessage, NewSession,
    OtherMessage, PlatformMessageId, ProviderJson, Reasoning, Role, Route, Session, SessionDetails,
    SessionId, SessionLineageKind, SessionParent, Source, StoredMessage, StoredValue, Timestamp,
    ToolCall, ToolCallUid, ToolCallUids, UnusualValues, Wtf8Buf,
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
    #[serde(default)]
    record_tips: bool,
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
        chunk_rows: Option<NonZeroUsize>,
        #[serde(default)]
        record: bool,
    },
    AppendLegacyBatch {
        chat: String,
        messages: Vec<MessageStep>,
    },
    Sql(String),
    /// A close, and an open of the same file.
    Reopen(()),
}

/// A value of a step. `store_oracle.py` says which values have a form of their own.
#[derive(Deserialize)]
#[serde(from = "Value")]
enum Given {
    Json(Json),
    Bytes(Vec<u8>),
}

impl From<Value> for Given {
    fn from(value: Value) -> Self {
        let own_form = |name: &str| value.get(name).and_then(Value::as_str);
        if let Some(json) = own_form("$json") {
            return Self::Json(Json::parse(json).unwrap());
        }
        if let Some(digits) = own_form("$bytes") {
            return Self::Bytes(base16ct::lower::decode_vec(digits).unwrap());
        }
        Self::Json(value.into())
    }
}

impl Given {
    fn json(self) -> Json {
        match self {
            Self::Json(json) => json,
            Self::Bytes(bytes) => panic!("a type of Rust takes no bytes here: {bytes:?}"),
        }
    }

    fn object(value: Option<Self>) -> JsonObject {
        value.map_or_else(JsonObject::default, |value| {
            value.json().to_object().unwrap()
        })
    }

    fn content(self) -> Content {
        match self {
            Self::Json(json) => json.into(),
            Self::Bytes(bytes) => Content::Bytes(bytes),
        }
    }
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
    origin: Option<Given>,
    model: Option<String>,
    model_config: Option<Given>,
    system_prompt: Option<String>,
    cwd: Option<String>,
    git_repo_root: Option<String>,
    profile_name: Option<String>,
    transport_profile: Option<String>,
    parent_session_id: Option<String>,
    lineage_kind: Option<String>,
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
                    origin: Given::object(self.origin),
                    transport_profile: self.transport_profile,
                },
                model: self.model,
                system_prompt: self.system_prompt,
                cwd: self.cwd,
                git_repo_root: self.git_repo_root,
                profile_name: self.profile_name,
            },
            model_config: Given::object(self.model_config),
            parent: self.parent_session_id.map(|id| SessionParent {
                id: session_id(id),
                kind: match self.lineage_kind.as_deref() {
                    None | Some("none") => SessionLineageKind::None,
                    Some("delegate") => SessionLineageKind::Delegate,
                    Some("branch") => SessionLineageKind::Branch,
                    Some("reset") => SessionLineageKind::Reset,
                    kind => panic!("unknown lineage kind: {kind:?}"),
                },
            }),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "fixtures mirror separate Hermes keyword arguments for row flags and replay provenance"
)]
struct MessageStep {
    role: String,
    content: Given,
    timestamp: Option<f64>,
    tool_calls: Option<Given>,
    tool_call_id: Option<Given>,
    tool_name: Option<String>,
    effect_disposition: Option<String>,
    token_count: Option<i64>,
    finish_reason: Option<String>,
    reasoning: Option<String>,
    reasoning_content: Option<String>,
    reasoning_details: Option<Given>,
    codex_reasoning_items: Option<Given>,
    codex_message_items: Option<Given>,
    platform_message_id: Option<String>,
    #[serde(default)]
    observed: bool,
    #[serde(default)]
    compressed_summary: bool,
    api_content: Option<String>,
    display_kind: Option<String>,
    display_metadata: Option<Given>,
    message_uid: Option<Given>,
    data_use: Option<Given>,
    repair_target: Option<i64>,
    db_row_snapshot: Option<String>,
    snapshot_from: Option<(usize, usize)>,
    #[serde(default)]
    restored_from_store: bool,
    #[serde(default)]
    tool_write_retry: bool,
    absorbed_message_uids: Option<Given>,
    tool_call_uids: Option<Given>,
    tool_call_uid: Option<Given>,
}

/// Hermes takes an empty id as a missing one. The types of Rust have no empty id, so it becomes `None` here.
impl MessageStep {
    fn into_batch_message(self) -> BatchMessage {
        let tool_calls = self
            .tool_calls
            .map_or_else(Vec::new, |calls| calls.json().to_items().unwrap());
        let message = OtherMessage {
            role: Role::from(self.role),
            content: self.content.content(),
            tool_calls: tool_calls.into_iter().map(Into::into).collect(),
            reasoning: Reasoning {
                text: self.reasoning,
                content: self.reasoning_content,
                details: self.reasoning_details.map(provider_json),
                codex_reasoning_items: self.codex_reasoning_items.map(provider_json),
                codex_message_items: self.codex_message_items.map(provider_json),
            },
            finish_reason: self.finish_reason,
            token_count: self.token_count,
            call_id: self
                .tool_call_id
                .map(|id| id.json().to_text().unwrap().into()),
            tool_name: self.tool_name,
            effect: self.effect_disposition.map(Effect::from),
        };
        let tool_call_uids = Given::object(self.tool_call_uids);
        let replay = if let Some(id) = self.repair_target {
            BatchReplay::Addressed {
                target: MessageId::new(id),
                snapshot: self.db_row_snapshot,
            }
        } else if let Some(snapshot) = self.db_row_snapshot {
            BatchReplay::Logical { snapshot }
        } else if self.restored_from_store {
            BatchReplay::Restored {
                tool_write_retry: self.tool_write_retry,
            }
        } else {
            BatchReplay::Fresh
        };
        BatchMessage {
            replay,
            message: NewMessage {
                body: message.into_role_type(),
                timestamp: self.timestamp.map(Timestamp::from_secs_f64),
                uid: self
                    .message_uid
                    .and_then(|uid| MessageUid::new(uid.json().to_text()?).ok()),
                details: MessageDetails {
                    platform_message_id: self
                        .platform_message_id
                        .and_then(|id| PlatformMessageId::new(id).ok()),
                    observed: self.observed,
                    compressed_summary: self.compressed_summary,
                    api_content: self.api_content,
                    display_kind: self.display_kind,
                    display_metadata: Given::object(self.display_metadata),
                },
            },
            links: MessageLinks {
                absorbed: self
                    .absorbed_message_uids
                    .and_then(|uids| uids.json().to_items())
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|uid| MessageUid::new(uid.to_text()?).ok())
                    .collect(),
                tool_calls: tool_call_uids
                    .iter()
                    .filter_map(|(id, uids)| Some((id.to_owned().into(), call_uids(uids)?)))
                    .collect(),
                answered_call: self
                    .tool_call_uid
                    .and_then(|uid| ToolCallUid::new(uid.json().to_text()?).ok()),
            },
            data_use: self.data_use.map_or_else(Vec::new, |values| {
                values
                    .json()
                    .to_items()
                    .unwrap()
                    .iter()
                    .map(|value| value.to_text().unwrap())
                    .collect()
            }),
        }
    }
}

fn call_uids(uids: &Json) -> Option<CallUids> {
    let uid = |json: &Json| ToolCallUid::new(json.to_text()?).ok();
    match uids.to_items() {
        Some(uids) => uids
            .iter()
            .map(uid)
            .collect::<Option<_>>()
            .map(CallUids::Each),
        None => uid(uids).map(CallUids::One),
    }
}

/// Hermes takes a text as JSON that is written already.
fn provider_json(value: Given) -> ProviderJson {
    let json = value.json();
    match json.to_text().map(Wtf8Buf::into_string) {
        Some(Ok(text)) => ProviderJson::Text(text),
        _ => ProviderJson::Value(json),
    }
}

fn session_id(text: String) -> SessionId {
    SessionId::new(text).unwrap()
}

#[test]
fn each_step_stores_and_reads_the_same_as_in_hermes() {
    let scenarios: Vec<Scenario> = serde_json::from_str(include_str!("steps.json")).unwrap();
    let answers: Vec<Value> = serde_json::from_str(include_str!("answers.json")).unwrap();
    assert_eq!(scenarios.len(), answers.len());
    let mut differences = Vec::new();
    let print_readings = std::env::var_os("FERRMES_STORAGE_TEST_READINGS").is_some();
    for (scenario, of_hermes) in scenarios.into_iter().zip(&answers) {
        let name = scenario.name.clone();
        let of_rust = answer(scenario);
        if print_readings {
            println!("storage reading: {of_rust}");
        }
        let strict = Config::new(CompareMode::Strict);
        if let Err(difference) = assert_json_matches_no_panic(&of_rust, of_hermes, strict) {
            differences.push(format!(
                "# {name} (left: Rust, right: Hermes)\n{difference}"
            ));
        }
    }
    assert!(differences.is_empty(), "{}", differences.join("\n\n"));
}

#[test]
fn a_new_chat_gets_its_stores_profile() {
    // OWN-025: Hermes derives the owner from the database path in the process's profile tree.
    const ROOT: &str = "FERRMES_PROFILE_STAMP_TEST_ROOT";
    if let Some(folder) = std::env::var_os(ROOT) {
        #[derive(Deserialize)]
        struct Stamp {
            home: String,
            requested: Option<String>,
            stored: Option<String>,
        }
        let stamps: Vec<Stamp> = serde_json::from_str(include_str!("profile_stamps.json")).unwrap();
        let mut differences = Vec::new();
        for (index, stamp) in stamps.into_iter().enumerate() {
            let home = Path::new(&folder).join(&stamp.home);
            fs::create_dir_all(&home).unwrap();
            let path = home.join("state.db");
            let options = StoreOptions {
                profile: Some("launcher".to_owned()),
                ..StoreOptions::default()
            };
            let mut store = Store::open(&path, options).unwrap();
            let id = session_id(format!("profile-{index}"));
            let mut chat = NewSession::new(id.clone(), Source::new("cli").unwrap());
            chat.details.profile_name = stamp.requested;
            store.create_session(&chat).unwrap();
            let saved = store.session(&id).unwrap().unwrap().details.profile_name;
            store.set_route(&id, &id, &Route::default()).unwrap();
            let routed = store.session(&id).unwrap().unwrap().details.profile_name;
            assert_eq!(
                routed, saved,
                "saving the route must preserve the chat owner"
            );
            if saved != stamp.stored {
                differences.push(format!(
                    "{}: Rust {saved:?}; Hermes {:?}",
                    stamp.home, stamp.stored
                ));
            }
        }
        assert!(differences.is_empty(), "{}", differences.join("\n"));
        return;
    }
    let folder = tempfile::tempdir().unwrap();
    let output = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_new_chat_gets_its_stores_profile",
            "--nocapture",
        ])
        .env(ROOT, folder.path())
        .env("HERMES_HOME", folder.path().join("hermes"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn answer(scenario: Scenario) -> Value {
    let home = tempfile::tempdir().unwrap();
    let log_path = home.path().join("log");
    // This program has one test. In a program with more tests, `tracing` can lose lines for a log of one thread.
    let log = tracing_subscriber::fmt()
        .without_time()
        .with_ansi(false)
        .with_max_level(tracing::Level::TRACE)
        .with_writer(Mutex::new(File::create(&log_path).unwrap()))
        .finish();
    let _log = tracing::subscriber::set_default(log);
    let path = home.path().join("state.db");
    let open = || Store::open(&path, StoreOptions::default()).unwrap();
    let mut store = open();
    let start = Timestamp::now().as_secs_f64();
    let mut errors = Vec::new();
    let mut batches = Vec::new();
    let mut tips = Vec::new();
    for step in scenario.steps {
        errors.push(if let Step::Reopen(()) = step {
            store.close().unwrap();
            store = open();
            None
        } else {
            step_error(&mut store, &path, step, &mut batches, &mut tips)
        });
    }
    let read: Vec<_> = scenario
        .read
        .into_iter()
        .map(|id| {
            let id = session_id(id);
            let chat = store
                .session(&id)
                .map(|chat| chat.map_or(Value::Null, shown_session));
            let messages = store.messages(&id);
            let messages = messages.map(|messages| messages.iter().map(shown_message).collect());
            json!({"chat": or_error(chat), "messages": or_error(messages)})
        })
        .collect();
    let mut answer = json!({
        "name": scenario.name, "errors": errors, "stored": stored(&path), "read": read,
    });
    if scenario.record_tips {
        answer["tips"] = tips.into();
    }
    if !batches.is_empty() {
        answer["batches"] = batches.into();
    }
    let log = fs::read_to_string(log_path).unwrap();
    if !log.is_empty() {
        // Python has a longer name for this level.
        let lines = log
            .lines()
            .map(|line| line.replacen(" WARN ", "WARNING ", 1));
        answer["log"] = lines.collect();
    }
    Settle {
        start,
        end: Timestamp::now().as_secs_f64(),
        names: HashMap::new(),
    }
    .settle(answer)
}

fn or_error(read: Result<Value, StoreError>) -> Value {
    read.unwrap_or_else(|error| json!({"error": name_in_hermes(&error)}))
}

fn name_in_hermes(error: &StoreError) -> &'static str {
    match error {
        StoreError::NoSession(_) => "SessionRowMissing",
        StoreError::Retired(_) => "RetiredSessionError",
        StoreError::ClosedByCompression { .. } => "CompressionClosed",
        StoreError::ContentIntegerOutOfRange
        | StoreError::InfiniteInteger
        | StoreError::TooLarge => "OverflowError",
        StoreError::HalfCharacter => "UnicodeEncodeError",
        StoreError::WrongType(_) => "TypeError",
        StoreError::MissingBatchAddress => "KeyError",
        StoreError::NoRole
        | StoreError::InvalidInteger
        | StoreError::InvalidNumber(_)
        | StoreError::Json(JsonError::TooManyDigits(_)) => "ValueError",
        StoreError::Json(JsonError::NotText) => "UnicodeDecodeError",
        error => match error.sqlite_problem() {
            Some(SqliteProblem::Damaged) => "CorruptStoreError",
            Some(SqliteProblem::Permanent) => "PermanentStoreError",
            _ => panic!("{error:?}"),
        },
    }
}

/// Does a step. Returns the name that Hermes has for the error.
fn step_error(
    store: &mut Store,
    path: &Path,
    step: Step,
    batches: &mut Vec<Value>,
    tips: &mut Vec<String>,
) -> Option<&'static str> {
    let result = match step {
        Step::Create(session) => store.create_session(&session.into_session()),
        Step::Append { chat, message } => {
            // `append` of Hermes drops the values that only a group stores. Its type in Rust has no place for them.
            let message = message.into_batch_message().message;
            store.append(&session_id(chat), &message).map(|_| ())
        }
        Step::AppendBatch {
            chat,
            messages,
            chunk_rows,
            record,
        } => {
            let messages: Vec<_> = messages
                .into_iter()
                .map(|mut message| {
                    if let Some((batch, index)) = message.snapshot_from {
                        message.db_row_snapshot = batches[batch]["rows"][index]["snapshot"]
                            .as_str()
                            .map(str::to_owned);
                    }
                    message.into_batch_message()
                })
                .collect();
            if record {
                match store.append_batch_with(&session_id(chat), &messages, chunk_rows) {
                    Ok(rows) => {
                        batches
                            .push(json!({"rows": rows.iter().map(batch_row).collect::<Vec<_>>()}));
                        Ok(())
                    }
                    Err(error) => {
                        let uids = error.uids.iter().map(|uids| json!({
                            "message_uid": uids.message.as_ref().map(|uid| uid.as_wtf8().as_str().unwrap()),
                            "tool_call_uids": call_uids_text(&uids.links.tool_calls).map(|raw| shown(&Json::parse(&raw).unwrap())),
                            "tool_call_uid": uids.links.answered_call.as_ref().map(|uid| uid.as_wtf8().as_str().unwrap()),
                        })).collect::<Vec<_>>();
                        batches.push(json!({"rows": error.committed.iter().map(batch_row).collect::<Vec<_>>(), "uids": uids}));
                        Err(*error.source)
                    }
                }
            } else {
                store.append_batch(&session_id(chat), &messages).map(|_| ())
            }
        }
        Step::AppendLegacyBatch { chat, messages } => {
            let messages: Vec<_> = messages
                .into_iter()
                .map(|mut message| {
                    message.tool_calls = message.tool_calls.map(|calls| {
                        let calls = calls.json();
                        let normalized = calls
                            .to_text()
                            .map_or(calls, |text| Json::parse_wtf8(&text).unwrap());
                        Given::Json(normalized)
                    });
                    message.into_batch_message()
                })
                .collect();
            store.append_batch(&session_id(chat), &messages).map(|_| ())
        }
        Step::Sql(statement) => {
            let conn = Connection::open(path).unwrap();
            // As in Python, where a new connection does not look at foreign keys.
            conn.pragma_update(None, "foreign_keys", false).unwrap();
            conn.execute(&statement, []).unwrap();
            Ok(())
        }
        Step::Reopen(()) => unreachable!("this step needs the store itself"),
    };
    if let Err(StoreError::ClosedByCompression { tip, .. }) = &result {
        tips.push(tip.as_str().to_owned());
    }
    result.err().map(|error| name_in_hermes(&error))
}

fn shown_content(content: &Content) -> Value {
    match content {
        Content::Empty => Value::Null,
        Content::Text(text) => text.clone().into(),
        Content::Json(json) => shown(json),
        Content::Bytes(bytes) => shown_bytes(bytes),
    }
}

fn batch_row(row: &Appended) -> Value {
    let canonical = row.canonical.as_ref().map(|value| match value {
        CanonicalRow::Content(content) => {
            json!({"content": shown_content(content), "_content_only": true})
        }
        CanonicalRow::Metadata { kind, values } => {
            let mut canonical = json!({"_metadata_only": true});
            if let Some(kind) = kind {
                canonical["display_kind"] = kind.clone().into();
            }
            if let Some(values) = values {
                canonical["display_metadata"] = shown(&Json::from(values));
            }
            canonical
        }
        CanonicalRow::Version(row) => {
            let mut canonical = shown_message(row);
            let fields = canonical.as_object_mut().unwrap();
            fields.remove("id");
            fields.remove("timestamp");
            fields.retain(|name, _| {
                matches!(
                    name.as_str(),
                    "role"
                        | "content"
                        | "reasoning"
                        | "reasoning_content"
                        | "tool_call_id"
                        | "tool_name"
                        | "effect_disposition"
                        | "token_count"
                        | "finish_reason"
                        | "display_kind"
                        | "display_metadata"
                        | "api_content"
                        | "tool_calls"
                        | "message_uid"
                )
            });
            if let Message::Assistant(assistant) = &row.body {
                for (name, sidecar) in [
                    ("reasoning_details", &assistant.reasoning.details),
                    (
                        "codex_reasoning_items",
                        &assistant.reasoning.codex_reasoning_items,
                    ),
                    (
                        "codex_message_items",
                        &assistant.reasoning.codex_message_items,
                    ),
                ] {
                    if let Some(ProviderJson::Value(json)) = sidecar {
                        fields.insert(name.to_owned(), shown(json));
                    }
                }
            }
            canonical
        }
    });
    let disposition = match row.disposition {
        RowDisposition::Appended => "appended",
        RowDisposition::Repaired => "repaired",
        RowDisposition::Adopted => "adopted",
    };
    json!({"id": row.id.get(), "timestamp": row.timestamp.as_secs_f64(), "disposition": disposition,
           "snapshot": row.snapshot, "canonical": canonical, "message_uid": row.uid.as_ref().map(|uid| uid.as_wtf8().as_str().unwrap()),
           "tool_call_uids": call_uids_text(&row.links.tool_calls).map(|raw| shown(&Json::parse(&raw).unwrap())),
           "tool_call_uid": row.links.answered_call.as_ref().map(|uid| uid.as_wtf8().as_str().unwrap())})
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
                    ValueRef::Real(number) => shown(&number.into()),
                    ValueRef::Text(text) => String::from_utf8_lossy(text).into(),
                    ValueRef::Blob(bytes) => base16ct::lower::encode_string(bytes).into(),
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

/// The values that are there, and the unusual ones under the names that Hermes has for them.
fn filled(mut values: Value, unusual: UnusualValues) -> Value {
    let filled = values.as_object_mut().unwrap();
    filled.retain(|_, value| !value.is_null());
    for (column, value) in unusual {
        let name = if column == "origin_json" {
            "origin"
        } else {
            column
        };
        let value = match value {
            StoredValue::Integer(number) => number.into(),
            StoredValue::Real(number) => shown(&number.into()),
            StoredValue::Text(text) => text.into(),
            StoredValue::Bytes(bytes) => shown_bytes(&bytes),
            StoredValue::Json(json) => shown(&json),
        };
        let earlier = filled.insert(name.to_owned(), value);
        assert_eq!(earlier, None, "{name} has a usual value too");
    }
    values
}

/// As `shown` in `store_oracle.py`.
fn shown(json: &Json) -> Value {
    match serde_json::from_str::<Value>(json.as_str()) {
        Ok(value) if Json::from(value.clone()) == *json => value,
        _ => json!({"$json": json.as_str()}),
    }
}

fn shown_bytes(bytes: &[u8]) -> Value {
    json!({"$bytes": base16ct::lower::encode_string(bytes)})
}

fn shown_object(object: &JsonObject) -> Option<Value> {
    (!object.is_empty()).then(|| shown(&object.into()))
}

fn shown_session(session: Session) -> Value {
    let (config, is_damaged) = match session.model_config {
        ModelConfig::Known(config) => (config, false),
        ModelConfig::Damaged => (JsonObject::default(), true),
    };
    let SessionDetails {
        route,
        model,
        system_prompt,
        cwd,
        git_repo_root,
        profile_name,
    } = session.details;
    let mut shown = json!({
        "created_source": session.created_source.as_ref().map(Source::as_str),
        "user_id": route.user_id,
        "session_key": route.session_key,
        "chat_id": route.chat_id,
        "chat_type": route.chat_type,
        "thread_id": route.thread_id,
        "display_name": route.display_name,
        "origin": shown_object(&route.origin),
        "model": model,
        "model_config": shown_object(&config),
        "model_config_corrupt": is_damaged,
        "system_prompt": system_prompt,
        "cwd": cwd,
        "git_repo_root": git_repo_root,
        "profile_name": profile_name,
        "transport_profile": route.transport_profile,
        "started_at": session.started_at.as_secs_f64(),
        "ended_at": session.ended_at.map(Timestamp::as_secs_f64),
        "end_reason": session.end_reason,
        "message_count": session.message_count,
        "tool_call_count": session.tool_call_count,
    });
    if !session.unusual.contains_key("source") {
        shown["source"] = session.source.as_ref().map_or("", Source::as_str).into();
    }
    filled(shown, session.unusual)
}

fn shown_message(stored: &StoredMessage) -> Value {
    let StoredMessage { details, links, .. } = stored;
    let mut shown = json!({
        "id": shown(&Json::parse(&stored.id.to_string()).unwrap()),
        "timestamp": stored.timestamp.map(|time| self::shown(&time.as_secs_f64().into())),
        "platform_message_id": details.platform_message_id.as_ref().map(PlatformMessageId::as_str),
        "observed": details.observed,
        "compressed_summary": details.compressed_summary,
        "api_content": details.api_content,
        "display_kind": details.display_kind,
        "display_metadata": shown_object(&details.display_metadata),
        "message_uid": stored.uid.as_ref().map(|uid| uid.as_wtf8().as_str().unwrap()),
        "absorbed_message_uids": absorbed_text(&links.absorbed),
        "tool_call_uids": call_uids_text(&links.tool_calls),
        "tool_call_uid": links.answered_call.as_ref().map(|uid| uid.as_wtf8().as_str().unwrap()),
    });
    let body = match stored.body.clone() {
        Message::System(message) => OtherMessage::new(Role::System, message.content),
        Message::User(message) => OtherMessage::new(Role::User, message.content),
        Message::Assistant(message) => OtherMessage {
            tool_calls: message.tool_calls,
            reasoning: message.reasoning,
            finish_reason: message.finish_reason,
            token_count: message.token_count,
            ..OtherMessage::new(Role::Assistant, message.content)
        },
        Message::Tool(message) => OtherMessage {
            call_id: message.call_id,
            tool_name: message.tool_name,
            effect: message.effect,
            ..OtherMessage::new(Role::Tool, message.content)
        },
        Message::Other(message) => *message,
    };
    let calls: Json = body.tool_calls.iter().map(ToolCall::as_json).collect();
    let provider_json = |json: Option<ProviderJson>| {
        json.map(|json| match json {
            ProviderJson::Text(text) => text,
            ProviderJson::Value(json) => json.as_str().to_owned(),
        })
    };
    let of_role = json!({
        "content": shown_content(&body.content),
        "tool_calls": (!body.tool_calls.is_empty()).then(|| self::shown(&calls)),
        "reasoning": body.reasoning.text,
        "reasoning_content": body.reasoning.content,
        "reasoning_details": provider_json(body.reasoning.details),
        "codex_reasoning_items": provider_json(body.reasoning.codex_reasoning_items),
        "codex_message_items": provider_json(body.reasoning.codex_message_items),
        "finish_reason": body.finish_reason,
        "token_count": body.token_count,
        "tool_call_id": body.call_id.map(|id| id.as_wtf8().as_str().unwrap().to_owned()),
        "tool_name": body.tool_name,
        "effect_disposition": body.effect.as_ref().map(Effect::as_str),
    });
    let all = shown.as_object_mut().unwrap();
    all.extend(of_role.as_object().unwrap().clone());
    if !stored.unusual.contains_key("role") {
        all.insert("role".to_owned(), body.role.as_str().into());
    }
    filled(shown, stored.unusual.clone())
}

/// Hermes gives the text of the cell to a reader.
fn absorbed_text(uids: &[MessageUid]) -> Option<String> {
    let json: Json = uids.iter().map(|uid| Json::from(uid.as_wtf8())).collect();
    (!uids.is_empty()).then(|| json.to_string())
}

fn call_uids_text(uids: &ToolCallUids) -> Option<String> {
    let uid = |uid: &ToolCallUid| Json::from(uid.as_wtf8());
    let object: JsonObject = uids
        .iter()
        .map(|(id, uids)| {
            let uids = match uids {
                CallUids::One(one) => uid(one),
                CallUids::Each(each) => each.iter().map(uid).collect(),
            };
            (id.as_wtf8().to_owned(), uids)
        })
        .collect();
    (!uids.is_empty()).then(|| Json::from(&object).to_string())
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
                    .map(|(name, value)| {
                        let value = if name == "snapshot" {
                            value
                        } else {
                            self.settle(value)
                        };
                        (name, value)
                    })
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
