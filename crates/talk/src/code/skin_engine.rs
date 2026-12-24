//! `hermes_cli.skin_engine` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.skin_engine:SkinConfig.get_color`
fn skin_config_get_color(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let fallback = locals.take("fallback");
        world
            .call(
                &world.get(&this, "colors").await?,
                "get",
                Args::new([key.clone(), fallback.clone()]),
            )
            .await
    })
}

/// `hermes_cli.skin_engine:SkinConfig.get_branding`
fn skin_config_get_branding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let fallback = locals.take("fallback");
        world
            .call(
                &world.get(&this, "branding").await?,
                "get",
                Args::new([key.clone(), fallback.clone()]),
            )
            .await
    })
}

/// `hermes_cli.skin_engine:SkinConfig.get_spinner_wings`
fn skin_config_get_spinner_wings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&this, "spinner").await?,
                        "get",
                        Args::new([text("wings"), list(vec![])]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pair = thing_3;
                if !(world
                    .is_instance(
                        &pair,
                        &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
                    )
                    .await?
                    && (equal(
                        world,
                        &call(world, "builtins:len", Args::new([pair.clone()])).await?,
                        &Val::Int(2),
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(Val::tuple([
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &pair, &Val::Int(0)).await?]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &pair, &Val::Int(1)).await?]),
                    )
                    .await?,
                ]));
            }
            all_1
        }))
    })
}

/// `hermes_cli.skin_engine:_branding`
fn branding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let who = locals.take("who");
        let symbol = locals.take("symbol");
        let goodbye = locals.take("goodbye");
        let prompt = locals.take("prompt");
        let help_header = locals.take("help_header");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("agent_name"), {
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &who, ' ', "").await?;
                shown_2.push_str(" Agent");
                Val::from(shown_2)
            });
            new_1.put(text("welcome"), {
                let mut shown_3 = String::new();
                shown_3.push_str("Welcome to ");
                shown_3 += &shown(world, &who, ' ', "").await?;
                shown_3.push_str(" Agent! Type your message or /help for commands.");
                Val::from(shown_3)
            });
            new_1.put(text("goodbye"), goodbye.clone());
            new_1.put(text("response_label"), {
                let mut shown_4 = String::new();
                shown_4.push_str(" ");
                shown_4 += &shown(world, &symbol, ' ', "").await?;
                shown_4.push_str(" ");
                shown_4 += &shown(world, &who, ' ', "").await?;
                shown_4.push_str(" ");
                Val::from(shown_4)
            });
            new_1.put(text("prompt_symbol"), {
                let first_5 = prompt.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    symbol.clone()
                }
            });
            new_1.put(text("help_header"), {
                let first_7 = help_header.clone();
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str("(");
                        shown_6 += &shown(world, &symbol, ' ', "").await?;
                        shown_6.push_str(") Available Commands");
                        Val::from(shown_6)
                    }
                }
            });
            new_1.done()
        })
    })
}

/// `hermes_cli.skin_engine:_wings`
fn wings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let glyphs = locals.take("glyphs");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &glyphs).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let g = thing_3;
                all_1.push(list(vec![
                    {
                        let mut shown_4 = String::new();
                        shown_4.push_str("⟪");
                        shown_4 += &shown(
                            world,
                            &if world
                                .is_instance(&g, &world.name("builtins:tuple")?)
                                .await?
                            {
                                item(world, &g, &Val::Int(0)).await?
                            } else {
                                g.clone()
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    },
                    {
                        let mut shown_5 = String::new();
                        shown_5 += &shown(
                            world,
                            &if world
                                .is_instance(&g, &world.name("builtins:tuple")?)
                                .await?
                            {
                                item(world, &g, &Val::Int(1)).await?
                            } else {
                                g.clone()
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str("⟫");
                        Val::from(shown_5)
                    },
                ]));
            }
            all_1
        }))
    })
}

/// `hermes_cli.skin_engine:list_skins`
fn list_skins(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.skin_engine:_BUILTIN_SKINS")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let name = part_4;
                let data_2 = part_5;
                all_1.push({
                    let new_6 = NewDict::default();
                    new_6.put(text("name"), name.clone());
                    new_6.put(
                        text("description"),
                        world
                            .call(&data_2, "get", Args::new([text("description"), text("")]))
                            .await?,
                    );
                    new_6.put(text("source"), text("builtin"));
                    new_6.done()
                });
            }
            all_1
        });
        let skins_path = call(world, "hermes_cli.skin_engine:_skins_dir", Args::default()).await?;
        let mut each_7 = Each::of(
            world,
            &if world
                .is_true(&world.call(&skins_path, "is_dir", Args::default()).await?)
                .await?
            {
                call(
                    world,
                    "builtins:sorted",
                    Args::new([world
                        .call(&skins_path, "glob", Args::new([text("*.yaml")]))
                        .await?]),
                )
                .await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_8) = each_7.next(world).await? {
            let f = thing_8;
            let data = call(
                world,
                "hermes_cli.skin_engine:_load_skin_from_yaml",
                Args::new([f.clone()]),
            )
            .await?;
            if world.is_true(&data).await?
                && !({
                    let mut found_10 = false;
                    let mut each_12 = Each::of(world, &result).await?;
                    'search_11: while let Some(thing_13) = each_12.next(world).await? {
                        let s = thing_13;
                        if (equal(
                            world,
                            &item(world, &s, &text("name")).await?,
                            &world
                                .call(
                                    &data,
                                    "get",
                                    Args::new([text("name"), world.get(&f, "stem").await?]),
                                )
                                .await?,
                        )
                        .await?)
                        {
                            found_10 = true;
                            break 'search_11;
                        }
                    }
                    found_10
                })
            {
                world
                    .call(
                        &result,
                        "append",
                        Args::new([{
                            let new_9 = NewDict::default();
                            new_9.put(
                                text("name"),
                                world
                                    .call(
                                        &data,
                                        "get",
                                        Args::new([text("name"), world.get(&f, "stem").await?]),
                                    )
                                    .await?,
                            );
                            new_9.put(
                                text("description"),
                                world
                                    .call(&data, "get", Args::new([text("description"), text("")]))
                                    .await?,
                            );
                            new_9.put(text("source"), text("user"));
                            new_9.done()
                        }]),
                    )
                    .await?;
            }
        }
        Ok(result.clone())
    })
}

/// `hermes_cli.skin_engine:_active_branding`
fn active_branding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let fallback = locals.take("fallback");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.skin_engine:get_active_skin",
                            Args::default(),
                        )
                        .await?,
                        "get_branding",
                        Args::new([key.clone(), fallback.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(fallback.clone()));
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

/// `hermes_cli.skin_engine:get_active_prompt_symbol`
fn get_active_prompt_symbol(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fallback = locals.take("fallback");
        let cleaned = world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "hermes_cli.skin_engine:_active_branding",
                        Args::new([text("prompt_symbol"), fallback.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        fallback.clone()
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        Ok({
            let mut shown_2 = String::new();
            shown_2 += &shown(
                world,
                &{
                    let first_3 = cleaned.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        world.call(&fallback, "strip", Args::default()).await?
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_2.push_str(" ");
            Val::from(shown_2)
        })
    })
}

/// `hermes_cli.skin_engine:get_active_help_header`
fn get_active_help_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fallback = locals.take("fallback");
        call(
            world,
            "hermes_cli.skin_engine:_active_branding",
            Args::new([text("help_header"), fallback.clone()]),
        )
        .await
    })
}

/// `hermes_cli.skin_engine:get_active_goodbye`
fn get_active_goodbye(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fallback = locals.take("fallback");
        call(
            world,
            "hermes_cli.skin_engine:_active_branding",
            Args::new([text("goodbye"), fallback.clone()]),
        )
        .await
    })
}

/// `hermes_cli.skin_engine:get_prompt_toolkit_style_overrides`
fn get_prompt_toolkit_style_overrides(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut skin = Val::None;
        let mut done_1 = block(async {
            skin = call(
                world,
                "hermes_cli.skin_engine:get_active_skin",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let palette = NewDict::default().done();
        let mut each_3 = Each::of(
            world,
            &world
                .look_up("hermes_cli.skin_engine:_STYLE_PALETTE")
                .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
            let name = part_5;
            let key = part_6;
            let fallback = part_7;
            put_item(
                world,
                &palette,
                &name,
                world
                    .call(
                        &skin,
                        "get_color",
                        Args::new([
                            key.clone(),
                            if world
                                .is_true(
                                    &world
                                        .call(&fallback, "startswith", Args::new([text("@")]))
                                        .await?,
                                )
                                .await?
                            {
                                item(
                                    world,
                                    &palette,
                                    &item(
                                        world,
                                        &fallback,
                                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                                    )
                                    .await?,
                                )
                                .await?
                            } else {
                                fallback.clone()
                            },
                        ]),
                    )
                    .await?,
            )
            .await?;
        }
        put_item(
            world,
            &palette,
            &text("badge_bg"),
            world
                .call(
                    &world.get(&skin, "colors").await?,
                    "get",
                    Args::new([
                        text("status_bar_strong"),
                        world
                            .call(
                                &world.get(&skin, "colors").await?,
                                "get",
                                Args::new([text("banner_title"), text("#FFD700")]),
                            )
                            .await?,
                    ]),
                )
                .await?,
        )
        .await?;
        put_item(
            world,
            &palette,
            &text("badge_fg"),
            world
                .call(
                    &world.get(&skin, "colors").await?,
                    "get",
                    Args::new([text("status_bar_bg"), text("#1a1a2e")]),
                )
                .await?,
        )
        .await?;
        Ok({
            let new_8 = NewDict::default();
            let mut each_9 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.skin_engine:_STYLE_TEMPLATES")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_10) = each_9.next(world).await? {
                let [part_11, part_12] = unpack(world, &thing_10).await?;
                let cls = part_11;
                let tpl = part_12;
                new_8.put(
                    cls.clone(),
                    world
                        .call(
                            &tpl,
                            "format",
                            Args::default().all_named(&palette, world).await?,
                        )
                        .await?,
                );
            }
            new_8.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.skin_engine:SkinConfig.get_color",
        skin_config_get_color
    ),
    code!(
        "hermes_cli.skin_engine:SkinConfig.get_branding",
        skin_config_get_branding
    ),
    code!(
        "hermes_cli.skin_engine:SkinConfig.get_spinner_wings",
        skin_config_get_spinner_wings
    ),
    code!("hermes_cli.skin_engine:_branding", branding),
    code!("hermes_cli.skin_engine:_wings", wings),
    code!("hermes_cli.skin_engine:list_skins", list_skins),
    code!("hermes_cli.skin_engine:_active_branding", active_branding),
    code!(
        "hermes_cli.skin_engine:get_active_prompt_symbol",
        get_active_prompt_symbol
    ),
    code!(
        "hermes_cli.skin_engine:get_active_help_header",
        get_active_help_header
    ),
    code!(
        "hermes_cli.skin_engine:get_active_goodbye",
        get_active_goodbye
    ),
    code!(
        "hermes_cli.skin_engine:get_prompt_toolkit_style_overrides",
        get_prompt_toolkit_style_overrides
    ),
];
