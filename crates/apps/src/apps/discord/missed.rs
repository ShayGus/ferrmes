//! Where the bot looks for messages that came while it was away, and the file with its notes about them.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE, id,
    tasks::{is_done, start_method},
};
use crate::{
    commands::{
        function,
        step::{Step, except, new},
    },
    python::whole_number,
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::flow,
        values::{Object, Set},
    },
};

const FIND_IN: &str = "_iter_channel_and_thread_messages";
const TABLES: &str = "
CREATE TABLE IF NOT EXISTS discord_messages (
    message_id TEXT PRIMARY KEY, channel_id TEXT, thread_id TEXT, parent_channel_id TEXT,
    author_id TEXT, created_at TEXT, status TEXT NOT NULL,
    replied INTEGER NOT NULL DEFAULT 0, emoji_ack INTEGER NOT NULL DEFAULT 0,
    outage_response INTEGER NOT NULL DEFAULT 0, response_message_id TEXT,
    attempts INTEGER NOT NULL DEFAULT 0, last_attempt_at TEXT, last_error TEXT,
    updated_at TEXT NOT NULL
);
CREATE TABLE IF NOT EXISTS discord_recovery_scans (
    scan_id TEXT PRIMARY KEY, started_at TEXT NOT NULL, completed_at TEXT, status TEXT NOT NULL,
    channels TEXT NOT NULL, window_seconds REAL NOT NULL, limit_count INTEGER NOT NULL,
    scanned INTEGER NOT NULL DEFAULT 0, missed INTEGER NOT NULL DEFAULT 0,
    dispatched INTEGER NOT NULL DEFAULT 0, error TEXT
);
CREATE TABLE IF NOT EXISTS discord_recovery_cursors (
    channel_id TEXT PRIMARY KEY, last_message_id TEXT NOT NULL, updated_at TEXT NOT NULL
);
";
/// Notes that are older go away.
const KEPT_DAYS: i64 = 30;

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:_discord_snowflake_time",
        |call| {
            let number: i64 = call.get("snowflake")?;
            let near = Live::name(&call, "plugins.platforms.discord.adapter:dt");
            time_of(&near, number).await.map(|time| json!(time))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._ensure_missed_message_backfill_task",
        |call| look_once(&Live::argument(&call, "self"))
            .await
            .map(|task| json!(task))
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._iter_missed_message_backfill_candidates",
        |call, channel_ids: Set<String>| in_turn(call, channel_ids)
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._iter_channel_and_thread_messages",
        |call| in_channel(call)
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._with_discord_recovery_db",
        |call| {
            let me = Live::argument(&call, "self");
            me.later(
                "_discord_recovery_store.call",
                (me.given("fn"), me.given("default")),
            )
            .await
            .map(|answer| json!(answer))
        }
    ),
    flow!(
        "plugins.platforms.discord.adapter:DiscordAdapter._with_discord_recovery_db_async",
        |call| async {
            let me = Live::argument(call, "self");
            let work = (
                me.given("self._discord_recovery_store.call"),
                me.given("fn"),
                me.given("default"),
            );
            me.other(&format!("{HERE}asyncio.to_thread"))
                .make("", work)
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.recovery:DiscordRecoveryStore.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let home = match Live::optional(&call, "hermes_home") {
                    Some(home) => home,
                    None => {
                        me.other("plugins.platforms.discord.recovery:get_hermes_home")
                            .part_of("", ())
                            .await?
                    }
                };
                me.set("_lock", new("threading:Lock", (), json!({})))
                    .await?;
                me.set("_initialized", false).await?;
                me.set("_hermes_home", new("pathlib:Path", [home], json!({})))
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.recovery:DiscordRecoveryStore.path",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let folder = me.part_of("_hermes_home.joinpath", ["gateway"]).await?;
                me.other("plugins.platforms.discord.recovery:mkdir_under_hermes_home")
                    .part_of("", [folder])
                    .await?
                    .part_of("joinpath", ["discord_message_recovery.db"])
                    .await
            }
            .await
            .map(|path| json!(path))
        }
    ),
    function!(
        "plugins.platforms.discord.recovery:DiscordRecoveryStore.call",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                match except(me.hold("_lock", ask(&me)).await)? {
                    Ok(answer) => Ok(answer),
                    Err(error) => {
                        let problem = error.text();
                        tracing::warn!("Discord recovery ledger unavailable: {problem}");
                        Step::Ok(me.given_or_none("default"))
                    }
                }
            }
            .await
            .map(|answer| json!(answer))
        }
    ),
    function!(
        "plugins.platforms.discord.recovery:DiscordRecoveryStore._initialize",
        |call| make_tables(&Live::argument(&call, "conn")).await
    ),
];

/// Each number of Discord has the time of its start in it, in milliseconds since the start of 2015.
async fn time_of<'a>(near: &Live<'a>, number: i64) -> Step<Live<'a>> {
    #[expect(clippy::cast_precision_loss, reason = "milliseconds since 1970 fit")]
    let seconds = ((number >> 22) + 1_420_070_400_000) as f64 / 1000.0;
    moment(near, seconds).await
}

/// A time in UTC.
async fn moment<'a>(near: &Live<'a>, seconds: f64) -> Step<Live<'a>> {
    near.other("datetime:datetime.fromtimestamp")
        .part_of_named("", [seconds], json!({"tz": Object::name("datetime:UTC")}))
        .await
}

/// Starts the look for old messages, when none works yet. The gateway waits for it at its own start.
async fn look_once<'a>(me: &Live<'a>) -> Step<Live<'a>> {
    const FIELD: &str = "_missed_message_backfill_task";
    if let Some(task) = me.child(FIELD).await?
        && !is_done(&task).await?
    {
        return Ok(task);
    }
    let task = start_method(me, "_run_missed_message_backfill", ()).await?;
    me.set(FIELD, &task).await?;
    let Some(runner) = me.child("gateway_runner").await? else {
        return Ok(task);
    };
    let starts = runner.child("_startup_restore_in_progress").await?;
    if match starts {
        Some(starts) => starts.is_true().await?,
        None => false,
    } {
        const WAITS_FOR: &str = "_startup_restore_tasks";
        if runner.child(WAITS_FOR).await?.is_none() {
            runner.set(WAITS_FOR, json!([])).await?;
        }
        runner
            .call::<IgnoredAny>(&format!("{WAITS_FOR}.append"), [&task])
            .await?;
    }
    Ok(task)
}

/// The things in a list that can be missing.
async fn all_in<'a>(of: &Live<'a>, field: &str) -> Step<Vec<Live<'a>>> {
    let Some(list) = of.child(field).await? else {
        return Ok(Vec::new());
    };
    if !list.is_true().await? {
        return Ok(Vec::new());
    }
    let list = of.other("builtins:list").part_of("", [list]).await?;
    let mut all = Vec::new();
    for number in 0..list.length().await? {
        all.extend(list.item(number).await?);
    }
    Ok(all)
}

/// The next thing of an `async` iterator.
async fn next<'a>(of: &Live<'a>) -> Step<Option<Live<'a>>> {
    match of.part_of("__anext__", ()).await {
        Err(error) if error.is("builtins:StopAsyncIteration") => Ok(None),
        next => next.map(Some),
    }
}

/// Old messages, one of each channel in turn. So a busy channel does not hide the others.
async fn in_turn(call: &Call, channels: Set<String>) -> Step<()> {
    let me = Live::argument(call, "self");
    let Some(client) = me.child("_client").await? else {
        return Ok(());
    };
    let window: f64 = me
        .call("_missed_message_backfill_window_seconds", ())
        .await?;
    let now: f64 = me.function("time:time", ()).await?;
    let after = moment(&me, now - window).await?;
    let most: usize = me.call("_missed_message_backfill_limit", ()).await?;
    let seen = me.other("builtins:set").part_of("", ()).await?;
    let mut places = Vec::new();
    if channels.items.iter().any(|channel| channel == "*") {
        for server in all_in(&client, "guilds").await? {
            places.extend(all_in(&server, "text_channels").await?);
        }
    } else {
        let mut channels = channels.items;
        channels.sort();
        for channel in channels {
            places.extend(find(&me, &client, &channel).await?);
        }
    }
    let mut lists = Vec::new();
    let is_hidden = me.other(&format!("{HERE}is_discord_channel_obfuscated"));
    for place in places {
        if is_hidden.part_of("", [&place]).await?.is_true().await? {
            continue;
        }
        let named = json!({"limit": most, "after": after, "seen_channels": seen});
        let list = me.part_of_named(FIND_IN, [place], named).await?;
        lists.push(list.part_of("__aiter__", ()).await?);
    }
    let mut count = 0;
    while !lists.is_empty() && count < most {
        let mut again = Vec::new();
        for list in lists {
            let Some(message) = next(&list).await? else {
                continue;
            };
            call.give::<IgnoredAny>(message).await?;
            count += 1;
            again.push(list);
            if count >= most {
                return Ok(());
            }
        }
        lists = again;
    }
    Ok(())
}

/// A channel by its number. The bot asks Discord when it does not know the channel yet.
async fn find<'a>(me: &Live<'a>, client: &Live<'a>, channel: &str) -> Step<Option<Live<'a>>> {
    let number = whole_number(&channel.into()).ok_or_else(|| {
        let problem = format!("invalid literal for int() with base 10: '{channel}'");
        HermesError::new("builtins:ValueError", problem)
    });
    if let Ok(number) = &number
        && let Ok(Some(known)) = except(client.make("get_channel", [number]).await)?
    {
        return Ok(Some(known));
    }
    let asked = match number {
        Ok(number) => except(client.make("fetch_channel", [number]).await)?,
        Err(error) => Err(error),
    };
    match asked {
        Ok(found) => Ok(found),
        Err(error) => {
            let name: String = me.field("name").await?;
            let problem = error.text();
            tracing::debug!("[{name}] Cannot fetch backfill channel {channel}: {problem}");
            Ok(None)
        }
    }
}

/// The old messages of a channel and of its threads, each with the oldest one first.
async fn in_channel(call: &Call) -> Step<()> {
    let me = Live::argument(call, "self");
    let [channel, seen, after, most] =
        ["channel", "seen_channels", "after", "limit"].map(|name| me.given(name));
    let key = id(channel.known_field::<Value>("id").await?.as_ref());
    if key.is_empty() || seen.call("__contains__", [&key]).await? {
        return Ok(());
    }
    seen.call::<IgnoredAny>("add", [&key]).await?;
    let name: String = me.field("name").await?;
    if let Some(history) = function_of(&channel, "history").await? {
        let from = start_of(&me, &key, &after).await?;
        let named = json!({"limit": most, "after": from, "oldest_first": false});
        match except(all_of(&history, named).await)? {
            Ok(messages) => {
                for message in messages.into_iter().rev() {
                    call.give::<IgnoredAny>(message).await?;
                }
            }
            Err(error) => {
                let problem = error.text();
                tracing::debug!("[{name}] Cannot read history for {key}: {problem}");
            }
        }
    }
    let mut threads = all_in(&channel, "threads").await?;
    if let Some(archive) = function_of(&channel, "archived_threads").await? {
        let old = collect(&archive, json!({"limit": most}), &mut threads).await;
        if let Err(error) = except(old)? {
            let problem = error.text();
            tracing::debug!("[{name}] Cannot list archived threads for {key}: {problem}");
        }
    }
    for thread in threads {
        let key = id(thread.known_field::<Value>("id").await?.as_ref());
        if key.is_empty() || seen.call("__contains__", [&key]).await? {
            continue;
        }
        let named = json!({"limit": most, "after": after, "seen_channels": seen});
        let messages = me.part_of_named(FIND_IN, [thread], named).await?;
        let messages = messages.part_of("__aiter__", ()).await?;
        while let Some(message) = next(&messages).await? {
            call.give::<IgnoredAny>(message).await?;
        }
    }
    Ok(())
}

/// A method that the object can have.
async fn function_of<'a>(of: &Live<'a>, name: &str) -> Step<Option<Live<'a>>> {
    let Some(method) = of.child(name).await? else {
        return Ok(None);
    };
    let is_one = method.function("builtins:callable", [&method]).await?;
    Ok(Some(method).filter(|_| is_one))
}

/// What an `async` list of Discord gives before it ends or fails.
async fn collect<'a>(ask: &Live<'a>, named: Value, into: &mut Vec<Live<'a>>) -> Step<()> {
    let list = ask.part_of_named("", (), named).await?;
    let list = list.part_of("__aiter__", ()).await?;
    while let Some(thing) = next(&list).await? {
        into.push(thing);
    }
    Ok(())
}

async fn all_of<'a>(ask: &Live<'a>, named: Value) -> Step<Vec<Live<'a>>> {
    let mut all = Vec::new();
    collect(ask, named, &mut all).await?;
    Ok(all)
}

/// Where the look in a channel starts: at the last message that the bot knows, or at the start of the time window.
async fn start_of<'a>(me: &Live<'a>, key: &str, after: &Live<'a>) -> Step<Live<'a>> {
    let last: Option<String> = me.call("_discord_recovery_cursor", [key]).await?;
    let Some(last) = last.and_then(|last| whole_number(&last.into())) else {
        return Ok(after.clone());
    };
    let is_later = async {
        if !after.is_one_of(&["datetime:datetime"]).await? {
            return Ok(true);
        }
        let of_last = me.other(&format!("{HERE}_discord_snowflake_time"));
        let of_last = of_last.part_of("", [last]).await?;
        me.function("operator:gt", (of_last, after)).await
    };
    if !is_later.await? {
        return Ok(after.clone());
    }
    me.other(&format!("{HERE}discord.Object"))
        .part_of_named("", (), json!({"id": last}))
        .await
}

/// Calls the function with an open connection. The first one makes the tables.
async fn ask<'a>(me: &Live<'a>) -> Step<Option<Live<'a>>> {
    let path = me.part_of("path", ()).await?;
    let named = json!({"timeout": 0.1});
    let base = me
        .other("plugins.platforms.discord.recovery:sqlite3.connect")
        .part_of_named("", [&path], named)
        .await?;
    let work = async {
        if !me.field::<bool>("_initialized").await? {
            me.call::<IgnoredAny>("_initialize", [&base]).await?;
            me.set("_initialized", true).await?;
            // A file system without rights for each person is no reason to stop.
            let own = me.function::<IgnoredAny>("os:chmod", (path, 0o600)).await;
            if let Err(error) = own
                && !crate::commands::step::is_a(me, &error, &["builtins:OSError"]).await?
            {
                return Err(error);
            }
        }
        let answer = me.given("fn").make("", [&base]).await?;
        base.call::<IgnoredAny>("commit", ()).await?;
        Ok(answer)
    };
    let answer = work.await;
    base.call::<IgnoredAny>("close", ()).await?;
    answer
}

async fn make_tables(base: &Live<'_>) -> Step<()> {
    base.other("sqlite_support:apply_wal_with_fallback")
        .call_named::<IgnoredAny>("", [base], json!({"db_label": "discord_recovery.db"}))
        .await?;
    base.make("executescript", [TABLES]).await?;
    let oldest = chrono::Utc::now() - chrono::TimeDelta::days(KEPT_DAYS);
    let oldest = [crate::time::iso(oldest)];
    for (table, time) in [
        ("discord_messages", "updated_at"),
        (
            "discord_recovery_scans",
            "COALESCE(completed_at, started_at)",
        ),
        ("discord_recovery_cursors", "updated_at"),
    ] {
        let forget = format!("DELETE FROM {table} WHERE {time} < ?");
        base.make(
            "execute",
            (forget, crate::rules::values::Tuple { items: &oldest }),
        )
        .await?;
    }
    Ok(())
}
