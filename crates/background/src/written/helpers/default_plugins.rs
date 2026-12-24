//! `hermes_cli.default_plugins` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.default_plugins:_runs_here`
fn runs_here(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let pluginoperationerror = world
            .look_up("hermes_cli.plugins_cmd:PluginOperationError")
            .await?;
        let refuse_incompatible_catalog_entry = world
            .look_up("hermes_cli.plugins_cmd_catalog:refuse_incompatible_catalog_entry")
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &refuse_incompatible_catalog_entry,
                    "__call__",
                    Args::new([entry.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &pluginoperationerror).await? {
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

/// `hermes_cli.default_plugins:_core_still_ships`
fn core_still_ships(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let get_bundled_plugins_dir = world
            .look_up("hermes_cli.plugins:get_bundled_plugins_dir")
            .await?;
        Ok({
            let first_1 = Val::Bool(
                equal(
                    world,
                    &world.get(&entry, "category").await?,
                    &text("platform"),
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &op(
                                world,
                                Op::Div,
                                &op(
                                    world,
                                    Op::Div,
                                    &world
                                        .call(&get_bundled_plugins_dir, "__call__", Args::default())
                                        .await?,
                                    &text("platforms"),
                                )
                                .await?,
                                &world.get(&entry, "name").await?,
                            )
                            .await?,
                            &text("__init__.py"),
                        )
                        .await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.default_plugins:_filter_defaults`
fn filter_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let default_tiers = world
            .look_up("hermes_cli.plugin_catalog:DEFAULT_TIERS")
            .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                if !(world.is_true(&world.get(&entry, "default").await?).await?
                    && (contains(world, &default_tiers, &world.get(&entry, "tier").await?).await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.default_plugins:_runs_here",
                                Args::new([entry.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.default_plugins:_core_still_ships",
                                Args::new([entry.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_1.push(entry.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.default_plugins:default_entries`
fn default_entries(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_catalog_live = world
            .look_up("hermes_cli.plugin_catalog:load_catalog_live")
            .await?;
        call(
            world,
            "hermes_cli.default_plugins:_filter_defaults",
            Args::new([world
                .call(&load_catalog_live, "__call__", Args::default())
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.default_plugins:_recorded`
fn recorded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let own_only = locals.take("own_only");
        let left_core_key = world
            .look_up("hermes_cli.left_core_migration.migrate:_INSTALLED_KEY")
            .await?;
        let read_config = world
            .look_up("hermes_cli.left_core_migration.homes:_read_config")
            .await?;
        let config = world
            .call(&read_config, "__call__", Args::new([home.clone()]))
            .await?;
        let keys = if world.is_true(&own_only).await? {
            Val::tuple([world
                .look_up("hermes_cli.default_plugins:_INSTALLED_KEY")
                .await?])
        } else {
            Val::tuple([
                world
                    .look_up("hermes_cli.default_plugins:_INSTALLED_KEY")
                    .await?,
                left_core_key.clone(),
            ])
        };
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &keys).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !(world
                    .is_instance(
                        &world.call(&config, "get", Args::new([key.clone()])).await?,
                        &world.name("builtins:list")?,
                    )
                    .await?)
                {
                    continue;
                }
                let mut each_4 = Each::of(world, &item(world, &config, &key).await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let n = thing_5;
                    all_1.push(call(world, "builtins:str", Args::new([n.clone()])).await?);
                }
            }
            all_1
        })
        .await
    })
}

/// `hermes_cli.default_plugins:_record`
fn record(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let names = locals.take("names");
        let atomic_config_write = world
            .look_up("hermes_cli.config:atomic_config_write")
            .await?;
        let read_user_config_raw = world
            .look_up("hermes_cli.config:read_user_config_raw")
            .await?;
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let write_config_key = world
            .look_up("hermes_cli.config_backend:write_config_key")
            .await?;
        let stamp_created = world
            .look_up("hermes_cli.left_core_migration.migrate:_stamp_created")
            .await?;
        let path = op(world, Op::Div, &home, &text("config.yaml")).await?;
        let done = call(
            world,
            "hermes_cli.default_plugins:_recorded",
            Args::new([home.clone()]).with("own_only", Val::Bool(true)),
        )
        .await?;
        let marker = call(
            world,
            "builtins:sorted",
            Args::new([op(world, Op::Or, &done, &names).await?]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([path.clone()]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &write_config_key,
                    "__call__",
                    Args::new([
                        path.clone(),
                        world
                            .look_up("hermes_cli.default_plugins:_INSTALLED_KEY")
                            .await?,
                        marker.clone(),
                    ]),
                )
                .await?;
            return Ok(Val::None);
        }
        let config = world
            .call(&read_user_config_raw, "__call__", Args::new([path.clone()]))
            .await?;
        let new_1 = marker.clone();
        put_item(
            world,
            &config,
            &world
                .look_up("hermes_cli.default_plugins:_INSTALLED_KEY")
                .await?,
            new_1,
        )
        .await?;
        world
            .call(
                &stamp_created,
                "__call__",
                Args::new([home.clone(), config.clone()]),
            )
            .await?;
        world
            .call(
                &atomic_config_write,
                "__call__",
                Args::new([path.clone(), config.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.default_plugins:_recorded_dir`
fn recorded_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let entry = locals.take("entry");
        let read_sidecar_rows = world
            .look_up("hermes_cli.plugins_provenance:read_sidecar_rows")
            .await?;
        let plugins = op(world, Op::Div, &home, &text("plugins")).await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(&read_sidecar_rows, "__call__", Args::new([plugins.clone()]))
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let name = part_3;
            let row = part_4;
            let block_ = if world
                .is_instance(&row, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&row, "get", Args::new([text("catalog")]))
                    .await?
            } else {
                Val::None
            };
            let named = if world
                .is_instance(&block_, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&block_, "get", Args::new([text("name")]))
                    .await?
            } else {
                if world
                    .is_instance(&row, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(&row, "get", Args::new([text("catalog_name")]))
                        .await?
                } else {
                    Val::None
                }
            };
            if (equal(world, &named, &world.get(&entry, "name").await?).await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &op(world, Op::Div, &plugins, &name).await?,
                                "is_dir",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                return op(world, Op::Div, &plugins, &name).await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.default_plugins:_installed_dir`
fn installed_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let entry = locals.take("entry");
        let plugins = op(world, Op::Div, &home, &text("plugins")).await?;
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.default_plugins:_recorded_dir",
                Args::new([home.clone(), entry.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                if world
                    .is_true(
                        &world
                            .call(
                                &op(world, Op::Div, &plugins, &world.get(&entry, "name").await?)
                                    .await?,
                                "is_dir",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                {
                    op(world, Op::Div, &plugins, &world.get(&entry, "name").await?).await?
                } else {
                    Val::None
                }
            }
        })
    })
}

/// `hermes_cli.default_plugins:_resumable`
fn resumable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let entry = locals.take("entry");
        let leftover = locals.take("leftover");
        let left_core_placed = world
            .look_up("hermes_cli.left_core_migration.homes:_placed")
            .await?;
        Ok({
            let first_2 = Val::Bool(!leftover.is_none());
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world
                        .call(
                            &world
                                .call(
                                    &left_core_placed,
                                    "__call__",
                                    Args::new([home.clone(), world.get(&entry, "name").await?]),
                                )
                                .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            equal(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.default_plugins:_recorded_dir",
                                    Args::new([home.clone(), entry.clone()]),
                                )
                                .await?,
                                &leftover,
                            )
                            .await?,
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

/// `hermes_cli.default_plugins:_settled`
fn settled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let entry = locals.take("entry");
        let left_core_placed = world
            .look_up("hermes_cli.left_core_migration.homes:_placed")
            .await?;
        let left_core_unfinished = world
            .look_up("hermes_cli.left_core_migration:left_core_unfinished")
            .await?;
        let plugins_listed = world
            .look_up("hermes_cli.left_core_migration.homes:_plugins_listed")
            .await?;
        let failure_stamp = world
            .look_up("hermes_cli.memory_provider_migration:_failure_stamp")
            .await?;
        let plugin_identity = world
            .look_up("hermes_cli.plugin_identity:plugin_identity")
            .await?;
        let tree_identity = world
            .look_up("hermes_cli.plugin_identity:tree_identity")
            .await?;
        let target = call(
            world,
            "hermes_cli.default_plugins:_installed_dir",
            Args::new([home.clone(), entry.clone()]),
        )
        .await?;
        let identity = if target.is_none() {
            world
                .call(
                    &plugin_identity,
                    "__call__",
                    Args::new([world.get(&entry, "name").await?]),
                )
                .await?
        } else {
            world
                .call(
                    &tree_identity,
                    "__call__",
                    Args::new([
                        op(world, Op::Div, &home, &text("plugins")).await?,
                        target.clone(),
                    ])
                    .with("default", world.get(&entry, "name").await?),
                )
                .await?
        };
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &plugins_listed,
                    "__call__",
                    Args::new([home.clone(), identity.clone()]),
                )
                .await?,
        )
        .await?;
        let enabled = part_1;
        let disabled = part_2;
        if world.is_true(&disabled).await? {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_installing",
                            Args::new([home.clone(), entry.clone()]),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        if target.is_none() {
            return Ok({
                let first_3 = world
                    .call(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_placed",
                            Args::new([home.clone(), entry.clone()]),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    world
                        .call(
                            &world
                                .call(
                                    &left_core_placed,
                                    "__call__",
                                    Args::new([home.clone(), world.get(&entry, "name").await?]),
                                )
                                .await?,
                            "exists",
                            Args::default(),
                        )
                        .await?
                }
            });
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &failure_stamp,
                                "__call__",
                                Args::new([
                                    home.clone(),
                                    call(
                                        world,
                                        "hermes_cli.default_plugins:_attempt",
                                        Args::new([world.get(&entry, "name").await?]),
                                    )
                                    .await?,
                                ]),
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
                    &world
                        .call(
                            &left_core_unfinished,
                            "__call__",
                            Args::new([home.clone(), world.get(&entry, "name").await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok(enabled.clone())
    })
}

/// `hermes_cli.default_plugins:_attempt`
fn attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("default-");
            shown_1 += &shown(world, &name, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.default_plugins:_placed`
fn placed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let entry = locals.take("entry");
        call(
            world,
            "hermes_cli.default_plugins:placed_marker",
            Args::new([home.clone(), world.get(&entry, "name").await?]),
        )
        .await
    })
}

/// `hermes_cli.default_plugins:placed_marker`
fn placed_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("cache")).await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("default-plugins.placed-");
                shown_1 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.default_plugins:_installing`
fn installing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let entry = locals.take("entry");
        call(
            world,
            "hermes_cli.default_plugins:installing_marker",
            Args::new([home.clone(), world.get(&entry, "name").await?]),
        )
        .await
    })
}

/// `hermes_cli.default_plugins:installing_marker`
fn installing_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("cache")).await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("default-plugins.installing-");
                shown_1 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.default_plugins:left_unfinished`
fn left_unfinished(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        Ok({
            let first_1 = world
                .call(
                    &call(
                        world,
                        "hermes_cli.default_plugins:installing_marker",
                        Args::new([home.clone(), name.clone()]),
                    )
                    .await?,
                    "exists",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.default_plugins:placed_marker",
                            Args::new([home.clone(), name.clone()]),
                        )
                        .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?
            }
        })
    })
}

/// `hermes_cli.default_plugins:forget_unfinished`
fn forget_unfinished(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        world
            .call(
                &call(
                    world,
                    "hermes_cli.default_plugins:installing_marker",
                    Args::new([home.clone(), name.clone()]),
                )
                .await?,
                "unlink",
                Args::default().with("missing_ok", Val::Bool(true)),
            )
            .await?;
        world
            .call(
                &call(
                    world,
                    "hermes_cli.default_plugins:placed_marker",
                    Args::new([home.clone(), name.clone()]),
                )
                .await?,
                "unlink",
                Args::default().with("missing_ok", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.default_plugins:_phase_timer`
fn phase_timer(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let started = Shared::of(call(world, "time:monotonic", Args::default()).await?);
        let marks = Shared::of(NewDict::default().done());
        let on_step = world.closure(
            "hermes_cli.default_plugins:_phase_timer.<locals>.on_step",
            &[],
            phase_timer_on_step,
            vec![Param {
                name: "phase",
                kind: "",
                default: None,
            }],
            &[("marks", &marks)],
        );
        let report = world.closure(
            "hermes_cli.default_plugins:_phase_timer.<locals>.report",
            &[],
            phase_timer_report,
            vec![],
            &[("marks", &marks), ("started", &started)],
        );
        Ok(Val::tuple([on_step.clone(), report.clone()]))
    })
}

/// `hermes_cli.default_plugins:_phase_timer.<locals>.on_step`
fn phase_timer_on_step(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let phase = locals.take("phase");
        let marks = locals.shared("marks");
        world
            .call(
                &marks.get(),
                "setdefault",
                Args::new([
                    call(
                        world,
                        "builtins:str",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([phase.clone(), text("value"), phase.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    call(world, "time:monotonic", Args::default()).await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.default_plugins:_phase_timer.<locals>.report`
fn phase_timer_report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marks = locals.shared("marks");
        let started = locals.shared("started");
        let end = call(world, "time:monotonic", Args::default()).await?;
        let load = world
            .call(
                &marks.get(),
                "get",
                Args::new([text("loading_tools"), end.clone()]),
            )
            .await?;
        let deps = call(
            world,
            "builtins:min",
            Args::new([
                world
                    .call(
                        &marks.get(),
                        "get",
                        Args::new([text("python_packages"), load.clone()]),
                    )
                    .await?,
                load.clone(),
            ]),
        )
        .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("fetch+place ");
            shown_1 += &shown(
                world,
                &op(world, Op::Sub, &deps, &started.get()).await?,
                ' ',
                ".1f",
            )
            .await?;
            shown_1.push_str("s, enable+deps ");
            shown_1 += &shown(world, &op(world, Op::Sub, &load, &deps).await?, ' ', ".1f").await?;
            shown_1.push_str("s, load ");
            shown_1 += &shown(world, &op(world, Op::Sub, &end, &load).await?, ' ', ".1f").await?;
            shown_1.push_str("s, total ");
            shown_1 += &shown(
                world,
                &op(world, Op::Sub, &end, &started.get()).await?,
                ' ',
                ".1f",
            )
            .await?;
            shown_1.push_str("s");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.default_plugins:_invoke_install`
fn invoke_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let install = locals.take("install");
        let name = locals.take("name");
        let discard = locals.take("discard");
        let on_step = locals.take("on_step");
        let params = world
            .get(
                &call(world, "inspect:signature", Args::new([install.clone()])).await?,
                "parameters",
            )
            .await?;
        if (contains(world, &params, &text("on_step")).await?) || {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world.call(&params, "values", Args::default()).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let p = thing_4;
                if is_same(
                    &world.get(&p, "kind").await?,
                    &world.look_up("inspect:Parameter.VAR_KEYWORD").await?,
                ) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return world
                .call(
                    &install,
                    "__call__",
                    Args::new([name.clone()])
                        .with("discard", discard.clone())
                        .with("on_step", on_step.clone()),
                )
                .await;
        }
        world
            .call(
                &install,
                "__call__",
                Args::new([name.clone()]).with("discard", discard.clone()),
            )
            .await
    })
}

/// `hermes_cli.default_plugins:fetch_policy`
fn fetch_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        if contains(
            world,
            &Val::tuple([text("1"), text("true"), text("yes")]),
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "os:environ.get",
                                Args::new([text("HERMES_DISABLE_LAZY_INSTALLS"), text("")]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(text("denied"));
        }
        let read_yaml_layers = world
            .look_up("gateway.config_loader:read_yaml_layers")
            .await?;
        let mut security = Val::None;
        let mut done_1 = block(async {
            security = world
                .call(
                    &world
                        .call(&read_yaml_layers, "__call__", Args::new([home.clone()]))
                        .await?,
                    "get",
                    Args::new([text("security")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.default_plugins:logger").await?,
                            "debug",
                            Args::new([
                                text("default plugins: unreadable config for %s"),
                                home.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(text("unreadable")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let allowed = Val::Bool(matches!(
            world
                .call(
                    &if world
                        .is_instance(&security, &world.name("builtins:dict")?)
                        .await?
                    {
                        security.clone()
                    } else {
                        NewDict::default().done()
                    },
                    "get",
                    Args::new([text("allow_lazy_installs"), Val::Bool(true)])
                )
                .await?,
            Val::Bool(true)
        ));
        Ok(if world.is_true(&allowed).await? {
            text("allowed")
        } else {
            text("denied")
        })
    })
}

/// `hermes_cli.default_plugins:fetch_allowed`
fn fetch_allowed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "hermes_cli.default_plugins:fetch_policy",
                    Args::new([home.clone()]),
                )
                .await?,
                &text("allowed"),
            )
            .await?,
        ))
    })
}

/// `hermes_cli.default_plugins:install_defaults`
fn install_defaults(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let say = locals.take("say");
        let entries = locals.take("entries");
        let first_cause = world
            .look_up("hermes_cli.left_core_migration.migrate:_first_cause")
            .await?;
        let install_into = world
            .look_up("hermes_cli.left_core_migration.migrate:_install_into")
            .await?;
        let install_origin = world
            .look_up("hermes_cli.observability.shared_metrics.install_origin:install_origin")
            .await?;
        let left_core_placed = world
            .look_up("hermes_cli.left_core_migration.homes:_placed")
            .await?;
        let home_label = world
            .look_up("hermes_cli.memory_provider_migration:_home_label")
            .await?;
        let note_failure = world
            .look_up("hermes_cli.memory_provider_migration:_note_failure")
            .await?;
        let note_success = world
            .look_up("hermes_cli.memory_provider_migration:_note_success")
            .await?;
        let kept_off_sentence = world
            .look_up("hermes_cli.memory_provider_migration:kept_off_sentence")
            .await?;
        let result = {
            let new_1 = NewDict::default();
            new_1.put(text("installed"), list(vec![]));
            new_1.put(text("owed"), list(vec![]));
            new_1.done()
        };
        let policy = call(
            world,
            "hermes_cli.default_plugins:fetch_policy",
            Args::new([home.clone()]),
        )
        .await?;
        if equal(world, &policy, &text("unreadable")).await? {
            return Ok({
                let new_2 = NewDict::default();
                new_2.all(&result, world).await?;
                new_2.put(
                    text("owed"),
                    list(vec![
                        call(world, "builtins:str", Args::new([home.clone()])).await?,
                    ]),
                );
                new_2.done()
            });
        }
        if equal(world, &policy, &text("denied")).await? {
            return Ok({
                let new_3 = NewDict::default();
                new_3.all(&result, world).await?;
                new_3.put(text("skipped"), text("lazy-installs-disabled"));
                new_3.done()
            });
        }
        let done = call(
            world,
            "hermes_cli.default_plugins:_recorded",
            Args::new([home.clone()]),
        )
        .await?;
        let pending = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &if entries.is_none() {
                    call(
                        world,
                        "hermes_cli.default_plugins:default_entries",
                        Args::default(),
                    )
                    .await?
                } else {
                    entries.clone()
                },
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let entry_2 = thing_6;
                if !(!contains(world, &done, &world.get(&entry_2, "name").await?).await?) {
                    continue;
                }
                all_4.push(entry_2.clone());
            }
            all_4
        });
        let have = set(world, {
            let mut all_7 = Vec::new();
            let mut each_8 = Each::of(world, &pending).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let entry_2 = thing_9;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_settled",
                            Args::new([home.clone(), entry_2.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_7.push(world.get(&entry_2, "name").await?);
            }
            all_7
        })
        .await?;
        let install = world
            .call(
                &install_into,
                "__call__",
                Args::new([home.clone()]).with("consent", Val::Bool(true)),
            )
            .await?;
        let mut leftover = Val::None;
        let mut marker = Val::None;
        let mut outcome = Val::None;
        let mut exc = Val::None;
        let mut each_10 = Each::of(world, &pending).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let entry = thing_11;
            if contains(world, &have, &world.get(&entry, "name").await?).await? {
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_installing",
                            Args::new([home.clone(), entry.clone()]),
                        )
                        .await?,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                continue;
            }
            let [part_12, part_13] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.default_plugins:_phase_timer",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            let on_step = part_12;
            let timing = part_13;
            let mut done_14 = block(async {
                leftover = call(
                    world,
                    "hermes_cli.default_plugins:_installed_dir",
                    Args::new([home.clone(), entry.clone()]),
                )
                .await?;
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_resumable",
                            Args::new([home.clone(), entry.clone(), leftover.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    leftover = Val::None;
                }
                marker = call(
                    world,
                    "hermes_cli.default_plugins:_installing",
                    Args::new([home.clone(), entry.clone()]),
                )
                .await?;
                world
                    .call(
                        &world.get(&marker, "parent").await?,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                world.call(&marker, "touch", Args::default()).await?;
                if !leftover.is_none() {
                    world
                        .call(
                            &call(
                                world,
                                "hermes_cli.default_plugins:_placed",
                                Args::new([home.clone(), entry.clone()]),
                            )
                            .await?,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                    world
                        .call(
                            &world
                                .call(
                                    &left_core_placed,
                                    "__call__",
                                    Args::new([home.clone(), world.get(&entry, "name").await?]),
                                )
                                .await?,
                            "unlink",
                            Args::default().with("missing_ok", Val::Bool(true)),
                        )
                        .await?;
                }
                let scope_15 = world
                    .call(&install_origin, "__call__", Args::new([text("default")]))
                    .await?;
                enter(world, &scope_15).await?;
                let done_16 = block(async {
                    outcome = call(
                        world,
                        "hermes_cli.default_plugins:_invoke_install",
                        Args::new([install.clone(), world.get(&entry, "name").await?])
                            .with("discard", leftover.clone())
                            .with("on_step", on_step.clone()),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_15, done_16).await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_14 {
                let error_17 = error_17.clone();
                if takes(world, &error_17, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_17.clone());
                    done_14 = block(async {
                        outcome = {
                            let new_18 = NewDict::default();
                            new_18.put(text("ok"), Val::Bool(false));
                            new_18.put(
                                text("error"),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            );
                            new_18.done()
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_14?;
            world
                .call(
                    &say,
                    "__call__",
                    Args::new([{
                        let mut shown_19 = String::new();
                        shown_19.push_str("  · timing ");
                        shown_19 +=
                            &shown(world, &world.get(&entry, "name").await?, ' ', "").await?;
                        shown_19.push_str(": ");
                        shown_19 += &shown(
                            world,
                            &world.call(&timing, "__call__", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_19.push_str(" (");
                        shown_19 += &shown(
                            world,
                            &if world
                                .is_true(
                                    &world.call(&outcome, "get", Args::new([text("ok")])).await?,
                                )
                                .await?
                            {
                                text("ok")
                            } else {
                                text("failed")
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_19.push_str(")");
                        Val::from(shown_19)
                    }]),
                )
                .await?;
            if world
                .is_true(&world.call(&outcome, "get", Args::new([text("ok")])).await?)
                .await?
            {
                world
                    .call(
                        &note_success,
                        "__call__",
                        Args::new([
                            home.clone(),
                            call(
                                world,
                                "hermes_cli.default_plugins:_attempt",
                                Args::new([world.get(&entry, "name").await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_placed",
                            Args::new([home.clone(), entry.clone()]),
                        )
                        .await?,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                world
                    .call(
                        &world
                            .call(
                                &left_core_placed,
                                "__call__",
                                Args::new([home.clone(), world.get(&entry, "name").await?]),
                            )
                            .await?,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_installing",
                            Args::new([home.clone(), entry.clone()]),
                        )
                        .await?,
                        "unlink",
                        Args::default().with("missing_ok", Val::Bool(true)),
                    )
                    .await?;
                world
                    .call(&have, "add", Args::new([world.get(&entry, "name").await?]))
                    .await?;
                world
                    .call(
                        &item(world, &result, &text("installed")).await?,
                        "append",
                        Args::new([world.get(&entry, "name").await?]),
                    )
                    .await?;
                world
                    .call(
                        &say,
                        "__call__",
                        Args::new([
                            if world
                                .is_true(
                                    &world
                                        .call(&outcome, "get", Args::new([text("kept_disabled")]))
                                        .await?,
                                )
                                .await?
                            {
                                {
                                    let mut shown_20 = String::new();
                                    shown_20.push_str("  ⚠ Installed default plugin '");
                                    shown_20 +=
                                        &shown(world, &world.get(&entry, "name").await?, ' ', "")
                                            .await?;
                                    shown_20.push_str("' for ");
                                    shown_20 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &home_label,
                                                "__call__",
                                                Args::new([home.clone()]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_20.push_str(", but ");
                                    shown_20 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &kept_off_sentence,
                                                "__call__",
                                                Args::new([
                                                    world.get(&entry, "name").await?,
                                                    home.clone(),
                                                ]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_20)
                                }
                            } else {
                                {
                                    let mut shown_21 = String::new();
                                    shown_21.push_str("  ✓ Installed default plugin '");
                                    shown_21 +=
                                        &shown(world, &world.get(&entry, "name").await?, ' ', "")
                                            .await?;
                                    shown_21.push_str("' for ");
                                    shown_21 += &shown(
                                        world,
                                        &world
                                            .call(
                                                &home_label,
                                                "__call__",
                                                Args::new([home.clone()]),
                                            )
                                            .await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_21)
                                }
                            },
                        ]),
                    )
                    .await?;
                continue;
            }
            world
                .call(
                    &item(world, &result, &text("owed")).await?,
                    "append",
                    Args::new([world.get(&entry, "name").await?]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&outcome, "get", Args::new([text("raced")]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &world
                            .call(
                                &result,
                                "setdefault",
                                Args::new([text("raced"), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([world.get(&entry, "name").await?]),
                    )
                    .await?;
            }
            world
                .call(
                    &note_failure,
                    "__call__",
                    Args::new([
                        home.clone(),
                        call(
                            world,
                            "hermes_cli.default_plugins:_attempt",
                            Args::new([world.get(&entry, "name").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            if !call(
                world,
                "hermes_cli.default_plugins:_installed_dir",
                Args::new([home.clone(), entry.clone()]),
            )
            .await?
            .is_none()
            {
                world
                    .call(
                        &world
                            .get(
                                &call(
                                    world,
                                    "hermes_cli.default_plugins:_placed",
                                    Args::new([home.clone(), entry.clone()]),
                                )
                                .await?,
                                "parent",
                            )
                            .await?,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_placed",
                            Args::new([home.clone(), entry.clone()]),
                        )
                        .await?,
                        "touch",
                        Args::default(),
                    )
                    .await?;
            }
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.default_plugins:_installing",
                        Args::new([home.clone(), entry.clone()]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            world
                .call(
                    &say,
                    "__call__",
                    Args::new([{
                        let mut shown_22 = String::new();
                        shown_22.push_str("  ⚠ Default plugin '");
                        shown_22 +=
                            &shown(world, &world.get(&entry, "name").await?, ' ', "").await?;
                        shown_22.push_str("' could not be installed for ");
                        shown_22 += &shown(
                            world,
                            &world
                                .call(&home_label, "__call__", Args::new([home.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_22.push_str(": ");
                        shown_22 += &shown(
                            world,
                            &world
                                .call(
                                    &first_cause,
                                    "__call__",
                                    Args::new([call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_23 = world
                                                .call(&outcome, "get", Args::new([text("error")]))
                                                .await?;
                                            if world.is_true(&first_23).await? {
                                                first_23
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_22.push_str(
                            ". Hermes retries at a later start; `hermes plugins install ",
                        );
                        shown_22 +=
                            &shown(world, &world.get(&entry, "name").await?, ' ', "").await?;
                        shown_22.push_str("` installs it now.");
                        Val::from(shown_22)
                    }]),
                )
                .await?;
        }
        if world.is_true(&have).await? {
            call(
                world,
                "hermes_cli.default_plugins:_record",
                Args::new([home.clone(), have.clone()]),
            )
            .await?;
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.default_plugins:installer_lock`
fn installer_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wait = locals.take("wait");
        let file_lock = world.look_up("hermes_cli.auth:_file_lock").await?;
        let dependency_home_root = world
            .look_up("pm.environments:dependency_home_root")
            .await?;
        let lock_path = world
            .call(
                &call(
                    world,
                    "hermes_cli.default_plugins:_state",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.default_plugins:Path",
                            Args::new([world
                                .call(&dependency_home_root, "__call__", Args::default())
                                .await?]),
                        )
                        .await?,
                        text("lock"),
                    ]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let scope_1 = world
            .call(
                &file_lock,
                "__call__",
                Args::new([
                    lock_path.clone(),
                    call(world, "threading:local", Args::default()).await?,
                    wait.clone(),
                    text("another default plugin install is running"),
                ]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = world
                .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_GUARD")
                .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let new_5 = op(
                    world,
                    Op::Add,
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_DEPTH")
                                .await?,
                            "get",
                            Args::new([lock_path.clone(), Val::Int(0)]),
                        )
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_DEPTH")
                        .await?,
                    &lock_path,
                    new_5,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_3, done_4).await?;
            let done_6 = block(async {
                locals.give(Val::None).await?;
                Ok(Flow::Next)
            })
            .await;
            block(async {
                let scope_8 = world
                    .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_GUARD")
                    .await?;
                enter(world, &scope_8).await?;
                let done_9 = block(async {
                    let remaining = op(
                        world,
                        Op::Sub,
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_DEPTH")
                                    .await?,
                                "get",
                                Args::new([lock_path.clone(), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?;
                    if ordered(world, &remaining, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_DEPTH")
                                    .await?,
                                "pop",
                                Args::new([lock_path.clone(), Val::None]),
                            )
                            .await?;
                    } else {
                        let new_10 = remaining.clone();
                        put_item(
                            world,
                            &world
                                .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_DEPTH")
                                .await?,
                            &lock_path,
                            new_10,
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                leave(world, &scope_8, done_9).await?;
                Ok(Flow::Next)
            })
            .await?;
            done_6?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.default_plugins:<lambda>:495`
fn lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.default_plugins:installing_in_background`
fn installing_in_background(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let name = locals.take("name");
        let pid_exists_stdlib = world
            .look_up("hermes_cli._subprocess_compat:pid_exists_stdlib")
            .await?;
        let failure_stamp = world
            .look_up("hermes_cli.memory_provider_migration:_failure_stamp")
            .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let dependency_home_root = world
            .look_up("pm.environments:dependency_home_root")
            .await?;
        let mut pid = Val::None;
        let mut started = Val::None;
        let mut owed = Val::None;
        let mut done_1 = block(async {
            let record = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "hermes_cli.default_plugins:_state",
                            Args::new([
                                call(
                                    world,
                                    "hermes_cli.default_plugins:Path",
                                    Args::new([world
                                        .call(&dependency_home_root, "__call__", Args::default())
                                        .await?]),
                                )
                                .await?,
                                text("pass"),
                            ]),
                        )
                        .await?,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            let [part_2, part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &record, &text("pid")).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:float",
                        Args::new([item(world, &record, &text("started")).await?]),
                    )
                    .await?,
                    item(
                        world,
                        &item(world, &record, &text("owed")).await?,
                        &world
                            .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
                            .await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            pid = part_2;
            started = part_3;
            owed = part_4;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:KeyError")?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if (!contains(world, &owed, &name).await?)
            || (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || !(world
                .is_true(
                    &world
                        .call(&pid_exists_stdlib, "__call__", Args::new([pid.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_6 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &world
                        .get(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &failure_stamp,
                                            "__call__",
                                            Args::new([
                                                home.clone(),
                                                call(
                                                    world,
                                                    "hermes_cli.default_plugins:_attempt",
                                                    Args::new([name.clone()]),
                                                )
                                                .await?,
                                            ]),
                                        )
                                        .await?,
                                    "stat",
                                    Args::default(),
                                )
                                .await?,
                            "st_mtime",
                        )
                        .await?,
                    &started,
                    std::cmp::Ordering::is_lt,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_7) = &done_6 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:OSError")?).await? {
                done_6 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
                })
                .await;
            }
        }
        match done_6? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.default_plugins:_pass_in_flight`
fn pass_in_flight(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let pid_exists_stdlib = world
            .look_up("hermes_cli._subprocess_compat:pid_exists_stdlib")
            .await?;
        let lock_path = call(
            world,
            "hermes_cli.default_plugins:_state",
            Args::new([root.clone(), text("lock")]),
        )
        .await?;
        let scope_1 = world
            .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_GUARD")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if ordered(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.default_plugins:_LOCAL_LOCK_DEPTH")
                            .await?,
                        "get",
                        Args::new([
                            world.call(&lock_path, "resolve", Args::default()).await?,
                            Val::Int(0),
                        ]),
                    )
                    .await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut pid = Val::None;
        let mut done_3 = block(async {
            pid = call(
                world,
                "builtins:int",
                Args::new([item(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &lock_path,
                                    "read_text",
                                    Args::default().with("encoding", text("utf-8-sig")),
                                )
                                .await?,
                            "split",
                            Args::default(),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    return Ok(Flow::Return({
                        let first_5 = Val::Bool(
                            equal(world, &world.look_up("os:name").await?, &text("nt")).await?,
                        );
                        if world.is_true(&first_5).await? {
                            Val::Bool(
                                world
                                    .is_instance(&exc, &world.name("builtins:PermissionError")?)
                                    .await?,
                            )
                        } else {
                            first_5
                        }
                    }));
                })
                .await;
            } else if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_7 =
                Val::Bool(ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await?);
            if world.is_true(&first_7).await? {
                {
                    let first_6 = Val::Bool(
                        !equal(
                            world,
                            &pid,
                            &call(world, "os:getpid", Args::default()).await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_6).await? {
                        world
                            .call(&pid_exists_stdlib, "__call__", Args::new([pid.clone()]))
                            .await?
                    } else {
                        first_6
                    }
                }
            } else {
                first_7
            }
        })
    })
}

/// `hermes_cli.default_plugins:_state`
fn state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let name = locals.take("name");
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &root, &text("cache")).await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("default-plugins.");
                shown_1 += &shown(world, &name, ' ', "").await?;
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.default_plugins:_identity`
fn identity(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current_install_identity = world
            .look_up("hermes_cli.boot_bootstrap:current_install_identity")
            .await?;
        let install_root = world.look_up("pm.paths:install_root").await?;
        Ok({
            let first_1 = world
                .call(
                    &current_install_identity,
                    "__call__",
                    Args::new([world
                        .call(&install_root, "__call__", Args::default())
                        .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.default_plugins:_runs_here", runs_here),
    code!(
        "hermes_cli.default_plugins:_core_still_ships",
        core_still_ships
    ),
    code!(
        "hermes_cli.default_plugins:_filter_defaults",
        filter_defaults
    ),
    code!(
        "hermes_cli.default_plugins:default_entries",
        default_entries
    ),
    code!("hermes_cli.default_plugins:_recorded", recorded),
    code!("hermes_cli.default_plugins:_record", record),
    code!("hermes_cli.default_plugins:_recorded_dir", recorded_dir),
    code!("hermes_cli.default_plugins:_installed_dir", installed_dir),
    code!("hermes_cli.default_plugins:_resumable", resumable),
    code!("hermes_cli.default_plugins:_settled", settled),
    code!("hermes_cli.default_plugins:_attempt", attempt),
    code!("hermes_cli.default_plugins:_placed", placed),
    code!("hermes_cli.default_plugins:placed_marker", placed_marker),
    code!("hermes_cli.default_plugins:_installing", installing),
    code!(
        "hermes_cli.default_plugins:installing_marker",
        installing_marker
    ),
    code!(
        "hermes_cli.default_plugins:left_unfinished",
        left_unfinished
    ),
    code!(
        "hermes_cli.default_plugins:forget_unfinished",
        forget_unfinished
    ),
    code!("hermes_cli.default_plugins:_phase_timer", phase_timer),
    code!(
        "hermes_cli.default_plugins:_phase_timer.<locals>.on_step",
        phase_timer_on_step
    ),
    code!(
        "hermes_cli.default_plugins:_phase_timer.<locals>.report",
        phase_timer_report
    ),
    code!("hermes_cli.default_plugins:_invoke_install", invoke_install),
    code!("hermes_cli.default_plugins:fetch_policy", fetch_policy),
    code!("hermes_cli.default_plugins:fetch_allowed", fetch_allowed),
    code!(
        "hermes_cli.default_plugins:install_defaults",
        install_defaults
    ),
    code!("hermes_cli.default_plugins:installer_lock", installer_lock),
    code!("hermes_cli.default_plugins:<lambda>:495", lambda),
    code!(
        "hermes_cli.default_plugins:installing_in_background",
        installing_in_background
    ),
    code!("hermes_cli.default_plugins:_pass_in_flight", pass_in_flight),
    code!("hermes_cli.default_plugins:_state", state),
    code!("hermes_cli.default_plugins:_identity", identity),
];
