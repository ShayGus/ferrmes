//! Which conversation a message belongs to.
//!
//! Ported from `gateway/session.py` and `gateway/session_dm_threads.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE). The key is a contract: `state.db` and `sessions.json` have it.

use std::{
    borrow::Cow,
    sync::atomic::{AtomicBool, Ordering},
};

use ferrmes_channels::{
    ChatKind, Platform, RelaySource, SessionSource, WhatsAppPeople, python_text,
};
use ferrmes_tools::is_truthy_value;
use ferrmes_types::str_repr;
use serde_json::Value;
use tracing::warn;

use super::{config::AppProfile, session_context::one_line, strip};

static WARNED: AtomicBool = AtomicBool::new(false);

fn is_set(id: Option<&String>) -> Option<&str> {
    id.map(String::as_str).filter(|id| !id.is_empty())
}

/// The id of the person that stays the same, if the chat app has one beside the usual id.
fn participant(source: &SessionSource) -> Option<&str> {
    let relay = source.relay.as_ref();
    is_set(relay.and_then(|relay| relay.user_id_alt.as_ref()))
        .or_else(|| is_set(source.user_id.as_ref()))
}

/// The chat as the key of its conversation has it. A direct chat of `WhatsApp` has the id of its person, which can change
/// its form.
pub(super) fn chat_of<'a>(
    source: &'a SessionSource,
    people: Option<&WhatsAppPeople>,
) -> Cow<'a, str> {
    match people.filter(|_| source.chat_kind == ChatKind::Direct) {
        Some(people) if source.platform == Platform::WhatsApp => {
            people.canonical(&source.chat_id).into()
        }
        _ => source.chat_id.as_str().into(),
    }
}

/// `_canonical_participant`.
fn person_of<'a>(
    source: &'a SessionSource,
    people: Option<&WhatsAppPeople>,
) -> Option<Cow<'a, str>> {
    let user = participant(source)?;
    let people = people.filter(|_| source.platform == Platform::WhatsApp);
    let one = people.map(|people| people.canonical(user));
    Some(
        one.filter(|id| !id.is_empty())
            .map_or(user.into(), Cow::Owned),
    )
}

impl AppProfile {
    /// The key of the conversation. `profile` is the name of the profile, and nothing for the default one. `people` tells
    /// which ids are one person, and `is_topic_mode` tells whether the person turned on `/topic` in this chat: then each
    /// thread is a conversation.
    pub(crate) fn session_key(
        &self,
        source: &SessionSource,
        profile: Option<&str>,
        people: Option<&WhatsAppPeople>,
        is_topic_mode: impl FnOnce() -> bool,
    ) -> String {
        let is_direct = source.chat_kind == ChatKind::Direct;
        let relay = source.relay.as_ref();
        let of_relay = |id: fn(&RelaySource) -> Option<&String>| is_set(relay.and_then(id));
        let mut thread = is_set(source.thread_id.as_ref());
        let mut chat_type = source.chat_type();
        if thread.is_none() && !is_direct {
            // The answer starts a thread on Discord. The next messages come from there, and belong to this conversation.
            thread = of_relay(|relay| relay.prospective_thread_id.as_ref());
            if thread.is_some() {
                chat_type = ChatKind::Thread.as_str();
            }
        }
        if is_direct
            && source.platform == Platform::Telegram
            && let Some(id) = thread
            && self.shares_direct_threads()
            && !self.is_declared_topic(&source.chat_id, id)
            && !is_topic_mode()
        {
            thread = None;
        }
        let chat = chat_of(source, people);
        let is_for_one = if is_direct {
            // Without a chat, all people would share one conversation.
            chat.is_empty()
        } else {
            self.group_sessions_per_user
                && !source.shared_session
                && (thread.is_none() || self.thread_sessions_per_user)
        };
        let user = is_for_one.then(|| person_of(source, people)).flatten();
        let name = match profile {
            None | Some("" | "default") => "main",
            // `~` is in no name of a profile, so this is not the default one.
            Some("main") => "main~",
            Some(name) => name,
        };
        let (chat, user) = (
            Some(&*chat).filter(|chat| !chat.is_empty()),
            user.as_deref(),
        );
        let (first, second) = if is_direct {
            (user, thread)
        } else {
            (thread, user)
        };
        let workspace = of_relay(|relay| relay.scope_id.as_ref())
            .filter(|_| source.platform == Platform::Slack);
        let start = ["agent", name, source.platform.as_str(), chat_type];
        let parts = start
            .into_iter()
            .chain([workspace, chat, first, second].into_iter().flatten());
        parts.collect::<Vec<_>>().join(":")
    }

    /// `extra.dm_threads`: whether the threads of a private chat of Telegram are one conversation.
    fn shares_direct_threads(&self) -> bool {
        let mode = self
            .extra
            .get("dm_threads")
            .filter(|mode| is_truthy_value(mode));
        let mode = mode.map_or_else(
            || "per_thread".to_owned(),
            |mode| strip(&python_text(mode)).to_lowercase(),
        );
        if !["shared", "per_thread"].contains(&mode.as_str())
            && !WARNED.swap(true, Ordering::Relaxed)
        {
            warn!(target: "gateway.session_dm_threads", "platforms.telegram.extra.dm_threads={} is not one of per_thread, shared; keeping per_thread", str_repr(mode.as_str()));
        }
        mode == "shared"
    }

    /// The owner named this thread in `extra.dm_topics`.
    fn is_declared_topic(&self, chat: &str, thread: &str) -> bool {
        let list =
            |value: Option<&Value>| value.and_then(Value::as_array).cloned().unwrap_or_default();
        list(self.extra.get("dm_topics"))
            .iter()
            .filter(|entry| {
                entry
                    .get("chat_id")
                    .is_some_and(|id| python_text(id) == chat)
            })
            .flat_map(|entry| list(entry.get("topics")))
            .any(|topic| {
                topic
                    .get("thread_id")
                    .is_some_and(|id| python_text(id) == thread)
            })
    }

    /// Whether several people write in this conversation.
    pub(crate) fn is_shared(&self, source: &SessionSource) -> bool {
        let is_split = if is_set(source.thread_id.as_ref()).is_some() {
            self.thread_sessions_per_user
        } else {
            self.group_sessions_per_user
        };
        source.chat_kind != ChatKind::Direct && (source.shared_session || !is_split)
    }

    /// Puts the name of the sender before the text, if several people write in this conversation.
    pub(crate) fn with_sender(&self, source: &SessionSource, text: &str) -> String {
        match is_set(source.user_name.as_ref()).filter(|_| self.is_shared(source)) {
            None => text.to_owned(),
            Some(name) => {
                // Without these signs a name cannot end the tag early.
                let name =
                    one_line(name, super::session_context::MAX_SIGNS).replace(['[', ']', '|'], "");
                let mut name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                let id = is_set(source.user_id.as_ref());
                if let Some(id) = id.filter(|_| source.platform == Platform::Slack) {
                    name = format!("{name} | Slack user <@{id}>");
                }
                format!("[{name}] {text}")
            }
        }
    }
}
