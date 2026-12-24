//! `cron.cancellation` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.cancellation:_cancels_dir`
fn cancels_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(
                        &call(world, "cron.cancellation:get_hermes_home", Args::default()).await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &text("cron"),
            )
            .await?,
            &text("cancels"),
        )
        .await
    })
}

/// `cron.cancellation:_marker_path`
fn marker_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut execution_id = locals.take("execution_id");
        execution_id = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = execution_id.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&execution_id).await?
            || (contains(world, &execution_id, &text("/")).await?)
            || (contains(world, &execution_id, &text("\\")).await?)
            || (contains(
                world,
                &set(world, vec![text("."), text("..")]).await?,
                &execution_id,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("Not a usable execution id: ");
                        shown_2 += &shown(world, &execution_id, 'r', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        op(
            world,
            Op::Div,
            &call(world, "cron.cancellation:_cancels_dir", Args::default()).await?,
            &{
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &execution_id, ' ', "").await?;
                shown_3.push_str(".cancel");
                Val::from(shown_3)
            },
        )
        .await
    })
}

/// `cron.cancellation:_prune_stale_markers`
fn prune_stale_markers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = locals.take("now");
        let cutoff = op(
            world,
            Op::Sub,
            &if !now.is_none() {
                now.clone()
            } else {
                call(world, "time:time", Args::default()).await?
            },
            &world
                .look_up("cron.cancellation:_MARKER_TTL_SECONDS")
                .await?,
        )
        .await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &call(world, "cron.cancellation:_cancels_dir", Args::default()).await?,
                        "iterdir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let entry = thing_4;
                let scope_5 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_5).await?;
                let done_6 = block(async {
                    if ordered(
                        world,
                        &world
                            .get(
                                &world.call(&entry, "stat", Args::default()).await?,
                                "st_mtime",
                            )
                            .await?,
                        &cutoff,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?
                    {
                        world.call(&entry, "unlink", Args::default()).await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_5, done_6).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `cron.cancellation:_publish_first`
fn publish_first(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let body = locals.take("body");
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "tempfile:mkstemp",
                Args::default()
                    .with("dir", world.get(&path, "parent").await?)
                    .with("prefix", {
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &world.get(&path, "name").await?, ' ', "").await?;
                        shown_1.push_str(".");
                        Val::from(shown_1)
                    })
                    .with("suffix", text(".tmp")),
            )
            .await?,
        )
        .await?;
        let fd = part_2;
        let tmp = part_3;
        let mut handle = Val::None;
        let mut linked = Val::None;
        let mut done_4 = block(async {
            let scope_5 = call(world, "os:fdopen", Args::new([fd.clone(), text("wb")])).await?;
            let entered_7 = enter(world, &scope_5).await?;
            let done_6 = block(async {
                handle = entered_7;
                world
                    .call(&handle, "write", Args::new([body.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_5, done_6).await?;
            let scope_8 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:FileExistsError")?]),
            )
            .await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                call(world, "os:link", Args::new([tmp.clone(), path.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_8, done_9).await?;
            linked = Val::Bool(true);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_4 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:AttributeError")?,
                ]),
            )
            .await?
            {
                done_4 = block(async {
                    linked = Val::Bool(false);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        block(async {
            let scope_12 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:OSError")?]),
            )
            .await?;
            enter(world, &scope_12).await?;
            let done_13 = block(async {
                call(world, "os:unlink", Args::new([tmp.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_12, done_13).await?;
            Ok(Flow::Next)
        })
        .await?;
        done_4?;
        if !world.is_true(&linked).await? {
            let scope_14 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:FileExistsError")?]),
            )
            .await?;
            enter(world, &scope_14).await?;
            let done_15 = block(async {
                let scope_16 = call(
                    world,
                    "builtins:open",
                    Args::new([path.clone(), text("xb")]),
                )
                .await?;
                let entered_18 = enter(world, &scope_16).await?;
                let done_17 = block(async {
                    handle = entered_18;
                    world
                        .call(&handle, "write", Args::new([body.clone()]))
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_16, done_17).await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_14, done_15).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.cancellation:CancelRequest.set`
fn cancel_request_set(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "builtins:NotImplementedError",
                Args::new([text(
                    "a cancel request is set by the requesting process, not the run",
                )]),
            )
            .await?,
        )
        .await);
    })
}

/// `cron.cancellation:run_job_unless_cancelled`
fn run_job_unless_cancelled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run_job = locals.take("run_job");
        let job = locals.take("job");
        let run_kwargs = locals.take("run_kwargs");
        let teardown = locals.take("teardown");
        let fence = locals.take("fence");
        let execution_id = locals.take("execution_id");
        let fire_owner = locals.take("fire_owner");
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = world
                .call(
                    &run_job,
                    "__call__",
                    Args::new([job.clone()])
                        .all_named(&run_kwargs, world)
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:BaseException")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world.call(&teardown, "__call__", Args::default()).await?;
                    if !(world
                        .is_instance(&exc, &world.name("builtins:Exception")?)
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(&fence, "operator_cancelled", Args::default())
                                    .await?,
                            )
                            .await?)
                    {
                        return Err(error_2.clone());
                    }
                    call(
                        world,
                        "cron.cancellation:finish_cancelled_run",
                        Args::new([job.clone(), execution_id.clone(), fire_owner.clone()]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_true(
                &world
                    .call(&fence, "operator_cancelled", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(result.clone());
        }
        world.call(&teardown, "__call__", Args::default()).await?;
        call(
            world,
            "cron.cancellation:finish_cancelled_run",
            Args::new([job.clone(), execution_id.clone(), fire_owner.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.cancellation:_cancels_dir", cancels_dir),
    code!("cron.cancellation:_marker_path", marker_path),
    code!(
        "cron.cancellation:_prune_stale_markers",
        prune_stale_markers
    ),
    code!("cron.cancellation:_publish_first", publish_first),
    code!("cron.cancellation:CancelRequest.set", cancel_request_set),
    code!(
        "cron.cancellation:run_job_unless_cancelled",
        run_job_unless_cancelled
    ),
];
