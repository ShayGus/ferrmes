//! The writes of a request for the agent, as steps. The caller gets each write and does it in another thread, and what
//! happens between two of them stays in the event loop. It is `bind_api_steps` and `admit_api_steps` of Hermes.

use serde_json::{Value, json};

use crate::{
    access::ask::{Done, except, is_a, must},
    busy::made,
    python::{is_true, str_of},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{Object, Tuple, is_word},
    },
    turn::tools::{
        CANCELLED, REFUSAL, each_of, given, inside, made_with, named_of, new, refusal, run_in,
        tell, with_all,
    },
};

macro_rules! chats {
    ($name:literal) => {
        concat!("gateway.session_api:", $name)
    };
}

macro_rules! turns {
    ($name:literal) => {
        concat!("gateway.session_api_turn:", $name)
    };
}

macro_rules! known {
    ($name:literal) => {
        concat!("gateway.platforms.api_server_response_admissions:", $name)
    };
}

const ALL_STEPS: &str = chats!("run_steps_off_loop.<locals>.serialized");
const LOST: &str = chats!("run_steps_off_loop.<locals>.lost");
const BIND: &str = chats!("bind_api_steps.<locals>.write");
const ADMIT: &str = turns!("_admit_api_payload.<locals>.write");
/// One request at a time of each profile goes through its steps.
const TURNS: &str = "_api_admissions";
const PARTIAL: &str = "functools:partial";
const ITEM: &str = "operator:getitem";

pub(in crate::profiles) const RULES: &[Rule] = &[
    flow!(chats!("_handle"), |call| async {
        if let Some(persistence) = Live::optional(call, "persistence") {
            return Ok(persistence);
        }
        let store = Live::argument(call, "store");
        if store
            .function("builtins:hasattr", (&store, "bindings"))
            .await?
        {
            return Ok(store);
        }
        Err(HermesError::new(
            "persistence.core.errors:StoreUnavailable",
            "no storage interface handle for the API session lookup",
        ))
    }),
    flow!(chats!("run_steps"), |call| async {
        drive(&Live::argument(call, "steps"), Writer::Here).await
    }),
    flow!(chats!("run_steps_off_loop"), |call| off_loop(call)),
    flow!(ALL_STEPS, |call| async {
        let (owner, steps) = (
            Live::argument(call, "authority"),
            Live::argument(call, "steps"),
        );
        let turns = match owner.child(TURNS).await? {
            Some(turns) => turns,
            None => {
                let turns = new(&owner, "asyncio:Lock").await?;
                owner.set(TURNS, &turns).await?;
                turns
            }
        };
        let write = owner.other("gateway.session_runtime_workers:tracked_write");
        turns
            .hold("", drive(&steps, Writer::Worker(write, owner.clone())))
            .await
    }),
    inner!(LOST, |call| async {
        // Nobody waits for this result any more.
        let task = Live::argument(call, "done");
        if task.call("cancelled", ()).await? || task.make("exception", ()).await?.is_some() {
            return Ok(());
        }
        let result = run_in(&task, "result", Vec::new());
        let orphaned = Live::argument(call, "orphaned");
        orphaned.make("", [result]).await.map(drop)
    }),
    flow!(chats!("bind_api_session"), |call| async {
        let named = [
            "hosted_dispatch",
            "declared_key",
            "caller_key",
            "walked_from",
        ];
        let named = named.map(|name| (name.to_owned(), given(name)));
        let chat = (given("authority"), given("session_id"));
        let steps = made_with(
            chats!("bind_api_steps"),
            &chat,
            Value::Object(named.into_iter().collect()),
        );
        Live::name(call, chats!("run_steps"))
            .make("", [steps])
            .await
    }),
    flow!(chats!("bind_api_steps"), |call, session_id: Value| bind(
        call, session_id
    )),
    inner!(BIND, |call| async {
        // One write: a chat that is gone, a chain that moved, and another chat with the same key or row all refuse. The
        // gate is asked in this thread, right before the write.
        let store = Live::argument(call, "store");
        let named = json!({
            "epoch": given("owner.epoch"), "binding": given("binding"),
            "gate": run_in(&store.given("owner"), "gate_refusal", Vec::new()),
            "walked_from": given("walked_from"),
        });
        store
            .make_named("bindings.bind_api", (), named)
            .await
            .map(drop)
    }),
    flow!(turns!("admit_api_steps"), |call| admit(call)).keeps(&["adapter", "kwargs"]),
    flow!(turns!("_admit_api_payload"), |call| save(call)).keeps(&[
        "authority",
        "adapter",
        "payload",
        "settings",
        "kwargs",
    ]),
    inner!(ADMIT, |call| async {
        let store = Live::argument(call, "store");
        let named = json!({
            "epoch": given("owner.epoch"), "principal_id": "api", "session_id": given("sid"),
            "request_id": given("request_id"), "payload": given("payload"),
            "gate": run_in(&store.given("owner"), "gate_refusal", Vec::new()),
            "api_target": given("target"),
        });
        store.make_named("admissions.admit", (), named).await
    })
    .keeps(&["store", "owner", "payload", "target"]),
    flow!(known!("_admit_steps"), |call| answer(call)).keeps(&["adapter", "binding", "run_kwargs"]),
];

/// Who does the write of a step.
enum Writer<'a> {
    /// This function itself.
    Here,
    /// A worker thread of the profile, in the order of the requests: `tracked_write` and the owner of the profile.
    Worker(Live<'a>, Live<'a>),
    /// The caller, as with `yield from steps`.
    Caller,
}

impl<'a> Writer<'a> {
    async fn write(&self, step: Live<'a>) -> Done<Option<Live<'a>>> {
        match self {
            Self::Here => step.make("", ()).await,
            Self::Worker(write, owner) => {
                let ordered = json!({"ordered": true});
                write.make_named("", (owner, step), ordered).await
            }
            Self::Caller => step.give(&step).await,
        }
    }
}

/// Goes through all steps. They get the result of each write, or its error.
async fn drive<'a>(steps: &Live<'a>, writer: Writer<'a>) -> Done<Option<Live<'a>>> {
    let mut last: Done<Option<Live<'a>>> = Ok(None);
    loop {
        let step = match &last {
            Ok(value) => steps.part_of("send", [value]),
            Err(error) => steps.part_of("throw", [error]),
        };
        match step.await {
            Ok(step) => last = except(writer.write(step).await)?,
            Err(end) if end.is("builtins:StopIteration") => {
                let value = (json!(end), "value");
                return steps.made_by("builtins:getattr", value).await;
            }
            Err(error) => return Err(error),
        }
    }
}

/// All steps, with each write in a worker thread and in the order of the requests. The whole work is one task, and it
/// goes on when the caller does not wait any more. A saved request must never lose the steps after the write.
async fn off_loop(call: &Call) -> Done<Option<Live<'_>>> {
    let owner = Live::argument(call, "authority");
    let known = json!({"authority": owner, "steps": given("steps")});
    let work = must(owner.callback(ALL_STEPS, known, &[]).await?)?;
    let work = work.later("", ()).await?;
    let track = owner.other("gateway.session_runtime_workers:track_mutation");
    let task = must(track.later("", (&owner, work)).await?)?;
    let done = owner.made_by("asyncio:shield", [&task]).await;
    if let Err(error) = &done
        && error.is(CANCELLED)
        && let Some(orphaned) = Live::optional(call, "orphaned")
    {
        let lost = owner.callback(LOST, json!({"orphaned": orphaned}), &["done"]);
        tell(&task, "add_done_callback", [lost.await?]).await?;
    }
    done
}

/// Binds the chat of a request to its profile. Only the HTTP interface, which checked the key of the client, may do
/// this.
async fn bind(call: &Call, id: Value) -> Done<Option<Live<'_>>> {
    let owner = Live::argument(call, "authority");
    tell(&owner, "_require_admission_open", ()).await?;
    let is_text = id.as_str().is_some_and(|id| !id.is_empty());
    if !is_text || owner.function(chats!("_is_path_unsafe"), [&id]).await? {
        return Err(refusal("invalid_params"));
    }
    let store = owner
        .other(chats!("authority_persistence"))
        .part_of("", [&owner])
        .await?;
    let room = match Live::optional(call, "hosted_dispatch") {
        Some(_) => Some(room(&owner, &store, &id).await?),
        None => None,
    };
    let kind = if room.is_some() {
        "bot_room"
    } else {
        "api_server"
    };
    check(&owner, &store, &id, kind).await?;
    // The door of the first profile gets `/p/<name>/` and answers it, but the agent works under its own profile. The
    // saved chat keeps both: where the agent works, and which bot answers after a restart.
    let api = json!(Object::name(chats!("Platform.API_SERVER")));
    let source = json!({
        "platform": api, "chat_id": id, "user_id": "api", "chat_type": "dm",
        "profile": made(chats!("_served_profile"), &[&owner]),
    });
    let source = owner
        .other(chats!("SessionSource"))
        .part_of_named("", (), source)
        .await?;
    let pin = (inside(&owner, "runner"), &source);
    let bot: Value = owner.function(chats!("_pin_api_identity"), pin).await?;
    let make = "runner.session_store._generate_session_key";
    let route: Value = owner.call(make, [&source]).await?;
    let now = owner
        .other("gateway.session_lifecycle:_now")
        .part_of("", ())
        .await?;
    let entry = json!({"origin": source, "platform": api, "transport_profile": bot});
    let entry = owner
        .other(chats!("SessionEntry"))
        .part_of_named("", (&route, &id, &now, &now), entry)
        .await?;
    let whole = |object: &Live<'_>| run_in(object, "to_dict", Vec::new());
    let mut receipt = json!({
        "profile_id": inside(&owner, "profile_id"), "session_id": id, "route": route, "entry": whole(&entry),
    });
    let key = |name: &str| call.get::<Value>(name).filter(is_true);
    let declared = key("declared_key");
    if let Some(key) = &declared {
        receipt["declared_key"] = key.clone();
    }
    let mut title = None;
    if let Some(room) = room {
        title = Some(room.title);
        receipt["storage_source"] = kind.into();
        receipt["room_identity"] = room.identity;
        if is_true(&room.generation) {
            receipt["room_generation"] = room.generation;
        }
    }
    let binding = json!({
        "session_id": id, "route": route, "storage_source": kind, "title": title, "declared_key": declared,
        "caller_key": key("caller_key"), "origin": whole(&source), "entry": whole(&entry), "receipt": receipt,
        "started_at": run_in(&now, "timestamp", Vec::new()),
    });
    let binding = owner
        .other("persistence.authority.bindings:NewApiBinding")
        .part_of_named("", (), binding)
        .await?;
    let known = json!({
        "store": store, "owner": owner, "binding": binding, "walked_from": given("walked_from"),
    });
    owner.give(owner.callback(BIND, known, &[]).await?).await?;
    owner
        .made_by(chats!("restore_api_session"), (&owner, id))
        .await
}

/// The place of an agent in a room, whose chat is a hidden one.
struct Room {
    identity: Value,
    generation: Value,
    title: String,
}

async fn room(owner: &Live<'_>, store: &Live<'_>, id: &Value) -> Done<Room> {
    let read = owner.other("gateway.hosted_room_peer:HostedMemberDispatch.from_mapping");
    let dispatch = read.part_of("", [given("hosted_dispatch")]).await?;
    let fields = ["home_install_id", "room_id", "member_id", "target_profile"];
    let identity = json!(fields.map(|field| inside(&dispatch, field)));
    let find = owner.other(chats!("hosted_member_session"));
    let found = find.part_of("", (store, &identity)).await?;
    if found.value::<Value>(1).await? != *id {
        return Err(refusal("admission_conflict"));
    }
    let room: Value = dispatch.field("room_id").await?;
    Ok(Room {
        identity,
        generation: found.value(0).await?,
        title: format!("Group: {}", str_of(&room)),
    })
}

/// A chat that is open already must be a chat of the same kind.
async fn check(owner: &Live<'_>, store: &Live<'_>, id: &Value, kind: &str) -> Done<()> {
    let Some(open) = owner.make("sessions.get", [id]).await? else {
        return Ok(());
    };
    let is_closed = "gateway.session_history_mount:is_history_mount";
    if owner.function(is_closed, [&open]).await? {
        return Ok(());
    }
    let platform: Value = open.field("source.platform").await?;
    if is_word(&platform, "api_server") {
        let row = store.part_of("sessions.get", [id]).await?;
        if row.field::<Value>("source").await? == kind {
            return Ok(());
        }
    }
    Err(refusal("permission_denied"))
}

/// What a request gives as this value, or nothing. Large values and values of the client stay in Python.
fn get(more: &Live<'_>, name: &str) -> Value {
    run_in(more, "get", vec![name.into()])
}

/// Whether the request gives this value and Python takes it for true.
async fn has(more: &Live<'_>, name: &str) -> Done<bool> {
    more.function("builtins:bool", [get(more, name)]).await
}

/// The first of these values that is there, or a new id.
async fn or_new_id(more: &Live<'_>, names: &[&str]) -> Done<Value> {
    for name in names {
        let value: Value = more.call("get", [name]).await?;
        if is_true(&value) {
            return Ok(value);
        }
    }
    let new = more.other(turns!("uuid.uuid4")).part_of("", ()).await?;
    new.field("hex").await
}

/// A function that opens the store of the HTTP interface. Hermes looks for it only when it needs the store.
pub(super) fn store_of(adapter: &Live<'_>) -> Value {
    let open = made("operator:methodcaller", &["_ensure_store"]);
    made("functools:partial", &(open, adapter))
}

/// Saves a request of the HTTP interface in the list of the work.
async fn admit(call: &Call) -> Done<Option<Live<'_>>> {
    let (adapter, more) = (
        Live::argument(call, "adapter"),
        Live::argument(call, "kwargs"),
    );
    // The profile in the address of the request already has its scope. Its own authority takes the request.
    let owner = "gateway.session_authorities:require_active_authority";
    let open = store_of(&adapter);
    let owner = adapter
        .other(owner)
        .part_of("", (inside(&adapter, "gateway_runner"), open))
        .await?;
    let store = owner
        .other(turns!("authority_persistence"))
        .part_of("", [&owner])
        .await?;
    let mut chat = or_new_id(&more, &["session_id"]).await?;
    let mut declared = Value::Null;
    if has(&more, "bind_declared_conversation").await? {
        declared = more.call("get", ["gateway_session_key"]).await?;
    }
    if is_true(&declared) {
        let find = chats!("declared_api_session");
        let found: Value = owner.function(find, (&store, &declared)).await?;
        if is_true(&found) {
            chat = found;
        }
    }
    // Each door can name a later part of a chat. The list of the work belongs to its first part.
    let chat: Value = owner.call("logical_owner", [chat]).await?;
    tell(&owner, "_require_admission_open", ()).await?;
    let settings = settings(&adapter, &more).await?;
    let text = made(ITEM, &(&more, "user_message"));
    let history = if has(&more, "history_from_session").await? {
        Value::Null
    } else {
        made(ITEM, &(&more, "conversation_history"))
    };
    let payload = json!({"text": text, "api_turn_v1": {"history": history, "settings": settings}});
    let payload = made(turns!("canonical_json"), &[payload]);
    let payload = owner.other("json:loads").part_of("", [payload]).await?;
    let turn = payload.part_of("__getitem__", ["api_turn_v1"]).await?;
    describe(&owner, &store, &more, &turn, &chat).await?;
    let request = or_new_id(&more, &["request_id", "active_run_id"]).await?;
    let steps = async || {
        let args = (
            &owner, &adapter, &chat, &request, &payload, &settings, &declared, &more,
        );
        let steps = owner.other(turns!("_admit_api_payload"));
        drive(&steps.part_of("", args).await?, Writer::Caller).await
    };
    let text = more.part_of("__getitem__", ["user_message"]).await?;
    if !text.is_one_of(&["builtins:list"]).await? {
        return steps().await;
    }
    // Two requests can have the same picture. Its file stays until this request is saved or refused.
    let release = owner.other(PARTIAL);
    let work = async {
        let images = made("gateway.session_api_media:commit_api_images", &[&text]);
        turn.put("", "media", images).await?;
        let unused = Object::name("gateway.session_ingress_media:release_unheld_media");
        let release = release
            .part_of("", (unused, &store, made(ITEM, &(&turn, "media"))))
            .await?;
        // A request that was refused owns no file.
        match except(steps().await)? {
            Ok(done) => Ok((done, release)),
            Err(error) => {
                let drop_lease = "gateway.session_ingress_media:drop_capture_lease";
                owner.function::<()>(drop_lease, ()).await?;
                owner.give(release).await?;
                Err(error)
            }
        }
    };
    let lease = owner.other("gateway.session_ingress_media:capture_lease");
    let (done, release) = lease.within("", (), work).await?;
    owner.give(release).await?;
    Ok(done)
}

/// The settings that the request gives to its turn.
async fn settings<'a>(adapter: &Live<'a>, more: &Live<'_>) -> Done<Live<'a>> {
    let keys = Object::name(turns!("_SETTING_KEYS"));
    let keys: Vec<String> = adapter.function("builtins:list", [keys]).await?;
    let rows = keys.iter().map(|key| json!([key, get(more, key)]));
    let rows: Vec<_> = rows.collect();
    let settings = adapter.other("builtins:dict").part_of("", [rows]).await?;
    let Some(route) = settings.make("get", ["route"]).await? else {
        return Ok(settings);
    };
    let has = "builtins:bool";
    if route.is_true().await? && adapter.function(has, [get(&route, "api_key")]).await? {
        // The key of a route stays in the settings of the server. It never goes into the database.
        let name = get(&settings, "requested_model");
        let configured = run_in(adapter, "_model_routes.get", vec![name]);
        if adapter
            .function("operator:ne", (configured, &route))
            .await?
        {
            return Err(refusal("permission_denied"));
        }
        let route = adapter.other("builtins:dict").part_of("", [route]).await?;
        tell(&route, "__delitem__", ["api_key"]).await?;
        settings.put("", "route", route).await?;
    }
    Ok(settings)
}

/// What the saved request has besides its text and its settings.
async fn describe(
    owner: &Live<'_>,
    store: &Live<'_>,
    more: &Live<'_>,
    turn: &Live<'_>,
    chat: &Value,
) -> Done<()> {
    let scope: Value = more.call("get", ["run_owner_scope"]).await?;
    if !scope.is_null() {
        let is_valid = turns!("_valid_owner_scope");
        if !owner.function(is_valid, [&scope]).await? {
            return Err(refusal("invalid_params"));
        }
        // It says who can see the run. It is no key, and the agent never gets it.
        turn.put("", "run_owner_scope", scope).await?;
    }
    // A chat of another door is refused before this request saves a picture.
    if let Some(row) = store.make("sessions.get", [chat]).await? {
        let kind: Value = row.field("source").await?;
        if kind != "api_server" && kind != "bot_room" {
            return Err(refusal("permission_denied"));
        }
    }
    if let Some(author) = more.make("get", ["turn_author"]).await? {
        let author = owner.made_by("agent.turn_author:parse_turn_author", [author]);
        let Some(author) = author.await? else {
            return Err(refusal("invalid_params"));
        };
        turn.put("", "turn_author", author).await?;
    }
    if has(more, "resume_unanswered_turn").await? {
        // The text is in the chat already, from a turn that failed. The new turn takes it and does not add it again.
        turn.put("", "resume_unanswered", true).await?;
    }
    if has(more, "durable_approvals").await? {
        turn.put("", "durable_approvals", true).await?;
    }
    if has(more, "relay_metadata").await? {
        let data = made(ITEM, &(more, "relay_metadata"));
        turn.put("", "relay_metadata", data).await?;
    }
    Ok(())
}

/// Binds the chat and saves the request.
async fn save(call: &Call) -> Done<Value> {
    let [owner, adapter, payload, settings, more] =
        ["authority", "adapter", "payload", "settings", "kwargs"]
            .map(|name| Live::argument(call, name));
    let store = owner
        .other(turns!("authority_persistence"))
        .part_of("", [&owner])
        .await?;
    let (chat, request) = (given("sid"), given("request_id"));
    let named = json!({
        "epoch": inside(&owner, "epoch"), "principal_id": "api", "session_id": chat, "request_id": request,
        "payload": payload,
    });
    let old = store.make_named("admissions.retired_replay", (), named);
    if let Some(row) = old.await? {
        owner
            .function::<()>(turns!("check_api_settings"), (adapter, settings))
            .await?;
        let chat = (inside(&owner, "profile_id"), chat);
        let chat = made("gateway.session_contract:SessionRef", &chat);
        return Ok(saved(&owner, chat, &row));
    }
    let named = json!({
        "hosted_dispatch": get(&more, "room_dispatch"), "declared_key": given("declared_key"),
        "caller_key": get(&more, "gateway_session_key"), "walked_from": get(&more, "walked_from"),
    });
    let steps = owner.other(turns!("bind_api_steps"));
    let steps = steps.part_of_named("", (&owner, &chat), named).await?;
    let chat = must(drive(&steps, Writer::Caller).await?)?;
    let check = turns!("check_api_turn");
    owner
        .function::<()>(check, (&owner, &chat, &payload))
        .await?;
    // One request id has one chat, also after somebody deleted the chat. The settings are saved in the same step as the
    // request, for the later turns of this chat that have none.
    let turn = payload.part_of("__getitem__", ["api_turn_v1"]).await?;
    let target = json!({
        "settings": made(ITEM, &(turn, "settings")),
        "client_key": made("builtins:bool", &[get(&more, "request_id")]),
    });
    let target = owner
        .other("persistence.authority.admissions:ApiTargetClaim")
        .part_of_named("", (), target)
        .await?;
    let known = json!({
        "store": store, "owner": owner, "sid": given("sid"), "request_id": request, "payload": payload,
        "target": target,
    });
    let write = owner.callback(ADMIT, known, &[]).await?;
    let result = match owner.give(write).await {
        Err(error) if is_a(&owner, &error, &[REFUSAL]).await? => {
            // Without an event loop, there is nothing that can start the work that waits.
            if owner.function(turns!("_has_running_loop"), ()).await? {
                tell(&owner, "_wake_full_fifo", (&chat, json!(error))).await?;
            }
            return Err(error);
        }
        result => must(result?)?,
    };
    let row = result.part_of("__getitem__", [0]).await?;
    Ok(saved(&owner, json!(chat), &row))
}

fn saved(owner: &Live<'_>, chat: Value, row: &Live<'_>) -> Value {
    let row = made(turns!("admission_row"), &[row]);
    json!(Tuple {
        items: (owner, chat, row)
    })
}

/// Saves a request that can come again with the same key. Two equal requests at the same time have one answer.
async fn answer(call: &Call) -> Done<Value> {
    let adapter = Live::argument(call, "adapter");
    let look = adapter.other(known!("_lookup_call"));
    let args = [given("adapter"), given("durable_key"), given("request_id")];
    let look = look.part_of("", args).await?;
    let store = look.part_of("__getitem__", [0]).await?;
    let look = look.part_of("__getitem__", [1]).await?;
    let write = |method: &str, mut args: Vec<Value>| {
        args.insert(0, inside(&store, method));
        args
    };
    let look = write("atomically", each_of(&look).await?);
    let key = made(ITEM, &(given("durable_key"), 0));
    let partial = adapter.other(PARTIAL);
    let find = async || {
        let step = partial.part_of("", &look).await?;
        let found = adapter.give(step).await?;
        adapter.made_by(known!("_restore_admitted"), [found]).await
    };
    let bind = write("bind_request_key", vec![key.clone(), given("binding")]);
    let bind = partial.part_of_named("", bind, json!({"model": given("model")}));
    let is_bound = adapter.give(bind.await?).await?;
    let is_bound = match is_bound {
        Some(is_bound) => is_bound.is_true().await?,
        None => false,
    };
    if !is_bound {
        return Err(refusal("admission_conflict"));
    }
    if let Some(found) = find().await? {
        return with_flag(&found, true).await;
    }
    let named = json!({
        "route_source": "global", "confirmed_runtime_lock": false, "session_history_delivery": "",
    });
    let more = named_of(&Live::argument(call, "run_kwargs")).await?;
    let mut named = with_all(named, more.into());
    named["request_id"] = given("request_id");
    let steps = adapter.other(turns!("admit_api_steps"));
    let steps = steps.part_of_named("", [&adapter], named).await?;
    let admitted = match except(drive(&steps, Writer::Caller).await)? {
        Ok(admitted) => must(admitted)?,
        Err(error) => {
            // The request was refused before it was saved, so its key is free again. When the database cannot say this,
            // the key stays, and a later start of the gateway settles it.
            if find().await?.is_none() {
                let forget = write("forget_unadmitted_request", vec![key]);
                adapter.give(partial.part_of("", forget).await?).await?;
            }
            return Err(error);
        }
    };
    let row = admitted.part_of("__getitem__", [2]).await?;
    let id = made(ITEM, &(row, "admission_id"));
    let bind = write("bind_request_admission", vec![key, id]);
    adapter.give(partial.part_of("", bind).await?).await?;
    with_flag(&admitted, false).await
}

/// `(*admitted, flag)`.
async fn with_flag(admitted: &Live<'_>, is_old: bool) -> Done<Value> {
    let mut items = each_of(admitted).await?;
    items.push(is_old.into());
    Ok(json!(Tuple { items }))
}
