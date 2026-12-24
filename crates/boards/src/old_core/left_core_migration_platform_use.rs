//! `hermes_cli.left_core_migration.platform_use` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.platform_use:homeassistant_in_use`
fn homeassistant_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        if world
            .is_true(
                &world
                    .call(
                        &{
                            let first_1 = world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.left_core_migration.platform_use:load_env_file",
                                        Args::new(
                                            [op(world, Op::Div, &home, &text(".env")).await?],
                                        ),
                                    )
                                    .await?,
                                    "get",
                                    Args::new([text("HASS_TOKEN")]),
                                )
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if world.is_true(&process_env).await? {
            let mut done_2 = block(async {
                let get_secret = world.look_up("agent.secret_scope:get_secret").await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &{
                                    let first_3 = world
                                        .call(
                                            &get_secret,
                                            "__call__",
                                            Args::new([text("HASS_TOKEN"), text("")]),
                                        )
                                        .await?;
                                    if world.is_true(&first_3).await? {
                                        first_3
                                    } else {
                                        text("")
                                    }
                                },
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_2 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_2 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_2? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.platform_use:platform_configured_on",
                    Args::new([home.clone(), text("homeassistant")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.left_core_migration.platform_use:_toolset_listed",
            Args::new([
                call(
                    world,
                    "hermes_cli.left_core_migration.platform_use:_read_config",
                    Args::new([home.clone()]),
                )
                .await?,
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([set(
                        world,
                        vec![text("homeassistant"), text("hermes-homeassistant")],
                    )
                    .await?]),
                )
                .await?,
            ])
            .with("own_platform", text("homeassistant")),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.platform_use:platform_in_use`
fn platform_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.shared("platform");
        let plugin_keys = locals.shared("plugin_keys");
        let cred_sets = locals.shared("cred_sets");
        let toolsets = locals.take("toolsets");
        let names =
            Shared::of(call(world, "builtins:frozenset", Args::new([toolsets.clone()])).await?);
        let tools_selected = Shared::of(world.closure(
            "hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.tools_selected",
            &[],
            platform_in_use_tools_selected,
            vec![Param {
                name: "home",
                kind: "",
                default: None,
            }],
            &[("names", &names), ("platform", &platform)],
        ));
        let in_use = world.closure(
            "hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.in_use",
            &[],
            platform_in_use_in_use,
            vec![
                Param {
                    name: "home",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "process_env",
                    kind: "=",
                    default: Some(Val::Bool(false)),
                },
            ],
            &[
                ("cred_sets", &cred_sets),
                ("platform", &platform),
                ("plugin_keys", &plugin_keys),
                ("tools_selected", &tools_selected),
            ],
        );
        Ok(in_use.clone())
    })
}

/// `hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.tools_selected`
fn platform_in_use_tools_selected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let names = locals.shared("names");
        let platform = locals.shared("platform");
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([names.get()])).await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "hermes_cli.left_core_migration.platform_use:_toolset_listed",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.left_core_migration.platform_use:_read_config",
                            Args::new([home.clone()]),
                        )
                        .await?,
                        names.get(),
                    ])
                    .with("own_platform", platform.get()),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.in_use`
fn platform_in_use_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        let process_env = locals.shared("process_env");
        let cred_sets = locals.shared("cred_sets");
        let platform = locals.shared("platform");
        let plugin_keys = locals.shared("plugin_keys");
        let tools_selected = locals.shared("tools_selected");
        if world.is_true(&plugin_keys.get()).await?
            && world
                .is_true(
                    &item(
                        world,
                        &call(
                            world,
                            "hermes_cli.left_core_migration.platform_use:_plugins_listed",
                            Args::new([home.get(), plugin_keys.get()]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        let block_ = call(
            world,
            "hermes_cli.left_core_migration.platform_use:_merged_platform_block",
            Args::new([home.get(), platform.get()]),
        )
        .await?;
        if !block_.is_none()
            && (contains(world, &block_, &text("enabled")).await?)
            && !(world
                .is_true(
                    &world
                        .get(
                            &call(
                                world,
                                "hermes_cli.left_core_migration.platform_use:_platform_config",
                                Args::new([block_.clone()]),
                            )
                            .await?,
                            "enabled",
                        )
                        .await?,
                )
                .await?)
        {
            return world
                .call(&tools_selected.get(), "__call__", Args::new([home.get()]))
                .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.platform_use:_block_on",
                    Args::new([block_.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let extra = Shared::of(if !block_.is_none() {
            world
                .get(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.platform_use:_platform_config",
                        Args::new([block_.clone()]),
                    )
                    .await?,
                    "extra",
                )
                .await?
        } else {
            NewDict::default().done()
        });
        let present = world.closure("hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.in_use.<locals>.present", &[], platform_in_use_in_use_present, vec![Param { name: "field", kind: "", default: None }], &[("extra", &extra), ("home", &home), ("process_env", &process_env)]);
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &cred_sets.get()).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let fields = thing_4;
                if {
                    let mut found_5 = true;
                    let mut each_7 = Each::of(world, &fields).await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let field = thing_8;
                        if !(world
                            .is_true(
                                &world
                                    .call(&present, "__call__", Args::new([field.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            found_5 = false;
                            break 'search_6;
                        }
                    }
                    found_5
                } {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::Bool(true));
        }
        world
            .call(&tools_selected.get(), "__call__", Args::new([home.get()]))
            .await
    })
}

/// `hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.in_use.<locals>.present`
fn platform_in_use_in_use_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let field = locals.take("field");
        let extra = locals.shared("extra");
        let home = locals.shared("home");
        let process_env = locals.shared("process_env");
        let [part_1, part_2] = unpack_rest(world, &field, 1).await?;
        let key = part_1;
        let env_names = part_2;
        Ok({
            let first_7 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_8 = world
                                    .call(&extra.get(), "get", Args::new([key.clone()]))
                                    .await?;
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                Val::Bool({
                    let mut found_3 = false;
                    let mut each_5 = Each::of(world, &env_names).await?;
                    'search_4: while let Some(thing_6) = each_5.next(world).await? {
                        let env_name = thing_6;
                        if world
                            .is_true(
                                &call(
                                    world,
                                    "hermes_cli.left_core_migration.platform_use:_home_env",
                                    Args::new([home.get(), env_name.clone()])
                                        .with("process_env", process_env.get()),
                                )
                                .await?,
                            )
                            .await?
                        {
                            found_3 = true;
                            break 'search_4;
                        }
                    }
                    found_3
                })
            }
        })
    })
}

/// `hermes_cli.left_core_migration.platform_use:_weixin_saved_token`
fn weixin_saved_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let account = locals.take("account");
        let json = world.look_up("json").await?;
        if !world.is_true(&account).await?
            || (contains(world, &account, &text("/")).await?)
            || (contains(world, &account, &text("\\")).await?)
            || world
                .is_true(
                    &world
                        .call(&account, "startswith", Args::new([text(".")]))
                        .await?,
                )
                .await?
        {
            return Ok(text(""));
        }
        let mut saved = Val::None;
        let mut done_1 = block(async {
            saved = world
                .call(
                    &json,
                    "loads",
                    Args::new([world
                        .call(
                            &op(
                                world,
                                Op::Div,
                                &op(
                                    world,
                                    Op::Div,
                                    &op(world, Op::Div, &home, &text("weixin")).await?,
                                    &text("accounts"),
                                )
                                .await?,
                                &{
                                    let mut shown_2 = String::new();
                                    shown_2 += &shown(world, &account, ' ', "").await?;
                                    shown_2.push_str(".json");
                                    Val::from(shown_2)
                                },
                            )
                            .await?,
                            "read_text",
                            Args::default().with("encoding", text("utf-8-sig")),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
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
                .is_instance(&saved, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_4 = world
                                    .call(&saved, "get", Args::new([text("token")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.left_core_migration.platform_use:weixin_in_use`
fn weixin_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.shared("home");
        let process_env = locals.shared("process_env");
        if world.is_true(&item(world, &call(world, "hermes_cli.left_core_migration.platform_use:_plugins_listed", Args::new([home.get(), world.look_up("hermes_cli.left_core_migration.platform_use:_WEIXIN_PLUGIN_KEYS").await?])).await?, &Val::Int(1)).await?).await? {
return Ok(Val::Bool(false));
}
        let block_ = {
            let first_1 = call(
                world,
                "hermes_cli.left_core_migration.platform_use:_merged_platform_block",
                Args::new([home.get(), text("weixin")]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let platform = call(
            world,
            "hermes_cli.left_core_migration.platform_use:_platform_config",
            Args::new([block_.clone()]),
        )
        .await?;
        let extra = world.get(&platform, "extra").await?;
        let env = world.closure(
            "hermes_cli.left_core_migration.platform_use:weixin_in_use.<locals>.env",
            &[],
            weixin_in_use_env,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[("home", &home), ("process_env", &process_env)],
        );
        if world
            .is_true(
                &world
                    .call(&env, "__call__", Args::new([text("WEIXIN_TOKEN")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&env, "__call__", Args::new([text("WEIXIN_ACCOUNT_ID")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let root = world
            .call(
                &call(
                    world,
                    "hermes_cli.left_core_migration.platform_use:_read_config",
                    Args::new([home.get()]),
                )
                .await?,
                "get",
                Args::new([text("weixin")]),
            )
            .await?;
        let explicit = {
            let first_3 = call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(&extra, "get", Args::new([text("_enabled_explicit")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = Val::Bool(
                        world
                            .is_instance(&root, &world.name("builtins:dict")?)
                            .await?,
                    );
                    if world.is_true(&first_2).await? {
                        Val::Bool(contains(world, &root, &text("enabled")).await?)
                    } else {
                        first_2
                    }
                }
            }
        };
        let account = {
            let first_4 = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_5 = world
                                .call(&extra, "get", Args::new([text("account_id")]))
                                .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                world
                    .call(&env, "__call__", Args::new([text("WEIXIN_ACCOUNT_ID")]))
                    .await?
            }
        };
        let token = {
            let first_6 = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_8 = world.get(&platform, "token").await?;
                            if world.is_true(&first_8).await? {
                                first_8
                            } else {
                                {
                                    let first_7 = world
                                        .call(&extra, "get", Args::new([text("token")]))
                                        .await?;
                                    if world.is_true(&first_7).await? {
                                        first_7
                                    } else {
                                        text("")
                                    }
                                }
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_6).await? {
                first_6
            } else {
                world
                    .call(&env, "__call__", Args::new([text("WEIXIN_TOKEN")]))
                    .await?
            }
        };
        let enabled = {
            let first_14 = world.get(&platform, "enabled").await?;
            if world.is_true(&first_14).await? {
                first_14
            } else {
                {
                    let first_13 = Val::Bool(!world.is_true(&explicit).await?);
                    if world.is_true(&first_13).await? {
                        {
                            let first_11 = call(
                                world,
                                "builtins:bool",
                                Args::new([{
                                    let first_12 = world
                                        .call(&env, "__call__", Args::new([text("WEIXIN_TOKEN")]))
                                        .await?;
                                    if world.is_true(&first_12).await? {
                                        first_12
                                    } else {
                                        world
                                            .call(
                                                &env,
                                                "__call__",
                                                Args::new([text("WEIXIN_ACCOUNT_ID")]),
                                            )
                                            .await?
                                    }
                                }]),
                            )
                            .await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                call(
                                    world,
                                    "builtins:bool",
                                    Args::new([{
                                        let first_10 = account.clone();
                                        if world.is_true(&first_10).await? {
                                            world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([{
                                                            let first_9 = world
                                                                .call(
                                                                    &extra,
                                                                    "get",
                                                                    Args::new([text("token")]),
                                                                )
                                                                .await?;
                                                            if world.is_true(&first_9).await? {
                                                                first_9
                                                            } else {
                                                                text("")
                                                            }
                                                        }]),
                                                    )
                                                    .await?,
                                                    "strip",
                                                    Args::default(),
                                                )
                                                .await?
                                        } else {
                                            first_10
                                        }
                                    }]),
                                )
                                .await?
                            }
                        }
                    } else {
                        first_13
                    }
                }
            }
        };
        Ok({
            let first_17 = enabled.clone();
            if world.is_true(&first_17).await? {
                {
                    let first_16 =
                        call(world, "builtins:bool", Args::new([account.clone()])).await?;
                    if world.is_true(&first_16).await? {
                        call(world, "builtins:bool", Args::new([{ let first_15 = token.clone();
if world.is_true(&first_15).await? { first_15 } else { call(world, "hermes_cli.left_core_migration.platform_use:_weixin_saved_token", Args::new([home.get(), account.clone()])).await? } }])).await?
                    } else {
                        first_16
                    }
                }
            } else {
                first_17
            }
        })
    })
}

/// `hermes_cli.left_core_migration.platform_use:weixin_in_use.<locals>.env`
fn weixin_in_use_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let home = locals.shared("home");
        let process_env = locals.shared("process_env");
        call(
            world,
            "hermes_cli.left_core_migration.platform_use:_home_env",
            Args::new([home.get(), name.clone()]).with("process_env", process_env.get()),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.platform_use:_weixin_notice`
fn weixin_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.platform_use:plugin_present",
                    Args::new([text("weixin"), home.clone()]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &item(
                        world,
                        &call(
                            world,
                            "hermes_cli.left_core_migration.platform_use:_plugins_listed",
                            Args::new([home.clone(), Val::tuple([text("weixin")])]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(text(
                "plugins.disabled lists 'weixin', which now turns Weixin off; remove it to keep using Weixin.",
            ));
        }
        Ok(text(""))
    })
}

/// `hermes_cli.left_core_migration.platform_use:dingtalk_in_use`
fn dingtalk_in_use(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let process_env = locals.take("process_env");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.platform_use:_dingtalk_stream_or_tools_in_use",
                    Args::new([home.clone()]).with("process_env", process_env.clone()),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if world.is_true(&item(world, &call(world, "hermes_cli.left_core_migration.platform_use:_plugins_listed", Args::new([home.clone(), world.look_up("hermes_cli.left_core_migration.platform_use:_DINGTALK_PLUGIN_KEYS").await?])).await?, &Val::Int(1)).await?).await? {
return Ok(Val::Bool(false));
}
        let block_ = call(
            world,
            "hermes_cli.left_core_migration.platform_use:_merged_platform_block",
            Args::new([home.clone(), text("dingtalk")]),
        )
        .await?;
        let extra = if !block_.is_none() {
            world
                .get(
                    &call(
                        world,
                        "hermes_cli.left_core_migration.platform_use:_platform_config",
                        Args::new([block_.clone()]),
                    )
                    .await?,
                    "extra",
                )
                .await?
        } else {
            NewDict::default().done()
        };
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = world
                                    .call(&extra, "get", Args::new([text("webhook_url")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.left_core_migration.platform_use:_home_env",
                        Args::new([home.clone(), text("DINGTALK_WEBHOOK_URL")])
                            .with("process_env", process_env.clone()),
                    )
                    .await?
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.left_core_migration.platform_use:_wecom_notice`
fn wecom_notice(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("hermes_cli.left_core_migration.platform_use:_WECOM_NOTICE")
            .await
    })
}

/// `hermes_cli.left_core_migration.platform_use:_core_platforms_except`
fn core_platforms_except(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let others = locals.take("others");
        let platforms = world.look_up("hermes_cli.platforms:PLATFORMS").await?;
        let mut bundled = Val::None;
        let mut done_1 = block(async {
bundled = set(world, { let mut all_2 = Vec::new();
let mut each_3 = Each::of(world, &world.call(&op(world, Op::Div, &op(world, Op::Div, &call(world, "hermes_cli.left_core_migration.platform_use:Path", Args::new([call(world, "hermes_cli.left_core_migration.platform_use:project_root_str", Args::default()).await?])).await?, &text("plugins")).await?, &text("platforms")).await?, "iterdir", Args::default()).await?).await?;
while let Some(thing_4) = each_3.next(world).await? {
let p = thing_4;
if !(world.is_true(&world.call(&op(world, Op::Div, &p, &text("plugin.yaml")).await?, "is_file", Args::default()).await?).await?) { continue; }
all_2.push(world.get(&p, "name").await?);
}
all_2 }).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    bundled = call(world, "builtins:set", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        call(world, "builtins:tuple", Args::new([call(world, "builtins:sorted", Args::new([op(world, Op::Sub, &set(world, { let mut all_6 = Vec::new();
all_6.extend(world.items(&platforms).await?);
all_6.extend(world.items(&bundled).await?);
all_6.extend(world.items(&world.look_up("hermes_cli.left_core_migration.platform_use:_GATEWAY_ONLY_PLATFORMS").await?).await?);
all_6.push(text("acp"));
all_6.extend(world.items(&others).await?);
all_6 }).await?, &set(world, vec![platform.clone()]).await?).await?])).await?])).await
    })
}

/// `hermes_cli.left_core_migration.platform_use:_dingtalk_notice`
fn dingtalk_notice(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("hermes_cli.left_core_migration.platform_use:_DINGTALK_NOTICE")
            .await
    })
}

/// `hermes_cli.left_core_migration.platform_use:_yuanbao_notice`
fn yuanbao_notice(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("hermes_cli.left_core_migration.platform_use:_YUANBAO_NOTICE")
            .await
    })
}

/// `hermes_cli.left_core_migration.platform_use:_qqbot_notice`
fn qqbot_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let isolation_host = world
            .look_up("hermes_cli.plugin_isolation:ISOLATION_HOST")
            .await?;
        let isolation_mode = world
            .look_up("hermes_cli.plugin_isolation:isolation_mode")
            .await?;
        if equal(
            world,
            &world
                .call(
                    &isolation_mode,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.left_core_migration.platform_use:_layered_config",
                        Args::new([home.clone()]),
                    )
                    .await?]),
                )
                .await?,
            &isolation_host,
        )
        .await?
        {
            return Ok(text(
                "This profile sets plugins.isolation: host, where platform adapters cannot load: QQ Bot stays off until the profile loads plugins in-process.",
            ));
        }
        Ok(text(""))
    })
}

/// `hermes_cli.left_core_migration.platform_use:_feishu_notice`
fn feishu_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let isolation_host = world
            .look_up("hermes_cli.plugin_isolation:ISOLATION_HOST")
            .await?;
        let isolation_mode = world
            .look_up("hermes_cli.plugin_isolation:isolation_mode")
            .await?;
        if equal(
            world,
            &world
                .call(
                    &isolation_mode,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.left_core_migration.platform_use:_layered_config",
                        Args::new([home.clone()]),
                    )
                    .await?]),
                )
                .await?,
            &isolation_host,
        )
        .await?
        {
            return Ok(text(
                "This profile sets plugins.isolation: host, where platform adapters cannot load: Feishu stays off until the profile loads plugins in-process.",
            ));
        }
        Ok(text(""))
    })
}

/// `hermes_cli.left_core_migration.platform_use:_feishu_override_notice`
fn feishu_override_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.left_core_migration.platform_use:plugin_present",
                    Args::new([text("hermes-tag"), home.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(text(""));
        }
        Ok(text(
            "The community 'hermes-tag' plugin in this profile extends the Feishu adapter Hermes core no longer ships, so its Feishu override cannot load. The replacement is the official 'feishu' plugin, which uses the same FEISHU_* settings. Update hermes-tag once it supports the feishu plugin, or remove it (`hermes plugins remove hermes-tag`).",
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.left_core_migration.platform_use:homeassistant_in_use",
        homeassistant_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:platform_in_use",
        platform_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.tools_selected",
        platform_in_use_tools_selected
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.in_use",
        platform_in_use_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:platform_in_use.<locals>.in_use.<locals>.present",
        platform_in_use_in_use_present
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_weixin_saved_token",
        weixin_saved_token
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:weixin_in_use",
        weixin_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:weixin_in_use.<locals>.env",
        weixin_in_use_env
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_weixin_notice",
        weixin_notice
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:dingtalk_in_use",
        dingtalk_in_use
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_wecom_notice",
        wecom_notice
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_core_platforms_except",
        core_platforms_except
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_dingtalk_notice",
        dingtalk_notice
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_yuanbao_notice",
        yuanbao_notice
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_qqbot_notice",
        qqbot_notice
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_feishu_notice",
        feishu_notice
    ),
    code!(
        "hermes_cli.left_core_migration.platform_use:_feishu_override_notice",
        feishu_override_notice
    ),
];
