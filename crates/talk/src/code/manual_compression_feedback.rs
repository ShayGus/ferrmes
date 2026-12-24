//! `agent.manual_compression_feedback` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.manual_compression_feedback:describe_compression_lock_skip`
fn describe_compression_lock_skip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_signal = locals.take("lock_signal");
        if world
            .is_instance(&lock_signal, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(&world.call(&lock_signal, "strip", Args::default()).await?)
                .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("⏳ Compression already in progress for this session (holder: ");
                shown_1 += &shown(world, &lock_signal, ' ', "").await?;
                shown_1.push_str("). Please wait for it to finish.");
                Val::from(shown_1)
            });
        }
        Ok(text(
            "⏳ Compression skipped: could not acquire this session's compression lock. Another compression may still be running, or the lock check failed — try again shortly.",
        ))
    })
}

/// `agent.manual_compression_feedback:summary_blocked_by_data_policy`
fn summary_blocked_by_data_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let failure_reason = locals.take("failure_reason");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&failure_reason, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(contains(world, &failure_reason, &text("data_policy_denied")).await?)
            } else {
                first_1
            }
        })
    })
}

/// `agent.manual_compression_feedback:compression_aborted_warning`
fn compression_aborted_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let summary_error = locals.take("summary_error");
        if world
            .is_true(
                &call(
                    world,
                    "agent.manual_compression_feedback:summary_blocked_by_data_policy",
                    Args::new([summary_error.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("⚠ Compression skipped. ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("agent.manual_compression_feedback:DATA_POLICY_COMPRESSION_NOTE")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" No messages were dropped.");
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("⚠ Compression aborted: ");
            shown_2 += &shown(
                world,
                &{
                    let first_3 = summary_error.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("unknown error")
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(". No messages were dropped — conversation continues unchanged. Run /compress to retry, or /new to start a fresh session.");
            Val::from(shown_2)
        })
    })
}

/// `agent.manual_compression_feedback:summarize_manual_compression`
fn summarize_manual_compression(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let before_messages = locals.take("before_messages");
        let after_messages = locals.take("after_messages");
        let before_tokens = locals.take("before_tokens");
        let after_tokens = locals.take("after_tokens");
        let compression_state = locals.shared("compression_state");
        let before_count =
            call(world, "builtins:len", Args::new([before_messages.clone()])).await?;
        let after_count = call(world, "builtins:len", Args::new([after_messages.clone()])).await?;
        let noop = Val::Bool(
            equal(
                world,
                &call(world, "builtins:list", Args::new([after_messages.clone()])).await?,
                &call(world, "builtins:list", Args::new([before_messages.clone()])).await?,
            )
            .await?,
        );
        let flag = world.closure(
            "agent.manual_compression_feedback:summarize_manual_compression.<locals>.flag",
            &[],
            summarize_manual_compression_flag,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[("compression_state", &compression_state)],
        );
        let aborted = world
            .call(
                &flag,
                "__call__",
                Args::new([text("_last_compress_aborted")]),
            )
            .await?;
        let refused_would_grow = world
            .call(
                &flag,
                "__call__",
                Args::new([text("_last_compress_refused_would_grow")]),
            )
            .await?;
        let fallback_used = world
            .call(
                &flag,
                "__call__",
                Args::new([text("_last_summary_fallback_used")]),
            )
            .await?;
        let mut failure_reason = call(
            world,
            "builtins:getattr",
            Args::new([
                compression_state.get(),
                text("_last_summary_error"),
                Val::None,
            ]),
        )
        .await?;
        if !(world
            .is_instance(&failure_reason, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(&failure_reason, "strip", Args::default())
                        .await?,
                )
                .await?)
        {
            failure_reason = Val::None;
        }
        let blocked_by_data_policy = {
            let first_1 = aborted.clone();
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "agent.manual_compression_feedback:summary_blocked_by_data_policy",
                    Args::new([failure_reason.clone()]),
                )
                .await?
            } else {
                first_1
            }
        };
        let mut note = Val::None;
        let mut headline = Val::None;
        if world.is_true(&refused_would_grow).await? {
            headline = {
                let mut shown_2 = String::new();
                shown_2.push_str("Compression refused (summary would grow the conversation): ");
                shown_2 += &shown(world, &before_count, ' ', "").await?;
                shown_2.push_str(" messages preserved");
                Val::from(shown_2)
            };
            note = text(
                "The generated summary was larger than what it would replace; no messages were removed.",
            );
        } else if world.is_true(&blocked_by_data_policy).await? {
            headline = {
                let mut shown_3 = String::new();
                shown_3.push_str("Compression skipped: ");
                shown_3 += &shown(world, &before_count, ' ', "").await?;
                shown_3.push_str(" messages preserved");
                Val::from(shown_3)
            };
            note = world
                .look_up("agent.manual_compression_feedback:DATA_POLICY_COMPRESSION_NOTE")
                .await?;
            failure_reason = Val::None;
        } else if world.is_true(&aborted).await? {
            headline = {
                let mut shown_4 = String::new();
                shown_4.push_str("Compression aborted: ");
                shown_4 += &shown(world, &before_count, ' ', "").await?;
                shown_4.push_str(" messages preserved");
                Val::from(shown_4)
            };
            note = text("Summary generation failed; no messages were removed.");
        } else if world.is_true(&fallback_used).await? {
            headline = {
                let mut shown_5 = String::new();
                shown_5.push_str("Compressed with fallback: ");
                shown_5 += &shown(world, &before_count, ' ', "").await?;
                shown_5.push_str(" → ");
                shown_5 += &shown(world, &after_count, ' ', "").await?;
                shown_5.push_str(" messages");
                Val::from(shown_5)
            };
            let mut dropped_count = call(
                world,
                "builtins:getattr",
                Args::new([
                    compression_state.get(),
                    text("_last_summary_dropped_count"),
                    Val::None,
                ]),
            )
            .await?;
            if !(world
                .is_instance(&dropped_count, &world.name("builtins:int")?)
                .await?)
                || world
                    .is_instance(&dropped_count, &world.name("builtins:bool")?)
                    .await?
            {
                dropped_count = call(
                    world,
                    "builtins:max",
                    Args::new([
                        op(world, Op::Sub, &before_count, &after_count).await?,
                        Val::Int(0),
                    ]),
                )
                .await?;
            }
            note = {
                let mut shown_6 = String::new();
                shown_6.push_str(
                    "Summary generation failed; Hermes used limited fallback context and removed ",
                );
                shown_6 += &shown(world, &dropped_count, ' ', "").await?;
                shown_6.push_str(" message(s).");
                Val::from(shown_6)
            };
        } else if world.is_true(&noop).await? {
            headline = {
                let mut shown_7 = String::new();
                shown_7.push_str("No changes from compression: ");
                shown_7 += &shown(world, &before_count, ' ', "").await?;
                shown_7.push_str(" messages");
                Val::from(shown_7)
            };
        } else {
            headline = {
                let mut shown_8 = String::new();
                shown_8.push_str("Compressed: ");
                shown_8 += &shown(world, &before_count, ' ', "").await?;
                shown_8.push_str(" → ");
                shown_8 += &shown(world, &after_count, ' ', "").await?;
                shown_8.push_str(" messages");
                Val::from(shown_8)
            };
            if (ordered(
                world,
                &after_count,
                &before_count,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                && (ordered(
                    world,
                    &after_tokens,
                    &before_tokens,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                note = text(
                    "Note: fewer messages can still raise this estimate when compression rewrites the transcript into denser summaries.",
                );
            }
        }
        let mut token_line = Val::None;
        if (world.is_true(&noop).await? && (equal(world, &after_tokens, &before_tokens).await?))
            || world.is_true(&refused_would_grow).await?
        {
            token_line = {
                let mut shown_9 = String::new();
                shown_9.push_str("Approx request size: ~");
                shown_9 += &shown(world, &before_tokens, ' ', ",").await?;
                shown_9.push_str(" tokens (unchanged)");
                Val::from(shown_9)
            };
        } else {
            token_line = {
                let mut shown_10 = String::new();
                shown_10.push_str("Approx request size: ~");
                shown_10 += &shown(world, &before_tokens, ' ', ",").await?;
                shown_10.push_str(" → ~");
                shown_10 += &shown(world, &after_tokens, ' ', ",").await?;
                shown_10.push_str(" tokens");
                Val::from(shown_10)
            };
        }
        if world.is_true(&failure_reason).await?
            && (world.is_true(&aborted).await? || world.is_true(&fallback_used).await?)
        {
            note = {
                let mut shown_11 = String::new();
                shown_11 += &shown(world, &note, ' ', "").await?;
                shown_11.push_str(" Reason: ");
                shown_11 += &shown(
                    world,
                    &call(
                        world,
                        "agent.manual_compression_feedback:redact_sensitive_text",
                        Args::new([world
                            .call(&failure_reason, "strip", Args::default())
                            .await?])
                        .with("force", Val::Bool(true)),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_11)
            };
        }
        Ok({
            let new_12 = NewDict::default();
            new_12.put(text("noop"), noop.clone());
            new_12.put(text("aborted"), aborted.clone());
            new_12.put(
                text("blocked_by_data_policy"),
                blocked_by_data_policy.clone(),
            );
            new_12.put(text("refused_would_grow"), refused_would_grow.clone());
            new_12.put(text("fallback_used"), fallback_used.clone());
            new_12.put(text("headline"), headline.clone());
            new_12.put(text("token_line"), token_line.clone());
            new_12.put(text("note"), note.clone());
            new_12.done()
        })
    })
}

/// `agent.manual_compression_feedback:summarize_manual_compression.<locals>.flag`
fn summarize_manual_compression_flag(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let compression_state = locals.shared("compression_state");
        Ok(Val::Bool(matches!(
            call(
                world,
                "builtins:getattr",
                Args::new([compression_state.get(), name.clone(), Val::Bool(false)])
            )
            .await?,
            Val::Bool(true)
        )))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.manual_compression_feedback:describe_compression_lock_skip",
        describe_compression_lock_skip
    ),
    code!(
        "agent.manual_compression_feedback:summary_blocked_by_data_policy",
        summary_blocked_by_data_policy
    ),
    code!(
        "agent.manual_compression_feedback:compression_aborted_warning",
        compression_aborted_warning
    ),
    code!(
        "agent.manual_compression_feedback:summarize_manual_compression",
        summarize_manual_compression
    ),
    code!(
        "agent.manual_compression_feedback:summarize_manual_compression.<locals>.flag",
        summarize_manual_compression_flag
    ),
];
