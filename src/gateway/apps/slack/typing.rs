//! What a person sees while the agent works: the status of the thread and the reactions to the message.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, cards::say, event, send::is_connected, state::marker};
use crate::gateway::{
    apps::text::text_of,
    commands::{
        function,
        loose::{Float, dict, to_text},
        step::{Step, except},
    },
    python::{is_true, str_of},
    rules::{Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.send_typing",
        |call| {
            let (chat, metadata): (Value, Option<Map<String, Value>>) =
                (call.get("chat_id")?, call.get("metadata")?);
            show(
                &Live::argument(&call, "self"),
                &chat,
                &metadata.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._set_thread_status",
        |call| {
            let (chat, team): (Value, Value) = (call.get("chat_id")?, call.get("team_id")?);
            let label: String = call.get("fail_label")?;
            let me = Live::argument(&call, "self");
            async {
            let set = async {
                let client = me.part_of_named("_get_client", [&chat], json!({"team_id": team})).await?;
                let set = me.other(&format!("{HERE}_session_status_method")).part_of("", [client]).await?;
                let named =
                    json!({"channel_id": chat, "thread_ts": me.given("thread_ts"), "status": me.given("status")});
                set.call_named::<IgnoredAny>("", (), named).await
            };
            if let Err(error) = except(set.await)? {
                tracing::debug!("[Slack] assistant.threads.setStatus {label}: {}", error.text());
            }
            Step::Ok(())
        }
        .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._default_status_text",
        |call| {
            let started: Option<Float> = call.get("started")?;
            let any = Live::name(&call, "plugins.platforms.slack.adapter:t");
            waiting(&any, started).await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.stop_typing",
        |call| {
            let (chat, metadata): (Value, Option<Map<String, Value>>) =
                (call.get("chat_id")?, call.get("metadata")?);
            hide(
                &Live::argument(&call, "self"),
                &chat,
                &metadata.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._dm_top_level_threads_as_sessions",
        |call| {
            let me = Live::argument(&call, "self");
            me.call_named::<Value>(
                "_extra_flag",
                ["dm_top_level_threads_as_sessions"],
                json!({"default": true}),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._react",
        |call| {
            let (channel, time, team): (Value, Value, Value) = (
                call.get("channel")?,
                call.get("timestamp")?,
                call.get("team_id")?,
            );
            let place = [&channel, &time, &team];
            react(
                &Live::argument(&call, "self"),
                place,
                &call.get("emoji")?,
                call.get("remove")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._add_reaction",
        |call| { add_or_remove(&Live::argument(&call, "self"), false).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._remove_reaction",
        |call| { add_or_remove(&Live::argument(&call, "self"), true).await }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter._reacting_target",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                if !is_true(&me.call("_reactions_enabled", ()).await?) {
                    return Ok(Value::Null);
                }
                let event = me.given("event");
                let time = event.child("message_id").await?;
                let time: Value = match time {
                    Some(time) => time.field("").await?,
                    None => Value::Null,
                };
                let team = match event.child("source.scope_id").await? {
                    Some(team) => text_of(Some(&team.field("").await?)),
                    None => String::new(),
                };
                if !is_true(&time) {
                    return Ok(Value::Null);
                }
                let mark = marker(&team.as_str().into(), &time);
                let is_known: bool = me
                    .call("_reacting_message_ids.__contains__", [&mark])
                    .await?;
                Step::Ok(if is_known {
                    json!({"$tuple": [time, team, mark]})
                } else {
                    Value::Null
                })
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.on_processing_start",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let event = me.given("event");
                me.function::<IgnoredAny>(&format!("{HERE}bind_reply_owner"), [&event])
                    .await?;
                let target: Option<Target> = me.call("_reacting_target", [&event]).await?;
                let Some(Tuple {
                    items: (time, team, _),
                }) = target
                else {
                    return Ok(());
                };
                let channel: Value = event.field("source.chat_id").await?;
                if is_true(&channel) {
                    set_sign(&me, &channel, &time, "eyes", &team, false).await?;
                }
                Step::Ok(())
            }
            .await
        }
    )
    .in_step(),
    function!(
        "plugins.platforms.slack.adapter:SlackAdapter.on_processing_complete",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let event = me.given("event");
                let target: Option<Target> = me.call("_reacting_target", [&event]).await?;
                let Some(Tuple {
                    items: (time, team, mark),
                }) = target
                else {
                    return Ok(());
                };
                me.call::<()>("_reacting_message_ids.discard", [mark])
                    .await?;
                let channel: Value = event.field("source.chat_id").await?;
                if !is_true(&channel) {
                    return Ok(());
                }
                set_sign(&me, &channel, &time, "eyes", &team, true).await?;
                let outcome: String = me.given("outcome").field("name").await?;
                let last = match outcome.as_str() {
                    "SUCCESS" => "white_check_mark",
                    "FAILURE" => "x",
                    _ => return Ok(()),
                };
                set_sign(&me, &channel, &time, last, &team, false).await
            }
            .await
        }
    ),
];

/// A message with a reaction of the bot: its number, its workspace, and its key.
type Target = Tuple<(Value, Value, Value)>;

async fn set_sign(
    me: &Live<'_>,
    channel: &Value,
    time: &Value,
    sign: &str,
    team: &Value,
    is_away: bool,
) -> Step<()> {
    me.call_named::<IgnoredAny>(
        "_react",
        (channel, time, sign, team),
        json!({"remove": is_away}),
    )
    .await
    .map(|_| ())
}

async fn add_or_remove(me: &Live<'_>, is_away: bool) -> Step<Value> {
    let args = ["channel", "timestamp", "emoji", "team_id"].map(|name| me.given(name));
    me.call_named("_react", args, json!({"remove": is_away}))
        .await
}

async fn react(
    me: &Live<'_>,
    [channel, time, team]: [&Value; 3],
    sign: &Value,
    is_away: bool,
) -> Step<bool> {
    if !is_connected(me).await? {
        return Ok(false);
    }
    let word = if is_away { "remove" } else { "add" };
    let react = async {
        let team = if is_true(team) { team } else { &Value::Null };
        let client = me
            .part_of_named("_get_client", [channel], json!({"team_id": team}))
            .await?;
        let named = json!({"channel": channel, "timestamp": time, "name": sign});
        client
            .call_named::<IgnoredAny>(&format!("reactions_{word}"), (), named)
            .await
    };
    let done = except(react.await)?;
    if let Err(error) = &done {
        tracing::debug!(
            "[Slack] reactions.{word} failed ({}): {}",
            str_of(sign),
            error.text()
        );
    }
    Ok(done.is_ok())
}

/// Shows a status below the message until the answer comes.
async fn show(me: &Live<'_>, chat: &Value, metadata: &Map<String, Value>) -> Step<()> {
    if is_silent(me, chat, "typing/status in").await?
        || !is_connected(me).await?
        || metadata.is_empty()
    {
        return Ok(());
    }
    let given = me.given("metadata");
    let named = json!({"reply_to": metadata.get("message_id"), "metadata": given});
    let thread: Value = me.call_named("_resolve_thread_ts", (), named).await?;
    if !is_true(&thread) {
        return Ok(());
    }
    let mut team: Value = me.call("_metadata_team_id", [&given]).await?;
    if !is_true(&team) {
        team = me.call("_channel_team.get", (chat, "")).await?;
    }
    let key = event::thread_key(&[team.clone(), chat.clone(), to_text(&thread).into()]);
    let mut started = None;
    if !key.is_null() {
        // The first start stays, so that the status can say how long the work takes.
        let known: Value = me.call("_active_status_threads.get", [&key]).await?;
        let since = dict(&known)
            .and_then(|known| known.get("started"))
            .and_then(Value::as_f64);
        let since = match since {
            Some(since) => since,
            None => {
                me.function::<Float>(&format!("{HERE}time.monotonic"), ())
                    .await?
                    .0
            }
        };
        let entry = json!({"thread_ts": to_text(&thread), "team_id": text_of(Some(&team)), "started": since});
        me.put("_active_status_threads", key, entry).await?;
        let known = me.part("_active_status_threads").await?;
        let most: usize = me.field("_ACTIVE_STATUS_THREADS_MAX").await?;
        let count = known.length().await?;
        if count > most {
            super::state::forget(&known, count - most / 2, |key| key["$tuple"][2].clone()).await?;
        }
        started = Some(since);
    }
    let mut text = Value::Null;
    if let Some(texts) = me.child("_status_text").await? {
        text = texts.call("get", [to_text(chat)]).await?;
    }
    if !is_true(&text)
        && let Some(own) = me.child("config.typing_status_text").await?
    {
        text = own.field("").await?;
    }
    if !is_true(&text) {
        text = me.call("_default_status_text", [started]).await?;
    }
    me.call("_set_thread_status", (chat, team, thread, text, "failed"))
        .await
}

const DEBUG: i64 = 10;

async fn is_silent(me: &Live<'_>, chat: &Value, what: &str) -> Step<bool> {
    me.call_named("_suppressed_ignored", (chat, what), json!({"level": DEBUG}))
        .await
}

/// The usual status. After 30 seconds it says how long the work takes.
async fn waiting(any: &Live<'_>, started: Option<Float>) -> Step<String> {
    let seconds = match started {
        Some(Float(started)) => {
            let Float(now) = any.function(&format!("{HERE}time.monotonic"), ()).await?;
            now - started
        }
        None => 0.0,
    };
    if seconds < 30.0 {
        return say(any, "platform.slack.status.thinking", json!({})).await;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "Python cuts the part after the point too"
    )]
    let seconds = seconds as i64;
    let (minutes, rest) = (seconds / 60, seconds % 60);
    let time = if minutes > 0 {
        format!("{minutes}m{rest:02}s")
    } else {
        format!("{rest}s")
    };
    say(
        any,
        "platform.slack.status.still_working",
        json!({"elapsed": time}),
    )
    .await
}

/// Takes the status away.
async fn hide(me: &Live<'_>, chat: &Value, metadata: &Map<String, Value>) -> Step<()> {
    let known = me.part("_active_status_threads").await?;
    if is_silent(me, chat, "status clear in").await? {
        return known
            .call::<IgnoredAny>("pop", (chat, Value::Null))
            .await
            .map(|_| ());
    }
    if !is_connected(me).await? {
        return Ok(());
    }
    let wanted = super::values::first(metadata, &["thread_id", "thread_ts"]).map_or_default(str_of);
    let team: Value = me.call("_metadata_team_id", [me.given("metadata")]).await?;
    let mut active = Value::Null;
    let mut is_unclear = false;
    if !wanted.is_empty() && is_true(&team) {
        let key = event::thread_key(&[team.clone(), chat.clone(), wanted.as_str().into()]);
        if !key.is_null() {
            active = known.call("pop", (key, Value::Null)).await?;
        }
    } else {
        // Two workspaces can have the same channel. Without a workspace, only a single thread is sure.
        let place = Value::from(to_text(chat));
        let keys: Vec<Value> = me.function("builtins:list", [&known]).await?;
        let fits = |key: &&Value| {
            key["$tuple"][1] == place && (wanted.is_empty() || key["$tuple"][2] == wanted.as_str())
        };
        match keys.iter().filter(fits).collect::<Vec<_>>()[..] {
            [key] => active = known.call("pop", (key, Value::Null)).await?,
            [] => {}
            _ => is_unclear = !wanted.is_empty(),
        }
    }
    let of = |name: &str| active.get(name).cloned().unwrap_or_else(|| "".into());
    let mut thread = of("thread_ts");
    let team = if is_true(&team) { team } else { of("team_id") };
    if !is_true(&thread) && !is_unclear {
        thread = wanted.into();
    }
    if !is_true(&thread) {
        return Ok(());
    }
    me.call(
        "_set_thread_status",
        (chat, team, thread, "", "clear failed"),
    )
    .await
}
