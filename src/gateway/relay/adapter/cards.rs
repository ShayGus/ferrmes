//! The list of the steps of a turn, that Slack shows as a card. These frames only inform, so no error of them may end
//! the turn.

use serde_json::{Map, Value, json};

use super::{
    bot,
    chats::{Able, app_or_first},
    drafts::{has_line, note_refusal, order},
};
use crate::gateway::{
    apps::kit::{failed, sent, text_of},
    commands::step::{Step, except},
    python::{is_true, str_of},
    relay::{
        egress::{is_refused, why},
        small::with_scope,
    },
    rules::{Rule, live::Live, macros::plain},
};

type Known = Map<String, Value>;

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "gateway.relay.adapter:RelayAdapter._card_key",
        &[],
        |call, reply_to: Value, metadata: Option<Known>| {
            key_of(&reply_to, &metadata.unwrap_or_default())
        }
    ),
    plain!(
        "gateway.relay.adapter:RelayAdapter._task_card_metadata",
        &[],
        |call, reply_to: Value, metadata: Option<Known>| {
            in_topic(&reply_to, metadata.unwrap_or_default())
        }
    ),
    bot!("_card_frame", |bot,
                         chat_id: Value,
                         op: String,
                         reply_to: Value,
                         metadata: Known,
                         fields: Known| async {
        Ok(
            match card(bot, &chat_id, &op, &reply_to, metadata, fields).await? {
                Ok(result) => result,
                Err(why) => failed(why),
            },
        )
    }),
    bot!(
        "native_task_card_destination_supported",
        |bot, chat_id: Value, reply_to: Value, metadata: Option<Known>| async {
            if app_or_first(bot, &str_of(&chat_id)).await? != "slack" {
                return Ok(true);
            }
            let known = in_topic(&reply_to, metadata.unwrap_or_default());
            let topic = known.get("thread_id").filter(|topic| !topic.is_null());
            let topic = topic.or_else(|| known.get("thread_ts"));
            Ok(topic.is_some_and(Value::is_string))
        }
    ),
    bot!("send_native_task_card_progress", |bot,
                                            chat_id: Value,
                                            tasks: Value,
                                            reply_to: Value,
                                            metadata: Option<
        Known,
    >| async {
        let known = in_topic(&reply_to, metadata.unwrap_or_default());
        let fields = Map::from_iter([("chunks".to_owned(), tasks)]);
        let result = card(bot, &chat_id, "task_card", &reply_to, known, fields).await?;
        let result = match result {
            Ok(result) => result,
            Err(why) => return Ok(failed(why)),
        };
        if result.get("success").is_some_and(is_true) {
            return Ok(sent(&json!({"success": true})));
        }
        if is_refused(&result) {
            note_refusal(bot, "task_card", &str_of(&chat_id), &result).await?;
        }
        let error = text_of(result.get("error"));
        let error = if error.is_empty() {
            why(&result)
        } else {
            error
        };
        Ok(sent(
            &json!({"success": false, "error": error, "raw_response": result}),
        ))
    }),
    bot!("stop_native_task_card_progress", |bot,
                                            chat_id: Value,
                                            reply_to: Value,
                                            metadata: Option<
        Known,
    >| async {
        let known = metadata.unwrap_or_default();
        let name = "task_card_stop";
        let result = card(bot, &chat_id, name, &reply_to, known, Map::new()).await?;
        Ok(match result {
            Ok(result) => sent(&json!({
                "success": result.get("success").is_some_and(is_true), "error": result.get("error"),
                "raw_response": result,
            })),
            Err(why) => failed(why),
        })
    }),
];

/// The name of the card of one turn.
fn key_of(reply_to: &Value, known: &Known) -> String {
    let names = [
        "message_id",
        "reply_to_message_id",
        "thread_ts",
        "thread_id",
    ];
    let words = names.into_iter().filter_map(|name| known.get(name));
    let mut words = std::iter::once(reply_to).chain(words);
    let turn = words.find(|word| is_true(word));
    format!("turn:{}", turn.map_or_else(|| "root".to_owned(), str_of))
}

fn in_topic(reply_to: &Value, mut known: Known) -> Known {
    if is_true(reply_to) && !known.contains_key("thread_ts") {
        known.insert("thread_ts".to_owned(), json!(str_of(reply_to)));
    }
    known
}

/// Sends one frame of a card. The inner error is the reason why the caller must show a text.
async fn card(
    bot: &Live<'_>,
    chat_id: &Value,
    name: &str,
    reply_to: &Value,
    known: Known,
    fields: Known,
) -> Step<Result<Value, String>> {
    if !Able::first(bot).await?.lists("task_card") {
        return Ok(Err("connector does not advertise task_card".to_owned()));
    }
    if !has_line(bot).await? {
        return Ok(Err("no transport".to_owned()));
    }
    let chat = str_of(chat_id);
    let mut action = json!({"op": name, "chat_id": chat_id, "card_id": key_of(reply_to, &known)});
    let known = with_scope(bot, &chat, known, None).await?;
    if let Some(action) = action.as_object_mut() {
        action.extend(fields);
        action.insert("metadata".to_owned(), json!(known));
    }
    let result = except(order(bot, &chat, &action).await)?;
    Ok(result.map_err(|error| format!("{name} transport error: {}", error.text())))
}
