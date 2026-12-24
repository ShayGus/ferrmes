//! A message comes in: who sent it, how old it is, and whether the bot takes it.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, mentions, order::Coming, settings::variable, words::time_of};
use crate::gateway::{
    apps::things::fields,
    commands::{
        function,
        step::{Step, except, read},
    },
    python::{str_of, strip},
    rules::{Rule, live::Live, values::Tuple},
};

/// A message that is older than this many seconds before the start of the bot is not for the bot.
const GRACE: f64 = 5.0;

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._on_room_message",
        |call| {
            let coming = Coming::new(call.number());
            let (me, event) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "event"),
            );
            received(&me, &event, &coming).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._is_duplicate_event",
        |call| {
            let event: Value = call.get("event_id")?;
            is_known(&Live::argument(&call, "self"), &event).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._is_allowed_matrix_room_event",
        |call| {
            let room: String = call.get("room_id")?;
            is_allowed_room(&Live::argument(&call, "self"), &room).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._reset_clock_skew_detector",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                me.set("_late_grace_drops", 0).await?;
                me.set("_late_grace_skew", 0.0).await?;
                me.set("_clock_skew_warned", false).await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._note_late_grace_drop",
        |call| {
            let time: f64 = call.get("event_ts")?;
            look_at_the_clock(&Live::argument(&call, "self"), time).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._is_authorized_user",
        |call| {
            let user: Value = call.get("user_id")?;
            is_allowed(&Live::argument(&call, "self"), &user).await
        }
    ),
];

/// Whether the bot has seen an event. If not, it remembers the event now, and forgets the oldest one.
async fn is_known(me: &Live<'_>, event: &Value) -> Step<bool> {
    if event.is_null() || event == "" {
        return Ok(false);
    }
    if me
        .call("_processed_events_set.__contains__", [event])
        .await?
    {
        return Ok(true);
    }
    let known = me.part("_processed_events").await?;
    let most: Option<usize> = known.known_field("maxlen").await?;
    if most == Some(known.length().await?) {
        let oldest: Value = known.value(0).await?;
        me.call::<IgnoredAny>("_processed_events_set.discard", [oldest])
            .await?;
    }
    known.call::<IgnoredAny>("append", [event]).await?;
    me.call::<IgnoredAny>("_processed_events_set.add", [event])
        .await?;
    Ok(false)
}

/// Whether the owner lets the bot work in this room. A direct chat always counts.
async fn is_allowed_room(me: &Live<'_>, room: &str) -> Step<bool> {
    let allowed = me.part("_allowed_room_ids").await?;
    if !allowed.is_true().await? || allowed.call("__contains__", [room]).await? {
        return Ok(true);
    }
    let is_chat = me.call::<bool>("_is_dm_room", [room]).await;
    Ok(except(is_chat)?.unwrap_or_else(|error| {
        tracing::debug!(
            "Matrix: could not resolve room identity for allowlist check in {room}: {}",
            error.text()
        );
        false
    }))
}

/// Whether a person may use the bot. The gateway decides it, and without a gateway the list of the start does.
async fn is_allowed(me: &Live<'_>, user: &Value) -> Step<bool> {
    if me.child("_authorization_check").await?.is_some() {
        let named = json!({"chat_id": me.given("room_id")});
        let answer: Value = me
            .call_named("_is_sender_authorized", [user], named)
            .await?;
        return Ok(answer == true);
    }
    let all = str_of(&variable(me, "GATEWAY_ALLOW_ALL_USERS", "").await?);
    if ["true", "1", "yes"].contains(&strip(&all).to_lowercase().as_str()) {
        return Ok(true);
    }
    me.call("_allowed_user_ids.__contains__", [user]).await
}

/// Finds a clock that goes wrong. If the clock of the computer is ahead of the real time, each new message looks older
/// than the start of the bot, and the bot never answers.
async fn look_at_the_clock(me: &Live<'_>, time: f64) -> Step<()> {
    const NAMES: [&str; 4] = [
        "_clock_skew_warned",
        "_startup_ts",
        "_late_grace_drops",
        "_late_grace_skew",
    ];
    let Tuple {
        items: (is_told, start, count, usual),
    } = read::<Tuple<(bool, f64, i64, f64)>>(me, &NAMES).await?;
    if is_told {
        return Ok(());
    }
    let now: f64 = me.function(&format!("{HERE}time.time"), ()).await?;
    let age = start - time;
    if now - start <= 30.0 || age <= 5.0 || age >= 86_400.0 {
        return Ok(());
    }
    // Old messages of a new room have many ages. A wrong clock gives nearly the same age each time.
    let is_same = count != 0 && (age - usual).abs() < 60.0;
    let count = if is_same { count + 1 } else { 1 };
    if !is_same {
        me.set("_late_grace_skew", age).await?;
    }
    me.set("_late_grace_drops", count).await?;
    if count >= 3 {
        tracing::warn!(
            "Matrix: dropped {count} consecutive live events as 'too old' more than 30s after startup (skew ≈ \
             {age:.0}s). The host system clock is likely set ahead of real time, which causes the startup grace \
             filter to silently discard every incoming message. Run `timedatectl set-ntp true` (or sync NTP) and \
             restart the bot."
        );
        me.set("_clock_skew_warned", true).await?;
    }
    Ok(())
}

/// Whether the owner wants no messages of this sender.
async fn is_ignored(me: &Live<'_>, sender: &str) -> Step<bool> {
    let patterns = me.given("self._ignored_user_patterns");
    for index in 0..patterns.length().await? {
        if let Some(pattern) = patterns.item(index).await?
            && pattern.make("search", [sender]).await?.is_some()
        {
            return Ok(true);
        }
    }
    Ok(false)
}

async fn received(me: &Live<'_>, event: &Live<'_>, coming: &Coming) -> Step<()> {
    let about = fields(event, &["room_id", "sender", "event_id"]).await?;
    let read = |value: &Value| {
        if value.is_null() {
            String::new()
        } else {
            str_of(value)
        }
    };
    let (room, sender, id) = (read(&about[0]), read(&about[1]), read(&about[2]));
    coming.is(&id);
    tracing::debug!("Matrix: callback fired — event {id} from {sender} in {room}");
    if mentions::own_id(me).await?.is(&sender) {
        return Ok(());
    }
    if mentions::is_a_bridge(&sender) {
        tracing::debug!("Matrix: ignoring system/bridge sender {sender} in {room}");
        return Ok(());
    }
    if is_ignored(me, &sender).await? {
        tracing::debug!(
            "Matrix: ignoring sender {sender} in {room} due to configured ignore pattern"
        );
        return Ok(());
    }
    if !me
        .call::<bool>("_is_allowed_matrix_room_event", [&room])
        .await?
    {
        tracing::info!("Matrix: ignoring message from unauthorized room {room}");
        return Ok(());
    }
    if me.call("_is_duplicate_event", [&id]).await? {
        return Ok(());
    }
    let time = time_of(event).await?;
    let is_wanted: bool = me.call("_catch_up.take_exemption", [&id]).await?;
    if !is_wanted {
        let start: f64 = me.field("_startup_ts").await?;
        if time != 0.0 && time < start - GRACE {
            me.call::<IgnoredAny>("_catch_up.count_skip", [start - time])
                .await?;
            return me
                .call::<IgnoredAny>("_note_late_grace_drop", [time])
                .await
                .map(|_| ());
        }
        // The first new message ends the time for old encrypted ones.
        me.call::<IgnoredAny>("_catch_up.flush_backlog", ()).await?;
    }
    let Some(content) = event.child("content").await? else {
        return Ok(());
    };
    let (content, kind) = content_of(&content).await?;
    let relation = content
        .get("m.relates_to")
        .cloned()
        .unwrap_or_else(|| json!({}));
    if relation
        .get("rel_type")
        .is_some_and(|kind| kind == "m.replace")
    {
        return Ok(());
    }
    // Bots write `m.notice`. An answer to it could be a talk of two bots without an end.
    if kind == "m.notice" && !me.field::<bool>("_process_notices").await? {
        return Ok(());
    }
    match kind.as_str() {
        "m.image" | "m.audio" | "m.video" | "m.file" => {
            let args = (room, sender, id, time, content, relation, kind);
            me.call::<IgnoredAny>("_handle_media_message", args).await?;
        }
        "m.text" | "m.notice" => {
            let args = (room, sender, id, time, content, relation);
            me.call::<IgnoredAny>("_handle_text_message", args).await?;
        }
        _ => {}
    }
    Ok(())
}

/// The content of an event as a dictionary, and its kind.
async fn content_of(content: &Live<'_>) -> Step<(Value, String)> {
    if content.is_one_of(&["builtins:dict"]).await? {
        let content: Value = content.field("").await?;
        let kind = content.get("msgtype").map_or_default(str_of);
        return Ok((content, kind));
    }
    let kind = match content.child("msgtype").await? {
        Some(kind) => kind.function("builtins:str", [&kind]).await?,
        None => String::new(),
    };
    let content = if content.child("serialize").await?.is_some() {
        content.call("serialize", ()).await?
    } else {
        json!({})
    };
    Ok((content, kind))
}
