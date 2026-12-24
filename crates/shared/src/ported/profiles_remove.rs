//! `hermes_cli.profiles_remove` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.profiles_remove:delete_incomplete_message`
fn delete_incomplete_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let profile_dir = locals.take("profile_dir");
        let named_profile_delete_incomplete = world
            .look_up("hermes_constants:named_profile_delete_incomplete")
            .await?;
        if profile_dir.is_none()
            || !(world
                .is_true(
                    &world
                        .call(
                            &named_profile_delete_incomplete,
                            "__call__",
                            Args::new([profile_dir.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Deletion of profile '");
            shown_1 += &shown(world, &canon, ' ', "").await?;
            shown_1.push_str("' did not finish: ");
            shown_1 += &shown(world, &profile_dir, ' ', "").await?;
            shown_1.push_str(" still holds its files. Keep it with `hermes profile rename ");
            shown_1 += &shown(world, &canon, ' ', "").await?;
            shown_1.push_str(" <new-name>`, or finish deleting it with `hermes profile delete ");
            shown_1 += &shown(world, &canon, ' ', "").await?;
            shown_1.push_str("`.");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.profiles_remove:unfinished_deletes`
fn unfinished_deletes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let iter_named_profile_dirs = world
            .look_up("hermes_cli.profiles:_iter_named_profile_dirs")
            .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &iter_named_profile_dirs,
                        "__call__",
                        Args::default().with("incomplete_only", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let d = thing_3;
                all_1.push(Val::tuple([world.get(&d, "name").await?, d.clone()]));
            }
            all_1
        }))
    })
}

/// `hermes_cli.profiles_remove:delete_failed_error`
fn delete_failed_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canon = locals.take("canon");
        let profile_dir = locals.take("profile_dir");
        let error = locals.take("error");
        let left = call(
            world,
            "hermes_cli.profiles_remove:delete_incomplete_message",
            Args::new([canon.clone(), profile_dir.clone()]),
        )
        .await?;
        call(
            world,
            "builtins:RuntimeError",
            Args::new([op(
                world,
                Op::Add,
                &{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Could not remove profile directory ");
                    shown_1 += &shown(world, &profile_dir, ' ', "").await?;
                    shown_1.push_str(": ");
                    shown_1 += &shown(world, &error, ' ', "").await?;
                    Val::from(shown_1)
                },
                &if world.is_true(&left).await? {
                    {
                        let mut shown_2 = String::new();
                        shown_2.push_str(". ");
                        shown_2 += &shown(world, &left, ' ', "").await?;
                        Val::from(shown_2)
                    }
                } else {
                    text("")
                },
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.profiles_remove:record_delete_finished`
fn record_delete_finished(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let tombstone_deleted = world.look_up("hermes_constants:TOMBSTONE_DELETED").await?;
        let profile_tombstone_path = world
            .look_up("hermes_constants:profile_tombstone_path")
            .await?;
        let mut done_1 = block(async {
            let fd = call(
                world,
                "os:open",
                Args::new([
                    world
                        .call(
                            &profile_tombstone_path,
                            "__call__",
                            Args::new([profile_dir.clone()]),
                        )
                        .await?,
                    op(
                        world,
                        Op::Or,
                        &world.look_up("os:O_WRONLY").await?,
                        &world.look_up("os:O_TRUNC").await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            let done_2 = block(async {
                call(
                    world,
                    "os:write",
                    Args::new([fd.clone(), tombstone_deleted.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            let end_3 = block(async {
                call(world, "os:close", Args::new([fd.clone()])).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_3 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_2? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                let e = Val::from(error_4.clone());
                done_1 = block(async {
                    call(world, "builtins:print", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("⚠ Could not record the delete of ");
shown_5 += &shown(world, &profile_dir, ' ', "").await?;
shown_5.push_str(" as finished: ");
shown_5 += &shown(world, &e, ' ', "").await?;
shown_5.push_str(". If '");
shown_5 += &shown(world, &world.get(&profile_dir, "name").await?, ' ', "").await?;
shown_5.push_str("' later lists as delete incomplete, finish it with `hermes profile delete ");
shown_5 += &shown(world, &world.get(&profile_dir, "name").await?, ' ', "").await?;
shown_5.push_str("`.");
Val::from(shown_5) }])).await?;
                    Ok(Flow::Next)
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

/// `hermes_cli.profiles_remove:wait_profile_unowned`
fn wait_profile_unowned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let timeout = locals.take("timeout");
        let ownershipconflict = world
            .look_up("gateway.runtime_ownership:OwnershipConflict")
            .await?;
        let exclusive_maintenance = world
            .look_up("gateway.runtime_ownership:exclusive_maintenance")
            .await?;
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &if timeout.is_none() {
                world
                    .look_up("hermes_cli.profiles_remove:OWNER_RELEASE_WAIT_SECONDS")
                    .await?
            } else {
                timeout.clone()
            },
        )
        .await?;
        loop {
            let mut done_1 = block(async {
                let scope_2 = world
                    .call(
                        &exclusive_maintenance,
                        "__call__",
                        Args::new([list(vec![profile_dir.clone()])]),
                    )
                    .await?;
                enter(world, &scope_2).await?;
                let done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
                match leave(world, &scope_2, done_3).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_1 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &ownershipconflict).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_1 = block(async {
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.profiles_remove:_lock_unheld_read_only",
                                    Args::new([op(
                                        world,
                                        Op::Div,
                                        &profile_dir,
                                        &text("gateway.lock"),
                                    )
                                    .await?]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            return Ok(Flow::Return(Val::Bool(true)));
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => continue,
            }
            if ordered(
                world,
                &call(world, "time:monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
            call(world, "time:sleep", Args::new([Val::Float(0.25)])).await?;
        }
    })
}

/// `hermes_cli.profiles_remove:_lock_unheld_read_only`
fn lock_unheld_read_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return Ok(Val::Bool(false));
        }
        let fcntl = world.look_up("fcntl").await?;
        let mut fd = Val::None;
        let mut done_1 = block(async {
            fd = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
                    op(
                        world,
                        Op::Or,
                        &op(
                            world,
                            Op::Or,
                            &world.look_up("os:O_RDONLY").await?,
                            &call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    world.look_up("os").await?,
                                    text("O_NOFOLLOW"),
                                    Val::Int(0),
                                ]),
                            )
                            .await?,
                        )
                        .await?,
                        &world.look_up("os:O_NONBLOCK").await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            world
                .call(
                    &fcntl,
                    "flock",
                    Args::new([
                        fd.clone(),
                        op(
                            world,
                            Op::Or,
                            &world.get(&fcntl, "LOCK_EX").await?,
                            &world.get(&fcntl, "LOCK_NB").await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        let end_5 = block(async {
            call(world, "os:close", Args::new([fd.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles_remove:_rmtree_make_writable`
fn rmtree_make_writable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let func = locals.take("func");
        let path = locals.take("path");
        let mut exc = locals.take("exc");
        if world
            .is_instance(&exc, &world.name("builtins:tuple")?)
            .await?
        {
            exc = item(world, &exc, &Val::Int(1)).await?;
        }
        if !(world
            .is_instance(&exc, &world.name("builtins:PermissionError")?)
            .await?)
        {
            return Err(raised(world, &exc).await);
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                path.clone(),
                call(world, "posixpath:dirname", Args::new([path.clone()])).await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let target = thing_2;
            if world.is_true(&target).await? {
                let scope_3 = call(
                    world,
                    "contextlib:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    call(
                        world,
                        "os:chmod",
                        Args::new([
                            target.clone(),
                            op(
                                world,
                                Op::Or,
                                &world
                                    .get(
                                        &call(world, "os:stat", Args::new([target.clone()]))
                                            .await?,
                                        "st_mode",
                                    )
                                    .await?,
                                &world.look_up("stat:S_IWUSR").await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        world
            .call(&func, "__call__", Args::new([path.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.profiles_remove:_rmtree_with_retry`
fn rmtree_with_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let onexc_handler = locals.take("onexc_handler");
        let attempts = Val::Int(3);
        let mut last_exc = Val::None;
        let mut e = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([attempts.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let attempt = thing_2;
            let mut done_3 = block(async {
                let mut done_4 = block(async {
                    call(
                        world,
                        "shutil:rmtree",
                        Args::new([profile_dir.clone()]).with("onexc", onexc_handler.clone()),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(world, &error_5, &world.name("builtins:TypeError")?).await? {
                        done_4 = block(async {
                            call(
                                world,
                                "shutil:rmtree",
                                Args::new([profile_dir.clone()])
                                    .with("onerror", onexc_handler.clone()),
                            )
                            .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                return Ok(Flow::Return(Val::None));
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                    e = Val::from(error_6.clone());
                    done_3 = block(async {
                        last_exc = e.clone();
                        if !(world
                            .is_true(&world.call(&profile_dir, "exists", Args::default()).await?)
                            .await?)
                        {
                            return Ok(Flow::Return(Val::None));
                        }
                        if ordered(
                            world,
                            &attempt,
                            &op(world, Op::Sub, &attempts, &Val::Int(1)).await?,
                            std::cmp::Ordering::is_lt,
                        )
                        .await?
                        {
                            call(
                                world,
                                "time:sleep",
                                Args::new([op(
                                    world,
                                    Op::Mul,
                                    &Val::Float(0.3),
                                    &op(world, Op::Add, &attempt, &Val::Int(1)).await?,
                                )
                                .await?]),
                            )
                            .await?;
                        }
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        if !last_exc.is_none() {
            return Err(raised(world, &last_exc).await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.profiles_remove:delete_incomplete_message",
        delete_incomplete_message
    ),
    code!(
        "hermes_cli.profiles_remove:unfinished_deletes",
        unfinished_deletes
    ),
    code!(
        "hermes_cli.profiles_remove:delete_failed_error",
        delete_failed_error
    ),
    code!(
        "hermes_cli.profiles_remove:record_delete_finished",
        record_delete_finished
    ),
    code!(
        "hermes_cli.profiles_remove:wait_profile_unowned",
        wait_profile_unowned
    ),
    code!(
        "hermes_cli.profiles_remove:_lock_unheld_read_only",
        lock_unheld_read_only
    ),
    code!(
        "hermes_cli.profiles_remove:_rmtree_make_writable",
        rmtree_make_writable
    ),
    code!(
        "hermes_cli.profiles_remove:_rmtree_with_retry",
        rmtree_with_retry
    ),
];
