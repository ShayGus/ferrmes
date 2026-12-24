//! Who may write to the bot.
//!
//! The gateway decides it, with all lists of Hermes. The adapter asks before it reads a message, so that a person
//! without a right cannot fill the memory of a group. A person who is not known can still get a code to connect.

use serde_json::{Value, json};

use super::{
    Done,
    adapter::{Adapter, settings},
    batches::read,
    errors::Problem,
    gates::{GATES, Gates},
    groups::normal_kind,
    ids,
    message::{Message, fields, needs},
};
use crate::gateway::{
    delivery::caught,
    python::{str_of, strip},
    rules::{
        Call, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{Dict, Object, Truth, is_true, is_word, to_text},
    },
};

const SOURCE: &str = "gateway.session:SessionSource";
const PLATFORM: &str = "gateway.config:Platform.TELEGRAM";

/// The parts of the adapter that ask the gateway.
pub(super) const RIGHTS: &[&str] = &[
    "_authorization_check",
    "_authorization_check.prepare",
    "_message_handler.__self__._is_user_authorized",
    "_is_callback_user_authorized.__qualname__",
];

/// The fields of a message that say who wrote it.
macro_rules! writer {
    ($on:literal) => {
        needs!(
            fields!($on, chat),
            fields!($on, sender),
            fields!(
                $on,
                "from_user.full_name",
                "sender_chat",
                "sender_chat.id",
                "sender_chat.title"
            )
        )
    };
}
pub(super) use writer;

/// The writer of a message and its place, as the gateway wants them.
pub(super) struct Writer {
    id: Option<String>,
    name: Option<String>,
    chat: String,
    kind: String,
    topic: Option<String>,
    is_bot: bool,
}

impl Writer {
    /// A message to a channel has no person. There the chat that wrote it counts.
    pub(super) fn of(message: &Message<'_>) -> Done<Self> {
        let known = |text: &str| Some(strip(text).to_owned()).filter(|text| !text.is_empty());
        let text = |name: &str| {
            let value = message.get(name)?;
            if is_true(&value) {
                to_text(&value).ok_or_else(for_python)
            } else {
                Ok(String::new())
            }
        };
        let mut id = known(&message.written("from_user.id")?);
        let name = match text("from_user.username")? {
            name if name.is_empty() => text("from_user.full_name")?,
            name => name,
        };
        let mut name = known(&name);
        if id.is_none() && !message.get("sender_chat")?.is_null() {
            id = known(&message.written("sender_chat.id")?);
            if name.is_none() {
                name = known(&text("sender_chat.title")?);
            }
        }
        let chat = known(&message.written("chat.id")?)
            .or_else(|| id.clone())
            .unwrap_or_default();
        let topic = message.get("message_thread_id")?;
        let is_in_topic = message.has("is_topic_message")?;
        let is_forum = message.get("chat.is_forum")? == true;
        let kind = message.kind_of_chat()?;
        let kind = normal_kind(&kind, !topic.is_null() && (is_in_topic || is_forum)).to_owned();
        let has_topic = match kind.as_str() {
            "forum" => is_in_topic || is_forum,
            "dm" => is_in_topic,
            _ => false,
        };
        let topic = Some(topic).filter(|topic| has_topic && !topic.is_null());
        Ok(Self {
            id,
            name,
            chat,
            kind,
            topic: topic
                .map(|topic| to_text(&topic).ok_or_else(for_python))
                .transpose()?,
            is_bot: message.has("from_user.is_bot")?,
        })
    }

    async fn source<'a>(&self, near: &Live<'a>) -> Done<Live<'a>> {
        let named = json!({
            "platform": crate::gateway::rules::values::Object::name(PLATFORM),
            "chat_id": self.chat,
            "chat_type": self.kind,
            "user_id": self.id,
            "user_name": self.name,
            "thread_id": self.topic,
            "is_bot": self.is_bot,
        });
        near.other(SOURCE).part_of_named("", (), named).await
    }
}

impl Gates<'_, '_> {
    /// Whether the environment has any rule about people. Else nobody has a right, and a new person gets a code.
    async fn has_rules(&self) -> Done<bool> {
        for name in [
            "TELEGRAM_ALLOWED_USERS",
            "TELEGRAM_GROUP_ALLOWED_USERS",
            "TELEGRAM_GROUP_ALLOWED_CHATS",
            "TELEGRAM_ALLOW_ALL_USERS",
            "GATEWAY_ALLOWED_USERS",
            "GATEWAY_ALLOW_ALL_USERS",
        ] {
            if !self.grant(name).await?.is_empty() {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether the list in the environment has the person. `None` means that there is no list.
    async fn list_has(&self, person: &str) -> Done<Option<bool>> {
        let list = self.grant("TELEGRAM_ALLOWED_USERS").await?;
        let mut people = list.split(',').map(strip);
        Ok((!list.is_empty())
            .then(|| people.any(|known| !known.is_empty() && [person, "*"].contains(&known))))
    }

    /// Whether the person may write to the bot. The adapter says no only where the gateway would say no too.
    pub(super) async fn may_write(&self, writer: &Writer) -> Done<bool> {
        let adapter = self.adapter;
        // A message without a writer comes from Telegram itself.
        let Some(id) = writer.id.as_deref() else {
            return Ok(true);
        };
        let is_group = ["group", "forum", "channel"].contains(&&*writer.kind);
        let keys: &[&str] = if is_group {
            &["allow_from", "group_allow_from"]
        } else {
            &["allow_from"]
        };
        let people = self.people(keys)?;
        if people
            .as_ref()
            .is_some_and(|people| people.contains(id) || people.contains("*"))
        {
            return Ok(true);
        }
        let mut answer = None;
        let has_check = adapter
            .setting::<Value>("_authorization_check")
            .is_some_and(|check| !check.is_null());
        let old_check = "_message_handler.__self__._is_user_authorized";
        let has_old_check = adapter
            .setting::<Value>(old_check)
            .is_some_and(|check| !check.is_null());
        if has_check || has_old_check {
            if people.is_none() && !self.has_rules().await? {
                return Ok(true);
            }
            if has_check {
                let args = json!([id]);
                let named = json!({
                    "chat_type": writer.kind,
                    "chat_id": writer.chat,
                    "is_bot": writer.is_bot,
                    "thread_id": writer.topic,
                });
                answer = adapter
                    .it
                    .call_named("_is_sender_authorized", args, named)
                    .await?;
            }
            if answer.is_none() && has_old_check {
                let ask = async {
                    let source = writer.source(&adapter.it).await?;
                    adapter.it.call::<Truth>(old_check, [source]).await
                };
                match caught(ask.await)? {
                    Ok(allowed) => answer = Some(allowed.0),
                    Err(_) => {
                        tracing::debug!("[Telegram] Falling back to env-only auth for user {id}");
                    }
                }
            }
        }
        if answer.is_none() {
            answer = self.list_has(id).await?;
            if answer.is_none() && people.is_none() {
                return Ok(true);
            }
        }
        if answer == Some(true) {
            return Ok(true);
        }
        // The gateway can give a code to an unknown person in a private chat.
        if writer.kind != "dm" {
            return Ok(false);
        }
        let source = writer.source(&adapter.it).await?;
        adapter
            .it
            .call("_should_pass_unauthorized_dm_for_pairing", [source])
            .await
    }

    /// Whether the person may press a button of the bot. Without any list, nobody may.
    pub(super) async fn may_press(
        &self,
        person: &str,
        name: Option<String>,
        (chat, kind, topic): (Option<String>, Option<String>, Option<String>),
    ) -> Done<bool> {
        let adapter = self.adapter;
        let person = strip(person);
        if person.is_empty() {
            return Ok(false);
        }
        let kind = strip(kind.as_deref().unwrap_or_default()).to_lowercase();
        let writer = Writer {
            id: Some(person.to_owned()),
            name: name
                .filter(|name| !name.is_empty())
                .map(|name| strip(&name).to_owned()),
            chat: chat
                .filter(|chat| !chat.is_empty())
                .unwrap_or_else(|| person.to_owned()),
            kind: normal_kind(&kind, topic.is_some()).to_owned(),
            topic,
            is_bot: false,
        };
        let is_there = |name: &str| {
            adapter
                .setting::<Value>(name)
                .is_some_and(|check| !check.is_null())
        };
        if is_there("_authorization_check") {
            let named = json!({
                "chat_type": writer.kind, "chat_id": writer.chat, "thread_id": writer.topic,
            });
            let answer: Option<bool> = adapter
                .it
                .call_named("_is_sender_authorized", [person], named)
                .await?;
            if let Some(answer) = answer {
                return Ok(answer);
            }
        }
        let old_check = "_message_handler.__self__._is_user_authorized";
        if is_there(old_check) {
            let ask = async {
                let source = writer.source(&adapter.it).await?;
                adapter.it.call::<Truth>(old_check, [source]).await
            };
            if let Ok(allowed) = caught(ask.await)? {
                return Ok(allowed.0);
            }
            tracing::debug!("[Telegram] Falling back to env-only callback auth for user {person}");
        }
        if let Some(answer) = self.list_has(person).await? {
            return Ok(answer);
        }
        let all = self.grant("GATEWAY_ALLOW_ALL_USERS").await?.to_lowercase();
        Ok(["true", "1", "yes"].contains(&&*all))
    }
}

/// Whether the gateway wants a message from an unknown person in a private chat, to answer with a code or with a no.
async fn may_ask_for_a_code(call: &Call) -> Done<bool> {
    let [adapter, source] = ["self", "source"].map(|name| Live::argument(call, name));
    if !is_word(&source.field("chat_type").await?, "dm") {
        return Ok(false);
    }
    let gateway = match adapter.child("_message_handler.__self__").await? {
        Some(gateway) => Some(gateway),
        None => adapter.child("gateway_runner").await?,
    };
    let rule = match gateway {
        Some(gateway) => gateway.method("_get_unauthorized_dm_behavior").await?,
        None => None,
    };
    if let Some(rule) = rule {
        let ask = async {
            let mut profile: Value = source.known_field("profile").await?.unwrap_or_default();
            if !is_true(&profile) {
                profile = adapter
                    .known_field("_owner_profile")
                    .await?
                    .unwrap_or_default();
            }
            let app = [Object::name(PLATFORM)];
            rule.call_named::<Value>("", app, json!({"profile": profile}))
                .await
        };
        if let Ok(answer) = caught(ask.await)? {
            return Ok(!is_word(&answer, "ignore"));
        }
        tracing::debug!(
            "[Telegram] Failed to resolve unauthorized DM behavior; falling back to adapter-local override"
        );
    }
    let own: Option<Dict> = adapter.known_field("config.extra").await?;
    let own = own.and_then(|Dict(own)| own.get("unauthorized_dm_behavior").cloned());
    let own = own.map(|own| strip(&str_of(&own)).to_lowercase());
    Ok(own.is_some_and(|own| matches!(own.as_str(), "pair" | "decline")))
}

/// The name and the kind of a chat, as Telegram knows them.
async fn about_chat(adapter: &Adapter<'_>, chat: &Value) -> Done<Value> {
    if !adapter.is("_bot", false) {
        return Ok(json!({"name": "Unknown", "type": "dm"}));
    }
    let shown = to_text(chat).ok_or_else(for_python)?;
    let ask = async {
        let id = ids::chat(chat).ok_or_else(for_python)?;
        let found = adapter.it.part_of("_bot.get_chat", [id]).await?;
        let [title, person, username] = read(&found, ["title", "full_name", "username"]).await?;
        let name = [title, person]
            .into_iter()
            .find(is_true)
            .unwrap_or_else(|| shown.clone().into());
        let look = found.other("builtins:getattr");
        let is_forum: Value = look.call("", (&found, "is_forum", false)).await?;
        let topics = json!({"is_forum": is_forum == true});
        let kind: String = adapter
            .it
            .call_named("_gateway_chat_type", [found], topics)
            .await?;
        Ok(json!({"name": name, "username": username, "is_forum": is_forum, "type": kind}))
    };
    match caught(ask.await)? {
        Ok(about) => Ok(about),
        Err(error) => {
            let problem = Problem::new(&adapter.it, error).await?;
            let (app, error) = (adapter.name(), problem.safe_text().await);
            tracing::error!("[{app}] Failed to get Telegram chat info for {shown}: {error}");
            Ok(json!({"name": shown, "type": "dm", "error": problem.shown}))
        }
    }
}

/// These functions also do the work of `plugins.platforms.telegram.adapter:TelegramAdapter._legacy_runner_auth_fn` of Hermes.
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._should_pass_unauthorized_dm_for_pairing",
        |call| async { may_ask_for_a_code(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.get_chat_info",
        settings!(""),
        |call, chat_id: Value| async { about_chat(&Adapter::of(call), &chat_id).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._source_from_message_for_auth",
        writer!(".message."),
        |call| async {
            let writer = Writer::of(&Message::new(call, ".message."))?;
            writer.source(&Live::argument(call, "self")).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._telegram_auth_env_configured",
        needs!(settings!(""), GATES),
        |call| async { Gates::new(&Adapter::of(call)).await?.has_rules().await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_user_authorized_from_message",
        needs!(settings!(""), GATES, RIGHTS, writer!(".message.")),
        |call| async {
            let adapter = Adapter::of(call);
            if !adapter.own("_is_callback_user_authorized") {
                return Err(for_python());
            }
            let writer = Writer::of(&Message::new(call, ".message."))?;
            Gates::newest(&adapter).await?.may_write(&writer).await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._is_callback_user_authorized",
        needs!(settings!(""), GATES, RIGHTS),
        |call,
         user_id: Value,
         chat_id: Value,
         chat_type: Value,
         thread_id: Value,
         user_name: Value| async {
            let adapter = Adapter::of(call);
            let text = |value: Value| to_text(&value).ok_or_else(for_python);
            let known = |value: Value| {
                if value.is_null() {
                    Ok(None)
                } else {
                    text(value).map(Some)
                }
            };
            let person = if is_true(&user_id) {
                text(user_id)?
            } else {
                String::new()
            };
            let name = if is_true(&user_name) {
                known(user_name)?
            } else {
                None
            };
            let place = (known(chat_id)?, known(chat_type)?, known(thread_id)?);
            if strip(&person).is_empty() {
                return Ok(false);
            }
            Gates::newest(&adapter)
                .await?
                .may_press(&person, name, place)
                .await
        }
    ),
];
