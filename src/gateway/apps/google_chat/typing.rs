//! The message "is thinking" in Google Chat. The app has no sign for it, so the bot writes a message and puts the answer
//! into it. A removed message would leave a line in the chat.

use std::iter;

use serde_json::{Value, json};

use super::{
    HERE,
    problems::{is_an_answer, note, problem},
    send::body,
};
use crate::gateway::{
    apps::{text::text_of, things::say},
    commands::{
        function,
        step::{Step, except},
    },
    python::{is_true, str_of},
    rules::{
        Rule,
        live::Live,
        values::{Tuple, is_word},
    },
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_typing",
        |call| { show(&Live::argument(&call, "self")).await }
    ),
    function!(RECORD, |call| {
        let me = Live::argument(&call, "self");
        async {
            let chat = me.given("chat_id");
            let made = make(&me).await;
            me.call::<Value>("_typing_card_inflight.pop", (chat, Value::Null))
                .await?;
            me.given("completed").call::<Value>("set", ()).await?;
            made
        }
        .await
    })
    .in_step(),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.stop_typing",
        |call| {
            let chat: Value = call.get("chat_id")?;
            let me = Live::argument(&call, "self");
            async {
                let card: Value = me.call("_typing_messages.get", [&chat]).await?;
                if card == CONSUMED {
                    me.call::<Value>("_typing_messages.pop", (chat, Value::Null))
                        .await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._patch_quietly",
        |call| {
            let (text, line): (Value, Value) = (call.get("text")?, call.get("log_msg")?);
            let more: Tuple<Vec<Value>> = call.get("log_args")?;
            let me = Live::argument(&call, "self");
            async {
                let args = (me.given("message_name"), json!({"text": text}));
                let changed = me.part_of("_patch_message", args).await;
                if let Err(error) = except(changed)? {
                    let line = iter::once(line).chain(more.items);
                    note(&me, &error, line.collect()).await?;
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter.on_processing_complete",
        |call| {
            let outcome: Value = call.get("outcome")?;
            let is_stopped = is_word(&outcome, "cancelled");
            let me = Live::argument(&call, "self");
            async {
                let Some(source) = me.given("event").child("source").await? else {
                    return Ok(());
                };
                let chat: Value = source.field("chat_id").await?;
                if let Err(error) = except(clean(&me, &chat, is_stopped).await)? {
                    tracing::debug!(
                        "[GoogleChat] cleanup in on_processing_complete failed: {}",
                        error.text()
                    );
                }
                Step::Ok(())
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.google_chat.adapter:GoogleChatAdapter._consume_typing_card_with_text",
        |call| {
            let (chat, text): (Value, Value) = (call.get("chat_id")?, call.get("text")?);
            put_into_card(&Live::argument(&call, "self"), &chat, text).await
        }
    ),
];

/// Makes the message in a task of its own.
const RECORD: &str = "plugins.platforms.google_chat.adapter:GoogleChatAdapter.send_typing.<locals>._create_and_record";
/// The mark for a card that has the answer now.
pub(super) const CONSUMED: &str = "<consumed>";

async fn show(me: &Live<'_>) -> Step<()> {
    let chat = me.given("chat_id");
    if me.call("_typing_messages.__contains__", [&chat]).await? {
        return Ok(());
    }
    if let Some(ready) = me.make("_typing_card_inflight.get", [&chat]).await? {
        // Another call makes the card now.
        let wait = ready.later("wait", ()).await?;
        let waited = me
            .other(&format!("{HERE}asyncio.wait_for"))
            .call_named::<Value>("", [wait], json!({"timeout": 5.0}))
            .await;
        return match waited {
            Err(error) if !error.is("builtins:TimeoutError") => Err(error),
            _ => Ok(()),
        };
    }
    let named = json!({"reply_to": null, "metadata": me.given("metadata"), "chat_id": chat});
    let thread: Value = me.call_named("_resolve_thread_id", (), named).await?;
    let own: Option<Value> = me.known_field("config.typing_status_text").await?;
    let text = match text_of(own.as_ref()) {
        text if text.is_empty() => {
            say(me, "platform.google_chat.typing.thinking", json!({})).await?
        }
        text => text,
    };
    let ready = me
        .other(&format!("{HERE}asyncio.Event"))
        .part_of("", ())
        .await?;
    me.put("_typing_card_inflight", &chat, &ready).await?;
    let known =
        json!({"self": me, "chat_id": chat, "body": body(text, &thread), "completed": ready});
    let work = me.callback(RECORD, known, &[]).await?;
    let work = match work {
        Some(work) => work.later("", ()).await?,
        None => None,
    };
    // The gateway stops this call after a short time. The task goes on, so the card is not forgotten.
    let task = me
        .other(&format!("{HERE}asyncio"))
        .later("create_task", [work])
        .await?;
    me.other(&format!("{HERE}asyncio"))
        .call::<Value>("shield", [task])
        .await
        .map(|_| ())
}

async fn make(me: &Live<'_>) -> Step<()> {
    let chat = me.given("chat_id");
    let work = async {
        let sent = me
            .part_of("_create_message", (&chat, me.given("body")))
            .await?;
        let id: Value = sent.field("message_id").await?;
        if !sent.field::<bool>("success").await? || !is_true(&id) {
            return Ok(());
        }
        if me.call("_typing_messages.__contains__", [&chat]).await? {
            // The answer was faster. The card is changed at the end of the turn.
            let others = me
                .part_of("_orphan_typing_messages.setdefault", (&chat, json!([])))
                .await?;
            return others.call::<Value>("append", [id]).await.map(|_| ());
        }
        me.put("_typing_messages", &chat, id).await
    };
    if let Err(error) = except(work.await)? {
        let line = "[GoogleChat] send_typing background create failed";
        note(me, &error, vec![line.into()]).await?;
    }
    Ok(())
}

/// Changes the cards that no answer came into.
async fn clean(me: &Live<'_>, chat: &Value, is_stopped: bool) -> Step<()> {
    let card: Value = me.call("_typing_messages.pop", (chat, Value::Null)).await?;
    if is_true(&card) && card != CONSUMED {
        let key = if is_stopped {
            "platform.google_chat.typing.interrupted"
        } else {
            "platform.google_chat.typing.no_reply"
        };
        let text = say(me, key, json!({})).await?;
        let line = "[GoogleChat] on_processing_complete patch fallback failed";
        me.call::<Value>("_patch_quietly", (card, text, line))
            .await?;
    }
    let others: Vec<Value> = me
        .call("_orphan_typing_messages.pop", (chat, json!([])))
        .await?;
    for card in others {
        let line = "[GoogleChat] orphan typing-card patch failed: %s";
        me.call::<Value>("_patch_quietly", (&card, "·", line, str_of(&card)))
            .await?;
    }
    Ok(())
}

/// Puts a text into the card. `None` says that there is no card.
async fn put_into_card(me: &Live<'_>, chat: &Value, text: Value) -> Step<Value> {
    let card: Value = me.call("_typing_messages.get", [chat]).await?;
    if !is_true(&card) || card == CONSUMED {
        return Ok(Value::Null);
    }
    me.call::<Value>("_typing_messages.pop", (chat, Value::Null))
        .await?;
    let sent = me
        .part_of("_patch_message", (card, json!({"text": text})))
        .await;
    match sent {
        Ok(sent) => {
            me.put("_typing_messages", chat, CONSUMED).await?;
            Ok(json!(sent))
        }
        Err(error) if is_an_answer(me, &error).await? => {
            if problem(me, &error).await?.status == 404 {
                Ok(Value::Null)
            } else {
                Err(error)
            }
        }
        Err(error) => Err(error),
    }
}
