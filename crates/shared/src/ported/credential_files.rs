//! `terminal_backends.credential_files` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.credential_files:_get_registered`
fn get_registered(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut val = world
            .call(
                &world
                    .look_up("terminal_backends.credential_files:_registered_files_var")
                    .await?,
                "get",
                Args::new([Val::None]),
            )
            .await?;
        if val.is_none() {
            world
                .call(
                    &world
                        .look_up("terminal_backends.credential_files:_registered_files_var")
                        .await?,
                    "set",
                    Args::new([{
                        val = NewDict::default().done();
                        val.clone()
                    }]),
                )
                .await?;
        }
        Ok(val.clone())
    })
}

/// `terminal_backends.credential_files:_mount`
fn mount(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host_path = locals.take("host_path");
        let container_path = locals.take("container_path");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("host_path"),
                call(world, "builtins:str", Args::new([host_path.clone()])).await?,
            );
            new_1.put(text("container_path"), container_path.clone());
            new_1.done()
        })
    })
}

/// `terminal_backends.credential_files:_contained_host_path`
fn contained_host_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rel = locals.take("rel");
        let hermes_home = locals.take("hermes_home");
        let abs_msg = locals.take("abs_msg");
        let traversal_msg = locals.take("traversal_msg");
        if world
            .is_true(&call(world, "posixpath:isabs", Args::new([rel.clone()])).await?)
            .await?
        {
            world
                .call(
                    &world
                        .look_up("terminal_backends.credential_files:logger")
                        .await?,
                    "warning",
                    Args::new([abs_msg.clone(), rel.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        let host_path = op(world, Op::Div, &hermes_home, &rel).await?;
        let validate_within_dir = world
            .look_up("utils.path_safety:validate_within_dir")
            .await?;
        let mut containment_error = Val::None;
        if world
            .is_true(&{
                containment_error = world
                    .call(
                        &validate_within_dir,
                        "__call__",
                        Args::new([host_path.clone(), hermes_home.clone()]),
                    )
                    .await?;
                containment_error.clone()
            })
            .await?
        {
            world
                .call(
                    &world
                        .look_up("terminal_backends.credential_files:logger")
                        .await?,
                    "warning",
                    Args::new([
                        traversal_msg.clone(),
                        rel.clone(),
                        containment_error.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        world.call(&host_path, "resolve", Args::default()).await
    })
}

/// `terminal_backends.credential_files:_is_mountable_service_token`
fn is_mountable_service_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolved = locals.take("resolved");
        let hermes_home = locals.take("hermes_home");
        Ok(Val::Bool(
            (equal(
                world,
                &world.get(&resolved, "parent").await?,
                &world.call(&hermes_home, "resolve", Args::default()).await?,
            )
            .await?)
                && (contains(
                    world,
                    &world
                        .look_up("terminal_backends.credential_files:_MOUNTABLE_SERVICE_TOKENS")
                        .await?,
                    &world.get(&resolved, "name").await?,
                )
                .await?),
        ))
    })
}

/// `terminal_backends.credential_files:_read_guard_allows_mount`
fn read_guard_allows_mount(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rel = locals.take("rel");
        let resolved = locals.take("resolved");
        let hermes_home = locals.take("hermes_home");
        let refusals = locals.take("refusals");
        let [part_1, part_2, part_3] = unpack(world, &refusals).await?;
        let unavailable = part_1;
        let raised_ = part_2;
        let protected = part_3;
        if world
            .look_up("terminal_backends.credential_files:get_read_block_error")
            .await?
            .is_none()
        {
            world
                .call(
                    &world
                        .look_up("terminal_backends.credential_files:logger")
                        .await?,
                    "error",
                    Args::new([unavailable.clone(), rel.clone()]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        let mut denied = Val::None;
        let mut done_4 = block(async {
            denied = call(
                world,
                "terminal_backends.credential_files:get_read_block_error",
                Args::new([call(world, "builtins:str", Args::new([resolved.clone()])).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_4 = block(async {
                    world
                        .call(
                            &world
                                .look_up("terminal_backends.credential_files:logger")
                                .await?,
                            "exception",
                            Args::new([raised_.clone(), rel.clone()])
                                .with("exc_info", error_5.clone()),
                        )
                        .await?;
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
        if world.is_true(&denied).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "terminal_backends.credential_files:_is_mountable_service_token",
                        Args::new([resolved.clone(), hermes_home.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            world
                .call(
                    &world
                        .look_up("terminal_backends.credential_files:logger")
                        .await?,
                    "warning",
                    Args::new([protected.clone(), rel.clone()]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(true))
    })
}

/// `terminal_backends.credential_files:_is_agent_state`
fn is_agent_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rel_parts = locals.take("rel_parts");
        let mut rel = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &rel_parts).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let part = thing_3;
                all_1.push(world.call(&part, "lower", Args::default()).await?);
            }
            all_1
        });
        if equal(
            world,
            &item(
                world,
                &rel,
                &slice(world, Val::None, Val::Int(1), Val::None).await?,
            )
            .await?,
            &list(vec![world.look_up("os:pardir").await?]),
        )
        .await?
        {
            return Ok(Val::Bool(true));
        }
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([rel.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(world, &rel, &Val::Int(0)).await?,
                &text("profiles"),
            )
            .await?)
        {
            rel = item(
                world,
                &rel,
                &slice(world, Val::Int(2), Val::None, Val::None).await?,
            )
            .await?;
        }
        let rel_path = world
            .call(&text("/"), "join", Args::new([rel.clone()]))
            .await?;
        Ok({
            let first_11 = world
                .call(&rel_path, "startswith", Args::new([text("state.db-")]))
                .await?;
            if world.is_true(&first_11).await? {
                first_11
            } else {
                Val::Bool({
                    let mut found_4 = false;
                    let mut each_6 = Each::of(world, &world.iterator(&list({ let mut all_8 = Vec::new();
let mut each_9 = Each::of(world, &world.look_up("terminal_backends.credential_files:SKILL_UNMOUNTABLE_SUBPATHS").await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let s = thing_10;
all_8.push(world.call(&s, "lower", Args::default()).await?);
}
all_8 })).await?).await?;
                    'search_5: while let Some(thing_7) = each_6.next(world).await? {
                        let p = thing_7;
                        if ((equal(world, &rel_path, &p).await?)
                            || world
                                .is_true(
                                    &world
                                        .call(
                                            &rel_path,
                                            "startswith",
                                            Args::new([op(world, Op::Add, &p, &text("/")).await?]),
                                        )
                                        .await?,
                                )
                                .await?)
                        {
                            found_4 = true;
                            break 'search_5;
                        }
                    }
                    found_4
                })
            }
        })
    })
}

/// `terminal_backends.credential_files:register_credential_file`
fn register_credential_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let relative_path = locals.take("relative_path");
        let container_base = locals.take("container_base");
        let resolved = call(
            world,
            "terminal_backends.credential_files:_contained_host_path",
            Args::new([
                relative_path.clone(),
                call(
                    world,
                    "terminal_backends.credential_files:get_hermes_home",
                    Args::default(),
                )
                .await?,
                text(
                    "credential_files: rejected absolute path %r (must be relative to HERMES_HOME)",
                ),
                text("credential_files: rejected path traversal %r (%s)"),
            ]),
        )
        .await?;
        if resolved.is_none() {
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(&world.call(&resolved, "is_file", Args::default()).await?)
            .await?)
        {
            world
                .call(
                    &world
                        .look_up("terminal_backends.credential_files:logger")
                        .await?,
                    "debug",
                    Args::new([
                        text("credential_files: skipping %s (not found)"),
                        resolved.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::Bool(false));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "terminal_backends.credential_files:_read_guard_allows_mount",
                    Args::new([
                        relative_path.clone(),
                        resolved.clone(),
                        call(
                            world,
                            "terminal_backends.credential_files:get_hermes_home",
                            Args::default(),
                        )
                        .await?,
                        world
                            .look_up("terminal_backends.credential_files:_SKILL_REFUSALS")
                            .await?,
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&call(world, "terminal_backends.credential_files:_is_agent_state", Args::new([world.get(&call(world, "terminal_backends.credential_files:Path", Args::new([call(world, "posixpath:normpath", Args::new([relative_path.clone()])).await?])).await?, "parts").await?])).await?).await? || world.is_true(&call(world, "terminal_backends.credential_files:_is_agent_state", Args::new([world.get(&world.call(&resolved, "relative_to", Args::new([world.call(&call(world, "terminal_backends.credential_files:get_hermes_home", Args::default()).await?, "resolve", Args::default()).await?])).await?, "parts").await?])).await?).await? {
world.call(&world.look_up("terminal_backends.credential_files:logger").await?, "warning", Args::new([text("credential_files: refused %r — Hermes agent state is not a skill credential file"), relative_path.clone()])).await?;
return Ok(Val::Bool(false));
}
        let container_path = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&container_base, "rstrip", Args::new([text("/")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/");
            shown_1 += &shown(world, &relative_path, ' ', "").await?;
            Val::from(shown_1)
        };
        let new_2 = call(world, "builtins:str", Args::new([resolved.clone()])).await?;
        put_item(
            world,
            &call(
                world,
                "terminal_backends.credential_files:_get_registered",
                Args::default(),
            )
            .await?,
            &container_path,
            new_2,
        )
        .await?;
        world
            .call(
                &world
                    .look_up("terminal_backends.credential_files:logger")
                    .await?,
                "debug",
                Args::new([
                    text("credential_files: registered %s -> %s"),
                    resolved.clone(),
                    container_path.clone(),
                ]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `terminal_backends.credential_files:register_credential_files`
fn register_credential_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let container_base = locals.take("container_base");
        let missing = list(vec![]);
        let mut each_1 = Each::of(world, &entries).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut entry = thing_2;
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
            {
                entry = {
                    let first_4 = world.call(&entry, "get", Args::new([text("path")])).await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        {
                            let first_3 =
                                world.call(&entry, "get", Args::new([text("name")])).await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        }
                    }
                };
            } else if !(world
                .is_instance(&entry, &world.name("builtins:str")?)
                .await?)
            {
                continue;
            }
            let rel_path = world.call(&entry, "strip", Args::default()).await?;
            if world.is_true(&rel_path).await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "terminal_backends.credential_files:register_credential_file",
                            Args::new([rel_path.clone(), container_base.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                world
                    .call(&missing, "append", Args::new([rel_path.clone()]))
                    .await?;
            }
        }
        Ok(missing.clone())
    })
}

/// `terminal_backends.credential_files:_load_config_files`
fn load_config_files(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let home_key = world
            .call(&hermes_home_key, "__call__", Args::default())
            .await?;
        let cached = world
            .call(
                &world
                    .look_up("terminal_backends.credential_files:_config_files")
                    .await?,
                "get",
                Args::new([home_key.clone()]),
            )
            .await?;
        if !cached.is_none() {
            return Ok(cached.clone());
        }
        let result = list(vec![]);
        let mut done_1 = block(async {
            let load_user_config_effective = world
                .look_up("hermes_cli.config_effective:load_user_config_effective")
                .await?;
            let hermes_home = call(
                world,
                "terminal_backends.credential_files:get_hermes_home",
                Args::default(),
            )
            .await?;
            let cred_files = call(
                world,
                "terminal_backends.credential_files:cfg_get",
                Args::new([
                    world
                        .call(&load_user_config_effective, "__call__", Args::default())
                        .await?,
                    text("terminal"),
                    text("credential_files"),
                ]),
            )
            .await?;
            let mut each_2 = Each::of(
                world,
                &if world
                    .is_instance(&cred_files, &world.name("builtins:list")?)
                    .await?
                {
                    cred_files.clone()
                } else {
                    list(vec![])
                },
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let item_ = thing_3;
                let rel = if world
                    .is_instance(&item_, &world.name("builtins:str")?)
                    .await?
                {
                    world.call(&item_, "strip", Args::default()).await?
                } else {
                    text("")
                };
                if !world.is_true(&rel).await? {
                    continue;
                }
                let resolved_path = call(
                    world,
                    "terminal_backends.credential_files:_contained_host_path",
                    Args::new([
                        rel.clone(),
                        hermes_home.clone(),
                        text("credential_files: rejected absolute config path %r"),
                        text("credential_files: rejected config path traversal %r (%s)"),
                    ]),
                )
                .await?;
                if !resolved_path.is_none()
                    && world
                        .is_true(
                            &world
                                .call(&resolved_path, "is_file", Args::default())
                                .await?,
                        )
                        .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.credential_files:_read_guard_allows_mount",
                                Args::new([
                                    rel.clone(),
                                    resolved_path.clone(),
                                    hermes_home.clone(),
                                    world
                                        .look_up(
                                            "terminal_backends.credential_files:_CONFIG_REFUSALS",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                        )
                        .await?
                {
                    world
                        .call(
                            &result,
                            "append",
                            Args::new([call(
                                world,
                                "terminal_backends.credential_files:_mount",
                                Args::new([resolved_path.clone(), {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("/root/.hermes/");
                                    shown_4 += &shown(world, &rel, ' ', "").await?;
                                    Val::from(shown_4)
                                }]),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_5.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("terminal_backends.credential_files:logger")
                                .await?,
                            "warning",
                            Args::new([
                                text("Could not read terminal.credential_files from config: %s"),
                                e.clone(),
                            ]),
                        )
                        .await?;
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
        let new_6 = result.clone();
        put_item(
            world,
            &world
                .look_up("terminal_backends.credential_files:_config_files")
                .await?,
            &home_key,
            new_6,
        )
        .await?;
        Ok(result.clone())
    })
}

/// `terminal_backends.credential_files:get_credential_file_mounts`
fn get_credential_file_mounts(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mounts = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "terminal_backends.credential_files:_get_registered",
                            Args::default(),
                        )
                        .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let cp_2 = part_4;
                let hp_2 = part_5;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "terminal_backends.credential_files:Path",
                                    Args::new([hp_2.clone()]),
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
                new_1.put(cp_2.clone(), hp_2.clone());
            }
            new_1.done()
        };
        let mut each_6 = Each::of(
            world,
            &call(
                world,
                "terminal_backends.credential_files:_load_config_files",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let entry = thing_7;
            let [part_8, part_9] = unpack(
                world,
                &Val::tuple([
                    item(world, &entry, &text("container_path")).await?,
                    item(world, &entry, &text("host_path")).await?,
                ]),
            )
            .await?;
            let cp = part_8;
            let hp = part_9;
            if (!contains(world, &mounts, &cp).await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "terminal_backends.credential_files:Path",
                                    Args::new([hp.clone()]),
                                )
                                .await?,
                                "is_file",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                put_item(world, &mounts, &cp, hp.clone()).await?;
            }
        }
        Ok(list({
            let mut all_10 = Vec::new();
            let mut each_11 =
                Each::of(world, &world.call(&mounts, "items", Args::default()).await?).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                let cp_2 = part_13;
                let hp_2 = part_14;
                all_10.push(
                    call(
                        world,
                        "terminal_backends.credential_files:_mount",
                        Args::new([hp_2.clone(), cp_2.clone()]),
                    )
                    .await?,
                );
            }
            all_10
        }))
    })
}

/// `terminal_backends.credential_files:_skill_dir_roots`
fn skill_dir_roots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_base = locals.take("container_base");
        let base = world
            .call(&container_base, "rstrip", Args::new([text("/")]))
            .await?;
        let skills_dir = op(
            world,
            Op::Div,
            &call(
                world,
                "terminal_backends.credential_files:get_hermes_home",
                Args::default(),
            )
            .await?,
            &text("skills"),
        )
        .await?;
        if world
            .is_true(&world.call(&skills_dir, "is_dir", Args::default()).await?)
            .await?
        {
            locals
                .give(Val::tuple([skills_dir.clone(), {
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &base, ' ', "").await?;
                    shown_1.push_str("/skills");
                    Val::from(shown_1)
                }]))
                .await?;
        }
        let mut get_external_skills_dirs = Val::None;
        let mut get_project_skills_dirs = Val::None;
        let mut done_2 = block(async {
            get_external_skills_dirs = world
                .look_up("agent.skill_utils:get_external_skills_dirs")
                .await?;
            get_project_skills_dirs = world
                .look_up("agent.skill_utils:get_project_skills_dirs")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ImportError")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_4 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([
                    text("external_skills"),
                    world
                        .call(&get_external_skills_dirs, "__call__", Args::default())
                        .await?,
                ]),
                Val::tuple([
                    text("project_skills"),
                    world
                        .call(&get_project_skills_dirs, "__call__", Args::default())
                        .await?,
                ]),
            ]),
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let label = part_6;
            let dirs = part_7;
            drop({
                let mut each_8 = Each::of(
                    world,
                    &world
                        .iterator(&list({
                            let mut all_10 = Vec::new();
                            let mut each_11 = Each::of(
                                world,
                                &call(world, "builtins:enumerate", Args::new([dirs.clone()]))
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_12) = each_11.next(world).await? {
                                let [part_13, part_14] = unpack(world, &thing_12).await?;
                                let idx = part_13;
                                let d = part_14;
                                if !(world
                                    .is_true(&world.call(&d, "is_dir", Args::default()).await?)
                                    .await?)
                                {
                                    continue;
                                }
                                all_10.push(Val::tuple([d.clone(), {
                                    let mut shown_15 = String::new();
                                    shown_15 += &shown(world, &base, ' ', "").await?;
                                    shown_15.push_str("/");
                                    shown_15 += &shown(world, &label, ' ', "").await?;
                                    shown_15.push_str("/");
                                    shown_15 += &shown(world, &idx, ' ', "").await?;
                                    Val::from(shown_15)
                                }]));
                            }
                            all_10
                        }))
                        .await?,
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    locals.give(thing_9).await?;
                }
                Val::None
            });
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.credential_files:_walk_skill_tree`
fn walk_skill_tree(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut each_1 = Each::of(
            world,
            &call(world, "os:walk", Args::new([root.clone()])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let dirpath = part_3;
            let dirnames = part_4;
            let filenames = part_5;
            let new_9 = call(
                world,
                "builtins:sorted",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(world, &dirnames).await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let d = thing_8;
                        if !(!contains(
                            world,
                            &world
                                .look_up("terminal_backends.credential_files:EXCLUDED_SKILL_DIRS")
                                .await?,
                            &d,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_6.push(d.clone());
                    }
                    all_6
                })]),
            )
            .await?;
            put_item(
                world,
                &dirnames,
                &slice(world, Val::None, Val::None, Val::None).await?,
                new_9,
            )
            .await?;
            let base = call(
                world,
                "terminal_backends.credential_files:Path",
                Args::new([dirpath.clone()]),
            )
            .await?;
            locals
                .give(Val::tuple([
                    base.clone(),
                    list({
                        let mut all_10 = Vec::new();
                        let mut each_11 = Each::of(
                            world,
                            &world
                                .iterator(&list({
                                    let mut all_13 = Vec::new();
                                    let mut each_14 = Each::of(world, &filenames).await?;
                                    while let Some(thing_15) = each_14.next(world).await? {
                                        let n = thing_15;
                                        all_13.push(op(world, Op::Div, &base, &n).await?);
                                    }
                                    all_13
                                }))
                                .await?,
                        )
                        .await?;
                        while let Some(thing_12) = each_11.next(world).await? {
                            let f = thing_12;
                            if !(!(world
                                .is_true(&world.call(&f, "is_symlink", Args::default()).await?)
                                .await?)
                                && world
                                    .is_true(&world.call(&f, "is_file", Args::default()).await?)
                                    .await?)
                            {
                                continue;
                            }
                            all_10.push(f.clone());
                        }
                        all_10
                    }),
                ]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.credential_files:get_skills_directory_mount`
fn get_skills_directory_mount(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_base = locals.take("container_base");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "terminal_backends.credential_files:_skill_dir_roots",
                    Args::new([container_base.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let d = part_4;
                let cp = part_5;
                all_1.push(
                    call(
                        world,
                        "terminal_backends.credential_files:_mount",
                        Args::new([
                            call(
                                world,
                                "terminal_backends.credential_files:_safe_skills_path",
                                Args::new([d.clone()]),
                            )
                            .await?,
                            cp.clone(),
                        ]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `terminal_backends.credential_files:_safe_skills_path`
fn safe_skills_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skills_dir = locals.take("skills_dir");
        let symlinks = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&skills_dir, "rglob", Args::new([text("*")]))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world
                    .is_true(&world.call(&p, "is_symlink", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        });
        if !world.is_true(&symlinks).await? {
            return call(world, "builtins:str", Args::new([skills_dir.clone()])).await;
        }
        let mut each_4 = Each::of(world, &symlinks).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let link = thing_5;
            world
                .call(
                    &world
                        .look_up("terminal_backends.credential_files:logger")
                        .await?,
                    "warning",
                    Args::new([
                        text("credential_files: skipping symlink in skills dir: %s -> %s"),
                        link.clone(),
                        call(world, "os:readlink", Args::new([link.clone()])).await?,
                    ]),
                )
                .await?;
        }
        let atexit = world.look_up("atexit").await?;
        let shutil = Shared::of(world.look_up("shutil").await?);
        let tempfile = world.look_up("tempfile").await?;
        if world
            .is_true(
                &world
                    .look_up("terminal_backends.credential_files:_safe_skills_tempdir")
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("terminal_backends.credential_files:_safe_skills_tempdir")
                                .await?,
                            "is_dir",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &shutil.get(),
                    "rmtree",
                    Args::new([world
                        .look_up("terminal_backends.credential_files:_safe_skills_tempdir")
                        .await?])
                    .with("ignore_errors", Val::Bool(true)),
                )
                .await?;
        }
        let value_6 = call(
            world,
            "terminal_backends.credential_files:Path",
            Args::new([world
                .call(
                    &tempfile,
                    "mkdtemp",
                    Args::default().with("prefix", text("hermes-skills-safe-")),
                )
                .await?]),
        )
        .await?;
        let safe_dir = Shared::of(value_6.clone());
        put_global(
            world,
            "terminal_backends.credential_files",
            "_safe_skills_tempdir",
            value_6.clone(),
        )
        .await?;
        let mut item_ = Val::None;
        let mut each_7 = Each::of(
            world,
            &call(
                world,
                "terminal_backends.credential_files:_walk_skill_tree",
                Args::new([skills_dir.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let base = part_9;
            let files = part_10;
            world
                .call(
                    &op(
                        world,
                        Op::Div,
                        &safe_dir.get(),
                        &world
                            .call(&base, "relative_to", Args::new([skills_dir.clone()]))
                            .await?,
                    )
                    .await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            let mut each_11 = Each::of(world, &files).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                item_ = thing_12;
                world
                    .call(
                        &shutil.get(),
                        "copy2",
                        Args::new([
                            call(world, "builtins:str", Args::new([item_.clone()])).await?,
                            call(
                                world,
                                "builtins:str",
                                Args::new([op(
                                    world,
                                    Op::Div,
                                    &safe_dir.get(),
                                    &world
                                        .call(
                                            &item_,
                                            "relative_to",
                                            Args::new([skills_dir.clone()]),
                                        )
                                        .await?,
                                )
                                .await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &atexit,
                "register",
                Args::new([world.closure(
                    "terminal_backends.credential_files:_safe_skills_path.<locals>.<lambda>",
                    &[],
                    safe_skills_path_lambda,
                    vec![],
                    &[("safe_dir", &safe_dir), ("shutil", &shutil)],
                )]),
            )
            .await?;
        world
            .call(
                &world
                    .look_up("terminal_backends.credential_files:logger")
                    .await?,
                "info",
                Args::new([
                    text("credential_files: created symlink-safe skills copy at %s"),
                    safe_dir.get(),
                ]),
            )
            .await?;
        call(world, "builtins:str", Args::new([safe_dir.get()])).await
    })
}

/// `terminal_backends.credential_files:_safe_skills_path.<locals>.<lambda>`
fn safe_skills_path_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let safe_dir = locals.shared("safe_dir");
        let shutil = locals.shared("shutil");
        Ok({
            let first_1 = world
                .call(&safe_dir.get(), "is_dir", Args::default())
                .await?;
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &shutil.get(),
                        "rmtree",
                        Args::new([safe_dir.get()]).with("ignore_errors", Val::Bool(true)),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `terminal_backends.credential_files:iter_skills_files`
fn iter_skills_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_base = locals.take("container_base");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "terminal_backends.credential_files:_skill_dir_roots",
                    Args::new([container_base.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let host_dir = part_4;
                let container_root = part_5;
                let mut each_6 = Each::of(
                    world,
                    &call(
                        world,
                        "terminal_backends.credential_files:_walk_skill_tree",
                        Args::new([host_dir.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_7) = each_6.next(world).await? {
                    let [part_8, part_9] = unpack(world, &thing_7).await?;
                    let _base = part_8;
                    let files = part_9;
                    let mut each_10 = Each::of(world, &files).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let item_ = thing_11;
                        let mut each_12 = Each::of(
                            world,
                            &Val::tuple([world
                                .call(
                                    &world
                                        .call(&item_, "relative_to", Args::new([host_dir.clone()]))
                                        .await?,
                                    "as_posix",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?;
                        while let Some(thing_13) = each_12.next(world).await? {
                            let rel = thing_13;
                            all_1.push({
                                let new_14 = NewDict::default();
                                new_14
                                    .all(
                                        &call(
                                            world,
                                            "terminal_backends.credential_files:_mount",
                                            Args::new([item_.clone(), {
                                                let mut shown_15 = String::new();
                                                shown_15 +=
                                                    &shown(world, &container_root, ' ', "").await?;
                                                shown_15.push_str("/");
                                                shown_15 += &shown(world, &rel, ' ', "").await?;
                                                Val::from(shown_15)
                                            }]),
                                        )
                                        .await?,
                                        world,
                                    )
                                    .await?;
                                new_14.put(text("skill_path"), rel.clone());
                                new_14.done()
                            });
                        }
                    }
                }
            }
            all_1
        }))
    })
}

/// `terminal_backends.credential_files:_cache_dir_roots`
fn cache_dir_roots(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_base = locals.take("container_base");
        let create_missing = locals.take("create_missing");
        let base = world
            .call(&container_base, "rstrip", Args::new([text("/")]))
            .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("terminal_backends.credential_files:_CACHE_DIRS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let new_subpath = part_3;
            let old_name = part_4;
            let host_dir = call(
                world,
                "terminal_backends.credential_files:get_hermes_dir",
                Args::new([new_subpath.clone(), old_name.clone()]),
            )
            .await?;
            if !(world
                .is_true(&world.call(&host_dir, "is_dir", Args::default()).await?)
                .await?)
            {
                if !world.is_true(&create_missing).await? {
                    continue;
                }
                let mut done_5 = block(async {
                    world
                        .call(
                            &host_dir,
                            "mkdir",
                            Args::default()
                                .with("parents", Val::Bool(true))
                                .with("exist_ok", Val::Bool(true)),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                        done_5 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            locals
                .give(Val::tuple([host_dir.clone(), {
                    let mut shown_7 = String::new();
                    shown_7 += &shown(world, &base, ' ', "").await?;
                    shown_7.push_str("/");
                    shown_7 += &shown(world, &new_subpath, ' ', "").await?;
                    Val::from(shown_7)
                }]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.credential_files:get_cache_directory_mounts`
fn get_cache_directory_mounts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_base = locals.take("container_base");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "terminal_backends.credential_files:_cache_dir_roots",
                    Args::new([container_base.clone()]).with("create_missing", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let h = part_4;
                let c = part_5;
                all_1.push(
                    call(
                        world,
                        "terminal_backends.credential_files:_mount",
                        Args::new([h.clone(), c.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        }))
    })
}

/// `terminal_backends.credential_files:_remap_cache_path`
fn remap_cache_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let container_base = locals.take("container_base");
        let src = locals.take("src");
        let dst = locals.take("dst");
        let join = locals.take("join");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "terminal_backends.credential_files:get_cache_directory_mounts",
                Args::default().with("container_base", container_base.clone()),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mount = thing_2;
            if world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "terminal_backends.credential_files:Path",
                                Args::new([path.clone()]),
                            )
                            .await?,
                            "is_relative_to",
                            Args::new([item(world, &mount, &src).await?]),
                        )
                        .await?,
                )
                .await?
            {
                return world
                    .call(
                        &join,
                        "__call__",
                        Args::new([
                            item(world, &mount, &dst).await?,
                            world
                                .call(
                                    &call(
                                        world,
                                        "terminal_backends.credential_files:Path",
                                        Args::new([path.clone()]),
                                    )
                                    .await?,
                                    "relative_to",
                                    Args::new([item(world, &mount, &src).await?]),
                                )
                                .await?,
                        ]),
                    )
                    .await;
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.credential_files:map_cache_path_to_container`
fn map_cache_path_to_container(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host_path = locals.take("host_path");
        let container_base = locals.take("container_base");
        let join = world.closure(
            "terminal_backends.credential_files:map_cache_path_to_container.<locals>.join",
            &[],
            map_cache_path_to_container_join,
            vec![
                Param {
                    name: "root",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "rel",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        let mapped = call(
            world,
            "terminal_backends.credential_files:_remap_cache_path",
            Args::new([
                host_path.clone(),
                container_base.clone(),
                text("host_path"),
                text("container_path"),
                join.clone(),
            ]),
        )
        .await?;
        if !mapped.is_none() {
            return Ok(mapped.clone());
        }
        let mut done_1 = block(async {
            let real = world
                .call(
                    &call(
                        world,
                        "terminal_backends.credential_files:Path",
                        Args::new([host_path.clone()]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "terminal_backends.credential_files:get_cache_directory_mounts",
                    Args::default().with("container_base", container_base.clone()),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let mount = thing_3;
                let root = world
                    .call(
                        &call(
                            world,
                            "terminal_backends.credential_files:Path",
                            Args::new([item(world, &mount, &text("host_path")).await?]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(&real, "is_relative_to", Args::new([root.clone()]))
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &join,
                                "__call__",
                                Args::new([
                                    item(world, &mount, &text("container_path")).await?,
                                    world
                                        .call(&real, "relative_to", Args::new([root.clone()]))
                                        .await?,
                                ]),
                            )
                            .await?,
                    ));
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:RuntimeError")?,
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
        Ok(Val::None)
    })
}

/// `terminal_backends.credential_files:map_cache_path_to_container.<locals>.join`
fn map_cache_path_to_container_join(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let rel = locals.take("rel");
        call(
            world,
            "posixpath:join",
            Args::new([
                root.clone(),
                world.call(&rel, "as_posix", Args::default()).await?,
            ]),
        )
        .await
    })
}

/// `terminal_backends.credential_files:from_agent_visible_cache_path`
fn from_agent_visible_cache_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_path = locals.take("container_path");
        let container_base = locals.take("container_base");
        if !equal(
            world,
            &call(
                world,
                "terminal_backends.credential_files:_terminal_backend",
                Args::default(),
            )
            .await?,
            &text("docker"),
        )
        .await?
        {
            return Ok(container_path.clone());
        }
        let mapped = call(world, "terminal_backends.credential_files:_remap_cache_path", Args::new([container_path.clone(), container_base.clone(), text("container_path"), text("host_path"), world.closure("terminal_backends.credential_files:from_agent_visible_cache_path.<locals>.<lambda>", &[], from_agent_visible_cache_path_lambda, vec![Param { name: "root", kind: "", default: None }, Param { name: "rel", kind: "", default: None }], &[])])).await?;
        Ok(if !mapped.is_none() {
            mapped.clone()
        } else {
            container_path.clone()
        })
    })
}

/// `terminal_backends.credential_files:from_agent_visible_cache_path.<locals>.<lambda>`
fn from_agent_visible_cache_path_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let rel = locals.take("rel");
        Ok(call(
            world,
            "builtins:str",
            Args::new([op(
                world,
                Op::Div,
                &call(
                    world,
                    "terminal_backends.credential_files:Path",
                    Args::new([root.clone()]),
                )
                .await?,
                &rel,
            )
            .await?]),
        )
        .await?)
    })
}

/// `terminal_backends.credential_files:_terminal_backend`
fn terminal_backend(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let terminal_env = world
            .look_up("terminal_backends.terminal_scope:terminal_env")
            .await?;
        world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = world
                                .call(&terminal_env, "__call__", Args::new([text("TERMINAL_ENV")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("local")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await
    })
}

/// `terminal_backends.credential_files:_docker_cache_path`
fn docker_cache_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host_path = locals.take("host_path");
        let mapped = locals.take("mapped");
        let task_id = locals.take("task_id");
        let terminal_tool = world.look_up("tools.terminal_tool").await?;
        if world
            .is_true(
                &world
                    .call(
                        &terminal_tool,
                        "_docker_session_isolation_enabled",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        if mapped.is_none() {
            return Ok(host_path.clone());
        }
        let task = {
            let first_1 = task_id.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "terminal_backends.credential_files:bound_terminal_task",
                    Args::default(),
                )
                .await?
            }
        };
        let key = world
            .call(
                &terminal_tool,
                "_resolve_container_task_id",
                Args::new([task.clone()]),
            )
            .await?;
        let backends = world
            .call(
                &terminal_tool,
                "_planned_backends",
                Args::new([task.clone()]),
            )
            .await?;
        let mut env = Val::None;
        let scope_2 = world.get(&terminal_tool, "_env_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            env = world
                .call(
                    &terminal_tool,
                    "_cached_env_on_backend",
                    Args::new([key.clone(), backends.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mounts = call(
            world,
            "builtins:getattr",
            Args::new([env.clone(), text("cache_mounts"), Val::None]),
        )
        .await?;
        if mounts.is_none() {
            return Ok(mapped.clone());
        }
        let path = world
            .call(
                &call(
                    world,
                    "terminal_backends.credential_files:Path",
                    Args::new([host_path.clone()]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let mut each_4 =
            Each::of(world, &world.call(&mounts, "items", Args::default()).await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let src = part_6;
            let dst = part_7;
            let root = world
                .call(
                    &call(
                        world,
                        "terminal_backends.credential_files:Path",
                        Args::new([src.clone()]),
                    )
                    .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&path, "is_relative_to", Args::new([root.clone()]))
                        .await?,
                )
                .await?
            {
                return call(
                    world,
                    "posixpath:join",
                    Args::new([
                        dst.clone(),
                        world
                            .call(
                                &world
                                    .call(&path, "relative_to", Args::new([root.clone()]))
                                    .await?,
                                "as_posix",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.credential_files:to_agent_visible_cache_path`
fn to_agent_visible_cache_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host_path = locals.take("host_path");
        let mut container_base = locals.take("container_base");
        let task_id = locals.take("task_id");
        let host_spill = locals.take("host_spill");
        let ensure_terminal_env_bridged = world
            .look_up("tools.terminal_tool:_ensure_terminal_env_bridged")
            .await?;
        world
            .call(&ensure_terminal_env_bridged, "__call__", Args::default())
            .await?;
        let backend = call(
            world,
            "terminal_backends.credential_files:_terminal_backend",
            Args::default(),
        )
        .await?;
        if contains(
            world,
            &world
                .look_up("terminal_backends.credential_files:_HOME_RELATIVE_BACKENDS")
                .await?,
            &backend,
        )
        .await?
        {
            container_base = text("~/.hermes");
        } else if !contains(
            world,
            &Val::tuple([text("docker"), text("modal")]),
            &backend,
        )
        .await?
        {
            let mut plugin_base = Val::None;
            let mut done_1 = block(async {
                let provider_flag = world
                    .look_up("agent.terminal_env_registry:provider_flag")
                    .await?;
                plugin_base = world
                    .call(
                        &provider_flag,
                        "__call__",
                        Args::new([backend.clone(), text("cache_path_base"), Val::None]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        plugin_base = Val::None;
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
            if !world.is_true(&plugin_base).await? {
                return Ok(host_path.clone());
            }
            container_base = call(world, "builtins:str", Args::new([plugin_base.clone()])).await?;
        }
        let mapped = call(
            world,
            "terminal_backends.credential_files:map_cache_path_to_container",
            Args::new([host_path.clone()]).with("container_base", container_base.clone()),
        )
        .await?;
        if (equal(world, &backend, &text("docker")).await?) && (!mapped.is_none() || world.is_true(&host_spill).await? || world.is_true(&world.call(&world.call(&call(world, "terminal_backends.credential_files:Path", Args::new([host_path.clone()])).await?, "resolve", Args::default()).await?, "is_relative_to", Args::new([op(world, Op::Div, &world.call(&call(world, "terminal_backends.credential_files:get_default_hermes_root", Args::default()).await?, "resolve", Args::default()).await?, &text("composer-pastes")).await?])).await?).await?) {
return call(world, "terminal_backends.credential_files:_docker_cache_path", Args::new([host_path.clone(), mapped.clone(), task_id.clone()])).await;
}
        Ok(if !mapped.is_none() {
            mapped.clone()
        } else {
            host_path.clone()
        })
    })
}

/// `terminal_backends.credential_files:iter_cache_files`
fn iter_cache_files(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let container_base = locals.take("container_base");
        let generated_cutoff = op(
            world,
            Op::Sub,
            &call(world, "time:time", Args::default()).await?,
            &op(
                world,
                Op::Mul,
                &world
                    .look_up("terminal_backends.credential_files:MEDIA_CACHE_MAX_AGE_HOURS")
                    .await?,
                &Val::Int(3600),
            )
            .await?,
        )
        .await?;
        let gen_root = {
            let mut shown_1 = String::new();
            shown_1 += &shown(
                world,
                &world
                    .call(&container_base, "rstrip", Args::new([text("/")]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("/");
            shown_1 += &shown(
                world,
                &world
                    .look_up("terminal_backends.credential_files:_GENERATED_CACHE")
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let entries = list(vec![]);
        let mut item_ = Val::None;
        let mut st = Val::None;
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "terminal_backends.credential_files:_cache_dir_roots",
                Args::new([container_base.clone()]).with("create_missing", Val::Bool(false)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let host_dir = part_4;
            let root = part_5;
            let mut each_6 = Each::of(
                world,
                &world
                    .call(&host_dir, "rglob", Args::new([text("*")]))
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                item_ = thing_7;
                let mut done_8 = block(async {
                    st = world.call(&item_, "lstat", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_8 {
                    let error_9 = error_9.clone();
                    if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                        done_8 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_8? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if world
                    .is_true(
                        &call(
                            world,
                            "stat:S_ISREG",
                            Args::new([world.get(&st, "st_mode").await?]),
                        )
                        .await?,
                    )
                    .await?
                    && ((!equal(world, &root, &gen_root).await?)
                        || (ordered(
                            world,
                            &world.get(&st, "st_mtime").await?,
                            &generated_cutoff,
                            std::cmp::Ordering::is_ge,
                        )
                        .await?))
                {
                    world
                        .call(
                            &entries,
                            "append",
                            Args::new([call(
                                world,
                                "terminal_backends.credential_files:_mount",
                                Args::new([item_.clone(), {
                                    let mut shown_10 = String::new();
                                    shown_10 += &shown(world, &root, ' ', "").await?;
                                    shown_10.push_str("/");
                                    shown_10 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &item_,
                                                "relative_to",
                                                Args::new([host_dir.clone()]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_10)
                                }]),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
        }
        Ok(entries.clone())
    })
}

/// `terminal_backends.credential_files:clear_credential_files`
fn clear_credential_files(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &call(
                    world,
                    "terminal_backends.credential_files:_get_registered",
                    Args::default(),
                )
                .await?,
                "clear",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "terminal_backends.credential_files:_get_registered",
        get_registered
    ),
    code!("terminal_backends.credential_files:_mount", mount),
    code!(
        "terminal_backends.credential_files:_contained_host_path",
        contained_host_path
    ),
    code!(
        "terminal_backends.credential_files:_is_mountable_service_token",
        is_mountable_service_token
    ),
    code!(
        "terminal_backends.credential_files:_read_guard_allows_mount",
        read_guard_allows_mount
    ),
    code!(
        "terminal_backends.credential_files:_is_agent_state",
        is_agent_state
    ),
    code!(
        "terminal_backends.credential_files:register_credential_file",
        register_credential_file
    ),
    code!(
        "terminal_backends.credential_files:register_credential_files",
        register_credential_files
    ),
    code!(
        "terminal_backends.credential_files:_load_config_files",
        load_config_files
    ),
    code!(
        "terminal_backends.credential_files:get_credential_file_mounts",
        get_credential_file_mounts
    ),
    code!(
        "terminal_backends.credential_files:_skill_dir_roots",
        skill_dir_roots
    ),
    code!(
        "terminal_backends.credential_files:_walk_skill_tree",
        walk_skill_tree
    ),
    code!(
        "terminal_backends.credential_files:get_skills_directory_mount",
        get_skills_directory_mount
    ),
    code!(
        "terminal_backends.credential_files:_safe_skills_path",
        safe_skills_path
    ),
    code!(
        "terminal_backends.credential_files:iter_skills_files",
        iter_skills_files
    ),
    code!(
        "terminal_backends.credential_files:_cache_dir_roots",
        cache_dir_roots
    ),
    code!(
        "terminal_backends.credential_files:get_cache_directory_mounts",
        get_cache_directory_mounts
    ),
    code!(
        "terminal_backends.credential_files:_remap_cache_path",
        remap_cache_path
    ),
    code!(
        "terminal_backends.credential_files:map_cache_path_to_container",
        map_cache_path_to_container
    ),
    code!(
        "terminal_backends.credential_files:from_agent_visible_cache_path",
        from_agent_visible_cache_path
    ),
    code!(
        "terminal_backends.credential_files:_terminal_backend",
        terminal_backend
    ),
    code!(
        "terminal_backends.credential_files:_docker_cache_path",
        docker_cache_path
    ),
    code!(
        "terminal_backends.credential_files:to_agent_visible_cache_path",
        to_agent_visible_cache_path
    ),
    code!(
        "terminal_backends.credential_files:iter_cache_files",
        iter_cache_files
    ),
    code!(
        "terminal_backends.credential_files:clear_credential_files",
        clear_credential_files
    ),
];
