//! Words that somebody said in a voice channel of Discord. They go into the text channel of the call, as a message there.

use serde_json::{Value, json};

use super::channel::DISCORD;
use crate::gateway::{
    delivery::{
        Result, caught,
        objects::{shown, translated},
        python_text::{len, strip},
        values::is_true,
    },
    pattern::Pattern,
    python::first_letters,
    rules::{Rule, live::Live, values::Tuple},
};

/// So long the same words of the same person count as an echo, in seconds.
const ECHO: f64 = 12.0;
/// So many letters must a text have before a similar one counts as the same.
const LONG: usize = 16;
const NAME: &str = "gateway.run_voice:GatewayVoiceMixin._cached_user_display_name";

static SPACES: Pattern = Pattern::new(r"\s+", "");
static SIGNS: Pattern = Pattern::new(r"[^\w\s]", "");

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._is_duplicate_voice_transcript",
        &[],
        |call, binding: Tuple<Vec<Value>>, user_id: Value, transcript: String| async {
            let this = Live::argument(call, "self");
            let mut key = binding;
            key.items.push(user_id);
            is_echo(&this, &key, &transcript).await
        }
    ),
    flow!(NAME, &[], |call, user_id: Value| async {
        let Some(client) = Live::optional(call, "client") else {
            return Ok(None);
        };
        let Some(find) = client.method("get_user").await? else {
            return Ok(None);
        };
        let person = client.other("builtins:int").part_of("", [user_id]).await?;
        match find.make("", [person]).await? {
            Some(person) => name_of(&person).await,
            None => Ok(None),
        }
    }),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._voice_input_source",
        &[],
        |call, guild_id: Value, user_id: Value, text_ch_id: Value| async {
            let adapter = Live::argument(call, "adapter");
            let client = adapter.child("_client").await?;
            let place = Place {
                adapter,
                client,
                server: guild_id,
                person: user_id,
                chat: text_ch_id,
            };
            place.source().await
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._voice_channel_source",
        &[],
        |call, guild_id: Value, user_id: Value| async {
            let (this, adapter) = (
                Live::argument(call, "self"),
                Live::optional(call, "adapter"),
            );
            let Some((adapter, chat)) = bound(adapter, &guild_id).await? else {
                return Ok(None);
            };
            let args = (&adapter, guild_id, user_id, chat);
            let source = this.part_of("_voice_input_source", args).await?;
            resolve(&this, &adapter, &source).await?;
            Ok(Some(source))
        }
    ),
    flow!(
        "gateway.run_voice:GatewayVoiceMixin._handle_voice_channel_input",
        &[],
        |call, guild_id: Value, user_id: Value, transcript: String, consult: bool| async {
            let this = Live::argument(call, "self");
            let adapter = match Live::optional(call, "adapter") {
                Some(adapter) => Some(adapter),
                None => this.make("adapters.get", [this.other(DISCORD)]).await?,
            };
            let Some((adapter, chat)) = bound(adapter, &guild_id).await? else {
                return Ok(());
            };
            let words = Words {
                this,
                adapter,
                server: guild_id,
                person: user_id,
                chat,
                text: transcript,
                is_consult: consult,
            };
            words.hear().await
        }
    ),
];

/// Whether the same person said the same just before. The hearing part can give the same words twice.
async fn is_echo(this: &Live<'_>, key: &Tuple<Vec<Value>>, text: &str) -> Result<bool> {
    let text = SPACES.replace(text, |_| " ".to_owned());
    let text = SIGNS.remove(&strip(&text).to_lowercase());
    if text.is_empty() {
        return Ok(false);
    }
    let now: f64 = this.function("time:monotonic", ()).await?;
    let name = "_recent_voice_transcripts";
    let mut store = this.child(name).await?;
    if let Some(known) = &store
        && !known.is_one_of(&["builtins:dict"]).await?
    {
        store = None;
    }
    let store = if let Some(store) = store {
        store
    } else {
        this.set(name, json!({})).await?;
        this.part(name).await?
    };
    let old: Option<Vec<Tuple<(f64, String)>>> = store.call("get", [key]).await?;
    let mut old = old.unwrap_or_default();
    old.retain(|old| now - old.items.0 <= ECHO);
    let mut is_known = false;
    for Tuple { items: (_, old) } in &old {
        is_known = *old == text || is_like(this, old, &text).await?;
        if is_known {
            break;
        }
    }
    if !is_known {
        old.push(Tuple { items: (now, text) });
        old.drain(..old.len().saturating_sub(5));
    }
    store.run("__setitem__", (key, old)).await?;
    Ok(is_known)
}

/// Whether nearly all letters of two long texts are the same.
async fn is_like(any: &Live<'_>, one: &str, two: &str) -> Result<bool> {
    if len(one).min(len(two)) < LONG {
        return Ok(false);
    }
    let compare = any.other("gateway.run_voice:SequenceMatcher");
    let compare = compare.part_of("", ((), one, two)).await?;
    let ratio: f64 = compare.call("ratio", ()).await?;
    Ok(ratio >= 0.95)
}

/// The name that Discord shows for a person.
async fn name_of(person: &Live<'_>) -> Result<Option<String>> {
    let name: Option<Value> = person.known_field("display_name").await?;
    let name = name.as_ref().and_then(Value::as_str);
    Ok(name.filter(|name| !name.is_empty()).map(str::to_owned))
}

/// The adapter and its text channel for the voice channel in this server.
async fn bound<'a>(adapter: Option<Live<'a>>, server: &Value) -> Result<Option<(Live<'a>, Value)>> {
    let Some(adapter) = adapter else {
        return Ok(None);
    };
    let chat: Value = adapter.call("_voice_text_channels.get", [server]).await?;
    Ok(is_true(&chat).then_some((adapter, chat)))
}

/// Looks for the session again. The copy of the place still names the person who spoke before.
async fn resolve(this: &Live<'_>, adapter: &Live<'_>, source: &Live<'_>) -> Result<bool> {
    let clear = this.other("gateway.session_identity:clear_identity");
    clear.run("", [source]).await?;
    let owner = adapter.child("_owner_profile").await?;
    let owner = json!({ "transport_profile": owner });
    let found = this.make_named("_canonicalize", [source], owner).await?;
    Ok(found.is_some())
}

/// Somebody who speaks in a voice channel, and the text channel of the call.
struct Place<'a> {
    adapter: Live<'a>,
    client: Option<Live<'a>>,
    server: Value,
    person: Value,
    chat: Value,
}

impl<'a> Place<'a> {
    /// The place of the message. It is the one that a typed message in the text channel has, so both share a session.
    async fn source(&self) -> Result<Live<'a>> {
        let (adapter, person) = (&self.adapter, shown(&self.person));
        let number = adapter.other("builtins:int");
        let mut name = None;
        if let Some(client) = &self.client
            && let Some(server) = client.make("get_guild", [&self.server]).await?
        {
            let person: Value = number.call("", [&self.person]).await?;
            if let Some(member) = server.make("get_member", [person]).await? {
                name = name_of(&member).await?;
            }
        }
        let mut channel = None;
        if let Some(client) = &self.client {
            let chat: Value = number.call("", [&self.chat]).await?;
            channel = client.make("get_channel", [chat]).await?;
        }
        let mut saved = None;
        if let Some(sources) = adapter.child("_voice_sources").await?
            && let Some(source) = sources.make("get", [&self.server]).await?
            && source.is_true().await?
        {
            saved = Some(source);
        }
        let find = adapter.other(NAME);
        let source = if let Some(saved) = saved {
            let class = adapter.other("gateway.run_voice:SessionSource");
            let source = class.part_of("from_dict", [saved]).await?;
            // Discord does not always know the person. The one who called the bot keeps the name from then.
            if name.is_none() && source.field::<Value>("user_id").await? == person.as_str() {
                let known: Value = source.field("user_name").await?;
                name = Some(known).filter(is_true).as_ref().map(shown);
            }
            if name.is_none() {
                name = find.call("", (&self.client, &self.person)).await?;
            }
            source.set("user_id", &person).await?;
            source.set("user_name", name.unwrap_or(person)).await?;
            // The number of the message with the command `/voice` does not belong to this turn.
            source.set("message_id", ()).await?;
            source
        } else {
            if name.is_none() {
                name = find.call("", (&self.client, &self.person)).await?;
            }
            self.new_source(channel.as_ref(), name.unwrap_or(person))
                .await?
        };
        // The channel can have a new name or topic since the start of the call.
        if let Some(channel) = &channel
            && let Some(labels) = adapter.method("_guild_channel_labels").await?
        {
            let labels: Value = labels.call("", [channel]).await?;
            if let Ok(Tuple {
                items: (name, topic),
            }) = serde_json::from_value::<Tuple<(Value, Value)>>(labels)
            {
                source.set("chat_name", name).await?;
                source.set("chat_topic", topic).await?;
            }
        }
        // The answer and the check of the rights must use the bot that heard the words.
        let weak = adapter.other("weakref:ref").part_of("", [adapter]).await?;
        source.set("_transport_adapter_ref", weak).await?;
        Ok(source)
    }

    /// The place when the call began without the command `/voice`.
    async fn new_source(&self, channel: Option<&Live<'_>>, name: String) -> Result<Live<'a>> {
        let adapter = &self.adapter;
        let (mut topic, mut parent) = (Value::Null, Value::Null);
        if let Some(channel) = channel
            && let Some(split) = adapter.method("_thread_id_and_chat_for_channel").await?
        {
            let found: Tuple<(Value, Value)> = split.call("", [channel]).await?;
            topic = found.items.0;
        }
        let is_topic = is_true(&topic);
        if is_topic {
            parent = adapter.call("_get_parent_channel_id", [channel]).await?;
        }
        let about = json!({
            "chat_id": shown(&self.chat), "chat_type": if is_topic { "thread" } else { "group" },
            "user_id": shown(&self.person), "user_name": name, "thread_id": topic,
            "guild_id": shown(&self.server), "parent_chat_id": parent,
        });
        adapter.part_of_named("build_source", (), about).await
    }
}

/// Words of a person in a call. With `is_consult` they come from the voice model, which asks Hermes for the person.
struct Words<'a> {
    this: Live<'a>,
    adapter: Live<'a>,
    server: Value,
    person: Value,
    chat: Value,
    text: String,
    is_consult: bool,
}

impl Words<'_> {
    async fn hear(&self) -> Result<()> {
        let Self {
            this,
            adapter,
            server,
            person,
            chat,
            text,
            is_consult,
        } = self;
        let args = (adapter, server, person, chat);
        let source = this.part_of("_voice_input_source", args).await?;
        if !resolve(this, adapter, &source).await? {
            let drop = this.other("gateway.parked_route_refusal:drop_rejected_route");
            return drop.run("", (adapter, source)).await;
        }
        if !self.is_allowed(&source).await? {
            let person = shown(person);
            tracing::debug!("Unauthorized voice input from user {person}, ignoring");
            return Ok(());
        }
        // The check can take long, and the call can have another text channel now.
        let now: Value = adapter.call("_voice_text_channels.get", [server]).await?;
        if now != *chat {
            let about = json!({ "consult": is_consult, "adapter": adapter });
            let args = (server, person, text);
            return this
                .run_named("_handle_voice_channel_input", args, about)
                .await;
        }
        if !is_consult {
            let owner: Option<Value> = adapter.known_field("_owner_profile").await?;
            let place = Tuple {
                items: (owner, server, chat),
            };
            let is_echo = this.says("_is_duplicate_voice_transcript", (place, person, text));
            if is_echo.await? {
                let (server, person, size) = (shown(server), shown(person), len(text));
                tracing::info!(
                    "Suppressing duplicate voice transcript for guild={server} user={person} ({size} chars)"
                );
                return Ok(());
            }
            caught(self.show().await)?.ok();
        }
        self.send(source).await
    }

    async fn is_allowed(&self, source: &Live<'_>) -> Result<bool> {
        let (this, adapter) = (&self.this, &self.adapter);
        // The rights can have changed while Hermes wrote down the words.
        if let Some(refresh) = adapter.method("_refresh_live_gates").await? {
            refresh.run("", ()).await?;
        }
        // The saved place does not have the roles of this person.
        if let Some(roles) = adapter.child("_allowed_role_ids").await?
            && roles
                .is_one_of(&["builtins:set", "builtins:frozenset"])
                .await?
            && roles.is_true().await?
        {
            let mut has_role = false;
            if let Some(client) = adapter.child("_client").await?
                && let Some(server) = client.make("get_guild", [&self.server]).await?
            {
                let about = json!({ "guild": server, "is_dm": false });
                let person = [shown(&self.person)];
                let answer: Value = adapter.call_named("_role_grants", person, about).await?;
                has_role = answer == true;
            }
            source.set("role_authorized", has_role).await?;
        }
        this.says("_authorize_source_prepared", [source]).await
    }

    /// Writes the words into the text channel. They must not call people there.
    async fn show(&self) -> Result<()> {
        let client = self.adapter.part("_client").await?;
        let Some(channel) = client.make("get_channel", [&self.chat]).await? else {
            return Ok(());
        };
        let text = first_letters(&self.text, 2000);
        let text = text
            .replace("@everyone", "@\u{200b}everyone")
            .replace("@here", "@\u{200b}here");
        let about = json!({ "user": self.person, "text": text });
        let text = translated(&self.this, "gateway.voice.transcript_echo", about).await?;
        channel.run("send", [text]).await
    }

    /// Gives the words to the gateway like a voice message, with the prompt and the skills of the text channel.
    async fn send(&self, source: Live<'_>) -> Result<()> {
        let Self {
            this,
            adapter,
            server,
            ..
        } = self;
        let parent: Value = source.field("parent_chat_id").await?;
        let parent = Some(parent).filter(is_true);
        let chat = shown(&self.chat);
        let mut prompt = None;
        if let Some(find) = adapter.method("_resolve_channel_prompt").await? {
            let found = caught(find.call::<Value>("", (&chat, &parent)).await)?;
            prompt = found.ok().filter(Value::is_string);
        }
        let mut skills = None;
        if let Some(find) = adapter.method("_resolve_channel_skills").await? {
            let found: Value = find.call("", (&chat, &parent)).await?;
            skills = Some(found).filter(Value::is_array);
        }
        // An answer for the voice model is only spoken, if the settings do not ask for the text too.
        let mut has_text = Value::Bool(false);
        if self.is_consult {
            let live = this
                .make("_voice_realtime_controller", (adapter, server))
                .await?;
            has_text = this.call("_voice_discord_text_mirror", [live]).await?;
        }
        let raw = this.other("types:SimpleNamespace");
        let about = json!({ "guild_id": server, "guild": null });
        let raw = raw.part_of_named("", (), about).await?;
        let kind = if self.is_consult { "TEXT" } else { "VOICE" };
        let kind = this.other(&format!("gateway.run_voice:MessageType.{kind}"));
        let about = json!({
            "source": source, "text": self.text, "message_type": kind, "raw_message": raw,
            "channel_prompt": prompt, "auto_skill": skills, "voice_consult": self.is_consult,
            "voice_text_mirror": has_text,
        });
        let event = this.other("gateway.run_voice:MessageEvent");
        let event = event.part_of_named("", (), about).await?;
        adapter.run("handle_message", [event]).await
    }
}
