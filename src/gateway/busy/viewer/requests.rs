//! Questions that the gateway sends to the clients of a chat and waits for: the password of `sudo`, a secret, a group
//! of questions of the agent, something that a window must do. The answer never goes into a log or into the database.

use serde_json::{Map, Value, json};

use crate::gateway::{
    busy::{NONE, Step, fields, made},
    commands::step::is_a,
    delivery::caught,
    rules::{
        Answer, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Items, Object, Set, Tuple, is_true},
    },
};

const LOCK: &str = "gateway.session_server_requests:_lock";
const OPEN: &str = "gateway.session_server_requests:_open";
const ASK: &str = "gateway.session_server_requests:_ask";
const END_OF_GROUP: &str = "gateway.session_server_requests:settle_batch";
const REFUSED: &[&str] = &["persistence.core.errors:AuthorityRefusal"];

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    Rule::plain(
        "gateway.session_server_requests:_Pending.__init__",
        &[],
        |call| {
            let ids: Option<Items<Value>> = call.get("qids")?;
            let ids = ids.filter(|ids| !ids.0.is_empty());
            let sent: Value = call.get("params")?;
            let sent = if is_true(&sent) {
                Object::argument("params").into()
            } else {
                json!({})
            };
            Some(
                Answer::from(Value::Null)
                    .changes("self.event", made("threading:Event", &NONE))
                    .changes("self.session_id", Object::argument("session_id"))
                    .changes("self.method", Object::argument("method"))
                    .changes("self.params", sent)
                    .changes("self.replay", Object::argument("replay"))
                    .changes("self.events", Object::argument("events"))
                    .changes("self.value", "")
                    .changes("self.result", Value::Null)
                    .changes("self.qids", json!(ids.map(|ids| Tuple { items: ids.0 })))
                    .changes("self.locked", json!({}))
                    .changes("self.target", Object::argument("target"))
                    .changes("self.error", Value::Null)
                    .changes("self.recipients", made("builtins:frozenset", &NONE))
                    .changes("self.declined", made("builtins:set", &NONE)),
            )
        },
    ),
    flow!(
        "gateway.session_server_requests:owned_by",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            is_of(&owner, &session_id, Live::optional(call, "events").as_ref()).await
        }
    ),
    flow!(
        "gateway.session_server_requests:may_settle",
        |call, session_id: Value| async {
            let owner = Live::argument(call, "authority");
            let actor = Live::argument(call, "actor");
            let events = Live::optional(call, "events");
            if !is_of(&owner, &session_id, events.as_ref()).await? {
                return Ok(false);
            }
            let profile: Value = owner.field("profile_id").await?;
            let near = made(
                "gateway.session_contract:SessionRef",
                &(profile, &session_id),
            );
            let allowed = owner.call::<Value>("authorize", (&actor, near, "session:respond"));
            match allowed.await {
                Ok(_) => {}
                Err(error) if is_a(&owner, &error, REFUSED).await? => return Ok(false),
                Err(error) => return Err(error),
            }
            let Some(live) = owner.make("sessions.get", [&session_id]).await? else {
                return Ok(false);
            };
            let near = live.part_of("subscribers.values", ()).await?;
            live.function("operator:contains", (near, actor)).await
        }
    ),
    plain!(
        "gateway.session_server_requests:_is_decline",
        &[":_DECLINE_CODES"],
        |call, frame: Dict| {
            let codes: Set<Value> = call.need(":_DECLINE_CODES")?;
            says_no(&frame.0, &codes.items)
        }
    ),
    flow!(
        "gateway.session_server_requests:_all_declined",
        |call| async { all_said_no(&Live::argument(call, "pending")).await }
    ),
    plain!(
        "gateway.session_server_requests:is_response_frame",
        &[],
        |call, frame: Value| frame.as_object().is_some_and(|frame| {
            let id = frame.get("id").and_then(Value::as_str);
            !frame.contains_key("method")
                && id.is_some_and(|id| id.starts_with("srq-"))
                && (frame.contains_key("result") || frame.contains_key("error"))
        })
    ),
    flow!(
        "gateway.session_server_requests:resolve",
        &[":_DECLINE_CODES"],
        |call, frame: Dict| async {
            let codes: Option<Set<Value>> = call.need(":_DECLINE_CODES");
            let answer = Reply {
                frame: &frame.0,
                is_no: says_no(&frame.0, &codes.map_or_default(|codes| codes.items)),
                may: Live::argument(call, "session_ok"),
                door: Live::optional(call, "transport"),
            };
            answer.settle(Live::optional(call, "answered")).await
        }
    ),
    flow!("gateway.session_server_requests:ask_viewer", |call| async {
        match ask(&Live::argument(call, "events"), None, false).await? {
            Some(asked) => asked.field("value").await,
            None => Ok(Value::from("")),
        }
    }),
    flow!(
        "gateway.session_server_requests:ask_viewer_result",
        |call| async {
            match ask(&Live::argument(call, "events"), None, true).await? {
                Some(asked) => asked.child("result").await,
                None => Ok(None),
            }
        }
    ),
    flow!(
        "gateway.session_server_requests:ask_transport",
        |call| async {
            let target = Live::argument(call, "target");
            let asked = ask(&Live::argument(call, "events"), Some(&target), false).await?;
            let items = match asked {
                Some(asked) => (asked.child("result").await?, asked.child("error").await?),
                None => (None, None),
            };
            Ok(json!(Tuple { items }))
        }
    ),
    flow!(
        "gateway.session_server_requests:waiting",
        |call, session_id: Value, method: Value| async {
            let events = Live::argument(call, "events");
            let work = async {
                for (_, open) in open_of(&events, &session_id).await? {
                    if open.field::<Value>("method").await? == method {
                        return Ok(true);
                    }
                }
                Ok(false)
            };
            events.other(LOCK).hold("", work).await
        }
    ),
    flow!(
        "gateway.session_server_requests:open_requests",
        |call, session_id: Value| async {
            let events = Live::argument(call, "events");
            let work = async {
                let mut frames = Vec::new();
                for (id, open) in open_of(&events, &session_id).await? {
                    if !open.is_on("replay").await? {
                        continue;
                    }
                    let sent = ["method", "params", "locked"];
                    let (method, mut sent, locked): (Value, Dict, Dict) =
                        fields(&open, &sent).await?;
                    if !locked.0.is_empty() {
                        sent.0.insert("answers".to_owned(), locked.0.into());
                    }
                    frames.push(json!({"id": id, "method": method, "params": sent.0}));
                }
                Ok(frames)
            };
            events.other(LOCK).hold("", work).await
        }
    ),
    flow!(
        "gateway.session_server_requests:withdraw",
        |call, session_id: Value, method: Value| async {
            let events = Live::argument(call, "events");
            let work = async {
                let mut settled = Vec::new();
                for (id, open) in open_of(&events, &session_id).await? {
                    if open.field::<Value>("method").await? == method {
                        events.other(OPEN).call::<()>("__delitem__", [id]).await?;
                        settled.push(open);
                    }
                }
                Ok(settled)
            };
            let settled = events.other(LOCK).hold("", work).await?;
            for open in &settled {
                open.call::<()>("event.set", ()).await?;
            }
            Ok(settled.len())
        }
    ),
    flow!(
        "gateway.session_server_requests:lock_answer",
        |call, request_id: Value, question_id: Value, answer: Value| async {
            let may = Live::argument(call, "session_ok");
            let work = async {
                let all = may.other(OPEN);
                let Some(open) = all.make("get", [&request_id]).await? else {
                    return Ok(None);
                };
                let (ids, near): (Option<Items<Value>>, Value) =
                    fields(&open, &["qids", "session_id"]).await?;
                let known = (near, open.child("events").await?);
                let Some(Items(ids)) = ids else {
                    return Ok(None);
                };
                if !is_true(&may.call("", known).await?) {
                    return Ok(None);
                }
                if !ids.contains(&question_id) {
                    return Err(HermesError::new("builtins:ValueError", question_id));
                }
                open.put("locked", &question_id, answer).await?;
                let locked: Dict = open.field("locked").await?;
                let has = |id: &Value| id.as_str().is_some_and(|id| locked.0.contains_key(id));
                let left: Vec<_> = ids.into_iter().filter(|id| !has(id)).collect();
                if left.is_empty() {
                    all.call::<Value>("pop", (&request_id, Value::Null)).await?;
                    let end = open.other(END_OF_GROUP);
                    let named = json!({"ended": "submitted"});
                    let result = end
                        .make_named("", [open.part("locked").await?], named)
                        .await?;
                    open.set("result", result).await?;
                }
                Ok(Some((left, open)))
            };
            let Some((left, open)) = may.other(LOCK).hold("", work).await? else {
                return Ok(None);
            };
            if left.is_empty() {
                open.call::<()>("event.set", ()).await?;
            }
            Ok(Some(left))
        }
    ),
    flow!(
        "gateway.session_server_requests:_ask",
        &[":_POLL_S"],
        |call, session_id: Value, method: Value, params: Dict, timeout: Option<f64>| async {
            let question = Question {
                events: Live::argument(call, "events"),
                target: Live::optional(call, "target"),
                id: format!("srq-{}", short_id()),
                near: session_id,
                method,
            };
            let step = call.need(":_POLL_S").unwrap_or(0.25);
            question.ask(params.0, timeout, step).await
        }
    ),
];

/// Twelve characters that no other question has.
fn short_id() -> String {
    let id = uuid::Uuid::new_v4().simple().to_string();
    id.chars().take(12).collect()
}

/// Whether the question went to this chat of this gateway. Two profiles can have a chat with the same id.
async fn is_of(owner: &Live<'_>, id: &Value, events: Option<&Live<'_>>) -> Step<bool> {
    let live = owner.make("sessions.get", [id]).await?;
    let (Some(live), Some(events)) = (live, events) else {
        return Ok(false);
    };
    match live.child("event_stream").await? {
        Some(own) => own.same(events).await,
        None => Ok(false),
    }
}

/// Whether the client says that it is not the one that can answer.
fn says_no(frame: &Map<String, Value>, codes: &[Value]) -> bool {
    let error = frame.get("error").and_then(Value::as_object);
    error.is_some_and(|error| error.get("code").is_some_and(|code| codes.contains(code)))
}

/// Whether each client that got the question said no, or is gone. A client that comes back gets most questions again,
/// so for these a client that is gone still counts.
async fn all_said_no(open: &Live<'_>) -> Step<bool> {
    let comes_again = open.is_on("replay").await?;
    let no = open.part("declined").await?;
    for client in open.part("recipients").await?.items().await? {
        if no.call("__contains__", [&client]).await? {
            continue;
        }
        if comes_again || !client.is_on("closed").await? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The open questions of a chat, the oldest first.
async fn open_of<'a>(events: &Live<'a>, id: &Value) -> Step<Vec<(Value, Live<'a>)>> {
    let all = events.other(OPEN);
    let ids: Vec<Value> = events.function("builtins:list", [&all]).await?;
    let mut of_chat = Vec::new();
    for key in ids {
        let open = all.part_of("__getitem__", [&key]).await?;
        let own = open.child("events").await?;
        if open.field::<Value>("session_id").await? == *id
            && let Some(own) = own
            && own.same(events).await?
        {
            of_chat.push((key, open));
        }
    }
    Ok(of_chat)
}

/// Sends a question with the arguments of the function around it.
async fn ask<'a>(
    events: &Live<'a>,
    target: Option<&Live<'_>>,
    is_group: bool,
) -> Step<Option<Live<'a>>> {
    let known = (
        events,
        events.given("session_id"),
        events.given("method"),
        events.given("params"),
    );
    let mut named =
        json!({"cancelled": events.given("cancelled"), "timeout": events.given("timeout")});
    if is_group {
        named["qids"] = json!(events.given("qids"));
    }
    if let Some(target) = target {
        named["replay"] = false.into();
        named["target"] = json!(target);
    } else {
        named["replay"] = json!(events.given("replay"));
    }
    events.other(ASK).make_named("", known, named).await
}

/// The answer of a client to a question.
struct Reply<'a, 'b> {
    frame: &'b Map<String, Value>,
    is_no: bool,
    /// Whether the connection can answer for the chat.
    may: Live<'a>,
    door: Option<Live<'a>>,
}

impl<'a> Reply<'a, '_> {
    async fn settle(self, answered: Option<Live<'_>>) -> Step<bool> {
        let id = self.frame.get("id").cloned().unwrap_or_default();
        let (open, locked) = match self.may.other(LOCK).hold("", self.take(&id)).await? {
            Taken::Not => return Ok(false),
            Taken::Later => return Ok(true),
            Taken::Yes(open, locked) => (open, locked),
        };
        let is_error = self.frame.contains_key("error");
        let mut result = self.frame.get("result").filter(|_| !is_error).cloned();
        let error = self.frame.get("error").filter(|error| error.is_object());
        open.set("error", error).await?;
        if let Some(locked) = locked {
            // The answers of the frame win over those that the client gave one by one.
            result = open.function(END_OF_GROUP, (locked.0, result)).await?;
        }
        let result = result.filter(Value::is_object);
        let value = result.as_ref().and_then(|result| result.get("value"));
        let value = value.and_then(Value::as_str).unwrap_or_default();
        open.set("value", value).await?;
        open.set("result", &result).await?;
        if let Some(answered) = answered
            && !is_error
            && open.is_on("replay").await?
        {
            let near: Value = open.field("session_id").await?;
            if caught(answered.call::<Value>("", [near]).await)?.is_err() {
                tracing::debug!("answered() failed for {}", id.as_str().unwrap_or_default());
            }
        }
        open.call::<()>("event.set", ()).await?;
        Ok(true)
    }

    /// Takes the question out of the list, when this answer ends it.
    async fn take(&self, id: &Value) -> Step<Taken<'a>> {
        let all = self.may.other(OPEN);
        let Some(open) = all.make("get", [id]).await? else {
            return Ok(Taken::Not);
        };
        let target = open.child("target").await?;
        if let Some(target) = &target {
            let is_own = match &self.door {
                Some(door) => door.same(target).await?,
                None => false,
            };
            if !is_own {
                return Ok(Taken::Not);
            }
        }
        let known = (
            open.field::<Value>("session_id").await?,
            open.child("events").await?,
        );
        if !is_true(&self.may.call("", known).await?) {
            return Ok(Taken::Not);
        }
        if target.is_none() && self.is_no {
            let Some(door) = &self.door else {
                return Ok(Taken::Later);
            };
            open.call::<()>("declined.add", [door]).await?;
            let all_no = "gateway.session_server_requests:_all_declined";
            if !open.function::<bool>(all_no, [&open]).await? {
                return Ok(Taken::Later);
            }
        }
        all.call::<Value>("pop", (id, Value::Null)).await?;
        let is_group = !open.field::<Value>("qids").await?.is_null();
        let locked: Option<Dict> = if is_group {
            Some(open.field("locked").await?)
        } else {
            None
        };
        Ok(Taken::Yes(open, locked))
    }
}

/// What an answer does with its question.
enum Taken<'a> {
    /// Nothing waits for it here.
    Not,
    /// Another client can still answer.
    Later,
    /// It ends the question. A group of questions has the answers that came one by one.
    Yes(Live<'a>, Option<Dict>),
}

/// A question that waits for its answer.
struct Question<'a> {
    events: Live<'a>,
    /// The only connection that can answer, for something on the computer of the person.
    target: Option<Live<'a>>,
    id: String,
    near: Value,
    method: Value,
}

impl<'a> Question<'a> {
    async fn ask(
        self,
        params: Map<String, Value>,
        limit: Option<f64>,
        step: f64,
    ) -> Step<Option<Live<'a>>> {
        let events = &self.events;
        let is_possible = if let Some(target) = &self.target {
            !target.is_on("closed").await?
        } else {
            let doors = events.part_of("fanout.transports", ()).await?;
            doors.is_true().await?
        };
        if !is_possible {
            return Ok(None);
        }
        let mut sent = Map::from_iter([("session_id".to_owned(), self.near.clone())]);
        sent.extend(params);
        let known = (
            &self.near,
            events.given("qids"),
            events,
            &self.method,
            sent,
            events.given("replay"),
            &self.target,
        );
        let class = events.other("gateway.session_server_requests:_Pending");
        let open = class.part_of("", known).await?;
        let (lock, all) = (events.other(LOCK), events.other(OPEN));
        lock.hold("", all.put("", &self.id, &open)).await?;
        if !self.send(&open).await? {
            let work = all.call::<Value>("pop", (&self.id, Value::Null));
            lock.hold("", work).await?;
            return Ok(None);
        }
        let hook = "gateway.session_prompt_hooks:request_opened";
        let sent = open.part("params").await?;
        let known = (
            events,
            &self.near,
            &self.id,
            &self.method,
            sent,
            events.given("replay"),
        );
        let hooked = events.made_by(hook, known).await?;
        let reason = self.wait(&open, limit, step).await?;
        let is_open = lock.hold("", self.end(&open, reason)).await?;
        let reason = if is_open { reason } else { "resolved" };
        if is_open || self.target.is_none() {
            // Each client closes its question.
            let frame = json!({"id": self.id, "method": self.method, "reason": reason});
            let named = json!({"event_type": "request.cancel"});
            let publish = events.call_named::<Value>("publish", (&self.near, frame), named);
            drop(caught(publish.await)?);
        }
        let settled = "gateway.session_prompt_hooks:request_settled";
        events.function::<Value>(settled, (hooked, reason)).await?;
        let is_group = !open.field::<Value>("qids").await?.is_null();
        Ok((!is_open || is_group).then_some(open))
    }

    /// Writes the question to its connection, or to each client of the chat.
    async fn send(&self, open: &Live<'_>) -> Step<bool> {
        let events = &self.events;
        let frame = json!({
            "jsonrpc": "2.0", "id": self.id, "method": self.method,
            "params": open.part("params").await?,
        });
        if let Some(target) = &self.target {
            let written: Value = target.call("write", [frame]).await?;
            return Ok(written != Value::Bool(false));
        }
        let work = async {
            let doors = events.part_of("fanout.transports", ()).await?;
            let doors = made("builtins:frozenset", &[doors]);
            open.set("recipients", doors).await
        };
        events.other(LOCK).hold("", work).await?;
        events.call::<Value>("fanout.write", [frame]).await?;
        Ok(true)
    }

    /// Waits for the answer. It gives the reason when no answer comes.
    async fn wait(&self, open: &Live<'_>, limit: Option<f64>, step: f64) -> Step<&'static str> {
        let events = &self.events;
        let is_stopped = events.given("cancelled");
        let event = open.part("event").await?;
        let mut waited = 0.0;
        while !event.call::<bool>("wait", [step]).await? {
            waited += step;
            if is_true(&is_stopped.call("", ()).await?) {
                return Ok("interrupted");
            }
            if limit.is_some_and(|limit| waited >= limit) {
                return Ok("timeout");
            }
            let is_gone = match &self.target {
                Some(target) => target.is_on("closed").await?,
                None if open.is_on("recipients").await? => {
                    let all_no = "gateway.session_server_requests:_all_declined";
                    let work = events.function(all_no, [open]);
                    events.other(LOCK).hold("", work).await?
                }
                None => false,
            };
            if is_gone {
                return Ok("interrupted");
            }
        }
        Ok("timeout")
    }

    /// Takes the question out of the list. A group of questions keeps the answers that came. `false`: a client was
    /// faster.
    async fn end(&self, open: &Live<'_>, reason: &str) -> Step<bool> {
        let all = self.events.other(OPEN);
        let own = all.make("pop", (&self.id, Value::Null)).await?;
        let is_open = match own {
            Some(own) => own.same(open).await?,
            None => false,
        };
        if is_open && !open.field::<Value>("qids").await?.is_null() {
            let ended = if reason == "interrupted" {
                "cancelled"
            } else {
                "timed_out"
            };
            let end = open.other(END_OF_GROUP);
            let named = json!({"ended": ended});
            let result = end
                .make_named("", [open.part("locked").await?], named)
                .await?;
            open.set("result", result).await?;
        }
        Ok(is_open)
    }
}
