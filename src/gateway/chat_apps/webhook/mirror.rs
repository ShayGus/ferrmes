//! A copy of an answer in the chat of the person who reads it, so that the agent there knows what the person was told.
//!
//! Ported from `gateway/mirror.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::collections::HashSet;

use ferrmes_channels::python_text;
use ferrmes_storage::Origin;
use ferrmes_types::{Content, NewMessage, SessionId, UserMessage};
use serde_json::Value;
use tokio::fs;
use tracing::{debug, warn};

use crate::gateway::Gateway;

const LOG: &str = "gateway.mirror";

/// Writes the text into the chat as a message of the person. Returns whether there is such a chat.
pub(super) async fn write(
    gateway: &Gateway,
    platform: &str,
    chat_id: &str,
    thread: Option<&str>,
    text: &str,
) -> bool {
    let named = thread.unwrap_or("None");
    let Some(chat) = find(gateway, platform, chat_id, thread).await else {
        warn!(target: LOG, "Mirror: no session found for {platform}:{chat_id} thread={named} user=None (explicit_id=none, origin-scan bailed)");
        return false;
    };
    let message = NewMessage::from(UserMessage {
        content: Content::Text(text.to_owned()),
    });
    let written = match SessionId::new(&*chat) {
        Ok(id) => {
            let append = gateway
                .storage
                .write(move |store| store.append(&id, &message));
            append.await.map_err(|problem| problem.log_message())
        }
        Err(problem) => Err(problem.to_string()),
    };
    match written {
        Ok(_) => {
            debug!(target: LOG, "Mirror: wrote to session {chat} (from webhook)");
            true
        }
        Err(problem) => {
            warn!(target: LOG, "Mirror failed for {platform}:{chat_id} thread={named} user=None session={chat}: {problem}");
            false
        }
    }
}

/// `_find_session_id`. Without a thread, the room "General" counts first, then the chat itself, then a thread with the id
/// of its chat.
async fn find(
    gateway: &Gateway,
    platform: &str,
    chat_id: &str,
    thread: Option<&str>,
) -> Option<String> {
    let probes: Vec<String> = match thread {
        Some(thread) => vec![thread.to_owned()],
        None => ["1", "", chat_id].map(str::to_owned).into(),
    };
    let (threads, app, chat) = (probes.clone(), platform.to_owned(), chat_id.to_owned());
    let found = gateway.storage.read(move |reader| {
        for thread in &threads {
            let origin = Origin {
                platform: &app,
                chat_id: &chat,
                thread_id: thread,
            };
            if let Some(found) = reader.chat_of_origin(origin)? {
                return Ok(Some(found.to_string()));
            }
        }
        Ok(None)
    });
    match found.await {
        Ok(Some(found)) => return Some(found),
        Ok(None) => {}
        Err(problem) => {
            let problem = problem.log_message();
            debug!(target: LOG, "Mirror state.db session lookup failed: {problem}");
        }
    }
    // An older version of Hermes had its chats only in this file.
    let index = gateway.home.path().join("sessions/sessions.json");
    let index = fs::read_to_string(index).await.ok()?;
    let index = serde_json::from_str(index.trim_start_matches('\u{feff}')).ok()?;
    (probes.iter()).find_map(|thread| find_in_index(&index, platform, chat_id, thread))
}

/// `_find_in_sessions_index`, for a message that names no person.
pub(super) fn find_in_index(
    index: &Value,
    platform: &str,
    chat_id: &str,
    thread: &str,
) -> Option<String> {
    let text = |value: &Value| match value {
        Value::Null => String::new(),
        value => python_text(value),
    };
    let filled = |value: &Value| Some(text(value)).filter(|text| !text.is_empty());
    let fits = |entry: &Value| {
        let origin = &entry["origin"];
        let app = filled(&origin["platform"]).unwrap_or_else(|| text(&entry["platform"]));
        app.to_lowercase() == platform.to_lowercase()
            && text(&origin["chat_id"]) == chat_id
            && text(&origin["thread_id"]) == thread
    };
    let entries = index.as_object()?.iter();
    let found: Vec<_> = entries
        // The other names hold notes about the file.
        .filter(|(name, entry)| !name.starts_with('_') && entry.is_object() && fits(entry))
        .map(|(_, entry)| entry)
        .collect();
    let users = found
        .iter()
        .filter_map(|entry| filled(&entry["origin"]["user_id"]));
    let users = users.map(|user| user.trim().to_owned());
    let users: HashSet<_> = users.filter(|user| !user.is_empty()).collect();
    if users.len() > 1 {
        return None;
    }
    let when = |entry: &Value| text(&entry["updated_at"]);
    let newest = found.into_iter().reduce(|best, entry| {
        if when(entry) > when(best) {
            entry
        } else {
            best
        }
    })?;
    filled(&newest["session_id"])
}
