//! A2A v1.0 task, message and event formats from Hermes v1.0.8.
//! See test-kit/HERMES-LICENSE.
use crate::{
    python::{self, truth},
    wire_json,
};
use chrono::{SecondsFormat, Utc};
use serde_json::{Value, json};
use sha2::{Digest as _, Sha256};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub(super) const PARSE: i32 = -32700;
pub(super) const INVALID: i32 = -32602;
pub(super) const NOT_FOUND: i32 = -32001;
pub(super) const UNAUTHORIZED: i32 = -32050;
pub const SSE_DONE: &str = ": done\n\n";

#[must_use]
pub fn error(id: &Value, code: i32, message: &str) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
}

#[must_use]
pub fn result(id: &Value, value: Value) -> Value {
    let mut answer = json!({"jsonrpc":"2.0","id":id});
    answer["result"] = value;
    answer
}

#[must_use]
pub fn data(id: &Value, value: Value) -> String {
    let envelope = if id.is_null() {
        value
    } else {
        result(id, value)
    };
    format!("data: {}\n\n", wire_json::utf8(&envelope, false))
}

pub(super) fn text(value: &Value) -> String {
    if truth(value) {
        python::json_str(value)
    } else {
        String::new()
    }
}
pub(super) fn either(first: &Value, second: &Value) -> String {
    text(if truth(first) { first } else { second })
}

fn file_note(name: &str, body: &str, media: &str) -> String {
    let mut label = if name.is_empty() {
        "[file]".to_owned()
    } else {
        format!("[file: {name}]")
    };
    label.push(' ');
    label.push_str(body);
    if !media.is_empty() {
        label.push_str(" (");
        label.push_str(media);
        label.push(')');
    }
    label
}

fn part(entry: &Value) -> Option<String> {
    if let Some(content) = entry["text"].as_str() {
        return Some(content.to_owned());
    }
    if let Some(url) = entry["url"].as_str().filter(|s| !s.is_empty()) {
        return Some(file_note(
            &either(&entry["filename"], &entry["name"]),
            url,
            &either(&entry["mediaType"], &entry["mimeType"]),
        ));
    }
    let legacy = &entry["file"];
    if let Some(url) = legacy["fileWithUri"].as_str() {
        return Some(file_note(
            &text(&legacy["name"]),
            url,
            &text(&legacy["mimeType"]),
        ));
    }
    if let Some(raw) = entry["raw"].as_str() {
        return Some(file_note(
            &text(&entry["filename"]),
            &format!("{} bytes base64-encoded", raw.chars().count()),
            &text(&entry["mediaType"]),
        ));
    }
    let payload = &entry["data"];
    if payload.is_null() {
        return None;
    }
    let media = either(&entry["mediaType"], &json!("application/json"));
    Some(format!(
        "[data ({media})]\n{}",
        wire_json::utf8(payload, false)
    ))
}

#[must_use]
pub fn message(params: &Value) -> String {
    let msg = params.get("message").unwrap_or(params);
    let parts = msg["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(part)
        .collect::<Vec<_>>();
    python::strip(&parts.join("\n")).to_owned()
}

#[must_use]
pub fn extract_context_id(params: &Value) -> String {
    either(&params["message"]["contextId"], &params["contextId"])
}

#[must_use]
pub fn extract_message_id(params: &Value) -> String {
    text(&params["message"]["messageId"])
}

pub(super) fn digest(prefix: &str, id: &str) -> String {
    let mut hash = Sha256::new();
    hash.update(prefix);
    hash.update([0]);
    hash.update(id);
    base16ct::lower::encode_string(&hash.finalize())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum State {
    Submitted,
    Working,
    InputRequired,
    Completed,
    Failed,
    Canceled,
    Rejected,
}

impl State {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Submitted => "TASK_STATE_SUBMITTED",
            Self::Working => "TASK_STATE_WORKING",
            Self::InputRequired => "TASK_STATE_INPUT_REQUIRED",
            Self::Completed => "TASK_STATE_COMPLETED",
            Self::Failed => "TASK_STATE_FAILED",
            Self::Canceled => "TASK_STATE_CANCELED",
            Self::Rejected => "TASK_STATE_REJECTED",
        }
    }
    pub(super) fn terminal(self) -> bool {
        matches!(
            self,
            Self::Completed | Self::Failed | Self::Canceled | Self::Rejected
        )
    }
}

#[derive(Clone, Debug)]
pub(super) struct Outcome {
    pub state: State,
    pub reply: String,
}

impl Outcome {
    pub(super) fn new(state: State, reply: impl Into<String>) -> Self {
        Self {
            state,
            reply: reply.into(),
        }
    }
    pub(super) fn failed(reason: &str) -> Self {
        Self::new(State::Failed, reason)
    }
    pub(super) fn clarification(&mut self) {
        const MARKER: &str = "[INPUT_REQUIRED]";
        let reply = python::strip_start(&self.reply);
        if self.state == State::Completed
            && reply
                .get(..MARKER.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(MARKER))
        {
            self.state = State::InputRequired;
            self.reply = python::strip(&reply[MARKER.len()..]).to_owned();
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Identity {
    pub task: String,
    pub context: String,
}

/// Generate fresh message and artifact IDs even when re-reading an old task.
#[derive(Default)]
pub(super) enum Wire {
    #[default]
    Live,
    #[cfg(test)]
    Recorded(std::sync::atomic::AtomicU64),
}

impl Wire {
    pub(super) fn time(&self) -> f64 {
        match self {
            Self::Live => SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or_else(|e| -e.duration().as_secs_f64(), |t| t.as_secs_f64()),
            #[cfg(test)]
            Self::Recorded(_) => 1_767_225_600.25,
        }
    }
    pub(super) fn iso(&self) -> String {
        match self {
            Self::Live => Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            #[cfg(test)]
            Self::Recorded(_) => "2026-01-01T00:00:00.250Z".to_owned(),
        }
    }
    fn uuid(&self) -> String {
        match self {
            Self::Live => Uuid::new_v4().simple().to_string(),
            #[cfg(test)]
            Self::Recorded(next) => {
                let seq = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                format!("{seq:012x}4abc8abc0123456789ab")
            }
        }
    }
    pub(super) fn task_id(&self) -> String {
        format!("task-{}", &self.uuid()[..16])
    }
    pub(super) fn context_id(&self) -> String {
        format!("ctx-{}", &self.uuid()[..16])
    }
    pub(super) fn config_id(&self) -> String {
        format!("cfg-{}", &self.uuid()[..12])
    }

    pub(super) fn text_message(&self, role: &str, text: &str, context: &str) -> Value {
        let mut message = json!({
            "role": role, "parts": [{"text":text, "mediaType":"text/plain"}],
            "messageId": self.uuid(),
        });
        if !context.is_empty() {
            message["contextId"] = context.into();
        }
        message
    }

    fn status(&self, id: &Identity, state: State, reply: &str) -> Value {
        let mut status = json!({"state":state.name(),"timestamp":self.iso()});
        if !reply.is_empty() {
            status["message"] = self.text_message("ROLE_AGENT", reply, &id.context);
        }
        status
    }
    fn artifact(&self, reply: &str) -> Value {
        json!({"artifactId":self.uuid(),"parts":[{"text":reply,"mediaType":"text/plain"}]})
    }
    pub(super) fn task(&self, id: &Identity, outcome: &Outcome) -> Value {
        let mut task = json!({"id":id.task,"contextId":id.context,"status":self.status(id,outcome.state,&outcome.reply)});
        if outcome.state == State::Completed && !outcome.reply.is_empty() {
            task["artifacts"] = json!([self.artifact(&outcome.reply)]);
        }
        task
    }

    pub(super) fn update(&self, id: &Identity, state: State, reply: &str) -> Value {
        json!({"statusUpdate":{"taskId":id.task,"contextId":id.context,"status":self.status(id,state,reply)}})
    }
    pub(super) fn artifact_update(&self, id: &Identity, reply: &str) -> Value {
        json!({"artifactUpdate":{"taskId":id.task,"contextId":id.context,"artifact":self.artifact(reply)}})
    }
    pub(super) fn terminal(&self, rpc_id: &Value, id: &Identity, outcome: &Outcome) -> String {
        let mut end = String::new();
        let mut reply = outcome.reply.as_str();
        if outcome.state == State::Completed && !reply.is_empty() {
            end = data(rpc_id, self.artifact_update(id, reply));
            reply = "";
        }
        end.push_str(&data(rpc_id, self.update(id, outcome.state, reply)));
        end.push_str(SSE_DONE);
        end
    }
}
