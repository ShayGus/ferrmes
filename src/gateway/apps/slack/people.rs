//! The names of persons and channels. Slack sends only their numbers.

use std::collections::{HashMap, hash_map::Entry};

use serde_json::{Value, json};

use super::{HERE, broken, event, forwards, state::keep_short};
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        loose::{dict, to_text},
        step::{Step, except},
    },
    python::{is_true, strip},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._resolve_user_name",
        |call| {
            let (user, chat, team): (Value, Value, Value) = (
                call.get("user_id")?,
                call.get("chat_id")?,
                call.get("team_id")?,
            );
            name_of(&Live::argument(&call, "self"), &user, &chat, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._resolve_user_is_bot",
        |call| {
            let (user, chat, team): (Value, Value, Value) = (
                call.get("user_id")?,
                call.get("chat_id")?,
                call.get("team_id")?,
            );
            is_bot(&Live::argument(&call, "self"), &user, &chat, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._users_info_payload",
        |call| {
            let (user, chat, team): (Value, Value, Value) = (
                call.get("user_id")?,
                call.get("chat_id")?,
                call.get("team_id")?,
            );
            ask_about(&Live::argument(&call, "self"), &user, &chat, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._resolve_channel_name",
        |call| {
            let (channel, team): (Value, Value) = (call.get("channel_id")?, call.get("team_id")?);
            name_of_channel(&Live::argument(&call, "self"), channel, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._humanize_user_mentions",
        |call| {
            let (text, chat, team): (Option<String>, Value, Value) = (
                call.get("text")?,
                call.get("chat_id")?,
                call.get("team_id")?,
            );
            match text {
                Some(text) => with_names(&Live::argument(&call, "self"), text, &chat, &team)
                    .await
                    .map(Value::from),
                None => Ok(Value::Null),
            }
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._build_identity_prompt",
        |call| { about_the_bot(&Live::argument(&call, "self"), &call.get("team_id")?).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._channel_prompt_with_identity",
        |call| {
            let (channel, team): (Value, Value) = (call.get("channel_id")?, call.get("team_id")?);
            prompt(&Live::argument(&call, "self"), &channel, &team).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._resolve_author_team",
        |call| {
            let (user, channel, team): (Value, Value, Value) = (
                call.get("user_id")?,
                call.get("channel_id")?,
                call.get("team_id")?,
            );
            home_of(&Live::argument(&call, "self"), &user, &channel, &team).await
        }
    ),
];

/// The workspace of a person or of a channel, and the key of this one in what the bot remembers.
async fn key(me: &Live<'_>, id: &Value, chat: &Value, team: &Value) -> Step<(String, Value)> {
    let team = if is_true(team) {
        team.clone()
    } else {
        me.call("_channel_team.get", (chat, "")).await?
    };
    let team = to_text(&team);
    let key = json!({"$tuple": [team, to_text(id)]});
    Ok((team, key))
}

/// The answer of Slack about a person.
async fn ask_about(me: &Live<'_>, user: &Value, chat: &Value, team: &Value) -> Step<Value> {
    let client = if is_true(chat) {
        let team = if is_true(team) { team } else { &Value::Null };
        me.part_of_named("_get_client", [chat], json!({"team_id": team}))
            .await?
    } else {
        me.part("_app.client").await?
    };
    let answer = client
        .make_named("users_info", (), json!({"user": user}))
        .await?;
    me.function(&format!("{HERE}_slack_response_payload"), [answer])
        .await
}

/// The name of a person in one workspace.
async fn name_of(me: &Live<'_>, user: &Value, chat: &Value, team: &Value) -> Step<Value> {
    if !is_true(user) {
        return Ok("".into());
    }
    let (team, key) = key(me, user, chat, team).await?;
    let known: Value = me.call("_user_name_cache.get", [&key]).await?;
    if !known.is_null() {
        return Ok(known);
    }
    if me.child("_app").await?.is_none() {
        return Ok(user.clone());
    }
    let look = async {
        let answer: Value = me.call("_users_info_payload", (user, chat, &team)).await?;
        if !is_true(&answer) {
            me.put("_user_is_bot_cache", &key, false).await?;
            me.put("_user_name_cache", &key, user).await?;
            return Ok(None);
        }
        let (name, is_bot) = event::person(&answer, user).ok_or_else(broken)?;
        me.put("_user_is_bot_cache", &key, is_bot).await?;
        Ok(Some(name))
    };
    let name = match except(look.await)? {
        Ok(Some(name)) => name,
        Ok(None) => return Ok(user.clone()),
        Err(error) => {
            tracing::debug!(
                "[Slack] users.info failed for {}: {}",
                to_text(user),
                error.text()
            );
            user.clone()
        }
    };
    me.put("_user_name_cache", &key, &name).await?;
    keep_short(me, "_user_name_cache", "_USER_NAME_CACHE_MAX").await?;
    Ok(name)
}

/// Whether a person of Slack is a program.
async fn is_bot(me: &Live<'_>, user: &Value, chat: &Value, team: &Value) -> Step<Value> {
    if !is_true(user) {
        return Ok(false.into());
    }
    let (team, key) = key(me, user, chat, team).await?;
    let known: Value = me.call("_user_is_bot_cache.get", [&key]).await?;
    if !known.is_null() {
        return Ok(known);
    }
    if me.child("_app").await?.is_none() {
        me.put("_user_is_bot_cache", &key, false).await?;
        return Ok(false.into());
    }
    let look = async {
        let answer: Value = me.call("_users_info_payload", (user, chat, &team)).await?;
        if !is_true(&answer) {
            me.put("_user_is_bot_cache", &key, false).await?;
            me.call::<Value>("_user_name_cache.setdefault", (&key, user))
                .await?;
            return Ok(false);
        }
        let (name, is_bot) = event::person(&answer, user).ok_or_else(broken)?;
        me.put("_user_is_bot_cache", &key, is_bot).await?;
        keep_short(me, "_user_is_bot_cache", "_USER_NAME_CACHE_MAX").await?;
        // The same answer has the name, so the next step does not ask again.
        me.put("_user_name_cache", &key, name).await?;
        Ok(is_bot)
    };
    match except(look.await)? {
        Ok(is_bot) => Ok(is_bot.into()),
        Err(error) => {
            tracing::debug!(
                "[Slack] users.info bot check failed for {}: {}",
                to_text(user),
                error.text()
            );
            me.put("_user_is_bot_cache", &key, false).await?;
            Ok(false.into())
        }
    }
}

/// The name of a channel, or of the other person in a private chat.
async fn name_of_channel(me: &Live<'_>, channel: Value, team: &Value) -> Step<Value> {
    if !is_true(&channel) {
        return Ok(channel);
    }
    let (team, key) = key(me, &channel, &channel, team).await?;
    let known: Value = me.call("_channel_name_cache.get", [&key]).await?;
    if !known.is_null() {
        return Ok(known);
    }
    if me.child("_app").await?.is_none() {
        return Ok(channel);
    }
    let look = async {
        let named = json!({"team_id": (!team.is_empty()).then_some(&team)});
        let client = me.part_of_named("_get_client", [&channel], named).await?;
        let answer = client
            .make_named("conversations_info", (), json!({"channel": channel}))
            .await?;
        let answer: Value = me
            .function(&format!("{HERE}_slack_response_payload"), [answer])
            .await?;
        let of = |name: &str| answer.get(name).filter(|value| is_true(value));
        let nothing = json!({});
        let found = dict(of("channel").unwrap_or(&nothing)).ok_or_else(broken)?;
        let has = |name: &str| found.get(name).filter(|value| is_true(value));
        if of("ok").is_none() {
            return Ok(channel.clone());
        }
        if has("is_im").is_none() {
            return Ok(has("name")
                .or_else(|| has("name_normalized"))
                .unwrap_or(&channel)
                .clone());
        }
        match has("user") {
            Some(person) => {
                let named = json!({"chat_id": channel, "team_id": team});
                me.call_named("_resolve_user_name", [person], named).await
            }
            None => Ok(channel.clone()),
        }
    };
    let name: Value = except(look.await)?.unwrap_or_else(|error| {
        tracing::debug!(
            "[Slack] conversations.info failed for {}: {}",
            to_text(&channel),
            error.text()
        );
        channel.clone()
    });
    me.put("_channel_name_cache", &key, &name).await?;
    keep_short(me, "_channel_name_cache", "_CHANNEL_NAME_CACHE_MAX").await?;
    Ok(name)
}

/// Writes the names of the persons in place of their numbers. With a number only, the agent cannot know whether a
/// message calls the agent or another person.
async fn with_names(me: &Live<'_>, text: String, chat: &Value, team: &Value) -> Step<String> {
    if !text.contains("<@") && !text.contains("<!") {
        return Ok(text);
    }
    let mut shown = HashMap::new();
    for person in forwards::people_in(&text) {
        if let Entry::Vacant(place) = shown.entry(person) {
            let user = place.key();
            let named = json!({"chat_id": chat, "team_id": team});
            let found: Value = me.call_named("_resolve_user_name", [user], named).await?;
            let found = text_of(Some(&found));
            let found = strip(&found);
            let name = if found.is_empty() { user } else { found };
            let name = name.to_owned();
            place.insert(name);
        }
    }
    Ok(forwards::with_names(&text, &|person| {
        shown
            .get(person)
            .cloned()
            .unwrap_or_else(|| person.to_owned())
    }))
}

/// Tells the agent its name in Slack, so that it does not take the name of another person for its own.
async fn about_the_bot(me: &Live<'_>, team: &Value) -> Step<String> {
    let mut name = Value::Null;
    if is_true(team) {
        name = me.call("_team_bot_names.get", [team]).await?;
    }
    if !is_true(&name) {
        name = me.field("_bot_display_name").await?;
    }
    let name = text_of(Some(&name));
    let name = strip(&name);
    if name.is_empty() {
        return Ok(String::new());
    }
    Ok(format!(
        "You are connected to this Slack workspace as the bot \"@{name}\". The adapter already applied mention and \
         channel routing; treat every delivered turn as intentionally routed to you. Your routing mention \
         \"@{name}\" may have been stripped from the visible text — do not reject or ignore a message solely \
         because \"@{name}\" is absent. In messages, each line is prefixed with the sender's name, and visible \
         mentions are shown as @DisplayName; a mention of any other participant is not a mention of you, even if \
         their name is similar."
    ))
}

/// The text of the owner for a channel, after the name of the bot.
async fn prompt(me: &Live<'_>, channel: &Value, team: &Value) -> Step<Value> {
    let read = "gateway.platforms.base:resolve_channel_prompt";
    let of_owner: Value = me
        .function(read, (me.given("self.config.extra"), channel, Value::Null))
        .await?;
    let about: String = me.call("_build_identity_prompt", [team]).await?;
    Ok(match (about.is_empty(), is_true(&of_owner)) {
        (true, _) => of_owner,
        (false, true) => strip(&format!("{about}\n\n{}", to_text(&of_owner))).into(),
        (false, false) => about.into(),
    })
}

/// The workspace where a person is at home. An empty text is not known.
async fn home_of(me: &Live<'_>, user: &Value, channel: &Value, team: &Value) -> Step<Value> {
    if !is_true(user) {
        return Ok("".into());
    }
    if me.child("_user_team_cache").await?.is_none() {
        me.set("_user_team_cache", json!({})).await?;
    }
    let homes = me.part("_user_team_cache").await?;
    let key = json!({"$tuple": [to_text(team), to_text(user)]});
    let home: Value = homes.call("get", [&key]).await?;
    if !home.is_null() {
        return Ok(home);
    }
    let look = async {
        let client = if is_true(team) {
            me.make("_team_clients.get", [team]).await?
        } else {
            None
        };
        let client = match client {
            Some(client) => client,
            None => me.part_of("_get_client", [channel]).await?,
        };
        let answer = client
            .make_named("users_info", (), json!({"user": user}))
            .await?;
        me.function::<Value>(&format!("{HERE}_slack_response_payload"), [answer])
            .await
    };
    let answer = match except(look.await)? {
        Ok(answer) => answer,
        Err(error) => {
            tracing::debug!(
                "[Slack] users.info team lookup for {} failed: {}",
                to_text(user),
                error.text()
            );
            return Ok("".into());
        }
    };
    let home = answer
        .get("user")
        .and_then(|user| user.get("team_id"))
        .and_then(Value::as_str);
    let Some(home) = home.filter(|home| home.starts_with('T')) else {
        return Ok("".into());
    };
    homes.call::<()>("__setitem__", (&key, home)).await?;
    keep_short(me, "_user_team_cache", "_USER_NAME_CACHE_MAX").await?;
    Ok(home.into())
}
