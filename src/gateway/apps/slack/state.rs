//! What the bot remembers of its workspaces and channels, and its clients.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::values::first;
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        loose::{dict, to_text},
        step::{Step, each, except},
    },
    python::{first_letters, is_true, whole_number},
    rules::{Rule, live::Live, values::Set},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._metadata_team_id",
        |call| {
            let metadata: Option<Map<String, Value>> = call.get("metadata")?;
            team_of(
                &Live::argument(&call, "metadata"),
                &metadata.unwrap_or_default(),
            )
            .await
        }
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._workspace_event_id",
        &[],
        |call| {
            let (team, event): (Value, Value) = (call.get("team_id")?, call.get("event_id")?);
            Some(event_key(&team, &event).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._workspace_message_marker",
        &[],
        |call| {
            let (team, message): (Value, Value) = (call.get("team_id")?, call.get("message_id")?);
            Some(marker(&team, &message).into())
        },
    ),
    Rule::plain(
        "plugins.platforms.slack.adapter:SlackAdapter._slack_timestamp_sort_key",
        &[],
        |call| {
            let (seconds, rest, text) = age(&call.get("ts")?);
            Some(json!({"$tuple": [seconds, rest, text]}).into())
        },
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._discard_oldest_by_thread_ts",
        |call| {
            let count: i64 = call.get("count")?;
            let entries = Live::argument(&call, "entries");
            forget_oldest(
                &entries,
                usize::try_from(count).unwrap_or_default(),
                &entries.given("ts_getter"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._evict_oldest_by_ts",
        |call| {
            let most: usize = call.get("cap")?;
            let entries = Live::argument(&call, "entries");
            async {
                match entries.length().await? {
                    known if known > most => {
                        forget_oldest(&entries, known - most / 2, &entries.given("ts_getter")).await
                    }
                    _ => Ok(()),
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._trim_oldest_dict_entries",
        |call| { shorten(&Live::argument(&call, "mapping"), call.get("max_size")?).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._trim_bot_message_timestamps",
        |call| {
            let me = Live::argument(&call, "self");
            me.call::<()>(
                "_evict_oldest_by_ts",
                (
                    me.given("self._bot_message_ts"),
                    me.given("self._BOT_TS_MAX"),
                ),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._trim_mentioned_threads",
        |call| { forget_threads(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._register_mentioned_thread",
        |call| {
            let (thread, team): (Value, Value) = (call.get("thread_ts")?, call.get("team_id")?);
            keep_thread(&Live::argument(&call, "self"), &thread, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._remember_channel_team",
        |call| {
            let (channel, team): (Value, Value) = (call.get("channel_id")?, call.get("team_id")?);
            keep_team(&Live::argument(&call, "self"), &channel, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.scope_id_for_chat",
        |call| {
            let channel: Value = call.get("chat_id")?;
            team_of_channel(&Live::argument(&call, "self"), &channel).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._get_client",
        |call| {
            let (channel, team): (Value, Value) = (call.get("chat_id")?, call.get("team_id")?);
            client(&Live::argument(&call, "self"), &channel, &team)
                .await
                .map(|client| json!(client))
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._client_for",
        |call| {
            let me = Live::argument(&call, "self");
            let team = me
                .call::<Value>("_metadata_team_id", [me.given("metadata")])
                .await;
            async {
                let named = json!({"team_id": team?});
                let client = me
                    .part_of_named("_get_client", [me.given("chat_id")], named)
                    .await?;
                Ok(json!(client))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._dm_target",
        |call| {
            let me = Live::argument(&call, "self");
            let team = me
                .call::<Value>("_metadata_team_id", [me.given("metadata")])
                .await;
            async {
                let named = json!({"team_id": team?});
                me.call_named::<Value>("_ensure_dm_conversation", [me.given("chat_id")], named)
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._ensure_dm_conversation",
        |call| {
            let (chat, team): (Value, Value) = (call.get("chat_id")?, call.get("team_id")?);
            private_chat(&Live::argument(&call, "self"), chat, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._team_in_install_set",
        |call| {
            let team: Value = call.get("team_id")?;
            own_team(&Live::argument(&call, "self"), &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._is_foreign_author",
        |call| {
            let (author, team): (Value, Value) =
                (call.get("author_team")?, call.get("resolved_team")?);
            is_stranger(&Live::argument(&call, "self"), &author, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._remember_processed_message_ts",
        |call| {
            let time: Value = call.get("ts")?;
            keep_message(&Live::argument(&call, "self"), &time).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._track_reacting_message",
        |call| {
            let (team, time): (Value, Value) = (call.get("team_id")?, call.get("ts")?);
            let me = Live::argument(&call, "self");
            async {
                me.call::<()>("_reacting_message_ids.add", [marker(&team, &time)])
                    .await?;
                let known = (
                    me.given("self._reacting_message_ids"),
                    me.given("self._REACTING_MESSAGE_IDS_MAX"),
                );
                me.call::<()>("_evict_oldest_by_ts", known).await
            }
            .await
        }
    ),
];

/// The workspace in the data that the gateway sends with a message. `any` is that data.
async fn team_of(any: &Live<'_>, metadata: &Map<String, Value>) -> Step<String> {
    const NAMES: [&str; 6] = [
        "scope_id",
        "slack_team_id",
        "team_id",
        "team",
        "guild_id",
        "workspace_id",
    ];
    if let Some(team) = first(metadata, &NAMES) {
        return Ok(to_text(team));
    }
    let Some(source) = metadata.get("source").filter(|source| !source.is_null()) else {
        return Ok(String::new());
    };
    if let Some(source) = dict(source) {
        let team = first(
            source,
            &["scope_id", "slack_team_id", "team_id", "guild_id"],
        );
        return Ok(text_of(team));
    }
    let source = any.part_of("__getitem__", ["source"]).await?;
    for name in ["scope_id", "guild_id"] {
        let team = source.known_field::<Value>(name).await?.unwrap_or_default();
        if is_true(&team) {
            return Ok(to_text(&team));
        }
    }
    Ok(String::new())
}

/// The numbers of Slack count only in one workspace.
pub(super) fn event_key(team: &Value, event: &Value) -> String {
    let event = to_text(event);
    if is_true(team) {
        format!("{}:{event}", to_text(team))
    } else {
        event
    }
}

/// The same as a key for what the bot remembers.
pub(super) fn marker(team: &Value, message: &Value) -> Value {
    let message = to_text(message);
    if is_true(team) {
        json!({"$tuple": [to_text(team), message]})
    } else {
        message.into()
    }
}

/// The age of a message from its number, or from a [`marker`].
fn age(time: &Value) -> (i64, i64, String) {
    let time = match time
        .get("$tuple")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
    {
        Some([_, time]) => time,
        _ => time,
    };
    let text = to_text(time);
    let (seconds, rest) = text.split_once('.').unwrap_or((&text, ""));
    let number = |text: &str| whole_number(&text.into()).unwrap_or_default();
    (
        number(seconds),
        number(first_letters(&format!("{rest}000000"), 6)),
        text.clone(),
    )
}

/// Removes the oldest entries of a set or of a dictionary. `time` of Python gives the number of a message, or a
/// [`marker`], for an entry.
async fn forget_oldest(entries: &Live<'_>, count: usize, time: &Live<'_>) -> Step<()> {
    if count == 0 {
        return Ok(());
    }
    let keys = entries
        .other("builtins:list")
        .part_of("", [entries])
        .await?;
    let times: Vec<Value> = each(time, &keys).await?.field("").await?;
    forget_at(entries, &keys, count, &times).await
}

/// The same with a function of Rust.
pub(super) async fn forget(
    entries: &Live<'_>,
    count: usize,
    time: impl Fn(&Value) -> Value,
) -> Step<()> {
    let keys = entries
        .other("builtins:list")
        .part_of("", [entries])
        .await?;
    let names: Vec<Value> = keys.field("").await?;
    let times: Vec<_> = names.iter().map(time).collect();
    forget_at(entries, &keys, count, &times).await
}

/// A set has no order, so the number of a message tells its age.
async fn forget_at(entries: &Live<'_>, keys: &Live<'_>, count: usize, times: &[Value]) -> Step<()> {
    let mut order: Vec<_> = times.iter().map(age).enumerate().collect();
    order.sort_by(|(_, one), (_, two)| one.cmp(two));
    let remove = if entries.is_one_of(&["builtins:set"]).await? {
        "discard"
    } else {
        "pop"
    };
    for (number, _) in order.into_iter().take(count) {
        if let Some(key) = keys.item(number).await? {
            entries.call::<IgnoredAny>(remove, [key]).await?;
        }
    }
    Ok(())
}

/// Removes the oldest entries of a dictionary, until half of `most` is left. A dictionary of Python has an order.
async fn shorten(known: &Live<'_>, most: usize) -> Step<()> {
    let length = known.length().await?;
    if length <= most {
        return Ok(());
    }
    let keys = known.other("builtins:list").part_of("", [known]).await?;
    for number in 0..length - most / 2 {
        let key = keys.item(number).await?;
        known.call::<()>("__delitem__", [key]).await?;
    }
    Ok(())
}

/// Keeps a field with a dictionary short.
pub(super) async fn keep_short(me: &Live<'_>, field: &str, most: &str) -> Step<()> {
    let field = me.given(&format!("self.{field}"));
    me.call(
        "_trim_oldest_dict_entries",
        (field, me.given(&format!("self.{most}"))),
    )
    .await
}

async fn forget_threads(me: &Live<'_>) -> Step<()> {
    let known = me.part("_mentioned_threads").await?;
    let most: usize = me.field("_MENTIONED_THREADS_MAX").await?;
    if known.length().await? > most {
        me.call::<()>("_discard_oldest_by_thread_ts", (known, most / 2))
            .await?;
    }
    Ok(())
}

/// Remembers a thread in which somebody called the bot, so that the bot answers there without its name.
async fn keep_thread(me: &Live<'_>, thread: &Value, team: &Value) -> Step<()> {
    if !is_true(thread) {
        return Ok(());
    }
    me.call::<()>("_mentioned_threads.add", [marker(team, thread)])
        .await?;
    me.call("_trim_mentioned_threads", ()).await
}

/// Remembers the workspace of a channel. Two workspaces can have the same name for a channel, and then the channel
/// alone does not tell the workspace.
async fn keep_team(me: &Live<'_>, channel: &Value, team: &Value) -> Step<()> {
    if !is_true(channel) || !is_true(team) {
        return Ok(());
    }
    let (channel, team) = (to_text(channel), to_text(team));
    let all = me
        .part_of("_lazy_attr", ("_channel_teams", me.other("builtins:dict")))
        .await?;
    let nothing = Set::<String> {
        items: Vec::new(),
        is_frozen: false,
    };
    let teams = all.part_of("setdefault", (&channel, nothing)).await?;
    teams.call::<()>("add", [&team]).await?;
    if teams.length().await? == 1 {
        me.put("_channel_team", &channel, &team).await?;
    } else {
        me.call::<Value>("_channel_team.pop", (&channel, Value::Null))
            .await?;
    }
    keep_short(me, "_channel_team", "_CHANNEL_TEAM_MAX").await?;
    keep_short(me, "_channel_teams", "_CHANNEL_TEAM_MAX").await
}

/// The workspace of a channel, when only one can have it.
async fn team_of_channel(me: &Live<'_>, channel: &Value) -> Step<Option<String>> {
    if !is_true(channel) {
        return Ok(None);
    }
    let channel = to_text(channel);
    if let Some(teams) = me.child("_channel_team").await? {
        let team: Value = teams.call("get", [&channel]).await?;
        if is_true(&team) {
            return Ok(Some(to_text(&team)));
        }
    }
    if let Some(all) = me.child("_channel_teams").await?
        && all.call("__contains__", [&channel]).await?
    {
        return Ok(None);
    }
    let Some(clients) = me.child("_team_clients").await? else {
        return Ok(None);
    };
    let teams: Vec<String> = me.function("builtins:list", [clients]).await?;
    Ok(match teams.as_slice() {
        [only] if !only.is_empty() => Some(only.clone()),
        _ => None,
    })
}

/// The client of the workspace of a channel, or else the first client of the bot.
pub(super) async fn client<'a>(me: &Live<'a>, channel: &Value, team: &Value) -> Step<Live<'a>> {
    if is_true(team)
        && let Some(client) = me.make("_team_clients.get", [team]).await?
    {
        return Ok(client);
    }
    let known: Value = me.call("_channel_team.get", [channel]).await?;
    if is_true(&known)
        && let Some(client) = me.make("_team_clients.get", [known]).await?
    {
        return Ok(client);
    }
    me.part("_app.client").await
}

/// The chat with one person. Slack does not take the name of a person as the place of a message, so the bot opens the
/// chat first.
async fn private_chat(me: &Live<'_>, chat: Value, team: &Value) -> Step<Value> {
    let person = text_of(Some(&chat));
    if !person.starts_with(['U', 'W']) {
        return Ok(chat);
    }
    let key = format!("{}:{person}", text_of(Some(team)));
    let known: Value = me.call("_dm_conversation_cache.get", [&key]).await?;
    if is_true(&known) {
        return Ok(known);
    }
    let open = async {
        let client = me
            .part_of_named("_get_client", [&person], json!({"team_id": team}))
            .await?;
        let answer = client
            .make_named("conversations_open", (), json!({"users": person}))
            .await?;
        let channel: Value = match answer {
            Some(answer) if answer.is_true().await? => answer.call("get", ["channel"]).await?,
            _ => Value::Null,
        };
        let channel = dict(&channel)
            .and_then(|channel| channel.get("id"))
            .cloned()
            .unwrap_or_default();
        if !is_true(&channel) {
            return Ok(None);
        }
        me.put("_dm_conversation_cache", &key, &channel).await?;
        keep_short(me, "_dm_conversation_cache", "_DM_CONVERSATION_CACHE_MAX").await?;
        if is_true(team) {
            me.call::<()>("_remember_channel_team", (&channel, team))
                .await?;
        }
        Ok(Some(channel))
    };
    match except(open.await)? {
        Ok(channel) => Ok(channel.unwrap_or(chat)),
        Err(error) => {
            let error = error.text();
            tracing::warn!(
                "[Slack] conversations.open failed for user target {person}: {error} (check the bot's im:write scope)"
            );
            Ok(chat)
        }
    }
}

/// The workspace itself when the bot has a login there, or else an empty text.
async fn own_team(me: &Live<'_>, team: &Value) -> Step<Value> {
    if is_true(team)
        && let Some(clients) = me.child("_team_clients").await?
        && clients.call("__contains__", [to_text(team)]).await?
    {
        return Ok(team.clone());
    }
    Ok("".into())
}

/// Whether a person is of a workspace where the bot has no login.
async fn is_stranger(me: &Live<'_>, author: &Value, team: &Value) -> Step<bool> {
    if !is_true(author) || !is_true(team) || author == team {
        return Ok(false);
    }
    Ok(!is_true(
        &me.call::<Value>("_team_in_install_set", [author]).await?,
    ))
}

/// Remembers a message that the agent has or will get, so that a changed preview of it is no new message.
async fn keep_message(me: &Live<'_>, time: &Value) -> Step<()> {
    if !is_true(time) {
        return Ok(());
    }
    let now: Value = me.function("time:time", ()).await?;
    me.put("_processed_message_ts", time, now).await?;
    let known = me.part("_processed_message_ts").await?;
    let most: usize = me.field("_PROCESSED_MESSAGE_TS_MAX").await?;
    if known.length().await? > most {
        let mut times: Map<String, Value> = known.field("").await?;
        let mut order: Vec<_> = times
            .iter()
            .map(|(time, seen)| (time.clone(), seen.as_f64()))
            .collect();
        order.sort_by(|(_, one), (_, two)| {
            one.partial_cmp(two).unwrap_or(std::cmp::Ordering::Equal)
        });
        let old = order.len() - most;
        let newest: Map<_, _> = order
            .drain(old..)
            .filter_map(|(time, _)| times.remove(&time).map(|seen| (time, seen)))
            .collect();
        me.set("_processed_message_ts", newest).await?;
    }
    Ok(())
}
