//! `hermes_cli.config_backend` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_backend:ConfigBackend.read_user_doc`
fn config_backend_read_user_doc(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.read_user_doc_readonly`
fn config_backend_read_user_doc_readonly(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.version`
fn config_backend_version(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.cache_version`
fn config_backend_cache_version(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.exists`
fn config_backend_exists(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.probe_readable`
fn config_backend_probe_readable(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.write_changes`
fn config_backend_write_changes(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.locked`
fn config_backend_locked(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.supports_file_tooling`
fn config_backend_supports_file_tooling(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.honors_managed_config`
fn config_backend_honors_managed_config(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.boot`
fn config_backend_boot(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.protected_env_names`
fn config_backend_protected_env_names(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.deployment_env_names`
fn config_backend_deployment_env_names(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.bootstrap_env_names`
fn config_backend_bootstrap_env_names(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.preserve_read_base`
fn config_backend_preserve_read_base(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.doctor_warnings`
fn config_backend_doctor_warnings(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.apply_in_memory`
fn config_backend_apply_in_memory(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.describe`
fn config_backend_describe(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigBackend.destination`
fn config_backend_destination(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.config_backend:ConfigWriteError.__init__`
fn config_write_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let code_ = locals.take("code");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.config_backend:ConfigWriteError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([message.clone()]),
            )
            .await?;
        world.set(&this, "code", code_.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:ConfigVersionConflictError.__init__`
fn config_version_conflict_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.config_backend:ConfigVersionConflictError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([message.clone()]).with("code", text("config_version_conflict")),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:ConfigLockedError.__init__`
fn config_locked_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        let locked_by = locals.take("locked_by");
        let message = locals.take("message");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.config_backend:ConfigLockedError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([{
                    let first_2 = message.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let mut shown_1 = String::new();
                            shown_1 += &shown(world, &path, ' ', "").await?;
                            shown_1.push_str(" is locked by the ");
                            shown_1 += &shown(world, &locked_by, ' ', "").await?;
                            shown_1.push_str(" level");
                            Val::from(shown_1)
                        }
                    }
                }])
                .with("code", text("config_key_locked")),
            )
            .await?;
        world.set(&this, "path", path.clone()).await?;
        world.set(&this, "locked_by", locked_by.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:ConfigValueError.__init__`
fn config_value_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let message = locals.take("message");
        let code_ = locals.take("code");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value("hermes_cli.config_backend:ConfigValueError"),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::new([message.clone()]).with("code", code_.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:ConfigIgnoredError.__init__`
fn config_ignored_error_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.call(&call(world, "builtins:super", Args::new([world.class_value("hermes_cli.config_backend:ConfigIgnoredError"), this.clone()])).await?, "__init__", Args::new([text("config.yaml is ignored in this run (--ignore-user-config, --safe-mode): start Hermes without it to change settings")]).with("code", text("config_ignored"))).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:nixos_manages_config_mode`
fn nixos_manages_config_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        Ok(Val::Bool(
            (equal(
                world,
                &world.get(&path, "name").await?,
                &world
                    .look_up("hermes_cli.config_backend:CONFIG_FILENAME")
                    .await?,
            )
            .await?)
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_backend:file_mode_manager",
                        Args::new([path.clone()]),
                    )
                    .await?,
                    &text("nixos"),
                )
                .await?),
        ))
    })
}

/// `hermes_cli.config_backend:finish_interactive_config_save`
fn finish_interactive_config_save(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_backend:nixos_manages_config_mode",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?)
        {
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([
                    world.name("builtins:OSError")?,
                    world.name("builtins:NotImplementedError")?,
                ]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                call(world, "os:chmod", Args::new([path.clone(), Val::Int(384)])).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:path_write_lock`
fn path_write_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target_path = locals.take("target_path");
        let label = locals.take("label");
        let file_lock = world.look_up("hermes_cli.auth:_file_lock").await?;
        let resolved_key = world
            .look_up("hermes_cli.auth_store_paths:_resolved_key")
            .await?;
        let store_lock_path = world
            .look_up("hermes_cli.auth_store_paths:store_lock_path")
            .await?;
        let lock_matches_path = world.look_up("pm.filesystem:lock_matches_path").await?;
        let mut holder = Val::None;
        let mut handle = Val::None;
        let mut current = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            let lock_path = world
                .call(
                    &store_lock_path,
                    "__call__",
                    Args::new([target_path.clone()]).with("append_suffix", Val::Bool(true)),
                )
                .await?;
            let key = world
                .call(&resolved_key, "__call__", Args::new([lock_path.clone()]))
                .await?;
            let scope_3 = world
                .look_up("hermes_cli.config_backend:_WRITE_LOCK_GUARD")
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                holder = world
                    .call(
                        &world
                            .look_up("hermes_cli.config_backend:_WRITE_LOCK_HOLDERS")
                            .await?,
                        "setdefault",
                        Args::new([
                            key.clone(),
                            call(world, "threading:local", Args::default()).await?,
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
            let message = {
                let mut shown_5 = String::new();
                shown_5.push_str("Timed out waiting for the ");
                shown_5 += &shown(world, &label, ' ', "").await?;
                shown_5.push_str(" file lock (");
                shown_5 += &shown(world, &target_path, ' ', "").await?;
                shown_5.push_str(")");
                Val::from(shown_5)
            };
            let scope_6 = world
                .call(
                    &file_lock,
                    "__call__",
                    Args::new([
                        lock_path.clone(),
                        holder.clone(),
                        Val::Float(15.0),
                        message.clone(),
                    ]),
                )
                .await?;
            let entered_8 = enter(world, &scope_6).await?;
            let done_7 = block(async {
                handle = entered_8;
                current = world
                    .call(
                        &store_lock_path,
                        "__call__",
                        Args::new([target_path.clone()]).with("append_suffix", Val::Bool(true)),
                    )
                    .await?;
                if (equal(
                    world,
                    &world
                        .call(&resolved_key, "__call__", Args::new([current.clone()]))
                        .await?,
                    &key,
                )
                .await?)
                    && (handle.is_none()
                        || world
                            .is_true(
                                &world
                                    .call(
                                        &lock_matches_path,
                                        "__call__",
                                        Args::new([
                                            world.call(&handle, "fileno", Args::default()).await?,
                                            current.clone(),
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?)
                {
                    locals.give(Val::None).await?;
                    return Ok(Flow::Return(Val::None));
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        return Err(raised(
            world,
            &call(
                world,
                "builtins:OSError",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("The ");
                    shown_9 += &shown(world, &label, ' ', "").await?;
                    shown_9.push_str(" lock path kept changing (");
                    shown_9 += &shown(world, &target_path, ' ', "").await?;
                    shown_9.push_str(")");
                    Val::from(shown_9)
                }]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.config_backend:FileBackend.write_path`
fn file_backend_write_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let changes = locals.take("changes");
        let utils = world.look_up("utils").await?;
        let atomic_roundtrip_yaml_patch = world
            .look_up("utils.files:atomic_roundtrip_yaml_patch")
            .await?;
        if !world.get(&changes, "document").await?.is_none() {
            world
                .call(
                    &utils,
                    "atomic_roundtrip_yaml_save",
                    Args::new([path.clone(), world.get(&changes, "document").await?]).with(
                        "extra_content_on_create",
                        world.get(&changes, "extra_content_on_create").await?,
                    ),
                )
                .await?;
        }
        if world.is_true(&world.get(&changes, "set").await?).await?
            || world.is_true(&world.get(&changes, "unset").await?).await?
        {
            if (equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&changes, "set").await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?)
                && !(world.is_true(&world.get(&changes, "unset").await?).await?)
            {
                let [part_1] = unpack(
                    world,
                    &world
                        .call(&world.get(&changes, "set").await?, "items", Args::default())
                        .await?,
                )
                .await?;
                let [part_2, part_3] = unpack(world, &part_1).await?;
                let key = part_2;
                let value = part_3;
                if !value.is_none() {
                    world
                        .call(
                            &utils,
                            "atomic_roundtrip_yaml_update",
                            Args::new([path.clone(), key.clone(), value.clone()]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &atomic_roundtrip_yaml_patch,
                            "__call__",
                            Args::new([path.clone()])
                                .with("set_keys", world.get(&changes, "set").await?),
                        )
                        .await?;
                }
            } else if (equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&changes, "unset").await?]),
                )
                .await?,
                &Val::Int(1),
            )
            .await?)
                && !(world.is_true(&world.get(&changes, "set").await?).await?)
            {
                world
                    .call(
                        &utils,
                        "atomic_roundtrip_yaml_update",
                        Args::new([
                            path.clone(),
                            item(world, &world.get(&changes, "unset").await?, &Val::Int(0)).await?,
                            Val::None,
                        ]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &atomic_roundtrip_yaml_patch,
                        "__call__",
                        Args::new([path.clone()])
                            .with("set_keys", world.get(&changes, "set").await?)
                            .with("unset_keys", world.get(&changes, "unset").await?),
                    )
                    .await?;
            }
        }
        call(
            world,
            "hermes_cli.config_backend:drop_other_access",
            Args::new([path.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:FileBackend.write_changes`
fn file_backend_write_changes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let home = locals.take("home");
        let changes = locals.take("changes");
        let path = world
            .call(&this, "config_path", Args::new([home.clone()]))
            .await?;
        if (world.get(&changes, "document").await?.is_none())
            && !(world.is_true(&world.get(&changes, "set").await?).await?)
            && !(world
                .is_true(&world.call(&path, "exists", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let scope_1 = if equal(
            world,
            &world.get(&path, "name").await?,
            &world
                .look_up("hermes_cli.config_backend:CONFIG_FILENAME")
                .await?,
        )
        .await?
        {
            call(
                world,
                "hermes_cli.config_backend:path_write_lock",
                Args::new([path.clone(), text("config")]),
            )
            .await?
        } else {
            call(world, "contextlib:nullcontext", Args::default()).await?
        };
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &this,
                    "write_path",
                    Args::new([path.clone(), changes.clone()]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:FileBackend.preserve_read_base`
fn file_backend_preserve_read_base(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(world, "contextlib:nullcontext", Args::default()).await
    })
}

/// `hermes_cli.config_backend:FileBackend.apply_in_memory`
fn file_backend_apply_in_memory(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        return Err(raised(
            world,
            &call(
                world,
                "builtins:NotImplementedError",
                Args::new([text("the file backend persists migrations to config.yaml")]),
            )
            .await?,
        )
        .await);
    })
}

/// `hermes_cli.config_backend:_ExplicitFile.__init__`
fn explicit_file_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        world.set(&this, "_path", path.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:_ExplicitFile.config_path`
fn explicit_file_config_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.get(&this, "_path").await
    })
}

/// `hermes_cli.config_backend:local_file_layer`
fn local_file_layer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let path = call(
            world,
            "hermes_cli.config_backend:Path",
            Args::new([config_path.clone()]),
        )
        .await?;
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.config_backend:_ExplicitFile",
                Args::new([path.clone()]),
            )
            .await?,
            world.get(&path, "parent").await?,
        ]))
    })
}

/// `hermes_cli.config_backend:version_token`
fn version_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let version = locals.take("version");
        if !world.is_true(&version).await? {
            return Ok(Val::Int(0));
        }
        if world
            .is_instance(
                &item(world, &version, &Val::Int(0)).await?,
                &world.name("builtins:int")?,
            )
            .await?
        {
            return op(
                world,
                Op::Div,
                &item(world, &version, &Val::Int(0)).await?,
                &Val::Int(1_000_000_000),
            )
            .await;
        }
        let zlib = world.look_up("zlib").await?;
        call(
            world,
            "builtins:float",
            Args::new([{
                let first_1 = world
                    .call(
                        &zlib,
                        "crc32",
                        Args::new([world
                            .call(
                                &call(world, "builtins:repr", Args::new([version.clone()])).await?,
                                "encode",
                                Args::new([text("utf-8")]),
                            )
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(1)
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.config_backend:config_write_generation`
fn config_write_generation(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("hermes_cli.config_backend:_WRITE_GENERATION")
            .await
    })
}

/// `hermes_cli.config_backend:_write`
fn write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let changes = locals.take("changes");
        call(
            world,
            "hermes_cli.config_backend:refuse_ignored_write",
            Args::default(),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config_backend:_route",
                Args::new([config_path.clone()]),
            )
            .await?,
        )
        .await?;
        let backend = part_1;
        let home = part_2;
        let done_3 = block(async {
            world
                .call(
                    &backend,
                    "write_changes",
                    Args::new([home.clone(), changes.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_4 = block(async {
            let scope_5 = world
                .look_up("hermes_cli.config_backend:_WRITE_GENERATION_LOCK")
                .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                put_global(
                    world,
                    "hermes_cli.config_backend",
                    "_WRITE_GENERATION",
                    change(
                        world,
                        Op::Add,
                        &world
                            .look_up("hermes_cli.config_backend:_WRITE_GENERATION")
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_4 {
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

/// `hermes_cli.config_backend:write_config_document`
fn write_config_document(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let document = locals.take("document");
        let extra_content_on_create = locals.take("extra_content_on_create");
        call(
            world,
            "hermes_cli.config_backend:_write",
            Args::new([
                config_path.clone(),
                call(
                    world,
                    "hermes_cli.config_backend:Changes",
                    Args::default()
                        .with("document", document.clone())
                        .with("extra_content_on_create", extra_content_on_create.clone()),
                )
                .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:create_config_if_absent`
fn create_config_if_absent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let document = locals.take("document");
        call(
            world,
            "hermes_cli.config_backend:refuse_ignored_write",
            Args::default(),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config_backend:_route",
                Args::new([config_path.clone()]),
            )
            .await?,
        )
        .await?;
        let backend = part_1;
        let _home = part_2;
        if !(world
            .is_true(
                &world
                    .call(&backend, "supports_file_tooling", Args::default())
                    .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.config_backend:ConfigWriteError",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("exclusive config creation is not supported by the ");
                        shown_3 +=
                            &shown(world, &world.get(&backend, "name").await?, 'r', "").await?;
                        shown_3.push_str(" backend");
                        Val::from(shown_3)
                    }])
                    .with("code", text("config_exclusive_create_unsupported")),
                )
                .await?,
            )
            .await);
        }
        let atomic_roundtrip_yaml_create_exclusive = world
            .look_up("utils.files:atomic_roundtrip_yaml_create_exclusive")
            .await?;
        let target = call(
            world,
            "hermes_cli.config_backend:Path",
            Args::new([config_path.clone()]),
        )
        .await?;
        let created = world
            .call(
                &atomic_roundtrip_yaml_create_exclusive,
                "__call__",
                Args::new([target.clone(), document.clone()]),
            )
            .await?;
        if world.is_true(&created).await? {
            call(
                world,
                "hermes_cli.config_backend:drop_other_access",
                Args::new([target.clone()]),
            )
            .await?;
            let scope_4 = world
                .look_up("hermes_cli.config_backend:_WRITE_GENERATION_LOCK")
                .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                put_global(
                    world,
                    "hermes_cli.config_backend",
                    "_WRITE_GENERATION",
                    change(
                        world,
                        Op::Add,
                        &world
                            .look_up("hermes_cli.config_backend:_WRITE_GENERATION")
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(created.clone())
    })
}

/// `hermes_cli.config_backend:config_destination`
fn config_destination(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config_backend:_route",
                Args::new([config_path.clone()]),
            )
            .await?,
        )
        .await?;
        let backend = part_1;
        let home = part_2;
        world
            .call(&backend, "destination", Args::new([home.clone()]))
            .await
    })
}

/// `hermes_cli.config_backend:write_config_key`
fn write_config_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let key_path = locals.take("key_path");
        let value = locals.take("value");
        call(
            world,
            "hermes_cli.config_backend:write_config_keys",
            Args::new([config_path.clone(), {
                let new_1 = NewDict::default();
                new_1.put(key_path.clone(), value.clone());
                new_1.done()
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:write_config_keys`
fn write_config_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let updates = locals.take("updates");
        call(
            world,
            "hermes_cli.config_backend:_refuse_redacted_sets",
            Args::new([config_path.clone(), {
                let new_1 = NewDict::default();
                let mut each_2 = Each::of(
                    world,
                    &world.call(&updates, "items", Args::default()).await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    if !!v.is_none() {
                        continue;
                    }
                    new_1.put(k.clone(), v.clone());
                }
                new_1.done()
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_backend:_write",
            Args::new([
                config_path.clone(),
                call(
                    world,
                    "hermes_cli.config_backend:Changes",
                    Args::default()
                        .with("set", {
                            let new_6 = NewDict::default();
                            let mut each_7 = Each::of(
                                world,
                                &world.call(&updates, "items", Args::default()).await?,
                            )
                            .await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let [part_9, part_10] = unpack(world, &thing_8).await?;
                                let k = part_9;
                                let v = part_10;
                                if !!v.is_none() {
                                    continue;
                                }
                                new_6.put(k.clone(), v.clone());
                            }
                            new_6.done()
                        })
                        .with(
                            "unset",
                            call(
                                world,
                                "builtins:tuple",
                                Args::new([list({
                                    let mut all_11 = Vec::new();
                                    let mut each_12 = Each::of(
                                        world,
                                        &world.call(&updates, "items", Args::default()).await?,
                                    )
                                    .await?;
                                    while let Some(thing_13) = each_12.next(world).await? {
                                        let [part_14, part_15] = unpack(world, &thing_13).await?;
                                        let k = part_14;
                                        let v = part_15;
                                        if !v.is_none() {
                                            continue;
                                        }
                                        all_11.push(k.clone());
                                    }
                                    all_11
                                })]),
                            )
                            .await?,
                        ),
                )
                .await?,
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:_refuse_redacted_sets`
fn refuse_redacted_sets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        let sets = locals.take("sets");
        let refuse_redacted_config_sets = world
            .look_up("hermes_cli.config_credential_values:refuse_redacted_config_sets")
            .await?;
        let read_old = world.closure(
            "hermes_cli.config_backend:_refuse_redacted_sets.<locals>.read_old",
            &[],
            refuse_redacted_sets_read_old,
            vec![],
            &[("config_path", &config_path)],
        );
        world
            .call(
                &refuse_redacted_config_sets,
                "__call__",
                Args::new([sets.clone(), read_old.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:_refuse_redacted_sets.<locals>.read_old`
fn refuse_redacted_sets_read_old(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        let mut done_1 = block(async {
return Ok(Flow::Return({ let first_2 = call(world, "hermes_cli.config_backend:keeping_read_base", Args::new([world.closure("hermes_cli.config_backend:_refuse_redacted_sets.<locals>.read_old.<locals>.<lambda>", &[], refuse_redacted_sets_read_old_lambda, vec![], &[("config_path", &config_path)])])).await?;
if world.is_true(&first_2).await? { first_2 } else { NewDict::default().done() } }));
}).await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:FileNotFoundError")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:_refuse_redacted_sets.<locals>.read_old.<locals>.<lambda>`
fn refuse_redacted_sets_read_old_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.shared("config_path");
        Ok(call(
            world,
            "hermes_cli.config_backend:read_config_doc",
            Args::new([config_path.get()]),
        )
        .await?)
    })
}

/// `hermes_cli.config_backend:keeping_read_base`
fn keeping_read_base(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read = locals.take("read");
        let scope_1 = world
            .call(
                &call(
                    world,
                    "hermes_cli.config_backend:get_config_backend",
                    Args::default(),
                )
                .await?,
                "preserve_read_base",
                Args::default(),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world.call(&read, "__call__", Args::default()).await?,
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

/// `hermes_cli.config_backend:refusing_locked_omissions`
fn refusing_locked_omissions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefixes = locals.take("prefixes");
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.config_backend:_REFUSE_LOCKED_OMISSIONS")
                    .await?,
                "set",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.config_backend:_REFUSE_LOCKED_OMISSIONS")
                                .await?,
                            "get",
                            Args::default(),
                        )
                        .await?,
                    &call(world, "builtins:tuple", Args::new([prefixes.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.config_backend:_REFUSE_LOCKED_OMISSIONS")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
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

/// `hermes_cli.config_backend:refused_locked_omission_prefixes`
fn refused_locked_omission_prefixes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("hermes_cli.config_backend:_REFUSE_LOCKED_OMISSIONS")
                    .await?,
                "get",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.config_backend:pinning_keys`
fn pinning_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = locals.take("keys");
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.config_backend:_PINNED_KEYS")
                    .await?,
                "set",
                Args::new([op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.config_backend:_PINNED_KEYS")
                                .await?,
                            "get",
                            Args::default(),
                        )
                        .await?,
                    &call(world, "builtins:tuple", Args::new([keys.clone()])).await?,
                )
                .await?]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.config_backend:_PINNED_KEYS")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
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

/// `hermes_cli.config_backend:pinned_keys`
fn pinned_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("hermes_cli.config_backend:_PINNED_KEYS")
                    .await?,
                "get",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.config_backend:write_changes`
fn write_changes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let changes = locals.take("changes");
        call(
            world,
            "hermes_cli.config_backend:_refuse_redacted_sets",
            Args::new([config_path.clone(), world.get(&changes, "set").await?]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_backend:_write",
            Args::new([config_path.clone(), changes.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_backend:deployment_env_names`
fn deployment_env_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &call(
                    world,
                    "hermes_cli.config_backend:get_config_backend",
                    Args::default(),
                )
                .await?,
                "deployment_env_names",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.config_backend:require_file_tooling`
fn require_file_tooling(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let what = locals.take("what");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_backend:supports_file_tooling",
                    Args::default(),
                )
                .await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.config_backend:ConfigBackendUnavailable",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1 += &shown(world, &what, ' ', "").await?;
                        shown_1.push_str(" copies the local config.yaml, and the ");
                        shown_1 += &shown(
                            world,
                            &world
                                .get(
                                    &call(
                                        world,
                                        "hermes_cli.config_backend:get_config_backend",
                                        Args::default(),
                                    )
                                    .await?,
                                    "name",
                                )
                                .await?,
                            'r',
                            "",
                        )
                        .await?;
                        shown_1.push_str(
                            " config backend has none. It is not available with this backend.",
                        );
                        Val::from(shown_1)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_backend:ConfigBackend.read_user_doc",
        config_backend_read_user_doc
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.read_user_doc_readonly",
        config_backend_read_user_doc_readonly
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.version",
        config_backend_version
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.cache_version",
        config_backend_cache_version
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.exists",
        config_backend_exists
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.probe_readable",
        config_backend_probe_readable
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.write_changes",
        config_backend_write_changes
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.locked",
        config_backend_locked
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.supports_file_tooling",
        config_backend_supports_file_tooling
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.honors_managed_config",
        config_backend_honors_managed_config
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.boot",
        config_backend_boot
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.protected_env_names",
        config_backend_protected_env_names
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.deployment_env_names",
        config_backend_deployment_env_names
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.bootstrap_env_names",
        config_backend_bootstrap_env_names
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.preserve_read_base",
        config_backend_preserve_read_base
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.doctor_warnings",
        config_backend_doctor_warnings
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.apply_in_memory",
        config_backend_apply_in_memory
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.describe",
        config_backend_describe
    ),
    code!(
        "hermes_cli.config_backend:ConfigBackend.destination",
        config_backend_destination
    ),
    code!(
        "hermes_cli.config_backend:ConfigWriteError.__init__",
        config_write_error_init
    ),
    code!(
        "hermes_cli.config_backend:ConfigVersionConflictError.__init__",
        config_version_conflict_error_init
    ),
    code!(
        "hermes_cli.config_backend:ConfigLockedError.__init__",
        config_locked_error_init
    ),
    code!(
        "hermes_cli.config_backend:ConfigValueError.__init__",
        config_value_error_init
    ),
    code!(
        "hermes_cli.config_backend:ConfigIgnoredError.__init__",
        config_ignored_error_init
    ),
    code!(
        "hermes_cli.config_backend:nixos_manages_config_mode",
        nixos_manages_config_mode
    ),
    code!(
        "hermes_cli.config_backend:finish_interactive_config_save",
        finish_interactive_config_save
    ),
    code!("hermes_cli.config_backend:path_write_lock", path_write_lock),
    code!(
        "hermes_cli.config_backend:FileBackend.write_path",
        file_backend_write_path
    ),
    code!(
        "hermes_cli.config_backend:FileBackend.write_changes",
        file_backend_write_changes
    ),
    code!(
        "hermes_cli.config_backend:FileBackend.preserve_read_base",
        file_backend_preserve_read_base
    ),
    code!(
        "hermes_cli.config_backend:FileBackend.apply_in_memory",
        file_backend_apply_in_memory
    ),
    code!(
        "hermes_cli.config_backend:_ExplicitFile.__init__",
        explicit_file_init
    ),
    code!(
        "hermes_cli.config_backend:_ExplicitFile.config_path",
        explicit_file_config_path
    ),
    code!(
        "hermes_cli.config_backend:local_file_layer",
        local_file_layer
    ),
    code!("hermes_cli.config_backend:version_token", version_token),
    code!(
        "hermes_cli.config_backend:config_write_generation",
        config_write_generation
    ),
    code!("hermes_cli.config_backend:_write", write),
    code!(
        "hermes_cli.config_backend:write_config_document",
        write_config_document
    ),
    code!(
        "hermes_cli.config_backend:create_config_if_absent",
        create_config_if_absent
    ),
    code!(
        "hermes_cli.config_backend:config_destination",
        config_destination
    ),
    code!(
        "hermes_cli.config_backend:write_config_key",
        write_config_key
    ),
    code!(
        "hermes_cli.config_backend:write_config_keys",
        write_config_keys
    ),
    code!(
        "hermes_cli.config_backend:_refuse_redacted_sets",
        refuse_redacted_sets
    ),
    code!(
        "hermes_cli.config_backend:keeping_read_base",
        keeping_read_base
    ),
    code!(
        "hermes_cli.config_backend:refusing_locked_omissions",
        refusing_locked_omissions
    ),
    code!(
        "hermes_cli.config_backend:refused_locked_omission_prefixes",
        refused_locked_omission_prefixes
    ),
    code!("hermes_cli.config_backend:pinning_keys", pinning_keys),
    code!("hermes_cli.config_backend:pinned_keys", pinned_keys),
    code!("hermes_cli.config_backend:write_changes", write_changes),
    code!(
        "hermes_cli.config_backend:deployment_env_names",
        deployment_env_names
    ),
    code!(
        "hermes_cli.config_backend:require_file_tooling",
        require_file_tooling
    ),
];
