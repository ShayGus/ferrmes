//! `/approve`, `/deny`, `/approvals` and `/yolo`: whether the agent can run a dangerous command.

use serde_json::{Value, json};

use super::{
    command::Place,
    loose::Items,
    step::{Step, except},
};
use crate::gateway::{
    python::{strip, words},
    rules::{Rule, values::is_true},
};

pub(super) const RULES: &[Rule] = &[
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_approve_command",
        approve
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_deny_command",
        deny
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_approvals_command",
        approvals
    ),
    command!(
        "gateway.slash_commands:GatewaySlashCommandsMixin._handle_yolo_command",
        yolo
    ),
];

/// The questions of an agent that waits.
struct Waiting {
    /// The key of the chat.
    chat: String,
    questions: Vec<Value>,
}

/// The questions that the command answers, or the text for the person when there are none.
///
/// `choice` is what the person needs a right for. The plain word "always" comes here too, and nobody checked it yet.
async fn waiting(
    place: &Place<'_>,
    [old, none]: [&str; 2],
    is_all: bool,
    choice: &str,
) -> Step<Result<Waiting, String>> {
    let chat: String = place
        .ask("_session_key_for_source", [&place.source])
        .await?;
    let gateway = &place.gateway;
    if place
        .function("approval.gate:has_blocking_approval", [&chat])
        .await?
    {
        let sender: Value = place.event().call("sender_id", ()).await?;
        let admitted: Value = place
            .function(
                "gateway.relay.admitted_authors:answer_admitted",
                [place.event()],
            )
            .await?;
        let found = gateway
            .other("gateway.approval_actor:answerable_request_ids")
            .part_of_named(
                "",
                (&chat, sender),
                json!({
                    "resolve_all": is_all, "choice": choice, "admin_ids": place.policy().await?,
                    "admitted": admitted,
                }),
            )
            .await?;
        let requester: Value = found.value(1).await?;
        if is_true(&requester) {
            let refused = "gateway.approval_actor:refusal_text";
            return Ok(Err(place.function(refused, [requester]).await?));
        }
        let questions: Items<Value> = found.value(0).await?;
        let questions = questions.into_vec();
        return Ok(Ok(Waiting { chat, questions }));
    }
    // A question without an agent that waits is an old one.
    if let Some(state) = gateway.make("_peek_session_state", [&chat]).await?
        && let Some(state) = state.child("persistent").await?
        && state.child("approvals").await?.is_some()
    {
        state.set("approvals", Value::Null).await?;
        return Ok(Err(place.text(old, json!({})).await?));
    }
    Ok(Err(place.text(none, json!({})).await?))
}

/// Lets the agent run the command that it asked for.
async fn approve(place: &Place<'_>) -> Step<Option<String>> {
    let args = place.args().await?.to_lowercase();
    let is_all = words(&args).any(|word| word == "all");
    let none = "gateway.approve.no_pending";
    let keys = ["gateway.approval_expired", none];
    let Waiting { chat, questions } = match waiting(place, keys, is_all, "once").await? {
        Ok(waiting) => waiting,
        Err(answer) => return Ok(Some(answer)),
    };
    let is_said = |names: &[&str]| words(&args).any(|word| names.contains(&word));
    let choice = if is_said(&["always", "permanent", "permanently"]) {
        "always"
    } else if is_said(&["session", "ses"]) {
        "session"
    } else {
        "once"
    };
    // These questions, and not the oldest ones once more: only for these it is known that the person can answer.
    let count: Option<i64> = place
        .function(
            "approval.gate:approve_gateway_text_requests",
            (&chat, choice, &questions),
        )
        .await?;
    let count = match count {
        Some(0) => return Ok(Some(place.text(none, json!({})).await?)),
        Some(count) => count,
        None => {
            let key = "gateway.exec_approval.text_prompt_deny_only";
            let notice = place.text(key, json!({})).await?;
            return Ok(Some(match questions.len() {
                0 | 1 => notice,
                all => format!("⛔ (0/{all}) — {notice}"),
            }));
        }
    };
    let key = format!("gateway.approve.{choice}_{}", number(count));
    let answer = place.text(&key, json!({"count": count})).await?;
    tracing::info!("User approved {count} dangerous command(s) via /approve ({choice})");
    confirm(place, answer, "approve").await
}

fn number(count: i64) -> &'static str {
    if count > 1 { "plural" } else { "singular" }
}

/// Refuses the command that the agent asked for. The agent gets the reason.
async fn deny(place: &Place<'_>) -> Step<Option<String>> {
    const LONGEST_REASON: usize = 280;
    let args = place.args().await?;
    let first = words(&args).next().unwrap_or_default();
    let is_all = first.to_lowercase() == "all";
    let none = "gateway.deny.no_pending";
    let keys = ["gateway.deny.stale", none];
    let Waiting { chat, questions } = match waiting(place, keys, is_all, "deny").await? {
        Ok(waiting) => waiting,
        Err(answer) => return Ok(Some(answer)),
    };
    let reason = if is_all { &args[first.len()..] } else { &args };
    let reason: String = strip(reason).chars().take(LONGEST_REASON).collect();
    let reason = strip(&reason);
    let mut count = 0;
    for question in questions {
        let named = json!({
            "reason": (!reason.is_empty()).then_some(reason), "request_id": question,
        });
        count += place
            .gateway
            .other("approval.gate:resolve_gateway_approval")
            .call_named::<i64>("", (&chat, "deny"), named)
            .await?;
    }
    if count == 0 {
        return Ok(Some(place.text(none, json!({})).await?));
    }
    let (has_reason, key) = if reason.is_empty() {
        ("", "")
    } else {
        (" (with reason)", "_reason")
    };
    tracing::info!("User denied {count} dangerous command(s) via /deny{has_reason}");
    let key = format!("gateway.deny.denied{key}_{}", number(count));
    let answer = place
        .text(&key, json!({"count": count, "reason": reason}))
        .await?;
    confirm(place, answer, "deny").await
}

/// Gives the answer back, or sends it at once in an app where the answer belongs to the stream of the agent.
async fn confirm(place: &Place<'_>, answer: String, command: &str) -> Step<Option<String>> {
    let Some(app) = place.app().await? else {
        return Ok(Some(answer));
    };
    let chat = &place.from.chat_id;
    app.call::<Value>("resume_typing_for_chat", [chat]).await?;
    let streams: Option<Value> = app.known_field("SUPPORTS_NATIVE_STREAMING").await?;
    if streams != Some(Value::Bool(true)) {
        return Ok(Some(answer));
    }
    let message: Value = place.event().field("message_id").await?;
    let named = json!({
        "reply_to": message,
        "metadata": {"is_approval_prompt": true, "force_proactive_send": true},
    });
    let sent = app.call_named::<Value>("send", (chat, answer), named).await;
    if let Err(error) = except(sent)? {
        let chat = chat.as_deref().unwrap_or("None");
        tracing::warn!(
            "Failed to send /{command} confirmation to {chat}: {}",
            error.text()
        );
    }
    Ok(None)
}

/// Shows or changes how the agent asks, for all chats of the profile.
async fn approvals(place: &Place<'_>) -> Step<String> {
    let wanted = place.args().await?;
    // `/approvals` can be open for everybody, but only an administrator can change it.
    let policy = place.policy().await?;
    if !wanted.is_empty() && !policy.call("is_admin", [&place.from.user_id]).await? {
        return place.text("gateway.approvals.admin_only", json!({})).await;
    }
    let wanted = (!wanted.is_empty()).then_some(wanted);
    // The agent reads this setting for each command, so it stays in memory.
    let run = "hermes_cli.approval_mode:run_approval_mode_command";
    let run = place.gateway.other(run).part_of("", [wanted]).await?;
    run.field("message").await
}

/// Switches on or off that the agent runs all commands of this chat without a question.
async fn yolo(place: &Place<'_>) -> Step<Value> {
    let gateway = &place.gateway;
    let key = place.chat_key().await?;
    let mut is_saved = false;
    let mut save = None;
    if let Some(store) = gateway.child("session_store").await? {
        // The first message of a chat can be this command, and then the chat has no entry yet.
        let entry = gateway
            .part_of("async_session_store.get_or_create_session", [&place.source])
            .await?;
        is_saved = entry.field::<Value>("yolo").await? == Value::Bool(true);
        let set = store.child("set_session_yolo").await?;
        save = gateway.made_by("functools:partial", (set, &key)).await?;
    }
    // The direction is decided once. A second look at the switch could turn it on without the checks.
    let is_on = is_saved
        || place
            .function("approval.gate:is_session_yolo_enabled", [&key])
            .await?;
    if !is_on && let Some(problem) = yolo_problem(place).await? {
        return place.brief_text(problem, json!({})).await;
    }
    let switch = gateway.other("approval.yolo:toggle_session_yolo");
    gateway
        .other("asyncio:to_thread")
        .call_named::<Value>(
            "",
            (&switch, &key),
            json!({"enabled": !is_on, "persist": save}),
        )
        .await?;
    let answer = if is_on {
        "gateway.yolo.disabled"
    } else {
        "gateway.yolo.enabled"
    };
    place.brief_text(answer, json!({})).await
}

/// Why this person cannot switch it on here. To switch it off is always right.
async fn yolo_problem(place: &Place<'_>) -> Step<Option<&'static str>> {
    let policy = place.policy().await?;
    if !policy.call("is_admin", [&place.from.user_id]).await? {
        return Ok(Some("gateway.yolo.admin_only"));
    }
    // It belongs to the chat, so in a shared chat all people would get it.
    let settings = place.gateway.child("config").await?;
    let setting = async |name, default: bool| match &settings {
        Some(settings) => Ok(settings.known_field(name).await?.unwrap_or(default.into())),
        None => Step::Ok(Value::from(default)),
    };
    let named = json!({
        "group_sessions_per_user": setting("group_sessions_per_user", true).await?,
        "thread_sessions_per_user": setting("thread_sessions_per_user", false).await?,
    });
    let is_alone: bool = place
        .gateway
        .other("gateway.session:is_single_principal_session")
        .call_named("", [&place.source], named)
        .await?;
    Ok((!is_alone).then_some("gateway.yolo.shared_refused"))
}
