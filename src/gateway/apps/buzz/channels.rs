//! The channels that the bot reads, and what it remembers about each one.
//!
//! The memory of a channel is a dictionary of Python: its kind, the time of its last event, the ids of the events that the
//! bot knows, and the author and the start of the text of each one.

use chrono::Utc;
use serde_json::{Map, Value, json};

use super::{
    answers::{json_or, list, objects, problem},
    app,
    cursors::MOST_SEEN,
    events::{count, thread},
    fact,
    names::Me,
    orders::order,
    own,
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::{Step, except, log_error, new},
    python::{first_letters, is_true, str_of, strip},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::flow,
        values::{AnyText, Plain, Truth, Tuple},
    },
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("_poll_loop", |bot| ask_again(bot)),
    app!("_poll_channel", |bot, channel_id: String| async {
        ask(bot, &channel_id).await
    }),
    fact!(
        "BuzzAdapter._new_channel_state",
        |call, chat_type: Value| memory(&chat_type, 0, &[])
    ),
    app!(
        "_restore_channel_state",
        |bot, channel_id: String, chat_type: String| async {
            restore(bot, &channel_id, &chat_type).await
        }
    ),
    app!(
        "_seed_channel",
        |bot, channel_id: String, chat_type: String| async {
            begin(bot, &channel_id, &chat_type).await
        }
    ),
    app!("_discover_dms", |bot, seed: bool| async {
        discover(bot, seed).await
    }),
    app!(
        "_adopt_conversation",
        |bot, channel_id: String, seed: bool| async {
            if seed {
                bot.call_named::<Value>("_seed_channel", [&channel_id], json!({"chat_type": "dm"}))
                    .await?;
            } else if !restore(bot, &channel_id, "dm").await? {
                let memory = bot.part_of("_new_channel_state", ["dm"]).await?;
                bot.put("_channel_state", &channel_id, memory).await?;
            }
            Ok(())
        }
    ),
    app!("_handle_events", |bot, channel_id: String| async move {
        let (state, events) = (bot.given("state"), bot.given("events"));
        take_all(bot, &channel_id, &state, &events).await
    }),
    app!("_may_reclassify_as_dm", |bot, channel_id: String| async {
        let about: Option<Plain> = bot.call("_channel_meta.get", [channel_id]).await?;
        Ok(about.is_some_and(|about| looks_private(&about.0)))
    }),
    app!(
        "_is_direct_message_event",
        |bot, channel_id: String, event: Plain| async {
            is_private(bot, &Me::of(bot).await?, &channel_id, &event.0).await
        }
    ),
    app!(
        "_maybe_latch_dm",
        |bot, channel_id: String, event: Plain| async {
            make_private(
                bot,
                &Me::of(bot).await?,
                &channel_id,
                &bot.given("state"),
                &event.0,
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.buzz.adapter:BuzzAdapter._trim_seen",
        |call| async { forget(&Live::argument(call, "state")).await }
    ),
    app!(
        "_mark_seen",
        |bot, channel_id: String, event_id: String| async {
            note_seen(bot, &channel_id, &event_id).await
        }
    ),
    app!("_remember_event", |bot, event: Plain| async {
        note(&bot.given("state"), &event.0).await
    }),
    app!(
        "_remember_event_meta",
        |bot, channel_id: String, event_id: Value, pubkey: Value, content: Value| async {
            let event =
                json!({"id": event_id, "pubkey": pubkey, "content": text_of(Some(&content))});
            match memory_of(bot, &channel_id).await? {
                Some(state) => note(&state, &event).await,
                None => Ok(()),
            }
        }
    ),
    flow!(
        "plugins.platforms.buzz.adapter:BuzzAdapter._store_event_meta",
        |call, event_id: String, pubkey: String, snippet: AnyText| async {
            store(
                &Live::argument(call, "state"),
                &event_id,
                &pubkey,
                &snippet.0,
            )
            .await
        }
    ),
    flow!(
        "plugins.platforms.buzz.adapter:BuzzAdapter._lookup_event_meta",
        |call, event_id: Option<String>| async {
            let state = Live::argument(call, "state");
            Ok(about(&state, event_id.as_deref())
                .await?
                .map(|items| Tuple { items }))
        }
    ),
    app!(
        "_record_thread_root",
        |bot, event_id: String, event: Plain| async { note_thread(bot, &event_id, &event.0).await }
    ),
    app!("_resolve_reply_anchor", |bot, anchor: Value| async {
        start_of(bot, anchor).await
    }),
];

/// The most events that one order asks for.
pub(super) const MOST_EVENTS: usize = 50;
/// The most letters of a message that the bot remembers for an answer to it.
const LONGEST_START: usize = 500;

/// The memory of a channel.
fn memory(kind: &Value, last: i64, seen: &[Value]) -> Value {
    let seen: Vec<_> = seen
        .iter()
        .map(|id| Tuple {
            items: (id, Value::Null),
        })
        .collect();
    let ordered = |items: Value| new("collections:OrderedDict", [items], json!({}));
    json!({"chat_type": kind, "last_ts": last, "seen": ordered(json!(seen)), "event_meta": ordered(json!([]))})
}

/// The memory of a channel that the bot reads.
pub(super) async fn memory_of<'a>(bot: &Live<'a>, channel: &str) -> Step<Option<Live<'a>>> {
    bot.make("_channel_state.get", [channel]).await
}

async fn has(bot: &Live<'_>, field: &str, channel: &str) -> Step<bool> {
    let Truth(has) = bot
        .call(&format!("{field}.__contains__"), [channel])
        .await?;
    Ok(has)
}

/// Goes on where the last gateway stopped. Without that, everything that came since then would count as old.
async fn restore(bot: &Live<'_>, channel: &str, kind: &str) -> Step<bool> {
    let saved: Option<Plain> = bot
        .call("_restored_cursors.pop", (channel, Value::Null))
        .await?;
    let Some(Plain(saved)) = saved else {
        return Ok(false);
    };
    let known = saved.get("chat_type").filter(|kind| is_true(kind)).cloned();
    let seen = saved
        .get("seen")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let last = saved
        .get("last_ts")
        .and_then(Value::as_i64)
        .unwrap_or_default();
    bot.put(
        "_channel_state",
        channel,
        memory(&known.unwrap_or_else(|| json!(kind)), last, &seen),
    )
    .await?;
    Ok(true)
}

fn get_events(channel: &str) -> Value {
    json!([
        "messages",
        "get",
        "--channel",
        channel,
        "--limit",
        MOST_EVENTS.to_string()
    ])
}

/// Begins to read a channel. Its last events count as old. They only help with answers to them.
async fn begin(bot: &Live<'_>, channel: &str, kind: &str) -> Step<()> {
    if restore(bot, channel, kind).await? {
        return Ok(());
    }
    let state = bot.part_of("_new_channel_state", [kind]).await?;
    bot.put("_channel_state", channel, &state).await?;
    let printed = order(bot, get_events(channel)).await?;
    if printed.code != 0 {
        let problem = problem(bot, &printed.errors, printed.code, None).await?;
        tracing::warn!("Buzz: could not seed channel {channel} — {problem}");
        // With the time of now, the old messages of a channel that nobody can read at the moment stay old.
        return state.put("", "last_ts", Utc::now().timestamp()).await;
    }
    let me = Me::of(bot).await?;
    let events = json_or(bot, &printed.text, json!([])).await?;
    let (mut seen, mut last) = (Vec::new(), 0);
    for event in objects(&events) {
        if let Some(id) = event.get("id").filter(|id| is_true(id)) {
            seen.push(Tuple {
                items: (str_of(id), Value::Null),
            });
        }
        last = last.max(time_of(event)?);
        note(&state, event).await?;
        make_private(bot, &me, channel, &state, event).await?;
    }
    state
        .part_of("get", ["seen"])
        .await?
        .call::<Value>("update", [seen])
        .await?;
    state.put("", "last_ts", last).await?;
    forget(&state).await
}

/// `int(event.get("created_at") or 0)`.
pub(super) fn time_of(event: &Value) -> Step<i64> {
    let wrong = || HermesError::new("builtins:ValueError", "the time of the event is no number");
    count(event, "created_at").ok_or_else(wrong)
}

/// Looks for private chats and for new channels. The list of private chats is empty on some servers, but there the list
/// of channels has them with the name `DM` and without a description. Any other channel stays a channel.
async fn discover(bot: &Live<'_>, is_start: bool) -> Step<()> {
    let printed = order(bot, json!(["dms", "list"])).await?;
    let chats = if printed.code == 0 {
        json_or(bot, &printed.text, json!([])).await?
    } else {
        Value::Null
    };
    for chat in objects(&chats) {
        let id = text_of(chat.get("dm_id"));
        if !id.is_empty()
            && !has(bot, "_channel_state", &id).await?
            && !has(bot, "_restricted_channels", &id).await?
        {
            bot.call::<Value>("_adopt_conversation", (&id, is_start))
                .await?;
            bot.call::<Value>("_channel_names.setdefault", (&id, "DM"))
                .await?;
        }
    }
    let printed = order(bot, json!(["channels", "list"])).await?;
    if printed.code != 0 {
        return Ok(());
    }
    let channels = json_or(bot, &printed.text, json!([])).await?;
    for channel in objects(&channels) {
        let id = text_of(channel.get("channel_id"));
        if id.is_empty() {
            continue;
        }
        bot.put("_channel_meta", &id, Plain(channel.clone()))
            .await?;
        let name = Some(text_of(channel.get("name"))).filter(|name| !name.is_empty());
        let name = name.unwrap_or_else(|| id.clone());
        let name: Value = bot.call("_channel_names.setdefault", (&id, name)).await?;
        if has(bot, "_restricted_channels", &id).await? {
            continue;
        }
        let state = memory_of(bot, &id).await?;
        if looks_private(channel) {
            match state {
                Some(state) => state.put("", "chat_type", "dm").await?,
                None => bot.call("_adopt_conversation", (&id, is_start)).await?,
            }
        } else if state.is_none() && !is_start && !is_true(&bot.field("channels").await?) {
            // Somebody added the bot to a channel. Its old messages are not for the bot.
            bot.call_named::<Value>("_seed_channel", [&id], json!({"chat_type": "group"}))
                .await?;
            tracing::info!(
                "Buzz: adopted newly joined channel {id} ({})",
                str_of(&name)
            );
        }
    }
    Ok(())
}

/// Asks for the news of each channel, again and again.
async fn ask_again(bot: &Live<'_>) -> Step<()> {
    loop {
        let wait: Value = bot.field("poll_interval").await?;
        own(bot, "asyncio.sleep").call::<Value>("", [wait]).await?;
        let round = bot.field::<i64>("_poll_count").await? + 1;
        bot.set("_poll_count", round).await?;
        let work = async {
            let rounds: i64 = own(bot, "_DM_DISCOVERY_EVERY").field("").await?;
            if round % rounds.max(1) == 0 {
                bot.call_named::<Value>("_discover_dms", (), json!({"seed": false}))
                    .await?;
            }
            for channel in channels(bot).await? {
                bot.call::<Value>("_poll_channel", [channel]).await?;
            }
            Ok::<_, HermesError>(())
        };
        if let Err(error) = except(work.await)? {
            log_error(
                bot,
                super::MODULE,
                "warning",
                "Buzz: poll sweep failed",
                &error,
            )
            .await?;
        }
    }
}

/// The ids of the channels that the bot reads.
pub(super) async fn channels(bot: &Live<'_>) -> Step<Vec<String>> {
    let all = bot.child("_channel_state").await?;
    bot.function("builtins:list", [all]).await
}

async fn ask(bot: &Live<'_>, channel: &str) -> Step<()> {
    let Some(state) = memory_of(bot, channel).await? else {
        return Ok(());
    };
    let mut args = get_events(channel);
    let last: Value = state.call("__getitem__", ["last_ts"]).await?;
    if let Some(args) = args.as_array_mut().filter(|_| is_true(&last)) {
        // Events of the same second come again. The bot knows their ids.
        args.extend([json!("--since"), json!(str_of(&last))]);
    }
    let printed = order(bot, args).await?;
    if printed.code != 0 {
        let problem = problem(bot, &printed.errors, printed.code, None).await?;
        tracing::debug!("Buzz: poll of channel {channel} failed — {problem}");
        return Ok(());
    }
    let events = list(bot, &printed.text).await?;
    bot.call::<Value>("_handle_events", (channel, state, events))
        .await?;
    Ok(())
}

/// Takes new events, and saves the place in the channel when it moved. An event that still waits for the agent holds the
/// place back, because a new start of the gateway would lose it.
async fn take_all(bot: &Live<'_>, channel: &str, state: &Live<'_>, events: &Live<'_>) -> Step<()> {
    let events = events.items().await?;
    if events.is_empty() {
        return Ok(());
    }
    let place = async || bot.call::<Value>("_cursor_mark", [state]).await;
    let before = place().await?;
    for event in events {
        bot.call::<Value>("_handle_event", (channel, state, event))
            .await?;
    }
    forget(state).await?;
    if place().await? == before {
        return Ok(());
    }
    let write = bot.part_of("_cursor_writer", ()).await?;
    let save = bot.other("gateway.session_ingress_burst:when_returned_inputs_durable");
    save.call("", (bot, write)).await
}

/// Whether the server shows a private chat like this.
fn looks_private(channel: &Value) -> bool {
    strip(&text_of(channel.get("name"))) == "DM"
        && strip(&text_of(channel.get("description"))).is_empty()
}

/// Whether an event shows that the channel is a private chat: it is for the bot, and its words do not call the bot.
async fn is_private(bot: &Live<'_>, me: &Me, channel: &str, event: &Value) -> Step<bool> {
    let from = text_of(event.get("pubkey")).to_lowercase();
    let text = event.get("content").and_then(Value::as_str);
    let is_direct = count(event, "kind") == Some(super::incoming::CHAT)
        && !from.is_empty()
        && from != me.id
        && me.has_tag(event)
        && text.is_some_and(|text| !me.is_in(text));
    Ok(is_direct
        && bot
            .call::<Truth>("_may_reclassify_as_dm", [channel])
            .await?
            .0)
}

/// Makes a channel private when an event shows that. It stays private.
pub(super) async fn make_private(
    bot: &Live<'_>,
    me: &Me,
    channel: &str,
    state: &Live<'_>,
    event: &Value,
) -> Step<()> {
    if !me.has_tag(event)
        || kind_of(state).await? == "dm"
        || !is_private(bot, me, channel, event).await?
    {
        return Ok(());
    }
    state.put("", "chat_type", "dm").await?;
    bot.call::<Value>("_channel_names.setdefault", (channel, "DM"))
        .await?;
    tracing::info!("Buzz: conversation {channel} reclassified as DM (message p-tagged to self)");
    Ok(())
}

/// The kind of the channel: `dm` or `group`.
pub(super) async fn kind_of(state: &Live<'_>) -> Step<String> {
    state.call("__getitem__", ["chat_type"]).await
}

/// Forgets the oldest events of a channel.
pub(super) async fn forget(state: &Live<'_>) -> Step<()> {
    if let Some(seen) = state.make("get", ["seen"]).await? {
        shorten(&seen, MOST_SEEN).await?;
    }
    match state.make("get", ["event_meta"]).await? {
        Some(about) if about.is_one_of(&["collections:OrderedDict"]).await? => {
            shorten(&about, MOST_SEEN).await
        }
        _ => Ok(()),
    }
}

async fn shorten(store: &Live<'_>, most: usize) -> Step<()> {
    for _ in most..store.length().await? {
        store
            .call_named::<Value>("popitem", (), json!({"last": false}))
            .await?;
    }
    Ok(())
}

/// Remembers the id of an event of the bot itself, so that it does not answer itself.
pub(super) async fn note_seen(bot: &Live<'_>, channel: &str, event: &str) -> Step<()> {
    let Some(state) = memory_of(bot, channel).await? else {
        return Ok(());
    };
    state
        .part_of("__getitem__", ["seen"])
        .await?
        .put("", event, Value::Null)
        .await?;
    forget(&state).await
}

/// Remembers who wrote an event and how its text begins. An answer to it needs that.
pub(super) async fn note(state: &Live<'_>, event: &Value) -> Step<()> {
    let id = text_of(event.get("id"));
    if id.is_empty() {
        return Ok(());
    }
    let text = event
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let from = text_of(event.get("pubkey")).to_lowercase();
    store(state, &id, &from, first_letters(text, LONGEST_START)).await
}

async fn store(state: &Live<'_>, id: &str, from: &str, text: &str) -> Step<()> {
    let empty = new("collections:OrderedDict", (), json!({}));
    let mut all = state.part_of("setdefault", ("event_meta", empty)).await?;
    if !all.is_one_of(&["collections:OrderedDict"]).await? {
        all = all
            .other("collections:OrderedDict")
            .part_of("", [&all])
            .await?;
        state.put("", "event_meta", &all).await?;
    }
    all.put(
        "",
        id,
        Tuple {
            items: (from, text),
        },
    )
    .await?;
    all.call::<Value>("move_to_end", [id]).await?;
    shorten(&all, MOST_SEEN).await
}

/// Who wrote an event and how its text begins.
pub(super) async fn about(state: &Live<'_>, id: Option<&str>) -> Step<Option<(String, String)>> {
    let Some(id) = id.filter(|id| !id.is_empty()) else {
        return Ok(None);
    };
    let Some(all) = state.make("get", ["event_meta"]).await? else {
        return Ok(None);
    };
    let entry: Value = all.call("get", [id]).await?;
    let entry = entry
        .get("$tuple")
        .and_then(Value::as_array)
        .map(Vec::as_slice);
    Ok(match entry {
        Some([from, text, ..]) => Some((text_of(Some(from)), text_of(Some(text)))),
        _ => None,
    })
}

/// Remembers in which thread an event is. So the answer of the bot goes into the same thread and not into a new one.
pub(super) async fn note_thread(bot: &Live<'_>, id: &str, event: &Value) -> Step<()> {
    if id.is_empty() {
        return Ok(());
    }
    let roots = bot.part("_thread_roots").await?;
    roots.put("", id, thread(event)).await?;
    roots.call::<Value>("move_to_end", [id]).await?;
    shorten(&roots, bot.field("_THREAD_ROOT_CACHE").await?).await
}

/// The first event of the thread of an event, or the event itself.
pub(super) async fn start_of(bot: &Live<'_>, event: Value) -> Step<Value> {
    if !is_true(&event) {
        return Ok(event);
    }
    let start: Value = bot.call("_thread_roots.get", [str_of(&event)]).await?;
    Ok(if is_true(&start) { start } else { event })
}

/// The names of the channels in the answer of the program, and what else it says about them.
pub(super) fn named(channels: &Value) -> (Map<String, Value>, Map<String, Value>) {
    let (mut names, mut about) = (Map::new(), Map::new());
    for channel in objects(channels) {
        let id = channel
            .get("channel_id")
            .filter(|id| is_true(id))
            .map(str_of);
        if let Some(id) = id {
            let name = Some(text_of(channel.get("name"))).filter(|name| !name.is_empty());
            names.insert(id.clone(), name.unwrap_or_else(|| id.clone()).into());
            about.insert(id, channel.clone());
        }
    }
    (names, about)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_private_chat_has_no_name_of_its_own() {
        assert!(looks_private(&json!({"name": " DM ", "description": null})));
        assert!(!looks_private(
            &json!({"name": "DM", "description": "for all"})
        ));
        assert!(!looks_private(&json!({"name": "dm"})));
    }

    #[test]
    fn a_channel_without_a_name_has_its_id() {
        let (names, about) = named(&json!([{"channel_id": "a", "name": ""}, {"name": "b"}, 7]));
        assert_eq!((json!(names), about.len()), (json!({"a": "a"}), 1));
    }
}
