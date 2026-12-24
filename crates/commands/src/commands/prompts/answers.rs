//! Opens the questions of the agent for a person, and takes the answers. The clients see a question first, and then the
//! store gets it. When the store does not work, the turn that waits still gets its answer.
//!
//! A question of an earlier gateway has no turn that waits. Its answer becomes the next message of the person who
//! answers first.

use serde_json::{Value, json};

use super::super::{
    discard::storage,
    loose::{is_text, plain, text},
    step::{Step, except, is_a, new, reason},
};
use super::{
    ledger::{Asked, CHECK, Given, List, OPEN, RELEASE, RESTORED, Record, TAKEN, end_old},
};
use crate::{
    python::strip,
    rules::{
        Call, Rule,
        live::Live,
        values::{Tuple, is_true, members},
    },
};

/// Tells the plugins that the clients see a question.
const OPENED: &str = "gateway.session_prompt_hooks:control_opened";

pub(super) const RULES: &[Rule] = &[
    function!("gateway.session_prompt_restore:open_approval", |call| {
        let authority = Live::argument(&call, "authority");
        let data = Live::argument(&call, "data");
        let (chat, turn): (Value, Value) = (call.get("session_id")?, call.get("generation")?);
        let opened = approval(&authority, chat, turn, &data, call.get("timeout_s")?).await;
        opened.map(|()| Value::Null)
    }),
    function!(SHOW_APPROVAL, |call| {
        let authority = Live::argument(&call, "authority");
        show_approval(&authority, &call.get("session_id")?, call.get("limits")?).await
    }),
    function!(STORE_APPROVAL, |call| {
        let authority = Live::argument(&call, "authority");
        let (chat, id) = (call.get("session_id")?, call.get("prompt_id")?);
        let stored = store_approval(&authority, chat, id, call.get("record")?).await;
        stored.map(|()| Value::Null)
    }),
    function!(END_APPROVAL, |call| {
        let authority = Live::argument(&call, "authority");
        let args = (
            &authority,
            call.get::<Value>("session_id")?,
            call.get::<Value>("prompt_id")?,
        );
        authority.function::<Value>(SETTLE, args).await
    }),
    function!("gateway.session_prompt_restore:open_clarify", |call| {
        let authority = Live::argument(&call, "authority");
        let entry = Live::argument(&call, "entry");
        let (chat, turn): (Value, Value) = (call.get("session_id")?, call.get("generation")?);
        let opened = clarify(&authority, chat, turn, &entry, call.get("timeout_s")?).await;
        opened.map(|()| Value::Null)
    }),
    function!(SHOW_CLARIFY, |call| {
        let authority = Live::argument(&call, "authority");
        show_clarify(&authority, &call.get("session_id")?, call.get("limits")?).await
    }),
    function!(STORE_CLARIFY, |call| {
        let authority = Live::argument(&call, "authority");
        let (chat, record) = (call.get("session_id")?, call.get("record")?);
        let stored = store_clarify(&authority, chat, record, call.get("has_end")?).await;
        stored.map(|()| Value::Null)
    }),
    function!(SETTLE, |call| {
        let authority = Live::argument(&call, "authority");
        let known = json!({
            "authority": authority, "session_id": authority.given("session_id"),
            "prompt_id": authority.given("prompt_id"),
        });
        store_later(&authority, STORE_END, known)
            .await
            .map(|()| Value::Null)
    }),
    function!(STORE_END, |call| {
        let authority = Live::argument(&call, "authority");
        let (chat, id) = (call.get("session_id")?, call.get("prompt_id")?);
        let end = async { list(&authority, chat).await?.end(&id).await };
        end.await
    }),
    function!(QUIETLY, |call| {
        quietly(&Live::argument(&call, "write"))
            .await
            .map(|()| Value::Null)
    }),
    function!(
        "gateway.session_prompt_restore:reconcile_owner_prompts",
        |call| {
            let store = Live::argument(&call, "persistence");
            let epoch = call.get("epoch")?;
            let end = async {
                let now = now(&store).await?;
                end_old(&store.part("state_meta").await?, &epoch, &now).await
            };
            except(end.await).map(|ended| {
                if let Err(error) = ended {
                    not_stored(&error.text());
                }
                Value::Null
            })
        }
    ),
    function!("gateway.session_prompt_restore:restored_prompts", |call| {
        let authority = Live::argument(&call, "authority");
        let (chat, lost): (Value, Value) = (call.get("session_id")?, call.get("lost_generations")?);
        let open = of_earlier(&authority, &chat, members(&lost)?).await;
        open.map(|items| json!(Tuple { items }))
    }),
    function!(ANSWER, |call| {
        let authority = Live::argument(&call, "authority");
        let chat = call.get("session_id")?;
        let (turn, person) = (call.get("generation")?, call.get("principal")?);
        let answer = Late {
            id: call.get("prompt_id")?,
            kind: call.get("kind")?,
            turn,
            person,
            is_skipped: call.get("skipped")?,
        };
        let answered = answer.take(&authority, chat).await;
        answered.map(|items| json!(Tuple { items }))
    }),
    function!(OPEN_AGAIN, |call| {
        let authority = Live::argument(&call, "authority");
        let (chat, id): (Value, Value) = (call.get("session_id")?, call.get("prompt_id")?);
        open_again(&authority, &chat, &id, &call.get("principal")?).await
    }),
    function!("gateway.session_prompt_restore:gate_answer", |call| {
        let authority = Live::argument(&call, "authority");
        answer(&authority, &Reply::of(&call)?, call.get("response")?).await
    })
    .in_step(),
    function!(ANSWER_LATE, |call| {
        let authority = Live::argument(&call, "authority");
        let value: String = call.get("value")?;
        answer_late(&authority, &Reply::of(&call)?, &value).await
    })
    .in_step(),
];

const SHOW_APPROVAL: &str = "gateway.session_prompt_restore:open_approval.<locals>.register";
const STORE_APPROVAL: &str = "gateway.session_prompt_restore:open_approval.<locals>.write";
const END_APPROVAL: &str = "gateway.session_prompt_restore:open_approval.<locals>.settled";
const SHOW_CLARIFY: &str = "gateway.session_prompt_restore:open_clarify.<locals>.register";
const STORE_CLARIFY: &str = "gateway.session_prompt_restore:open_clarify.<locals>.write";
const SETTLE: &str = "gateway.session_prompt_restore:settle_prompt";
const STORE_END: &str = "gateway.session_prompt_restore:settle_prompt.<locals>.write";
const QUIETLY: &str = "gateway.session_prompt_restore:_quietly";
const ANSWER: &str = "gateway.session_prompt_restore:_restored_answer";
const OPEN_AGAIN: &str = "gateway.session_prompt_restore:_release_unadmitted";
const ANSWER_LATE: &str = "gateway.session_prompt_restore:_answer_restored";
/// The id of the message that an answer becomes. The same answer comes only one time with it.
const MESSAGE: &str = "clarify-restored:";

async fn now(any: &Live<'_>) -> Step<Value> {
    any.function("gateway.session_prompt_restore:time.time", ())
        .await
}

async fn list<'a>(authority: &Live<'a>, chat: Value) -> Step<List<'a>> {
    let store = storage(authority).await?.part("state_meta").await?;
    Ok(List::new(store, chat))
}

/// When the time of a question ends. `null` is never.
fn end(start: &Value, seconds: &Value) -> Value {
    match (start.as_f64(), seconds.as_f64()) {
        (Some(start), Some(seconds)) if seconds > 0.0 => json!(start + seconds),
        _ => Value::Null,
    }
}

// ---- The writes ----

fn not_stored(why: &str) {
    tracing::warn!("prompt ledger write failed; the live prompt keeps its in-memory waiter: {why}");
}

async fn quietly(write: &Live<'_>) -> Step<()> {
    if let Err(error) = except(write.call::<Value>("", ()).await)? {
        not_stored(&error.text());
    }
    Ok(())
}

/// Writes now on the thread of an agent. The thread that serves all chats gives the write to another one.
async fn store_later(any: &Live<'_>, name: &str, known: Value) -> Step<()> {
    let Some(write) = any.callback(name, known, &[]).await? else {
        return Ok(());
    };
    let events = any.other("asyncio:get_running_loop");
    match events.make("", ()).await {
        Ok(Some(events)) => {
            let args = (Value::Null, any.other(QUIETLY), write);
            events.later("run_in_executor", args).await.map(|_| ())
        }
        Err(error) if !is_a(any, &error, &["builtins:RuntimeError"]).await? => Err(error),
        _ => quietly(&write).await,
    }
}

// ---- A command that needs a yes ----

async fn approval(
    authority: &Live<'_>,
    chat: Value,
    turn: Value,
    data: &Live<'_>,
    seconds: Value,
) -> Step<()> {
    let start = now(authority).await?;
    let limit = if seconds.is_null() {
        data.call("get", ["timeout_s"]).await?
    } else {
        seconds.clone()
    };
    let end = end(&start, &limit);
    let id: Value = data.call("__getitem__", ["request_id"]).await?;
    let known = json!({
        "authority": authority, "session_id": chat, "prompt_id": id, "turn": turn, "data": data,
        "route": authority.given("route"),
        "limits": {"timeout_s": seconds, "created_at": start, "deadline_at": end},
    });
    let show = authority.callback(SHOW_APPROVAL, known, &[]).await?;
    let show = authority.call("with_running_generation", (&chat, &turn, show));
    let shown: Value = show.await?;
    let record = json!({
        "kind": "approval", "prompt_id": id, "session_id": chat, "execution_generation": turn,
        "owner_epoch": authority.field::<Value>("epoch").await?,
        "choices": shown.get("choices").filter(|choices| !choices.is_null()).unwrap_or(&json!([])),
        "created_at": start, "deadline_at": end, "state": OPEN,
    });
    let known = json!({
        "authority": authority, "session_id": chat, "prompt_id": id, "record": record,
        "route": authority.given("route"),
    });
    store_later(authority, STORE_APPROVAL, known).await
}

async fn controls<'a>(authority: &Live<'a>, chat: &Value) -> Step<Live<'a>> {
    let live = authority.part_of("sessions.__getitem__", [chat]).await?;
    live.part("controls").await
}

/// Shows the question to the clients and tells the plugins. It gives what the clients got.
async fn show_approval(authority: &Live<'_>, chat: &Value, limits: Value) -> Step<Value> {
    let controls = controls(authority, chat).await?;
    let [route, turn, data] = ["route", "turn", "data"].map(|name| authority.given(name));
    let show = controls.call_named("register", (chat, route, turn, data), limits);
    let shown: Value = show.await?;
    let id: Value = authority.given("prompt_id").field("").await?;
    let known = (authority, chat, &controls, &id);
    authority.function::<()>(OPENED, known).await?;
    Ok(shown)
}

/// The end of the wait closes the stored question too, before the agent goes on.
async fn store_approval(authority: &Live<'_>, chat: Value, id: Value, record: Record) -> Step<()> {
    let list = list(authority, chat.clone()).await?;
    list.open(record).await?;
    let known = json!({"authority": authority, "session_id": chat, "prompt_id": id});
    let ended = authority
        .callback(END_APPROVAL, known, &["_reason"])
        .await?;
    let watch = "approval.gate:observe_gateway_settle";
    let watch = authority.function::<Value>(watch, (authority.given("route"), id, ended));
    watch.await.map(|_| ())
}

// ---- A question with choices ----

async fn clarify(
    authority: &Live<'_>,
    chat: Value,
    turn: Value,
    entry: &Live<'_>,
    seconds: Value,
) -> Step<()> {
    // The start and the end of a wait that began already. A new time would count the sending two times.
    let window = match entry.child("wait_window").await? {
        Some(window) => Some(window.field::<Tuple<(Value, Value)>>("").await?.items),
        None => None,
    };
    let (start, end) = match &window {
        None => {
            let start = now(authority).await?;
            let end = end(&start, &seconds);
            (start, end)
        }
        Some((start, _)) if seconds.is_null() => (start.clone(), Value::Null),
        Some((start, end)) => (start.clone(), end.clone()),
    };
    let known = json!({
        "authority": authority, "session_id": chat, "turn": turn, "entry": entry,
        "limits": {"timeout_s": seconds, "created_at": start, "deadline_at": end},
    });
    let show = authority.callback(SHOW_CLARIFY, known, &[]).await?;
    let show = authority.call("with_running_generation", (&chat, &turn, show));
    let shown: Value = show.await?;
    if !is_true(&shown) {
        return Ok(());
    }
    // The store also gets the end that a client does not show.
    let has_end = window.is_some() || !seconds.is_null();
    let end = window.map_or(end, |(_, end)| end);
    let of = |name: &str| shown.get(name).cloned().unwrap_or_default();
    let record = json!({
        "kind": "clarify", "prompt_id": entry.field::<Value>("clarify_id").await?,
        "session_id": chat, "execution_generation": turn,
        "owner_epoch": authority.field::<Value>("epoch").await?,
        "choices": Some(of("choices")).filter(is_true).unwrap_or_else(|| json!([])),
        "created_at": start, "deadline_at": end, "state": OPEN,
        "question": shown.get("question").cloned().unwrap_or_else(|| "".into()),
        "multi_select": is_true(&of("multi_select")),
    });
    let known = json!({
        "authority": authority, "session_id": chat, "record": record, "has_end": has_end,
    });
    store_later(authority, STORE_CLARIFY, known).await
}

/// Shows the question. `null` means that its wait ended before.
async fn show_clarify(authority: &Live<'_>, chat: &Value, limits: Value) -> Step<Value> {
    let controls = controls(authority, chat).await?;
    let entry = authority.given("entry");
    let id: Value = entry.field("clarify_id").await?;
    // Another program waits for the answer of such a question, and it decides itself.
    let is_far = controls.call::<bool>("remote_responders.__contains__", [&id]);
    if !is_far.await? && is_true(&entry.call("event.is_set", ()).await?) {
        return Ok(Value::Null);
    }
    let args = (chat, authority.given("turn"), &entry);
    let shown = controls
        .call_named("register_clarify", args, limits)
        .await?;
    let known = (authority, chat, &controls, &id);
    authority.function::<()>(OPENED, known).await?;
    Ok(shown)
}

async fn store_clarify(
    authority: &Live<'_>,
    chat: Value,
    mut record: Record,
    has_end: bool,
) -> Step<()> {
    if !has_end {
        // The settings of the profile say how long the turn waits. This reads files, so it comes here.
        let scope = authority.other("gateway.session_authorities:owner_scope");
        let seconds = authority.other("approval.clarify_gateway:get_clarify_timeout");
        let seconds = scope.within("", [authority], seconds.call::<Value>("", ()));
        let end = end(&record["created_at"], &seconds.await?);
        record.insert("deadline_at".to_owned(), end);
    }
    let list = list(authority, chat).await?;
    list.open(record).await.map(|_| ())
}

// ---- The questions of an earlier gateway ----

/// The open ones that a client shows again. When the store does not work, the client opens the chat without them.
async fn of_earlier(authority: &Live<'_>, chat: &Value, lost: &[Value]) -> Step<Vec<Value>> {
    let read = async {
        let epoch: Value = authority.field("epoch").await?;
        let questions = list(authority, chat.clone()).await?;
        questions
            .of_earlier(&epoch, now(authority).await?, lost)
            .await
    };
    Ok(except(read.await)?.unwrap_or_else(|error| {
        let chat = text(chat);
        tracing::warn!("restoring open prompts failed for {chat}: {}", error.text());
        Vec::new()
    }))
}

/// Whether the answer of this person is a message of the chat already.
async fn is_message(store: &Live<'_>, chat: &Value, id: &Value, person: &Value) -> Step<bool> {
    let request = format!("{MESSAGE}{}", text(id));
    let named = json!({"principal_id": person, "session_id": chat, "request_id": request});
    let found = store.make_named("admissions.find", (), named).await?;
    Ok(found.is_some())
}

/// An answer for a question that no turn waits for.
struct Late {
    id: Value,
    kind: Value,
    turn: Value,
    person: Value,
    is_skipped: bool,
}

impl Late {
    async fn take(self, authority: &Live<'_>, chat: Value) -> Step<(&'static str, Option<Record>)> {
        let store = storage(authority).await?;
        let rows = json!({"session_id": chat});
        let rows = store.part_of_named("admissions.list", (), rows).await?;
        let of_row = new("operator:attrgetter", ["generation", "status"], json!({}));
        let rows = new("builtins:map", (of_row, rows), json!({}));
        let rows: Vec<Tuple<(Value, Value)>> = store.function("builtins:list", [rows]).await?;
        let lost = rows.into_iter().map(|row| row.items);
        let lost = lost.filter(|(_, status)| plain(status) == "unknown");
        let lost: Vec<_> = lost.map(|(turn, _)| turn).collect();
        let can_repair = !self.is_skipped && lost.contains(&self.turn);
        let given = Given {
            asked: Asked {
                kind: self.kind,
                turn: self.turn,
                epoch: authority.field("epoch").await?,
                now: now(authority).await?,
            },
            person: self.person,
            lost,
            is_skipped: self.is_skipped,
        };
        let questions = List::new(store.part("state_meta").await?, chat.clone());
        let (verdict, record) = questions.answer(&self.id, &given).await?;
        // The gateway can end between the answer and its message. Then the same person sends it again.
        if can_repair
            && verdict == "already_resolved"
            && let Some(record) = &record
        {
            let is = |name: &str, value: &Value| record.get(name) == Some(value);
            let is_own = !record.get("skipped").is_some_and(is_true)
                && is("delivery", &RESTORED.into())
                && is("principal_id", &given.person);
            if is_own && !is_message(&store, &chat, &self.id, &given.person).await? {
                return Ok(("accepted", Some(record.clone())));
            }
        }
        Ok((verdict, record))
    }
}

/// Opens a question again when its answer did not become a message. `true` means that it did. The message can be in
/// the store after an error too, and then a second person must not answer.
async fn open_again(authority: &Live<'_>, chat: &Value, id: &Value, person: &Value) -> Step<bool> {
    let store = storage(authority).await?;
    if is_message(&store, chat, id, person).await? {
        return Ok(true);
    }
    let open = store.other(RELEASE);
    let args = (store.part("state_meta").await?, chat, id);
    let open = open.call_named::<Value>("", args, json!({"principal": person}));
    open.await.map(|_| false)
}

// ---- An answer ----

/// An answer for a question of a chat.
struct Reply<'a> {
    client: Live<'a>,
    chat: Live<'a>,
    /// Gives the answer to the turn that waits.
    to_turn: Live<'a>,
    turn: Value,
    id: Value,
    kind: Value,
}

impl<'a> Reply<'a> {
    fn of(call: &'a Call) -> Option<Self> {
        Some(Self {
            client: Live::argument(call, "actor"),
            chat: Live::argument(call, "ref"),
            to_turn: Live::argument(call, "live_answer"),
            turn: call.get("generation")?,
            id: call.get("prompt_id")?,
            kind: call.get("kind")?,
        })
    }
}

/// Does work with the store on another thread. `None` means that the store does not work, and then only the turn that
/// waits decides. A refusal goes on.
async fn in_thread(
    authority: &Live<'_>,
    name: &str,
    args: &[Value],
    named: Value,
) -> Step<Option<Value>> {
    let work = async {
        let first = if [CHECK, TAKEN].contains(&name) {
            json!(storage(authority).await?.part("state_meta").await?)
        } else {
            json!(authority)
        };
        let mut all = vec![json!(authority.other(name)), first];
        all.extend_from_slice(args);
        let thread = authority.other("asyncio:to_thread");
        thread.call_named("", all, named).await
    };
    match except(work.await)? {
        Ok(done) => Ok(Some(done)),
        Err(error) => match reason(&error) {
            Some("storage_unavailable") if *error.field("field") == "prompt_ledger" => Ok(None),
            Some(_) => Err(error),
            None => {
                tracing::warn!(
                    "prompt ledger unavailable; the answer is arbitrated in memory only: {}",
                    error.text()
                );
                Ok(None)
            }
        },
    }
}

/// One answer of a client that may answer.
async fn answer(authority: &Live<'_>, reply: &Reply<'_>, response: Value) -> Step<Value> {
    let to_turn = async || reply.to_turn.call::<Value>("", ()).await;
    let field = if reply.kind == "clarify" {
        "answer"
    } else {
        "choice"
    };
    let is_good = reply.id.as_str().is_some_and(|id| !id.is_empty())
        && response
            .as_object()
            .is_some_and(|response| response.len() == 1);
    let Some(value) = response
        .get(field)
        .filter(|value| is_good && is_text(value))
    else {
        // This refuses it.
        return to_turn().await;
    };
    let chat: Value = reply.chat.field("session_id").await?;
    let args = [chat.clone(), reply.id.clone()];
    let controls = controls(authority, &chat).await?;
    if controls.call("pending.__contains__", [&reply.id]).await? {
        let named = json!({
            "kind": reply.kind, "generation": reply.turn, "now": now(authority).await?,
            "epoch": authority.field::<Value>("epoch").await?,
        });
        in_thread(authority, CHECK, &args, named).await?;
        let receipt = to_turn().await?;
        if receipt
            .get("status")
            .is_some_and(|status| status == "resolved")
        {
            let named = json!({"now": now(authority).await?});
            in_thread(authority, TAKEN, &args, named).await?;
        }
        return Ok(receipt);
    }
    // A task takes the answer. When the client goes away, the task still opens the question again after an error.
    let args = (
        authority,
        &reply.client,
        &reply.chat,
        &reply.turn,
        &reply.id,
        value,
        &reply.kind,
        &reply.to_turn,
    );
    let work = authority.other(ANSWER_LATE).later("", args).await?;
    let track = authority.other("gateway.session_runtime_workers:track_mutation");
    let task = track.later("", (authority, work)).await?;
    authority.function("asyncio:shield", [task]).await
}

/// An answer for a question that no turn waits for. One at a time, so that a second try sees how the first one ended.
async fn answer_late(authority: &Live<'_>, reply: &Reply<'_>, value: &str) -> Step<Value> {
    let chat: Value = reply.chat.field("session_id").await?;
    let turns = authority.other("gateway.session_authority:keyed_turn");
    let table = authority.other("gateway.session_prompt_restore:_restored_turns");
    let items = (chat.clone(), reply.id.clone());
    let work = late(authority, reply, &chat, value);
    turns.within("", (table, Tuple { items }), work).await
}

async fn late(authority: &Live<'_>, reply: &Reply<'_>, chat: &Value, value: &str) -> Step<Value> {
    let person: Value = reply.client.field("subject").await?;
    let args = [chat.clone(), reply.id.clone()];
    let is_skipped = strip(value).is_empty();
    let named = json!({
        "kind": reply.kind, "generation": reply.turn, "principal": person, "skipped": is_skipped,
    });
    let taken = in_thread(authority, ANSWER, &args, named).await?;
    let taken = taken.as_ref().and_then(members).map(Vec::as_slice);
    let (verdict, record) = match taken {
        Some([verdict, record]) if verdict != "untracked" => (verdict, record),
        _ => return reply.to_turn.call("", ()).await,
    };
    if verdict != "accepted" {
        return Ok(json!({"status": "already_resolved", "prompt_id": reply.id}));
    }
    let close = async || -> Step<()> {
        // The clients take the question away.
        if let Some(live) = authority.make("sessions.get", [chat]).await? {
            let args = (chat, &reply.turn, &reply.id);
            live.call::<Value>("controls.settle_restored", args).await?;
        }
        Ok(())
    };
    let sent = if is_skipped {
        Ok(())
    } else {
        send(authority, reply, record, value).await
    };
    if let Err(error) = except(sent)? {
        let args = [chat.clone(), reply.id.clone(), person];
        let is_message = in_thread(authority, OPEN_AGAIN, &args, json!({})).await?;
        if is_message == Some(true.into()) {
            close().await?;
        }
        return Err(error);
    }
    close().await?;
    Ok(json!({"status": "resolved", "prompt_id": reply.id}))
}

/// The answer becomes the next message of the person.
async fn send(authority: &Live<'_>, reply: &Reply<'_>, record: &Value, value: &str) -> Step<()> {
    let question = record.get("question").map_or_else(String::new, text);
    let message = match strip(&question) {
        "" => value.to_owned(),
        question => format!("(Reply to your question: {question})\n{value}"),
    };
    let named = json!({
        "request_id": format!("{MESSAGE}{}", text(&reply.id)), "ref": reply.chat,
        "payload": {"text": message}, "intent": "queue",
    });
    let message = new("gateway.session_contract:Submission", (), named);
    let sent = authority.make("submit", (&reply.client, message)).await;
    match sent {
        // The chat has it already.
        Err(error)
            if reason(&error) == Some("admission_conflict")
                && *error.field("field") == "request_id" =>
        {
            Ok(())
        }
        sent => sent.map(|_| ()),
    }
}
