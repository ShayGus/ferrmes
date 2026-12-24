//! The names of channels, threads and people in Discord.

use std::collections::{BTreeMap, BTreeSet};

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, fields, id, is_a_discord};
use crate::{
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
        "plugins.platforms.discord.adapter_thread_titles:SemanticThreadRenames.__init__",
        |call| {
            Live::argument(&call, "self")
                .set("_records", json!({}))
                .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter_thread_titles:SemanticThreadRenames.attempt",
        |call| {
            let (thread, old): (String, Value) = (call.get("thread_id")?, call.get("replaced")?);
            let known = Live::argument(&call, "self");
            async {
                let record = remember(&known, &thread, &old).await?;
                // The news of Discord about the new name can come before the answer to the request.
                let Err(error) = call.give::<IgnoredAny>(Value::Null).await else {
                    return Ok(());
                };
                if let Some(now) = known.make("_records.get", [&thread]).await?
                    && now.same(&record).await?
                {
                    known
                        .call::<IgnoredAny>("_records.__delitem__", [&thread])
                        .await?;
                }
                Step::Err(error)
            }
            .await
        }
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

/// How many new names of threads the bot remembers.
const MOST_NAMES: usize = 2000;

/// The bot gives the thread a new name. The oldest of these notes goes when there are too many.
async fn remember<'a>(known: &Live<'a>, thread: &str, old: &Value) -> Step<Live<'a>> {
    let record = known
        .other("plugins.platforms.discord.adapter_thread_titles:_TitleRename")
        .part_of_named(
            "",
            (old, known.given("title")),
            json!({"last_event_name": old}),
        )
        .await?;
    known
        .call::<IgnoredAny>("_records.pop", (thread, Value::Null))
        .await?;
    known.put("_records", thread, &record).await?;
    let all: Vec<String> = known
        .function("builtins:list", [known.part("_records").await?])
        .await?;
    for thread in &all[..all.len().saturating_sub(MOST_NAMES)] {
        known
            .call::<IgnoredAny>("_records.__delitem__", [thread])
            .await?;
    }
    Ok(record)
}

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
    let entries = entries.map_or_default(|set| set.items);
    // After a new start of the connection the list has numbers already. The bot keeps the names that they stand for.
    let mut names: BTreeMap<String, String> = known
        .unwrap_or_default()
        .into_iter()
        .map(|(name, number)| (name, str_of(&number)))
        .filter(|(_, number)| entries.contains(number))
        .collect();
    keep_people(me, &names).await?;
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
        for person in search(&server, &mut open, &mut only_shown).await? {
            let Person { lower, number, .. } = &person;
            print(format!(
                "[{name}] Resolved '{lower}' -> {number} ({}#{})",
                person.account, person.mark
            ))
            .await?;
            numbers.insert(person.number.clone());
            names.insert(person.lower, person.number);
        }
        if open.is_empty() {
            break;
        }
    }
    keep_people(me, &names).await?;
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
    allow_people(me, numbers).await?;
    let count = names.values().collect::<BTreeSet<_>>().len();
    if count > 0 {
        print(format!(
            "[{name}] Updated DISCORD_ALLOWED_USERS with {count} resolved ID(s)"
        ))
        .await?;
    }
    Ok(())
}

/// Keeps the names in the list of the owner with their numbers.
async fn keep_people(me: &Live<'_>, names: &BTreeMap<String, String>) -> Step<()> {
    me.set("_username_to_id", names).await?;
    let numbers: BTreeSet<_> = names.values().cloned().collect();
    let numbers = Set {
        items: numbers.into_iter().collect(),
        is_frozen: false,
    };
    me.set("_username_resolved_ids", numbers).await
}

/// Only the people with these numbers may use the bot.
async fn allow_people(me: &Live<'_>, numbers: BTreeSet<String>) -> Step<()> {
    let items: Vec<String> = numbers.into_iter().collect();
    let line = items.join(",");
    let is_frozen = false;
    me.set("_allowed_user_ids", Set { items, is_frozen })
        .await?;
    if let Some(variables) = me.child("_gate_env_snapshot").await? {
        variables.put("", "DISCORD_ALLOWED_USERS", &line).await?;
    }
    // With several profiles the variables of the program belong to all of them.
    let multiplex = format!("{HERE}_multiplex_active");
    if !me.function::<bool>(&multiplex, ()).await? {
        let replace = format!("{HERE}_replace_bridged_env");
        me.function::<IgnoredAny>(&replace, ("DISCORD_ALLOWED_USERS", line))
            .await?;
    }
    Ok(())
}

/// A person whose name is in the list of the owner.
struct Person {
    account: String,
    lower: String,
    mark: String,
    number: String,
}

/// Looks for the open names in a server. A name that it finds is not open any more. `only_shown` gets the names that
/// people only show, because these do not count.
async fn search(
    server: &Live<'_>,
    open: &mut BTreeSet<String>,
    only_shown: &mut BTreeSet<String>,
) -> Step<Vec<Person>> {
    let mut found = Vec::new();
    let people = match except(people_of(server).await)? {
        Ok(people) => people,
        Err(error) => {
            let server: Value = server.field("name").await?;
            tracing::warn!(
                "Failed to fetch members for guild {}: {}",
                str_of(&server),
                error.text()
            );
            return Ok(found);
        }
    };
    for index in 0..people.length().await? {
        let Some(person) = people.item(index).await? else {
            continue;
        };
        let names = ["name", "id", "discriminator", "display_name", "global_name"];
        let about = fields(&person, &names).await?;
        let [account, number, mark, shown, global] =
            <[Value; 5]>::try_from(about).unwrap_or_default();
        let account = str_of(&account);
        let lower = account.to_lowercase();
        if open.remove(&lower) {
            found.push(Person {
                account,
                lower,
                mark: str_of(&mark),
                number: str_of(&number),
            });
            continue;
        }
        let shown = [shown, global].map(|shown| id(Some(&shown)).to_lowercase());
        only_shown.extend(shown.into_iter().filter(|shown| open.contains(shown)));
    }
    Ok(found)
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
