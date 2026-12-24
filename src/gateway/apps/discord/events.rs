//! Changes in Discord that a plugin of Hermes can listen to: a message that someone edits or deletes, and a thread that
//! someone starts or renames.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{HERE, access::is_program, fields, id, is_a_discord};
use crate::gateway::{
    commands::{
        function,
        step::{Step, except},
    },
    python::{first_letters, str_of},
    rules::{HermesError, Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._thread_id_and_chat_for_channel",
        |call| {
            let (thread, chat) = numbers(Live::optional(&call, "channel").as_ref())
                .await
                .ok()?;
            Step::Ok(json!({"$tuple": [thread, chat]}))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._source_for_platform_event",
        |call| {
            let (person, chat): (Option<String>, Option<String>) =
                (call.get("user_id")?, call.get("chat_id")?);
            let thread: Option<String> = call.get("thread_id")?;
            let me = Live::argument(&call, "self");
            let source = Source {
                chat,
                person,
                thread,
                name: json!(me.given("user_name")),
                server: call.get("guild_id")?,
                message: call.get("message_id")?,
            };
            source.make(&me).await.map(|source| json!(source))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._fire_platform_event",
        |call| {
            let me = Live::argument(&call, "self");
            tell(&me, me.given("event"), me.given("source")).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._platform_events_subscribed",
        |call| {
            let any = Live::name(&call, "hermes_cli.lifecycle:has_hook");
            let has = any.call::<bool>("", ["gateway_platform_event"]).await;
            except(has).map(|has| has.unwrap_or(false))
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._emit_platform_event",
        |call| {
            let me = Live::argument(&call, "self");
            let kind: String = call.get("event_type")?;
            let build = async || {
                let Some(built) = me.given("build").make("", ()).await? else {
                    return Ok(None);
                };
                let (about, source) = (built.item(0).await?, built.value(1).await?);
                let source: Map<String, Value> = source;
                let source = me
                    .part_of_named("_source_for_platform_event", (), source.into())
                    .await?;
                Ok(Some((json!(about), source)))
            };
            emit(&me, &kind, build).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._message_event_parts",
        |call| {
            let me = Live::argument(&call, "self");
            let message = Live::argument(&call, "message");
            async {
                let Some(event) = Event::of_a_message(&message).await? else {
                    return Ok(Value::Null);
                };
                let args = (&message, message.child("author").await?);
                event
                    .with(me.given("extra_payload").call("", args).await?)
                    .parts()
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._thread_event_parts",
        |call| {
            let thread = Live::argument(&call, "thread");
            async {
                let Some(event) = Event::of_a_thread(&thread).await? else {
                    return Ok(Value::Null);
                };
                let args = (&thread, thread.child("owner_id").await?);
                event
                    .with(thread.given("extra_payload").call("", args).await?)
                    .parts()
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._on_platform_message_edit",
        |call| {
            let me = Live::argument(&call, "self");
            let message =
                Live::optional(&call, "after").or_else(|| Live::optional(&call, "before"))?;
            let build = async || {
                let Some(event) = Event::of_a_message(&message).await? else {
                    return Ok(None);
                };
                let text: Option<Value> = message.known_field("content").await?;
                let time = match message.child("edited_at").await? {
                    Some(time)
                        if time
                            .function("builtins:hasattr", (&time, "isoformat"))
                            .await? =>
                    {
                        let time: Value = time.call("isoformat", ()).await?;
                        Some(cut(&str_of(&time), 64))
                    }
                    _ => None,
                };
                let text = text
                    .as_ref()
                    .and_then(Value::as_str)
                    .map(|text| cut(text, 8192));
                event
                    .with(object(json!({"text": text, "edited_at": time})))
                    .ready(&me)
                    .await
                    .map(Some)
            };
            emit(&me, "message_edited", build).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._on_platform_message_delete",
        |call| {
            let (me, message) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "message"),
            );
            let build = async || {
                let Some(event) = Event::of_a_message(&message).await? else {
                    return Ok(None);
                };
                let author = event
                    .source
                    .person
                    .as_deref()
                    .map(|author| cut(author, 128));
                event
                    .with(object(json!({"author_id": author})))
                    .ready(&me)
                    .await
                    .map(Some)
            };
            emit(&me, "message_deleted", build).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._on_platform_thread_create",
        |call| {
            let (me, thread) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "thread"),
            );
            let build = async || {
                let Some(event) = Event::of_a_thread(&thread).await? else {
                    return Ok(None);
                };
                let name = name_of(&thread).await?;
                let owner = event.source.person.as_deref().map(|owner| cut(owner, 128));
                event
                    .with(object(json!({"name": name, "owner_id": owner})))
                    .ready(&me)
                    .await
                    .map(Some)
            };
            emit(&me, "thread_created", build).await
        }
    ),
    function!(
        "plugins.platforms.discord.adapter:DiscordAdapter._on_platform_thread_update",
        |call| {
            let (me, before) = (
                Live::argument(&call, "self"),
                Live::argument(&call, "before"),
            );
            let after = Live::argument(&call, "after");
            let build = async || {
                let old: Option<Value> = before.known_field("name").await?;
                let new: Option<Value> = after.known_field("name").await?;
                let Some(name) = new.as_ref().and_then(Value::as_str).filter(|_| old != new) else {
                    return Ok(None);
                };
                let Some(event) = Event::of_a_thread(&after).await? else {
                    return Ok(None);
                };
                let old = old
                    .as_ref()
                    .and_then(Value::as_str)
                    .map(|old| cut(old, 256));
                event
                    .with(object(json!({"old_name": old, "new_name": cut(name, 256)})))
                    .ready(&me)
                    .await
                    .map(Some)
            };
            emit(&me, "thread_renamed", build).await
        }
    ),
];

fn cut(text: &str, most: usize) -> String {
    first_letters(text, most).to_owned()
}

fn object(value: Value) -> Map<String, Value> {
    match value {
        Value::Object(fields) => fields,
        _ => Map::new(),
    }
}

async fn name_of(thread: &Live<'_>) -> Step<Option<String>> {
    let name: Option<Value> = thread.known_field("name").await?;
    Ok(name
        .as_ref()
        .and_then(Value::as_str)
        .map(|name| cut(name, 256)))
}

/// The number of the thread and the number of the chat. In a thread both are the same.
async fn numbers(channel: Option<&Live<'_>>) -> Step<(Option<String>, Option<String>)> {
    let Some(channel) = channel else {
        return Ok((None, None));
    };
    let Some(number) = channel.known_field::<Value>("id").await? else {
        return Ok((None, None));
    };
    let number = str_of(&number);
    let has_threads = channel
        .other(&format!("{HERE}discord"))
        .child("Thread")
        .await?
        .is_some();
    let is_thread = has_threads && is_a_discord(channel, "Thread").await?;
    Ok((is_thread.then(|| number.clone()), Some(number)))
}

/// The number of the server of a message or a thread.
async fn server_of(thing: &Live<'_>) -> Step<Option<String>> {
    match thing.child("guild").await? {
        Some(server) if server.is_true().await? => {
            let number: Value = server
                .function("builtins:getattr", (&server, "id", ""))
                .await?;
            Ok(Some(str_of(&number)))
        }
        _ => Ok(None),
    }
}

/// The person and the place of an event. The gateway checks whether this person may write.
struct Source {
    chat: Option<String>,
    person: Option<String>,
    name: Value,
    thread: Option<String>,
    server: Option<String>,
    message: Option<String>,
}

impl Source {
    fn named(&self) -> Value {
        json!({
            "chat_id": self.chat, "user_id": self.person, "user_name": self.name, "thread_id": self.thread,
            "guild_id": self.server,
        })
    }

    /// An event without a person or a place does not reach a plugin.
    async fn make<'a>(&self, me: &Live<'a>) -> Step<Live<'a>> {
        let is_there = |part: &Option<String>| part.as_ref().is_some_and(|part| !part.is_empty());
        if !is_there(&self.person) || !is_there(&self.chat) {
            let text = "gateway_platform_event requires actor and chat identities";
            return Err(HermesError::new("builtins:ValueError", text));
        }
        let mut named = self.named();
        named["chat_type"] = if is_there(&self.thread) {
            "thread"
        } else {
            "group"
        }
        .into();
        named["message_id"] = json!(self.message);
        me.part_of_named("build_source", (), named).await
    }
}

struct Event {
    about: Map<String, Value>,
    source: Source,
    is_message: bool,
}

impl Event {
    /// `None` for a message of a program: the bot changes its own messages all the time.
    async fn of_a_message(message: &Live<'_>) -> Step<Option<Self>> {
        if is_program(message).await? {
            return Ok(None);
        }
        let (thread, chat) = numbers(message.child("channel").await?.as_ref()).await?;
        let number: Option<Value> = message.known_field("id").await?;
        let (Some(chat), Some(number)) = (chat, number) else {
            return Ok(None);
        };
        let number = str_of(&number);
        let author = match message.child("author").await? {
            Some(author) => fields(&author, &["id", "display_name"]).await?,
            None => Vec::new(),
        };
        let person = Some(id(author.first())).filter(|person| !person.is_empty());
        let about = json!({
            "chat_id": cut(&chat, 128), "message_id": cut(&number, 128),
            "thread_id": thread.as_deref().map(|thread| cut(thread, 128)),
        });
        let name = author.get(1).cloned().unwrap_or_default();
        let server = server_of(message).await?;
        let source = Source {
            chat: Some(chat),
            person,
            name,
            thread,
            server,
            message: Some(number),
        };
        Ok(Some(Self {
            about: object(about),
            source,
            is_message: true,
        }))
    }

    /// Discord does not say who changed a thread, so its owner stands for that person.
    async fn of_a_thread(thread: &Live<'_>) -> Step<Option<Self>> {
        let about = fields(thread, &["id", "owner_id", "parent_id"]).await?;
        let part = |index: usize| about.get(index).filter(|part| !part.is_null()).map(str_of);
        let Some(number) = part(0) else {
            return Ok(None);
        };
        let about = json!({
            "thread_id": cut(&number, 128), "parent_chat_id": part(2).map(|parent| cut(&parent, 128)),
        });
        let source = Source {
            chat: Some(number.clone()),
            person: part(1),
            name: Value::Null,
            thread: Some(number),
            server: server_of(thread).await?,
            message: None,
        };
        Ok(Some(Self {
            about: object(about),
            source,
            is_message: false,
        }))
    }

    fn with(mut self, more: Map<String, Value>) -> Self {
        self.about.extend(more);
        self
    }

    /// The event and its source, as the functions of Hermes give them to each other.
    fn parts(self) -> Step<Value> {
        let mut named = self.source.named();
        if self.is_message {
            named["message_id"] = json!(self.source.message);
        }
        Ok(json!({"$tuple": [self.about, named]}))
    }

    async fn ready<'a>(self, me: &Live<'a>) -> Step<(Value, Live<'a>)> {
        let source = self.source.make(me).await?;
        Ok((self.about.into(), source))
    }
}

/// Tells the plugins about an event. A problem with an event never stops the bot.
async fn emit<'a>(
    me: &Live<'a>,
    kind: &str,
    build: impl AsyncFnOnce() -> Step<Option<(Value, Live<'a>)>>,
) -> Step<()> {
    if !me.call::<bool>("_platform_events_subscribed", ()).await? {
        return Ok(());
    }
    match except(build().await)? {
        Ok(None) => Ok(()),
        Ok(Some((about, source))) => {
            let event = json!({"platform": "discord", "event_type": kind, "payload": about});
            me.call("_fire_platform_event", (event, source)).await
        }
        Err(_) => {
            let name: String = me.field("name").await?;
            tracing::debug!("[{name}] {kind} normalize error");
            Ok(())
        }
    }
}

async fn tell(me: &Live<'_>, event: Live<'_>, source: Live<'_>) -> Step<()> {
    let Some(listen) = me.child("_platform_event_handler").await? else {
        return Ok(());
    };
    if except(listen.call::<IgnoredAny>("", (event, source)).await)?.is_err() {
        let name: String = me.field("name").await?;
        tracing::debug!("[{name}] gateway_platform_event dispatch error");
    }
    Ok(())
}
