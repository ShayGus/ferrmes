//! The answer of a person to a question with buttons that went over the relay.

use serde_json::{Map, Value, json};

use crate::gateway::{
    apps::kit::text_of,
    commands::step::Step,
    python::{integer, is_true, str_of},
    rules::{Rule, live::Live, macros::flow, values::Truth},
};

type State = Map<String, Value>;

macro_rules! prompt {
    ($name:literal, |$any:ident $(, $param:ident: $type:ty)* $(,)?| $work:expr) => {
        flow!(
            concat!("gateway.relay.prompt_resolvers:", $name),
            |call $(, $param: $type)*| async move {
                let $any = &Live::name(call, "gateway.approval_actor:refusal_text");
                $work.await
            }
        )
    };
}

pub(in crate::gateway) const RULES: &[Rule] = &[
    prompt!("prompt_actor", |any| async {
        let event = any.given("event");
        let source = event.part("source").await?;
        any.given("adapter")
            .call::<Value>("_canonicalize", [&source])
            .await?;
        let person: Option<Value> = source.known_field("user_id").await?;
        let may = any.other("gateway.approval_actor:runner_answer_policy");
        let may = may.make("", [&source]).await?;
        let is_known = "gateway.relay.admitted_authors:answer_admitted";
        let is_known: Value = any.function(is_known, [event]).await?;
        Ok(json!({
            "actor_id": person.unwrap_or_else(|| json!("")), "admin_ids": may, "admitted": is_known,
        }))
    }),
    prompt!(
        "prompt_refusal",
        |any, state: State, actor: State, option_id: Value| async {
            let yes = json!(true);
            let mut named = json!({
                "admin_ids": actor.get("admin_ids"), "admitted": actor.get("admitted").unwrap_or(&yes),
            });
            let word = |key: &str| text_of(state.get(key));
            let person = actor.get("actor_id");
            let place = |name: &str| any.other(&format!("gateway.approval_actor:{name}"));
            let why = match state
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or_default()
            {
                "exec_approval" => {
                    named["request_id"] = json!(state.get("request_id"));
                    named["choice"] = option_id;
                    let args = (word("session_key"), person);
                    place("approval_refusal")
                        .make_named("", args, named)
                        .await?
                }
                "slash_confirm" => {
                    let args = (word("session_key"), word("confirm_id"), person);
                    place("slash_confirm_refusal")
                        .make_named("", args, named)
                        .await?
                }
                _ => {
                    let args = (word("clarify_id"), person);
                    place("clarify_refusal").make_named("", args, named).await?
                }
            };
            match why {
                Some(why) if why.is_true().await? => any.call("", [why]).await,
                _ => Ok(Value::Null),
            }
        }
    ),
    prompt!(
        "resolve_exec_approval",
        |any, state: State, option_id: Value, chat_id: Value| async {
            let words = "gateway.relay.adapter:_EXEC_APPROVAL_LABELS";
            let words: State = any.other(words).field("").await?;
            let choice = option_id
                .as_str()
                .filter(|choice| words.contains_key(*choice));
            let choice = choice.unwrap_or("deny");
            let args = (
                text_of(state.get("session_key")),
                choice,
                state.get("request_id"),
            );
            let person = state.get("actor").filter(|person| is_true(person));
            let person = person.cloned().unwrap_or_else(|| json!({}));
            let count = any.other("approval.gate:resolve_gateway_approval_card");
            let count: Truth = count.call_named("", args, person).await?;
            let text = if count.0 {
                words.get(choice).cloned().unwrap_or_default()
            } else {
                json!("⌛ Approval expired — no command was waiting.")
            };
            tell(any, &chat_id, &text).await?;
            if count.0 {
                any.given("adapter")
                    .call::<Value>("resume_typing_for_chat", [chat_id])
                    .await?;
            }
            Ok(())
        }
    ),
    prompt!(
        "resolve_slash_confirm",
        |any, state: State, option_id: Value, chat_id: Value| async {
            let words = "gateway.relay.adapter:_SLASH_CONFIRM_LABELS";
            let words: State = any.other(words).field("").await?;
            let choice = option_id
                .as_str()
                .filter(|choice| words.contains_key(*choice));
            let choice = choice.unwrap_or("cancel");
            let word = |key: &str| text_of(state.get(key));
            let args = (word("session_key"), word("confirm_id"), choice);
            let answer: Value = any.function("approval.slash_confirm:resolve", args).await?;
            let text = words.get(choice).cloned().unwrap_or_default();
            tell(any, &chat_id, &text).await?;
            if is_true(&answer) {
                tell(any, &chat_id, &json!(str_of(&answer))).await?;
            }
            Ok(())
        }
    ),
    prompt!(
        "resolve_clarify",
        |any, state: State, option_id: String, chat_id: Value| async {
            let id = text_of(state.get("clarify_id"));
            let wait = any.other("approval.clarify_gateway:mark_awaiting_text");
            if option_id == "other" {
                wait.call::<Value>("", [id]).await?;
                return tell(any, &chat_id, &json!("✏️ Type your answer:")).await;
            }
            let choices = state.get("choices").and_then(Value::as_array);
            let choices = choices.map_or_default(Vec::as_slice);
            // The buttons are `c0`, `c1` and so on.
            let place = option_id.strip_prefix('c').and_then(integer);
            let choice = place.and_then(|place| choices.get(usize::try_from(place).ok()?));
            let Some(choice) = choice.map(str_of) else {
                return wait.call("", [id]).await;
            };
            let answer = "approval.clarify_gateway:resolve_gateway_clarify";
            any.function::<Value>(answer, (id, &choice)).await?;
            tell(any, &chat_id, &json!(format!("✅ {choice}"))).await
        }
    ),
];

/// A short message below the question.
async fn tell(any: &Live<'_>, chat: &Value, text: &Value) -> Step<()> {
    let adapter = any.given("adapter");
    let args = (chat, text, any.given_or_none("ack_meta"));
    adapter.call("_send_lifecycle_ack", args).await
}
