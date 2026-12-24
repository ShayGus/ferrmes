//! The names of channels, threads and people in Discord.

use std::collections::{BTreeMap, BTreeSet};

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, fields, id, is_a_discord};
use crate::gateway::{
    commands::{
        function,
        step::{Step, except, read},
    },
    python::{is_true, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Set, Tuple},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter.get_chat_info",
        |call| {
            let chat: Value = call.get("chat_id")?;
            about(&Live::argument(&call, "self"), &str_of(&chat)).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._resolve_allowed_usernames",
        |call| { find_people(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_thread_titles:SemanticThreadRenames.observe_event",
        |call| {
            let (thread, name): (String, String) = (call.get("thread_id")?, call.get("name")?);
            let known = Live::argument(&call, "self");
            async {
                let Some(rename) = Rename::of(&known, &thread).await? else {
                    return Ok(());
                };
                if name == rename.last {
                    return Ok(());
                }
                if rename.last == rename.replaced && name == rename.title {
                    rename.record.set("last_event_name", name).await
                } else {
                    rename.forget(&known, &thread).await
                }
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_thread_titles:SemanticThreadRenames.display_name",
        |call| {
            let (thread, name): (String, String) = (call.get("thread_id")?, call.get("name")?);
            let known = Live::argument(&call, "self");
            async {
                let Some(rename) = Rename::of(&known, &thread).await? else {
                    return Ok(name);
                };
                if name == rename.title {
                    rename.record.set("title_seen", true).await?;
                    return Ok(rename.replaced);
                }
                // Until the bot saw the title, an old name can come from a list that is late.
                if rename.is_seen || name != rename.replaced {
                    rename.forget(&known, &thread).await?;
                }
                Step::Ok(name)
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_thread_titles:DiscordThreadTitlesMixin._on_platform_raw_thread_update",
        |call| {
            let (me, change) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "payload"),
            );
            async {
                let name: Value = change.call("data.get", ["name"]).await?;
                if name.is_string() {
                    let thread = str_of(&change.field("thread_id").await?);
                    me.call::<()>("_semantic_thread_renames.observe_event", (thread, name))
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_thread_titles:DiscordThreadTitlesMixin._format_thread_chat_name",
        |call| {
            name_of_a_thread(
                &Live::argument(&call, "self"),
                Live::optional(&call, "thread").as_ref(),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_thread_titles:DiscordThreadTitlesMixin._guild_channel_labels",
        |call| {
            let (me, channel) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "channel"),
            );
            async {
                if is_a_discord(&channel, "Thread").await? {
                    let name: Value = me.call("_format_thread_chat_name", [&channel]).await?;
                    let named = json!({"is_thread": true});
                    let topic: Value = me
                        .call_named("_get_effective_topic", [&channel], named)
                        .await?;
                    return Ok(json!({"$tuple": [name, topic]}));
                }
                let number: Value = channel.field("id").await?;
                let args = (&channel, "name", str_of(&number));
                let mut name: Value = channel.function("builtins:getattr", args).await?;
                if let Some(server) = channel.child("guild").await?
                    && server.is_true().await?
                {
                    let server: Value = server.field("name").await?;
                    name = format!("{} / #{}", str_of(&server), str_of(&name)).into();
                }
                let topic: Value = me.call("_get_effective_topic", [&channel]).await?;
                Step::Ok(json!({"$tuple": [name, topic]}))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_voice_info:DiscordVoiceInfoMixin._bind_voice_text_channel",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let server = me.given("guild_id");
                let source = me.given_or_none("source");
                if let Some(channel) = me.given_or_none("text_channel_id") {
                    let places = me.part("_voice_text_channels").await?;
                    let before: Value = places.call("get", [&server]).await?;
                    let now: Value = channel.field("").await?;
                    if !before.is_null() && before != now {
                        me.call::<IgnoredAny>("discard_pending_voice_input", [&server])
                            .await?;
                        if source.is_none() {
                            me.call::<IgnoredAny>("_voice_sources.pop", (&server, Value::Null))
                                .await?;
                        }
                    }
                    places.call::<()>("__setitem__", (&server, now)).await?;
                }
                if let Some(source) = source {
                    me.call::<()>("_voice_sources.__setitem__", (server, source))
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_voice_info:DiscordVoiceInfoMixin.get_voice_channel_info",
        |call| { in_the_call(&Live::argument(&call, "self")).await }
    ),
    function!(
        "plugins.platforms.discord.adapter_voice_info:DiscordVoiceInfoMixin.get_voice_channel_context",
        |call| {
            let me = Live::argument(&call, "self");
            async {
                let info: Value = me
                    .call("get_voice_channel_info", [me.given("guild_id")])
                    .await?;
                if !is_true(&info) {
                    return Ok(String::new());
                }
                let mut lines = vec![format!(
                    "[Voice channel: #{} — {} participant(s)]",
                    str_of(&info["channel_name"]),
                    info["member_count"]
                )];
                for person in info["members"].as_array().into_iter().flatten() {
                    let state = if is_true(&person["is_speaking"]) {
                        " (speaking)"
                    } else {
                        ""
                    };
                    lines.push(format!("  - {}{state}", str_of(&person["display_name"])));
                }
                Step::Ok(lines.join("\n"))
            }
            .await
        }
    ),
];

/// The name, the kind and the server of a chat.
async fn about(me: &Live<'_>, chat: &str) -> Step<Value> {
    if me.child("_client").await?.is_none() {
        return Ok(json!({"name": "Unknown", "type": "dm"}));
    }
    let read = async {
        let channel = me.make("_resolve_channel", [me.given("chat_id")]).await?;
        let channel = match channel {
            Some(channel) if channel.is_true().await? => channel,
            _ => return Ok(json!({"name": chat, "type": "dm"})),
        };
        let server = match channel.child("guild").await? {
            Some(server) if server.is_true().await? => Some(server),
            _ => None,
        };
        let server: Option<(Value, Value)> = match &server {
            Some(server) => Some(read::<Tuple<_>>(server, &["id", "name"]).await?.items),
            None => None,
        };
        let (kind, name): (_, Value) = if is_a_discord(&channel, "DMChannel").await? {
            let person: Option<Value> = channel.known_field("recipient.name").await?;
            ("dm", person.unwrap_or_else(|| chat.into()))
        } else if is_a_discord(&channel, "Thread").await? {
            ("thread", channel.field("name").await?)
        } else if is_a_discord(&channel, "TextChannel").await? {
            let own = format!("#{}", str_of(&channel.field("name").await?));
            let name = server
                .as_ref()
                .map(|(_, name)| format!("{} / {own}", str_of(name)));
            ("channel", name.unwrap_or(own).into())
        } else {
            (
                "channel",
                channel
                    .function("builtins:getattr", (&channel, "name", chat))
                    .await?,
            )
        };
        let (number, server) = server.map_or((None, Value::Null), |(number, name)| {
            (Some(str_of(&number)), name)
        });
        Step::Ok(json!({"name": name, "type": kind, "guild_id": number, "guild_name": server}))
    };
    match except(read.await)? {
        Ok(about) => Ok(about),
        Err(error) => {
            let (name, error): (String, _) = (me.field("name").await?, error.text());
            tracing::error!("[{name}] Failed to get chat info for {chat}: {error}");
            Ok(json!({"name": chat, "type": "dm", "error": error}))
        }
    }
}

/// The names in the list of the owner become numbers. Only the name of the account counts: a person can choose the name
/// that a server shows, and copy one of the list.
async fn find_people(me: &Live<'_>) -> Step<()> {
    let known: Option<Map<String, Value>> = me.known_field("_username_to_id").await?;
    let entries: Option<Set<String>> = me.field("_allowed_user_ids").await?;
    let entries = entries.map(|set| set.items).unwrap_or_default();
    // After a new start of the connection the list has numbers already. The bot keeps the names that they stand for.
    let mut names: BTreeMap<String, String> = known
        .unwrap_or_default()
        .into_iter()
        .map(|(name, number)| (name, str_of(&number)))
        .filter(|(_, number)| entries.contains(number))
        .collect();
    let keep = async |names: &BTreeMap<String, String>| {
        me.set("_username_to_id", names).await?;
        let numbers: Vec<String> = names
            .values()
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        me.set(
            "_username_resolved_ids",
            Set {
                items: numbers,
                is_frozen: false,
            },
        )
        .await
    };
    keep(&names).await?;
    let client = me.child("_client").await?;
    let (mut numbers, mut open) = (BTreeSet::new(), BTreeSet::new());
    for entry in &entries {
        let is_number = !entry.is_empty() && entry.chars().all(char::is_numeric);
        if is_number || entry == "*" {
            numbers.insert(entry.clone());
        } else {
            open.insert(entry.to_lowercase());
        }
    }
    let (Some(client), false) = (client, open.is_empty()) else {
        return Ok(());
    };
    let name: String = me.field("name").await?;
    let print = async |line: String| me.function::<()>("builtins:print", [line]).await;
    let list = |names: &BTreeSet<String>| {
        names
            .iter()
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    };
    print(format!(
        "[{name}] Resolving {} username(s): {}",
        open.len(),
        list(&open)
    ))
    .await?;
    let mut only_shown = BTreeSet::new();
    let servers = client.part("guilds").await?;
    for index in 0..servers.length().await? {
        let Some(server) = servers.item(index).await? else {
            continue;
        };
        let people = match except(people_of(&server).await)? {
            Ok(people) => people,
            Err(error) => {
                let server: Value = server.field("name").await?;
                tracing::warn!(
                    "Failed to fetch members for guild {}: {}",
                    str_of(&server),
                    error.text()
                );
                continue;
            }
        };
        for index in 0..people.length().await? {
            let Some(person) = people.item(index).await? else {
                continue;
            };
            let about = fields(
                &person,
                &["name", "id", "discriminator", "display_name", "global_name"],
            )
            .await?;
            let [account, number, mark, shown, global] =
                <[Value; 5]>::try_from(about).unwrap_or_default();
            let account = str_of(&account);
            let lower = account.to_lowercase();
            if open.remove(&lower) {
                let number = str_of(&number);
                print(format!(
                    "[{name}] Resolved '{lower}' -> {number} ({account}#{})",
                    str_of(&mark)
                ))
                .await?;
                numbers.insert(number.clone());
                names.insert(lower, number);
                continue;
            }
            only_shown.extend(
                [shown, global]
                    .iter()
                    .map(|shown| id(Some(shown)).to_lowercase())
                    .filter(|shown| open.contains(shown)),
            );
        }
        if open.is_empty() {
            break;
        }
    }
    keep(&names).await?;
    if !open.is_empty() {
        print(format!(
            "[{name}] Could not resolve usernames: {}",
            list(&open)
        ))
        .await?;
        for entry in open.intersection(&only_shown) {
            print(format!(
                "[{name}] '{entry}' matches only a display name or server nickname, which any member can set; \
                 allowlist that member's username or numeric user ID instead"
            ))
            .await?;
        }
    }
    let numbers: Vec<String> = numbers.into_iter().collect();
    let line = numbers.join(",");
    me.set(
        "_allowed_user_ids",
        Set {
            items: numbers,
            is_frozen: false,
        },
    )
    .await?;
    if let Some(variables) = me.child("_gate_env_snapshot").await? {
        variables.put("", "DISCORD_ALLOWED_USERS", &line).await?;
    }
    // With several profiles the variables of the program belong to all of them.
    if !me
        .function::<bool>(&format!("{HERE}_multiplex_active"), ())
        .await?
    {
        me.function::<IgnoredAny>(
            &format!("{HERE}_replace_bridged_env"),
            ("DISCORD_ALLOWED_USERS", line),
        )
        .await?;
    }
    let count = names.values().collect::<BTreeSet<_>>().len();
    if count > 0 {
        print(format!(
            "[{name}] Updated DISCORD_ALLOWED_USERS with {count} resolved ID(s)"
        ))
        .await?;
    }
    Ok(())
}

/// All people of a server. `discord.py` can know only some of them.
async fn people_of<'a>(server: &Live<'a>) -> Step<Live<'a>> {
    let people = server.part("members").await?;
    let count: usize = server.field("member_count").await?;
    if people.length().await? >= count {
        return Ok(people);
    }
    let all = server.other("builtins:list").part_of("", ()).await?;
    let rest = server
        .part_of_named("fetch_members", (), json!({"limit": null}))
        .await?;
    let rest = rest.part_of("__aiter__", ()).await?;
    loop {
        match rest.part_of("__anext__", ()).await {
            Ok(person) => all.call::<()>("append", [person]).await?,
            Err(error) if error.is("builtins:StopAsyncIteration") => return Ok(all),
            Err(error) => return Err(error),
        }
    }
}

/// The name that the bot gave to a thread. Hermes keeps it, because the agent sees the name of the chat at the start of
/// each turn, and a new name would cost the memory of the model.
struct Rename<'a> {
    record: Live<'a>,
    replaced: String,
    title: String,
    last: String,
    is_seen: bool,
}

impl<'a> Rename<'a> {
    async fn of(known: &Live<'a>, thread: &str) -> Step<Option<Self>> {
        let Some(record) = known.make("_records.get", [thread]).await? else {
            return Ok(None);
        };
        let Tuple {
            items: (replaced, title, last, is_seen),
        } = read(
            &record,
            &["replaced", "title", "last_event_name", "title_seen"],
        )
        .await?;
        Ok(Some(Self {
            record,
            replaced,
            title,
            last,
            is_seen,
        }))
    }

    async fn forget(&self, known: &Live<'_>, thread: &str) -> Step<()> {
        known
            .call::<IgnoredAny>("_records.pop", (thread, Value::Null))
            .await
            .map(|_| ())
    }
}

/// The name of a thread with its channel and its server.
async fn name_of_a_thread(me: &Live<'_>, thread: Option<&Live<'_>>) -> Step<String> {
    let (own, number) = match thread {
        Some(thread) => {
            let own: Option<Value> = thread.known_field("name").await?;
            (own, thread.known_field::<Value>("id").await?)
        }
        None => (None, None),
    };
    let text = |default: &str| number.as_ref().map_or_else(|| default.to_owned(), str_of);
    let own = own
        .filter(is_true)
        .map_or_else(|| text("thread"), |own| str_of(&own));
    let own: Value = me
        .call("_semantic_thread_renames.display_name", (text(""), own))
        .await?;
    let own = str_of(&own);
    let parent = match thread {
        Some(thread) => thread.child("parent").await?,
        None => None,
    };
    let mut server = match thread {
        Some(thread) => thread.child("guild").await?,
        None => None,
    };
    let is_there = match &server {
        Some(server) => server.is_true().await?,
        None => false,
    };
    if let (false, Some(parent)) = (is_there, &parent) {
        server = parent.child("guild").await?;
    }
    let name = async |thing: &Option<Live<'_>>| match thing {
        Some(thing) => Step::Ok(id(thing.known_field("name").await?.as_ref())),
        None => Ok(String::new()),
    };
    let (server, channel) = (name(&server).await?, name(&parent).await?);
    let is_forum: bool = me.call("_is_forum_parent", [&parent]).await?;
    Ok(match (server.is_empty(), channel.is_empty()) {
        (false, false) if is_forum => format!("{server} / {channel} / {own}"),
        (false, false) => format!("{server} / #{channel} / {own}"),
        (true, false) => format!("{channel} / {own}"),
        (_, true) => own,
    })
}

/// Who is in the voice channel of the bot, and who speaks.
async fn in_the_call(me: &Live<'_>) -> Step<Value> {
    const SILENCE: f64 = 2.0;
    let server = me.given("guild_id");
    let connection = match me.make("_voice_clients.get", [&server]).await? {
        Some(connection)
            if connection.is_true().await? && connection.call("is_connected", ()).await? =>
        {
            connection
        }
        _ => return Ok(Value::Null),
    };
    let channel = match connection.child("channel").await? {
        Some(channel) if channel.is_true().await? => channel,
        _ => return Ok(Value::Null),
    };
    let own: Option<Value> = me.known_field("_client.user.id").await?;
    let people = channel.part("members").await?;
    let mut list: Vec<(Value, Value, Value)> = Vec::new();
    for index in 0..people.length().await? {
        if let Some(person) = people.item(index).await? {
            let Tuple { items: person } =
                read::<Tuple<(Value, Value, Value)>>(&person, &["id", "display_name", "bot"])
                    .await?;
            if own.as_ref() != Some(&person.0) {
                list.push(person);
            }
        }
    }
    let mut speakers: Vec<Value> = Vec::new();
    if let Some(receiver) = me.make("_voice_receivers.get", [&server]).await? {
        let now: f64 = me.function("time:monotonic", ()).await?;
        let pairs = async |name: &str| {
            let items = receiver.part_of(&format!("{name}.items"), ()).await?;
            me.function::<Vec<Tuple<(Value, Value)>>>("builtins:list", [items])
                .await
        };
        let work = async {
            Step::Ok((
                pairs("_last_packet_time").await?,
                pairs("_ssrc_to_user").await?,
            ))
        };
        let (times, users) = receiver.hold("_lock", work).await?;
        for Tuple {
            items: (stream, last),
        } in times
        {
            let is_now = last.as_f64().is_some_and(|last| now - last < SILENCE);
            let user = users
                .iter()
                .find(|user| user.items.0 == stream)
                .map(|user| &user.items.1);
            if let Some(user) =
                user.filter(|user| is_now && is_true(user) && !speakers.contains(user))
            {
                speakers.push(user.clone());
            }
        }
    }
    let members: Vec<Value> = list
        .iter()
        .map(|(number, name, is_bot)| {
            json!({
                "user_id": number, "display_name": name, "is_bot": is_bot,
                "is_speaking": speakers.contains(number),
            })
        })
        .collect();
    let name: Value = channel.field("name").await?;
    Ok(json!({
        "channel_name": name, "member_count": members.len(), "members": members, "speaking_count": speakers.len(),
    }))
}
