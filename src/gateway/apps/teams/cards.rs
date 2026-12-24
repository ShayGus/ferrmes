//! Questions with buttons in Teams.

use serde::de::IgnoredAny;
use serde_json::{Map, Value, json};

use super::{
    HERE,
    send::{id_of, problem_of},
};
use crate::gateway::{
    apps::{
        text::length,
        things::{failed, fields, result, say},
    },
    commands::{
        function,
        loose::Items,
        step::{Step, except, new, read},
    },
    python::{is_true, str_of, strip},
    rules::{Rule, live::Live, values::Tuple},
};

pub(super) const RULES: &[Rule] = &[
    function!("plugins.platforms.teams.adapter:_approval_body", |call| {
        let (command, reason): (Value, Value) = (call.get("cmd")?, call.get("desc")?);
        let is_whole: bool = call.get("always")?;
        body(
            &Live::name(&call, "agent.i18n:t"),
            &command,
            &reason,
            is_whole,
        )
        .await
    }),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._invoke_message",
        |call| {
            let text: Value = call.get("text")?;
            let any = Live::name(&call, "plugins.platforms.teams.adapter:InvokeResponse");
            let named = json!({"value": text});
            let body = new(
                &format!("{HERE}AdaptiveCardActionMessageResponse"),
                (),
                named,
            );
            any.part_of_named("", (), json!({"status": 200, "body": body}))
                .await
                .map(|answer| json!(answer))
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._invoke_card",
        |call| {
            let any = Live::name(&call, "plugins.platforms.teams.adapter:InvokeResponse");
            async {
                let card = card(&any, any.given("body")).await?;
                let named = json!({"value": card});
                let body = new(&format!("{HERE}AdaptiveCardActionCardResponse"), (), named);
                any.part_of_named("", (), json!({"status": 200, "body": body}))
                    .await
                    .map(|answer| json!(answer))
            }
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._on_card_action",
        |call| {
            press(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "ctx"),
            )
            .await
        }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._card_action_denied",
        |call| { refusal(&Live::argument(&call, "from_account")).await }
    ),
    function!(
        "plugins.platforms.teams.adapter:TeamsAdapter._send_exec_approval_prompt",
        |call| {
            ask(
                &Live::argument(&call, "self"),
                &Live::argument(&call, "prompt"),
            )
            .await
        }
    ),
];

/// One part of a card with a text.
fn block(text: &str, more: &Value) -> Value {
    let mut named = json!({"text": text, "wrap": true});
    for (name, value) in more.as_object().into_iter().flatten() {
        named[name] = value.clone();
    }
    new(&format!("{HERE}TextBlock"), (), named)
}

/// The parts of a card that show the command and the reason.
async fn body(any: &Live<'_>, command: &Value, reason: &Value, is_whole: bool) -> Step<Vec<Value>> {
    let mut parts = Vec::new();
    if is_whole || is_true(command) {
        let title = say(any, "gateway.exec_approval.header", json!({})).await?;
        parts.push(block(&format!("⚠️ {title}"), &json!({"weight": "Bolder"})));
        let command = format!("```\n{}\n```", str_of(command));
        parts.push(block(&command, &json!({})));
    }
    if is_whole || is_true(reason) {
        let label = say(any, "gateway.exec_approval.reason_label", json!({})).await?;
        let text = format!("{label}: {}", str_of(reason));
        parts.push(block(&text, &json!({"isSubtle": true})));
    }
    Ok(parts)
}

async fn card<'a>(any: &Live<'a>, body: impl serde::Serialize) -> Step<Live<'a>> {
    any.other(&format!("{HERE}AdaptiveCard"))
        .part_of("", ())
        .await?
        .part_of("with_version", ["1.4"])
        .await?
        .part_of("with_body", [body])
        .await
}

/// Who may press a button. Without a list of people nobody may, because each person of the company can write to the bot.
async fn refusal(person: &Live<'_>) -> Step<Option<String>> {
    let read = async |name: &str| {
        let value: Value = person
            .function(&format!("{HERE}_get_scoped_secret"), (name, ""))
            .await?;
        Step::Ok(strip(&str_of(&value)).to_owned())
    };
    let for_all = read("TEAMS_ALLOW_ALL_USERS").await?.to_lowercase();
    if ["1", "true", "yes"].contains(&for_all.as_str()) {
        return Ok(None);
    }
    let people = read("TEAMS_ALLOWED_USERS").await?;
    if people.is_empty() {
        tracing::warn!(
            "[teams] card action rejected: TEAMS_ALLOWED_USERS not configured and TEAMS_ALLOW_ALL_USERS not set — default deny"
        );
        let key = "platform.teams.approval.requires_allowlist";
        return say(person, key, json!({})).await.map(Some);
    }
    let presser = str_of(&presser(person).await?);
    let may = people
        .split(',')
        .map(strip)
        .filter(|name| !name.is_empty())
        .any(|name| name == "*" || name == presser);
    if may {
        return Ok(None);
    }
    tracing::warn!("[teams] Unauthorized card action by {presser} — ignoring");
    let key = "platform.shared.not_authorized";
    say(person, key, json!({})).await.map(Some)
}

/// The number of the person who pressed a button.
async fn presser(person: &Live<'_>) -> Step<Value> {
    let mut ids = fields(person, &["aad_object_id", "id"]).await?;
    let id = ids.swap_remove(usize::from(!is_true(&ids[0])));
    Ok(if id.is_null() { "".into() } else { id })
}

/// A person pressed a button of a question.
async fn press(me: &Live<'_>, ctx: &Live<'_>) -> Step<Value> {
    let answer = async |text: &str| me.part_of("_invoke_message", [text]).await;
    let data: Option<Map<String, Value>> = ctx.field("activity.value.action.data").await?;
    let data = data.unwrap_or_default();
    let known = |name: &str| data.get(name).cloned().unwrap_or_else(|| "".into());
    let (action, key) = (known("hermes_action"), known("session_key"));
    let unknown = "platform.teams.approval.unknown_action";
    if !is_true(&action) || !is_true(&key) {
        return Ok(json!(answer(&say(me, unknown, json!({})).await?).await?));
    }
    let person = ctx.part("activity.from_").await?;
    let refused: Value = me.call("_card_action_denied", [&person]).await?;
    if is_true(&refused) {
        return Ok(json!(answer(&str_of(&refused)).await?));
    }
    let choice = match action.as_str() {
        Some("approve_once") => "once",
        Some("approve_session") => "session",
        Some("approve_always") => "always",
        Some("deny") => "deny",
        _ => return Ok(json!(answer(&say(me, unknown, json!({})).await?).await?)),
    };
    let person = presser(&person).await?;
    let (rules, request) = (me.given("self.config.extra"), data.get("request_id"));
    let named = json!({"extra": rules, "request_id": request, "choice": choice});
    let owner: Value = me
        .other("gateway.approval_actor:approval_refusal")
        .call_named("", (&key, &person), named)
        .await?;
    if is_true(&owner) {
        // The card keeps its buttons for the person who asked.
        let text: String = me
            .function("gateway.approval_actor:refusal_text", [owner])
            .await?;
        return Ok(json!(answer(&text).await?));
    }
    // A card of an older Hermes has the command in its buttons.
    let old = Tuple {
        items: (known("cmd"), known("desc")),
    };
    let shown: Tuple<(Value, Value)> = me
        .call("_approval_previews.get", (known("prompt_id"), old))
        .await?;
    let is_open: Value = me
        .function("approval.gate:has_blocking_approval", [&key])
        .await?;
    let is_settled = is_true(&is_open) && {
        let named = json!({"actor_id": person, "extra": rules});
        let settled: Value = me
            .other("approval.gate:resolve_gateway_approval_card")
            .call_named("", (&key, choice, request), named)
            .await?;
        is_true(&settled)
    };
    let mut body = body(me, &shown.items.0, &shown.items.1, false).await?;
    if is_settled {
        let name = format!("platform.teams.approval.resolved_{choice}");
        let text = say(me, &name, json!({})).await?;
        body.push(block(&text, &json!({"weight": "Bolder"})));
    } else {
        let text = say(me, "platform.shared.approval_expired", json!({})).await?;
        body.push(block(&text, &json!({})));
    }
    let card = me.part_of("_invoke_card", [body]).await?;
    Ok(json!(card))
}

/// What the gateway asks before the agent runs a command.
type Question = Tuple<(
    String,
    Value,
    Value,
    Value,
    Items<Tuple<(Value, String, Value)>>,
    Items<String>,
    bool,
    Value,
)>;

/// Sends a card that asks if the agent may run a command.
async fn ask(me: &Live<'_>, prompt: &Live<'_>) -> Step<Value> {
    if me.child("_app").await?.is_none() {
        return Ok(failed("Teams app not initialized"));
    }
    let names = [
        "command",
        "description",
        "session_key",
        "request_id",
        "actions",
        "choices",
        "smart_denied",
        "chat_id",
    ];
    let question: Question = read(prompt, &names).await?;
    let (whole, reason, key, request, buttons, choices, is_denied, chat) = question.items;
    let most: i64 = me.field("_EA_CMD_BUDGET").await?;
    let command: Value = me.call("_truncate_preview", (&whole, most)).await?;
    // The buttons have only the number of the question. A long command in each button would make the card too large.
    let id = uuid::Uuid::new_v4().simple().to_string();
    let shown = Tuple {
        items: (&command, &reason),
    };
    me.put("_approval_previews", &id, shown).await?;
    let previews = me.part("_approval_previews").await?;
    if previews.length().await? > me.field("_EA_PREVIEWS_KEPT").await? {
        let first = new("builtins:iter", [&previews], json!({}));
        let first = new("builtins:next", [first], json!({}));
        previews.call::<IgnoredAny>("pop", [first]).await?;
    }
    let mut actions = Vec::new();
    for button in buttons.into_vec() {
        let (label, choice, style) = button.items;
        let mut data = json!({"session_key": key, "prompt_id": id});
        if is_true(&request) {
            data["request_id"] = request.clone();
        }
        data["hermes_action"] = match choice.as_str() {
            "deny" => "deny".into(),
            choice => format!("approve_{choice}").into(),
        };
        let mut action = json!({"title": label, "verb": "hermes_approve", "data": data});
        match style.as_str() {
            Some("primary") => action["style"] = "positive".into(),
            Some("danger") => action["style"] = "destructive".into(),
            _ => {}
        }
        actions.push(new(&format!("{HERE}ExecuteAction"), (), action));
    }
    let mut body = body(me, &command, &reason, true).await?;
    if command != whole.as_str() {
        let choices = choices.into_vec();
        let end = if choices.iter().any(|choice| choice == "once") {
            "full_above"
        } else {
            "deny_only"
        };
        let key = format!("gateway.exec_approval.truncated_{end}");
        let text = say(me, &key, json!({"total": length(&whole)})).await?;
        body.push(block(&text, &json!({})));
    }
    let time: Value = me
        .function(&format!("{HERE}approval_timeout_seconds"), ())
        .await?;
    let time: String = me
        .function(&format!("{HERE}format_approval_deadline_line"), [time])
        .await?;
    body.push(block(&time, &json!({})));
    if is_denied {
        let line: String = me.field("_EA_SMART_DENY_LINE").await?;
        body.push(block(strip(&line), &json!({})));
    }
    let card = card(me, body)
        .await?
        .part_of("with_actions", [actions])
        .await?;
    let sent = async {
        let sent = me.make("_send_card", (chat, card)).await?;
        id_of(sent.as_ref()).await
    };
    match except(sent.await)? {
        Ok(id) => Ok(result(json!({"success": true, "message_id": id}))),
        Err(error) => {
            let problem = problem_of(me, &error).await?;
            tracing::error!("[teams] send_exec_approval failed: {problem}");
            Ok(result(
                json!({"success": false, "error": problem, "retryable": true}),
            ))
        }
    }
}
