//! `persistence.sqlite._state.guard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._state.guard:_real_platform_state_root`
fn real_platform_state_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let home = call(
                world,
                "persistence.sqlite._state.guard:Path",
                Args::new([call(world, "posixpath:expanduser", Args::new([text("~")])).await?]),
            )
            .await?;
            let mut root = Val::None;
            if equal(world, &world.look_up("sys:platform").await?, &text("win32")).await? {
                let base = world
                    .call(
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([text("LOCALAPPDATA"), text("")]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                root = if world.is_true(&base).await? {
                    op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "persistence.sqlite._state.guard:Path",
                            Args::new([base.clone()]),
                        )
                        .await?,
                        &text("hermes"),
                    )
                    .await?
                } else {
                    op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Div,
                            &op(world, Op::Div, &home, &text("AppData")).await?,
                            &text("Local"),
                        )
                        .await?,
                        &text("hermes"),
                    )
                    .await?
                };
            } else {
                root = op(world, Op::Div, &home, &text(".hermes")).await?;
            }
            return Ok(Flow::Return(
                world.call(&root, "resolve", Args::default()).await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.guard:_running_under_pytest`
fn running_under_pytest(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(world, "builtins:bool", Args::new([{ let first_2 = call(world, "os:environ.get", Args::new([text("PYTEST_CURRENT_TEST")])).await?;
if world.is_true(&first_2).await? { first_2 } else { { let first_1 = call(world, "os:environ.get", Args::new([text("PYTEST_VERSION")])).await?;
if world.is_true(&first_1).await? { first_1 } else { call(world, "os:environ.get", Args::new([world.look_up("persistence.sqlite._state.guard:_TEST_ISOLATION_MARKER_ENV").await?])).await? } } } }])).await
    })
}

/// `persistence.sqlite._state.guard:_process_looks_like_pytest`
fn process_looks_like_pytest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let proc = locals.take("proc");
        let mut cmdline = Val::None;
        let mut done_1 = block(async {
            cmdline = {
                let first_2 = world.call(&proc, "cmdline", Args::default()).await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    list(vec![])
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let names = list(vec![]);
        let mut each_4 = Each::of(world, &cmdline).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let arg = thing_5;
            let mut done_6 = block(async {
                world
                    .call(
                        &names,
                        "append",
                        Args::new([world
                            .call(
                                &item(
                                    world,
                                    &world
                                        .call(
                                            &world
                                                .call(
                                                    &world
                                                        .call(
                                                            &world
                                                                .call(
                                                                    &call(
                                                                        world,
                                                                        "builtins:str",
                                                                        Args::new([arg.clone()]),
                                                                    )
                                                                    .await?,
                                                                    "strip",
                                                                    Args::new([text("\"")]),
                                                                )
                                                                .await?,
                                                            "strip",
                                                            Args::new([text("'")]),
                                                        )
                                                        .await?,
                                                    "replace",
                                                    Args::new([text("\\"), text("/")]),
                                                )
                                                .await?,
                                            "rsplit",
                                            Args::new([text("/"), Val::Int(1)]),
                                        )
                                        .await?,
                                    &Val::Int(-1),
                                )
                                .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_6 = block(async {
                        world.call(&names, "append", Args::new([text("")])).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_6?;
        }
        if {
            let mut found_8 = false;
            let mut each_10 = Each::of(world, &names).await?;
            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                let name = thing_11;
                if contains(
                    world,
                    &world
                        .look_up("persistence.sqlite._state.guard:_PYTEST_LAUNCHER_NAMES")
                        .await?,
                    &name,
                )
                .await?
                {
                    found_8 = true;
                    break 'search_9;
                }
            }
            found_8
        } {
            return Ok(Val::Bool(true));
        }
        if !world.is_true(&names).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &item(world, &names, &Val::Int(0)).await?,
                            "startswith",
                            Args::new([text("python")]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let script = {
            let mut found_12 = None;
            let mut each_14 = Each::of(
                world,
                &item(
                    world,
                    &names,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
            'search_13: while let Some(thing_15) = each_14.next(world).await? {
                let name = thing_15;
                if !(!(world
                    .is_true(
                        &world
                            .call(&name, "startswith", Args::new([text("-")]))
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                found_12 = Some(name.clone());
                break 'search_13;
            }
            match found_12 {
                Some(found_12) => found_12,
                None => text(""),
            }
        };
        Ok(Val::Bool(
            equal(
                world,
                &script,
                &world
                    .look_up("persistence.sqlite._state.guard:_TEST_RUNNER_SCRIPT")
                    .await?,
            )
            .await?,
        ))
    })
}

/// `persistence.sqlite._state.guard:_has_pytest_ancestor`
fn has_pytest_ancestor(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !&world
            .look_up("persistence.sqlite._state.guard:_PYTEST_ANCESTOR")
            .await?
            .is_none()
        {
            return world
                .look_up("persistence.sqlite._state.guard:_PYTEST_ANCESTOR")
                .await;
        }
        let mut found = Val::Bool(false);
        if !&world
            .look_up("persistence.sqlite._state.guard:psutil")
            .await?
            .is_none()
        {
            let mut done_1 = block(async {
                found = Val::Bool({
                    let mut found_2 = false;
                    let mut each_4 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &world
                                            .look_up("persistence.sqlite._state.guard:psutil")
                                            .await?,
                                        "Process",
                                        Args::default(),
                                    )
                                    .await?,
                                "parents",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?;
                    'search_3: while let Some(thing_5) = each_4.next(world).await? {
                        let p = thing_5;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "persistence.sqlite._state.guard:_process_looks_like_pytest",
                                    Args::new([p.clone()]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            found_2 = true;
                            break 'search_3;
                        }
                    }
                    found_2
                });
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_1 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        found = Val::Bool(false);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        put_global(
            world,
            "persistence.sqlite._state.guard",
            "_PYTEST_ANCESTOR",
            found.clone(),
        )
        .await?;
        Ok(found.clone())
    })
}

/// `persistence.sqlite._state.guard:_in_test_context`
fn in_test_context(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_1 = call(
                world,
                "persistence.sqlite._state.guard:_running_under_pytest",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "persistence.sqlite._state.guard:_has_pytest_ancestor",
                    Args::default(),
                )
                .await?
            }
        })
    })
}

/// `persistence.sqlite._state.guard:_is_production_state_db`
fn is_production_state_db(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.take("resolved");
        let root = locals.take("root");
        if equal(world, &world.get(&resolved, "parent").await?, &root).await? {
            return Ok(Val::Bool(true));
        }
        let mut parts = Val::None;
        let mut done_1 = block(async {
            parts = world
                .get(
                    &world
                        .call(&resolved, "relative_to", Args::new([root.clone()]))
                        .await?,
                    "parts",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(
            (equal(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(3),
            )
            .await?)
                && (equal(
                    world,
                    &item(world, &parts, &Val::Int(0)).await?,
                    &text("profiles"),
                )
                .await?),
        ))
    })
}

/// `persistence.sqlite._state.guard:_register_test_instance`
fn register_test_instance(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([world
                        .look_up("persistence.sqlite._state.guard:_TEST_ISOLATION_MARKER_ENV")
                        .await?]),
                )
                .await?,
            )
            .await?
        {
            let mut done_1 = block(async {
                world
                    .call(
                        &world
                            .look_up("persistence.sqlite._state.guard:_test_instance_registry")
                            .await?,
                        "add",
                        Args::new([db.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_1?;
        }
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.guard:_set_last_init_error`
fn set_last_init_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let msg = locals.take("msg");
        let scope_1 = world
            .look_up("persistence.sqlite._state.guard:_last_init_error_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            put_global(
                world,
                "persistence.sqlite._state.guard",
                "_last_init_error",
                msg.clone(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `persistence.sqlite._state.guard:get_last_init_error`
fn get_last_init_error(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("persistence.sqlite._state.guard:_last_init_error")
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._state.guard:_real_platform_state_root",
        real_platform_state_root
    ),
    code!(
        "persistence.sqlite._state.guard:_running_under_pytest",
        running_under_pytest
    ),
    code!(
        "persistence.sqlite._state.guard:_process_looks_like_pytest",
        process_looks_like_pytest
    ),
    code!(
        "persistence.sqlite._state.guard:_has_pytest_ancestor",
        has_pytest_ancestor
    ),
    code!(
        "persistence.sqlite._state.guard:_in_test_context",
        in_test_context
    ),
    code!(
        "persistence.sqlite._state.guard:_is_production_state_db",
        is_production_state_db
    ),
    code!(
        "persistence.sqlite._state.guard:_register_test_instance",
        register_test_instance
    ),
    code!(
        "persistence.sqlite._state.guard:_set_last_init_error",
        set_last_init_error
    ),
    code!(
        "persistence.sqlite._state.guard:get_last_init_error",
        get_last_init_error
    ),
];
