//! The messages of a group that nobody sent to the bot. The model knows them when somebody asks it something there.
//!
//! Ported from `plugins/platforms/telegram/telegram_group_observe.py` of Hermes Agent v1.0.8 (MIT, see
//! test-kit/HERMES-LICENSE).

use std::sync::Arc;

use ferrmes_channels::MessageEvent;
use ferrmes_types::{Content, NewMessage, PlatformMessageId, UserMessage};
use serde_json::{Map, json};
use tracing::{info, warn};

use crate::gateway::{
    Gateway,
    chat_apps::{
        chats::{self, Place},
        runner::Bot,
    },
};

/// The channel says this in a group where the bot overhears (`_TELEGRAM_OBSERVED_CONTEXT_PROMPT_MARKER`).
pub(in crate::gateway::chat_apps) const OVERHEARD: &str = "observed Telegram group context";

/// A message of a group that nobody sent to the bot goes into the chat, for the next question there.
pub(in crate::gateway::chat_apps) async fn observe(
    gateway: &Arc<Gateway>,
    bot: &Arc<Bot>,
    event: &MessageEvent,
) {
    let now = bot.live.now();
    let place = Place::of(gateway, &now, &event.source, false);
    match save_observed(gateway, &place, event).await {
        Ok(()) => info!(
            target: "hermes_plugins.platforms__telegram.adapter",
            "[Telegram] Telegram group message observed (no bot trigger): chat={} from={}",
            event.source.chat_id,
            event.user_id.as_deref().unwrap_or("unknown")
        ),
        Err(problem) => warn!(
            target: "hermes_plugins.platforms__telegram.adapter",
            "[Telegram] Failed to observe Telegram group message: {problem}"
        ),
    }
}

async fn save_observed(
    gateway: &Arc<Gateway>,
    place: &Place,
    event: &MessageEvent,
) -> Result<(), String> {
    let route = chats::route(gateway, place, &event.source).await;
    let (id, _) = route.map_err(|problem| problem.to_string())?;
    let mut message = NewMessage::from(UserMessage {
        content: Content::Text(event.text.clone()),
    });
    message.details.observed = true;
    message.details.platform_message_id = PlatformMessageId::new(event.message_id.clone()).ok();
    if let Some(media) = &event.telegram_observed_media {
        let media = json!({
            "kind": media.kind.as_str(), "name": media.name, "length": media.length,
        });
        let named = Map::from_iter([("observed_media".to_owned(), media)]);
        message.details.display_metadata = named.into();
    }
    let saved = gateway
        .storage
        .write(move |store| store.append(&id, &message))
        .await;
    saved.map(drop).map_err(|problem| problem.log_message())
}
