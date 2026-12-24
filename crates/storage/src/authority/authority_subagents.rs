//! `persistence.authority.subagents` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.authority.subagents:SubagentRecord.owed`
fn subagent_record_owed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &world.get(&this, "document").await?,
                        "get",
                        Args::new([text("auto_promised")]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    world
                        .call(
                            &world.get(&this, "document").await?,
                            "get",
                            Args::new([text("auto_gave_up")]),
                        )
                        .await?
                        .is_none(),
                )
            } else {
                first_1
            }
        })
    })
}

/// `persistence.authority.subagents:parent_superseded_note`
fn parent_superseded_note(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tip_end_reason = locals.take("tip_end_reason");
        let tip_exists = locals.take("tip_exists");
        let is_automatic_end_reason = world
            .look_up("persistence.conversation.sessions:is_automatic_end_reason")
            .await?;
        if !world.is_true(&tip_exists).await? {
            return Ok(text("its parent session no longer exists"));
        }
        if !world.is_true(&tip_end_reason).await?
            || world
                .is_true(
                    &world
                        .call(
                            &is_automatic_end_reason,
                            "__call__",
                            Args::new([tip_end_reason.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("its parent session ended (");
            shown_1 += &shown(world, &tip_end_reason, ' ', "").await?;
            shown_1.push_str(")");
            Val::from(shown_1)
        })
    })
}

/// `persistence.authority.subagents:SubagentLedger.get_subagent`
fn subagent_ledger_get_subagent(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.list_inflight_subagents`
fn subagent_ledger_list_inflight_subagents(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.list_continuable_subagents`
fn subagent_ledger_list_continuable_subagents(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.list_pinned_subagents`
fn subagent_ledger_list_pinned_subagents(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.list_auto_resume_candidates`
fn subagent_ledger_list_auto_resume_candidates(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.has_owed_subagents`
fn subagent_ledger_has_owed_subagents(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.list_waiting_subagents`
fn subagent_ledger_list_waiting_subagents(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.subagent_parent_superseded`
fn subagent_ledger_subagent_parent_superseded(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.get_delegation_route`
fn subagent_ledger_get_delegation_route(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.put_subagent`
fn subagent_ledger_put_subagent(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.start_auto_resumed_run`
fn subagent_ledger_start_auto_resumed_run(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.checkpoint_subagent`
fn subagent_ledger_checkpoint_subagent(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.mark_subagents_gateway_shutdown`
fn subagent_ledger_mark_subagents_gateway_shutdown(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.apply_subagent_limits`
fn subagent_ledger_apply_subagent_limits(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.claim_subagent`
fn subagent_ledger_claim_subagent(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.hand_back_subagent`
fn subagent_ledger_hand_back_subagent(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.note_subagent`
fn subagent_ledger_note_subagent(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.cancel_expired_subagent`
fn subagent_ledger_cancel_expired_subagent(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.cancel_manual_subagent_claim`
fn subagent_ledger_cancel_manual_subagent_claim(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.claim_auto_resume`
fn subagent_ledger_claim_auto_resume(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.confirm_auto_start`
fn subagent_ledger_confirm_auto_start(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.settle_auto_refusal`
fn subagent_ledger_settle_auto_refusal(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.give_up_auto_resume`
fn subagent_ledger_give_up_auto_resume(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.supersede_subagents_for_session`
fn subagent_ledger_supersede_subagents_for_session(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `persistence.authority.subagents:SubagentLedger.dismiss_subagent`
fn subagent_ledger_dismiss_subagent(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.authority.subagents:SubagentRecord.owed",
        subagent_record_owed
    ),
    code!(
        "persistence.authority.subagents:parent_superseded_note",
        parent_superseded_note
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.get_subagent",
        subagent_ledger_get_subagent
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.list_inflight_subagents",
        subagent_ledger_list_inflight_subagents
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.list_continuable_subagents",
        subagent_ledger_list_continuable_subagents
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.list_pinned_subagents",
        subagent_ledger_list_pinned_subagents
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.list_auto_resume_candidates",
        subagent_ledger_list_auto_resume_candidates
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.has_owed_subagents",
        subagent_ledger_has_owed_subagents
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.list_waiting_subagents",
        subagent_ledger_list_waiting_subagents
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.subagent_parent_superseded",
        subagent_ledger_subagent_parent_superseded
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.get_delegation_route",
        subagent_ledger_get_delegation_route
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.put_subagent",
        subagent_ledger_put_subagent
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.start_auto_resumed_run",
        subagent_ledger_start_auto_resumed_run
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.checkpoint_subagent",
        subagent_ledger_checkpoint_subagent
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.mark_subagents_gateway_shutdown",
        subagent_ledger_mark_subagents_gateway_shutdown
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.apply_subagent_limits",
        subagent_ledger_apply_subagent_limits
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.claim_subagent",
        subagent_ledger_claim_subagent
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.hand_back_subagent",
        subagent_ledger_hand_back_subagent
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.note_subagent",
        subagent_ledger_note_subagent
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.cancel_expired_subagent",
        subagent_ledger_cancel_expired_subagent
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.cancel_manual_subagent_claim",
        subagent_ledger_cancel_manual_subagent_claim
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.claim_auto_resume",
        subagent_ledger_claim_auto_resume
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.confirm_auto_start",
        subagent_ledger_confirm_auto_start
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.settle_auto_refusal",
        subagent_ledger_settle_auto_refusal
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.give_up_auto_resume",
        subagent_ledger_give_up_auto_resume
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.supersede_subagents_for_session",
        subagent_ledger_supersede_subagents_for_session
    ),
    code!(
        "persistence.authority.subagents:SubagentLedger.dismiss_subagent",
        subagent_ledger_dismiss_subagent
    ),
];
