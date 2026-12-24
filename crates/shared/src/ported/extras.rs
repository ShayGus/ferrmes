//! `pm.extras` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.extras:_anchors`
fn anchors(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        let got = world
            .call(
                &world.look_up("pm.extras:ANCHORS").await?,
                "get",
                Args::new([
                    extra.clone(),
                    world
                        .call(&extra, "replace", Args::new([text("-"), text("_")]))
                        .await?,
                ]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&got, &world.name("builtins:tuple")?)
                .await?
            {
                got.clone()
            } else {
                Val::tuple([got.clone()])
            },
        )
    })
}

/// `pm.extras:_importable`
fn importable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let anchor = locals.take("anchor");
        let sys = world.look_up("sys").await?;
        if contains(world, &world.get(&sys, "modules").await?, &anchor).await? {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !call(
                    world,
                    "importlib.util:find_spec",
                    Args::new([anchor.clone()]),
                )
                .await?
                .is_none(),
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ImportError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `pm.extras:available`
fn available(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        if !(world
            .is_true(
                &call(
                    world,
                    "pm.extras:extra_supported",
                    Args::new([extra.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &call(world, "pm.extras:_anchors", Args::new([extra.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let a = thing_4;
                if !(world
                    .is_true(&call(world, "pm.extras:_importable", Args::new([a.clone()])).await?)
                    .await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `pm.extras:_platform_gates`
fn platform_gates(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !world.look_up("pm.extras:_PLATFORM_GATES").await?.is_none() {
            return world.look_up("pm.extras:_PLATFORM_GATES").await;
        }
        let tomllib = world.look_up("tomllib").await?;
        let repo_root = world.look_up("pm.paths:repo_root").await?;
        let mut gates = NewDict::default().done();
        let mut done_1 = block(async {
            let mut data = Val::None;
            let scope_2 = world
                .call(
                    &op(
                        world,
                        Op::Div,
                        &world.call(&repo_root, "__call__", Args::default()).await?,
                        &text("pyproject.toml"),
                    )
                    .await?,
                    "open",
                    Args::new([text("rb")]),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let f = entered_4;
                data = world.call(&tomllib, "load", Args::new([f.clone()])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let table = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &data,
                                    "get",
                                    Args::new([text("tool"), NewDict::default().done()]),
                                )
                                .await?,
                            "get",
                            Args::new([text("hermes"), NewDict::default().done()]),
                        )
                        .await?,
                    "get",
                    Args::new([text("extras-platforms"), NewDict::default().done()]),
                )
                .await?;
            if world
                .is_instance(&table, &world.name("builtins:dict")?)
                .await?
            {
                gates = {
                    let new_5 = NewDict::default();
                    let mut each_6 =
                        Each::of(world, &world.call(&table, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let [part_8, part_9] = unpack(world, &thing_7).await?;
                        let k = part_8;
                        let v = part_9;
                        new_5.put(
                            call(world, "builtins:str", Args::new([k.clone()])).await?,
                            call(world, "builtins:str", Args::new([v.clone()])).await?,
                        );
                    }
                    new_5.done()
                };
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        put_global(world, "pm.extras", "_PLATFORM_GATES", gates.clone()).await?;
        Ok(gates.clone())
    })
}

/// `pm.extras:extra_supported`
fn extra_supported(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        let mut environment = locals.take("environment");
        let importable = locals.take("importable");
        if {
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &call(world, "pm.extras:_anchors", Args::new([extra.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let a = thing_4;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &{
                                    let first_5 = importable.clone();
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        world.look_up("pm.extras:_importable").await?
                                    }
                                },
                                "__call__",
                                Args::new([a.clone()]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::Bool(true));
        }
        let marker = world
            .call(
                &call(world, "pm.extras:_platform_gates", Args::default()).await?,
                "get",
                Args::new([extra.clone()]),
            )
            .await?;
        if marker.is_none() {
            return Ok(Val::Bool(true));
        }
        let os = world.look_up("os").await?;
        let platform = world.look_up("platform").await?;
        let sys = world.look_up("sys").await?;
        if environment.is_none() {
            environment = {
                let new_6 = NewDict::default();
                new_6.put(text("sys_platform"), world.get(&sys, "platform").await?);
                new_6.put(
                    text("platform_system"),
                    world.call(&platform, "system", Args::default()).await?,
                );
                new_6.put(
                    text("platform_machine"),
                    world.call(&platform, "machine", Args::default()).await?,
                );
                new_6.put(text("os_name"), world.get(&os, "name").await?);
                new_6.done()
            };
        }
        let mut marker_2 = Val::None;
        let mut done_7 = block(async {
            marker_2 = world.look_up("packaging.markers:Marker").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_7 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:ImportError")?).await? {
                done_7 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "pm.extras:_evaluate_in_runtime",
                            Args::new([marker.clone(), environment.clone()]),
                        )
                        .await?,
                    ));
                })
                .await;
            }
        }
        match done_7? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_9 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .call(&marker_2, "__call__", Args::new([marker.clone()]))
                                .await?,
                            "evaluate",
                            Args::default().with("environment", environment.clone()),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                done_9 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `pm.extras:_evaluate_in_runtime`
fn evaluate_in_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marker = locals.take("marker");
        let environment = locals.take("environment");
        let json = world.look_up("json").await?;
        let subprocess = world.look_up("subprocess").await?;
        let runtime_command = world.look_up("pm.runtime:runtime_command").await?;
        let runtime_environment = world.look_up("pm.runtime:runtime_environment").await?;
        let mut result = Val::None;
        let mut done_1 = block(async {
            let command = world
                .call(
                    &runtime_command,
                    "__call__",
                    Args::new([
                        world
                            .call(
                                &call(
                                    world,
                                    "pm.extras:Path",
                                    Args::new([world.look_up("pm.extras:__file__").await?]),
                                )
                                .await?,
                                "with_name",
                                Args::new([text("_marker_eval.py")]),
                            )
                            .await?,
                        list(vec![
                            marker.clone(),
                            world
                                .call(&json, "dumps", Args::new([environment.clone()]))
                                .await?,
                        ]),
                    ]),
                )
                .await?;
            result = world
                .call(
                    &subprocess,
                    "run",
                    Args::new([command.clone()])
                        .with(
                            "env",
                            world
                                .call(&runtime_environment, "__call__", Args::default())
                                .await?,
                        )
                        .with("capture_output", Val::Bool(true))
                        .with("text", Val::Bool(true))
                        .with("timeout", Val::Int(60))
                        .with("check", Val::Bool(false)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        if !equal(
            world,
            &world.get(&result, "returncode").await?,
            &Val::Int(0),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &world.get(&result, "stdout").await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &text("1"),
            )
            .await?,
        ))
    })
}

/// `pm.extras:interactive_install_prompts_suppressed`
fn interactive_install_prompts_suppressed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(Val::Bool(
            ordered(
                world,
                &world
                    .look_up("pm.extras:_INTERACTIVE_INSTALL_PROMPT_SUPPRESSIONS")
                    .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?,
        ))
    })
}

/// `pm.extras:suppress_interactive_install_prompts`
fn suppress_interactive_install_prompts(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let contextmanager = world.look_up("contextlib:contextmanager").await?;
        let scope = world.closure(
            "pm.extras:suppress_interactive_install_prompts.<locals>._scope",
            &["steps", "scope"],
            suppress_interactive_install_prompts_scope,
            vec![],
            &[],
        );
        world.call(&scope, "__call__", Args::default()).await
    })
}

/// `pm.extras:suppress_interactive_install_prompts.<locals>._scope`
fn suppress_interactive_install_prompts_scope(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        put_global(
            world,
            "pm.extras",
            "_INTERACTIVE_INSTALL_PROMPT_SUPPRESSIONS",
            change(
                world,
                Op::Add,
                &world
                    .look_up("pm.extras:_INTERACTIVE_INSTALL_PROMPT_SUPPRESSIONS")
                    .await?,
                &Val::Int(1),
            )
            .await?,
        )
        .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            put_global(
                world,
                "pm.extras",
                "_INTERACTIVE_INSTALL_PROMPT_SUPPRESSIONS",
                change(
                    world,
                    Op::Sub,
                    &world
                        .look_up("pm.extras:_INTERACTIVE_INSTALL_PROMPT_SUPPRESSIONS")
                        .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `pm.extras:install_hint`
fn install_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("hermes pm install --extra ");
            shown_1 += &shown(world, &extra, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `pm.extras:ensure_import`
fn ensure_import(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        if world
            .is_true(&call(world, "pm.extras:available", Args::new([extra.clone()])).await?)
            .await?
        {
            return Ok(Val::None);
        }
        let mut installerror = Val::None;
        if !(world
            .is_true(
                &call(
                    world,
                    "pm.extras:extra_supported",
                    Args::new([extra.clone()]),
                )
                .await?,
            )
            .await?)
        {
            installerror = world.look_up("pm.package:InstallError").await?;
            let marker = world
                .call(
                    &call(world, "pm.extras:_platform_gates", Args::default()).await?,
                    "get",
                    Args::new([extra.clone(), text("")]),
                )
                .await?;
            return Err(raised(
                world,
                &world
                    .call(
                        &installerror,
                        "__call__",
                        Args::new([text("venv"), {
                            let mut shown_1 = String::new();
                            shown_1.push_str("extra ");
                            shown_1 += &shown(world, &extra, 'r', "").await?;
                            shown_1.push_str(" is not supported on this platform (gate: ");
                            shown_1 += &shown(world, &marker, 'r', "").await?;
                            shown_1.push_str("); the adapter degrades without it");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?,
            )
            .await);
        }
        let mut sys = world.look_up("sys").await?;
        installerror = world.look_up("pm.package:InstallError").await?;
        let mut app_running = Val::Bool(false);
        if contains(
            world,
            &world.get(&sys, "modules").await?,
            &text("prompt_toolkit.application.current"),
        )
        .await?
        {
            let get_app_or_none = world
                .look_up("prompt_toolkit.application.current:get_app_or_none")
                .await?;
            app_running = call(
                world,
                "builtins:bool",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        world
                            .call(&get_app_or_none, "__call__", Args::default())
                            .await?,
                        text("is_running"),
                        Val::Bool(false),
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "pm.extras:interactive_install_prompts_suppressed",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            app_running = Val::Bool(true);
        }
        if !world.is_true(&app_running).await?
            && world
                .is_true(
                    &world
                        .call(&world.get(&sys, "stdin").await?, "isatty", Args::default())
                        .await?,
                )
                .await?
            && world
                .is_true(
                    &world
                        .call(&world.get(&sys, "stdout").await?, "isatty", Args::default())
                        .await?,
                )
                .await?
        {
            let mut answer = Val::None;
            let mut done_2 = block(async {
answer = world.call(&world.call(&call(world, "builtins:input", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("\nThis needs Hermes' optional ");
shown_3 += &shown(world, &extra, 'r', "").await?;
shown_3.push_str(" feature, which isn't installed yet.\nInstall it now? [Y/n] ");
Val::from(shown_3) }])).await?, "strip", Args::default()).await?, "lower", Args::default()).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_4) = &done_2 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:EOFError")?,
                        world.name("builtins:KeyboardInterrupt")?,
                    ]),
                )
                .await?
                {
                    done_2 = block(async {
                        answer = text("n");
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if world.is_true(&answer).await?
                && (!contains(
                    world,
                    &set(world, vec![text("y"), text("yes")]).await?,
                    &answer,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &world
                        .call(
                            &installerror,
                            "__call__",
                            Args::new([text("venv"), {
                                let mut shown_5 = String::new();
                                shown_5.push_str("installation of extra ");
                                shown_5 += &shown(world, &extra, 'r', "").await?;
                                shown_5.push_str(" declined");
                                Val::from(shown_5)
                            }]),
                        )
                        .await?,
                )
                .await);
            }
        }
        let sync_venv = world.look_up("pm.client:sync_venv").await?;
        world
            .call(
                &sync_venv,
                "__call__",
                Args::new([list(vec![extra.clone()])]),
            )
            .await?;
        let selected_venv = world.look_up("pm.environments:selected_venv").await?;
        let site_packages = world.look_up("pm.environments:site_packages").await?;
        let adopt_selected = world
            .look_up("pm.environments_adopt:adopt_selected")
            .await?;
        let note_restart_pending = world
            .look_up("pm.environments_adopt:note_restart_pending")
            .await?;
        let restart_needed = world
            .look_up("pm.environments_adopt:restart_needed")
            .await?;
        let repo_root = world.look_up("pm.paths:repo_root").await?;
        let runtime_facts_path = world.look_up("pm.paths:runtime_facts_path").await?;
        sys = world.look_up("sys").await?;
        let path = world.look_up("pathlib:Path").await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(&runtime_facts_path, "__call__", Args::default())
                            .await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            let root = world.call(&repo_root, "__call__", Args::default()).await?;
            world
                .call(&adopt_selected, "__call__", Args::new([root.clone()]))
                .await?;
            let selected = world
                .call(
                    &world
                        .call(
                            &site_packages,
                            "__call__",
                            Args::new([world
                                .call(&selected_venv, "__call__", Args::new([root.clone()]))
                                .await?]),
                        )
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            if !contains(
                world,
                &set(world, {
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &world.get(&sys, "path").await?).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let entry = thing_11;
                        all_9.push(
                            world
                                .call(
                                    &world
                                        .call(&path, "__call__", Args::new([entry.clone()]))
                                        .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?,
                        );
                    }
                    all_9
                })
                .await?,
                &selected,
            )
            .await?
            {
                let reason = {
                    let first_6 = world
                        .call(&restart_needed, "__call__", Args::new([root.clone()]))
                        .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        text("this process does not run from the install's dependency environment")
                    }
                };
                world
                    .call(
                        &note_restart_pending,
                        "__call__",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7 += &shown(world, &extra, ' ', "").await?;
                            shown_7.push_str(" installed (");
                            shown_7 += &shown(world, &reason, ' ', "").await?;
                            shown_7.push_str(")");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?;
                return Err(raised(
                    world,
                    &world
                        .call(
                            &installerror,
                            "__call__",
                            Args::new([text("venv"), {
                                let mut shown_8 = String::new();
                                shown_8 += &shown(world, &extra, ' ', "").await?;
                                shown_8.push_str(" installed; restart Hermes to activate it (");
                                shown_8 += &shown(world, &reason, ' ', "").await?;
                                shown_8.push_str(")");
                                Val::from(shown_8)
                            }]),
                        )
                        .await?,
                )
                .await);
            }
        }
        Ok(Val::None)
    })
}

/// `pm.extras:ensure_and_bind`
fn ensure_and_bind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        let importer = locals.take("importer");
        let target_globals = locals.take("target_globals");
        let mut exc = Val::None;
        let mut logging = Val::None;
        let mut done_1 = block(async {
            call(world, "pm.extras:ensure_import", Args::new([extra.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    logging = world.look_up("logging").await?;
                    world
                        .call(
                            &world
                                .call(&logging, "getLogger", Args::new([text("pm.extras")]))
                                .await?,
                            "warning",
                            Args::new([
                                text("extra %r unavailable: %s"),
                                extra.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut bindings = Val::None;
        let mut done_3 = block(async {
            bindings = world.call(&importer, "__call__", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ImportError")?).await? {
                exc = Val::from(error_4.clone());
                done_3 = block(async {
                    logging = world.look_up("logging").await?;
                    world
                        .call(
                            &world
                                .call(&logging, "getLogger", Args::new([text("pm.extras")]))
                                .await?,
                            "warning",
                            Args::new([
                                text("import after installing %r failed: %s"),
                                extra.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&target_globals, "update", Args::new([bindings.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `pm.extras:missing`
fn missing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra = locals.take("extra");
        call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(world, "pm.extras:_anchors", Args::new([extra.clone()])).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let a = thing_3;
                    if !(!(world
                        .is_true(
                            &call(world, "pm.extras:_importable", Args::new([a.clone()])).await?,
                        )
                        .await?))
                    {
                        continue;
                    }
                    all_1.push(a.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `pm.extras:_installed_in`
fn installed_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let site_packages = locals.take("site_packages");
        let anchor = locals.take("anchor");
        let [part_1, part_2] = unpack_rest(
            world,
            &world.call(&anchor, "split", Args::new([text(".")])).await?,
            0,
        )
        .await?;
        let parents = part_1;
        let leaf = part_2;
        let parent = world
            .call(
                &site_packages,
                "joinpath",
                Args::default().all(&parents, world).await?,
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &parent, &leaf).await?,
                        "is_dir",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(
                world,
                &world
                    .call(
                        &parent,
                        "glob",
                        Args::new([{
                            let mut shown_7 = String::new();
                            shown_7 += &shown(world, &leaf, ' ', "").await?;
                            shown_7.push_str(".*");
                            Val::from(shown_7)
                        }]),
                    )
                    .await?,
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let entry = thing_6;
                if (contains(
                    world,
                    &set(world, vec![text("py"), text("so"), text("pyd")]).await?,
                    &item(
                        world,
                        &world
                            .call(
                                &world.get(&entry, "name").await?,
                                "rsplit",
                                Args::new([text("."), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(-1),
                    )
                    .await?,
                )
                .await?)
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `pm.extras:declined_extras_path`
fn declined_extras_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let install_state_dir = world.look_up("pm.environments:install_state_dir").await?;
        let repo_root = world.look_up("pm.paths:repo_root").await?;
        op(
            world,
            Op::Div,
            &world
                .call(
                    &install_state_dir,
                    "__call__",
                    Args::new([if project_root.is_none() {
                        world.call(&repo_root, "__call__", Args::default()).await?
                    } else {
                        call(world, "pm.extras:Path", Args::new([project_root.clone()])).await?
                    }]),
                )
                .await?,
            &world.look_up("pm.extras:DECLINED_EXTRAS_FILENAME").await?,
        )
        .await
    })
}

/// `pm.extras:declined_extras`
fn declined_extras(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let json = world.look_up("json").await?;
        let path = call(
            world,
            "pm.extras:declined_extras_path",
            Args::new([project_root.clone()]),
        )
        .await?;
        let mut data = Val::None;
        let mut done_1 = block(async {
            data = world
                .call(
                    &json,
                    "loads",
                    Args::new([world
                        .call(
                            &path,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
                    ));
                })
                .await;
            } else if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    let installerror = world.look_up("pm.package:InstallError").await?;
                    return Err(raised_from(
                        world,
                        &world
                            .call(
                                &installerror,
                                "__call__",
                                Args::new([
                                    text("venv"),
                                    {
                                        let mut shown_3 = String::new();
                                        shown_3.push_str("cannot read ");
                                        shown_3 += &shown(world, &path, ' ', "").await?;
                                        shown_3.push_str(": ");
                                        shown_3 += &shown(world, &exc, ' ', "").await?;
                                        Val::from(shown_3)
                                    },
                                    text("fix or delete the file, then retry"),
                                ]),
                            )
                            .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let names = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&data, "get", Args::new([text("declined")]))
                .await?
        } else {
            Val::None
        };
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &{
                    let first_7 = names.clone();
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let name = thing_6;
                    if !(world
                        .is_instance(&name, &world.name("builtins:str")?)
                        .await?)
                    {
                        continue;
                    }
                    all_4.push(
                        call(world, "pm.extras:_canonical", Args::new([name.clone()])).await?,
                    );
                }
                all_4
            })]),
        )
        .await
    })
}

/// `pm.extras:record_declined_extras`
fn record_declined_extras(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let add = locals.take("add");
        let remove = locals.take("remove");
        let reasons = locals.take("reasons");
        let project_root = locals.take("project_root");
        let json = world.look_up("json").await?;
        let durable_write_bytes = world.look_up("pm.filesystem:durable_write_bytes").await?;
        let current = call(
            world,
            "pm.extras:declined_extras",
            Args::new([project_root.clone()]),
        )
        .await?;
        let updated = op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Or,
                &current,
                &set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &add).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        all_1.push(
                            call(world, "pm.extras:_canonical", Args::new([name.clone()])).await?,
                        );
                    }
                    all_1
                })
                .await?,
            )
            .await?,
            &set(world, {
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &remove).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let name = thing_6;
                    all_4.push(
                        call(world, "pm.extras:_canonical", Args::new([name.clone()])).await?,
                    );
                }
                all_4
            })
            .await?,
        )
        .await?;
        let known = call(
            world,
            "pm.extras:declined_reasons",
            Args::new([project_root.clone()]),
        )
        .await?;
        let noted = {
            let new_7 = NewDict::default();
            let mut each_8 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let new_10 = NewDict::default();
                            new_10.all(&known, world).await?;
                            new_10
                                .all(
                                    &{
                                        let new_11 = NewDict::default();
                                        let mut each_12 = Each::of(
                                            world,
                                            &world
                                                .call(
                                                    &{
                                                        let first_14 = reasons.clone();
                                                        if world.is_true(&first_14).await? {
                                                            first_14
                                                        } else {
                                                            NewDict::default().done()
                                                        }
                                                    },
                                                    "items",
                                                    Args::default(),
                                                )
                                                .await?,
                                        )
                                        .await?;
                                        while let Some(thing_13) = each_12.next(world).await? {
                                            let [part_15, part_16] =
                                                unpack(world, &thing_13).await?;
                                            let name = part_15;
                                            let text_ = part_16;
                                            new_11.put(
                                                call(
                                                    world,
                                                    "pm.extras:_canonical",
                                                    Args::new([name.clone()]),
                                                )
                                                .await?,
                                                item(
                                                    world,
                                                    &world
                                                        .call(
                                                            &text(" "),
                                                            "join",
                                                            Args::new([world
                                                                .call(
                                                                    &text_,
                                                                    "split",
                                                                    Args::default(),
                                                                )
                                                                .await?]),
                                                        )
                                                        .await?,
                                                    &slice(
                                                        world,
                                                        Val::None,
                                                        Val::Int(300),
                                                        Val::None,
                                                    )
                                                    .await?,
                                                )
                                                .await?,
                                            );
                                        }
                                        new_11.done()
                                    },
                                    world,
                                )
                                .await?;
                            new_10.done()
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let [part_17, part_18] = unpack(world, &thing_9).await?;
                let name = part_17;
                let text_ = part_18;
                if !(contains(world, &updated, &name).await?) {
                    continue;
                }
                new_7.put(name.clone(), text_.clone());
            }
            new_7.done()
        };
        if (!equal(world, &updated, &current).await?) || (!equal(world, &noted, &known).await?) {
            let record = {
                let new_19 = NewDict::default();
                new_19.put(text("schema"), Val::Int(1));
                new_19.put(
                    text("declined"),
                    call(world, "builtins:sorted", Args::new([updated.clone()])).await?,
                );
                new_19.done()
            };
            if world.is_true(&noted).await? {
                put_item(
                    world,
                    &record,
                    &text("left_out_by_update"),
                    call(
                        world,
                        "builtins:dict",
                        Args::new([call(
                            world,
                            "builtins:sorted",
                            Args::new([world.call(&noted, "items", Args::default()).await?]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?;
            }
            world
                .call(
                    &durable_write_bytes,
                    "__call__",
                    Args::new([
                        call(
                            world,
                            "pm.extras:declined_extras_path",
                            Args::new([project_root.clone()]),
                        )
                        .await?,
                        world
                            .call(
                                &op(
                                    world,
                                    Op::Add,
                                    &world
                                        .call(
                                            &json,
                                            "dumps",
                                            Args::new([record.clone()]).with("indent", Val::Int(2)),
                                        )
                                        .await?,
                                    &text("\n"),
                                )
                                .await?,
                                "encode",
                                Args::new([text("utf-8")]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        call(world, "builtins:frozenset", Args::new([updated.clone()])).await
    })
}

/// `pm.extras:declined_reasons`
fn declined_reasons(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let json = world.look_up("json").await?;
        let mut data = Val::None;
        let mut done_1 = block(async {
            data = world
                .call(
                    &json,
                    "loads",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "pm.extras:declined_extras_path",
                                Args::new([project_root.clone()]),
                            )
                            .await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let notes = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&data, "get", Args::new([text("left_out_by_update")]))
                .await?
        } else {
            Val::None
        };
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let first_6 = notes.clone();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_5).await?;
                let name = part_7;
                let text_ = part_8;
                if !(world
                    .is_instance(&name, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_instance(&text_, &world.name("builtins:str")?)
                        .await?)
                {
                    continue;
                }
                new_3.put(name.clone(), text_.clone());
            }
            new_3.done()
        })
    })
}

/// `pm.extras:_canonical`
fn canonical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let re = world.look_up("re").await?;
        world
            .call(
                &world
                    .call(
                        &re,
                        "sub",
                        Args::new([text("[-_.]+"), text("-"), name.clone()]),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await
    })
}

/// `pm.extras:droppable_extras`
fn droppable_extras(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let re = world.look_up("re").await?;
        let tomllib = world.look_up("tomllib").await?;
        let mut project = Val::None;
        let scope_1 = world
            .call(
                &op(
                    world,
                    Op::Div,
                    &call(world, "pm.extras:Path", Args::new([project_root.clone()])).await?,
                    &text("pyproject.toml"),
                )
                .await?,
                "open",
                Args::new([text("rb")]),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let f = entered_3;
            project = world
                .call(
                    &world.call(&tomllib, "load", Args::new([f.clone()])).await?,
                    "get",
                    Args::new([text("project"), NewDict::default().done()]),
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
        let table = world
            .call(
                &project,
                "get",
                Args::new([text("optional-dependencies"), NewDict::default().done()]),
            )
            .await?;
        let self_ref = world
            .call(
                &re,
                "compile",
                Args::new([
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("^");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(
                                    &re,
                                    "escape",
                                    Args::new([world
                                        .call(&project, "get", Args::new([text("name"), text("")]))
                                        .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_4.push_str("\\[([^\\]]+)\\]");
                        Val::from(shown_4)
                    },
                    world.get(&re, "IGNORECASE").await?,
                ]),
            )
            .await?;
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                set(world, vec![text("all")]).await?,
                list(vec![text("all")]),
            ]),
        )
        .await?;
        let kept = part_5;
        let pending = part_6;
        let mut requirement = Val::None;
        let mut match_ = Val::None;
        let mut member = Val::None;
        while world.is_true(&pending).await? {
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &table,
                        "get",
                        Args::new([
                            world.call(&pending, "pop", Args::default()).await?,
                            Val::tuple([]),
                        ]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                requirement = thing_8;
                match_ = world
                    .call(
                        &self_ref,
                        "match",
                        Args::new([world
                            .call(&requirement, "replace", Args::new([text(" "), text("")]))
                            .await?]),
                    )
                    .await?;
                let mut each_9 = Each::of(
                    world,
                    &if world.is_true(&match_).await? {
                        world
                            .call(
                                &world
                                    .call(&match_, "group", Args::new([Val::Int(1)]))
                                    .await?,
                                "split",
                                Args::new([text(",")]),
                            )
                            .await?
                    } else {
                        Val::tuple([])
                    },
                )
                .await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    member = thing_10;
                    if !contains(world, &kept, &member).await? {
                        world
                            .call(&kept, "add", Args::new([member.clone()]))
                            .await?;
                        world
                            .call(&pending, "append", Args::new([member.clone()]))
                            .await?;
                    }
                }
            }
        }
        call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(world, &table).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let extra = thing_13;
                    if !(!contains(world, &kept, &extra).await?) {
                        continue;
                    }
                    all_11.push(extra.clone());
                }
                all_11
            })]),
        )
        .await
    })
}

/// `pm.extras:_pre_pm_site_packages`
fn pre_pm_site_packages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &Val::tuple([
                    op(world, Op::Div, &root, &text("venv")).await?,
                    op(world, Op::Div, &root, &text(".venv")).await?,
                ]),
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let venv = thing_3;
                if !(!(world
                    .is_true(
                        &call(world, "pm.extras:_built_by_pm", Args::new([venv.clone()])).await?,
                    )
                    .await?))
                {
                    continue;
                }
                let mut each_4 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_6 = Vec::new();
                        all_6.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &venv,
                                            "glob",
                                            Args::new([text("lib/python*/site-packages")]),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_6.push(
                            op(
                                world,
                                Op::Div,
                                &op(world, Op::Div, &venv, &text("Lib")).await?,
                                &text("site-packages"),
                            )
                            .await?,
                        );
                        all_6
                    }),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let tree = thing_5;
                    if !(world
                        .is_true(&world.call(&tree, "is_dir", Args::default()).await?)
                        .await?
                        && world
                            .is_true(
                                &call(
                                    world,
                                    "builtins:any",
                                    Args::new([world
                                        .call(
                                            &tree,
                                            "glob",
                                            Args::new([text("hermes_agent-*.dist-info")]),
                                        )
                                        .await?]),
                                )
                                .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_1.push(tree.clone());
                }
            }
            all_1
        }))
    })
}

/// `pm.extras:_built_by_pm`
fn built_by_pm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let venv = locals.take("venv");
        let json = world.look_up("json").await?;
        let pm_built_key = world.look_up("pm.environment:PM_BUILT_KEY").await?;
        let mut lines = Val::None;
        let mut done_1 = block(async {
            lines = world
                .call(
                    &world
                        .call(
                            &op(world, Op::Div, &venv, &text("pyvenv.cfg")).await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "splitlines",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let cfg = {
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &lines).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let line = thing_8;
                            all_6.push(
                                world
                                    .call(&line, "partition", Args::new([text("=")]))
                                    .await?,
                            );
                        }
                        all_6
                    }))
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_9, part_10, part_11] = unpack(world, &thing_5).await?;
                let key = part_9;
                let _unused = part_10;
                let value = part_11;
                new_3.put(
                    world.call(&key, "strip", Args::default()).await?,
                    world.call(&value, "strip", Args::default()).await?,
                );
            }
            new_3.done()
        };
        if equal(
            world,
            &world
                .call(&cfg, "get", Args::new([pm_built_key.clone()]))
                .await?,
            &text("true"),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        let home = world
            .call(&cfg, "get", Args::new([text("home"), text("")]))
            .await?;
        if !world.is_true(&home).await? {
            return Ok(Val::Bool(false));
        }
        let mut packages = Val::None;
        let mut each_12 = Each::of(
            world,
            &Val::tuple({
                let mut all_14 = Vec::new();
                all_14.push(call(world, "pm.extras:Path", Args::new([home.clone()])).await?);
                all_14.extend(
                    world
                        .items(
                            &world
                                .get(
                                    &call(world, "pm.extras:Path", Args::new([home.clone()]))
                                        .await?,
                                    "parents",
                                )
                                .await?,
                        )
                        .await?,
                );
                all_14
            }),
        )
        .await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let entry = thing_13;
            if !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&entry, "name").await?,
                            "startswith",
                            Args::new([text("python-")]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let mut done_15 = block(async {
                packages = item(
                    world,
                    &world
                        .call(
                            &json,
                            "loads",
                            Args::new([world
                                .call(
                                    &op(
                                        world,
                                        Op::Div,
                                        &world.get(&entry, "parent").await?,
                                        &text("facts.json"),
                                    )
                                    .await?,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?]),
                        )
                        .await?,
                    &text("packages"),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_16) = &done_15 {
                let error_16 = error_16.clone();
                if takes(
                    world,
                    &error_16,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                        world.name("builtins:KeyError")?,
                        world.name("builtins:TypeError")?,
                    ]),
                )
                .await?
                {
                    done_15 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_15? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world
                .is_instance(&packages, &world.name("builtins:dict")?)
                .await?
                && (contains(world, &packages, &text("python")).await?)
            {
                return Ok(Val::Bool(true));
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `pm.extras:legacy_selection`
fn legacy_selection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let root = call(world, "pm.extras:Path", Args::new([project_root.clone()])).await?;
        let trees = call(
            world,
            "pm.extras:_pre_pm_site_packages",
            Args::new([root.clone()]),
        )
        .await?;
        let refused = call(
            world,
            "pm.extras:declined_extras",
            Args::new([root.clone()]),
        )
        .await?;
        let carried = call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 =
                    Each::of(world, &world.look_up("pm.extras:ANCHORS").await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let extra = thing_3;
                    if !((!contains(
                        world,
                        &set(world, vec![text("messaging"), text("voice"), text("wake")]).await?,
                        &extra,
                    )
                    .await?)
                        && (!contains(world, &refused, &extra).await?))
                    {
                        continue;
                    }
                    if !({
                        let mut found_4 = false;
                        let mut each_6 = Each::of(world, &trees).await?;
                        'search_5: while let Some(thing_7) = each_6.next(world).await? {
                            let tree = thing_7;
                            if ({
                                let mut found_8 = true;
                                let mut each_10 = Each::of(
                                    world,
                                    &call(world, "pm.extras:_anchors", Args::new([extra.clone()]))
                                        .await?,
                                )
                                .await?;
                                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                                    let anchor = thing_11;
                                    if !(world
                                        .is_true(
                                            &call(
                                                world,
                                                "pm.extras:_installed_in",
                                                Args::new([tree.clone(), anchor.clone()]),
                                            )
                                            .await?,
                                        )
                                        .await?)
                                    {
                                        found_8 = false;
                                        break 'search_9;
                                    }
                                }
                                found_8
                            }) {
                                found_4 = true;
                                break 'search_5;
                            }
                        }
                        found_4
                    } && world
                        .is_true(
                            &call(
                                world,
                                "pm.extras:extra_supported",
                                Args::new([extra.clone()]).with(
                                    "importable",
                                    world.closure(
                                        "pm.extras:legacy_selection.<locals>.<lambda>",
                                        &[],
                                        legacy_selection_lambda,
                                        vec![Param {
                                            name: "_anchor",
                                            kind: "",
                                            default: None,
                                        }],
                                        &[],
                                    ),
                                ),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(extra.clone());
                }
                all_1
            })]),
        )
        .await?;
        Ok(list({
            let mut all_12 = Vec::new();
            all_12.push(text("all"));
            all_12.extend(world.items(&carried).await?);
            all_12
        }))
    })
}

/// `pm.extras:legacy_selection.<locals>.<lambda>`
fn legacy_selection_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `pm.extras:venv_selection_recorded`
fn venv_selection_recorded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let runtime_facts_path = world.look_up("pm.environments:runtime_facts_path").await?;
        let store_root = world.look_up("pm.environments:store_root").await?;
        let facts = world.look_up("pm.lock:Facts").await?;
        let root = call(world, "pm.extras:Path", Args::new([project_root.clone()])).await?;
        Ok(Val::Bool(
            (!world
                .call(
                    &world
                        .call(
                            &facts,
                            "__call__",
                            Args::new([world
                                .call(&runtime_facts_path, "__call__", Args::new([root.clone()]))
                                .await?])
                            .with("strict", Val::Bool(true)),
                        )
                        .await?,
                    "get",
                    Args::new([text("venv")]),
                )
                .await?
                .is_none())
                || (!world
                    .call(
                        &world
                            .call(
                                &facts,
                                "__call__",
                                Args::new([op(
                                    world,
                                    Op::Div,
                                    &world
                                        .call(&store_root, "__call__", Args::new([root.clone()]))
                                        .await?,
                                    &text("facts.json"),
                                )
                                .await?]),
                            )
                            .await?,
                        "get",
                        Args::new([text("venv")]),
                    )
                    .await?
                    .is_none()),
        ))
    })
}

/// `pm.extras:first_generation_selection`
fn first_generation_selection(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "pm.extras:venv_selection_recorded",
                        Args::new([project_root.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                Val::None
            } else {
                list(vec![text("all")])
            },
        )
    })
}

/// `pm.extras:_covered_extras`
fn covered_extras(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let recorded = locals.take("recorded");
        let re = Shared::of(world.look_up("re").await?);
        let tomllib = world.look_up("tomllib").await?;
        let mut project = Val::None;
        let mut done_1 = block(async {
            project = item(
                world,
                &world
                    .call(
                        &tomllib,
                        "loads",
                        Args::new([world
                            .call(
                                &op(world, Op::Div, &root, &text("pyproject.toml")).await?,
                                "read_text",
                                Args::default().with("encoding", text("utf-8")),
                            )
                            .await?]),
                    )
                    .await?,
                &text("project"),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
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
        let nested = world.closure(
            "pm.extras:_covered_extras.<locals>.nested",
            &[],
            covered_extras_nested,
            vec![Param {
                name: "spec",
                kind: "",
                default: None,
            }],
            &[("re", &re)],
        );
        let name_of = world.closure(
            "pm.extras:_covered_extras.<locals>.name_of",
            &[],
            covered_extras_name_of,
            vec![Param {
                name: "spec",
                kind: "",
                default: None,
            }],
            &[("re", &re)],
        );
        let table = {
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &project,
                                "get",
                                Args::new([
                                    text("optional-dependencies"),
                                    NewDict::default().done(),
                                ]),
                            )
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let name = part_6;
                let specs = part_7;
                new_3.put(
                    call(world, "pm.extras:_canonical", Args::new([name.clone()])).await?,
                    specs.clone(),
                );
            }
            new_3.done()
        };
        let installed = set(world, {
            let mut all_8 = Vec::new();
            let mut each_9 = Each::of(
                world,
                &world
                    .call(
                        &project,
                        "get",
                        Args::new([text("dependencies"), Val::tuple([])]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let spec_2 = thing_10;
                all_8.push(
                    world
                        .call(&name_of, "__call__", Args::new([spec_2.clone()]))
                        .await?,
                );
            }
            all_8
        })
        .await?;
        let [part_14, part_15] = unpack(
            world,
            &Val::tuple([
                call(world, "builtins:set", Args::default()).await?,
                list({
                    let mut all_11 = Vec::new();
                    let mut each_12 = Each::of(world, &recorded).await?;
                    while let Some(thing_13) = each_12.next(world).await? {
                        let extra_2 = thing_13;
                        all_11.push(
                            call(world, "pm.extras:_canonical", Args::new([extra_2.clone()]))
                                .await?,
                        );
                    }
                    all_11
                }),
            ]),
        )
        .await?;
        let seen = part_14;
        let todo = part_15;
        let mut spec = Val::None;
        let mut match_ = Val::None;
        while world.is_true(&todo).await? {
            let extra = world.call(&todo, "pop", Args::default()).await?;
            if contains(world, &seen, &extra).await? {
                continue;
            }
            world.call(&seen, "add", Args::new([extra.clone()])).await?;
            let mut each_16 = Each::of(
                world,
                &world
                    .call(&table, "get", Args::new([extra.clone(), Val::tuple([])]))
                    .await?,
            )
            .await?;
            while let Some(thing_17) = each_16.next(world).await? {
                spec = thing_17;
                if world
                    .is_true(&{
                        match_ = world
                            .call(&nested, "__call__", Args::new([spec.clone()]))
                            .await?;
                        match_.clone()
                    })
                    .await?
                {
                    world
                        .call(
                            &todo,
                            "extend",
                            Args::new([list({
                                let mut all_18 = Vec::new();
                                let mut each_19 = Each::of(
                                    world,
                                    &world
                                        .call(
                                            &world
                                                .call(&match_, "group", Args::new([Val::Int(1)]))
                                                .await?,
                                            "split",
                                            Args::new([text(",")]),
                                        )
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_20) = each_19.next(world).await? {
                                    let part = thing_20;
                                    all_18.push(
                                        call(
                                            world,
                                            "pm.extras:_canonical",
                                            Args::new([part.clone()]),
                                        )
                                        .await?,
                                    );
                                }
                                all_18
                            })]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &installed,
                            "add",
                            Args::new([world
                                .call(&name_of, "__call__", Args::new([spec.clone()]))
                                .await?]),
                        )
                        .await?;
                }
            }
        }
        op(
            world,
            Op::Or,
            &seen,
            &set(world, {
                let mut all_21 = Vec::new();
                let mut each_22 =
                    Each::of(world, &world.call(&table, "items", Args::default()).await?).await?;
                while let Some(thing_23) = each_22.next(world).await? {
                    let [part_24, part_25] = unpack(world, &thing_23).await?;
                    let extra_2 = part_24;
                    let specs = part_25;
                    if !({
                        let mut found_26 = true;
                        let mut each_28 = Each::of(world, &specs).await?;
                        'search_27: while let Some(thing_29) = each_28.next(world).await? {
                            let spec_2 = thing_29;
                            if !((world
                                .call(&nested, "__call__", Args::new([spec_2.clone()]))
                                .await?
                                .is_none())
                                && (contains(
                                    world,
                                    &installed,
                                    &world
                                        .call(&name_of, "__call__", Args::new([spec_2.clone()]))
                                        .await?,
                                )
                                .await?))
                            {
                                found_26 = false;
                                break 'search_27;
                            }
                        }
                        found_26
                    }) {
                        continue;
                    }
                    all_21.push(extra_2.clone());
                }
                all_21
            })
            .await?,
        )
        .await
    })
}

/// `pm.extras:_covered_extras.<locals>.nested`
fn covered_extras_nested(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spec = locals.take("spec");
        let re = locals.shared("re");
        world
            .call(
                &re.get(),
                "match",
                Args::new([text("^hermes-agent\\[([^\\]]+)\\]"), spec.clone()]),
            )
            .await
    })
}

/// `pm.extras:_covered_extras.<locals>.name_of`
fn covered_extras_name_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spec = locals.take("spec");
        let re = locals.shared("re");
        call(
            world,
            "pm.extras:_canonical",
            Args::new([item(
                world,
                &world
                    .call(
                        &re.get(),
                        "split",
                        Args::new([text("[\\s\\[<>=!~;@(]"), spec.clone()])
                            .with("maxsplit", Val::Int(1)),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?]),
        )
        .await
    })
}

/// `pm.extras:committed_generation_extras`
fn committed_generation_extras(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let recorded_venv = world.look_up("pm.environments:_recorded_venv").await?;
        let runtime_facts_path = world.look_up("pm.environments:runtime_facts_path").await?;
        let site_packages = world.look_up("pm.environments:site_packages").await?;
        let facts = world.look_up("pm.lock:Facts").await?;
        let root = call(world, "pm.extras:Path", Args::new([project_root.clone()])).await?;
        let mut fact = Val::None;
        let mut venv = Val::None;
        let mut done_1 = block(async {
            fact = {
                let first_2 = world
                    .call(
                        &world
                            .call(
                                &facts,
                                "__call__",
                                Args::new([world
                                    .call(
                                        &runtime_facts_path,
                                        "__call__",
                                        Args::new([root.clone()]),
                                    )
                                    .await?]),
                            )
                            .await?,
                        "get",
                        Args::new([text("venv")]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            venv = world
                .call(&recorded_venv, "__call__", Args::new([root.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(list(vec![])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if venv.is_none()
            || !(world
                .is_instance(
                    &world
                        .call(&fact, "get", Args::new([text("extras")]))
                        .await?,
                    &world.name("builtins:list")?,
                )
                .await?)
        {
            return Ok(list(vec![]));
        }
        let trees = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &Val::tuple({
                    let mut all_7 = Vec::new();
                    all_7.push(
                        world
                            .call(&site_packages, "__call__", Args::new([venv.clone()]))
                            .await?,
                    );
                    all_7.extend(
                        world
                            .items(
                                &world
                                    .call(
                                        &venv,
                                        "glob",
                                        Args::new([text("lib/python*/site-packages")]),
                                    )
                                    .await?,
                            )
                            .await?,
                    );
                    all_7
                }),
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let tree = thing_6;
                if !(world
                    .is_true(&world.call(&tree, "is_dir", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_4.push(tree.clone());
            }
            all_4
        });
        let held = call(
            world,
            "pm.extras:_covered_extras",
            Args::new([root.clone(), item(world, &fact, &text("extras")).await?]),
        )
        .await?;
        let refused = call(
            world,
            "pm.extras:declined_extras",
            Args::new([root.clone()]),
        )
        .await?;
        call(world, "builtins:sorted", Args::new([list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.look_up("pm.extras:ANCHORS").await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let extra = thing_10;
if !((!contains(world, &set(world, vec![text("messaging"), text("voice"), text("wake")]).await?, &extra).await?) && (!contains(world, &held, &call(world, "pm.extras:_canonical", Args::new([extra.clone()])).await?).await?) && (!contains(world, &refused, &extra).await?) && { let mut found_11 = false;
let mut each_13 = Each::of(world, &trees).await?;
'search_12: while let Some(thing_14) = each_13.next(world).await? {
let tree = thing_14;
if ({ let mut found_15 = true;
let mut each_17 = Each::of(world, &call(world, "pm.extras:_anchors", Args::new([extra.clone()])).await?).await?;
'search_16: while let Some(thing_18) = each_17.next(world).await? {
let anchor = thing_18;
if !(world.is_true(&call(world, "pm.extras:_installed_in", Args::new([tree.clone(), anchor.clone()])).await?).await?) {
found_15 = false;
break 'search_16;
}
}
found_15 }) {
found_11 = true;
break 'search_12;
}
}
found_11 } && world.is_true(&call(world, "pm.extras:extra_supported", Args::new([extra.clone()]).with("importable", world.closure("pm.extras:committed_generation_extras.<locals>.<lambda>", &[], committed_generation_extras_lambda, vec![Param { name: "_anchor", kind: "", default: None }], &[]))).await?).await?) { continue; }
all_8.push(extra.clone());
}
all_8 })])).await
    })
}

/// `pm.extras:committed_generation_extras.<locals>.<lambda>`
fn committed_generation_extras_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `pm.extras:pre_pm_baseline`
fn pre_pm_baseline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let root = call(world, "pm.extras:Path", Args::new([project_root.clone()])).await?;
        if world
            .is_true(
                &call(
                    world,
                    "pm.extras:venv_selection_recorded",
                    Args::new([root.clone()]),
                )
                .await?,
            )
            .await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "pm.extras:_pre_pm_site_packages",
                        Args::new([root.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(list(vec![]));
        }
        call(
            world,
            "pm.extras:legacy_selection",
            Args::new([root.clone()]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("pm.extras:_anchors", anchors),
    code!("pm.extras:_importable", importable),
    code!("pm.extras:available", available),
    code!("pm.extras:_platform_gates", platform_gates),
    code!("pm.extras:extra_supported", extra_supported),
    code!("pm.extras:_evaluate_in_runtime", evaluate_in_runtime),
    code!(
        "pm.extras:interactive_install_prompts_suppressed",
        interactive_install_prompts_suppressed
    ),
    code!(
        "pm.extras:suppress_interactive_install_prompts",
        suppress_interactive_install_prompts
    ),
    code!("pm.extras:install_hint", install_hint),
    code!("pm.extras:ensure_import", ensure_import),
    code!("pm.extras:ensure_and_bind", ensure_and_bind),
    code!("pm.extras:missing", missing),
    code!("pm.extras:_installed_in", installed_in),
    code!("pm.extras:declined_extras_path", declined_extras_path),
    code!("pm.extras:declined_extras", declined_extras),
    code!("pm.extras:record_declined_extras", record_declined_extras),
    code!("pm.extras:declined_reasons", declined_reasons),
    code!("pm.extras:_canonical", canonical),
    code!("pm.extras:droppable_extras", droppable_extras),
    code!("pm.extras:_pre_pm_site_packages", pre_pm_site_packages),
    code!("pm.extras:_built_by_pm", built_by_pm),
    code!("pm.extras:legacy_selection", legacy_selection),
    code!("pm.extras:venv_selection_recorded", venv_selection_recorded),
    code!(
        "pm.extras:first_generation_selection",
        first_generation_selection
    ),
    code!("pm.extras:_covered_extras", covered_extras),
    code!(
        "pm.extras:committed_generation_extras",
        committed_generation_extras
    ),
    code!("pm.extras:pre_pm_baseline", pre_pm_baseline),
];
