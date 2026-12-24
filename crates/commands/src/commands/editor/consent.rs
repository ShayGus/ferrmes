//! The question of an editor before the agent changes a file.

use serde::de::IgnoredAny;
use serde_json::{Value, json};

use super::super::{
    loose::text,
    step::{Step, new, read},
};
use crate::rules::{
    Call, Rule,
    live::Live,
    macros::inner,
    values::{Tuple, is_true},
};

pub(super) const RULES: &[Rule] = &[
    function!(ASK, |call| {
        ask(&Live::argument(&call, "proposal")).await
    }),
    function!("gateway.session_local_editor:_policy_requester", |call| {
        let policy = Live::argument(&call, "policy");
        async {
            let when: Value = policy.field("edit_approval_policy").await?;
            let ask = if when == "ask" {
                Some(policy.other(ASK))
            } else {
                policy
                    .callback(MAY_EDIT, json!({"policy": policy}), &["proposal"])
                    .await?
            };
            Ok(json!(ask))
        }
        .await
    }),
    inner!("gateway.session_local_editor:editor_scope", |call| async {
        give_asker(call, &Live::argument(call, "policy")).await
    }),
    function!(MAY_EDIT, |call| {
        let proposal = Live::argument(&call, "proposal");
        may_edit(&proposal, &Live::argument(&call, "policy")).await
    }),
];

/// The time of an answer in which the changes of files ask this way. Only an editor has its own question.
async fn give_asker(call: &Call, policy: &Live<'_>) -> Step<()> {
    let ask = if policy.field::<Value>("source").await? == "acp" {
        let ask = "gateway.session_local_editor:_policy_requester";
        policy.made_by(ask, [policy]).await?
    } else {
        None
    };
    let of = |name| policy.other(&format!("acp_adapter.edit_approval:{name}"));
    let before = of("set_edit_approval_requester").part_of("", [ask]).await?;
    let done = call.give::<IgnoredAny>(Value::Null).await;
    of("reset_edit_approval_requester")
        .call::<IgnoredAny>("", [before])
        .await?;
    done.map(drop)
}

const ASK: &str = "gateway.session_local_editor:request_editor_edit";
const MAY_EDIT: &str = "gateway.session_local_editor:_policy_requester.<locals>.request";

/// Shows the change to the person, who allows it one time or refuses it. A yes never counts for another change.
async fn ask(proposal: &Live<'_>) -> Step<Value> {
    let route = "approval.context:get_current_session_key";
    let route: Value = proposal.function(route, ()).await?;
    let notify = "approval.gate:_gateway_notify_cb";
    let Some(notify) = proposal.made_by(notify, [&route]).await? else {
        return Ok(false.into());
    };
    let path = text(&proposal.field("path").await?);
    let key = format!("editor-{}", uuid::Uuid::new_v4().simple());
    let question = json!({
        "command": format!("Edit {path}"), "description": "Approve proposed file change",
        "pattern_key": key, "allow_session": false, "allow_permanent": false,
        "edit": new("dataclasses:asdict", [proposal], json!({})), "pattern_keys": [key],
    });
    let wait = proposal.other("approval.gateway_wait:_await_gateway_decision");
    let named = json!({"surface": "acp"});
    let answer: Value = wait
        .call_named("", (route, notify, question), named)
        .await?;
    let is_settled = answer.get("resolved").cloned().unwrap_or_default();
    Ok(if is_true(&is_settled) {
        (answer["choice"] == "once").into()
    } else {
        is_settled
    })
}

/// A chat can allow edits without a question. A sensitive file still needs one.
async fn may_edit(proposal: &Live<'_>, policy: &Live<'_>) -> Step<Value> {
    let check = "acp_adapter.edit_approval:should_auto_approve_edit";
    let Tuple {
        items: (when, folder),
    }: Tuple<(Value, Value)> = read(policy, &["edit_approval_policy", "cwd"]).await?;
    if is_true(&proposal.function(check, (proposal, when, folder)).await?) {
        return Ok(true.into());
    }
    proposal.function(ASK, [proposal]).await
}
