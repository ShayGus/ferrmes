//! `hermes_cli.profile_channels` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.profile_channels:_plugin_scope`
fn plugin_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        if source_dir.is_none() {
            locals.give(Val::None).await?;
            return Ok(Val::None);
        }
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([call(world, "builtins:str", Args::new([source_dir.clone()])).await?]),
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
                    &reset_hermes_home_override,
                    "__call__",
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

/// `hermes_cli.profile_channels:platform_env_prefixes`
fn platform_env_prefixes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_id = locals.take("platform_id");
        let canonical = op(
            world,
            Op::Add,
            &world
                .call(
                    &world.call(&platform_id, "upper", Args::default()).await?,
                    "replace",
                    Args::new([text("-"), text("_")]),
                )
                .await?,
            &text("_"),
        )
        .await?;
        Ok(Val::tuple({
            let mut all_1 = Vec::new();
            all_1.push(canonical.clone());
            all_1.extend(
                world
                    .items(
                        &world
                            .call(
                                &world
                                    .look_up(
                                        "hermes_cli.profile_channels:_PLATFORM_ENV_PREFIX_ALIASES",
                                    )
                                    .await?,
                                "get",
                                Args::new([platform_id.clone(), Val::tuple([])]),
                            )
                            .await?,
                    )
                    .await?,
            );
            all_1
        }))
    })
}

/// `hermes_cli.profile_channels:_registry_entries`
fn registry_entries(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let discover_plugins = world.look_up("hermes_cli.plugins:discover_plugins").await?;
            world
                .call(&discover_plugins, "__call__", Args::default())
                .await?;
            let platform_registry = world
                .look_up("gateway.platform_registry:platform_registry")
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(&platform_registry, "all_entries", Args::default())
                        .await?]),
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
        Ok(list(vec![]))
    })
}

/// `hermes_cli.profile_channels:_left_core_platforms`
fn left_core_platforms(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left_core = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE")
            .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &left_core).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let feature = thing_3;
                if !(world
                    .is_true(&world.get(&feature, "platform").await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(feature.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.profile_channels:_shared_with_tools`
fn shared_with_tools(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let shared = call(
            world,
            "builtins:dict",
            Args::new([world
                .look_up("hermes_cli.profile_channels:_SHARED_WITH_TOOLS")
                .await?]),
        )
        .await?;
        world
            .call(
                &shared,
                "update",
                Args::new([{
                    let new_1 = NewDict::default();
                    let mut each_2 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.profile_channels:_left_core_platforms",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let f = thing_3;
                        if !(world
                            .is_true(&world.get(&f, "channel_env_prefixes").await?)
                            .await?)
                        {
                            continue;
                        }
                        new_1.put(
                            world.get(&f, "platform").await?,
                            world.get(&f, "channel_env_prefixes").await?,
                        );
                    }
                    new_1.done()
                }]),
            )
            .await?;
        let scope_4 = call(
            world,
            "hermes_cli.profile_channels:_plugin_scope",
            Args::new([source_dir.clone()]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            let mut each_6 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.profile_channels:_registry_entries",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let entry = thing_7;
                let prefixes = call(
                    world,
                    "builtins:tuple",
                    Args::new([{
                        let first_8 = call(
                            world,
                            "builtins:getattr",
                            Args::new([entry.clone(), text("shared_env_prefixes"), Val::tuple([])]),
                        )
                        .await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            Val::tuple([])
                        }
                    }]),
                )
                .await?;
                if world.is_true(&prefixes).await? {
                    let new_9 = prefixes.clone();
                    put_item(world, &shared, &world.get(&entry, "name").await?, new_9).await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(shared.clone())
    })
}

/// `hermes_cli.profile_channels:platform_ids`
fn platform_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let platform = world.look_up("gateway.config:Platform").await?;
        let ids = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&platform, "__members__").await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                if !(!equal(world, &world.get(&m, "value").await?, &text("local")).await?) {
                    continue;
                }
                all_1.push(world.get(&m, "value").await?);
            }
            all_1
        })
        .await?;
        world
            .call(
                &ids,
                "update",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.profile_channels:_left_core_platforms",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let feature = thing_6;
                        all_4.push(world.get(&feature, "platform").await?);
                    }
                    all_4
                })]),
            )
            .await?;
        let scope_7 = call(
            world,
            "hermes_cli.profile_channels:_plugin_scope",
            Args::new([source_dir.clone()]),
        )
        .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            world
                .call(
                    &ids,
                    "update",
                    Args::new([list({
                        let mut all_9 = Vec::new();
                        let mut each_10 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.profile_channels:_registry_entries",
                                Args::default(),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_11) = each_10.next(world).await? {
                            let entry = thing_11;
                            all_9.push(world.get(&entry, "name").await?);
                        }
                        all_9
                    })]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:sorted", Args::new([ids.clone()])).await
    })
}

/// `hermes_cli.profile_channels:_cred_row_envs`
fn cred_row_envs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let names = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let flatten = Shared::of(Val::None);
        flatten.set(world.closure(
            "hermes_cli.profile_channels:_cred_row_envs.<locals>._flatten",
            &[],
            cred_row_envs_flatten,
            vec![Param {
                name: "spec",
                kind: "",
                default: None,
            }],
            &[("_flatten", &flatten), ("names", &names)],
        ));
        world
            .call(
                &flatten.get(),
                "__call__",
                Args::new([world.get(&row, "creds").await?]),
            )
            .await?;
        if world.is_true(&world.get(&row, "token").await?).await? {
            world
                .call(
                    &names.get(),
                    "add",
                    Args::new([world.get(&row, "token").await?]),
                )
                .await?;
        }
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.extend(world.items(&world.get(&row, "fixed").await?).await?);
                all_3.extend(world.items(&world.get(&row, "optional").await?).await?);
                all_3.extend(
                    world
                        .items(&world.get(&row, "optional_stripped").await?)
                        .await?,
                );
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key_env = thing_2;
            world
                .call(
                    &flatten.get(),
                    "__call__",
                    Args::new([item(world, &key_env, &Val::Int(1)).await?]),
                )
                .await?;
        }
        if world
            .is_true(&world.get(&row, "warn_missing").await?)
            .await?
        {
            world
                .call(
                    &names.get(),
                    "add",
                    Args::new([
                        item(world, &world.get(&row, "warn_missing").await?, &Val::Int(0)).await?,
                    ]),
                )
                .await?;
        }
        if world.is_true(&world.get(&row, "home").await?).await? {
            world
                .call(
                    &names.get(),
                    "update",
                    Args::new([set(
                        world,
                        vec![
                            world.get(&row, "home").await?,
                            {
                                let mut shown_4 = String::new();
                                shown_4 +=
                                    &shown(world, &world.get(&row, "home").await?, ' ', "").await?;
                                shown_4.push_str("_NAME");
                                Val::from(shown_4)
                            },
                            {
                                let mut shown_5 = String::new();
                                shown_5 +=
                                    &shown(world, &world.get(&row, "home").await?, ' ', "").await?;
                                shown_5.push_str("_THREAD_ID");
                                Val::from(shown_5)
                            },
                        ],
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(names.get())
    })
}

/// `hermes_cli.profile_channels:_cred_row_envs.<locals>._flatten`
fn cred_row_envs_flatten(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let spec = locals.take("spec");
        let flatten = locals.shared("_flatten");
        let names = locals.shared("names");
        if world
            .is_instance(&spec, &world.name("builtins:str")?)
            .await?
        {
            world
                .call(&names.get(), "add", Args::new([spec.clone()]))
                .await?;
        } else if world
            .is_instance(
                &spec,
                &Val::tuple([world.name("builtins:tuple")?, world.name("builtins:list")?]),
            )
            .await?
        {
            let mut each_1 = Each::of(world, &spec).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let item_ = thing_2;
                world
                    .call(&flatten.get(), "__call__", Args::new([item_.clone()]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profile_channels:config_env_table_keys`
fn config_env_table_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let config_env = world.look_up("gateway.config_env").await?;
        let envcred = world.look_up("gateway.platform_env:EnvCred").await?;
        let keys = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.get(&config_env, "_ENV_ENABLE_CREDENTIALS").await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let platform = part_3;
            let names = part_4;
            world
                .call(
                    &keys,
                    "update",
                    Args::new([world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([names.clone(), world.get(&platform, "value").await?]),
                        )
                        .await?]),
                )
                .await?;
        }
        let mut step = Val::None;
        let mut each_5 = Each::of(world, &entries).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let entry = thing_6;
            world
                .call(
                    &keys,
                    "update",
                    Args::new([world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([
                                {
                                    let first_7 = call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            entry.clone(),
                                            text("env_enable_credentials"),
                                            Val::tuple([]),
                                        ]),
                                    )
                                    .await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        Val::tuple([])
                                    }
                                },
                                world.get(&entry, "name").await?,
                            ]),
                        )
                        .await?]),
                )
                .await?;
            let mut each_8 = Each::of(world, &{
                let first_10 = call(
                    world,
                    "builtins:getattr",
                    Args::new([entry.clone(), text("env_overrides"), Val::tuple([])]),
                )
                .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_9) = each_8.next(world).await? {
                step = thing_9;
                if world.is_instance(&step, &envcred).await? {
                    world
                        .call(
                            &keys,
                            "update",
                            Args::new([world
                                .call(
                                    &world.name("builtins:dict")?,
                                    "fromkeys",
                                    Args::new([
                                        call(
                                            world,
                                            "hermes_cli.profile_channels:_cred_row_envs",
                                            Args::new([step.clone()]),
                                        )
                                        .await?,
                                        world.get(&step, "platform.value").await?,
                                    ]),
                                )
                                .await?]),
                        )
                        .await?;
                }
            }
        }
        Ok(keys.clone())
    })
}

/// `hermes_cli.profile_channels:_env_override_steps`
fn env_override_steps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entry = thing_3;
                let mut each_4 = Each::of(world, &{
                    let first_6 = call(
                        world,
                        "builtins:getattr",
                        Args::new([entry.clone(), text("env_overrides"), Val::tuple([])]),
                    )
                    .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let step = thing_5;
                    all_1.push(step.clone());
                }
            }
            all_1
        }))
    })
}

/// `hermes_cli.profile_channels:declared_channel_env_keys`
fn declared_channel_env_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let keys = world
            .call(
                &world.name("builtins:dict")?,
                "fromkeys",
                Args::new([
                    world
                        .look_up("hermes_cli.profile_channels:_GATEWAY_POLICY_KEYS")
                        .await?,
                    world
                        .look_up("hermes_cli.profile_channels:GATEWAY_POLICY_ID")
                        .await?,
                ]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.profile_channels:_left_core_platforms",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let feature = thing_2;
            world
                .call(
                    &keys,
                    "update",
                    Args::new([world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([
                                world.get(&feature, "enable_env").await?,
                                world.get(&feature, "platform").await?,
                            ]),
                        )
                        .await?]),
                )
                .await?;
        }
        let mut entries = Val::None;
        let scope_3 = call(
            world,
            "hermes_cli.profile_channels:_plugin_scope",
            Args::new([source_dir.clone()]),
        )
        .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            entries = call(
                world,
                "hermes_cli.profile_channels:_registry_entries",
                Args::default(),
            )
            .await?;
            let mut name = Val::None;
            let mut each_5 = Each::of(world, &entries).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let entry = thing_6;
                let mut each_7 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_9 = Vec::new();
                        all_9.extend(
                            world
                                .items(&world.get(&entry, "required_env").await?)
                                .await?,
                        );
                        all_9.push(world.get(&entry, "allowed_users_env").await?);
                        all_9.push(world.get(&entry, "allow_all_env").await?);
                        all_9.push(world.get(&entry, "cron_deliver_env_var").await?);
                        all_9
                    }),
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    name = thing_8;
                    if world.is_true(&name).await? {
                        put_item(world, &keys, &name, world.get(&entry, "name").await?).await?;
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_10 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_10).await?;
        let done_11 = block(async {
            world
                .call(
                    &keys,
                    "update",
                    Args::new([call(
                        world,
                        "hermes_cli.profile_channels:config_env_table_keys",
                        Args::new([entries.clone()]),
                    )
                    .await?]),
                )
                .await?;
            let mut platform = Val::None;
            let mut kw = Val::None;
            let mut each_12 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.profile_channels:_env_override_steps",
                    Args::new([entries.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let step = thing_13;
                if world
                    .is_instance(
                        &step,
                        &world.look_up("hermes_cli.profile_channels:partial").await?,
                    )
                    .await?
                {
                    platform = world
                        .call(
                            &world.get(&step, "keywords").await?,
                            "get",
                            Args::new([text("platform")]),
                        )
                        .await?;
                    let mut each_14 =
                        Each::of(world, &Val::tuple([text("env"), text("env_base")])).await?;
                    while let Some(thing_15) = each_14.next(world).await? {
                        kw = thing_15;
                        if world
                            .is_true(
                                &world
                                    .call(
                                        &world.get(&step, "keywords").await?,
                                        "get",
                                        Args::new([kw.clone()]),
                                    )
                                    .await?,
                            )
                            .await?
                            && !platform.is_none()
                        {
                            let new_16 = world.get(&platform, "value").await?;
                            put_item(
                                world,
                                &keys,
                                &item(world, &world.get(&step, "keywords").await?, &kw).await?,
                                new_16,
                            )
                            .await?;
                        }
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_10, done_11).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(keys.clone())
    })
}

/// `hermes_cli.profile_channels:_policy_env_keys`
fn policy_env_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let names = call(
            world,
            "builtins:set",
            Args::new([world
                .look_up("hermes_cli.profile_channels:_GATEWAY_POLICY_KEYS")
                .await?]),
        )
        .await?;
        let mut entries = Val::None;
        let scope_1 = call(
            world,
            "hermes_cli.profile_channels:_plugin_scope",
            Args::new([source_dir.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            entries = call(
                world,
                "hermes_cli.profile_channels:_registry_entries",
                Args::default(),
            )
            .await?;
            let mut each_3 = Each::of(world, &entries).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let entry = thing_4;
                world
                    .call(
                        &names,
                        "update",
                        Args::new([list({
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(
                                world,
                                &Val::tuple([
                                    world.get(&entry, "allowed_users_env").await?,
                                    world.get(&entry, "allow_all_env").await?,
                                    world.get(&entry, "cron_deliver_env_var").await?,
                                ]),
                            )
                            .await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let n = thing_7;
                                if !world.is_true(&n).await? {
                                    continue;
                                }
                                all_5.push(n.clone());
                            }
                            all_5
                        })]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_8 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
            let envcred = world.look_up("gateway.platform_env:EnvCred").await?;
            let mut base = Val::None;
            let mut each_10 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.profile_channels:_env_override_steps",
                    Args::new([entries.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let step = thing_11;
                if world.is_instance(&step, &envcred).await?
                    && world.is_true(&world.get(&step, "home").await?).await?
                {
                    world
                        .call(
                            &names,
                            "update",
                            Args::new([set(
                                world,
                                vec![
                                    world.get(&step, "home").await?,
                                    {
                                        let mut shown_12 = String::new();
                                        shown_12 += &shown(
                                            world,
                                            &world.get(&step, "home").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_12.push_str("_NAME");
                                        Val::from(shown_12)
                                    },
                                    {
                                        let mut shown_13 = String::new();
                                        shown_13 += &shown(
                                            world,
                                            &world.get(&step, "home").await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        shown_13.push_str("_THREAD_ID");
                                        Val::from(shown_13)
                                    },
                                ],
                            )
                            .await?]),
                        )
                        .await?;
                } else if world
                    .is_instance(
                        &step,
                        &world.look_up("hermes_cli.profile_channels:partial").await?,
                    )
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&step, "keywords").await?,
                                    "get",
                                    Args::new([text("env_base")]),
                                )
                                .await?,
                        )
                        .await?
                {
                    base = item(
                        world,
                        &world.get(&step, "keywords").await?,
                        &text("env_base"),
                    )
                    .await?;
                    world
                        .call(
                            &names,
                            "update",
                            Args::new([set(
                                world,
                                vec![
                                    base.clone(),
                                    {
                                        let mut shown_14 = String::new();
                                        shown_14 += &shown(world, &base, ' ', "").await?;
                                        shown_14.push_str("_NAME");
                                        Val::from(shown_14)
                                    },
                                    {
                                        let mut shown_15 = String::new();
                                        shown_15 += &shown(world, &base, ' ', "").await?;
                                        shown_15.push_str("_THREAD_ID");
                                        Val::from(shown_15)
                                    },
                                ],
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(names.clone())
    })
}

/// `hermes_cli.profile_channels:non_exclusive_platforms`
fn non_exclusive_platforms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let names = locals.take("names");
        let profile_is_parked = world
            .look_up("hermes_cli.profiles:profile_is_parked")
            .await?;
        let wanted = call(world, "builtins:set", Args::new([names.clone()])).await?;
        if !world.is_true(&wanted).await?
            || (!home.is_none()
                && world
                    .is_true(
                        &world
                            .call(&profile_is_parked, "__call__", Args::new([home.clone()]))
                            .await?,
                    )
                    .await?)
        {
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        let scope_1 = call(
            world,
            "hermes_cli.profile_channels:_plugin_scope",
            Args::new([home.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let scope_3 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_3).await?;
            let done_4 = block(async {
                let discover_plugins = world.look_up("hermes_cli.plugins:discover_plugins").await?;
                world
                    .call(&discover_plugins, "__call__", Args::default())
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_3, done_4).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            let platform_registry = world
                .look_up("gateway.platform_registry:platform_registry")
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &wanted).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let name = thing_7;
                            if !(!(world
                                .is_true(
                                    &call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([
                                            world
                                                .call(
                                                    &platform_registry,
                                                    "get",
                                                    Args::new([name.clone()]),
                                                )
                                                .await?,
                                            text("credential_exclusive"),
                                            Val::Bool(true),
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?))
                            {
                                continue;
                            }
                            all_5.push(name.clone());
                        }
                        all_5
                    })]),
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

/// `hermes_cli.profile_channels:credential_env_keys`
fn credential_env_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.profile_channels:_left_core_platforms",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let feature = thing_2;
            world
                .call(
                    &keys,
                    "update",
                    Args::new([world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([
                                world.get(&feature, "enable_env").await?,
                                world.get(&feature, "platform").await?,
                            ]),
                        )
                        .await?]),
                )
                .await?;
        }
        let entries = call(
            world,
            "hermes_cli.profile_channels:_registry_entries",
            Args::default(),
        )
        .await?;
        let mut entry = Val::None;
        let mut each_3 = Each::of(world, &entries).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            entry = thing_4;
            world
                .call(
                    &keys,
                    "update",
                    Args::new([world
                        .call(
                            &world.name("builtins:dict")?,
                            "fromkeys",
                            Args::new([
                                world.get(&entry, "required_env").await?,
                                world.get(&entry, "name").await?,
                            ]),
                        )
                        .await?]),
                )
                .await?;
        }
        let scope_5 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let config_env = world.look_up("gateway.config_env").await?;
            let envcred = world.look_up("gateway.platform_env:EnvCred").await?;
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&config_env, "_ENV_ENABLE_CREDENTIALS").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let platform = part_9;
                let names = part_10;
                world
                    .call(
                        &keys,
                        "update",
                        Args::new([world
                            .call(
                                &world.name("builtins:dict")?,
                                "fromkeys",
                                Args::new([names.clone(), world.get(&platform, "value").await?]),
                            )
                            .await?]),
                    )
                    .await?;
            }
            let mut each_11 = Each::of(world, &entries).await?;
            while let Some(thing_12) = each_11.next(world).await? {
                entry = thing_12;
                world
                    .call(
                        &keys,
                        "update",
                        Args::new([world
                            .call(
                                &world.name("builtins:dict")?,
                                "fromkeys",
                                Args::new([
                                    world.get(&entry, "env_enable_credentials").await?,
                                    world.get(&entry, "name").await?,
                                ]),
                            )
                            .await?]),
                    )
                    .await?;
            }
            let mut creds = Val::None;
            let mut group = Val::None;
            let mut each_13 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.profile_channels:_env_override_steps",
                    Args::new([entries.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_14) = each_13.next(world).await? {
                let step = thing_14;
                if world.is_instance(&step, &envcred).await? {
                    creds = call(world, "builtins:set", Args::default()).await?;
                    let mut each_15 = Each::of(world, &world.get(&step, "creds").await?).await?;
                    while let Some(thing_16) = each_15.next(world).await? {
                        group = thing_16;
                        world
                            .call(
                                &creds,
                                "update",
                                Args::new([
                                    if world
                                        .is_instance(&group, &world.name("builtins:str")?)
                                        .await?
                                    {
                                        Val::tuple([group.clone()])
                                    } else {
                                        group.clone()
                                    },
                                ]),
                            )
                            .await?;
                    }
                    if world.is_true(&world.get(&step, "token").await?).await? {
                        world
                            .call(&creds, "add", Args::new([world.get(&step, "token").await?]))
                            .await?;
                    }
                    world
                        .call(
                            &keys,
                            "update",
                            Args::new([world
                                .call(
                                    &world.name("builtins:dict")?,
                                    "fromkeys",
                                    Args::new([
                                        creds.clone(),
                                        world.get(&step, "platform.value").await?,
                                    ]),
                                )
                                .await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_17 = NewDict::default();
            let mut each_18 =
                Each::of(world, &world.call(&keys, "items", Args::default()).await?).await?;
            while let Some(thing_19) = each_18.next(world).await? {
                let [part_20, part_21] = unpack(world, &thing_19).await?;
                let key = part_20;
                let pid = part_21;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &key,
                                "endswith",
                                Args::new([world
                                    .look_up("hermes_cli.profile_channels:_CREDENTIAL_SUFFIXES")
                                    .await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                new_17.put(key.clone(), pid.clone());
            }
            new_17.done()
        })
    })
}

/// `hermes_cli.profile_channels:_env_values`
fn env_values(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_path = locals.take("env_path");
        let wanted = locals.take("wanted");
        let values = NewDict::default().done();
        if !(world
            .is_true(&world.call(&env_path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(values.clone());
        }
        let resolve_home_dotenv = world
            .look_up("hermes_cli.env_loader:resolve_home_dotenv")
            .await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let resolved = world
                .call(
                    &resolve_home_dotenv,
                    "__call__",
                    Args::new([world.get(&env_path, "parent").await?])
                        .with("include_managed", Val::Bool(false)),
                )
                .await?;
            let mut each_3 = Each::of(
                world,
                &world.call(&resolved, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let key = part_5;
                let value = part_6;
                if (wanted.is_none() || (contains(world, &wanted, &key).await?))
                    && world.is_true(&value).await?
                    && world
                        .is_true(&world.call(&value, "strip", Args::default()).await?)
                        .await?
                {
                    put_item(
                        world,
                        &values,
                        &key,
                        world.call(&value, "strip", Args::default()).await?,
                    )
                    .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(values.clone())
    })
}

/// `hermes_cli.profile_channels:_explicit_enabled`
fn explicit_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let pid = locals.take("pid");
        let gateway = if world
            .is_instance(
                &world
                    .call(&raw, "get", Args::new([text("gateway")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            item(world, &raw, &text("gateway")).await?
        } else {
            NewDict::default().done()
        };
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .call(&raw, "get", Args::new([text("platforms")]))
                    .await?,
                world
                    .call(&gateway, "get", Args::new([text("platforms")]))
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let section = thing_2;
            let block_ = if world
                .is_instance(&section, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&section, "get", Args::new([pid.clone()]))
                    .await?
            } else {
                Val::None
            };
            if world
                .is_instance(&block_, &world.name("builtins:dict")?)
                .await?
                && (contains(world, &block_, &text("enabled")).await?)
            {
                return call(
                    world,
                    "builtins:bool",
                    Args::new([item(world, &block_, &text("enabled")).await?]),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profile_channels:_shared_adapters_active`
fn shared_adapters_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let shared = locals.take("shared");
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        if source_dir.is_none() {
            return call(world, "builtins:set", Args::new([shared.clone()])).await;
        }
        let mut raw = NewDict::default().done();
        if world
            .is_true(
                &world
                    .call(
                        &config_exists,
                        "__call__",
                        Args::new([op(world, Op::Div, &source_dir, &text("config.yaml")).await?]),
                    )
                    .await?,
            )
            .await?
        {
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                raw = {
                    let first_3 = world
                        .call(
                            &read_user_config_raw,
                            "__call__",
                            Args::new([
                                op(world, Op::Div, &source_dir, &text("config.yaml")).await?
                            ]),
                        )
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        NewDict::default().done()
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let env = call(
            world,
            "hermes_cli.profile_channels:_env_values",
            Args::new([op(world, Op::Div, &source_dir, &text(".env")).await?]),
        )
        .await?;
        let creds_by_platform = NewDict::default().done();
        let scope_4 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            let config_env = world.look_up("gateway.config_env").await?;
            let mut each_6 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&config_env, "_ENV_ENABLE_CREDENTIALS").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let platform = part_8;
                let names = part_9;
                let new_10 = call(world, "builtins:set", Args::new([names.clone()])).await?;
                put_item(
                    world,
                    &creds_by_platform,
                    &world.get(&platform, "value").await?,
                    new_10,
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut entries = Val::None;
        let scope_11 = call(
            world,
            "hermes_cli.profile_channels:_plugin_scope",
            Args::new([source_dir.clone()]),
        )
        .await?;
        enter(world, &scope_11).await?;
        let done_12 = block(async {
            entries = call(
                world,
                "hermes_cli.profile_channels:_registry_entries",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_11, done_12).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut entry = Val::None;
        let mut each_13 = Each::of(world, &entries).await?;
        while let Some(thing_14) = each_13.next(world).await? {
            entry = thing_14;
            if world
                .is_true(&world.get(&entry, "env_enable_credentials").await?)
                .await?
            {
                world
                    .call(
                        &creds_by_platform,
                        "setdefault",
                        Args::new([
                            world.get(&entry, "name").await?,
                            call(
                                world,
                                "builtins:set",
                                Args::new([world.get(&entry, "env_enable_credentials").await?]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
            }
        }
        let mut each_15 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.profile_channels:_left_core_platforms",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_16) = each_15.next(world).await? {
            let feature = thing_16;
            world
                .call(
                    &creds_by_platform,
                    "setdefault",
                    Args::new([
                        world.get(&feature, "platform").await?,
                        call(
                            world,
                            "builtins:set",
                            Args::new([world.get(&feature, "enable_env").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        let mut each_17 = Each::of(world, &entries).await?;
        while let Some(thing_18) = each_17.next(world).await? {
            entry = thing_18;
            world
                .call(
                    &creds_by_platform,
                    "setdefault",
                    Args::new([
                        world.get(&entry, "name").await?,
                        call(
                            world,
                            "builtins:set",
                            Args::new([world.get(&entry, "required_env").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        let active = call(world, "builtins:set", Args::default()).await?;
        let mut each_19 = Each::of(world, &shared).await?;
        while let Some(thing_20) = each_19.next(world).await? {
            let pid = thing_20;
            let explicit = call(
                world,
                "hermes_cli.profile_channels:_explicit_enabled",
                Args::new([raw.clone(), pid.clone()]),
            )
            .await?;
            if !explicit.is_none() {
                if world.is_true(&explicit).await? {
                    world.call(&active, "add", Args::new([pid.clone()])).await?;
                }
                continue;
            }
            let creds = {
                let first_21 = world
                    .call(&creds_by_platform, "get", Args::new([pid.clone()]))
                    .await?;
                if world.is_true(&first_21).await? {
                    first_21
                } else {
                    call(world, "builtins:set", Args::default()).await?
                }
            };
            if world.is_true(&creds).await? && {
                let mut found_22 = true;
                let mut each_24 = Each::of(world, &creds).await?;
                'search_23: while let Some(thing_25) = each_24.next(world).await? {
                    let name = thing_25;
                    if !(world
                        .is_true(&world.call(&env, "get", Args::new([name.clone()])).await?)
                        .await?)
                    {
                        found_22 = false;
                        break 'search_23;
                    }
                }
                found_22
            } {
                world.call(&active, "add", Args::new([pid.clone()])).await?;
            }
        }
        Ok(active.clone())
    })
}

/// `hermes_cli.profile_channels:ChannelKeyIndex.__init__`
fn channel_key_index_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let source_dir = locals.take("source_dir");
        world.set(&this, "source_dir", source_dir.clone()).await?;
        world
            .set(
                &this,
                "platforms",
                call(
                    world,
                    "hermes_cli.profile_channels:platform_ids",
                    Args::new([source_dir.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "declared",
                call(
                    world,
                    "hermes_cli.profile_channels:declared_channel_env_keys",
                    Args::new([source_dir.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "policy",
                call(
                    world,
                    "hermes_cli.profile_channels:_policy_env_keys",
                    Args::new([source_dir.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "shared",
                call(
                    world,
                    "hermes_cli.profile_channels:_shared_with_tools",
                    Args::new([source_dir.clone()]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "shared_active",
                call(
                    world,
                    "hermes_cli.profile_channels:_shared_adapters_active",
                    Args::new([source_dir.clone(), world.get(&this, "shared").await?]),
                )
                .await?,
            )
            .await?;
        world.set(&this, "_prefixes", call(world, "builtins:sorted", Args::new([list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &world.get(&this, "platforms").await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let pid = thing_3;
let mut each_4 = Each::of(world, &world.call(&world.name("builtins:dict")?, "fromkeys", Args::new([Val::tuple({ let mut all_6 = Vec::new();
all_6.extend(world.items(&call(world, "hermes_cli.profile_channels:platform_env_prefixes", Args::new([pid.clone()])).await?).await?);
all_6.extend(world.items(&world.call(&world.get(&this, "shared").await?, "get", Args::new([pid.clone(), Val::tuple([])])).await?).await?);
all_6 })])).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let prefix = thing_5;
all_1.push(Val::tuple([prefix.clone(), pid.clone()]));
}
}
all_1 })]).with("key", world.closure("hermes_cli.profile_channels:ChannelKeyIndex.__init__.<locals>.<lambda>", &[], channel_key_index_init_lambda, vec![Param { name: "item", kind: "", default: None }], &[]))).await?).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.profile_channels:ChannelKeyIndex.__init__.<locals>.<lambda>`
fn channel_key_index_init_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        Ok(negative(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([item(world, &item_, &Val::Int(0)).await?]),
            )
            .await?,
        )
        .await?)
    })
}

/// `hermes_cli.profile_channels:ChannelKeyIndex.platform_for`
fn channel_key_index_platform_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let pid = {
            let first_7 = world
                .call(
                    &world.get(&this, "declared").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let mut found_1 = None;
                    let mut each_3 = Each::of(world, &world.get(&this, "_prefixes").await?).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_4).await?;
                        let prefix = part_5;
                        let pid_2 = part_6;
                        if !(world
                            .is_true(
                                &world
                                    .call(&key, "startswith", Args::new([prefix.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        found_1 = Some(pid_2.clone());
                        break 'search_2;
                    }
                    match found_1 {
                        Some(found_1) => found_1,
                        None => Val::None,
                    }
                }
            }
        };
        if pid.is_none() {
            return Ok(Val::None);
        }
        let shared = world
            .call(
                &world.get(&this, "shared").await?,
                "get",
                Args::new([pid.clone()]),
            )
            .await?;
        if world.is_true(&shared).await?
            && world
                .is_true(
                    &world
                        .call(&key, "startswith", Args::new([shared.clone()]))
                        .await?,
                )
                .await?
            && (!contains(world, &world.get(&this, "shared_active").await?, &pid).await?)
            && !(world
                .is_true(
                    &world
                        .call(&this, "_is_policy", Args::new([key.clone()]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        Ok(pid.clone())
    })
}

/// `hermes_cli.profile_channels:ChannelKeyIndex._is_policy`
fn channel_key_index_is_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        Ok({
            let first_5 =
                Val::Bool(contains(world, &world.get(&this, "policy").await?, &key).await?);
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &world
                            .look_up("hermes_cli.profile_channels:_POLICY_MARKERS")
                            .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let marker = thing_4;
                        if (contains(world, &key, &marker).await?) {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            }
        })
    })
}

/// `hermes_cli.profile_channels:_env_key_of_line`
fn env_key_of_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        let match_ = world
            .call(
                &world
                    .look_up("hermes_cli.profile_channels:_ENV_LINE_RE")
                    .await?,
                "match",
                Args::new([line.clone()]),
            )
            .await?;
        Ok(if world.is_true(&match_).await? {
            world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.profile_channels:strip_channel_env_file`
fn strip_channel_env_file(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_path = locals.take("env_path");
        let mut index = locals.take("index");
        if !(world
            .is_true(&world.call(&env_path, "is_file", Args::default()).await?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        index = {
            let first_1 = index.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.profile_channels:ChannelKeyIndex",
                    Args::default(),
                )
                .await?
            }
        };
        let removed = NewDict::default().done();
        let kept = list(vec![]);
        let text_ = world
            .call(
                &env_path,
                "read_text",
                Args::default()
                    .with("encoding", text("utf-8-sig"))
                    .with("errors", text("replace")),
            )
            .await?;
        let mut each_2 = Each::of(
            world,
            &world.call(&text_, "splitlines", Args::default()).await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let line = thing_3;
            let key = call(
                world,
                "hermes_cli.profile_channels:_env_key_of_line",
                Args::new([line.clone()]),
            )
            .await?;
            let platform = if world.is_true(&key).await? {
                world
                    .call(&index, "platform_for", Args::new([key.clone()]))
                    .await?
            } else {
                Val::None
            };
            if key.is_none() || platform.is_none() {
                world
                    .call(&kept, "append", Args::new([line.clone()]))
                    .await?;
            } else {
                world
                    .call(
                        &world
                            .call(
                                &removed,
                                "setdefault",
                                Args::new([platform.clone(), list(vec![])]),
                            )
                            .await?,
                        "append",
                        Args::new([key.clone()]),
                    )
                    .await?;
            }
        }
        if world.is_true(&removed).await? {
            world
                .call(
                    &env_path,
                    "write_text",
                    Args::new([op(
                        world,
                        Op::Add,
                        &world
                            .call(&text("\n"), "join", Args::new([kept.clone()]))
                            .await?,
                        &if world
                            .is_true(
                                &world
                                    .call(&text_, "endswith", Args::new([text("\n")]))
                                    .await?,
                            )
                            .await?
                            || world.is_true(&kept).await?
                        {
                            text("\n")
                        } else {
                            text("")
                        },
                    )
                    .await?])
                    .with("encoding", text("utf-8")),
                )
                .await?;
        }
        Ok(removed.clone())
    })
}

/// `hermes_cli.profile_channels:_channel_config_paths`
fn channel_config_paths(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let platforms = locals.take("platforms");
        let paths = list(vec![]);
        let gateway = if world
            .is_instance(
                &world
                    .call(&raw, "get", Args::new([text("gateway")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            item(world, &raw, &text("gateway")).await?
        } else {
            NewDict::default().done()
        };
        if contains(world, &raw, &text("platforms")).await? {
            world
                .call(
                    &paths,
                    "append",
                    Args::new([Val::tuple([text("platforms")])]),
                )
                .await?;
        }
        if contains(world, &gateway, &text("platforms")).await? {
            world
                .call(
                    &paths,
                    "append",
                    Args::new([Val::tuple([text("gateway"), text("platforms")])]),
                )
                .await?;
        }
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.profile_channels:_GATEWAY_OWNER_KEYS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            if contains(world, &raw, &key).await? {
                world
                    .call(&paths, "append", Args::new([Val::tuple([key.clone()])]))
                    .await?;
            }
            if contains(world, &gateway, &key).await? {
                world
                    .call(
                        &paths,
                        "append",
                        Args::new([Val::tuple([text("gateway"), key.clone()])]),
                    )
                    .await?;
            }
        }
        let mut each_3 = Each::of(world, &platforms).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let pid = thing_4;
            if contains(world, &raw, &pid).await? {
                world
                    .call(&paths, "append", Args::new([Val::tuple([pid.clone()])]))
                    .await?;
            }
            if contains(world, &gateway, &pid).await? {
                world
                    .call(
                        &paths,
                        "append",
                        Args::new([Val::tuple([text("gateway"), pid.clone()])]),
                    )
                    .await?;
            }
        }
        Ok(paths.clone())
    })
}

/// `hermes_cli.profile_channels:strip_channel_config`
fn strip_channel_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let mut index = locals.take("index");
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([config_path.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        let atomic_config_replace = world
            .look_up("hermes_cli.config:atomic_config_replace")
            .await?;
        let read_user_config_raw = world
            .look_up("hermes_cli.config:read_user_config_raw")
            .await?;
        index = {
            let first_1 = index.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.profile_channels:ChannelKeyIndex",
                    Args::default(),
                )
                .await?
            }
        };
        let raw = world
            .call(
                &read_user_config_raw,
                "__call__",
                Args::new([config_path.clone()]),
            )
            .await?;
        let paths = call(
            world,
            "hermes_cli.profile_channels:_channel_config_paths",
            Args::new([raw.clone(), world.get(&index, "platforms").await?]),
        )
        .await?;
        if !world.is_true(&paths).await? {
            return Ok(list(vec![]));
        }
        let mut seg = Val::None;
        let mut each_2 = Each::of(world, &paths).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let path = thing_3;
            let mut node = raw.clone();
            let mut each_4 = Each::of(
                world,
                &item(
                    world,
                    &path,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                seg = thing_5;
                node = item(world, &node, &seg).await?;
            }
            world
                .call(
                    &node,
                    "pop",
                    Args::new([item(world, &path, &Val::Int(-1)).await?, Val::None]),
                )
                .await?;
        }
        if world
            .is_instance(
                &world
                    .call(&raw, "get", Args::new([text("gateway")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
            && !(world
                .is_true(&item(world, &raw, &text("gateway")).await?)
                .await?)
        {
            world
                .call(&raw, "pop", Args::new([text("gateway")]))
                .await?;
        }
        world
            .call(
                &atomic_config_replace,
                "__call__",
                Args::new([config_path.clone(), raw.clone()]),
            )
            .await?;
        Ok(list({
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &paths).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let path_2 = thing_8;
                all_6.push(
                    world
                        .call(&text("."), "join", Args::new([path_2.clone()]))
                        .await?,
                );
            }
            all_6
        }))
    })
}

/// `hermes_cli.profile_channels:channel_state_entries`
fn channel_state_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let mut index = locals.take("index");
        if !(world
            .is_true(&world.call(&root, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        index = {
            let first_1 = index.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.profile_channels:ChannelKeyIndex",
                    Args::default(),
                )
                .await?
            }
        };
        let fixed = set(
            world,
            vec![
                text("platforms"),
                text("pairing"),
                text("whatsapp"),
                text("gateway"),
                text("channel_directory.json"),
                text("channel_aliases.json"),
            ],
        )
        .await?;
        let prefixes = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &world.get(&index, "platforms").await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let pid = thing_4;
                    all_2.push({
                        let mut shown_5 = String::new();
                        shown_5 += &shown(world, &pid, ' ', "").await?;
                        shown_5.push_str("_");
                        Val::from(shown_5)
                    });
                }
                all_2
            })]),
        )
        .await?;
        call(
            world,
            "builtins:sorted",
            Args::new([list({
                let mut all_6 = Vec::new();
                let mut each_7 =
                    Each::of(world, &world.call(&root, "iterdir", Args::default()).await?).await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let entry = thing_8;
                    if !((contains(world, &fixed, &world.get(&entry, "name").await?).await?)
                        || world
                            .is_true(
                                &world
                                    .call(
                                        &world.get(&entry, "name").await?,
                                        "startswith",
                                        Args::new([prefixes.clone()]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_6.push(entry.clone());
                }
                all_6
            })]),
        )
        .await
    })
}

/// `hermes_cli.profile_channels:_remove_entry`
fn remove_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let shutil = world.look_up("shutil").await?;
        if world
            .is_true(&world.call(&entry, "is_symlink", Args::default()).await?)
            .await?
            || !(world
                .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                .await?)
        {
            world
                .call(
                    &entry,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
        } else {
            world
                .call(
                    &shutil,
                    "rmtree",
                    Args::new([entry.clone()]).with("ignore_errors", Val::Bool(true)),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.profile_channels:strip_channel_settings`
fn strip_channel_settings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let include_state = locals.take("include_state");
        let source_dir = locals.take("source_dir");
        let index = call(
            world,
            "hermes_cli.profile_channels:ChannelKeyIndex",
            Args::new([source_dir.clone()]),
        )
        .await?;
        let stripped = call(
            world,
            "builtins:dict",
            Args::new([call(
                world,
                "hermes_cli.profile_channels:strip_channel_env_file",
                Args::new([
                    op(world, Op::Div, &profile_dir, &text(".env")).await?,
                    index.clone(),
                ]),
            )
            .await?]),
        )
        .await?;
        let config_paths = call(
            world,
            "hermes_cli.profile_channels:strip_channel_config",
            Args::new([
                op(world, Op::Div, &profile_dir, &text("config.yaml")).await?,
                index.clone(),
            ]),
        )
        .await?;
        if world.is_true(&config_paths).await? {
            put_item(world, &stripped, &text("config"), config_paths.clone()).await?;
        }
        if world.is_true(&include_state).await? {
            let dropped = list(vec![]);
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.profile_channels:channel_state_entries",
                    Args::new([profile_dir.clone(), index.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let entry = thing_2;
                call(
                    world,
                    "hermes_cli.profile_channels:_remove_entry",
                    Args::new([entry.clone()]),
                )
                .await?;
                world
                    .call(
                        &dropped,
                        "append",
                        Args::new([world.get(&entry, "name").await?]),
                    )
                    .await?;
            }
            if world.is_true(&dropped).await? {
                put_item(world, &stripped, &text("state"), dropped.clone()).await?;
            }
        }
        Ok(stripped.clone())
    })
}

/// `hermes_cli.profile_channels:channel_platforms_configured`
fn channel_platforms_configured(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let index = call(
            world,
            "hermes_cli.profile_channels:ChannelKeyIndex",
            Args::new([profile_dir.clone()]),
        )
        .await?;
        let found = call(world, "builtins:set", Args::default()).await?;
        let env_path = op(world, Op::Div, &profile_dir, &text(".env")).await?;
        if world
            .is_true(&world.call(&env_path, "is_file", Args::default()).await?)
            .await?
        {
            let mut each_1 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &env_path,
                                "read_text",
                                Args::default()
                                    .with("encoding", text("utf-8-sig"))
                                    .with("errors", text("replace")),
                            )
                            .await?,
                        "splitlines",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let line = thing_2;
                let key = call(
                    world,
                    "hermes_cli.profile_channels:_env_key_of_line",
                    Args::new([line.clone()]),
                )
                .await?;
                let platform = if world.is_true(&key).await? {
                    world
                        .call(&index, "platform_for", Args::new([key.clone()]))
                        .await?
                } else {
                    Val::None
                };
                if world.is_true(&platform).await?
                    && (!equal(
                        world,
                        &platform,
                        &world
                            .look_up("hermes_cli.profile_channels:GATEWAY_POLICY_ID")
                            .await?,
                    )
                    .await?)
                {
                    world
                        .call(&found, "add", Args::new([platform.clone()]))
                        .await?;
                }
            }
        }
        let config_path = op(world, Op::Div, &profile_dir, &text("config.yaml")).await?;
        if world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([config_path.clone()]))
                    .await?,
            )
            .await?
        {
            let read_user_config_raw = world
                .look_up("hermes_cli.config:read_user_config_raw")
                .await?;
            let raw = world
                .call(
                    &read_user_config_raw,
                    "__call__",
                    Args::new([config_path.clone()]),
                )
                .await?;
            let mut seg = Val::None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.profile_channels:_channel_config_paths",
                    Args::new([raw.clone(), world.get(&index, "platforms").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let path = thing_4;
                let mut node = raw.clone();
                let mut each_5 = Each::of(world, &path).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    seg = thing_6;
                    node = item(world, &node, &seg).await?;
                }
                if (equal(
                    world,
                    &item(world, &path, &Val::Int(-1)).await?,
                    &text("platforms"),
                )
                .await?)
                    && world
                        .is_instance(&node, &world.name("builtins:dict")?)
                        .await?
                {
                    world
                        .call(
                            &found,
                            "update",
                            Args::new([list({
                                let mut all_7 = Vec::new();
                                let mut each_8 = Each::of(world, &node).await?;
                                while let Some(thing_9) = each_8.next(world).await? {
                                    let k = thing_9;
                                    all_7.push(
                                        call(world, "builtins:str", Args::new([k.clone()])).await?,
                                    );
                                }
                                all_7
                            })]),
                        )
                        .await?;
                } else if contains(
                    world,
                    &world.get(&index, "platforms").await?,
                    &item(world, &path, &Val::Int(-1)).await?,
                )
                .await?
                {
                    world
                        .call(
                            &found,
                            "add",
                            Args::new([item(world, &path, &Val::Int(-1)).await?]),
                        )
                        .await?;
                }
            }
        }
        call(world, "builtins:sorted", Args::new([found.clone()])).await
    })
}

/// `hermes_cli.profile_channels:clone_channels_refusal`
fn clone_channels_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source_dir = locals.take("source_dir");
        let source_label = locals.take("source_label");
        let recorded_served_profiles = world
            .look_up("hermes_cli.gateway_multiplex_served:recorded_served_profiles")
            .await?;
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let served = world
            .call(&recorded_served_profiles, "__call__", Args::default())
            .await?;
        if !world.is_true(&served).await?
            || (ordered(
                world,
                &call(world, "builtins:len", Args::new([served.clone()])).await?,
                &Val::Int(2),
                std::cmp::Ordering::is_lt,
            )
            .await?)
            || (!contains(
                world,
                &set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &served).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let p = thing_3;
                        all_1.push(
                            world
                                .call(&normalize_profile_name, "__call__", Args::new([p.clone()]))
                                .await?,
                        );
                    }
                    all_1
                })
                .await?,
                &world
                    .call(
                        &normalize_profile_name,
                        "__call__",
                        Args::new([source_label.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let configured = call(
            world,
            "hermes_cli.profile_channels:channel_platforms_configured",
            Args::new([source_dir.clone()]),
        )
        .await?;
        let shareable = call(
            world,
            "hermes_cli.profile_channels:non_exclusive_platforms",
            Args::new([source_dir.clone(), configured.clone()]),
        )
        .await?;
        let platforms = list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &configured).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if !(!contains(world, &shareable, &p).await?) {
                    continue;
                }
                all_4.push(p.clone());
            }
            all_4
        });
        if !world.is_true(&platforms).await? {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_7 = String::new();
            shown_7.push_str("--clone-channels would copy ");
            shown_7 += &shown(
                world,
                &world
                    .call(&text(", "), "join", Args::new([platforms.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_7.push_str(" from '");
            shown_7 += &shown(world, &source_label, ' ', "").await?;
            shown_7.push_str("', which the running multiplexed gateway already serves: the bot can only belong to one profile, so the copy would be parked as a duplicate credential. Clone without --clone-channels and give the new profile its own bot (hermes -p <name> setup), or route its chats with gateway.profile_routes instead.");
            Val::from(shown_7)
        })
    })
}

/// `hermes_cli.profile_channels:_config_platform_tokens`
fn config_platform_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let tokens = NewDict::default().done();
        if !(world
            .is_true(
                &world
                    .call(&config_exists, "__call__", Args::new([config_path.clone()]))
                    .await?,
            )
            .await?)
        {
            return Ok(tokens.clone());
        }
        let read_user_config_raw = world
            .look_up("hermes_cli.config:read_user_config_raw")
            .await?;
        let raw = world
            .call(
                &read_user_config_raw,
                "__call__",
                Args::new([config_path.clone()]),
            )
            .await?;
        let gateway = if world
            .is_instance(
                &world
                    .call(&raw, "get", Args::new([text("gateway")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            item(world, &raw, &text("gateway")).await?
        } else {
            NewDict::default().done()
        };
        let mut pid = Val::None;
        let mut block_ = Val::None;
        let mut token = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                world
                    .call(&raw, "get", Args::new([text("platforms")]))
                    .await?,
                world
                    .call(&gateway, "get", Args::new([text("platforms")]))
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let section = thing_2;
            if !(world
                .is_instance(&section, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let mut each_3 = Each::of(
                world,
                &world.call(&section, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                pid = part_5;
                block_ = part_6;
                if world
                    .is_instance(&block_, &world.name("builtins:dict")?)
                    .await?
                {
                    token = {
                        let first_7 = world
                            .call(&block_, "get", Args::new([text("token")]))
                            .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            world
                                .call(&block_, "get", Args::new([text("api_key")]))
                                .await?
                        }
                    };
                    if world
                        .is_instance(&token, &world.name("builtins:str")?)
                        .await?
                        && world
                            .is_true(&world.call(&token, "strip", Args::default()).await?)
                            .await?
                    {
                        let new_8 = world.call(&token, "strip", Args::default()).await?;
                        put_item(
                            world,
                            &tokens,
                            &call(world, "builtins:str", Args::new([pid.clone()])).await?,
                            new_8,
                        )
                        .await?;
                    }
                }
            }
        }
        Ok(tokens.clone())
    })
}

/// `hermes_cli.profile_channels:shared_channel_credentials`
fn shared_channel_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_dir = locals.take("profile_dir");
        let source_dir = locals.take("source_dir");
        let wanted = call(
            world,
            "hermes_cli.profile_channels:credential_env_keys",
            Args::default(),
        )
        .await?;
        let mine = call(
            world,
            "hermes_cli.profile_channels:_env_values",
            Args::new([
                op(world, Op::Div, &profile_dir, &text(".env")).await?,
                wanted.clone(),
            ]),
        )
        .await?;
        let theirs = call(
            world,
            "hermes_cli.profile_channels:_env_values",
            Args::new([
                op(world, Op::Div, &source_dir, &text(".env")).await?,
                wanted.clone(),
            ]),
        )
        .await?;
        let shared = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &mine).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !(equal(
                    world,
                    &world.call(&theirs, "get", Args::new([key.clone()])).await?,
                    &item(world, &mine, &key).await?,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(item(world, &wanted, &key).await?);
            }
            all_1
        })
        .await?;
        let mine_cfg = call(
            world,
            "hermes_cli.profile_channels:_config_platform_tokens",
            Args::new([op(world, Op::Div, &profile_dir, &text("config.yaml")).await?]),
        )
        .await?;
        let theirs_cfg = call(
            world,
            "hermes_cli.profile_channels:_config_platform_tokens",
            Args::new([op(world, Op::Div, &source_dir, &text("config.yaml")).await?]),
        )
        .await?;
        world
            .call(
                &shared,
                "update",
                Args::new([list({
                    let mut all_4 = Vec::new();
                    let mut each_5 = Each::of(
                        world,
                        &world.call(&mine_cfg, "items", Args::default()).await?,
                    )
                    .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8] = unpack(world, &thing_6).await?;
                        let pid = part_7;
                        let token = part_8;
                        if !(equal(
                            world,
                            &world
                                .call(&theirs_cfg, "get", Args::new([pid.clone()]))
                                .await?,
                            &token,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_4.push(pid.clone());
                    }
                    all_4
                })]),
            )
            .await?;
        let shareable = op(
            world,
            Op::Or,
            &call(
                world,
                "hermes_cli.profile_channels:non_exclusive_platforms",
                Args::new([profile_dir.clone(), shared.clone()]),
            )
            .await?,
            &call(
                world,
                "hermes_cli.profile_channels:non_exclusive_platforms",
                Args::new([source_dir.clone(), shared.clone()]),
            )
            .await?,
        )
        .await?;
        call(
            world,
            "builtins:sorted",
            Args::new([op(world, Op::Sub, &shared, &shareable).await?]),
        )
        .await
    })
}

/// `hermes_cli.profile_channels:shared_credential_warning`
fn shared_credential_warning(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let platforms = locals.take("platforms");
        let source = locals.take("source");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("⚠ Profile '");
            shown_1 += &shown(world, &profile, ' ', "").await?;
            shown_1.push_str("' shares its ");
            shown_1 += &shown(
                world,
                &world
                    .call(&text(", "), "join", Args::new([platforms.clone()]))
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str(" credential with ");
            shown_1 += &shown(world, &source, ' ', "").await?;
            shown_1.push_str(": the bot can only belong to one profile. Give '");
            shown_1 += &shown(world, &profile, ' ', "").await?;
            shown_1.push_str("' its own bot (hermes -p ");
            shown_1 += &shown(world, &profile, ' ', "").await?;
            shown_1.push_str(" setup, or the dashboard Messaging page) or remove the token from '");
            shown_1 += &shown(world, &profile, ' ', "").await?;
            shown_1.push_str("'; a multiplexed gateway parks the duplicate and `hermes gateway migrate --multiplex` refuses until it is gone.");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.profile_channels:format_stripped_notice`
fn format_stripped_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let platforms = locals.take("platforms");
        let clone_flag = locals.take("clone_flag");
        if !world.is_true(&platforms).await? {
            return Ok(list(vec![]));
        }
        Ok(list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("Messaging channels were NOT cloned (");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&text(", "), "join", Args::new([platforms.clone()]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("): a copied bot token or allowlist would make two gateways fight over one bot.");
                Val::from(shown_1)
            },
            {
                let mut shown_2 = String::new();
                shown_2.push_str("  Configure this profile's own bots:  hermes -p ");
                shown_2 += &shown(world, &profile, ' ', "").await?;
                shown_2.push_str(" setup   (or the dashboard Messaging page)");
                Val::from(shown_2)
            },
            {
                let mut shown_3 = String::new();
                shown_3.push_str("  To copy the source's channels anyway:  hermes profile create ");
                shown_3 += &shown(world, &profile, ' ', "").await?;
                shown_3.push_str(" ");
                shown_3 += &shown(world, &clone_flag, ' ', "").await?;
                shown_3.push_str(" --clone-channels");
                Val::from(shown_3)
            },
        ]))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.profile_channels:_plugin_scope", plugin_scope),
    code!(
        "hermes_cli.profile_channels:platform_env_prefixes",
        platform_env_prefixes
    ),
    code!(
        "hermes_cli.profile_channels:_registry_entries",
        registry_entries
    ),
    code!(
        "hermes_cli.profile_channels:_left_core_platforms",
        left_core_platforms
    ),
    code!(
        "hermes_cli.profile_channels:_shared_with_tools",
        shared_with_tools
    ),
    code!("hermes_cli.profile_channels:platform_ids", platform_ids),
    code!("hermes_cli.profile_channels:_cred_row_envs", cred_row_envs),
    code!(
        "hermes_cli.profile_channels:config_env_table_keys",
        config_env_table_keys
    ),
    code!(
        "hermes_cli.profile_channels:_env_override_steps",
        env_override_steps
    ),
    code!(
        "hermes_cli.profile_channels:declared_channel_env_keys",
        declared_channel_env_keys
    ),
    code!(
        "hermes_cli.profile_channels:_policy_env_keys",
        policy_env_keys
    ),
    code!(
        "hermes_cli.profile_channels:non_exclusive_platforms",
        non_exclusive_platforms
    ),
    code!(
        "hermes_cli.profile_channels:credential_env_keys",
        credential_env_keys
    ),
    code!("hermes_cli.profile_channels:_env_values", env_values),
    code!(
        "hermes_cli.profile_channels:_explicit_enabled",
        explicit_enabled
    ),
    code!(
        "hermes_cli.profile_channels:_shared_adapters_active",
        shared_adapters_active
    ),
    code!(
        "hermes_cli.profile_channels:ChannelKeyIndex.__init__",
        channel_key_index_init
    ),
    code!(
        "hermes_cli.profile_channels:ChannelKeyIndex.platform_for",
        channel_key_index_platform_for
    ),
    code!(
        "hermes_cli.profile_channels:ChannelKeyIndex._is_policy",
        channel_key_index_is_policy
    ),
    code!(
        "hermes_cli.profile_channels:_env_key_of_line",
        env_key_of_line
    ),
    code!(
        "hermes_cli.profile_channels:strip_channel_env_file",
        strip_channel_env_file
    ),
    code!(
        "hermes_cli.profile_channels:_channel_config_paths",
        channel_config_paths
    ),
    code!(
        "hermes_cli.profile_channels:strip_channel_config",
        strip_channel_config
    ),
    code!(
        "hermes_cli.profile_channels:channel_state_entries",
        channel_state_entries
    ),
    code!("hermes_cli.profile_channels:_remove_entry", remove_entry),
    code!(
        "hermes_cli.profile_channels:strip_channel_settings",
        strip_channel_settings
    ),
    code!(
        "hermes_cli.profile_channels:channel_platforms_configured",
        channel_platforms_configured
    ),
    code!(
        "hermes_cli.profile_channels:clone_channels_refusal",
        clone_channels_refusal
    ),
    code!(
        "hermes_cli.profile_channels:_config_platform_tokens",
        config_platform_tokens
    ),
    code!(
        "hermes_cli.profile_channels:shared_channel_credentials",
        shared_channel_credentials
    ),
    code!(
        "hermes_cli.profile_channels:shared_credential_warning",
        shared_credential_warning
    ),
    code!(
        "hermes_cli.profile_channels:format_stripped_notice",
        format_stripped_notice
    ),
];
