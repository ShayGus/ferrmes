//! The name of a Discord thread. The connector can start a thread for the answer, and the title of the chat becomes its
//! name.
//!
//! Ported from `gateway/run_topics.py` of Hermes Agent v1.0.8 (MIT, see test-kit/HERMES-LICENSE).

use std::{sync::Arc, time::Duration};

use ferrmes_channels::{Platform, SessionSource, TextUnit};
use ferrmes_prompt::python_repr;
use tracing::info;

use super::super::{approvals::fitted, runner::Bot, telegram::topics::texts::NEW_TOPIC};

/// A thread that gets the title.
#[derive(Debug, PartialEq)]
enum Target {
    /// The connector started this thread for the message.
    Own { thread: String, name: String },
    /// The connector starts this thread for the answer.
    Coming(String),
    /// The result of the answer names the thread, if the connector starts one.
    Unknown,
}

/// `_is_discord_auto_thread_lane` and `_is_relay_discord_channel_lane`.
fn target(source: &SessionSource) -> Option<Target> {
    let relay = source.relay.as_ref()?;
    if source.platform != Platform::Discord {
        return None;
    }
    let set = |id: &Option<String>| id.clone().filter(|id| !id.is_empty());
    let thread = set(&source.thread_id);
    if relay.chat_type.as_deref() == Some("thread") && relay.auto_thread_created {
        let name = set(&relay.auto_thread_initial_name);
        let (thread, name) = thread.zip(name)?;
        return Some(Target::Own { thread, name });
    }
    let is_channel = matches!(relay.chat_type.as_deref(), Some("group" | "channel"));
    if source.chat_id.is_empty() || thread.is_some() || !is_channel {
        return None;
    }
    Some(set(&relay.prospective_thread_id).map_or(Target::Unknown, Target::Coming))
}

/// Discord takes 100 UTF-16 units at most.
fn name_for(title: &str) -> String {
    let name = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return NEW_TOPIC.to_owned();
    }
    if TextUnit::Utf16.length(&name) <= 80 {
        return name;
    }
    let start = fitted(&name, 77, TextUnit::Utf16);
    let start = start.strip_suffix("...").unwrap_or(&start);
    format!("{}...", start.trim_end())
}

/// Gives a thread of Discord the title of its chat. `limit`: how long the answer can take.
pub(in crate::gateway::chat_apps) async fn rename(
    bot: Arc<Bot>,
    source: SessionSource,
    title: String,
    limit: Duration,
) {
    let Some(target) = target(&source) else {
        return;
    };
    let connection = bot.channel();
    let Some(relay) = connection
        .as_deref()
        .and_then(|connection| connection.relay())
    else {
        return;
    };
    let chat = &source.chat_id;
    let (thread, first_name) = match target {
        Target::Own { thread, name } => (thread, Some(name)),
        Target::Coming(thread) => (thread, None),
        Target::Unknown => match relay.wait_for_auto_thread_info(chat, limit).await {
            Some((thread, _)) => (thread, None),
            None => return,
        },
    };
    let name = name_for(&title);
    let lane = if first_name.is_some() {
        "native"
    } else {
        "relay"
    };
    info!(
        target: "gateway.run",
        "discord auto-thread rename: thread={thread} lane={lane} new_title={}",
        python_repr(&name.clone().into())
    );
    let is_done = match &first_name {
        Some(first) => relay.rename_thread(&thread, &name, Some(first), false, None),
        None => relay.rename_thread(&thread, &name, None, true, Some(chat)),
    };
    let is_done = if is_done.await { "True" } else { "False" };
    info!(target: "gateway.run", "discord auto-thread rename result: thread={thread} applied={is_done}");
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        super::super::tests::{compare_behind_relay, source_of},
        *,
    };

    #[test]
    fn a_thread_gets_the_title_as_on_hermes() {
        compare_behind_relay("threads", |case| {
            let source = source_of(Platform::Discord, &case["source"]);
            let of_connector =
                json!({"prefer_connector_created": true, "parent_chat_id": source.chat_id});
            let (thread, more) = match target(&source) {
                Some(Target::Own { thread, name }) => {
                    (thread.into(), json!({"only_if_current_name": name}))
                }
                Some(Target::Coming(thread)) => (thread.into(), of_connector),
                Some(Target::Unknown) if case["sent"].is_string() => {
                    (case["sent"].clone(), of_connector)
                }
                _ => return json!([]),
            };
            json!([[thread, name_for(case["title"].as_str().unwrap()), more]])
        });
    }
}
