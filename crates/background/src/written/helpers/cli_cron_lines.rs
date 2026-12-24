//! `hermes_cli.cli_cron_lines` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.cli_cron_lines:_cron`
fn cron(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let kwargs = locals.take("kwargs");
        let cli_commands_mixin = world.look_up("hermes_cli.cli_commands_mixin").await?;
        world
            .call(
                &cli_commands_mixin,
                "_cron_api",
                Args::default().all_named(&kwargs, world).await?,
            )
            .await
    })
}

/// `hermes_cli.cli_cron_lines:cron_overview_lines`
fn cron_overview_lines(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut out = list({
            let mut all_1 = Vec::new();
            all_1.push(text(""));
            all_1.push(
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &text("+"),
                        &op(world, Op::Mul, &text("-"), &Val::Int(68)).await?,
                    )
                    .await?,
                    &text("+"),
                )
                .await?,
            );
            all_1.push(
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &text("|"),
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.cli_cron_lines:_t",
                                    Args::new([text("cron.overview_title")]),
                                )
                                .await?,
                                "center",
                                Args::new([Val::Int(68)]),
                            )
                            .await?,
                    )
                    .await?,
                    &text("|"),
                )
                .await?,
            );
            all_1.push(
                op(
                    world,
                    Op::Add,
                    &op(
                        world,
                        Op::Add,
                        &text("+"),
                        &op(world, Op::Mul, &text("-"), &Val::Int(68)).await?,
                    )
                    .await?,
                    &text("+"),
                )
                .await?,
            );
            all_1.push(text(""));
            all_1.push({
                let mut shown_2 = String::new();
                shown_2.push_str("  ");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.cli_cron_lines:_t",
                        Args::new([text("cron.overview_commands")]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            });
            all_1.extend(
                world
                    .items(
                        &call(
                            world,
                            "hermes_cli.cli_cron_lines:_lines",
                            Args::new([call(
                                world,
                                "hermes_cli.cli_cron_lines:_t",
                                Args::new([text("cron.overview_usage")]),
                            )
                            .await?])
                            .with("pad", text("    ")),
                        )
                        .await?,
                    )
                    .await?,
            );
            all_1.push(text(""));
            all_1
        });
        let result = call(
            world,
            "hermes_cli.cli_cron_lines:_cron",
            Args::default().with("action", text("list")),
        )
        .await?;
        let jobs = if world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?
        {
            world
                .call(&result, "get", Args::new([text("jobs"), list(vec![])]))
                .await?
        } else {
            list(vec![])
        };
        if !world.is_true(&jobs).await? {
            return Ok(list({
                let mut all_3 = Vec::new();
                all_3.extend(world.items(&out).await?);
                all_3.push({
                    let mut shown_4 = String::new();
                    shown_4.push_str("  ");
                    shown_4 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_cron_lines:_t",
                            Args::new([text("cron.no_jobs_hint")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_4)
                });
                all_3.push(text(""));
                all_3
            }));
        }
        let next_run_row = world.look_up("hermes_cli.cron:_next_run_row").await?;
        out = change(
            world,
            Op::Add,
            &out,
            &list(vec![
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("  ");
                    shown_5 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_cron_lines:_t",
                            Args::new([text("cron.current_jobs")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_5)
                },
                op(
                    world,
                    Op::Add,
                    &text("  "),
                    &op(world, Op::Mul, &text("-"), &Val::Int(63)).await?,
                )
                .await?,
            ]),
        )
        .await?;
        let mut label = Val::None;
        let mut value = Val::None;
        let mut each_6 = Each::of(world, &jobs).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let job = thing_7;
            world
                .call(
                    &out,
                    "append",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8.push_str("    ");
                        shown_8 += &shown(
                            world,
                            &item(
                                world,
                                &item(world, &job, &text("job_id")).await?,
                                &slice(world, Val::None, Val::Int(12), Val::None).await?,
                            )
                            .await?,
                            ' ',
                            "<12",
                        )
                        .await?;
                        shown_8.push_str(" | ");
                        shown_8 += &shown(
                            world,
                            &item(world, &job, &text("schedule")).await?,
                            ' ',
                            "<15",
                        )
                        .await?;
                        shown_8.push_str(" | ");
                        shown_8 += &shown(
                            world,
                            &world
                                .call(&job, "get", Args::new([text("repeat"), text("?")]))
                                .await?,
                            ' ',
                            "<8",
                        )
                        .await?;
                        Val::from(shown_8)
                    }]),
                )
                .await?;
            if world
                .is_true(&world.call(&job, "get", Args::new([text("skills")])).await?)
                .await?
            {
                world
                    .call(
                        &out,
                        "append",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("      ");
                            shown_9 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_cron_lines:_t",
                                    Args::new([text("cron.skills")]).with(
                                        "skills",
                                        world
                                            .call(
                                                &text(", "),
                                                "join",
                                                Args::new([
                                                    item(world, &job, &text("skills")).await?
                                                ]),
                                            )
                                            .await?,
                                    ),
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
            world
                .call(
                    &out,
                    "append",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str("      ");
                        shown_10 += &shown(
                            world,
                            &world
                                .call(&job, "get", Args::new([text("prompt_preview"), text("")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_10)
                    }]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("next_run_at")]))
                        .await?,
                )
                .await?
            {
                let [part_11, part_12] = unpack(
                    world,
                    &world
                        .call(&next_run_row, "__call__", Args::new([job.clone()]))
                        .await?,
                )
                .await?;
                label = part_11;
                value = part_12;
                world
                    .call(
                        &out,
                        "append",
                        Args::new([{
                            let mut shown_13 = String::new();
                            shown_13.push_str("      ");
                            shown_13 += &shown(
                                world,
                                &if equal(world, &label, &text("Next run")).await? {
                                    call(
                                        world,
                                        "hermes_cli.cli_cron_lines:_t",
                                        Args::new([text("cron.next_short")]),
                                    )
                                    .await?
                                } else {
                                    label.clone()
                                },
                                ' ',
                                "",
                            )
                            .await?;
                            shown_13.push_str(": ");
                            shown_13 += &shown(world, &value, ' ', "").await?;
                            Val::from(shown_13)
                        }]),
                    )
                    .await?;
            }
            world.call(&out, "append", Args::new([text("")])).await?;
        }
        Ok(list({
            let mut all_14 = Vec::new();
            all_14.extend(world.items(&out).await?);
            all_14.push(text(""));
            all_14
        }))
    })
}

/// `hermes_cli.cli_cron_lines:cron_list_lines`
fn cron_list_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let include_disabled = locals.take("include_disabled");
        let result = call(
            world,
            "hermes_cli.cli_cron_lines:_cron",
            Args::default()
                .with("action", text("list"))
                .with("include_disabled", include_disabled.clone()),
        )
        .await?;
        let jobs = if world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?
        {
            world
                .call(&result, "get", Args::new([text("jobs"), list(vec![])]))
                .await?
        } else {
            list(vec![])
        };
        if !world.is_true(&jobs).await? {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.no_jobs")]),
                )
                .await?,
            ]));
        }
        let next_run_row = world.look_up("hermes_cli.cron:_next_run_row").await?;
        let mut out = list(vec![
            text(""),
            call(
                world,
                "hermes_cli.cli_cron_lines:_t",
                Args::new([text("cron.list_header")]),
            )
            .await?,
            op(world, Op::Mul, &text("-"), &Val::Int(80)).await?,
        ]);
        let mut status = Val::None;
        let mut each_1 = Each::of(world, &jobs).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let job = thing_2;
            let schedule = if world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("timezone")]))
                        .await?,
                )
                .await?
            {
                {
                    let mut shown_3 = String::new();
                    shown_3 += &shown(world, &item(world, &job, &text("schedule")).await?, ' ', "")
                        .await?;
                    shown_3.push_str(" [");
                    shown_3 += &shown(world, &item(world, &job, &text("timezone")).await?, ' ', "")
                        .await?;
                    shown_3.push_str("]");
                    Val::from(shown_3)
                }
            } else {
                item(world, &job, &text("schedule")).await?
            };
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
                                "hermes_cli.cli_cron_lines:_t",
                                Args::new([text("cron.id")])
                                    .with("job_id", item(world, &job, &text("job_id")).await?),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_4)
                    },
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str("  ");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_cron_lines:_t",
                                Args::new([text("cron.name")])
                                    .with("name", item(world, &job, &text("name")).await?),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    },
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str("  ");
                        shown_6 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_cron_lines:_t",
                                Args::new([text("cron.state")]).with(
                                    "state",
                                    world
                                        .call(&job, "get", Args::new([text("state"), text("?")]))
                                        .await?,
                                ),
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
                        shown_7.push_str("  ");
                        shown_7 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_cron_lines:_t",
                                Args::new([text("cron.schedule_repeat")])
                                    .with("schedule", schedule.clone())
                                    .with(
                                        "repeat",
                                        world
                                            .call(
                                                &job,
                                                "get",
                                                Args::new([text("repeat"), text("?")]),
                                            )
                                            .await?,
                                    ),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_7)
                    },
                    if world
                        .is_true(
                            &world
                                .call(&job, "get", Args::new([text("next_run_at")]))
                                .await?,
                        )
                        .await?
                    {
                        world
                            .call(
                                &text("  {}: {}"),
                                "format",
                                Args::default()
                                    .all(
                                        &world
                                            .call(
                                                &next_run_row,
                                                "__call__",
                                                Args::new([job.clone()]),
                                            )
                                            .await?,
                                        world,
                                    )
                                    .await?,
                            )
                            .await?
                    } else {
                        {
                            let mut shown_8 = String::new();
                            shown_8.push_str("  ");
                            shown_8 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_cron_lines:_t",
                                    Args::new([text("cron.next_run_na")]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_8)
                        }
                    },
                ]),
            )
            .await?;
            if world
                .is_true(&world.call(&job, "get", Args::new([text("skills")])).await?)
                .await?
            {
                world
                    .call(
                        &out,
                        "append",
                        Args::new([{
                            let mut shown_9 = String::new();
                            shown_9.push_str("  ");
                            shown_9 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_cron_lines:_t",
                                    Args::new([text("cron.skills")]).with(
                                        "skills",
                                        world
                                            .call(
                                                &text(", "),
                                                "join",
                                                Args::new([
                                                    item(world, &job, &text("skills")).await?
                                                ]),
                                            )
                                            .await?,
                                    ),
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
            world
                .call(
                    &out,
                    "append",
                    Args::new([{
                        let mut shown_10 = String::new();
                        shown_10.push_str("  ");
                        shown_10 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_cron_lines:_t",
                                Args::new([text("cron.prompt")]).with(
                                    "prompt",
                                    world
                                        .call(
                                            &job,
                                            "get",
                                            Args::new([text("prompt_preview"), text("")]),
                                        )
                                        .await?,
                                ),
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
            if world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("last_run_at")]))
                        .await?,
                )
                .await?
            {
                status = {
                    let first_11 = world
                        .call(&job, "get", Args::new([text("last_status")]))
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        text("?")
                    }
                };
                if (equal(world, &status, &text("delivery_failed")).await?)
                    && world
                        .is_true(
                            &world
                                .call(&job, "get", Args::new([text("last_delivery_error")]))
                                .await?,
                        )
                        .await?
                {
                    status = call(
                        world,
                        "hermes_cli.cli_cron_lines:_t",
                        Args::new([text("cron.status_delivery_failed")]).with(
                            "error",
                            item(world, &job, &text("last_delivery_error")).await?,
                        ),
                    )
                    .await?;
                } else if (equal(world, &status, &text("error")).await?)
                    && world
                        .is_true(
                            &world
                                .call(&job, "get", Args::new([text("last_error")]))
                                .await?,
                        )
                        .await?
                {
                    status = call(
                        world,
                        "hermes_cli.cli_cron_lines:_t",
                        Args::new([text("cron.status_error")])
                            .with("error", item(world, &job, &text("last_error")).await?),
                    )
                    .await?;
                }
                world
                    .call(
                        &out,
                        "append",
                        Args::new([{
                            let mut shown_12 = String::new();
                            shown_12.push_str("  ");
                            shown_12 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.cli_cron_lines:_t",
                                    Args::new([text("cron.last_run")])
                                        .with(
                                            "when",
                                            item(world, &job, &text("last_run_at")).await?,
                                        )
                                        .with("status", status.clone()),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_12)
                        }]),
                    )
                    .await?;
            }
            world.call(&out, "append", Args::new([text("")])).await?;
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.cli_cron_lines:_normalize_skills`
fn normalize_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let values = locals.take("values");
        let normalized = list(vec![]);
        let mut each_1 = Each::of(world, &values).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            let text_ = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_3 = value.clone();
                            if world.is_true(&first_3).await? {
                                first_3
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
            if world.is_true(&text_).await? && (!contains(world, &normalized, &text_).await?) {
                world
                    .call(&normalized, "append", Args::new([text_.clone()]))
                    .await?;
            }
        }
        Ok(normalized.clone())
    })
}

/// `hermes_cli.cli_cron_lines:_parse_cron_flags`
fn parse_cron_flags(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tokens = locals.take("tokens");
        let opts = {
            let new_1 = NewDict::default();
            new_1.put(text("name"), Val::None);
            new_1.put(text("deliver"), Val::None);
            new_1.put(text("repeat"), Val::None);
            new_1.put(text("prompt"), Val::None);
            new_1.put(text("schedule"), Val::None);
            new_1.put(text("skills"), list(vec![]));
            new_1.put(text("add_skills"), list(vec![]));
            new_1.put(text("remove_skills"), list(vec![]));
            new_1.put(text("clear_skills"), Val::Bool(false));
            new_1.put(text("all"), Val::Bool(false));
            new_1.put(text("positionals"), list(vec![]));
            new_1.done()
        };
        let mut i = Val::Int(0);
        while ordered(
            world,
            &i,
            &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let token = item(world, &tokens, &i).await?;
            let has_value = Val::Bool(
                ordered(
                    world,
                    &op(world, Op::Add, &i, &Val::Int(1)).await?,
                    &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?,
            );
            if contains(
                world,
                &world
                    .look_up("hermes_cli.cli_cron_lines:_CRON_BOOL_FLAGS")
                    .await?,
                &token,
            )
            .await?
            {
                let new_2 = Val::Bool(true);
                put_item(
                    world,
                    &opts,
                    &item(
                        world,
                        &world
                            .look_up("hermes_cli.cli_cron_lines:_CRON_BOOL_FLAGS")
                            .await?,
                        &token,
                    )
                    .await?,
                    new_2,
                )
                .await?;
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
            } else if (contains(
                world,
                &world
                    .look_up("hermes_cli.cli_cron_lines:_CRON_LIST_FLAGS")
                    .await?,
                &token,
            )
            .await?)
                && world.is_true(&has_value).await?
            {
                world
                    .call(
                        &item(
                            world,
                            &opts,
                            &item(
                                world,
                                &world
                                    .look_up("hermes_cli.cli_cron_lines:_CRON_LIST_FLAGS")
                                    .await?,
                                &token,
                            )
                            .await?,
                        )
                        .await?,
                        "append",
                        Args::new([item(
                            world,
                            &tokens,
                            &op(world, Op::Add, &i, &Val::Int(1)).await?,
                        )
                        .await?]),
                    )
                    .await?;
                i = change(world, Op::Add, &i, &Val::Int(2)).await?;
            } else if (equal(world, &token, &text("--repeat")).await?)
                && world.is_true(&has_value).await?
            {
                let mut done_3 = block(async {
                    put_item(
                        world,
                        &opts,
                        &text("repeat"),
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(
                                world,
                                &tokens,
                                &op(world, Op::Add, &i, &Val::Int(1)).await?,
                            )
                            .await?]),
                        )
                        .await?,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_4) = &done_3 {
                    let error_4 = error_4.clone();
                    if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                        done_3 = block(async {
                            return Ok(Flow::Return(Val::None));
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
                i = change(world, Op::Add, &i, &Val::Int(2)).await?;
            } else if (contains(
                world,
                &world
                    .look_up("hermes_cli.cli_cron_lines:_CRON_VALUE_FLAGS")
                    .await?,
                &token,
            )
            .await?)
                && world.is_true(&has_value).await?
            {
                let new_5 =
                    item(world, &tokens, &op(world, Op::Add, &i, &Val::Int(1)).await?).await?;
                put_item(
                    world,
                    &opts,
                    &item(
                        world,
                        &world
                            .look_up("hermes_cli.cli_cron_lines:_CRON_VALUE_FLAGS")
                            .await?,
                        &token,
                    )
                    .await?,
                    new_5,
                )
                .await?;
                i = change(world, Op::Add, &i, &Val::Int(2)).await?;
            } else {
                world
                    .call(
                        &item(world, &opts, &text("positionals")).await?,
                        "append",
                        Args::new([token.clone()]),
                    )
                    .await?;
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
            }
        }
        Ok(opts.clone())
    })
}

/// `hermes_cli.cli_cron_lines:_add_lines`
fn add_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let opts = locals.take("opts");
        let positionals = item(world, &opts, &text("positionals")).await?;
        if !world.is_true(&positionals).await? {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.usage_add")]),
                )
                .await?,
            ]));
        }
        let schedule = {
            let first_1 = item(world, &opts, &text("schedule")).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                item(world, &positionals, &Val::Int(0)).await?
            }
        };
        let prompt = {
            let first_2 = item(world, &opts, &text("prompt")).await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(
                        &text(" "),
                        "join",
                        Args::new([item(
                            world,
                            &positionals,
                            &slice(world, Val::Int(1), Val::None, Val::None).await?,
                        )
                        .await?]),
                    )
                    .await?
            }
        };
        let skills = call(
            world,
            "hermes_cli.cli_cron_lines:_normalize_skills",
            Args::new([item(world, &opts, &text("skills")).await?]),
        )
        .await?;
        if !world.is_true(&prompt).await? && !world.is_true(&skills).await? {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.need_prompt_or_skill")]),
                )
                .await?,
            ]));
        }
        let result = call(
            world,
            "hermes_cli.cli_cron_lines:_cron",
            Args::default()
                .with("action", text("create"))
                .with("schedule", schedule.clone())
                .with("prompt", {
                    let first_3 = prompt.clone();
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                })
                .with("name", item(world, &opts, &text("name")).await?)
                .with("deliver", item(world, &opts, &text("deliver")).await?)
                .with("repeat", item(world, &opts, &text("repeat")).await?)
                .with("skills", {
                    let first_4 = skills.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        Val::None
                    }
                }),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.create_failed")]).with(
                        "error",
                        world
                            .call(&result, "get", Args::new([text("error")]))
                            .await?,
                    ),
                )
                .await?,
            ]));
        }
        let out = list(vec![
            call(
                world,
                "hermes_cli.cli_cron_lines:_t",
                Args::new([text("cron.created")])
                    .with("job_id", item(world, &result, &text("job_id")).await?),
            )
            .await?,
            {
                let mut shown_5 = String::new();
                shown_5.push_str("  ");
                shown_5 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.cli_cron_lines:_t",
                        Args::new([text("cron.schedule")])
                            .with("schedule", item(world, &result, &text("schedule")).await?),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_5)
            },
        ]);
        if world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("skills")]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &out,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("  ");
                        shown_6 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_cron_lines:_t",
                                Args::new([text("cron.skills")]).with(
                                    "skills",
                                    world
                                        .call(
                                            &text(", "),
                                            "join",
                                            Args::new([
                                                item(world, &result, &text("skills")).await?
                                            ]),
                                        )
                                        .await?,
                                ),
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
        }
        Ok(list({
            let mut all_7 = Vec::new();
            all_7.extend(world.items(&out).await?);
            all_7.push({
                let mut shown_8 = String::new();
                shown_8.push_str("  ");
                shown_8 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.cli_cron_lines:_t",
                        Args::new([text("cron.next_run")])
                            .with("value", item(world, &result, &text("next_run_at")).await?),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_8)
            });
            all_7
        }))
    })
}

/// `hermes_cli.cli_cron_lines:_edit_lines`
fn edit_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let opts = locals.take("opts");
        let get_job = world.look_up("cron:get_job").await?;
        let positionals = item(world, &opts, &text("positionals")).await?;
        if !world.is_true(&positionals).await? {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.usage_edit")]),
                )
                .await?,
            ]));
        }
        let job_id = item(world, &positionals, &Val::Int(0)).await?;
        let existing = world
            .call(&get_job, "__call__", Args::new([job_id.clone()]))
            .await?;
        if !world.is_true(&existing).await? {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.job_not_found")]).with("job_id", job_id.clone()),
                )
                .await?,
            ]));
        }
        let mut final_skills = Val::None;
        let replacement_skills = call(
            world,
            "hermes_cli.cli_cron_lines:_normalize_skills",
            Args::new([item(world, &opts, &text("skills")).await?]),
        )
        .await?;
        let add_skills = call(
            world,
            "hermes_cli.cli_cron_lines:_normalize_skills",
            Args::new([item(world, &opts, &text("add_skills")).await?]),
        )
        .await?;
        let remove_skills = call(
            world,
            "builtins:set",
            Args::new([call(
                world,
                "hermes_cli.cli_cron_lines:_normalize_skills",
                Args::new([item(world, &opts, &text("remove_skills")).await?]),
            )
            .await?]),
        )
        .await?;
        if world
            .is_true(&item(world, &opts, &text("clear_skills")).await?)
            .await?
        {
            final_skills = list(vec![]);
        } else if world.is_true(&replacement_skills).await? {
            final_skills = replacement_skills.clone();
        } else if world.is_true(&add_skills).await? || world.is_true(&remove_skills).await? {
            let existing_skills = call(
                world,
                "builtins:list",
                Args::new([{
                    let first_1 = world
                        .call(&existing, "get", Args::new([text("skills")]))
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        if world
                            .is_true(
                                &world
                                    .call(&existing, "get", Args::new([text("skill")]))
                                    .await?,
                            )
                            .await?
                        {
                            list(vec![item(world, &existing, &text("skill")).await?])
                        } else {
                            list(vec![])
                        }
                    }
                }]),
            )
            .await?;
            final_skills = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &existing_skills).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let skill = thing_4;
                    if !(!contains(world, &remove_skills, &skill).await?) {
                        continue;
                    }
                    all_2.push(skill.clone());
                }
                all_2
            });
            final_skills = change(
                world,
                Op::Add,
                &final_skills,
                &list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &add_skills).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let skill = thing_7;
                        if !(!contains(world, &final_skills, &skill).await?) {
                            continue;
                        }
                        all_5.push(skill.clone());
                    }
                    all_5
                }),
            )
            .await?;
        }
        let result = call(
            world,
            "hermes_cli.cli_cron_lines:_cron",
            Args::default()
                .with("action", text("update"))
                .with("job_id", job_id.clone())
                .with("schedule", item(world, &opts, &text("schedule")).await?)
                .with("prompt", item(world, &opts, &text("prompt")).await?)
                .with("name", item(world, &opts, &text("name")).await?)
                .with("deliver", item(world, &opts, &text("deliver")).await?)
                .with("repeat", item(world, &opts, &text("repeat")).await?)
                .with("skills", final_skills.clone()),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.update_failed")]).with(
                        "error",
                        world
                            .call(&result, "get", Args::new([text("error")]))
                            .await?,
                    ),
                )
                .await?,
            ]));
        }
        let job = item(world, &result, &text("job")).await?;
        Ok(list(vec![
            call(
                world,
                "hermes_cli.cli_cron_lines:_t",
                Args::new([text("cron.updated")])
                    .with("job_id", item(world, &job, &text("job_id")).await?),
            )
            .await?,
            {
                let mut shown_8 = String::new();
                shown_8.push_str("  ");
                shown_8 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.cli_cron_lines:_t",
                        Args::new([text("cron.schedule")])
                            .with("schedule", item(world, &job, &text("schedule")).await?),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_8)
            },
            if world
                .is_true(&world.call(&job, "get", Args::new([text("skills")])).await?)
                .await?
            {
                {
                    let mut shown_9 = String::new();
                    shown_9.push_str("  ");
                    shown_9 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_cron_lines:_t",
                            Args::new([text("cron.skills")]).with(
                                "skills",
                                world
                                    .call(
                                        &text(", "),
                                        "join",
                                        Args::new([item(world, &job, &text("skills")).await?]),
                                    )
                                    .await?,
                            ),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_9)
                }
            } else {
                {
                    let mut shown_10 = String::new();
                    shown_10.push_str("  ");
                    shown_10 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_cron_lines:_t",
                            Args::new([text("cron.skills_none")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_10)
                }
            },
        ]))
    })
}

/// `hermes_cli.cli_cron_lines:_job_action_lines`
fn job_action_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subcommand = locals.take("subcommand");
        let opts = locals.take("opts");
        let positionals = item(world, &opts, &text("positionals")).await?;
        if !world.is_true(&positionals).await? {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.usage_action")]).with("subcommand", subcommand.clone()),
                )
                .await?,
            ]));
        }
        let job_id = item(world, &positionals, &Val::Int(0)).await?;
        let action = if contains(
            world,
            &set(world, vec![text("remove"), text("rm"), text("delete")]).await?,
            &subcommand,
        )
        .await?
        {
            text("remove")
        } else {
            subcommand.clone()
        };
        let result = call(
            world,
            "hermes_cli.cli_cron_lines:_cron",
            Args::default()
                .with("action", action.clone())
                .with("job_id", job_id.clone())
                .with(
                    "reason",
                    if equal(world, &action, &text("pause")).await? {
                        text("paused from /cron")
                    } else {
                        Val::None
                    },
                ),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(&result, "get", Args::new([text("success")]))
                    .await?,
            )
            .await?)
        {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("cron.");
                        shown_1 += &shown(world, &action, ' ', "").await?;
                        shown_1.push_str("_failed");
                        Val::from(shown_1)
                    }])
                    .with(
                        "error",
                        world
                            .call(&result, "get", Args::new([text("error")]))
                            .await?,
                    ),
                )
                .await?,
            ]));
        }
        if equal(world, &action, &text("remove")).await? {
            let removed = world
                .call(
                    &result,
                    "get",
                    Args::new([text("removed_job"), NewDict::default().done()]),
                )
                .await?;
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.removed")])
                        .with(
                            "name",
                            world
                                .call(&removed, "get", Args::new([text("name"), job_id.clone()]))
                                .await?,
                        )
                        .with("job_id", job_id.clone()),
                )
                .await?,
            ]));
        }
        let job = item(world, &result, &text("job")).await?;
        if (equal(world, &action, &text("run")).await?)
            && world
                .is_true(
                    &world
                        .call(&job, "get", Args::new([text("execution_skipped")]))
                        .await?,
                )
                .await?
        {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.did_not_run")])
                        .with("name", item(world, &job, &text("name")).await?)
                        .with("job_id", job_id.clone())
                        .with(
                            "reason",
                            item(world, &job, &text("execution_skipped")).await?,
                        ),
                )
                .await?,
            ]));
        }
        let out = list(vec![
            call(
                world,
                "hermes_cli.cli_cron_lines:_t",
                Args::new([item(
                    world,
                    &{
                        let new_2 = NewDict::default();
                        new_2.put(text("pause"), text("cron.paused"));
                        new_2.put(text("resume"), text("cron.resumed"));
                        new_2.put(text("run"), text("cron.triggered"));
                        new_2.done()
                    },
                    &action,
                )
                .await?])
                .with("name", item(world, &job, &text("name")).await?)
                .with("job_id", job_id.clone()),
            )
            .await?,
        ]);
        if equal(world, &action, &text("resume")).await? {
            world
                .call(
                    &out,
                    "append",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("  ");
                        shown_3 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.cli_cron_lines:_t",
                                Args::new([text("cron.next_run")]).with(
                                    "value",
                                    world
                                        .call(&job, "get", Args::new([text("next_run_at")]))
                                        .await?,
                                ),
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
        } else if equal(world, &action, &text("run")).await? {
            let run_outcome = world.look_up("hermes_cli.cron:_run_outcome").await?;
            world
                .call(
                    &out,
                    "append",
                    Args::new([{
                        let mut shown_4 = String::new();
                        shown_4.push_str("  ");
                        shown_4 += &shown(
                            world,
                            &world
                                .call(&run_outcome, "__call__", Args::new([job.clone()]))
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
        Ok(out.clone())
    })
}

/// `hermes_cli.cli_cron_lines:<lambda>:208`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let opts = locals.take("opts");
        Ok(call(
            world,
            "hermes_cli.cli_cron_lines:cron_list_lines",
            Args::default().with("include_disabled", {
                let first_1 = item(world, &opts, &text("all")).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Bool(
                        contains(
                            world,
                            &item(world, &opts, &text("positionals")).await?,
                            &text("-a"),
                        )
                        .await?,
                    )
                }
            }),
        )
        .await?)
    })
}

/// `hermes_cli.cli_cron_lines:cron_command_lines`
fn cron_command_lines(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let arg = locals.take("arg");
        let tokens = call(world, "shlex:split", Args::new([arg.clone()])).await?;
        if !world.is_true(&tokens).await? {
            return call(
                world,
                "hermes_cli.cli_cron_lines:cron_overview_lines",
                Args::default(),
            )
            .await;
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &item(world, &tokens, &Val::Int(0)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_parse_cron_flags",
                    Args::new([item(
                        world,
                        &tokens,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?,
            ]),
        )
        .await?;
        let subcommand = part_1;
        let opts = part_2;
        if opts.is_none() {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.repeat_must_be_integer")]),
                )
                .await?,
            ]));
        }
        let handler = world
            .call(
                &world
                    .look_up("hermes_cli.cli_cron_lines:_CRON_SUBCOMMANDS")
                    .await?,
                "get",
                Args::new([subcommand.clone()]),
            )
            .await?;
        if handler.is_none() {
            return Ok(list(vec![
                call(
                    world,
                    "hermes_cli.cli_cron_lines:_t",
                    Args::new([text("cron.unknown_command")])
                        .with("subcommand", subcommand.clone()),
                )
                .await?,
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("  ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.cli_cron_lines:_t",
                            Args::new([text("cron.available")]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                },
            ]));
        }
        world
            .call(
                &handler,
                "__call__",
                Args::new([subcommand.clone(), opts.clone()]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.cli_cron_lines:_cron", cron),
    code!(
        "hermes_cli.cli_cron_lines:cron_overview_lines",
        cron_overview_lines
    ),
    code!("hermes_cli.cli_cron_lines:cron_list_lines", cron_list_lines),
    code!(
        "hermes_cli.cli_cron_lines:_normalize_skills",
        normalize_skills
    ),
    code!(
        "hermes_cli.cli_cron_lines:_parse_cron_flags",
        parse_cron_flags
    ),
    code!("hermes_cli.cli_cron_lines:_add_lines", add_lines),
    code!("hermes_cli.cli_cron_lines:_edit_lines", edit_lines),
    code!(
        "hermes_cli.cli_cron_lines:_job_action_lines",
        job_action_lines
    ),
    code!("hermes_cli.cli_cron_lines:<lambda>:208", lambda),
    code!(
        "hermes_cli.cli_cron_lines:cron_command_lines",
        cron_command_lines
    ),
];
