//! Small signs in Discord: the picture below a message while the agent works, "is typing", and the messages of the bot
//! that are only notices.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, id};
use crate::{
    commands::{
        function,
        loose::Items,
        step::{Step, except, new},
    },
    python::{str_of, strip, whole_number},
    rules::{Rule, live::Live, values::HermesPath},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter_reactions:DiscordReactionsMixin._add_reaction",
        |call| {
            put(
                &Live::argument(&call, "self"),
                "add_reaction",
                &call.get::<String>("emoji")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_reactions:DiscordReactionsMixin._remove_reaction",
        |call| {
            put(
                &Live::argument(&call, "self"),
                "remove_reaction",
                &call.get::<String>("emoji")?,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_reactions:DiscordReactionsMixin._reactions_enabled",
        |call| {
            let me = Live::argument(&call, "self");
            let args = ("reactions", "DISCORD_REACTIONS", "true");
            me.call_named::<Value>("_extra_or_env_flag", args, json!({"truthy": false}))
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_reactions:DiscordReactionsMixin._reaction_target",
        |call| {
            target(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "event"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_reactions:DiscordReactionsMixin.on_processing_start",
        |call| {
            let (me, event) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "event"),
            );
            async {
                let mut has_a_sign = false;
                if me.call("_reactions_enabled", ()).await?
                    && let Some(message) = message_of(&me, &event).await?
                {
                    has_a_sign = me.call("_add_reaction", (message, WORKS)).await?;
                }
                let record = me.part("_record_discord_processing_start").await?;
                let to_thread = me.other("asyncio:to_thread");
                to_thread
                    .call_named::<IgnoredAny>("", (record, event), json!({"emoji_ack": has_a_sign}))
                    .await?;
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_reactions:DiscordReactionsMixin.on_processing_complete",
        |call| {
            let (me, event) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "event"),
            );
            async {
                let outcome = me.given("outcome");
                let record = me.part("_record_discord_processing_complete").await?;
                me.function::<IgnoredAny>("asyncio:to_thread", (record, &event, &outcome))
                    .await?;
                if !me.call::<bool>("_reactions_enabled", ()).await? {
                    return Ok(());
                }
                let Some(message) = message_of(&me, &event).await? else {
                    return Ok(());
                };
                me.call::<IgnoredAny>("_remove_reaction", (&message, WORKS))
                    .await?;
                let sign = match outcome.field::<String>("value").await?.as_str() {
                    "success" => "✅",
                    "failure" => "❌",
                    _ => return Ok(()),
                };
                me.call::<IgnoredAny>("_add_reaction", (message, sign))
                    .await?;
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.stop_typing",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let tasks = me.part("_typing_tasks").await?;
                // The loop of Hermes takes its own task out of this list too, so both use one step.
                let Some(task) = tasks
                    .later("pop", (me.given("chat_id"), Value::Null))
                    .await?
                else {
                    return Ok(());
                };
                if task.is_true().await? {
                    task.call::<IgnoredAny>("cancel", ()).await?;
                    let all = me.other("asyncio:gather");
                    all.call_named::<IgnoredAny>("", [task], json!({"return_exceptions": true}))
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_DiscordNonConversationalMessageTracker.__init__",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                me.set("_max_tracked", me.given("max_tracked")).await?;
                let ids: Vec<String> = me.call("_load", ()).await?;
                let ids: Map<_, _> = ids.into_iter().map(|id| (id, Value::Null)).collect();
                me.set("_ids", ids).await?;
                // Two saves at the same time could bring old numbers back.
                me.set("_persist_lock", new("asyncio:Lock", (), json!({})))
                    .await
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_DiscordNonConversationalMessageTracker._state_path",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let home: HermesPath = me.function("hermes_constants:get_hermes_home", ()).await?;
                let path = home
                    .path
                    .join("gateway")
                    .join("discord_nonconversational_messages.json");
                Step::Ok(new("pathlib:Path", [path], json!({})))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_DiscordNonConversationalMessageTracker._load",
        |call| { known_notices(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:_DiscordNonConversationalMessageTracker._snapshot",
        |call| {
            newest(&Live::argument(&call, "self"))
                .await
                .map(|ids| json!(ids))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_DiscordNonConversationalMessageTracker._save",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let write = async {
                    let path = me.part_of("_state_path", ()).await?;
                    let write = me.other(&format!("{HERE}atomic_json_write"));
                    write
                        .call_named::<IgnoredAny>(
                            "",
                            (path, me.given("ids")),
                            json!({"indent": null}),
                        )
                        .await
                };
                if except(write.await)?.is_err() {
                    tracing::debug!("[Discord] Failed to save non-conversational Discord IDs");
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_DiscordNonConversationalMessageTracker.mark_many",
        |call| {
            let ids: Items<Value> = call.get("message_ids")?;
            remember(&Live::argument(&call, "self"), &ids.into_vec()).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:_DiscordNonConversationalMessageTracker.__contains__",
        |call| {
            let number: Value = call.get("message_id")?;
            let me = Live::argument(&call, "self");
            me.function::<bool>(
                "operator:contains",
                (me.given("self._ids"), id(Some(&number))),
            )
            .await
        }
    ),
];

const WORKS: &str = "👀";

/// Puts a small picture below a message, or takes the bot's own one away.
async fn put(me: &Live<'_>, method: &str, sign: &str) -> Step<bool> {
    let Some(message) = me.given_or_none("message") else {
        return Ok(false);
    };
    if !message.is_true().await?
        || !message
            .function::<bool>("builtins:hasattr", (&message, method))
            .await?
    {
        return Ok(false);
    }
    let mut args = vec![json!(sign)];
    if method == "remove_reaction" {
        match me.child("_client.user").await? {
            Some(user) if user.is_true().await? => args.push(json!(user)),
            _ => return Ok(false),
        }
    }
    match except(message.call::<IgnoredAny>(method, args).await)? {
        Ok(_) => Ok(true),
        Err(error) => {
            let name: String = me.field("name").await?;
            tracing::debug!("[{name}] {method} failed ({sign}): {}", error.text());
            Ok(false)
        }
    }
}

/// The message for the sign. A message that waited during a restart has only its number.
async fn target(me: &Live<'_>, event: &Live<'_>) -> Step<Value> {
    if let Some(message) = event.child("raw_message").await? {
        return Ok(json!(message));
    }
    if me.child("_client").await?.is_none() {
        return Ok(Value::Null);
    }
    let source = event.part("source").await?;
    // The first message of a new thread is in the channel above it.
    let is_above = source.part("auto_thread_created").await?.is_true().await?;
    let place: Value = source
        .field(if is_above {
            "parent_chat_id"
        } else {
            "chat_id"
        })
        .await?;
    let number: Value = event.field("message_id").await?;
    let find = async {
        let channel = me.part_of("_resolve_channel", [place]).await?;
        let number: Value = me.function("builtins:int", [&number]).await?;
        channel.part_of("get_partial_message", [number]).await
    };
    if let Ok(message) = except(find.await)? {
        Ok(json!(message))
    } else {
        let name: String = me.field("name").await?;
        tracing::debug!(
            "[{name}] No reaction target for message {}",
            str_of(&number)
        );
        Ok(Value::Null)
    }
}

/// The message for the sign, when it can have one.
async fn message_of<'a>(me: &Live<'a>, event: &Live<'a>) -> Step<Option<Live<'a>>> {
    let Some(message) = me.make("_reaction_target", [event]).await? else {
        return Ok(None);
    };
    let can: bool = message
        .function("builtins:hasattr", (&message, "add_reaction"))
        .await?;
    Ok(can.then_some(message))
}

async fn known_notices(me: &Live<'_>) -> Step<Vec<String>> {
    let path = me.part_of("_state_path", ()).await?;
    if !path.call::<bool>("exists", ()).await? {
        return Ok(Vec::new());
    }
    let read = path
        .call_named::<String>("read_text", (), json!({"encoding": "utf-8-sig"}))
        .await;
    let Some(state) = except(read)?
        .ok()
        .and_then(|text| crate::python::parse(&text).ok())
    else {
        tracing::debug!("[Discord] Failed to load non-conversational Discord IDs");
        return Ok(Vec::new());
    };
    let ids = state.as_array().into_iter().flatten().map(str_of);
    Ok(ids.filter(|id| !strip(id).is_empty()).collect())
}

/// The newest numbers. The bot forgets the oldest ones.
async fn newest(me: &Live<'_>) -> Step<Vec<String>> {
    let mut ids: Vec<String> = me
        .function("builtins:list", [me.part("_ids").await?])
        .await?;
    let most: Value = me.field("_max_tracked").await?;
    let most = whole_number(&most)
        .and_then(|most| usize::try_from(most).ok())
        .unwrap_or(usize::MAX);
    if ids.len() > most {
        ids.drain(..ids.len() - most);
        me.set("_ids", new("builtins:dict.fromkeys", [&ids], json!({})))
            .await?;
    }
    Ok(ids)
}

async fn remember(me: &Live<'_>, ids: &[Value]) -> Step<()> {
    let known = me.part("_ids").await?;
    let mut is_new = false;
    for number in ids {
        let number = id(Some(number));
        let number = strip(&number);
        if !number.is_empty() && !known.call::<bool>("__contains__", [number]).await? {
            known.put("", number, Value::Null).await?;
            is_new = true;
        }
    }
    if !is_new {
        return Ok(());
    }
    // One file at a time, and the newest list last. Else the file could lose the newest numbers.
    let work = async {
        let ids: Vec<String> = me.call("_snapshot", ()).await?;
        me.function::<IgnoredAny>("asyncio:to_thread", (me.part("_save").await?, ids))
            .await
            .map(|_| ())
    };
    me.hold("_persist_lock", work).await
}
