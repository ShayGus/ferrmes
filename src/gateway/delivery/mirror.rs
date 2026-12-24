//! Writes a message for a chat into the saved chat too. Then the agent of that chat knows what the person got.

use std::path::PathBuf;

use serde_json::{Map, Value, json};

use super::{Result, caught, objects::shown, python_text::strip, values::is_true};
use crate::gateway::rules::{
    Rule,
    live::Live,
    values::{Dict, HermesPath},
};

type Entry = Map<String, Value>;

pub(super) const RULES: &[Rule] = &[
    flow!(
        "gateway.mirror:_resolve_sessions_index",
        &[],
        |call| async {
            let any = Live::name(call, "gateway.mirror:_SESSIONS_INDEX");
            let now: HermesPath = any.field("").await?;
            let first = any.other("gateway.mirror:_SESSIONS_INDEX_AT_IMPORT");
            if now != first.field("").await? {
                return Ok(now);
            }
            let home = "gateway.mirror:get_hermes_home";
            let HermesPath { path } = any.function(home, ()).await?;
            let path = path.join("sessions").join("sessions.json");
            Ok(HermesPath { path })
        }
    ),
    plain!(
        "gateway.mirror:_origin_user_id",
        &[],
        |call, entry: Dict| { user_of(&entry.0) }
    ),
    flow!(
        "gateway.mirror:mirror_to_session",
        &[],
        |call,
         platform: Value,
         chat_id: Value,
         message_text: Value,
         source_label: Value,
         thread_id: Value,
         user_id: Value,
         role: Value,
         session_id: Value| async {
            let any = Live::argument(call, "platform");
            let place = format!(
                "{}:{} thread={} user={}",
                shown(&platform),
                shown(&chat_id),
                shown(&thread_id),
                shown(&user_id)
            );
            let mut session = session_id;
            let work = async {
                if !is_true(&session) {
                    let find = any.other("gateway.mirror:_find_session_id");
                    let about = json!({"thread_id": thread_id, "user_id": user_id});
                    let args = (&platform, shown(&chat_id));
                    session = find.call_named("", args, about).await?;
                }
                if !is_true(&session) {
                    tracing::warn!(
                        "Mirror: no session found for {place} (explicit_id=none, origin-scan bailed)"
                    );
                    return Ok(false);
                }
                let clock = any.other("gateway.mirror:datetime");
                let now = clock.part_of("now", ()).await?;
                let now: Value = now.call("isoformat", ()).await?;
                let message = json!({
                    "role": role, "content": message_text, "timestamp": now, "mirror": true,
                    "mirror_source": source_label,
                });
                let add = any.other("gateway.mirror:_append_to_sqlite");
                add.run("", (&session, message)).await?;
                let (session, from) = (shown(&session), shown(&source_label));
                tracing::debug!("Mirror: wrote to session {session} (from {from})");
                Ok(true)
            };
            let done = caught(work.await)?;
            Ok(done.unwrap_or_else(|error| {
                let (session, error) = (shown(&session), error.text());
                tracing::warn!("Mirror failed for {place} session={session}: {error}");
                false
            }))
        }
    ),
    flow!(
        "gateway.mirror:_find_session_id",
        &[],
        |call, chat_id: Value, thread_id: Option<Value>| async {
            let chat = Chat {
                any: Live::argument(call, "platform"),
                // Without a topic the message is for the chat itself: its first topic, the chat without topics, or a
                // topic of Discord, which has the same number as its chat.
                topics: match thread_id {
                    Some(topic) => vec![shown(&topic)],
                    None => vec!["1".to_owned(), String::new(), shown(&chat_id)],
                },
            };
            let found = match caught(chat.in_store().await)? {
                Ok(found) => found,
                Err(error) => {
                    let error = error.text();
                    tracing::debug!("Mirror state.db session lookup failed: {error}");
                    None
                }
            };
            match found {
                Some(found) => Ok(Some(found)),
                None => chat.in_file().await,
            }
        }
    ),
    plain!(
        "gateway.mirror:_find_in_sessions_index",
        &[],
        |call,
         data: Map<String, Value>,
         platform: String,
         chat_id: Value,
         thread_id: String,
         user_id: Value| {
            newest(&data, &platform, &shown(&chat_id), &thread_id, &user_id)
        }
    ),
    flow!(
        "gateway.mirror:_append_to_sqlite",
        &[],
        |call, message: Dict| async {
            let session = Live::argument(call, "session_id");
            let (role, content) = (message.0.get("role"), message.0.get("content"));
            let role = role.cloned().unwrap_or_else(|| "assistant".into());
            let new = session.other("persistence.conversation.messages:NewMessage");
            let about = json!({"role": role, "content": content});
            let new = new.part_of_named("", (), about).await?;
            let open = session.other("persistence_assembly:profile_scope");
            let place = open.part_of("", ()).await?;
            let open = open.other("persistence_assembly:open_persistence");
            let store = open.open("", [place], json!({})).await?;
            let done = store
                .object()?
                .run("messages.append", (&session, new))
                .await;
            store.leave(done).await
        }
    ),
];

fn user_of(entry: &Entry) -> String {
    let user = entry.get("origin").and_then(|origin| origin.get("user_id"));
    let user = user.filter(|user| is_true(user));
    user.map_or_else(String::new, shown)
}

/// The number of the newest chat in the old file `sessions.json` that is at this place.
fn newest(data: &Entry, platform: &str, chat: &str, topic: &str, user: &Value) -> Option<Value> {
    let is_here = |entry: &&Entry| {
        let origin = entry.get("origin").and_then(Value::as_object);
        let part = |name: &str| origin.and_then(|origin| origin.get(name));
        let app = part("platform").filter(|app| is_true(app));
        let app = app
            .or_else(|| entry.get("platform"))
            .and_then(Value::as_str);
        let here = part("thread_id").filter(|topic| is_true(topic));
        app.unwrap_or_default().to_lowercase() == platform.to_lowercase()
            && part("chat_id").map_or_else(String::new, shown) == chat
            && here.map_or_else(String::new, shown) == topic
    };
    // A name with `_` first is a note in the file and not a chat.
    let entries = data.iter().filter(|(name, _)| !name.starts_with('_'));
    let entries = entries.filter_map(|(_, entry)| entry.as_object());
    let mut found: Vec<&Entry> = entries.filter(is_here).collect();
    if is_true(user) {
        let user = shown(user);
        let is_own = |entry: &&Entry| user_of(entry) == user;
        if found.iter().any(is_own) {
            found.retain(is_own);
        } else if found.len() > 1 {
            // The message must not go into the chat of another person.
            return None;
        }
    } else {
        let users = found.iter().map(|entry| strip(&user_of(entry)).to_owned());
        let mut users: Vec<_> = users.filter(|user| !user.is_empty()).collect();
        users.sort();
        users.dedup();
        if users.len() > 1 {
            return None;
        }
    }
    let time = |entry: &Entry| {
        let time = entry.get("updated_at").and_then(Value::as_str);
        time.unwrap_or_default().to_owned()
    };
    let later = |a, b| if time(b) > time(a) { b } else { a };
    found.into_iter().reduce(later)?.get("session_id").cloned()
}

struct Chat<'a> {
    any: Live<'a>,
    topics: Vec<String>,
}

impl Chat<'_> {
    async fn in_store(&self) -> Result<Option<String>> {
        let any = &self.any;
        let place = any.other("persistence_assembly:profile_scope");
        let place = place.part_of("", ()).await?;
        let open = any.other("persistence_assembly:open_persistence");
        let store = open.open("", [place], json!({})).await?;
        let work = async {
            let store = store.object()?;
            for topic in &self.topics {
                let place = json!({
                    "platform": any, "chat_id": any.given("chat_id"), "thread_id": topic,
                    "user_id": any.given("user_id"),
                });
                let find = "routing.session_for_origin";
                let session: Value = store.call_named(find, (), place).await?;
                if is_true(&session) {
                    return Ok(Some(shown(&session)));
                }
            }
            Ok(None)
        };
        let done = work.await;
        store.leave(done).await
    }

    /// The same in the file of an older Hermes.
    async fn in_file(&self) -> Result<Option<String>> {
        let any = &self.any;
        let path = "gateway.mirror:_resolve_sessions_index";
        let HermesPath { path }: HermesPath = any.function(path, ()).await?;
        let Some(data) = read(path) else {
            return Ok(None);
        };
        let find = any.other("gateway.mirror:_find_in_sessions_index");
        for topic in &self.topics {
            let place = (any.given("chat_id"), topic, any.given("user_id"));
            let session: Value = find
                .call("", (&data, any, place.0, place.1, place.2))
                .await?;
            if is_true(&session) {
                return Ok(Some(shown(&session)));
            }
        }
        Ok(None)
    }
}

fn read(path: PathBuf) -> Option<Value> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}
