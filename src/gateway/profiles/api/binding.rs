//! The saved chat behind each request. A client names a chat with an id, with a key, or not at all, and the gateway
//! finds the same chat again after a restart. It is `gateway/session_api.py` of Hermes.

use base16ct::lower;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::gateway::{
    profiles::{
        http::{Halt, all_of, ask, finish, is_a, later, made, or_python, part_of, refusal},
        served::is_set,
    },
    python::{equal, is_true, str_of},
    rules::{
        Answer, Call, HermesError, Rule,
        live::Live,
        values::{Object, Truth, Tuple, members},
    },
};

macro_rules! chats {
    ($name:literal) => {
        concat!("gateway.session_api:", $name)
    };
}

pub(in crate::gateway::profiles) const RULES: &[Rule] = &[
    Rule::flow(chats!("declared_api_session"), &[], |call| {
        Box::pin(async move { Some(Answer::result(with_key(&call).await)) })
    }),
    Rule::flow(chats!("implicit_api_session"), &[], |call| {
        Box::pin(async move { Some(Answer::result(without_name(&call).await)) })
    }),
    Rule::plain(chats!("api_generation_id"), &[], |call| {
        let id: String = call.get("session_id")?;
        let generation: Value = call.get("generation")?;
        if !is_true(&generation) {
            return Some(id.into());
        }
        let sum = sum(&format!("{id}\0{}", str_of(&generation)));
        Some(format!("api-{}", &sum[..16]).into())
    }),
    Rule::flow(chats!("continued_api_session"), &[], |call| {
        Box::pin(async move { Some(Answer::result(continued(&call).await)) })
    }),
    Rule::plain(chats!("room_session_id"), &[], |call| {
        let identity: Value = call.get("identity")?;
        Some(room_chat(&identity, &call.get("generation")?)?.into())
    }),
    Rule::flow(chats!("hosted_member_session"), &[], |call| {
        Box::pin(async move { Some(Answer::result(in_room(&call).await)) })
    }),
    Rule::flow(chats!("_served_profile"), &[], |call| {
        Box::pin(async move { Some(Answer::result(profile(&call).await)) })
    }),
    Rule::flow(chats!("_pin_api_identity"), &[], |call| {
        Box::pin(async move { Some(Answer::result(pin(&call).await)) })
    }),
    Rule::flow(chats!("_heal_replacement"), &[], |call| {
        Box::pin(async move { Some(Answer::result(may_take_back(&call).await)) })
    }),
    Rule::flow(chats!("reopen_api_session"), &[], |call| {
        Box::pin(async move { Some(Answer::result(open_again(&call).await)) })
    }),
    Rule::flow(chats!("api_storage_source"), &[], |call| {
        Box::pin(async move { Some(Answer::result(kind(&call).await)) })
    }),
    Rule::flow(chats!("restore_api_session"), &[], |call| {
        Box::pin(async move { finish(restore(&call).await) })
    }),
];

const API: &str = "api_server";
const ROOM: &str = "bot_room";
pub(super) const STORE: &str = "gateway.session_persistence:authority_persistence";

fn sum(text: &str) -> String {
    lower::encode_string(&Sha256::digest(text))
}

/// The id of the hidden chat of an agent in a room. Each agent of each room has its own chat.
fn room_chat(identity: &Value, generation: &Value) -> Option<String> {
    let parts = members(identity)?.iter().map(Value::as_str);
    let mut seed = parts.collect::<Option<Vec<_>>>()?.join("\0");
    if is_true(generation) {
        seed = format!("{seed}\0{}", str_of(generation));
    }
    Some(format!("room_{}", &sum(&seed)[..32]))
}

/// The storage of the profile.
async fn handle(call: &Call) -> Result<Live<'_>, HermesError> {
    let given = ["store", "persistence"].map(Object::argument);
    let find = Live::name(call, chats!("_handle"));
    find.part_of("", given).await
}

/// The chat that a client names with its own key, or nothing.
async fn with_key(call: &Call) -> Result<Value, HermesError> {
    let (store, key) = (handle(call).await?, Object::argument("key"));
    let found: Value = store.call("bindings.declared_session", [&key]).await?;
    if is_true(&found) {
        return Ok(found);
    }
    // An earlier version of Hermes saved the key in the chat.
    let named = json!({"source": API, "session_key": key});
    let old = store.make_named("routing.latest_session_for_peer", (), named);
    Ok(match old.await? {
        Some(old) => {
            let id: Value = old.field("session.session_id").await?;
            str_of(&id).into()
        }
        None => Value::Null,
    })
}

/// The chat of a request that names none. Its id comes from the first message. A chat that the person deleted never
/// comes back, so the next one with the same first message gets the next id.
async fn without_name(call: &Call) -> Result<Value, HermesError> {
    let store = handle(call).await?;
    let request: Value = call.get("request_id").unwrap_or_default();
    // A request that comes again must find the chat of its first time.
    let pinned = "persistence.authority.runtime:PinnedIdentity";
    let pinned = is_true(&request).then(|| made(pinned, json!(["api", request])));
    let generations = "persistence.authority.runtime:ApiGenerations";
    let generations = made(generations, json!([Object::argument("session_id")]));
    let find = "runtime.first_generation";
    let first = store
        .part_of_named(find, [generations], json!({"pinned": pinned}))
        .await?;
    first.field("session_id").await
}

/// The chat for the next request of a client that names an earlier answer.
async fn continued(call: &Call) -> Result<Value, HermesError> {
    let id: Value = call.get("session_id").unwrap_or_default();
    let owner = Live::name(call, "gateway.session_authorities:active_authority");
    let owner = if is_true(&id) {
        owner.make("", [Object::argument("runner")]).await?
    } else {
        None
    };
    let Some(owner) = owner else {
        return Ok(id);
    };
    let store = made(STORE, json!([owner]));
    let args = json!([store, id, Object::argument("request_id")]);
    ask(call, chats!("implicit_api_session"), args).await
}

/// The number and the id of the chat of an agent in a room.
async fn in_room(call: &Call) -> Result<Value, HermesError> {
    let store = handle(call).await?;
    let identity = made("builtins:tuple", json!([Object::argument("identity")]));
    let generations = "persistence.authority.runtime:RoomGenerations";
    let generations = [made(generations, json!([identity]))];
    let first = store
        .part_of("runtime.first_generation", generations)
        .await?;
    let items = ["generation", "session_id"].map(|name| part_of(&first, name));
    Ok(json!(Tuple { items }))
}

/// The name of the profile, or nothing for the first one.
async fn profile(call: &Call) -> Result<Value, HermesError> {
    let owner = Live::argument(call, "authority");
    let runner = owner.part("runner").await?;
    match runner.child("session_authorities").await? {
        Some(all) => all.call("profile_name", [&owner]).await,
        None => Ok(Value::Null),
    }
}

/// Notes in the source of a chat which profile listens and which one works.
async fn pin(call: &Call) -> Result<Value, HermesError> {
    let runner = Live::argument(call, "runner");
    let mut listener: Value = call.get("transport_profile").unwrap_or_default();
    if listener.is_null() {
        let first: Option<Value> = runner.known_field("_primary_profile_name").await?;
        listener = first.filter(is_true).unwrap_or_else(|| json!("default"));
    }
    let restore = Live::name(call, "gateway.session_identity:restore_identity");
    let named = json!({"runner": runner, "transport_profile": listener});
    let source = [Object::argument("source")];
    match restore.make_named("", source, named).await? {
        Some(identity) => identity.field("transport_profile").await,
        None => Ok(Value::Null),
    }
}

/// Whether a chat may have its place back from another one. The other one can only be a chat that Hermes made to
/// repair the place, and then it has no record of its own.
async fn may_take_back(call: &Call) -> Result<bool, HermesError> {
    let store = Live::argument(call, "persistence");
    let holder: Value = call.get("holder").unwrap_or_default();
    match store.make("bindings.api_binding", [&holder]).await {
        Ok(None) => {}
        Ok(Some(_)) => return Ok(false),
        // A record that nobody can read is still a record.
        Err(error) => {
            let value = Object::name("builtins:ValueError");
            return if is_a(call, &error, value).await {
                Ok(false)
            } else {
                Err(error)
            };
        }
    }
    let caller: Value = call.get("caller").unwrap_or_default();
    let (caller, holder) = (str_of(&caller), str_of(&holder));
    tracing::warn!("API route of {caller} taken back from heal replacement {holder}");
    Ok(true)
}

/// Opens a chat that ended, because a new request came for it.
async fn open_again(call: &Call) -> Result<Value, HermesError> {
    let owner = Live::argument(call, "authority");
    let target: Value = owner
        .call("physical_target", [Object::argument("ref")])
        .await?;
    let store = Live::name(call, STORE).part_of("", [&owner]).await?;
    if let Some(row) = store.make("sessions.get", [&target]).await?
        && row.child("end_reason").await?.is_some()
    {
        store.call::<Value>("sessions.reopen", [target]).await?;
    }
    Ok(Value::Null)
}

/// The kind of a chat in the storage: one of the interface, or a hidden one of a room.
async fn kind(call: &Call) -> Result<Value, HermesError> {
    let known: Value = call.get("fallback").unwrap_or_default();
    if known != API {
        return Ok(known);
    }
    let store = Live::argument(call, "store");
    let id = [Object::argument("session_id")];
    match store.make("bindings.api_binding", id).await? {
        Some(binding) => binding.field("storage_source").await,
        None => Ok(known),
    }
}

fn conflict() -> HermesError {
    refusal("admission_conflict", None, None)
}

/// Finds the chat of an id again and checks that each part of its record belongs to it. So a request never gets into
/// the chat of another person or of another profile.
async fn restore(call: &Call) -> Result<Value, Halt> {
    let id: String = or_python(call.get("session_id"))?;
    let owner = Live::argument(call, "authority");
    let store = Live::name(call, STORE).part_of("", [&owner]).await?;
    let binding = store.make("bindings.api_binding", [&id]).await?;
    let binding = binding.ok_or_else(|| refusal("not_found", None, None))?;
    let entry = Live::name(call, chats!("SessionEntry.from_dict"))
        .part_of("", [part_of(&binding, "entry")])
        .await?;
    let source = entry.child("origin").await?;
    let runner = owner.part("runner").await?;
    let [its_profile, own_profile] =
        all_of(call, [&binding, &owner].map(|of| part_of(of, "profile_id"))).await?;
    if its_profile != own_profile {
        // The storage moved with its profile, and then only the name of the profile counts.
        let name = made(chats!("_served_profile"), json!([owner]));
        let is_own = match &source {
            Some(source) => {
                let [saved, name] = all_of(call, [part_of(source, "profile"), name]).await?;
                saved == name
            }
            None => false,
        };
        if !is_own {
            return Err(refusal("profile_mismatch", None, None).into());
        }
    }
    let listener = json!({"transport_profile": part_of(&entry, "transport_profile")});
    Live::name(call, chats!("_pin_api_identity"))
        .call_named::<Value>("", json!([runner, source]), listener)
        .await?;
    let source = source.ok_or_else(conflict)?;
    check(call, &store, &binding, &entry, &source, &id).await?;
    let place = json!([own_profile, id]);
    let place = made("gateway.session_contract:SessionRef", place);
    let target: Value = owner.call("physical_target", [&place]).await?;
    entry.set("session_id", &target).await?;
    take_place(call, &store, &runner, &entry, &id, &target).await?;
    let mount = "gateway.session_history_mount:is_history_mount";
    let chat = part_of(&entry, "session_key");
    match owner.make("sessions.get", [&id]).await? {
        None => {
            let live = "gateway.session_authority:LiveSession";
            let live = made(live, json!([source, chat]));
            let args = json!([id, live]);
            owner.call::<Value>("sessions.__setitem__", args).await?;
        }
        // Somebody looks at this chat already. It becomes the real one, and the person sees what happens in it.
        Some(live) if ask::<Truth>(call, mount, json!([live])).await?.0 => {
            live.set("source", &source).await?;
            live.set("route", chat).await?;
        }
        Some(_) => {}
    }
    Ok(place)
}

async fn check(
    call: &Call,
    store: &Live<'_>,
    binding: &Live<'_>,
    entry: &Live<'_>,
    source: &Live<'_>,
    id: &str,
) -> Result<(), HermesError> {
    let runner = part_of(Object::argument("authority"), "runner");
    let key = json!([source]);
    let key = later(
        runner,
        "session_store._generate_session_key",
        key,
        json!({}),
    );
    let [
        its_id,
        entry_id,
        app,
        chat,
        user,
        entry_key,
        source_kind,
        real_key,
    ] = all_of(
        call,
        [
            part_of(binding, "session_id"),
            part_of(entry, "session_id"),
            part_of(source, "platform.value"),
            part_of(source, "chat_id"),
            part_of(source, "user_id"),
            part_of(entry, "session_key"),
            part_of(binding, "storage_source"),
            key,
        ],
    )
    .await?;
    let row = store.make("sessions.get", [id]).await?;
    let row = row.ok_or_else(conflict)?;
    let [row_kind, row_key, row_chat, row_user] = all_of(
        call,
        ["source", "session_key", "chat_id", "user_id"].map(|name| part_of(&row, name)),
    )
    .await?;
    let is_right = [&its_id, &entry_id, &chat, &row_chat]
        .iter()
        .all(|other| **other == id)
        && app == API
        && row_kind == source_kind
        && equal(&row_key, &entry_key)
        && equal(&row_user, &user)
        && equal(&entry_key, &real_key);
    if !is_right {
        return Err(conflict());
    }
    if source_kind == ROOM {
        let identity: Value = binding.field("room_identity").await?;
        let generation: Value = binding.field("room_generation").await?;
        let title: Value = row.field("title").await?;
        let room = members(&identity).and_then(|parts| parts.get(1));
        let room = room.map(|room| format!("Group: {}", str_of(room)));
        let is_right = room_chat(&identity, &generation).as_deref() == Some(id)
            && room.is_some_and(|room| title == room.as_str())
            && is_set(&row, "hidden").await?;
        if !is_right {
            return Err(conflict());
        }
    }
    Ok(())
}

/// Gives the chat its place in the list of the open chats. Only a chat that Hermes made to repair the place gives it
/// back.
async fn take_place(
    call: &Call,
    saved: &Live<'_>,
    runner: &Live<'_>,
    entry: &Live<'_>,
    id: &str,
    target: &Value,
) -> Result<(), HermesError> {
    let store = runner.part("session_store").await?;
    let text = later(entry, "to_dict", json!([]), json!({}));
    let text: String = ask(call, "json:dumps", json!([text])).await?;
    store.call::<Value>("_ensure_loaded", ()).await?;
    let key: Value = entry.field("session_key").await?;
    let holder = async || -> Result<Option<Value>, HermesError> {
        match store.make("_entries.get", [&key]).await? {
            Some(current) => current.field("session_id").await.map(Some),
            None => Ok(None),
        }
    };
    let publish = async || {
        let args = json!([entry, text]);
        store.call::<Value>("_publish_route_locked", args).await
    };
    loop {
        let look = async {
            let holder = holder().await?;
            if holder.is_none() {
                publish().await?;
            }
            Ok(holder.filter(|holder| holder != target))
        };
        let Some(other) = store.hold("_lock", look).await? else {
            return Ok(());
        };
        // The storage can be slow, so the lock is open while the gateway reads it. Then the place can have changed.
        let family = later(saved, "lineage.lineage", json!([id]), json!({}));
        let Truth(is_family) = ask(call, "operator:contains", json!([family, other])).await?;
        let may_take = is_family || {
            let args = json!([saved, id, other]);
            ask::<Truth>(call, chats!("_heal_replacement"), args)
                .await?
                .0
        };
        let take = async {
            let holder = holder().await?;
            if holder.as_ref() == Some(target) {
                return Ok(true);
            }
            if holder.as_ref() != Some(&other) {
                return Ok(false);
            }
            if !may_take {
                return Err(conflict());
            }
            publish().await?;
            Ok(true)
        };
        if store.hold("_lock", take).await? {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::room_chat;

    /// The results come from `room_session_id` of Hermes.
    #[test]
    fn each_agent_of_a_room_has_its_own_chat() {
        let identity = json!(["home", "room", "member", "default"]);
        for (generation, id) in [
            (0, "room_7e25a8e61c431704b24781c45e2e38d0"),
            (2, "room_20684ecd71f1ea91a2c0b18e6758a795"),
        ] {
            assert_eq!(room_chat(&identity, &json!(generation)).unwrap(), id);
        }
    }
}
