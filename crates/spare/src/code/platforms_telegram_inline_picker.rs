//! `plugins.platforms.telegram.inline_picker` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.telegram.inline_picker:collect_inline_catalog`
fn collect_inline_catalog(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let catalog = Shared::of(list(vec![]));
        let seen = Shared::of(call(world, "builtins:set", Args::default()).await?);
        let add = world.closure(
            "plugins.platforms.telegram.inline_picker:collect_inline_catalog.<locals>._add",
            &[],
            collect_inline_catalog_add,
            vec![
                Param {
                    name: "name",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "desc",
                    kind: "",
                    default: None,
                },
            ],
            &[("catalog", &catalog), ("seen", &seen)],
        );
        let mut collect_gateway_skill_entries = Val::None;
        let mut sanitize_telegram_name = Val::None;
        let mut telegram_bot_commands = Val::None;
        let mut done_1 = block(async {
            collect_gateway_skill_entries = world
                .look_up("hermes_cli.commands_platforms:_collect_gateway_skill_entries")
                .await?;
            sanitize_telegram_name = world
                .look_up("hermes_cli.commands_platforms:_sanitize_telegram_name")
                .await?;
            telegram_bot_commands = world
                .look_up("hermes_cli.commands_platforms:telegram_bot_commands")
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
                                .look_up("plugins.platforms.telegram.inline_picker:logger")
                                .await?,
                            "debug",
                            Args::new([text("inline picker: commands registry unavailable")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(catalog.get()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            let mut each_4 = Each::of(
                world,
                &world
                    .call(&telegram_bot_commands, "__call__", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let name = part_6;
                let desc = part_7;
                world
                    .call(&add, "__call__", Args::new([name.clone(), desc.clone()]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.inline_picker:logger")
                                .await?,
                            "debug",
                            Args::new([text("inline picker: core command collection failed")])
                                .with("exc_info", error_8.clone()),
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
        let mut done_9 = block(async {
            let [part_10, part_11] = unpack(
                world,
                &world
                    .call(
                        &collect_gateway_skill_entries,
                        "__call__",
                        Args::default()
                            .with("platform", text("telegram"))
                            .with("max_slots", Val::None)
                            .with(
                                "reserved_names",
                                call(world, "builtins:set", Args::new([seen.get()])).await?,
                            )
                            .with("desc_limit", Val::Int(100))
                            .with("sanitize_name", sanitize_telegram_name.clone()),
                    )
                    .await?,
            )
            .await?;
            let entries = part_10;
            let _hidden = part_11;
            let mut each_12 = Each::of(world, &entries).await?;
            while let Some(thing_13) = each_12.next(world).await? {
                let entry = thing_13;
                world
                    .call(
                        &add,
                        "__call__",
                        Args::new([
                            item(world, &entry, &Val::Int(0)).await?,
                            item(world, &entry, &Val::Int(1)).await?,
                        ]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_9 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                done_9 = block(async {
                    world
                        .call(
                            &world
                                .look_up("plugins.platforms.telegram.inline_picker:logger")
                                .await?,
                            "debug",
                            Args::new([text("inline picker: skill/plugin collection failed")])
                                .with("exc_info", error_14.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_9? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(catalog.get())
    })
}

/// `plugins.platforms.telegram.inline_picker:collect_inline_catalog.<locals>._add`
fn collect_inline_catalog_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let desc = locals.take("desc");
        let catalog = locals.shared("catalog");
        let seen = locals.shared("seen");
        if world.is_true(&name).await? && (!contains(world, &seen.get(), &name).await?) {
            world
                .call(&seen.get(), "add", Args::new([name.clone()]))
                .await?;
            world
                .call(
                    &catalog.get(),
                    "append",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("name"), name.clone());
                        new_1.put(text("description"), {
                            let first_2 = desc.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        });
                        new_1.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `plugins.platforms.telegram.inline_picker:build_inline_results`
fn build_inline_results(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let query = locals.take("query");
        let offset = locals.take("offset");
        let page_size = locals.take("page_size");
        let parts = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = query.clone();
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
                "split",
                Args::new([Val::None, Val::Int(1)]),
            )
            .await?;
        let term = if world.is_true(&parts).await? {
            item(world, &parts, &Val::Int(0)).await?
        } else {
            text("")
        };
        let args_ = if ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &item(world, &parts, &Val::Int(1)).await?,
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        let matches = call(
            world,
            "plugins.platforms.telegram.inline_picker:filter_catalog",
            Args::new([
                call(
                    world,
                    "plugins.platforms.telegram.inline_picker:collect_inline_catalog",
                    Args::default(),
                )
                .await?,
                term.clone(),
            ]),
        )
        .await?;
        let mut start = Val::None;
        let mut done_2 = block(async {
            start = if world.is_true(&offset).await? {
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        call(world, "builtins:int", Args::new([offset.clone()])).await?,
                    ]),
                )
                .await?
            } else {
                Val::Int(0)
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_2 = block(async {
                    start = Val::Int(0);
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
        let next_offset = if ordered(
            world,
            &call(world, "builtins:len", Args::new([matches.clone()])).await?,
            &op(world, Op::Add, &start, &page_size).await?,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            call(
                world,
                "builtins:str",
                Args::new([op(world, Op::Add, &start, &page_size).await?]),
            )
            .await?
        } else {
            text("")
        };
        let results = list(vec![]);
        let mut each_4 = Each::of(
            world,
            &item(
                world,
                &matches,
                &slice(
                    world,
                    start.clone(),
                    op(world, Op::Add, &start, &page_size).await?,
                    Val::None,
                )
                .await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let item_ = thing_5;
            let message_text = op(
                world,
                Op::Add,
                &{
                    let mut shown_6 = String::new();
                    shown_6.push_str("/");
                    shown_6 +=
                        &shown(world, &item(world, &item_, &text("name")).await?, ' ', "").await?;
                    Val::from(shown_6)
                },
                &if world.is_true(&args_).await? {
                    {
                        let mut shown_7 = String::new();
                        shown_7.push_str(" ");
                        shown_7 += &shown(world, &args_, ' ', "").await?;
                        Val::from(shown_7)
                    }
                } else {
                    text("")
                },
            )
            .await?;
            world
                .call(
                    &results,
                    "append",
                    Args::new([{
                        let new_8 = NewDict::default();
                        new_8.put(
                            text("id"),
                            item(
                                world,
                                &{
                                    let mut shown_9 = String::new();
                                    shown_9 += &shown(world, &start, ' ', "").await?;
                                    shown_9.push_str(":");
                                    shown_9 += &shown(
                                        world,
                                        &item(world, &item_, &text("name")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    Val::from(shown_9)
                                },
                                &slice(world, Val::None, Val::Int(64), Val::None).await?,
                            )
                            .await?,
                        );
                        new_8.put(text("title"), {
                            let mut shown_10 = String::new();
                            shown_10.push_str("/");
                            shown_10 +=
                                &shown(world, &item(world, &item_, &text("name")).await?, ' ', "")
                                    .await?;
                            Val::from(shown_10)
                        });
                        new_8.put(
                            text("description"),
                            item(
                                world,
                                &{
                                    let first_11 = world
                                        .call(&item_, "get", Args::new([text("description")]))
                                        .await?;
                                    if world.is_true(&first_11).await? {
                                        first_11
                                    } else {
                                        text("")
                                    }
                                },
                                &slice(world, Val::None, Val::Int(100), Val::None).await?,
                            )
                            .await?,
                        );
                        new_8.put(
                            text("message_text"),
                            item(
                                world,
                                &message_text,
                                &slice(world, Val::None, Val::Int(4096), Val::None).await?,
                            )
                            .await?,
                        );
                        new_8.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::tuple([results.clone(), next_offset.clone()]))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "plugins.platforms.telegram.inline_picker:collect_inline_catalog",
        collect_inline_catalog
    ),
    code!(
        "plugins.platforms.telegram.inline_picker:build_inline_results",
        build_inline_results
    ),
];
