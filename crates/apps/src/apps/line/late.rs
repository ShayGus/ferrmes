//! Answers that come late. LINE gives a free answer only for a short time. So the bot sends a button before that time
//! ends, and the answer waits here until the person presses it.

use serde_json::{Value, json};

use super::HERE;
use crate::{
    commands::step::{Step, except, new},
    python::str_of,
    rules::{
        Rule,
        live::Live,
        macros::{flow, inner},
        values::{Dict, Object, Truth, Tuple, is_true},
    },
};

pub(super) const RULES: &[Rule] = &[
    flow!(
        "plugins.platforms.line.adapter:RequestCache.__init__",
        |call| async {
            Live::argument(call, "self")
                .set("_entries", json!({}))
                .await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:RequestCache.register_pending",
        |call, chat_id: Value| async {
            let all = Live::argument(call, "self");
            let id = all.other(&format!("{HERE}uuid.uuid4"));
            let id = id.part_of("", ()).await?;
            let id: String = all.function("builtins:str", [id]).await?;
            let waits = Object::name(&format!("{HERE}State.PENDING"));
            let entry = json!({"state": waits, "chat_id": chat_id});
            let entry = new(&format!("{HERE}_CacheEntry"), (), entry);
            all.put("_entries", &id, entry).await?;
            Ok(id)
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:RequestCache.get",
        |call, request_id: Value| async {
            let all = Live::argument(call, "self");
            all.make("_entries.get", [request_id]).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:RequestCache._transition",
        |call, request_id: Value| async {
            let all = Live::argument(call, "self");
            let Some(entry) = all.make("_entries.get", [request_id]).await? else {
                return Ok(());
            };
            let allowed = all.given("allowed");
            let now = entry.part("state").await?;
            if !allowed.call::<bool>("__contains__", [now]).await? {
                return Ok(());
            }
            let next = all.given("state");
            entry.set("state", &next).await?;
            let is_done = next.same(&all.other(&format!("{HERE}State.DELIVERED")));
            if !is_done.await? {
                entry.set("payload", all.given("payload")).await?;
            }
            Ok(())
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:RequestCache.set_ready",
        |call, request_id: Value| async {
            let all = Live::argument(call, "self");
            let answer = all.given("payload");
            change(&all, &request_id, &["PENDING"], "READY", json!([answer])).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:RequestCache.set_error",
        |call, request_id: Value| async {
            let all = Live::argument(call, "self");
            let answer = all.given("message");
            change(&all, &request_id, &["PENDING"], "ERROR", json!([answer])).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:RequestCache.mark_delivered",
        |call, request_id: Value| async {
            let all = Live::argument(call, "self");
            let ready = ["READY", "ERROR"];
            change(&all, &request_id, &ready, "DELIVERED", json!([])).await
        }
    ),
    flow!(
        "plugins.platforms.line.adapter:LineAdapter._keep_typing",
        |call, chat_id: Value, args: Tuple<Vec<Value>>, kwargs: Dict| async {
            let me = Live::argument(call, "self");
            keep_typing(&me, &chat_id, args.items, kwargs.0.into()).await
        }
    ),
    inner!(
        "plugins.platforms.line.adapter:LineAdapter._keep_typing.<locals>._fire_postback",
        |call, chat_id: Value| async { offer(&Live::argument(call, "self"), &chat_id).await }
    ),
];

const OFFER: &str =
    "plugins.platforms.line.adapter:LineAdapter._keep_typing.<locals>._fire_postback";

/// Gives an entry another state, when it has one of the states in `from`.
async fn change(all: &Live<'_>, id: &Value, from: &[&str], to: &str, answer: Value) -> Step<()> {
    let state = |name: &str| Object::name(&format!("{HERE}State.{name}"));
    let from: Vec<_> = from.iter().map(|name| state(name)).collect();
    let mut args = vec![json!(id), json!(from), json!(state(to))];
    args.extend(answer.as_array().cloned().unwrap_or_default());
    all.call("_transition", args).await
}

/// Shows that the bot works. After some time it also sends the button for a late answer.
async fn keep_typing(me: &Live<'_>, chat: &Value, more: Vec<Value>, named: Value) -> Step<()> {
    let mut args = vec![json!(me), chat.clone()];
    args.extend(more);
    let base = me.other(&format!("{HERE}BasePlatformAdapter._keep_typing"));
    let show = base.call_named::<Value>("", args, named);
    let wait: f64 = me.field("slow_response_threshold").await?;
    if wait <= 0.0 || !is_true(chat) || me.child("_client").await?.is_none() {
        return show.await.map(drop);
    }
    let known = json!({"self": me, "chat_id": chat});
    let work = me.callback(OFFER, known, &[]).await?;
    let work = match work {
        Some(work) => work.later("", ()).await?,
        None => None,
    };
    let start = me.other(&format!("{HERE}asyncio.create_task"));
    let task = start.later("", [work]).await?;
    let done = show.await;
    me.function::<Truth>(&format!("{HERE}cancel_task"), [task])
        .await?;
    done.map(drop)
}

async fn offer(me: &Live<'_>, chat: &Value) -> Step<()> {
    let wait = me.part("slow_response_threshold").await?;
    me.function::<Value>(&format!("{HERE}asyncio.sleep"), [wait])
        .await?;
    // The button uses the free answer. Without it, or with another button in the chat, there is nothing to send.
    if !me
        .call::<bool>("_reply_tokens.__contains__", [chat])
        .await?
        || me
            .call::<bool>("_pending_buttons.__contains__", [chat])
            .await?
    {
        return Ok(());
    }
    let id: Value = me.call("_cache.register_pending", [chat]).await?;
    me.put("_pending_buttons", chat, &id).await?;
    let forget = || me.call::<Value>("_pending_buttons.pop", (chat, Value::Null));
    let Tuple {
        items: (token, is_free),
    }: Tuple<(Value, bool)> = me.call("_consume_reply_token", [chat]).await?;
    if !is_free {
        return forget().await.map(drop);
    }
    let words = [me.given("self.pending_text"), me.given("self.button_label")];
    let [text, label] = words;
    let button = me.other(&format!("{HERE}build_postback_button_message"));
    let button: Value = button.call("", (text, label, &id)).await?;
    let sent = me.call::<Value>("_client.reply", (token, [button])).await;
    match except(sent)? {
        Ok(_) => tracing::info!(
            "LINE: sent slow-LLM postback button for chat {} (rid={})",
            str_of(chat),
            str_of(&id)
        ),
        Err(error) => {
            tracing::warn!("LINE: postback button send failed: {}", error.text());
            forget().await?;
        }
    }
    Ok(())
}
