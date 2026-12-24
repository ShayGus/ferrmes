//! What a person can do with a message that waits: put it into the running turn, or change it. A message that goes
//! into the turn ends with that turn. When the agent did not read it, it goes back to its place in the queue.

use serde_json::{Map, Value, json};

use super::{
    batch::REFUSED,
    input::{Input, field_is, place_of, read},
};
use crate::gateway::rules::values::NEW;
use crate::gateway::{
    busy::{Step, admission, fields, live_chat, partial, session_of, storage, tracked_write},
    commands::step::{is_a, refusal},
    delivery::objects::in_thread,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, plain},
        values::{Dict, Object, Tuple, is_true, is_word},
    },
};

pub(in crate::gateway::busy) const RULES: &[Rule] = &[
    plain!("gateway.session_queued_controls:handlers", &[], || {
        let handler = |function: &str| {
            let (function, connection) = (Object::name(function), Object::argument("connection"));
            json!({(NEW.as_str()): "functools:partial", "args": [function, connection], "named": {}})
        };
        json!({
            "prompt.steer_queued": handler("gateway.session_queued_controls:steer_queued"),
            "prompt.recheck_detached_hold":
                handler("gateway.session_detached_workers:recheck_held_turn"),
            "prompt.replace_queued": handler("gateway.session_queued_controls:replace_queued"),
            "prompt.resume_queue": handler("gateway.session_queue_hold:resume_queue"),
        })
    }),
    flow!(
        "gateway.session_queued_controls:_interactive",
        |call, session_id: Value| async {
            is_interactive(&Live::argument(call, "authority"), &session_id).await
        }
    ),
    flow!(
        "gateway.session_queued_controls:queued_controls",
        |call, row: Dict| async { controls(&Live::argument(call, "authority"), &row.0).await }
    ),
    flow!(
        "gateway.session_queued_controls:pending_rows",
        |call| async {
            pending(
                &Live::argument(call, "authority"),
                &Live::argument(call, "ref"),
            )
            .await
        }
    ),
    flow!(
        "gateway.session_queued_controls:_queued",
        |call, admission_id: Value| async {
            let connection = Live::argument(call, "connection");
            let owner = connection.part("authority").await?;
            let actor = connection.child("actor").await?;
            let near = Live::argument(call, "ref");
            let receipt = owner.make("receipt", (actor, near, &admission_id)).await?;
            let row = admission(&storage(&owner).await?, &admission_id).await?;
            let row = read(row.as_ref()).await?;
            Ok(Tuple {
                items: (receipt, row),
            })
        }
    ),
    flow!(
        "gateway.session_queued_controls:steer_transfers",
        |call, session_id: Value, generation: Value| async {
            let turn = Turn::of(call, session_id, generation);
            turn.handed_messages().await
        }
    ),
    flow!(
        "gateway.session_queued_controls:_register",
        |call, session_id: Value, generation: Value, admission_id: Value| async {
            let turn = Turn::of(call, session_id, generation);
            turn.register(&admission_id).await
        }
    ),
    flow!(
        "gateway.session_queued_controls:_unregister",
        |call, session_id: Value, generation: Value, admission_id: Value| async {
            let turn = Turn::of(call, session_id, generation);
            turn.unregister(&admission_id).await
        }
    ),
    flow!(
        "gateway.session_queued_controls:_receiving_agent",
        |call, session_id: Value, generation: Value| async {
            Turn::of(call, session_id, generation).agent().await
        }
    ),
    flow!(
        "gateway.session_queued_controls:_deliver",
        |call,
         session_id: Value,
         generation: Value,
         admission_id: Value,
         text: Value,
         yield_goal: Value| async {
            let turn = Turn::of(call, session_id, generation);
            let agent = Live::argument(call, "agent");
            let items = turn
                .deliver(&agent, &admission_id, &text, is_true(&yield_goal))
                .await?;
            Ok(Tuple { items })
        }
    ),
    flow!(
        "gateway.session_queued_controls:_deliver_and_notify",
        |call, generation: Value, admission_id: Value, text: Value, yield_goal: Value| async {
            let (owner, near) = (
                Live::argument(call, "authority"),
                Live::argument(call, "ref"),
            );
            let session = session_of(&near).await?;
            let agent = Live::argument(call, "agent");
            let known = (
                &owner,
                &session,
                &generation,
                agent,
                admission_id,
                text,
                yield_goal,
            );
            let done: Tuple<(Value, Value)> = owner
                .function("gateway.session_queued_controls:_deliver", known)
                .await?;
            if is_true(&done.items.1)
                && owner.call::<Value>("executing.get", [session]).await? == generation
            {
                let connection = Live::argument(call, "connection");
                let notify = "gateway.session_busy_controls:notify_person_joined";
                owner
                    .function::<Value>(notify, (&owner, near, connection))
                    .await?;
            }
            Ok(done)
        }
    ),
    flow!(
        "gateway.session_queued_controls:steer_queued",
        |call, params: Dict| async { steer(call, &params.0).await }
    ),
    flow!(
        "gateway.session_queued_controls:publish_transfers",
        |call, generation: Value| async {
            let near = Live::argument(call, "ref");
            let turn = Turn::of(call, session_of(&near).await?, generation);
            turn.end(&near).await
        }
    ),
    flow!(
        "gateway.session_queued_controls:replace_queued",
        |call, params: Dict| async { replace(call, params.0).await }
    ),
];

/// These clients show the answer of each message that they sent. Other senders need the result of their own message.
const INTERACTIVE: [&str; 5] = ["cli", "tui", "gui", "desktop", "acp"];
/// The state of a message that went into a running turn.
const STEERING: &str = "steering";

async fn is_interactive(owner: &Live<'_>, session: &Value) -> Step<bool> {
    // `False` is a chat that nobody asked for yet.
    let known: Value = owner.call("launch_sources.get", (session, false)).await?;
    let source = if known == Value::Bool(false) {
        let store = storage(owner).await?;
        let Some(row) = store.make("sessions.list_row", [session]).await? else {
            return Ok(false);
        };
        let mut source: Value = row.field("source").await?;
        if source == "local" {
            let binding = store.part_of("bindings.receipt", [session]).await;
            let policy = match binding {
                Ok(binding) => binding.call("policy.get", ["source"]).await,
                Err(error) => Err(error),
            };
            source = match policy {
                Ok(source) => source,
                Err(error) if is_a(owner, &error, REFUSED).await? => return Ok(false),
                Err(error) => return Err(error),
            };
        }
        owner.put("launch_sources", session, &source).await?;
        source
    } else {
        known
    };
    Ok(INTERACTIVE.iter().any(|name| source == *name))
}

/// What a client can offer for this message. Only a plain text of a person can go into the turn.
async fn controls(owner: &Live<'_>, row: &Map<String, Value>) -> Step<Vec<&'static str>> {
    let empty = Map::new();
    let payload = row.get("payload").and_then(Value::as_object);
    let input = Input {
        row,
        payload: payload.unwrap_or(&empty),
    };
    let allowed = [
        "text",
        "surface_v1",
        "display_v1",
        "local_operator_v1",
        "cli_turn_v1",
    ];
    let is_plain = field_is(row, "status", "queued")
        && input
            .payload
            .keys()
            .all(|name| allowed.contains(&name.as_str()))
        && input
            .payload
            .get("cli_turn_v1")
            .is_none_or(|turn| *turn == json!({}) || *turn == json!({"clarify_batch": true}))
        && input
            .text()
            .is_some_and(|text| !crate::gateway::python::strip(text).is_empty())
        && input
            .note("display_v1", "kind")
            .is_none_or(|kind| kind != "hidden");
    if !is_plain {
        return Ok(Vec::new());
    }
    let session = row.get("target_session_id").cloned().unwrap_or_default();
    let is_interactive: Value = owner
        .function(
            "gateway.session_queued_controls:_interactive",
            (owner, session),
        )
        .await?;
    Ok(if !is_true(&is_interactive) {
        Vec::new()
    } else if input.true_note("display_v1", "reply_to").is_some() {
        // The turn gets only the text, so the quote would be lost.
        vec!["replace"]
    } else {
        vec!["steer", "replace"]
    })
}

/// The messages that a client shows, also those that went into the running turn. They can still come back.
async fn pending(owner: &Live<'_>, near: &Live<'_>) -> Step<Vec<Map<String, Value>>> {
    let session = session_of(near).await?;
    let mut rows: Vec<Dict> = owner.call("_pending_rows", [near]).await?;
    let is_unknown = |row: &Dict| field_is(&row.0, "status", "unknown");
    if rows.iter().any(is_unknown) {
        let holds = owner
            .made_by("gateway.session_detached_workers:read_hold_slots", [owner])
            .await?;
        let again = owner.part_of("_pending_rows", [near]).await?;
        let project = "gateway.session_detached_workers:project_held_turns";
        owner
            .function::<Value>(project, (holds, near, &again))
            .await?;
        rows = again.field("").await?;
    }
    let mut all: Vec<(Value, Map<String, Value>)> = Vec::new();
    let mut add =
        |id: Value, row: Map<String, Value>| match all.iter_mut().find(|(known, _)| *known == id) {
            Some((_, old)) => *old = row,
            None => all.push((id, row)),
        };
    for Dict(row) in rows {
        add(row.get("admission_id").cloned().unwrap_or_default(), row);
    }
    let read_handed = async {
        let handed: Option<Tuple<(Value, Dict)>> =
            owner.call("steer_transfers.get", [&session]).await?;
        Ok(handed.map(|handed| handed.items.1.0))
    };
    let handed = match live_chat(owner, near).await? {
        Some(live) => live.hold("event_stream.lock", read_handed).await?,
        None => read_handed.await?,
    };
    let handed = handed.unwrap_or_default();
    if !handed.is_empty() {
        let store = storage(owner).await?;
        for (id, _) in handed {
            let id = Value::from(id);
            let row = read(admission(&store, &id).await?.as_ref()).await?;
            if let Some(row) = row.filter(|row| is_ended(row, &[STEERING])) {
                add(id, row);
            }
        }
    }
    let mut rows: Vec<_> = all.into_iter().map(|(_, row)| row).collect();
    rows.sort_by_key(place_of);
    Ok(rows)
}

fn is_ended(row: &Map<String, Value>, outcomes: &[&str]) -> bool {
    field_is(row, "status", "terminal")
        && row
            .get("outcome")
            .and_then(Value::as_str)
            .is_some_and(|outcome| outcomes.contains(&outcome))
}

/// A turn that runs, with the messages of the queue that went into it.
struct Turn<'a> {
    owner: Live<'a>,
    session: Value,
    run: Value,
}

impl<'a> Turn<'a> {
    fn of(call: &'a Call, session: Value, run: Value) -> Self {
        let owner = Live::argument(call, "authority");
        Self {
            owner,
            session,
            run,
        }
    }

    /// For each message, whether the agent got it. `None` is another turn.
    async fn handed(&self) -> Step<Option<Live<'a>>> {
        let entry = self
            .owner
            .make("steer_transfers.get", [&self.session])
            .await?;
        let Some(entry) = entry else {
            return Ok(None);
        };
        if entry.value::<Value>(0).await? != self.run {
            return Ok(None);
        }
        entry.item(1).await
    }

    /// The agent of this turn, when it has one already.
    async fn own_agent(&self) -> Step<Option<Live<'a>>> {
        let adopted = self.owner.make("adopted.get", [&self.session]).await?;
        match adopted {
            Some(adopted) if adopted.value::<Value>(0).await? == self.run => adopted.item(1).await,
            _ => Ok(None),
        }
    }

    /// The messages of this turn at its end. One that the agent never read goes back to the queue.
    async fn handed_messages(&self) -> Step<Option<Map<String, Value>>> {
        let Some(handed) = self.handed().await? else {
            return Ok(None);
        };
        let withdraw = match self.own_agent().await? {
            Some(agent) => agent.method("withdraw_steer").await?,
            None => None,
        };
        if let Some(withdraw) = withdraw {
            let messages: Dict = handed.field("").await?;
            for (id, is_delivered) in messages.0 {
                if is_true(&is_delivered) && withdraw.says("", [&id]).await? {
                    handed.put("", id, false).await?;
                }
            }
        }
        let messages: Dict = handed.field("").await?;
        Ok(Some(messages.0))
    }

    async fn register(&self, id: &Value) -> Step<()> {
        let handed = if let Some(handed) = self.handed().await? {
            handed
        } else {
            let entry = Tuple {
                items: (&self.run, json!({})),
            };
            self.owner
                .put("steer_transfers", &self.session, entry)
                .await?;
            let entry = self
                .owner
                .part_of("steer_transfers.__getitem__", [&self.session])
                .await?;
            entry.part_of("__getitem__", [1]).await?
        };
        // The same request again does not change what the agent got.
        handed.call::<Value>("setdefault", (id, false)).await?;
        Ok(())
    }

    async fn unregister(&self, id: &Value) -> Step<()> {
        if let Some(handed) = self.handed().await?
            && handed.call::<Value>("get", [id]).await? == Value::Bool(false)
        {
            handed.call::<()>("__delitem__", [id]).await?;
        }
        Ok(())
    }

    /// The agent that can take a text now. A turn that has no agent yet, or that is at its end, has none.
    async fn agent(&self) -> Step<Option<Live<'a>>> {
        let Some(agent) = self.own_agent().await? else {
            return Ok(None);
        };
        let is_running = self
            .owner
            .call::<Value>("executing.get", [&self.session])
            .await?
            == self.run;
        Ok(if is_running && agent.method("steer").await?.is_some() {
            Some(agent)
        } else {
            None
        })
    }

    /// Gives a text to the agent. Returns whether the agent has it, and whether this call gave it.
    async fn deliver(
        &self,
        agent: &Live<'_>,
        id: &Value,
        text: &Value,
        may_redirect: bool,
    ) -> Step<(bool, bool)> {
        let Some(handed) = self.handed().await? else {
            return Ok((false, false));
        };
        if !handed.call::<bool>("__contains__", [id]).await? {
            return Ok((false, false));
        }
        match self.agent().await? {
            Some(own) if own.same(agent).await? => {}
            _ => return Ok((false, false)),
        }
        if is_true(&handed.call("__getitem__", [id]).await?) {
            return Ok((true, false));
        }
        // With the ticket, the agent can give the message back at the end of the turn.
        let has_tickets = agent.method("withdraw_steer").await?.is_some();
        let named = if has_tickets {
            json!({"ticket": id})
        } else {
            json!({})
        };
        let redirect = if may_redirect && has_tickets {
            agent.method("redirect").await?
        } else {
            None
        };
        let mut is_delivered = false;
        if let Some(redirect) = redirect {
            is_delivered = is_true(&redirect.call_named("", [text], named.clone()).await?);
        }
        if !is_delivered {
            is_delivered = is_true(&agent.call_named("steer", [text], named).await?);
        }
        handed.put("", id, is_delivered).await?;
        Ok((is_delivered, is_delivered))
    }

    /// Tells the clients how each message of the turn ended.
    async fn end(&self, near: &Live<'_>) -> Step<()> {
        let (Some(live), Some(handed)) =
            (live_chat(&self.owner, near).await?, self.handed().await?)
        else {
            return Ok(());
        };
        let forget = async {
            self.owner
                .call::<Value>("steer_transfers.pop", (&self.session, Value::Null))
                .await
                .map(drop)
        };
        live.hold("event_stream.lock", forget).await?;
        let handed: Dict = handed.field("").await?;
        for (id, _) in handed.0 {
            let id = Value::from(id);
            let row = admission(&storage(&self.owner).await?, &id).await?;
            let Some(row) = read(row.as_ref()).await? else {
                continue;
            };
            if is_ended(&row, &["steered", "interrupted"]) {
                let is_read = is_ended(&row, &["steered"]);
                let outcome = if is_read { "steered" } else { "cancelled" };
                self.owner
                    .call_named::<Value>(
                        "_settle_cancelled",
                        (near, id),
                        json!({"outcome": outcome}),
                    )
                    .await?;
            }
        }
        self.owner.call::<Value>("_publish_pending", [near]).await?;
        Ok(())
    }
}

fn unavailable(detail: &str) -> HermesError {
    refusal("steer_unavailable")
        .with("field", "admission_id")
        .with("detail", detail)
}

async fn as_dict(object: &Live<'_>) -> Step<Value> {
    object.function("dataclasses:asdict", [object]).await
}

/// A person wants a message that waits to go into the running turn.
struct Steer<'a> {
    connection: Live<'a>,
    owner: Live<'a>,
    near: Live<'a>,
    session: Value,
    id: Value,
    text: Value,
    /// When the person asked for it.
    start: Value,
    has_goal: Value,
}

async fn steer(call: &Call, params: &Map<String, Value>) -> Step<Value> {
    let (connection, near) = (
        Live::argument(call, "connection"),
        Live::argument(call, "ref"),
    );
    let start: Value = connection.function("time:time", ()).await?;
    let owner = connection.part("authority").await?;
    let id = params.get("admission_id").cloned();
    let id = id.ok_or_else(|| HermesError::new("builtins:KeyError", "admission_id"))?;
    let actor = connection.child("actor").await?;
    owner
        .call::<Value>("authorize", (actor, &near, "session:control"))
        .await?;
    let found = connection
        .other("gateway.session_queued_controls:_queued")
        .part_of("", (&connection, &near, &id))
        .await?;
    let receipt = found.part_of("__getitem__", [0]).await?;
    let row: Dict = found.value(1).await?;
    let goal = "gateway.session_control_actions:has_running_goal";
    let text = row.0.get("payload").and_then(|payload| payload.get("text"));
    let steer = Steer {
        session: session_of(&near).await?,
        id,
        text: text.cloned().unwrap_or_default(),
        start,
        has_goal: in_thread(call, goal, json!([owner, near])).await?,
        connection,
        owner,
        near,
    };
    if is_ended(&row.0, &[STEERING, "steered"]) {
        if is_ended(&row.0, &[STEERING]) {
            // The write came through, but the answer did not. The message still belongs to its turn.
            let run = row.0.get("generation").cloned().unwrap_or_default();
            steer.again(run).await?;
        }
        return as_dict(&receipt).await;
    }
    if !is_word(&receipt.field("status").await?, "queued") {
        return Err(refusal("admission_started"));
    }
    if !can(&steer.owner, &row, "steer").await? {
        return Err(refusal("unsupported_control"));
    }
    steer.start().await
}

/// Whether a client may do this with the message.
async fn can(owner: &Live<'_>, row: &Dict, verb: &str) -> Step<bool> {
    let verbs = "gateway.session_queued_controls:queued_controls";
    let verbs: Vec<String> = owner.function(verbs, (owner, &row.0)).await?;
    Ok(verbs.iter().any(|known| known == verb))
}

impl<'a> Steer<'a> {
    fn turn(&self, run: Value) -> Turn<'a> {
        Turn {
            owner: self.owner.clone(),
            session: self.session.clone(),
            run,
        }
    }

    async fn live(&self) -> Step<Live<'a>> {
        self.owner
            .part_of("sessions.__getitem__", [&self.session])
            .await
    }

    /// Gives the text to the agent, and tells the turn that a person joined. See [`Turn::deliver`] for the result.
    async fn give(&self, run: &Value, agent: Live<'_>) -> Step<(bool, bool)> {
        let deliver = "gateway.session_queued_controls:_deliver_and_notify";
        let (owner, near, connection) = (&self.owner, &self.near, &self.connection);
        let (id, text, has_goal) = (&self.id, &self.text, &self.has_goal);
        let known = (owner, near, run, agent, id, text, connection, has_goal);
        let done: Tuple<(Value, Value)> = owner.function(deliver, known).await?;
        Ok((is_true(&done.items.0), is_true(&done.items.1)))
    }

    /// A goal of the chat waits now, because the person wrote.
    async fn pause_goal(&self) -> Step<()> {
        let pause = "gateway.session_control_actions:pause_interrupted_goal";
        let known = (&self.owner, &self.near, &self.start);
        self.owner.function::<Value>(pause, known).await?;
        Ok(())
    }

    async fn again(&self, run: Value) -> Step<()> {
        let live = self.live().await?;
        let turn = self.turn(run);
        let work = async {
            match turn.agent().await? {
                Some(agent) => self.give(&turn.run, agent).await,
                None => Ok((false, false)),
            }
        };
        if live.hold("event_stream.lock", work).await?.1 {
            self.pause_goal().await?;
        }
        Ok(())
    }

    async fn start(&self) -> Step<Value> {
        let (owner, near) = (&self.owner, &self.near);
        let handle = owner.part_of("_handle", [near]).await?;
        let (state, run): (Value, Value) =
            fields(&handle, &["execution_state", "execution_generation"]).await?;
        if state != "running" {
            return Err(refusal("session_idle"));
        }
        let live = self.live().await?;
        let turn = self.turn(run);
        let work = async {
            let agent = turn.agent().await?;
            let agent = agent
                .ok_or_else(|| unavailable("the running turn has no agent to take a steer yet"))?;
            turn.register(&self.id).await?;
            Ok(agent)
        };
        let agent = live.hold("event_stream.lock", work).await?;
        // The write runs without a lock. The turn knows of the message already.
        let write = owner.other("gateway.session_runtime_workers:tracked_write");
        let done = write.part_of("", (owner, self.write("steer", &turn.run).await?));
        let done = match done.await {
            Ok(done) => done,
            Err(error) => {
                // After another error, the write can be there. Then the end of the turn decides.
                if is_a(owner, &error, REFUSED).await? {
                    live.hold("event_stream.lock", turn.unregister(&self.id))
                        .await?;
                }
                return Err(error);
            }
        };
        if is_true(&done.value(1).await?) {
            let work = self.give(&turn.run, agent);
            let (is_delivered, is_new) = live.hold("event_stream.lock", work).await?;
            if !is_delivered {
                let write = self.write("revert_steer", &turn.run).await?;
                tracked_write::<Value>(owner, write, json!({})).await?;
                live.hold("event_stream.lock", turn.unregister(&self.id))
                    .await?;
                owner.call::<Value>("_publish_pending", [near]).await?;
                owner.call::<Value>("_schedule", [near]).await?;
                return Err(unavailable(
                    "the running turn ended before the steer reached it",
                ));
            }
            owner.call::<Value>("_publish_pending", [near]).await?;
            if is_new {
                self.pause_goal().await?;
            }
        }
        let committed = read(done.item(0).await?.as_ref()).await?;
        let receipt = owner.part_of("_receipt", [committed]).await?;
        as_dict(&receipt).await
    }

    /// A write to the row of the message, for the thread of the database.
    async fn write(&self, verb: &str, run: &Value) -> Step<Live<'a>> {
        let admissions = storage(&self.owner).await?.part("admissions").await?;
        let epoch: Value = self.owner.field("epoch").await?;
        let named = json!({"epoch": epoch, "admission_id": self.id, "generation": run});
        partial(&self.owner, [admissions.part(verb).await?], named).await
    }
}

/// Puts the new text of the person at the end of the queue, and takes the old message out, in one write.
async fn replace(call: &Call, mut params: Map<String, Value>) -> Step<Value> {
    let (connection, near) = (
        Live::argument(call, "connection"),
        Live::argument(call, "ref"),
    );
    let owner = connection.part("authority").await?;
    let actor = connection.part("actor").await?;
    let old = params.shift_remove("admission_id");
    let old = old.ok_or_else(|| HermesError::new("builtins:KeyError", "admission_id"))?;
    // Images that wait in the client belong to the next message, not to this one.
    let without_images = json!({"use_staged_images": false});
    let submission = async |params: &Map<String, Value>| {
        connection
            .part_of_named("submission", (&near, params), without_images.clone())
            .await
    };
    let mut request = submission(&params).await?;
    let found = connection
        .other("gateway.session_queued_controls:_queued")
        .part_of("", (&connection, &near, &old))
        .await?;
    let receipt = found.part_of("__getitem__", [0]).await?;
    let row: Dict = found.value(1).await?;
    let input = Input::of(&row.0).ok_or_else(|| refusal("invalid_params"))?;
    let quote = input.true_note("display_v1", "reply_to");
    if let Some(quote) = quote {
        params.entry("reply_to").or_insert_with(|| quote.clone());
    }
    if input.true_note("cli_turn_v1", "clarify_batch").is_some() {
        params.entry("clarify_batch").or_insert(true.into());
    }
    if quote.is_some() || params.contains_key("clarify_batch") {
        request = submission(&params).await?;
    }
    let store = storage(&owner).await?;
    let (session, id): (Value, Value) =
        (session_of(&near).await?, request.field("request_id").await?);
    let subject: Value = actor.field("subject").await?;
    let replacement: Option<Live<'_>> = owner
        .other("asyncio:to_thread")
        .make_named(
            "",
            [store.part("admissions.find").await?],
            json!({"principal_id": subject, "session_id": session, "request_id": id}),
        )
        .await?;
    let (status, outcome): (Value, Value) = fields(&receipt, &["status", "outcome"]).await?;
    if replacement.is_none() {
        if !is_word(&status, "queued") {
            return Err(refusal("admission_started"));
        }
        if !can(&owner, &row, "replace").await? {
            return Err(refusal("unsupported_control"));
        }
        owner.call::<()>("cancel_obligations.add", [&old]).await?;
        owner
            .other("gateway.session_queue_hold:reserve")
            .call_named::<Value>(
                "",
                (&owner, &near, &old, &id, subject),
                json!({"old_request_id": row.0.get("request_id")}),
            )
            .await?;
    } else if !is_word(&status, "terminal") || outcome != "cancelled" {
        return Err(refusal("admission_conflict"));
    }
    let is_operator: Value = connection.field("_operator").await?;
    let replaces = owner
        .other("persistence.authority.admissions:QueuedReplacement")
        .part_of("", [&old])
        .await?;
    let named = json!({
        "queue_while_restarting": is_operator == Value::Bool(true), "replaces": replaces,
    });
    let admitted = owner.part_of_named("submit", (actor, request), named).await;
    if let Err(error) = &admitted
        && !error.is_cancel()
    {
        owner
            .function::<Value>("gateway.session_queue_hold:retire", (&owner, &near, id))
            .await?;
    }
    settle_old(&owner, &near, &store, &old).await?;
    let admitted = admitted?;
    let release = "gateway.session_ingress_media:release_admission_media";
    in_thread::<Value>(call, release, json!([store, old])).await?;
    as_dict(&admitted).await
}

/// The old message ends when the new one is saved. After an error it can still wait in the queue.
async fn settle_old(owner: &Live<'_>, near: &Live<'_>, store: &Live<'_>, old: &Value) -> Step<()> {
    let now = read(admission(store, old).await?.as_ref()).await?;
    let now = now.unwrap_or_default();
    let is_owed = "cancel_obligations.__contains__";
    if owner.call(is_owed, [old]).await? && is_ended(&now, &["cancelled"]) {
        owner
            .call::<Value>("_settle_cancelled", (near, old))
            .await?;
    } else if field_is(&now, "status", "queued") {
        owner
            .call::<()>("cancel_obligations.discard", [old])
            .await?;
    }
    Ok(())
}
