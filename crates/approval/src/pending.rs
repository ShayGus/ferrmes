//! The open questions of one chat, as its clients see them, and the durable record that lets an answer count only once.
//!
//! Ported from Hermes Agent v1.0.8 `gateway/session_pending_controls.py`, `gateway/session_prompt_ledger.py` and
//! `gateway/session_prompt_restore.py` (MIT, see `test-kit/HERMES-LICENSE`).

use ferrmes_tools::json_fmt::{compact_ascii_json, json_loads, sorted_ascii_json};
use ferrmes_types::Json;
use indexmap::IndexMap;
use serde_json::{Map, Value, json};

use crate::{
    gate::ApprovalState,
    prompt::{GatewayApprovalRequest, redact_approval_display},
};

/// The records that stay after their questions ended, so that a second answer finds out that it is late. An open record
/// always stays.
const RETAINED_SETTLED: usize = 16;

const OPEN: &str = "open";
const ANSWERED: &str = "answered";
const SETTLED: &str = "settled";
const EXPIRED: &str = "expired";
const INVALIDATED: &str = "invalidated";

/// What the gateway must do after a change, first the events and then the record.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PromptUpdate {
    /// The type and the payload of each event, `approval.request` or `approval.settled`, in their order.
    pub events: Vec<(&'static str, Value)>,
    /// The new value of `gateway.prompts.v1.<session id>` in `state_meta`, if it changed.
    pub ledger: Option<String>,
}

/// Why an answer of a client does not count (`AuthorityRefusal`).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{reason}")]
pub struct PromptRefusal {
    pub reason: &'static str,
    pub field: Option<&'static str>,
    pub detail: Option<&'static str>,
}

impl PromptRefusal {
    const fn new(reason: &'static str) -> Self {
        Self {
            reason,
            field: None,
            detail: None,
        }
    }

    const fn with_field(reason: &'static str, field: &'static str) -> Self {
        Self {
            field: Some(field),
            ..Self::new(reason)
        }
    }

    /// The `error` of the JSON-RPC answer.
    #[must_use]
    pub fn to_error(&self) -> Value {
        let mut data = json!({"reason": self.reason});
        for (key, value) in [("field", self.field), ("detail", self.detail)] {
            if let Some(value) = value {
                data[key] = value.into();
            }
        }
        json!({"code": 4001, "message": self.reason, "data": data})
    }
}

/// The parameters of `approval.respond` as they came from the client.
#[derive(Clone, Copy, Debug)]
pub struct PromptAnswer<'a> {
    pub execution_generation: &'a Value,
    pub prompt_id: &'a Value,
    pub choice: &'a Value,
}

/// The open approval prompts of one chat with their record. The gateway keeps one of them behind a lock for each chat.
#[derive(Debug)]
pub struct PendingPrompts {
    session_id: String,
    /// The key of the chat in [`ApprovalState`].
    route: String,
    /// The number of this run of the gateway. Nobody may answer a question of an earlier run.
    epoch: i64,
    prompts: IndexMap<String, Map<String, Value>>,
    ledger: Ledger,
}

impl PendingPrompts {
    /// `saved` is the value of `gateway.prompts.v1.<session_id>`. A value that is no record counts as an empty one.
    #[must_use]
    pub fn new(session_id: &str, route: &str, epoch: i64, saved: Option<&str>) -> Self {
        Self {
            session_id: session_id.to_owned(),
            route: route.to_owned(),
            epoch,
            prompts: IndexMap::new(),
            ledger: Ledger::read(saved),
        }
    }

    /// Opens a question of the turn `generation`, which must run now. A chat on this computer (`is_local`) also shows the
    /// time limit.
    pub fn register(
        &mut self,
        generation: i64,
        request: &GatewayApprovalRequest,
        is_local: bool,
        now: f64,
    ) -> PromptUpdate {
        let mut choices = vec!["once", "deny"];
        if request.allow_session && !request.smart_denied {
            choices.push("session");
        }
        if request.allow_permanent && !request.smart_denied {
            choices.push("always");
        }
        let limit = Some(request.timeout_s).filter(|limit| *limit > 0);
        let deadline = limit.map(|limit| now + seconds(limit));
        let mut prompt = Map::new();
        for (key, value) in [
            ("kind", "approval".into()),
            ("prompt_id", request.request_id.as_str().into()),
            ("execution_generation", generation.into()),
            // The gateway shows no secret, also when `security.redact_secrets` is off.
            (
                "command",
                redact_approval_display(&request.command, true).into(),
            ),
            (
                "description",
                redact_approval_display(&request.description, true).into(),
            ),
            ("choices", json!(choices)),
        ] {
            prompt.insert(key.to_owned(), value);
        }
        if let Some(limit) = limit.filter(|_| is_local) {
            prompt.insert("timeout_s".to_owned(), limit.into());
        }
        if let Some(deadline) = deadline {
            prompt.insert("created_at".to_owned(), now.into());
            prompt.insert("deadline_at".to_owned(), deadline.into());
        }
        let shown = Value::Object(prompt.clone());
        self.prompts.insert(request.request_id.clone(), prompt);
        let is_new = self.ledger.find(&request.request_id).is_none();
        if is_new {
            self.ledger.add(json!({
                "kind": "approval",
                "prompt_id": request.request_id,
                "session_id": self.session_id,
                "execution_generation": generation,
                "owner_epoch": self.epoch,
                "choices": choices,
                "created_at": now,
                "deadline_at": deadline,
                "state": OPEN,
            }));
        }
        PromptUpdate {
            events: vec![("approval.request", shown)],
            ledger: is_new.then(|| self.ledger.text()),
        }
    }

    /// The open questions for a client that joins, each with the seconds that remain. A question of another turn than
    /// `generation`, or one that nobody waits for any more, ends here. `None` ends them all: no turn runs.
    pub fn snapshot(
        &mut self,
        state: &ApprovalState,
        generation: Option<i64>,
        now: f64,
    ) -> (Vec<Value>, PromptUpdate) {
        let waiting = state.list_gateway_approvals(&self.route);
        let mut events = Vec::new();
        self.prompts.retain(|id, prompt| {
            let is_open = prompt["execution_generation"].as_i64() == generation
                && waiting.iter().any(|request| request.request_id == *id);
            if !is_open {
                let payload = json!({
                    "prompt_id": id,
                    "execution_generation": prompt["execution_generation"],
                });
                events.push(("approval.settled", payload));
            }
            is_open
        });
        let prompts = self.prompts.values().map(|prompt| {
            let mut prompt = prompt.clone();
            if let Some(deadline) = prompt.get("deadline_at").and_then(Value::as_f64) {
                prompt.insert("remaining_s".to_owned(), (deadline - now).max(0.0).into());
            }
            Value::Object(prompt)
        });
        let update = PromptUpdate {
            events,
            ledger: None,
        };
        (prompts.collect(), update)
    }

    /// The result of `approval.respond` for a client that may answer in this chat. `running` is the turn that runs now.
    ///
    /// A refused answer can also change the record, so the update counts in each case.
    pub fn respond(
        &mut self,
        state: &ApprovalState,
        answer: PromptAnswer<'_>,
        running: Option<i64>,
        now: f64,
    ) -> (Result<Value, PromptRefusal>, PromptUpdate) {
        let mut update = PromptUpdate::default();
        let result = self.answer(state, answer, running, now, &mut update);
        (result, update)
    }

    fn answer(
        &mut self,
        state: &ApprovalState,
        answer: PromptAnswer<'_>,
        running: Option<i64>,
        now: f64,
        update: &mut PromptUpdate,
    ) -> Result<Value, PromptRefusal> {
        let generation = answer.execution_generation.as_i64();
        let generation = generation.ok_or(PromptRefusal::new("stale_generation"))?;
        let id = answer.prompt_id.as_str().filter(|id| !id.is_empty());
        let (Some(id), true) = (id, answer.choice.is_string()) else {
            return self.answer_live(state, answer, generation, running, now, update);
        };
        let is_shown = self.prompts.contains_key(id);
        let mut verdict = Ok(ANSWERED);
        if let Some(record) = self.ledger.find(id) {
            verdict = check(record, generation, self.epoch, now);
            // Here a person can still answer the open question, so a record about its end is only a word for the client.
            if let (false, Ok(ended @ (INVALIDATED | EXPIRED))) = (is_shown, &verdict)
                && record["state"] != *ended
            {
                record.insert("state".to_owned(), (*ended).into());
                record.insert("settled_at".to_owned(), now.into());
                update.ledger = Some(self.ledger.text());
            }
        }
        match verdict? {
            INVALIDATED => return Err(PromptRefusal::new("stale_epoch")),
            EXPIRED => {
                return Err(PromptRefusal {
                    detail: Some("the prompt expired before this answer"),
                    ..PromptRefusal::with_field("stale_generation", "deadline_at")
                });
            }
            SETTLED if !is_shown => return Ok(status("already_resolved", answer.prompt_id)),
            _ => {}
        }
        let receipt = self.answer_live(state, answer, generation, running, now, update)?;
        if is_shown && receipt["status"] == "resolved" {
            update.ledger = self.ledger.record_answer(&self.session_id, id, now);
        }
        Ok(receipt)
    }

    /// Gives the answer to whoever waits for it (`PendingControls.respond`).
    fn answer_live(
        &mut self,
        state: &ApprovalState,
        answer: PromptAnswer<'_>,
        generation: i64,
        running: Option<i64>,
        now: f64,
        update: &mut PromptUpdate,
    ) -> Result<Value, PromptRefusal> {
        const INVALID: PromptRefusal = PromptRefusal::new("invalid_params");
        if running != Some(generation) {
            return Err(PromptRefusal::new("stale_generation"));
        }
        let id = answer.prompt_id.as_str().filter(|id| !id.is_empty());
        let id = id.ok_or(INVALID)?;
        update
            .events
            .append(&mut self.snapshot(state, running, now).1.events);
        let Some(prompt) = self.prompts.get(id) else {
            return Ok(status("already_resolved", answer.prompt_id));
        };
        let choices = prompt["choices"].as_array();
        let choice = answer.choice.as_str().ok_or(INVALID)?;
        if !choices.is_some_and(|choices| choices.contains(answer.choice)) {
            return Err(INVALID);
        }
        let resolved = state.resolve_gateway_approval(&self.route, choice, false, None, Some(id));
        update
            .events
            .append(&mut self.snapshot(state, running, now).1.events);
        let word = if resolved > 0 {
            "resolved"
        } else {
            "already_resolved"
        };
        Ok(status(word, answer.prompt_id))
    }

    /// The wait for this question ended by any way. The gateway calls it from
    /// [`ApprovalState::observe_gateway_settle`] and saves the new record that comes back.
    pub fn settle(&mut self, prompt_id: &str) -> Option<String> {
        self.ledger.settle(&self.session_id, prompt_id)
    }
}

/// The record of one chat at the start of the gateway: a question of an earlier run is void, because a yes to a process
/// that is gone must never count for the next one. Returns the new value to save, if the saved one changes.
#[must_use]
pub fn reconcile_prompts_at_boot(saved: &str, epoch: i64, now: f64) -> Option<String> {
    let mut ledger = Ledger::read(Some(saved));
    let mut is_changed = false;
    for record in ledger.0.iter_mut().filter(|record| record["state"] == OPEN) {
        let state = if record.get("kind").is_some_and(|kind| kind == "approval")
            && record.get("owner_epoch").and_then(Value::as_i64) != Some(epoch)
        {
            INVALIDATED
        } else if is_late(record, now) {
            EXPIRED
        } else {
            continue;
        };
        record.insert("state".to_owned(), state.into());
        record.insert("settled_at".to_owned(), now.into());
        is_changed = true;
    }
    is_changed.then(|| ledger.text())
}

type Record = Map<String, Value>;

/// The questions that the gateway opened in one chat, the oldest first.
#[derive(Debug)]
struct Ledger(Vec<Record>);

impl Ledger {
    fn read(saved: Option<&str>) -> Self {
        let records = match saved.map(json_loads) {
            Some(Ok(Value::Array(records))) => records,
            _ => Vec::new(),
        };
        let records = records.into_iter().filter_map(|record| match record {
            Value::Object(mut record) if record.get("prompt_id")?.is_string() => {
                record.entry("state").or_insert(Value::Null);
                Some(record)
            }
            _ => None,
        });
        Self(records.collect())
    }

    /// The text to save. Only the newest records of the questions that ended stay.
    fn text(&mut self) -> String {
        let ended = self.0.iter().filter(|record| record["state"] != OPEN);
        let mut too_many = ended.count().saturating_sub(RETAINED_SETTLED);
        self.0.retain(|record| {
            let is_old = too_many > 0 && record["state"] != OPEN;
            too_many -= usize::from(is_old);
            !is_old
        });
        let records = self.0.iter().cloned().map(Value::Object).collect();
        compact_ascii_json(&sorted_ascii_json(&Json::from(Value::Array(records))))
    }

    fn find(&mut self, prompt_id: &str) -> Option<&mut Record> {
        self.0
            .iter_mut()
            .find(|record| record["prompt_id"] == prompt_id)
    }

    fn add(&mut self, record: Value) {
        if let Value::Object(record) = record {
            self.0.push(record);
        }
    }

    /// A question without a record gets one that is closed, so that a late record of its start cannot open it again.
    fn close_unknown(&mut self, session_id: &str, prompt_id: &str) -> String {
        self.add(json!({"prompt_id": prompt_id, "session_id": session_id, "state": SETTLED}));
        self.text()
    }

    fn settle(&mut self, session_id: &str, prompt_id: &str) -> Option<String> {
        let Some(record) = self.find(prompt_id) else {
            return Some(self.close_unknown(session_id, prompt_id));
        };
        if record["state"] != OPEN {
            return None;
        }
        record.insert("state".to_owned(), SETTLED.into());
        Some(self.text())
    }

    /// The person answered while somebody waited for it. The record never holds the answer itself.
    fn record_answer(&mut self, session_id: &str, prompt_id: &str, now: f64) -> Option<String> {
        let Some(record) = self.find(prompt_id) else {
            return Some(self.close_unknown(session_id, prompt_id));
        };
        if record["state"] != OPEN {
            return None;
        }
        record.insert("state".to_owned(), ANSWERED.into());
        record.insert("settled_at".to_owned(), now.into());
        record.insert("delivery".to_owned(), "live".into());
        Some(self.text())
    }
}

/// What an answer to the question of this record means (`_check_answer`): `INVALIDATED` and `EXPIRED` refuse it,
/// `SETTLED` tells that an earlier end decided the question, and `ANSWERED` lets the answer through.
fn check(
    record: &Record,
    generation: i64,
    epoch: i64,
    now: f64,
) -> Result<&'static str, PromptRefusal> {
    let is_other = |key: &str, value: Value| {
        let saved = record.get(key).filter(|saved| !saved.is_null());
        saved.is_some_and(|saved| *saved != value)
    };
    if is_other("kind", "approval".into()) {
        return Err(PromptRefusal::with_field("invalid_params", "kind"));
    }
    if is_other("execution_generation", generation.into()) {
        return Err(PromptRefusal::with_field(
            "stale_generation",
            "execution_generation",
        ));
    }
    let owner = record.get("owner_epoch").and_then(Value::as_i64);
    let state = record["state"].as_str().unwrap_or_default();
    match state {
        INVALIDATED => Ok(INVALIDATED),
        OPEN if owner != Some(epoch) => Ok(INVALIDATED),
        EXPIRED => Ok(EXPIRED),
        OPEN if is_late(record, now) => Ok(EXPIRED),
        OPEN => Ok(ANSWERED),
        SETTLED if owner.is_some_and(|owner| owner != epoch) => {
            Err(PromptRefusal::with_field("stale_generation", "prompt_id"))
        }
        _ => Ok(SETTLED),
    }
}

fn is_late(record: &Record, now: f64) -> bool {
    let deadline = record.get("deadline_at").and_then(Value::as_f64);
    deadline.is_some_and(|deadline| now >= deadline)
}

fn status(word: &str, prompt_id: &Value) -> Value {
    json!({"status": word, "prompt_id": prompt_id})
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a time limit is at most one year"
)]
const fn seconds(count: u64) -> f64 {
    count as f64
}
