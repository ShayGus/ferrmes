//! `hermes_cli.left_core_migration.hints` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.hints:_install_sentence`
fn install_sentence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let feature = locals.take("feature");
        let home = locals.take("home");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
            shown_1.push_str(" moved out of core into the '");
            shown_1 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
            shown_1.push_str("' plugin: install it with `");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.left_core_migration.hints:_install_command",
                    Args::new([
                        world.get(&feature, "plugin").await?,
                        call(
                            world,
                            "hermes_cli.left_core_migration.hints:Path",
                            Args::new([{
                                let first_2 = home.clone();
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    world
                                        .call(&get_hermes_home, "__call__", Args::default())
                                        .await?
                                }
                            }]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("`");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.left_core_migration.hints:_platform_feature`
fn platform_feature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&world.get(&f, "platform").await?).await?
                    && (equal(world, &world.get(&f, "platform").await?, &platform).await?))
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

/// `hermes_cli.left_core_migration.hints:_install_in_flight`
fn install_in_flight(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pass_in_flight = world
            .look_up("hermes_cli.default_plugins:_pass_in_flight")
            .await?;
        let dependency_home_root = world
            .look_up("pm.environments:dependency_home_root")
            .await?;
        world
            .call(
                &pass_in_flight,
                "__call__",
                Args::new([call(
                    world,
                    "hermes_cli.left_core_migration.hints:Path",
                    Args::new([world
                        .call(&dependency_home_root, "__call__", Args::default())
                        .await?]),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.hints:platform_install_hint`
fn platform_install_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let mut home = locals.take("home");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let feature = call(
            world,
            "hermes_cli.left_core_migration.hints:_platform_feature",
            Args::new([platform.clone()]),
        )
        .await?;
        if feature.is_none() {
            return Ok(text(""));
        }
        home = call(
            world,
            "hermes_cli.left_core_migration.hints:Path",
            Args::new([{
                let first_1 = home.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?
                }
            }]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.hints:_install_in_flight",
                    Args::default(),
                )
                .await?,
            )
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.hints:_installed_for_good",
                        Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str(". ");
                shown_2 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
                shown_2.push_str(" moved out of core into the '");
                shown_2 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
                shown_2.push_str("' plugin; another Hermes process is installing plugins right now: retry in a minute, once it finishes");
                Val::from(shown_2)
            });
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.hints:plugin_present",
                    Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str(". ");
                shown_3 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.left_core_migration.hints:_install_sentence",
                        Args::new([feature.clone(), home.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            });
        }
        let install = call(
            world,
            "hermes_cli.left_core_migration.hints:_install_command",
            Args::new([world.get(&feature, "plugin").await?, home.clone()]),
        )
        .await?;
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.left_core_migration.hints:_plugin_lists",
                Args::new([home.clone(), world.get(&feature, "plugin").await?]),
            )
            .await?,
        )
        .await?;
        let enabled = part_4;
        let disabled = part_5;
        if world.is_true(&enabled).await? && !world.is_true(&disabled).await? {
            return Ok({
                let mut shown_6 = String::new();
                shown_6.push_str(". ");
                shown_6 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
                shown_6.push_str(" moved out of core into the '");
                shown_6 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
                shown_6.push_str("' plugin, which is enabled but did not load: see `");
                shown_6 += &shown(
                    world,
                    &world
                        .call(
                            &install,
                            "replace",
                            Args::new([
                                {
                                    let mut shown_7 = String::new();
                                    shown_7.push_str(" plugins install ");
                                    shown_7 += &shown(
                                        world,
                                        &world.get(&feature, "plugin").await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_7)
                                },
                                text(" logs"),
                            ]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_6.push_str("` for the cause");
                Val::from(shown_6)
            });
        }
        let enable = world
            .call(
                &install,
                "replace",
                Args::new([text(" install "), text(" enable ")]),
            )
            .await?;
        Ok({
            let mut shown_8 = String::new();
            shown_8.push_str(". ");
            shown_8 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
            shown_8.push_str(" moved out of core into the '");
            shown_8 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
            shown_8.push_str("' plugin, which is installed but off: run `");
            shown_8 += &shown(world, &enable, ' ', "").await?;
            shown_8.push_str("`");
            Val::from(shown_8)
        })
    })
}

/// `hermes_cli.left_core_migration.hints:platform_install_command`
fn platform_install_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let feature = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&world.get(&f, "platform").await?).await?
                    && (equal(world, &world.get(&f, "platform").await?, &platform).await?))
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
        };
        Ok(if world.is_true(&feature).await? {
            call(
                world,
                "hermes_cli.left_core_migration.hints:_install_command",
                Args::new([
                    world.get(&feature, "plugin").await?,
                    call(
                        world,
                        "hermes_cli.left_core_migration.hints:Path",
                        Args::new([world
                            .call(&get_hermes_home, "__call__", Args::default())
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `hermes_cli.left_core_migration.hints:platform_home_env_var`
fn platform_home_env_var(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let feature = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&world.get(&f, "platform").await?).await?
                    && (equal(world, &world.get(&f, "platform").await?, &platform).await?))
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
        };
        let name = {
            let mut shown_5 = String::new();
            shown_5 += &shown(
                world,
                &world.call(&platform, "upper", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str("_HOME_CHANNEL");
            Val::from(shown_5)
        };
        Ok(
            if !feature.is_none()
                && (contains(world, &world.get(&feature, "private_env").await?, &name).await?)
            {
                name.clone()
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.left_core_migration.hints:terminal_backend_install_hint`
fn terminal_backend_install_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let backend = locals.take("backend");
        let feature = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world
                    .is_true(&world.get(&f, "terminal_backend").await?)
                    .await?
                    && (equal(world, &world.get(&f, "terminal_backend").await?, &backend).await?))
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
        };
        Ok(if world.is_true(&feature).await? {
            {
                let mut shown_5 = String::new();
                shown_5.push_str(". ");
                shown_5 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.left_core_migration.hints:_install_sentence",
                        Args::new([feature.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_5)
            }
        } else {
            text("")
        })
    })
}

/// `hermes_cli.left_core_migration.hints:_provider_feature`
fn provider_feature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let key = world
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
        Ok({
            let mut found_2 = None;
            let mut each_4 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let f = thing_5;
                if !(world.is_true(&key).await?
                    && (contains(world, &world.get(&f, "providers").await?, &key).await?))
                {
                    continue;
                }
                found_2 = Some(f.clone());
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.left_core_migration.hints:provider_install_hint`
fn provider_install_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let feature = call(
            world,
            "hermes_cli.left_core_migration.hints:_provider_feature",
            Args::new([name.clone()]),
        )
        .await?;
        if feature.is_none() {
            return Ok(text(""));
        }
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let home = call(
            world,
            "hermes_cli.left_core_migration.hints:Path",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.hints:plugin_present",
                    Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.left_core_migration.hints:_install_sentence",
                        Args::new([feature.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(".");
                Val::from(shown_1)
            });
        }
        let command = call(
            world,
            "hermes_cli.left_core_migration.hints:_install_command",
            Args::new([world.get(&feature, "plugin").await?, home.clone()]),
        )
        .await?;
        if world
            .is_true(
                &item(
                    world,
                    &call(
                        world,
                        "hermes_cli.left_core_migration.hints:_plugin_lists",
                        Args::new([home.clone(), world.get(&feature, "plugin").await?]),
                    )
                    .await?,
                    &Val::Int(1),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
                shown_2.push_str(" moved out of core into the '");
                shown_2 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
                shown_2.push_str("' plugin, which is installed but disabled: run `");
                shown_2 += &shown(
                    world,
                    &world
                        .call(
                            &command,
                            "replace",
                            Args::new([text(" install "), text(" enable ")]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str("`.");
                Val::from(shown_2)
            });
        }
        let error = call(
            world,
            "hermes_cli.left_core_migration.hints:_load_error",
            Args::new([feature.clone()]),
        )
        .await?;
        Ok({
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
            shown_3.push_str(" moved out of core into the '");
            shown_3 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
            shown_3.push_str("' plugin, which is installed but failed to load");
            shown_3 += &shown(
                world,
                &if world.is_true(&error).await? {
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str(" (");
                        shown_4 += &shown(world, &error, ' ', "").await?;
                        shown_4.push_str(")");
                        Val::from(shown_4)
                    }
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_3.push_str(": run `");
            shown_3 += &shown(
                world,
                &world
                    .call(
                        &command,
                        "replace",
                        Args::new([text(" install "), text(" update ")]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_3.push_str("`, or see `hermes logs` for the cause.");
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.left_core_migration.hints:_load_error`
fn load_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let feature = locals.take("feature");
        let plugin_load_error = world.look_up("providers:plugin_load_error").await?;
        world
            .call(
                &plugin_load_error,
                "__call__",
                Args::new([world.get(&feature, "plugin").await?]),
            )
            .await
    })
}

/// `hermes_cli.left_core_migration.hints:provider_left_core`
fn provider_left_core(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        if call(
            world,
            "hermes_cli.left_core_migration.hints:_provider_feature",
            Args::new([name.clone()]),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
        Ok(Val::Bool(
            world
                .call(
                    &get_provider_profile,
                    "__call__",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([name.clone()])).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `hermes_cli.left_core_migration.hints:host_install_hint`
fn host_install_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let feature = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !({
                    let mut found_5 = false;
                    let mut each_7 = Each::of(world, &world.get(&f, "hosts").await?).await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let h = thing_8;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.left_core_migration.hints:_at_host",
                                    Args::new([
                                        call(
                                            world,
                                            "builtins:str",
                                            Args::new([{
                                                let first_9 = base_url.clone();
                                                if world.is_true(&first_9).await? {
                                                    first_9
                                                } else {
                                                    text("")
                                                }
                                            }]),
                                        )
                                        .await?,
                                        h.clone(),
                                    ]),
                                )
                                .await?,
                            )
                            .await?
                        {
                            found_5 = true;
                            break 'search_6;
                        }
                    }
                    found_5
                }) {
                    continue;
                }
                found_1 = Some(f.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        if feature.is_none()
            || !({
                let mut found_10 = true;
                let mut each_12 = Each::of(world, &world.get(&feature, "providers").await?).await?;
                'search_11: while let Some(thing_13) = each_12.next(world).await? {
                    let name = thing_13;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.hints:provider_left_core",
                                Args::new([name.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        found_10 = false;
                        break 'search_11;
                    }
                }
                found_10
            })
        {
            return Ok(text(""));
        }
        call(
            world,
            "hermes_cli.left_core_migration.hints:provider_install_hint",
            Args::new([item(
                world,
                &world.get(&feature, "providers").await?,
                &Val::Int(0),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.hints:profile_env_names`
fn profile_env_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .get(
                            &world
                                .look_up("hermes_cli.left_core_migration.hints:table")
                                .await?,
                            "LEFT_CORE",
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let feature = thing_3;
                    let mut each_4 =
                        Each::of(world, &world.get(&feature, "profile_env").await?).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let name = thing_5;
                        all_1.push(name.clone());
                    }
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.hints:launch_env_names`
fn launch_env_names(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .get(
                            &world
                                .look_up("hermes_cli.left_core_migration.hints:table")
                                .await?,
                            "LEFT_CORE",
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let feature = thing_3;
                    let mut each_4 =
                        Each::of(world, &world.get(&feature, "launch_env").await?).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let name = thing_5;
                        all_1.push(name.clone());
                    }
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.hints:legacy_plugin_alias`
fn legacy_plugin_alias(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&world.get(&f, "plugin_key").await?).await?
                    && (contains(
                        world,
                        &Val::tuple({
                            let mut all_5 = Vec::new();
                            all_5.push(world.get(&f, "plugin_key").await?);
                            all_5.extend(world.items(&world.get(&f, "plugin_names").await?).await?);
                            all_5
                        }),
                        &name,
                    )
                    .await?))
                {
                    continue;
                }
                found_1 = Some(world.get(&f, "plugin").await?);
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text(""),
            }
        })
    })
}

/// `hermes_cli.left_core_migration.hints:retired_platform_keys`
fn retired_platform_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let f = thing_3;
                if !(world.is_true(&world.get(&f, "platform").await?).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&f, "plugin_key").await?,
                                    "startswith",
                                    Args::new([text("platforms/")]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                let mut each_4 = Each::of(world, &world.get(&f, "plugin_names").await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let name = thing_5;
                    new_1.put(
                        name.clone(),
                        item(
                            world,
                            &world
                                .call(
                                    &world.get(&f, "plugin_key").await?,
                                    "split",
                                    Args::new([text("/"), Val::Int(1)]),
                                )
                                .await?,
                            &Val::Int(1),
                        )
                        .await?,
                    );
                }
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.left_core_migration.hints:legacy_plugin_keys`
fn legacy_plugin_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugin = locals.take("plugin");
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let f = thing_3;
                if !(world.is_true(&world.get(&f, "plugin_key").await?).await?
                    && (equal(world, &world.get(&f, "plugin").await?, &plugin).await?))
                {
                    continue;
                }
                let mut each_4 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_6 = Vec::new();
                        all_6.push(world.get(&f, "plugin_key").await?);
                        all_6.extend(world.items(&world.get(&f, "plugin_names").await?).await?);
                        all_6
                    }),
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let key = thing_5;
                    all_1.push(key.clone());
                }
            }
            all_1
        })
        .await
    })
}

/// `hermes_cli.left_core_migration.hints:moved_command_hint`
fn moved_command_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prog = locals.take("prog");
        let value = locals.take("value");
        let action = locals.take("action");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let home = call(
            world,
            "hermes_cli.left_core_migration.hints:Path",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await?;
        let moved = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&world.get(&f, "old_command").await?).await?
                    && (equal(world, &world.get(&f, "old_command").await?, &{
                        let mut shown_5 = String::new();
                        shown_5 += &shown(world, &prog, ' ', "").await?;
                        shown_5.push_str(" ");
                        shown_5 += &shown(world, &value, ' ', "").await?;
                        Val::from(shown_5)
                    })
                    .await?))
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
        };
        let mut get = Val::None;
        if !moved.is_none() {
            let present = call(
                world,
                "hermes_cli.left_core_migration.hints:plugin_present",
                Args::new([world.get(&moved, "plugin").await?, home.clone()]),
            )
            .await?;
            get = if world.is_true(&present).await? {
                text("")
            } else {
                {
                    let mut shown_6 = String::new();
                    shown_6.push_str(" Install it with: `");
                    shown_6 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.left_core_migration.hints:_install_command",
                            Args::new([world.get(&moved, "plugin").await?, home.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_6.push_str("`.");
                    Val::from(shown_6)
                }
            };
            return Ok({
                let mut shown_7 = String::new();
                shown_7 += &shown(world, &world.get(&moved, "label").await?, ' ', "").await?;
                shown_7.push_str(" moved out of core into the '");
                shown_7 += &shown(world, &world.get(&moved, "plugin").await?, ' ', "").await?;
                shown_7.push_str("' plugin: `");
                shown_7 += &shown(world, &world.get(&moved, "old_command").await?, ' ', "").await?;
                shown_7.push_str("` is now `hermes ");
                shown_7 += &shown(world, &world.get(&moved, "command").await?, ' ', "").await?;
                shown_7.push_str("`.");
                shown_7 += &shown(world, &get, ' ', "").await?;
                Val::from(shown_7)
            });
        }
        let mut feature = Val::None;
        if equal(world, &prog, &text("hermes auth")).await? {
            feature = {
                let mut found_8 = None;
                let mut each_10 = Each::of(
                    world,
                    &world
                        .get(
                            &world
                                .look_up("hermes_cli.left_core_migration.hints:table")
                                .await?,
                            "LEFT_CORE",
                        )
                        .await?,
                )
                .await?;
                'search_9: while let Some(thing_11) = each_10.next(world).await? {
                    let f = thing_11;
                    if !(world.is_true(&world.get(&f, "cli").await?).await?
                        && (equal(world, &world.get(&f, "cli").await?, &value).await?))
                    {
                        continue;
                    }
                    found_8 = Some(f.clone());
                    break 'search_9;
                }
                match found_8 {
                    Some(found_8) => found_8,
                    None => Val::None,
                }
            };
        } else if equal(world, &prog, &text("hermes")).await? {
            feature = {
                let mut found_12 = None;
                let mut each_14 = Each::of(
                    world,
                    &world
                        .get(
                            &world
                                .look_up("hermes_cli.left_core_migration.hints:table")
                                .await?,
                            "LEFT_CORE",
                        )
                        .await?,
                )
                .await?;
                'search_13: while let Some(thing_15) = each_14.next(world).await? {
                    let f = thing_15;
                    if !(world.is_true(&value).await?
                        && (contains(
                            world,
                            &Val::tuple({
                                let mut all_16 = Vec::new();
                                all_16.push(world.get(&f, "cli").await?);
                                all_16.push(world.get(&f, "command").await?);
                                all_16.extend(world.items(&world.get(&f, "old_cli").await?).await?);
                                all_16
                            }),
                            &value,
                        )
                        .await?))
                    {
                        continue;
                    }
                    found_12 = Some(f.clone());
                    break 'search_13;
                }
                match found_12 {
                    Some(found_12) => found_12,
                    None => Val::None,
                }
            };
        } else {
            feature = Val::None;
        }
        if feature.is_none() {
            return Ok(text(""));
        }
        let install = call(
            world,
            "hermes_cli.left_core_migration.hints:_install_command",
            Args::new([world.get(&feature, "plugin").await?, home.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.hints:plugin_present",
                    Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            get = {
                let mut shown_17 = String::new();
                shown_17.push_str(" Install it with: `");
                shown_17 += &shown(world, &install, ' ', "").await?;
                shown_17.push_str("`.");
                Val::from(shown_17)
            };
        } else {
            get = if equal(world, &prog, &text("hermes")).await? {
                {
                    let mut shown_18 = String::new();
                    shown_18.push_str(" Enable it with: `");
                    shown_18 += &shown(
                        world,
                        &world
                            .call(
                                &install,
                                "replace",
                                Args::new([text(" install "), text(" enable ")]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_18.push_str("`.");
                    Val::from(shown_18)
                }
            } else {
                text("")
            };
        }
        if equal(world, &prog, &text("hermes auth")).await? {
            let old = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([list({
                        let mut all_19 = Vec::new();
                        let mut each_20 = Each::of(
                            world,
                            &Val::tuple([text("hermes auth"), action.clone(), value.clone()]),
                        )
                        .await?;
                        while let Some(thing_21) = each_20.next(world).await? {
                            let p = thing_21;
                            if !world.is_true(&p).await? {
                                continue;
                            }
                            all_19.push(p.clone());
                        }
                        all_19
                    })]),
                )
                .await?;
            return Ok({
                let mut shown_22 = String::new();
                shown_22 += &shown(world, &world.get(&feature, "label").await?, ' ', "").await?;
                shown_22.push_str(" moved out of core into the '");
                shown_22 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
                shown_22.push_str("' plugin: `");
                shown_22 += &shown(world, &old, ' ', "").await?;
                shown_22.push_str("` is now `hermes ");
                shown_22 += &shown(world, &value, ' ', "").await?;
                shown_22.push_str(" ");
                shown_22 += &shown(
                    world,
                    &{
                        let first_23 = action.clone();
                        if world.is_true(&first_23).await? {
                            first_23
                        } else {
                            text("login")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_22.push_str("`.");
                shown_22 += &shown(world, &get, ' ', "").await?;
                Val::from(shown_22)
            });
        }
        let label = if contains(world, &world.get(&feature, "old_cli").await?, &value).await? {
            {
                let mut shown_24 = String::new();
                shown_24.push_str("`hermes ");
                shown_24 += &shown(world, &value, ' ', "").await?;
                shown_24.push_str("`");
                Val::from(shown_24)
            }
        } else {
            world.get(&feature, "label").await?
        };
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.hints:plugin_present",
                    Args::new([world.get(&feature, "plugin").await?, home.clone()]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.hints:_host_isolated",
                        Args::new([home.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok({
                let mut shown_25 = String::new();
                shown_25 += &shown(world, &label, ' ', "").await?;
                shown_25.push_str(" moved out of core into the '");
                shown_25 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
                shown_25.push_str(
                    "' plugin, whose commands are not available with plugins.isolation: host; ",
                );
                shown_25 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.left_core_migration.hints:_isolation_remedy",
                        Args::default(),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_25.push_str(".");
                Val::from(shown_25)
            });
        }
        Ok({
            let mut shown_26 = String::new();
            shown_26 += &shown(world, &label, ' ', "").await?;
            shown_26.push_str(" moved out of core into the '");
            shown_26 += &shown(world, &world.get(&feature, "plugin").await?, ' ', "").await?;
            shown_26.push_str("' plugin, which is not loaded.");
            shown_26 += &shown(world, &get, ' ', "").await?;
            Val::from(shown_26)
        })
    })
}

/// `hermes_cli.left_core_migration.hints:moved_plugin_hint`
fn moved_plugin_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let feature = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.left_core_migration.hints:table")
                            .await?,
                        "LEFT_CORE",
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world.is_true(&world.get(&f, "plugin_key").await?).await?
                    && (contains(
                        world,
                        &Val::tuple([
                            world.get(&f, "plugin_key").await?,
                            world.get(&f, "plugin").await?,
                        ]),
                        &name,
                    )
                    .await?))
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
        };
        Ok(if world.is_true(&feature).await? {
            {
                let mut shown_5 = String::new();
                shown_5 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.left_core_migration.hints:_install_sentence",
                        Args::new([feature.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_5.push_str(".");
                Val::from(shown_5)
            }
        } else {
            text("")
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.left_core_migration.hints:_install_sentence",
        install_sentence
    ),
    code!(
        "hermes_cli.left_core_migration.hints:_platform_feature",
        platform_feature
    ),
    code!(
        "hermes_cli.left_core_migration.hints:_install_in_flight",
        install_in_flight
    ),
    code!(
        "hermes_cli.left_core_migration.hints:platform_install_hint",
        platform_install_hint
    ),
    code!(
        "hermes_cli.left_core_migration.hints:platform_install_command",
        platform_install_command
    ),
    code!(
        "hermes_cli.left_core_migration.hints:platform_home_env_var",
        platform_home_env_var
    ),
    code!(
        "hermes_cli.left_core_migration.hints:terminal_backend_install_hint",
        terminal_backend_install_hint
    ),
    code!(
        "hermes_cli.left_core_migration.hints:_provider_feature",
        provider_feature
    ),
    code!(
        "hermes_cli.left_core_migration.hints:provider_install_hint",
        provider_install_hint
    ),
    code!(
        "hermes_cli.left_core_migration.hints:_load_error",
        load_error
    ),
    code!(
        "hermes_cli.left_core_migration.hints:provider_left_core",
        provider_left_core
    ),
    code!(
        "hermes_cli.left_core_migration.hints:host_install_hint",
        host_install_hint
    ),
    code!(
        "hermes_cli.left_core_migration.hints:profile_env_names",
        profile_env_names
    ),
    code!(
        "hermes_cli.left_core_migration.hints:launch_env_names",
        launch_env_names
    ),
    code!(
        "hermes_cli.left_core_migration.hints:legacy_plugin_alias",
        legacy_plugin_alias
    ),
    code!(
        "hermes_cli.left_core_migration.hints:retired_platform_keys",
        retired_platform_keys
    ),
    code!(
        "hermes_cli.left_core_migration.hints:legacy_plugin_keys",
        legacy_plugin_keys
    ),
    code!(
        "hermes_cli.left_core_migration.hints:moved_command_hint",
        moved_command_hint
    ),
    code!(
        "hermes_cli.left_core_migration.hints:moved_plugin_hint",
        moved_plugin_hint
    ),
];
