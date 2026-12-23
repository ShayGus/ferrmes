//! Another bot writes to the bot of this profile, in the chat with the title `Bot Chat`. This chat has one owner. The
//! message goes into the queue of the owner, and the client gets the answer from there.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{chat::REFUSED, reply::refused, sessions::gate};
use crate::gateway::{
    profiles::http::{Halt, Made, all_of, ask, finish, is_a, later, or_python, part_of},
    python::{str_of, strip},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Set, Truth, Tuple, is_true as is_set},
    },
};

const ADMIT: &str =
    "gateway.platforms.api_server:APIServerAdapter._admit_to_live_bot_chat.<locals>._admit";
const LONGEST_WAIT: &str = "bots.dm_delivery:_LIVE_WAIT_SECONDS";
const KEEPALIVE: &str = ":CHAT_COMPLETIONS_SSE_KEEPALIVE_SECONDS";
const TITLE: &str = "Bot Chat";
/// The name of the other side, and how it came here.
const PEER: &str = "api-peer";
const DOOR: &str = "api-peer-dm";
/// The states of a message that nobody has answered yet.
const PENDING: [&str; 2] = ["queued", "claimed"];

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(
        "gateway.platforms.api_server_bot_chat:create_peer_bot_chat",
        &[],
        |call| Box::pin(async move { finish(create(&call).await) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server_bot_chat:reset_local_title_owner",
        &[],
        |call| {
            Box::pin(async move {
                if !is_set(&call.get("title")?) {
                    return Some(json!([]).into());
                }
                let store = Live::argument(&call, "store");
                let find = "gateway.platforms.api_server_bot_chat:_reset_local_title_owner";
                let names = ["store", "title", "include_hidden", "source"];
                let mut args = vec![json!(Object::name(find))];
                args.extend(names.map(|name| json!(Object::argument(name))));
                let found = async {
                    match store.child("_gate").await? {
                        Some(gate) => gate.call("to_thread", args).await,
                        None => ask::<Value>(&call, "asyncio:to_thread", args.into()).await,
                    }
                };
                Some(Answer::result(found.await))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_bot_chat:_reset_local_title_owner",
        &[],
        |call| Box::pin(async move { finish(after_reset(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_bot_chat:bot_chat_tip",
        &[],
        |call| {
            Box::pin(async move {
                let chat: String = call.get("session_id")?;
                let tip = newest(&call, &Live::argument(&call, "authority"), &chat).await;
                Some(Answer::result(tip.map(|tip| json!(tip))))
            })
        },
    ),
    Rule::flow(
        "gateway.platforms.api_server_bot_chat:admit_peer_turn",
        &[],
        |call| Box::pin(async move { finish(admit_peer(&call).await) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server_bot_chat:await_live_delivery",
        &[],
        |call| Box::pin(async move { finish(wait_for_answer(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server_bot_chat:await_peer_receipt",
        &[],
        |call| Box::pin(async move { finish(wait_for_owner(&call).await) }),
    )
    .in_step(),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._admit_to_live_bot_chat",
        &[],
        |call| Box::pin(async move { finish(admit(&call).await) }),
    ),
    Rule::flow(ADMIT, &[], |call| {
        Box::pin(async move { Some(Answer::result(give_to_desktop(&call).await)) })
    }),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._answer_through_live_bot_chat",
        &[],
        |call| Box::pin(async move { finish(answer(&call).await) }),
    ),
    Rule::flow(
        "gateway.platforms.api_server:APIServerAdapter._await_live_bot_chat_receipt",
        &[LONGEST_WAIT, KEEPALIVE],
        |call| Box::pin(async move { finish(wait_with_signs(&call).await) }),
    ),
];

pub(super) fn is_pending(status: &Value) -> bool {
    status
        .as_str()
        .is_some_and(|status| PENDING.contains(&status))
}

/// The owner of the chats of the active profile. Without one, each program writes to its chats itself.
async fn owner<'a>(call: &'a Call, runner: &Live<'a>) -> Result<Option<Live<'a>>, HermesError> {
    if runner.child("session_authority").await?.is_none() {
        return Ok(None);
    }
    Live::name(call, "gateway.session_authorities:active_authority")
        .make("", [runner])
        .await
}

fn store_of(owner: &Live<'_>) -> Value {
    json!(Made::by(
        "gateway.platforms.api_server_store:authority_store",
        [owner],
        json!({}),
    ))
}

/// Who writes a message for another bot.
fn actor(owner: &Live<'_>, name: &Value, rights: &[&str]) -> Value {
    let rights = Set {
        items: rights.to_vec(),
        is_frozen: true,
    };
    let args = json!([name, part_of(owner, "profile_id"), rights, DOOR]);
    json!(Made::by(
        "gateway.session_contract:SessionActor",
        args,
        json!({}),
    ))
}

const MAKE_A_CHAT: [&str; 3] = ["session:create", "session:read", "session:submit"];

/// Makes the `Bot Chat` of a profile that does not have one. The owner makes it, so other bots can write there later.
async fn create(call: &Call) -> Result<Value, Halt> {
    let body: Map<String, Value> = or_python(call.get("body"))?;
    let adapter = Live::argument(call, "adapter");
    let get = |name| body.get(name).filter(|value| is_set(value));
    let title = get("title").map_or_else(String::new, str_of);
    let is_ours = strip(&title) == TITLE && get("id").is_none() && get("session_id").is_none();
    let owner = match adapter.child("gateway_runner").await? {
        Some(runner) if is_ours => owner(call, &runner).await?,
        _ => None,
    };
    let Some(owner) = owner else {
        return Ok(Value::Null);
    };
    let mut others: Vec<_> = body.keys().map(String::as_str).collect();
    others.retain(|name| !["title", "source"].contains(name));
    if !others.is_empty() {
        others.sort_unstable();
        let text = format!(
            "Bot Chat creation refused: bot_chat_parameters_unsupported ({}); the Bot Chat is created with the \
             profile's own model and prompt",
            others.join(", ")
        );
        let code = json!({"code": "bot_chat_parameters_unsupported"});
        return Ok(refused(400, &text, code));
    }
    let made = async {
        owner.call::<Value>("_require_admission_open", ()).await?;
        let actor = actor(&owner, &PEER.into(), &MAKE_A_CHAT);
        let new = Made::by(
            "gateway.session_bot:_create_bot_chat",
            json!([owner, actor]),
            json!({}),
        );
        let work = "gateway.session_runtime_workers:track_mutation";
        let work = Made::by(work, json!([owner, new]), json!({}));
        // The chat stays whole when the client goes away.
        let shield = Live::name(call, "asyncio:shield");
        shield.make("", [work]).await
    };
    let chat = match made.await {
        Ok(Some(chat)) => chat,
        Ok(None) => return Ok(Value::Null),
        Err(error) if is_a(call, &error, Object::name(REFUSED)).await => {
            let reason = str_of(error.field("reason"));
            let text = format!("Bot Chat creation refused: {reason}");
            return Ok(refused(503, &text, json!({"code": reason})));
        }
        Err(error) => return Err(error.into()),
    };
    let args = json!([
        part_of(store_of(&owner), "sessions.get"),
        part_of(chat, "session_id")
    ]);
    let row = Live::name(call, "asyncio:to_thread").make("", args).await?;
    let row = Made::by(
        "gateway.platforms.api_server:_session_row",
        [row],
        json!({}),
    );
    let chat: Value = adapter.call("_session_response", [row]).await?;
    let body = json!({"object": "hermes.session", "session": chat});
    let status = json!({"status": 201});
    Ok(json!(Made::by("aiohttp.web:json_response", [body], status)))
}

/// The chat with this title after a reset. The list of the chats shows its newest part, and that has no title.
async fn after_reset(call: &Call) -> Result<Value, Halt> {
    let store = Live::argument(call, "store");
    let nothing = || Ok(json!([]));
    let title = Object::argument("title");
    let Some(row) = store.make("sessions.get_by_title", [title]).await? else {
        return nothing();
    };
    let names = ["session_id", "end_reason", "archived", "hidden", "source"];
    let all = all_of(call, names.map(|name| part_of(&row, name))).await?;
    let [id, end, is_archived, is_hidden, from] = all;
    let given = |name| call.get::<Value>(name).unwrap_or_default();
    let source = given("source");
    let is_other = is_set(&source) && from != source;
    let is_secret = is_set(&is_hidden) && !is_set(&given("include_hidden"));
    if end != "session_reset" || is_set(&is_archived) || is_secret || is_other {
        return nothing();
    }
    let length = async |of: Value| ask::<usize>(call, "builtins:len", json!([of])).await;
    let binding = later(&store, "bindings.receipt", json!([id]), json!({}));
    let count = match length(part_of(binding, "lineage")).await {
        Err(error) if is_a(call, &error, Object::name(REFUSED)).await => {
            // An old one does not always have all fields, but it has the ids.
            let ids = later(&store, "bindings.conversation_ids", json!([id]), json!({}));
            length(ids).await?
        }
        count => count?,
    };
    if count < 2 {
        return nothing();
    }
    let row = Made::by(
        "gateway.platforms.api_server:_session_row",
        [row],
        json!({}),
    );
    Ok(json!([row]))
}

/// The newest part of the `Bot Chat`, if this id is a part of it.
async fn newest<'a>(
    call: &'a Call,
    owner: &Live<'a>,
    chat: &str,
) -> Result<Option<Live<'a>>, HermesError> {
    let store = Live::name(call, "gateway.platforms.api_server_store:authority_store");
    let store = store.part_of("", [owner]).await?;
    let id: Option<String> = match store.make("sessions.get_by_title", [TITLE]).await? {
        Some(row) => row.field("session_id").await?,
        None => return Ok(None),
    };
    let target = Live::name(call, "bots.live_delivery:bot_chat_target");
    let target = target
        .make_named("", json!([store, id]), json!({"member": chat}))
        .await?;
    let Some(target) = target else {
        return Ok(None);
    };
    match store.make("sessions.get", [part_of(target, "tip")]).await? {
        Some(row) => row.make("as_session_row", ()).await,
        None => Ok(None),
    }
}

/// Puts the message of another bot into the queue of the `Bot Chat`. `None` means that this is another chat.
async fn admit_peer(call: &Call) -> Result<Value, Halt> {
    let chat: String = or_python(call.get("session_id"))?;
    let Some(owner) = owner(call, &Live::argument(call, "runner")).await? else {
        return Ok(Value::Null);
    };
    let Some(tip) = newest(call, &owner, &chat).await? else {
        return Ok(Value::Null);
    };
    let store = Live::name(call, "gateway.platforms.api_server_store:authority_store");
    let store = store.part_of("", [&owner]).await?;
    let home = store.part("scope.profile_dir").await?;
    let row = store.make("sessions.get_by_title", [TITLE]).await?;
    let displaced = "gateway.session_bot:displaceable_bot_chat";
    let displaced = Live::name(call, displaced);
    let displaced = displaced.make("", (&owner, row.as_ref().unwrap_or(&tip)));
    // Hermes moves a chat aside that has this title but belongs to a program. Then the bot gets a new one.
    let actor = if displaced.await?.is_some() {
        actor(&owner, &PEER.into(), &MAKE_A_CHAT)
    } else {
        // The key of the listener stands for the person, so the message is as from the owner of the chat.
        let person: Value = tip.call("__getitem__", ["user_id"]).await?;
        actor(&owner, &person, &["session:submit", "session:read"])
    };
    let key = Uuid::new_v4().simple().to_string();
    let profile = "gateway.session_authorities:served_profile_name";
    let id: Value = tip.call("__getitem__", ["id"]).await?;
    let mut message = json!({
        "id": key, "profile": Made::by(profile, [&home], json!({})), "message": Object::argument("message"),
        "session_id": id,
    });
    if call
        .get::<Value>("author")
        .is_none_or(|author| !author.is_null())
    {
        let author = [Object::argument("author")];
        message["author"] = json!(Made::by("builtins:dict", author, json!({})));
    }
    let sender = Made::by(
        "types:SimpleNamespace",
        json!([]),
        json!({"authority": owner, "actor": actor}),
    );
    let deliver = Live::name(call, "gateway.session_bot:deliver");
    let record = match deliver.call::<Value>("", json!([sender, message])).await {
        Err(error) if is_a(call, &error, Object::name(REFUSED)).await => {
            let (reason, text) = why_not(call, &owner, &tip, &error).await?;
            json!({"status": "failed", "delivery_id": key, "reason": reason, "error": text})
        }
        record => record?,
    };
    Ok(json!(Tuple {
        items: (home, record)
    }))
}

/// Why the owner did not take a message. The other bot must know what a person can do about it.
async fn why_not(
    call: &Call,
    owner: &Live<'_>,
    tip: &Live<'_>,
    error: &HermesError,
) -> Result<(String, String), HermesError> {
    let reason = str_of(error.field("reason"));
    let place: Value = tip.call("get", ["chat_id"]).await?;
    let is_local = is_set(&place) && str_of(&place).starts_with("local-");
    if reason != "not_found" || is_local {
        let text = format!("Bot Chat admission refused: {reason}");
        return Ok((reason, text));
    }
    let check = Live::name(call, "session_rules.legacy_local:validate_legacy_row");
    let person = later(
        store_of(owner),
        "sessions.store_owner",
        json!([]),
        json!({}),
    );
    let rule = Made::by(
        "gateway.session_persistence:owner_rule",
        json!([]),
        json!({}),
    );
    let checked = check
        .call_named::<Value>("", json!([person, tip]), json!({"rule": rule}))
        .await;
    let (reason, hint) = match checked {
        Ok(_) => (
            "bot_chat_unbound",
            "open it once with `hermes chat -c \"Bot Chat\"` on that host",
        ),
        Err(error) if is_a(call, &error, Object::name(REFUSED)).await => {
            let displaced = Live::name(call, "gateway.session_bot:displaceable_bot_chat");
            let hint = if displaced.make("", (owner, tip)).await?.is_some() {
                "it is a conversation the gateway cannot own; it is moved aside as 'Bot Chat (<source> <id>)' on the \
                 next delivery"
            } else {
                "it is local history owned by another login or profile; open or rename it from the client that owns it"
            };
            ("bot_chat_not_local", hint)
        }
        Err(error) => return Err(error),
    };
    let id: Value = tip.call("__getitem__", ["id"]).await?;
    tracing::warn!(
        "Peer DM into Bot Chat {} refused: {reason} (not_found: field={} detail={})",
        str_of(&id),
        str_of(error.field("field")),
        str_of(error.field("detail")),
    );
    let text = format!(
        "Bot Chat admission refused: {reason} (this profile's 'Bot Chat' is not a local chat; {hint})"
    );
    Ok((reason.to_owned(), text))
}

/// Waits for the answer to a message, from the owner of the chat or from the desktop that has it open.
async fn wait_for_answer(call: &Call) -> Result<Value, Halt> {
    let record: Map<String, Value> = or_python(call.get("record"))?;
    let given = Object::argument("record");
    let (time, stop) = (Object::argument("timeout"), Object::argument("should_stop"));
    let named = json!({"should_stop": stop});
    let has_number = record.get("admission_id").is_some_and(is_set);
    let runner = Live::argument(call, "adapter")
        .child("gateway_runner")
        .await?;
    if let Some(runner) = runner
        && let Some(owner) = owner(call, &runner).await?
        && has_number
    {
        let wait = "gateway.platforms.api_server_bot_chat:await_peer_receipt";
        let wait = Live::name(call, wait);
        return Ok(wait
            .call_named("", json!([owner, given, time]), named)
            .await?);
    }
    let wait = Live::name(call, "bots.live_delivery:await_delivery_async");
    let id = or_python(record.get("delivery_id"))?;
    let args = json!([Object::argument("home"), id, time]);
    let end: Value = wait.call_named("", args, named).await?;
    Ok(if is_set(&end) { end } else { given.into() })
}

/// Waits until the owner of the chat has the answer. After an error the owner tries one more time, with another
/// number.
async fn wait_for_owner(call: &Call) -> Result<Value, Halt> {
    let record: Map<String, Value> = or_python(call.get("record"))?;
    let get = |of: &Map<String, Value>, name: &str| of.get(name).cloned().unwrap_or_default();
    let given = Object::argument("record");
    if !is_pending(&get(&record, "status")) {
        return Ok(given.into());
    }
    let owner = Live::argument(call, "authority");
    let time: Option<f64> = or_python(call.get("timeout"))?;
    let stop = Live::optional(call, "should_stop");
    let event_loop = Live::name(call, "asyncio:get_running_loop");
    let event_loop = event_loop.part_of("", ()).await?;
    let now = async || event_loop.call::<f64>("time", ()).await;
    let end = match time {
        Some(time) => Some(now().await? + time),
        None => None,
    };
    loop {
        let find = Object::name("gateway.session_bot:peer_wait_admission");
        let found: Tuple<(Value, Truth)> =
            ask(call, "asyncio:to_thread", json!([find, owner, given])).await?;
        let (live, Truth(is_between)) = found.items;
        // First the wait begins, and then the look at the state. So no end can fall between them.
        let mut waiter = None;
        if !live.is_null() && !is_between {
            let new = later(&event_loop, "create_future", json!([]), json!({}));
            waiter = owner
                .later("waiters.setdefault", json!([live, new]))
                .await?;
        }
        let state: Map<String, Value> =
            ask(call, "gateway.session_bot:_result", json!([owner, given])).await?;
        let mut current = record.clone();
        current.extend(state);
        if live.is_null() && is_pending(&get(&current, "status")) {
            continue;
        }
        let is_first = !is_between && live == get(&record, "admission_id");
        let has_next = is_set(&get(&current, "retry_admission_id"));
        if !live.is_null() && is_first && get(&current, "status") == "failed" && !has_next {
            continue;
        }
        if is_between {
            current.insert("status".to_owned(), "claimed".into());
        }
        if live.is_null() || !is_pending(&get(&current, "status")) {
            published(call, &owner, &get(&record, "delivery_id"), &event_loop, end).await?;
            return Ok(current.into());
        }
        if let Some(stop) = &stop {
            let Truth(is_stopped) = stop.call("", ()).await?;
            if is_stopped {
                return Ok(current.into());
            }
        }
        let rest = match end {
            Some(end) => Some(end - now().await?),
            None => None,
        };
        if rest.is_some_and(|rest| rest <= 0.0) {
            return Ok(current.into());
        }
        let pause = if is_between {
            Some(0.05)
        } else if stop.is_some() {
            Some(0.5)
        } else {
            rest
        };
        let pause = match (pause, rest) {
            (Some(pause), Some(rest)) => Some(pause.min(rest)),
            (pause, _) => pause,
        };
        match waiter {
            None => {
                ask::<Value>(call, "asyncio:sleep", json!([pause])).await?;
            }
            Some(waiter) => {
                let wait = Live::name(call, "asyncio:wait");
                wait.make_named("", json!([[waiter]]), json!({"timeout": pause}))
                    .await?;
            }
        }
    }
}

/// Another part of the owner writes the answer down. A client that reads the message again must find it there.
async fn published(
    call: &Call,
    owner: &Live<'_>,
    id: &Value,
    event_loop: &Live<'_>,
    end: Option<f64>,
) -> Result<(), HermesError> {
    let Some(watchers) = owner.child("_bot_reply_watchers").await? else {
        return Ok(());
    };
    let Some(watcher) = watchers.make("get", [id]).await? else {
        return Ok(());
    };
    let Some(work) = watcher.later("__getitem__", [1]).await? else {
        return Ok(());
    };
    if work.call("done", ()).await? {
        return Ok(());
    }
    let rest = match end {
        Some(end) => Some((end - event_loop.call::<f64>("time", ()).await?).max(0.0)),
        None => None,
    };
    let wait = Live::name(call, "asyncio:wait");
    wait.make_named("", json!([[work]]), json!({"timeout": rest}))
        .await?;
    Ok(())
}

/// Gives a message to the program that has the `Bot Chat` open. `None` means that this process does the turn.
async fn admit(call: &Call) -> Result<Value, Halt> {
    if !call
        .get::<Value>("message")
        .is_some_and(|text| text.is_string())
    {
        return Ok(Value::Null);
    }
    let own = Live::argument(call, "self");
    let given = ["session_id", "message", "author"].map(Object::argument);
    if own
        .child("gateway_runner.session_authority")
        .await?
        .is_some()
    {
        let [chat, message, author] = given;
        let admit = "gateway.platforms.api_server_bot_chat:admit_peer_turn";
        let args = json!([part_of(&own, "gateway_runner"), chat, message, author]);
        return Ok(ask(call, admit, args).await?);
    }
    let base = own.make("_ensure_store_async", ()).await?;
    let Some(store) = own.make("_store_beside", [base]).await? else {
        return Ok(Value::Null);
    };
    let home = store.part("scope.profile_dir").await?;
    let [chat, message, author] = given;
    let known = json!({
        "home": home, "store": store, "session_id": chat, "message": message, "author": author,
    });
    let work = own.callback(ADMIT, known, &[]).await?;
    let record: Value = gate(call).await?.call("to_thread", [work]).await?;
    if record.is_null() {
        return Ok(Value::Null);
    }
    Ok(json!(Tuple {
        items: (home, record)
    }))
}

async fn give_to_desktop(call: &Call) -> Result<Value, HermesError> {
    let [home, store, chat, message, author] =
        ["home", "store", "session_id", "message", "author"].map(Object::argument);
    let live = |name| Live::name(call, name);
    let find = live("bots.live_delivery:find_canonical_live_owner");
    let owner = match find.make("", [&home]).await {
        // Nobody can hold the chat, so this process does the turn.
        Err(error) if is_a(call, &error, Object::name("builtins:ValueError")).await => None,
        owner => owner?,
    };
    let Some(owner) = owner else {
        return Ok(Value::Null);
    };
    let place = Made::by("operator:getitem", json!([owner, "session_id"]), json!({}));
    let target = live("bots.live_delivery:bot_chat_target");
    let Truth(is_ours) = target
        .call_named("", json!([store, place]), json!({"member": chat}))
        .await?;
    if !is_ours {
        return Ok(Value::Null);
    }
    live("bots.live_delivery:deliver_to_live_owner")
        .call_named("", json!([home, owner, message]), json!({"author": author}))
        .await
}

/// A message that another program answers, see [`given_away`].
pub(super) struct Given {
    /// The home and the record of the message, as arguments for the function that waits.
    pub(super) admitted: Value,
    /// The owner can put the message into another chat.
    pub(super) chat: Value,
}

/// Gives the message to the program that has the chat open, if there is one.
pub(super) async fn given_away(call: &Call) -> Result<Option<Given>, HermesError> {
    let own = Live::argument(call, "self");
    let ctx = Live::argument(call, "ctx");
    let get = |name| later(&ctx, "get", json!([name]), json!({}));
    let author = later(get("run_kwargs"), "get", json!(["turn_author"]), json!({}));
    let args = json!([get("session_id"), get("user_message"), author]);
    let Some(admitted) = own.make("_admit_to_live_bot_chat", args).await? else {
        return Ok(None);
    };
    let first: Map<String, Value> = admitted.value(1).await?;
    let chat = match first.get("session_id").filter(|chat| is_set(chat)) {
        Some(chat) => chat.clone(),
        None => ctx.call("get", ["session_id"]).await?,
    };
    let part = |place: usize| {
        let args = json!([admitted, place]);
        json!(Made::by("operator:getitem", args, json!({})))
    };
    let admitted = json!([part(0), part(1)]);
    Ok(Some(Given { admitted, chat }))
}

/// The answer to a client whose message another program answers. It waits for that program.
async fn answer(call: &Call) -> Result<Value, Halt> {
    let own = Live::argument(call, "self");
    let Some(Given { admitted, chat }) = given_away(call).await? else {
        return Ok(Value::Null);
    };
    let record: Map<String, Value> = own.call("_await_live_bot_chat_receipt", admitted).await?;
    let key = later(
        Object::argument("ctx"),
        "get",
        json!(["gateway_session_key"]),
        json!({}),
    );
    let headers: Value = own.call("_session_headers", json!([chat, key])).await?;
    let get = |name| record.get(name).filter(|value| is_set(value)).cloned();
    let id = or_python(record.get("delivery_id"))?;
    let status = or_python(record.get("status"))?;
    let answer = |status: u16, body: Value| {
        let named = json!({"status": status, "headers": headers});
        json!(Made::by("aiohttp.web:json_response", [body], named))
    };
    if status == "settled" {
        let text = get("reply").unwrap_or_else(|| "".into());
        let body = json!({
            "object": "hermes.session.chat.completion", "session_id": chat,
            "message": {"role": "assistant", "content": text}, "usage": {}, "runtime": {}, "delivery_id": id,
        });
        return Ok(answer(200, body));
    }
    if is_pending(status) {
        let body = json!({
            "object": "hermes.session.chat.queued", "session_id": chat, "status": status, "delivery_id": id,
        });
        return Ok(answer(202, body));
    }
    let text = get("error").map_or_else(
        || format!("Bot Chat delivery {}", str_of(status)),
        |error| str_of(&error),
    );
    let code = get("reason").unwrap_or_else(|| status.clone());
    Ok(refused(
        502,
        &text,
        json!({"code": code, "headers": headers}),
    ))
}

/// Waits for the answer as long as a bot on this computer does. A client that reads a stream gets a sign of life.
async fn wait_with_signs(call: &Call) -> Result<Value, Halt> {
    let longest: f64 = or_python(call.need(LONGEST_WAIT))?;
    let pause: f64 = or_python(call.need(KEEPALIVE))?;
    let sign = Live::optional(call, "keepalive");
    let (own, home) = (Object::argument("self"), Object::argument("home"));
    let wait = "gateway.platforms.api_server_bot_chat:await_live_delivery";
    let now = async || ask::<f64>(call, "time:monotonic", json!([])).await;
    let end = now().await? + longest;
    let is_open = |record: &Value| record.get("status").is_some_and(is_pending);
    let mut record: Value = or_python(call.get("record"))?;
    let mut given = json!(Object::argument("record"));
    while is_open(&record) {
        let mut rest = end - now().await?;
        if rest <= 0.0 {
            break;
        }
        if sign.is_some() {
            rest = rest.min(pause);
        }
        record = ask(call, wait, json!([own, home, given, rest])).await?;
        given = record.clone();
        if let Some(sign) = &sign
            && is_open(&record)
        {
            sign.call::<Value>("", ()).await?;
        }
    }
    Ok(given)
}
