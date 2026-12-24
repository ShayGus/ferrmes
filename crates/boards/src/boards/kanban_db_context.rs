//! `hermes_cli.kanban_db_context` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_db_context:_relative_age`
fn relative_age(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut ts = locals.take("ts");
        let mut now = locals.take("now");
        let mut done_1 = block(async {
            ts = call(world, "builtins:int", Args::new([ts.clone()])).await?;
            Ok(Flow::Next)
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
        if now.is_none() {
            now = call(
                world,
                "builtins:int",
                Args::new([call(world, "time:time", Args::default()).await?]),
            )
            .await?;
        }
        let delta = op(world, Op::Sub, &now, &ts).await?;
        if ordered(world, &delta, &Val::Int(60), std::cmp::Ordering::is_lt).await? {
            return Ok(text("just now"));
        }
        if ordered(world, &delta, &Val::Int(3600), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_3 = String::new();
                shown_3 += &shown(
                    world,
                    &op(world, Op::Floor, &delta, &Val::Int(60)).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_3.push_str("m ago");
                Val::from(shown_3)
            });
        }
        if ordered(world, &delta, &Val::Int(86_400), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_4 = String::new();
                shown_4 += &shown(
                    world,
                    &op(world, Op::Floor, &delta, &Val::Int(3600)).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str("h ago");
                Val::from(shown_4)
            });
        }
        Ok({
            let mut shown_5 = String::new();
            shown_5 += &shown(
                world,
                &op(world, Op::Floor, &delta, &Val::Int(86_400)).await?,
                ' ',
                "",
            )
            .await?;
            shown_5.push_str("d ago");
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.kanban_db_context:_ctx_cap`
fn ctx_cap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut s = locals.take("s");
        let limit = locals.take("limit");
        if !world.is_true(&s).await? {
            return Ok(text(""));
        }
        s = world.call(&s, "strip", Args::default()).await?;
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([s.clone()])).await?,
            &limit,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(s.clone());
        }
        op(
            world,
            Op::Add,
            &item(
                world,
                &s,
                &slice(world, Val::None, limit.clone(), Val::None).await?,
            )
            .await?,
            &{
                let mut shown_1 = String::new();
                shown_1.push_str("… [truncated, ");
                shown_1 += &shown(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:len", Args::new([s.clone()])).await?,
                        &limit,
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" chars omitted]");
                Val::from(shown_1)
            },
        )
        .await
    })
}

/// `hermes_cli.kanban_db_context:_ctx_stamp`
fn ctx_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ts = locals.take("ts");
        let now = locals.take("now");
        let disp = call(
            world,
            "time:strftime",
            Args::new([
                text("%Y-%m-%d %H:%M"),
                call(world, "time:localtime", Args::new([ts.clone()])).await?,
            ]),
        )
        .await?;
        let age = call(
            world,
            "hermes_cli.kanban_db_context:_relative_age",
            Args::new([ts.clone(), now.clone()]),
        )
        .await?;
        Ok(if world.is_true(&age).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &disp, ' ', "").await?;
                shown_1.push_str(", ");
                shown_1 += &shown(world, &age, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            disp.clone()
        })
    })
}

/// `hermes_cli.kanban_db_context:_ctx_metadata_line`
fn ctx_metadata_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let metadata = locals.take("metadata");
        if !world.is_true(&metadata).await? {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let mut shown_2 = String::new();
                shown_2.push_str("_metadata_: `");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_db_context:_ctx_cap",
                        Args::new([call(
                            world,
                            "json:dumps",
                            Args::new([metadata.clone()])
                                .with("ensure_ascii", Val::Bool(false))
                                .with("sort_keys", Val::Bool(true)),
                        )
                        .await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str("`");
                Val::from(shown_2)
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_context:_ctx_tail`
fn ctx_tail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        let cap = locals.take("cap");
        let noun = locals.take("noun");
        let omitted = call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:len", Args::new([items.clone()])).await?,
                    &cap,
                )
                .await?,
            ]),
        )
        .await?;
        if !world.is_true(&omitted).await? {
            return Ok(Val::tuple([items.clone(), Val::None]));
        }
        Ok(Val::tuple([
            item(
                world,
                &items,
                &slice(world, negative(world, &cap).await?, Val::None, Val::None).await?,
            )
            .await?,
            {
                let mut shown_1 = String::new();
                shown_1.push_str("_(");
                shown_1 += &shown(world, &omitted, ' ', "").await?;
                shown_1.push_str(" earlier ");
                shown_1 += &shown(world, &noun, ' ', "").await?;
                shown_1 += &shown(
                    world,
                    &if !equal(world, &omitted, &Val::Int(1)).await? {
                        text("s")
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" omitted; showing most recent ");
                shown_1 += &shown(world, &cap, ' ', "").await?;
                shown_1.push_str(")_");
                Val::from(shown_1)
            },
        ]))
    })
}

/// `hermes_cli.kanban_db_context:_ctx_header`
fn ctx_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let task = locals.take("task");
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("# Kanban task ");
                    shown_1 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
                    shown_1.push_str(": ");
                    shown_1 += &shown(world, &world.get(&task, "title").await?, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        world.call(&lines, "append", Args::new([text("")])).await?;
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("Assignee: ");
                    shown_2 += &shown(
                        world,
                        &{
                            let first_3 = world.get(&task, "assignee").await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("(unassigned)")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_2)
                }]),
            )
            .await?;
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("Status:   ");
                    shown_4 += &shown(world, &world.get(&task, "status").await?, ' ', "").await?;
                    Val::from(shown_4)
                }]),
            )
            .await?;
        if world.is_true(&world.get(&task, "tenant").await?).await? {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("Tenant:   ");
                        shown_5 +=
                            &shown(world, &world.get(&task, "tenant").await?, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6.push_str("Workspace: ");
                    shown_6 +=
                        &shown(world, &world.get(&task, "workspace_kind").await?, ' ', "").await?;
                    shown_6.push_str(" @ ");
                    shown_6 += &shown(
                        world,
                        &{
                            let first_7 = world.get(&task, "workspace_path").await?;
                            if world.is_true(&first_7).await? {
                                first_7
                            } else {
                                text("(unresolved)")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_6)
                }]),
            )
            .await?;
        if !world.get(&task, "max_runtime_seconds").await?.is_none() {
            let terminal_timeout = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_context:_kb").await?,
                    "_worker_terminal_timeout_env",
                    Args::new([
                        world.get(&task, "max_runtime_seconds").await?,
                        call(
                            world,
                            "os:environ.get",
                            Args::new([text("TERMINAL_TIMEOUT")]),
                        )
                        .await?,
                    ]),
                )
                .await?;
            let effective_terminal_timeout = {
                let first_8 = terminal_timeout.clone();
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    call(
                        world,
                        "os:environ.get",
                        Args::new([text("TERMINAL_TIMEOUT")]),
                    )
                    .await?
                }
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("Max runtime: ");
                        shown_9 += &shown(
                            world,
                            &world.get(&task, "max_runtime_seconds").await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_9.push_str("s");
                        Val::from(shown_9)
                    }]),
                )
                .await?;
            if world.is_true(&effective_terminal_timeout).await? {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_10 = String::new();
                            shown_10.push_str("Terminal timeout: ");
                            shown_10 += &shown(world, &effective_terminal_timeout, ' ', "").await?;
                            shown_10.push_str("s");
                            Val::from(shown_10)
                        }]),
                    )
                    .await?;
            }
        }
        if world
            .is_true(&world.get(&task, "branch_name").await?)
            .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_11 = String::new();
                        shown_11.push_str("Branch:   ");
                        shown_11 +=
                            &shown(world, &world.get(&task, "branch_name").await?, ' ', "").await?;
                        Val::from(shown_11)
                    }]),
                )
                .await?;
        }
        world.call(&lines, "append", Args::new([text("")])).await?;
        if world.is_true(&world.get(&task, "body").await?).await?
            && world
                .is_true(
                    &world
                        .call(&world.get(&task, "body").await?, "strip", Args::default())
                        .await?,
                )
                .await?
        {
            world
                .call(&lines, "append", Args::new([text("## Body")]))
                .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_db_context:_ctx_cap",
                        Args::new([
                            world.get(&task, "body").await?,
                            world
                                .look_up("hermes_cli.kanban_db_context:_CTX_MAX_BODY_BYTES")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            world.call(&lines, "append", Args::new([text("")])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_context:_ctx_attachments`
fn ctx_attachments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let attachments = locals.take("attachments");
        if !world.is_true(&attachments).await? {
            return Ok(Val::None);
        }
        world
            .call(&lines, "append", Args::new([text("## Attachments")]))
            .await?;
        world.call(&lines, "append", Args::new([text("Files attached to this task. Read them with the file/terminal tools at the absolute paths below:")])).await?;
        let mut each_1 = Each::of(world, &attachments).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let att = thing_2;
            let size_kb = if world.is_true(&world.get(&att, "size").await?).await? {
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(1),
                        op(
                            world,
                            Op::Floor,
                            &op(
                                world,
                                Op::Add,
                                &world.get(&att, "size").await?,
                                &Val::Int(1023),
                            )
                            .await?,
                            &Val::Int(1024),
                        )
                        .await?,
                    ]),
                )
                .await?
            } else {
                Val::Int(0)
            };
            let size_str = if world.is_true(&size_kb).await? {
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str(", ");
                    shown_3 += &shown(world, &size_kb, ' ', "").await?;
                    shown_3.push_str(" KB");
                    Val::from(shown_3)
                }
            } else {
                text("")
            };
            let ctype = if world
                .is_true(&world.get(&att, "content_type").await?)
                .await?
            {
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str(", ");
                    shown_4 +=
                        &shown(world, &world.get(&att, "content_type").await?, ' ', "").await?;
                    Val::from(shown_4)
                }
            } else {
                text("")
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("- `");
                        shown_5 +=
                            &shown(world, &world.get(&att, "filename").await?, ' ', "").await?;
                        shown_5.push_str("`");
                        shown_5 += &shown(world, &ctype, ' ', "").await?;
                        shown_5 += &shown(world, &size_str, ' ', "").await?;
                        shown_5.push_str(" → `");
                        shown_5 +=
                            &shown(world, &world.get(&att, "stored_path").await?, ' ', "").await?;
                        shown_5.push_str("`");
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        world.call(&lines, "append", Args::new([text("")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_context:_ctx_prior_attempts`
fn ctx_prior_attempts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let now = locals.take("now");
        let all_prior = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_context:_kb").await?,
                        "list_runs",
                        Args::new([conn.clone(), task_id.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let r = thing_3;
                if !(!world.get(&r, "ended_at").await?.is_none()) {
                    continue;
                }
                all_1.push(r.clone());
            }
            all_1
        });
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_context:_ctx_tail",
                Args::new([
                    all_prior.clone(),
                    world
                        .look_up("hermes_cli.kanban_db_context:_CTX_MAX_PRIOR_ATTEMPTS")
                        .await?,
                    text("attempt"),
                ]),
            )
            .await?,
        )
        .await?;
        let shown_ = part_4;
        let omitted_note = part_5;
        if !world.is_true(&shown_).await? {
            return Ok(Val::None);
        }
        let first_shown_idx = op(
            world,
            Op::Add,
            &op(
                world,
                Op::Sub,
                &call(world, "builtins:len", Args::new([all_prior.clone()])).await?,
                &call(world, "builtins:len", Args::new([shown_.clone()])).await?,
            )
            .await?,
            &Val::Int(1),
        )
        .await?;
        world
            .call(
                &lines,
                "append",
                Args::new([text("## Prior attempts on this task")]),
            )
            .await?;
        if world.is_true(&omitted_note).await? {
            world
                .call(&lines, "append", Args::new([omitted_note.clone()]))
                .await?;
        }
        let mut each_6 = Each::of(
            world,
            &call(world, "builtins:enumerate", Args::new([shown_.clone()])).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let offset = part_8;
            let run = part_9;
            let profile = {
                let first_10 = world.get(&run, "profile").await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    text("(unknown)")
                }
            };
            let outcome = {
                let first_11 = world.get(&run, "outcome").await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    world.get(&run, "status").await?
                }
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_12 = String::new();
                        shown_12.push_str("### Attempt ");
                        shown_12 += &shown(
                            world,
                            &op(world, Op::Add, &first_shown_idx, &offset).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str(" — ");
                        shown_12 += &shown(world, &outcome, ' ', "").await?;
                        shown_12.push_str(" (");
                        shown_12 += &shown(world, &profile, ' ', "").await?;
                        shown_12.push_str(", ");
                        shown_12 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_db_context:_ctx_stamp",
                                Args::new([world.get(&run, "started_at").await?, now.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_12.push_str(")");
                        Val::from(shown_12)
                    }]),
                )
                .await?;
            if world.is_true(&world.get(&run, "summary").await?).await?
                && world
                    .is_true(
                        &world
                            .call(&world.get(&run, "summary").await?, "strip", Args::default())
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.kanban_db_context:_ctx_cap",
                            Args::new([world.get(&run, "summary").await?]),
                        )
                        .await?]),
                    )
                    .await?;
            }
            if world.is_true(&world.get(&run, "error").await?).await?
                && world
                    .is_true(
                        &world
                            .call(&world.get(&run, "error").await?, "strip", Args::default())
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([{
                            let mut shown_13 = String::new();
                            shown_13.push_str("_error_: ");
                            shown_13 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.kanban_db_context:_ctx_cap",
                                    Args::new([world.get(&run, "error").await?]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_13)
                        }]),
                    )
                    .await?;
            }
            let meta_line = call(
                world,
                "hermes_cli.kanban_db_context:_ctx_metadata_line",
                Args::new([world.get(&run, "metadata").await?]),
            )
            .await?;
            if world.is_true(&meta_line).await? {
                world
                    .call(&lines, "append", Args::new([meta_line.clone()]))
                    .await?;
            }
            world.call(&lines, "append", Args::new([text("")])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_context:_ctx_parent_results`
fn ctx_parent_results(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let conn = locals.take("conn");
        let task_id = locals.take("task_id");
        let now = locals.take("now");
        let parent_rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT parent_id FROM task_links WHERE child_id = ? ORDER BY parent_id"), Val::tuple([task_id.clone()])])).await?, "fetchall", Args::default()).await?;
        let mut wrote_header = Val::Bool(false);
        let mut each_1 = Each::of(
            world,
            &world
                .iterator(&list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(world, &parent_rows).await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let r = thing_5;
                        all_3.push(item(world, &r, &text("parent_id")).await?);
                    }
                    all_3
                }))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pid = thing_2;
            let pt = world
                .call(
                    &world.look_up("hermes_cli.kanban_db_context:_kb").await?,
                    "get_task",
                    Args::new([conn.clone(), pid.clone()]),
                )
                .await?;
            if !world.is_true(&pt).await?
                || (!equal(world, &world.get(&pt, "status").await?, &text("done")).await?)
            {
                continue;
            }
            let runs = list({
                let mut all_6 = Vec::new();
                let mut each_7 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.kanban_db_context:_kb").await?,
                            "list_runs",
                            Args::new([conn.clone(), pid.clone()]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_8) = each_7.next(world).await? {
                    let r = thing_8;
                    if !(equal(world, &world.get(&r, "outcome").await?, &text("completed")).await?)
                    {
                        continue;
                    }
                    all_6.push(r.clone());
                }
                all_6
            });
            world.call(&runs, "sort", Args::default().with("key", world.closure("hermes_cli.kanban_db_context:_ctx_parent_results.<locals>.<lambda>", &[], ctx_parent_results_lambda, vec![Param { name: "r", kind: "", default: None }], &[])).with("reverse", Val::Bool(true))).await?;
            let run = if world.is_true(&runs).await? {
                item(world, &runs, &Val::Int(0)).await?
            } else {
                Val::None
            };
            if !world.is_true(&wrote_header).await? {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([text("## Parent task results")]),
                    )
                    .await?;
                world.call(&lines, "append", Args::new([text("_Handoffs from upstream tasks, captured when each parent completed (see age below). These are point-in-time snapshots, not live state — if a result drives your current work and it's not recent, re-verify against the source before acting on it as current._")])).await?;
                wrote_header = Val::Bool(true);
            }
            let done_ts =
                if !run.is_none() && world.is_true(&world.get(&run, "ended_at").await?).await? {
                    world.get(&run, "ended_at").await?
                } else {
                    {
                        let first_9 = world.get(&pt, "completed_at").await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            Val::None
                        }
                    }
                };
            let age = call(
                world,
                "hermes_cli.kanban_db_context:_relative_age",
                Args::new([done_ts.clone(), now.clone()]),
            )
            .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([op(
                        world,
                        Op::Add,
                        &{
                            let mut shown_10 = String::new();
                            shown_10.push_str("### ");
                            shown_10 += &shown(world, &pid, ' ', "").await?;
                            Val::from(shown_10)
                        },
                        &if world.is_true(&age).await? {
                            {
                                let mut shown_11 = String::new();
                                shown_11.push_str(" (completed ");
                                shown_11 += &shown(world, &age, ' ', "").await?;
                                shown_11.push_str(")");
                                Val::from(shown_11)
                            }
                        } else {
                            text("")
                        },
                    )
                    .await?]),
                )
                .await?;
            if !run.is_none()
                && world.is_true(&world.get(&run, "summary").await?).await?
                && world
                    .is_true(
                        &world
                            .call(&world.get(&run, "summary").await?, "strip", Args::default())
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.kanban_db_context:_ctx_cap",
                            Args::new([world.get(&run, "summary").await?]),
                        )
                        .await?]),
                    )
                    .await?;
            } else if world.is_true(&world.get(&pt, "result").await?).await? {
                world
                    .call(
                        &lines,
                        "append",
                        Args::new([call(
                            world,
                            "hermes_cli.kanban_db_context:_ctx_cap",
                            Args::new([world.get(&pt, "result").await?]),
                        )
                        .await?]),
                    )
                    .await?;
            } else {
                world
                    .call(&lines, "append", Args::new([text("(no result recorded)")]))
                    .await?;
            }
            let meta_line = if !run.is_none() {
                call(
                    world,
                    "hermes_cli.kanban_db_context:_ctx_metadata_line",
                    Args::new([world.get(&run, "metadata").await?]),
                )
                .await?
            } else {
                Val::None
            };
            if world.is_true(&meta_line).await? {
                world
                    .call(&lines, "append", Args::new([meta_line.clone()]))
                    .await?;
            }
            world.call(&lines, "append", Args::new([text("")])).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_context:_ctx_parent_results.<locals>.<lambda>`
fn ctx_parent_results_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let r = locals.take("r");
        Ok(world.get(&r, "started_at").await?)
    })
}

/// `hermes_cli.kanban_db_context:_ctx_role_history`
fn ctx_role_history(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let conn = locals.take("conn");
        let task = locals.take("task");
        let now = locals.take("now");
        if !(world.is_true(&world.get(&task, "assignee").await?).await?) {
            return Ok(Val::None);
        }
        let role_rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT t.id, t.title, r.summary, r.ended_at FROM task_runs r JOIN tasks t ON r.task_id = t.id WHERE r.profile = ? AND r.task_id != ?   AND r.outcome = 'completed' ORDER BY r.ended_at DESC LIMIT 5"), Val::tuple([world.get(&task, "assignee").await?, world.get(&task, "id").await?])])).await?, "fetchall", Args::default()).await?;
        if !world.is_true(&role_rows).await? {
            return Ok(Val::None);
        }
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("## Recent work by @");
                    shown_1 += &shown(world, &world.get(&task, "assignee").await?, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
        let mut each_2 = Each::of(world, &role_rows).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let row = thing_3;
            let first = {
                let first_4 = world
                    .call(
                        &world.look_up("hermes_cli.kanban_db_context:_kb").await?,
                        "_first_line",
                        Args::new([item(world, &row, &text("summary")).await?, Val::Int(200)]),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("(no summary)")
                }
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("- ");
                        shown_5 +=
                            &shown(world, &item(world, &row, &text("id")).await?, ' ', "").await?;
                        shown_5.push_str(" — ");
                        shown_5 +=
                            &shown(world, &item(world, &row, &text("title")).await?, ' ', "")
                                .await?;
                        shown_5.push_str(" (");
                        shown_5 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_db_context:_ctx_stamp",
                                Args::new([
                                    {
                                        let first_6 = world
                                            .call(
                                                &world
                                                    .look_up("hermes_cli.kanban_db_context:_kb")
                                                    .await?,
                                                "_to_epoch",
                                                Args::new([
                                                    item(world, &row, &text("ended_at")).await?
                                                ]),
                                            )
                                            .await?;
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            Val::Int(0)
                                        }
                                    },
                                    now.clone(),
                                ]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_5.push_str("): ");
                        shown_5 += &shown(world, &first, ' ', "").await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
        }
        world.call(&lines, "append", Args::new([text("")])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_db_context:_ctx_comments`
fn ctx_comments(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lines = locals.take("lines");
        let comments = locals.take("comments");
        let now = locals.take("now");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_db_context:_ctx_tail",
                Args::new([
                    comments.clone(),
                    world
                        .look_up("hermes_cli.kanban_db_context:_CTX_MAX_COMMENTS")
                        .await?,
                    text("comment"),
                ]),
            )
            .await?,
        )
        .await?;
        let shown_ = part_1;
        let omitted_note = part_2;
        if !world.is_true(&shown_).await? {
            return Ok(Val::None);
        }
        world
            .call(&lines, "append", Args::new([text("## Comment thread")]))
            .await?;
        if world.is_true(&omitted_note).await? {
            world
                .call(&lines, "append", Args::new([omitted_note.clone()]))
                .await?;
        }
        let mut each_3 = Each::of(world, &shown_).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let c = thing_4;
            let safe_author = world
                .call(
                    &{
                        let first_5 = world.get(&c, "author").await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            text("")
                        }
                    },
                    "replace",
                    Args::new([text("`"), text("")]),
                )
                .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("comment from worker `");
                        shown_6 += &shown(world, &safe_author, ' ', "").await?;
                        shown_6.push_str("` at ");
                        shown_6 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_db_context:_ctx_stamp",
                                Args::new([world.get(&c, "created_at").await?, now.clone()]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(":");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            world
                .call(
                    &lines,
                    "append",
                    Args::new([call(
                        world,
                        "hermes_cli.kanban_db_context:_ctx_cap",
                        Args::new([
                            world.get(&c, "body").await?,
                            world
                                .look_up("hermes_cli.kanban_db_context:_CTX_MAX_COMMENT_BYTES")
                                .await?,
                        ]),
                    )
                    .await?]),
                )
                .await?;
            world.call(&lines, "append", Args::new([text("")])).await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_db_context:_relative_age", relative_age),
    code!("hermes_cli.kanban_db_context:_ctx_cap", ctx_cap),
    code!("hermes_cli.kanban_db_context:_ctx_stamp", ctx_stamp),
    code!(
        "hermes_cli.kanban_db_context:_ctx_metadata_line",
        ctx_metadata_line
    ),
    code!("hermes_cli.kanban_db_context:_ctx_tail", ctx_tail),
    code!("hermes_cli.kanban_db_context:_ctx_header", ctx_header),
    code!(
        "hermes_cli.kanban_db_context:_ctx_attachments",
        ctx_attachments
    ),
    code!(
        "hermes_cli.kanban_db_context:_ctx_prior_attempts",
        ctx_prior_attempts
    ),
    code!(
        "hermes_cli.kanban_db_context:_ctx_parent_results",
        ctx_parent_results
    ),
    code!(
        "hermes_cli.kanban_db_context:_ctx_parent_results.<locals>.<lambda>",
        ctx_parent_results_lambda
    ),
    code!(
        "hermes_cli.kanban_db_context:_ctx_role_history",
        ctx_role_history
    ),
    code!("hermes_cli.kanban_db_context:_ctx_comments", ctx_comments),
];
