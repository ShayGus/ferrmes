//! The threads that the bot starts in Discord.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{HERE, id, is_a_discord, say};
use crate::gateway::{
    commands::{
        function,
        step::{Step, except},
    },
    pattern::Pattern,
    python::{first_letters, is_true, repr, str_of, strip, whole_number, words},
    rules::{Rule, live::Live, values::Set},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._get_parent_channel_id",
        |call| { above(&Live::argument(&call, "channel")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._is_forum_parent",
        |call| { is_a_forum(Live::optional(&call, "channel").as_ref()).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._get_effective_topic",
        |call| {
            let is_thread: bool = call.get("is_thread")?;
            let (me, channel) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "channel"),
            );
            async {
                let topic: Value = channel.known_field("topic").await?.unwrap_or_default();
                if is_thread
                    && !is_true(&topic)
                    && let Some(parent) = channel.child("parent").await?
                    && me.call("_is_forum_parent", [&parent]).await?
                {
                    return Ok(parent.known_field("topic").await?.unwrap_or_default());
                }
                Step::Ok(topic)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._resolve_channel",
        |call| {
            channel(&Live::argument(&call, "self"), call.get("channel_id")?)
                .await
                .map(|channel| json!(channel))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._thread_parent_channel",
        |call| {
            let channel = Live::argument(&call, "channel");
            channel
                .child("parent")
                .await
                .map(|parent| json!(parent.unwrap_or(channel)))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._resolve_interaction_channel",
        |call| {
            let (me, press) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "interaction"),
            );
            async {
                if let Some(channel) = press.child("channel").await? {
                    return Ok(Some(channel));
                }
                let number: Option<Value> = press.known_field("channel_id").await?;
                let (Some(client), Some(number)) = (
                    me.child("_client").await?,
                    number.filter(|number| !number.is_null()),
                ) else {
                    return Ok(None);
                };
                let number: Value = me.function("builtins:int", [number]).await?;
                if let Some(channel) = client.make("get_channel", [&number]).await? {
                    return Ok(Some(channel));
                }
                except(client.make("fetch_channel", [&number]).await)
                    .map(|channel| channel.ok().flatten())
            }
            .await
            .map(|channel| json!(channel))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._create_thread",
        |call| {
            let (name, text): (Option<String>, Option<String>) =
                (call.get("name")?, call.get("message")?);
            let minutes: Value = call.get("auto_archive_duration")?;
            let me = Live::argument(&call, "self");
            for_a_command(
                &me,
                &name.unwrap_or_default(),
                &text.unwrap_or_default(),
                &minutes,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._thread_created",
        |call| {
            made(
                &Live::argument(&call, "thread"),
                &call.get::<String>("name")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._derive_auto_thread_name",
        |call| {
            let text: Option<String> = call.get("content")?;
            first_name(&Live::argument(&call, "self"), &text.unwrap_or_default()).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._stamp_auto_thread_name",
        |call| {
            let thread = Live::argument(&call, "thread");
            // Some threads take no new field.
            except(thread.set(FIRST_NAME, thread.given("thread_name")).await).map(|_| json!(thread))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._auto_create_thread",
        |call| {
            for_a_message(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "message"),
            )
            .await
            .map(|thread| json!(thread))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.rename_thread",
        |call| {
            let (thread, name): (Value, Value) = (call.get("thread_id")?, call.get("name")?);
            let expected: Option<String> = call.get("only_if_current_name")?;
            rename(
                &Live::argument(&call, "self"),
                &thread,
                &id(Some(&name)),
                expected,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.create_handoff_thread",
        |call| {
            let (parent, name): (Value, Option<String>) =
                (call.get("parent_chat_id")?, call.get("name")?);
            for_a_hand_off(
                &Live::argument(&call, "self"),
                &parent,
                &name.unwrap_or_default(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._handle_thread_create_slash",
        |call| { by_command(&Live::argument(&call, "self"), &call.get::<String>("name")?).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._dispatch_thread_session",
        |call| {
            first_message(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "thread"),
                &call.get::<String>("text")?,
            )
            .await
        }
    ),
];

/// The field with the name that the bot gave a thread. The bot changes the name later only when no person did.
const FIRST_NAME: &str = "_hermes_auto_thread_initial_name";
/// The number of Discord for the kind of a channel that has only threads.
const FORUM: i64 = 15;
/// The most letters in the title of a thread.
const MOST_IN_A_TITLE: usize = 80;

/// The number of the channel that a thread is in.
async fn above(channel: &Live<'_>) -> Step<Option<String>> {
    for path in ["parent.id", "parent_id"] {
        if let Some(number) = channel
            .known_field::<Value>(path)
            .await?
            .filter(|number| !number.is_null())
        {
            return Ok(Some(str_of(&number)));
        }
    }
    Ok(None)
}

async fn is_a_forum(channel: Option<&Live<'_>>) -> Step<bool> {
    let Some(channel) = channel else {
        return Ok(false);
    };
    let class = channel
        .other(&format!("{HERE}discord"))
        .child("ForumChannel")
        .await?;
    if let Some(class) = class
        && class.is_true().await?
        && channel
            .function("builtins:isinstance", (channel, class))
            .await?
    {
        return Ok(true);
    }
    let kind: Option<Value> = match channel.known_field("type.value").await? {
        Some(kind) => Some(kind),
        None => channel.known_field("type").await?,
    };
    Ok(kind.is_some_and(|kind| kind.as_i64() == Some(FORUM)))
}

/// A channel by its number or by its address in the browser.
async fn channel<'a>(me: &Live<'a>, number: Value) -> Step<Option<Live<'a>>> {
    let mut number = number;
    if let Value::String(text) = &number {
        let found: Option<String> = me
            .function(
                &format!("{HERE}discord_channel_id_from_link"),
                [strip(text)],
            )
            .await?;
        if let Some(found) = found.filter(|found| !found.is_empty()) {
            number = found.into();
        }
    }
    let client = me.part("_client").await?;
    let number: Value = me.function("builtins:int", [number]).await?;
    if let Some(channel) = client.make("get_channel", [&number]).await?
        && channel.is_true().await?
    {
        return Ok(Some(channel));
    }
    client.make("fetch_channel", [number]).await
}

/// Starts a thread for the command `/thread`. When Discord refuses, the bot writes a message and starts the thread there.
async fn for_a_command(me: &Live<'_>, name: &str, text: &str, minutes: &Value) -> Step<Value> {
    let name = strip(name);
    let refuse = async |key: &str, named: Value| {
        let text = say(me, &format!("platform.discord.command.thread.{key}"), named).await?;
        Step::Ok(json!({"error": text}))
    };
    if name.is_empty() {
        return refuse("error_name_required", json!({})).await;
    }
    let known: Set<i64> = me
        .other(&format!("{HERE}VALID_THREAD_AUTO_ARCHIVE_MINUTES"))
        .field("")
        .await?;
    if !known
        .items
        .iter()
        .any(|known| minutes.as_i64() == Some(*known))
    {
        let mut known = known.items;
        known.sort_unstable();
        let known: Vec<String> = known.iter().map(i64::to_string).collect();
        return refuse(
            "error_invalid_archive",
            json!({"allowed": known.join(", ")}),
        )
        .await;
    }
    let Some(channel) = me
        .make("_resolve_interaction_channel", [me.given("interaction")])
        .await?
    else {
        return refuse("error_no_channel", json!({})).await;
    };
    if is_a_discord(&channel, "DMChannel").await? {
        return refuse("error_dm_not_supported", json!({})).await;
    }
    let Some(parent) = me.make("_thread_parent_channel", [channel]).await? else {
        return refuse("error_no_parent", json!({})).await;
    };
    let person: Option<Value> = me
        .given("interaction")
        .known_field("user.display_name")
        .await?;
    let person = person
        .filter(is_true)
        .map_or_else(|| "unknown user".to_owned(), |person| str_of(&person));
    let named = json!({
        "name": name, "auto_archive_duration": minutes, "reason": format!("Requested by {person} via /thread"),
    });
    let text = strip(text);
    let direct = async {
        let thread = parent
            .part_of_named("create_thread", (), named.clone())
            .await?;
        if !text.is_empty() {
            thread.call::<IgnoredAny>("send", [text]).await?;
        }
        me.call::<Value>("_thread_created", (thread, name)).await
    };
    let first = match except(direct.await)? {
        Ok(answer) => return Ok(answer),
        Err(error) => error,
    };
    let other = async {
        let text = if text.is_empty() {
            say(
                me,
                "platform.discord.thread.seed_message",
                json!({"name": name}),
            )
            .await?
        } else {
            text.to_owned()
        };
        let message = parent.part_of("send", [text]).await?;
        let thread = message
            .part_of_named("create_thread", (), named.clone())
            .await?;
        me.call::<Value>("_thread_created", (thread, name)).await
    };
    match except(other.await)? {
        Ok(answer) => Ok(answer),
        Err(error) => {
            refuse(
                "error_both_failed",
                json!({"direct_error": first.text(), "fallback_error": error.text()}),
            )
            .await
        }
    }
}

async fn made(thread: &Live<'_>, name: &str) -> Step<Value> {
    let number: Value = thread.field("id").await?;
    let own: Option<Value> = thread.known_field("name").await?;
    let name = own.filter(is_true).unwrap_or_else(|| name.into());
    Ok(
        json!({"success": true, "thread_id": str_of(&number), "thread_name": name, "thread": thread}),
    )
}

/// The first name of a thread: the start of the message, without the mentions. The agent finds a better one later.
async fn first_name(me: &Live<'_>, text: &str) -> Step<String> {
    static MENTION: Pattern = Pattern::new(r"<@[!&]?\d+>|<#\d+>", "");
    const MOST: usize = 80;
    let text = MENTION.remove(strip(text));
    let text = words(&text).collect::<Vec<_>>().join(" ");
    if text.is_empty() {
        return say(me, "platform.discord.thread.default_name", json!({})).await;
    }
    Ok(if text.chars().count() > MOST {
        format!("{}...", first_letters(&text, MOST - 3))
    } else {
        text
    })
}

/// Starts a thread for a message that names the bot. Most errors are gone after a moment, so the bot tries two times.
async fn for_a_message<'a>(me: &Live<'a>, message: &Live<'a>) -> Step<Option<Live<'a>>> {
    let text: Value = message.field("content").await?;
    let name: String = me
        .call("_derive_auto_thread_name", [id(Some(&text))])
        .await?;
    let person: Option<Value> = message.known_field("author.display_name").await?;
    let person = person
        .filter(is_true)
        .map_or_else(|| "unknown user".to_owned(), |person| str_of(&person));
    let reason = format!("Auto-threaded from mention by {person}");
    let mut errors = (String::new(), String::new());
    for is_first in [true, false] {
        let named = json!({"name": name, "auto_archive_duration": 1440});
        let direct = async {
            let thread = message.part_of_named("create_thread", (), named).await?;
            me.part_of("_stamp_auto_thread_name", (thread, &name)).await
        };
        match except(direct.await)? {
            Ok(thread) => return Ok(Some(thread)),
            Err(error) => errors.0 = error.text(),
        }
        let named = json!({"name": name, "auto_archive_duration": 1440, "reason": reason});
        let other = async {
            let text = say(
                me,
                "platform.discord.thread.seed_message",
                json!({"name": name}),
            )
            .await?;
            let message = message.part_of("channel.send", [text]).await?;
            let thread = message.part_of_named("create_thread", (), named).await?;
            me.part_of("_stamp_auto_thread_name", (thread, &name)).await
        };
        match except(other.await)? {
            Ok(thread) => return Ok(Some(thread)),
            Err(error) => errors.1 = error.text(),
        }
        if is_first {
            me.function::<()>(&format!("{HERE}asyncio.sleep"), [0.75])
                .await?;
        }
    }
    let name: String = me.field("name").await?;
    tracing::warn!(
        "[{name}] Auto-thread creation failed after retry. Direct error: {}. Fallback error: {}",
        errors.0,
        errors.1
    );
    Ok(None)
}

async fn is_ready(me: &Live<'_>) -> Step<bool> {
    Ok(me.child("_client").await?.is_some()
        && me
            .other(&format!("{HERE}DISCORD_AVAILABLE"))
            .is_true()
            .await?)
}

async fn known_or_asked<'a>(me: &Live<'a>, number: i64) -> Step<Live<'a>> {
    let client = me.part("_client").await?;
    match client.make("get_channel", [number]).await? {
        Some(channel) => Ok(channel),
        None => client.part_of("fetch_channel", [number]).await,
    }
}

/// Gives a thread the title that the agent found. `expected` is the name that it must still have.
async fn rename(
    me: &Live<'_>,
    thread: &Value,
    title: &str,
    expected: Option<String>,
) -> Step<bool> {
    if !is_ready(me).await? {
        return Ok(false);
    }
    let Some(number) = whole_number(&str_of(thread).into()) else {
        return Ok(false);
    };
    let mut title = words(title).collect::<Vec<_>>().join(" ");
    if title.is_empty() {
        return Ok(false);
    }
    if title.encode_utf16().count() > MOST_IN_A_TITLE {
        let cut: String = me
            .function(
                "gateway.platforms.base:_prefix_within_utf16_limit",
                (&title, MOST_IN_A_TITLE - 3),
            )
            .await?;
        title = format!("{}...", super::super::text::strip_end(&cut));
    }
    let (name, shown): (String, String) = (me.field("name").await?, str_of(thread));
    let Ok(place) = except(known_or_asked(me, number).await)? else {
        tracing::debug!("[{name}] Failed to resolve Discord thread {shown} for rename");
        return Ok(false);
    };
    let now: Value = place.known_field("name").await?.unwrap_or_default();
    if let Some(expected) = &expected
        && now != *expected
    {
        tracing::info!(
            "[{name}] Discord semantic thread rename skipped for {shown}: current name {} != expected {}",
            repr(&now),
            repr(&expected.as_str().into())
        );
        return Ok(false);
    }
    if now == title {
        return Ok(true);
    }
    if place.child("edit").await?.is_none() {
        return Ok(false);
    }
    let change = async {
        let named = json!({"name": title, "reason": "Hermes semantic session title"});
        place
            .call_named::<IgnoredAny>("edit", (), named)
            .await
            .map(|_| ())
    };
    let done = match &expected {
        // Discord tells the bot about each new name. With this the bot knows its own one.
        Some(expected) => {
            let args = (number.to_string(), expected, &title);
            me.part("_semantic_thread_renames")
                .await?
                .within("attempt", args, change)
                .await
        }
        None => change.await,
    };
    Ok(if let Ok(()) = except(done)? {
        tracing::info!(
            "[{name}] Renamed Discord thread {shown} from {} to {}",
            repr(&now),
            repr(&title.into())
        );
        true
    } else {
        tracing::debug!("[{name}] Failed to rename Discord thread {shown}");
        false
    })
}

/// Starts a thread for a chat that comes from another place. A private chat and a thread can have none.
async fn for_a_hand_off(me: &Live<'_>, parent: &Value, title: &str) -> Step<Option<String>> {
    if !is_ready(me).await? {
        return Ok(None);
    }
    let Some(number) = whole_number(parent) else {
        return Ok(None);
    };
    let (name, shown): (String, String) = (me.field("name").await?, str_of(parent));
    let parent = match except(known_or_asked(me, number).await)? {
        Ok(parent) => parent,
        Err(error) => {
            tracing::warn!(
                "[{name}] Handoff thread: cannot resolve parent {shown}: {}",
                error.text()
            );
            return Ok(None);
        }
    };
    if is_a_discord(&parent, "DMChannel").await? {
        tracing::info!(
            "[{name}] Handoff thread: parent {shown} is a DM; threads not supported here"
        );
        return Ok(None);
    }
    let title = first_letters(strip(if title.is_empty() { "handoff" } else { title }), 80);
    let title = if title.is_empty() { "handoff" } else { title };
    let named =
        json!({"name": title, "auto_archive_duration": 1440, "reason": "Hermes session handoff"});
    let number_of = async |thread: Live<'_>| Step::Ok(str_of(&thread.field("id").await?));
    let direct = async {
        if parent.child("create_thread").await?.is_none() {
            return Ok(None);
        }
        let mut named = named.clone();
        if !me.call::<bool>("_is_forum_parent", [&parent]).await? {
            // Without a kind, `discord.py` makes a private thread.
            named["type"] = json!(me.other(&format!("{HERE}discord.ChannelType.public_thread")));
        }
        number_of(parent.part_of_named("create_thread", (), named).await?)
            .await
            .map(Some)
    };
    match except(direct.await)? {
        Ok(Some(thread)) => return Ok(Some(thread)),
        Ok(None) => {}
        Err(error) => tracing::debug!(
            "[{name}] Handoff thread: direct create failed ({}); trying seed-message fallback",
            error.text()
        ),
    }
    let other = async {
        let Some(send) = parent.child("send").await? else {
            return Ok(None);
        };
        let text = say(
            me,
            "platform.discord.thread.handoff_seed",
            json!({"name": title}),
        )
        .await?;
        let message = send.part_of("", [text]).await?;
        number_of(
            message
                .part_of_named("create_thread", (), named.clone())
                .await?,
        )
        .await
        .map(Some)
    };
    match except(other.await)? {
        Ok(thread) => Ok(thread),
        Err(error) => {
            tracing::warn!(
                "[{name}] Handoff thread: both create paths failed for parent {shown}: {}",
                error.text()
            );
            Ok(None)
        }
    }
}

/// The command `/thread`: a new thread, and a chat with the agent in it.
async fn by_command(me: &Live<'_>, name: &str) -> Step<()> {
    let press = me.given("interaction");
    if !me
        .call::<bool>("_check_slash_authorization", (&press, "/thread"))
        .await?
    {
        return Ok(());
    }
    let warning = "[Discord] /thread: interaction expired before defer. Creating the thread anyway, skipping \
                   interaction followups.";
    let can_answer: bool = me.call("_defer_unless_expired", (&press, warning)).await?;
    let named = json!({
        "name": name, "message": me.given("message"), "auto_archive_duration": me.given("auto_archive_duration"),
    });
    let made = me.part_of_named("_create_thread", [&press], named).await?;
    let read = async |name: &str| made.call::<Value>("get", [name]).await;
    let tell = async |key: &str, named: Value| {
        let text = say(me, &format!("platform.discord.command.thread.{key}"), named).await?;
        press
            .call_named::<IgnoredAny>("followup.send", [text], json!({"ephemeral": true}))
            .await
            .map(|_| ())
    };
    if !is_true(&read("success").await?) {
        let mut problem = read("error").await?;
        if !is_true(&problem) {
            problem = say(
                me,
                "platform.discord.command.thread.error_unknown",
                json!({}),
            )
            .await?
            .into();
        }
        return if can_answer {
            tell("failed", json!({"error": problem})).await
        } else {
            Ok(())
        };
    }
    let thread = Some(read("thread_id").await?).filter(is_true);
    if can_answer {
        let link = match &thread {
            Some(thread) => format!("<#{}>", str_of(thread)),
            None => format!("**{}**", str_of(&read("thread_name").await?)),
        };
        tell("created", json!({"link": link})).await?;
    }
    let Some(thread) = thread else { return Ok(()) };
    me.call::<IgnoredAny>("_threads.mark_async", [thread])
        .await?;
    let text: Option<String> = me.given("message").field("").await?;
    let text = text.unwrap_or_default();
    if !strip(&text).is_empty() {
        let thread = made.part_of("__getitem__", ["thread"]).await?;
        me.call::<IgnoredAny>("_dispatch_thread_session", (press, thread, strip(&text)))
            .await?;
    }
    Ok(())
}

/// Gives the agent the first message of a thread that a command started.
async fn first_message(me: &Live<'_>, thread: &Live<'_>, text: &str) -> Step<()> {
    let press = me.given("interaction");
    let number = str_of(&thread.field("id").await?);
    let above: Option<String> = me.call("_get_parent_channel_id", [thread]).await?;
    let above = above.filter(|above| !above.is_empty());
    let person = press.part("user").await?;
    let named = json!({
        "chat_id": number, "chat_name": me.call::<Value>("_format_thread_chat_name", [thread]).await?,
        "chat_type": "thread", "user_id": str_of(&person.field("id").await?),
        "user_name": person.field::<Value>("display_name").await?, "thread_id": number,
        "chat_topic": me.call_named::<Value>("_get_effective_topic", [thread], json!({"is_thread": true})).await?,
        "guild_id": me.call::<Value>("_interaction_guild_id", [&press]).await?, "parent_chat_id": above,
        "role_authorized": me.call::<Value>("_slash_role_grant", [&press]).await?,
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let named = json!({
        "text": text, "message_type": me.other("gateway.platforms.event:MessageType.TEXT"), "source": source,
        "raw_message": press, "auto_skill": me.call::<Value>("_resolve_channel_skills", (&number, &above)).await?,
        "channel_prompt": me.call::<Value>("_resolve_channel_prompt", (&number, &above)).await?,
    });
    let event = me
        .other(&format!("{HERE}MessageEvent"))
        .part_of_named("", (), named)
        .await?;
    me.call::<IgnoredAny>("handle_message", [event])
        .await
        .map(|_| ())
}
