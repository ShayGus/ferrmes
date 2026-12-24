//! `hermes_cli.cli_commands_mixin` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.cli_commands_mixin:_attempt`
fn attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let errors = locals.take("errors");
        let fn_ = locals.take("fn");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &fn_,
                        "__call__",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &errors).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    call(
                        world,
                        "hermes_cli.cli_commands_mixin:_cp",
                        Args::new([{
                            let mut shown_3 = String::new();
                            shown_3.push_str("  ");
                            shown_3 += &shown(world, &label, ' ', "").await?;
                            shown_3.push_str(": ");
                            shown_3 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_3)
                        }]),
                    )
                    .await?;
                    return Ok(Flow::Return(
                        world
                            .look_up("hermes_cli.cli_commands_mixin:_FAILED")
                            .await?,
                    ));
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

/// `hermes_cli.cli_commands_mixin:_print_lightpanda_engine_status`
fn print_lightpanda_engine_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.cli_commands_mixin:_probe",
                    Args::new([
                        text("browser.lightpanda"),
                        text("using_lightpanda_engine"),
                        Val::Bool(false),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.cli_commands_mixin:_probe",
                Args::new([
                    text("browser.lightpanda"),
                    text("lightpanda_engine_status"),
                    Val::tuple([Val::None, Val::None]),
                ]),
            )
            .await?,
        )
        .await?;
        let used = part_1;
        let reason = part_2;
        if reason.is_none() {
            return Ok(Val::None);
        }
        if !world.is_true(&used).await? {
            return call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("   ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.engine_not_in_use")])
                                .with("reason", reason.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                }]),
            )
            .await;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("   ");
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.cli_commands_mixin:_t",
                        Args::new([text("browser.engine_lightpanda")])
                            .with("reason", reason.clone()),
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
        let mut lightpanda_install_hint = Val::None;
        let mut lightpanda_bin = Val::None;
        let mut done_5 = block(async {
            lightpanda_install_hint = world
                .look_up("browser.lightpanda:LIGHTPANDA_INSTALL_HINT")
                .await?;
            let find_lightpanda_binary = world
                .look_up("browser.lightpanda:find_lightpanda_binary")
                .await?;
            lightpanda_bin = world
                .call(&find_lightpanda_binary, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([if world.is_true(&lightpanda_bin).await? {
                {
                    let mut shown_7 = String::new();
                    shown_7.push_str("   ");
                    shown_7 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.binary")])
                                .with("path", lightpanda_bin.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_7)
                }
            } else {
                {
                    let mut shown_8 = String::new();
                    shown_8.push_str("   ");
                    shown_8 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.binary_not_found")])
                                .with("hint", lightpanda_install_hint.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_8)
                }
            }]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_commands_mixin:_launch_default_cdp_browser`
fn launch_default_cdp_browser(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let port = locals.take("port");
        let plat = world.look_up("platform").await?;
        let mut launch_port = port.clone();
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.cli_commands_mixin:local_port_in_use",
                    Args::new([port.clone()]),
                )
                .await?,
            )
            .await?
        {
            launch_port = call(
                world,
                "hermes_cli.cli_commands_mixin:find_free_debug_port",
                Args::new([port.clone()]),
            )
            .await?;
            call(
                world,
                "hermes_cli.cli_commands_mixin:_pr",
                Args::new([
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("   ");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_commands_mixin:_t",
                                Args::new([text("browser.port_occupied")])
                                    .with("port", port.clone()),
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
                        shown_2.push_str("     ");
                        shown_2 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_commands_mixin:_t",
                                Args::new([text("browser.port_occupied_detail")])
                                    .with("launch_port", launch_port.clone()),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_2)
                    },
                ]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("   ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.launching")]),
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
        }
        let launch = call(
            world,
            "hermes_cli.cli_commands_mixin:launch_chrome_debug",
            Args::new([
                launch_port.clone(),
                world.call(&plat, "system", Args::default()).await?,
            ]),
        )
        .await?;
        if !(world
            .is_true(&world.get(&launch, "launched").await?)
            .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("   ");
                    shown_4 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.launch_failed")]),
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
            if world.is_true(&world.get(&launch, "hint").await?).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("     ");
                        shown_5 +=
                            &shown(world, &world.get(&launch, "hint").await?, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
            }
            let chrome_cmd = call(
                world,
                "hermes_cli.cli_commands_mixin:manual_chrome_debug_command",
                Args::new([
                    launch_port.clone(),
                    world.call(&plat, "system", Args::default()).await?,
                ]),
            )
            .await?;
            if world.is_true(&chrome_cmd).await? {
                call(
                    world,
                    "hermes_cli.cli_commands_mixin:_pr",
                    Args::new([
                        {
                            let mut shown_6 = String::new();
                            shown_6.push_str("     ");
                            shown_6 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_commands_mixin:_t",
                                    Args::new([text("browser.launch_manually")]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_6)
                        },
                        {
                            let mut shown_7 = String::new();
                            shown_7.push_str("     ");
                            shown_7 += &shown(world, &chrome_cmd, ' ', "").await?;
                            Val::from(shown_7)
                        },
                    ]),
                )
                .await?;
            } else {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8.push_str("     ");
                        shown_8 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_commands_mixin:_t",
                                Args::new([text("browser.no_executable")]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_8)
                    }]),
                )
                .await?;
            }
            return Ok(Val::None);
        }
        let mut each_9 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(10)])).await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let _wait = thing_10;
            let found = call(
                world,
                "hermes_cli.cli_commands_mixin:discover_local_cdp_url",
                Args::new([launch_port.clone()]).with("timeout", Val::Float(1.0)),
            )
            .await?;
            if world.is_true(&found).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("   ");
                        shown_11 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_commands_mixin:_t",
                                Args::new([text("browser.launched")])
                                    .with("port", launch_port.clone()),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_11)
                    }]),
                )
                .await?;
                return Ok(found.clone());
            }
            call(world, "time:sleep", Args::new([Val::Float(0.5)])).await?;
        }
        call(
            world,
            "hermes_cli.cli_commands_mixin:_pr",
            Args::new([
                {
                    let mut shown_12 = String::new();
                    shown_12.push_str("   ");
                    shown_12 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.not_responding")])
                                .with("port", launch_port.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_12)
                },
                {
                    let mut shown_13 = String::new();
                    shown_13.push_str("     ");
                    shown_13 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.try_again")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_13)
                },
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_commands_mixin:_browser_connect`
fn browser_connect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cli = locals.take("cli");
        let mut cdp_url = locals.take("cdp_url");
        let normalized = call(
            world,
            "hermes_cli.cli_commands_mixin:_normalize_cdp_url",
            Args::new([cdp_url.clone()]),
        )
        .await?;
        if normalized.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(world, &normalized).await?;
        cdp_url = part_1;
        let port = part_2;
        call(
            world,
            "hermes_cli.cli_commands_mixin:_probe",
            Args::new([
                text("browser.session_lifecycle"),
                text("cleanup_all_browsers"),
                Val::None,
            ]),
        )
        .await?;
        call(world, "builtins:print", Args::default()).await?;
        let is_default = Val::Bool(
            equal(
                world,
                &cdp_url,
                &world
                    .look_up("hermes_cli.cli_commands_mixin:DEFAULT_BROWSER_CDP_URL")
                    .await?,
            )
            .await?,
        );
        let mut found = Val::None;
        if world.is_true(&is_default).await? {
            found = call(
                world,
                "hermes_cli.cli_commands_mixin:discover_local_cdp_url",
                Args::new([port.clone()]).with("timeout", Val::Float(1.0)),
            )
            .await?;
        } else {
            found = if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.cli_commands_mixin:is_browser_debug_ready",
                        Args::new([cdp_url.clone()]).with("timeout", Val::Float(1.0)),
                    )
                    .await?,
                )
                .await?
            {
                cdp_url.clone()
            } else {
                Val::None
            };
        }
        if world.is_true(&found).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_3 = String::new();
                    shown_3.push_str("   ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.already_listening")])
                                .with("url", found.clone()),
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
        } else if world.is_true(&is_default).await? {
            found = call(
                world,
                "hermes_cli.cli_commands_mixin:_launch_default_cdp_browser",
                Args::new([port.clone()]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("   ");
                    shown_4 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.port_unreachable")])
                                .with("port", port.clone())
                                .with("url", cdp_url.clone()),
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
        }
        if !world.is_true(&found).await? {
            return call(
                world,
                "hermes_cli.cli_commands_mixin:_say_block",
                Args::new([call(
                    world,
                    "hermes_cli.cli_commands_mixin:_t",
                    Args::new([text("browser.not_connected")]),
                )
                .await?]),
            )
            .await;
        }
        let new_5 = found.clone();
        put_item(
            world,
            &world.look_up("os:environ").await?,
            &text("BROWSER_CDP_URL"),
            new_5,
        )
        .await?;
        call(
            world,
            "hermes_cli.cli_commands_mixin:_probe",
            Args::new([
                text("browser.session_cdp"),
                text("ensure_cdp_supervisor"),
                Val::None,
                text("default"),
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.cli_commands_mixin:_say_block",
            Args::new([
                call(
                    world,
                    "hermes_cli.cli_commands_mixin:_t",
                    Args::new([text("browser.connected")]),
                )
                .await?,
                {
                    let mut shown_6 = String::new();
                    shown_6.push_str("   ");
                    shown_6 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.endpoint")]).with("url", found.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_6)
                },
            ]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([cli.clone(), text("_pending_input")]),
                )
                .await?,
            )
            .await?
        {
            world.call(&world.get(&cli, "_pending_input").await?, "put", Args::new([call(world, "hermes_cli.cli_commands_mixin:AutomaticPrompt", Args::new([text("[System note: The user invoked /browser connect and connected your browser tools to a Chromium-family dev/debug browser via Chrome DevTools Protocol. Your browser tools (browser_exec, browser_cdp) now control that CDP browser. The command itself is a signal that using browser tools for their current browser-related request is expected; do not wait for separate permission just because CDP is connected. This is typically a Hermes-managed isolated debug profile, not the user's main everyday browser. It is still user-visible and may contain pages, logged-in sessions, or cookies in that debug profile, so avoid destructive actions, closing tabs, or navigating away unless the user's task calls for it.]")])).await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_commands_mixin:_browser_disconnect`
fn browser_disconnect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cli = locals.take("cli");
        if !(world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "os:environ.get",
                            Args::new([text("BROWSER_CDP_URL"), text("")]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.cli_commands_mixin:_say_block",
                Args::new([call(
                    world,
                    "hermes_cli.cli_commands_mixin:_t",
                    Args::new([text("browser.already_default")]),
                )
                .await?]),
            )
            .await;
        }
        call(
            world,
            "os:environ.pop",
            Args::new([text("BROWSER_CDP_URL"), Val::None]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.cli_commands_mixin:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let cleanup_all_browsers = world
                .look_up("browser.session_lifecycle:cleanup_all_browsers")
                .await?;
            let stop_cdp_supervisor = world
                .look_up("browser.session_cdp:stop_cdp_supervisor")
                .await?;
            world
                .call(
                    &stop_cdp_supervisor,
                    "__call__",
                    Args::new([text("default")]),
                )
                .await?;
            world
                .call(&cleanup_all_browsers, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "hermes_cli.cli_commands_mixin:_say_block",
            Args::new([
                call(
                    world,
                    "hermes_cli.cli_commands_mixin:_t",
                    Args::new([text("browser.disconnected")]),
                )
                .await?,
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("   ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.reverted")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                },
            ]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([cli.clone(), text("_pending_input")]),
                )
                .await?,
            )
            .await?
        {
            world.call(&world.get(&cli, "_pending_input").await?, "put", Args::new([call(world, "hermes_cli.cli_commands_mixin:AutomaticPrompt", Args::new([text("[System note: The user has disconnected the browser tools from their live Chromium-family browser. Browser tools are back to default mode (headless local browser or cloud provider).]")])).await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_commands_mixin:_local_engine_lines`
fn local_engine_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let engine = locals.take("engine");
        let [part_1, part_2] = unpack_rest(
            world,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.cli_commands_mixin:_LOCAL_ENGINE_LINES")
                        .await?,
                    "get",
                    Args::new([
                        engine.clone(),
                        item(
                            world,
                            &world
                                .look_up("hermes_cli.cli_commands_mixin:_LOCAL_ENGINE_LINES")
                                .await?,
                            &text("auto"),
                        )
                        .await?,
                    ]),
                )
                .await?,
            1,
        )
        .await?;
        let head = part_1;
        let details = part_2;
        Ok(list({
            let mut all_3 = Vec::new();
            all_3.push(
                call(
                    world,
                    "hermes_cli.cli_commands_mixin:_t",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("browser.");
                        shown_4 += &shown(world, &head, ' ', "").await?;
                        Val::from(shown_4)
                    }]),
                )
                .await?,
            );
            all_3.extend(
                world
                    .items(
                        &world
                            .iterator(&list({
                                let mut all_5 = Vec::new();
                                let mut each_6 = Each::of(world, &details).await?;
                                while let Some(thing_7) = each_6.next(world).await? {
                                    let key = thing_7;
                                    all_5.push({
                                        let mut shown_8 = String::new();
                                        shown_8.push_str("   ");
                                        shown_8 += &shown(
                                            world,
                                            &call(
                                                world,
                                                "hermes_cli.cli_commands_mixin:_t",
                                                Args::new([{
                                                    let mut shown_9 = String::new();
                                                    shown_9.push_str("browser.");
                                                    shown_9 += &shown(world, &key, ' ', "").await?;
                                                    Val::from(shown_9)
                                                }]),
                                            )
                                            .await?,
                                            ' ',
                                            "",
                                        )
                                        .await?;
                                        Val::from(shown_8)
                                    });
                                }
                                all_5
                            }))
                            .await?,
                    )
                    .await?,
            );
            all_3
        }))
    })
}

/// `hermes_cli.cli_commands_mixin:_browser_status`
fn browser_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let current = world
            .call(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("BROWSER_CDP_URL"), text("")]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        call(world, "builtins:print", Args::default()).await?;
        if world.is_true(&current).await? {
            call(
                world,
                "hermes_cli.cli_commands_mixin:_pr",
                Args::new([
                    call(
                        world,
                        "hermes_cli.cli_commands_mixin:_t",
                        Args::new([text("browser.status_connected")]),
                    )
                    .await?,
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("   ");
                        shown_1 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_commands_mixin:_t",
                                Args::new([text("browser.endpoint")]).with("url", current.clone()),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_1)
                    },
                ]),
            )
            .await?;
            call(
                world,
                "hermes_cli.cli_commands_mixin:_print_lightpanda_engine_status",
                Args::default(),
            )
            .await?;
            let mut port = Val::Int(9222);
            let scope_2 = call(
                world,
                "hermes_cli.cli_commands_mixin:suppress",
                Args::new([
                    world.name("builtins:ValueError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                port = call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &item(
                                    world,
                                    &world
                                        .call(
                                            &current,
                                            "rsplit",
                                            Args::new([text(":"), Val::Int(1)]),
                                        )
                                        .await?,
                                    &Val::Int(-1),
                                )
                                .await?,
                                "split",
                                Args::new([text("/")]),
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
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            let mut done_4 = block(async {
                let socket = world.look_up("socket").await?;
                world
                    .call(
                        &world
                            .call(
                                &socket,
                                "create_connection",
                                Args::new([Val::tuple([text("127.0.0.1"), port.clone()])])
                                    .with("timeout", Val::Int(1)),
                            )
                            .await?,
                        "close",
                        Args::default(),
                    )
                    .await?;
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("   ");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_commands_mixin:_t",
                                Args::new([text("browser.status_reachable")]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_4 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_4 = block(async {
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_7 = String::new();
                                shown_7.push_str("   ");
                                shown_7 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.cli_commands_mixin:_t",
                                        Args::new([text("browser.status_unreachable")]),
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
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        } else {
            let provider = call(
                world,
                "hermes_cli.cli_commands_mixin:_probe",
                Args::new([
                    text("browser.session_cloud"),
                    text("get_cloud_provider"),
                    Val::None,
                ]),
            )
            .await?;
            if !provider.is_none() {
                call(
                    world,
                    "builtins:print",
                    Args::new([call(
                        world,
                        "hermes_cli.cli_commands_mixin:_t",
                        Args::new([text("browser.status_cloud")])
                            .with("provider", world.get(&provider, "display_name").await?),
                    )
                    .await?]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.cli_commands_mixin:_print_lightpanda_engine_status",
                    Args::default(),
                )
                .await?;
            } else {
                let engine = call(
                    world,
                    "hermes_cli.cli_commands_mixin:_probe",
                    Args::new([
                        text("browser.session_cloud"),
                        text("get_browser_engine"),
                        text("auto"),
                    ]),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.cli_commands_mixin:_pr",
                    Args::default()
                        .all(
                            &call(
                                world,
                                "hermes_cli.cli_commands_mixin:_local_engine_lines",
                                Args::new([engine.clone()]),
                            )
                            .await?,
                            world,
                        )
                        .await?,
                )
                .await?;
                if equal(world, &engine, &text("lightpanda")).await? {
                    call(
                        world,
                        "hermes_cli.cli_commands_mixin:_print_lightpanda_engine_status",
                        Args::default(),
                    )
                    .await?;
                }
            }
        }
        call(
            world,
            "hermes_cli.cli_commands_mixin:_say_block",
            Args::new([
                {
                    let mut shown_8 = String::new();
                    shown_8.push_str("   ");
                    shown_8 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.status_connect_hint")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_8)
                },
                {
                    let mut shown_9 = String::new();
                    shown_9.push_str("   ");
                    shown_9 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_commands_mixin:_t",
                            Args::new([text("browser.status_disconnect_hint")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_9)
                },
            ]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.cli_commands_mixin:<lambda>:384`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cli = locals.take("cli");
        let rest = locals.take("rest");
        Ok(call(
            world,
            "hermes_cli.cli_commands_mixin:_browser_connect",
            Args::new([cli.clone(), {
                let first_1 = rest.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world
                        .look_up("hermes_cli.cli_commands_mixin:DEFAULT_BROWSER_CDP_URL")
                        .await?
                }
            }]),
        )
        .await?)
    })
}

/// `hermes_cli.cli_commands_mixin:<lambda>:385`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cli = locals.take("cli");
        Ok(call(
            world,
            "hermes_cli.cli_commands_mixin:_browser_disconnect",
            Args::new([cli.clone()]),
        )
        .await?)
    })
}

/// `hermes_cli.cli_commands_mixin:<lambda>:386`
fn lambda_3(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "hermes_cli.cli_commands_mixin:_browser_status",
            Args::default(),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.cli_commands_mixin:_attempt", attempt),
    code!(
        "hermes_cli.cli_commands_mixin:_print_lightpanda_engine_status",
        print_lightpanda_engine_status
    ),
    code!(
        "hermes_cli.cli_commands_mixin:_launch_default_cdp_browser",
        launch_default_cdp_browser
    ),
    code!(
        "hermes_cli.cli_commands_mixin:_browser_connect",
        browser_connect
    ),
    code!(
        "hermes_cli.cli_commands_mixin:_browser_disconnect",
        browser_disconnect
    ),
    code!(
        "hermes_cli.cli_commands_mixin:_local_engine_lines",
        local_engine_lines
    ),
    code!(
        "hermes_cli.cli_commands_mixin:_browser_status",
        browser_status
    ),
    code!("hermes_cli.cli_commands_mixin:<lambda>:384", lambda),
    code!("hermes_cli.cli_commands_mixin:<lambda>:385", lambda_2),
    code!("hermes_cli.cli_commands_mixin:<lambda>:386", lambda_3),
];
