//! `hermes_cli.cli_info_lines` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.cli_info_lines:_box`
fn box_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let title = locals.take("title");
        let width = locals.take("width");
        let pad = op(
            world,
            Op::Sub,
            &width,
            &call(world, "builtins:len", Args::new([title.clone()])).await?,
        )
        .await?;
        Ok(list(vec![
            op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &text("+"),
                    &op(world, Op::Mul, &text("-"), &width).await?,
                )
                .await?,
                &text("+"),
            )
            .await?,
            op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &op(
                            world,
                            Op::Add,
                            &text("|"),
                            &op(
                                world,
                                Op::Mul,
                                &text(" "),
                                &op(world, Op::Floor, &pad, &Val::Int(2)).await?,
                            )
                            .await?,
                        )
                        .await?,
                        &title,
                    )
                    .await?,
                    &op(
                        world,
                        Op::Mul,
                        &text(" "),
                        &op(
                            world,
                            Op::Sub,
                            &pad,
                            &op(world, Op::Floor, &pad, &Val::Int(2)).await?,
                        )
                        .await?,
                    )
                    .await?,
                )
                .await?,
                &text("|"),
            )
            .await?,
            op(
                world,
                Op::Add,
                &op(
                    world,
                    Op::Add,
                    &text("+"),
                    &op(world, Op::Mul, &text("-"), &width).await?,
                )
                .await?,
                &text("+"),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.cli_info_lines:toolsets_lines`
fn toolsets_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let enabled = locals.take("enabled");
        let get_all_toolsets = world.look_up("tools.toolsets:get_all_toolsets").await?;
        let get_toolset_info = world.look_up("tools.toolsets:get_toolset_info").await?;
        let out = list({
            let mut all_1 = Vec::new();
            all_1.push(text(""));
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "hermes_cli.cli_info_lines:_box",
                            Args::new([
                                call(
                                    world,
                                    "hermes_cli.cli_info_lines:t",
                                    Args::new([text("cli.toolsets.header")]),
                                )
                                .await?,
                                Val::Int(58),
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.push(text(""));
            all_1
        });
        let mut marker = Val::None;
        let mut each_2 = Each::of(
            world,
            &call(
                world,
                "builtins:sorted",
                Args::new([world
                    .call(&get_all_toolsets, "__call__", Args::default())
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let name = thing_3;
            let info = world
                .call(&get_toolset_info, "__call__", Args::new([name.clone()]))
                .await?;
            if world.is_true(&info).await? {
                marker = if world.is_true(&enabled).await?
                    && (contains(world, &enabled, &name).await?)
                {
                    text("(*)")
                } else {
                    text("   ")
                };
                world
                    .call(
                        &out,
                        "append",
                        Args::new([{
                            let mut shown_4 = String::new();
                            shown_4.push_str("  ");
                            shown_4 += &shown(world, &marker, ' ', "").await?;
                            shown_4.push_str(" ");
                            shown_4 += &shown(world, &name, ' ', "<18").await?;
                            shown_4.push_str(" [");
                            shown_4 += &shown(
                                world,
                                &item(world, &info, &text("tool_count")).await?,
                                ' ',
                                ">2",
                            )
                            .await?;
                            shown_4.push_str(" tools] - ");
                            shown_4 += &shown(
                                world,
                                &item(world, &info, &text("description")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_4)
                        }]),
                    )
                    .await?;
            }
        }
        Ok(list({
            let mut all_5 = Vec::new();
            all_5.extend(world.items(&out).await?);
            all_5.push(text(""));
            all_5.push({
                let mut shown_6 = String::new();
                shown_6.push_str("  ");
                shown_6 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.cli_info_lines:t",
                        Args::new([text("cli.toolsets.currently_enabled_legend")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_6)
            });
            all_5.push(text(""));
            all_5.push({
                let mut shown_7 = String::new();
                shown_7.push_str("  ");
                shown_7 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.cli_info_lines:t",
                        Args::new([text("cli.toolsets.tip_enable_all")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_7)
            });
            all_5.push({
                let mut shown_8 = String::new();
                shown_8.push_str("  ");
                shown_8 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.cli_info_lines:t",
                        Args::new([text("cli.toolsets.example")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_8)
            });
            all_5.push(text(""));
            all_5
        }))
    })
}

/// `hermes_cli.cli_info_lines:platforms_lines`
fn platforms_lines(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display_hermes_home = world
            .look_up("hermes_constants:display_hermes_home")
            .await?;
        let load_gateway_config = world.look_up("gateway.config:load_gateway_config").await?;
        let platform = world.look_up("gateway.config:Platform").await?;
        let mut out = list({
            let mut all_1 = Vec::new();
            all_1.push(text(""));
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "hermes_cli.cli_info_lines:_box",
                            Args::new([
                                call(
                                    world,
                                    "hermes_cli.cli_info_lines:t",
                                    Args::new([text("cli.gateway_status.header")]),
                                )
                                .await?,
                                Val::Int(60),
                            ]),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.push(text(""));
            all_1
        });
        let config_file = {
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &world
                    .call(&display_hermes_home, "__call__", Args::default())
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("/config.yaml");
            Val::from(shown_2)
        };
        let mut done_3 = block(async {
            let config = world
                .call(&load_gateway_config, "__call__", Args::default())
                .await?;
            out = change(
                world,
                Op::Add,
                &out,
                &list(vec![
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("  ");
                        shown_4 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_info_lines:t",
                                Args::new([text("cli.gateway_status.platform_config_header")]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    },
                    op(
                        world,
                        Op::Add,
                        &text("  "),
                        &op(world, Op::Mul, &text("-"), &Val::Int(55)).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
            let platform_status = {
                let new_5 = NewDict::default();
                new_5.put(
                    world.get(&platform, "TELEGRAM").await?,
                    Val::tuple([text("Telegram"), text("TELEGRAM_BOT_TOKEN")]),
                );
                new_5.put(
                    world.get(&platform, "DISCORD").await?,
                    Val::tuple([text("Discord"), text("DISCORD_BOT_TOKEN")]),
                );
                new_5.put(
                    world.get(&platform, "SLACK").await?,
                    Val::tuple([text("Slack"), text("SLACK_BOT_TOKEN")]),
                );
                new_5.put(
                    world.get(&platform, "WHATSAPP").await?,
                    Val::tuple([text("WhatsApp"), text("WHATSAPP_ENABLED")]),
                );
                new_5.done()
            };
            let mut home = Val::None;
            let mut home_str = Val::None;
            let mut each_6 = Each::of(
                world,
                &world
                    .call(&platform_status, "items", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let platform_2 = part_8;
                let [part_10, part_11] = unpack(world, &part_9).await?;
                let name = part_10;
                let env_var = part_11;
                let pconfig = world
                    .call(
                        &world.get(&config, "platforms").await?,
                        "get",
                        Args::new([platform_2.clone()]),
                    )
                    .await?;
                if world.is_true(&pconfig).await?
                    && world
                        .is_true(&world.get(&pconfig, "enabled").await?)
                        .await?
                {
                    home = world
                        .call(&config, "get_home_channel", Args::new([platform_2.clone()]))
                        .await?;
                    home_str = if world.is_true(&home).await? {
                        {
                            let mut shown_12 = String::new();
                            shown_12.push_str(" → ");
                            shown_12 +=
                                &shown(world, &world.get(&home, "name").await?, ' ', "").await?;
                            Val::from(shown_12)
                        }
                    } else {
                        text("")
                    };
                    world
                        .call(
                            &out,
                            "append",
                            Args::new([{
                                let mut shown_13 = String::new();
                                shown_13.push_str("    ✓ ");
                                shown_13 += &shown(world, &name, ' ', "<12").await?;
                                shown_13.push_str(" ");
                                shown_13 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.cli_info_lines:t",
                                        Args::new([text("cli.gateway_status.enabled")]),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_13 += &shown(world, &home_str, ' ', "").await?;
                                Val::from(shown_13)
                            }]),
                        )
                        .await?;
                } else {
                    world
                        .call(
                            &out,
                            "append",
                            Args::new([{
                                let mut shown_14 = String::new();
                                shown_14.push_str("    ○ ");
                                shown_14 += &shown(world, &name, ' ', "<12").await?;
                                shown_14.push_str(" ");
                                shown_14 += &shown(
                                    world,
                                    &call(
                                        world,
                                        "hermes_cli.cli_info_lines:t",
                                        Args::new([text("cli.gateway_status.not_configured")])
                                            .with("env_var", env_var.clone()),
                                    )
                                    .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_14)
                            }]),
                        )
                        .await?;
                }
            }
            return Ok(Flow::Return(list({
                let mut all_15 = Vec::new();
                all_15.extend(world.items(&out).await?);
                all_15.push(text(""));
                all_15.push({
                    let mut shown_16 = String::new();
                    shown_16.push_str("  ");
                    shown_16 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_info_lines:t",
                            Args::new([text("cli.gateway_status.conversations_persist")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_16)
                });
                all_15.push(text(""));
                all_15.push({
                    let mut shown_17 = String::new();
                    shown_17.push_str("  ");
                    shown_17 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_info_lines:t",
                            Args::new([text("cli.gateway_status.to_start")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_17)
                });
                all_15.push(text("    python cli.py --gateway"));
                all_15.push(text(""));
                all_15.push({
                    let mut shown_18 = String::new();
                    shown_18.push_str("  ");
                    shown_18 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_info_lines:t",
                            Args::new([text("cli.gateway_status.config_file")])
                                .with("path", config_file.clone()),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_18)
                });
                all_15.push(text(""));
                all_15
            })));
        })
        .await;
        if let Err(error_19) = &done_3 {
            let error_19 = error_19.clone();
            if takes(world, &error_19, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_19.clone());
                done_3 = block(async {
                    return Ok(Flow::Return(list({
                        let mut all_20 = Vec::new();
                        all_20.extend(world.items(&out).await?);
                        all_20.push({
                            let mut shown_21 = String::new();
                            shown_21.push_str("  ");
                            shown_21 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_info_lines:t",
                                    Args::new([text("cli.gateway_status.load_error")]).with(
                                        "error",
                                        call(world, "builtins:str", Args::new([e.clone()])).await?,
                                    ),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_21)
                        });
                        all_20.push(text(""));
                        all_20.push({
                            let mut shown_22 = String::new();
                            shown_22.push_str("  ");
                            shown_22 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_info_lines:t",
                                    Args::new([text("cli.gateway_status.to_configure")]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_22)
                        });
                        all_20.push({
                            let mut shown_23 = String::new();
                            shown_23.push_str("    ");
                            shown_23 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_info_lines:t",
                                    Args::new([text("cli.gateway_status.step_env_vars")]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_23)
                        });
                        all_20.push(text("       TELEGRAM_BOT_TOKEN=your_token"));
                        all_20.push(text("       DISCORD_BOT_TOKEN=your_token"));
                        all_20.push({
                            let mut shown_24 = String::new();
                            shown_24.push_str("    ");
                            shown_24 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_info_lines:t",
                                    Args::new([text("cli.gateway_status.step_config")])
                                        .with("path", config_file.clone()),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_24)
                        });
                        all_20.push(text(""));
                        all_20
                    })));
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

pub(super) static NAMES: Names = &[
    code!("hermes_cli.cli_info_lines:_box", box_),
    code!("hermes_cli.cli_info_lines:toolsets_lines", toolsets_lines),
    code!("hermes_cli.cli_info_lines:platforms_lines", platforms_lines),
];
