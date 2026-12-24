//! What happens with a new message: who may write, whether it is for the bot, and which event it makes.

use serde_json::{Value, json};

use super::{
    ADAPTER, Done,
    adapter::{Adapter, settings},
    events::{Incoming, TOPICS, whole},
    gates::{GATES, Gates},
    groups::{BOT, Group, Own, is_for_us},
    message::{Message, fields, needs},
    people::{RIGHTS, Writer, writer},
    received::kind_of_event,
};
use crate::gateway::{
    python::{str_of, whole_number},
    rules::{
        Call, HermesError, Rule,
        live::Live,
        macros::{flow, for_python},
        values::{AnyText, Object, Truth, is_true, to_text},
    },
};

/// The functions of the adapter whose work is done here. When a test has its own one, Python does all of the work.
const INSIDE: [&str; 10] = [
    "_apply_telegram_group_observe_attribution",
    "_build_message_event",
    "_build_triggered_event",
    "_gate_or_observe",
    "_is_callback_user_authorized",
    "_is_group_chat",
    "_is_user_authorized_from_message",
    "_should_observe_unmentioned_group_message",
    "_should_process_message",
    "_telegram_observe_unmentioned_group_messages",
];

macro_rules! handler {
    ($($more:literal),* $(,)?) => {
        needs!(
            settings!(
                "",
                "_SPLIT_THRESHOLD",
                "_apply_telegram_group_observe_attribution.__qualname__",
                "_build_message_event.__qualname__",
                "_build_triggered_event.__qualname__",
                "_cache_replied_media.__qualname__",
                "_ensure_forum_commands.__qualname__",
                "_forum_command_registered",
                "_gate_or_observe.__qualname__",
                "_is_group_chat.__qualname__",
                "_is_user_authorized_from_message.__qualname__",
                "_should_observe_unmentioned_group_message.__qualname__",
                "_should_process_message.__qualname__",
                "_telegram_observe_unmentioned_group_messages.__qualname__",
                "_vault_code_reply_state",
                "_vault_code_retired_state",
            ),
            GATES,
            BOT,
            RIGHTS,
            TOPICS,
            &[
                ".update.update_id",
                ".update.message",
                ".update.effective_message",
                ".update.business_message",
                ".update.edited_business_message",
                ".update.guest_message",
            ],
            whole!(".update.effective_message."),
            writer!(".update.effective_message."),
            fields!(".update.effective_message.", "message_id" $(, $more)*),
        )
    };
}

pub(super) use handler;

/// One new message, with all that decides about it.
pub(super) struct New<'a, 'b> {
    pub(super) adapter: &'b Adapter<'a>,
    pub(super) gates: Gates<'a, 'b>,
    pub(super) message: Message<'a>,
    pub(super) it: Live<'a>,
    pub(super) own: Own,
    pub(super) update: Value,
    /// The message as `update.message`. A post in a channel has another field.
    is_in_chat: bool,
}

/// The message of an update for the bot. A message of a business chat is from the owner to another person, and the bot
/// must never answer it.
pub(super) fn message_of(call: &Call) -> Done<Option<Message<'_>>> {
    let get = |name: &str| {
        call.maybe::<Value>(&format!(".update.{name}"))
            .map_err(|_| for_python())
    };
    let message = get("effective_message")?.unwrap_or_default();
    if !is_true(&message) {
        // The older field has the message only in a test.
        let other = get("message")?.unwrap_or_default();
        return if is_true(&other) {
            Err(for_python())
        } else {
            Ok(None)
        };
    }
    for name in [
        "business_message",
        "edited_business_message",
        "guest_message",
    ] {
        if get(name)?.as_ref() == Some(&message) {
            return Ok(None);
        }
    }
    Ok(Some(Message::new(call, ".update.effective_message.")))
}

impl<'a, 'b> New<'a, 'b> {
    pub(super) async fn of(
        call: &'a Call,
        adapter: &'b Adapter<'a>,
        message: Message<'a>,
    ) -> Done<Self> {
        if INSIDE.iter().any(|method| !adapter.own(method)) {
            return Err(for_python());
        }
        let own = Own::of(adapter)?;
        let is_in_chat = adapter
            .outside::<Value>(".update.message")
            .is_some_and(|message| is_true(&message));
        Ok(Self {
            gates: Gates::newest(adapter).await?,
            message,
            it: Live::argument(call, "update.effective_message"),
            own,
            update: adapter.outside(".update.update_id").unwrap_or_default(),
            is_in_chat,
            adapter,
        })
    }

    /// Whether the person may write to the bot. The rules can come from a store that needs some time to answer.
    pub(super) async fn may_write(&self) -> Done<bool> {
        let may = self.has_right().await?;
        if !may {
            tracing::warn!("[Telegram] Blocked unauthorized user {}", self.writer()?);
        }
        Ok(may)
    }

    pub(super) async fn has_right(&self) -> Done<bool> {
        self.adapter.wait_for_rights().await?;
        self.gates.may_write(&Writer::of(&self.message)?).await
    }

    /// The person and the chat for the log.
    pub(super) fn writer(&self) -> Done<String> {
        let shown = |name: &str| Ok::<_, HermesError>(str_of(&self.message.get(name)?));
        Ok(format!(
            "{} in chat {}",
            shown("from_user.id")?,
            shown("chat.id")?
        ))
    }

    /// Whether the message is a code for the login of the browser. Then it never gets to the agent.
    async fn is_code(&self) -> Done<bool> {
        let mut waits = false;
        for state in ["_vault_code_reply_state", "_vault_code_retired_state"] {
            waits |= self.adapter.is(state, false);
        }
        if !waits {
            return Ok(false);
        }
        self.adapter
            .it
            .call::<Truth>("consume_vault_code_reply", [&self.it])
            .await
            .map(|code| code.0)
    }

    /// Whether the message is for the bot. The agent can see other messages of a group later.
    async fn is_for_us(&mut self, kind: &str) -> Done<bool> {
        if self.wakes(false).await? {
            return Ok(true);
        }
        if self.is_to_observe().await? {
            let named = json!({"update_id": self.update});
            let args = json!([self.it, kind_of_event(kind)]);
            self.adapter
                .it
                .call_named::<()>("_observe_unmentioned_group_message", args, named)
                .await?;
        }
        Ok(false)
    }

    /// Whether the bot answers the message. `is_spoken` means that a voice message has its word.
    pub(super) async fn wakes(&mut self, is_spoken: bool) -> Done<bool> {
        is_for_us(&self.gates, self.message, &mut self.own, false, is_spoken).await
    }

    pub(super) async fn is_to_observe(&self) -> Done<bool> {
        Group::new(self.adapter, self.message, self.own.clone())?
            .is_to_observe(&self.gates)
            .await
    }

    /// A forum has its own menu of commands. The first message there makes it.
    async fn add_commands(&self, message: &str) -> Done<()> {
        let chat = whole_number(&self.message.get("chat.id")?);
        let known = self
            .adapter
            .setting::<Value>("_forum_command_registered")
            .unwrap_or_default();
        let known = known.get("$set").and_then(Value::as_array);
        let is_known = known.is_some_and(|known| known.iter().any(|id| id.as_i64() == chat));
        let is_new = self.message.has("chat.is_forum")? && !is_known;
        if is_new || !self.adapter.own("_ensure_forum_commands") {
            let message = Object::argument(message);
            self.adapter
                .it
                .call::<()>("_ensure_forum_commands", [message])
                .await?;
        }
        Ok(())
    }

    /// The event for the agent. `text` is another text than the one of the message.
    async fn event(self, kind: &str, text: Option<String>) -> Done<Live<'a>> {
        let (adapter, message) = (self.adapter, self.message);
        let has_text = text.is_some();
        let event = self.own_event(kind, !has_text, text).await?;
        // A file in the answered message belongs to the question.
        let has_answered = !message.get("reply_to_message")?.is_null();
        if !has_text && (has_answered || !adapter.own("_cache_replied_media")) {
            adapter
                .it
                .call::<()>("_cache_replied_media", (&self.it, &event))
                .await?;
        }
        self.shared(event).await
    }

    /// The event with the text and the place of the message only.
    pub(super) async fn own_event(
        &self,
        kind: &str,
        is_for_us: bool,
        text: Option<String>,
    ) -> Done<Live<'a>> {
        let message = self.message;
        let incoming = Incoming {
            answered: message.under("reply_to_message."),
            message,
            it: self.it.clone(),
            kind: kind_of_event(kind),
            update: self.update.clone(),
            is_for_us,
            text,
        };
        incoming.event(&self.gates, self.own.clone()).await
    }

    /// The event for the memory of the whole group, if the group has one.
    pub(super) async fn shared(&self, event: Live<'a>) -> Done<Live<'a>> {
        if !is_observed(&self.gates, &self.message).await? {
            return Ok(event);
        }
        let share = format!("{ADAPTER}:apply_group_observe_attribution");
        self.adapter
            .it
            .other(&share)
            .part_of("", (&self.adapter.it, &event))
            .await
    }
}

/// Whether the group has one memory for all its messages.
async fn is_observed(gates: &Gates<'_, '_>, message: &Message<'_>) -> Done<bool> {
    Ok(gates.observes().await?
        && message.is_in_group()?
        && gates.observed_chats().await?.contains(&message.chat_id()?))
}

async fn text(call: &Call) -> Done<()> {
    let Some(message) = message_of(call)? else {
        return Ok(());
    };
    if message.text("text")?.is_empty() && message.rich_text()?.is_empty() {
        return Ok(());
    }
    let adapter = Adapter::of(call);
    let mut new = New::of(call, &adapter, message).await?;
    if !new.may_write().await? || new.is_code().await? || !new.is_for_us("TEXT").await? {
        return Ok(());
    }
    if new.is_in_chat || !adapter.own("_ensure_forum_commands") {
        new.add_commands("update.message").await?;
    }
    let event = new.event("TEXT", None).await?;
    adapter.it.call("_enqueue_text_event", [event]).await
}

async fn command(call: &Call) -> Done<()> {
    let Some(message) = message_of(call)? else {
        return Ok(());
    };
    if message.text("text")?.is_empty() {
        return Ok(());
    }
    let adapter = Adapter::of(call);
    let mut new = New::of(call, &adapter, message).await?;
    if !is_for_us(&new.gates, message, &mut new.own, true, false).await? || !new.may_write().await?
    {
        return Ok(());
    }
    new.add_commands("update.effective_message").await?;
    let it = new.it.clone();
    let event = new.event("COMMAND", None).await?;
    // Telegram cuts a long command into messages. The next ones come as normal texts, so the batch of texts gets it.
    let most: usize = adapter.setting("_SPLIT_THRESHOLD").ok_or_else(for_python)?;
    let mut length = message.whole_text()?.chars().count();
    if length >= most || message.has("reply_to_message")? {
        length = event.field::<AnyText>("text").await?.0.chars().count();
    }
    if length < most {
        return adapter.it.call("handle_message", [event]).await;
    }
    let lobby: Value = adapter.it.call("_root_lobby_key", [it]).await?;
    event.set("_lobby_split_owner", lobby).await?;
    adapter.it.call("_enqueue_text_event", [event]).await
}

async fn location(call: &Call) -> Done<()> {
    let Some(message) = message_of(call)? else {
        return Ok(());
    };
    let adapter = Adapter::of(call);
    let mut new = New::of(call, &adapter, message).await?;
    if !new.may_write().await? {
        return Ok(());
    }
    let place = if message.has("venue")? {
        "venue.location"
    } else {
        "location"
    };
    let (north, east) = (
        message.get(&format!("{place}.latitude"))?,
        message.get(&format!("{place}.longitude"))?,
    );
    if !message.has(place)? || north.is_null() || east.is_null() {
        return Ok(());
    }
    // A shared place moves all the time. Only a real move is a new message.
    let known = format!("{ADAPTER}:is_redundant_live_refresh");
    let args = json!([adapter.it, new.it, message.field(place), north, east]);
    let known: Truth = adapter.it.function(&known, args).await?;
    if known.0 || !new.is_for_us("LOCATION").await? {
        return Ok(());
    }
    let mut lines = vec!["[The user shared a location pin.]".to_owned()];
    let about = format!("{ADAPTER}:venue_lines");
    lines.extend(
        adapter
            .it
            .function::<Vec<String>>(&about, [message.get("venue")?])
            .await?,
    );
    let shown = |number: &Value| to_text(number).ok_or_else(for_python);
    let (north, east) = (shown(&north)?, shown(&east)?);
    lines.extend([
        format!("latitude: {north}"),
        format!("longitude: {east}"),
        format!("Map: https://www.google.com/maps/search/?api=1&query={north},{east}"),
        "Ask what they'd like to find nearby (restaurants, cafes, etc.) and any preferences."
            .to_owned(),
    ]);
    let event = new.event("LOCATION", Some(lines.join("\n"))).await?;
    adapter.it.call("handle_message", [event]).await
}

/// These functions also do the work of the helpers that only they call:
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._build_triggered_event` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._gate_or_observe` of Hermes
/// - `plugins.platforms.telegram.adapter:TelegramAdapter._log_blocked_user` of Hermes
pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_text_message",
        handler!(),
        |call| async { text(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_command",
        handler!(),
        |call| async { command(call).await }
    ),
    flow!(
        "plugins.platforms.telegram.adapter:TelegramAdapter._handle_location_message",
        handler!(
            "venue",
            "venue.location",
            "venue.location.latitude",
            "venue.location.longitude",
            "location",
            "location.latitude",
            "location.longitude",
        ),
        |call| async { location(call).await }
    ),
];
