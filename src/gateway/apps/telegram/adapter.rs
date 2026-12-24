//! The adapter of Hermes for Telegram, as the functions here see it: its settings, its state and its bot.

use serde_json::{Map, Value, json};

use super::{ADAPTER, Done, routes::Place};
use crate::gateway::rules::{
    Call,
    live::Live,
    values::{AnyText, Object, Truth, is_true},
};

/// The things of the adapter that Python sends with each call. The first word is the name of the adapter in the
/// call: `""` for a method, and `".adapter."` for a function that gets it. The names after it are for one function.
///
/// The name of a method shows whether a test of Hermes put another one in its place, see [`Adapter::own`].
macro_rules! settings {
    ($on:literal $(, $more:literal)* $(,)?) => {
        &[
            concat!($on, "name"),
            concat!($on, "MAX_MESSAGE_LENGTH"),
            concat!($on, "RICH_MESSAGE_MAX_CHARS"),
            concat!($on, "_bot"),
            concat!($on, "_allow_cjk_rich_messages"),
            concat!($on, "_anchor_multipart_replies"),
            concat!($on, "_disable_link_previews"),
            concat!($on, "_hermes_profile_name"),
            concat!($on, "_notifications_mode"),
            concat!($on, "_reply_to_mode"),
            concat!($on, "_rich_draft_disabled"),
            concat!($on, "_rich_drafts_enabled"),
            concat!($on, "_rich_messages_enabled"),
            concat!($on, "_rich_send_disabled"),
            concat!($on, "_should_attempt_rich.__qualname__"),
            concat!($on, "_try_send_rich.__qualname__"),
            $(concat!($on, $more),)*
        ]
    };
}
pub(super) use settings;

/// The classes of Hermes that have the methods of the adapter.
const CLASSES: [&str; 4] = [
    "TelegramAdapter.",
    "BasePlatformAdapter.",
    "TelegramMediaFloodMixin.",
    "TelegramFloodCooldownMixin.",
];

pub(super) struct Adapter<'a> {
    pub(super) it: Live<'a>,
    call: &'a Call,
    on: &'static str,
}

impl<'a> Adapter<'a> {
    /// The adapter in the parameter `self`.
    pub(super) fn of(call: &'a Call) -> Self {
        let it = Live::argument(call, "self");
        Self { it, call, on: "" }
    }

    /// The adapter in the parameter `adapter`.
    pub(super) fn given(call: &'a Call) -> Self {
        let it = Live::argument(call, "adapter");
        let on = ".adapter.";
        Self { it, call, on }
    }

    /// One of the [`settings`]. `None` means that the adapter does not have it.
    pub(super) fn setting<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        self.call.need(&format!("{}{name}", self.on))
    }

    /// A need of the rule that is not a part of the adapter.
    pub(super) fn outside<T: serde::de::DeserializeOwned>(&self, name: &str) -> Option<T> {
        self.call.need(name)
    }

    pub(super) fn is(&self, name: &str, default: bool) -> bool {
        self.setting::<Truth>(name).map_or(default, |value| value.0)
    }

    pub(super) fn name(&self) -> String {
        self.setting::<AnyText>("name").unwrap_or_default().0
    }

    /// Whether the method is the one of Hermes, so that the function of Rust can take its place.
    pub(super) fn own(&self, method: &str) -> bool {
        let name = self.setting::<String>(&format!("{method}.__qualname__"));
        name.is_some_and(|name| {
            let class = name.strip_suffix(method).unwrap_or_default();
            CLASSES.contains(&class)
        })
    }

    /// The most units of UTF-16 in one message.
    pub(super) fn most(&self) -> i64 {
        self.setting("MAX_MESSAGE_LENGTH").unwrap_or(4096)
    }

    /// Which messages of an answer show the message that they answer: `off`, `first` or `all`.
    pub(super) fn reply_mode(&self) -> Value {
        self.setting("_reply_to_mode").unwrap_or_default()
    }

    /// Makes the phone silent, except for a message that the person must see.
    pub(super) fn sound(&self, place: Place<'_>) -> Map<String, Value> {
        let mode = self.setting::<Value>("_notifications_mode");
        let is_loud = mode.is_some_and(|mode| mode != "important")
            || is_true(place.get("notify"))
            || is_true(place.get("is_approval_prompt"));
        let mut named = Map::new();
        if !is_loud {
            named.insert("disable_notification".to_owned(), true.into());
        }
        named
    }

    /// Takes the previews of links out of a message, if the person wants it.
    pub(super) async fn previews(&self) -> Done<Map<String, Value>> {
        if !self.is("_disable_link_previews", false) {
            return Ok(Map::new());
        }
        let options = format!("{ADAPTER}:LinkPreviewOptions");
        let options = self.it.other(&options);
        let named = if options.child("").await?.is_some() {
            let off = options
                .part_of_named("", (), json!({"is_disabled": true}))
                .await?;
            ("link_preview_options", json!(off))
        } else {
            ("disable_web_page_preview", true.into())
        };
        Ok(Map::from_iter([(named.0.to_owned(), named.1)]))
    }

    /// Calls a method of the bot. It has a limit of time, because a broken connection can wait without an end.
    pub(super) async fn ask_telegram(
        &self,
        method: &str,
        args: &[&str],
        named: Map<String, Value>,
    ) -> Done<Option<Live<'a>>> {
        let work = self
            .it
            .later_named(&format!("_bot.{method}"), args, named.into())
            .await?;
        let limit = json!({
            "timeout": Object::name(&format!("{ADAPTER}:_TEXT_SEND_DEADLINE")),
            "label": "telegram-send",
            "dump_on_blocked_loop": false,
        });
        let wait = self
            .it
            .other(&format!("{ADAPTER}:_await_with_thread_deadline"));
        wait.make_named("", [work], limit).await
    }

    /// Whether the bot can send rich messages. An old library and most test doubles cannot.
    pub(super) async fn bot_has_rich(&self) -> Done<bool> {
        let Some(method) = self.it.child("_bot.do_api_request").await? else {
            return Ok(false);
        };
        self.it
            .function("inspect:iscoroutinefunction", [method])
            .await
    }

    /// See [`remember`].
    pub(super) async fn remember(&self, chat: &str, message: &str, text: &str) -> Done<()> {
        remember(&self.it, chat, message, text).await
    }
}

/// Keeps the text of a message of the bot. Telegram does not send it back when a person answers the message.
pub(super) async fn remember(near: &Live<'_>, chat: &str, message: &str, text: &str) -> Done<()> {
    let keep = "gateway.rich_sent_store:record_async";
    let is_kept: Truth = near.function(keep, (chat, message, text)).await?;
    if !is_kept.0 {
        tracing::warn!(
            "[Telegram] failed to index sent message {message} for quote-reply recovery"
        );
    }
    Ok(())
}
