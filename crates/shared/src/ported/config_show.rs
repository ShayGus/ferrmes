//! `hermes_cli.config_show` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_show:_section`
fn section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("◆ ");
                        shown_1 += &shown(world, &title, ' ', "").await?;
                        Val::from(shown_1)
                    },
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "CYAN",
                        )
                        .await?,
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "BOLD",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_show:_show_managed_banner`
fn show_managed_banner(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let managed_keys = world
            .call(
                &world
                    .look_up("hermes_cli.config_show:managed_scope")
                    .await?,
                "managed_config_keys",
                Args::default(),
            )
            .await?;
        let managed_env = world
            .call(
                &world
                    .look_up("hermes_cli.config_show:managed_scope")
                    .await?,
                "load_managed_env",
                Args::default(),
            )
            .await?;
        if !world.is_true(&managed_keys).await? && !world.is_true(&managed_env).await? {
            return Ok(Val::None);
        }
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("  ⚷ Some settings are managed by your administrator (");
                        shown_1 += &shown(
                            world,
                            &world
                                .call(
                                    &world
                                        .look_up("hermes_cli.config_show:managed_scope")
                                        .await?,
                                    "get_managed_dir",
                                    Args::default(),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_1.push_str(") and cannot be changed");
                        Val::from(shown_1)
                    },
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "YELLOW",
                        )
                        .await?,
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "BOLD",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("config"), managed_keys.clone()]),
                Val::tuple([text("env"), managed_env.clone()]),
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let label = part_4;
            let keys = part_5;
            if world.is_true(&keys).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.config_show:color",
                        Args::new([
                            {
                                let mut shown_6 = String::new();
                                shown_6.push_str("    Managed ");
                                shown_6 += &shown(world, &label, ' ', "").await?;
                                shown_6.push_str(" keys: ");
                                shown_6 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &text(", "),
                                            "join",
                                            Args::new([call(
                                                world,
                                                "builtins:sorted",
                                                Args::new([keys.clone()]),
                                            )
                                            .await?]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_6)
                            },
                            world
                                .get(
                                    &world.look_up("hermes_cli.config_show:Colors").await?,
                                    "YELLOW",
                                )
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_show:_show_model_section`
fn show_model_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("Model")]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("  Model:        ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                            "redact_config_value",
                            Args::new([world
                                .call(&config, "get", Args::new([text("model"), text("not set")]))
                                .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        let cfg_max_turns = world
            .call(
                &world
                    .call(
                        &config,
                        "get",
                        Args::new([text("agent"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([
                    text("max_turns"),
                    item(
                        world,
                        &item(
                            world,
                            &world
                                .get(
                                    &world.look_up("hermes_cli.config_show:_cfg").await?,
                                    "DEFAULT_CONFIG",
                                )
                                .await?,
                            &text("agent"),
                        )
                        .await?,
                        &text("max_turns"),
                    )
                    .await?,
                ]),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("  Max turns:    ");
                shown_2 += &shown(world, &cfg_max_turns, ' ', "").await?;
                Val::from(shown_2)
            }]),
        )
        .await?;
        let mut env_ghost = Val::None;
        let mut done_3 = block(async {
            env_ghost = world
                .call(
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                            "load_env",
                            Args::default(),
                        )
                        .await?,
                    "get",
                    Args::new([text("HERMES_MAX_ITERATIONS")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    env_ghost = Val::None;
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
        if !env_ghost.is_none()
            && (!equal(
                world,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([env_ghost.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([cfg_max_turns.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config_show:color",
                    Args::new([
                        {
                            let mut shown_5 = String::new();
                            shown_5.push_str(
                                "                ⚠ .env has stale HERMES_MAX_ITERATIONS=",
                            );
                            shown_5 += &shown(world, &env_ghost, ' ', "").await?;
                            shown_5.push_str(" (run 'hermes doctor --fix' to remove)");
                            Val::from(shown_5)
                        },
                        world
                            .get(
                                &world.look_up("hermes_cli.config_show:Colors").await?,
                                "YELLOW",
                            )
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_show:_show_display_section`
fn show_display_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("Display")]),
        )
        .await?;
        let display = world
            .call(
                &config,
                "get",
                Args::new([text("display"), NewDict::default().done()]),
            )
            .await?;
        let mut active_personality = Val::None;
        let mut done_1 = block(async {
            let active_personality_name = world
                .look_up("hermes_cli.personality:active_personality_name")
                .await?;
            active_personality = {
                let first_2 = world
                    .call(
                        &active_personality_name,
                        "__call__",
                        Args::new([config.clone()]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("none")
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    active_personality = {
                        let first_4 = world
                            .call(&display, "get", Args::new([text("personality")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("none")
                        }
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
        let on_off = world.closure(
            "hermes_cli.config_show:_show_display_section.<locals>.<lambda>",
            &[],
            show_display_section_lambda,
            vec![Param {
                name: "flag",
                kind: "",
                default: None,
            }],
            &[],
        );
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("  Personality:  ");
                shown_5 += &shown(world, &active_personality, ' ', "").await?;
                Val::from(shown_5)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("  Reasoning:    ");
                shown_6 += &shown(
                    world,
                    &world
                        .call(
                            &on_off,
                            "__call__",
                            Args::new([world
                                .call(
                                    &display,
                                    "get",
                                    Args::new([text("show_reasoning"), Val::Bool(true)]),
                                )
                                .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_6)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("  Bell:         complete=");
                shown_7 += &shown(
                    world,
                    &world
                        .call(
                            &on_off,
                            "__call__",
                            Args::new([world
                                .call(
                                    &display,
                                    "get",
                                    Args::new([text("bell_on_complete"), Val::Bool(false)]),
                                )
                                .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(", prompt=");
                shown_7 += &shown(
                    world,
                    &world
                        .call(
                            &on_off,
                            "__call__",
                            Args::new([world
                                .call(
                                    &display,
                                    "get",
                                    Args::new([text("bell_on_prompt"), Val::Bool(false)]),
                                )
                                .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_7)
            }]),
        )
        .await?;
        let mut ump = world
            .call(
                &display,
                "get",
                Args::new([text("user_message_preview"), NewDict::default().done()]),
            )
            .await?;
        ump = if world
            .is_instance(&ump, &world.name("builtins:dict")?)
            .await?
        {
            ump.clone()
        } else {
            NewDict::default().done()
        };
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_8 = String::new();
                shown_8.push_str("  User preview: first ");
                shown_8 += &shown(
                    world,
                    &world
                        .call(&ump, "get", Args::new([text("first_lines"), Val::Int(2)]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_8.push_str(" line(s), last ");
                shown_8 += &shown(
                    world,
                    &world
                        .call(&ump, "get", Args::new([text("last_lines"), Val::Int(2)]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_8.push_str(" line(s)");
                Val::from(shown_8)
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_show:_show_display_section.<locals>.<lambda>`
fn show_display_section_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let flag = locals.take("flag");
        Ok(if world.is_true(&flag).await? {
            text("on")
        } else {
            text("off")
        })
    })
}

/// `hermes_cli.config_show:_show_terminal_section`
fn show_terminal_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("Terminal")]),
        )
        .await?;
        let terminal = Shared::of(
            world
                .call(
                    &config,
                    "get",
                    Args::new([text("terminal"), NewDict::default().done()]),
                )
                .await?,
        );
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("  Backend:      ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &terminal.get(),
                            "get",
                            Args::new([text("backend"), text("local")]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("  Working dir:  ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(&terminal.get(), "get", Args::new([text("cwd"), text(".")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("  Timeout:      ");
                shown_3 += &shown(
                    world,
                    &world
                        .call(
                            &terminal.get(),
                            "get",
                            Args::new([
                                text("timeout"),
                                world
                                    .call(
                                        &world.look_up("hermes_cli.config_show:_cfg").await?,
                                        "cfg_get",
                                        Args::new([
                                            world
                                                .get(
                                                    &world
                                                        .look_up("hermes_cli.config_show:_cfg")
                                                        .await?,
                                                    "DEFAULT_CONFIG",
                                                )
                                                .await?,
                                            text("terminal"),
                                            text("timeout"),
                                        ]),
                                    )
                                    .await?,
                            ]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str("s");
                Val::from(shown_3)
            }]),
        )
        .await?;
        let configured = Shared::of(world.closure(
            "hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>",
            &[],
            show_terminal_section_lambda,
            vec![Param {
                name: "names",
                kind: "*",
                default: None,
            }],
            &[],
        ));
        let default_img = Shared::of(
            world
                .look_up("hermes_cli.config_defaults:DEFAULT_SANDBOX_IMAGE")
                .await?,
        );
        let default_vercel_image = Shared::of(
            world
                .look_up("hermes_cli.config_defaults:DEFAULT_VERCEL_IMAGE")
                .await?,
        );
        let backend_lines = {
            let new_4 = NewDict::default();
            new_4.put(
                text("docker"),
                world.closure(
                    "hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>",
                    &[],
                    show_terminal_section_lambda_2,
                    vec![],
                    &[("default_img", &default_img), ("terminal", &terminal)],
                ),
            );
            new_4.put(
                text("modal"),
                world.closure(
                    "hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>",
                    &[],
                    show_terminal_section_lambda_3,
                    vec![],
                    &[
                        ("configured", &configured),
                        ("default_img", &default_img),
                        ("terminal", &terminal),
                    ],
                ),
            );
            new_4.put(
                text("daytona"),
                world.closure(
                    "hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>",
                    &[],
                    show_terminal_section_lambda_4,
                    vec![],
                    &[
                        ("configured", &configured),
                        ("default_img", &default_img),
                        ("terminal", &terminal),
                    ],
                ),
            );
            new_4.put(
                text("vercel_sandbox"),
                world.closure(
                    "hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>",
                    &[],
                    show_terminal_section_lambda_5,
                    vec![],
                    &[
                        ("_DEFAULT_VERCEL_IMAGE", &default_vercel_image),
                        ("terminal", &terminal),
                    ],
                ),
            );
            new_4.put(
                text("ssh"),
                world.closure(
                    "hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>",
                    &[],
                    show_terminal_section_lambda_6,
                    vec![],
                    &[],
                ),
            );
            new_4.done()
        };
        let mut each_5 = Each::of(
            world,
            &world
                .call(
                    &world
                        .call(
                            &backend_lines,
                            "get",
                            Args::new([
                                world
                                    .call(&terminal.get(), "get", Args::new([text("backend")]))
                                    .await?,
                                world.name("builtins:list")?,
                            ]),
                        )
                        .await?,
                    "__call__",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let line = thing_6;
            call(world, "builtins:print", Args::new([line.clone()])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>`
fn show_terminal_section_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = locals.take("names");
        Ok(
            if {
                let mut found_1 = true;
                let mut each_3 = Each::of(world, &names).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let n = thing_4;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.config_show:_cfg").await?,
                                    "get_env_value",
                                    Args::new([n.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        found_1 = false;
                        break 'search_2;
                    }
                }
                found_1
            } {
                text("configured")
            } else {
                text("(not set)")
            },
        )
    })
}

/// `hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>`
fn show_terminal_section_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_img = locals.shared("default_img");
        let terminal = locals.shared("terminal");
        Ok(list(vec![{
            let mut shown_1 = String::new();
            shown_1.push_str("  Docker image: ");
            shown_1 += &shown(
                world,
                &world
                    .call(
                        &terminal.get(),
                        "get",
                        Args::new([text("docker_image"), default_img.get()]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        }]))
    })
}

/// `hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>`
fn show_terminal_section_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configured = locals.shared("configured");
        let default_img = locals.shared("default_img");
        let terminal = locals.shared("terminal");
        Ok(list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("  Modal image:  ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &terminal.get(),
                            "get",
                            Args::new([text("modal_image"), default_img.get()]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            },
            {
                let mut shown_2 = String::new();
                shown_2.push_str("  Modal token:  ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(
                            &configured.get(),
                            "__call__",
                            Args::new([text("MODAL_TOKEN_ID")]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            },
        ]))
    })
}

/// `hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>`
fn show_terminal_section_lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let configured = locals.shared("configured");
        let default_img = locals.shared("default_img");
        let terminal = locals.shared("terminal");
        Ok(list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("  Daytona image: ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &terminal.get(),
                            "get",
                            Args::new([text("daytona_image"), default_img.get()]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            },
            {
                let mut shown_2 = String::new();
                shown_2.push_str("  API key:      ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(
                            &configured.get(),
                            "__call__",
                            Args::new([text("DAYTONA_API_KEY")]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            },
        ]))
    })
}

/// `hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>`
fn show_terminal_section_lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default_vercel_image = locals.shared("_DEFAULT_VERCEL_IMAGE");
        let terminal = locals.shared("terminal");
        Ok(list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("  Vercel image:   ");
                shown_1 += &shown(
                    world,
                    &{
                        let first_3 = world
                            .call(&terminal.get(), "get", Args::new([text("vercel_runtime")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            {
                                let first_2 = world
                                    .call(&terminal.get(), "get", Args::new([text("vercel_image")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    default_vercel_image.get()
                                }
                            }
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            },
            {
                let mut shown_4 = String::new();
                shown_4.push_str("  Vercel auth:    ");
                shown_4 += &shown(
                    world,
                    &if world
                        .is_true(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.config_show:_cfg").await?,
                                    "get_env_value",
                                    Args::new([text("VERCEL_OIDC_TOKEN")]),
                                )
                                .await?,
                        )
                        .await?
                        || (world
                            .is_true(
                                &world
                                    .call(
                                        &world.look_up("hermes_cli.config_show:_cfg").await?,
                                        "get_env_value",
                                        Args::new([text("VERCEL_TOKEN")]),
                                    )
                                    .await?,
                            )
                            .await?
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                                            "get_env_value",
                                            Args::new([text("VERCEL_PROJECT_ID")]),
                                        )
                                        .await?,
                                )
                                .await?
                            && world
                                .is_true(
                                    &world
                                        .call(
                                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                                            "get_env_value",
                                            Args::new([text("VERCEL_TEAM_ID")]),
                                        )
                                        .await?,
                                )
                                .await?)
                    {
                        text("configured")
                    } else {
                        text("(not set)")
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            },
        ]))
    })
}

/// `hermes_cli.config_show:_show_terminal_section.<locals>.<lambda>`
fn show_terminal_section_lambda_6(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(list(vec![
            {
                let mut shown_1 = String::new();
                shown_1.push_str("  SSH host:     ");
                shown_1 += &shown(
                    world,
                    &{
                        let first_2 = world
                            .call(
                                &world.look_up("hermes_cli.config_show:_cfg").await?,
                                "get_env_value",
                                Args::new([text("TERMINAL_SSH_HOST")]),
                            )
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("(not set)")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            },
            {
                let mut shown_3 = String::new();
                shown_3.push_str("  SSH user:     ");
                shown_3 += &shown(
                    world,
                    &{
                        let first_4 = world
                            .call(
                                &world.look_up("hermes_cli.config_show:_cfg").await?,
                                "get_env_value",
                                Args::new([text("TERMINAL_SSH_USER")]),
                            )
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("(not set)")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            },
        ]))
    })
}

/// `hermes_cli.config_show:_show_compression_section`
fn show_compression_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("Context Compression")]),
        )
        .await?;
        let compression = world
            .call(
                &config,
                "get",
                Args::new([text("compression"), NewDict::default().done()]),
            )
            .await?;
        let enabled = world
            .call(
                &compression,
                "get",
                Args::new([text("enabled"), Val::Bool(true)]),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("  Enabled:      ");
                shown_1 += &shown(
                    world,
                    &if world.is_true(&enabled).await? {
                        text("yes")
                    } else {
                        text("no")
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }]),
        )
        .await?;
        if !world.is_true(&enabled).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("  Threshold:    ");
                shown_2 += &shown(
                    world,
                    &op(
                        world,
                        Op::Mul,
                        &world
                            .call(
                                &compression,
                                "get",
                                Args::new([text("threshold"), Val::Float(0.5)]),
                            )
                            .await?,
                        &Val::Int(100),
                    )
                    .await?,
                    ' ',
                    ".0f",
                )
                .await?;
                shown_2.push_str("%");
                Val::from(shown_2)
            }]),
        )
        .await?;
        let tt = world
            .call(&compression, "get", Args::new([text("threshold_tokens")]))
            .await?;
        let mut done_3 = block(async {
            if !tt.is_none()
                && (ordered(
                    world,
                    &call(world, "builtins:int", Args::new([tt.clone()])).await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("  Token cap:    ");
                        shown_4 += &shown(
                            world,
                            &call(world, "builtins:int", Args::new([tt.clone()])).await?,
                            ' ',
                            ",",
                        )
                        .await?;
                        shown_4.push_str(" tokens (takes lower of ratio vs absolute)");
                        Val::from(shown_4)
                    }]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_3 {
            let error_5 = error_5.clone();
            if takes(
                world,
                &error_5,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_6 = String::new();
                shown_6.push_str("  Target ratio: ");
                shown_6 += &shown(
                    world,
                    &op(
                        world,
                        Op::Mul,
                        &world
                            .call(
                                &compression,
                                "get",
                                Args::new([text("target_ratio"), Val::Float(0.2)]),
                            )
                            .await?,
                        &Val::Int(100),
                    )
                    .await?,
                    ' ',
                    ".0f",
                )
                .await?;
                shown_6.push_str("% of threshold preserved");
                Val::from(shown_6)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_7 = String::new();
                shown_7.push_str("  Protect last: ");
                shown_7 += &shown(
                    world,
                    &world
                        .call(
                            &compression,
                            "get",
                            Args::new([text("protect_last_n"), Val::Int(20)]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_7.push_str(" messages");
                Val::from(shown_7)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_8 = String::new();
                shown_8.push_str("  Protect first: ");
                shown_8 += &shown(
                    world,
                    &world
                        .call(
                            &compression,
                            "get",
                            Args::new([text("protect_first_n"), Val::Int(3)]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_8.push_str(" non-system head messages");
                Val::from(shown_8)
            }]),
        )
        .await?;
        let aux_comp = world
            .call(
                &world
                    .call(
                        &config,
                        "get",
                        Args::new([text("auxiliary"), NewDict::default().done()]),
                    )
                    .await?,
                "get",
                Args::new([text("compression"), NewDict::default().done()]),
            )
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_9 = String::new();
                shown_9.push_str("  Model:        ");
                shown_9 += &shown(
                    world,
                    &{
                        let first_10 = world
                            .call(&aux_comp, "get", Args::new([text("model"), text("")]))
                            .await?;
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            text("(auto)")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_9)
            }]),
        )
        .await?;
        let comp_provider = world
            .call(
                &aux_comp,
                "get",
                Args::new([text("provider"), text("auto")]),
            )
            .await?;
        if world.is_true(&comp_provider).await?
            && (!equal(world, &comp_provider, &text("auto")).await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_11 = String::new();
                    shown_11.push_str("  Provider:     ");
                    shown_11 += &shown(world, &comp_provider, ' ', "").await?;
                    Val::from(shown_11)
                }]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_show:_show_aux_overrides`
fn show_aux_overrides(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let aux_tasks = {
            let new_1 = NewDict::default();
            new_1.put(
                text("Vision"),
                world
                    .call(
                        &world
                            .call(
                                &config,
                                "get",
                                Args::new([text("auxiliary"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("vision"), NewDict::default().done()]),
                    )
                    .await?,
            );
            new_1.done()
        };
        let overrides = {
            let new_2 = NewDict::default();
            let mut each_3 = Each::of(
                world,
                &world.call(&aux_tasks, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let label_2 = part_5;
                let t = part_6;
                if !((!equal(
                    world,
                    &world
                        .call(&t, "get", Args::new([text("provider"), text("auto")]))
                        .await?,
                    &text("auto"),
                )
                .await?)
                    || world
                        .is_true(
                            &world
                                .call(&t, "get", Args::new([text("model"), text("")]))
                                .await?,
                        )
                        .await?)
                {
                    continue;
                }
                new_2.put(
                    label_2.clone(),
                    Val::tuple([
                        world
                            .call(&t, "get", Args::new([text("provider"), text("auto")]))
                            .await?,
                        world
                            .call(&t, "get", Args::new([text("model"), text("")]))
                            .await?,
                    ]),
                );
            }
            new_2.done()
        };
        if !world.is_true(&overrides).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("Auxiliary Models (overrides)")]),
        )
        .await?;
        let mut each_7 = Each::of(
            world,
            &world.call(&overrides, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let [part_9, part_10] = unpack(world, &thing_8).await?;
            let label = part_9;
            let [part_11, part_12] = unpack(world, &part_10).await?;
            let prov = part_11;
            let mdl = part_12;
            let parts = op(
                world,
                Op::Add,
                &list(vec![{
                    let mut shown_13 = String::new();
                    shown_13.push_str("provider=");
                    shown_13 += &shown(world, &prov, ' ', "").await?;
                    Val::from(shown_13)
                }]),
                &if world.is_true(&mdl).await? {
                    list(vec![{
                        let mut shown_14 = String::new();
                        shown_14.push_str("model=");
                        shown_14 += &shown(world, &mdl, ' ', "").await?;
                        Val::from(shown_14)
                    }])
                } else {
                    list(vec![])
                },
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_15 = String::new();
                    shown_15.push_str("  ");
                    shown_15 += &shown(world, &label, ' ', "12s").await?;
                    shown_15.push_str("  ");
                    shown_15 += &shown(
                        world,
                        &world
                            .call(&text(", "), "join", Args::new([parts.clone()]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_15)
                }]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_show:_show_skill_settings`
fn show_skill_settings(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let discover_all_skill_config_vars = world
                .look_up("agent.skill_utils:discover_all_skill_config_vars")
                .await?;
            let resolve_skill_config_values = world
                .look_up("agent.skill_utils:resolve_skill_config_values")
                .await?;
            let skill_vars = world
                .call(&discover_all_skill_config_vars, "__call__", Args::default())
                .await?;
            if !world.is_true(&skill_vars).await? {
                return Ok(Flow::Return(Val::None));
            }
            let resolved = world
                .call(
                    &resolve_skill_config_values,
                    "__call__",
                    Args::new([skill_vars.clone()]),
                )
                .await?;
            call(
                world,
                "hermes_cli.config_show:_section",
                Args::new([text("Skill Settings")]),
            )
            .await?;
            let mut each_2 = Each::of(world, &skill_vars).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let var = thing_3;
                let value = world
                    .call(
                        &resolved,
                        "get",
                        Args::new([item(world, &var, &text("key")).await?, text("")]),
                    )
                    .await?;
                let display_val = if world.is_true(&value).await? {
                    call(world, "builtins:str", Args::new([value.clone()])).await?
                } else {
                    call(
                        world,
                        "hermes_cli.config_show:color",
                        Args::new([
                            text("(not set)"),
                            world
                                .get(
                                    &world.look_up("hermes_cli.config_show:Colors").await?,
                                    "DIM",
                                )
                                .await?,
                        ]),
                    )
                    .await?
                };
                let skill_tag = call(
                    world,
                    "hermes_cli.config_show:color",
                    Args::new([
                        {
                            let mut shown_4 = String::new();
                            shown_4.push_str("[");
                            shown_4 += &shown(
                                world,
                                &world
                                    .call(&var, "get", Args::new([text("skill"), text("")]))
                                    .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            shown_4.push_str("]");
                            Val::from(shown_4)
                        },
                        world
                            .get(
                                &world.look_up("hermes_cli.config_show:Colors").await?,
                                "DIM",
                            )
                            .await?,
                    ]),
                )
                .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("  ");
                        shown_5 +=
                            &shown(world, &item(world, &var, &text("key")).await?, ' ', "<20s")
                                .await?;
                        shown_5.push_str(" ");
                        shown_5 += &shown(world, &display_val, ' ', "").await?;
                        shown_5.push_str("  ");
                        shown_5 += &shown(world, &skill_tag, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.config_show:show_config`
fn show_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = world
            .call(
                &world.look_up("hermes_cli.config_show:_cfg").await?,
                "load_config",
                Args::default(),
            )
            .await?;
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    text("┌─────────────────────────────────────────────────────────┐"),
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "CYAN",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    text("│              ☤ Hermes Configuration                    │"),
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "CYAN",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    text("└─────────────────────────────────────────────────────────┘"),
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "CYAN",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_show_managed_banner",
            Args::default(),
        )
        .await?;
        let keys_note_for_this_home = world
            .look_up("hermes_cli.profiles_run_elsewhere:keys_note_for_this_home")
            .await?;
        let mut note = Val::None;
        if world
            .is_true(&{
                note = world
                    .call(&keys_note_for_this_home, "__call__", Args::default())
                    .await?;
                note.clone()
            })
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([call(
                    world,
                    "hermes_cli.config_show:color",
                    Args::new([
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("\n  ");
                            shown_1 += &shown(world, &note, ' ', "").await?;
                            Val::from(shown_1)
                        },
                        world
                            .get(
                                &world.look_up("hermes_cli.config_show:Colors").await?,
                                "YELLOW",
                            )
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("Paths")]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("  Config:       ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                            "get_config_path",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_3 = String::new();
                shown_3.push_str("  Secrets:      ");
                shown_3 += &shown(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                            "get_env_path",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_3)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("  Install:      ");
                shown_4 += &shown(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                            "get_project_root",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("API Keys")]),
        )
        .await?;
        let mut env_key = Val::None;
        let mut each_5 = Each::of(
            world,
            &world
                .look_up("hermes_cli.config_show:_SHOW_CONFIG_API_KEYS")
                .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let [part_7, part_8] = unpack(world, &thing_6).await?;
            env_key = part_7;
            let name = part_8;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("  ");
                    shown_9 += &shown(world, &name, ' ', "<14").await?;
                    shown_9.push_str(" ");
                    shown_9 += &shown(
                        world,
                        &world
                            .call(
                                &world.look_up("hermes_cli.config_show:_cfg").await?,
                                "redact_key",
                                Args::new([world
                                    .call(
                                        &world.look_up("hermes_cli.config_show:_cfg").await?,
                                        "get_env_value",
                                        Args::new([env_key.clone()]),
                                    )
                                    .await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_9)
                }]),
            )
            .await?;
        }
        let get_anthropic_key = world.look_up("hermes_cli.auth:get_anthropic_key").await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_10 = String::new();
                shown_10.push_str("  ");
                shown_10 += &shown(world, &text("Anthropic"), ' ', "<14").await?;
                shown_10.push_str(" ");
                shown_10 += &shown(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                            "redact_key",
                            Args::new([world
                                .call(&get_anthropic_key, "__call__", Args::default())
                                .await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_10)
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_show_model_section",
            Args::new([config.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_show_display_section",
            Args::new([config.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_show_terminal_section",
            Args::new([config.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("Timezone")]),
        )
        .await?;
        let tz = world
            .call(&config, "get", Args::new([text("timezone"), text("")]))
            .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_11 = String::new();
                shown_11.push_str("  Timezone:     ");
                shown_11 += &shown(
                    world,
                    &{
                        let first_12 = tz.clone();
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            call(
                                world,
                                "hermes_cli.config_show:color",
                                Args::new([
                                    text("(server-local)"),
                                    world
                                        .get(
                                            &world.look_up("hermes_cli.config_show:Colors").await?,
                                            "DIM",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_11)
            }]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_show_compression_section",
            Args::new([config.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_show_aux_overrides",
            Args::new([config.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.config_show:_section",
            Args::new([text("Messaging Platforms")]),
        )
        .await?;
        let mut each_13 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("Telegram"), text("TELEGRAM_BOT_TOKEN")]),
                Val::tuple([text("Discord"), text("DISCORD_BOT_TOKEN")]),
            ]),
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let [part_15, part_16] = unpack(world, &thing_14).await?;
            let label = part_15;
            env_key = part_16;
            let state = if world
                .is_true(
                    &world
                        .call(
                            &world.look_up("hermes_cli.config_show:_cfg").await?,
                            "get_env_value",
                            Args::new([env_key.clone()]),
                        )
                        .await?,
                )
                .await?
            {
                text("configured")
            } else {
                call(
                    world,
                    "hermes_cli.config_show:color",
                    Args::new([
                        text("not configured"),
                        world
                            .get(
                                &world.look_up("hermes_cli.config_show:Colors").await?,
                                "DIM",
                            )
                            .await?,
                    ]),
                )
                .await?
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_17 = String::new();
                    shown_17.push_str("  ");
                    shown_17 += &shown(
                        world,
                        &op(world, Op::Add, &label, &text(":")).await?,
                        ' ',
                        "<13",
                    )
                    .await?;
                    shown_17.push_str(" ");
                    shown_17 += &shown(world, &state, ' ', "").await?;
                    Val::from(shown_17)
                }]),
            )
            .await?;
        }
        call(
            world,
            "hermes_cli.config_show:_show_skill_settings",
            Args::default(),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    op(world, Op::Mul, &text("─"), &Val::Int(60)).await?,
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "DIM",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    text("  hermes config edit     # Edit config file"),
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "DIM",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    text("  hermes config set <key> <value>"),
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "DIM",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([call(
                world,
                "hermes_cli.config_show:color",
                Args::new([
                    text("  hermes setup           # Run setup wizard"),
                    world
                        .get(
                            &world.look_up("hermes_cli.config_show:Colors").await?,
                            "DIM",
                        )
                        .await?,
                ]),
            )
            .await?]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.config_show:_section", section),
    code!(
        "hermes_cli.config_show:_show_managed_banner",
        show_managed_banner
    ),
    code!(
        "hermes_cli.config_show:_show_model_section",
        show_model_section
    ),
    code!(
        "hermes_cli.config_show:_show_display_section",
        show_display_section
    ),
    code!(
        "hermes_cli.config_show:_show_terminal_section",
        show_terminal_section
    ),
    code!(
        "hermes_cli.config_show:_show_compression_section",
        show_compression_section
    ),
    code!(
        "hermes_cli.config_show:_show_aux_overrides",
        show_aux_overrides
    ),
    code!(
        "hermes_cli.config_show:_show_skill_settings",
        show_skill_settings
    ),
    code!("hermes_cli.config_show:show_config", show_config),
];
