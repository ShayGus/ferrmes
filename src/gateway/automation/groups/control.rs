//! What a program asks about group chats and about the list of bots. Each word needs its own right.

use serde_json::{Value, json};

use super::{KEPT, knows_only, no_driver, peers, room, roster, store_of};
use crate::gateway::{
    access::{
        ask::{Done, except, is_a, must},
        dictionary::Dictionary,
    },
    automation::{
        bots::door::{may, text_of},
        tools::{REFUSAL, refusal},
    },
    busy::{fields, made, values},
    python::{equal, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, inner},
        values::{HermesPath, Object, is_true},
    },
    turn::tools::{attributes, some},
};

const INVOKE: &str = "gateway.session_group_controls:dispatch_group_control.<locals>.invoke";
const ROOM_ERROR: &str = "persistence.gateway.hosted_rooms:HostedRoomError";
const LISTED: [&str; 3] = ["limit", "offset", "include_disbanded"];
const ATTEMPT: [&str; 4] = ["room_id", "member_id", "task_id", "execution_generation"];

/// One word of the protocol: its name, the right that it needs, and what it can say.
pub(super) struct Method {
    pub(super) name: &'static str,
    right: &'static str,
    fields: &'static [&'static str],
}

const fn method(
    name: &'static str,
    right: &'static str,
    fields: &'static [&'static str],
) -> Method {
    Method {
        name,
        right,
        fields,
    }
}

pub(super) const METHODS: [Method; 21] = [
    method("groups.capabilities", "session:read", &[]),
    method("groups.list", "session:read", &LISTED),
    method("groups.list_all", "session:read", &LISTED),
    method(
        "groups.state",
        "session:read",
        &["room_id", "include_disbanded"],
    ),
    method(
        "groups.log",
        "session:read",
        &["room_id", "since_seq", "limit", "include_disbanded"],
    ),
    method(
        "groups.create",
        "session:control",
        &["room_id", "name", "members"],
    ),
    method(
        "groups.rename",
        "session:control",
        &["room_id", "event_id", "name"],
    ),
    method(
        "groups.members.update",
        "session:control",
        &["room_id", "event_id", "expected_revision", "members"],
    ),
    method(
        "groups.context",
        "session:control",
        &[
            "room_id",
            "event_id",
            "purpose",
            "notes",
            "routing",
            "lead_member_id",
        ],
    ),
    method(
        "groups.disband",
        "session:control",
        &["room_id", "cancel_id"],
    ),
    method(
        "groups.send",
        "session:submit",
        &["room_id", "event_id", "payload"],
    ),
    method(
        "groups.attachment.upload",
        "session:submit",
        &[
            "room_id",
            "upload_id",
            "kind",
            "name",
            "mime",
            "data_base64",
        ],
    ),
    method(
        "groups.attachment.download",
        "session:read",
        &["room_id", "event_id", "attachment_id"],
    ),
    method("groups.stop", "session:control", &["room_id", "cancel_id"]),
    method(
        "groups.continue",
        "session:control",
        &["room_id", "discussion_event_id"],
    ),
    method("groups.retry", "session:control", &ATTEMPT),
    method("groups.discard", "session:control", &ATTEMPT),
    method(
        "groups.approve",
        "session:approve",
        &[
            "room_id",
            "member_id",
            "task_id",
            "execution_generation",
            "choice",
            "request_id",
        ],
    ),
    method(
        "groups.peer.register",
        "session:control",
        &[
            "room_id",
            "member_id",
            "target_url",
            "target_profile",
            "grant",
            "catalog",
        ],
    ),
    method(
        "groups.peer.invite",
        "session:operator",
        &[
            "room_id",
            "home_install_id",
            "authority_gateway_id",
            "authority_epoch",
            "member_id",
            "ttl_seconds",
            "status_ttl_seconds",
        ],
    ),
    method("groups.peer.revoke", "session:operator", &["grant"]),
];
const BOTS: Method = method("profiles.list", "session:read", &["include_sessions"]);

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!(
        "gateway.session_group_controls:dispatch_group_control",
        |call, method: Value, params: Value| async {
            dispatch(&Live::argument(call, "connection"), &method, &params).await
        }
    )
    .keeps(KEPT),
    inner!(INVOKE, |call,
                    method: String,
                    home: HermesPath,
                    params: Dictionary| async {
        let link = Live::argument(call, "connection");
        let siblings = Live::argument(call, "siblings");
        let scope = link.other("gateway.run:_profile_runtime_scope");
        let work = invoke(&link, &method, &home, &params, &siblings);
        scope.within("", [&home], work).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_refusal",
        |call, reason: Value, admitted: Value| async { Ok(refused(&str_of(&reason), &admitted)) }
    ),
    flow!("gateway.session_group_controls:_store", |call| async {
        store_of(&Live::argument(call, "authority")).await
    })
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_profile_room_rows",
        |call, subject: Value, include_disbanded: Value| async {
            rows_of(
                &Live::argument(call, "sibling"),
                &Live::argument(call, "store"),
                &subject,
                &include_disbanded,
            )
            .await
        }
    )
    .keeps(KEPT),
    flow!(
        "gateway.session_group_controls:_list_all_groups",
        |call, params: Dictionary, host_scope: Value| async {
            let owner = Live::argument(call, "authority");
            let subject: Value = Live::argument(call, "actor").field("subject").await?;
            list_all(&owner, &subject, &params, is_true(&host_scope)).await
        }
    )
    .keeps(KEPT),
];

async fn dispatch(link: &Live<'_>, method: &Value, params: &Value) -> Done<Value> {
    let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
    let mut known = METHODS.iter().chain([&BOTS]);
    let known = known.find(|known| method == known.name);
    let right = known.map_or("session:read", |known| known.right);
    if !may(&actor, right).await? {
        return Err(refusal("permission_denied"));
    }
    let own: Value = owner.field("profile_id").await?;
    if actor.field::<Value>("profile_id").await? != own {
        return Err(refusal("profile_mismatch"));
    }
    let invalid = || refusal("invalid_params");
    let (Some(known), Some(mut params)) = (known, Dictionary::of(params)) else {
        return Err(invalid());
    };
    let profile = params.take("profile");
    if !knows_only(&params, known.fields) {
        return Err(invalid());
    }
    let home = HermesPath {
        path: text_of(&own).into(),
    };
    let store = store_of(&owner).await?;
    let thread = owner.other("asyncio:to_thread");
    let find = Object::name("persistence_assembly:profile_scope");
    let scope = thread.make_named("", [find], json!({"home": home})).await?;
    let scopes = (store.part("scope").await?, scope);
    if !owner.function("operator:eq", scopes).await? {
        return Err(refusal("profile_mismatch"));
    }
    if !profile.is_null() && !profile.is_string() {
        return Err(invalid());
    }
    let matches = "hermes_cli.profiles:profile_matches_home";
    if is_true(&profile) && !owner.function(matches, (profile, &home)).await? {
        return Err(refusal("profile_mismatch"));
    }
    let siblings = if known.name == BOTS.name {
        roster::siblings(link, &params).await?
    } else {
        Vec::new()
    };
    let known = json!({
        "connection": link, "method": known.name, "home": home, "params": params, "siblings": siblings,
    });
    let work = must(owner.callback(INVOKE, known, &[]).await?)?;
    thread.call("", [work]).await
}

/// Does the work of one word, in another thread and with the settings of the profile.
async fn invoke(
    link: &Live<'_>,
    method: &str,
    home: &HermesPath,
    params: &Dictionary,
    siblings: &Live<'_>,
) -> Done<Value> {
    let (owner, actor) = (link.part("authority").await?, link.part("actor").await?);
    if method == BOTS.name {
        let bots = roster::profiles(&owner, &actor, home, params, siblings).await?;
        return Ok(bots.into());
    }
    let done = match method {
        "groups.peer.invite" => peers::invite(&owner, params).await,
        "groups.peer.revoke" => peers::revoke(&owner, params).await,
        "groups.list_all" => {
            let subject: Value = actor.field("subject").await?;
            let sees_all = link.is_on("host_scoped").await?;
            list_all(&owner, &subject, params, sees_all).await
        }
        _ => {
            let sees_all = link.is_on("host_scoped").await?;
            let subject: Value = actor.field("subject").await?;
            let asked = room::Asked::new(&owner, &actor, subject, sees_all);
            asked.answer(method, params).await
        }
    };
    let error = match except(done)? {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    if is_a(link, &error, &[REFUSAL]).await? {
        return Err(error);
    }
    let get = link.other("builtins:getattr");
    let admitted: Value = get.call("", (&error, "admitted", Value::Null)).await?;
    if is_a(link, &error, &[ROOM_ERROR]).await? {
        let reason: Value = get.call("", (&error, "reason", Value::Null)).await?;
        let Some(reason) = some(&reason) else {
            return Err(refused("invalid_params", &admitted).because(&error));
        };
        let refusal = refused(&str_of(reason), &admitted);
        return Err(refusal.with("wire_message", error.text()).because(&error));
    }
    if is_a(link, &error, &["builtins:ValueError", "builtins:TypeError"]).await? {
        return Err(refused("invalid_params", &admitted).because(&error));
    }
    Err(error)
}

/// The refusal for the program that asked. When nobody took a message, it says so.
pub(super) fn refused(reason: &str, admitted: &Value) -> HermesError {
    let refusal = refusal(reason);
    if *admitted == false {
        refusal.with("admitted", false)
    } else {
        refusal
    }
}

/// The most rooms on one page.
pub(super) async fn page_size(near: &Live<'_>) -> Done<i64> {
    let limit = Object::name("gateway.hosted_rooms:MAX_ROOM_LIST_LIMIT");
    near.function("builtins:int", [limit]).await
}

/// All rooms of one profile that this person may see.
async fn rows_of(
    sibling: &Live<'_>,
    store: &Live<'_>,
    subject: &Value,
    also_old: &Value,
) -> Done<Vec<Dictionary>> {
    let limit = page_size(store).await?;
    let list = store.other("gateway.hosted_rooms:list_rooms");
    let mut rows: Vec<Dictionary> = Vec::new();
    loop {
        let named = json!({
            "placement": "profile",
            "include_disbanded": also_old,
            "limit": limit,
            "offset": rows.len(),
        });
        let page: Vec<Dictionary> = list.call_named("", [store], named).await?;
        let is_last = i64::try_from(page.len()).is_ok_and(|count| count < limit);
        rows.extend(page);
        if is_last {
            break;
        }
    }
    if sibling.child("hosted_room_service").await?.is_none() {
        return Ok(rows);
    }
    let mut seen = Vec::new();
    for row in rows {
        let owner: Value = store
            .call("hosted_rooms.owner", [row.value("room_id")])
            .await?;
        let same = "gateway.owner_identity:same_owner";
        if !owner.is_null() && store.function(same, (owner, subject)).await? {
            seen.push(row);
        }
    }
    Ok(seen)
}

/// The rooms of all profiles that this gateway serves, the newest first.
async fn list_all(
    owner: &Live<'_>,
    subject: &Value,
    params: &Dictionary,
    sees_all: bool,
) -> Done<Value> {
    if !sees_all {
        return Err(refusal("permission_denied"));
    }
    let most = page_size(owner).await?;
    let limit = params.named("limit").cloned();
    let limit = limit.unwrap_or_else(|| most.into());
    let check = "gateway.hosted_rooms:_bounded_limit";
    let limit: usize = owner.function(check, (limit, most)).await?;
    let offset = params.named("offset").cloned().unwrap_or_else(|| 0.into());
    let check = "gateway.hosted_rooms:_non_negative";
    let offset: usize = owner.function(check, (offset, "offset")).await?;
    let also_old = params.named("include_disbanded").cloned();
    let also_old = also_old.unwrap_or_else(|| false.into());
    let mut newest: Vec<Dictionary> = Vec::new();
    let mut unread = Vec::new();
    for (profile, sibling) in served(owner).await? {
        let Some(store) = sibling.child("persistence").await? else {
            continue;
        };
        let rows = match except(rows_of(&sibling, &store, subject, &also_old).await)? {
            Ok(rows) => rows,
            Err(error) => {
                let (name, text) = (str_of(&profile), error.text());
                tracing::warn!("groups.list_all could not read rooms for profile {name}: {text}");
                unread.push(profile);
                continue;
            }
        };
        for mut row in rows {
            row.put("profile", profile.clone());
            let id = row.value("room_id");
            let old = newest
                .iter_mut()
                .find(|old| equal(&old.value("room_id"), &id));
            match old {
                Some(old) if time_of(&row) > time_of(old) => *old = row,
                Some(_) => {}
                None => newest.push(row),
            }
        }
    }
    newest.sort_by(|a, b| {
        let name = |row: &Dictionary| str_of(&row.value("room_id"));
        let by_time = time_of(b).total_cmp(&time_of(a));
        by_time.then_with(|| name(a).cmp(&name(b)))
    });
    let end = offset + limit;
    let next = (end < newest.len()).then_some(end);
    let page: Vec<_> = newest.into_iter().skip(offset).take(limit).collect();
    Ok(json!({"rooms": page, "next_offset": next, "unread_profiles": unread}))
}

fn time_of(row: &Dictionary) -> f64 {
    crate::gateway::python::number(&row.value("updated_at")).unwrap_or_default()
}

/// The name and the authority of each profile that this gateway serves.
async fn served<'a>(owner: &Live<'a>) -> Done<Vec<(Value, Live<'a>)>> {
    if owner.child("runner.session_authorities").await?.is_none() {
        let find = "gateway.session_authorities:served_profile_name";
        let own: Value = owner.field("profile_id").await?;
        let name = owner.function(find, [own]).await?;
        return Ok(vec![(name, owner.clone())]);
    }
    let runner = owner.part("runner").await?;
    let find = owner.other("gateway.session_authorities:local_bots");
    let bots = find.part_of("", [runner]).await?;
    let mut rows = Vec::new();
    for place in 0..bots.length().await? {
        let bot = bots.part_of("__getitem__", [place]).await?;
        let names = ["name", "problem", "retiring"];
        let [name, problem, retires] = attributes(&bot, names).await?;
        if !is_true(&problem) && !is_true(&retires) {
            rows.push((name, bot.part("authority").await?));
        }
    }
    Ok(rows)
}

/// A whole number of Python, which `True` is not.
pub(super) fn is_attempt(params: &Dictionary) -> bool {
    params
        .value("execution_generation")
        .as_i64()
        .is_some_and(|number| number >= 1)
}

/// The words that change the work of a room: a message, a stop, a new attempt or an approval.
pub(super) async fn execution(
    service: &Live<'_>,
    method: &str,
    params: &Dictionary,
) -> Done<Value> {
    let room = params.value("room_id");
    let named = || Value::from(params.clone());
    match method {
        "groups.send" => {
            let id = params.value("event_id");
            let event = made("gateway.hosted_rooms:user_event_id", &[&id]);
            let named = json!({
                "room_id": room, "event_id": event, "payload": params.value("payload"),
            });
            let event: Value = service.call_named("send", (), named).await?;
            Ok(json!({
                "event": event, "client_event_id": id, "accepted": true, "driver_started": true,
            }))
        }
        "groups.stop" => {
            let id = params.some("cancel_id").cloned();
            let id = id.unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string().into());
            let named = json!({"cancel_id": id});
            let stopped: Value = service.call_named("stop_room", [room], named).await?;
            Ok(json!({"cancelled": stopped}))
        }
        "groups.continue" => {
            let id = params.some("discussion_event_id").map_or_default(str_of);
            let named = json!({"discussion_event_id": id});
            let event: Value = service.call_named("continue_room", [room], named).await?;
            Ok(json!({"continued": true, "event": event}))
        }
        "groups.retry" | "groups.discard" => {
            let is_whole = |key| params.some(key).is_some();
            if !is_attempt(params) || !is_whole("member_id") || !is_whole("task_id") {
                return Err(refusal("invalid_params"));
            }
            let (work, past) = if method == "groups.discard" {
                ("discard_room_task", "discarded")
            } else {
                ("retry_room_task", "retried")
            };
            let task = service.part_of_named(work, (), named()).await?;
            let ids = ["room_id", "task_id", "thread_id", "turn_id"];
            let identity = task.part_of("__getitem__", ["identity"]).await?;
            let known: [Value; 4] = fields(&identity, &ids).await?;
            let states = ["status", "execution_generation", "cancel_generation"];
            let state: [Value; 3] = values(&task, &states).await?;
            let mut receipt = Dictionary::default();
            for (name, value) in ids.into_iter().zip(known) {
                receipt.put(name, value);
            }
            for (name, value) in states.into_iter().zip(state) {
                receipt.put(name, value);
            }
            Ok(json!({past: true, "task": receipt}))
        }
        "groups.approve" => approve(service, params).await,
        other => Err(HermesError::new("builtins:KeyError", other)),
    }
}

/// The question of the turn has an answer already.
const OVER: &str = "room approval is no longer pending";

async fn approve(service: &Live<'_>, params: &Dictionary) -> Done<Value> {
    let choice = params.value("choice");
    let id = params.value("request_id");
    if !is_attempt(params)
        || !["once", "deny"].contains(&choice.as_str().unwrap_or_default())
        || id.as_str().is_none_or(str::is_empty)
    {
        return Err(refusal("invalid_params"));
    }
    let named = Value::from(params.clone());
    match service
        .call_named::<Value>("approve_room_task", (), named)
        .await
    {
        Err(error)
            if error.text() == OVER
                && is_a(service, &error, &["builtins:RuntimeError"]).await? =>
        {
            Err(refusal(OVER).because(&error))
        }
        done => done.map(|result| json!({"approved": true, "result": result})),
    }
}

/// Whether the part that runs the turns of rooms works now.
pub(super) async fn is_running(service: &Live<'_>) -> Done<bool> {
    let status = service.part_of("runtime.status", ()).await?;
    let [runs, stops]: [Value; 2] = values(&status, &["running", "stopping"]).await?;
    Ok(is_true(&runs) && !is_true(&stops))
}

/// The room of a word that needs one, and the part that runs its turns.
pub(super) fn must_run<'b, 'a>(
    service: Option<&'b Live<'a>>,
    params: &Dictionary,
) -> Done<&'b Live<'a>> {
    let service = service.filter(|_| params.some("room_id").is_some());
    service.ok_or_else(no_driver)
}
