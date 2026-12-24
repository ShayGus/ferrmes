//! Questions with buttons, and the press of a button.

use serde_json::{Map, Value, json};
use uuid::Uuid;

use super::{
    BASE, FILE, bot,
    chats::{Able, fields_of, own},
    media::{Order, try_order},
};
use crate::gateway::{
    apps::kit::{sent, text_of},
    commands::step::{Step, except, log_error, read},
    python::{first_letters, is_true, repr, str_of, whole_number},
    relay::{egress::why, small::with_scope},
    rules::{Rule, live::Live, macros::flow, values::Tuple},
};

type Known = Map<String, Value>;

const OPEN: &str = "_pending_prompts";
const ANSWERED: &str = "_resolved_prompts";
/// How many answered questions the adapter remembers. A second press of a button needs it.
const MOST_ANSWERED: usize = 256;
const HOUR: f64 = 3600.0;
const ACK: &str = "gateway.relay.adapter:RelayAdapter._send_lifecycle_ack.<locals>._ack";

pub(in crate::gateway) const RULES: &[Rule] = &[
    bot!("_mint_prompt", |bot,
                          kind: String,
                          state: Known,
                          timeout_s: f64| async {
        register(bot, &kind, state, timeout_s).await
    }),
    bot!("_minted_here", |bot, prompt_id: Value| async {
        is_ours(bot, &str_of(&prompt_id)).await
    }),
    bot!("_pop_prompt", |bot, prompt_id: Value| async {
        take(bot, &str_of(&prompt_id)).await
    }),
    bot!("_note_prompt_resolved", |bot, prompt_id: Value| async {
        note_answer(bot, &str_of(&prompt_id)).await
    }),
    bot!("_send_prompt", |bot,
                          chat_id: Value,
                          prompt_kind: String,
                          text: Value,
                          prompt_id: String,
                          options: Value,
                          reply_to: Value,
                          metadata: Option<Known>,
                          timeout_s: Value| async {
        let args = (&chat_id, reply_to, &metadata);
        let reply_to: Value = bot.call("_resolve_reply_to_for_send", args).await?;
        let question = Question {
            chat: &chat_id,
            kind: &prompt_kind,
            text: &text,
            options,
            known: metadata.unwrap_or_default(),
        };
        let limit = whole_number(&timeout_s);
        Ok(send(bot, question, &prompt_id, reply_to, limit)
            .await?
            .map(|(answer, _)| answer))
    }),
    bot!(
        "_mint_and_send_prompt",
        |bot,
         kind: String,
         state: Known,
         chat_id: Value,
         prompt_kind: String,
         text: Value,
         options: Value,
         metadata: Option<Known>| async {
            let question = Question {
                chat: &chat_id,
                kind: &prompt_kind,
                text: &text,
                options,
                known: metadata.unwrap_or_default(),
            };
            ask(bot, &kind, state, question).await
        }
    ),
    bot!("_send_exec_approval_prompt", |bot| async {
        let prompt = bot.given("prompt");
        let names = [
            "actions",
            "session_key",
            "request_id",
            "chat_id",
            "text",
            "metadata",
        ];
        let fields: Tuple<(_, _, _, _, _, _)> = read(&prompt, &names).await?;
        let (actions, session, request, chat, text, known) = fields.items;
        let actions: Vec<Tuple<(Value, Value, Value)>> = actions;
        let known: Option<Known> = known;
        let [session, request, chat, text]: [Value; 4] = [session, request, chat, text];
        let options = actions.into_iter().map(|action| {
            let (label, choice, style) = action.items;
            let mut option = json!({"id": choice, "label": label});
            if is_true(&style) {
                option["style"] = style;
            }
            option
        });
        let question = Question {
            chat: &chat,
            kind: "approval",
            text: &text,
            options: options.collect(),
            known: known.unwrap_or_default(),
        };
        let state = state_of(json!({"session_key": session, "request_id": request}));
        let answer = ask(bot, "exec_approval", state, question).await?;
        or_no_way(bot, answer).await
    }),
    bot!(
        "send_slash_confirm",
        |bot,
         chat_id: Value,
         title: String,
         message: String,
         session_key: Value,
         confirm_id: Value,
         metadata: Option<Known>| async {
            let word =
                |name: &str| own(bot, "t").call::<Value>("", [format!("platform.relay.{name}")]);
            let options = json!([
                {"id": "once", "label": word("confirm_approve_once").await?, "style": "primary"},
                {"id": "always", "label": word("confirm_always_approve").await?},
                {"id": "cancel", "label": word("confirm_cancel").await?, "style": "danger"},
            ]);
            let text = if title.is_empty() {
                message
            } else {
                format!("**{title}**\n\n{message}")
            };
            let question = Question {
                chat: &chat_id,
                kind: "approval",
                text: &json!(text),
                options,
                known: metadata.unwrap_or_default(),
            };
            let state = state_of(json!({"session_key": session_key, "confirm_id": confirm_id}));
            let answer = ask(bot, "slash_confirm", state, question).await?;
            or_no_way(bot, answer).await
        }
    ),
    bot!(
        "send_clarify",
        |bot,
         chat_id: Value,
         question: Value,
         choices: Option<Vec<Value>>,
         clarify_id: Value,
         session_key: Value,
         metadata: Option<Known>| async {
            let words = choices.as_deref().unwrap_or_default();
            let able = Able::of_chat(bot, &str_of(&chat_id), None).await?;
            if !words.is_empty() && able.can("prompt") {
                let (text, options) = with_buttons(bot, &chat_id, &question, words).await?;
                let texts: Vec<String> = words.iter().map(str_of).collect();
                let state = state_of(json!({
                    "session_key": session_key, "clarify_id": clarify_id, "choices": texts,
                }));
                let card = Question {
                    chat: &chat_id,
                    kind: "clarify",
                    text: &text,
                    options,
                    known: metadata.clone().unwrap_or_default(),
                };
                if let Some(answer) = ask(bot, "clarify", state, card).await? {
                    return Ok(answer);
                }
            }
            let base = bot.other(&format!("{BASE}.send_clarify"));
            let args = (
                bot,
                &chat_id,
                &question,
                &choices,
                &clarify_id,
                &session_key,
            );
            let named = json!({"metadata": metadata});
            Ok(json!(base.make_named("", args, named).await?))
        }
    ),
    bot!("_consume_prompt_response", |bot| async {
        press(bot, &bot.given("event")).await
    }),
    bot!(
        "_send_lifecycle_ack",
        |bot, chat_id: Value, text: Value, metadata: Value| async {
            tell(bot, &chat_id, &text, &metadata).await
        }
    ),
    flow!(
        "gateway.relay.adapter:RelayAdapter._send_lifecycle_ack.<locals>._ack",
        |call, chat_id: Value, text: Value, metadata: Value| async {
            let bot = Live::argument(call, "self");
            let named = json!({"metadata": metadata});
            let sent = bot.call_named::<Value>("send", (chat_id, text), named);
            if let Err(error) = except(sent.await)? {
                log_error(&bot, FILE, "debug", "relay lifecycle ack failed", &error).await?;
            }
            Ok(())
        }
    ),
    bot!("_notify_prompt_expired", |bot| async {
        too_late(bot, &bot.given("event")).await
    }),
    bot!("_prompt_reply_metadata", |bot| async {
        place_of(&bot.given("event")).await
    }),
];

struct Question<'b> {
    chat: &'b Value,
    kind: &'b str,
    text: &'b Value,
    options: Value,
    known: Known,
}

fn state_of(state: Value) -> Known {
    match state {
        Value::Object(state) => state,
        _ => Known::new(),
    }
}

async fn now(bot: &Live<'_>) -> Step<f64> {
    own(bot, "time.time").call("", ()).await
}

/// Whether the time of a question is over.
fn is_over(state: &Value, now: f64) -> bool {
    let end = state.get("expires_at").and_then(Value::as_f64);
    end.unwrap_or_default() < now
}

/// Remembers a question, and gives it a name. The name begins with a mark of this program: the connector gives each
/// answer to all gateways of the person.
async fn register(bot: &Live<'_>, kind: &str, mut state: Known, limit: f64) -> Step<String> {
    let mark: String = bot.field("_prompt_owner_nonce").await?;
    let id = Uuid::new_v4().simple().to_string();
    let id = format!("{mark}.{}", first_letters(&id, 8));
    let now = now(bot).await?;
    state.insert("kind".to_owned(), json!(kind));
    state.insert("expires_at".to_owned(), json!(now + limit));
    bot.put(OPEN, &id, state).await?;
    let open: Known = bot.field(OPEN).await?;
    for (old, state) in &open {
        if is_over(state, now) {
            forget(bot, old).await?;
        }
    }
    Ok(id)
}

async fn forget(bot: &Live<'_>, id: &str) -> Step<Value> {
    bot.call(&format!("{OPEN}.pop"), (id, Value::Null)).await
}

async fn is_ours(bot: &Live<'_>, id: &str) -> Step<bool> {
    // An older version made names without a mark.
    let Some((mark, _)) = id.split_once('.') else {
        return Ok(true);
    };
    Ok(bot.field::<Value>("_prompt_owner_nonce").await? == mark)
}

/// The question, for its first answer in time.
async fn take(bot: &Live<'_>, id: &str) -> Step<Option<Value>> {
    let state = forget(bot, id).await?;
    if !is_true(&state) || is_over(&state, now(bot).await?) {
        return Ok(None);
    }
    Ok(Some(state))
}

async fn note_answer(bot: &Live<'_>, id: &str) -> Step<()> {
    bot.put(ANSWERED, id, now(bot).await?).await?;
    let answered = bot.part(ANSWERED).await?;
    while answered.length().await? > MOST_ANSWERED {
        answered
            .call_named::<Value>("popitem", (), json!({"last": false}))
            .await?;
    }
    Ok(())
}

/// Sends a question. The result has the `SendResult`, and whether the question is in the chat. It is `None` when the
/// connector cannot show buttons.
async fn send(
    bot: &Live<'_>,
    question: Question<'_>,
    id: &str,
    reply_to: Value,
    limit: Option<i64>,
) -> Step<Option<(Value, bool)>> {
    let chat = str_of(question.chat);
    let mut action = json!({
        "op": "prompt", "chat_id": question.chat, "content": question.text, "prompt_kind": question.kind,
        "prompt_id": id, "options": question.options, "reply_to": reply_to,
        "metadata": with_scope(bot, &chat, question.known, None).await?,
    });
    if let Some(limit) = limit {
        action["timeout_s"] = json!(limit);
    }
    let order = Order {
        chat: &chat,
        action,
        app: None,
        subject: None,
        level: Some("warning"),
        shows_refusal: true,
        shows_doubt: false,
    };
    let Some(result) = try_order(bot, order).await? else {
        return Ok(None);
    };
    let is_there = result.get("success").is_some_and(is_true);
    let fields = if is_there {
        json!({"success": true, "message_id": result.get("message_id"), "raw_response": result})
    } else {
        json!({"success": false, "error": why(&result), "raw_response": result})
    };
    Ok(Some((sent(&fields), is_there)))
}

/// Remembers a question and sends it. It forgets the question when it is not in the chat.
async fn ask(
    bot: &Live<'_>,
    kind: &str,
    mut state: Known,
    question: Question<'_>,
) -> Step<Option<Value>> {
    state.insert("chat_id".to_owned(), json!(str_of(question.chat)));
    let id = register(bot, kind, state, HOUR).await?;
    let answer = send(bot, question, &id, Value::Null, None).await?;
    if !answer.as_ref().is_some_and(|(_, is_there)| *is_there) {
        forget(bot, &id).await?;
    }
    Ok(answer.map(|(answer, _)| answer))
}

/// The answer, or the `SendResult` that makes the caller send the question as a text.
async fn or_no_way(bot: &Live<'_>, answer: Option<Value>) -> Step<Value> {
    match answer {
        Some(answer) => Ok(answer),
        None => Ok(json!(bot.part("_PROMPT_UNAVAILABLE").await?)),
    }
}

/// The text and the buttons of a question with choices. Long choices are in the text, and their buttons have numbers.
async fn with_buttons(
    bot: &Live<'_>,
    chat: &Value,
    question: &Value,
    choices: &[Value],
) -> Step<(Value, Value)> {
    let limit: Value = bot.call("max_message_length_for_chat", [chat]).await?;
    let measure = bot.part_of("message_len_fn_for_chat", [chat]).await?;
    let named = json!({"max_label_cols": 48, "limit": limit, "len_fn": measure});
    let question = format!("❓ {}", str_of(question));
    let text: Tuple<(Value, bool)> = own(bot, "clarify_text_with_choices")
        .call_named("", (question, choices), named)
        .await?;
    let (text, has_numbers) = text.items;
    let mut options = Vec::new();
    for (index, choice) in choices.iter().enumerate() {
        let label = if has_numbers {
            (index + 1).to_string()
        } else {
            first_letters(&str_of(choice), 75).to_owned()
        };
        options.push(json!({"id": format!("c{index}"), "label": label}));
    }
    let other: Value = own(bot, "t")
        .call("", ["platform.relay.prompt_other"])
        .await?;
    options.push(json!({"id": "other", "label": other}));
    Ok((text, json!(options)))
}

/// Somebody pressed a button. The result is whether the event was such a press: it never goes on as a message.
async fn press(bot: &Live<'_>, event: &Live<'_>) -> Step<bool> {
    let press: Option<Value> = event.known_field("prompt_response").await?;
    let press = press.unwrap_or_default();
    let (id, choice) = (
        text_of(press.get("prompt_id")),
        text_of(press.get("option_id")),
    );
    if id.is_empty() || choice.is_empty() {
        return Ok(false);
    }
    if !is_ours(bot, &id).await? {
        tracing::debug!(
            "relay prompt_response {id} (option={choice}) belongs to another gateway instance — ignoring"
        );
        return Ok(true);
    }
    if bot
        .call::<bool>(&format!("{ANSWERED}.__contains__"), [&id])
        .await?
    {
        tracing::debug!(
            "relay prompt_response {id} (option={choice}) already resolved — ignoring repeat"
        );
        return Ok(true);
    }
    let state: Option<Known> = bot.call(&format!("{OPEN}.get"), [&id]).await?;
    let state = state.unwrap_or_default();
    let tool = |name: &str| bot.other(&format!("gateway.relay.prompt_resolvers:{name}"));
    let kind = state
        .get("kind")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let mut person = Value::Null;
    if ["exec_approval", "slash_confirm", "clarify"].contains(&kind) {
        person = tool("prompt_actor").call("", (bot, event)).await?;
    }
    if is_true(&person) {
        let refusal: Value = tool("prompt_refusal")
            .call("", (&state, &person, &choice))
            .await?;
        if is_true(&refusal) {
            // The question stays open for the person who may answer it.
            let chat = chat_of(&state, event).await?;
            let place = place_of(event).await?;
            tell_by(bot, &chat, &refusal, &place).await?;
            return Ok(true);
        }
    }
    let Some(Value::Object(mut state)) = take(bot, &id).await? else {
        tracing::info!("relay prompt_response for unknown/expired prompt {id} (option={choice})");
        bot.call::<Value>("_notify_prompt_expired", [event]).await?;
        return Ok(true);
    };
    note_answer(bot, &id).await?;
    let chat = chat_of(&state, event).await?;
    let kind = state.get("kind").cloned().unwrap_or_default();
    let work = async {
        let Some(answer) = tool("PROMPT_RESOLVERS").make("get", [&kind]).await? else {
            tracing::warn!("relay prompt_response with unknown kind {}", repr(&kind));
            return Ok(());
        };
        state.insert("actor".to_owned(), person);
        let place = place_of(event).await?;
        answer
            .call::<()>("", (bot, state, &choice, chat, place))
            .await
    };
    if let Err(error) = except(work.await)? {
        let text = "relay prompt_response resolution failed";
        log_error(bot, FILE, "warning", text, &error).await?;
    }
    Ok(true)
}

/// The chat of the question, or that of the press.
async fn chat_of(state: &Known, event: &Live<'_>) -> Step<Value> {
    if let Some(chat) = state.get("chat_id").filter(|chat| is_true(chat)) {
        return Ok(json!(str_of(chat)));
    }
    let source = event.part("source").await?;
    let chat = source.known_field::<Value>("chat_id").await?;
    Ok(json!(chat.map_or_default(|chat| str_of(&chat))))
}

async fn tell_by(bot: &Live<'_>, chat: &Value, text: &Value, known: &Value) -> Step<()> {
    bot.call::<Value>("_send_lifecycle_ack", (chat, text, known))
        .await?;
    Ok(())
}

/// Sends a short message in its own task. The reader of the line calls this, and only that reader can bring the answer
/// of the connector to the message.
async fn tell(bot: &Live<'_>, chat: &Value, text: &Value, known: &Value) -> Step<()> {
    let known = json!({"self": bot, "chat_id": chat, "text": text, "metadata": known});
    let Some(work) = bot.callback(ACK, known, &[]).await? else {
        return Ok(());
    };
    let work = work.later("", ()).await?;
    let start = own(bot, "asyncio");
    let named = json!({"name": "relay-lifecycle-ack"});
    if let Some(task) = start.later_named("create_task", [work], named).await? {
        // Python forgets a task that nobody holds.
        bot.call::<Value>("_lifecycle_ack_tasks.add", [&task])
            .await?;
        let forget = bot.part("_lifecycle_ack_tasks.discard").await?;
        task.call::<Value>("add_done_callback", [forget]).await?;
    }
    Ok(())
}

/// Tells the person that the question does not wait any more.
async fn too_late(bot: &Live<'_>, event: &Live<'_>) -> Step<()> {
    let source = event.part("source").await?;
    let chat = source.known_field::<Value>("chat_id").await?;
    let chat = text_of(chat.as_ref());
    if chat.is_empty() {
        return Ok(());
    }
    let text: Value = own(bot, "t")
        .call("", ["platform.relay.prompt_expired"])
        .await?;
    tell_by(bot, &json!(chat), &text, &place_of(event).await?).await
}

/// Where the short message goes. The mark says that it does not end the turn, so it does not close an open text.
async fn place_of(event: &Live<'_>) -> Step<Value> {
    let source = event.part("source").await?;
    let topic = fields_of(&source, &["thread_id"]).await?;
    let mut known = json!({"_interim_send": true});
    if let Some(topic) = topic.first().filter(|topic| is_true(topic)) {
        known["thread_id"] = json!(str_of(topic));
    }
    Ok(known)
}
