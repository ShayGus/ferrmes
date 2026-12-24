//! The signs under a message of a person, and topics with a name.

use serde_json::{Map, Value, json};

use super::{
    bot,
    chats::{app_of, ids_of, name_of},
    media::{Order, try_order},
};
use crate::gateway::{
    apps::kit::text_of,
    commands::step::Step,
    python::{first_letters, is_true, str_of, strip, words},
    relay::small::with_scope,
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_word},
    },
};

/// The signs for "I work on it", "done" and "it failed".
type Signs = [&'static str; 3];

const SIGNS: Signs = ["👀", "✅", "❌"];
/// Telegram takes only some signs, and the usual ones are not among them.
const SIGNS_OF_TELEGRAM: Signs = ["👀", "👍", "👎"];

pub(in crate::gateway) const RULES: &[Rule] = &[
    bot!("_ack_emoji", |bot, chat_id: Value| async {
        let items = signs(bot, &bot.given("event"), &str_of(&chat_id)).await?;
        Ok(Tuple { items })
    }),
    bot!("_react", |bot,
                    chat_id: Value,
                    message_id: Value,
                    emoji: String,
                    remove: bool| async {
        react(bot, &chat_id, &message_id, &emoji, remove).await
    }),
    bot!("on_processing_start", |bot| async {
        let event = bot.given("event");
        let (message, chat) = ids_of(&event).await?;
        if is_true(&message) && is_true(&chat) {
            let [eyes, _, _] = signs(bot, &event, &str_of(&chat)).await?;
            react(
                bot,
                &json!(str_of(&chat)),
                &json!(str_of(&message)),
                eyes,
                false,
            )
            .await?;
        }
        Ok(())
    }),
    bot!("on_processing_complete", |bot, outcome: Value| async {
        let event = bot.given("event");
        let (message, chat) = ids_of(&event).await?;
        if !is_true(&message) || !is_true(&chat) {
            return Ok(());
        }
        let (message, chat) = (json!(str_of(&message)), json!(str_of(&chat)));
        let [eyes, good, bad] = signs(bot, &event, &str_of(&chat)).await?;
        react(bot, &chat, &message, eyes, true).await?;
        if is_word(&outcome, "success") {
            react(bot, &chat, &message, good, false).await?;
        } else if is_word(&outcome, "failure") {
            react(bot, &chat, &message, bad, false).await?;
        }
        Ok(())
    }),
    bot!(
        "create_handoff_thread",
        |bot, parent_chat_id: Value, name: Value| async {
            let chat = str_of(&parent_chat_id);
            let name = text_of(Some(&name));
            let name = Some(strip(&name)).filter(|name| !name.is_empty());
            let action = json!({
                "op": "thread_create", "chat_id": chat,
                "thread_name": first_letters(name.unwrap_or("handoff"), 100),
                "metadata": with_scope(bot, &chat, Map::new(), None).await?,
            });
            let result = try_order(bot, quiet(&chat, action, None, &chat)).await?;
            let result = result.unwrap_or_default();
            let word = |name: &str| result.get(name).filter(|word| is_true(word));
            let topic = word("thread_id").or_else(|| word("message_id"));
            Ok(topic.map(str_of))
        }
    ),
    bot!(
        "rename_thread",
        |bot,
         thread_id: Value,
         name: Value,
         only_if_current_name: Value,
         prefer_connector_created: bool,
         parent_chat_id: Value| async {
            let name = text_of(Some(&name));
            let name = words(&name).collect::<Vec<_>>().join(" ");
            if name.is_empty() || !is_true(&thread_id) {
                return Ok(false);
            }
            let topic = str_of(&thread_id);
            let chat = if is_true(&parent_chat_id) {
                str_of(&parent_chat_id)
            } else {
                topic.clone()
            };
            let mut action = json!({
                "op": "thread_rename", "chat_id": chat, "message_id": topic,
                "thread_name": first_letters(&name, 100),
                "metadata": with_scope(bot, &chat, Map::new(), None).await?,
            });
            // A person can have given the topic another name, and then it must stay.
            if prefer_connector_created {
                action["only_if_connector_created"] = json!(true);
            } else if !only_if_current_name.is_null() {
                action["only_if_current_name"] = json!(str_of(&only_if_current_name));
            }
            let app = match app_of(bot, &chat).await? {
                Some(app) => Some(app),
                None => app_of(bot, &topic).await?,
            };
            let result = try_order(bot, quiet(&chat, action, app, &topic)).await?;
            Ok(result.is_some())
        }
    ),
];

/// An order that may fail. The log gets only an information then.
fn quiet<'b>(chat: &'b str, action: Value, app: Option<String>, subject: &'b str) -> Order<'b> {
    Order {
        chat,
        action,
        app,
        subject: Some(subject),
        level: Some("info"),
        shows_refusal: false,
        shows_doubt: false,
    }
}

/// The signs for the chat app of this message.
async fn signs(bot: &Live<'_>, event: &Live<'_>, chat: &str) -> Step<Signs> {
    for place in 0..3 {
        let app = match place {
            0 => {
                let app = event.known_field::<Value>("source.platform").await?;
                app.map(|app| text_of(Some(&name_of(&app))))
            }
            1 => app_of(bot, chat).await?,
            _ => {
                let app = bot.known_field::<Value>("descriptor.platform").await?;
                app.map(|app| text_of(Some(&name_of(&app))))
            }
        };
        let app = app.unwrap_or_default().to_lowercase();
        // This is the name of the adapter, and not of a chat app.
        if !app.is_empty() && app != "relay" {
            let is_telegram = app == "telegram";
            return Ok(if is_telegram {
                SIGNS_OF_TELEGRAM
            } else {
                SIGNS
            });
        }
    }
    Ok(SIGNS)
}

async fn react(
    bot: &Live<'_>,
    chat_id: &Value,
    message: &Value,
    sign: &str,
    goes_away: bool,
) -> Step<bool> {
    if !is_true(chat_id) || !is_true(message) {
        return Ok(false);
    }
    let chat = str_of(chat_id);
    let action = json!({
        "op": "react", "chat_id": chat_id, "message_id": message, "emoji": sign, "remove": goes_away,
        "metadata": with_scope(bot, &chat, Map::new(), None).await?,
    });
    let order = Order {
        chat: &chat,
        action,
        app: None,
        subject: None,
        level: None,
        shows_refusal: false,
        shows_doubt: false,
    };
    Ok(try_order(bot, order).await?.is_some())
}
