//! A text that grows in the chat while the model writes it. In Slack this text is the message itself, so the end of the
//! turn must close it and not send a second message.

use serde_json::{Map, Value, json};

use super::{
    bot,
    chats::{answer_of, app_of, can_draft, is_message},
    slack::formatted,
};
use crate::gateway::{
    apps::kit::{failed, is_set, sent, text_of},
    commands::step::{Step, except},
    python::{is_true, str_of},
    relay::{
        egress::{is_refused, why},
        small::with_scope,
    },
    rules::{
        HermesError, Rule,
        live::Live,
        macros::{flow, plain},
    },
};

type Known = Map<String, Value>;

const OPEN: &str = "_open_draft_by_chat";
const CLOSED: &str = "_sealed_draft_by_chat";
const LATE: &str = "_tombstone_swallow_logged";
/// The most chats that the adapter remembers in each of these lists.
const MOST: usize = 512;

pub(in crate::gateway) const RULES: &[Rule] = &[
    plain!(
        "gateway.relay.adapter:RelayAdapter._draft_key",
        &[],
        |call, chat_id: Value, metadata: Option<Known>| {
            key_of(&str_of(&chat_id), &metadata.unwrap_or_default())
        }
    ),
    flow!(
        "gateway.relay.adapter:RelayAdapter._evict_oldest",
        |call, cap: Option<usize>| async {
            let list = Live::argument(call, "d");
            let most = match cap {
                Some(most) => most,
                None => {
                    Live::argument(call, "cls")
                        .field("_DRAFT_STATE_CAP")
                        .await?
                }
            };
            drop_oldest(&list, most).await
        }
    ),
    bot!(
        "_match_open_draft",
        |bot, chat_id: Value, metadata: Option<Known>| async {
            open_one(bot, &str_of(&chat_id), &metadata.unwrap_or_default()).await
        }
    ),
    bot!("_outbound", |bot, chat_id: Value, action: Value| async {
        order(bot, &str_of(&chat_id), &action).await
    }),
    bot!(
        "_text_metadata",
        |bot, chat_id: Value, metadata: Option<Known>| async {
            text_data(bot, &str_of(&chat_id), metadata).await
        }
    ),
    bot!(
        "_draft_frame",
        |bot, chat_id: Value, draft_id: Value, content: Value, metadata: Option<Known>| async {
            // `final` is a word of Rust.
            let is_last: bool = bot.given("final").field("").await?;
            let known = metadata.unwrap_or_default();
            frame(bot, &chat_id, &draft_id, &content, is_last, known).await
        }
    ),
    bot!(
        "send_draft",
        |bot, chat_id: Value, draft_id: Value, content: Value, metadata: Option<Known>| async {
            show(
                bot,
                &chat_id,
                &draft_id,
                &content,
                metadata.unwrap_or_default(),
            )
            .await
        }
    ),
    bot!(
        "_seal_open_draft",
        |bot,
         chat_id: Value,
         content: Value,
         metadata: Option<Known>,
         draft_key: Option<String>| async {
            let known = metadata.unwrap_or_default();
            let key = draft_key.unwrap_or_else(|| key_of(&str_of(&chat_id), &known));
            let fields = close(bot, &chat_id, &content, known, &key).await?;
            Ok(sent(&Value::Object(fields)))
        }
    ),
    bot!(
        "_absorb_into_open_draft",
        |bot, chat_id: Value, content: Value, metadata: Known, interim: bool| async {
            let fields = absorb(bot, &chat_id, &content, &metadata, interim).await?;
            Ok(fields.map(|fields| sent(&Value::Object(fields))))
        }
    ),
    bot!(
        "abandon_open_draft",
        |bot, chat_id: Value, content: Value, metadata: Option<Known>| async {
            let known = metadata.unwrap_or_default();
            let Some(key) = open_one(bot, &str_of(&chat_id), &known).await? else {
                return Ok(sent(&json!({"success": true})));
            };
            Ok(
                match except(close(bot, &chat_id, &content, known, &key).await)? {
                    Ok(fields) => sent(&Value::Object(fields)),
                    Err(error) => failed(format!("abandon seal transport error: {}", error.text())),
                },
            )
        }
    ),
];

/// The name of the text of one turn. Two turns in one topic must not close the text of each other.
fn key_of(chat: &str, known: &Known) -> String {
    let word = |names: [&str; 2]| {
        let mut words = names.into_iter().filter_map(|name| known.get(name));
        words.find(|word| is_true(word)).map(str_of)
    };
    match word(["message_id", "reply_to_message_id"]) {
        Some(turn) => format!("{chat}:turn:{turn}"),
        None => format!(
            "{chat}:{}",
            word(["thread_ts", "thread_id"]).unwrap_or_default()
        ),
    }
}

/// Removes the oldest things of a dictionary.
pub(super) async fn drop_oldest(list: &Live<'_>, most: usize) -> Step<()> {
    let count = list.length().await?;
    if count > most {
        let keys = list.other("builtins:list").part_of("", [list]).await?;
        for index in 0..count - most {
            // A key can be a tuple, so it stays in Python.
            let key = keys.item(index).await?;
            list.later("pop", (key, Value::Null)).await?;
        }
    }
    Ok(())
}

/// The open text to which the last message of a turn belongs.
async fn open_one(bot: &Live<'_>, chat: &str, known: &Known) -> Step<Option<String>> {
    let open: Known = bot.field(OPEN).await?;
    if open.is_empty() {
        return Ok(None);
    }
    let key = key_of(chat, known);
    if open.contains_key(&key) {
        return Ok(Some(key));
    }
    // This message knows its turn, and the turn has no open text.
    if is_set(known, "message_id") || is_set(known, "reply_to_message_id") {
        return Ok(None);
    }
    let start = format!("{chat}:");
    let mut keys = open.keys().filter(|key| key.starts_with(&start));
    let (Some(key), None) = (keys.next(), keys.next()) else {
        return Ok(None);
    };
    tracing::info!(
        "relay: absorbing identity-less send into the single open stream {key} (single-open-stream fallback)"
    );
    Ok(Some(key.clone()))
}

/// Gives the connector an order for a chat, and writes a line when the connector refuses the chat.
pub(super) async fn order(bot: &Live<'_>, chat: &str, action: &Value) -> Step<Value> {
    let app = app_of(bot, chat).await?;
    order_to(bot, chat, action, app.as_deref()).await
}

pub(super) async fn order_to(
    bot: &Live<'_>,
    chat: &str,
    action: &Value,
    app: Option<&str>,
) -> Step<Value> {
    let named = json!({"platform": app});
    let result: Value = bot
        .call_named("_transport.send_outbound", [action], named)
        .await?;
    if is_refused(&result) {
        let name = action.get("op").map_or_else(|| "?".to_owned(), str_of);
        note_refusal(bot, &name, chat, &result).await?;
    }
    Ok(result)
}

pub(super) async fn note_refusal(
    bot: &Live<'_>,
    order: &str,
    subject: &str,
    result: &Value,
) -> Step<()> {
    let note = "gateway.relay.egress:log_decline";
    bot.function(note, (order, subject, result)).await
}

/// The data of a text: the blocks that the person wants, and what the connector needs to find the owner.
pub(super) async fn text_data(bot: &Live<'_>, chat: &str, known: Option<Known>) -> Step<Known> {
    let known = formatted(bot, chat, known).await?;
    with_scope(bot, chat, known.unwrap_or_default(), None).await
}

async fn frame(
    bot: &Live<'_>,
    chat: &Value,
    draft: &Value,
    text: &Value,
    is_last: bool,
    known: Known,
) -> Step<Value> {
    let known = text_data(bot, &str_of(chat), Some(known)).await?;
    Ok(json!({
        "op": "draft", "chat_id": chat, "draft_id": draft, "content": text, "final": is_last, "metadata": known,
    }))
}

/// Whether the adapter has a line to the connector.
pub(super) async fn has_line(bot: &Live<'_>) -> Step<bool> {
    Ok(bot.child("_transport").await?.is_some())
}

/// Shows the text so far.
async fn show(
    bot: &Live<'_>,
    chat_id: &Value,
    draft: &Value,
    text: &Value,
    known: Known,
) -> Step<Value> {
    let chat = str_of(chat_id);
    if !can_draft(bot, Some(&chat)).await? {
        let why = "connector does not advertise the 'draft' relay op";
        return Err(HermesError::new("builtins:NotImplementedError", why));
    }
    if !has_line(bot).await? {
        return Ok(failed("no transport"));
    }
    let key = key_of(&chat, &known);
    let last: Value = bot.call(&format!("{CLOSED}.get"), [&key]).await?;
    if last == *draft {
        note_late(bot, &key, draft).await?;
        return Ok(sent(&json!({"success": true})));
    }
    if is_message(bot, &chat).await? {
        bot.put(OPEN, &key, draft).await?;
        drop_oldest(&bot.part(OPEN).await?, MOST).await?;
    }
    let work = async {
        let action = frame(bot, chat_id, draft, text, false, known).await?;
        order(bot, &chat, &action).await
    };
    let result = match except(work.await)? {
        Ok(result) => result,
        Err(error) => return Ok(failed(format!("draft transport error: {}", error.text()))),
    };
    let is = |name: &str| result.get(name).is_some_and(is_true);
    if is("success") {
        return Ok(sent(&json!({"success": true})));
    }
    if is("ambiguous") {
        // The text can be there, so the end of the turn must still close it.
        let error = said(&result, "draft ack lost");
        return Ok(sent(
            &json!({"success": false, "error": error, "raw_response": result}),
        ));
    }
    let open: Value = bot.call(&format!("{OPEN}.get"), [&key]).await?;
    if open == *draft {
        bot.call::<Value>(&format!("{OPEN}.pop"), (&key, Value::Null))
            .await?;
    }
    if is_refused(&result) {
        // Hermes writes this line two times.
        note_refusal(bot, "draft", &chat, &result).await?;
    }
    let error = said(&result, &why(&result));
    Ok(sent(
        &json!({"success": false, "error": error, "raw_response": result}),
    ))
}

/// The error in an answer, or this text.
fn said(result: &Value, usual: &str) -> String {
    let error = text_of(result.get("error"));
    if error.is_empty() {
        usual.to_owned()
    } else {
        error
    }
}

/// A part of the text came after its end. One line in the log for each text is enough.
async fn note_late(bot: &Live<'_>, key: &str, draft: &Value) -> Step<()> {
    if bot
        .call::<bool>(&format!("{LATE}.__contains__"), [key])
        .await?
    {
        return Ok(());
    }
    bot.put(LATE, key, draft).await?;
    drop_oldest(&bot.part(LATE).await?, MOST).await?;
    let id = str_of(draft);
    tracing::warn!(
        "relay: draft frame for {key} swallowed by post-seal tombstone (draft_id={id}) — expected for a straggler; a \
         live stream freezing NOW means something sealed it mid-flight"
    );
    Ok(())
}

/// Closes the text with the last words of the turn. The result has the fields of `SendResult`.
async fn close(
    bot: &Live<'_>,
    chat_id: &Value,
    text: &Value,
    known: Known,
    key: &str,
) -> Step<Known> {
    let chat = str_of(chat_id);
    let draft: Value = bot.call(&format!("{OPEN}.pop"), [key]).await?;
    bot.put(CLOSED, key, &draft).await?;
    drop_oldest(&bot.part(CLOSED).await?, MOST).await?;
    let problem = |error: &str| answer_of(&json!({"success": false, "error": error}));
    if !has_line(bot).await? {
        return Ok(problem("no transport"));
    }
    let action = frame(bot, chat_id, &draft, text, true, known).await?;
    let app = app_of(bot, &chat).await?;
    let line = bot.part("_transport").await?;
    let work = async {
        // The connector closes a text only once, so a second try is safe.
        match try_to_close(&line, &action, app.as_deref()).await? {
            Some(result) => Ok(Some(result)),
            None => try_to_close(&line, &action, app.as_deref()).await,
        }
    };
    let result = match work.await {
        Err(error) if error.class_name() == "CancelledError" => {
            // The text is still open, and the next message of the turn can close it.
            bot.put(OPEN, key, &draft).await?;
            if bot.call::<Value>(&format!("{CLOSED}.get"), [key]).await? == draft {
                bot.call::<Value>(&format!("{CLOSED}.pop"), (key, Value::Null))
                    .await?;
            }
            return Err(error);
        }
        result => result?,
    };
    let Some(result) = result else {
        let mut fields = problem("draft seal ambiguous after retry (transport ack lost)");
        let raw = json!({"success": false, "ambiguous": true});
        fields.insert("raw_response".to_owned(), raw);
        return Ok(fields);
    };
    if result.get("success").is_some_and(is_true) {
        let message = text_of(result.get("message_id"));
        let message = Some(message).filter(|message| !message.is_empty());
        return Ok(answer_of(&json!({"success": true, "message_id": message})));
    }
    if is_refused(&result) {
        note_refusal(bot, "draft_seal", &chat, &result).await?;
    }
    let mut fields = problem(&said(&result, &why(&result)));
    fields.insert("raw_response".to_owned(), result);
    Ok(fields)
}

/// The result is `None` when nobody knows whether the connector did it.
async fn try_to_close(line: &Live<'_>, action: &Value, app: Option<&str>) -> Step<Option<Value>> {
    let named = json!({"platform": app});
    let result = line
        .call_named::<Value>("send_outbound", [action], named)
        .await;
    match except(result)? {
        Err(error) => {
            tracing::warn!("relay seal transport error (ambiguous): {}", error.text());
            Ok(None)
        }
        Ok(result) if result.get("ambiguous").is_some_and(is_true) => {
            let error = result
                .get("error")
                .map_or_else(|| "None".to_owned(), str_of);
            tracing::warn!("relay seal ack lost (ambiguous): {error}");
            Ok(None)
        }
        Ok(result) => Ok(Some(result)),
    }
}

/// The last message of a turn closes the open text. It is `None` when the message must go out as a new one.
pub(super) async fn absorb(
    bot: &Live<'_>,
    chat_id: &Value,
    text: &Value,
    known: &Known,
    is_between: bool,
) -> Step<Option<Known>> {
    if is_between {
        return Ok(None);
    }
    let chat = str_of(chat_id);
    let Some(key) = open_one(bot, &chat, known).await? else {
        return Ok(None);
    };
    let fields = close(bot, chat_id, text, known.clone(), &key).await?;
    if fields.get("success").is_some_and(is_true) {
        return Ok(Some(fields));
    }
    if fields.get("raw_response").is_some_and(is_refused) {
        tracing::warn!(
            "relay draft seal DECLINED for {chat} — not falling back to a plain send (the destination is not approved \
             for this connection)"
        );
        return Ok(Some(fields));
    }
    let error = fields.get("error").map_or_default(str_of);
    tracing::warn!("relay seal failed ({error}); delivering turn-final as plain send");
    Ok(None)
}
