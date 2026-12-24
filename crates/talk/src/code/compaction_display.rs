//! `agent.compaction_display` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.compaction_display:project_compaction_message_for_display`
fn project_compaction_message_for_display(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        if !(world
            .is_instance(&message, &world.name("builtins:dict")?)
            .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "agent.compaction_display:is_compression_continuation_marker",
                        Args::new([message.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.compaction_display:is_compaction_summary_message",
                    Args::new([message.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "agent.compaction_display:shown_without_replay_frame",
                Args::new([
                    message.clone(),
                    world.call(&message, "copy", Args::default()).await?,
                ]),
            )
            .await;
        }
        let mut projected = world
            .call(
                &world
                    .look_up("agent.compaction_display:ContextCompressor")
                    .await?,
                "_strip_context_summary_handoff_message",
                Args::new([message.clone()]),
            )
            .await?;
        if projected.is_none() {
            return Ok(Val::None);
        }
        projected = call(
            world,
            "agent.compaction_display:shown_without_replay_frame",
            Args::new([
                message.clone(),
                world.call(&projected, "copy", Args::default()).await?,
            ]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.compaction_display:_COMPACTION_INTERNAL_FIELDS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            world
                .call(&projected, "pop", Args::new([key.clone(), Val::None]))
                .await?;
        }
        let content_refused_display_kind = world
            .look_up("agent.turn_failure_copy:CONTENT_REFUSED_DISPLAY_KIND")
            .await?;
        if !equal(
            world,
            &world
                .call(&projected, "get", Args::new([text("display_kind")]))
                .await?,
            &content_refused_display_kind,
        )
        .await?
        {
            world
                .call(
                    &projected,
                    "pop",
                    Args::new([text("display_kind"), Val::None]),
                )
                .await?;
        }
        Ok(projected.clone())
    })
}

/// `agent.compaction_display:compaction_summary`
fn compaction_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        if !(world
            .is_true(
                &call(
                    world,
                    "agent.compaction_display:is_compaction_summary_message",
                    Args::new([message.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut text_ = world
            .call(
                &world
                    .look_up("agent.compaction_display:ContextCompressor")
                    .await?,
                "_strip_summary_prefix",
                Args::new([call(
                    world,
                    "agent.compaction_display:flatten_message_text",
                    Args::new([world
                        .call(&message, "get", Args::new([text("content")]))
                        .await?]),
                )
                .await?]),
            )
            .await?;
        let sections = NewDict::default().done();
        let mut end = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("agent.compaction_display:_MODEL_ONLY_SECTIONS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let heading = thing_2;
            let start = world
                .call(&text_, "find", Args::new([heading.clone()]))
                .await?;
            if ordered(world, &start, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                end = world
                    .call(
                        &text_,
                        "find",
                        Args::new([
                            text("\n## "),
                            op(
                                world,
                                Op::Add,
                                &start,
                                &call(world, "builtins:len", Args::new([heading.clone()])).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                put_item(
                    world,
                    &sections,
                    &heading,
                    item(
                        world,
                        &text_,
                        &slice(
                            world,
                            start.clone(),
                            if ordered(world, &end, &Val::Int(0), std::cmp::Ordering::is_ge).await?
                            {
                                end.clone()
                            } else {
                                call(world, "builtins:len", Args::new([text_.clone()])).await?
                            },
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?;
                text_ = op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &text_,
                        &slice(world, Val::None, start.clone(), Val::None).await?,
                    )
                    .await?,
                    &if ordered(world, &end, &Val::Int(0), std::cmp::Ordering::is_ge).await? {
                        item(
                            world,
                            &text_,
                            &slice(
                                world,
                                op(world, Op::Add, &end, &Val::Int(1)).await?,
                                Val::None,
                                Val::None,
                            )
                            .await?,
                        )
                        .await?
                    } else {
                        text("")
                    },
                )
                .await?;
            }
        }
        let counts = world
            .call(
                &world
                    .look_up("agent.compaction_display:_COMPACTED_COUNT")
                    .await?,
                "findall",
                Args::new([world
                    .call(
                        &sections,
                        "get",
                        Args::new([
                            world
                                .look_up("agent.compaction_display:_LEAN_RECOVERY_HEADING")
                                .await?,
                            text_.clone(),
                        ]),
                    )
                    .await?]),
            )
            .await?;
        text_ = world
            .call(
                &text("\n"),
                "join",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &world.call(&text_, "splitlines", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let line = thing_5;
                        if !(!equal(
                            world,
                            &world.call(&line, "strip", Args::default()).await?,
                            &world
                                .look_up("agent.compaction_display:_HISTORICAL_ONLY_LINE")
                                .await?,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_3.push(line.clone());
                    }
                    all_3
                })]),
            )
            .await?;
        Ok({
            let new_6 = NewDict::default();
            new_6.put(
                text("summary"),
                world
                    .call(
                        &call(
                            world,
                            "re:sub",
                            Args::new([text("\\n{3,}"), text("\n\n"), text_.clone()]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            );
            new_6.put(
                text("compacted_messages"),
                if world.is_true(&counts).await? {
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &counts, &Val::Int(-1)).await?]),
                    )
                    .await?
                } else {
                    Val::None
                },
            );
            new_6.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.compaction_display:project_compaction_message_for_display",
        project_compaction_message_for_display
    ),
    code!(
        "agent.compaction_display:compaction_summary",
        compaction_summary
    ),
];
