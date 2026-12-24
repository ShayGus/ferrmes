//! What a turn on another gateway does now. The pauses between two questions become longer, and the last answer counts
//! until the next question.

use serde_json::{Value, json};

use super::{
    client::{Client, Key, key_of, path_of, run_of},
    http::{ERROR, Refusal, permit, refused},
};
use crate::gateway::{
    access::{
        ask::{Done, except},
        dictionary::Dictionary,
    },
    python::{str_of, strip},
    rules::{HermesError, Rule, macros::flow, values::members},
    turn::tools::{attributes, or_nothing},
};

pub(in crate::gateway::automation::rooms) const HAS_ENDED: [&str; 4] =
    ["completed", "failed", "interrupted", "cancelled"];
const RUNS: [&str; 4] = ["queued", "running", "waiting_for_approval", "stopping"];
/// The parts of an answer that this gateway keeps.
const FIELDS: [&str; 9] = [
    "run_id",
    "status",
    "output",
    "error",
    "approval",
    "last_event",
    "tool",
    "progress_at",
    "execution_generation",
];
const OF_QUESTION: [&str; 5] = ["command", "description", "choices", "edit", "timeout_s"];
const GENERATION: &str = "execution_generation";
const NOT_PENDING: &str = "room approval is no longer pending";

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._poll_receipt",
        |call, record: Dictionary, grant: Value| async {
            Client::of(call).look(&record, &grant).await
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.history",
        |call,
         room_id: Value,
         profile: Value,
         session_id: Value,
         grant: Value,
         task_id: Value,
         execution_generation: Value| async {
            let client = Client::of(call);
            let chat = [room_id, profile, session_id];
            let receipt = client
                .watched(&chat, &task_id, &execution_generation)
                .await?;
            let Some(receipt) = receipt else {
                return Ok(json!([]));
            };
            let now = client.look(&receipt, &grant).await?;
            Ok(json!(
                message(&receipt, &now).into_iter().collect::<Vec<_>>()
            ))
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.status",
        |call,
         room_id: Value,
         profile: Value,
         session_id: Value,
         grant: Value,
         task_id: Value,
         execution_generation: Value| async {
            let client = Client::of(call);
            let chat = [room_id, profile, session_id];
            let receipt = client
                .watched(&chat, &task_id, &execution_generation)
                .await?;
            let Some(receipt) = receipt else {
                return Ok(json!({"active": false, "task_id": null}));
            };
            let now = client.look(&receipt, &grant).await?;
            Ok(json!(shown(&receipt, &now)))
        }
    ),
    flow!(
        "tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient.approve_receipt",
        |call,
         task_id: String,
         execution_generation: i64,
         request_id: Value,
         choice: Value,
         grant: Value| async {
            let client = Client::of(call);
            let Some(receipt) = client.receipt(&Key(task_id, execution_generation)).await? else {
                return Ok(None);
            };
            client
                .approve(&receipt, &request_id, &choice, &grant)
                .await
                .map(Some)
        }
    ),
];

fn state_of(status: &Dictionary) -> &str {
    let state = status.named("status").and_then(Value::as_str);
    state.unwrap_or_default()
}

/// The answer of a turn as a message of the chat, when it has ended.
fn message(receipt: &Dictionary, now: &Dictionary) -> Option<Value> {
    let state = state_of(now);
    let content = now.some("output").or_else(|| now.some("error"));
    matches!(state, "completed" | "failed" | "interrupted").then(|| {
        json!({
            "role": "assistant",
            "task_id": receipt.value("task_id"),
            GENERATION: receipt.value(GENERATION),
            "status": if state == "completed" { "settled" } else { "failed" },
            "message_id": format!("peer-run:{}", str_of(&now.value("run_id"))),
            "content": content.cloned().unwrap_or_else(|| "".into()),
        })
    })
}

fn shown(receipt: &Dictionary, now: &Dictionary) -> Dictionary {
    let mut shown = Dictionary::default();
    shown.put("active", RUNS.contains(&state_of(now)));
    shown.put("task_id", receipt.value("task_id"));
    shown.put(GENERATION, receipt.value(GENERATION));
    shown.put("run_execution_generation", now.value(GENERATION));
    for name in ["status", "run_id", "approval"] {
        shown.put(name, now.value(name));
    }
    for name in ["tool", "progress_at"] {
        if let Some(value) = now.named(name) {
            shown.put(name, value.clone());
        }
    }
    shown
}

/// The parts of an answer that count. `tui_gateway.hosted_room_peer_http:_run_status` of Hermes.
fn status_of(full: &Dictionary) -> Dictionary {
    let mut status = Dictionary::default();
    for name in FIELDS {
        if let Some(value) = full.named(name) {
            status.put(name, value.clone());
        }
    }
    let Some(controls) = full.named("pending_controls") else {
        return status;
    };
    let mut controls = members(controls).into_iter().flatten();
    let question = controls.find(|control| control["kind"] == "approval");
    let question = question.map(|control| {
        let control = Dictionary::or_empty(Some(control));
        let mut question = Dictionary::default();
        question.put("request_id", control.value("prompt_id"));
        for name in OF_QUESTION {
            if let Some(value) = control.named(name) {
                question.put(name, value.clone());
            }
        }
        question
    });
    status.put("approval", json!(question));
    status
}

impl Client<'_> {
    /// The receipt of the turn that the caller asks about, or of the one that the client looks at.
    /// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._observation_receipt` of Hermes.
    async fn watched(
        &self,
        chat: &[Value; 3],
        task: &Value,
        generation: &Value,
    ) -> Done<Option<Dictionary>> {
        let key = if task.is_null() && generation.is_null() {
            let key: Value = self.0.field("_observation_key").await?;
            let Some(parts) = members(&key).filter(|parts| parts.len() == 2) else {
                return Ok(None);
            };
            key_of(&parts[0], &parts[1])?
        } else {
            key_of(task, generation)?
        };
        let Some(receipt) = self.receipt(&key).await? else {
            return Ok(None);
        };
        let of_receipt = ["room_id", "target_profile", "session_id"];
        if of_receipt.map(|name| receipt.value(name)) != *chat {
            return Err(refused("peer observation receipt changed scope"));
        }
        Ok(Some(receipt))
    }

    /// The pause after the pause before. `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._next_poll_delay` of
    /// Hermes.
    /// `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._next_poll_delay` of Hermes.
    pub(super) async fn next_delay(&self, before: Option<&Dictionary>) -> Done<f64> {
        let limits = attributes(&self.0, ["poll_min_seconds", "poll_max_seconds"]).await?;
        let [least, most] = limits.map(|limit| limit.as_f64().unwrap_or_default());
        let before = before.and_then(|before| before.value("delay").as_f64());
        let before = before.unwrap_or(least / 2.0);
        Ok(most.min(least.max(before * 2.0)))
    }

    /// What the turn does now, from the last answer or from a new question.
    pub(super) async fn look(&self, receipt: &Dictionary, grant: &Value) -> Done<Dictionary> {
        let run = run_of(receipt);
        let now: f64 = self.0.call("clock", ()).await?;
        let known: Option<Dictionary> = self.0.call("_status_cache.get", [&run]).await?;
        if let Some(known) = &known {
            let status = known.part("status");
            if HAS_ENDED.contains(&state_of(&status)) {
                return Ok(status);
            }
            if Some(now) < known.value("next_poll_at").as_f64() {
                let error = known.some("error").cloned();
                let error = error.and_then(|error| serde_json::from_value(error).ok());
                return error
                    .filter(|error: &HermesError| error.is(ERROR))
                    .map_or(Ok(status), Err);
            }
        }
        let delay = self.next_delay(known.as_ref()).await?;
        let mut questions = known.as_ref().map(|known| known.part("approvals"));
        let mut entry = Dictionary::default();
        let status = match except(self.ask(receipt, &run, grant).await)? {
            Ok(status) => status,
            Err(error) => {
                if error.is(ERROR) {
                    let before = known.as_ref().map(|known| known.part("status"));
                    entry.put("status", json!(before.unwrap_or_default()));
                    entry.put("error", json!(error));
                    entry.put("approvals", json!(questions.unwrap_or_default()));
                    self.keep(&run, entry, now, delay).await?;
                }
                return Err(error);
            }
        };
        if let Some(question) = status.some("approval").and_then(Dictionary::of) {
            // The person sees this question, so its number stays, also when a later look fails or has another one.
            let id = question.value("request_id");
            let questions = questions.get_or_insert_default();
            if questions.get(&id).is_none() {
                let mut seen = Dictionary::default();
                seen.put("request_id", id.clone());
                if let Some(generation) = status.named(GENERATION) {
                    seen.put(GENERATION, generation.clone());
                }
                questions.set(id, json!(seen));
            }
        }
        entry.put("status", json!(status));
        entry.put("approvals", json!(questions.unwrap_or_default()));
        self.keep(&run, entry, now, delay).await?;
        if HAS_ENDED.contains(&state_of(&status)) {
            let key = key_of(&receipt.value("task_id"), &receipt.value(GENERATION))?;
            self.has_ended(&key).await?;
        }
        Ok(status)
    }

    async fn keep(&self, run: &str, mut entry: Dictionary, now: f64, delay: f64) -> Done<()> {
        entry.put("delay", delay);
        entry.put("next_poll_at", now + delay);
        self.0.set("_status_cache", json!({run: entry})).await
    }

    async fn ask(&self, receipt: &Dictionary, run: &str, grant: &Value) -> Done<Dictionary> {
        let named = json!({"room_grant": permit(grant)?});
        let mut full: Dictionary = self.request(&path_of(receipt, ""), named).await?;
        let is_same = |status: &Dictionary| str_of(&status.value("run_id")) == run;
        if state_of(&full) == "unknown" && is_same(&full) {
            full = self.give_up(receipt, &full, grant).await?;
        }
        let status = status_of(&full);
        let state = state_of(&status);
        if !is_same(&status) || !(HAS_ENDED.contains(&state) || RUNS.contains(&state)) {
            return Err(refused("peer returned a mismatched run status"));
        }
        Ok(status)
    }

    /// The other gateway started again during the turn, and it holds its later turns until somebody says that this one
    /// is lost. `tui_gateway.hosted_room_peer_http:PeerRunsHTTPClient._resolve_unknown` of Hermes.
    async fn give_up(
        &self,
        receipt: &Dictionary,
        full: &Dictionary,
        grant: &Value,
    ) -> Done<Dictionary> {
        let named = json!({
            "method": "POST",
            "room_grant": grant,
            "body": {
                "admission_id": full.value("admission_id"),
                GENERATION: full.value(GENERATION),
            },
        });
        let path = path_of(receipt, "resolve-unknown");
        self.request::<Dictionary>(&path, named).await?;
        let mut lost = Dictionary::default();
        lost.put("run_id", full.value("run_id"));
        lost.put("status", "interrupted");
        lost.put("error", "member gateway restarted");
        Ok(lost)
    }

    /// Answers exactly the question that the person saw.
    async fn approve(
        &self,
        receipt: &Dictionary,
        question: &Value,
        choice: &Value,
        grant: &Value,
    ) -> Done<Dictionary> {
        let question = or_nothing(question);
        let question = strip(&question);
        if question.is_empty() {
            return Err(refused("an exact approval request_id is required"));
        }
        permit(grant)?;
        let known: Option<Dictionary> = self.0.call("_status_cache.get", [run_of(receipt)]).await?;
        let known = known.unwrap_or_default().part("approvals");
        let seen = known.named(question).and_then(Dictionary::of);
        let seen = if let Some(seen) = seen {
            seen
        } else {
            let now = self.look(receipt, grant).await?;
            let mut seen = Dictionary::default();
            seen.put("request_id", question);
            if let Some(generation) = now.named(GENERATION) {
                if now.part("approval").value("request_id") != question {
                    return Err(refused(NOT_PENDING));
                }
                seen.put(GENERATION, generation.clone());
            }
            seen
        };
        let mut body = Dictionary::default();
        body.put("choice", choice.clone());
        body.update(seen);
        let answer = self.act(receipt, "approval", json!(body), grant).await;
        answer.map_err(|error| {
            let code = error
                .field("error_code")
                .as_str()
                .filter(|_| error.is(ERROR));
            let old = [
                "stale_generation",
                "approval_not_pending",
                "approval_not_active",
            ];
            let Some(code) = code.filter(|code| old.contains(code)) else {
                return error;
            };
            let status = error.field("status_code").as_u64();
            let refusal = Refusal {
                status: status.and_then(|status| u16::try_from(status).ok()),
                code: Some(code.to_owned()),
                ..Refusal::default()
            };
            refusal.error(NOT_PENDING).because(&error)
        })
    }
}
