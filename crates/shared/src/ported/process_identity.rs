//! `process_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `process_identity:_resolve_local_pid_namespace`
fn resolve_local_pid_namespace(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !equal(world, &world.look_up("sys:platform").await?, &text("linux")).await? {
            return world.look_up("process_identity:_UNSUPPORTED").await;
        }
        let mut link = Val::None;
        let mut done_1 = block(async {
            link = call(world, "os:readlink", Args::new([text("/proc/self/ns/pid")])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "process_identity:LocalPidNamespace",
                            Args::new([Val::None, Val::Bool(true)]),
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
        let match_ = call(
            world,
            "re:search",
            Args::new([text("\\[(\\d+)\\]"), link.clone()]),
        )
        .await?;
        call(
            world,
            "process_identity:LocalPidNamespace",
            Args::new([
                if world.is_true(&match_).await? {
                    world
                        .call(&match_, "group", Args::new([Val::Int(1)]))
                        .await?
                } else {
                    Val::None
                },
                Val::Bool(true),
            ]),
        )
        .await
    })
}

/// `process_identity:_local_pid_namespace`
fn local_pid_namespace(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .look_up("process_identity:_LOCAL_PID_NS")
            .await?
            .is_none()
        {
            let local = call(
                world,
                "process_identity:_resolve_local_pid_namespace",
                Args::default(),
            )
            .await?;
            if (!world.get(&local, "id").await?.is_none())
                || !(world
                    .is_true(&world.get(&local, "supported").await?)
                    .await?)
            {
                put_global(world, "process_identity", "_LOCAL_PID_NS", local.clone()).await?;
            }
            return Ok(local.clone());
        }
        world.look_up("process_identity:_LOCAL_PID_NS").await
    })
}

/// `process_identity:pid_namespace_id`
fn pid_namespace_id(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .get(
                &call(
                    world,
                    "process_identity:_local_pid_namespace",
                    Args::default(),
                )
                .await?,
                "id",
            )
            .await
    })
}

/// `process_identity:holder_namespace_token`
fn holder_namespace_token(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ns = call(world, "process_identity:pid_namespace_id", Args::default()).await?;
        Ok(if world.is_true(&ns).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(":pidns=");
                shown_1 += &shown(world, &ns, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            text("")
        })
    })
}

/// `process_identity:_recorded_namespace`
fn recorded_namespace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let match_ = world
            .call(
                &world.look_up("process_identity:_PIDNS_TOKEN_RE").await?,
                "search",
                Args::new([{
                    let first_1 = holder.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?
        } else {
            Val::None
        })
    })
}

/// `process_identity:_qualify`
fn qualify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let recorded = locals.take("recorded");
        let unstamped_checkable = locals.take("unstamped_checkable");
        let local = call(
            world,
            "process_identity:_local_pid_namespace",
            Args::default(),
        )
        .await?;
        if !(world
            .is_true(&world.get(&local, "supported").await?)
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        if recorded.is_none() {
            return Ok(unstamped_checkable.clone());
        }
        if world.get(&local, "id").await?.is_none() {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            equal(world, &recorded, &world.get(&local, "id").await?).await?,
        ))
    })
}

/// `process_identity:holder_pid_checkable`
fn holder_pid_checkable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        call(
            world,
            "process_identity:_qualify",
            Args::new([call(
                world,
                "process_identity:_recorded_namespace",
                Args::new([holder.clone()]),
            )
            .await?])
            .with("unstamped_checkable", Val::Bool(false)),
        )
        .await
    })
}

/// `process_identity:persistent_record_pidns_checkable`
fn persistent_record_pidns_checkable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let recorded = locals.take("recorded");
        call(
            world,
            "process_identity:_qualify",
            Args::new([recorded.clone()]).with("unstamped_checkable", Val::Bool(true)),
        )
        .await
    })
}

/// `process_identity:holder_process_is_dead`
fn holder_process_is_dead(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let holder = locals.take("holder");
        let match_ = call(
            world,
            "re:search",
            Args::new([text("(?:^|:)pid=(\\d+)(?::|$)"), {
                let first_1 = holder.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let pid = if world.is_true(&match_).await? {
            call(
                world,
                "builtins:int",
                Args::new([world
                    .call(&match_, "group", Args::new([Val::Int(1)]))
                    .await?]),
            )
            .await?
        } else {
            Val::Int(0)
        };
        if (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || (equal(
                world,
                &pid,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "process_identity:holder_pid_checkable",
                    Args::new([holder.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if !world.look_up("process_identity:psutil").await?.is_none() {
            let mut done_2 = block(async {
                return Ok(Flow::Return(Val::Bool(
                    !(world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("process_identity:psutil").await?,
                                    "pid_exists",
                                    Args::new([pid.clone()]),
                                )
                                .await?,
                        )
                        .await?),
                )));
            })
            .await;
            if let Err(error_3) = &done_2 {
                let error_3 = error_3.clone();
                if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async {
                        return Ok(Flow::Return(Val::Bool(false)));
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_4 = block(async {
            call(world, "os:kill", Args::new([pid.clone(), Val::Int(0)])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ProcessLookupError")?).await? {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            } else if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:OverflowError")?,
                ]),
            )
            .await?
            {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "process_identity:_resolve_local_pid_namespace",
        resolve_local_pid_namespace
    ),
    code!("process_identity:_local_pid_namespace", local_pid_namespace),
    code!("process_identity:pid_namespace_id", pid_namespace_id),
    code!(
        "process_identity:holder_namespace_token",
        holder_namespace_token
    ),
    code!("process_identity:_recorded_namespace", recorded_namespace),
    code!("process_identity:_qualify", qualify),
    code!(
        "process_identity:holder_pid_checkable",
        holder_pid_checkable
    ),
    code!(
        "process_identity:persistent_record_pidns_checkable",
        persistent_record_pidns_checkable
    ),
    code!(
        "process_identity:holder_process_is_dead",
        holder_process_is_dead
    ),
];
