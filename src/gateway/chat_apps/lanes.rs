//! Where the messages about a running turn go.
//!
//! Ported from `_run_agent_progress_threading` in `gateway/run_turn.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE). Only a chat behind a relay has more than one such place.

use ferrmes_channels::{MessageEvent, Platform, Recipient, RelayChannel, SessionSource};
use serde_json::{Map, Value};

use super::{connection::Connection, delivery::recipient_of_notice};

/// The place of what a turn says about itself: its notices, its questions and the text that grows
/// (`_status_thread_metadata`). It answers no message.
pub(super) fn of_turn(event: &MessageEvent, channel: &Connection) -> Recipient {
    let source = &event.source;
    let mut own = recipient_of_notice(event);
    let answered = own.reply_to.take();
    if source.relay.is_none() {
        return own;
    }
    let mut place = Recipient::chat(&source.chat_id);
    place.thread_id = thread(source, answered.as_ref(), channel);
    if place.thread_id.is_none() {
        if waits_for_thread(source) {
            add(&mut place.metadata, "reply_to_message_id", answered);
        }
        return place;
    }
    if place.thread_id == source.thread_id {
        return own;
    }
    if source.platform == Platform::Slack && answered.is_some() {
        add(&mut place.metadata, "message_id", answered);
    }
    place
}

/// The place of the calls of tools and of the thoughts (`_progress_metadata` and `_progress_reply_to`).
pub(super) fn of_work(event: &MessageEvent, channel: &Connection, has_card: bool) -> Recipient {
    let source = &event.source;
    let mut place = as_notice(of_turn(event, channel), source);
    let Some(relay) = &source.relay else {
        return place;
    };
    if has_card {
        for (name, id) in [
            ("recipient_team_id", &relay.scope_id),
            ("slack_team_id", &relay.scope_id),
            ("recipient_user_id", &source.user_id),
        ] {
            let id = id.clone().filter(|id| !id.is_empty());
            if id.is_some() && !place.metadata.contains_key(name) {
                add(&mut place.metadata, name, id);
            }
        }
    }
    let is_reply = match source.platform {
        Platform::Mattermost => place.thread_id.is_some() && place.thread_id == source.thread_id,
        Platform::Buzz => true,
        _ => waits_for_thread(source),
    };
    if is_reply {
        place.reply_to = recipient_of_notice(event).reply_to;
    }
    place
}

/// Tells the connector of Discord that a message is no part of the conversation (`_non_conversational_metadata`).
pub(super) fn as_notice(mut place: Recipient, source: &SessionSource) -> Recipient {
    if source.relay.is_some() && source.platform == Platform::Discord {
        place
            .metadata
            .insert("non_conversational".to_owned(), true.into());
    }
    place
}

/// The thread of the turn (`_resolve_progress_thread_id`). In some chat apps, a message outside a thread opens one.
fn thread(
    source: &SessionSource,
    answered: Option<&String>,
    channel: &Connection,
) -> Option<String> {
    let own = source.thread_id.clone().filter(|id| !id.is_empty());
    let is_flat = source.platform == Platform::Slack
        && !channel.relay().is_none_or(RelayChannel::replies_in_thread);
    if is_flat {
        // The id of the message itself only names the conversation here. There is no such thread.
        return own.filter(|id| Some(id) != answered);
    }
    let opens_thread = matches!(
        source.platform,
        Platform::Slack | Platform::Mattermost | Platform::Buzz
    );
    own.or_else(|| answered.cloned().filter(|_| opens_thread))
}

/// Whether the first message of the turn opens a thread in Discord, so that all others must follow it there.
fn waits_for_thread(source: &SessionSource) -> bool {
    let thread = source
        .relay
        .as_ref()
        .and_then(|relay| relay.prospective_thread_id.as_ref());
    source.platform == Platform::Discord
        && source.thread_id.as_ref().is_none_or(String::is_empty)
        && thread.is_some_and(|id| !id.is_empty())
}

fn add(metadata: &mut Map<String, Value>, name: &str, id: Option<String>) {
    metadata.insert(name.to_owned(), id.into());
}
