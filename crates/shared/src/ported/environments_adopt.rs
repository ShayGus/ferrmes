//! `pm.environments_adopt` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.environments_adopt:running_environment`
fn running_environment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let entries = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.look_up("sys:path").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if !world.is_true(&entry).await? {
                    continue;
                }
                all_1.push(
                    world
                        .call(
                            &call(
                                world,
                                "pm.environments_adopt:Path",
                                Args::new([entry.clone()]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_1
        })
        .await?;
        let mut selected = Val::None;
        let mut done_4 = block(async {
            selected = call(
                world,
                "pm.environments_adopt:selected_venv",
                Args::new([project_root.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_4 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let shipped = call(
            world,
            "pm.environments_adopt:_shipped_environment",
            Args::new([project_root.clone()]),
        )
        .await?;
        let mut each_6 = Each::of(
            world,
            &Val::tuple({
                let mut all_8 = Vec::new();
                all_8.push(selected.clone());
                all_8.extend(
                    world
                        .items(&if world.is_true(&shipped).await? {
                            list(vec![shipped.clone()])
                        } else {
                            list(vec![])
                        })
                        .await?,
                );
                all_8.extend(
                    world
                        .items(
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([world
                                    .call(
                                        &op(
                                            world,
                                            Op::Div,
                                            &call(
                                                world,
                                                "pm.environments_adopt:install_state_dir",
                                                Args::new([project_root.clone()]),
                                            )
                                            .await?,
                                            &text("environments"),
                                        )
                                        .await?,
                                        "glob",
                                        Args::new([text("*/venv")]),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?,
                );
                all_8
            }),
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let environment = thing_7;
            if contains(
                world,
                &entries,
                &world
                    .call(
                        &call(
                            world,
                            "pm.environments_adopt:site_packages",
                            Args::new([environment.clone()]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            {
                return Ok(environment.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `pm.environments_adopt:_shipped_environment`
fn shipped_environment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let root = world
            .call(
                &call(
                    world,
                    "pm.environments_adopt:Path",
                    Args::new([project_root.clone()]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let payload = call(
            world,
            "pm.environments_adopt:payload_venv",
            Args::new([root.clone()]),
        )
        .await?;
        if !payload.is_none() {
            return Ok(payload.clone());
        }
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(world, &Val::tuple([text("venv"), text(".venv")])).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let name = thing_4;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &op(
                                    world,
                                    Op::Div,
                                    &op(world, Op::Div, &root, &name).await?,
                                    &text("pyvenv.cfg"),
                                )
                                .await?,
                                "is_file",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_1 = Some(op(world, Op::Div, &root, &name).await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `pm.environments_adopt:_distributions`
fn distributions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environment = locals.take("environment");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "importlib.metadata:distributions",
                    Args::default().with(
                        "path",
                        list(vec![
                            call(
                                world,
                                "builtins:str",
                                Args::new([call(
                                    world,
                                    "pm.environments_adopt:site_packages",
                                    Args::new([environment.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                    ),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let dist = thing_3;
                new_1.put(
                    world
                        .call(
                            &call(
                                world,
                                "re:sub",
                                Args::new([
                                    text("[-_.]+"),
                                    text("-"),
                                    item(
                                        world,
                                        &world.get(&dist, "metadata").await?,
                                        &text("Name"),
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    dist.clone(),
                );
            }
            new_1.done()
        })
    })
}

/// `pm.environments_adopt:_loaded_from_changed`
fn loaded_from_changed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let previous = locals.take("previous");
        let selected = locals.take("selected");
        let new = call(
            world,
            "pm.environments_adopt:_distributions",
            Args::new([selected.clone()]),
        )
        .await?;
        let loaded = list(vec![]);
        let mut name = Val::None;
        let mut dist = Val::None;
        let mut module = Val::None;
        let mut file = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        all_3.extend(
                            world
                                .items(&world.look_up("pm.environments_adopt:_adopted_from").await?)
                                .await?,
                        );
                        all_3.push(previous.clone());
                        all_3
                    })]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let source = thing_2;
            let changed = call(world, "builtins:set", Args::default()).await?;
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "pm.environments_adopt:_distributions",
                            Args::new([source.clone()]),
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
                name = part_6;
                dist = part_7;
                if (!contains(world, &new, &name).await?)
                    || (!equal(
                        world,
                        &world
                            .get(&item(world, &new, &name).await?, "version")
                            .await?,
                        &world.get(&dist, "version").await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &changed,
                            "update",
                            Args::new([list({
                                let mut all_8 = Vec::new();
                                let mut each_9 = Each::of(world, &{
                                    let first_11 = world.get(&dist, "files").await?;
                                    if world.is_true(&first_11).await? {
                                        first_11
                                    } else {
                                        Val::tuple([])
                                    }
                                })
                                .await?;
                                while let Some(thing_10) = each_9.next(world).await? {
                                    let file_2 = thing_10;
                                    all_8.push(
                                        world
                                            .call(
                                                &call(
                                                    world,
                                                    "pm.environments_adopt:Path",
                                                    Args::new([call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([world
                                                            .call(
                                                                &dist,
                                                                "locate_file",
                                                                Args::new([file_2.clone()]),
                                                            )
                                                            .await?]),
                                                    )
                                                    .await?]),
                                                )
                                                .await?,
                                                "resolve",
                                                Args::default(),
                                            )
                                            .await?,
                                    );
                                }
                                all_8
                            })]),
                        )
                        .await?;
                }
            }
            let roots = Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([call(
                        world,
                        "pm.environments_adopt:site_packages",
                        Args::new([source.clone()]),
                    )
                    .await?]),
                )
                .await?,
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "pm.environments_adopt:site_packages",
                                Args::new([source.clone()]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ]);
            let mut each_12 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([call(world, "sys:modules.items", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let [part_14, part_15] = unpack(world, &thing_13).await?;
                name = part_14;
                module = part_15;
                file = call(
                    world,
                    "builtins:getattr",
                    Args::new([module.clone(), text("__file__"), Val::None]),
                )
                .await?;
                if world
                    .is_instance(&file, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&file, "startswith", Args::new([roots.clone()]))
                                .await?,
                        )
                        .await?
                    && (contains(
                        world,
                        &changed,
                        &world
                            .call(
                                &call(
                                    world,
                                    "pm.environments_adopt:Path",
                                    Args::new([file.clone()]),
                                )
                                .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(&loaded, "append", Args::new([name.clone()]))
                        .await?;
                }
            }
        }
        Ok(loaded.clone())
    })
}

/// `pm.environments_adopt:_replace`
fn replace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let old = locals.take("old");
        let new = locals.take("new");
        call(
            world,
            "os:pathsep.join",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(
                            &value,
                            "split",
                            Args::new([world.look_up("os:pathsep").await?]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    all_1.push(
                        if world.is_true(&part).await?
                            && (equal(
                                world,
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "pm.environments_adopt:Path",
                                            Args::new([part.clone()]),
                                        )
                                        .await?,
                                        "resolve",
                                        Args::default(),
                                    )
                                    .await?,
                                &world.call(&old, "resolve", Args::default()).await?,
                            )
                            .await?)
                        {
                            call(world, "builtins:str", Args::new([new.clone()])).await?
                        } else {
                            part.clone()
                        },
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `pm.environments_adopt:adopt`
fn adopt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let previous = locals.take("previous");
        let selected = locals.take("selected");
        let running = locals.take("running");
        let scope_1 = world.look_up("pm.environments_adopt:_adopt_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "pm.environments_adopt:_adopt",
                    Args::new([previous.clone(), selected.clone(), running.clone()]),
                )
                .await?,
            ));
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

/// `pm.environments_adopt:_adopt`
fn adopt_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let previous = locals.take("previous");
        let selected = locals.take("selected");
        let running = locals.take("running");
        let lease_generation = world
            .look_up("hermes_cli.runtime_state:lease_generation")
            .await?;
        if !equal(
            world,
            &world.call(&running, "resolve", Args::default()).await?,
            &world.call(&previous, "resolve", Args::default()).await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &world.call(&selected, "resolve", Args::default()).await?,
            &world.call(&previous, "resolve", Args::default()).await?,
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if !equal(
            world,
            &call(
                world,
                "pm.environments_adopt:venv_python_version",
                Args::new([previous.clone()]),
            )
            .await?,
            &call(
                world,
                "pm.environments_adopt:venv_python_version",
                Args::new([selected.clone()]),
            )
            .await?,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        if world
            .is_true(
                &call(
                    world,
                    "pm.environments_adopt:_loaded_from_changed",
                    Args::new([previous.clone(), selected.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(&lease_generation, "__call__", Args::new([selected.clone()]))
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "pm.environments_adopt:site_packages",
                    Args::new([previous.clone()]),
                )
                .await?,
                call(
                    world,
                    "pm.environments_adopt:site_packages",
                    Args::new([selected.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let old = part_1;
        let new = part_2;
        let new_6 = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(world, &world.look_up("sys:path").await?).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let entry = thing_5;
                all_3.push(
                    if world.is_true(&entry).await?
                        && (equal(
                            world,
                            &world
                                .call(
                                    &call(
                                        world,
                                        "pm.environments_adopt:Path",
                                        Args::new([entry.clone()]),
                                    )
                                    .await?,
                                    "resolve",
                                    Args::default(),
                                )
                                .await?,
                            &world.call(&old, "resolve", Args::default()).await?,
                        )
                        .await?)
                    {
                        call(world, "builtins:str", Args::new([new.clone()])).await?
                    } else {
                        entry.clone()
                    },
                );
            }
            all_3
        });
        put_item(
            world,
            &world.look_up("sys:path").await?,
            &slice(world, Val::None, Val::None, Val::None).await?,
            new_6,
        )
        .await?;
        let known = set(world, {
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(
                world,
                &world.call(&old, "glob", Args::new([text("*.pth")])).await?,
            )
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let pth_2 = thing_9;
                all_7.push(world.get(&pth_2, "name").await?);
            }
            all_7
        })
        .await?;
        let mut each_10 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world.call(&new, "glob", Args::new([text("*.pth")])).await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let pth = thing_11;
            if !contains(world, &known, &world.get(&pth, "name").await?).await? {
                call(
                    world,
                    "site:addpackage",
                    Args::new([
                        call(world, "builtins:str", Args::new([new.clone()])).await?,
                        world.get(&pth, "name").await?,
                        Val::None,
                    ]),
                )
                .await?;
            }
        }
        if world
            .is_true(&call(world, "os:environ.get", Args::new([text("PYTHONPATH")])).await?)
            .await?
        {
            let new_12 = call(
                world,
                "pm.environments_adopt:_replace",
                Args::new([
                    item(
                        world,
                        &world.look_up("os:environ").await?,
                        &text("PYTHONPATH"),
                    )
                    .await?,
                    old.clone(),
                    new.clone(),
                ]),
            )
            .await?;
            put_item(
                world,
                &world.look_up("os:environ").await?,
                &text("PYTHONPATH"),
                new_12,
            )
            .await?;
        }
        let new_13 = call(
            world,
            "pm.environments_adopt:_replace",
            Args::new([
                call(world, "os:environ.get", Args::new([text("PATH"), text("")])).await?,
                call(
                    world,
                    "pm.environments_adopt:venv_bin_dir",
                    Args::new([previous.clone()]),
                )
                .await?,
                call(
                    world,
                    "pm.environments_adopt:venv_bin_dir",
                    Args::new([selected.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        put_item(
            world,
            &world.look_up("os:environ").await?,
            &text("PATH"),
            new_13,
        )
        .await?;
        call(world, "importlib:invalidate_caches", Args::default()).await?;
        world
            .call(
                &world.look_up("pm.environments_adopt:_adopted_from").await?,
                "append",
                Args::new([previous.clone()]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `pm.environments_adopt:_running_and_selected`
fn running_and_selected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let running = call(
            world,
            "pm.environments_adopt:running_environment",
            Args::new([project_root.clone()]),
        )
        .await?;
        if running.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::tuple([
                running.clone(),
                call(
                    world,
                    "pm.environments_adopt:selected_venv",
                    Args::new([project_root.clone()]),
                )
                .await?,
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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
        Ok(Val::None)
    })
}

/// `pm.environments_adopt:restart_needed`
fn restart_needed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let pair = call(
            world,
            "pm.environments_adopt:_running_and_selected",
            Args::new([project_root.clone()]),
        )
        .await?;
        if pair.is_none()
            || (equal(
                world,
                &world
                    .call(
                        &item(world, &pair, &Val::Int(0)).await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                &world
                    .call(
                        &item(world, &pair, &Val::Int(1)).await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(world, &pair).await?;
        let running = part_1;
        let selected = part_2;
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("dependency generation ");
            shown_3 += &shown(world, &world.get(&selected, "parent.name").await?, ' ', "").await?;
            shown_3.push_str(" was published after this process loaded ");
            shown_3 += &shown(world, &world.get(&running, "parent.name").await?, ' ', "").await?;
            Val::from(shown_3)
        })
    })
}

/// `pm.environments_adopt:note_restart_pending`
fn note_restart_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let reason = locals.take("reason");
        put_global(
            world,
            "pm.environments_adopt",
            "_restart_pending",
            reason.clone(),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `pm.environments_adopt:restart_pending`
fn restart_pending(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("pm.environments_adopt:_restart_pending")
            .await
    })
}

/// `pm.environments_adopt:adopt_selected`
fn adopt_selected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let pair = call(
            world,
            "pm.environments_adopt:_running_and_selected",
            Args::new([project_root.clone()]),
        )
        .await?;
        Ok({
            let first_1 = Val::Bool(pair.is_none());
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "pm.environments_adopt:adopt",
                    Args::new([
                        item(world, &pair, &Val::Int(0)).await?,
                        item(world, &pair, &Val::Int(1)).await?,
                        item(world, &pair, &Val::Int(0)).await?,
                    ]),
                )
                .await?
            }
        })
    })
}

/// `pm.environments_adopt:adopt_published`
fn adopt_published(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        Ok({
            let first_2 = Val::Bool(
                !call(
                    world,
                    "pm.environments_adopt:restart_needed",
                    Args::new([project_root.clone()]),
                )
                .await?
                .is_none(),
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = call(
                        world,
                        "pm.environments_adopt:adopt_selected",
                        Args::new([project_root.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            call(
                                world,
                                "pm.environments_adopt:restart_needed",
                                Args::new([project_root.clone()]),
                            )
                            .await?
                            .is_none(),
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "pm.environments_adopt:running_environment",
        running_environment
    ),
    code!(
        "pm.environments_adopt:_shipped_environment",
        shipped_environment
    ),
    code!("pm.environments_adopt:_distributions", distributions),
    code!(
        "pm.environments_adopt:_loaded_from_changed",
        loaded_from_changed
    ),
    code!("pm.environments_adopt:_replace", replace),
    code!("pm.environments_adopt:adopt", adopt),
    code!("pm.environments_adopt:_adopt", adopt_2),
    code!(
        "pm.environments_adopt:_running_and_selected",
        running_and_selected
    ),
    code!("pm.environments_adopt:restart_needed", restart_needed),
    code!(
        "pm.environments_adopt:note_restart_pending",
        note_restart_pending
    ),
    code!("pm.environments_adopt:restart_pending", restart_pending),
    code!("pm.environments_adopt:adopt_selected", adopt_selected),
    code!("pm.environments_adopt:adopt_published", adopt_published),
];
