//! `hermes_cli.runtime_state` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.runtime_state:runtime_lock`
fn runtime_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project = locals.take("project");
        let timeout = locals.take("timeout");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.runtime_state:install_lock_paths",
                Args::new([call(
                    world,
                    "hermes_cli.runtime_state:install_state_dir",
                    Args::new([project.clone()]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        let old = part_1;
        let new = part_2;
        let scope_3 = call(
            world,
            "hermes_cli.runtime_state:moved_lock",
            Args::new([old.clone(), new.clone()]).with("timeout", timeout.clone()),
        )
        .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let held = entered_5;
            if !world.is_true(&held).await? {
                world
                    .call(
                        &world.look_up("hermes_cli.runtime_state:LOG").await?,
                        "warning",
                        Args::new([
                            text(
                                "dependency lock still held after %ss; continuing without it (%s)",
                            ),
                            timeout.clone(),
                            new.clone(),
                        ]),
                    )
                    .await?;
            }
            locals.give(held.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:install_lock_paths`
fn install_lock_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        Ok(Val::tuple([
            op(world, Op::Div, &state, &text(".install.lock")).await?,
            op(
                world,
                Op::Div,
                &op(world, Op::Div, &state, &text("locks")).await?,
                &text("install.lock"),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.runtime_state:_recover_plugin_publication`
fn recover_plugin_publication(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project = locals.take("project");
        let row = locals.take("row");
        let journal = locals.take("journal");
        let rmtree_force = world.look_up("hermes_cli.fs_utils:rmtree_force").await?;
        let [part_4, part_5, part_6] = unpack(
            world,
            &world
                .iterator(&list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &Val::tuple([text("target"), text("backup"), text("metadata")]),
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let key = thing_3;
                        all_1.push(
                            call(
                                world,
                                "hermes_cli.runtime_state:Path",
                                Args::new([item(world, &row, &key).await?]),
                            )
                            .await?,
                        );
                    }
                    all_1
                }))
                .await?,
        )
        .await?;
        let target = part_4;
        let backup = part_5;
        let metadata = part_6;
        let home = world
            .call(
                &call(
                    world,
                    "hermes_cli.runtime_state:dependency_home_root",
                    Args::default(),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.call(&target, "resolve", Args::default()).await?,
                        "is_relative_to",
                        Args::new([home.clone()]),
                    )
                    .await?,
            )
            .await?)
            || (!equal(
                world,
                &world.get(&target, "parent.name").await?,
                &text("plugins"),
            )
            .await?)
            || (!equal(
                world,
                &world.get(&backup, "parent").await?,
                &world.get(&target, "parent").await?,
            )
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&backup, "name").await?,
                            "startswith",
                            Args::new([text(".previous-")]),
                        )
                        .await?,
                )
                .await?)
            || (!equal(
                world,
                &metadata,
                &op(
                    world,
                    Op::Div,
                    &world.get(&target, "parent").await?,
                    &text(".install-metadata.json"),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("plugin publication paths escape their home")]),
                )
                .await?,
            )
            .await);
        }
        let committed = {
            let first_7 = world
                .call(&row, "get", Args::new([text("committed")]))
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                Val::Bool(
                    !equal(
                        world,
                        &call(
                            world,
                            "hermes_cli.runtime_state:_digest",
                            Args::new([call(
                                world,
                                "hermes_cli.runtime_state:runtime_facts_path",
                                Args::new([project.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                        &item(world, &row, &text("facts_before")).await?,
                    )
                    .await?,
                )
            }
        };
        if world.is_true(&committed).await? {
            if world
                .is_true(&world.call(&backup, "exists", Args::default()).await?)
                .await?
            {
                world
                    .call(
                        &rmtree_force,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.runtime_state:long_root",
                            Args::new([backup.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        } else {
            let old = if !item(world, &row, &text("metadata_before")).await?.is_none() {
                call(
                    world,
                    "base64:b64decode",
                    Args::new([item(world, &row, &text("metadata_before")).await?])
                        .with("validate", Val::Bool(true)),
                )
                .await?
            } else {
                Val::None
            };
            let current = call(
                world,
                "hermes_cli.runtime_state:_bytes",
                Args::new([metadata.clone()]),
            )
            .await?;
            let new = call(
                world,
                "base64:b64decode",
                Args::new([item(world, &row, &text("metadata_after")).await?])
                    .with("validate", Val::Bool(true)),
            )
            .await?;
            if !contains(world, &Val::tuple([old.clone(), new.clone()]), &current).await? {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("plugin metadata changed after publication; preserve it for manual recovery")])).await?).await);
            }
            if world
                .is_true(&world.call(&backup, "exists", Args::default()).await?)
                .await?
            {
                if world
                    .is_true(&world.call(&target, "exists", Args::default()).await?)
                    .await?
                {
                    world
                        .call(
                            &rmtree_force,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.runtime_state:long_root",
                                Args::new([target.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                }
                call(
                    world,
                    "os:replace",
                    Args::new([backup.clone(), target.clone()]),
                )
                .await?;
            } else if !(world
                .is_true(&item(world, &row, &text("target_existed")).await?)
                .await?)
                && world
                    .is_true(&world.call(&target, "exists", Args::default()).await?)
                    .await?
            {
                world
                    .call(
                        &rmtree_force,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.runtime_state:long_root",
                            Args::new([target.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            if !equal(world, &current, &old).await? {
                if old.is_none() {
                    world
                        .call(
                            &metadata,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                } else {
                    call(
                        world,
                        "hermes_cli.runtime_state:_atomic_bytes",
                        Args::new([metadata.clone(), old.clone()]),
                    )
                    .await?;
                }
            }
        }
        world.call(&journal, "unlink", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:config_write_locks`
fn config_write_locks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configs = locals.take("configs");
        let open_lock_file = world
            .look_up("hermes_cli.auth_store_paths:open_lock_file")
            .await?;
        let store_lock_path = Shared::of(
            world
                .look_up("hermes_cli.auth_store_paths:store_lock_path")
                .await?,
        );
        let identity = world.closure(
            "hermes_cli.runtime_state:config_write_locks.<locals>.identity",
            &[],
            config_write_locks_identity,
            vec![Param {
                name: "config",
                kind: "",
                default: None,
            }],
            &[("store_lock_path", &store_lock_path)],
        );
        let expected = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &configs).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let config = thing_3;
                new_1.put(
                    config.clone(),
                    world
                        .call(&identity, "__call__", Args::new([config.clone()]))
                        .await?,
                );
            }
            new_1.done()
        };
        let locks = set(world, {
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &world.call(&expected, "values", Args::default()).await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8, part_9] = unpack(world, &thing_6).await?;
                let _unused = part_7;
                let _current = part_8;
                let _replacement = part_9;
                let mut each_10 =
                    Each::of(world, &Val::tuple([_current.clone(), _replacement.clone()])).await?;
                while let Some(thing_11) = each_10.next(world).await? {
                    let lock = thing_11;
                    all_4.push(lock.clone());
                }
            }
            all_4
        })
        .await?;
        let scope_12 = call(world, "hermes_cli.runtime_state:ExitStack", Args::default()).await?;
        let entered_14 = enter(world, &scope_12).await?;
        let done_13 = block(async {
            let stack = entered_14;
            let held = NewDict::default().done();
            let mut each_15 = Each::of(
                world,
                &call(world, "builtins:sorted", Args::new([locks.clone()])).await?,
            )
            .await?;
            while let Some(thing_16) = each_15.next(world).await? {
                let path = thing_16;
                let handle = world
                    .call(
                        &stack,
                        "enter_context",
                        Args::new([world
                            .call(
                                &open_lock_file,
                                "__call__",
                                Args::new([path.clone(), text("a+")]),
                            )
                            .await?]),
                    )
                    .await?;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.runtime_state:_lock",
                            Args::new([world.call(&handle, "fileno", Args::default()).await?])
                                .with("wait", Val::Bool(true))
                                .with(
                                    "timeout",
                                    world
                                        .look_up(
                                            "hermes_cli.runtime_state:INSTALL_LOCK_TIMEOUT_SECONDS",
                                        )
                                        .await?,
                                ),
                        )
                        .await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:TimeoutError",
                            Args::new([{
                                let mut shown_17 = String::new();
                                shown_17.push_str("Timed out waiting for the config file lock (");
                                shown_17 += &shown(world, &path, ' ', "").await?;
                                shown_17.push_str(")");
                                Val::from(shown_17)
                            }]),
                        )
                        .await?,
                    )
                    .await);
                }
                put_item(
                    world,
                    &held,
                    &path,
                    world.call(&handle, "fileno", Args::default()).await?,
                )
                .await?;
            }
            if {
                let mut found_18 = false;
                let mut each_20 = Each::of(
                    world,
                    &world.call(&expected, "items", Args::default()).await?,
                )
                .await?;
                'search_19: while let Some(thing_21) = each_20.next(world).await? {
                    let [part_22, part_23] = unpack(world, &thing_21).await?;
                    let config = part_22;
                    let original = part_23;
                    if (!equal(
                        world,
                        &world
                            .call(&identity, "__call__", Args::new([config.clone()]))
                            .await?,
                        &original,
                    )
                    .await?)
                    {
                        found_18 = true;
                        break 'search_19;
                    }
                }
                found_18
            } || {
                let mut found_24 = false;
                let mut each_26 =
                    Each::of(world, &world.call(&held, "items", Args::default()).await?).await?;
                'search_25: while let Some(thing_27) = each_26.next(world).await? {
                    let [part_28, part_29] = unpack(world, &thing_27).await?;
                    let path_2 = part_28;
                    let fd = part_29;
                    if (!(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.runtime_state:lock_matches_path",
                                Args::new([fd.clone(), path_2.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                    {
                        found_24 = true;
                        break 'search_25;
                    }
                }
                found_24
            } {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:OSError",
                        Args::new([text("config lock path changed while waiting; retry")]),
                    )
                    .await?,
                )
                .await);
            }
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:config_write_locks.<locals>.identity`
fn config_write_locks_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let store_lock_path = locals.shared("store_lock_path");
        let entry = op(
            world,
            Op::Div,
            &world
                .call(
                    &world.get(&config, "parent").await?,
                    "resolve",
                    Args::default(),
                )
                .await?,
            &world.get(&config, "name").await?,
        )
        .await?;
        let current = world
            .call(
                &world
                    .call(
                        &store_lock_path.get(),
                        "__call__",
                        Args::new([entry.clone()]).with("append_suffix", Val::Bool(true)),
                    )
                    .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let replacement = world
            .call(
                &world
                    .call(
                        &entry,
                        "with_name",
                        Args::new([op(
                            world,
                            Op::Add,
                            &world.get(&entry, "name").await?,
                            &text(".lock"),
                        )
                        .await?]),
                    )
                    .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        Ok(Val::tuple([
            entry.clone(),
            current.clone(),
            replacement.clone(),
        ]))
    })
}

/// `hermes_cli.runtime_state:_rollback_configs`
fn rollback_configs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configs = locals.take("configs");
        let rollback = list(vec![]);
        let mut each_1 = Each::of(world, &configs).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let config = part_3;
            let previous = part_4;
            let after = part_5;
            let current = call(
                world,
                "hermes_cli.runtime_state:_digest",
                Args::new([config.clone()]),
            )
            .await?;
            let prior = if !previous.is_none() {
                world
                    .call(
                        &call(world, "hashlib:sha256", Args::new([previous.clone()])).await?,
                        "hexdigest",
                        Args::default(),
                    )
                    .await?
            } else {
                Val::None
            };
            if !contains(world, &Val::tuple([prior.clone(), after.clone()]), &current).await? {
                return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("config changed after publication began; preserve it for manual recovery")])).await?).await);
            }
            if !equal(world, &current, &prior).await? {
                world
                    .call(
                        &rollback,
                        "append",
                        Args::new([Val::tuple([
                            config.clone(),
                            previous.clone(),
                            after.clone(),
                        ])]),
                    )
                    .await?;
            }
        }
        let scope_6 = call(
            world,
            "hermes_cli.runtime_state:config_write_locks",
            Args::new([list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &rollback).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12, part_13] = unpack(world, &thing_10).await?;
                    let config_2 = part_11;
                    let _unused = part_12;
                    let _unused = part_13;
                    all_8.push(config_2.clone());
                }
                all_8
            })]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            call(
                world,
                "hermes_cli.runtime_state:restore_configs_locked",
                Args::new([rollback.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:restore_configs_locked`
fn restore_configs_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rollback = locals.take("rollback");
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &rollback).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
                let config_2 = part_5;
                let _unused = part_6;
                let after = part_7;
                if (!equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.runtime_state:_digest",
                        Args::new([config_2.clone()]),
                    )
                    .await?,
                    &after,
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "config changed during rollback; preserve it for manual recovery",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let mut each_8 = Each::of(world, &rollback).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let [part_10, part_11, part_12] = unpack(world, &thing_9).await?;
            let config = part_10;
            let previous = part_11;
            let _unused = part_12;
            if previous.is_none() {
                world
                    .call(
                        &config,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
            } else {
                call(
                    world,
                    "hermes_cli.runtime_state:_atomic_bytes",
                    Args::new([config.clone(), previous.clone()]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:recover_publication`
fn recover_publication(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project = locals.take("project");
        let journal = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.runtime_state:install_state_dir",
                Args::new([project.clone()]),
            )
            .await?,
            &text("publication.json"),
        )
        .await?;
        let data = call(
            world,
            "hermes_cli.runtime_state:_bytes",
            Args::new([journal.clone()]),
        )
        .await?;
        if data.is_none() {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let row = call(world, "json:loads", Args::new([data.clone()])).await?;
            if equal(
                world,
                &world.call(&row, "get", Args::new([text("kind")])).await?,
                &text("plugin"),
            )
            .await?
            {
                call(
                    world,
                    "hermes_cli.runtime_state:_recover_plugin_publication",
                    Args::new([project.clone(), row.clone(), journal.clone()]),
                )
                .await?;
                return Ok(Flow::Return(Val::None));
            }
            let entries = if contains(world, &row, &text("configs")).await? {
                item(world, &row, &text("configs")).await?
            } else {
                list(vec![row.clone()])
            };
            let configs = list(vec![]);
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                let config = call(
                    world,
                    "hermes_cli.runtime_state:Path",
                    Args::new([item(world, &entry, &text("config")).await?]),
                )
                .await?;
                if (!equal(
                    world,
                    &world.get(&config, "name").await?,
                    &text("config.yaml"),
                )
                .await?)
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &world.call(&config, "resolve", Args::default()).await?,
                                    "is_relative_to",
                                    Args::new([world
                                        .call(
                                            &call(
                                                world,
                                                "hermes_cli.runtime_state:dependency_home_root",
                                                Args::default(),
                                            )
                                            .await?,
                                            "resolve",
                                            Args::default(),
                                        )
                                        .await?]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("config path is outside Hermes state")]),
                        )
                        .await?,
                    )
                    .await);
                }
                let previous = if !item(world, &entry, &text("previous")).await?.is_none() {
                    call(
                        world,
                        "base64:b64decode",
                        Args::new([item(world, &entry, &text("previous")).await?])
                            .with("validate", Val::Bool(true)),
                    )
                    .await?
                } else {
                    Val::None
                };
                world
                    .call(
                        &configs,
                        "append",
                        Args::new([Val::tuple([
                            config.clone(),
                            previous.clone(),
                            world
                                .call(&entry, "get", Args::new([text("config_after")]))
                                .await?,
                        ])]),
                    )
                    .await?;
            }
            if !(world
                .is_true(
                    &world
                        .call(&row, "get", Args::new([text("committed")]))
                        .await?,
                )
                .await?)
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.runtime_state:_digest",
                        Args::new([call(
                            world,
                            "hermes_cli.runtime_state:runtime_facts_path",
                            Args::new([project.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    &item(world, &row, &text("facts_before")).await?,
                )
                .await?)
            {
                call(
                    world,
                    "hermes_cli.runtime_state:_rollback_configs",
                    Args::new([configs.clone()]),
                )
                .await?;
            }
            world.call(&journal, "unlink", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("cannot recover dependency publication: ");
                                shown_5 += &shown(world, &journal, ' ', "").await?;
                                shown_5.push_str(": ");
                                shown_5 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_5)
                            }]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:finish_publication`
fn finish_publication(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project = locals.take("project");
        let journal = op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.runtime_state:install_state_dir",
                Args::new([project.clone()]),
            )
            .await?,
            &text("publication.json"),
        )
        .await?;
        let row = call(
            world,
            "json:loads",
            Args::new([world.call(&journal, "read_bytes", Args::default()).await?]),
        )
        .await?;
        put_item(world, &row, &text("committed"), Val::Bool(true)).await?;
        call(
            world,
            "hermes_cli.runtime_state:_atomic_bytes",
            Args::new([
                journal.clone(),
                world
                    .call(
                        &call(world, "json:dumps", Args::new([row.clone()])).await?,
                        "encode",
                        Args::default(),
                    )
                    .await?,
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.runtime_state:recover_publication",
            Args::new([project.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:lease_generation`
fn lease_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let environment = locals.take("environment");
        call(
            world,
            "hermes_cli.runtime_state:lease_directory",
            Args::new([world.get(&environment, "parent").await?]),
        )
        .await
    })
}

/// `hermes_cli.runtime_state:lease_dirs`
fn lease_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.take("generation");
        let old = op(world, Op::Div, &generation, &text(".leases")).await?;
        let parent = world.get(&generation, "parent").await?;
        if equal(
            world,
            &world.get(&parent, "name").await?,
            &text("environments"),
        )
        .await?
        {
            return Ok(list(vec![
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Div,
                            &world.get(&parent, "parent").await?,
                            &text("leases"),
                        )
                        .await?,
                        &text("environments"),
                    )
                    .await?,
                    &world.get(&generation, "name").await?,
                )
                .await?,
                old.clone(),
            ]));
        }
        if (equal(
            world,
            &world.get(&parent, "name").await?,
            &text("generations"),
        )
        .await?)
            && (equal(
                world,
                &world.get(&parent, "parent.name").await?,
                &text("pm-runtime"),
            )
            .await?)
        {
            return Ok(list(vec![
                op(
                    world,
                    Op::Div,
                    &op(
                        world,
                        Op::Div,
                        &op(
                            world,
                            Op::Div,
                            &world.get(&parent, "parent.parent").await?,
                            &text("leases"),
                        )
                        .await?,
                        &text("pm-runtime"),
                    )
                    .await?,
                    &world.get(&generation, "name").await?,
                )
                .await?,
                old.clone(),
            ]));
        }
        Ok(list(vec![old.clone()]))
    })
}

/// `hermes_cli.runtime_state:_make_lease_dirs`
fn make_lease_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let leases = locals.take("leases");
        if (equal(world, &world.get(&leases, "name").await?, &text(".leases")).await?)
            || (!equal(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.look_up("os").await?,
                                text("geteuid"),
                                world.closure(
                                    "hermes_cli.runtime_state:_make_lease_dirs.<locals>.<lambda>",
                                    &[],
                                    make_lease_dirs_lambda,
                                    vec![],
                                    &[],
                                ),
                            ]),
                        )
                        .await?,
                        "__call__",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?)
        {
            world
                .call(
                    &leases,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            return Ok(Val::None);
        }
        let state = item(world, &world.get(&leases, "parents").await?, &Val::Int(2)).await?;
        let scope_1 = call(world, "hermes_cli.runtime_state:ExitStack", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let stack = entered_3;
            let flags = op(
                world,
                Op::Or,
                &op(
                    world,
                    Op::Or,
                    &world.look_up("os:O_RDONLY").await?,
                    &world.look_up("os:O_DIRECTORY").await?,
                )
                .await?,
                &world.look_up("os:O_NOFOLLOW").await?,
            )
            .await?;
            let mut parent = call(
                world,
                "os:open",
                Args::new([
                    state.clone(),
                    op(
                        world,
                        Op::And,
                        &flags,
                        &inverted(&world.look_up("os:O_NOFOLLOW").await?)?,
                    )
                    .await?,
                ]),
            )
            .await?;
            world
                .call(
                    &stack,
                    "callback",
                    Args::new([world.look_up("os:close").await?, parent.clone()]),
                )
                .await?;
            let owner = call(world, "os:fstat", Args::new([parent.clone()])).await?;
            if equal(world, &world.get(&owner, "st_uid").await?, &Val::Int(0)).await? {
                world
                    .call(
                        &leases,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let mut exc = Val::None;
            let mut each_4 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .call(&leases, "relative_to", Args::new([state.clone()]))
                            .await?,
                        "parts",
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let name = thing_5;
                let mut created = Val::Bool(true);
                let mut done_6 = block(async {
                    call(
                        world,
                        "os:mkdir",
                        Args::new([name.clone()]).with("dir_fd", parent.clone()),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_7) = &done_6 {
                    let error_7 = error_7.clone();
                    if takes(world, &error_7, &world.name("builtins:FileExistsError")?).await? {
                        done_6 = block(async {
                            created = Val::Bool(false);
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_6? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                let child = call(
                    world,
                    "os:open",
                    Args::new([name.clone(), flags.clone()]).with("dir_fd", parent.clone()),
                )
                .await?;
                world
                    .call(
                        &stack,
                        "callback",
                        Args::new([world.look_up("os:close").await?, child.clone()]),
                    )
                    .await?;
                if world.is_true(&created).await? {
                    let mut done_8 = block(async {
                        call(
                            world,
                            "os:fchown",
                            Args::new([
                                child.clone(),
                                world.get(&owner, "st_uid").await?,
                                world.get(&owner, "st_gid").await?,
                            ]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_9) = &done_8 {
                        let error_9 = error_9.clone();
                        if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                            exc = Val::from(error_9.clone());
                            done_8 = block(async {
                                let scope_10 = call(
                                    world,
                                    "hermes_cli.runtime_state:suppress",
                                    Args::new([world.name("builtins:OSError")?]),
                                )
                                .await?;
                                enter(world, &scope_10).await?;
                                let done_11 = block(async {
                                    call(
                                        world,
                                        "os:rmdir",
                                        Args::new([name.clone()]).with("dir_fd", parent.clone()),
                                    )
                                    .await?;
                                    Ok(Flow::Next)
                                })
                                .await;
                                match leave(world, &scope_10, done_11).await? {
                                    Flow::Next => {}
                                    flow @ Flow::Return(_) => return Ok(flow),
                                    flow => return Ok(flow),
                                }
                                world
                                    .set(
                                        &exc,
                                        "filename",
                                        call(world, "builtins:str", Args::new([leases.clone()]))
                                            .await?,
                                    )
                                    .await?;
                                return Err(error_9.clone());
                            })
                            .await;
                        }
                    }
                    match done_8? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                } else if equal(
                    world,
                    &world
                        .get(
                            &call(world, "os:fstat", Args::new([child.clone()])).await?,
                            "st_uid",
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?
                {
                    let scope_12 = call(
                        world,
                        "hermes_cli.runtime_state:suppress",
                        Args::new([world.name("builtins:OSError")?]),
                    )
                    .await?;
                    enter(world, &scope_12).await?;
                    let done_13 = block(async {
                        call(
                            world,
                            "os:fchown",
                            Args::new([
                                child.clone(),
                                world.get(&owner, "st_uid").await?,
                                world.get(&owner, "st_gid").await?,
                            ]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_12, done_13).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
                parent = child.clone();
            }
            return Ok(Flow::Return(Val::tuple([
                world.get(&owner, "st_uid").await?,
                world.get(&owner, "st_gid").await?,
            ])));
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

/// `hermes_cli.runtime_state:_make_lease_dirs.<locals>.<lambda>`
fn make_lease_dirs_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Int(1)) })
}

/// `hermes_cli.runtime_state:lease_directory`
fn lease_directory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.shared("generation");
        if !(world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &generation.get(), &text(".lease-managed")).await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(world.closure(
                "hermes_cli.runtime_state:lease_directory.<locals>.<lambda>",
                &[],
                lease_directory_lambda,
                vec![],
                &[],
            ));
        }
        let leases = item(
            world,
            &call(
                world,
                "hermes_cli.runtime_state:lease_dirs",
                Args::new([generation.get()]),
            )
            .await?,
            &Val::Int(0),
        )
        .await?;
        let owner = call(
            world,
            "hermes_cli.runtime_state:_make_lease_dirs",
            Args::new([leases.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.runtime_state:_prune_unlocked_leases",
            Args::new([leases.clone()]),
        )
        .await?;
        let lease = Shared::of(Val::None);
        let fd = Shared::of(Val::None);
        let mut exc = Val::None;
        loop {
            lease.set(
                op(
                    world,
                    Op::Div,
                    &leases,
                    &world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?,
                )
                .await?,
            );
            fd.set(
                call(
                    world,
                    "os:open",
                    Args::new([
                        lease.get(),
                        op(
                            world,
                            Op::Or,
                            &op(
                                world,
                                Op::Or,
                                &world.look_up("os:O_CREAT").await?,
                                &world.look_up("os:O_EXCL").await?,
                            )
                            .await?,
                            &world.look_up("os:O_RDWR").await?,
                        )
                        .await?,
                        Val::Int(384),
                    ]),
                )
                .await?,
            );
            let mut done_1 = block(async {
                call(
                    world,
                    "hermes_cli.runtime_state:_lock",
                    Args::new([fd.get()]).with("wait", Val::Bool(true)),
                )
                .await?;
                if !owner.is_none() {
                    let mut done_2 = block(async {
                        call(
                            world,
                            "os:fchown",
                            Args::new([fd.get()]).all(&owner, world).await?,
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_3) = &done_2 {
                        let error_3 = error_3.clone();
                        if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                            exc = Val::from(error_3.clone());
                            done_2 = block(async {
                                let scope_4 = call(
                                    world,
                                    "hermes_cli.runtime_state:suppress",
                                    Args::new([world.name("builtins:OSError")?]),
                                )
                                .await?;
                                enter(world, &scope_4).await?;
                                let done_5 = block(async {
                                    world.call(&lease.get(), "unlink", Args::default()).await?;
                                    Ok(Flow::Next)
                                })
                                .await;
                                match leave(world, &scope_4, done_5).await? {
                                    Flow::Next => {}
                                    flow @ Flow::Return(_) => return Ok(flow),
                                    flow => return Ok(flow),
                                }
                                world
                                    .set(
                                        &exc,
                                        "filename",
                                        call(world, "builtins:str", Args::new([lease.get()]))
                                            .await?,
                                    )
                                    .await?;
                                return Err(error_3.clone());
                            })
                            .await;
                        }
                    }
                    match done_2? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_1 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                    done_1 = block(async {
                        call(world, "os:close", Args::new([fd.get()])).await?;
                        return Err(error_6.clone());
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world
                .is_true(&world.call(&lease.get(), "exists", Args::default()).await?)
                .await?
            {
                break;
            }
            call(world, "os:close", Args::new([fd.get()])).await?;
        }
        let new_7 = op(
            world,
            Op::Add,
            &world
                .call(
                    &world.look_up("hermes_cli.runtime_state:_HELD").await?,
                    "get",
                    Args::new([generation.get(), Val::Int(0)]),
                )
                .await?,
            &Val::Int(1),
        )
        .await?;
        put_item(
            world,
            &world.look_up("hermes_cli.runtime_state:_HELD").await?,
            &generation.get(),
            new_7,
        )
        .await?;
        let release = Shared::of(Val::None);
        release.set(world.closure(
            "hermes_cli.runtime_state:lease_directory.<locals>.release",
            &[],
            lease_directory_release,
            vec![],
            &[
                ("fd", &fd),
                ("generation", &generation),
                ("lease", &lease),
                ("release", &release),
            ],
        ));
        call(world, "atexit:register", Args::new([release.get()])).await?;
        Ok(release.get())
    })
}

/// `hermes_cli.runtime_state:lease_directory.<locals>.<lambda>`
fn lease_directory_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.runtime_state:lease_directory.<locals>.release`
fn lease_directory_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fd = locals.shared("fd");
        let generation = locals.shared("generation");
        let lease = locals.shared("lease");
        let release = locals.shared("release");
        call(world, "atexit:unregister", Args::new([release.get()])).await?;
        call(world, "os:close", Args::new([fd.get()])).await?;
        if ordered(
            world,
            &world
                .call(
                    &world.look_up("hermes_cli.runtime_state:_HELD").await?,
                    "get",
                    Args::new([generation.get(), Val::Int(0)]),
                )
                .await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let own_1 = world.look_up("hermes_cli.runtime_state:_HELD").await?;
            let index_2 = generation.get();
            let new = change(
                world,
                Op::Sub,
                &item(world, &own_1, &index_2).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_1, &index_2, new).await?;
        } else {
            world
                .call(
                    &world.look_up("hermes_cli.runtime_state:_HELD").await?,
                    "pop",
                    Args::new([generation.get(), Val::None]),
                )
                .await?;
        }
        let scope_3 = call(
            world,
            "hermes_cli.runtime_state:suppress",
            Args::new([world.name("builtins:OSError")?]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            world.call(&lease.get(), "unlink", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:held_generations`
fn held_generations(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:list",
            Args::new([world.look_up("hermes_cli.runtime_state:_HELD").await?]),
        )
        .await
    })
}

/// `hermes_cli.runtime_state:collect_generations`
fn collect_generations(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project = locals.take("project");
        let min_age_seconds = locals.take("min_age_seconds");
        let leased_generations = locals.take("leased_generations");
        let named_install_state_dir = world
            .look_up("pm.environments:named_install_state_dir")
            .await?;
        let selected_venv = world.look_up("pm.environments:selected_venv").await?;
        let removed = list(vec![]);
        let root = call(
            world,
            "hermes_cli.runtime_state:install_state_dir",
            Args::new([project.clone()]),
        )
        .await?;
        if (!world
            .call(&named_install_state_dir, "__call__", Args::default())
            .await?
            .is_none())
            || !(world
                .is_true(&world.call(&root, "exists", Args::default()).await?)
                .await?)
        {
            return Ok(removed.clone());
        }
        let scope_1 = call(
            world,
            "hermes_cli.runtime_state:runtime_lock",
            Args::new([project.clone()]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let held = entered_3;
if !world.is_true(&held).await? {
return Ok(Flow::Return(removed.clone()));
}
call(world, "hermes_cli.runtime_state:recover_publication", Args::new([project.clone()])).await?;
let selected = world.call(&world.get(&world.call(&selected_venv, "__call__", Args::new([project.clone()])).await?, "parent").await?, "resolve", Args::default()).await?;
let generations = op(world, Op::Div, &root, &text("environments")).await?;
if !(world.is_true(&world.call(&generations, "is_dir", Args::default()).await?).await?) {
return Ok(Flow::Return(removed.clone()));
}
let mut exc = Val::None;
let mut each_4 = Each::of(world, &world.call(&generations, "iterdir", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let generation = thing_5;
if world.is_true(&world.call(&generation, "is_symlink", Args::default()).await?).await? || !(world.is_true(&world.call(&generation, "is_dir", Args::default()).await?).await?) || (equal(world, &world.call(&generation, "resolve", Args::default()).await?, &selected).await?) {
continue;
}
let marker = op(world, Op::Div, &generation, &text(".lease-managed")).await?;
if !(world.is_true(&world.call(&marker, "is_file", Args::default()).await?).await?) {
continue;
}
if world.is_true(&call(world, "hermes_cli.runtime_state:leases_held", Args::new([generation.clone()])).await?).await? {
if !leased_generations.is_none() {
world.call(&leased_generations, "append", Args::new([generation.clone()])).await?;
}
} else if world.is_true(&world.call(&op(world, Op::Div, &generation, &world.look_up("hermes_cli.runtime_state:INCOMPLETE_GENERATION_MARKER").await?).await?, "is_file", Args::default()).await?).await? {
let mut done_6 = block(async {
call(world, "hermes_cli.runtime_state:_remove_interrupted_build", Args::new([generation.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_7) = &done_6 {
let error_7 = error_7.clone();
if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
exc = Val::from(error_7.clone());
done_6 = block(async {
world.call(&world.look_up("hermes_cli.runtime_state:LOG").await?, "warning", Args::new([text("interrupted dependency build kept for the next collection: %s"), exc.clone()])).await?;
return Ok(Flow::Continue);
}).await;
}
}
match done_6? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
world.call(&removed, "append", Args::new([generation.clone()])).await?;
} else if ordered(world, &op(world, Op::Sub, &call(world, "time:time", Args::default()).await?, &world.get(&world.call(&marker, "stat", Args::default()).await?, "st_mtime").await?).await?, &min_age_seconds, std::cmp::Ordering::is_ge).await? {
call(world, "shutil:rmtree", Args::new([call(world, "hermes_cli.runtime_state:long_root", Args::new([generation.clone()])).await?])).await?;
world.call(&removed, "append", Args::new([generation.clone()])).await?;
}
}
call(world, "hermes_cli.runtime_state:collect_lease_dirs", Args::new([op(world, Op::Div, &op(world, Op::Div, &root, &text("leases")).await?, &text("environments")).await?, generations.clone()])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(removed.clone())
    })
}

/// `hermes_cli.runtime_state:_remove_interrupted_build`
fn remove_interrupted_build(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.take("generation");
        let markers = Val::tuple([
            op(
                world,
                Op::Div,
                &generation,
                &world
                    .look_up("hermes_cli.runtime_state:INCOMPLETE_GENERATION_MARKER")
                    .await?,
            )
            .await?,
            op(world, Op::Div, &generation, &text(".lease-managed")).await?,
        ]);
        let mut each_1 = Each::of(
            world,
            &world.call(&generation, "iterdir", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            if contains(world, &markers, &entry).await? {
                continue;
            }
            if world
                .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                .await?
                && !(world
                    .is_true(&world.call(&entry, "is_symlink", Args::default()).await?)
                    .await?)
            {
                call(
                    world,
                    "shutil:rmtree",
                    Args::new([call(
                        world,
                        "hermes_cli.runtime_state:long_root",
                        Args::new([entry.clone()]),
                    )
                    .await?]),
                )
                .await?;
            } else {
                world.call(&entry, "unlink", Args::default()).await?;
            }
        }
        if {
            let mut found_3 = false;
            let mut each_5 = Each::of(
                world,
                &world.call(&generation, "iterdir", Args::default()).await?,
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let entry_2 = thing_6;
                if (!contains(world, &markers, &entry_2).await?) {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        } {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:OSError",
                    Args::new([
                        world.look_up("errno:ENOTEMPTY").await?,
                        text("an interrupted build is still writing"),
                        call(world, "builtins:str", Args::new([generation.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await);
        }
        let mut marker = Val::None;
        let mut each_7 = Each::of(world, &markers).await?;
        while let Some(thing_8) = each_7.next(world).await? {
            marker = thing_8;
            world.call(&marker, "unlink", Args::default()).await?;
        }
        let mut done_9 = block(async {
            world.call(&generation, "rmdir", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_9 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:OSError")?).await? {
                done_9 = block(async {
                    let mut each_11 = Each::of(world, &markers).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        marker = thing_12;
                        world.call(&marker, "touch", Args::default()).await?;
                    }
                    return Err(error_10.clone());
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

/// `hermes_cli.runtime_state:leases_held`
fn leases_held(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let generation = locals.take("generation");
        call(
            world,
            "builtins:any",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.runtime_state:lease_dirs",
                        Args::new([generation.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let leases = thing_3;
                    all_1.push(
                        call(
                            world,
                            "hermes_cli.runtime_state:_prune_unlocked_leases",
                            Args::new([leases.clone()]),
                        )
                        .await?,
                    );
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.runtime_state:collect_lease_dirs`
fn collect_lease_dirs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let leases = locals.take("leases");
        let generations = locals.take("generations");
        if !(world
            .is_true(&world.call(&leases, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        }
        let mut each_1 = Each::of(
            world,
            &world.call(&leases, "iterdir", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let directory = thing_2;
            if !(world
                .is_true(
                    &world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &generations,
                                &world.get(&directory, "name").await?,
                            )
                            .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.runtime_state:_prune_unlocked_leases",
                            Args::new([directory.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                let scope_3 = call(
                    world,
                    "hermes_cli.runtime_state:suppress",
                    Args::new([world.name("builtins:OSError")?]),
                )
                .await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    world.call(&directory, "rmdir", Args::default()).await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:_open_lease_probe`
fn open_lease_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lease = locals.take("lease");
        if !equal(world, &world.look_up("os:name").await?, &text("nt")).await? {
            return call(
                world,
                "os:open",
                Args::new([lease.clone(), world.look_up("os:O_RDWR").await?]),
            )
            .await;
        }
        let ctypes = world.look_up("ctypes").await?;
        let wintypes = world.look_up("ctypes.wintypes").await?;
        let msvcrt = world.look_up("msvcrt").await?;
        let kernel32 = world
            .call(
                &ctypes,
                "WinDLL",
                Args::new([text("kernel32")]).with("use_last_error", Val::Bool(true)),
            )
            .await?;
        let new_1 = list(vec![
            world.get(&wintypes, "LPCWSTR").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&ctypes, "c_void_p").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "DWORD").await?,
            world.get(&wintypes, "HANDLE").await?,
        ]);
        world
            .set(
                &world.get(&kernel32, "CreateFileW").await?,
                "argtypes",
                new_1,
            )
            .await?;
        let new_2 = world.get(&wintypes, "HANDLE").await?;
        world
            .set(
                &world.get(&kernel32, "CreateFileW").await?,
                "restype",
                new_2,
            )
            .await?;
        let new_3 = list(vec![world.get(&wintypes, "HANDLE").await?]);
        world
            .set(
                &world.get(&kernel32, "CloseHandle").await?,
                "argtypes",
                new_3,
            )
            .await?;
        let new_4 = world.get(&wintypes, "BOOL").await?;
        world
            .set(
                &world.get(&kernel32, "CloseHandle").await?,
                "restype",
                new_4,
            )
            .await?;
        let handle = world
            .call(
                &kernel32,
                "CreateFileW",
                Args::new([
                    call(world, "builtins:str", Args::new([lease.clone()])).await?,
                    Val::Int(3_221_225_472),
                    Val::Int(7),
                    Val::None,
                    Val::Int(3),
                    Val::Int(128),
                    Val::None,
                ]),
            )
            .await?;
        if equal(
            world,
            &handle,
            &world
                .get(
                    &world
                        .call(&ctypes, "c_void_p", Args::new([Val::Int(-1)]))
                        .await?,
                    "value",
                )
                .await?,
        )
        .await?
        {
            return Err(raised(
                world,
                &world
                    .call(
                        &ctypes,
                        "WinError",
                        Args::new([world
                            .call(&ctypes, "get_last_error", Args::default())
                            .await?]),
                    )
                    .await?,
            )
            .await);
        }
        let mut done_5 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &msvcrt,
                        "open_osfhandle",
                        Args::new([
                            handle.clone(),
                            op(
                                world,
                                Op::Or,
                                &op(
                                    world,
                                    Op::Or,
                                    &world.look_up("os:O_RDWR").await?,
                                    &world.get(&world.look_up("os").await?, "O_BINARY").await?,
                                )
                                .await?,
                                &world
                                    .get(&world.look_up("os").await?, "O_NOINHERIT")
                                    .await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:BaseException")?).await? {
                done_5 = block(async {
                    world
                        .call(&kernel32, "CloseHandle", Args::new([handle.clone()]))
                        .await?;
                    return Err(error_6.clone());
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.runtime_state:_prune_unlocked_leases`
fn prune_unlocked_leases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let leases = locals.take("leases");
        let mut held = Val::Bool(false);
        let mut fd = Val::None;
        let mut each_1 = Each::of(
            world,
            &world.call(&leases, "glob", Args::new([text("*")])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let lease = thing_2;
            let mut done_3 = block(async {
                fd = call(
                    world,
                    "hermes_cli.runtime_state:_open_lease_probe",
                    Args::new([lease.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                    done_3 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                    done_3 = block(async {
                        held = Val::Bool(true);
                        return Ok(Flow::Continue);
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
            let done_5 = block(async {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.runtime_state:_lock",
                            Args::new([fd.clone()]).with("wait", Val::Bool(false)),
                        )
                        .await?,
                    )
                    .await?)
                {
                    held = Val::Bool(true);
                } else {
                    let mut done_6 = block(async {
                        world.call(&lease, "unlink", Args::default()).await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_7) = &done_6 {
                        let error_7 = error_7.clone();
                        if takes(world, &error_7, &world.name("builtins:FileNotFoundError")?)
                            .await?
                        {
                            done_6 = block(async { Ok(Flow::Next) }).await;
                        } else if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                            done_6 = block(async {
                                held = Val::Bool(true);
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_6? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Next)
            })
            .await;
            let end_8 = block(async {
                call(world, "os:close", Args::new([fd.clone()])).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_8 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(held.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.runtime_state:runtime_lock", runtime_lock),
    code!(
        "hermes_cli.runtime_state:install_lock_paths",
        install_lock_paths
    ),
    code!(
        "hermes_cli.runtime_state:_recover_plugin_publication",
        recover_plugin_publication
    ),
    code!(
        "hermes_cli.runtime_state:config_write_locks",
        config_write_locks
    ),
    code!(
        "hermes_cli.runtime_state:_rollback_configs",
        rollback_configs
    ),
    code!(
        "hermes_cli.runtime_state:restore_configs_locked",
        restore_configs_locked
    ),
    code!(
        "hermes_cli.runtime_state:recover_publication",
        recover_publication
    ),
    code!(
        "hermes_cli.runtime_state:finish_publication",
        finish_publication
    ),
    code!(
        "hermes_cli.runtime_state:lease_generation",
        lease_generation
    ),
    code!("hermes_cli.runtime_state:lease_dirs", lease_dirs),
    code!("hermes_cli.runtime_state:_make_lease_dirs", make_lease_dirs),
    code!("hermes_cli.runtime_state:lease_directory", lease_directory),
    code!(
        "hermes_cli.runtime_state:held_generations",
        held_generations
    ),
    code!(
        "hermes_cli.runtime_state:collect_generations",
        collect_generations
    ),
    code!(
        "hermes_cli.runtime_state:_remove_interrupted_build",
        remove_interrupted_build
    ),
    code!("hermes_cli.runtime_state:leases_held", leases_held),
    code!(
        "hermes_cli.runtime_state:collect_lease_dirs",
        collect_lease_dirs
    ),
    code!(
        "hermes_cli.runtime_state:_open_lease_probe",
        open_lease_probe
    ),
    code!(
        "hermes_cli.runtime_state:_prune_unlocked_leases",
        prune_unlocked_leases
    ),
];
