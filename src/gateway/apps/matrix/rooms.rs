//! The rooms of the bot: what a room is, who is in it, and the invitations to new ones.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, send::id};
use crate::gateway::{
    apps::things::fields,
    commands::{
        function,
        loose::{Float, dict},
        step::{Step, except, read},
    },
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.get_chat_info",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let room = me
                    .part_of("_resolve_room_identity", [me.given("chat_id")])
                    .await?;
                let Tuple {
                    items: (name, kind),
                } = read::<Tuple<(Value, String)>>(&room, &["display_name", "chat_type"]).await?;
                let kind = if kind == "dm" { "dm" } else { "group" };
                Step::Ok(json!({"name": name, "type": kind}))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._state_event_value",
        |call| {
            let key: String = call.get("key")?;
            value_of(Live::optional(&call, "event").as_ref(), &key).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._get_room_member_count",
        |call| {
            let room: Value = call.get("room_id")?;
            count(&Live::argument(&call, "self"), &room).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._get_room_state_value",
        |call| {
            let (room, kind, key): (Value, String, String) = (
                call.get("room_id")?,
                call.get("event_type")?,
                call.get("key")?,
            );
            state(&Live::argument(&call, "self"), &room, &kind, &key).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._invalidate_room_identities",
        |call| {
            let room: Value = call.get("room_id")?;
            forget(&Live::argument(&call, "self"), &room).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._resolve_room_identity",
        |call| {
            let (room, is_new): (String, bool) = (call.get("room_id")?, call.get("force_refresh")?);
            let me = Live::argument(&call, "self");
            about(&me, &room, is_new).await.map(|room| json!(room))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._is_dm_room",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let room = me
                    .part_of("_resolve_room_identity", [me.given("room_id")])
                    .await?;
                Step::Ok(room.field::<Value>("chat_type").await? == "dm")
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._fetch_m_direct",
        |call| {
            let (is_told, needs_a_dictionary): (bool, bool) =
                (call.get("log_failure")?, call.get("require_dict")?);
            let me = Live::argument(&call, "self");
            direct_chats(&me, is_told, needs_a_dictionary)
                .await
                .map(|chats| json!(chats))
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._refresh_dm_cache",
        |call| { refresh(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._record_dm_room",
        |call| {
            let (room, person): (String, String) = (call.get("room_id")?, call.get("inviter")?);
            remember_direct_chat(&Live::argument(&call, "self"), &room, &person).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._join_room_by_id",
        |call| {
            let room: String = call.get("room_id")?;
            join(&Live::argument(&call, "self"), &room).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._on_invite",
        |call| {
            invited(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "event"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._schedule_pending_invite_joins",
        |call| { join_the_rest(&Live::argument(&call, "self")).await }
    )
    .keeps(&["sync_data"]),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._extract_invite_dm_signal",
        |call| {
            let room: Value = call.get("invited_room")?;
            let me = Live::argument(&call, "self");
            async {
                let own: Value = me.field("_user_id").await?;
                let (is_direct, person) = invitation(&own, &room);
                Step::Ok(json!({"$tuple": [is_direct, person]}))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._get_display_name",
        |call| {
            let (room, user): (Value, String) = (call.get("room_id")?, call.get("user_id")?);
            name_of(&Live::argument(&call, "self"), &room, &user).await
        }
    ),
];

/// A field of an event about a room. It is in the event itself or in its content.
async fn value_of(event: Option<&Live<'_>>, key: &str) -> Step<Option<String>> {
    let Some(event) = event else {
        return Ok(None);
    };
    let read = async |thing: &Live<'_>, key: &str| -> Step<Option<Value>> {
        if thing.is_one_of(&["builtins:dict"]).await? {
            thing.call("get", [key]).await.map(Some)
        } else {
            thing.known_field(key).await
        }
    };
    if let Some(value) = read(event, key).await?.filter(is_true) {
        return Ok(Some(str_of(&value)));
    }
    let content = if event.is_one_of(&["builtins:dict"]).await? {
        event.make("get", ["content"]).await?
    } else {
        event.child("content").await?
    };
    let Some(content) = content else {
        return Ok(None);
    };
    let value = read(&content, key).await?.filter(is_true);
    Ok(value.as_ref().map(str_of))
}

/// The number of people in a room, or `None` when nobody knows it.
async fn count(me: &Live<'_>, room: &Value) -> Step<Option<usize>> {
    let Some(client) = me.child("_client").await? else {
        return Ok(None);
    };
    let kept = async {
        let Some(store) = client.child("state_store").await? else {
            return Ok(None);
        };
        if !store.is_true().await? {
            return Ok(None);
        }
        match store.make("get_members", [room]).await? {
            Some(people) => people.length().await.map(Some),
            None => Ok(None),
        }
    };
    if let Ok(Some(count)) = except(kept.await)? {
        return Ok(Some(count));
    }
    let asked = async {
        if client.child("joined_members").await?.is_none() {
            return Ok(None);
        }
        let Some(answer) = client.make("joined_members", [room]).await? else {
            return Ok(None);
        };
        match answer.child("members").await? {
            Some(people) => people.length().await.map(Some),
            None => Ok(None),
        }
    };
    Ok(except(asked.await)?.ok().flatten())
}

/// A text about a room, such as its name.
async fn state(me: &Live<'_>, room: &Value, kind: &str, key: &str) -> Step<Option<String>> {
    if me.child("_client.get_state_event").await?.is_none() {
        return Ok(None);
    }
    let event = me
        .make("_client.get_state_event", (id("RoomID", room), kind))
        .await;
    let Ok(event) = except(event)? else {
        return Ok(None);
    };
    let value = value_of(event.as_ref(), key).await?.unwrap_or_default();
    let value = strip(&value);
    Ok((!value.is_empty()).then(|| value.to_owned()))
}

/// Forgets what the bot knows about one room, or about all rooms.
async fn forget(me: &Live<'_>, room: &Value) -> Step<()> {
    for table in ["_room_identities", "_room_identity_cached_at"] {
        if room.is_null() {
            me.call::<IgnoredAny>(&format!("{table}.clear"), ()).await?;
        } else {
            me.call::<IgnoredAny>(&format!("{table}.pop"), (room, Value::Null))
                .await?;
        }
    }
    Ok(())
}

/// What a room is. A room with one or two people is a direct chat, because a program gives such a room a name too.
async fn about<'a>(me: &Live<'a>, room: &str, is_new: bool) -> Step<Live<'a>> {
    let clock = async || {
        me.function::<Float>(&format!("{HERE}time.monotonic"), ())
            .await
    };
    if !is_new && let Some(known) = me.make("_room_identities.get", [room]).await? {
        let limit: Float = me.field("_room_identity_ttl_seconds").await?;
        if limit.0 <= 0.0 {
            return Ok(known);
        }
        let since: Float = me.call("_room_identity_cached_at.get", (room, 0.0)).await?;
        if clock().await?.0 - since.0 <= limit.0 {
            return Ok(known);
        }
    }
    let read = async |kind: &str, key: &str| {
        me.call::<Option<String>>("_get_room_state_value", (room, kind, key))
            .await
    };
    let name = read("m.room.name", "name").await?;
    let topic = read("m.room.topic", "topic").await?;
    let alias = read("m.room.canonical_alias", "alias").await?;
    let count: Option<i64> = me.call("_get_room_member_count", [room]).await?;
    let is_direct: Value = me.call("_dm_rooms.get", (room, false)).await?;
    let is_direct = is_true(&is_direct);
    let is_small = count.map(|count| count <= 2);
    let is_chat = is_small == Some(true) || (is_direct && name.is_none());
    let server = room
        .rsplit_once(':')
        .map(|(_, server)| strip(server))
        .filter(|server| !server.is_empty());
    let shown = name.as_deref().or(alias.as_deref()).unwrap_or(room);
    let known = me
        .other(&format!("{HERE}MatrixRoomIdentity"))
        .part_of_named(
            "",
            (),
            json!({
                "room_id": room, "room_name": name, "room_topic": topic, "canonical_alias": alias,
                "server_name": server, "joined_member_count": count, "is_direct_account_data": is_direct,
                "display_name": shown, "has_explicit_name": name.is_some(),
                "chat_type": if is_chat { "dm" } else { "room" },
                "conflict": is_direct && name.is_some() && is_small != Some(true),
            }),
        )
        .await?;
    let most: usize = me.field("_room_identity_cache_max").await?;
    if me.given("self._room_identities").length().await? >= most {
        let times = me.part("_room_identity_cached_at").await?;
        let named = json!({"key": times.child("get").await?, "default": null});
        let oldest: Value = me
            .other("builtins:min")
            .call_named("", [&times], named)
            .await?;
        if is_true(&oldest) {
            me.call::<IgnoredAny>("_invalidate_room_identities", [oldest])
                .await?;
        }
    }
    me.put("_room_identities", room, &known).await?;
    let now = me
        .other(&format!("{HERE}time.monotonic"))
        .part_of("", ())
        .await?;
    me.put("_room_identity_cached_at", room, now).await?;
    Ok(known)
}

/// The direct chats of the account: a list of rooms for each person.
async fn direct_chats<'a>(
    me: &Live<'a>,
    is_told: bool,
    needs_a_dictionary: bool,
) -> Step<Option<Live<'a>>> {
    let answer = me.make("_client.get_account_data", ["m.direct"]).await;
    let answer = match except(answer)? {
        Ok(answer) => answer,
        Err(error) => {
            if is_told {
                tracing::debug!(
                    "Matrix: get_account_data('m.direct') failed: {}",
                    error.text()
                );
            }
            return Ok(None);
        }
    };
    let Some(answer) = answer else {
        return Ok(None);
    };
    if let Some(content) = answer.child("content").await?
        && (!needs_a_dictionary || content.is_one_of(&["builtins:dict"]).await?)
    {
        return Ok(Some(content));
    }
    let is_dictionary = answer.is_one_of(&["builtins:dict"]).await?;
    Ok(is_dictionary.then_some(answer))
}

/// Reads again which rooms are direct chats.
async fn refresh(me: &Live<'_>) -> Step<()> {
    if !me
        .function::<bool>("builtins:bool", [me.given("self._client")])
        .await?
    {
        return Ok(());
    }
    let named = json!({"log_failure": true});
    let Some(chats) = me.make_named("_fetch_m_direct", (), named).await? else {
        return Ok(());
    };
    let lists: Vec<Value> = me
        .function("builtins:list", [chats.part_of("values", ()).await?])
        .await?;
    let direct: Vec<&str> = lists
        .iter()
        .filter_map(Value::as_array)
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let joined: Vec<String> = me
        .function("builtins:list", [me.given("self._joined_rooms")])
        .await?;
    let rooms: Map<String, Value> = joined
        .into_iter()
        .map(|room| {
            let is_direct = direct.contains(&room.as_str());
            (room, is_direct.into())
        })
        .collect();
    me.set("_dm_rooms", rooms).await?;
    me.call::<IgnoredAny>("_invalidate_room_identities", ())
        .await
        .map(|_| ())
}

/// Writes in the account that a room is a direct chat with a person.
async fn remember_direct_chat(me: &Live<'_>, room: &str, person: &str) -> Step<()> {
    if !me
        .function::<bool>("builtins:bool", [me.given("self._client")])
        .await?
    {
        return Ok(());
    }
    let named = json!({"require_dict": true});
    let chats = me.make_named("_fetch_m_direct", (), named).await?;
    let mut chats: Map<String, Value> = match chats {
        Some(chats) => chats.field("").await?,
        None => Map::new(),
    };
    let rooms = chats.get(person).and_then(Value::as_array);
    let mut rooms = rooms.cloned().unwrap_or_default();
    if !rooms.iter().any(|known| known == room) {
        rooms.push(room.into());
        chats.insert(person.to_owned(), rooms.into());
        let saved = me
            .call::<IgnoredAny>("_client.set_account_data", ("m.direct", chats))
            .await;
        match except(saved)? {
            Ok(_) => tracing::info!("Matrix: recorded {room} as DM room (inviter={person})"),
            Err(error) => {
                tracing::warn!("Matrix: failed to update m.direct: {}", error.text());
            }
        }
    }
    me.put("_dm_rooms", room, true).await?;
    me.call::<IgnoredAny>("_invalidate_room_identities", [room])
        .await
        .map(|_| ())
}

async fn is_joined(me: &Live<'_>, room: &str) -> Step<bool> {
    me.call("_joined_rooms.__contains__", [room]).await
}

/// Enters a room.
async fn join(me: &Live<'_>, room: &str) -> Step<bool> {
    if room.is_empty() || is_joined(me, room).await? {
        return Ok(!room.is_empty());
    }
    let number = id("RoomID", &room.into());
    let work = async {
        me.call::<IgnoredAny>("_client.join_room", [&number])
            .await?;
        me.call::<IgnoredAny>("_joined_rooms.add", [room]).await?;
        me.call::<IgnoredAny>("_invalidate_room_identities", [room])
            .await?;
        tracing::info!("Matrix: joined {room}");
        me.call::<IgnoredAny>("_refresh_dm_cache", ()).await
    };
    let Err(error) = except(work.await)? else {
        return Ok(true);
    };
    let problem = error.text();
    tracing::warn!("Matrix: error joining {room}: {problem}");
    // Without this the bot tries to enter a dead room after each start. Another error can be over soon.
    let problem = problem.to_lowercase();
    if problem.contains("no servers") || problem.contains("room not found") {
        let left = me.call::<IgnoredAny>("_client.leave_room", [number]).await;
        if except(left)?.is_ok() {
            tracing::info!("Matrix: declined dead invite to {room}");
        }
    }
    Ok(false)
}

/// A person invites the bot to a room. Only a person who may use the bot can do that.
async fn invited(me: &Live<'_>, event: &Live<'_>) -> Step<()> {
    let about = fields(event, &["room_id", "sender"]).await?;
    let read = |value: &Value| {
        if value.is_null() {
            String::new()
        } else {
            str_of(value)
        }
    };
    let (room, person) = (read(&about[0]), read(&about[1]));
    let is_direct = event
        .known_field::<Value>("content.is_direct")
        .await?
        .is_some_and(|is_direct| is_true(&is_direct));
    let is_ready: bool = me
        .function(&format!("{HERE}authorization_ready"), [me])
        .await?;
    if !is_ready || !me.call("_is_authorized_user", (&person, &room)).await? {
        tracing::warn!("Matrix: rejecting invite to {room} from unauthorized user {person}");
        return Ok(());
    }
    let shown = if is_direct { "True" } else { "False" };
    tracing::info!("Matrix: invited to {room} — joining (is_direct={shown})");
    let named = json!({"is_direct": is_direct && !person.is_empty(), "inviter": person});
    me.call_named::<IgnoredAny>("_schedule_invite_join", [room], named)
        .await
        .map(|_| ())
}

/// Whether an invitation is for a direct chat, and who sent it.
fn invitation(own: &Value, room: &Value) -> (bool, String) {
    let nothing = (false, String::new());
    if !is_true(own) {
        return nothing;
    }
    let events = room["invite_state"]["events"].as_array();
    let found = events.into_iter().flatten().find(|event| {
        event["type"] == "m.room.member"
            && event["state_key"] == *own
            && event["content"]["membership"] == "invite"
    });
    let Some(event) = found else {
        return nothing;
    };
    let is_direct = is_true(&event["content"]["is_direct"]);
    let person = event.get("sender").map_or_default(str_of);
    (is_direct, person)
}

/// Enters the rooms whose invitation is still open, for example one that came while the bot was off.
async fn join_the_rest(me: &Live<'_>) -> Step<()> {
    let data = me.given("sync_data");
    if !data.is_one_of(&["builtins:dict"]).await? {
        return Ok(());
    }
    let rooms = data.part_of("get", ("rooms", json!({}))).await?;
    let rooms: Value = rooms.call("get", ("invite", json!({}))).await?;
    let Some(rooms) = dict(&rooms).filter(|rooms| !rooms.is_empty()) else {
        return Ok(());
    };
    let own: Value = me.field("_user_id").await?;
    for (room, about) in rooms {
        if is_joined(me, room).await? {
            continue;
        }
        let (is_direct, person) = invitation(&own, about);
        if !me
            .call::<bool>("_is_authorized_user", (&person, room))
            .await?
        {
            tracing::warn!("Matrix: rejecting invite to {room} from unauthorized user {person}");
            continue;
        }
        let shown = if is_direct { "True" } else { "False" };
        tracing::info!("Matrix: reconciling pending invite for {room} (is_direct={shown})");
        let named = json!({"is_direct": is_direct, "inviter": person});
        me.call_named::<IgnoredAny>("_schedule_invite_join", [room], named)
            .await?;
    }
    Ok(())
}

/// The name of a person in a room. Without one it is the first part of the id.
async fn name_of(me: &Live<'_>, room: &Value, user: &str) -> Step<Value> {
    let read = async {
        let Some(store) = me.child("_client.state_store").await? else {
            return Ok(None);
        };
        match store.make("get_member", (room, user)).await? {
            Some(person) => person.known_field::<Value>("displayname").await,
            None => Ok(None),
        }
    };
    if let Ok(Some(name)) = except(read.await)?
        && is_true(&name)
    {
        return Ok(name);
    }
    let short = user
        .strip_prefix('@')
        .and_then(|user| user.split_once(':'))
        .map(|(name, _)| name);
    Ok(short.unwrap_or(user).into())
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::invitation;

    #[test]
    fn an_invitation_names_its_sender() {
        let event = |key: &str| {
            json!({
                "type": "m.room.member", "state_key": key, "sender": "@anna:example.org",
                "content": {"membership": "invite", "is_direct": true},
            })
        };
        let room = |key: &str| json!({"invite_state": {"events": [event(key)]}});
        let own = json!("@bot:example.org");
        assert_eq!(
            invitation(&own, &room("@bot:example.org")),
            (true, "@anna:example.org".to_owned())
        );
        for (own, room) in [
            (&own, room("@ben:example.org")),
            (&json!(""), room("")),
            (&own, json!([])),
        ] {
            assert_eq!(invitation(own, &room), (false, String::new()));
        }
    }
}
