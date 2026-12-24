//! `hermes_cli.kanban_ops` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_ops:_kanban_config`
fn kanban_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let cfg = world
                .call(&load_config, "__call__", Args::default())
                .await?;
            return Ok(Flow::Return({
                let first_2 = if world
                    .is_instance(&cfg, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(
                            &cfg,
                            "get",
                            Args::new([text("kanban"), NewDict::default().done()]),
                        )
                        .await?
                } else {
                    NewDict::default().done()
                };
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_ops:_poll_loop`
fn poll_loop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let interval = locals.take("interval");
        let tick = locals.take("tick");
        let mut done_1 = block(async {
            loop {
                world.call(&tick, "__call__", Args::default()).await?;
                call(
                    world,
                    "time:sleep",
                    Args::new([call(
                        world,
                        "builtins:max",
                        Args::new([Val::Float(0.1), interval.clone()]),
                    )
                    .await?]),
                )
                .await?;
            }
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:KeyboardInterrupt")?).await? {
                done_1 = block(async {
                    call(world, "builtins:print", Args::new([text("\n(stopped)")])).await?;
                    return Ok(Flow::Return(Val::Int(0)));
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

/// `hermes_cli.kanban_ops:_cmd_tail`
fn cmd_tail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let last_id = Shared::of(Val::Int(0));
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("Tailing events for ");
                shown_1 +=
                    &shown(world, &world.get(&args_.get(), "task_id").await?, ' ', "").await?;
                shown_1.push_str(". Ctrl-C to stop.");
                Val::from(shown_1)
            }]),
        )
        .await?;
        let tick = world.closure(
            "hermes_cli.kanban_ops:_cmd_tail.<locals>.tick",
            &[],
            cmd_tail_tick,
            vec![],
            &[("args", &args_), ("last_id", &last_id)],
        );
        call(
            world,
            "hermes_cli.kanban_ops:_poll_loop",
            Args::new([world.get(&args_.get(), "interval").await?, tick.clone()]),
        )
        .await
    })
}

/// `hermes_cli.kanban_ops:_cmd_tail.<locals>.tick`
fn cmd_tail_tick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let last_id = locals.shared("last_id");
        let mut events = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_ops:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            events = world
                .call(
                    &world.look_up("hermes_cli.kanban_ops:kb").await?,
                    "list_events",
                    Args::new([conn.clone(), world.get(&args_.get(), "task_id").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut pl = Val::None;
        let mut each_4 = Each::of(world, &events).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let e = thing_5;
            if ordered(
                world,
                &world.get(&e, "id").await?,
                &last_id.get(),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                pl = if world.is_true(&world.get(&e, "payload").await?).await? {
                    {
                        let mut shown_6 = String::new();
                        shown_6.push_str(" ");
                        shown_6 += &shown(world, &world.get(&e, "payload").await?, ' ', "").await?;
                        Val::from(shown_6)
                    }
                } else {
                    text("")
                };
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("[");
                        shown_7 += &shown(
                            world,
                            &call(
                                world,
                                "hermes_cli.kanban_ops:_fmt_ts",
                                Args::new([world.get(&e, "created_at").await?]),
                            )
                            .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_7.push_str("] ");
                        shown_7 += &shown(world, &world.get(&e, "kind").await?, ' ', "").await?;
                        shown_7 += &shown(world, &pl, ' ', "").await?;
                        Val::from(shown_7)
                    }])
                    .with("flush", Val::Bool(true)),
                )
                .await?;
                last_id.set(world.get(&e, "id").await?);
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_ops:_cmd_dispatch`
fn cmd_dispatch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let caps = world
            .call(
                &world.look_up("hermes_cli.kanban_ops:kbd").await?,
                "resolve_dispatch_caps",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("max"), Val::None]),
                )
                .await?]),
            )
            .await?;
        let mut res = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_ops:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            res = world
                .call(
                    &world.look_up("hermes_cli.kanban_ops:kbd").await?,
                    "dispatch_once",
                    Args::new([conn.clone()])
                        .with("dry_run", world.get(&args_, "dry_run").await?)
                        .with(
                            "failure_limit",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    args_.clone(),
                                    text("failure_limit"),
                                    world
                                        .get(
                                            &world.look_up("hermes_cli.kanban_ops:kbd").await?,
                                            "DEFAULT_FAILURE_LIMIT",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                        )
                        .all_named(&caps, world)
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.kanban_ops:_print_json",
                Args::new([{
                    let new_4 = NewDict::default();
                    new_4
                        .all(
                            &{
                                let new_5 = NewDict::default();
                                let mut each_6 = Each::of(
                                    world,
                                    &Val::tuple([
                                        text("reclaimed"),
                                        text("crashed"),
                                        text("timed_out"),
                                        text("stale"),
                                        text("auto_blocked"),
                                        text("promoted"),
                                        text("reaped_terminal_workers"),
                                    ]),
                                )
                                .await?;
                                while let Some(thing_7) = each_6.next(world).await? {
                                    let k = thing_7;
                                    new_5.put(
                                        k.clone(),
                                        call(
                                            world,
                                            "builtins:getattr",
                                            Args::new([res.clone(), k.clone()]),
                                        )
                                        .await?,
                                    );
                                }
                                new_5.done()
                            },
                            world,
                        )
                        .await?;
                    new_4.put(
                        text("spawned"),
                        list({
                            let mut all_8 = Vec::new();
                            let mut each_9 =
                                Each::of(world, &world.get(&res, "spawned").await?).await?;
                            while let Some(thing_10) = each_9.next(world).await? {
                                let [part_11, part_12, part_13] = unpack(world, &thing_10).await?;
                                let tid_2 = part_11;
                                let who_2 = part_12;
                                let ws_2 = part_13;
                                all_8.push({
                                    let new_14 = NewDict::default();
                                    new_14.put(text("task_id"), tid_2.clone());
                                    new_14.put(text("assignee"), who_2.clone());
                                    new_14.put(text("workspace"), ws_2.clone());
                                    new_14.done()
                                });
                            }
                            all_8
                        }),
                    );
                    new_4.put(
                        text("skipped_unassigned"),
                        world.get(&res, "skipped_unassigned").await?,
                    );
                    new_4.put(
                        text("skipped_nonspawnable"),
                        world.get(&res, "skipped_nonspawnable").await?,
                    );
                    new_4.put(
                        text("skipped_per_profile_capped"),
                        list({
                            let mut all_15 = Vec::new();
                            let mut each_16 = Each::of(
                                world,
                                &world.get(&res, "skipped_per_profile_capped").await?,
                            )
                            .await?;
                            while let Some(thing_17) = each_16.next(world).await? {
                                let [part_18, part_19, part_20] = unpack(world, &thing_17).await?;
                                let tid_2 = part_18;
                                let who_2 = part_19;
                                let current_2 = part_20;
                                all_15.push({
                                    let new_21 = NewDict::default();
                                    new_21.put(text("task_id"), tid_2.clone());
                                    new_21.put(text("assignee"), who_2.clone());
                                    new_21.put(text("current"), current_2.clone());
                                    new_21.done()
                                });
                            }
                            all_15
                        }),
                    );
                    new_4.put(
                        text("auto_assigned_default"),
                        world.get(&res, "auto_assigned_default").await?,
                    );
                    new_4.put(
                        text("respawn_guarded"),
                        list({
                            let mut all_22 = Vec::new();
                            let mut each_23 =
                                Each::of(world, &world.get(&res, "respawn_guarded").await?).await?;
                            while let Some(thing_24) = each_23.next(world).await? {
                                let [part_25, part_26] = unpack(world, &thing_24).await?;
                                let tid_2 = part_25;
                                let reason_2 = part_26;
                                all_22.push({
                                    let new_27 = NewDict::default();
                                    new_27.put(text("task_id"), tid_2.clone());
                                    new_27.put(text("reason"), reason_2.clone());
                                    new_27.done()
                                });
                            }
                            all_22
                        }),
                    );
                    new_4.put(text("rate_limited"), world.get(&res, "rate_limited").await?);
                    new_4.put(
                        text("skipped_locked"),
                        world.get(&res, "skipped_locked").await?,
                    );
                    new_4.put(
                        text("memory_pressure"),
                        world.get(&res, "memory_pressure").await?,
                    );
                    new_4.done()
                }])
                .with("ascii", Val::Bool(true)),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_28 = String::new();
                shown_28.push_str("Reclaimed:    ");
                shown_28 += &shown(world, &world.get(&res, "reclaimed").await?, ' ', "").await?;
                Val::from(shown_28)
            }]),
        )
        .await?;
        if world
            .is_true(&world.get(&res, "reaped_terminal_workers").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_29 = String::new();
                    shown_29.push_str("Reaped workers of finished tasks: ");
                    shown_29 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&res, "reaped_terminal_workers").await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_29)
                }]),
            )
            .await?;
        }
        let mut each_30 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("Crashed:     "), world.get(&res, "crashed").await?]),
                Val::tuple([text("Timed out:   "), world.get(&res, "timed_out").await?]),
                Val::tuple([text("Stale:       "), world.get(&res, "stale").await?]),
                Val::tuple([
                    text("Auto-blocked:"),
                    world.get(&res, "auto_blocked").await?,
                ]),
            ]),
        )
        .await?;
        while let Some(thing_31) = each_30.next(world).await? {
            let [part_32, part_33] = unpack(world, &thing_31).await?;
            let label = part_32;
            let items = part_33;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_34 = String::new();
                    shown_34 += &shown(world, &label, ' ', "").await?;
                    shown_34.push_str(" ");
                    shown_34 += &shown(
                        world,
                        &call(world, "builtins:len", Args::new([items.clone()])).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_34)
                }]),
            )
            .await?;
            if world.is_true(&items).await? {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_35 = String::new();
                        shown_35.push_str("  ");
                        shown_35 += &shown(
                            world,
                            &world
                                .call(&text(", "), "join", Args::new([items.clone()]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_35)
                    }]),
                )
                .await?;
            }
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_36 = String::new();
                shown_36.push_str("Promoted:     ");
                shown_36 += &shown(world, &world.get(&res, "promoted").await?, ' ', "").await?;
                Val::from(shown_36)
            }]),
        )
        .await?;
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_37 = String::new();
                shown_37.push_str("Spawned:      ");
                shown_37 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world.get(&res, "spawned").await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_37)
            }]),
        )
        .await?;
        let tag = if world.is_true(&world.get(&args_, "dry_run").await?).await? {
            text(" (dry)")
        } else {
            text("")
        };
        let mut tid = Val::None;
        let mut who = Val::None;
        let mut each_38 = Each::of(world, &world.get(&res, "spawned").await?).await?;
        while let Some(thing_39) = each_38.next(world).await? {
            let [part_40, part_41, part_42] = unpack(world, &thing_39).await?;
            tid = part_40;
            who = part_41;
            let ws = part_42;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_43 = String::new();
                    shown_43.push_str("  - ");
                    shown_43 += &shown(world, &tid, ' ', "").await?;
                    shown_43.push_str("  ->  ");
                    shown_43 += &shown(world, &who, ' ', "").await?;
                    shown_43.push_str("  @ ");
                    shown_43 += &shown(
                        world,
                        &{
                            let first_44 = ws.clone();
                            if world.is_true(&first_44).await? {
                                first_44
                            } else {
                                text("-")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_43 += &shown(world, &tag, ' ', "").await?;
                    Val::from(shown_43)
                }]),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&res, "auto_assigned_default").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_45 = String::new();
                    shown_45.push_str("Auto-assigned to kanban.default_assignee=");
                    shown_45 += &shown(
                        world,
                        &item(world, &caps, &text("default_assignee")).await?,
                        'r',
                        "",
                    )
                    .await?;
                    shown_45.push_str(": ");
                    shown_45 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&res, "auto_assigned_default").await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_45)
                }]),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&res, "skipped_unassigned").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_46 = String::new();
                    shown_46.push_str("Skipped (unassigned): ");
                    shown_46 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&res, "skipped_unassigned").await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_46)
                }]),
            )
            .await?;
        }
        let mut each_47 =
            Each::of(world, &world.get(&res, "skipped_per_profile_capped").await?).await?;
        while let Some(thing_48) = each_47.next(world).await? {
            let [part_49, part_50, part_51] = unpack(world, &thing_48).await?;
            tid = part_49;
            who = part_50;
            let current = part_51;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_52 = String::new();
                    shown_52.push_str("Deferred (");
                    shown_52 += &shown(world, &who, ' ', "").await?;
                    shown_52.push_str(" at per-profile cap, ");
                    shown_52 += &shown(world, &current, ' ', "").await?;
                    shown_52.push_str(" running): ");
                    shown_52 += &shown(world, &tid, ' ', "").await?;
                    Val::from(shown_52)
                }]),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&res, "skipped_nonspawnable").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_53 = String::new();
                    shown_53.push_str("Skipped (non-spawnable assignee — terminal lane, OK): ");
                    shown_53 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&res, "skipped_nonspawnable").await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_53)
                }]),
            )
            .await?;
        }
        let mut each_54 = Each::of(world, &world.get(&res, "respawn_guarded").await?).await?;
        while let Some(thing_55) = each_54.next(world).await? {
            let [part_56, part_57] = unpack(world, &thing_55).await?;
            tid = part_56;
            let reason = part_57;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_58 = String::new();
                    shown_58.push_str("Guarded (");
                    shown_58 += &shown(world, &reason, ' ', "").await?;
                    shown_58.push_str("): ");
                    shown_58 += &shown(world, &tid, ' ', "").await?;
                    Val::from(shown_58)
                }]),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&res, "rate_limited").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_59 = String::new();
                    shown_59.push_str("Rate-limited (released to ready, no failure counted): ");
                    shown_59 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&res, "rate_limited").await?]),
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_59)
                }]),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&res, "skipped_locked").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "Skipped: another dispatcher holds this board's lock (no writes this tick)",
                )]),
            )
            .await?;
        }
        if world
            .is_true(&world.get(&res, "memory_pressure").await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_60 = String::new();
                    shown_60.push_str("Memory pressure ");
                    shown_60 +=
                        &shown(world, &world.get(&res, "memory_pressure").await?, ' ', "").await?;
                    shown_60.push_str(": new workers restricted this tick");
                    Val::from(shown_60)
                }]),
            )
            .await?;
        }
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_ops:_cmd_daemon`
fn cmd_daemon(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("force"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.kanban_ops:_err",
                Args::new([
                    world
                        .look_up("hermes_cli.kanban_ops:_DAEMON_DEPRECATED")
                        .await?,
                    Val::Int(2),
                ]),
            )
            .await;
        }
        world
            .call(
                &world.look_up("hermes_cli.kanban_ops:kb").await?,
                "init_db",
                Args::default(),
            )
            .await?;
        let pidfile = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("pidfile"), Val::None]),
        )
        .await?;
        if world.is_true(&pidfile).await? {
            let mut done_1 = block(async {
                world
                    .call(
                        &world
                            .get(
                                &call(
                                    world,
                                    "hermes_cli.kanban_ops:Path",
                                    Args::new([pidfile.clone()]),
                                )
                                .await?,
                                "parent",
                            )
                            .await?,
                        "mkdir",
                        Args::default()
                            .with("parents", Val::Bool(true))
                            .with("exist_ok", Val::Bool(true)),
                    )
                    .await?;
                world
                    .call(
                        &call(
                            world,
                            "hermes_cli.kanban_ops:Path",
                            Args::new([pidfile.clone()]),
                        )
                        .await?,
                        "write_text",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([call(world, "os:getpid", Args::default()).await?]),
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
                        call(
                            world,
                            "builtins:print",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("warning: could not write pidfile ");
                                shown_3 += &shown(world, &pidfile, ' ', "").await?;
                                shown_3.push_str(": ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }])
                            .with("file", world.look_up("sys:stderr").await?),
                        )
                        .await?;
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
        }
        let verbose = Shared::of(
            call(
                world,
                "builtins:bool",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("verbose"), Val::Bool(false)]),
                )
                .await?]),
            )
            .await?,
        );
        call(world, "builtins:print", Args::new([{ let mut shown_4 = String::new();
shown_4.push_str("Kanban dispatcher running STANDALONE via --force (interval=");
shown_4 += &shown(world, &world.get(&args_, "interval").await?, ' ', "").await?;
shown_4.push_str("s, pid=");
shown_4 += &shown(world, &call(world, "os:getpid", Args::default()).await?, ' ', "").await?;
shown_4.push_str("). Ctrl-C to stop. NOTE: if a gateway is also running with dispatch_in_gateway=true (default), you have two dispatchers racing for claims.");
Val::from(shown_4) }]).with("file", world.look_up("sys:stderr").await?)).await?;
        let health_window = Shared::of(Val::Int(6));
        let health_state = Shared::of({
            let new_5 = NewDict::default();
            new_5.put(text("bad_ticks"), Val::Int(0));
            new_5.put(text("last_warn_at"), Val::Int(0));
            new_5.done()
        });
        let ready_queue_nonempty = Shared::of(world.closure(
            "hermes_cli.kanban_ops:_cmd_daemon.<locals>._ready_queue_nonempty",
            &[],
            cmd_daemon_ready_queue_nonempty,
            vec![],
            &[],
        ));
        let on_tick = world.closure(
            "hermes_cli.kanban_ops:_cmd_daemon.<locals>._on_tick",
            &[],
            cmd_daemon_on_tick,
            vec![Param {
                name: "res",
                kind: "",
                default: None,
            }],
            &[
                ("HEALTH_WINDOW", &health_window),
                ("_ready_queue_nonempty", &ready_queue_nonempty),
                ("health_state", &health_state),
                ("verbose", &verbose),
            ],
        );
        let done_6 = block(async {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_ops:kbd").await?,
                    "run_daemon",
                    Args::default()
                        .with("interval", world.get(&args_, "interval").await?)
                        .with("max_spawn", world.get(&args_, "max").await?)
                        .with(
                            "failure_limit",
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([
                                    args_.clone(),
                                    text("failure_limit"),
                                    world
                                        .get(
                                            &world.look_up("hermes_cli.kanban_ops:kbd").await?,
                                            "DEFAULT_FAILURE_LIMIT",
                                        )
                                        .await?,
                                ]),
                            )
                            .await?,
                        )
                        .with("on_tick", on_tick.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        let end_7 = block(async {
            if world.is_true(&pidfile).await? {
                let mut done_8 = block(async {
                    world
                        .call(
                            &call(
                                world,
                                "hermes_cli.kanban_ops:Path",
                                Args::new([pidfile.clone()]),
                            )
                            .await?,
                            "unlink",
                            Args::default(),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_9) = &done_8 {
                    let error_9 = error_9.clone();
                    if takes(world, &error_9, &world.name("builtins:OSError")?).await? {
                        done_8 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_8? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_7 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_6? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:print",
            Args::new([text("(dispatcher stopped)")]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_ops:_cmd_daemon.<locals>._ready_queue_nonempty`
fn cmd_daemon_ready_queue_nonempty(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &world.look_up("hermes_cli.kanban_ops:kbc").await?,
                    "connect_closing",
                    Args::default(),
                )
                .await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let conn = entered_4;
                return Ok(Flow::Return(
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_ops:kbd").await?,
                            "has_spawnable_ready",
                            Args::new([conn.clone()]),
                        )
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `hermes_cli.kanban_ops:_cmd_daemon.<locals>._on_tick`
fn cmd_daemon_on_tick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let res = locals.take("res");
        let health_window = locals.shared("HEALTH_WINDOW");
        let ready_queue_nonempty = locals.shared("_ready_queue_nonempty");
        let health_state = locals.shared("health_state");
        let verbose = locals.shared("verbose");
        let ready_pending = {
            let first_1 = call(
                world,
                "builtins:bool",
                Args::new([world.get(&res, "skipped_unassigned").await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&ready_queue_nonempty.get(), "__call__", Args::default())
                    .await?
            }
        };
        if world.is_true(&ready_pending).await?
            && !(world.is_true(&world.get(&res, "spawned").await?).await?)
        {
            let own_2 = health_state.get();
            let index_3 = text("bad_ticks");
            let new = change(
                world,
                Op::Add,
                &item(world, &own_2, &index_3).await?,
                &Val::Int(1),
            )
            .await?;
            put_item(world, &own_2, &index_3, new).await?;
        } else {
            let new_4 = Val::Int(0);
            put_item(world, &health_state.get(), &text("bad_ticks"), new_4).await?;
        }
        if ordered(
            world,
            &item(world, &health_state.get(), &text("bad_ticks")).await?,
            &health_window.get(),
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            let now = call(
                world,
                "builtins:int",
                Args::new([call(world, "time:time", Args::default()).await?]),
            )
            .await?;
            if ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &item(world, &health_state.get(), &text("last_warn_at")).await?,
                )
                .await?,
                &Val::Int(300),
                std::cmp::Ordering::is_ge,
            )
            .await?
            {
                let mut held = world
                    .call(
                        &world.look_up("hermes_cli.kanban_ops:kbd").await?,
                        "describe_suppression",
                        Args::new([list(vec![res.clone()])]),
                    )
                    .await?;
                held = if world.is_true(&held).await? {
                    {
                        let mut shown_5 = String::new();
                        shown_5.push_str(" Last tick held back: ");
                        shown_5 += &shown(world, &held, ' ', "").await?;
                        shown_5.push_str(".");
                        Val::from(shown_5)
                    }
                } else {
                    text("")
                };
                call(world, "builtins:print", Args::new([{ let mut shown_6 = String::new();
shown_6.push_str("[");
shown_6 += &shown(world, &call(world, "hermes_cli.kanban_ops:_fmt_ts", Args::new([now.clone()])).await?, ' ', "").await?;
shown_6.push_str("] WARN dispatcher stuck: ready queue non-empty for ");
shown_6 += &shown(world, &item(world, &health_state.get(), &text("bad_ticks")).await?, ' ', "").await?;
shown_6.push_str(" consecutive ticks but 0 workers spawned successfully.");
shown_6 += &shown(world, &held, ' ', "").await?;
shown_6.push_str(" Check profile health (venv, PATH, credentials) and `hermes kanban list --status ready` / `hermes kanban list --status blocked` for recent spawn_failed tasks.");
Val::from(shown_6) }]).with("file", world.look_up("sys:stderr").await?).with("flush", Val::Bool(true))).await?;
                let new_7 = now.clone();
                put_item(world, &health_state.get(), &text("last_warn_at"), new_7).await?;
            }
        }
        if !world.is_true(&verbose.get()).await? {
            return Ok(Val::None);
        }
        let did_work = {
            let first_13 = world.get(&res, "reclaimed").await?;
            if world.is_true(&first_13).await? {
                first_13
            } else {
                {
                    let first_12 = world.get(&res, "crashed").await?;
                    if world.is_true(&first_12).await? {
                        first_12
                    } else {
                        {
                            let first_11 = world.get(&res, "timed_out").await?;
                            if world.is_true(&first_11).await? {
                                first_11
                            } else {
                                {
                                    let first_10 = world.get(&res, "promoted").await?;
                                    if world.is_true(&first_10).await? {
                                        first_10
                                    } else {
                                        {
                                            let first_9 = world.get(&res, "spawned").await?;
                                            if world.is_true(&first_9).await? {
                                                first_9
                                            } else {
                                                {
                                                    let first_8 =
                                                        world.get(&res, "auto_blocked").await?;
                                                    if world.is_true(&first_8).await? {
                                                        first_8
                                                    } else {
                                                        world.get(&res, "stale").await?
                                                    }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        };
        if world.is_true(&did_work).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_14 = String::new();
                    shown_14.push_str("[");
                    shown_14 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban_ops:_fmt_ts",
                            Args::new([call(
                                world,
                                "builtins:int",
                                Args::new([call(world, "time:time", Args::default()).await?]),
                            )
                            .await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_14.push_str("] reclaimed=");
                    shown_14 +=
                        &shown(world, &world.get(&res, "reclaimed").await?, ' ', "").await?;
                    shown_14.push_str(" crashed=");
                    shown_14 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&res, "crashed").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_14.push_str(" timed_out=");
                    shown_14 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&res, "timed_out").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_14.push_str(" stale=");
                    shown_14 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&res, "stale").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_14.push_str(" promoted=");
                    shown_14 += &shown(world, &world.get(&res, "promoted").await?, ' ', "").await?;
                    shown_14.push_str(" spawned=");
                    shown_14 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&res, "spawned").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_14.push_str(" auto_blocked=");
                    shown_14 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&res, "auto_blocked").await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_14)
                }])
                .with("flush", Val::Bool(true)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_ops:_cmd_watch`
fn cmd_watch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let kinds = Shared::of(
            if world
                .is_true(&world.get(&args_.get(), "kinds").await?)
                .await?
            {
                set(world, {
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &world.get(&args_.get(), "kinds").await?,
                                "split",
                                Args::new([text(",")]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let k = thing_3;
                        if !(world
                            .is_true(&world.call(&k, "strip", Args::default()).await?)
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(world.call(&k, "strip", Args::default()).await?);
                    }
                    all_1
                })
                .await?
            } else {
                Val::None
            },
        );
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("Watching kanban events (initial board '");
                shown_4 += &shown(
                    world,
                    &world
                        .call(
                            &world.look_up("hermes_cli.kanban_ops:kb").await?,
                            "get_current_board",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str("'). Ctrl-C to stop.");
                Val::from(shown_4)
            }])
            .with("flush", Val::Bool(true)),
        )
        .await?;
        let cursor = Shared::of(Val::None);
        let scope_5 = world
            .call(
                &world.look_up("hermes_cli.kanban_ops:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let conn = entered_7;
            cursor.set(
                call(
                    world,
                    "builtins:int",
                    Args::new([item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &conn,
                                        "execute",
                                        Args::new([text(
                                            "SELECT COALESCE(MAX(id), 0) AS m FROM task_events",
                                        )]),
                                    )
                                    .await?,
                                "fetchone",
                                Args::default(),
                            )
                            .await?,
                        &text("m"),
                    )
                    .await?]),
                )
                .await?,
            );
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let tick = world.closure(
            "hermes_cli.kanban_ops:_cmd_watch.<locals>.tick",
            &[],
            cmd_watch_tick,
            vec![],
            &[("args", &args_), ("cursor", &cursor), ("kinds", &kinds)],
        );
        call(
            world,
            "hermes_cli.kanban_ops:_poll_loop",
            Args::new([world.get(&args_.get(), "interval").await?, tick.clone()]),
        )
        .await
    })
}

/// `hermes_cli.kanban_ops:_cmd_watch.<locals>.tick`
fn cmd_watch_tick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.shared("args");
        let cursor = locals.shared("cursor");
        let kinds = locals.shared("kinds");
        let mut rows = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_ops:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
let conn = entered_3;
rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT e.id, e.task_id, e.kind, e.payload, e.created_at,        t.assignee, t.tenant FROM task_events e LEFT JOIN tasks t ON t.id = e.task_id WHERE e.id > ? ORDER BY e.id ASC LIMIT 200"), Val::tuple([cursor.get()])])).await?, "fetchall", Args::default()).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut payload = Val::None;
        let mut each_4 = Each::of(world, &rows).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let r = thing_5;
            cursor.set(
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        cursor.get(),
                        call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &r, &text("id")).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            );
            if (world.is_true(&kinds.get()).await?
                && (!contains(world, &kinds.get(), &item(world, &r, &text("kind")).await?).await?))
                || (world
                    .is_true(&world.get(&args_.get(), "assignee").await?)
                    .await?
                    && (!equal(
                        world,
                        &item(world, &r, &text("assignee")).await?,
                        &world.get(&args_.get(), "assignee").await?,
                    )
                    .await?))
                || (world
                    .is_true(&world.get(&args_.get(), "tenant").await?)
                    .await?
                    && (!equal(
                        world,
                        &item(world, &r, &text("tenant")).await?,
                        &world.get(&args_.get(), "tenant").await?,
                    )
                    .await?))
            {
                continue;
            }
            let mut done_6 = block(async {
                payload = if world
                    .is_true(&item(world, &r, &text("payload")).await?)
                    .await?
                {
                    call(
                        world,
                        "json:loads",
                        Args::new([item(world, &r, &text("payload")).await?]),
                    )
                    .await?
                } else {
                    Val::None
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    done_6 = block(async {
                        payload = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let pl = if world.is_true(&payload).await? {
                {
                    let mut shown_8 = String::new();
                    shown_8.push_str(" ");
                    shown_8 += &shown(world, &payload, ' ', "").await?;
                    Val::from(shown_8)
                }
            } else {
                text("")
            };
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_9 = String::new();
                    shown_9.push_str("[");
                    shown_9 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban_ops:_fmt_ts",
                            Args::new([world
                                .call(
                                    &world.look_up("hermes_cli.kanban_ops:kb").await?,
                                    "_to_epoch",
                                    Args::new([item(world, &r, &text("created_at")).await?]),
                                )
                                .await?]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9.push_str("] ");
                    shown_9 += &shown(world, &item(world, &r, &text("task_id")).await?, ' ', "10s")
                        .await?;
                    shown_9.push_str(" ");
                    shown_9 +=
                        &shown(world, &item(world, &r, &text("kind")).await?, ' ', "18s").await?;
                    shown_9.push_str(" (@");
                    shown_9 += &shown(
                        world,
                        &{
                            let first_10 = item(world, &r, &text("assignee")).await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                text("-")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    shown_9.push_str(")");
                    shown_9 += &shown(world, &pl, ' ', "").await?;
                    Val::from(shown_9)
                }])
                .with("flush", Val::Bool(true)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_ops:_cmd_gc`
fn cmd_gc(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let shutil = world.look_up("shutil").await?;
        let event_days = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("event_retention_days"), Val::Int(30)]),
        )
        .await?;
        let log_days = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("log_retention_days"), Val::Int(30)]),
        )
        .await?;
        if (ordered(world, &event_days, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
            || (ordered(world, &log_days, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return call(
                world,
                "hermes_cli.kanban_ops:_err",
                Args::new([
                    text("kanban gc: retention days must be >= 0 (0 disables that sweep)"),
                    Val::Int(2),
                ]),
            )
            .await;
        }
        let scratch_root = world
            .call(
                &world.look_up("hermes_cli.kanban_ops:kb").await?,
                "workspaces_root",
                Args::default(),
            )
            .await?;
        let mut removed_ws = Val::Int(0);
        let mut conn = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_ops:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
conn = entered_3;
let rows = world.call(&world.call(&conn, "execute", Args::new([text("SELECT id, workspace_kind, workspace_path, branch_name FROM tasks WHERE status = 'archived'")])).await?, "fetchall", Args::default()).await?;
let mut wt_path = Val::None;
let mut each_4 = Each::of(world, &rows).await?;
while let Some(thing_5) = each_4.next(world).await? {
let row = thing_5;
if equal(world, &item(world, &row, &text("workspace_kind")).await?, &text("worktree")).await? {
wt_path = item(world, &row, &text("workspace_path")).await?;
if world.is_true(&wt_path).await? && world.is_true(&world.call(&call(world, "hermes_cli.kanban_ops:Path", Args::new([wt_path.clone()])).await?, "is_dir", Args::default()).await?).await? {
if world.is_true(&world.call(&world.look_up("hermes_cli.kanban_ops:kbw").await?, "_defer_shared_worktree_cleanup", Args::new([conn.clone(), item(world, &row, &text("id")).await?, wt_path.clone()])).await?).await? {
continue;
}
world.call(&world.look_up("hermes_cli.kanban_ops:kbw").await?, "_cleanup_worktree_workspace", Args::new([item(world, &row, &text("id")).await?, wt_path.clone(), item(world, &row, &text("branch_name")).await?])).await?;
if !(world.is_true(&world.call(&call(world, "hermes_cli.kanban_ops:Path", Args::new([wt_path.clone()])).await?, "is_dir", Args::default()).await?).await?) {
removed_ws = change(world, Op::Add, &removed_ws, &Val::Int(1)).await?;
}
}
continue;
}
if !equal(world, &item(world, &row, &text("workspace_kind")).await?, &text("scratch")).await? {
continue;
}
let path = call(world, "hermes_cli.kanban_ops:Path", Args::new([{ let first_6 = item(world, &row, &text("workspace_path")).await?;
if world.is_true(&first_6).await? { first_6 } else { op(world, Op::Div, &scratch_root, &item(world, &row, &text("id")).await?).await? } }])).await?;
if !(world.is_true(&world.call(&path, "is_dir", Args::default()).await?).await?) || world.is_true(&world.call(&path, "is_symlink", Args::default()).await?).await? || !(world.is_true(&world.call(&world.look_up("hermes_cli.kanban_ops:kbw").await?, "_is_managed_scratch_path", Args::new([path.clone()])).await?).await?) {
continue;
}
if world.is_true(&world.call(&world.look_up("hermes_cli.kanban_ops:kbw").await?, "_defer_shared_workspace_cleanup", Args::new([conn.clone(), item(world, &row, &text("id")).await?, path.clone()])).await?).await? {
continue;
}
world.call(&shutil, "rmtree", Args::new([path.clone()]).with("ignore_errors", Val::Bool(true))).await?;
if !(world.is_true(&world.call(&path, "exists", Args::default()).await?).await?) {
removed_ws = change(world, Op::Add, &removed_ws, &Val::Int(1)).await?;
}
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut removed_events = Val::Int(0);
        if world.is_true(&event_days).await? {
            let scope_7 = world
                .call(
                    &world.look_up("hermes_cli.kanban_ops:kbc").await?,
                    "connect_closing",
                    Args::default(),
                )
                .await?;
            let entered_9 = enter(world, &scope_7).await?;
            let done_8 = block(async {
                conn = entered_9;
                removed_events = world
                    .call(
                        &world.look_up("hermes_cli.kanban_ops:kb").await?,
                        "gc_events",
                        Args::new([conn.clone()]).with(
                            "older_than_seconds",
                            op(
                                world,
                                Op::Mul,
                                &op(world, Op::Mul, &event_days, &Val::Int(24)).await?,
                                &Val::Int(3600),
                            )
                            .await?,
                        ),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let removed_logs = if world.is_true(&log_days).await? {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_ops:kb").await?,
                    "gc_worker_logs",
                    Args::default().with(
                        "older_than_seconds",
                        op(
                            world,
                            Op::Mul,
                            &op(world, Op::Mul, &log_days, &Val::Int(24)).await?,
                            &Val::Int(3600),
                        )
                        .await?,
                    ),
                )
                .await?
        } else {
            Val::Int(0)
        };
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_10 = String::new();
                shown_10.push_str("GC complete: ");
                shown_10 += &shown(world, &removed_ws, ' ', "").await?;
                shown_10.push_str(" workspace(s), ");
                shown_10 += &shown(world, &removed_events, ' ', "").await?;
                shown_10.push_str(" event row(s), ");
                shown_10 += &shown(world, &removed_logs, ' ', "").await?;
                shown_10.push_str(" log file(s) removed");
                Val::from(shown_10)
            }]),
        )
        .await?;
        Ok(Val::Int(0))
    })
}

/// `hermes_cli.kanban_ops:_cmd_repair`
fn cmd_repair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let mut report = Val::None;
        let mut done_1 = block(async {
            report = world
                .call(
                    &world.look_up("hermes_cli.kanban_ops:kbc").await?,
                    "repair_db",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.kanban_ops:_err",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("kanban repair: ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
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
        if world
            .is_true(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([args_.clone(), text("json"), Val::Bool(false)]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.kanban_ops:_print_json",
                Args::new([{
                    let new_4 = NewDict::default();
                    new_4.put(text("status"), world.get(&report, "status").await?);
                    new_4.put(
                        text("db_path"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([world.get(&report, "db_path").await?]),
                        )
                        .await?,
                    );
                    new_4.put(text("messages"), world.get(&report, "messages").await?);
                    new_4.put(
                        text("post_repair_messages"),
                        world.get(&report, "post_repair_messages").await?,
                    );
                    new_4.put(
                        text("backup_path"),
                        if world
                            .is_true(&world.get(&report, "backup_path").await?)
                            .await?
                        {
                            call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&report, "backup_path").await?]),
                            )
                            .await?
                        } else {
                            Val::None
                        },
                    );
                    new_4.put(text("reindexed"), world.get(&report, "reindexed").await?);
                    new_4.done()
                }])
                .with("ascii", Val::Bool(true)),
            )
            .await?;
            return Ok(
                if contains(
                    world,
                    &set(world, vec![text("ok"), text("repaired"), text("missing")]).await?,
                    &world.get(&report, "status").await?,
                )
                .await?
                {
                    Val::Int(0)
                } else {
                    Val::Int(1)
                },
            );
        }
        if equal(
            world,
            &world.get(&report, "status").await?,
            &text("missing"),
        )
        .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_5 = String::new();
                    shown_5.push_str("No kanban DB at ");
                    shown_5 +=
                        &shown(world, &world.get(&report, "db_path").await?, ' ', "").await?;
                    shown_5.push_str(" — nothing to repair.");
                    Val::from(shown_5)
                }]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        if equal(world, &world.get(&report, "status").await?, &text("ok")).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_6 = String::new();
                    shown_6 +=
                        &shown(world, &world.get(&report, "db_path").await?, ' ', "").await?;
                    shown_6.push_str(": integrity_check ok — no repair needed.");
                    Val::from(shown_6)
                }]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        if equal(
            world,
            &world.get(&report, "status").await?,
            &text("repaired"),
        )
        .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_7 = String::new();
                    shown_7 +=
                        &shown(world, &world.get(&report, "db_path").await?, ' ', "").await?;
                    shown_7.push_str(": repaired.");
                    Val::from(shown_7)
                }]),
            )
            .await?;
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_8 = String::new();
                    shown_8.push_str("  reindexed: ");
                    shown_8 += &shown(
                        world,
                        &world
                            .call(
                                &text(", "),
                                "join",
                                Args::new([world.get(&report, "reindexed").await?]),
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
            if world
                .is_true(&world.get(&report, "backup_path").await?)
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([{
                        let mut shown_9 = String::new();
                        shown_9.push_str("  pre-repair backup: ");
                        shown_9 +=
                            &shown(world, &world.get(&report, "backup_path").await?, ' ', "")
                                .await?;
                        Val::from(shown_9)
                    }]),
                )
                .await?;
            }
            call(
                world,
                "builtins:print",
                Args::new([text("  integrity_check now ok.")]),
            )
            .await?;
            return Ok(Val::Int(0));
        }
        let err = world.closure(
            "hermes_cli.kanban_ops:_cmd_repair.<locals>.err",
            &[],
            cmd_repair_err,
            vec![Param {
                name: "line",
                kind: "",
                default: None,
            }],
            &[],
        );
        world
            .call(
                &err,
                "__call__",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10 +=
                        &shown(world, &world.get(&report, "db_path").await?, ' ', "").await?;
                    shown_10.push_str(": CORRUPT.");
                    Val::from(shown_10)
                }]),
            )
            .await?;
        let mut line = Val::None;
        let mut each_11 = Each::of(
            world,
            &item(
                world,
                &{
                    let first_13 = world.get(&report, "messages").await?;
                    if world.is_true(&first_13).await? {
                        first_13
                    } else {
                        list(vec![])
                    }
                },
                &slice(world, Val::None, Val::Int(10), Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_12) = each_11.next(world).await? {
            line = thing_12;
            world
                .call(
                    &err,
                    "__call__",
                    Args::new([{
                        let mut shown_14 = String::new();
                        shown_14.push_str("  ");
                        shown_14 += &shown(world, &line, ' ', "").await?;
                        Val::from(shown_14)
                    }]),
                )
                .await?;
        }
        if world
            .is_true(&world.get(&report, "reindexed").await?)
            .await?
        {
            world
                .call(
                    &err,
                    "__call__",
                    Args::new([{
                        let mut shown_15 = String::new();
                        shown_15.push_str("  REINDEX (");
                        shown_15 += &shown(
                            world,
                            &world
                                .call(
                                    &text(", "),
                                    "join",
                                    Args::new([world.get(&report, "reindexed").await?]),
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_15.push_str(") attempted but integrity_check is still failing:");
                        Val::from(shown_15)
                    }]),
                )
                .await?;
            let mut each_16 = Each::of(
                world,
                &item(
                    world,
                    &{
                        let first_18 = world.get(&report, "post_repair_messages").await?;
                        if world.is_true(&first_18).await? {
                            first_18
                        } else {
                            list(vec![])
                        }
                    },
                    &slice(world, Val::None, Val::Int(10), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_17) = each_16.next(world).await? {
                line = thing_17;
                world
                    .call(
                        &err,
                        "__call__",
                        Args::new([{
                            let mut shown_19 = String::new();
                            shown_19.push_str("    ");
                            shown_19 += &shown(world, &line, ' ', "").await?;
                            Val::from(shown_19)
                        }]),
                    )
                    .await?;
            }
        } else {
            world.call(&err, "__call__", Args::new([text("  Not an index-only failure — automatic REINDEX repair does not apply (fail-closed).")])).await?;
        }
        if world
            .is_true(&world.get(&report, "backup_path").await?)
            .await?
        {
            world
                .call(
                    &err,
                    "__call__",
                    Args::new([{
                        let mut shown_20 = String::new();
                        shown_20.push_str("  corrupt copy quarantined at: ");
                        shown_20 +=
                            &shown(world, &world.get(&report, "backup_path").await?, ' ', "")
                                .await?;
                        Val::from(shown_20)
                    }]),
                )
                .await?;
        }
        world.call(&err, "__call__", Args::new([text("  Recover manually (copy kanban.db aside FIRST, then run `sqlite3 <copy> \".recover\"` into a fresh file — never against the live path, a WAL-reset-vulnerable sqlite3 CLI can corrupt it further) or move the file aside to start a new board.")])).await?;
        Ok(Val::Int(1))
    })
}

/// `hermes_cli.kanban_ops:_cmd_repair.<locals>.err`
fn cmd_repair_err(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let line = locals.take("line");
        call(
            world,
            "builtins:print",
            Args::new([line.clone()]).with("file", world.look_up("sys:stderr").await?),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_ops:_kanban_config", kanban_config),
    code!("hermes_cli.kanban_ops:_poll_loop", poll_loop),
    code!("hermes_cli.kanban_ops:_cmd_tail", cmd_tail),
    code!("hermes_cli.kanban_ops:_cmd_dispatch", cmd_dispatch),
    code!("hermes_cli.kanban_ops:_cmd_daemon", cmd_daemon),
    code!("hermes_cli.kanban_ops:_cmd_watch", cmd_watch),
    code!("hermes_cli.kanban_ops:_cmd_gc", cmd_gc),
    code!("hermes_cli.kanban_ops:_cmd_repair", cmd_repair),
];
