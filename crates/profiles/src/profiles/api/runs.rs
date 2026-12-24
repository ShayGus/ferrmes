//! `POST /v1/runs`: starts a turn, and answers before the turn is over. The client reads the run later.

use base16ct::lower;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::{
    chat::REFUSED,
    completions::{History, PROFILE},
    database::without_tuples,
    repeats::Store,
    reply::{refused, store_refused},
    requests::{
        Choice, HEADERS, LONGEST_NAME, OWN_NAME, chat_key, header, read_json, refuse_when_full,
    },
    run_table::forget,
    sessions::gate,
};
use crate::{
    profiles::http::{
        Halt, Made, ask, finish, is_a, later, or_python, part_of, tell, text_of, together,
    },
    python::{is_true, json_compact_line, sorted, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Plain, PlainRef, Tuple},
    },
};

/// The Python program does this itself. It reads the saved answer in the thread that it runs in.
pub(in crate::profiles) const HISTORY: &[Rule] = &[Rule::flow(
    "gateway.platforms.api_server_runs:_resolve_conversation_history",
    &[],
    |call| {
        Box::pin(async move {
            let Plain(body) = call.get("body")?;
            let saved = async |previous: &Value| {
                let store = Live::argument(&call, "self")
                    .part_of("_current_response_store", ())
                    .await?;
                Ok(store.call("get", [PlainRef(previous)]).await?)
            };
            let items = match found(&body, saved).await {
                Ok((messages, instructions, start)) => (messages, instructions, start, Value::Null),
                Err(Halt::Done(refusal)) => match refusal.into_result() {
                    Ok(refusal) => {
                        let instructions = body.get("instructions").cloned();
                        (
                            Vec::new(),
                            instructions.unwrap_or_default(),
                            Value::Null,
                            refusal,
                        )
                    }
                    Err(error) => return Some(Answer::raises(error)),
                },
                Err(Halt::ForPython) => return None,
            };
            let (messages, instructions, start, refusal) = items;
            let messages: Vec<_> = messages.into_iter().map(Plain).collect();
            let items = (messages, Plain(instructions), start, refusal);
            Answer::of(&Tuple { items })
        })
    },
)];

const CANCELLED: &str = "asyncio.exceptions:CancelledError";
/// The tables of a run in this process.
const TABLES: [&str; 6] = [
    "_run_streams",
    "_run_streams_created",
    "_run_approval_sessions",
    "_run_statuses",
    "_run_owners",
    "_run_idempotency_ids",
];

pub(in crate::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server_runs:_handle_runs",
        &[HEADERS, LONGEST_NAME, OWN_NAME, PROFILE],
        |call| Box::pin(async move { finish(start(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_admit_run_to_authority",
        &[],
        |call| Box::pin(async move { finish(admit(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_runs:_resolve_live_session_id",
        &[],
        |call| {
            Box::pin(async move {
                let id: String = call.get("session_id")?;
                finish(newest(&call, id).await)
            })
        },
    ),
];

/// The id of the chat now. When Hermes made a chat shorter, it continued it with another id, and nobody may write to
/// the old one.
async fn newest(call: &Call, id: String) -> Result<String, Halt> {
    let own = Live::argument(call, "self");
    let store = own.make("_ensure_store_async", json!([])).await?;
    let store = own.make("_store_beside", json!([store])).await?;
    let Some(store) = store else {
        return Ok(id);
    };
    let find = store.call::<Value>("aio.lineage.resolve_resume_target", json!([id]));
    match find.await {
        Ok(found) if is_true(&found) => Ok(str_of(&found)),
        Ok(_) => Ok(id),
        Err(error) if error.is(CANCELLED) => Err(error.into()),
        Err(error) => {
            let kind = error.class_name();
            tracing::debug!("/v1/runs live-session resolve failed for {id}: {kind}");
            Ok(id)
        }
    }
}

/// The key of a request that starts only one run.
struct Key {
    /// Who the client is.
    scope: String,
    name: String,
    sum: String,
}

impl Key {
    async fn of(call: &Call, body: &Value, chat: &Value) -> Result<Option<Self>, Halt> {
        let name = header(&or_python(call.need(HEADERS))?, "Idempotency-Key")?;
        if name.len() > 255 || !name.bytes().all(|letter| letter.is_ascii_graphic()) {
            let text = "Idempotency-Key must be 1-255 visible ASCII characters";
            let code = json!({"code": "invalid_idempotency_key"});
            return Err(refused(400, text, code).into());
        }
        if name.is_empty() {
            return Ok(None);
        }
        let chat = Some(chat).filter(|chat| is_true(chat));
        let all = json!({"body": body, "gateway_session_key": chat.unwrap_or(&"".into())});
        let all = or_python(json_compact_line(&sorted(all)).ok())?;
        Ok(Some(Self {
            scope: scope(call).await?,
            name,
            sum: lower::encode_string(&Sha256::digest(all)),
        }))
    }
}

async fn scope(call: &Call) -> Result<String, HermesError> {
    let request = json!([Object::argument("request")]);
    tell(call, "self", "_run_idempotency_scope", request).await
}

/// The time until which a member of a room can read its run.
fn until() -> Value {
    let request = [Object::argument("request")];
    let until = "gateway.platforms.api_server_runs:_room_retention_until";
    json!({"retention_until": Made::by(until, request, json!({}))})
}

/// The answer to a request that started a run, now or before.
/// `gateway.platforms.api_server_runs:_accepted_response` of Hermes.
fn accepted(id: &str, status: &Value, chat: &Value, is_old: bool) -> Value {
    let mut headers = json!({});
    if is_old {
        headers["Idempotency-Replayed"] = "true".into();
    }
    if is_true(chat) {
        headers["X-Hermes-Session-Key"] = chat.clone();
    }
    let body = json!({"run_id": id, "status": status, "replayed": is_old});
    json!(Made::by(
        "aiohttp.web:json_response",
        [body],
        json!({"status": 202, "headers": headers}),
    ))
}

/// The run that the same request started before, or the refusal of another request with the same key.
/// `gateway.platforms.api_server_runs:_replay_or_conflict` of Hermes.
async fn replay(call: &Call, how: &str, saved: &Value, chat: &Value) -> Result<Value, Halt> {
    if how == "conflict" {
        let text = "Idempotency-Key was already used with a different request payload";
        let code = json!({"code": "idempotency_key_conflict"});
        return Err(refused(409, text, code).into());
    }
    let id = str_of(or_python(saved.get("run_id"))?);
    let read = json!([Object::argument("request"), id]);
    let now: Value = tell(call, "self", "_durable_run_status", read).await?;
    let state = Some(&now).filter(|state| is_true(state));
    let state = state.or(saved.get("status")).unwrap_or_default();
    let status = state.get("status").cloned();
    Ok(accepted(
        &id,
        &status.unwrap_or_else(|| "queued".into()),
        chat,
        true,
    ))
}

/// What the client says to the agent.
/// `gateway.platforms.api_server_runs:_run_user_message` of Hermes.
fn message(input: &Value) -> Result<Value, Halt> {
    let no = |text| Halt::from(refused(400, text, json!({})));
    if !is_true(input) {
        return Err(no("Missing 'input' field"));
    }
    let message = match input {
        Value::String(_) => input.clone(),
        Value::Array(items) => {
            let last = or_python(items.last().and_then(Value::as_object))?;
            last.get("content").cloned().unwrap_or_default()
        }
        _ => Value::Null,
    };
    if is_true(&message) {
        Ok(message)
    } else {
        Err(no("No user message found in input"))
    }
}

/// The chat before the message, if the request has it.
fn given_before(body: &Value) -> Result<Vec<Value>, Halt> {
    let history = body.get("conversation_history").unwrap_or_default();
    if !is_true(history) {
        return Ok(Vec::new());
    }
    let no = |text: &str| Halt::from(refused(400, text, json!({})));
    let history = history
        .as_array()
        .ok_or_else(|| no("'conversation_history' must be an array of message objects"))?;
    let read = |(place, entry): (usize, &Value)| {
        let get = |name| entry.as_object()?.get(name).map(str_of);
        let (Some(role), Some(content)) = (get("role"), get("content")) else {
            let text =
                format!("conversation_history[{place}] must have 'role' and 'content' fields");
            return Err(no(&text));
        };
        Ok(json!({"role": role, "content": content}))
    };
    history.iter().enumerate().map(read).collect()
}

/// The messages of the input before the last one.
fn before_last(input: &Value) -> Result<Vec<Value>, Halt> {
    let mut messages = Vec::new();
    let items = input.as_array().map_or_default(Vec::as_slice);
    for item in items.split_last().map_or(&[][..], |(_, before)| before) {
        let get = |name| item.as_object()?.get(name).filter(|value| is_true(value));
        let (Some(role), Some(content)) = (get("role"), get("content")) else {
            continue;
        };
        let text = match content {
            Value::Array(parts) => {
                let mut texts = Vec::new();
                for part in parts.iter().filter(|part| part["type"] == "text") {
                    let text = part.get("text").map_or(Some(""), Value::as_str);
                    texts.push(or_python(text)?);
                }
                texts.join(" ")
            }
            content => str_of(content),
        };
        messages.push(json!({"role": role, "content": text}));
    }
    Ok(messages)
}

/// The chat before the message, its instructions, and the id of the chat of the answer that the request continues.
/// `saved` reads such an answer.
/// `gateway.platforms.api_server_runs:_resolve_conversation_history` of Hermes.
async fn found(
    body: &Value,
    saved: impl AsyncFnOnce(&Value) -> Result<Value, Halt>,
) -> Result<(Vec<Value>, Value, Value), Halt> {
    let mut messages = given_before(body)?;
    let mut instructions = body.get("instructions").cloned().unwrap_or_default();
    let mut start = Value::Null;
    let previous = body.get("previous_response_id").filter(|id| is_true(id));
    if let Some(previous) = previous.filter(|_| messages.is_empty()) {
        let mut saved = or_python(without_tuples(saved(previous).await?))?;
        if is_true(&saved) {
            let mut take = |name| saved.get_mut(name).map_or_default(Value::take);
            if let Value::Array(history) = take("conversation_history") {
                messages = history;
            }
            start = take("session_id");
            if instructions.is_null() {
                instructions = take("instructions");
            }
        }
    }
    if messages.is_empty() {
        messages = before_last(&body["input"])?;
    }
    Ok((messages, instructions, start))
}

/// The chat before the message.
struct Before {
    messages: Vec<Value>,
    instructions: Value,
    /// The chat of the answer that the request continues, when it began and now.
    start: Value,
    chat: Value,
}

impl Before {
    async fn of(call: &Call, body: &Value) -> Result<Self, Halt> {
        let saved = async |previous: &Value| {
            let get = part_of(Store::of(call).await?.0, "get");
            let args = json!([get, PlainRef(previous)]);
            Ok(gate(call).await?.call("to_thread", args).await?)
        };
        let (messages, instructions, start) = found(body, saved).await?;
        let find = "gateway.platforms.api_server_authority_runs:continued_session";
        let args = json!([Object::argument("self"), start]);
        let Tuple {
            items: (chat, refusal),
        } = ask::<Tuple<(Value, Value)>>(call, find, args).await?;
        if !refusal.is_null() {
            return Err(refusal.into());
        }
        Ok(Self {
            messages,
            instructions,
            start,
            chat,
        })
    }
}

/// The label for the memory of the agent: who wrote the message. It gives no right.
async fn author(call: &Call, body: &Value) -> Result<Value, Halt> {
    let read = "gateway.platforms.api_server:_request_turn_author";
    match ask::<Value>(call, read, json!([PlainRef(body)])).await {
        Ok(author) => Ok(author),
        Err(error) if is_a(call, &error, Object::name("builtins:ValueError")).await => {
            let code = json!({"code": "invalid_author"});
            Err(refused(400, &text_of(call, &error).await, code).into())
        }
        Err(error) => Err(error.into()),
    }
}

/// A call of a method of the HTTP interface for [`together`].
fn own(method: &str, args: Value, named: Value) -> Value {
    later(Object::argument("self"), method, args, named)
}

/// A request that Rust has read and checked.
struct Asked {
    body: Value,
    /// The name that the client gave to its chat.
    chat_name: Value,
    key: Option<Key>,
    message: Value,
    author: Value,
    before: Before,
    /// The id of the chat that the request continues.
    wished: Value,
    choice: Choice,
}

impl Asked {
    async fn of(call: &Call) -> Result<Self, Halt> {
        let chat_name = json!(chat_key(call).await?);
        let Ok(body) = read_json(call).await? else {
            return Err(refused(400, "Invalid JSON", json!({})).into());
        };
        let own = Live::argument(call, "self");
        let args = json!([Object::argument("request"), Plain(body)]);
        let read = own.call("_normalize_room_dispatch", args);
        let Tuple {
            items: (body, refusal),
        }: Tuple<(Value, Value)> = read.await?;
        if !refusal.is_null() {
            return Err(refusal.into());
        }
        let Plain(body) = or_python(serde_json::from_value(body).ok())?;
        let get = |name| body.get(name).unwrap_or_default();
        let key = Key::of(call, &body, &chat_name).await?;
        let message = message(get("input"))?;
        let author = author(call, &body).await?;
        let before = Before::of(call, &body).await?;
        let wished = [get("session_id"), &before.chat];
        let wished = wished.into_iter().find(|id| is_true(id)).cloned();
        let place = [wished.clone().unwrap_or_default(), chat_name.clone()];
        let choice = match Choice::of(call, &body, &place, get("model"), true).await? {
            (_, Some(refusal)) => return Err(refusal.into()),
            (choice, None) => choice,
        };
        let [wished, chat_name] = place;
        Ok(Self {
            body,
            chat_name,
            key,
            message,
            author,
            before,
            wished,
            choice,
        })
    }

    /// The answer to a request that came before.
    async fn answered(&self, call: &Call) -> Result<Option<Value>, Halt> {
        let Some(Key { scope, name, sum }) = &self.key else {
            return Ok(None);
        };
        let own = Live::argument(call, "self");
        let find = json!([scope, name, sum]);
        let found = own.call_named("_run_idempotency_store.lookup", find, until());
        let Tuple {
            items: (how, Plain(saved)),
        }: Tuple<(String, Plain)> = found.await?;
        if how == "conflict" || (how == "reused" && !saved.is_null()) {
            return replay(call, &how, &saved, &self.chat_name).await.map(Some);
        }
        Ok(None)
    }
}

/// The chat for a new run.
struct Place<'a> {
    id: String,
    /// It is a chat that the client chose, and no new one for this run.
    is_known: bool,
    /// The client chose it with a name.
    is_named: bool,
    history: History<'a>,
    /// The history is from the saved chat. The result of work in the background goes there too, so the agent may
    /// leave work behind only when the next run reads this chat.
    is_saved: bool,
}

impl<'a> Place<'a> {
    async fn of(call: &'a Call, asked: &mut Asked, run: &str) -> Result<Self, Halt> {
        let own = Live::argument(call, "self");
        // A chat with an id keeps its own name. Only a new chat takes the name of the client.
        let is_named = !is_true(&asked.wished) && is_true(&asked.chat_name);
        let mut chosen = asked.wished.clone();
        if is_named {
            let find = own.child("_declared_conversation_session").await?;
            let args = json!([find, asked.chat_name]);
            chosen = gate(call).await?.call("to_thread", args).await?;
        }
        let is_known = is_true(&chosen);
        let mut id = run.to_owned();
        if is_known {
            let newest = "gateway.platforms.api_server_runs:_resolve_live_session_id";
            id = ask(call, newest, json!([own, str_of(&chosen)])).await?;
        }
        let messages = std::mem::take(&mut asked.before.messages);
        let previous = asked.body.get("previous_response_id");
        let is_saved = !previous.is_some_and(is_true) && messages.is_empty();
        let mut history = History::Given(messages);
        if is_saved && is_known {
            let read = own.make("_conversation_history_for_session", json!([id]));
            if let Some(saved) = read.await? {
                history = History::Saved(saved);
            }
        }
        Ok(Self {
            id,
            is_known,
            is_named,
            history,
            is_saved,
        })
    }
}

/// Gives a new run its place in the tables. The result is the object with its events, or the answer if the same
/// request made a run in the meantime.
async fn register<'a>(
    call: &'a Call,
    asked: &Asked,
    [run, owner, chat]: [&str; 3],
) -> Result<Live<'a>, Halt> {
    let now: f64 = ask(call, "time:time", json!([])).await?;
    let events = Live::name(call, "gateway.platforms.api_server_runs:_RunStream");
    let events = events.make("", json!([])).await?;
    let events = or_python(events)?;
    let name: Value = or_python(call.need(OWN_NAME))?;
    let model = PlainRef(asked.body.get("model").unwrap_or(&name));
    let state = json!({"created_at": now, "session_id": chat, "model": model});
    let set = |table: &str, value: Value| {
        let set = format!("{table}.__setitem__");
        own(&set, json!([run, value]), json!({}))
    };
    let new = vec![
        set("_run_owners", owner.into()),
        set("_run_streams", json!(events)),
        set("_run_streams_created", now.into()),
        set("_run_approval_sessions", run.into()),
        own("_set_run_status", json!([run, "queued"]), state),
    ];
    together(call, new).await?;
    let Some(Key { scope, name, sum }) = &asked.key else {
        return Ok(events);
    };
    let field = |name| part_of(Object::argument("self"), name);
    let state = own("_run_statuses.get", json!([run]), json!({}));
    let mut named = until();
    named["owner_pid"] = field("_run_owner_pid");
    named["owner_started"] = field("_run_owner_started");
    let reserve = Live::argument(call, "self");
    let args = json!([scope, name, sum, run, state]);
    let made = reserve.call_named("_run_idempotency_store.reserve", args, named);
    let Tuple {
        items: (how, Plain(saved)),
    }: Tuple<(String, Plain)> = made.await?;
    if how != "created" {
        forget(call, run, &TABLES[..5]).await?;
        let answer = replay(call, &how, &saved, &asked.chat_name).await?;
        return Err(answer.into());
    }
    tell::<Value>(call, "self", "_run_idempotency_ids.add", json!([run])).await?;
    Ok(events)
}

async fn start(call: &Call) -> Result<Value, Halt> {
    let mut asked = Asked::of(call).await?;
    // The run of the same request can have the last free place, so this comes before the look at the free places.
    if let Some(answer) = asked.answered(call).await? {
        return Ok(answer);
    }
    refuse_when_full(call).await?;
    let id = format!("run_{}", Uuid::new_v4().simple());
    let owner = match &asked.key {
        Some(key) => key.scope.clone(),
        None => scope(call).await?,
    };
    let place = Place::of(call, &mut asked, &id).await?;
    let events = register(call, &asked, [&id, &owner, &place.id]).await?;
    let run = Launch::of(call, &id, &asked, &place, &events).await?;
    let mut elsewhere = None;
    if place.is_known {
        // Another program can have this chat open. Then it runs the turn, because a chat has only one writer.
        let args = json!([place.id, PlainRef(&asked.message), asked.author]);
        elsewhere = Live::argument(call, "self")
            .make("_admit_to_live_bot_chat", args)
            .await?;
    }
    if let Some(elsewhere) = &elsewhere {
        run.follow_chat(elsewhere, &place.id).await?;
    } else {
        // Only now, because the gateway can take over the chats while this request waits.
        let own = Live::argument(call, "self");
        if own
            .child("gateway_runner.session_authority")
            .await?
            .is_some()
        {
            run.admit(asked.key.as_ref(), &place).await?;
        }
    }
    tell::<Value>(call, "self", "_activate_admitted_request", json!([])).await?;
    run.work(elsewhere.as_ref()).await?;
    Ok(accepted(&id, &"started".into(), &asked.chat_name, false))
}

/// A run that is ready to start.
struct Launch<'a> {
    call: &'a Call,
    id: &'a str,
    /// The object that Hermes keeps for the run.
    object: Live<'a>,
}

impl<'a> Launch<'a> {
    async fn of(
        call: &'a Call,
        id: &'a str,
        asked: &Asked,
        place: &Place<'_>,
        events: &Live<'_>,
    ) -> Result<Self, Halt> {
        let Asked {
            body,
            chat_name,
            message,
            author,
            before,
            choice,
            ..
        } = asked;
        // Only the check of a room grant makes these.
        let room = |name| {
            let value = body.get(name).filter(|value| value.is_object());
            json!(PlainRef(value.unwrap_or_default()))
        };
        let wish = |name| json!(PlainRef(choice.wishes.get(name).unwrap_or_default()));
        let turn = json!({
            "ephemeral_system_prompt": PlainRef(&before.instructions), "session_id": place.id,
            "gateway_session_key": chat_name, "route": PlainRef(&choice.route),
            "room_dispatch": room("hosted_room_dispatch"), "room_execution_policy": room("_room_execution_policy"),
            "requested_model": wish("requested_model"), "requested_provider": wish("requested_provider"),
            "model_options": wish("model_options"),
        });
        let has_moved = is_true(&before.chat) && before.chat != before.start;
        let walked = has_moved && before.chat == place.id;
        let profile: Value = or_python(call.need(PROFILE))?;
        let args = json!([
            Object::argument("self"),
            id,
            events,
            place.id,
            chat_name,
            place.is_named,
            PlainRef(message),
            place.history.for_python(),
            place.is_saved,
        ]);
        let named = json!({
            "agent_kwargs": turn, "request_profile": profile, "turn_author": author,
            "walked_from": walked.then_some(&before.start),
        });
        let object = Live::name(call, "gateway.platforms.api_server_runs:_RunLaunch");
        let object = object.make_named("", args, named).await?;
        let nothing = || HermesError::new("builtins:TypeError", "there is no run");
        Ok(Self {
            call,
            id,
            object: object.ok_or_else(nothing)?,
        })
    }

    /// The program that has the chat open can put the message into another chat. Then the run names that one.
    /// `gateway.platforms.api_server_runs:_retarget_to_delivered_chat` of Hermes.
    async fn follow_chat(&self, elsewhere: &Live<'_>, session: &str) -> Result<(), HermesError> {
        let Some(record) = elsewhere.item(1).await? else {
            return Ok(());
        };
        let chat: Value = record.call("get", json!(["session_id"])).await?;
        if !is_true(&chat) || chat == session {
            return Ok(());
        }
        self.object.set("session_id", &chat).await?;
        let args = json!([self.id, "queued"]);
        let state = own("_set_run_status", args, json!({"session_id": chat}));
        together(self.call, vec![state]).await
    }

    /// Lets the owner of all chats have the message. It can refuse it.
    async fn admit(&self, key: Option<&Key>, place: &Place<'_>) -> Result<(), Halt> {
        let scope = key.map_or("", |key| &key.scope);
        let name = key.map(|key| &key.name);
        let own = Object::argument("self");
        let refuse = part_of(Object::argument("_api_server"), "_openai_error");
        let args = json!([
            own,
            self.object,
            self.id,
            place.is_saved,
            place.is_named,
            scope,
            name,
            refuse
        ]);
        let admit = "gateway.platforms.api_server_runs:_admit_run_to_authority";
        let refusal: Value = ask(self.call, admit, args).await?;
        if refusal.is_null() {
            Ok(())
        } else {
            Err(refusal.into())
        }
    }

    /// Starts the work in the background.
    async fn work(&self, elsewhere: Option<&Live<'_>>) -> Result<(), HermesError> {
        let Self {
            call, id, object, ..
        } = self;
        let named = json!({"_api_server": Object::argument("_api_server")});
        let mut args = vec![json!(Object::argument("self")), json!(object)];
        let work = if let Some(elsewhere) = elsewhere {
            for place in 0..2 {
                args.push(json!(Made::by(
                    "operator:getitem",
                    json!([elsewhere, place]),
                    json!({})
                )));
            }
            let work = "gateway.platforms.api_server_runs:_execute_run_via_live_owner";
            json!(Made::by(work, args, named))
        } else {
            let work = "gateway.platforms.api_server_runs:_execute_run";
            json!(Made::by(work, args, named))
        };
        let task = Made::by("asyncio:create_task", [work], json!({}));
        // The run can end at once, so its task must have its place before that.
        let keep = own(
            "_active_run_tasks.__setitem__",
            json!([id, task]),
            json!({}),
        );
        let task = own("_active_run_tasks.get", json!([id]), json!({}));
        let end = part_of(Object::argument("self"), "_background_tasks.discard");
        let calls = vec![
            keep,
            own("_background_tasks.add", json!([task]), json!({})),
            later(&task, "add_done_callback", json!([end]), json!({})),
        ];
        together(call, calls).await
    }
}

/// Puts the message of a run into the queue of the owner of all chats, or refuses it.
async fn admit(call: &Call) -> Result<Value, Halt> {
    let id: String = or_python(call.get("run_id"))?;
    let is_saved: bool = or_python(call.get("session_history_delivery"))?;
    let (launch, own_part) = (Live::argument(call, "launch"), Live::argument(call, "self"));
    let field = |name| part_of(&launch, name);
    let more = json!({
        "user_message": field("user_message"), "conversation_history": field("conversation_history"),
        "active_run_id": id, "run_owner_scope": own("_run_owners.__getitem__", json!([id]), json!({})),
        "durable_approvals": true, "turn_author": field("turn_author"), "history_from_session": is_saved,
        "session_history_delivery": if is_saved { "1" } else { "" },
        "bind_declared_conversation": Object::argument("_declared_selected"),
        "walked_from": field("walked_from"),
    });
    let admit = async {
        let mut named: Value = launch.field("agent_kwargs").await?;
        if let (Value::Object(named), Value::Object(more)) = (&mut named, more) {
            named.extend(more);
        }
        let scope = json!([field("request_profile")]);
        let admit = Live::name(call, "gateway.session_api_turn:admit_api_turn_async");
        let admit = admit.make_named("", [&own_part], named);
        own_part.within("_profile_scope", scope, admit).await
    };
    let error = match admit.await {
        Ok(admission) => {
            launch.set("admission", json!(admission)).await?;
            return Ok(Value::Null);
        }
        Err(error) if error.is(CANCELLED) => return Err(error.into()),
        Err(error) => error,
    };
    if !is_a(call, &error, Object::name(REFUSED)).await {
        // The message can be in the queue already, and a second one would do the work two times.
        let find = Object::name("gateway.platforms.api_server_authority_runs:run_admission");
        let found = Live::name(call, "asyncio:to_thread");
        let found = found.make("", json!([find, own_part, id])).await?;
        if let Some(found) = found
            && let Some(authority) = found.item(0).await?
        {
            let row = Made::by("operator:getitem", json!([found, 1]), json!({}));
            let chat = json!([row, "target_session_id"]);
            let chat = Made::by("operator:getitem", chat, json!({}));
            let chat = json!([part_of(&authority, "profile_id"), chat]);
            let chat = Made::by("gateway.session_contract:SessionRef", chat, json!({}));
            let items = (authority, chat, row);
            launch.set("admission", Tuple { items }).await?;
            return Ok(Value::Null);
        }
    }
    // Nobody works on this run. The same request must be refused again.
    forget(call, &id, &TABLES).await?;
    let key: Value = or_python(call.get("idempotency_key"))?;
    if is_true(&key) {
        let args = json!([Object::argument("idempotency_scope"), key]);
        tell::<Value>(call, "self", "_run_idempotency_store.forget", args).await?;
    }
    Ok(store_refused(call, &error).await)
}
