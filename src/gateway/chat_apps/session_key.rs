//! Which conversation a message belongs to.
//!
//! Ported from `gateway/session.py` and `gateway/session_dm_threads.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE). The key is a contract: `state.db` and `sessions.json` have it.

use std::sync::atomic::{AtomicBool, Ordering};

use ferrmes_channels::{ChatKind, Platform, SessionSource, python_text};
use ferrmes_tools::is_truthy_value;
use ferrmes_types::str_repr;
use serde_json::Value;
use tracing::warn;

use super::{config::AppProfile, session_context::one_line, strip};

static WARNED: AtomicBool = AtomicBool::new(false);

fn is_set(id: Option<&String>) -> Option<&str> {
    id.map(String::as_str).filter(|id| !id.is_empty())
}

impl AppProfile {
    /// The key of the conversation. `profile` is the name of the profile, and nothing for the default one.
    /// `is_topic_mode` tells whether the person turned on `/topic` in this chat: then each thread is a conversation.
    pub(crate) fn session_key(
        &self,
        source: &SessionSource,
        profile: Option<&str>,
        is_topic_mode: impl FnOnce() -> bool,
    ) -> String {
        let is_direct = source.chat_kind == ChatKind::Direct;
        let mut thread = is_set(source.thread_id.as_ref());
        if is_direct
            && source.platform == Platform::Telegram
            && let Some(id) = thread
            && self.shares_direct_threads()
            && !self.is_declared_topic(&source.chat_id, id)
            && !is_topic_mode()
        {
            thread = None;
        }
        let user = is_set(source.user_id.as_ref()).filter(|_| {
            if is_direct {
                // Without a chat, all people would share one conversation.
                source.chat_id.is_empty()
            } else {
                self.group_sessions_per_user
                    && !source.shared_session
                    && (thread.is_none() || self.thread_sessions_per_user)
            }
        });
        let name = match profile {
            None | Some("" | "default") => "main",
            // `~` is in no name of a profile, so this is not the default one.
            Some("main") => "main~",
            Some(name) => name,
        };
        let chat = Some(source.chat_id.as_str()).filter(|chat| !chat.is_empty());
        let (first, second) = if is_direct {
            (user, thread)
        } else {
            (thread, user)
        };
        let start = [
            "agent",
            name,
            source.platform.as_str(),
            source.chat_kind.as_str(),
        ];
        let parts = start
            .into_iter()
            .chain([chat, first, second].into_iter().flatten());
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
                let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
                format!("[{name}] {text}")
            }
        }
    }
}
