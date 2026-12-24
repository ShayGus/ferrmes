//! Reactions in Matrix. The bot shows with them that it works, and a person answers a question of the bot with them.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::{
    HERE, mentions,
    send::{id, is_connected, text_of},
};
use crate::gateway::{
    apps::things::{fields, say},
    commands::{
        function,
        loose::Float,
        step::{Step, except},
    },
    python::{is_true, str_of},
    rules::{Rule, live::Live},
};

pub(super) const RULES: &[Rule] = &[
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._send_reaction",
        |call| {
            let (room, event, sign): (Value, Value, String) = (
                call.get("room_id")?,
                call.get("event_id")?,
                call.get("emoji")?,
            );
            react(&Live::argument(&call, "self"), &room, &event, &sign).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._redact_reaction",
        |call| {
            let me = Live::argument(&call, "self");
            let args = [
                me.given("room_id"),
                me.given("reaction_event_id"),
                me.given("reason"),
            ];
            me.call::<bool>("redact_message", args).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.on_processing_start",
        |call| {
            started(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "event"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter.on_processing_complete",
        |call| {
            finished(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "event"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._on_reaction",
        |call| {
            received(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "event"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._claim_reaction_prompt",
        |call| {
            let press = Press {
                room: call.get("room_id")?,
                event: call.get("reacts_to")?,
                sign: call.get("key")?,
                sender: call.get("sender")?,
            };
            let (label, wrong): (String, String) = (call.get("label")?, call.get("invalid_text")?);
            let me = Live::argument(&call, "self");
            let kind = Kind {
                registry: me.given("registry"),
                label: &label,
                wrong: &wrong,
                choices: me.given_or_none("choices"),
            };
            let expire = async |prompt: &Live<'_>| {
                me.given("on_expired")
                    .call::<IgnoredAny>("", (&press.room, &press.event, prompt))
                    .await
                    .map(|_| ())
            };
            claim(&me, &press, &kind, expire)
                .await
                .map(|claimed| match claimed {
                    None => json!({"$tuple": [false, null, null]}),
                    Some((prompt, choice)) => json!({"$tuple": [true, prompt, choice]}),
                })
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._handle_approval_reaction",
        |call| {
            let press = Press {
                room: call.get("room_id")?,
                event: call.get("reacts_to")?,
                sign: call.get("key")?,
                sender: call.get("sender")?,
            };
            approval(&Live::argument(&call, "self"), &press).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._handle_model_picker_reaction",
        |call| {
            let press = Press {
                room: call.get("room_id")?,
                event: call.get("reacts_to")?,
                sign: call.get("key")?,
                sender: call.get("sender")?,
            };
            model(&Live::argument(&call, "self"), &press).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._handle_choice_picker_reaction",
        |call| {
            let press = Press {
                room: call.get("room_id")?,
                event: call.get("reacts_to")?,
                sign: call.get("key")?,
                sender: call.get("sender")?,
            };
            choice(&Live::argument(&call, "self"), &press).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._handle_picker_reaction",
        |call| {
            let press = Press {
                room: call.get("room_id")?,
                event: call.get("reacts_to")?,
                sign: call.get("key")?,
                sender: call.get("sender")?,
            };
            let (label, wrong): (String, String) = (call.get("label")?, call.get("invalid_text")?);
            let (is_cleaned, verbs): (
                bool,
                crate::gateway::rules::values::Tuple<(String, String)>,
            ) = (call.get("redact_bot_reactions")?, call.get("verbs")?);
            let me = Live::argument(&call, "self");
            let kind = Kind {
                registry: me.given("registry"),
                label: &label,
                wrong: &wrong,
                choices: None,
            };
            let expire = async |prompt: &Live<'_>| {
                me.given("on_expired")
                    .call::<IgnoredAny>("", (&press.room, &press.event, prompt))
                    .await
                    .map(|_| ())
            };
            let verbs = (verbs.items.0.as_str(), verbs.items.1.as_str());
            picked(&me, &press, &kind, expire, verbs, is_cleaned).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._matrix_prompt_expired",
        |call| { is_old(&Live::argument(&call, "prompt")).await }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._validate_matrix_prompt_reactor",
        |call| {
            let press = Press {
                room: call.get("room_id")?,
                event: call.get("target_event_id")?,
                sign: Value::Null,
                sender: call.get("sender")?,
            };
            let label: String = call.get("prompt_label")?;
            may_answer(
                &Live::argument(&call, "self"),
                &press,
                &Live::argument(&call, "prompt"),
                &label,
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._send_invalid_reaction_feedback",
        |call| {
            let (room, event, text): (Value, Value, Value) = (
                call.get("room_id")?,
                call.get("target_event_id")?,
                call.get("text")?,
            );
            tell(&Live::argument(&call, "self"), &room, &event, &text).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._expire_matrix_approval_prompt",
        |call| {
            let (room, event): (Value, Value) =
                (call.get("room_id")?, call.get("target_event_id")?);
            let me = Live::argument(&call, "self");
            end_approval(&me, &room, &event, &me.given("prompt")).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._expire_matrix_model_picker_prompt",
        |call| {
            let (room, event): (Value, Value) =
                (call.get("room_id")?, call.get("target_event_id")?);
            let me = Live::argument(&call, "self");
            end_picker(&me, &room, &event, &me.given("prompt")).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._redact_bot_approval_reactions",
        |call| {
            let room: Value = call.get("room_id")?;
            let me = Live::argument(&call, "self");
            clean_later(&me, &room, &me.given("prompt")).await
        }
    ),
    function!(
        "plugins.platforms.matrix.adapter:MatrixAdapter._redact_bot_model_picker_reactions",
        |call| {
            let room: Value = call.get("room_id")?;
            let me = Live::argument(&call, "self");
            clean_now(&me, &room, &me.given("prompt")).await
        }
    ),
];

/// Puts a sign under a message and gives the id of the reaction.
async fn react(me: &Live<'_>, room: &Value, event: &Value, sign: &str) -> Step<Option<String>> {
    if !is_connected(me).await? {
        return Ok(None);
    }
    let content =
        json!({"m.relates_to": {"rel_type": "m.annotation", "event_id": event, "key": sign}});
    let kind = me.other(&format!("{HERE}EventType.REACTION"));
    let sent = async {
        let args = (id("RoomID", room), kind, content);
        let event: Value = me.call("_client.send_message_event", args).await?;
        text_of(me, event).await
    };
    Ok(match except(sent.await)? {
        Ok(reaction) => {
            tracing::debug!("Matrix: sent reaction {sign} to {}", str_of(event));
            Some(reaction)
        }
        Err(error) => {
            tracing::debug!("Matrix: reaction send error: {}", error.text());
            None
        }
    })
}

/// The message and the room of an event, when the owner wants reactions for it.
async fn place(me: &Live<'_>, event: &Live<'_>) -> Step<Option<(Value, Value)>> {
    if !me.field("_reactions_enabled").await? {
        return Ok(None);
    }
    let message: Value = event.field("message_id").await?;
    let room: Value = event.field("source.chat_id").await?;
    Ok((is_true(&message) && is_true(&room)).then_some((message, room)))
}

/// Shows that the bot reads a message.
async fn started(me: &Live<'_>, event: &Live<'_>) -> Step<()> {
    let Some((message, room)) = place(me, event).await? else {
        return Ok(());
    };
    let reaction: Option<String> = me
        .call("_send_reaction", (&room, &message, "\u{1f440}"))
        .await?;
    if let Some(reaction) = reaction.filter(|reaction| !reaction.is_empty()) {
        let key = json!({"$tuple": [room, message]});
        me.put("_pending_reactions", key, reaction).await?;
    }
    Ok(())
}

/// Shows that the bot is ready with a message, or that it failed.
async fn finished(me: &Live<'_>, event: &Live<'_>) -> Step<()> {
    let Some((message, room)) = place(me, event).await? else {
        return Ok(());
    };
    let outcome = me.given("outcome");
    let outcome: Value = outcome.field("value").await?;
    if outcome == "cancelled" {
        return Ok(());
    }
    let key = json!({"$tuple": [room, message]});
    let eyes: Value = me
        .call("_pending_reactions.pop", (key, Value::Null))
        .await?;
    if is_true(&eyes) {
        me.call::<IgnoredAny>(
            "_schedule_reaction_redaction",
            (&room, eyes, "processing complete"),
        )
        .await?;
    }
    let sign = if outcome == "success" {
        "\u{2705}"
    } else {
        "\u{274c}"
    };
    me.call::<IgnoredAny>("_send_reaction", (room, message, sign))
        .await
        .map(|_| ())
}

/// A person put a sign under a message.
struct Press {
    room: Value,
    event: Value,
    sign: Value,
    sender: Value,
}

async fn received(me: &Live<'_>, event: &Live<'_>) -> Step<()> {
    let about = fields(event, &["sender", "event_id", "room_id"]).await?;
    let read = |value: &Value| {
        if value.is_null() {
            String::new()
        } else {
            str_of(value)
        }
    };
    let [sender, number, room] = [0, 1, 2].map(|index| read(&about[index]));
    if mentions::own_id(me).await?.is(&sender) || me.call("_is_duplicate_event", [number]).await? {
        return Ok(());
    }
    let Some(content) = event.child("content").await? else {
        return Ok(());
    };
    if !content.is_true().await? {
        return Ok(());
    }
    let relation = if content.is_one_of(&["builtins:dict"]).await? {
        content.make("get", ["m.relates_to"]).await?
    } else {
        content.child("relates_to").await?
    };
    let (mut target, mut sign) = (Value::from(""), Value::from(""));
    if let Some(relation) = relation {
        if relation.is_one_of(&["builtins:dict"]).await? {
            target = relation.call("get", ("event_id", "")).await?;
            sign = relation.call("get", ("key", "")).await?;
        } else {
            let parts = fields(&relation, &["event_id", "key"]).await?;
            target = read(&parts[0]).into();
            sign = read(&parts[1]).into();
        }
    }
    let shown: String = me.function(&format!("{HERE}hash_for_log"), [&room]).await?;
    tracing::info!(
        "Matrix: reaction {} from {sender} on {} in {shown}",
        str_of(&sign),
        str_of(&target)
    );
    let press = Press {
        room: room.into(),
        event: target,
        sign,
        sender: sender.into(),
    };
    for method in [
        "_handle_approval_reaction",
        "_handle_model_picker_reaction",
        "_handle_choice_picker_reaction",
    ] {
        let args = (&press.room, &press.event, &press.sign, &press.sender);
        if me.call(method, args).await? {
            break;
        }
    }
    Ok(())
}

/// The questions of one kind that wait for an answer.
struct Kind<'a, 'b> {
    registry: Live<'a>,
    label: &'b str,
    /// What a person reads after a sign that is no answer.
    wrong: &'b str,
    /// The answers. `None` are those of the question itself.
    choices: Option<Live<'a>>,
}

/// The question that a reaction answers, and the answer. `None` means that the reaction is not for a question of this
/// kind. A question without an answer is one where the person may not answer, or where the sign means nothing.
async fn claim<'a>(
    me: &Live<'a>,
    press: &Press,
    kind: &Kind<'a, '_>,
    expire: impl AsyncFnOnce(&Live<'a>) -> Step<()>,
) -> Step<Option<(Live<'a>, Option<Live<'a>>)>> {
    let Some(prompt) = kind.registry.make("get", [&press.event]).await? else {
        return Ok(None);
    };
    if prompt.field("resolved").await? {
        return Ok(None);
    }
    if prompt.field::<Value>("chat_id").await? != press.room {
        return Ok(Some((prompt, None)));
    }
    if is_old(&prompt).await? {
        expire(&prompt).await?;
        return Ok(Some((prompt, None)));
    }
    let args = (
        &press.room,
        &press.event,
        &press.sender,
        &prompt,
        kind.label,
    );
    if !me
        .call::<bool>("_validate_matrix_prompt_reactor", args)
        .await?
    {
        return Ok(Some((prompt, None)));
    }
    let choices = match &kind.choices {
        Some(choices) => choices.make("get", [&press.sign]).await?,
        None => prompt.make("choices.get", [&press.sign]).await?,
    };
    if choices.is_none() {
        tell(me, &press.room, &press.event, &kind.wrong.into()).await?;
    }
    Ok(Some((prompt, choices)))
}

async fn is_old(prompt: &Live<'_>) -> Step<bool> {
    let Some(end) = prompt
        .known_field::<Option<Float>>("expires_at")
        .await?
        .flatten()
    else {
        return Ok(false);
    };
    let now: Float = prompt
        .function(&format!("{HERE}time.monotonic"), ())
        .await?;
    Ok(now.0 > end.0)
}

/// Whether a person may answer a question: a person who may use the bot, and for most questions only the one who
/// started the work.
async fn may_answer(me: &Live<'_>, press: &Press, prompt: &Live<'_>, label: &str) -> Step<bool> {
    let (sender, target) = (str_of(&press.sender), str_of(&press.event));
    let is_ready: bool = me
        .function(&format!("{HERE}authorization_ready"), [me])
        .await?;
    if !is_ready
        || !me
            .call("_is_authorized_user", (&press.sender, &press.room))
            .await?
    {
        tracing::info!(
            "Matrix: ignoring {label} reaction from unauthorized user {sender} on {target}"
        );
        let text = say(me, "platform.matrix.reaction.unauthorized", json!({})).await?;
        tell(me, &press.room, &press.event, &text.into()).await?;
        return Ok(false);
    }
    let about = fields(prompt, &["session_key", "request_id", "requester_user_id"]).await?;
    // The owner can name people who may approve the work of another person.
    let has_own_list = label == "approval"
        && me
            .function::<bool>(
                &format!("{HERE}approval_is_list_only"),
                (
                    if about[0].is_null() {
                        "".into()
                    } else {
                        about[0].clone()
                    },
                    &about[1],
                ),
            )
            .await?;
    if !has_own_list {
        let is_strict: Option<Value> = me.known_field("_approval_require_sender").await?;
        let is_strict = is_strict.is_none_or(|is_strict| is_true(&is_strict));
        let requester = &about[2];
        if is_strict && is_true(requester) && *requester != press.sender {
            tracing::info!(
                "Matrix: ignoring {label} reaction from {sender}; requester is {}",
                str_of(requester)
            );
            let text = say(me, "platform.matrix.reaction.not_requester", json!({})).await?;
            tell(me, &press.room, &press.event, &text.into()).await?;
            return Ok(false);
        }
    }
    let extra: Option<Value> = me.known_field("config.extra").await?;
    let args = (prompt.child("on_selected").await?, &press.sender);
    let owner: Value = me
        .other(&format!("{HERE}picker_refusal"))
        .call_named("", args, json!({"extra": extra}))
        .await?;
    if is_true(&owner) {
        let text: Value = me
            .function(&format!("{HERE}refusal_text"), [&owner])
            .await?;
        tell(me, &press.room, &press.event, &text).await?;
    }
    Ok(owner.is_null())
}

/// Answers a message, for example to say that a sign means nothing.
async fn tell(me: &Live<'_>, room: &Value, event: &Value, text: &Value) -> Step<()> {
    let sent = me
        .call_named::<IgnoredAny>("send", (room, text), json!({"reply_to": event}))
        .await;
    if let Err(error) = except(sent)? {
        tracing::debug!(
            "Matrix: failed to send invalid reaction feedback: {}",
            error.text()
        );
    }
    Ok(())
}

const APPROVALS: &str = "_approval_prompts_by_event";
const MODELS: &str = "_model_picker_prompts_by_event";
const CHOICES: &str = "_choice_picker_prompts_by_event";

async fn forget(me: &Live<'_>, table: &str, key: &Value) -> Step<()> {
    me.call::<IgnoredAny>(&format!("{table}.pop"), (key, Value::Null))
        .await
        .map(|_| ())
}

/// Forgets a question about a command, because it has an answer now, or because it is too old.
async fn close_approval(me: &Live<'_>, room: &Value, event: &Value, prompt: &Live<'_>) -> Step<()> {
    prompt.set("resolved", true).await?;
    forget(me, APPROVALS, event).await?;
    let key: Value = prompt.field("session_key").await?;
    forget(me, "_approval_prompt_by_session", &key).await?;
    clean_later(me, room, prompt).await
}

async fn end_approval(me: &Live<'_>, room: &Value, event: &Value, prompt: &Live<'_>) -> Step<()> {
    close_approval(me, room, event, prompt).await?;
    let text = say(me, "platform.matrix.approval.expired", json!({})).await?;
    tell(me, room, event, &text.into()).await
}

async fn end_picker(me: &Live<'_>, room: &Value, event: &Value, prompt: &Live<'_>) -> Step<()> {
    prompt.set("resolved", true).await?;
    forget(me, MODELS, event).await?;
    clean_now(me, room, prompt).await?;
    let text = say(me, "platform.shared.model_picker_expired", json!({})).await?;
    tell(me, room, event, &text.into()).await
}

/// The reactions that the bot put under its question: each sign and its id.
async fn own_reactions(prompt: &Live<'_>) -> Step<Vec<(String, Value)>> {
    let own: serde_json::Map<String, Value> = prompt.field("bot_reaction_events").await?;
    Ok(own.into_iter().collect())
}

/// Removes the reactions of the bot after some seconds, so that only the one of the person stays.
async fn clean_later(me: &Live<'_>, room: &Value, prompt: &Live<'_>) -> Step<()> {
    for (sign, reaction) in own_reactions(prompt).await? {
        me.call::<IgnoredAny>(
            "_schedule_reaction_redaction",
            (room, &reaction, "approval resolved"),
        )
        .await?;
        tracing::debug!(
            "Matrix: scheduled bot reaction redaction {sign} ({})",
            str_of(&reaction)
        );
    }
    Ok(())
}

async fn clean_now(me: &Live<'_>, room: &Value, prompt: &Live<'_>) -> Step<()> {
    for (sign, reaction) in own_reactions(prompt).await? {
        let removed = me
            .call::<bool>("redact_message", (room, &reaction, "model picker resolved"))
            .await;
        match except(removed)? {
            Ok(_) => tracing::debug!(
                "Matrix: redacted model picker reaction {sign} ({})",
                str_of(&reaction)
            ),
            Err(error) => tracing::debug!(
                "Matrix: failed to redact model picker reaction {sign}: {}",
                error.text()
            ),
        }
    }
    Ok(())
}

/// The answer to a question about a command. `true` means that the reaction was for such a question.
async fn approval(me: &Live<'_>, press: &Press) -> Step<bool> {
    let wrong = say(me, "platform.matrix.approval.invalid_reaction", json!({})).await?;
    let kind = Kind {
        registry: me.part(APPROVALS).await?,
        label: "approval",
        wrong: &wrong,
        choices: Some(me.part("_approval_reaction_map").await?),
    };
    let (room, event) = (&press.room, &press.event);
    let expire = async |prompt: &Live<'_>| end_approval(me, room, event, prompt).await;
    let Some((prompt, choice)) = claim(me, press, &kind, expire).await? else {
        return Ok(false);
    };
    let Some(choice) = choice else {
        return Ok(true);
    };
    let choice: String = choice.field("").await?;
    let about = fields(&prompt, &["session_key", "request_id", "offered"]).await?;
    let (key, request) = (&about[0], &about[1]);
    let offered = crate::gateway::rules::values::members(&about[2]);
    if offered
        .is_some_and(|offered| !offered.is_empty() && !offered.iter().any(|known| *known == choice))
    {
        // The question stays, because a person can still answer it with one of its signs.
        tell(me, room, event, &wrong.into()).await?;
        return Ok(true);
    }
    let extra = me.given("self.config.extra");
    let named = json!({"extra": extra, "request_id": request, "choice": choice});
    let owner: Value = me
        .other(&format!("{HERE}approval_refusal"))
        .call_named("", (key, &press.sender), named)
        .await?;
    if is_true(&owner) {
        // In a room with other bots, a text about the refusal can wake one of them.
        if !me
            .function::<bool>(&format!("{HERE}approval_is_list_only"), (key, request))
            .await?
        {
            let text: Value = me.function(&format!("{HERE}refusal_text"), [owner]).await?;
            tell(me, room, event, &text).await?;
        }
        return Ok(true);
    }
    let work = async {
        let named = json!({"actor_id": press.sender, "extra": extra});
        let count: i64 = me
            .other("approval.gate:resolve_gateway_approval_card")
            .call_named("", (key, &choice, request), named)
            .await?;
        if count == 0 {
            return end_approval(me, room, event, &prompt).await;
        }
        tracing::info!(
            "Matrix reaction resolved {count} approval(s) for session {} (choice={choice}, user={})",
            str_of(key),
            str_of(&press.sender)
        );
        close_approval(me, room, event, &prompt).await
    };
    if let Err(error) = except(work.await)? {
        tracing::error!(
            "Failed to resolve gateway approval from Matrix reaction: {}",
            error.text()
        );
    }
    Ok(true)
}

/// The answer to a list of models.
async fn model(me: &Live<'_>, press: &Press) -> Step<bool> {
    let wrong = say(
        me,
        "platform.matrix.picker.invalid_model_reaction",
        json!({}),
    )
    .await?;
    let kind = Kind {
        registry: me.part(MODELS).await?,
        label: "model picker",
        wrong: &wrong,
        choices: None,
    };
    let expire = async |prompt: &Live<'_>| end_picker(me, &press.room, &press.event, prompt).await;
    let verbs = ("switch model", "platform.matrix.picker.verb_switch_model");
    picked(me, press, &kind, expire, verbs, true).await
}

/// The answer to another list.
async fn choice(me: &Live<'_>, press: &Press) -> Step<bool> {
    let wrong = say(
        me,
        "platform.matrix.picker.invalid_choice_reaction",
        json!({}),
    )
    .await?;
    let kind = Kind {
        registry: me.part(CHOICES).await?,
        label: "choice picker",
        wrong: &wrong,
        choices: None,
    };
    let expire = async |_: &Live<'_>| forget(me, CHOICES, &press.event).await;
    let verbs = (
        "apply choice",
        "platform.matrix.picker.verb_apply_selection",
    );
    picked(me, press, &kind, expire, verbs, false).await
}

/// Does what a person chose from a list, and says so.
async fn picked<'a>(
    me: &Live<'a>,
    press: &Press,
    kind: &Kind<'a, '_>,
    expire: impl AsyncFnOnce(&Live<'a>) -> Step<()>,
    (verb, shown_verb): (&str, &str),
    is_cleaned: bool,
) -> Step<bool> {
    let Some((prompt, choice)) = claim(me, press, kind, expire).await? else {
        return Ok(false);
    };
    let Some(choice) = choice else {
        return Ok(true);
    };
    prompt.set("resolved", true).await?;
    kind.registry
        .call::<IgnoredAny>("pop", (&press.event, Value::Null))
        .await?;
    let mut args = vec![press.room.clone()];
    if choice.is_one_of(&["builtins:tuple"]).await? {
        for index in 0..choice.length().await? {
            args.push(choice.value(index).await?);
        }
    } else {
        args.push(json!(choice));
    }
    let answer = json!({"reply_to": press.event});
    let work = async {
        let done: Value = prompt.call("on_selected", args).await?;
        if is_cleaned {
            clean_now(me, &press.room, &prompt).await?;
        }
        if is_true(&done) {
            me.call_named::<IgnoredAny>("send", (&press.room, done), answer.clone())
                .await?;
        }
        Step::Ok(())
    };
    if let Err(error) = except(work.await)? {
        let problem = error.text();
        tracing::error!("Failed to {verb} from Matrix reaction: {problem}");
        let what = say(me, shown_verb, json!({})).await?;
        let named = json!({"action": what, "error": problem});
        let text = say(me, "platform.matrix.picker.failed", named).await?;
        me.call_named::<IgnoredAny>("send", (&press.room, text), answer)
            .await?;
    }
    Ok(true)
}
