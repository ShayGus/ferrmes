//! What the bot sends to Mattermost: texts, changes of a text, and that it is typing.

use serde_json::{Value, json};

use super::{
    app,
    server::{quiet, result},
};
use crate::gateway::{
    apps::kit::sent,
    pattern::{Pattern, group},
    python::{is_true, str_of},
    rules::{Rule, macros::plain},
};

pub(in crate::gateway) const RULES: &[Rule] = &[
    app!("send", |bot,
                  chat_id: Value,
                  content: Value,
                  reply_to: Value,
                  metadata: Value| async {
        if !is_true(&content) {
            return Ok(sent(&json!({"success": true})));
        }
        let text: Value = bot.call("format_message", [content]).await?;
        let parts: Vec<Value> = bot.call("truncate_message", (text, LONGEST_POST)).await?;
        let mut last = sent(&json!({"success": true}));
        for part in parts {
            let post = (&chat_id, part, &reply_to, &metadata);
            let answer: Option<Value> = bot.call("_post_message", post).await?;
            let is_there = answer
                .as_ref()
                .is_some_and(|answer| answer.get("id").is_some());
            last = result(answer.as_ref(), "Failed to create post");
            if !is_there {
                break;
            }
        }
        Ok(last)
    }),
    app!("get_chat_info", |bot, chat_id: Value| async {
        let chat: Value = bot
            .call("_api_get", [format!("channels/{}", str_of(&chat_id))])
            .await?;
        if !is_true(&chat) {
            return Ok(json!({"name": chat_id, "type": "channel"}));
        }
        let name = |key: &str| chat.get(key).filter(|name| is_true(name));
        let name = name("display_name")
            .or_else(|| name("name"))
            .unwrap_or(&chat_id);
        let kind = chat.get("type").and_then(Value::as_str).unwrap_or("O");
        Ok(json!({"name": name, "type": kind_of(kind)}))
    }),
    app!("send_typing", |bot, chat_id: Value| async {
        let id: Value = bot.field("_bot_user_id").await?;
        let path = format!("users/{}/typing", str_of(&id));
        bot.call::<Value>("_api_post", (path, json!({"channel_id": chat_id})))
            .await?;
        Ok(())
    }),
    app!(
        "edit_message",
        |bot, message_id: Value, content: Value| async {
            let text: Value = bot.call("format_message", [content]).await?;
            let post = json!({"message": text, "props": quiet(None)});
            let path = format!("posts/{}/patch", str_of(&message_id));
            let answer: Option<Value> = bot.call("_api", ("PUT", path, post)).await?;
            Ok(result(answer.as_ref(), "Failed to edit post"))
        }
    ),
    plain!(
        "plugins.platforms.mattermost.adapter:MattermostAdapter.format_message",
        &[],
        |call, content: String| {
            PICTURE.replace(&content, |found| {
                group(found, 2).unwrap_or_default().to_owned()
            })
        }
    ),
];

/// The server takes 16,383 letters. A shorter post is easier to read.
const LONGEST_POST: usize = 4000;

/// `![text](address)`. Mattermost shows the picture of a plain address.
static PICTURE: Pattern = Pattern::new(r"!\[([^\]]*)\]\(([^)]+)\)", "");

/// The kind of a chat for its letter at Mattermost.
pub(super) fn kind_of(letter: &str) -> &'static str {
    match letter {
        "D" => "dm",
        "G" | "P" => "group",
        _ => "channel",
    }
}
