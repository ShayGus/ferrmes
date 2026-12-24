//! `hermes_cli.status_report` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.status_report:timestamp_or`
fn timestamp_or(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let default = locals.take("default");
        if !world.is_true(&value).await? {
            return Ok(default.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.look_up("hermes_cli.status_report:datetime").await?,
                        "fromtimestamp",
                        Args::new([
                            call(world, "builtins:float", Args::new([value.clone()])).await?
                        ]),
                    )
                    .await?,
            ));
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
                    world.name("builtins:OverflowError")?,
                    world.name("builtins:OSError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(default.clone()));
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

/// `hermes_cli.status_report:session_timestamps`
fn session_timestamps(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let meta = locals.take("meta");
        let created_fallback = locals.take("created_fallback");
        let created = {
            let first_1 = call(
                world,
                "hermes_cli.status_report:timestamp_or",
                Args::new([
                    world
                        .call(&meta, "get", Args::new([text("started_at")]))
                        .await?,
                    created_fallback.clone(),
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world.look_up("hermes_cli.status_report:datetime").await?,
                        "now",
                        Args::default(),
                    )
                    .await?
            }
        };
        let updated = {
            let mut found_2 = None;
            let mut each_4 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(
                            world,
                            &world
                                .look_up("hermes_cli.status_report:_LAST_ACTIVITY_FIELDS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let f = thing_8;
                            all_6.push(
                                call(
                                    world,
                                    "hermes_cli.status_report:timestamp_or",
                                    Args::new([
                                        world.call(&meta, "get", Args::new([f.clone()])).await?,
                                        Val::None,
                                    ]),
                                )
                                .await?,
                            );
                        }
                        all_6
                    }))
                    .await?,
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let stamp = thing_5;
                if !world.is_true(&stamp).await? {
                    continue;
                }
                found_2 = Some(stamp.clone());
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => created.clone(),
            }
        };
        Ok(Val::tuple([created.clone(), updated.clone()]))
    })
}

/// `hermes_cli.status_report:build_status_fields`
fn build_status_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        let agent = locals.take("agent");
        let mut meta = locals.take("meta");
        let title = locals.take("title");
        let model = locals.take("model");
        let provider = locals.take("provider");
        let mut created = locals.take("created");
        let mut last_activity = locals.take("last_activity");
        let created_fallback = locals.take("created_fallback");
        let mut tokens = locals.take("tokens");
        let agent_running = locals.take("agent_running");
        let home = locals.take("home");
        let display_hermes_home = world
            .look_up("hermes_constants:display_hermes_home")
            .await?;
        meta = {
            let first_1 = meta.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        if created.is_none() || last_activity.is_none() {
            let [part_2, part_3] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.status_report:session_timestamps",
                    Args::new([meta.clone(), created_fallback.clone()]),
                )
                .await?,
            )
            .await?;
            let row_created = part_2;
            let row_updated = part_3;
            created = {
                let first_4 = created.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    row_created.clone()
                }
            };
            last_activity = {
                let first_5 = last_activity.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    row_updated.clone()
                }
            };
        }
        if tokens.is_none() {
            tokens = {
                let first_6 = call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("session_total_tokens"), Val::Int(0)]),
                )
                .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    Val::Int(0)
                }
            };
        }
        let row_title = if title.is_none() {
            world.call(&meta, "get", Args::new([text("title")])).await?
        } else {
            title.clone()
        };
        Ok({
            let new_7 = NewDict::default();
            new_7.put(
                text("session_id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_8 = session_id.clone();
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            );
            new_7.put(
                text("path"),
                world
                    .call(
                        &display_hermes_home,
                        "__call__",
                        Args::new([if world.is_true(&home).await? {
                            call(
                                world,
                                "hermes_cli.status_report:Path",
                                Args::new([home.clone()]),
                            )
                            .await?
                        } else {
                            Val::None
                        }]),
                    )
                    .await?,
            );
            new_7.put(
                text("title"),
                world
                    .call(
                        &{
                            let first_9 = row_title.clone();
                            if world.is_true(&first_9).await? {
                                first_9
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
            );
            new_7.put(text("model"), {
                let first_11 = call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("model"), Val::None]),
                )
                .await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    {
                        let first_10 = model.clone();
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            text("")
                        }
                    }
                }
            });
            new_7.put(text("provider"), {
                let first_13 = call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("provider"), Val::None]),
                )
                .await?;
                if world.is_true(&first_13).await? {
                    first_13
                } else {
                    {
                        let first_12 = provider.clone();
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            text("")
                        }
                    }
                }
            });
            new_7.put(
                text("created"),
                world
                    .call(
                        &created,
                        "strftime",
                        Args::new([world
                            .look_up("hermes_cli.status_report:STATUS_STAMP")
                            .await?]),
                    )
                    .await?,
            );
            new_7.put(
                text("last_activity"),
                world
                    .call(
                        &last_activity,
                        "strftime",
                        Args::new([world
                            .look_up("hermes_cli.status_report:STATUS_STAMP")
                            .await?]),
                    )
                    .await?,
            );
            new_7.put(text("tokens"), {
                let mut shown_14 = String::new();
                shown_14 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:int",
                        Args::new([{
                            let first_15 = tokens.clone();
                            if world.is_true(&first_15).await? {
                                first_15
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?,
                    ' ',
                    ",",
                )
                .await?;
                Val::from(shown_14)
            });
            new_7.put(
                text("agent_running"),
                call(world, "builtins:bool", Args::new([agent_running.clone()])).await?,
            );
            new_7.done()
        })
    })
}

/// `hermes_cli.status_report:account_usage_status_lines`
fn account_usage_status_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let account_limit_lines = world
            .look_up("agent.account_usage:account_limit_lines")
            .await?;
        let declared_account_usage_policy = world
            .look_up("agent.account_usage:declared_account_usage_policy")
            .await?;
        let policy = world
            .call(
                &declared_account_usage_policy,
                "__call__",
                Args::new([provider.clone()]),
            )
            .await?;
        if !world.is_true(&policy).await?
            || !(world
                .is_true(&item(world, &policy, &text("show_in_status")).await?)
                .await?)
        {
            return Ok(list(vec![]));
        }
        let lines = world
            .call(
                &account_limit_lines,
                "__call__",
                Args::new([provider.clone()]),
            )
            .await?;
        Ok(if world.is_true(&lines).await? {
            list({
                let mut all_1 = Vec::new();
                all_1.push(text(""));
                all_1.extend(world.items(&lines).await?);
                all_1
            })
        } else {
            list(vec![])
        })
    })
}

/// `hermes_cli.status_report:status_sections`
fn status_sections(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        op(
            world,
            Op::Add,
            &call(
                world,
                "hermes_cli.status_report:account_usage_status_lines",
                Args::new([provider.clone()]),
            )
            .await?,
            &call(
                world,
                "hermes_cli.status_report:egress_status_lines",
                Args::default(),
            )
            .await?,
        )
        .await
    })
}

/// `hermes_cli.status_report:egress_status_lines`
fn egress_status_lines(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let egress_status_section = world
            .look_up("hermes_cli.proxy_cli:egress_status_section")
            .await?;
        let text_ = world
            .call(&egress_status_section, "__call__", Args::default())
            .await?;
        Ok(if world.is_true(&text_).await? {
            list({
                let mut all_1 = Vec::new();
                all_1.push(text(""));
                all_1.extend(
                    world
                        .items(&world.call(&text_, "splitlines", Args::default()).await?)
                        .await?,
                );
                all_1
            })
        } else {
            list(vec![])
        })
    })
}

/// `hermes_cli.status_report:status_lines`
fn status_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.take("fields");
        let keys = locals.take("keys");
        let lines = list(vec![]);
        let mut each_1 = Each::of(world, &keys).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            let mut value = item(world, &fields, &key).await?;
            if (equal(world, &key, &text("title")).await?) && !world.is_true(&value).await? {
                continue;
            }
            if equal(world, &key, &text("model")).await? {
                value = {
                    let mut shown_3 = String::new();
                    shown_3 += &shown(
                        world,
                        &{
                            let first_4 = item(world, &fields, &text("model")).await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                world
                                    .look_up("hermes_cli.status_report:UNKNOWN_MODEL")
                                    .await?
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(" (");
                    shown_3 += &shown(
                        world,
                        &{
                            let first_5 = item(world, &fields, &text("provider")).await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                world
                                    .look_up("hermes_cli.status_report:UNKNOWN_PROVIDER")
                                    .await?
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_3.push_str(")");
                    Val::from(shown_3)
                };
            } else if equal(world, &key, &text("agent_running")).await? {
                value = if world.is_true(&value).await? {
                    text("Yes")
                } else {
                    text("No")
                };
            }
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6 += &shown(
                            world,
                            &item(
                                world,
                                &world
                                    .look_up("hermes_cli.status_report:STATUS_LABELS")
                                    .await?,
                                &key,
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(": ");
                        shown_6 += &shown(world, &value, ' ', "").await?;
                        Val::from(shown_6)
                    }]),
                )
                .await?;
        }
        Ok(lines.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.status_report:timestamp_or", timestamp_or),
    code!(
        "hermes_cli.status_report:session_timestamps",
        session_timestamps
    ),
    code!(
        "hermes_cli.status_report:build_status_fields",
        build_status_fields
    ),
    code!(
        "hermes_cli.status_report:account_usage_status_lines",
        account_usage_status_lines
    ),
    code!("hermes_cli.status_report:status_sections", status_sections),
    code!(
        "hermes_cli.status_report:egress_status_lines",
        egress_status_lines
    ),
    code!("hermes_cli.status_report:status_lines", status_lines),
];
