//! `agent.session_activity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.session_activity:is_terminal_compression_provenance`
fn is_terminal_compression_provenance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provenance = locals.take("provenance");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("agent.session_activity:TERMINAL_COMPRESSION_PROVENANCES")
                    .await?,
                &call(
                    world,
                    "agent.session_activity:normalize_activity_provenance",
                    Args::new([provenance.clone()]),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `agent.session_activity:bound_activity_description`
fn bound_activity_description(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let description = locals.take("description");
        let text_ = world
            .call(
                &{
                    let first_1 = description.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        Ok(
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([text_.clone()])).await?,
                &world
                    .look_up("agent.session_activity:ACTIVITY_DESCRIPTION_MAX")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                text_.clone()
            } else {
                op(
                    world,
                    Op::Add,
                    &item(
                        world,
                        &text_,
                        &slice(
                            world,
                            Val::None,
                            op(
                                world,
                                Op::Sub,
                                &world
                                    .look_up("agent.session_activity:ACTIVITY_DESCRIPTION_MAX")
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    &text("…"),
                )
                .await?
            },
        )
    })
}

/// `agent.session_activity:normalize_activity_provenance`
fn normalize_activity_provenance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provenance = locals.take("provenance");
        if world
            .is_instance(
                &provenance,
                &world
                    .look_up("agent.session_activity:ActivityProvenance")
                    .await?,
            )
            .await?
        {
            return Ok(provenance.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "agent.session_activity:ActivityProvenance",
                    Args::new([world
                        .call(
                            &{
                                let first_2 = provenance.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world
                            .get(
                                &world
                                    .look_up("agent.session_activity:ActivityProvenance")
                                    .await?,
                                "UNKNOWN",
                            )
                            .await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.session_activity:reset_session_activity_persist_window`
fn reset_session_activity_persist_window(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let scope_1 = call(
            world,
            "agent.session_activity:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .set(
                    &agent,
                    "_session_activity_last_persist_mono",
                    Val::Float(0.0),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.session_activity:build_activity_snapshot`
fn build_activity_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let last_activity_at = locals.take("last_activity_at");
        let last_activity_description = locals.take("last_activity_description");
        let last_activity_provenance = locals.take("last_activity_provenance");
        let now = locals.take("now");
        let extra = locals.take("extra");
        let when = if !last_activity_at.is_none() {
            call(
                world,
                "builtins:float",
                Args::new([last_activity_at.clone()]),
            )
            .await?
        } else {
            Val::None
        };
        let clock = call(
            world,
            "builtins:float",
            Args::new([if !now.is_none() {
                now.clone()
            } else {
                call(world, "time:time", Args::default()).await?
            }]),
        )
        .await?;
        let desc = call(
            world,
            "agent.session_activity:bound_activity_description",
            Args::new([last_activity_description.clone()]),
        )
        .await?;
        let prov = world
            .get(
                &call(
                    world,
                    "agent.session_activity:normalize_activity_provenance",
                    Args::new([last_activity_provenance.clone()]),
                )
                .await?,
                "value",
            )
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("last_activity_at"), when.clone());
            new_1.put(text("last_activity_description"), desc.clone());
            new_1.put(text("last_activity_provenance"), prov.clone());
            new_1.put(
                text("seconds_since_activity"),
                if !when.is_none() {
                    call(
                        world,
                        "builtins:round",
                        Args::new([op(world, Op::Sub, &clock, &when).await?, Val::Int(1)]),
                    )
                    .await?
                } else {
                    Val::None
                },
            );
            new_1.put(text("last_activity_ts"), when.clone());
            new_1.put(text("last_activity_desc"), desc.clone());
            new_1.put(text("description"), desc.clone());
            new_1.put(text("provenance"), prov.clone());
            new_1
                .all(
                    &{
                        let first_2 = extra.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    world,
                )
                .await?;
            new_1.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.session_activity:is_terminal_compression_provenance",
        is_terminal_compression_provenance
    ),
    code!(
        "agent.session_activity:bound_activity_description",
        bound_activity_description
    ),
    code!(
        "agent.session_activity:normalize_activity_provenance",
        normalize_activity_provenance
    ),
    code!(
        "agent.session_activity:reset_session_activity_persist_window",
        reset_session_activity_persist_window
    ),
    code!(
        "agent.session_activity:build_activity_snapshot",
        build_activity_snapshot
    ),
];
