//! The commands of Discord, such as `/new` and `/skill`.

use std::collections::BTreeMap;

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, fields, id, is_a_discord, say};
use crate::gateway::{
    commands::{
        function,
        step::{Step, except, new},
    },
    python::{is_true, repr, str_of},
    rules::{
        HermesError, Rule,
        live::Live,
        values::{Object, Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._defer_unless_expired",
        |call| {
            let (me, press) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "interaction"),
            );
            async {
                let named = json!({"ephemeral": true});
                let error = match except(
                    press
                        .call_named::<IgnoredAny>("response.defer", (), named)
                        .await,
                )? {
                    Ok(_) => return Ok(true),
                    Err(error) => error,
                };
                if !me
                    .call::<bool>("_is_discord_unknown_interaction", [&error])
                    .await?
                {
                    return Err(error);
                }
                let line: String = me
                    .function(
                        "operator:mod",
                        (me.given("warn_fmt"), me.given("warn_args")),
                    )
                    .await?;
                tracing::warn!("{line}");
                Step::Ok(false)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._run_simple_slash",
        |call| {
            let (text, after): (String, Option<String>) =
                (call.get("command_text")?, call.get("followup_msg")?);
            run(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "interaction"),
                &text,
                after,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._apply_owner_only_visibility",
        |call| { hide_from_people(&Live::argument(&call, "tree")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._refresh_skill_catalog_state",
        |call| { read_skills(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.refresh_skill_group",
        |call| { refresh_skills(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._interaction_guild_id",
        |call| {
            let press = Live::argument(&call, "interaction");
            async {
                let mut number: Option<Value> = press.known_field("guild_id").await?;
                if number.is_none() {
                    number = press.known_field("channel.guild.id").await?;
                }
                Step::Ok(number.filter(is_true).map(|number| str_of(&number)))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._build_slash_event",
        |call| {
            let text: String = call.get("text")?;
            event(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "interaction"),
                &text,
            )
            .await
        }
    ),
];

/// Runs a command. Discord shows "thinking …" until the bot answers, and the bot removes that line at the end.
async fn run(me: &Live<'_>, press: &Live<'_>, text: &str, after: Option<String>) -> Step<()> {
    let first = text.split(' ').next().unwrap_or_default();
    // A problem with the log line must not stop the command.
    if let Ok(about) = except(who(press).await)? {
        let [person, channel, server] = about;
        tracing::info!(
            "[Discord] slash '{first}' invoked by id={person} channel={channel} guild={server}"
        );
    }
    // The check comes first, because a refused person can read the refusal only as the first answer.
    if !me
        .call::<bool>("_check_slash_authorization", (press, text))
        .await?
    {
        return Ok(());
    }
    let expired = "[Discord] slash %s: interaction expired before defer. \
                   Executing command anyway, skipping interaction followup.";
    let has_a_line: bool = me
        .call("_defer_unless_expired", (press, expired, first))
        .await?;
    let event = me.part_of("_build_slash_event", (press, text)).await?;
    me.call::<IgnoredAny>("handle_message", [event]).await?;
    if !has_a_line {
        return Ok(());
    }
    let finish = async {
        match after.filter(|after| !after.is_empty()) {
            Some(after) => {
                let text = say(me, &after, json!({})).await?;
                press
                    .call_named::<IgnoredAny>(
                        "edit_original_response",
                        (),
                        json!({"content": text}),
                    )
                    .await?;
            }
            None => {
                press
                    .call::<IgnoredAny>("delete_original_response", ())
                    .await?;
            }
        }
        Step::Ok(())
    };
    if let Err(error) = except(finish.await)? {
        tracing::debug!("Discord interaction cleanup failed: {}", error.text());
    }
    Ok(())
}

/// The numbers of the person, the channel and the server of a command, for the log.
async fn who(press: &Live<'_>) -> Step<[String; 3]> {
    let person: Value = press
        .function("builtins:getattr", (press.part("user").await?, "id", "?"))
        .await?;
    let own: Option<Value> = press.known_field("channel.id").await?;
    let rest = fields(press, &["channel_id", "guild_id"]).await?;
    let channel = own
        .filter(is_true)
        .or_else(|| rest.first().cloned())
        .unwrap_or_default();
    Ok([
        str_of(&person),
        str_of(&channel),
        str_of(rest.get(1).unwrap_or(&Value::Null)),
    ])
}

/// Hides all commands from people who do not manage the server. The check of each command stays the real gate.
async fn hide_from_people(tree: &Live<'_>) -> Step<()> {
    let nothing = match except(
        tree.other(&format!("{HERE}discord.Permissions"))
            .part_of("", [0])
            .await,
    )? {
        Ok(nothing) => nothing,
        Err(error) => {
            tracing::warn!(
                "[Discord] _apply_owner_only_visibility: cannot build Permissions(0): {}",
                error.text()
            );
            return Ok(());
        }
    };
    let commands = tree.part_of("get_commands", ()).await?;
    let mut count = 0;
    for index in 0..commands.length().await? {
        let Some(command) = commands.item(index).await? else {
            continue;
        };
        match except(command.set("default_permissions", &nothing).await)? {
            Ok(()) => count += 1,
            Err(error) => {
                let name: Value = command
                    .function("builtins:getattr", (&command, "name", "?"))
                    .await?;
                tracing::debug!(
                    "[Discord] Could not set default_permissions on {}: {}",
                    repr(&name),
                    error.text()
                );
            }
        }
    }
    tracing::info!(
        "[Discord] Hid {count} slash command(s) from non-admin guild members \
         (opt-in defense in depth via DISCORD_HIDE_SLASH_COMMANDS)."
    );
    Ok(())
}

/// A skill for the list of `/skill`: its name, what it does and its command.
type Skill = Tuple<(String, String, String)>;

/// Reads the skills on the disk again. The list of `/skill` shows them at once.
async fn read_skills(me: &Live<'_>) -> Step<()> {
    let taken: Option<Set<String>> = me.known_field("_skill_group_reserved_names").await?;
    let taken = taken.unwrap_or(Set {
        items: Vec::new(),
        is_frozen: false,
    });
    let read = me.other("hermes_cli.commands_platforms:discord_skill_commands_by_category");
    let Tuple {
        items: (groups, mut skills, hidden),
    } = read
        .call_named::<Tuple<(Map<String, Value>, Vec<Skill>, Value)>>(
            "",
            (),
            json!({"reserved_names": taken}),
        )
        .await?;
    for (_, group) in groups {
        let group: Vec<Skill> = serde_json::from_value(group)
            .map_err(|error| HermesError::new("builtins:ValueError", error.to_string()))?;
        skills.extend(group);
    }
    skills.sort_by(|a, b| a.items.0.cmp(&b.items.0));
    let known: BTreeMap<&str, Value> = skills
        .iter()
        .map(
            |Tuple {
                 items: (name, about, command),
             }| (name.as_str(), json!({"$tuple": [about, command]})),
        )
        .collect();
    me.set("_skill_entries", &skills).await?;
    me.set("_skill_lookup", known).await?;
    me.set("_skill_group_hidden_count", hidden).await
}

/// The number of skills after a new look at the disk, and the number of those that Discord cannot show.
async fn refresh_skills(me: &Live<'_>) -> Step<Value> {
    let name: String = me.field("name").await?;
    let read = me.part("_refresh_skill_catalog_state").await?;
    let done = me.function::<()>("asyncio:to_thread", [read]).await;
    let count = async || match me.child("_skill_entries").await? {
        Some(skills) => Step::Ok(skills.length().await?),
        None => Ok(0),
    };
    if let Err(error) = except(done)? {
        tracing::warn!(
            "[{name}] Failed to refresh /skill autocomplete after reload: {}",
            error.text()
        );
        return Ok(json!({"$tuple": [count().await?, 0]}));
    }
    let (count, hidden): (usize, Value) =
        (count().await?, me.field("_skill_group_hidden_count").await?);
    tracing::info!(
        "[{name}] Refreshed /skill autocomplete: {count} skill(s) available ({} filtered)",
        str_of(&hidden)
    );
    Ok(json!({"$tuple": [count, hidden]}))
}

/// A command as a message for the gateway.
async fn event(me: &Live<'_>, press: &Live<'_>, text: &str) -> Step<Value> {
    let channel = press.child("channel").await?;
    let is_a = async |class: &str| match &channel {
        Some(channel) => is_a_discord(channel, class).await,
        None => Ok(false),
    };
    let (is_private, is_thread) = (is_a("DMChannel").await?, is_a("Thread").await?);
    let person = press.part("user").await?;
    let number = str_of(&press.field("channel_id").await?);
    // The name must be the same as for a message, because the agent sees it at the start of each chat.
    let (kind, name): (_, Value) = if is_private {
        ("dm", person.field("name").await?)
    } else if is_thread {
        (
            "thread",
            me.call("_format_thread_chat_name", [&channel]).await?,
        )
    } else {
        ("group", place_name(channel.as_ref()).await?)
    };
    let named = json!({"is_thread": is_thread});
    let topic: Value = me
        .call_named("_get_effective_topic", [&channel], named)
        .await?;
    let parent: Value = if is_thread {
        me.call("_get_parent_channel_id", [&channel]).await?
    } else {
        Value::Null
    };
    let parent = Some(id(Some(&parent))).filter(|parent| !parent.is_empty());
    let named = json!({
        "chat_id": number, "chat_name": name, "chat_type": kind,
        "user_id": str_of(&person.field("id").await?),
        "user_name": person.child("display_name").await?,
        "thread_id": is_thread.then_some(&number), "chat_topic": topic,
        "guild_id": me.call::<Value>("_interaction_guild_id", [press]).await?,
        "parent_chat_id": parent,
        "role_authorized": me.call::<Value>("_slash_role_grant", [press]).await?,
    });
    let source = me.part_of_named("build_source", (), named).await?;
    let word = if text.starts_with('/') {
        "COMMAND"
    } else {
        "TEXT"
    };
    let place = (&number, &parent);
    let named = json!({
        "text": text,
        "message_type": Object::name(&format!("gateway.platforms.event:MessageType.{word}")),
        "source": source,
        "raw_message": press,
        "channel_prompt": me.call::<Value>("_resolve_channel_prompt", place).await?,
        "auto_skill": me.call::<Value>("_resolve_channel_skills", place).await?,
    });
    Ok(new(&format!("{HERE}MessageEvent"), (), named))
}

/// The name of a channel, with the name of its server.
async fn place_name(channel: Option<&Live<'_>>) -> Step<Value> {
    let Some(channel) = channel else {
        return Ok("".into());
    };
    let has = async |name: &str| {
        channel
            .function::<bool>("builtins:hasattr", (channel, name))
            .await
    };
    if !has("name").await? {
        return Ok("".into());
    }
    let name: Value = channel.field("name").await?;
    Ok(match channel.child("guild").await? {
        Some(server) if server.is_true().await? => format!(
            "{} / #{}",
            str_of(&server.field("name").await?),
            str_of(&name)
        )
        .into(),
        _ => name,
    })
}
