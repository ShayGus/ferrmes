//! `hermes_cli.config_version_stamp` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_version_stamp:_coerce_config_version`
fn coerce_config_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(Val::Int(0));
        }
        let mut version = Val::None;
        let mut done_1 = block(async {
            version = call(world, "builtins:int", Args::new([value.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:max",
            Args::new([version.clone(), Val::Int(0)]),
        )
        .await
    })
}

/// `hermes_cli.config_version_stamp:read_config_version_stamp`
fn read_config_version_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raise_on_parse_error = locals.take("raise_on_parse_error");
        let invaliduserconfigerror = world
            .look_up("hermes_cli.config:InvalidUserConfigError")
            .await?;
        let warn_config_parse_failure = world
            .look_up("hermes_cli.config:_warn_config_parse_failure")
            .await?;
        let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let read_config_doc = world
            .look_up("hermes_cli.config_backend:read_config_doc")
            .await?;
        let latest = {
            let first_1 = call(
                world,
                "hermes_cli.config_version_stamp:_coerce_config_version",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.config_version_stamp:DEFAULT_CONFIG")
                            .await?,
                        "get",
                        Args::new([text("_config_version"), Val::Int(1)]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(1)
            }
        };
        let config_path = world
            .call(&get_config_path, "__call__", Args::default())
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([config_path.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::tuple([latest.clone(), latest.clone()]));
        }
        let mut config = Val::None;
        let mut done_2 = block(async {
            config = world
                .call(
                    &read_config_doc,
                    "__call__",
                    Args::new([config_path.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_2 = block(async {
                    world
                        .call(
                            &warn_config_parse_failure,
                            "__call__",
                            Args::new([config_path.clone(), e.clone()]),
                        )
                        .await?;
                    if world.is_true(&raise_on_parse_error).await? {
                        return Err(raised_from(
                            world,
                            &world
                                .call(
                                    &invaliduserconfigerror,
                                    "__call__",
                                    Args::new([{
                                        let mut shown_4 = String::new();
                                        shown_4.push_str("Cannot inspect ");
                                        shown_4 += &shown(world, &config_path, ' ', "").await?;
                                        shown_4.push_str(": config.yaml is not valid YAML (");
                                        shown_4 += &shown(world, &e, ' ', "").await?;
                                        shown_4.push_str(")");
                                        Val::from(shown_4)
                                    }]),
                                )
                                .await?,
                            &e,
                        )
                        .await);
                    }
                    return Ok(Flow::Return(Val::tuple([latest.clone(), latest.clone()])));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if config.is_none() {
            config = NewDict::default().done();
        }
        if !(world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?)
        {
            if world.is_true(&raise_on_parse_error).await? {
                return Err(raised(
                    world,
                    &world
                        .call(
                            &invaliduserconfigerror,
                            "__call__",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("Cannot inspect ");
                                shown_5 += &shown(world, &config_path, ' ', "").await?;
                                shown_5.push_str(
                                    ": config.yaml top-level value must be a mapping, got ",
                                );
                                shown_5 += &shown(
                                    world,
                                    &world
                                        .get(
                                            &call(
                                                world,
                                                "builtins:type",
                                                Args::new([config.clone()]),
                                            )
                                            .await?,
                                            "__name__",
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_5)
                            }]),
                        )
                        .await?,
                )
                .await);
            }
            config = NewDict::default().done();
        }
        if !contains(world, &config, &text("_config_version")).await? {
            return Ok(Val::tuple([Val::None, latest.clone()]));
        }
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.config_version_stamp:_coerce_config_version",
                Args::new([world
                    .call(&config, "get", Args::new([text("_config_version")]))
                    .await?]),
            )
            .await?,
            latest.clone(),
        ]))
    })
}

/// `hermes_cli.config_version_stamp:newer_stamp_message`
fn newer_stamp_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        let latest = {
            let first_1 = call(
                world,
                "hermes_cli.config_version_stamp:_coerce_config_version",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.config_version_stamp:DEFAULT_CONFIG")
                            .await?,
                        "get",
                        Args::new([text("_config_version"), Val::Int(1)]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(1)
            }
        };
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("config.yaml is at version ");
            shown_2 += &shown(world, &stamp, ' ', "").await?;
            shown_2.push_str(", written by a newer Hermes (this build knows up to ");
            shown_2 += &shown(world, &latest, ' ', "").await?;
            shown_2.push_str("). No migration runs on it, so this build does not rewrite settings the newer one wrote. Update Hermes to migrate it.");
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.config_version_stamp:check_config_version`
fn check_config_version(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raise_on_parse_error = locals.take("raise_on_parse_error");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config_version_stamp:read_config_version_stamp",
                Args::default().with("raise_on_parse_error", raise_on_parse_error.clone()),
            )
            .await?,
        )
        .await?;
        let stamp = part_1;
        let latest = part_2;
        Ok(Val::tuple([
            if stamp.is_none() {
                Val::Int(0)
            } else {
                stamp.clone()
            },
            latest.clone(),
        ]))
    })
}

/// `hermes_cli.config_version_stamp:note_first_stamp`
fn note_first_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let on_disk = locals.take("on_disk");
        let to_write = locals.take("to_write");
        let pinned_out = locals.take("pinned_out");
        let preserve_keys = locals.take("preserve_keys");
        if (contains(world, &on_disk, &text("_config_version")).await?)
            || (!contains(world, &to_write, &text("_config_version")).await?)
        {
            return Ok(list(vec![]));
        }
        let worker_config_snapshot = world
            .look_up("agent.safe_worker_policy:worker_config_snapshot")
            .await?;
        if !world
            .call(&worker_config_snapshot, "__call__", Args::default())
            .await?
            .is_none()
        {
            return Ok(list(vec![]));
        }
        let adopt_agent_browser_env = world
            .look_up("hermes_cli.config_migrations_browser:adopt_agent_browser_env")
            .await?;
        let pending_lsp_defaults = world
            .look_up("hermes_cli.config_migrations:pending_lsp_defaults")
            .await?;
        let left_core = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE")
            .await?;
        let record_core_use = world
            .look_up("hermes_cli.left_core_migration:record_core_use")
            .await?;
        let lsp = world
            .call(&to_write, "get", Args::new([text("lsp")]))
            .await?;
        if world
            .is_instance(&lsp, &world.name("builtins:dict")?)
            .await?
            && (ordered(
                world,
                &call(
                    world,
                    "hermes_cli.config_version_stamp:_coerce_config_version",
                    Args::new([item(world, &to_write, &text("_config_version")).await?]),
                )
                .await?,
                &Val::Int(60),
                std::cmp::Ordering::is_ge,
            )
            .await?)
        {
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &pending_lsp_defaults,
                                "__call__",
                                Args::new([on_disk.clone()]),
                            )
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let key = part_3;
                let value = part_4;
                if (equal(
                    world,
                    &world.call(&lsp, "get", Args::new([key.clone()])).await?,
                    &item(world, &item(world, &on_disk, &text("lsp")).await?, &key).await?,
                )
                .await?)
                    && (!contains(
                        world,
                        &{
                            let first_5 = preserve_keys.clone();
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                Val::tuple([])
                            }
                        },
                        &Val::tuple([text("lsp"), key.clone()]),
                    )
                    .await?)
                {
                    put_item(world, &lsp, &key, value.clone()).await?;
                }
            }
        }
        let mut each_6 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([set(world, {
                    let mut all_8 = Vec::new();
                    let mut each_9 = Each::of(world, &left_core).await?;
                    while let Some(thing_10) = each_9.next(world).await? {
                        let feature = thing_10;
                        if !(world
                            .is_true(&world.get(&feature, "left_at").await?)
                            .await?)
                        {
                            continue;
                        }
                        all_8.push(world.get(&feature, "left_at").await?);
                    }
                    all_8
                })
                .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let version = thing_7;
            world
                .call(
                    &record_core_use,
                    "__call__",
                    Args::new([home.clone(), to_write.clone(), version.clone()])
                        .with("first_stamp", Val::Bool(true)),
                )
                .await?;
        }
        world
            .call(
                &adopt_agent_browser_env,
                "__call__",
                Args::new([home.clone(), to_write.clone()])
                    .with("pinned_out", pinned_out.clone())
                    .with("preserve_keys", preserve_keys.clone()),
            )
            .await
    })
}

/// `hermes_cli.config_version_stamp:stamp_new_config`
fn stamp_new_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let config = locals.take("config");
        let pinned_out = locals.take("pinned_out");
        put_item(world, &config, &text("_config_version"), {
            let first_1 = call(
                world,
                "hermes_cli.config_version_stamp:_coerce_config_version",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.config_version_stamp:DEFAULT_CONFIG")
                            .await?,
                        "get",
                        Args::new([text("_config_version"), Val::Int(1)]),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::Int(1)
            }
        })
        .await?;
        call(
            world,
            "hermes_cli.config_version_stamp:note_first_stamp",
            Args::new([home.clone(), NewDict::default().done(), config.clone()])
                .with("pinned_out", pinned_out.clone()),
        )
        .await
    })
}

/// `hermes_cli.config_version_stamp:lsp_reset_pending`
fn lsp_reset_pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        Ok(Val::Bool(
            (contains(world, &config, &text("_config_version")).await?)
                && (ordered(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_version_stamp:_coerce_config_version",
                        Args::new([item(world, &config, &text("_config_version")).await?]),
                    )
                    .await?,
                    &Val::Int(60),
                    std::cmp::Ordering::is_lt,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.config_version_stamp:_requires_lsp_migration`
fn requires_lsp_migration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let coerce_config_set_value = world
            .look_up("hermes_cli.config:_coerce_config_set_value")
            .await?;
        if equal(world, &key, &text("lsp.enabled")).await? {
            return Ok(Val::Bool(!matches!(
                world
                    .call(
                        &coerce_config_set_value,
                        "__call__",
                        Args::new([key.clone(), value.clone()])
                    )
                    .await?,
                Val::Bool(false)
            )));
        }
        if equal(world, &key, &text("lsp.install_strategy")).await? {
            return Ok(Val::Bool(!equal(world, &value, &text("manual")).await?));
        }
        Ok(Val::Bool(equal(world, &key, &text("lsp")).await?))
    })
}

/// `hermes_cli.config_version_stamp:_validate_lsp_edit`
fn validate_lsp_edit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let force = locals.take("force");
        let deepcopy = world.look_up("copy:deepcopy").await?;
        let coerce_config_set_value = world
            .look_up("hermes_cli.config:_coerce_config_set_value")
            .await?;
        let exit_invalid = world.look_up("hermes_cli.config:_exit_invalid").await?;
        let refuse_container_type_mismatch = world
            .look_up("hermes_cli.config:_refuse_container_type_mismatch")
            .await?;
        let set_nested = world.look_up("hermes_cli.config:_set_nested").await?;
        let read_raw_config_readonly = world
            .look_up("hermes_cli.config:read_raw_config_readonly")
            .await?;
        let guard_section_overwrite = world
            .look_up("hermes_cli.config_section_guard:_guard_section_overwrite")
            .await?;
        let doc = world
            .call(
                &deepcopy,
                "__call__",
                Args::new([world
                    .call(&read_raw_config_readonly, "__call__", Args::default())
                    .await?]),
            )
            .await?;
        let mut parsed = world
            .call(
                &coerce_config_set_value,
                "__call__",
                Args::new([key.clone(), value.clone()]),
            )
            .await?;
        world
            .call(
                &guard_section_overwrite,
                "__call__",
                Args::new([key.clone(), parsed.clone(), doc.clone(), force.clone()]),
            )
            .await?;
        parsed = world
            .call(
                &refuse_container_type_mismatch,
                "__call__",
                Args::new([key.clone(), parsed.clone(), doc.clone(), force.clone()]),
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &set_nested,
                    "__call__",
                    Args::new([doc.clone(), key.clone(), parsed.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &exit_invalid,
                            "__call__",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("✗ ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.config_version_stamp:edit_for_config_set`
fn edit_for_config_set(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let key = locals.take("key");
        let value = locals.take("value");
        let force = locals.take("force");
        let invaliduserconfigerror = world
            .look_up("hermes_cli.config:InvalidUserConfigError")
            .await?;
        let migrate_config = world.look_up("hermes_cli.config:migrate_config").await?;
        let user_config_edit = world.look_up("hermes_cli.config:user_config_edit").await?;
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let supports_file_tooling = world
            .look_up("hermes_cli.config_backend:supports_file_tooling")
            .await?;
        let lsp_choice = {
            let first_1 = world
                .call(&supports_file_tooling, "__call__", Args::default())
                .await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli.config_version_stamp:_requires_lsp_migration",
                    Args::new([key.clone(), value.clone()]),
                )
                .await?
            } else {
                first_1
            }
        };
        if world.is_true(&lsp_choice).await? {
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.config_version_stamp:read_config_version_stamp",
                    Args::default().with("raise_on_parse_error", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            let stamp = part_2;
            let _unused = part_3;
            if stamp.is_none()
                || (ordered(world, &stamp, &Val::Int(60), std::cmp::Ordering::is_lt).await?)
            {
                call(
                    world,
                    "hermes_cli.config_version_stamp:_validate_lsp_edit",
                    Args::new([key.clone(), value.clone(), force.clone()]),
                )
                .await?;
                world
                    .call(
                        &migrate_config,
                        "__call__",
                        Args::default()
                            .with("interactive", Val::Bool(false))
                            .with("quiet", Val::Bool(true)),
                    )
                    .await?;
            }
        }
        let scope_4 = world
            .call(&user_config_edit, "__call__", Args::new([path.clone()]))
            .await?;
        let entered_6 = enter(world, &scope_4).await?;
        let done_5 = block(async {
let doc = entered_6;
if world.is_true(&lsp_choice).await? {
if !world.is_true(&doc).await? && !(world.is_true(&world.call(&config_exists, "__call__", Args::new([path.clone()])).await?).await?) {
call(world, "hermes_cli.config_version_stamp:stamp_new_config", Args::new([world.get(&path, "parent").await?, doc.clone()])).await?;
} else if (!contains(world, &doc, &text("_config_version")).await?) || world.is_true(&call(world, "hermes_cli.config_version_stamp:lsp_reset_pending", Args::new([doc.clone()])).await?).await? {
return Err(raised(world, &world.call(&invaliduserconfigerror, "__call__", Args::new([{ let mut shown_7 = String::new();
shown_7.push_str("Cannot set ");
shown_7 += &shown(world, &key, ' ', "").await?;
shown_7.push_str(" until config migration reaches version 60. Resolve any migration warnings and run `hermes config migrate` first.");
Val::from(shown_7) }])).await?).await);
}
}
locals.give(doc.clone()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_version_stamp:stamp_missing_config`
fn stamp_missing_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let secure_file = world.look_up("hermes_cli.config:_secure_file").await?;
        let atomic_config_write = world
            .look_up("hermes_cli.config:atomic_config_write")
            .await?;
        let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
        let is_managed = world.look_up("hermes_cli.config:is_managed").await?;
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let path = world
            .call(&get_config_path, "__call__", Args::default())
            .await?;
        if world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([path.clone()]))
                    .await?,
            )
            .await?
            || world
                .is_true(&world.call(&is_managed, "__call__", Args::default()).await?)
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let config = {
            let new_1 = NewDict::default();
            new_1.put(text("_config_version"), {
                let first_2 = call(
                    world,
                    "hermes_cli.config_version_stamp:_coerce_config_version",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.config_version_stamp:DEFAULT_CONFIG")
                                .await?,
                            "get",
                            Args::new([text("_config_version"), Val::Int(1)]),
                        )
                        .await?]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::Int(1)
                }
            });
            new_1.done()
        };
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_version_stamp:note_first_stamp",
                    Args::new([
                        world.get(&path, "parent").await?,
                        NewDict::default().done(),
                        config.clone(),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &world.get(&path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &atomic_config_write,
                "__call__",
                Args::new([path.clone(), config.clone()]),
            )
            .await?;
        world
            .call(&secure_file, "__call__", Args::new([path.clone()]))
            .await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_version_stamp:_coerce_config_version",
        coerce_config_version
    ),
    code!(
        "hermes_cli.config_version_stamp:read_config_version_stamp",
        read_config_version_stamp
    ),
    code!(
        "hermes_cli.config_version_stamp:newer_stamp_message",
        newer_stamp_message
    ),
    code!(
        "hermes_cli.config_version_stamp:check_config_version",
        check_config_version
    ),
    code!(
        "hermes_cli.config_version_stamp:note_first_stamp",
        note_first_stamp
    ),
    code!(
        "hermes_cli.config_version_stamp:stamp_new_config",
        stamp_new_config
    ),
    code!(
        "hermes_cli.config_version_stamp:lsp_reset_pending",
        lsp_reset_pending
    ),
    code!(
        "hermes_cli.config_version_stamp:_requires_lsp_migration",
        requires_lsp_migration
    ),
    code!(
        "hermes_cli.config_version_stamp:_validate_lsp_edit",
        validate_lsp_edit
    ),
    code!(
        "hermes_cli.config_version_stamp:edit_for_config_set",
        edit_for_config_set
    ),
    code!(
        "hermes_cli.config_version_stamp:stamp_missing_config",
        stamp_missing_config
    ),
];
