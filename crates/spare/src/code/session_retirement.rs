//! `gateway.session_retirement` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_retirement:_pinned`
fn pinned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let live = locals.take("live");
        let is_history_mount = world
            .look_up("gateway.session_history_mount:is_history_mount")
            .await?;
        let task = world.get(&live, "task").await?;
        Ok({
            let first_17 = Val::Bool(!is_same(
                &world
                    .call(
                        &world.get(&authority, "sessions").await?,
                        "get",
                        Args::new([session_id.clone()]),
                    )
                    .await?,
                &live,
            ));
            if world.is_true(&first_17).await? {
                first_17
            } else {
                {
                    let first_16 = Val::Bool(world.get(&live, "source").await?.is_none());
                    if world.is_true(&first_16).await? {
                        first_16
                    } else {
                        {
                            let first_15 = Val::Bool(
                                !contains(
                                    world,
                                    &world
                                        .look_up("gateway.session_retirement:_RETIRABLE")
                                        .await?,
                                    &world.get(&live, "source.platform").await?,
                                )
                                .await?,
                            );
                            if world.is_true(&first_15).await? {
                                first_15
                            } else {
                                {
                                    let first_14 = world.get(&live, "subscribers").await?;
                                    if world.is_true(&first_14).await? {
                                        first_14
                                    } else {
                                        {
                                            let first_13 =
                                                world.get(&live, "event_stream.observers").await?;
                                            if world.is_true(&first_13).await? {
                                                first_13
                                            } else {
                                                {
                                                    let first_12 =
                                                        world.get(&live, "rescan").await?;
                                                    if world.is_true(&first_12).await? {
                                                        first_12
                                                    } else {
                                                        {
                                                            let first_11 = world
                                                                .get(&live, "settling")
                                                                .await?;
                                                            if world.is_true(&first_11).await? {
                                                                first_11
                                                            } else {
                                                                {
                                                                    let first_10 = world
                                                                        .get(&live, "shown")
                                                                        .await?;
                                                                    if world
                                                                        .is_true(&first_10)
                                                                        .await?
                                                                    {
                                                                        first_10
                                                                    } else {
                                                                        {
                                                                            let first_9 = world
                                                                                .get(
                                                                                    &live,
                                                                                    "detached",
                                                                                )
                                                                                .await?;
                                                                            if world
                                                                                .is_true(&first_9)
                                                                                .await?
                                                                            {
                                                                                first_9
                                                                            } else {
                                                                                {
                                                                                    let first_8 = world.get(&live, "detaching").await?;
                                                                                    if world.is_true(&first_8).await? { first_8 } else { { let first_7 = world.call(&is_history_mount, "__call__", Args::new([live.clone()])).await?;
if world.is_true(&first_7).await? { first_7 } else { { let first_6 = world.call(&world.get(&live, "mutation_lock").await?, "locked", Args::default()).await?;
if world.is_true(&first_6).await? { first_6 } else { { let first_5 = world.call(&world.get(&live, "claim_gate").await?, "locked", Args::default()).await?;
if world.is_true(&first_5).await? { first_5 } else { { let first_4 = Val::Bool(!task.is_none() && !(world.is_true(&world.call(&task, "done", Args::default()).await?).await?) && (!is_same(&task, &call(world, "asyncio:current_task", Args::default()).await?)));
if world.is_true(&first_4).await? { first_4 } else { { let first_3 = Val::Bool(contains(world, &world.get(&authority, "executing").await?, &session_id).await?);
if world.is_true(&first_3).await? { first_3 } else { { let first_2 = Val::Bool(contains(world, &world.get(&authority, "pending_closes").await?, &session_id).await?);
if world.is_true(&first_2).await? { first_2 } else { { let first_1 = Val::Bool(contains(world, &world.get(&authority, "orphan_closes").await?, &session_id).await?);
if world.is_true(&first_1).await? { first_1 } else { call(world, "gateway.session_retirement:_reviewing", Args::new([live.clone()])).await? } } } } } } } } } } } } } } }
                                                                                }
                                                                            }
                                                                        }
                                                                    }
                                                                }
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `gateway.session_retirement:retire_idle`
fn retire_idle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let live = locals.take("live");
        let target = locals.take("target");
        if world
            .is_true(
                &call(
                    world,
                    "gateway.session_retirement:_pinned",
                    Args::new([authority.clone(), session_id.clone(), live.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        let busy = world.look_up("gateway.session_viewer_close:_busy").await?;
        if world
            .is_true(
                &world
                    .call(
                        &busy,
                        "__call__",
                        Args::new([authority.clone(), session_id.clone(), target.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        remove_item(
            world,
            &world.get(&authority, "sessions").await?,
            &session_id,
        )
        .await?;
        world
            .call(
                &world.get(&authority, "launch_sources").await?,
                "pop",
                Args::new([session_id.clone(), Val::None]),
            )
            .await?;
        let new_1 = world.get(&live, "route").await?;
        put_item(
            world,
            &world.get(&authority, "retired_routes").await?,
            &session_id,
            new_1,
        )
        .await?;
        if equal(
            world,
            &world.get(&live, "source.platform").await?,
            &world
                .get(
                    &world.look_up("gateway.session_retirement:Platform").await?,
                    "LOCAL",
                )
                .await?,
        )
        .await?
        {
            world
                .call(
                    &world.get(&authority, "retired_local").await?,
                    "add",
                    Args::new([session_id.clone()]),
                )
                .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_retirement:retire_closed`
fn retire_closed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let live = locals.take("live");
        let target = locals.take("target");
        let idle_stamp = locals.take("idle_stamp");
        world
            .set(&live, "closed_stamp", Val::tuple([idle_stamp.clone()]))
            .await?;
        if !is_same(
            &world.get(&live, "event_stream.execution").await?,
            &idle_stamp,
        ) {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "gateway.session_retirement:retire_idle",
            Args::new([
                authority.clone(),
                session_id.clone(),
                live.clone(),
                target.clone(),
            ]),
        )
        .await
    })
}

/// `gateway.session_retirement:retire_at_idle`
fn retire_at_idle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let live = locals.take("live");
        let platform = if !world.get(&live, "source").await?.is_none() {
            world.get(&live, "source.platform").await?
        } else {
            Val::None
        };
        if equal(
            world,
            &platform,
            &world
                .get(
                    &world.look_up("gateway.session_retirement:Platform").await?,
                    "API_SERVER",
                )
                .await?,
        )
        .await?
        {
            return call(
                world,
                "gateway.session_retirement:retire_idle",
                Args::new([
                    authority.clone(),
                    world.get(&ref_, "session_id").await?,
                    live.clone(),
                    world
                        .call(&authority, "physical_target", Args::new([ref_.clone()]))
                        .await?,
                ]),
            )
            .await;
        }
        let stamp = world.get(&live, "closed_stamp").await?;
        if (equal(
            world,
            &platform,
            &world
                .get(
                    &world.look_up("gateway.session_retirement:Platform").await?,
                    "LOCAL",
                )
                .await?,
        )
        .await?)
            && !stamp.is_none()
            && (is_same(
                &item(world, &stamp, &Val::Int(0)).await?,
                &world.get(&live, "event_stream.execution").await?,
            ))
        {
            let physical_target = world
                .look_up("gateway.session_viewer_close:_physical_target")
                .await?;
            return call(
                world,
                "gateway.session_retirement:retire_idle",
                Args::new([
                    authority.clone(),
                    world.get(&ref_, "session_id").await?,
                    live.clone(),
                    world
                        .call(
                            &physical_target,
                            "__call__",
                            Args::new([authority.clone(), world.get(&ref_, "session_id").await?]),
                        )
                        .await?,
                ]),
            )
            .await;
        }
        Ok(Val::Bool(false))
    })
}

/// `gateway.session_retirement:retire_after_review`
fn retire_after_review(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let live = locals.take("live");
        if (is_same(
            &world
                .call(
                    &world.get(&authority, "sessions").await?,
                    "get",
                    Args::new([world.get(&ref_, "session_id").await?]),
                )
                .await?,
            &live,
        )) && (!world.get(&live, "closed_stamp").await?.is_none())
        {
            call(
                world,
                "gateway.session_retirement:retire_at_idle",
                Args::new([authority.clone(), ref_.clone(), live.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_retirement:touch_restored`
fn touch_restored(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let live = world
            .call(
                &world.get(&authority, "sessions").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        if live.is_none()
            || (!contains(
                world,
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([authority.clone(), text("retired_routes"), Val::tuple([])]),
                )
                .await?,
                &session_id,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let mut loop_ = Val::None;
        let mut done_1 = block(async {
            loop_ = call(world, "asyncio:get_running_loop", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.get(&live, "retire_timer").await?.is_none() {
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("gateway.session_retirement:LISTING_READ")
                                .await?,
                            "get",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::None);
            }
            world
                .call(
                    &world.get(&live, "retire_timer").await?,
                    "cancel",
                    Args::default(),
                )
                .await?;
        }
        world
            .set(
                &live,
                "retire_timer",
                world
                    .call(
                        &loop_,
                        "call_later",
                        Args::new([
                            world
                                .look_up("gateway.session_retirement:RESTORED_IDLE_S")
                                .await?,
                            world
                                .look_up("gateway.session_retirement:_retire_restored")
                                .await?,
                            authority.clone(),
                            session_id.clone(),
                            live.clone(),
                        ]),
                    )
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_retirement:_retire_restored`
fn retire_restored(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let live = locals.take("live");
        world.set(&live, "retire_timer", Val::None).await?;
        if (!is_same(
            &world
                .call(
                    &world.get(&authority, "sessions").await?,
                    "get",
                    Args::new([session_id.clone()]),
                )
                .await?,
            &live,
        )) || world
            .is_true(&world.get(&live, "subscribers").await?)
            .await?
            || (world.get(&live, "source").await?.is_none())
        {
            return Ok(Val::None);
        }
        let sessionref = world.look_up("gateway.session_contract:SessionRef").await?;
        let mut target = Val::None;
        if equal(
            world,
            &world.get(&live, "source.platform").await?,
            &world
                .get(
                    &world.look_up("gateway.session_retirement:Platform").await?,
                    "API_SERVER",
                )
                .await?,
        )
        .await?
        {
            target = world
                .call(
                    &authority,
                    "physical_target",
                    Args::new([world
                        .call(
                            &sessionref,
                            "__call__",
                            Args::new([
                                world.get(&authority, "profile_id").await?,
                                session_id.clone(),
                            ]),
                        )
                        .await?]),
                )
                .await?;
        } else {
            let physical_target = world
                .look_up("gateway.session_viewer_close:_physical_target")
                .await?;
            target = world
                .call(
                    &physical_target,
                    "__call__",
                    Args::new([authority.clone(), session_id.clone()]),
                )
                .await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "gateway.session_retirement:retire_idle",
                    Args::new([
                        authority.clone(),
                        session_id.clone(),
                        live.clone(),
                        target.clone(),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            call(
                world,
                "gateway.session_retirement:touch_restored",
                Args::new([authority.clone(), session_id.clone()]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_retirement:_pinned", pinned),
    code!("gateway.session_retirement:retire_idle", retire_idle),
    code!("gateway.session_retirement:retire_closed", retire_closed),
    code!("gateway.session_retirement:retire_at_idle", retire_at_idle),
    code!(
        "gateway.session_retirement:retire_after_review",
        retire_after_review
    ),
    code!("gateway.session_retirement:touch_restored", touch_restored),
    code!(
        "gateway.session_retirement:_retire_restored",
        retire_restored
    ),
];
