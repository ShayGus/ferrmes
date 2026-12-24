//! `hermes_cli.left_core_migration.migrate` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.migrate:_implicit_provider_feature`
fn implicit_provider_feature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let get_provider_profile = locals.take("get_provider_profile");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.migrate:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&world.get(&f, "providers").await?).await?
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:plugin_present",
                                Args::new([world.get(&f, "plugin").await?, home.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    && {
                        let mut found_5 = true;
                        let mut each_7 =
                            Each::of(world, &world.get(&f, "providers").await?).await?;
                        'search_6: while let Some(thing_8) = each_7.next(world).await? {
                            let p = thing_8;
                            if !(world
                                .call(&get_provider_profile, "__call__", Args::new([p.clone()]))
                                .await?
                                .is_none())
                            {
                                found_5 = false;
                                break 'search_6;
                            }
                        }
                        found_5
                    }
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:feature_in_use",
                                Args::new([f.clone(), home.clone()])
                                    .with("process_env", Val::Bool(true)),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                found_1 = Some(f.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.left_core_migration.migrate:recover_for_provider`
fn recover_for_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let worker_config_snapshot = world
            .look_up("agent.safe_worker_policy:worker_config_snapshot")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.left_core_migration.migrate:_installs_held")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            || (!world
                .call(&worker_config_snapshot, "__call__", Args::default())
                .await?
                .is_none())
        {
            return Ok(Val::None);
        }
        let home = call(
            world,
            "hermes_cli.left_core_migration.migrate:Path",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await?;
        let raw = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = name.clone();
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let resolved = if contains(world, &Val::tuple([text(""), text("auto")]), &raw).await? {
            world.call(&world.call(&call(world, "builtins:str", Args::new([{ let first_2 = world.call(&call(world, "hermes_cli.left_core_migration.migrate:_auth_store", Args::new([home.clone()])).await?, "get", Args::new([text("active_provider")])).await?;
if world.is_true(&first_2).await? { first_2 } else { text("") } }])).await?, "strip", Args::default()).await?, "lower", Args::default()).await?
        } else {
            raw.clone()
        };
        let mut feature = call(
            world,
            "hermes_cli.left_core_migration.migrate:_provider_feature",
            Args::new([resolved.clone()]),
        )
        .await?;
        let implicit = Val::Bool(
            feature.is_none()
                && (contains(
                    world,
                    &Val::tuple([text(""), text("auto"), text("custom")]),
                    &raw,
                )
                .await?),
        );
        if feature.is_none() && !world.is_true(&implicit).await? {
            return Ok(Val::None);
        }
        let say = if world
            .is_true(
                &world
                    .look_up("hermes_cli.left_core_migration.migrate:_terminal_front_end")
                    .await?,
            )
            .await?
        {
            world.closure(
                "hermes_cli.left_core_migration.migrate:recover_for_provider.<locals>.<lambda>",
                &[],
                recover_for_provider_lambda,
                vec![Param {
                    name: "message",
                    kind: "",
                    default: None,
                }],
                &[],
            )
        } else {
            Val::None
        };
        let mut message = Val::None;
        if !feature.is_none() && !say.is_none() {
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_claim_notices",
                    Args::new([home.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                message = thing_4;
                world
                    .call(&say, "__call__", Args::new([message.clone()]))
                    .await?;
            }
        }
        if contains(
            world,
            &world
                .look_up("hermes_cli.left_core_migration.migrate:_attempted")
                .await?,
            &world
                .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
                .await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        if feature.is_none() {
            feature = call(
                world,
                "hermes_cli.left_core_migration.migrate:_implicit_provider_feature",
                Args::new([home.clone(), get_provider_profile.clone()]),
            )
            .await?;
            if feature.is_none() {
                return Ok(Val::None);
            }
            if !say.is_none() {
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_claim_notices",
                        Args::new([home.clone()]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    message = thing_6;
                    world
                        .call(&say, "__call__", Args::new([message.clone()]))
                        .await?;
                }
            }
            call(
                world,
                "hermes_cli.left_core_migration.migrate:recover_at_startup",
                Args::default().with("say", say.clone()),
            )
            .await?;
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:plugin_present",
                    Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                )
                .await?,
            )
            .await?
            || (!world
                .call(
                    &get_provider_profile,
                    "__call__",
                    Args::new([resolved.clone()]),
                )
                .await?
                .is_none())
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:feature_in_use",
                    Args::new([feature.clone(), home.clone()]).with("process_env", Val::Bool(true)),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.left_core_migration.migrate:recover_at_startup",
                Args::default().with("say", say.clone()),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:recover_for_provider.<locals>.<lambda>`
fn recover_for_provider_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        Ok(call(
            world,
            "builtins:print",
            Args::new([message.clone()]).with("file", world.look_up("sys:stderr").await?),
        )
        .await?)
    })
}

/// `hermes_cli.left_core_migration.migrate:serve_notices_on_stderr`
fn serve_notices_on_stderr(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        put_global(
            world,
            "hermes_cli.left_core_migration.migrate",
            "_terminal_front_end",
            Val::Bool(true),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_core_carried`
fn core_carried(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let feature = locals.shared("feature");
        let selection = locals.take("selection");
        let every = Shared::of(
            call(
                world,
                "builtins:set",
                Args::new([world.get(&feature.get(), "toolsets").await?]),
            )
            .await?,
        );
        let carries = Shared::of(Val::None);
        carries.set(world.closure(
            "hermes_cli.left_core_migration.migrate:_core_carried.<locals>.carries",
            &[],
            core_carried_carries,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[
                ("carries", &carries),
                ("every", &every),
                ("feature", &feature),
            ],
        ));
        world
            .call(
                &call(world, "builtins:set", Args::default()).await?,
                "union",
                Args::default()
                    .all(
                        &world
                            .iterator(&list({
                                let mut all_1 = Vec::new();
                                let mut each_2 = Each::of(world, &selection).await?;
                                while let Some(thing_3) = each_2.next(world).await? {
                                    let name = thing_3;
                                    all_1.push(
                                        world
                                            .call(
                                                &carries.get(),
                                                "__call__",
                                                Args::new([call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([name.clone()]),
                                                )
                                                .await?]),
                                            )
                                            .await?,
                                    );
                                }
                                all_1
                            }))
                            .await?,
                        world,
                    )
                    .await?,
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.migrate:_core_carried.<locals>.carries`
fn core_carried_carries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let carries = locals.shared("carries");
        let every = locals.shared("every");
        let feature = locals.shared("feature");
        if contains(world, &world.get(&feature.get(), "toolsets").await?, &name).await? {
            return set(world, vec![name.clone()]).await;
        }
        if contains(
            world,
            &world.get(&feature.get(), "replaces_toolsets").await?,
            &name,
        )
        .await?
        {
            return Ok(every.get());
        }
        if equal(world, &name, &text("hermes")).await? {
            return op(
                world,
                Op::Or,
                &world
                    .call(&carries.get(), "__call__", Args::new([text("hermes-cli")]))
                    .await?,
                &world
                    .call(
                        &carries.get(),
                        "__call__",
                        Args::new([text("hermes-api-server")]),
                    )
                    .await?,
            )
            .await;
        }
        let on = {
            let first_1 = world
                .call(&name, "startswith", Args::new([text("hermes-")]))
                .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !contains(
                        world,
                        &world.get(&feature.get(), "off_platforms").await?,
                        &world
                            .call(
                                &item(
                                    world,
                                    &name,
                                    &slice(
                                        world,
                                        call(world, "builtins:len", Args::new([text("hermes-")]))
                                            .await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                "replace",
                                Args::new([text("-"), text("_")]),
                            )
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        };
        Ok(if world.is_true(&on).await? {
            every.get()
        } else {
            call(world, "builtins:set", Args::default()).await?
        })
    })
}

/// `hermes_cli.left_core_migration.migrate:record_core_use`
fn record_core_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let config = locals.take("config");
        let version = locals.take("version");
        let first_stamp = locals.take("first_stamp");
        let used = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.migrate:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let feature_2 = thing_3;
                if !((equal(world, &world.get(&feature_2, "left_at").await?, &version).await?)
                    && !(world.is_true(&first_stamp).await?
                        && world.is_true(&world.get(&feature_2, "labs").await?).await?)
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:_marked",
                                Args::new([
                                    config.clone(),
                                    world
                                        .look_up("hermes_cli.left_core_migration.migrate:_USED_KEY")
                                        .await?,
                                    feature_2.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:feature_in_use",
                                Args::new([feature_2.clone(), home.clone()])
                                    .with("process_env", Val::Bool(true)),
                            )
                            .await?,
                        )
                        .await?)
                {
                    continue;
                }
                all_1.push(feature_2.clone());
            }
            all_1
        });
        let mut each_4 = Each::of(world, &used).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let feature = thing_5;
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_mark",
                Args::new([
                    config.clone(),
                    world
                        .look_up("hermes_cli.left_core_migration.migrate:_USED_KEY")
                        .await?,
                    feature.clone(),
                ]),
            )
            .await?;
        }
        call(world, "builtins:bool", Args::new([used.clone()])).await
    })
}

/// `hermes_cli.left_core_migration.migrate:_predates_split`
fn predates_split(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        if !(world
            .is_true(&world.get(&feature, "left_at").await?)
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let config = call(
            world,
            "hermes_cli.left_core_migration.migrate:_read_config",
            Args::new([home.clone()]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_marked",
                    Args::new([
                        config.clone(),
                        world
                            .look_up("hermes_cli.left_core_migration.migrate:_USED_KEY")
                            .await?,
                        feature.clone(),
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if !contains(world, &config, &text("_config_version")).await? {
            return Ok(Val::Bool(
                !(world.is_true(&world.get(&feature, "labs").await?).await?),
            ));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                ordered(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([item(world, &config, &text("_config_version")).await?]),
                    )
                    .await?,
                    &world.get(&feature, "left_at").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?,
            )));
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

/// `hermes_cli.left_core_migration.migrate:_marked`
fn marked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let key = locals.take("key");
        let feature = locals.take("feature");
        let done = world.call(&config, "get", Args::new([key.clone()])).await?;
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&done, &world.name("builtins:list")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    contains(
                        world,
                        &call(
                            world,
                            "builtins:map",
                            Args::new([world.name("builtins:str")?, done.clone()]),
                        )
                        .await?,
                        &world.get(&feature, "plugin").await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.left_core_migration.migrate:_scope_kept`
fn scope_kept(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let feature = locals.take("feature");
        Ok({
            let first_1 = Val::Bool(
                !(world
                    .is_true(&world.get(&feature, "toolsets").await?)
                    .await?),
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_marked",
                    Args::new([
                        config.clone(),
                        world
                            .look_up("hermes_cli.left_core_migration.migrate:_SCOPED_KEY")
                            .await?,
                        feature.clone(),
                    ]),
                )
                .await?
            }
        })
    })
}

/// `hermes_cli.left_core_migration.migrate:_mark`
fn mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let key = locals.take("key");
        let feature = locals.take("feature");
        let done = world.call(&config, "get", Args::new([key.clone()])).await?;
        put_item(
            world,
            &config,
            &key,
            call(
                world,
                "builtins:sorted",
                Args::new([set(world, {
                    let mut all_1 = Vec::new();
                    all_1.extend(
                        world
                            .items(&if world
                                .is_instance(&done, &world.name("builtins:list")?)
                                .await?
                            {
                                call(
                                    world,
                                    "builtins:map",
                                    Args::new([world.name("builtins:str")?, done.clone()]),
                                )
                                .await?
                            } else {
                                Val::tuple([])
                            })
                            .await?,
                    );
                    all_1.push(world.get(&feature, "plugin").await?);
                    all_1
                })
                .await?]),
            )
            .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_turn_off_replaced`
fn turn_off_replaced(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let feature = locals.take("feature");
        let parse_config_string_list = world
            .look_up("agent.skill_utils:parse_config_string_list")
            .await?;
        let parse_platform_toolsets_value = world
            .look_up("hermes_cli.toolset_validation:parse_platform_toolsets_value")
            .await?;
        let replaced = call(
            world,
            "builtins:set",
            Args::new([world.get(&feature, "replaces_toolsets").await?]),
        )
        .await?;
        let saved = world
            .call(&config, "get", Args::new([text("platform_toolsets")]))
            .await?;
        if world
            .is_instance(&saved, &world.name("builtins:dict")?)
            .await?
        {
            let mut kept = Val::None;
            let mut each_1 =
                Each::of(world, &world.call(&saved, "items", Args::default()).await?).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let platform = part_3;
                let value = part_4;
                let selection = world
                    .call(
                        &parse_platform_toolsets_value,
                        "__call__",
                        Args::new([value.clone()]),
                    )
                    .await?;
                if !selection.is_none()
                    && world
                        .is_true(
                            &op(
                                world,
                                Op::And,
                                &replaced,
                                &call(
                                    world,
                                    "builtins:set",
                                    Args::new([call(
                                        world,
                                        "builtins:map",
                                        Args::new([world.name("builtins:str")?, selection.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            )
                            .await?,
                        )
                        .await?
                {
                    kept = list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &selection).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let item_ = thing_7;
                            if !(!contains(
                                world,
                                &replaced,
                                &call(world, "builtins:str", Args::new([item_.clone()])).await?,
                            )
                            .await?)
                            {
                                continue;
                            }
                            all_5.push(item_.clone());
                        }
                        all_5
                    });
                    put_item(
                        world,
                        &saved,
                        &platform,
                        op(
                            world,
                            Op::Add,
                            &kept,
                            &list({
                                let mut all_8 = Vec::new();
                                let mut each_9 =
                                    Each::of(world, &world.get(&feature, "toolsets").await?)
                                        .await?;
                                while let Some(thing_10) = each_9.next(world).await? {
                                    let ts = thing_10;
                                    if !(!contains(
                                        world,
                                        &call(
                                            world,
                                            "builtins:map",
                                            Args::new([world.name("builtins:str")?, kept.clone()]),
                                        )
                                        .await?,
                                        &ts,
                                    )
                                    .await?)
                                    {
                                        continue;
                                    }
                                    all_8.push(ts.clone());
                                }
                                all_8
                            }),
                        )
                        .await?,
                    )
                    .await?;
                }
            }
        }
        let raw_agent = world
            .call(&config, "get", Args::new([text("agent")]))
            .await?;
        let agent = if world
            .is_instance(&raw_agent, &world.name("builtins:dict")?)
            .await?
        {
            raw_agent.clone()
        } else {
            NewDict::default().done()
        };
        let disabled = if world
            .is_true(
                &world
                    .call(&agent, "get", Args::new([text("disabled_toolsets")]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &parse_config_string_list,
                    "__call__",
                    Args::new([world
                        .call(&agent, "get", Args::new([text("disabled_toolsets")]))
                        .await?]),
                )
                .await?
        } else {
            list(vec![])
        };
        let turned_off = if world
            .is_true(
                &world
                    .call(&replaced, "isdisjoint", Args::new([disabled.clone()]))
                    .await?,
            )
            .await?
        {
            replaced.clone()
        } else {
            op(
                world,
                Op::Or,
                &replaced,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.get(&feature, "toolsets").await?]),
                )
                .await?,
            )
            .await?
        };
        put_item(
            world,
            &agent,
            &text("disabled_toolsets"),
            list({
                let mut all_11 = Vec::new();
                all_11.extend(world.items(&disabled).await?);
                all_11.extend(
                    world
                        .items(
                            &call(
                                world,
                                "builtins:sorted",
                                Args::new([op(
                                    world,
                                    Op::Sub,
                                    &turned_off,
                                    &call(world, "builtins:set", Args::new([disabled.clone()]))
                                        .await?,
                                )
                                .await?]),
                            )
                            .await?,
                        )
                        .await?,
                );
                all_11
            }),
        )
        .await?;
        put_item(world, &config, &text("agent"), agent.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_keep_legacy_disable`
fn keep_legacy_disable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let feature = locals.take("feature");
        let parse_config_string_list = world
            .look_up("agent.skill_utils:parse_config_string_list")
            .await?;
        let raw_agent = world
            .call(&config, "get", Args::new([text("agent")]))
            .await?;
        let agent = if world
            .is_instance(&raw_agent, &world.name("builtins:dict")?)
            .await?
        {
            raw_agent.clone()
        } else {
            NewDict::default().done()
        };
        let disabled = if world
            .is_true(
                &world
                    .call(&agent, "get", Args::new([text("disabled_toolsets")]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &parse_config_string_list,
                    "__call__",
                    Args::new([world
                        .call(&agent, "get", Args::new([text("disabled_toolsets")]))
                        .await?]),
                )
                .await?
        } else {
            list(vec![])
        };
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:set",
                            Args::new([world.get(&feature, "legacy_toolsets").await?]),
                        )
                        .await?,
                        "isdisjoint",
                        Args::new([disabled.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        put_item(
            world,
            &agent,
            &text("disabled_toolsets"),
            list({
                let mut all_1 = Vec::new();
                all_1.extend(world.items(&disabled).await?);
                all_1.extend(
                    world
                        .items(
                            &world
                                .iterator(&list({
                                    let mut all_2 = Vec::new();
                                    let mut each_3 =
                                        Each::of(world, &world.get(&feature, "toolsets").await?)
                                            .await?;
                                    while let Some(thing_4) = each_3.next(world).await? {
                                        let ts = thing_4;
                                        if !(!contains(world, &disabled, &ts).await?) {
                                            continue;
                                        }
                                        all_2.push(ts.clone());
                                    }
                                    all_2
                                }))
                                .await?,
                        )
                        .await?,
                );
                all_1
            }),
        )
        .await?;
        put_item(world, &config, &text("agent"), agent.clone()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_record_migration`
fn record_migration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let atomic_config_write = world
            .look_up("hermes_cli.config:atomic_config_write")
            .await?;
        let read_user_config_raw = world
            .look_up("hermes_cli.config:read_user_config_raw")
            .await?;
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let parse_platform_toolsets_value = world
            .look_up("hermes_cli.toolset_validation:parse_platform_toolsets_value")
            .await?;
        let path = op(world, Op::Div, &home, &text("config.yaml")).await?;
        let created = Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&config_exists, "__call__", Args::new([path.clone()]))
                        .await?,
                )
                .await?),
        );
        let config = world
            .call(&read_user_config_raw, "__call__", Args::new([path.clone()]))
            .await?;
        let installed = {
            let first_1 = call(
                world,
                "hermes_cli.left_core_migration.migrate:_installed_for_good",
                Args::new([home.clone(), world.get(&feature, "plugin").await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:_marked",
                                Args::new([
                                    config.clone(),
                                    world
                                        .look_up(
                                            "hermes_cli.left_core_migration.migrate:_INSTALLED_KEY",
                                        )
                                        .await?,
                                    feature.clone(),
                                ]),
                            )
                            .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        };
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_scope_kept",
                    Args::new([config.clone(), feature.clone()]),
                )
                .await?,
            )
            .await?
            && !world.is_true(&installed).await?
        {
            return Ok(Val::None);
        }
        if world.is_true(&installed).await? {
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_mark",
                Args::new([
                    config.clone(),
                    world
                        .look_up("hermes_cli.left_core_migration.migrate:_INSTALLED_KEY")
                        .await?,
                    feature.clone(),
                ]),
            )
            .await?;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_scope_kept",
                    Args::new([config.clone(), feature.clone()]),
                )
                .await?,
            )
            .await?)
        {
            let mut saved = world
                .call(&config, "get", Args::new([text("platform_toolsets")]))
                .await?;
            saved = if world
                .is_instance(&saved, &world.name("builtins:dict")?)
                .await?
            {
                saved.clone()
            } else {
                NewDict::default().done()
            };
            let selections = {
                let new_2 = NewDict::default();
                let mut each_3 =
                    Each::of(world, &world.call(&saved, "items", Args::default()).await?).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let p = part_5;
                    let v = part_6;
                    new_2.put(
                        call(world, "builtins:str", Args::new([p.clone()])).await?,
                        world
                            .call(
                                &parse_platform_toolsets_value,
                                "__call__",
                                Args::new([v.clone()]),
                            )
                            .await?,
                    );
                }
                new_2.done()
            };
            let mut platform = Val::None;
            let mut each_7 = Each::of(world, &world.get(&feature, "off_platforms").await?).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                platform = thing_8;
                world
                    .call(
                        &selections,
                        "setdefault",
                        Args::new([platform.clone(), Val::None]),
                    )
                    .await?;
            }
            let mut known = world
                .call(&config, "get", Args::new([text("known_plugin_toolsets")]))
                .await?;
            known = if world
                .is_instance(&known, &world.name("builtins:dict")?)
                .await?
            {
                known.clone()
            } else {
                NewDict::default().done()
            };
            let mut missing = Val::None;
            let mut each_9 = Each::of(
                world,
                &world.call(&selections, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                platform = part_11;
                let selection = part_12;
                if selection.is_none()
                    && (!contains(
                        world,
                        &world.get(&feature, "off_platforms").await?,
                        &platform,
                    )
                    .await?)
                {
                    continue;
                }
                if world
                    .is_true(&world.get(&feature, "native_on_own_platform").await?)
                    .await?
                    && (equal(world, &platform, &world.get(&feature, "platform").await?).await?)
                {
                    continue;
                }
                let carried = if !selection.is_none() {
                    call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_core_carried",
                        Args::new([feature.clone(), selection.clone()]),
                    )
                    .await?
                } else {
                    call(world, "builtins:set", Args::default()).await?
                };
                let raw_current = world
                    .call(&known, "get", Args::new([platform.clone()]))
                    .await?;
                let current = if world
                    .is_instance(&raw_current, &world.name("builtins:list")?)
                    .await?
                {
                    raw_current.clone()
                } else {
                    list(vec![])
                };
                if world
                    .is_true(&{
                        missing = list({
                            let mut all_14 = Vec::new();
                            let mut each_15 =
                                Each::of(world, &world.get(&feature, "toolsets").await?).await?;
                            while let Some(thing_16) = each_15.next(world).await? {
                                let ts = thing_16;
                                if !((!contains(world, &current, &ts).await?)
                                    && (!contains(world, &carried, &ts).await?))
                                {
                                    continue;
                                }
                                all_14.push(ts.clone());
                            }
                            all_14
                        });
                        missing.clone()
                    })
                    .await?
                {
                    put_item(
                        world,
                        &known,
                        &platform,
                        call(
                            world,
                            "builtins:sorted",
                            Args::new([set(world, {
                                let mut all_13 = Vec::new();
                                all_13.extend(
                                    world
                                        .items(
                                            &call(
                                                world,
                                                "builtins:map",
                                                Args::new([
                                                    world.name("builtins:str")?,
                                                    current.clone(),
                                                ]),
                                            )
                                            .await?,
                                        )
                                        .await?,
                                );
                                all_13.extend(world.items(&missing).await?);
                                all_13
                            })
                            .await?]),
                        )
                        .await?,
                    )
                    .await?;
                }
            }
            if world.is_true(&known).await? {
                put_item(
                    world,
                    &config,
                    &text("known_plugin_toolsets"),
                    known.clone(),
                )
                .await?;
            }
            if world
                .is_true(&world.get(&feature, "replaces_toolsets").await?)
                .await?
            {
                call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_turn_off_replaced",
                    Args::new([config.clone(), feature.clone()]),
                )
                .await?;
            }
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_keep_legacy_disable",
                Args::new([config.clone(), feature.clone()]),
            )
            .await?;
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_mark",
                Args::new([
                    config.clone(),
                    world
                        .look_up("hermes_cli.left_core_migration.migrate:_SCOPED_KEY")
                        .await?,
                    feature.clone(),
                ]),
            )
            .await?;
        }
        if world.is_true(&created).await? {
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_stamp_created",
                Args::new([home.clone(), config.clone()]),
            )
            .await?;
        }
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

/// `hermes_cli.left_core_migration.migrate:_stamp_created`
fn stamp_created(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let config = locals.take("config");
        let stamp_new_config = world
            .look_up("hermes_cli.config_version_stamp:stamp_new_config")
            .await?;
        world
            .call(
                &stamp_new_config,
                "__call__",
                Args::new([home.clone(), config.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_pending`
fn pending(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let say = locals.take("say");
        let process_env = locals.take("process_env");
        let backoff = locals.take("backoff");
        let rows = locals.take("rows");
        let seen = locals.take("seen");
        let gateway_start = locals.take("gateway_start");
        let catalog_source = world
            .look_up("hermes_cli.memory_provider_migration:catalog_source")
            .await?;
        let out = list(vec![]);
        let told = call(world, "builtins:set", Args::default()).await?;
        let mut exc = Val::None;
        let mut state = Val::None;
        let mut once = Val::None;
        let mut extra = Val::None;
        let mut each_1 = Each::of(world, &{
            let first_3 = rows.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.migrate:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?
            }
        })
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let feature = thing_2;
            let config = call(
                world,
                "hermes_cli.left_core_migration.migrate:_read_config",
                Args::new([home.clone()]),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_marked",
                        Args::new([
                            config.clone(),
                            world
                                .look_up("hermes_cli.left_core_migration.migrate:_INSTALLED_KEY")
                                .await?,
                            feature.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
                || {
                    let mut found_4 = false;
                    let mut each_6 = Each::of(world, &out).await?;
                    'search_5: while let Some(thing_7) = each_6.next(world).await? {
                        let f = thing_7;
                        if equal(
                            world,
                            &world.get(&f, "plugin").await?,
                            &world.get(&feature, "plugin").await?,
                        )
                        .await?
                        {
                            found_4 = true;
                            break 'search_5;
                        }
                    }
                    found_4
                }
            {
                continue;
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:feature_in_use",
                        Args::new([feature.clone(), home.clone()])
                            .with("process_env", process_env.clone()),
                    )
                    .await?,
                )
                .await?)
            {
                continue;
            }
            if !seen.is_none() {
                if contains(world, &seen, &world.get(&feature, "plugin").await?).await? {
                    continue;
                }
                world
                    .call(
                        &seen,
                        "add",
                        Args::new([world.get(&feature, "plugin").await?]),
                    )
                    .await?;
            }
            let placed_by_default = call(
                world,
                "hermes_cli.left_core_migration.migrate:_marked",
                Args::new([
                    config.clone(),
                    world
                        .look_up("hermes_cli.left_core_migration.migrate:_DEFAULT_INSTALLED_KEY")
                        .await?,
                    feature.clone(),
                ]),
            )
            .await?;
            let predates = call(
                world,
                "hermes_cli.left_core_migration.migrate:_predates_split",
                Args::new([home.clone(), feature.clone()]),
            )
            .await?;
            if world.is_true(&placed_by_default).await? && world.is_true(&predates).await? {
                call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_say_post_split",
                    Args::new([home.clone(), feature.clone()])
                        .with("say", say.clone())
                        .with("backoff", backoff.clone())
                        .with("process_env", process_env.clone()),
                )
                .await?;
            }
            if !world.is_true(&predates).await? {
                if !world.is_true(&placed_by_default).await?
                    && (!contains(world, &told, &world.get(&feature, "plugin").await?).await?)
                {
                    world
                        .call(
                            &told,
                            "add",
                            Args::new([world.get(&feature, "plugin").await?]),
                        )
                        .await?;
                    call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_say_post_split",
                        Args::new([home.clone(), feature.clone()])
                            .with("say", say.clone())
                            .with("backoff", backoff.clone())
                            .with("process_env", process_env.clone()),
                    )
                    .await?;
                }
                continue;
            }
            let present = call(
                world,
                "hermes_cli.left_core_migration.migrate:_installed_for_good",
                Args::new([home.clone(), world.get(&feature, "plugin").await?]),
            )
            .await?;
            let kept_off = {
                let first_8 = present.clone();
                if world.is_true(&first_8).await? {
                    item(
                        world,
                        &call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_tree_lists",
                            Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?
                } else {
                    first_8
                }
            };
            let converting = Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_scope_kept",
                            Args::new([config.clone(), feature.clone()]),
                        )
                        .await?,
                    )
                    .await?),
            );
            let mut done_9 = block(async {
                call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_record_migration",
                    Args::new([home.clone(), feature.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_10) = &done_9 {
                let error_10 = error_10.clone();
                if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_10.clone());
                    done_9 = block(async {
state = if world.is_true(&kept_off).await? { text("kept-off") } else { if world.is_true(&present).await? { text("present") } else { text("absent") } };
call(world, "hermes_cli.left_core_migration.migrate:_say_once", Args::new([home.clone(), feature.clone(), { let mut shown_11 = String::new();
shown_11.push_str("unscoped-");
shown_11 += &shown(world, &state, ' ', "").await?;
Val::from(shown_11) }, say.clone(), op(world, Op::Add, &{ let mut shown_12 = String::new();
shown_12.push_str("  ⚠ ");
shown_12 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_12.push_str(" moved out of core into the '");
shown_12 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_12.push_str("' plugin: its per-platform toolset selection could not be kept (");
shown_12 += &shown(world, &exc, ' ', "").await?;
shown_12.push_str("). Check `hermes tools`");
Val::from(shown_12) }, &if world.is_true(&kept_off).await? { { let mut shown_13 = String::new();
shown_13.push_str("; ");
shown_13 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:kept_off_sentence", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
Val::from(shown_13) } } else { if world.is_true(&present).await? { text(".") } else { { let mut shown_14 = String::new();
shown_14.push_str(" and run `");
shown_14 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:_install_command", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
shown_14.push_str("`.");
Val::from(shown_14) } } }).await?])).await?;
return Ok(Flow::Continue);
}).await;
                }
            }
            match done_9? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            if world.is_true(&converting).await?
                && world
                    .is_true(&{
                        once = world
                            .call(
                                &feature,
                                "converted_notice",
                                Args::new([home.clone()]).with("process_env", process_env.clone()),
                            )
                            .await?;
                        once.clone()
                    })
                    .await?
            {
                world
                    .call(
                        &say,
                        "__call__",
                        Args::new([{
                            let mut shown_15 = String::new();
                            shown_15.push_str("  ⚠ ");
                            shown_15 += &shown(world, &once, ' ', "").await?;
                            Val::from(shown_15)
                        }]),
                    )
                    .await?;
            }
            if world.is_true(&kept_off).await? {
                world.call(&say, "__call__", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_noticed", Args::new([{ let mut shown_16 = String::new();
shown_16.push_str("  ⚠ ");
shown_16 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_16.push_str(" moved out of core into the '");
shown_16 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_16.push_str("' plugin, which this profile has, but ");
shown_16 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:kept_off_sentence", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
Val::from(shown_16) }, home.clone(), feature.clone(), process_env.clone()])).await?])).await?;
            }
            if world.is_true(&present).await?
                || world.is_true(&placed_by_default).await?
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_placed_copy_removed",
                            Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                        )
                        .await?,
                    )
                    .await?
            {
                if world.is_true(&present).await?
                    && !world.is_true(&kept_off).await?
                    && world
                        .is_true(&{
                            extra = world
                                .call(
                                    &feature,
                                    "notice",
                                    Args::new([home.clone()])
                                        .with("process_env", process_env.clone()),
                                )
                                .await?;
                            extra.clone()
                        })
                        .await?
                {
                    world
                        .call(
                            &say,
                            "__call__",
                            Args::new([{
                                let mut shown_17 = String::new();
                                shown_17.push_str("  ⚠ ");
                                shown_17 +=
                                    &shown(world, &world.get(&feature, "label").await?, ' ', "")
                                        .await?;
                                shown_17.push_str(" moved out of core into the '");
                                shown_17 +=
                                    &shown(world, &world.get(&feature, "plugin").await?, ' ', "")
                                        .await?;
                                shown_17.push_str("' plugin, which this profile has. ");
                                shown_17 += &shown(world, &extra, ' ', "").await?;
                                Val::from(shown_17)
                            }]),
                        )
                        .await?;
                }
                continue;
            }
            if world.is_true(&backoff).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_failed_recently",
                            Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                        )
                        .await?,
                    )
                    .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_gateway_retries",
                            Args::new([home.clone(), feature.clone(), gateway_start.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                world.call(&world.look_up("hermes_cli.left_core_migration.migrate:logger").await?, "info", Args::new([text("%s plugin install failed recently for %s; retrying later or on `hermes update`"), world.get(&feature, "label").await?, home.clone()])).await?;
                if world.is_true(&gateway_start).await? {
                    call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_gateway_backoff",
                        Args::new([home.clone(), feature.clone(), say.clone()]),
                    )
                    .await?;
                }
                continue;
            }
            if world
                .call(
                    &catalog_source,
                    "__call__",
                    Args::new([world.get(&feature, "plugin").await?]),
                )
                .await?
                .is_none()
            {
                call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_note_failure",
                    Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                )
                .await?;
                world.call(&say, "__call__", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_noticed", Args::new([{ let mut shown_18 = String::new();
shown_18.push_str("  ⚠ ");
shown_18 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_18.push_str(" moved out of core into the '");
shown_18 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_18.push_str("' plugin, which this Hermes cannot find in the plugin catalog yet. Run `");
shown_18 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:_install_command", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
shown_18.push_str("` once it is listed.");
Val::from(shown_18) }, home.clone(), feature.clone(), process_env.clone()])).await?])).await?;
                continue;
            }
            world
                .call(&out, "append", Args::new([feature.clone()]))
                .await?;
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.left_core_migration.migrate:_gateway_retries`
fn gateway_retries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let gateway_start = locals.take("gateway_start");
        Ok({
            let first_1 = gateway_start.clone();
            if world.is_true(&first_1).await? {
                Val::Bool(
                    ordered(
                        world,
                        &call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_failure_count",
                            Args::new([call(
                                world,
                                "hermes_cli.left_core_migration.migrate:_failure_stamp",
                                Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                            )
                            .await?]),
                        )
                        .await?,
                        &Val::Int(2),
                        std::cmp::Ordering::is_lt,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.left_core_migration.migrate:_gateway_backoff`
fn gateway_backoff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let say = locals.take("say");
        let count = call(
            world,
            "hermes_cli.left_core_migration.migrate:_failure_count",
            Args::new([call(
                world,
                "hermes_cli.left_core_migration.migrate:_failure_stamp",
                Args::new([home.clone(), world.get(&feature, "plugin").await?]),
            )
            .await?]),
        )
        .await?;
        call(world, "hermes_cli.left_core_migration.migrate:_say_once", Args::new([home.clone(), feature.clone(), { let mut shown_1 = String::new();
shown_1.push_str("backoff-");
shown_1 += &shown(world, &count, ' ', "").await?;
Val::from(shown_1) }, say.clone(), call(world, "hermes_cli.left_core_migration.migrate:_noticed", Args::new([{ let mut shown_2 = String::new();
shown_2.push_str("  ⚠ ");
shown_2 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_2.push_str(" is off: the '");
shown_2 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_2.push_str("' plugin failed to install ");
shown_2 += &shown(world, &count, ' ', "").await?;
shown_2.push_str(" times in a row, so Hermes now waits longer between automatic tries instead of retrying at every gateway start. `");
shown_2 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:_install_command", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
shown_2.push_str("` installs it now and shows the full error.");
Val::from(shown_2) }, home.clone(), feature.clone(), Val::Bool(true)])).await?])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_said`
fn said(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        op(
            world,
            Op::Div,
            &op(world, Op::Div, &home, &text("cache")).await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("left-core.said-");
                shown_1 += &shown(world, &plugin, ' ', "").await?;
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.migrate:_say_once`
fn say_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let outcome = locals.take("outcome");
        let say = locals.take("say");
        let message = locals.take("message");
        let marker = call(
            world,
            "hermes_cli.left_core_migration.migrate:_said",
            Args::new([home.clone(), world.get(&feature, "plugin").await?]),
        )
        .await?;
        let mut done_1 = block(async {
            if equal(
                world,
                &world
                    .call(
                        &marker,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?,
                &outcome,
            )
            .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&say, "__call__", Args::new([message.clone()]))
            .await?;
        let mut done_3 = block(async {
            world
                .call(
                    &world.get(&marker, "parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            world
                .call(
                    &marker,
                    "write_text",
                    Args::new([outcome.clone()]).with("encoding", text("utf-8")),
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
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.migrate:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("left-core notice marker not written for %s: %s"),
                                home.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_say_post_split`
fn say_post_split(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let say = locals.take("say");
        let backoff = locals.take("backoff");
        let process_env = locals.take("process_env");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:plugin_present",
                    Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                )
                .await?,
            )
            .await?
            || (world.is_true(&backoff).await?
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_failed_recently",
                            Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                        )
                        .await?,
                    )
                    .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.left_core_migration.migrate:_note_failure",
            Args::new([home.clone(), world.get(&feature, "plugin").await?]),
        )
        .await?;
        world
            .call(
                &say,
                "__call__",
                Args::new([call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_noticed",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("  ⚠ ");
                            shown_1 += &shown(world, &world.get(&feature, "label").await?, ' ', "")
                                .await?;
                            shown_1.push_str(" moved out of core into the '");
                            shown_1 +=
                                &shown(world, &world.get(&feature, "plugin").await?, ' ', "")
                                    .await?;
                            shown_1.push_str(
                                "' plugin, which this profile does not have, so it is off. Run `",
                            );
                            shown_1 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.left_core_migration.migrate:_install_command",
                                    Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_1.push_str("`.");
                            Val::from(shown_1)
                        },
                        home.clone(),
                        feature.clone(),
                        process_env.clone(),
                    ]),
                )
                .await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_noticed`
fn noticed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let home = locals.take("home");
        let feature = locals.take("feature");
        let process_env = locals.take("process_env");
        let extra = world
            .call(
                &feature,
                "notice",
                Args::new([home.clone()]).with("process_env", process_env.clone()),
            )
            .await?;
        Ok(if world.is_true(&extra).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &message, ' ', "").await?;
                shown_1.push_str(" ");
                shown_1 += &shown(world, &extra, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            message.clone()
        })
    })
}

/// `hermes_cli.left_core_migration.migrate:_install_into`
fn install_into(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        let consent = locals.shared("consent");
        let install = world.closure(
            "hermes_cli.left_core_migration.migrate:_install_into.<locals>._install",
            &[],
            install_into_install,
            vec![
                Param {
                    name: "name",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "discard",
                    kind: "",
                    default: Some(Val::None),
                },
                Param {
                    name: "on_step",
                    kind: "",
                    default: Some(Val::None),
                },
            ],
            &[("consent", &consent), ("home", &home)],
        );
        Ok(install.clone())
    })
}

/// `hermes_cli.left_core_migration.migrate:_install_into.<locals>._install`
fn install_into_install(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let discard = locals.take("discard");
        let on_step = locals.take("on_step");
        let consent = locals.shared("consent");
        let home = locals.shared("home");
        let install_origin = world
            .look_up("hermes_cli.observability.shared_metrics.install_origin:install_origin")
            .await?;
        let dashboard_install_plugin = world
            .look_up("hermes_cli.plugins_cmd:dashboard_install_plugin")
            .await?;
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
                Args::new([home.get()]),
            )
            .await?;
        let done_1 = block(async {
if !discard.is_none() {
let remove_plugin_core = world.look_up("hermes_cli.plugins_cmd_remove:_remove_plugin_core").await?;
world.call(&remove_plugin_core, "__call__", Args::new([discard.clone()])).await?;
}
let scope_2 = world.call(&install_origin, "__call__", Args::new([text("migration")])).await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
return Ok(Flow::Return(world.call(&dashboard_install_plugin, "__call__", Args::new([text("")]).with("force", Val::Bool(false)).with("enable", Val::Bool(true)).with("catalog_name", name.clone()).with("unattended", Val::Bool(true)).with("assume_deps_consent", if consent.get().is_none() { call(world, "hermes_cli.left_core_migration.migrate:_unattended_consent", Args::default()).await? } else { consent.get() }).with("on_step", on_step.clone())).await?));
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        let end_4 = block(async {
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
        match end_4 {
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

/// `hermes_cli.left_core_migration.migrate:_first_cause`
fn first_cause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let lines = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&error, "splitlines", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let line = thing_3;
                if !(world
                    .is_true(&world.call(&line, "strip", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(world.call(&line, "strip", Args::default()).await?);
            }
            all_1
        });
        let cause = {
            let mut found_4 = None;
            let mut each_6 = Each::of(world, &lines).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let line = thing_7;
                if !(world
                    .is_true(
                        &world
                            .call(
                                &line,
                                "startswith",
                                Args::new([Val::tuple([text("fatal:"), text("error:")])]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_4 = Some(
                    world
                        .call(
                            &item(
                                world,
                                &world
                                    .call(&line, "split", Args::new([text(":"), Val::Int(1)]))
                                    .await?,
                                &Val::Int(1),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                );
                break 'search_5;
            }
            match found_4 {
                Some(found_4) => found_4,
                None => Val::None,
            }
        };
        world
            .call(
                &{
                    let first_8 = cause.clone();
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        if world.is_true(&lines).await? {
                            item(world, &lines, &Val::Int(0)).await?
                        } else {
                            text("unknown error")
                        }
                    }
                },
                "rstrip",
                Args::new([text(". ")]),
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.migrate:_ships_by_default`
fn ships_by_default(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let feature = locals.take("feature");
        let default_tiers = world
            .look_up("hermes_cli.plugin_catalog:DEFAULT_TIERS")
            .await?;
        let get_live_catalog_entry = world
            .look_up("hermes_cli.plugin_catalog:get_live_catalog_entry")
            .await?;
        let entry = world
            .call(
                &get_live_catalog_entry,
                "__call__",
                Args::new([world.get(&feature, "plugin").await?]),
            )
            .await?;
        Ok({
            let first_2 = Val::Bool(!entry.is_none());
            if world.is_true(&first_2).await? {
                {
                    let first_1 = world.get(&entry, "default").await?;
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            contains(world, &default_tiers, &world.get(&entry, "tier").await?)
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

/// `hermes_cli.left_core_migration.migrate:_record_installed`
fn record_installed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let refresh_bound_home = world.look_up("providers:refresh_bound_home").await?;
        world
            .call(&refresh_bound_home, "__call__", Args::default())
            .await?;
        let mut done_1 = block(async {
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_record_migration",
                Args::new([home.clone(), feature.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.migrate:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("left-core install marker not written for %s: %s"),
                                home.clone(),
                                exc.clone(),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_install_one`
fn install_one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let install = locals.take("install");
        let say = locals.take("say");
        let process_env = locals.take("process_env");
        let wait = locals.take("wait");
        let installer_lock = world
            .look_up("hermes_cli.default_plugins:installer_lock")
            .await?;
        let mut done_1 = block(async {
let scope_2 = world.call(&installer_lock, "__call__", Args::new([wait.clone()])).await?;
enter(world, &scope_2).await?;
let done_3 = block(async {
if world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_installed_for_good", Args::new([home.clone(), world.get(&feature, "plugin").await?])).await?).await? {
world.call(&world.look_up("hermes_cli.left_core_migration.migrate:logger").await?, "info", Args::new([text("%s: the '%s' plugin was installed for %s by another Hermes process meanwhile"), world.get(&feature, "label").await?, world.get(&feature, "plugin").await?, home.clone()])).await?;
call(world, "hermes_cli.left_core_migration.migrate:_record_installed", Args::new([home.clone(), feature.clone()])).await?;
let activate_plugin_now = world.look_up("hermes_cli.plugins_activation:activate_plugin_now").await?;
world.call(&activate_plugin_now, "__call__", Args::new([world.get(&feature, "plugin").await?])).await?;
return Ok(Flow::Return(Val::Bool(true)));
}
if world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_marked", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_read_config", Args::new([home.clone()])).await?, world.look_up("hermes_cli.left_core_migration.migrate:_DEFAULT_INSTALLED_KEY").await?, feature.clone()])).await?).await? {
world.call(&world.look_up("hermes_cli.left_core_migration.migrate:logger").await?, "info", Args::new([text("%s: the '%s' plugin was installed for %s by the default installer and since removed; not reinstalling it"), world.get(&feature, "label").await?, world.get(&feature, "plugin").await?, home.clone()])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
return Ok(Flow::Return(call(world, "hermes_cli.left_core_migration.migrate:_install_locked", Args::new([home.clone(), feature.clone()]).with("install", install.clone()).with("say", say.clone()).with("process_env", process_env.clone())).await?));
}).await;
match leave(world, &scope_2, done_3).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
Ok(Flow::Next)
}).await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:TimeoutError")?).await? {
                done_1 = block(async {
let installing_in_background = world.look_up("hermes_cli.default_plugins:installing_in_background").await?;
if world.is_true(&world.call(&installing_in_background, "__call__", Args::new([home.clone(), world.get(&feature, "plugin").await?])).await?).await? {
let then = if world.is_true(&world.get(&feature, "platform").await?).await? { text("a running gateway connects it once it is ready (no restart needed)") } else { text("new sessions pick it up once it lands") };
world.call(&say, "__call__", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_noticed", Args::new([{ let mut shown_5 = String::new();
shown_5.push_str("  ℹ ");
shown_5 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_5.push_str(": the '");
shown_5 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_5.push_str("' plugin is being installed in the background now; ");
shown_5 += &shown(world, &then, ' ', "").await?;
shown_5.push_str(".");
Val::from(shown_5) }, home.clone(), feature.clone(), process_env.clone()])).await?])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}
world.call(&say, "__call__", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_noticed", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("  ⚠ ");
shown_6 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_6.push_str(": another Hermes process is still installing plugins, so the '");
shown_6 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_6.push_str("' plugin was not installed now. Hermes retries at the next start; `");
shown_6 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:_install_command", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
shown_6.push_str("` installs it now.");
Val::from(shown_6) }, home.clone(), feature.clone(), process_env.clone()])).await?])).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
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

/// `hermes_cli.left_core_migration.migrate:_install_locked`
fn install_locked(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let install = locals.take("install");
        let say = locals.take("say");
        let process_env = locals.take("process_env");
        let marker = call(
            world,
            "hermes_cli.left_core_migration.migrate:_installing",
            Args::new([home.clone(), world.get(&feature, "plugin").await?]),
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
        let mut result = Val::None;
        let mut done_1 = block(async {
            result = world
                .call(
                    &install,
                    "__call__",
                    Args::new([world.get(&feature, "plugin").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    result = {
                        let new_3 = NewDict::default();
                        new_3.put(text("ok"), Val::Bool(false));
                        new_3.put(
                            text("error"),
                            call(world, "builtins:str", Args::new([exc.clone()])).await?,
                        );
                        new_3.done()
                    };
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
        if !(world
            .is_true(&world.call(&result, "get", Args::new([text("ok")])).await?)
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:plugin_present",
                        Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:_placed",
                                Args::new([home.clone(), world.get(&feature, "plugin").await?]),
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
                        "hermes_cli.left_core_migration.migrate:_placed",
                        Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                    )
                    .await?,
                    "touch",
                    Args::default(),
                )
                .await?;
        }
        world
            .call(
                &marker,
                "unlink",
                Args::default().with("missing_ok", Val::Bool(true)),
            )
            .await?;
        let default = call(
            world,
            "hermes_cli.left_core_migration.migrate:_ships_by_default",
            Args::new([feature.clone()]),
        )
        .await?;
        if world
            .is_true(&world.call(&result, "get", Args::new([text("ok")])).await?)
            .await?
        {
            let forget_unfinished = world
                .look_up("hermes_cli.default_plugins:forget_unfinished")
                .await?;
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_placed",
                        Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                    )
                    .await?,
                    "unlink",
                    Args::default().with("missing_ok", Val::Bool(true)),
                )
                .await?;
            world
                .call(
                    &forget_unfinished,
                    "__call__",
                    Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                )
                .await?;
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_record_installed",
                Args::new([home.clone(), feature.clone()]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(&result, "get", Args::new([text("kept_disabled")]))
                        .await?,
                )
                .await?
            {
                world.call(&say, "__call__", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_noticed", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("  ⚠ ");
shown_4 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_4.push_str(": installed the '");
shown_4 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_4.push_str("' plugin from the catalog (");
shown_4 += &shown(world, &world.get(&feature, "unchanged").await?, ' ', "").await?;
shown_4.push_str("), but ");
shown_4 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:kept_off_sentence", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
Val::from(shown_4) }, home.clone(), feature.clone(), process_env.clone()])).await?])).await?;
                return Ok(Val::Bool(true));
            }
            world
                .call(
                    &say,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_noticed",
                        Args::new([
                            if world.is_true(&default).await? {
                                {
                                    let mut shown_5 = String::new();
                                    shown_5.push_str("  ✓ Installed the '");
                                    shown_5 += &shown(
                                        world,
                                        &world.get(&feature, "plugin").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_5.push_str("' plugin from the catalog for ");
                                    shown_5 += &shown(
                                        world,
                                        &world.get(&feature, "label").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_5.push_str(", which this profile is set up for (");
                                    shown_5 += &shown(
                                        world,
                                        &world.get(&feature, "unchanged").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_5.push_str(").");
                                    Val::from(shown_5)
                                }
                            } else {
                                {
                                    let mut shown_6 = String::new();
                                    shown_6.push_str("  ✓ ");
                                    shown_6 += &shown(
                                        world,
                                        &world.get(&feature, "label").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_6.push_str(" moved out of core — installed the '");
                                    shown_6 += &shown(
                                        world,
                                        &world.get(&feature, "plugin").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_6.push_str("' plugin from the catalog (");
                                    shown_6 += &shown(
                                        world,
                                        &world.get(&feature, "unchanged").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_6.push_str(").");
                                    Val::from(shown_6)
                                }
                            },
                            home.clone(),
                            feature.clone(),
                            process_env.clone(),
                        ]),
                    )
                    .await?]),
                )
                .await?;
            return Ok(Val::Bool(true));
        }
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("raced")]))
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_note_failure",
                Args::new([home.clone(), world.get(&feature, "plugin").await?]),
            )
            .await?;
        }
        let error = call(
            world,
            "hermes_cli.left_core_migration.migrate:_first_cause",
            Args::new([call(
                world,
                "builtins:str",
                Args::new([{
                    let first_7 = world
                        .call(&result, "get", Args::new([text("error")]))
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        text("")
                    }
                }]),
            )
            .await?]),
        )
        .await?;
        let subject = if world.is_true(&default).await? {
            {
                let mut shown_8 = String::new();
                shown_8 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
                shown_8.push_str(" is set up in this profile, but its");
                Val::from(shown_8)
            }
        } else {
            {
                let mut shown_9 = String::new();
                shown_9 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
                shown_9.push_str(" moved out of core and its");
                Val::from(shown_9)
            }
        };
        world.call(&say, "__call__", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_noticed", Args::new([if world.is_true(&world.get(&feature, "platform").await?).await? { { let mut shown_10 = String::new();
shown_10.push_str("  ⚠ ");
shown_10 += &shown(world, &subject, ' ', "").await?;
shown_10.push_str(" '");
shown_10 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_10.push_str("' plugin could not be installed automatically: ");
shown_10 += &shown(world, &error, ' ', "").await?;
shown_10.push_str(". Hermes retries automatically, waiting longer after each failure; `");
shown_10 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:_install_command", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
shown_10.push_str("` installs it now.");
Val::from(shown_10) } } else { { let mut shown_11 = String::new();
shown_11.push_str("  ⚠ ");
shown_11 += &shown(world, &subject, ' ', "").await?;
shown_11.push_str(" '");
shown_11 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_11.push_str("' plugin could not be installed automatically: ");
shown_11 += &shown(world, &error, ' ', "").await?;
shown_11.push_str(". Run `");
shown_11 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:_install_command", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
shown_11.push_str("`.");
Val::from(shown_11) } }, home.clone(), feature.clone(), process_env.clone()])).await?])).await?;
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.left_core_migration.migrate:migrate_home`
fn migrate_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let install = locals.take("install");
        let say = locals.take("say");
        let process_env = locals.take("process_env");
        let installed = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.left_core_migration.migrate:_pending",
                Args::new([home.clone()])
                    .with("say", say.clone())
                    .with("process_env", process_env.clone()),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let feature = thing_2;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_install_one",
                        Args::new([home.clone(), feature.clone()])
                            .with("install", install.clone())
                            .with("say", say.clone())
                            .with("process_env", process_env.clone()),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &installed,
                        "append",
                        Args::new([world.get(&feature, "plugin").await?]),
                    )
                    .await?;
            }
        }
        Ok(installed.clone())
    })
}

/// `hermes_cli.left_core_migration.migrate:migrate_all_homes`
fn migrate_all_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let say = locals.shared("say");
        let shared_dependency_answers = world
            .look_up("hermes_cli.plugins_cmd_install:shared_dependency_answers")
            .await?;
        let get_routing_process_hermes_home = Shared::of(
            world
                .look_up("hermes_constants:get_routing_process_hermes_home")
                .await?,
        );
        let hermes_home_key = Shared::of(world.look_up("hermes_constants:hermes_home_key").await?);
        let dependency_homes = world.look_up("pm.plugins_state:dependency_homes").await?;
        let labelled = world.closure(
            "hermes_cli.left_core_migration.migrate:migrate_all_homes.<locals>.labelled",
            &[],
            migrate_all_homes_labelled,
            vec![Param {
                name: "home",
                kind: "",
                default: None,
            }],
            &[("say", &say)],
        );
        let launched = world.closure(
            "hermes_cli.left_core_migration.migrate:migrate_all_homes.<locals>.launched",
            &[],
            migrate_all_homes_launched,
            vec![Param {
                name: "home",
                kind: "",
                default: None,
            }],
            &[
                (
                    "get_routing_process_hermes_home",
                    &get_routing_process_hermes_home,
                ),
                ("hermes_home_key", &hermes_home_key),
            ],
        );
        let pending = NewDict::default().done();
        let mut home = Val::None;
        let mut features = Val::None;
        let mut consent = Val::None;
        let mut exc = Val::None;
        let mut feature = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&dependency_homes, "__call__", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            home = thing_2;
            let mut done_3 = block(async {
                features = call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_pending",
                    Args::new([home.clone()])
                        .with(
                            "say",
                            world
                                .call(&labelled, "__call__", Args::new([home.clone()]))
                                .await?,
                        )
                        .with(
                            "process_env",
                            world
                                .call(&launched, "__call__", Args::new([home.clone()]))
                                .await?,
                        ),
                )
                .await?;
                consent = {
                    let first_4 =
                        call(world, "builtins:bool", Args::new([features.clone()])).await?;
                    if world.is_true(&first_4).await? {
                        call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_home_consent",
                            Args::new([home.clone()]),
                        )
                        .await?
                    } else {
                        first_4
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_3 {
                let error_5 = error_5.clone();
                if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_5.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.left_core_migration.migrate:logger")
                                    .await?,
                                "debug",
                                Args::new([
                                    text("left-core migration skipped for %s: %s"),
                                    home.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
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
            let mut each_6 = Each::of(world, &features).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                feature = thing_7;
                world
                    .call(
                        &item(
                            world,
                            &world
                                .call(
                                    &pending,
                                    "setdefault",
                                    Args::new([
                                        Val::tuple([
                                            world.get(&feature, "plugin").await?,
                                            consent.clone(),
                                        ]),
                                        Val::tuple([feature.clone(), list(vec![])]),
                                    ]),
                                )
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                        "append",
                        Args::new([home.clone()]),
                    )
                    .await?;
            }
        }
        let installed = list(vec![]);
        let mut done_8 = block(async {
let mut index = Val::None;
let mut rest = Val::None;
let mut each_9 = Each::of(world, &world.call(&pending, "values", Args::default()).await?).await?;
while let Some(thing_10) = each_9.next(world).await? {
let [part_11, part_12] = unpack(world, &thing_10).await?;
feature = part_11;
let homes = part_12;
if (ordered(world, &call(world, "builtins:len", Args::new([homes.clone()])).await?, &Val::Int(1), std::cmp::Ordering::is_gt).await?) && world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_interactive", Args::default()).await?).await? {
world.call(&say.get(), "__call__", Args::new([{ let mut shown_13 = String::new();
shown_13.push_str("  ");
shown_13 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_13.push_str(" is used in ");
shown_13 += &shown(world, &call(world, "builtins:len", Args::new([homes.clone()])).await?, ' ', "").await?;
shown_13.push_str(" profiles (");
shown_13 += &shown(world, &world.call(&text(", "), "join", Args::new([list({ let mut all_14 = Vec::new();
let mut each_15 = Each::of(world, &homes).await?;
while let Some(thing_16) = each_15.next(world).await? {
let h = thing_16;
all_14.push(call(world, "hermes_cli.left_core_migration.migrate:_home_label", Args::new([h.clone()])).await?);
}
all_14 })])).await?, ' ', "").await?;
shown_13.push_str("); your answers to its dependency questions apply to all of them.");
Val::from(shown_13) }])).await?;
}
let scope_17 = world.call(&shared_dependency_answers, "__call__", Args::default()).await?;
enter(world, &scope_17).await?;
let done_18 = block(async {
let mut each_19 = Each::of(world, &call(world, "builtins:enumerate", Args::new([homes.clone()])).await?).await?;
while let Some(thing_20) = each_19.next(world).await? {
let [part_21, part_22] = unpack(world, &thing_20).await?;
index = part_21;
home = part_22;
if world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_install_one", Args::new([home.clone(), feature.clone()]).with("install", call(world, "hermes_cli.left_core_migration.migrate:_install_into", Args::new([home.clone()])).await?).with("say", world.call(&labelled, "__call__", Args::new([home.clone()])).await?).with("process_env", world.call(&launched, "__call__", Args::new([home.clone()])).await?)).await?).await? {
world.call(&installed, "append", Args::new([world.get(&feature, "plugin").await?])).await?;
continue;
}
if world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_marked", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_read_config", Args::new([home.clone()])).await?, world.look_up("hermes_cli.left_core_migration.migrate:_DEFAULT_INSTALLED_KEY").await?, feature.clone()])).await?).await? {
continue;
}
rest = item(world, &homes, &slice(world, op(world, Op::Add, &index, &Val::Int(1)).await?, Val::None, Val::None).await?).await?;
if world.is_true(&rest).await? {
world.call(&say.get(), "__call__", Args::new([op(world, Op::Add, &op(world, Op::Add, &{ let mut shown_23 = String::new();
shown_23.push_str("  ⚠ The '");
shown_23 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_23.push_str("' plugin was not installed for ");
shown_23 += &shown(world, &world.call(&text(", "), "join", Args::new([list({ let mut all_24 = Vec::new();
let mut each_25 = Each::of(world, &rest).await?;
while let Some(thing_26) = each_25.next(world).await? {
let h = thing_26;
all_24.push(call(world, "hermes_cli.left_core_migration.migrate:_home_label", Args::new([h.clone()])).await?);
}
all_24 })])).await?, ' ', "").await?;
shown_23.push_str(" either. Run ");
Val::from(shown_23) }, &world.call(&text(", "), "join", Args::new([list({ let mut all_27 = Vec::new();
let mut each_28 = Each::of(world, &rest).await?;
while let Some(thing_29) = each_28.next(world).await? {
let h = thing_29;
all_27.push({ let mut shown_30 = String::new();
shown_30.push_str("`");
shown_30 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:_install_command", Args::new([world.get(&feature, "plugin").await?, h.clone()])).await?, ' ', "").await?;
shown_30.push_str("`");
Val::from(shown_30) });
}
all_27 })])).await?).await?, &text(".")).await?])).await?;
}
break;
}
Ok(Flow::Next)
}).await;
match leave(world, &scope_17, done_18).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
Flow::Break => break,
Flow::Continue => continue,
}
}
Ok(Flow::Next)
}).await;
        if let Err(error_31) = &done_8 {
            let error_31 = error_31.clone();
            if takes(world, &error_31, &world.name("builtins:KeyboardInterrupt")?).await? {
                done_8 = block(async {
world.call(&say.get(), "__call__", Args::new([text("  ⚠ Plugin migration cancelled. Profiles already migrated keep their plugin; run `hermes plugins install <name>` (with `-p <profile>`) for the rest.")])).await?;
Ok(Flow::Next)
}).await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(installed.clone())
    })
}

/// `hermes_cli.left_core_migration.migrate:migrate_all_homes.<locals>.labelled`
fn migrate_all_homes_labelled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        let say = locals.shared("say");
        Ok(world.closure("hermes_cli.left_core_migration.migrate:migrate_all_homes.<locals>.labelled.<locals>.<lambda>", &[], migrate_all_homes_labelled_lambda, vec![Param { name: "message", kind: "", default: None }], &[("home", &home), ("say", &say)]))
    })
}

/// `hermes_cli.left_core_migration.migrate:migrate_all_homes.<locals>.labelled.<locals>.<lambda>`
fn migrate_all_homes_labelled_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let home = locals.shared("home");
        let say = locals.shared("say");
        Ok(world
            .call(
                &say.get(),
                "__call__",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("  [");
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.left_core_migration.migrate:_home_label",
                            Args::new([home.get()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("] ");
                    shown_1 += &shown(
                        world,
                        &world.call(&message, "lstrip", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }]),
            )
            .await?)
    })
}

/// `hermes_cli.left_core_migration.migrate:migrate_all_homes.<locals>.launched`
fn migrate_all_homes_launched(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let get_routing_process_hermes_home = locals.shared("get_routing_process_hermes_home");
        let hermes_home_key = locals.shared("hermes_home_key");
        Ok(Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &hermes_home_key.get(),
                        "__call__",
                        Args::new([home.clone()]),
                    )
                    .await?,
                &world
                    .call(
                        &hermes_home_key.get(),
                        "__call__",
                        Args::new([world
                            .call(
                                &get_routing_process_hermes_home.get(),
                                "__call__",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.left_core_migration.migrate:_gateway_serves`
fn gateway_serves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            let resolve_gateway_liveness = world
                .look_up("gateway.status:resolve_gateway_liveness")
                .await?;
            return Ok(Flow::Return(
                world
                    .get(
                        &world
                            .call(
                                &resolve_gateway_liveness,
                                "__call__",
                                Args::default()
                                    .with("profile_dir", home.clone())
                                    .with("use_cache", Val::Bool(false)),
                            )
                            .await?,
                        "running",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.left_core_migration.migrate:settings_fingerprint`
fn settings_fingerprint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let hashlib = world.look_up("hashlib").await?;
        let config_cache_version_or_none = world
            .look_up("hermes_cli.config_backend:config_cache_version_or_none")
            .await?;
        let digest = world
            .call(
                &hashlib,
                "sha256",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "builtins:repr",
                            Args::new([world
                                .call(
                                    &config_cache_version_or_none,
                                    "__call__",
                                    Args::new([
                                        op(world, Op::Div, &home, &text("config.yaml")).await?
                                    ]),
                                )
                                .await?]),
                        )
                        .await?,
                        "encode",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &digest,
                    "update",
                    Args::new([world
                        .call(
                            &op(world, Op::Div, &home, &text(".env")).await?,
                            "read_bytes",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.call(&digest, "hexdigest", Args::default()).await
    })
}

/// `hermes_cli.left_core_migration.migrate:_running_gateway_serves`
fn running_gateway_serves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let platform = locals.take("platform");
        let wait = locals.take("wait");
        let time = world.look_up("time").await?;
        let multiplexer_liveness_for_profile = world
            .look_up("gateway.status:multiplexer_liveness_for_profile")
            .await?;
        let profile_platforms_from_multiplexer = world
            .look_up("gateway.status:profile_platforms_from_multiplexer")
            .await?;
        let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
        let reload_running_gateway = world
            .look_up("hermes_cli.plugins_activation:reload_running_gateway")
            .await?;
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        world
            .call(&reload_running_gateway, "__call__", Args::default())
            .await?;
        let deadline = op(
            world,
            Op::Add,
            &world.call(&time, "monotonic", Args::default()).await?,
            &wait,
        )
        .await?;
        loop {
            let own = {
                let first_1 = world
                    .call(
                        &{
                            let first_2 = world
                                .call(
                                    &read_runtime_status,
                                    "__call__",
                                    Args::new([op(
                                        world,
                                        Op::Div,
                                        &home,
                                        &text("gateway_state.json"),
                                    )
                                    .await?]),
                                )
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("platforms")]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            };
            let served = world
                .call(
                    &multiplexer_liveness_for_profile,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?;
            let mux = if world.is_true(&served).await? {
                world
                    .call(
                        &profile_platforms_from_multiplexer,
                        "__call__",
                        Args::new([item(world, &served, &Val::Int(1)).await?, {
                            let first_3 = world
                                .call(
                                    &profile_name_for_home,
                                    "__call__",
                                    Args::new([home.clone()]),
                                )
                                .await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?
            } else {
                NewDict::default().done()
            };
            if (contains(world, &own, &platform).await?)
                || (contains(world, &mux, &platform).await?)
            {
                return Ok(Val::Bool(true));
            }
            if ordered(
                world,
                &world.call(&time, "monotonic", Args::default()).await?,
                &deadline,
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                return Ok(Val::Bool(false));
            }
            world
                .call(&time, "sleep", Args::new([Val::Float(0.5)]))
                .await?;
        }
    })
}

/// `hermes_cli.left_core_migration.migrate:recover_at_startup`
fn recover_at_startup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let say = locals.shared("say");
        let gateway_start = locals.take("gateway_start");
        let worker_config_snapshot = world
            .look_up("agent.safe_worker_policy:worker_config_snapshot")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.left_core_migration.migrate:_installs_held")
                            .await?,
                        "get",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(list(vec![]));
        }
        if !world
            .call(&worker_config_snapshot, "__call__", Args::default())
            .await?
            .is_none()
        {
            return Ok(list(vec![]));
        }
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let home = Shared::of(
            call(
                world,
                "hermes_cli.left_core_migration.migrate:Path",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?,
        );
        let key = world
            .call(&hermes_home_key, "__call__", Args::new([home.get()]))
            .await?;
        let delivered = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let deliver = world.closure(
            "hermes_cli.left_core_migration.migrate:recover_at_startup.<locals>.deliver",
            &[],
            recover_at_startup_deliver,
            vec![Param {
                name: "message",
                kind: "",
                default: None,
            }],
            &[("delivered", &delivered), ("home", &home), ("say", &say)],
        );
        if !say.get().is_none() {
            let mut each_1 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_claim_notices",
                    Args::new([home.get()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let message = thing_2;
                world
                    .call(&deliver, "__call__", Args::new([message.clone()]))
                    .await?;
            }
        }
        if (contains(
            world,
            &world
                .look_up("hermes_cli.left_core_migration.migrate:_attempted")
                .await?,
            &key,
        )
        .await?)
            && (equal(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.left_core_migration.migrate:_attempted_with")
                            .await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?,
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:settings_fingerprint",
                    Args::new([home.get()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(list(vec![]));
        }
        world
            .call(
                &world
                    .look_up("hermes_cli.left_core_migration.migrate:_attempted")
                    .await?,
                "add",
                Args::new([key.clone()]),
            )
            .await?;
        let mut installed = list(vec![]);
        let tried = call(world, "builtins:set", Args::default()).await?;
        let mut each_3 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(3)])).await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let _unused = thing_4;
            let before = call(
                world,
                "hermes_cli.left_core_migration.migrate:settings_fingerprint",
                Args::new([home.get()]),
            )
            .await?;
            installed = change(
                world,
                Op::Add,
                &installed,
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_attempt",
                    Args::new([home.get()])
                        .with("deliver", deliver.clone())
                        .with("gateway_start", gateway_start.clone())
                        .with("tried", tried.clone()),
                )
                .await?,
            )
            .await?;
            let new_5 = call(
                world,
                "hermes_cli.left_core_migration.migrate:settings_fingerprint",
                Args::new([home.get()]),
            )
            .await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli.left_core_migration.migrate:_attempted_with")
                    .await?,
                &key,
                new_5,
            )
            .await?;
            if equal(
                world,
                &item(
                    world,
                    &world
                        .look_up("hermes_cli.left_core_migration.migrate:_attempted_with")
                        .await?,
                    &key,
                )
                .await?,
                &before,
            )
            .await?
            {
                break;
            }
        }
        Ok(installed.clone())
    })
}

/// `hermes_cli.left_core_migration.migrate:recover_at_startup.<locals>.deliver`
fn recover_at_startup_deliver(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let delivered = locals.shared("delivered");
        let home = locals.shared("home");
        let say = locals.shared("say");
        if say.get().is_none() {
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_queue_notice",
                Args::new([home.get(), message.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        if contains(world, &delivered.get(), &message).await? {
            return Ok(Val::None);
        }
        world
            .call(&delivered.get(), "add", Args::new([message.clone()]))
            .await?;
        let mut done_1 = block(async {
            world
                .call(&say.get(), "__call__", Args::new([message.clone()]))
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
                            &world
                                .look_up("hermes_cli.left_core_migration.migrate:logger")
                                .await?,
                            "debug",
                            Args::new([text("left-core migration notification failed")])
                                .with("exc_info", error_2.clone()),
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

/// `hermes_cli.left_core_migration.migrate:_attempt`
fn attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let deliver = locals.shared("deliver");
        let gateway_start = locals.take("gateway_start");
        let tried = locals.take("tried");
        let report = world.closure(
            "hermes_cli.left_core_migration.migrate:_attempt.<locals>.report",
            &[],
            attempt_report,
            vec![Param {
                name: "message",
                kind: "",
                default: None,
            }],
            &[("deliver", &deliver)],
        );
        let mut done_1 = block(async {
let features = call(world, "hermes_cli.left_core_migration.migrate:_pending", Args::new([home.clone()]).with("say", report.clone()).with("process_env", Val::Bool(true)).with("backoff", Val::Bool(true)).with("seen", tried.clone()).with("gateway_start", gateway_start.clone())).await?;
if !world.is_true(&features).await? {
return Ok(Flow::Return(list(vec![])));
}
let lazy_installs_allowed = world.look_up("pm.install:lazy_installs_allowed").await?;
let mut feature = Val::None;
if !(world.is_true(&world.call(&lazy_installs_allowed, "__call__", Args::default()).await?).await?) {
let mut each_2 = Each::of(world, &features).await?;
while let Some(thing_3) = each_2.next(world).await? {
feature = thing_3;
let subject = if world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_ships_by_default", Args::new([feature.clone()])).await?).await? { { let mut shown_4 = String::new();
shown_4 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_4.push_str(" is set up in this profile, but its");
Val::from(shown_4) } } else { { let mut shown_5 = String::new();
shown_5 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_5.push_str(" moved out of core and its");
Val::from(shown_5) } };
world.call(&report, "__call__", Args::new([call(world, "hermes_cli.left_core_migration.migrate:_noticed", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("⚠ ");
shown_6 += &shown(world, &subject, ' ', "").await?;
shown_6.push_str(" '");
shown_6 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
shown_6.push_str("' plugin is not installed, so it is off. security.allow_lazy_installs is off, so Hermes did not fetch it: run `");
shown_6 += &shown(world, &call(world, "hermes_cli.left_core_migration.migrate:_install_command", Args::new([world.get(&feature, "plugin").await?, home.clone()])).await?, ' ', "").await?;
shown_6.push_str("`.");
Val::from(shown_6) }, home.clone(), feature.clone(), Val::Bool(true)])).await?])).await?;
}
return Ok(Flow::Return(list(vec![])));
}
let installed = list(vec![]);
let mut each_7 = Each::of(world, &features).await?;
while let Some(thing_8) = each_7.next(world).await? {
feature = thing_8;
if world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_install_one", Args::new([home.clone(), feature.clone()]).with("install", call(world, "hermes_cli.left_core_migration.migrate:_install_into", Args::new([home.clone()]).with("consent", Val::Bool(true))).await?).with("say", report.clone()).with("process_env", Val::Bool(true)).with("wait", call(world, "hermes_cli.left_core_migration.migrate:startup_lock_wait", Args::default().with("gateway_start", gateway_start.clone())).await?)).await?).await? {
world.call(&installed, "append", Args::new([world.get(&feature, "plugin").await?])).await?;
if !world.is_true(&gateway_start).await? && world.is_true(&world.get(&feature, "platform").await?).await? && !(world.is_true(&item(world, &call(world, "hermes_cli.left_core_migration.migrate:_plugin_lists", Args::new([home.clone(), world.get(&feature, "plugin").await?])).await?, &Val::Int(1)).await?).await?) && world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_gateway_serves", Args::new([home.clone()])).await?).await? && !(world.is_true(&call(world, "hermes_cli.left_core_migration.migrate:_running_gateway_serves", Args::new([home.clone(), world.get(&feature, "platform").await?])).await?).await?) {
world.call(&report, "__call__", Args::new([{ let mut shown_9 = String::new();
shown_9.push_str("Restart the gateway (`hermes gateway restart`) so it serves ");
shown_9 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
shown_9.push_str(".");
Val::from(shown_9) }])).await?;
}
}
}
return Ok(Flow::Return(installed.clone()));
}).await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_10.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.migrate:logger")
                                .await?,
                            "warning",
                            Args::new([text("left-core plugin migration failed: %s"), exc.clone()])
                                .with("exc_info", error_10.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_attempt.<locals>.report`
fn attempt_report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut message = locals.take("message");
        let deliver = locals.shared("deliver");
        message = world.call(&message, "strip", Args::default()).await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.left_core_migration.migrate:logger")
                    .await?,
                "warning",
                Args::new([message.clone()]),
            )
            .await?;
        world
            .call(&deliver.get(), "__call__", Args::new([message.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:recover_for_platform`
fn recover_for_platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let feature = call(
            world,
            "hermes_cli.left_core_migration.migrate:_platform_feature",
            Args::new([world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = name.clone();
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let home = call(
            world,
            "hermes_cli.left_core_migration.migrate:Path",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await?;
        if feature.is_none()
            || world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.left_core_migration.migrate:_installs_held")
                                .await?,
                            "get",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:feature_in_use",
                        Args::new([feature.clone(), home.clone()])
                            .with("process_env", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &item(
                    world,
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_plugin_lists",
                        Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let say = world.closure(
            "hermes_cli.left_core_migration.migrate:recover_for_platform.<locals>.say",
            &[],
            recover_for_platform_say,
            vec![Param {
                name: "message",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut done_2 = block(async {
            call(
                world,
                "hermes_cli.left_core_migration.migrate:_recover_platform_plugin",
                Args::new([home.clone(), feature.clone()]).with("say", say.clone()),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
                    world
                        .call(
                            &say,
                            "__call__",
                            Args::new([{
                                let mut shown_4 = String::new();
                                shown_4.push_str("  ⚠ ");
                                shown_4 +=
                                    &shown(world, &world.get(&feature, "label").await?, ' ', "")
                                        .await?;
                                shown_4.push_str(": could not check on the '");
                                shown_4 +=
                                    &shown(world, &world.get(&feature, "plugin").await?, ' ', "")
                                        .await?;
                                shown_4.push_str("' plugin install (");
                                shown_4 += &shown(world, &exc, ' ', "").await?;
                                shown_4.push_str("); sending without it.");
                                Val::from(shown_4)
                            }]),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:recover_for_platform.<locals>.say`
fn recover_for_platform_say(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        call(
            world,
            "builtins:print",
            Args::new([message.clone()]).with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:_recover_platform_plugin`
fn recover_platform_plugin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let feature = locals.take("feature");
        let say = locals.take("say");
        let installer_lock = world
            .look_up("hermes_cli.default_plugins:installer_lock")
            .await?;
        let installing_marker = world
            .look_up("hermes_cli.default_plugins:installing_marker")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &installing_marker,
                                "__call__",
                                Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                            )
                            .await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_installed_for_good",
                        Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                    )
                    .await?,
                )
                .await?)
        {
            let mut done_1 = block(async {
                let scope_2 = world
                    .call(
                        &installer_lock,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.left_core_migration.migrate:startup_lock_wait",
                            Args::default().with("gateway_start", Val::Bool(false)),
                        )
                        .await?]),
                    )
                    .await?;
                enter(world, &scope_2).await?;
                let done_3 = block(async { Ok(Flow::Next) }).await;
                match leave(world, &scope_2, done_3).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_1 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:TimeoutError")?).await? {
                    done_1 = block(async {
world.call(&say, "__call__", Args::new([text("  ⚠ Another Hermes process is installing plugins right now; retry in a minute, once it finishes.")])).await?;
return Ok(Flow::Return(Val::None));
}).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.migrate:_pending",
                    Args::new([home.clone()])
                        .with("say", say.clone())
                        .with("process_env", Val::Bool(true))
                        .with("backoff", Val::Bool(true))
                        .with("rows", Val::tuple([feature.clone()])),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let lazy_installs_allowed = world.look_up("pm.install:lazy_installs_allowed").await?;
        if !(world
            .is_true(
                &world
                    .call(&lazy_installs_allowed, "__call__", Args::default())
                    .await?,
            )
            .await?)
        {
            world
                .call(
                    &say,
                    "__call__",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("  ⚠ ");
                        shown_5 +=
                            &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
                        shown_5.push_str(
                            ": security.allow_lazy_installs is off, so Hermes did not fetch its '",
                        );
                        shown_5 +=
                            &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
                        shown_5.push_str("' plugin: run `");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:_install_command",
                                Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str("`.");
                        Val::from(shown_5)
                    }]),
                )
                .await?;
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.left_core_migration.migrate:_install_one",
            Args::new([home.clone(), feature.clone()])
                .with(
                    "install",
                    call(
                        world,
                        "hermes_cli.left_core_migration.migrate:_install_into",
                        Args::new([home.clone()]).with("consent", Val::Bool(true)),
                    )
                    .await?,
                )
                .with("say", say.clone())
                .with("process_env", Val::Bool(true))
                .with(
                    "wait",
                    call(
                        world,
                        "hermes_cli.left_core_migration.migrate:startup_lock_wait",
                        Args::default().with("gateway_start", Val::Bool(false)),
                    )
                    .await?,
                ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:recover_for_command`
fn recover_for_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let home = call(
            world,
            "hermes_cli.left_core_migration.migrate:Path",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.migrate:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if world.is_true(&name).await?
                    && (contains(
                        world,
                        &Val::tuple({
                            let mut all_5 = Vec::new();
                            all_5.push(world.get(&f, "cli").await?);
                            all_5.push(world.get(&f, "command").await?);
                            all_5.extend(world.items(&world.get(&f, "old_cli").await?).await?);
                            all_5
                        }),
                        &name,
                    )
                    .await?)
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:plugin_present",
                                Args::new([world.get(&f, "plugin").await?, home.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.migrate:feature_in_use",
                                Args::new([f.clone(), home.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            call(world, "hermes_cli.left_core_migration.migrate:recover_at_startup", Args::default().with("say", world.closure("hermes_cli.left_core_migration.migrate:recover_for_command.<locals>.<lambda>", &[], recover_for_command_lambda, vec![Param { name: "message", kind: "", default: None }], &[]))).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.left_core_migration.migrate:recover_for_command.<locals>.<lambda>`
fn recover_for_command_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        Ok(call(
            world,
            "builtins:print",
            Args::new([message.clone()]).with("file", world.look_up("sys:stderr").await?),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.left_core_migration.migrate:_implicit_provider_feature",
        implicit_provider_feature
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:recover_for_provider",
        recover_for_provider
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:serve_notices_on_stderr",
        serve_notices_on_stderr
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_core_carried",
        core_carried
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:record_core_use",
        record_core_use
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_predates_split",
        predates_split
    ),
    code!("hermes_cli.left_core_migration.migrate:_marked", marked),
    code!(
        "hermes_cli.left_core_migration.migrate:_scope_kept",
        scope_kept
    ),
    code!("hermes_cli.left_core_migration.migrate:_mark", mark),
    code!(
        "hermes_cli.left_core_migration.migrate:_turn_off_replaced",
        turn_off_replaced
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_keep_legacy_disable",
        keep_legacy_disable
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_record_migration",
        record_migration
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_stamp_created",
        stamp_created
    ),
    code!("hermes_cli.left_core_migration.migrate:_pending", pending),
    code!(
        "hermes_cli.left_core_migration.migrate:_gateway_retries",
        gateway_retries
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_gateway_backoff",
        gateway_backoff
    ),
    code!("hermes_cli.left_core_migration.migrate:_said", said),
    code!("hermes_cli.left_core_migration.migrate:_say_once", say_once),
    code!(
        "hermes_cli.left_core_migration.migrate:_say_post_split",
        say_post_split
    ),
    code!("hermes_cli.left_core_migration.migrate:_noticed", noticed),
    code!(
        "hermes_cli.left_core_migration.migrate:_install_into",
        install_into
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_first_cause",
        first_cause
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_ships_by_default",
        ships_by_default
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_record_installed",
        record_installed
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_install_one",
        install_one
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_install_locked",
        install_locked
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:migrate_home",
        migrate_home
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:migrate_all_homes",
        migrate_all_homes
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_gateway_serves",
        gateway_serves
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:settings_fingerprint",
        settings_fingerprint
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_running_gateway_serves",
        running_gateway_serves
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:recover_at_startup",
        recover_at_startup
    ),
    code!("hermes_cli.left_core_migration.migrate:_attempt", attempt),
    code!(
        "hermes_cli.left_core_migration.migrate:recover_for_platform",
        recover_for_platform
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:_recover_platform_plugin",
        recover_platform_plugin
    ),
    code!(
        "hermes_cli.left_core_migration.migrate:recover_for_command",
        recover_for_command
    ),
];
