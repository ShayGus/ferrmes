//! The form of the messages of the protocol: the card of an agent, JSON-RPC, tasks and events.
//!
//! It is version 1.0 of the protocol. The bot also reads the parts of a message of the versions before.

use chrono::Utc;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::gateway::{
    apps::kit::text_of,
    python::{strip, whole_number, write_json_line},
    rules::{
        Rule,
        live::Live,
        macros::{flow, plain},
        values::{Plain, is_true},
    },
};

const VERSION: &str = "1.0";

pub(super) const SUBMITTED: &str = "TASK_STATE_SUBMITTED";
pub(super) const WORKING: &str = "TASK_STATE_WORKING";
pub(super) const INPUT_REQUIRED: &str = "TASK_STATE_INPUT_REQUIRED";
pub(super) const COMPLETED: &str = "TASK_STATE_COMPLETED";
pub(super) const FAILED: &str = "TASK_STATE_FAILED";
pub(super) const CANCELED: &str = "TASK_STATE_CANCELED";
pub(super) const REJECTED: &str = "TASK_STATE_REJECTED";

pub(super) const ERR_PARSE: i64 = -32700;
pub(super) const ERR_INVALID_PARAMS: i64 = -32602;
pub(super) const ERR_METHOD_NOT_FOUND: i64 = -32601;
pub(super) const ERR_TASK_NOT_FOUND: i64 = -32001;
pub(super) const ERR_TASK_NOT_CANCELABLE: i64 = -32002;
pub(super) const ERR_UNAUTHORIZED: i64 = -32050;
pub(super) const ERR_RATE_LIMITED: i64 = -32051;
pub(super) const ERR_UNTRUSTED_PEER: i64 = -32052;

/// More turns than this in one conversation look like two bots that answer each other without end.
const MOST_TURNS: i64 = 20;

/// A function of the protocol.
macro_rules! rule {
    ($name:literal, || $work:expr) => {
        plain!(concat!("plugins.platforms.a2a.protocol:", $name), &[], || $work)
    };
    ($name:literal, |$($param:ident: $type:ty),*| $work:expr) => {
        plain!(concat!("plugins.platforms.a2a.protocol:", $name), &[], |call $(, $param: $type)*| $work)
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.a2a.protocol:_env_int",
        |call, name: String, default: i64| async {
            let value = Live::name(call, "os:getenv")
                .call("", (name, default))
                .await?;
            Ok(whole_number(&value).unwrap_or(default))
        }
    ),
    plain!(
        "plugins.platforms.a2a.protocol:max_pingpong_turns",
        &["$env:A2A_MAX_PINGPONG_TURNS"],
        |call| {
            let most: Option<Value> = call.maybe("$env:A2A_MAX_PINGPONG_TURNS").ok()?;
            most.as_ref()
                .and_then(whole_number)
                .unwrap_or(5)
                .clamp(1, MOST_TURNS)
        }
    ),
    rule!("now_iso", || now()),
    plain!(
        "plugins.platforms.a2a.protocol:build_agent_card",
        &["$env:A2A_PROVIDER_ORG", "$env:A2A_PROVIDER_URL"],
        |call, name: Plain, url: String, description: Plain, skills: Plain, tenant: Plain| {
            let company: Option<String> = call.maybe("$env:A2A_PROVIDER_ORG").ok()?;
            let place: Option<String> = call.maybe("$env:A2A_PROVIDER_URL").ok()?;
            let place = place.filter(|place| !place.is_empty());
            let mut way =
                json!({"url": url, "protocolBinding": "JSONRPC", "protocolVersion": VERSION});
            if is_true(&tenant.0) {
                way["tenant"] = tenant.0;
            }
            let skills = Some(skills.0).filter(is_true).unwrap_or_else(|| json!([]));
            let mut card = json!({
                "name": name.0,
                "description": description.0,
                "url": url,
                "version": "1.0.0",
                "provider": {
                    "organization": company.unwrap_or_else(|| "Hermes Agent".to_owned()),
                    "url": place.unwrap_or(url),
                },
                "supportedInterfaces": [way],
                "capabilities": {
                    "streaming": call.get::<Value>("streaming")?,
                    "pushNotifications": call.get::<Value>("push_notifications")?,
                    "stateTransitionHistory": false,
                    "extendedAgentCard": false,
                },
                "defaultInputModes": ["text/plain"],
                "defaultOutputModes": ["text/plain"],
                "skills": skills,
            });
            if is_true(&call.get("auth_required")?) {
                card["securitySchemes"] = json!({"bearer": {"type": "http", "scheme": "bearer"}});
                card["security"] = json!([{"bearer": []}]);
            }
            Plain(card)
        }
    ),
    rule!("skills_from_toolsets", |toolsets: Plain| Plain(skills(
        &toolsets.0
    )?)),
    rule!("jsonrpc_result", |req_id: Plain, result: Plain| Plain(
        result_of(&req_id.0, &result.0)
    )),
    rule!(
        "jsonrpc_error",
        |req_id: Plain, code: i64, message: Plain| Plain(
            json!({"jsonrpc": "2.0", "id": req_id.0, "error": {"code": code, "message": message.0}})
        )
    ),
    rule!("send_message_response", |payload: Plain| Plain(
        response_with(&payload.0)
    )),
    rule!("unwrap_send_message_response", |result: Plain| Plain(
        inside(result.0)
    )),
    rule!("stream_task", |task: Plain| Plain(json!({"task": task.0}))),
    rule!("new_task_id", || new_task()),
    rule!("new_context_id", || new_context()),
    rule!("message_context_id", |scope: String, message_id: String| {
        context_of_message(&scope, &message_id)
    }),
    rule!("text_part", |text: String| text_part(&text)),
    rule!(
        "text_message",
        |role: String, text: String, context_id: Plain| Plain(text_message(
            &role,
            &text,
            &context_id.0
        ))
    ),
    rule!("_file_note", |fname: Plain, body: String, mtype: Plain| {
        file_note(&text_of(Some(&fname.0)), &body, &text_of(Some(&mtype.0)))
    }),
    rule!("_json_or_str", |data: Plain| json_text(&data.0)?),
    rule!("extract_text", |message_or_params: Plain| text_in(
        &message_or_params.0
    )?),
    rule!("extract_message_id", |params: Plain| message_id(&params.0)?),
    rule!("extract_context_id", |params: Plain| context_id(&params.0)?),
    rule!("build_task", |task_id: String,
                         context_id: String,
                         state: String,
                         agent_text: String| {
        task(&task_id, &context_id, &state, &agent_text)
    }),
    rule!("status_update", |task_id: String,
                            context_id: String,
                            state: String,
                            text: String| {
        status_update(&task_id, &context_id, &state, &text)
    }),
    rule!(
        "artifact_update",
        |task_id: String, context_id: String, text: String| {
            artifact_update(&task_id, &context_id, &text)
        }
    ),
    rule!("sse_data", |payload: Plain, req_id: Plain| event(
        &payload.0, &req_id.0
    )?),
    rule!("sse_done", || END),
    plain!(
        "plugins.platforms.a2a.protocol:TaskStore.to_task",
        &[],
        |call, rec: Map<String, Value>, include_artifacts: Value| {
            shown(&rec, is_true(&include_artifacts))?
        }
    ),
];

/// The comment at the end of a stream. An empty event would make a client read it as JSON.
pub(super) const END: &str = ": done\n\n";

/// `coerce_port(value or default, default)` for a value of JSON.
pub(super) fn count_in(value: Option<&Value>, default: i64) -> i64 {
    let value = value.filter(|value| is_true(value));
    value.and_then(whole_number).unwrap_or(default)
}

pub(super) fn is_terminal(state: &str) -> bool {
    [COMPLETED, FAILED, CANCELED, REJECTED].contains(&state)
}

/// The time with thousandths of a second.
pub(super) fn now() -> String {
    Utc::now().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

pub(super) fn new_task() -> String {
    format!("task-{}", &new_id()[..16])
}

pub(super) fn new_context() -> String {
    format!("ctx-{}", &new_id()[..16])
}

/// The number of a callback address.
pub(super) fn new_config() -> String {
    format!("cfg-{}", &new_id()[..12])
}

/// The conversation that a first message opens. The message gives it its name, so a second try opens the same one.
pub(super) fn context_of_message(scope: &str, message: &str) -> String {
    let sum = Sha256::digest(format!("{scope}\0{message}"));
    format!("ctx-{}", &base16ct::lower::encode_string(&sum)[..16])
}

/// What the agent can do, from the groups of its tools.
pub(super) fn skills(groups: &Value) -> Option<Value> {
    let none = Map::new();
    let of_list: Map<_, _>;
    let groups = match groups {
        Value::Null => &none,
        Value::Object(groups) => groups,
        Value::Array(names) => {
            let names = names
                .iter()
                .map(|name| Some((name.as_str()?.to_owned(), json!([]))));
            of_list = names.collect::<Option<_>>()?;
            &of_list
        }
        _ => return None,
    };
    let mut groups: Vec<_> = groups.iter().collect();
    groups.sort_by_key(|(name, _)| *name);
    let skills = groups.into_iter().map(|(name, tools)| {
        let tools = match tools {
            Value::Array(tools) => tools.as_slice(),
            tools if !is_true(tools) => &[],
            _ => return None,
        };
        let tools = tools.iter().take(10).map(|tool| match tool {
            Value::String(tool) => Some(tool.clone()),
            _ => None,
        });
        let tags: Vec<_> = [Some(name.clone())]
            .into_iter()
            .chain(tools)
            .collect::<Option<_>>()?;
        Some(json!({
            "id": format!("toolset.{name}"),
            "name": name,
            "description": format!("Hermes '{name}' capabilities"),
            "tags": tags,
        }))
    });
    let skills: Vec<_> = skills.collect::<Option<_>>()?;
    if skills.is_empty() {
        let general = "General-purpose conversational agent";
        return Some(
            json!([{"id": "general", "name": "general", "description": general, "tags": ["general"]}]),
        );
    }
    Some(skills.into())
}

pub(super) fn result_of(id: &Value, result: &Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

pub(super) fn error_of(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

/// The answer to a new message: a task or a message.
pub(super) fn response_with(payload: &Value) -> Value {
    let is_task = ["status", "id"]
        .iter()
        .all(|name| payload.get(name).is_some_and(is_true));
    if is_task {
        json!({"task": payload})
    } else {
        json!({"message": payload})
    }
}

/// The task or the message in an answer. An old agent gives it without a name.
pub(super) fn inside(mut result: Value) -> Value {
    for name in ["task", "message"] {
        if result.get(name).is_some_and(Value::is_object) {
            return result[name].take();
        }
    }
    result
}

fn text_part(text: &str) -> Value {
    json!({"text": text, "mediaType": "text/plain"})
}

pub(super) fn text_message(role: &str, text: &str, context: &Value) -> Value {
    let mut message = json!({"role": role, "parts": [text_part(text)], "messageId": new_id()});
    if is_true(context) {
        message["contextId"] = context.clone();
    }
    message
}

fn file_note(name: &str, body: &str, kind: &str) -> String {
    let label = if name.is_empty() {
        "[file]".to_owned()
    } else {
        format!("[file: {name}]")
    };
    let kind = if kind.is_empty() {
        String::new()
    } else {
        format!(" ({kind})")
    };
    format!("{label} {body}{kind}")
}

/// `json.dumps(value, ensure_ascii=False)`.
pub(super) fn json_text(value: &Value) -> Option<String> {
    let mut text = Vec::new();
    write_json_line(&mut text, value).ok()?;
    String::from_utf8(text).ok()
}

/// The text of a message, of a task or of the parameters of a request. A file is its address or its name. `None` is a
/// form that Python refuses with an error.
pub(super) fn text_in(value: &Value) -> Option<String> {
    let message = value.as_object()?.get("message").unwrap_or(value);
    let parts = match message.get("parts") {
        Some(Value::Array(parts)) => parts.as_slice(),
        None | Some(Value::Object(_) | Value::String(_)) => &[],
        Some(_) => return None,
    };
    let mut texts = Vec::new();
    for part in parts.iter().filter_map(Value::as_object) {
        texts.extend(text_of_part(part)?);
    }
    Some(strip(&texts.join("\n")).to_owned())
}

/// The outer `None` is an error, and the inner one is a part without a known kind.
#[expect(clippy::option_option, reason = "these are two different things")]
fn text_of_part(part: &Map<String, Value>) -> Option<Option<String>> {
    let first = |part: &Map<String, Value>, names: &[&str]| {
        let texts = names.iter().map(|name| text_of(part.get(*name)));
        texts
            .into_iter()
            .find(|text| !text.is_empty())
            .unwrap_or_default()
    };
    if let Some(Value::String(text)) = part.get("text") {
        return Some(Some(text.clone()));
    }
    if let Some(Value::String(url)) = part.get("url").filter(|url| is_true(url)) {
        let name = first(part, &["filename", "name"]);
        return Some(Some(file_note(
            &name,
            url,
            &first(part, &["mediaType", "mimeType"]),
        )));
    }
    if let Some(Value::Object(file)) = part.get("file")
        && let Some(Value::String(url)) = file.get("fileWithUri")
    {
        return Some(Some(file_note(
            &first(file, &["name"]),
            url,
            &first(file, &["mimeType"]),
        )));
    }
    if let Some(Value::String(raw)) = part.get("raw") {
        let size = format!("{} bytes base64-encoded", raw.chars().count());
        return Some(Some(file_note(
            &first(part, &["filename"]),
            &size,
            &first(part, &["mediaType"]),
        )));
    }
    let Some(data) = part.get("data").filter(|data| !data.is_null()) else {
        return Some(None);
    };
    let kind = Some(first(part, &["mediaType"])).filter(|kind| !kind.is_empty());
    let kind = kind.unwrap_or_else(|| "application/json".to_owned());
    Some(Some(format!("[data ({kind})]\n{}", json_text(data)?)))
}

/// The number that the other agent gave its message. A second try has the same.
pub(super) fn message_id(params: &Value) -> Option<String> {
    let message = params.as_object()?.get("message");
    Some(text_of(
        message.and_then(|message| message.get("messageId")),
    ))
}

/// The conversation, in the message or, for an old agent, beside it.
pub(super) fn context_id(params: &Value) -> Option<String> {
    let params = params.as_object()?;
    let context = text_of(
        params
            .get("message")
            .and_then(|message| message.get("contextId")),
    );
    if context.is_empty() {
        Some(text_of(params.get("contextId")))
    } else {
        Some(context)
    }
}

/// A task as the other agent sees it.
pub(super) fn task(id: &str, context: &str, state: &str, text: &str) -> Value {
    let mut task =
        json!({"id": id, "contextId": context, "status": {"state": state, "timestamp": now()}});
    if !text.is_empty() {
        task["status"]["message"] = text_message("ROLE_AGENT", text, &context.into());
        if state == COMPLETED {
            task["artifacts"] = json!([artifact(text)]);
        }
    }
    task
}

fn artifact(text: &str) -> Value {
    json!({"artifactId": new_id(), "parts": [text_part(text)]})
}

pub(super) fn status_update(id: &str, context: &str, state: &str, text: &str) -> Value {
    let mut status = json!({"state": state, "timestamp": now()});
    if !text.is_empty() {
        status["message"] = text_message("ROLE_AGENT", text, &context.into());
    }
    json!({"statusUpdate": {"taskId": id, "contextId": context, "status": status}})
}

pub(super) fn artifact_update(id: &str, context: &str, text: &str) -> Value {
    json!({"artifactUpdate": {"taskId": id, "contextId": context, "artifact": artifact(text)}})
}

/// One event of a stream. An event for a request has its number.
pub(super) fn event(payload: &Value, id: &Value) -> Option<String> {
    let text = if id.is_null() {
        json_text(payload)
    } else {
        json_text(&result_of(id, payload))
    };
    text.map(|text| format!("data: {text}\n\n"))
}

/// A saved task as the other agent sees it.
pub(super) fn shown(saved: &Map<String, Value>, has_artifacts: bool) -> Option<Value> {
    let text = |name: &str| saved.get(name)?.as_str();
    let reply = match saved.get("reply") {
        None => "",
        Some(reply) => reply.as_str()?,
    };
    let mut task = task(text("task_id")?, text("context_id")?, text("state")?, reply);
    if !has_artifacts && let Some(task) = task.as_object_mut() {
        task.shift_remove("artifacts");
    }
    Some(task)
}
