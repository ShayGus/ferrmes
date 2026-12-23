//! The open questions of a turn: may this command run, and what does the person want. Each client of the chat sees them
//! and can answer them, one time.

use std::collections::BTreeSet;

use serde_json::{Map, Value, json};

use super::{NONE, Step, made};
use crate::gateway::{
    commands::step::refusal,
    python::strip,
    rules::{
        Answer, Call, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Items, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    plain!(
        "gateway.session_pending_controls:_stamps",
        &[],
        |call, created_at: Value, deadline_at: Value| stamps(created_at, deadline_at)
    ),
    Rule::plain(
        "gateway.session_pending_controls:_remaining",
        &[":time.time()"],
        |call| {
            let mut prompt: Dict = call.get("prompt")?;
            if let Some(end) = end_of(&prompt.0) {
                let now: f64 = call.need(":time.time()")?;
                let rest = (end.as_f64()? - now).max(0.0);
                prompt.0.insert("remaining_s".to_owned(), rest.into());
            }
            Some(Answer::of(&prompt.0)?.changes("prompt", prompt.0))
        },
    ),
    Rule::plain(
        "gateway.session_pending_controls:PendingControls.__init__",
        &[],
        |call| {
            let events: Value = call.get("events")?;
            let table = made("gateway.session_pending_controls:PromptTable", &NONE);
            let answer = Answer::from(Value::Null).changes("self.events", events);
            let answer = answer.changes("self.pending", table);
            let answer = answer.changes("self.remote_responders", json!({}));
            Some(answer.changes("self.restored", json!({})))
        },
    )
    .keeps(&["events"]),
    flow!(
        "gateway.session_pending_controls:PendingControls.settle_restored",
        |call, session_id: Value, generation: Value, prompt_id: Value| async {
            let table = Table::of(call);
            let work = table.settle_restored(&session_id, &generation, prompt_id);
            table.controls.hold("events.lock", work).await
        }
    ),
    flow!(
        "gateway.session_pending_controls:PendingControls.register",
        |call, session_id: Value, data: Dict| async {
            let table = Table::of(call);
            let work = async {
                let prompt = approval(call, &data.0).await?;
                let id = prompt.get("prompt_id").cloned().unwrap_or_default();
                let place = Live::optional(call, "route");
                let items = Tuple {
                    items: (place, &prompt),
                };
                table.controls.put("pending", id, items).await?;
                table
                    .publish(&session_id, &prompt, "approval.request")
                    .await?;
                Ok(prompt)
            };
            table.controls.hold("events.lock", work).await
        }
    ),
    flow!(
        "gateway.session_pending_controls:PendingControls.register_clarify",
        |call, session_id: Value| async {
            let table = Table::of(call);
            let work = async {
                let entry = Live::argument(call, "entry");
                let prompt = question(call, &entry).await?;
                let id = prompt.get("prompt_id").cloned().unwrap_or_default();
                let items = Tuple {
                    items: (&entry, &prompt),
                };
                table.controls.put("pending", id, items).await?;
                table
                    .publish(&session_id, &prompt, "clarify.request")
                    .await?;
                Ok(prompt)
            };
            table.controls.hold("events.lock", work).await
        }
    ),
    flow!(
        "gateway.session_pending_controls:PendingControls.waiting_kinds",
        |call| async {
            let table = Table::of(call);
            let work = async {
                let mut kinds = BTreeSet::new();
                for prompt in table.open().await? {
                    if table.is_waiting(&prompt).await? {
                        kinds.insert(prompt.kind().to_owned());
                    }
                }
                Ok(kinds)
            };
            table.controls.hold("events.lock", work).await
        }
    ),
    flow!(
        "gateway.session_pending_controls:PendingControls.snapshot",
        |call, session_id: Value, generation: Value| async {
            let table = Table::of(call);
            let work = table.snapshot(&session_id, &generation);
            let items = table.controls.hold("events.lock", work).await?;
            let clock = "gateway.session_pending_controls:time.time";
            let now: f64 = table.controls.function(clock, ()).await?;
            let items = items.into_iter().map(|mut prompt| {
                if let Some(end) = end_of(&prompt).and_then(Value::as_f64) {
                    let rest = (end - now).max(0.0);
                    prompt.insert("remaining_s".to_owned(), rest.into());
                }
                prompt
            });
            Ok(Tuple {
                items: items.collect::<Vec<_>>(),
            })
        }
    ),
    flow!(
        "gateway.session_pending_controls:PendingControls.respond",
        |call, session_id: Value, generation: Value, prompt_id: Value, kind: String| async {
            let table = Table::of(call);
            let response: Value = call.get("response").unwrap_or_default();
            let answer = Reply {
                session: session_id,
                generation,
                id: prompt_id,
                kind,
                response,
            };
            table
                .controls
                .hold("events.lock", table.respond(&answer))
                .await
        }
    ),
];

/// A question without an end has no times.
fn stamps(created: Value, end: Value) -> Map<String, Value> {
    let mut stamps = Map::new();
    if !end.is_null() {
        stamps.insert("created_at".to_owned(), created);
        stamps.insert("deadline_at".to_owned(), end);
    }
    stamps
}

fn end_of(prompt: &Map<String, Value>) -> Option<&Value> {
    prompt.get("deadline_at").filter(|end| !end.is_null())
}

/// The same text without passwords and keys.
async fn public(any: &Live<'_>, text: impl serde::Serialize) -> Step<Value> {
    let clean = "gateway.run:_redact_approval_command";
    any.function(clean, [text]).await
}

/// How long a client waits, and the times of the question.
fn add_times(call: &Call, prompt: &mut Map<String, Value>) {
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let wait = given("timeout_s");
    if !wait.is_null() {
        prompt.insert("timeout_s".to_owned(), wait);
    }
    prompt.extend(stamps(given("created_at"), given("deadline_at")));
}

/// Whether a command may run, as a client gets it.
async fn approval(call: &Call, data: &Map<String, Value>) -> Step<Map<String, Value>> {
    let any = Live::argument(call, "self");
    let says = |name, or| data.get(name).map_or(or, is_true);
    let text = |name| data.get(name).cloned().unwrap_or_else(|| "".into());
    let mut choices = vec!["once", "deny"];
    let is_smart = says("smart_denied", false);
    if says("allow_session", true) && !is_smart {
        choices.push("session");
    }
    if says("allow_permanent", true) && !is_smart {
        choices.push("always");
    }
    let edit = data.get("edit");
    if edit.is_some() {
        choices.truncate(2);
    }
    let id = data.get("request_id").cloned().unwrap_or_default();
    let mut prompt = json!({
        "kind": "approval",
        "prompt_id": id,
        "execution_generation": call.get::<Value>("generation"),
        "command": public(&any, text("command")).await?,
        "description": public(&any, text("description")).await?,
        "choices": choices,
    });
    if let Some(edit) = edit {
        prompt["edit"] = edit.clone();
    }
    Ok(finished(call, prompt))
}

/// A question of the agent, as a client gets it.
async fn question(call: &Call, entry: &Live<'_>) -> Step<Map<String, Value>> {
    let (id, text, choices, is_multi): (Value, Value, Option<Items<Value>>, Value) = super::fields(
        entry,
        &["clarify_id", "question", "choices", "multi_select"],
    )
    .await?;
    let mut clean = Vec::new();
    for choice in choices.map_or_default(|choices| choices.0) {
        clean.push(public(entry, choice).await?);
    }
    let prompt = json!({
        "kind": "clarify",
        "prompt_id": id,
        "execution_generation": call.get::<Value>("generation"),
        "question": public(entry, text).await?,
        "choices": clean,
        "multi_select": is_multi,
    });
    Ok(finished(call, prompt))
}

fn finished(call: &Call, prompt: Value) -> Map<String, Value> {
    let mut prompt = match prompt {
        Value::Object(prompt) => prompt,
        _ => Map::new(),
    };
    add_times(call, &mut prompt);
    prompt
}

/// An open question.
struct Prompt<'a> {
    id: Value,
    /// The chat that waits, or the waiting question of the agent.
    place: Option<Live<'a>>,
    content: Map<String, Value>,
}

impl Prompt<'_> {
    fn kind(&self) -> &str {
        let kind = self.content.get("kind").and_then(Value::as_str);
        kind.unwrap_or_default()
    }

    fn generation(&self) -> Value {
        let generation = self.content.get("execution_generation");
        generation.cloned().unwrap_or_default()
    }
}

/// The answer of a client to a question.
struct Reply {
    session: Value,
    generation: Value,
    id: Value,
    kind: String,
    response: Value,
}

impl Reply {
    /// The answer in this field, when the client sent only this field.
    fn only(&self, field: &str) -> Option<&Value> {
        let fields = self.response.as_object()?;
        fields.get(field).filter(|_| fields.len() == 1)
    }
}

/// The open questions of a chat. The caller has the lock of its events.
struct Table<'a> {
    controls: Live<'a>,
}

impl<'a> Table<'a> {
    fn of(call: &'a Call) -> Self {
        Self {
            controls: Live::argument(call, "self"),
        }
    }

    async fn publish(
        &self,
        session: &Value,
        content: &impl serde::Serialize,
        kind: &str,
    ) -> Step<()> {
        let named = json!({"event_type": kind});
        self.controls
            .call_named::<Value>("events.publish", (session, content), named)
            .await
            .map(drop)
    }

    async fn is_settled(&self, session: &Value, id: &Value, run: &Value, kind: &str) -> Step<()> {
        let content = json!({"prompt_id": id, "execution_generation": run});
        self.publish(session, &content, &format!("{kind}.settled"))
            .await
    }

    async fn settle_restored(&self, session: &Value, run: &Value, id: Value) -> Step<()> {
        let known: Vec<Tuple<(Value, Value)>> = self
            .controls
            .function(
                "builtins:list",
                [made("builtins:dict.items", &[&self.restored().await?])],
            )
            .await?;
        // The person can drop a question while its answer is on the way.
        let of_run = known.into_iter().map(|pair| pair.items);
        let of_run = of_run.filter(|(key, owner)| owner == run && (id.is_null() || *key == id));
        for (key, _) in of_run {
            self.controls
                .call::<Value>("restored.pop", (&key, Value::Null))
                .await?;
            self.is_settled(session, &key, run, "clarify").await?;
        }
        Ok(())
    }

    async fn restored(&self) -> Step<Live<'a>> {
        self.controls.part("restored").await
    }

    async fn open(&self) -> Step<Vec<Prompt<'a>>> {
        let pending = self.controls.part("pending").await?;
        if pending.length().await? == 0 {
            return Ok(Vec::new());
        }
        let pairs = pending.part_of("items", ()).await?;
        let mut prompts = Vec::new();
        for pair in pairs.items().await? {
            let id = pair.value(0).await?;
            let held = pair.part_of("__getitem__", [1]).await?;
            let content: Dict = held.value(1).await?;
            prompts.push(Prompt {
                id,
                place: held.item(0).await?,
                content: content.0,
            });
        }
        Ok(prompts)
    }

    async fn is_remote(&self, id: &Value) -> Step<bool> {
        self.controls
            .call("remote_responders.__contains__", [id])
            .await
    }

    /// Whether a turn still waits for the answer.
    async fn is_waiting(&self, prompt: &Prompt<'_>) -> Step<bool> {
        if self.is_remote(&prompt.id).await? {
            return Ok(true);
        }
        if prompt.kind() == "clarify" {
            let Some(entry) = &prompt.place else {
                return Ok(false);
            };
            return Ok(!entry.says("event.is_set", ()).await?);
        }
        let list = "gateway.session_pending_controls:list_gateway_approvals";
        let waiting: Vec<Dict> = self.controls.function(list, [&prompt.place]).await?;
        Ok(waiting
            .iter()
            .any(|entry| entry.0.get("request_id") == Some(&prompt.id)))
    }

    /// The questions of this run that wait. The others leave the table.
    async fn snapshot(&self, session: &Value, run: &Value) -> Step<Vec<Map<String, Value>>> {
        let mut waiting = Vec::new();
        for prompt in self.open().await? {
            let is_waiting = self.is_waiting(&prompt).await?;
            let own = prompt.generation();
            if is_waiting && own == *run {
                waiting.push(prompt.content);
                continue;
            }
            self.forget(&prompt.id).await?;
            self.is_settled(session, &prompt.id, &own, prompt.kind())
                .await?;
        }
        Ok(waiting)
    }

    async fn forget(&self, id: &Value) -> Step<()> {
        self.controls
            .call::<()>("pending.__delitem__", [id])
            .await?;
        self.controls
            .call::<Value>("remote_responders.pop", (id, Value::Null))
            .await
            .map(drop)
    }

    async fn respond(&self, reply: &Reply) -> Step<Value> {
        self.snapshot(&reply.session, &reply.generation).await?;
        let status = |is_done| {
            let status = if is_done {
                "resolved"
            } else {
                "already_resolved"
            };
            json!({"status": status, "prompt_id": reply.id})
        };
        let Some(held) = self.controls.make("pending.get", [&reply.id]).await? else {
            return Ok(status(false));
        };
        let content: Dict = held.value(1).await?;
        let prompt = Prompt {
            id: reply.id.clone(),
            place: held.item(0).await?,
            content: content.0,
        };
        let is_question = reply.kind == "clarify";
        let field = if is_question { "answer" } else { "choice" };
        let answer = reply.only(field);
        let choices = prompt.content.get("choices").and_then(Value::as_array);
        let is_choice = |answer| choices.is_some_and(|choices| choices.contains(answer));
        let is_right = prompt.kind() == reply.kind
            && answer.is_some_and(|answer| is_question || is_choice(answer));
        let Some(answer) = answer.filter(|_| is_right) else {
            return Err(refusal("invalid_params"));
        };
        let is_remote = self.is_remote(&reply.id).await?;
        let Some(text) = answer.as_str() else {
            return Err(refusal("invalid_params"));
        };
        if is_remote {
            if text.chars().count() > 16384 {
                return Err(refusal("invalid_params"));
            }
            let known = (&reply.kind, &reply.id, text);
            let responders = self.controls.part("remote_responders").await?;
            let tell = responders.part_of("__getitem__", [&reply.id]).await?;
            tell.call::<()>("", known).await?;
            self.forget(&reply.id).await?;
            self.is_settled(&reply.session, &reply.id, &reply.generation, &reply.kind)
                .await?;
            return Ok(status(true));
        }
        let is_done: Value = if is_question {
            // The turn takes an empty answer for the end of the time, so a person who skips the question gets another
            // word.
            let skipped = self.controls.other("approval.clarify_gateway:SKIPPED");
            let answer = if strip(text).is_empty() {
                json!(skipped)
            } else {
                json!(text)
            };
            let resolve = "approval.clarify_gateway:resolve_gateway_clarify";
            self.controls.function(resolve, (&reply.id, answer)).await?
        } else {
            let resolve = "gateway.session_pending_controls:resolve_gateway_approval";
            let named = json!({"request_id": reply.id});
            self.controls
                .other(resolve)
                .call_named("", (&prompt.place, text), named)
                .await?
        };
        self.snapshot(&reply.session, &reply.generation).await?;
        Ok(status(is_true(&is_done)))
    }
}
