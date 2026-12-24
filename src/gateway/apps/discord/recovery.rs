//! Messages that came to Discord while the bot was away. The owner can switch on that the bot looks for them. A small
//! database keeps which message has its answer.

use std::time::Duration;

use chrono::{TimeDelta, Utc};
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};
use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, fields, id, is_a_discord, settings::variable};
use crate::gateway::{
    commands::{
        function,
        loose::dict,
        step::{Step, except, is_a},
    },
    python::{is_true, json_dumps, str_of, strip},
    rules::{
        Rule,
        live::Live,
        values::{HermesPath, Object, Set, Tuple},
    },
    time::{self, iso},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._missed_message_backfill_enabled",
        |call| { is_on(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._missed_message_backfill_channels",
        |call| {
            channels(&Live::argument(&call, "self"))
                .await
                .map(|all| json!(all))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._missed_message_backfill_number",
        |call| {
            let (key, variable_name): (String, String) = (call.get("key")?, call.get("env_key")?);
            let default: Value = call.get("default")?;
            let me = Live::argument(&call, "self");
            async {
                let settings = settings(&me).await?;
                let raw = match dict(&settings) {
                    Some(settings) => settings
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| default.clone()),
                    None => variable(&me, &variable_name, &str_of(&default))
                        .await?
                        .into(),
                };
                let cast = me.given("cast");
                let value: Value = match cast.call("", [raw]).await {
                    Err(error)
                        if is_a(&me, &error, &["builtins:TypeError", "builtins:ValueError"])
                            .await? =>
                    {
                        cast.call("", [&default]).await?
                    }
                    value => value?,
                };
                let value: Value = match me.given_or_none("hi") {
                    Some(most) => me.function("builtins:min", (value, most)).await?,
                    None => value,
                };
                me.function::<Value>("builtins:max", (me.given("lo"), value))
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._missed_message_backfill_window_seconds",
        |call| {
            let args = (
                "window_seconds",
                "DISCORD_MISSED_MESSAGE_BACKFILL_WINDOW_SECONDS",
                21_600,
                cast("float"),
                60.0,
            );
            Live::argument(&call, "self")
                .call::<Value>("_missed_message_backfill_number", args)
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._missed_message_backfill_limit",
        |call| {
            let args = (
                "limit",
                "DISCORD_MISSED_MESSAGE_BACKFILL_LIMIT",
                100,
                cast("int"),
                1,
                500,
            );
            Live::argument(&call, "self")
                .call::<Value>("_missed_message_backfill_number", args)
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._missed_message_backfill_max_dispatches",
        |call| {
            let args = (
                "max_dispatches",
                "DISCORD_MISSED_MESSAGE_BACKFILL_MAX_DISPATCHES",
                10,
                cast("int"),
                1,
                100,
            );
            Live::argument(&call, "self")
                .call::<Value>("_missed_message_backfill_number", args)
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._missed_message_backfill_max_attempts",
        |call| {
            let args = (
                "max_attempts",
                "DISCORD_MISSED_MESSAGE_BACKFILL_MAX_ATTEMPTS",
                3,
                cast("int"),
                1,
                100,
            );
            Live::argument(&call, "self")
                .call::<Value>("_missed_message_backfill_number", args)
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._run_missed_message_backfill",
        |call| { look_back(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._dispatch_recovered_message",
        |call| {
            give(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._finish_recovery_scan",
        |call| {
            let (scan, status): (String, String) = (call.get("scan_id")?, call.get("status")?);
            let (counts, error): (Value, Option<String>) =
                (call.get("counts")?, call.get("error")?);
            end_scan(
                &Live::argument(&call, "self"),
                scan,
                &status,
                &Counts::of(&counts),
                error,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_recovery_scan_start",
        |call| {
            let channels: Set<String> = call.get("channels")?;
            start_scan(&Live::argument(&call, "self"), channels.items).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_recovery_scan_complete",
        |call| {
            let (scan, status): (String, String) = (call.get("scan_id")?, call.get("status")?);
            let counts = Counts {
                seen: call.get("scanned")?,
                missed: call.get("missed")?,
                given: call.get("dispatched")?,
            };
            end_scan(
                &Live::argument(&call, "self"),
                scan,
                &status,
                &counts,
                call.get("error")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_recovery_cursor",
        |call| {
            let channel: String = call.get("channel_id")?;
            let me = Live::argument(&call, "self");
            async {
                if channel.is_empty() {
                    return Ok(None);
                }
                let last = ask(&me, move |base| {
                    let ask =
                        "SELECT last_message_id FROM discord_recovery_cursors WHERE channel_id=?";
                    base.query_row(ask, [channel], |row| row.get::<_, String>(0))
                        .optional()
                });
                Step::Ok(last.await?.flatten())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._advance_discord_recovery_cursor",
        |call| {
            go_on(
                &Live::argument(&call, "self"),
                call.get("channel_id")?,
                call.get("message_id")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._should_backfill_discord_message",
        |call| {
            has_no_answer(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._message_has_non_down_bot_response",
        |call| {
            has_an_answer(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._utc_now_iso",
        |_call| Ok(time::now())
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._message_channel_ids",
        |call| {
            let place = Place::of(&Live::argument(&call, "message")).await;
            place.map(
                |Place {
                     channel,
                     thread,
                     parent,
                 }| json!({"$tuple": [channel, thread, parent]}),
            )
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_discord_message_seen",
        |call| {
            let status: String = call.get("status")?;
            note(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
                &status,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_recovery_attempt",
        |call| {
            let (status, error): (String, Option<String>) =
                (call.get("status")?, call.get("error")?);
            note_a_try(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
                &status,
                error,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_discord_processing_start",
        |call| {
            let has_a_sign: bool = call.get("emoji_ack")?;
            let (me, event) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "event"),
            );
            async {
            if !me.call::<bool>("_missed_message_backfill_enabled", ()).await? {
                return Ok(());
            }
            if let Some(message) = event.child("raw_message").await? {
                note(&me, &message, "processing").await?;
            }
            let number = number_of(&event).await?;
            if number.is_empty() {
                return Ok(());
            }
            let change = "UPDATE discord_messages SET status='processing', emoji_ack=?, updated_at=? WHERE message_id=?";
            ask(&me, move |base| base.execute(change, params![has_a_sign, time::now(), number])).await?;
            Step::Ok(())
        }
        .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_discord_processing_complete",
        |call| {
            let (me, event) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "event"),
            );
            async {
                if !me
                    .call::<bool>("_missed_message_backfill_enabled", ())
                    .await?
                {
                    return Ok(());
                }
                let number = number_of(&event).await?;
                if number.is_empty() {
                    return Ok(());
                }
                // An answer that the bot wrote while it grew does not name the message that it answers. So the end of the
                // work counts as the answer.
                let outcome: String = me.given("outcome").field("value").await?;
                let status = match outcome.as_str() {
                    "success" => "responded",
                    "cancelled" => "cancelled",
                    _ => "failed",
                };
                let change = "UPDATE discord_messages SET \
                          status=CASE WHEN status='responded' THEN status ELSE ?1 END, \
                          replied=CASE WHEN ?1='responded' THEN 1 ELSE replied END, \
                          updated_at=?2 WHERE message_id=?3";
                ask(&me, move |base| {
                    base.execute(change, params![status, time::now(), number])
                })
                .await?;
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_response_async",
        |call| {
            let (me, result) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "result"),
            );
            let (to, metadata): (Value, Value) = (call.get("reply_to")?, call.get("metadata")?);
            let own = dict(&metadata).and_then(|metadata| metadata.get("reply_to_message_id"));
            let to = if is_true(&to) {
                &to
            } else {
                own.unwrap_or(&Value::Null)
            };
            let named = json!({
                "reply_to": to, "result": result, "content": me.given("content"), "final": me.given("final"),
            });
            async {
                let record = me.part("_record_discord_response").await?;
                me.other("asyncio:to_thread")
                    .call_named::<IgnoredAny>("", [record], named)
                    .await?;
                Step::Ok(json!(result))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._record_discord_response",
        |call| {
            let (to, is_last): (Value, Value) = (call.get("reply_to")?, call.get("final")?);
            note_an_answer(
                &Live::argument(&call, "self"),
                &to,
                is_true(&is_last),
                &Live::argument(&call, "result"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_message_is_persistently_complete",
        |call| { is_answered(&Live::argument(&call, "self"), call.get("message_id")?).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_message_has_active_claim",
        |call| { is_at_work(&Live::argument(&call, "self"), call.get("message_id")?).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._discord_message_attempts_exhausted",
        |call| {
            has_too_many_tries(&Live::argument(&call, "self"), call.get("message_id")?).await
        }
    ),
];

fn cast(name: &str) -> Value {
    json!(Object::name(&format!("builtins:{name}")))
}

/// Works with the database. A problem never stops the bot: then the answer is `None`.
async fn ask<T: Send + 'static>(
    me: &Live<'_>,
    work: impl FnOnce(&Connection) -> rusqlite::Result<T> + Send + 'static,
) -> Step<Option<T>> {
    let store = me.part("_discord_recovery_store").await?;
    // Python makes the tables and removes old rows, one time.
    if !store.field::<bool>("_initialized").await?
        && store
            .call::<Value>("call", (Object::name("builtins:id"), Value::Null))
            .await?
            .is_null()
    {
        return Ok(None);
    }
    let path = match except(store.call::<HermesPath>("path", ()).await)? {
        Ok(home) => home.path,
        Err(error) => {
            tracing::warn!("Discord recovery ledger unavailable: {}", error.text());
            return Ok(None);
        }
    };
    let work = move || {
        let base = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        base.busy_timeout(Duration::from_millis(100))?;
        let step = base.unchecked_transaction()?;
        let done = work(&step)?;
        step.commit()?;
        Ok::<_, rusqlite::Error>(done)
    };
    let problem = match tokio::task::spawn_blocking(work).await {
        Ok(Ok(done)) => return Ok(Some(done)),
        Ok(Err(error)) => error.to_string(),
        Err(error) => error.to_string(),
    };
    tracing::warn!("Discord recovery ledger unavailable: {problem}");
    Ok(None)
}

async fn settings(me: &Live<'_>) -> Step<Value> {
    me.call("config.extra.get", ["missed_message_backfill"])
        .await
}

async fn is_on(me: &Live<'_>) -> Step<bool> {
    let is_yes =
        |text: &str| ["true", "1", "yes", "on"].contains(&strip(text).to_lowercase().as_str());
    let settings = settings(me).await?;
    match dict(&settings).and_then(|settings| settings.get("enabled")) {
        Some(Value::String(text)) => Ok(is_yes(text)),
        Some(own) => Ok(is_true(own)),
        None => Ok(is_yes(
            &variable(me, "DISCORD_MISSED_MESSAGE_BACKFILL", "false").await?,
        )),
    }
}

/// The channels where the bot looks for missed messages.
async fn channels(me: &Live<'_>) -> Step<Set<String>> {
    let settings = settings(me).await?;
    if let Some(raw) = dict(&settings).and_then(|settings| settings.get("channels")) {
        let own: Set<String> = me.call("_gate_csv_set", [raw]).await?;
        // An empty list of the owner means no channel. An empty text means nothing.
        let list: Value = me
            .function(&format!("{HERE}_decode_json_list_literal"), [raw])
            .await?;
        if !own.items.is_empty() || list.is_array() {
            return Ok(own);
        }
    }
    let raw: String = me
        .call("_gate_env", ["DISCORD_MISSED_MESSAGE_BACKFILL_CHANNELS"])
        .await?;
    if !strip(&raw).is_empty() {
        return me.call("_gate_csv_set", [raw]).await;
    }
    let mut all: Set<String> = me.call("_get_allowed_channels", ()).await?;
    let free: Set<String> = me.call("_discord_free_response_channels", ()).await?;
    let new: Vec<String> = free
        .items
        .into_iter()
        .filter(|channel| !all.items.contains(channel))
        .collect();
    all.items.extend(new);
    Ok(all)
}

/// What the bot found on one look back.
#[derive(Default)]
struct Counts {
    seen: i64,
    missed: i64,
    given: i64,
}

impl Counts {
    fn of(counts: &Value) -> Self {
        let count = |name: &str| counts.get(name).and_then(Value::as_i64).unwrap_or_default();
        Self {
            seen: count("scanned"),
            missed: count("missed"),
            given: count("dispatched"),
        }
    }
}

/// Looks for messages without an answer in the last hours, and gives them to the agent.
async fn look_back(me: &Live<'_>) -> Step<()> {
    if me.child("_client").await?.is_none() {
        return Ok(());
    }
    let channels: Set<String> = me.call("_missed_message_backfill_channels", ()).await?;
    let name: String = me.field("name").await?;
    if ask(me, |base| base.query_row("SELECT 1", [], |_| Ok(())))
        .await?
        .is_none()
    {
        tracing::error!("[{name}] Missed-message recovery aborted: durable ledger unavailable");
        return Ok(());
    }
    let scan = start_scan(me, channels.items.clone()).await?;
    let mut counts = Counts::default();
    if channels.items.is_empty() {
        tracing::info!("[{name}] Missed-message backfill enabled but no channels configured");
        return end_scan(me, scan, "skipped", &counts, None).await;
    }
    let done = give_all(me, &name, channels, &mut counts).await;
    match done {
        Ok(()) => {
            end_scan(me, scan, "success", &counts, None).await?;
            let Counts {
                seen,
                missed,
                given,
            } = counts;
            tracing::info!(
                "[{name}] Missed-message backfill complete: scanned={seen} missed={missed} dispatched={given}"
            );
            Ok(())
        }
        Err(error) if error.is_cancel() => {
            end_scan(me, scan, "cancelled", &counts, None).await?;
            Err(error)
        }
        Err(error) => {
            let problem = error.text();
            tracing::warn!("[{name}] Missed-message backfill failed: {problem}");
            end_scan(me, scan, "failed", &counts, Some(problem)).await
        }
    }
}

async fn give_all(
    me: &Live<'_>,
    name: &str,
    channels: Set<String>,
    counts: &mut Counts,
) -> Step<()> {
    let most: i64 = me
        .call("_missed_message_backfill_max_dispatches", ())
        .await?;
    let messages = me
        .part_of("_iter_missed_message_backfill_candidates", [channels])
        .await?;
    let messages = messages.part_of("__aiter__", ()).await?;
    while counts.given < most {
        let message = match messages.part_of("__anext__", ()).await {
            Err(error) if error.is("builtins:StopAsyncIteration") => break,
            message => message?,
        };
        counts.seen += 1;
        let number: Option<Value> = message.known_field("id").await?;
        let number = number.map_or_default(|number| str_of(&number));
        note(me, &message, "discovered").await?;
        // The message can also come as a new one at this moment. Then the bot answers it already.
        if me.call::<bool>("_dedup.contains", [&number]).await?
            || !me
                .call::<bool>("_should_backfill_discord_message", [&message])
                .await?
        {
            continue;
        }
        counts.missed += 1;
        let channel: Option<Value> = message.known_field("channel.id").await?;
        let channel = channel.map_or_else(|| "unknown".to_owned(), |channel| str_of(&channel));
        tracing::info!("[{name}] Backfilling missed Discord message {number} in channel {channel}");
        note_a_try(me, &message, "queued", None).await?;
        match me
            .call::<bool>("_dispatch_recovered_message", [&message])
            .await
        {
            Ok(is_given) => counts.given += i64::from(is_given),
            Err(error) => {
                me.call::<IgnoredAny>("_dedup.discard", [&number]).await?;
                let (status, problem) = if error.is_cancel() {
                    ("cancelled", None)
                } else {
                    ("failed", Some(error.text()))
                };
                note_a_try(me, &message, status, problem).await?;
                return Err(error);
            }
        }
    }
    Ok(())
}

/// Gives a missed message to the agent, when a new message like it would get an answer.
async fn give(me: &Live<'_>, message: &Live<'_>) -> Step<bool> {
    let channel = message.part("channel").await?;
    if !is_a_discord(&channel, "DMChannel").await? {
        let parent: Option<String> = me.call("_get_parent_channel_id", [&channel]).await?;
        let keys: Set<String> = me.call("_discord_channel_keys", (message, parent)).await?;
        let free: Set<String> = me.call("_discord_free_response_channels", ()).await?;
        if me.call("_discord_require_mention", ()).await?
            && !free
                .items
                .iter()
                .any(|entry| entry == "*" || keys.items.contains(entry))
            && !me.call::<bool>("_in_bot_thread", [message]).await?
            && !me
                .call::<bool>("_self_is_explicitly_mentioned", [message])
                .await?
        {
            return Ok(false);
        }
    }
    let Tuple {
        items: (may, by_role),
    } = me
        .call_named::<Tuple<(bool, Value)>>(
            "_discord_message_admission",
            [message],
            json!({"claim": false}),
        )
        .await?;
    if !may {
        return Ok(false);
    }
    me.call_named(
        "_handle_message",
        [message],
        json!({"role_authorized": by_role, "recovered": true}),
    )
    .await
}

async fn start_scan(me: &Live<'_>, mut channels: Vec<String>) -> Step<String> {
    let scan = format!("{}-{}", Utc::now().timestamp_millis(), std::process::id());
    channels.sort_unstable();
    let channels = json_dumps(&channels).unwrap_or_default();
    let window: f64 = me
        .call("_missed_message_backfill_window_seconds", ())
        .await?;
    let limit: i64 = me.call("_missed_message_backfill_limit", ()).await?;
    let row = (
        scan.clone(),
        time::now(),
        "running",
        channels,
        window,
        limit,
    );
    let add = "INSERT OR REPLACE INTO discord_recovery_scans \
               (scan_id, started_at, status, channels, window_seconds, limit_count) VALUES (?, ?, ?, ?, ?, ?)";
    ask(me, move |base| base.execute(add, row)).await?;
    Ok(scan)
}

async fn end_scan(
    me: &Live<'_>,
    scan: String,
    status: &str,
    counts: &Counts,
    error: Option<String>,
) -> Step<()> {
    let row = (
        time::now(),
        status.to_owned(),
        counts.seen,
        counts.missed,
        counts.given,
        error,
        scan,
    );
    let change = "UPDATE discord_recovery_scans SET completed_at=?, status=?, scanned=?, missed=?, dispatched=?, \
                  error=? WHERE scan_id=?";
    ask(me, move |base| base.execute(change, row))
        .await
        .map(|_| ())
}

/// The bot has answered everything in this channel up to this message.
async fn go_on(me: &Live<'_>, channel: String, message: String) -> Step<()> {
    if channel.is_empty() || message.is_empty() {
        return Ok(());
    }
    let add = "INSERT INTO discord_recovery_cursors (channel_id, last_message_id, updated_at) VALUES (?, ?, ?) \
               ON CONFLICT(channel_id) DO UPDATE SET last_message_id=excluded.last_message_id, \
               updated_at=excluded.updated_at";
    ask(me, move |base| {
        base.execute(add, (channel, message, time::now()))
    })
    .await
    .map(|_| ())
}

/// Whether the agent still has to answer a message.
async fn has_no_answer(me: &Live<'_>, message: &Live<'_>) -> Step<bool> {
    let Some(user) = me.child("_client.user").await? else {
        return Ok(false);
    };
    if !user.is_true().await? {
        return Ok(false);
    }
    let own: Option<Value> = user.known_field("id").await?;
    let author: Option<Value> = message.known_field("author.id").await?;
    if author == own {
        return Ok(false);
    }
    let number: Option<Value> = message.known_field("id").await?;
    let number = number.map_or_default(|number| str_of(&number));
    if is_answered(me, number.clone()).await?
        || is_at_work(me, number.clone()).await?
        || has_too_many_tries(me, number).await?
    {
        return Ok(false);
    }
    // The bot's picture below a message says only that the bot saw it.
    Ok(!me
        .call::<bool>("_message_has_non_down_bot_response", [message])
        .await?)
}

/// Whether the bot answered this message in Discord. A notice that the bot is away is no answer.
async fn has_an_answer(me: &Live<'_>, message: &Live<'_>) -> Step<bool> {
    let Some(own) = me.known_field::<Value>("_client.user.id").await? else {
        return Ok(false);
    };
    let about = fields(message, &["id", "created_at"]).await?;
    let number = about
        .first()
        .filter(|number| !number.is_null())
        .map_or_default(str_of);
    for place in ["channel", "thread"] {
        let Some(channel) = message.child(place).await? else {
            continue;
        };
        if channel.child("history").await?.is_none() {
            continue;
        }
        let look = async {
            let after = message.child("created_at").await?;
            let named = json!({"limit": 25, "after": after, "oldest_first": true});
            let messages = channel
                .part_of_named("history", (), named)
                .await?
                .part_of("__aiter__", ())
                .await?;
            loop {
                let other = match messages.part_of("__anext__", ()).await {
                    Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(false),
                    other => other?,
                };
                if other.known_field::<Value>("author.id").await?.as_ref() != Some(&own) {
                    continue;
                }
                let text: Option<Value> = other.known_field("content").await?;
                if me.call("_is_down_notice_content", [text]).await? {
                    continue;
                }
                let answers: Option<Value> = other.known_field("reference.message_id").await?;
                if id(answers.as_ref()) == number {
                    return Step::Ok(true);
                }
            }
        };
        if except(look.await)?.unwrap_or(false) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The channel, the thread and the channel above it.
struct Place {
    channel: String,
    thread: Option<String>,
    parent: Option<String>,
}

impl Place {
    async fn of(message: &Live<'_>) -> Step<Self> {
        let about = match message.child("channel").await? {
            Some(channel) => fields(&channel, &["id", "parent_id"]).await?,
            None => Vec::new(),
        };
        let (channel, parent) = (id(about.first()), id(about.get(1)));
        let parent = Some(parent).filter(|parent| !parent.is_empty());
        Ok(Self {
            thread: parent.is_some().then(|| channel.clone()),
            channel,
            parent,
        })
    }
}

/// The number of the message of an event.
async fn number_of(event: &Live<'_>) -> Step<String> {
    let own = id(event.known_field("raw_message.id").await?.as_ref());
    if !own.is_empty() {
        return Ok(own);
    }
    Ok(id(event.known_field("message_id").await?.as_ref()))
}

/// Writes that the bot knows a message. Only a look back does not change the state of a message that is at work or has
/// its answer.
async fn note(me: &Live<'_>, message: &Live<'_>, status: &str) -> Step<()> {
    if !me
        .call::<bool>("_missed_message_backfill_enabled", ())
        .await?
    {
        return Ok(());
    }
    let number = id(message.known_field("id").await?.as_ref());
    if number.is_empty() {
        return Ok(());
    }
    let Place {
        channel,
        thread,
        parent,
    } = Place::of(message).await?;
    let author = id(message.known_field("author.id").await?.as_ref());
    let made: Option<String> = match message.child("created_at").await? {
        Some(time)
            if time
                .function("builtins:hasattr", (&time, "isoformat"))
                .await? =>
        {
            time.call("isoformat", ()).await?
        }
        _ => None,
    };
    let status = status.to_owned();
    let work = move |base: &Connection| {
        let find = "SELECT status, updated_at FROM discord_messages WHERE message_id=?";
        let read = |row: &rusqlite::Row<'_>| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Option<String>>(1)?))
        };
        let known = base.query_row(find, [&number], read).optional()?;
        let now = time::now();
        let (status, time) = match known {
            Some((old, time)) if old == "responded" || status == "discovered" => {
                (old, time.filter(|time| !time.is_empty()).unwrap_or(now))
            }
            _ => (status, now),
        };
        let add = "INSERT INTO discord_messages \
                   (message_id, channel_id, thread_id, parent_channel_id, author_id, created_at, status, updated_at) \
                   VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
                   ON CONFLICT(message_id) DO UPDATE SET channel_id=excluded.channel_id, \
                   thread_id=excluded.thread_id, parent_channel_id=excluded.parent_channel_id, \
                   author_id=excluded.author_id, \
                   created_at=COALESCE(discord_messages.created_at, excluded.created_at), \
                   status=?7, updated_at=excluded.updated_at";
        base.execute(
            add,
            params![number, channel, thread, parent, author, made, status, time],
        )
    };
    ask(me, work).await.map(|_| ())
}

/// Writes that the bot gave a missed message to the agent, and what came of it.
async fn note_a_try(
    me: &Live<'_>,
    message: &Live<'_>,
    status: &str,
    error: Option<String>,
) -> Step<()> {
    if !me
        .call::<bool>("_missed_message_backfill_enabled", ())
        .await?
    {
        return Ok(());
    }
    note(me, message, status).await?;
    let number = id(message.known_field("id").await?.as_ref());
    if number.is_empty() {
        return Ok(());
    }
    // Only the start counts as a try.
    let row = (
        status.to_owned(),
        i64::from(status == "queued"),
        time::now(),
        error,
        number,
    );
    let change = "UPDATE discord_messages SET status=?1, attempts=attempts+?2, last_attempt_at=?3, last_error=?4, \
                  updated_at=?3 WHERE message_id=?5";
    ask(me, move |base| base.execute(change, row))
        .await
        .map(|_| ())
}

/// Writes that the bot answered a message.
async fn note_an_answer(me: &Live<'_>, to: &Value, is_last: bool, result: &Live<'_>) -> Step<()> {
    if !me
        .call::<bool>("_missed_message_backfill_enabled", ())
        .await?
        || !is_true(to)
    {
        return Ok(());
    }
    let (to, answer): (_, Option<Value>) = (str_of(to), result.field("message_id").await?);
    let is_done = is_last && result.part("success").await?.is_true().await?;
    let row = (
        to.clone(),
        is_done,
        answer.map(|answer| str_of(&answer)),
        time::now(),
    );
    let add = "INSERT INTO discord_messages \
               (message_id, status, replied, outage_response, response_message_id, updated_at) \
               VALUES (?1, CASE WHEN ?2 THEN 'responded' ELSE 'failed' END, ?2, 0, ?3, ?4) \
               ON CONFLICT(message_id) DO UPDATE SET \
               status=CASE WHEN ?2 THEN 'responded' ELSE discord_messages.status END, \
               replied=CASE WHEN ?2 THEN 1 ELSE discord_messages.replied END, \
               outage_response=CASE WHEN ?2 THEN 0 ELSE discord_messages.outage_response END, \
               response_message_id=COALESCE(?3, response_message_id), updated_at=?4";
    ask(me, move |base| base.execute(add, row)).await?;
    if !is_done {
        return Ok(());
    }
    let own = to.clone();
    let channel = ask(me, move |base| {
        let find =
            "SELECT COALESCE(thread_id, channel_id) FROM discord_messages WHERE message_id=?";
        base.query_row(find, [own], |row| row.get::<_, Option<String>>(0))
            .optional()
    });
    match channel.await?.flatten().flatten() {
        Some(channel) => go_on(me, channel, to).await,
        None => Ok(()),
    }
}

async fn is_answered(me: &Live<'_>, message: String) -> Step<bool> {
    if message.is_empty() {
        return Ok(false);
    }
    let find = "SELECT status='responded' AND replied<>0 AND outage_response=0 FROM discord_messages WHERE message_id=?";
    let is_done = ask(me, move |base| {
        base.query_row(find, [message], |row| row.get::<_, bool>(0))
            .optional()
    });
    Ok(is_done.await?.flatten().unwrap_or(false))
}

/// Whether the agent works on the message. After 10 minutes that does not count any more. Without the database the bot
/// thinks so, because a second answer is worse than none.
async fn is_at_work(me: &Live<'_>, message: String) -> Step<bool> {
    if message.is_empty() {
        return Ok(false);
    }
    let since = iso(Utc::now() - TimeDelta::minutes(10));
    let find = "SELECT status IN ('queued', 'processing') AND updated_at>=?2 FROM discord_messages WHERE message_id=?1";
    let is_busy = ask(me, move |base| {
        base.query_row(find, [message, since], |row| row.get::<_, bool>(0))
            .optional()
    });
    Ok(is_busy
        .await?
        .is_none_or(|is_busy| is_busy.unwrap_or(false)))
}

async fn has_too_many_tries(me: &Live<'_>, message: String) -> Step<bool> {
    if message.is_empty() {
        return Ok(false);
    }
    let most: i64 = me.call("_missed_message_backfill_max_attempts", ()).await?;
    let own = message.clone();
    let tries = ask(me, move |base| {
        let find = "SELECT attempts FROM discord_messages WHERE message_id=?";
        base.query_row(find, [own], |row| row.get::<_, Option<i64>>(0))
            .optional()
    });
    let has = tries
        .await?
        .flatten()
        .is_some_and(|tries| tries.unwrap_or_default() >= most);
    if has {
        let name: String = me.field("name").await?;
        tracing::debug!(
            "[{name}] Not re-dispatching Discord message {message}: missed_message_backfill.max_attempts ({most}) reached"
        );
    }
    Ok(has)
}
