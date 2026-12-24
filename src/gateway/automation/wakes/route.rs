//! May a message of the gateway go into this chat? It needs the conversation that started the work, and a proof that a
//! person wrote from this chat before.

use serde_json::{Value, json};

use super::{
    super::tools::{refusal, storage},
    cards,
    identity::{origin, principal},
    rows::{active, contents, entry_of, route_owner, rows_of},
};
use crate::gateway::{
    access::{
        ask::{Done, must},
        dictionary::{Dictionary, field},
    },
    busy::{made, values},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::flow,
        values::{Object, Tuple, is_true},
    },
    turn::tools::{attributes, tell},
};

const LOCAL_PLACE: &str = "gateway.session_automation:_local_automation_owner";
const LOCAL_CHECK: &str = "gateway.session_automation:check_local_automation";
pub(super) const NATIVE: &str = "gateway.session_envelope:restore_native";
pub(super) const DETACHED: &str = "gateway.session_detached:detached_live";
/// How far back the search for a proof goes.
const LONGEST_WAY: usize = 64;
const OWN: &[&str] = &[
    "authority",
    "runner",
    "entry",
    "event",
    "adapter",
    "store",
    "ref",
    "row",
    "payload",
    "available_source",
];

pub(in crate::gateway::automation) const RULES: &[Rule] = &[
    flow!("gateway.session_automation:_route_owner", |call| async {
        route_owner(
            &Live::argument(call, "authority"),
            &Live::argument(call, "entry"),
        )
        .await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:_owned_by",
        |call, session_id: Value, current: Value| async {
            is_owned(&Live::argument(call, "store"), session_id, &current).await
        }
    )
    .keeps(OWN),
    flow!("gateway.session_automation:_owner", |call| async {
        let (run, owner) = (
            Live::argument(call, "runner"),
            Live::argument(call, "authority"),
        );
        entry_for(&run, &Live::argument(call, "event"), &owner).await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:committed_route_envelope",
        |call, human_only: Value, user_id: Value| async {
            let (owner, entry) = (
                Live::argument(call, "authority"),
                Live::argument(call, "entry"),
            );
            let chat: Value = entry.field("session_id").await?;
            let user = (!user_id.is_null()).then(|| str_of(&user_id));
            proof_of(&owner, &chat, is_true(&human_only), user.as_deref()).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:_reset_predecessor",
        |call, session_id: Value, seen: Value| async {
            let seen = crate::gateway::rules::values::members(&seen).cloned();
            before(
                &Live::argument(call, "store"),
                &session_id,
                &seen.unwrap_or_default(),
            )
            .await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:wake_route_envelope",
        |call, requester_user_id: Value| async {
            let owner = Live::argument(call, "authority");
            proof(&owner, &Live::argument(call, "entry"), &requester_user_id).await
        }
    )
    .keeps(OWN),
    flow!(
        "gateway.session_automation:check_automation_route",
        |call, payload: Dictionary, session_id: Value| async {
            let run = Live::argument(call, "runner");
            let app = Live::optional(call, "adapter");
            let items = check(&run, &payload, &session_id, app).await?;
            Ok(Tuple { items })
        }
    )
    .keeps(OWN),
    flow!(LOCAL_PLACE, |call| async {
        local_place(
            &Live::argument(call, "authority"),
            &Live::argument(call, "event"),
        )
        .await
    })
    .keeps(OWN),
    flow!(LOCAL_CHECK, |call, route: Value| async {
        check_local(
            &Live::argument(call, "authority"),
            &Live::argument(call, "row"),
            route,
        )
        .await
    })
    .keeps(OWN),
    flow!(
        "gateway.session_automation:restore_local_automation",
        |call| async {
            restore_local(
                &Live::argument(call, "authority"),
                &Live::argument(call, "row"),
            )
            .await
        }
    )
    .keeps(OWN),
];

/// Whether a conversation, or the one that started it, is the conversation of the chat now. The way ends at a
/// conversation that the person closed.
async fn is_owned(store: &Live<'_>, chat: Value, now: &Value) -> Done<bool> {
    let mut way = vec![chat];
    let ends = "gateway.run:_USER_BOUNDARY_END_REASONS";
    let mut closed = None;
    loop {
        let Some(last) = way.last() else {
            return Ok(false);
        };
        if last == now || store.call::<Value>("lineage.tip", [last]).await? == *now {
            return Ok(true);
        }
        let row = store.make("sessions.get", [last]).await?;
        let args = (last, "_delegate_from");
        let parent: Value = store.call("sessions.get_model_config_value", args).await?;
        if let Some(row) = row {
            let [end, reason] = attributes(&row, ["ended_at", "end_reason"]).await?;
            if is_true(&end) {
                if closed.is_none() {
                    closed = Some(store.other(ends).part("").await?);
                }
                if let Some(closed) = &closed
                    && closed.says("__contains__", [reason]).await?
                {
                    return Ok(false);
                }
            }
        }
        if parent.is_null() || way.contains(&parent) {
            return Ok(false);
        }
        way.push(parent);
    }
}

/// The entry of the chat that a message of the gateway names. The work can end after `/new`, and then its result does
/// not belong to the new conversation.
pub(super) async fn entry_for<'a>(
    run: &Live<'a>,
    event: &Live<'a>,
    owner: &Live<'a>,
) -> Done<Live<'a>> {
    let data: Dictionary = event.field("metadata").await?;
    let source = event.part("source").await?;
    let key = async || {
        run.call::<Value>("session_store._generate_session_key", [&source])
            .await
    };
    let route = match data.some("gateway_session_key") {
        Some(route) => route.clone(),
        None => key().await?,
    };
    let entry = entry_of(owner, &str_of(&route)).await?;
    let Some(entry) = entry else {
        return Err(refusal("not_found"));
    };
    if entry.is_on("suspended").await? {
        return Err(refusal("not_found"));
    }
    let conflict = || refusal("admission_conflict");
    if key().await? != route {
        return Err(conflict());
    }
    let Some(chat) = data.some("gateway_session_id") else {
        return Err(conflict());
    };
    let now: Value = entry.field("session_id").await?;
    if !is_owned(&storage(owner).await?, chat.clone(), &now).await? {
        return Err(conflict());
    }
    Ok(entry)
}

/// The last message of a person in this conversation, with the proof of the app that it came from there. `user` allows
/// only the messages of one person.
pub(super) async fn proof_of(
    owner: &Live<'_>,
    chat: &Value,
    is_human: bool,
    user: Option<&str>,
) -> Done<Option<Value>> {
    let chat: Value = owner.call("logical_owner", [chat]).await?;
    let rows = rows_of(owner, &chat, true).await?;
    for content in contents(&rows, Some("native_text_v1"))
        .await?
        .into_iter()
        .rev()
    {
        let row = Dictionary::or_empty(Some(&content));
        if row.0.is_empty() || (is_human && row.has("automation")) {
            continue;
        }
        if let Some(user) = user {
            let source = row.value("source");
            let own = field(&source, "user_id").filter(|own| is_true(own));
            if own.map_or_default(str_of) != user {
                continue;
            }
        }
        return Ok(row.has("provenance").then_some(content));
    }
    Ok(None)
}

/// The conversation that `/new` closed before this one. A helper agent, a branch and a conversation that still runs do
/// not count.
async fn before(store: &Live<'_>, chat: &Value, seen: &[Value]) -> Done<Option<Value>> {
    let row = store.make("sessions.get", [chat]).await?;
    if let Some(row) = &row
        && row.field::<Value>("source").await? == "subagent"
    {
        return Ok(None);
    }
    for mark in ["_delegate_from", "_branched_from"] {
        if store
            .says("sessions.get_model_config_value", (chat, mark))
            .await?
        {
            return Ok(None);
        }
    }
    let parent: Value = match row {
        Some(row) => row.field("parent_session_id").await?,
        None => Value::Null,
    };
    if !is_true(&parent) || seen.contains(&parent) {
        return Ok(None);
    }
    let Some(row) = store.make("sessions.get", [&parent]).await? else {
        return Ok(None);
    };
    let end: Value = row.field("end_reason").await?;
    let is_open = !is_true(&end) || end == "branched";
    Ok((!is_open).then_some(parent))
}

/// The proof of this conversation, or of the one before it when nobody wrote in this one yet. In a chat with many people
/// it must be the person who started the work.
pub(super) async fn proof(
    owner: &Live<'_>,
    entry: &Live<'_>,
    asker: &Value,
) -> Done<Option<Value>> {
    let config = owner.child("runner.session_store.config").await?;
    let origin = entry.child("origin").await?;
    let is_shared = match origin {
        None => false,
        Some(origin) => {
            let mut named = json!({
                "group_sessions_per_user": true,
                "thread_sessions_per_user": false,
            });
            if let Some(config) = config
                && let Some(named) = named.as_object_mut()
            {
                for (name, value) in named {
                    let own = made("builtins:getattr", &(&config, name, value.clone()));
                    *value = own;
                }
            }
            let ask = owner.other("gateway.session:is_shared_multi_user_session");
            ask.call_named("", [origin], named).await?
        }
    };
    let asker = Some(asker).filter(|asker| is_true(asker)).map(str_of);
    let (is_human, asker) = (asker.is_some(), asker.as_deref());
    let chat: Value = entry.field("session_id").await?;
    if let Some(found) = proof_of(owner, &chat, is_human, asker).await? {
        return Ok(Some(found));
    }
    if is_shared && asker.is_none() {
        // Nobody knows who the last person of the older conversation was.
        return Ok(None);
    }
    let store = storage(owner).await?;
    let mut now: Value = owner.call("logical_owner", [&chat]).await?;
    let mut seen = vec![chat, now.clone()];
    for _ in 0..LONGEST_WAY {
        let Some(parent) = before(&store, &now, &seen).await? else {
            return Ok(None);
        };
        // A conversation that became shorter keeps its messages at its first part.
        let parent: Value = owner.call("logical_owner", [parent]).await?;
        if seen.contains(&parent) {
            return Ok(None);
        }
        seen.push(parent.clone());
        if let Some(found) = proof_of(owner, &parent, is_human, asker).await? {
            return Ok(Some(found));
        }
        now = parent;
    }
    let route: Value = entry.field("session_key").await?;
    let route = str_of(&route);
    tracing::warn!("wake_route_envelope exhausted {LONGEST_WAY} ancestors for route {route}");
    Ok(None)
}

/// Checks a message that waited in the queue again, before its turn starts.
async fn check<'a>(
    run: &Live<'a>,
    payload: &Dictionary,
    chat: &Value,
    app: Option<Live<'a>>,
) -> Done<(Option<Live<'a>>, Value)> {
    let event = run.other(NATIVE).part_of("", (payload, run)).await?;
    let Some(owner) = active(run).await? else {
        // The gateway does not serve this profile any more.
        return Err(refusal("not_found"));
    };
    let entry = entry_for(run, &event, &owner).await?;
    let [now, route] = attributes(&entry, ["session_id", "session_key"]).await?;
    let row = payload.value("native_text_v1");
    let known = field(&row, "automation")
        .and_then(|row| field(row, "owner"))
        .cloned();
    let conflict = || refusal("admission_conflict");
    if now != *chat {
        return Err(conflict());
    }
    if known.unwrap_or_default() != owner.call::<Value>("logical_owner", [chat]).await? {
        return Err(conflict());
    }
    let key = "session_store._generate_session_key";
    let place = Object::argument("available_source");
    if run.call::<Value>(key, [place]).await? != route {
        return Err(conflict());
    }
    let source = event.child("source").await?;
    if !is_app_of(run, app.as_ref(), source.as_ref()).await? {
        return Err(conflict());
    }
    Ok((source, route))
}

/// Whether this app serves the place.
pub(super) async fn is_app_of(
    run: &Live<'_>,
    app: Option<&Live<'_>>,
    source: Option<&Live<'_>>,
) -> Done<bool> {
    let Some(app) = app else {
        return Ok(false);
    };
    match run.make("_adapter_for_source", [source]).await? {
        Some(own) => own.same(app).await,
        None => Ok(false),
    }
}

/// Whether the place is a conversation that its chat left.
pub(super) async fn is_detached(source: &Live<'_>) -> Done<bool> {
    let route = source.other("gateway.session_detached:detached_route_of");
    route.says("", [source]).await
}

/// The local conversation that gets a message. A conversation that its chat left shows it in the desktop app.
pub(super) async fn local_place<'a>(
    owner: &Live<'a>,
    event: &Live<'a>,
) -> Done<Tuple<(Live<'a>, Live<'a>)>> {
    let denied = || refusal("permission_denied");
    let source = event.part("source").await?;
    let (place, live) = if is_detached(&source).await? {
        let key = Object::argument("entry.session_key");
        let Some(found) = owner.made_by(DETACHED, (owner, key)).await? else {
            return Err(denied());
        };
        (must(found.item(0).await?)?, must(found.item(1).await?)?)
    } else {
        let restore = "gateway.session_local_recovery:restore_local_session";
        let chat: Value = source.field("chat_id").await?;
        let place = must(owner.made_by(restore, (owner, chat)).await?)?;
        let id: Value = place.field("session_id").await?;
        let live = owner.part_of("sessions.__getitem__", [id]).await?;
        (place, live)
    };
    let own = live.child("source").await?;
    let is_same = match &own {
        Some(own) => own.same(&source).await?,
        None => false,
    };
    let app = event.given("adapter");
    if !is_same || !app.says("authorize_source", [&source]).await? {
        return Err(denied());
    }
    if !is_app_of(&owner.part("runner").await?, Some(&app), own.as_ref()).await? {
        return Err(denied());
    }
    Ok(Tuple {
        items: (place, live),
    })
}

/// Checks a saved message of a local chat: the chat, the sender and the conversation must still be the same.
async fn check_local(owner: &Live<'_>, row: &Live<'_>, route: Value) -> Done<()> {
    let chat: Value = owner.given("ref").field("session_id").await?;
    let route = if is_true(&route) {
        route
    } else {
        match owner.make("sessions.get", [&chat]).await? {
            Some(live) => live.field("route").await?,
            None => Value::Null,
        }
    };
    let [content, who, request]: [Value; 3] =
        values(row, &["payload", "principal_id", "request_id"]).await?;
    let known = Dictionary::or_empty(field(&content, "local_automation_v1"));
    let own = "gateway.session_detached:own_detached_key";
    // The message came when the chat was at another conversation, so it has the own key of its conversation.
    let is_own: bool = owner.function(own, (known.value("route"), &chat)).await?;
    let admitted = if is_own {
        known.value("route")
    } else {
        route.clone()
    };
    let content = Dictionary::or_empty(Some(&content));
    let is_good = is_true(&route)
        && is_true(&admitted)
        && super::super::tools::has_only(&content, &["text", "local_automation_v1"])
        && who == principal(&admitted)
        && known.value("owner") == chat
        && known.value("route") == admitted
        && known.value("identity") == request;
    if !is_good {
        return Err(refusal("permission_denied"));
    }
    let conflict = || refusal("admission_conflict");
    let Some(entry) = entry_of(owner, &str_of(&route)).await? else {
        return Err(conflict());
    };
    if entry.is_on("suspended").await? {
        return Err(conflict());
    }
    let (now, target) = (
        entry.field::<Value>("session_id").await?,
        known.value("target"),
    );
    if now != target {
        let store = storage(owner).await?;
        if store.call::<Value>("lineage.tip", [target]).await? != now {
            return Err(conflict());
        }
    }
    Ok(())
}

/// Makes the event again from a saved message of a local chat.
async fn restore_local<'a>(owner: &Live<'a>, row: &Live<'a>) -> Done<Live<'a>> {
    let place = Object::argument("ref");
    owner
        .function::<()>(LOCAL_CHECK, (owner, &place, row))
        .await?;
    let chat: Value = owner.given("ref").field("session_id").await?;
    let live = owner.part_of("sessions.__getitem__", [chat]).await?;
    let [content]: [Value; 1] = values(row, &["payload"]).await?;
    let known = Dictionary::or_empty(field(&content, "local_automation_v1"));
    let route: Value = live.field("route").await?;
    let entry = must(entry_of(owner, &str_of(&route)).await?)?;
    let mut data = Dictionary::default();
    data.put("gateway_session_key", route);
    data.put(
        "gateway_session_id",
        entry.field::<Value>("session_id").await?,
    );
    data.update(cards::category(&known)?);
    data.update(cards::card(owner, &known).await?);
    if known
        .named("turn_author")
        .is_some_and(|author| !author.is_null())
    {
        data.put("turn_author", known.value("turn_author"));
    }
    let named = json!({
        "text": Dictionary::or_empty(Some(&content)).value("text"),
        "source": live.child("source").await?,
        "internal": true,
        // The text comes from a program, so it is never a command.
        "allow_gateway_control": false,
        "message_id": known.value("identity"),
        "metadata": data,
    });
    let new = owner.other("gateway.session_automation:MessageEvent");
    let event = new.part_of_named("", (), named).await?;
    if let Some(beat) = known.some("heartbeat") {
        event.set("_heartbeat_session_id", beat).await?;
    }
    tell(&event, "set_turn_origin", [origin(&known)]).await?;
    Ok(event)
}
