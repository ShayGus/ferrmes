//! Signals of Slack that are no message: a person opens the chat with the bot, looks at a channel, adds a reaction, or
//! shares a file.

use serde_json::{Map, Value, json};

use super::{
    HERE, broken, event,
    inbound::{installed, workspace_in},
    state::{event_key, forget, keep_short},
    values::first,
};
use crate::gateway::{
    apps::text::{length, strip_end, text_of},
    commands::{
        function,
        loose::{dict, to_text},
        step::{Step, except},
    },
    python::{first_letters, is_true, str_of, words},
    rules::{
        Rule,
        live::Live,
        values::{Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._cache_agent_view_context",
        |call| {
            let seen: Value = call.get("metadata")?;
            keep_view(&Live::argument(&call, "self"), dict(&seen)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._agent_view_context_for_event",
        |call| {
            let (event, team, user): (Value, Value, Value) = (
                call.get("event")?,
                call.get("team_id")?,
                call.get("user_id")?,
            );
            view(&Live::argument(&call, "self"), dict(&event)?, &team, &user).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._agent_view_event_fields",
        |call| {
            let (event, body): (Value, Value) = (call.get("event")?, call.get("body")?);
            fields_of_view(&Live::argument(&call, "self"), &event, &body).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._extract_assistant_thread_metadata",
        |call| {
            let (event, body): (Value, Value) = (call.get("event")?, call.get("body")?);
            fields_of_thread(&Live::argument(&call, "self"), &event, &body).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._cache_assistant_thread_metadata",
        |call| {
            let seen: Value = call.get("metadata")?;
            keep_thread(&Live::argument(&call, "self"), dict(&seen)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._lookup_assistant_thread_metadata",
        |call| {
            let given = [
                ("channel_id", call.get("channel_id")?),
                ("thread_ts", call.get("thread_ts")?),
                ("team_id", call.get("team_id")?),
            ];
            known_thread(&Live::argument(&call, "self"), given).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._set_assistant_suggested_prompts",
        |call| {
            let (channel, team): (Value, Value) = (call.get("channel_id")?, call.get("team_id")?);
            suggest(
                &Live::argument(&call, "self"),
                &channel,
                &team,
                &call.get("thread_ts")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._set_assistant_thread_title",
        |call| {
            let thread: [Value; 3] = [
                call.get("team_id")?,
                call.get("channel_id")?,
                call.get("thread_ts")?,
            ];
            let title: Option<String> = call.get("title_source")?;
            name_thread(
                &Live::argument(&call, "self"),
                &thread,
                &title.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._seed_dm_session",
        |call| {
            let (seen, log): (Value, Tuple<Vec<Value>>) =
                (call.get("metadata")?, call.get("fail_log")?);
            open_chat(&Live::argument(&call, "self"), dict(&seen)?, &log.items).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_assistant_thread_lifecycle_event",
        |call| { thread_opened(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_app_context_changed",
        |call| {
            let me = Live::argument(&call, "self");
            let seen = me
                .call::<Value>(
                    "_agent_view_event_fields",
                    (me.given("event"), me.given("body")),
                )
                .await;
            async { me.call::<()>("_cache_agent_view_context", [seen?]).await }.await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_app_home_opened",
        |call| {
            let event: Value = call.get("event")?;
            bot_opened(&Live::argument(&call, "self"), dict(&event)?).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_slack_reaction",
        |call| {
            let event: Value = call.get("event")?;
            reaction(
                &Live::argument(&call, "self"),
                dict(&event)?,
                call.get("removed")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._synthetic_reaction_event",
        |call| {
            let (event, action): (Value, String) = (call.get("event")?, call.get("action")?);
            let (thread, team): (Value, Value) = (call.get("thread_ts")?, call.get("team_id")?);
            as_message(
                &Live::argument(&call, "self"),
                dict(&event)?,
                &action,
                thread,
                &team,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._reaction_thread_ts",
        |call| {
            let (channel, time): (Value, Value) = (call.get("channel_id")?, call.get("msg_ts")?);
            let (event, team): (Value, Value) = (call.get("event")?, call.get("team_id")?);
            let me = Live::argument(&call, "self");
            thread_of(
                &me,
                &channel,
                time,
                dict(&event)?,
                &team,
                call.get("explicit_allowlist")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._handle_slack_file_shared",
        |call| {
            let (event, body): (Value, Value) = (call.get("event")?, call.get("body")?);
            file(&Live::argument(&call, "self"), &event, &body).await
        }
    ),
];

const VIEW: [&str; 4] = ["channel_id", "context_channel_id", "team_id", "user_id"];

/// The first of these values that Python takes for true.
fn or<'a>(values: impl IntoIterator<Item = Option<&'a Value>>) -> Option<&'a Value> {
    values.into_iter().flatten().find(|value| is_true(value))
}

/// Remembers what a person looks at.
async fn keep_view(me: &Live<'_>, seen: &Map<String, Value>) -> Step<()> {
    let nothing = Value::from("");
    let of = |name: &str| seen.get(name).unwrap_or(&nothing);
    let key = event::view_key(of("team_id"), of("user_id"));
    if key.is_null() {
        return Ok(());
    }
    let is_there = match me.child("_agent_view_contexts").await? {
        Some(known) => known.is_one_of(&["builtins:dict"]).await?,
        None => false,
    };
    if !is_there {
        me.set("_agent_view_contexts", json!({})).await?;
    }
    let fields = seen
        .iter()
        .filter(|(name, value)| VIEW.contains(&name.as_str()) && is_true(value));
    let fields: Map<_, _> = fields
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    me.put("_agent_view_contexts", key, fields).await?;
    keep_short(me, "_agent_view_contexts", "_AGENT_VIEW_CONTEXTS_MAX").await
}

/// What a person looks at while they write.
async fn view(
    me: &Live<'_>,
    event: &Map<String, Value>,
    team: &Value,
    user: &Value,
) -> Step<Value> {
    let nothing = Value::Null;
    let mut channel = event::shown_channel(
        or([event.get("app_context"), event.get("context")]).unwrap_or(&nothing),
    );
    let key = event::view_key(team, user);
    if channel.is_empty()
        && !key.is_null()
        && let Some(known) = me.child("_agent_view_contexts").await?
        && known.is_one_of(&["builtins:dict"]).await?
    {
        let known: Value = known.call("get", (key, json!({}))).await?;
        channel = text_of(known.get("context_channel_id"));
    }
    Ok(json!({"context_channel_id": channel, "team_id": team, "user_id": user}))
}

async fn fields_of_view(me: &Live<'_>, whole: &Value, body: &Value) -> Step<Value> {
    let event = dict(whole).ok_or_else(broken)?;
    let nothing = Value::Null;
    let context = or([event.get("context"), event.get("app_context")]).unwrap_or(&nothing);
    let user = text_of(or([event.get("user"), event.get("user_id")]));
    let team = event::workspace(whole, body, &installed(me).await?);
    Ok(
        json!({"context_channel_id": event::shown_channel(context), "user_id": user, "team_id": team}),
    )
}

/// The thread that a person has opened with the bot.
async fn fields_of_thread(me: &Live<'_>, whole: &Value, body: &Value) -> Step<Value> {
    let event = dict(whole).ok_or_else(broken)?;
    let nothing = Map::new();
    let inner = |value: Option<&Value>| match value.filter(|value| is_true(value)) {
        Some(value) => dict(value).cloned().ok_or_else(broken),
        None => Ok(nothing.clone()),
    };
    let thread = inner(event.get("assistant_thread"))?;
    let context = or([
        thread.get("context"),
        event.get("app_context"),
        event.get("context"),
    ]);
    let seen = inner(context)?;
    let channel = or([
        thread.get("channel_id"),
        event.get("channel"),
        seen.get("channel_id"),
    ]);
    let time = or([
        thread.get("thread_ts"),
        event.get("thread_ts"),
        event.get("message_ts"),
    ]);
    let user = or([
        thread.get("user_id"),
        event.get("user"),
        seen.get("user_id"),
    ]);
    let mut team: Value = event::workspace(whole, body, &installed(me).await?).into();
    if !is_true(&team) {
        team = me
            .call("_team_in_install_set", [text_of(thread.get("team_id"))])
            .await?;
    }
    Ok(json!({
        "channel_id": text_of(channel), "thread_ts": text_of(time), "user_id": text_of(user),
        "team_id": text_of(Some(&team)), "context_channel_id": event::shown_channel(&seen.into()),
    }))
}

/// The key of a thread from its fields.
fn key_of(fields: &Map<String, Value>) -> Value {
    let of = |name: &str| fields.get(name).cloned().unwrap_or_else(|| "".into());
    event::thread_key(&[of("team_id"), of("channel_id"), of("thread_ts")])
}

/// The fields of `new` that have a value go over those of `old`.
fn over(mut old: Map<String, Value>, new: &Map<String, Value>) -> Map<String, Value> {
    old.extend(
        new.iter()
            .filter(|(_, value)| is_true(value))
            .map(|(name, value)| (name.clone(), value.clone())),
    );
    old
}

async fn keep_thread(me: &Live<'_>, seen: &Map<String, Value>) -> Step<()> {
    let key = key_of(seen);
    if key.is_null() {
        return Ok(());
    }
    let known: Map<String, Value> = me.call("_assistant_threads.get", (&key, json!({}))).await?;
    me.put("_assistant_threads", &key, over(known, seen))
        .await?;
    keep_short(me, "_assistant_threads", "_ASSISTANT_THREADS_MAX").await?;
    let (channel, team) = (
        text_of(seen.get("channel_id")),
        text_of(seen.get("team_id")),
    );
    if !channel.is_empty() && !team.is_empty() {
        me.call::<()>("_remember_channel_team", (channel, team))
            .await?;
    }
    Ok(())
}

/// What the bot knows of the thread of a message.
async fn known_thread(me: &Live<'_>, given: [(&str, Value); 3]) -> Step<Value> {
    let args = (me.given("event"), me.given("body"));
    let mut fields: Map<String, Value> =
        me.call("_extract_assistant_thread_metadata", args).await?;
    for (name, value) in given {
        if is_true(&value) && !fields.get(name).is_some_and(is_true) {
            fields.insert(
                name.to_owned(),
                if name == "team_id" {
                    to_text(&value).into()
                } else {
                    value
                },
            );
        }
    }
    let key = key_of(&fields);
    if key.is_null() {
        return Ok(fields.into());
    }
    let known: Map<String, Value> = me.call("_assistant_threads.get", (key, json!({}))).await?;
    Ok(if known.is_empty() {
        fields
    } else {
        over(known, &fields)
    }
    .into())
}

/// Shows a person some questions to begin with.
async fn suggest(me: &Live<'_>, channel: &Value, team: &Value, thread: &Value) -> Step<()> {
    if me.child("_app").await?.is_none() || !is_true(channel) {
        return Ok(());
    }
    let prompts: Tuple<(String, Vec<Value>)> = me.call("_assistant_suggested_prompts", ()).await?;
    let (title, prompts) = prompts.items;
    if prompts.is_empty() {
        return Ok(());
    }
    let mut named = json!({"channel_id": channel, "prompts": prompts});
    if !title.is_empty() {
        named["title"] = title.into();
    }
    if is_true(thread) {
        named["thread_ts"] = thread.clone();
    }
    let show = async {
        let client = me
            .part_of_named("_get_client", [channel], json!({"team_id": team}))
            .await?;
        client
            .make_named("assistant_threads_setSuggestedPrompts", (), named)
            .await
    };
    if let Err(error) = except(show.await)? {
        tracing::debug!(
            "[Slack] assistant.threads.setSuggestedPrompts failed: {}",
            error.text()
        );
    }
    Ok(())
}

/// The longest title of a thread.
const MOST: usize = 80;

/// Gives a thread in a private chat a title from its first message.
async fn name_thread(me: &Live<'_>, thread: &[Value; 3], source: &str) -> Step<()> {
    let [team, channel, time] = thread;
    if me.child("_app").await?.is_none()
        || !is_true(channel)
        || !is_true(time)
        || source.is_empty()
        || !me
            .call::<bool>("_assistant_thread_title_enabled", ())
            .await?
    {
        return Ok(());
    }
    let key = event::thread_key(thread);
    if me
        .call("_titled_assistant_threads.__contains__", [&key])
        .await?
    {
        return Ok(());
    }
    let title = words(source).collect::<Vec<_>>().join(" ");
    if title.is_empty() || title.starts_with('/') {
        return Ok(());
    }
    let title = if length(&title) > MOST {
        format!("{}...", strip_end(first_letters(&title, MOST - 3)))
    } else {
        title
    };
    let write = async {
        let client = me
            .part_of_named("_get_client", [channel], json!({"team_id": team}))
            .await?;
        let write = me
            .other(&format!("{HERE}_session_title_method"))
            .part_of("", [client])
            .await?;
        write
            .make_named(
                "",
                (),
                json!({"channel_id": channel, "thread_ts": time, "title": title}),
            )
            .await
    };
    if let Err(error) = except(write.await)? {
        tracing::debug!("[Slack] session title set failed: {}", error.text());
        return Ok(());
    }
    me.call::<()>("_titled_assistant_threads.add", [&key])
        .await?;
    let known = me.part("_titled_assistant_threads").await?;
    let most: usize = me.field("_TITLED_ASSISTANT_THREADS_MAX").await?;
    let count = known.length().await?;
    if count > most {
        forget(&known, count - most / 2, |key| key["$tuple"][2].clone()).await?;
    }
    Ok(())
}

/// Opens the chat of a private channel, before the person has written.
async fn open_chat(me: &Live<'_>, seen: &Map<String, Value>, log: &[Value]) -> Step<()> {
    let nothing = Value::from("");
    let of = |name: &str| seen.get(name).unwrap_or(&nothing);
    let (channel, user) = (of("channel_id"), of("user_id"));
    let Some(store) = me.child("_session_store").await? else {
        return Ok(());
    };
    if !store.is_true().await? || !is_true(channel) || !is_true(user) {
        return Ok(());
    }
    let team = text_of(seen.get("team_id"));
    let key = json!({"$tuple": [team, channel]});
    let name: Value = me.call("_channel_name_cache.get", (key, channel)).await?;
    let or_none = |name: &str| or([seen.get(name)]).cloned().unwrap_or_default();
    let named = json!({
        "chat_id": channel, "chat_name": name, "chat_type": "dm", "user_id": user, "thread_id": me.given("thread_ts"),
        "chat_topic": or_none("context_channel_id"), "scope_id": or_none("team_id"),
    });
    let source = me.make_named("build_source", (), named).await?;
    let open = store.part("get_or_create_session").await?;
    if except(
        me.function::<serde::de::IgnoredAny>("asyncio:to_thread", (open, source))
            .await,
    )?
    .is_err()
    {
        let mut parts = log.iter().map(to_text);
        let text = parts.next().unwrap_or_default();
        let text = parts.fold(text, |text, part| text.replacen("%s", &part, 1));
        tracing::debug!("{text}");
    }
    Ok(())
}

/// A person opened a thread with the bot.
async fn thread_opened(me: &Live<'_>) -> Step<()> {
    let args = (me.given("event"), me.given("body"));
    let seen: Map<String, Value> = me.call("_extract_assistant_thread_metadata", args).await?;
    me.call::<()>("_cache_assistant_thread_metadata", [&seen])
        .await?;
    let nothing = Value::from("");
    let of = |name: &str| seen.get(name).unwrap_or(&nothing);
    let (channel, thread) = (of("channel_id"), of("thread_ts"));
    if is_true(thread) {
        let log = "[Slack] Failed to seed assistant thread session for %s/%s";
        let named = json!({"thread_ts": thread, "fail_log": {"$tuple": [log, channel, thread]}});
        me.call_named::<()>("_seed_dm_session", [&seen], named)
            .await?;
    }
    let named = json!({"team_id": of("team_id"), "thread_ts": thread});
    me.call_named("_set_assistant_suggested_prompts", [channel], named)
        .await
}

/// A person opened the chat with the bot. The bot writes nothing.
async fn bot_opened(me: &Live<'_>, event: &Map<String, Value>) -> Step<()> {
    if event.get("tab").is_none_or(|tab| tab != "messages") {
        return Ok(());
    }
    let nothing = Value::from("");
    let channel = first(event, &["channel", "channel_id"]).unwrap_or(&nothing);
    let args = (me.given("event"), me.given("body"));
    let mut seen: Map<String, Value> = me.call("_agent_view_event_fields", args).await?;
    let team = seen.get("team_id").cloned().unwrap_or_default();
    if is_true(&team) && is_true(channel) {
        me.call::<()>("_remember_channel_team", (channel, &team))
            .await?;
    }
    let channel = text_of(Some(channel));
    seen.insert("channel_id".to_owned(), channel.as_str().into());
    me.call::<()>("_cache_agent_view_context", [&seen]).await?;
    let log = "[Slack] Failed to seed agent DM session for %s";
    let named = json!({"thread_ts": null, "fail_log": {"$tuple": [log, channel]}});
    me.call_named::<()>("_seed_dm_session", [&seen], named)
        .await?;
    me.call_named(
        "_set_assistant_suggested_prompts",
        [channel],
        json!({"team_id": team}),
    )
    .await
}

/// A person added or removed a reaction. When the owner wants it, the agent gets it as a message.
async fn reaction(me: &Live<'_>, event: &Map<String, Value>, is_removed: bool) -> Step<()> {
    let nothing = Map::new();
    let item = match event.get("item").filter(|item| is_true(item)) {
        Some(item) => dict(item).ok_or_else(broken)?,
        None => &nothing,
    };
    let kind = item.get("type").unwrap_or(&Value::Null);
    let of = |from: &Map<String, Value>, name: &str| {
        from.get(name).filter(|value| is_true(value)).cloned()
    };
    let (Some(channel), Some(time), Some(user), Some(name)) = (
        of(item, "channel"),
        of(item, "ts"),
        of(event, "user"),
        of(event, "reaction"),
    ) else {
        return Ok(());
    };
    // The bot adds reactions too, and it must not answer itself.
    let own: Value = me.field("_bot_user_id").await?;
    if kind != "message" || is_true(&own) && own == user {
        return Ok(());
    }
    let mut team: Value = me.call("_channel_team.get", [&channel]).await?;
    if !is_true(&team) {
        team = installed(me)
            .await?
            .into_iter()
            .next()
            .unwrap_or_default()
            .into();
    }
    let client = if is_true(&team) {
        me.make("_team_clients.get", [&team]).await?
    } else {
        None
    };
    let action = if is_removed { "removed" } else { "added" };
    if let Some(tell) = me.child("_reaction_handler").await? {
        let news = json!({
            "platform": "slack", "event_name": format!("reaction:{action}"), "reaction": name, "user_id": user,
            "item_user_id": event.get("item_user"), "item_type": kind, "channel_id": channel, "message_ts": time,
            "team_id": team, "event_ts": event.get("event_ts"), "raw_event": me.given("event"),
        });
        if except(tell.call::<serde::de::IgnoredAny>("", [news]).await)?.is_err() {
            tracing::debug!("[Slack] reaction hook forwarding failed");
        }
    }
    let Some(wanted) = me
        .call::<Option<Set<String>>>("_slack_reaction_triggers", ())
        .await?
    else {
        return Ok(());
    };
    let is_chosen = !wanted.items.is_empty();
    let word = str_of(&name);
    if is_chosen
        && !wanted
            .items
            .iter()
            .any(|known| known == word.trim_matches(':'))
    {
        return Ok(());
    }
    let args = (client, &channel, &time, me.given("event"), &team, is_chosen);
    let thread: Value = me.call("_reaction_thread_ts", args).await?;
    if thread.is_null() {
        return Ok(());
    }
    let mut new: Value = me
        .call(
            "_synthetic_reaction_event",
            (me.given("event"), action, thread, &team),
        )
        .await?;
    // The new message has the workspace of the bot. So the workspace of the person goes with it, because a stranger
    // may not write in a private chat.
    if str_of(&channel).starts_with('D')
        || new.get("channel").map_or_default(str_of).starts_with('D')
    {
        let home: Value = me
            .call("_resolve_author_team", (&user, &channel, &team))
            .await?;
        if is_true(&home) {
            new["user_team"] = home;
        }
    }
    me.call::<Value>("_handle_slack_message", [new])
        .await
        .map(|_| ())
}

/// The sign for the name of a reaction. The agent then sees the same sign as in a text.
fn sign(name: &str) -> &str {
    match name {
        "thumbsup" | "+1" => "👍",
        "thumbsdown" | "-1" => "👎",
        "white_check_mark" | "heavy_check_mark" => "✅",
        "x" => "❌",
        "no_entry" => "⛔",
        "warning" => "⚠️",
        "rotating_light" => "🚨",
        "eyes" => "👀",
        "rocket" => "🚀",
        "tada" => "🎉",
        "fire" => "🔥",
        "wave" => "👋",
        name => name,
    }
}

/// A reaction in the form of a message. The owner can choose another channel for the answer.
async fn as_message(
    me: &Live<'_>,
    event: &Map<String, Value>,
    action: &str,
    thread: Value,
    team: &Value,
) -> Step<Value> {
    let nothing = json!({});
    let item = or([event.get("item")]).unwrap_or(&nothing);
    let of = |name: &str| item.get(name).unwrap_or(&Value::Null);
    let (channel, time) = (of("channel"), of("ts"));
    let user = event.get("user").unwrap_or(&Value::Null);
    let name = text_of(event.get("reaction"));
    let own = event.get("event_ts").unwrap_or(&Value::Null);
    let id = if is_true(own) {
        own.clone()
    } else {
        format!("reaction-{}-{name}-{}", str_of(time), str_of(user)).into()
    };
    let mut new = json!({
        "type": "message", "user": user, "text": format!("reaction:{action}:{}", sign(&name)), "channel": channel,
        "ts": id, "thread_ts": thread, "_hermes_force_process": true,
        "_hermes_reaction": {"name": name, "action": action, "reacted_to_ts": time, "event_ts": own},
    });
    if is_true(team) {
        new["team"] = team.clone();
    }
    let place: Tuple<(String, String)> = me.call("_slack_reaction_trigger_target", ()).await?;
    let (other, thread) = place.items;
    if !other.is_empty() {
        new["channel_type"] = if other.starts_with('D') {
            "im"
        } else {
            "channel"
        }
        .into();
        new["channel"] = other.into();
        new["_hermes_reaction_source_channel"] = channel.clone();
        if thread.is_empty() {
            new.as_object_mut()
                .and_then(|new| new.shift_remove("thread_ts"));
            new["_hermes_no_thread_response"] = true.into();
        } else {
            new["thread_ts"] = thread.into();
        }
    }
    Ok(new)
}

/// The thread for the answer to a reaction. `None` is a reaction to a message of another person, which counts only when
/// the owner chose the reaction by its name.
async fn thread_of(
    me: &Live<'_>,
    channel: &Value,
    time: Value,
    event: &Map<String, Value>,
    team: &Value,
    is_chosen: bool,
) -> Step<Value> {
    let mut thread = time.clone();
    let mut author = event
        .get("item_user")
        .filter(|author| is_true(author))
        .cloned();
    let client: Value = me.given("client").field("").await?;
    if !client.is_null() {
        let load = async {
            let named = json!({"channel": channel, "ts": time, "limit": 1, "inclusive": true});
            match me
                .given("client")
                .make_named("conversations_replies", (), named)
                .await?
            {
                Some(answer) if answer.is_true().await? => {
                    answer.call::<Value>("get", ["messages"]).await
                }
                _ => Ok(Value::Null),
            }
        };
        let messages = match except(load.await)? {
            Ok(messages) => messages,
            Err(error) => {
                let text = error.text();
                tracing::debug!(
                    "[Slack] reaction thread_ts lookup failed for {}: {text}",
                    str_of(&time)
                );
                return Ok(thread);
            }
        };
        let Some(first) = messages.get(0).and_then(dict) else {
            return Ok(thread);
        };
        thread = or([first.get("thread_ts"), first.get("ts")])
            .unwrap_or(&time)
            .clone();
        author = author.or_else(|| or([first.get("user")]).cloned());
    }
    if !is_chosen && let Some(author) = author {
        let mut bot: Value = me.call("_team_bot_user_ids.get", [team]).await?;
        if !is_true(&bot) {
            bot = me.field("_bot_user_id").await?;
        }
        if is_true(&bot) && author != bot {
            return Ok(Value::Null);
        }
    }
    Ok(thread)
}

/// A file that a person shared. Slack mostly sends it with a message too, but not each video.
async fn file(me: &Live<'_>, whole: &Value, body: &Value) -> Step<()> {
    let event = dict(whole).ok_or_else(broken)?;
    let nothing = Value::from("");
    let channel = first(event, &["channel_id", "channel"]).unwrap_or(&nothing);
    if me.call("_is_ignored_channel", [channel]).await? {
        tracing::info!(
            "[Slack] Ignoring file_shared event in configured ignored channel {}",
            str_of(channel)
        );
        return Ok(());
    }
    let id = or([
        event.get("file_id"),
        event.get("file").and_then(|file| file.get("id")),
    ]);
    let Some(id) = id.filter(|_| is_true(channel)) else {
        return Ok(());
    };
    let team = event::workspace(whole, body, &installed(me).await?);
    let Some(file) = load_file(me, id, channel, &team).await? else {
        return Ok(());
    };
    let file = dict(&file).ok_or_else(broken)?;
    if !file
        .get("mimetype")
        .map_or_default(str_of)
        .starts_with("video/")
    {
        return Ok(());
    }
    let place = str_of(channel);
    let user = or([event.get("user_id")])
        .or_else(|| file.get("user"))
        .unwrap_or(&nothing);
    if place.starts_with('D') || event.get("channel_type").is_some_and(|kind| kind == "im") {
        let mut home: Value = workspace_in([event.get("user_team")]).into();
        if !is_true(&home) {
            home = me
                .call("_resolve_author_team", (user, channel, &team))
                .await?;
        }
        if !is_true(&home) {
            home = workspace_in([event.get("team"), file.get("user_team")]).into();
        }
        if me.call("_is_foreign_author", (&home, &team)).await? {
            tracing::info!(
                "[Slack] Ignoring file share DM from external-org user {} (team {}) in {place}",
                str_of(user),
                str_of(&home)
            );
            return Ok(());
        }
    }
    let share: Value = me.call("_first_file_share", (file, channel)).await?;
    let time = or([share.get("ts"), event.get("event_ts")]).unwrap_or(&nothing);
    let thread = or([share.get("thread_ts")]);
    // The message with the file comes first. If it came, this one is a second copy.
    me.function::<()>(&format!("{HERE}asyncio.sleep"), [0.75])
        .await?;
    let key = event_key(&team.as_str().into(), time);
    if is_true(time) && is_true(&me.call("_dedup.is_duplicate", [key]).await?) {
        return Ok(());
    }
    let mut new = json!({
        "type": "message", "subtype": "file_share", "text": "", "user": user, "channel": channel,
        "channel_type": if place.starts_with('D') { "im" } else { "channel" }, "team": team, "ts": "",
        "files": [file],
    });
    if let Some(thread) = thread.filter(|thread| *thread != time) {
        new["thread_ts"] = thread.clone();
    }
    me.call::<Value>("_handle_slack_message", [new])
        .await
        .map(|_| ())
}

/// What Slack says about a file. `None` is an error, which is in the log.
async fn load_file(me: &Live<'_>, id: &Value, channel: &Value, team: &str) -> Step<Option<Value>> {
    let stub = json!({"file_obj": {"id": id}});
    let name = str_of(id);
    let load = async {
        let client = if team.is_empty() {
            None
        } else {
            me.make("_team_clients.get", [team]).await?
        };
        let client = match client {
            Some(client) => client,
            None => me.part_of("_get_client", [channel]).await?,
        };
        client
            .part_of_named("files_info", (), json!({"file": id}))
            .await
    };
    let answer = match except(load.await)? {
        Ok(answer) => answer,
        Err(error) => {
            let response = error.field("response");
            let why: Value = me
                .call_named("_describe_slack_api_error", [response], stub)
                .await?;
            let why = if is_true(&why) {
                to_text(&why)
            } else {
                error.text()
            };
            tracing::warn!("[Slack] files.info error for file_shared {name}: {why}");
            return Ok(None);
        }
    };
    if !is_true(&answer.call("get", ["ok"]).await?) {
        let mut why: Value = me
            .call_named("_describe_slack_api_error", [&answer], stub)
            .await?;
        if !is_true(&why) {
            why = answer.call("get", ["error"]).await?;
        }
        tracing::warn!(
            "[Slack] files.info failed for file_shared {name}: {}",
            str_of(&why)
        );
        return Ok(None);
    }
    let file: Value = answer.call("get", ["file"]).await?;
    Ok(Some(if is_true(&file) { file } else { json!({}) }))
}
