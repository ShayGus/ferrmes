//! `hermes_cli.memory_provider_migration` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.memory_provider_migration:_failure_stamp`
fn failure_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                shown_1.push_str("left-core-");
                shown_1 += &shown(world, &plugin, ' ', "").await?;
                shown_1.push_str(".failed");
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.memory_provider_migration:_failure_count`
fn failure_count(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let stamp = locals.take("stamp");
        let mut text_ = Val::None;
        let mut done_1 = block(async {
            text_ = world
                .call(
                    &world
                        .call(
                            &stamp,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_true(&world.call(&text_, "isdigit", Args::default()).await?)
                .await?
            {
                call(world, "builtins:int", Args::new([text_.clone()])).await?
            } else {
                Val::Int(1)
            },
        )
    })
}

/// `hermes_cli.memory_provider_migration:_note_failure`
fn note_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        let stamp = call(
            world,
            "hermes_cli.memory_provider_migration:_failure_stamp",
            Args::new([home.clone(), plugin.clone()]),
        )
        .await?;
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&stamp, "parent").await?,
                    "mkdir",
                    Args::default()
                        .with("parents", Val::Bool(true))
                        .with("exist_ok", Val::Bool(true)),
                )
                .await?;
            world
                .call(
                    &stamp,
                    "write_text",
                    Args::new([call(
                        world,
                        "builtins:str",
                        Args::new([op(
                            world,
                            Op::Add,
                            &call(
                                world,
                                "hermes_cli.memory_provider_migration:_failure_count",
                                Args::new([stamp.clone()]),
                            )
                            .await?,
                            &Val::Int(1),
                        )
                        .await?]),
                    )
                    .await?])
                    .with("encoding", text("utf-8")),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.memory_provider_migration:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("left-core retry stamp not written for %s: %s"),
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
        done_1?;
        Ok(Val::None)
    })
}

/// `hermes_cli.memory_provider_migration:_failed_recently`
fn failed_recently(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        let stamp = call(
            world,
            "hermes_cli.memory_provider_migration:_failure_stamp",
            Args::new([home.clone(), plugin.clone()]),
        )
        .await?;
        let mut age = Val::None;
        let mut done_1 = block(async {
            age = op(
                world,
                Op::Sub,
                &call(world, "time:time", Args::default()).await?,
                &world
                    .get(
                        &world.call(&stamp, "stat", Args::default()).await?,
                        "st_mtime",
                    )
                    .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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
        let failures = call(
            world,
            "builtins:min",
            Args::new([
                call(
                    world,
                    "hermes_cli.memory_provider_migration:_failure_count",
                    Args::new([stamp.clone()]),
                )
                .await?,
                Val::Int(32),
            ]),
        )
        .await?;
        Ok(Val::Bool(
            ordered(
                world,
                &age,
                &call(
                    world,
                    "builtins:min",
                    Args::new([
                        op(
                            world,
                            Op::Mul,
                            &world
                                .look_up(
                                    "hermes_cli.memory_provider_migration:STARTUP_RETRY_SECONDS",
                                )
                                .await?,
                            &op(
                                world,
                                Op::Pow,
                                &Val::Int(2),
                                &op(world, Op::Sub, &failures, &Val::Int(1)).await?,
                            )
                            .await?,
                        )
                        .await?,
                        world
                            .look_up(
                                "hermes_cli.memory_provider_migration:STARTUP_RETRY_MAX_SECONDS",
                            )
                            .await?,
                    ]),
                )
                .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.memory_provider_migration:_note_success`
fn note_success(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let plugin = locals.take("plugin");
        world
            .call(
                &call(
                    world,
                    "hermes_cli.memory_provider_migration:_failure_stamp",
                    Args::new([home.clone(), plugin.clone()]),
                )
                .await?,
                "unlink",
                Args::default().with("missing_ok", Val::Bool(true)),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.memory_provider_migration:catalog_source`
fn catalog_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let get_live_catalog_entry = world
            .look_up("hermes_cli.plugin_catalog:get_live_catalog_entry")
            .await?;
        let entry = world
            .call(
                &get_live_catalog_entry,
                "__call__",
                Args::new([name.clone()]),
            )
            .await?;
        Ok(if !entry.is_none() {
            world.get(&entry, "name").await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.memory_provider_migration:_install_command`
fn install_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let home = locals.take("home");
        call(
            world,
            "hermes_cli.memory_provider_migration:_profile_command",
            Args::new([
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("plugins install ");
                    shown_1 += &shown(world, &name, ' ', "").await?;
                    Val::from(shown_1)
                },
                home.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.memory_provider_migration:_profile_command`
fn profile_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let command = locals.take("command");
        let home = locals.take("home");
        let get_active_profile = world
            .look_up("hermes_cli.profiles:get_active_profile")
            .await?;
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        let profile = world
            .call(
                &profile_name_for_home,
                "__call__",
                Args::new([home.clone()]),
            )
            .await?;
        if profile.is_none()
            || ((equal(world, &profile, &text("default")).await?)
                && (equal(
                    world,
                    &world
                        .call(&get_active_profile, "__call__", Args::default())
                        .await?,
                    &text("default"),
                )
                .await?))
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("hermes ");
                shown_1 += &shown(world, &command, ' ', "").await?;
                Val::from(shown_1)
            });
        }
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("hermes -p ");
            shown_2 += &shown(world, &profile, ' ', "").await?;
            shown_2.push_str(" ");
            shown_2 += &shown(world, &command, ' ', "").await?;
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.memory_provider_migration:kept_off_sentence`
fn kept_off_sentence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let home = locals.take("home");
        let plugin_aliases = world
            .look_up("hermes_cli.plugins_cmd:_plugin_aliases")
            .await?;
        let read_home_selection = world
            .look_up("pm.plugins_state:read_home_selection")
            .await?;
        let disabled = {
            let first_1 = world
                .call(
                    &{
                        let first_2 = world
                            .call(
                                &{
                                    let first_3 = world
                                        .call(
                                            &read_home_selection,
                                            "__call__",
                                            Args::new([home.clone()]),
                                        )
                                        .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("plugins")]),
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("disabled")]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::tuple([])
            }
        };
        let listed = {
            let mut found_4 = None;
            let mut each_6 = Each::of(world, &disabled).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let n = thing_7;
                if !(contains(
                    world,
                    &world
                        .call(
                            &plugin_aliases,
                            "__call__",
                            Args::new([name.clone()]).with("entries", list(vec![])),
                        )
                        .await?,
                    &call(world, "builtins:str", Args::new([n.clone()])).await?,
                )
                .await?)
                {
                    continue;
                }
                found_4 = Some(call(world, "builtins:str", Args::new([n.clone()])).await?);
                break 'search_5;
            }
            match found_4 {
                Some(found_4) => found_4,
                None => name.clone(),
            }
        };
        let enable = world
            .call(
                &call(
                    world,
                    "hermes_cli.memory_provider_migration:_install_command",
                    Args::new([name.clone(), home.clone()]),
                )
                .await?,
                "replace",
                Args::new([text(" plugins install "), text(" plugins enable ")]),
            )
            .await?;
        Ok({
            let mut shown_8 = String::new();
            shown_8.push_str("plugins.disabled lists '");
            shown_8 += &shown(world, &listed, ' ', "").await?;
            shown_8.push_str("', so it is installed but off: run `");
            shown_8 += &shown(world, &enable, ' ', "").await?;
            shown_8.push_str("` to turn it on.");
            Val::from(shown_8)
        })
    })
}

/// `hermes_cli.memory_provider_migration:_interactive`
fn interactive(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let first_3 = Val::Bool(!world.look_up("sys:stdin").await?.is_none());
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(!world.look_up("sys:stdout").await?.is_none());
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = call(world, "sys:stdin.isatty", Args::default()).await?;
                            if world.is_true(&first_1).await? {
                                call(world, "sys:stdout.isatty", Args::default()).await?
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli.memory_provider_migration:_unattended_consent`
fn unattended_consent(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lazy_installs_allowed = world.look_up("pm.install:lazy_installs_allowed").await?;
        Ok({
            let first_1 = Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.memory_provider_migration:_interactive",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?),
            );
            if world.is_true(&first_1).await? {
                world
                    .call(&lazy_installs_allowed, "__call__", Args::default())
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.memory_provider_migration:_home_consent`
fn home_consent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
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
                Args::new([home.clone()]),
            )
            .await?;
        let done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.memory_provider_migration:_unattended_consent",
                    Args::default(),
                )
                .await?,
            ));
        })
        .await;
        block(async {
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
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.memory_provider_migration:_home_label`
fn home_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        let profile = world
            .call(
                &profile_name_for_home,
                "__call__",
                Args::new([home.clone()]),
            )
            .await?;
        Ok(if world.is_true(&profile).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str("profile '");
                shown_1 += &shown(world, &profile, ' ', "").await?;
                shown_1.push_str("'");
                Val::from(shown_1)
            }
        } else {
            call(world, "builtins:str", Args::new([home.clone()])).await?
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.memory_provider_migration:_failure_stamp",
        failure_stamp
    ),
    code!(
        "hermes_cli.memory_provider_migration:_failure_count",
        failure_count
    ),
    code!(
        "hermes_cli.memory_provider_migration:_note_failure",
        note_failure
    ),
    code!(
        "hermes_cli.memory_provider_migration:_failed_recently",
        failed_recently
    ),
    code!(
        "hermes_cli.memory_provider_migration:_note_success",
        note_success
    ),
    code!(
        "hermes_cli.memory_provider_migration:catalog_source",
        catalog_source
    ),
    code!(
        "hermes_cli.memory_provider_migration:_install_command",
        install_command
    ),
    code!(
        "hermes_cli.memory_provider_migration:_profile_command",
        profile_command
    ),
    code!(
        "hermes_cli.memory_provider_migration:kept_off_sentence",
        kept_off_sentence
    ),
    code!(
        "hermes_cli.memory_provider_migration:_interactive",
        interactive
    ),
    code!(
        "hermes_cli.memory_provider_migration:_unattended_consent",
        unattended_consent
    ),
    code!(
        "hermes_cli.memory_provider_migration:_home_consent",
        home_consent
    ),
    code!(
        "hermes_cli.memory_provider_migration:_home_label",
        home_label
    ),
];
