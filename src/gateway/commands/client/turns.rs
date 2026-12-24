//! Sending messages to the agent, stopping it and answering its questions.

use serde_json::{Map, Value, json};

use super::super::{
    discard::storage,
    loose::plain,
    step::{Step, read, reason, refusal},
};
use super::open::{is_of_client, may};
use crate::gateway::rules::{
    Call, HermesError, Rule,
    live::Live,
    values::{Tuple, is_true, members},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "gateway.session_controls:AuthorityConnection.submit",
        |call| { submit(&on_chat(&call), call.get("params")?).await }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection._typed_voice_stop",
        |call| { stops_voice(&on_chat(&call), &call.get("params")?).await }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.submission",
        |call| {
            let with_files = call.get("use_staged_images")?;
            let message = message(&on_chat(&call), &call.get("params")?, with_files).await;
            message.map(|message| json!(message.whole))
        }
    ),
    function!(
        "gateway.session_controls:AuthorityConnection.mutate",
        |call| {
            let changed = change(&on_chat(&call), call.get("params")?).await;
            changed.map(|changed| json!(changed))
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.receipt",
        |call| { receipt(&on_chat(&call), &call.get("params")?).await }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.cancel",
        |call| { cancel(&on_chat(&call), &call.get("params")?).await }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.resolve_unknown",
        |call| {
            let names = ["admission_id", "execution_generation"];
            let settled = async {
                let on = on_chat(&call);
                let args = given(&call.get::<Params>("params")?, &names);
                Some(match args {
                    Ok(args) => settle(&on, args).await,
                    Err(error) => Err(error),
                })
            };
            settled.await?
        }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.interrupt",
        |call| { interrupt(&on_chat(&call), &call.get("params")?).await }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection._resolve_response",
        |call| {
            let client = Live::argument(&call, "self");
            let taken = take_answer(&client, &call.get("frame")?).await;
            taken.map(|()| Value::Null)
        }
    ),
    function!(MAY_ANSWER, |call| {
        let client = Live::argument(&call, "self");
        may_answer(&client).await
    }),
    function!(ANSWERED, |call| {
        let client = Live::argument(&call, "self");
        let seen = "gateway.session_presence:seen";
        let last = async {
            let last = client.given("settler").part_of("__getitem__", [-1]).await?;
            client
                .function::<Value>(seen, (last, client.given("session_id")))
                .await
        };
        last.await
    }),
    function!(
        "gateway.session_controls:AuthorityConnection.respond",
        |call| { answer(&on_chat(&call), &call.get("params")?, "choice").await }
    )
    .in_step(),
    function!(
        "gateway.session_controls:AuthorityConnection.respond_clarify",
        |call| { answer(&on_chat(&call), &call.get("params")?, "answer").await }
    )
    .in_step(),
];

const MAY_ANSWER: &str =
    "gateway.session_controls:AuthorityConnection._resolve_response.<locals>.entitled";
const ANSWERED: &str =
    "gateway.session_controls:AuthorityConnection._resolve_response.<locals>.<lambda>";

type Params = Map<String, Value>;

/// A client and one of its chats.
struct OnChat<'a> {
    client: Live<'a>,
    chat: Live<'a>,
}

fn on_chat(call: &Call) -> OnChat<'_> {
    OnChat {
        client: Live::argument(call, "self"),
        chat: Live::argument(call, "ref"),
    }
}

impl<'a> OnChat<'a> {
    async fn id(&self) -> Step<Value> {
        self.chat.field("session_id").await
    }

    /// Whether the client has the chat open.
    async fn is_open(&self, id: &Value) -> Step<bool> {
        self.client.call("subscriptions.__contains__", [id]).await
    }

    /// Asks the authority, with this client and this chat before the other arguments.
    async fn ask(&self, method: &str, more: &[&Value]) -> Step<Live<'a>> {
        let authority = self.client.part("authority").await?;
        let mut args = vec![json!(self.client.part("actor").await?), json!(self.chat)];
        args.extend(more.iter().map(|value| (*value).clone()));
        authority.part_of(method, args).await
    }

    async fn stop(&self, generation: &Value) -> Step<()> {
        let turn = json!({"execution_generation": generation});
        let stopped = self.client.call::<Value>("interrupt", (&self.chat, turn));
        stopped.await.map(|_| ())
    }
}

/// All fields of a Python record.
async fn fields(record: &Live<'_>) -> Step<Map<String, Value>> {
    record.function("dataclasses:asdict", [record]).await
}

/// The parameters with these names, when there are no others than these and the chat.
fn given(params: &Params, names: &[&str]) -> Step<Vec<Value>> {
    let is_good = params.len() == names.len() + 1 && params.contains_key("session_id");
    let given = names.iter().map(|name| params.get(*name).cloned());
    let given: Option<Vec<_>> = given.collect();
    given
        .filter(|_| is_good)
        .ok_or_else(|| refusal("invalid_params"))
}

// ---- A message ----

/// The id that the client gave its message. The same message can come again.
fn id_of_message(params: &Params) -> Option<&str> {
    let id = ["submission_id", "input_id"]
        .iter()
        .find_map(|name| params.get(*name).filter(|id| is_true(id)));
    id?.as_str()
}

const ALLOWED: [&str; 22] = [
    "session_id",
    "text",
    "submission_id",
    "input_id",
    "queued",
    "attachments",
    "finite",
    "unattended",
    "hermes_launched",
    "surface",
    "voice_context",
    "interrupted",
    "voice_turn",
    "voice_aside",
    "display_kind",
    "title_preview",
    "reply_to",
    "turn_author",
    "api_text",
    "goal_resume",
    "model_override",
    "clarify_batch",
];

/// The refusal for a client that did not open the chat.
pub(in crate::gateway::commands) async fn not_open(client: &Live<'_>) -> Step<HermesError> {
    let why = client.other("gateway.session_contract:SUBSCRIPTION_REQUIRED");
    let why: Params = why.field("").await?;
    let add = |error: HermesError, (name, value): (String, Value)| error.with(&name, value);
    Ok(why.into_iter().fold(refusal("permission_denied"), add))
}

/// A message as the gateway stores it.
struct Message<'a> {
    whole: Live<'a>,
    id: String,
    files: Vec<Value>,
}

async fn message<'a>(on: &OnChat<'a>, params: &Params, with_files: bool) -> Step<Message<'a>> {
    let client = &on.client;
    let chat = on.id().await?;
    if !on.is_open(&chat).await? {
        return Err(not_open(client).await?);
    }
    let is_allowed = |name: &String| ALLOWED.contains(&name.as_str());
    let (Some(id), true) = (id_of_message(params), params.keys().all(is_allowed)) else {
        return Err(refusal("invalid_params"));
    };
    let text = params.get("text").cloned().unwrap_or_default();
    let mut payload = Map::from_iter([("text".to_owned(), text)]);
    let submitter = Tuple {
        items: (client, &on.chat),
    };
    let finite = client.other("gateway.session_finite:admit_finite");
    let finite = finite.call_named("", [params], json!({"submitter": submitter}));
    let finite: Map<String, Value> = finite.await?;
    payload.extend(finite);
    for more in [
        "gateway.session_surface:submit_surface_fields",
        "gateway.session_display:submit_display_fields",
        "gateway.session_cli_turn:submit_cli_turn_fields",
    ] {
        let more: Map<String, Value> = client.function(more, [params]).await?;
        payload.extend(more);
    }
    if let Some(files) = params.get("attachments") {
        payload.insert("attachments".to_owned(), files.clone());
    } else if with_files && !client.call("explicit_attachments_client", ()).await? {
        // A message that comes again has the files of the first time.
        let first = key_of(&chat, id);
        let sent = client.part("_admitted_staged").await?;
        let files: Value = if sent.call("__contains__", [&first]).await? {
            sent.call("__getitem__", [first]).await?
        } else {
            client.call("staged_images.get", [&chat]).await?
        };
        if is_true(&files) {
            payload.insert("attachments".to_owned(), files);
        }
    }
    let label: Value = client.field("client").await?;
    if !label.is_null() {
        payload.insert("client".to_owned(), label);
    }
    let files = payload.get("attachments").and_then(members);
    let files = files.cloned().unwrap_or_default();
    let make = client.other("gateway.session_contract:Submission");
    let whole = make.part_of("", (id, &on.chat, payload, "queue")).await?;
    Ok(Message {
        whole,
        id: id.to_owned(),
        files,
    })
}

fn key_of(chat: &Value, message: &str) -> Value {
    json!(Tuple {
        items: (chat, message)
    })
}

async fn submit(on: &OnChat<'_>, mut params: Params) -> Step<Value> {
    let client = &on.client;
    let stops = client.call::<Value>("_typed_voice_stop", (&on.chat, &params));
    if stopped_before(on, &params).await? || is_true(&stops.await?) {
        note_stop(on, &params).await?;
        return Ok(json!({"voice_stopped": true}));
    }
    // This message stops the turn of that message, if the turn still runs.
    let target = params.shift_remove("interrupt_admission_id");
    let target = target.filter(|target| !target.is_null());
    let mut message = message(on, &params, true).await?;
    if let Some(target) = target {
        let is_good = target.as_str().is_some_and(|target| !target.is_empty());
        if !is_good || params.get("queued").is_some_and(is_true) {
            return Err(refusal("invalid_params"));
        }
        let change = client.other("dataclasses:replace");
        let named = json!({"interrupt_admission_id": target});
        message.whole = change.part_of_named("", [&message.whole], named).await?;
    }
    let chat = on.id().await?;
    let key = key_of(&chat, &message.id);
    let names_files = params.contains_key("attachments");
    let sent = client.part("_admitted_staged").await?;
    // The first time decides which files go with the message, also when there are none.
    let is_first = !names_files
        && !client.call("explicit_attachments_client", ()).await?
        && !sent.call("__contains__", [&key]).await?;
    may(client, &on.chat, "session:submit").await?;
    let go_on = "gateway.session_inbox:continue_if_inbox";
    client.function::<Value>(go_on, (client, &on.chat)).await?;
    let is_operator = client.field::<Value>("_operator").await? == true;
    let named = json!({"queue_while_restarting": is_operator, "resumes_hold": true});
    let args = (client.part("actor").await?, &message.whole);
    let authority = client.part("authority").await?;
    let receipt = authority.part_of_named("submit", args, named).await?;
    let waiting = client.part("staged_images").await?;
    if names_files {
        waiting.call::<Value>("pop", (&chat, Value::Null)).await?;
    } else if is_first {
        drop_files(&waiting, &chat, message.files.len()).await?;
        note_files(&sent, key, &message.files).await?;
    }
    Ok(fields(&receipt).await?.into())
}

/// The files that went with a message do not wait any longer. In the meantime the client can add others.
async fn drop_files(waiting: &Live<'_>, chat: &Value, count: usize) -> Step<()> {
    let Some(files) = waiting.make("get", [chat]).await? else {
        return Ok(());
    };
    let length = files.length().await?;
    if count == 0 || length == 0 {
        return Ok(());
    }
    let first = files.other("builtins:slice").part_of("", [count]).await?;
    files.call::<Value>("__delitem__", [first]).await?;
    if length <= count {
        waiting.call::<Value>("pop", (chat, Value::Null)).await?;
    }
    Ok(())
}

async fn note_files(sent: &Live<'_>, key: Value, files: &[Value]) -> Step<()> {
    const MOST: usize = 64;
    sent.call::<Value>("__setitem__", (key, files)).await?;
    for _ in MOST..sent.length().await? {
        let first = sent.made_by("builtins:iter", [sent]).await?;
        let first: Value = sent.function("builtins:next", [first]).await?;
        sent.call::<Value>("pop", [first]).await?;
    }
    Ok(())
}

// ---- A word that ends the talk with the voice ----

const VOICE_STOPS: &str = "_consumed_voice_stops";

/// The person, the chat and the message.
async fn key_of_stop(on: &OnChat<'_>, params: &Params) -> Step<Option<Value>> {
    let Some(id) = id_of_message(params) else {
        return Ok(None);
    };
    let subject: Value = on.client.field("actor.subject").await?;
    let Tuple {
        items: (profile, chat),
    }: Tuple<(Value, Value)> = read(&on.chat, &["profile_id", "session_id"]).await?;
    let items = (subject, profile, chat, id);
    Ok(Some(json!(Tuple { items })))
}

/// Whether this message ended the talk before. The client did not get the reply and sends the message again. The voice
/// is off by now, and the word must not become a message for the agent.
async fn stopped_before(on: &OnChat<'_>, params: &Params) -> Step<bool> {
    let Some(key) = key_of_stop(on, params).await? else {
        return Ok(false);
    };
    let authority = on.client.part("authority").await?;
    let Some(stops) = authority.child(VOICE_STOPS).await? else {
        return Ok(false);
    };
    if !stops.call("__contains__", [key]).await? || !on.is_open(&on.id().await?).await? {
        return Ok(false);
    }
    may(&on.client, &on.chat, "session:submit").await?;
    Ok(true)
}

async fn note_stop(on: &OnChat<'_>, params: &Params) -> Step<()> {
    const MOST: usize = 256;
    let Some(key) = key_of_stop(on, params).await? else {
        return Ok(());
    };
    let empty = on.client.other("collections:OrderedDict");
    let empty = empty.part_of("", ()).await?;
    let authority = on.client.part("authority.__dict__").await?;
    let stops = authority
        .part_of("setdefault", (VOICE_STOPS, empty))
        .await?;
    stops.call::<Value>("__setitem__", (&key, true)).await?;
    stops.call::<Value>("move_to_end", [key]).await?;
    for _ in MOST..stops.length().await? {
        let first = json!({"last": false});
        stops.call_named::<Value>("popitem", (), first).await?;
    }
    Ok(())
}

/// Whether the person typed a word that ends the talk, while the voice is on. The voice of a chat app belongs to that
/// app, and there the text goes to the agent.
async fn stops_voice(on: &OnChat<'_>, params: &Params) -> Step<Value> {
    let no = Ok(false.into());
    let client = &on.client;
    let Some(text) = params.get("text").and_then(Value::as_str) else {
        return no;
    };
    let id = on.id().await?;
    if !on.is_open(&id).await? {
        return no;
    }
    may(client, &on.chat, "session:submit").await?;
    let source = match client.make("authority.sessions.get", [&id]).await? {
        Some(live) => live.child("source").await?,
        None => None,
    };
    if !is_of_client(source.as_ref()).await? {
        return no;
    }
    let is_on = "gateway.session_config:local_voice_enabled";
    if !is_true(&client.function(is_on, [&id]).await?) {
        return no;
    }
    let take = client.other("tui_gateway.server:_consume_typed_stop_phrase");
    let in_thread = client.other("asyncio:to_thread");
    let named = json!({"emit": false});
    in_thread.call_named("", (take, text, id), named).await
}

// ---- What became of a message ----

async fn receipt(on: &OnChat<'_>, params: &Params) -> Step<Value> {
    let client = &on.client;
    let id = params.get("admission_id").unwrap_or(&Value::Null);
    let receipt = fields(&on.ask("receipt", &[id]).await?).await?;
    let mut reply = receipt.clone();
    let is_asked = params.get("include_result").is_some_and(|ask| *ask == true);
    if is_asked
        && receipt
            .get("status")
            .is_some_and(|status| plain(status) == "terminal")
    {
        let id = receipt.get("admission_id").unwrap_or(&Value::Null);
        // The disk can be full, and then the result is only here. It leaves this place when the database has it, so
        // this must come before the look into the database.
        let live = client
            .make("authority.sessions.get", [on.id().await?])
            .await?;
        let waiting = match &live {
            Some(live) => {
                let stream = live.part("event_stream").await?;
                let get = async {
                    match live.make("shown.get", [id]).await? {
                        Some(shown) => shown.item(1).await,
                        None => Ok(None),
                    }
                };
                stream.hold("lock", get).await?
            }
            None => None,
        };
        let store = storage(&client.part("authority").await?).await?;
        let find = "gateway.session_results:admission_result";
        let saved = client.made_by(find, (store, id)).await?;
        let saved = match saved {
            Some(saved) if saved.is_true().await? => Some(saved),
            _ => waiting,
        };
        if let Some(saved) = saved {
            let result = saved.make("__getitem__", ["result"]).await?;
            let usage: Value = saved.call("get", ["usage"]).await?;
            let usage = Some(usage).filter(is_true).unwrap_or_else(|| json!({}));
            reply.insert("result".to_owned(), json!(result));
            reply.insert("usage".to_owned(), usage);
        }
    }
    Ok(reply.into())
}

async fn cancel(on: &OnChat<'_>, params: &Params) -> Step<Value> {
    let client = &on.client;
    let id = params.get("admission_id").unwrap_or(&Value::Null);
    let receipt = on.ask("receipt", &[id]).await?;
    let names = ["status", "execution_generation"];
    let Tuple {
        items: (status, turn),
    }: Tuple<(Value, Value)> = read(&receipt, &names).await?;
    let status = plain(&status);
    if status == "started" {
        // A message that went into the turn of another one looks the same here.
        let store = storage(&client.part("authority").await?).await?;
        let get = store.part("admissions.get").await?;
        let in_thread = client.other("asyncio:to_thread");
        let which = json!({"admission_id": id});
        let row = in_thread.part_of_named("", [get], which).await?;
        if plain(&row.field("status").await?) == "started" {
            match on.stop(&turn).await {
                // The turn ended in the meantime.
                Err(error) if reason(&error) == Some("stale_generation") => {}
                stopped => stopped?,
            }
            return Ok(fields(&on.ask("receipt", &[id]).await?).await?.into());
        }
    }
    if status != "queued" {
        return Ok(fields(&on.ask("cancel_queued", &[id]).await?).await?.into());
    }
    // The turn can start between the look and the cancel. Then the client stops it.
    let authority = client.part("authority").await?;
    let args = (client.part("actor").await?, &on.chat, id);
    if let Some(row) = authority.make("cancel_or_claimed", args).await? {
        let generation: Value = row.call("__getitem__", ["generation"]).await?;
        on.stop(&generation).await?;
    }
    Ok(fields(&on.ask("receipt", &[id]).await?).await?.into())
}

async fn settle(on: &OnChat<'_>, args: Vec<Value>) -> Step<Value> {
    let args: Vec<_> = args.iter().collect();
    let settled = on.ask("resolve_unknown", &args).await?;
    Ok(fields(&settled).await?.into())
}

// ---- Stop ----

async fn interrupt(on: &OnChat<'_>, params: &Params) -> Step<Value> {
    let client = &on.client;
    let now: Value = client.function("time:time", ()).await?;
    let authority = client.part("authority").await?;
    let generation = params.get("execution_generation").unwrap_or(&Value::Null);
    let of_worker = "gateway.session_managed_worker:interrupt_managed";
    let args = (
        &authority,
        client.part("actor").await?,
        &on.chat,
        generation,
    );
    let handle = if is_true(&client.function(of_worker, args).await?) {
        authority.part_of("_handle", [&on.chat]).await?
    } else {
        on.ask("interrupt", &[generation]).await?
    };
    let mut reply = fields(&handle).await?;
    // A person's Stop also holds the messages that wait. Another stop, such as "send now", does not.
    let hold = params.get("hold_queue").and_then(Value::as_bool);
    if hold == Some(true) {
        // In the same step as the stop, or else the next message starts first.
        let waiting = "gateway.session_queue_hold:hold";
        let waiting = client.function(waiting, (&authority, &on.chat, generation));
        let waiting: Value = waiting.await?;
        let store = "gateway.session_queue_hold:store_hold";
        if is_true(&waiting)
            && !is_true(
                &client
                    .function(store, (&authority, &on.chat, waiting))
                    .await?,
            )
        {
            // After a restart the messages go on, and the client says so.
            reply.insert("hold_stored".to_owned(), false.into());
        }
    }
    let Tuple {
        items: (state, stopped),
    }: Tuple<(Value, Value)> = read(&handle, &["execution_state", "execution_generation"]).await?;
    if hold.is_some() && state == "running" && stopped == *generation {
        let pause = "gateway.session_control_actions:pause_interrupted_goal";
        client
            .function::<Value>(pause, (authority, &on.chat, now))
            .await?;
    }
    Ok(reply.into())
}

// ---- Changes ----

async fn change<'a>(on: &OnChat<'a>, params: Params) -> Step<Option<Live<'a>>> {
    let client = &on.client;
    let authority = client.part("authority").await?;
    let args = (&authority, client.part("actor").await?, &on.chat, params);
    let mutate = client.other("gateway.session_mutations:mutate_session");
    let changed = match mutate.make("", args).await {
        Ok(changed) => changed,
        Err(error) => {
            let guards = client.other("persistence.core.errors:MUTATION_GUARD_REFUSALS");
            let is_busy = client.function("builtins:isinstance", (&error, guards));
            if is_busy.await? {
                let busy = "persistence.core.errors:busy_refusal";
                let busy: HermesError = client.function(busy, [&error]).await?;
                return Err(busy.because(&error));
            }
            if !matches!(
                reason(&error),
                Some("revision_conflict" | "stale_generation")
            ) {
                return Err(error);
            }
            // The client gets the numbers of now, and tries one more time.
            let get = storage(&authority).await?.part("sessions.get").await?;
            let row = client.made_by("asyncio:to_thread", (get, on.id().await?));
            let Some(row) = row.await? else {
                return Err(error);
            };
            let names = ["runtime_revision", "runtime_generation"];
            let Tuple { items }: Tuple<(Value, Value)> = read(&row, &names).await?;
            return Err(error
                .with("revision", items.0)
                .with("execution_generation", items.1));
        }
    };
    let Some(result) = &changed else {
        return Ok(None);
    };
    if result.is_one_of(&["builtins:dict"]).await? {
        // The client goes to its new branch at once.
        let child: Value = result.call("get", ["branched_session_id"]).await?;
        if is_true(&child) && !on.is_open(&child).await? {
            let profile: Value = on.chat.field("profile_id").await?;
            let make = client.other("gateway.session_contract:SessionRef");
            let chat = make.part_of("", (profile, child)).await?;
            client.make("resume", (chat, json!({}))).await?;
        }
    }
    Ok(changed)
}

// ---- Answers to questions ----

/// The answer of a person to a question of the agent, such as a permission or a choice.
async fn answer(on: &OnChat<'_>, params: &Params, name: &str) -> Step<Value> {
    let names = ["execution_generation", "prompt_id", name];
    let given = given(params, &names)?;
    let [generation, question, answer] = &given[..] else {
        return Err(refusal("invalid_params"));
    };
    let client = &on.client;
    let actor = client.part("actor").await?;
    let answer = Map::from_iter([(name.to_owned(), answer.clone())]);
    let args = (actor, &on.chat, generation, question, answer);
    let kind = if name == "answer" {
        json!({"kind": "clarify"})
    } else {
        json!({})
    };
    client.call_named("authority.respond", args, kind).await
}

/// The answer of a client to a question that the gateway asked it, such as the password for `sudo`.
async fn take_answer(client: &Live<'_>, frame: &Value) -> Step<()> {
    // Python fills it: the connection that may answer, or `None`.
    let askers = client.other("builtins:list").part_of("", ()).await?;
    let known = json!({"self": client, "settler": askers});
    let names = ["session_id", "events"];
    let may = client.callback(MAY_ANSWER, known.clone(), &names).await?;
    let done = client.callback(ANSWERED, known, &["session_id"]).await?;
    let resolve = client.other("gateway.session_server_requests:resolve");
    let ask = json!({
        "session_ok": may, "answered": done, "transport": client.child("transport").await?,
    });
    let is_taken = resolve.call_named("", [frame], ask).await?;
    if !is_true(&is_taken) {
        let what = if askers.length().await? > 0 {
            "a server request this connection may not settle"
        } else {
            "unknown server request"
        };
        let id = crate::gateway::python::repr(&frame["id"]);
        tracing::debug!("dropping response for {what} id={id}");
    }
    Ok(())
}

/// Whether this client may answer a question in this chat, here or in another profile.
async fn may_answer(client: &Live<'_>) -> Step<Value> {
    let askers = client.given("settler");
    let (chat, events) = (client.given("session_id"), client.given("events"));
    let others = client.part_of("_siblings.values", ()).await?;
    let others = client.other("builtins:list").part_of("", [others]).await?;
    let count = others.length().await?;
    for index in 0..=count {
        let one = match index.checked_sub(1) {
            Some(index) => others.part_of("__getitem__", [index]).await?,
            None => client.clone(),
        };
        let check = "gateway.session_server_requests:may_settle";
        let args = (
            one.part("authority").await?,
            one.part("actor").await?,
            &chat,
            &events,
        );
        if is_true(&client.function(check, args).await?) {
            askers.call::<Value>("append", [one]).await?;
            return Ok(true.into());
        }
    }
    askers.call::<Value>("append", [Value::Null]).await?;
    Ok(false.into())
}
