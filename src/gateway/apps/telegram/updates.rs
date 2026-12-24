//! News from Telegram that are no messages: a sign that a person put on a message, and the edit of a message. Plugins
//! can listen to them. The bot puts signs on messages too, to show that it works on them.

use serde_json::{Value, json};

use super::{
    Done,
    adapter::{Adapter, settings},
    errors::Problem,
    gates::read_again,
    groups::normal_kind,
    ids,
    message::{Message, needs},
};
use crate::gateway::{
    delivery::caught,
    python::{first_letters, strip},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Truth, is_true, is_word, to_text},
    },
};

/// The most letters of an id in the news for a plugin.
const MOST_OF_ID: usize = 128;
const REACTION: &str = ".update.message_reaction";
const EDIT: &str = ".update.edited_message";

/// An id of Telegram, cut to a safe length. A word like `True` is no id.
fn id(value: &Value) -> Option<String> {
    let id = match value {
        Value::String(text) => text.clone(),
        Value::Number(number) if number.is_i64() || number.is_u64() => number.to_string(),
        _ => return None,
    };
    Some(first_letters(&id, MOST_OF_ID).to_owned())
}

fn get(call: &Call, name: &str) -> Done<Value> {
    Ok(call
        .maybe(name)
        .map_err(|_| for_python())?
        .unwrap_or_default())
}

/// The news about the signs on a message.
fn reaction(call: &Call) -> Done<Value> {
    let get = |name: &str| get(call, &format!("{REACTION}{name}"));
    if get("")?.is_null() {
        return Ok(Value::Null);
    }
    let (Some(chat), Some(message)) = (id(&get(".chat.id")?), id(&get(".message_id")?)) else {
        return Ok(Value::Null);
    };
    let signs = get(".new_reaction[emoji,custom_emoji_id]")?;
    let signs = signs.as_array().map_or_default(Vec::as_slice);
    let signs = signs.iter().take(64);
    let known = signs
        .clone()
        .filter_map(|sign| sign.get("emoji")?.as_str())
        .filter(|sign| !sign.is_empty());
    let known: Vec<_> = known.map(|sign| first_letters(sign, 64)).collect();
    let own: Vec<_> = signs
        .filter_map(|sign| id(sign.get("custom_emoji_id")?))
        .collect();
    Ok(json!({
        "platform": "telegram",
        "event_type": "reaction",
        "payload": {
            "emojis": known, "custom_emoji_ids": own, "chat_id": chat, "message_id": message, "thread_id": null,
        },
    }))
}

/// The news about an edited message.
async fn edit(call: &Call) -> Done<Value> {
    let get = |name: &str| get(call, &format!("{EDIT}{name}"));
    if get("")?.is_null() {
        return Ok(Value::Null);
    }
    let (Some(chat), Some(message)) = (id(&get(".chat.id")?), id(&get(".message_id")?)) else {
        return Ok(Value::Null);
    };
    let text = [get(".text")?, get(".caption")?].into_iter().find(is_true);
    let text = text
        .as_ref()
        .and_then(Value::as_str)
        .map(|text| first_letters(text, 8192));
    let thread = id(&get(".message_thread_id")?)
        .filter(|_| get(".is_topic_message").is_ok_and(|topic| is_true(&topic)));
    let mut time = None;
    if !get(".edit_date")?.is_null() {
        let near = Live::argument(call, EDIT.trim_start_matches('.'));
        if near.child("edit_date.isoformat").await?.is_some() {
            let shown: Option<Value> = caught(near.call("edit_date.isoformat", ()).await)?.ok();
            time = shown
                .as_ref()
                .and_then(to_text)
                .map(|time| first_letters(&time, 64).to_owned());
        }
    }
    Ok(json!({
        "platform": "telegram",
        "event_type": "message_edited",
        "payload": {
            "chat_id": chat, "message_id": message, "thread_id": thread, "text": text, "edited_at": time,
        },
    }))
}

/// The person who put a sign on a message, for the rights. Without a person or a chat there is an error, and no plugin
/// gets the news.
async fn person(call: &Call) -> Done<Value> {
    let refusal = |text: &str| Err(HermesError::new("builtins:ValueError", text));
    let get = |name: &str| get(call, &format!("{REACTION}{name}"));
    if get("")?.is_null() {
        return refusal(
            "gateway_platform_event source extraction requires a message_reaction update",
        );
    }
    let who = if is_true(&get(".user")?) {
        ".user"
    } else {
        ".actor_chat"
    };
    let written = |value: Value| {
        let text = if value.is_null() {
            Some("None".to_owned())
        } else {
            to_text(&value)
        };
        let text = text.ok_or_else(for_python)?;
        Ok::<_, HermesError>(Some(strip(&text).to_owned()).filter(|text| !text.is_empty()))
    };
    let known = |name: &str| match call.maybe::<Value>(&format!("{REACTION}{name}")) {
        Ok(Some(value)) => written(value),
        Ok(None) => Ok(None),
        Err(_) => Err(for_python()),
    };
    let person = known(&format!("{who}.id"))?;
    let mut name = None;
    for field in ["username", "full_name", "title"] {
        let value = get(&format!("{who}.{field}"))?;
        if is_true(&value) {
            name = written(value)?;
            break;
        }
    }
    let (chat, message) = (known(".chat.id")?, get(".message_id")?);
    let message = if message.is_null() {
        None
    } else {
        written(message)?
    };
    let (Some(person), Some(chat), Some(_)) = (person, chat, &message) else {
        return refusal(
            "gateway_platform_event reaction requires actor, chat, and message identities",
        );
    };
    let kind = Message::new(call, ".update.message_reaction.").kind_of_chat()?;
    let kind = normal_kind(&kind, get(".chat.is_forum")? == true);
    let message = to_text(&get(".message_id")?);
    let named = json!({
        "chat_id": chat, "chat_type": kind, "user_id": person, "user_name": name, "thread_id": null,
        "message_id": message,
    });
    let source = Live::argument(call, "self")
        .part_of_named("build_source", (), named)
        .await?;
    Ok(json!(source))
}

/// Gives the news to the plugins. It never has an error for the library.
async fn tell_plugins(call: &Call) -> Done<()> {
    let adapter = Adapter::of(call);
    let near = &adapter.it;
    // The admission counts the updates, except for a caller outside of it.
    let is_counted = match near.child("_update_admission").await? {
        Some(admission) => {
            admission.child("get").await?.is_some() && admission.make("get", ()).await?.is_some()
        }
        None => false,
    };
    if !is_counted {
        let count: Option<i64> = near.known_field("_updates_dispatched_total").await?;
        near.set("_updates_dispatched_total", count.unwrap_or_default() + 1)
            .await?;
    }
    let Some(handler) = near.child("_platform_event_handler").await? else {
        return Ok(());
    };
    let update = Live::argument(call, "update");
    let read = async {
        let is_wanted: Truth = near
            .function("hermes_cli.lifecycle:has_hook", ["gateway_platform_event"])
            .await?;
        if !is_wanted.0 {
            return Ok(Value::Null);
        }
        near.call::<Value>("_normalize_platform_event", [&update])
            .await
    };
    let failed = async |error: HermesError, what: &str| -> Done<()> {
        near.call::<()>("_fail_update_preparation", ()).await?;
        let error = Problem::new(near, error).await?.safe_text().await;
        tracing::debug!(
            "[{}] gateway_platform_event {what} error: {error}",
            adapter.name()
        );
        Ok(())
    };
    let event = match caught(read.await)? {
        Ok(event) => event,
        Err(error) => return failed(error, "normalize").await,
    };
    if event.is_null() {
        return Ok(());
    }
    let tell = async {
        let source = near
            .part_of("_source_for_platform_event_auth", [&update])
            .await?;
        near.call::<()>("_accept_update", ()).await?;
        handler.call::<()>("", (event, source)).await
    };
    match caught(tell.await)? {
        Ok(()) => Ok(()),
        Err(error) => failed(error, "dispatch").await,
    }
}

impl Adapter<'_> {
    /// Puts a sign on a message, or takes the signs of the bot away with `None`.
    async fn put_sign(&self, chat: &Value, message: &Value, sign: Option<&str>) -> Done<bool> {
        if !self.is("_bot", false) {
            return Ok(false);
        }
        let work = async {
            let chat = ids::chat(chat).ok_or_else(for_python)?;
            let message: Value = self.it.function("builtins:int", [message]).await?;
            let named = json!({"chat_id": chat, "message_id": message, "reaction": sign});
            self.it
                .call_named::<()>("_bot.set_message_reaction", (), named)
                .await
        };
        let Err(error) = caught(work.await)? else {
            return Ok(true);
        };
        let error = Problem::new(&self.it, error).await?.safe_text().await;
        match sign {
            None => tracing::debug!("[{}] clear reactions failed: {error}", self.name()),
            Some(sign) => tracing::debug!(
                "[{}] set_message_reaction failed ({sign}): {error}",
                self.name()
            ),
        }
        Ok(false)
    }

    /// The chat and the message of an event, if the bot shows its work with signs.
    async fn place_of_sign(&self) -> Done<Option<[Value; 2]>> {
        let is_on: Truth = self.it.call("_reactions_enabled", ()).await?;
        let get = |name: &str| self.outside::<Value>(name).filter(is_true);
        let place = get(".event.source.chat_id").zip(get(".event.message_id"));
        Ok(place
            .filter(|_| is_on.0)
            .map(|(chat, message)| [chat, message]))
    }
}

const SIGNS: &[&str] = needs!(
    settings!(""),
    &[".event.source.chat_id", ".event.message_id"]
);
const REACTIONS: &[&str] = &[
    ".update.message_reaction",
    ".update.message_reaction.chat.id",
    ".update.message_reaction.chat.is_forum",
    ".update.message_reaction.chat.type",
    ".update.message_reaction.message_id",
    ".update.message_reaction.new_reaction[emoji,custom_emoji_id]",
    ".update.message_reaction.user",
    ".update.message_reaction.user.id",
    ".update.message_reaction.user.username",
    ".update.message_reaction.user.full_name",
    ".update.message_reaction.user.title",
    ".update.message_reaction.actor_chat.id",
    ".update.message_reaction.actor_chat.username",
    ".update.message_reaction.actor_chat.full_name",
    ".update.message_reaction.actor_chat.title",
];
const EDITS: &[&str] = &[
    ".update.edited_message",
    ".update.edited_message.caption",
    ".update.edited_message.chat.id",
    ".update.edited_message.edit_date",
    ".update.edited_message.is_topic_message",
    ".update.edited_message.message_id",
    ".update.edited_message.message_thread_id",
    ".update.edited_message.text",
];

/// These functions also do the work of `plugins.platforms.telegram.adapter:TelegramAdapter._is_id_like` of Hermes.
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._on_platform_update",
        settings!(""),
        |call| async { tell_plugins(call).await }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._normalize_reaction_event",
        REACTIONS,
        |call| reaction(call).ok()?
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._normalize_message_edited_event",
        EDITS,
        |call| async { edit(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._normalize_platform_event",
        needs!(REACTIONS, EDITS),
        |call| async {
            if get(call, REACTION)?.is_null() {
                edit(call).await
            } else {
                reaction(call)
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._source_from_reaction_for_auth",
        REACTIONS,
        |call| async { person(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._source_for_platform_event_auth",
        &[".update.message_reaction", ".update.edited_message"],
        |call| async {
            let near = Live::argument(call, "self");
            read_again(&near).await?;
            if !get(call, REACTION)?.is_null() {
                return near
                    .part_of(
                        "_source_from_reaction_for_auth",
                        [Live::argument(call, "update")],
                    )
                    .await;
            }
            let refusal = |text: &str| Err(HermesError::new("builtins:ValueError", text));
            if get(call, EDIT)?.is_null() {
                return refusal(
                    "gateway_platform_event source extraction has no extractor for this update type",
                );
            }
            let message = Live::argument(call, "update.edited_message");
            let source = near
                .part_of("_source_from_message_for_auth", [message])
                .await?;
            let [person, chat] = super::batches::read(&source, ["user_id", "chat_id"]).await?;
            if !is_true(&person) || !is_true(&chat) {
                return refusal(
                    "gateway_platform_event message_edited requires editor and chat identities",
                );
            }
            Ok(source)
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._reactions_enabled",
        &["config.extra"],
        |call| async {
            let near = Live::argument(call, "self");
            let read = "plugins.platforms.telegram.adapter:_extra_or_secret";
            let args = (
                near.part("config.extra").await?,
                "reactions",
                "TELEGRAM_REACTIONS",
                None::<()>,
            );
            let wish: Value = near.function(read, args).await?;
            let wish = if wish.is_null() {
                return Ok(false);
            } else {
                to_text(&wish).ok_or_else(for_python)?
            };
            Ok(!["false", "0", "no"].contains(&&*wish.to_lowercase()))
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._set_reaction",
        settings!(""),
        |call, chat_id: Value, message_id: Value, emoji: Option<String>| async {
            Adapter::of(call)
                .put_sign(&chat_id, &message_id, emoji.as_deref())
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._clear_reactions",
        |call, chat_id: Value, message_id: Value| async {
            let near = Live::argument(call, "self");
            near.call::<bool>("_set_reaction", (chat_id, message_id, None::<()>))
                .await
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.on_processing_start",
        SIGNS,
        |call| async {
            let adapter = Adapter::of(call);
            match adapter.place_of_sign().await? {
                Some([chat, message]) => {
                    adapter
                        .it
                        .call::<()>("_set_reaction", (chat, message, "\u{1f440}"))
                        .await
                }
                None => Ok(()),
            }
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter.on_processing_complete",
        SIGNS,
        |call, outcome: Value| async {
            let adapter = Adapter::of(call);
            let Some([chat, message]) = adapter.place_of_sign().await? else {
                return Ok(());
            };
            if is_word(&outcome, "cancelled") {
                return adapter
                    .it
                    .call::<()>("_clear_reactions", (chat, message))
                    .await;
            }
            let sign = if is_word(&outcome, "success") {
                "\u{1f44d}"
            } else {
                "\u{1f44e}"
            };
            adapter
                .it
                .call::<()>("_set_reaction", (chat, message, sign))
                .await
        }
    ),
];
