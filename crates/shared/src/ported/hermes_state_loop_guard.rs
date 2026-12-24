//! `hermes_state_loop_guard` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_state_loop_guard:_on_event_loop`
fn on_event_loop(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            call(world, "asyncio:get_running_loop", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:RuntimeError")?).await? {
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
        Ok(Val::Bool(true))
    })
}

/// `hermes_state_loop_guard:_caller`
fn caller(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stack = locals.take("stack");
        let project_root_str = world
            .look_up("hermes_cli._startup_fast:project_root_str")
            .await?;
        let here = call(
            world,
            "posixpath:normcase",
            Args::new([world
                .call(&project_root_str, "__call__", Args::default())
                .await?]),
        )
        .await?;
        let backend = call(
            world,
            "posixpath:join",
            Args::new([here.clone(), text("persistence"), text("sqlite")]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:reversed", Args::new([stack.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let frame = thing_2;
            let name = call(
                world,
                "posixpath:basename",
                Args::new([world.get(&frame, "filename").await?]),
            )
            .await?;
            let folder = call(
                world,
                "posixpath:normcase",
                Args::new([call(
                    world,
                    "posixpath:realpath",
                    Args::new([call(
                        world,
                        "posixpath:dirname",
                        Args::new([world.get(&frame, "filename").await?]),
                    )
                    .await?]),
                )
                .await?]),
            )
            .await?;
            if (equal(world, &folder, &here).await?)
                && (world
                    .is_true(
                        &world
                            .call(&name, "startswith", Args::new([text("hermes_state")]))
                            .await?,
                    )
                    .await?
                    || (equal(world, &name, &text("contextlib.py")).await?))
            {
                continue;
            }
            if (equal(world, &folder, &backend).await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &folder,
                                "startswith",
                                Args::new([op(
                                    world,
                                    Op::Add,
                                    &backend,
                                    &world.look_up("os:sep").await?,
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            if equal(world, &name, &text("contextlib.py")).await? {
                continue;
            }
            return Ok(frame.clone());
        }
        item(world, &stack, &Val::Int(-1)).await
    })
}

/// `hermes_state_loop_guard:_check`
fn check(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kind = locals.take("kind");
        let mode = item(
            world,
            &world.look_up("hermes_state_loop_guard:_state").await?,
            &text("mode"),
        )
        .await?;
        if mode.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_state_loop_guard:_on_event_loop",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let stack = item(
            world,
            &call(world, "traceback:extract_stack", Args::default()).await?,
            &slice(world, Val::None, Val::Int(-2), Val::None).await?,
        )
        .await?;
        let caller = call(
            world,
            "hermes_state_loop_guard:_caller",
            Args::new([stack.clone()]),
        )
        .await?;
        let site = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&caller, "filename").await?, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &world.get(&caller, "lineno").await?, ' ', "").await?;
            Val::from(shown_1)
        };
        if equal(world, &mode, &text("raise")).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_state_loop_guard:LoopSessionDBCall",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2.push_str("SessionDB ");
                        shown_2 += &shown(world, &kind, ' ', "").await?;
                        shown_2.push_str(" on the event-loop thread from ");
                        shown_2 += &shown(world, &site, ' ', "").await?;
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        let scope_3 = world.look_up("hermes_state_loop_guard:_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            if equal(world, &mode, &text("record")).await? {
                if ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.look_up("hermes_state_loop_guard:_records").await?]),
                    )
                    .await?,
                    &world.look_up("hermes_state_loop_guard:_RECORD_MAX").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    world
                        .call(
                            &world.look_up("hermes_state_loop_guard:_records").await?,
                            "append",
                            Args::new([{
                                let new_5 = NewDict::default();
                                new_5.put(text("kind"), kind.clone());
                                new_5.put(text("site"), site.clone());
                                new_5.put(text("function"), world.get(&caller, "name").await?);
                                new_5.put(
                                    text("thread"),
                                    world
                                        .get(
                                            &call(
                                                world,
                                                "threading:current_thread",
                                                Args::default(),
                                            )
                                            .await?,
                                            "name",
                                        )
                                        .await?,
                                );
                                new_5.put(text("stack"), stack.clone());
                                new_5.done()
                            }]),
                        )
                        .await?;
                }
                return Ok(Flow::Return(Val::None));
            }
            if contains(
                world,
                &world.look_up("hermes_state_loop_guard:_warned").await?,
                &site,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(
                    &world.look_up("hermes_state_loop_guard:_warned").await?,
                    "add",
                    Args::new([site.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.look_up("hermes_state_loop_guard:logger").await?,
                "warning",
                Args::new([
                    text("SessionDB %s on the event-loop thread from %s (%s):\n%s"),
                    kind.clone(),
                    site.clone(),
                    world.get(&caller, "name").await?,
                    world
                        .call(
                            &text(""),
                            "join",
                            Args::new([call(
                                world,
                                "traceback:format_list",
                                Args::new([item(
                                    world,
                                    &stack,
                                    &slice(world, Val::Int(-12), Val::None, Val::None).await?,
                                )
                                .await?]),
                            )
                            .await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_state_loop_guard:install`
fn install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mode = locals.take("mode");
        if !contains(
            world,
            &world.look_up("hermes_state_loop_guard:_MODES").await?,
            &mode,
        )
        .await?
        {
            world
                .call(
                    &world.look_up("hermes_state_loop_guard:logger").await?,
                    "warning",
                    Args::new([
                        text("%s=%r is not one of %s; guard not installed"),
                        world.look_up("hermes_state_loop_guard:CONFIG_KEY").await?,
                        mode.clone(),
                        world
                            .call(
                                &text("/"),
                                "join",
                                Args::new([world
                                    .look_up("hermes_state_loop_guard:_MODES")
                                    .await?]),
                            )
                            .await?,
                    ]),
                )
                .await?;
            return item(
                world,
                &world.look_up("hermes_state_loop_guard:_state").await?,
                &text("mode"),
            )
            .await;
        }
        let storeholder = world
            .look_up("persistence.sqlite._holder:StoreHolder")
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        storeholder.clone(),
                        text("_loop_guard_installed"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    world.get(&storeholder, "_read_ctx").await?,
                    world.get(&storeholder, "_execute_write").await?,
                ]),
            )
            .await?;
            let read = Shared::of(part_1);
            let write = Shared::of(part_2);
            let read_ctx = world.closure(
                "hermes_state_loop_guard:install.<locals>._read_ctx",
                &[],
                install_read_ctx,
                vec![
                    Param {
                        name: "self",
                        kind: "",
                        default: None,
                    },
                    Param {
                        name: "args",
                        kind: "*",
                        default: None,
                    },
                    Param {
                        name: "kwargs",
                        kind: "**",
                        default: None,
                    },
                ],
                &[("read", &read)],
            );
            let execute_write = world.closure(
                "hermes_state_loop_guard:install.<locals>._execute_write",
                &[],
                install_execute_write,
                vec![
                    Param {
                        name: "self",
                        kind: "",
                        default: None,
                    },
                    Param {
                        name: "args",
                        kind: "*",
                        default: None,
                    },
                    Param {
                        name: "kwargs",
                        kind: "**",
                        default: None,
                    },
                ],
                &[("write", &write)],
            );
            let [part_3, part_4] = unpack(world, &Val::tuple([read.get(), write.get()])).await?;
            world.set(&read_ctx, "__wrapped__", part_3).await?;
            world.set(&execute_write, "__wrapped__", part_4).await?;
            let [part_5, part_6] = unpack(
                world,
                &Val::tuple([read_ctx.clone(), execute_write.clone()]),
            )
            .await?;
            world.set(&storeholder, "_read_ctx", part_5).await?;
            world.set(&storeholder, "_execute_write", part_6).await?;
            world
                .set(&storeholder, "_loop_guard_installed", Val::Bool(true))
                .await?;
        }
        let new_7 = mode.clone();
        put_item(
            world,
            &world.look_up("hermes_state_loop_guard:_state").await?,
            &text("mode"),
            new_7,
        )
        .await?;
        Ok(mode.clone())
    })
}

/// `hermes_state_loop_guard:install.<locals>._read_ctx`
fn install_read_ctx(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let read = locals.shared("read");
        call(
            world,
            "hermes_state_loop_guard:_check",
            Args::new([text("read")]),
        )
        .await?;
        world
            .call(
                &read.get(),
                "__call__",
                Args::new([this.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `hermes_state_loop_guard:install.<locals>._execute_write`
fn install_execute_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let write = locals.shared("write");
        call(
            world,
            "hermes_state_loop_guard:_check",
            Args::new([text("write")]),
        )
        .await?;
        world
            .call(
                &write.get(),
                "__call__",
                Args::new([this.clone()])
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `hermes_state_loop_guard:uninstall`
fn uninstall(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let storeholder = world
            .look_up("persistence.sqlite._holder:StoreHolder")
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        storeholder.clone(),
                        text("_loop_guard_installed"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?
        {
            world
                .set(
                    &storeholder,
                    "_read_ctx",
                    world.get(&storeholder, "_read_ctx.__wrapped__").await?,
                )
                .await?;
            world
                .set(
                    &storeholder,
                    "_execute_write",
                    world
                        .get(&storeholder, "_execute_write.__wrapped__")
                        .await?,
                )
                .await?;
            world
                .set(&storeholder, "_loop_guard_installed", Val::Bool(false))
                .await?;
        }
        let new_1 = Val::None;
        put_item(
            world,
            &world.look_up("hermes_state_loop_guard:_state").await?,
            &text("mode"),
            new_1,
        )
        .await?;
        call(world, "hermes_state_loop_guard:clear", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_state_loop_guard:recorded`
fn recorded(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("hermes_state_loop_guard:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:list",
                    Args::new([world.look_up("hermes_state_loop_guard:_records").await?]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_state_loop_guard:clear`
fn clear(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world.look_up("hermes_state_loop_guard:_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.look_up("hermes_state_loop_guard:_records").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world.look_up("hermes_state_loop_guard:_warned").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `hermes_state_loop_guard:install_from_config`
fn install_from_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let gateway = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&cfg, "get", Args::new([text("gateway")]))
                .await?
        } else {
            Val::None
        };
        let value = if world
            .is_instance(&gateway, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&gateway, "get", Args::new([text("sessiondb_loop_guard")]))
                .await?
        } else {
            Val::None
        };
        let mut mode =
            if !contains(world, &Val::tuple([Val::None, Val::Bool(false)]), &value).await? {
                world
                    .call(
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([value.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            };
        if contains(
            world,
            &Val::tuple([text(""), text("off"), text("false"), text("none")]),
            &mode,
        )
        .await?
        {
            return Ok(Val::None);
        }
        mode = call(
            world,
            "hermes_state_loop_guard:install",
            Args::new([mode.clone()]),
        )
        .await?;
        if !mode.is_none() {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("[gateway] ");
                    shown_1 += &shown(
                        world,
                        &world.look_up("hermes_state_loop_guard:CONFIG_KEY").await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("=");
                    shown_1 += &shown(world, &mode, ' ', "").await?;
                    shown_1.push_str(": SessionDB calls on the event loop are flagged");
                    Val::from(shown_1)
                }])
                .with("file", world.look_up("sys:stderr").await?),
            )
            .await?;
        }
        Ok(mode.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_state_loop_guard:_on_event_loop", on_event_loop),
    code!("hermes_state_loop_guard:_caller", caller),
    code!("hermes_state_loop_guard:_check", check),
    code!("hermes_state_loop_guard:install", install),
    code!(
        "hermes_state_loop_guard:install.<locals>._read_ctx",
        install_read_ctx
    ),
    code!(
        "hermes_state_loop_guard:install.<locals>._execute_write",
        install_execute_write
    ),
    code!("hermes_state_loop_guard:uninstall", uninstall),
    code!("hermes_state_loop_guard:recorded", recorded),
    code!("hermes_state_loop_guard:clear", clear),
    code!(
        "hermes_state_loop_guard:install_from_config",
        install_from_config
    ),
];
