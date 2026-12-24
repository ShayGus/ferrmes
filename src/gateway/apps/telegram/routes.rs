//! Where a message goes in its chat: the topic, and the message that it answers.
//!
//! A forum has topics with a number. Hermes makes topics in the private chat too, and there the bot must answer a
//! message of the topic. A channel has topics for the messages to it, with a number of their own.

use serde::Serialize;
use serde_json::{Map, Value, json};

use super::{
    Done,
    adapter::{Adapter, settings},
    errors::Problem,
    ids::{self, message},
};
use crate::gateway::{
    python::{integer, quoted},
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, for_python, plain},
        values::{Dict, Truth, Tuple, is_true, to_text},
    },
};

const NO_ANCHOR: &str = "Telegram DM topic delivery requires a reply anchor; refusing to send outside the requested topic";

/// The number of the answered message, and the other fields of the request that say where a message goes.
pub(super) type Way = (Option<i64>, Map<String, Value>);

/// What the sender of a message says about its place.
#[derive(Clone, Copy, Serialize)]
#[serde(transparent)]
pub(super) struct Place<'a>(Option<&'a Map<String, Value>>);

/// The message that a part of an answer shows above it.
pub(super) struct Reply {
    /// Whether the message goes to a topic that Hermes made in a private chat.
    pub(super) is_to_topic: bool,
    /// Whether the person switched the shown messages off, so that the topic is enough.
    pub(super) is_off: bool,
    pub(super) id: Option<i64>,
}

impl Reply {
    /// Whether Telegram would show the message outside of its topic.
    pub(super) const fn is_lost(&self) -> bool {
        self.is_to_topic && self.id.is_none() && !self.is_off
    }
}

/// `int(text)`.
pub(super) fn number(text: &str) -> Done<i64> {
    integer(text).ok_or_else(|| {
        let text = format!("invalid literal for int() with base 10: {}", quoted(text));
        HermesError::new("builtins:ValueError", text)
    })
}

/// The number of a topic for a message. The first topic of a forum has no number there.
pub(super) fn topic(thread: Option<&str>) -> Done<Option<i64>> {
    let thread = thread.filter(|thread| !thread.is_empty() && *thread != "1");
    thread.map(number).transpose()
}

/// The number of a topic for the sign that the bot writes. Here the first topic of a forum has its number.
pub(super) fn typing_topic(thread: Option<&str>) -> Done<Option<i64>> {
    thread
        .filter(|thread| !thread.is_empty())
        .map(number)
        .transpose()
}

/// The answer mode `off`.
fn is_off(mode: &Value) -> bool {
    mode == "off"
}

impl<'a> Place<'a> {
    pub(super) fn new(metadata: Option<&'a Dict>) -> Self {
        Self(metadata.map(|metadata| &metadata.0))
    }

    /// One of the things that the sender says, or `None`.
    pub(super) fn get(self, name: &str) -> &'a Value {
        self.0
            .and_then(|metadata| metadata.get(name))
            .unwrap_or(&Value::Null)
    }

    pub(super) fn all(self) -> Map<String, Value> {
        self.0.cloned().unwrap_or_default()
    }

    /// Whether a message may go to the chat when its topic is gone.
    pub(super) fn may_leave_topic(self, chat: &str) -> bool {
        ids::may_leave_topic(chat, self.0)
    }

    pub(super) fn is(self, name: &str) -> bool {
        is_true(self.get(name))
    }

    /// `str(metadata.get(first) or metadata.get(second))`, or `None`.
    fn text(self, first: &str, second: &str) -> Done<Option<String>> {
        let value = if self.is(first) {
            self.get(first)
        } else {
            self.get(second)
        };
        if value.is_null() {
            return Ok(None);
        }
        to_text(value).map(Some).ok_or_else(for_python)
    }

    pub(super) fn thread(self) -> Done<Option<String>> {
        self.text("thread_id", "message_thread_id")
    }

    /// The topic in the messages to a channel.
    pub(super) fn channel_topic(self) -> Done<Option<String>> {
        self.text(
            "direct_messages_topic_id",
            "telegram_direct_messages_topic_id",
        )
    }

    /// The message that keeps an answer in a topic of the private chat.
    pub(super) fn anchor(self) -> Option<i64> {
        message(self.get("telegram_reply_to_message_id"))
    }

    /// Whether this is a topic that Hermes made in the private chat.
    pub(super) fn is_own_topic(self) -> bool {
        self.is("telegram_dm_topic_reply_fallback")
    }

    pub(super) fn is_to_topic(self, thread: Option<&str>) -> Done<bool> {
        Ok(if self.channel_topic()?.is_some() {
            self.is_own_topic() && self.anchor().is_some()
        } else {
            !self.is("telegram_dm_topic_created_for_send")
                && thread.is_some_and(|thread| !thread.is_empty())
                && self.is_own_topic()
        })
    }

    /// The message to answer, for a message that is not a part of a long one.
    pub(super) fn reply_to(self, reply_to: &Value, mode: &Value) -> Option<i64> {
        let anchor = || {
            self.anchor()
                .filter(|_| self.is_own_topic() && !is_off(mode))
        };
        message(reply_to).or_else(anchor)
    }

    /// The names that route a message to its topic, for a method of the bot.
    pub(super) fn named(
        self,
        thread: Option<&str>,
        reply_to: Option<i64>,
        mode: &Value,
    ) -> Done<Map<String, Value>> {
        let is_free = self.is_own_topic() && !is_off(mode) && reply_to.or(self.anchor()).is_none();
        let topic = |thread: Option<&str>| {
            Ok(Map::from_iter([(
                "message_thread_id".to_owned(),
                topic(thread)?.into(),
            )]))
        };
        if is_free {
            // Without an answered message, the number of the topic keeps it in the right place.
            let named = topic(thread)?;
            if named.values().any(|number| !number.is_null()) {
                return Ok(named);
            }
            return Ok(self.named_channel_topic()?.unwrap_or_default());
        }
        let channel = if self.is_own_topic() {
            None
        } else {
            self.named_channel_topic()?
        };
        channel.map_or_else(|| topic(thread), Ok)
    }

    fn named_channel_topic(self) -> Done<Option<Map<String, Value>>> {
        let topic = self
            .channel_topic()?
            .map(|topic| number(&topic))
            .transpose()?;
        Ok(topic.map(|topic| {
            let names = [
                ("message_thread_id", Value::Null),
                ("direct_messages_topic_id", topic.into()),
            ];
            names
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect()
        }))
    }

    /// The answered message for the part with this number of a long answer.
    pub(super) fn reply(
        self,
        thread: Option<&str>,
        reply_to: &Value,
        mode: &Value,
        index: usize,
    ) -> Done<Reply> {
        let is_to_topic = self.is_to_topic(thread)?;
        let anchor = || self.anchor().filter(|_| is_to_topic);
        let id = message(reply_to).or_else(anchor);
        let is_shown = !is_off(mode) && (is_to_topic || mode == "all" || index == 0);
        Ok(Reply {
            is_to_topic,
            is_off: is_to_topic && is_off(mode) && self.is_own_topic(),
            id: id.filter(|_| is_shown),
        })
    }

    /// The answered message and the topic of a message that goes out alone. `None` means that it would be outside of
    /// its topic.
    pub(super) fn single(
        self,
        thread: Option<&str>,
        reply_to: &Value,
        mode: &Value,
    ) -> Done<Option<Way>> {
        let reply = self.reply(thread, reply_to, mode, 0)?;
        let named = self.named(thread, reply.id, mode)?;
        let has_channel = named.get("direct_messages_topic_id").is_some_and(is_true);
        Ok((!reply.is_lost() || has_channel).then_some((reply.id, named)))
    }

    /// The topic of a draft. Telegram takes no empty fields there.
    pub(super) fn draft(self, mode: &Value) -> Done<Map<String, Value>> {
        let reply = self.reply_to(&Value::Null, &Value::Null);
        let mut named = self.named(self.thread()?.as_deref(), reply, mode)?;
        named.retain(|_, value| !value.is_null());
        Ok(named)
    }

    /// The message to answer for an answer of many messages. Some apps hide the first of them behind it.
    pub(super) fn split_reply(
        self,
        adapter: &Adapter<'_>,
        reply_to: Value,
        parts: usize,
    ) -> Done<Value> {
        let may_stay = adapter.is("_anchor_multipart_replies", true) || parts <= 1;
        let is_kept = may_stay || self.is_to_topic(self.thread()?.as_deref())?;
        Ok(if is_kept { reply_to } else { Value::Null })
    }
}

/// The error for a message that would be outside of its topic.
pub(super) const fn no_anchor() -> &'static str {
    NO_ANCHOR
}

/// Whether the answered message is gone, so that the message can go to its topic without it.
fn may_drop_reply(place: Place<'_>, reply_to: &Value, problem: &Problem<'_>) -> bool {
    place.is_own_topic() && !reply_to.is_null() && problem.is_anchor_missing()
}

/// Whether a failed send of [`may_drop_reply`] can go out again.
pub(super) async fn goes_without_reply(
    place: &Place<'_>,
    reply_to: &Value,
    problem: &Problem<'_>,
) -> bool {
    may_drop_reply(*place, reply_to, problem) && problem.is_bad_request().await
}

/// Forgets a topic that Telegram does not know any more. Without this, new messages would go to it again. It never
/// fails, because the message to send is more important.
pub(super) async fn forget_topic(
    adapter: &Adapter<'_>,
    chat: &Value,
    thread: &Value,
    place: &Place<'_>,
) -> Done<()> {
    if chat.is_null() || thread.is_null() {
        return Ok(());
    }
    let Some(known) = adapter.it.child("_session_store.persistence").await? else {
        return Ok(());
    };
    let (app, chat) = (adapter.name(), to_text(chat).unwrap_or_default());
    let thread = to_text(thread).unwrap_or_default();
    let mut profile = place.get("hermes_profile").clone();
    if !is_true(&profile) {
        profile = adapter.setting("_hermes_profile_name").unwrap_or_default();
    }
    if !is_true(&profile) {
        profile = "default".into();
    }
    let named = json!({"chat_id": chat, "thread_id": thread, "profile_name": profile});
    let removed = known
        .call_named::<Truth>("routing.delete_topic_binding", (), named)
        .await;
    let what = format!("chat={chat} thread={thread}");
    match removed {
        Ok(Truth(true)) => tracing::info!(
            "[{app}] Pruned stale Telegram DM topic binding {what} (Bot API: thread not found)"
        ),
        Ok(Truth(false)) => {}
        Err(error) if error.is_cancel() => return Err(error),
        Err(_) => {
            tracing::debug!("[{app}] delete_topic_binding failed for {what} — skipping prune");
        }
    }
    Ok(())
}

/// A method of the class that works with the place alone.
macro_rules! place {
    ($name:literal, $needs:expr, |$call:ident, $place:ident $(, $param:ident: $type:ty)*| $work:expr) => {
        plain!(
            concat!("plugins.platforms.telegram.adapter:TelegramAdapter.", $name),
            $needs,
            |$call, metadata: Option<Dict> $(, $param: $type)*| {
                let $place = Place::new(metadata.as_ref());
                $work
            }
        )
    };
}

pub(super) const RULES: &[Rule] = &[
    place!("_metadata_thread_id", &[], |call, place| place
        .thread()
        .ok()?),
    place!("_metadata_direct_messages_topic_id", &[], |call, place| {
        place.channel_topic().ok()?
    }),
    place!("_metadata_reply_to_message_id", &[], |call, place| place
        .anchor()),
    place!("_dm_topic_fallback", &[], |call, place| place
        .is_own_topic()),
    place!("_is_private_dm_topic_send", &[], |call,
                                              place,
                                              thread_id: Option<
        String,
    >| {
        place.is_to_topic(thread_id.as_deref()).ok()?
    }),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._dm_topic_missing_anchor_error",
        &[],
        || no_anchor()
    ),
    place!(
        "_reply_to_message_id_for_send",
        &[],
        |call, place, reply_to: Value, reply_to_mode: Value| {
            place.reply_to(&reply_to, &reply_to_mode)
        }
    ),
    place!(
        "_thread_kwargs_for_send",
        &[],
        |call, place, thread_id: Value, reply_to_message_id: Option<i64>, reply_to_mode: Value| {
            let thread = if thread_id.is_null() {
                None
            } else {
                Some(to_text(&thread_id)?)
            };
            place
                .named(thread.as_deref(), reply_to_message_id, &reply_to_mode)
                .ok()?
        }
    ),
    place!("_direct_topic_kwargs", &[], |call, place| place
        .named_channel_topic()
        .ok()?),
    place!(
        "_thread_kwargs_for_draft",
        &["_reply_to_mode"],
        |call, place| {
            place
                .draft(&call.need("_reply_to_mode").unwrap_or_default())
                .ok()?
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._message_thread_id_for_send",
        &[],
        |call, thread_id: Value| {
            let thread = is_true(&thread_id).then(|| to_text(&thread_id));
            let thread = if let Some(thread) = thread {
                Some(thread?)
            } else {
                None
            };
            topic(thread.as_deref()).ok()?
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._message_thread_id_for_typing",
        &[],
        |call, thread_id: Value| {
            if is_true(&thread_id) {
                Some(integer(&to_text(&thread_id)?)?)
            } else {
                None
            }
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._should_thread_reply",
        &["_reply_to_mode"],
        |call, reply_to: Value, chunk_index: i64| {
            let mode: Value = call.need("_reply_to_mode")?;
            is_true(&reply_to) && !is_off(&mode) && (mode == "all" || chunk_index == 0)
        }
    ),
    place!(
        "_chunk_reply_routing",
        &["_reply_to_mode"],
        |call, place, thread_id: Option<String>, reply_to: Value, index: usize| {
            let mode: Value = call.need("_reply_to_mode")?;
            let reply = place
                .reply(thread_id.as_deref(), &reply_to, &mode, index)
                .ok()?;
            Tuple {
                items: (reply.is_to_topic, reply.is_off, reply.id),
            }
        }
    ),
    place!(
        "_compute_single_send_routing",
        &["_reply_to_mode"],
        |call, place, thread_id: Option<String>, reply_to: Value| {
            let mode: Value = call.need("_reply_to_mode")?;
            let single = place.single(thread_id.as_deref(), &reply_to, &mode).ok()?;
            single.map(|items| Tuple { items })
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._should_retry_without_dm_topic_reply_anchor",
        |call, metadata: Option<Dict>, error: HermesError, reply_to_message_id: Value| async {
            let problem = Problem::new(&Live::argument(call, "error"), error).await?;
            let place = Place::new(metadata.as_ref());
            Ok::<_, HermesError>(goes_without_reply(&place, &reply_to_message_id, &problem).await)
        }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._prune_stale_dm_topic_binding",
        settings!(""),
        |call, metadata: Option<Dict>, chat_id: Value, thread_id: Value| async {
            let place = Place::new(metadata.as_ref());
            forget_topic(&Adapter::of(call), &chat_id, &thread_id, &place).await
        }
    ),
    plain!(
        "plugins.platforms.telegram.telegram_split:split_reply_anchor",
        settings!(".adapter."),
        |call, metadata: Option<Dict>, reply_to: Value, parts: usize| {
            let place = Place::new(metadata.as_ref());
            place
                .split_reply(&Adapter::given(call), reply_to, parts)
                .ok()?
        }
    ),
    plain!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._notification_kwargs",
        settings!(""),
        |call, metadata: Option<Dict>| Adapter::of(call).sound(Place::new(metadata.as_ref()))
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._link_preview_kwargs",
        settings!(""),
        |call| async { Adapter::of(call).previews().await }
    ),
];
