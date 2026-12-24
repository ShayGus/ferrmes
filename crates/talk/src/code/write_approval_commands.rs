//! `hermes_cli.write_approval_commands` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.write_approval_commands:_fmt_state`
fn fmt_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        let on = world
            .call(
                &world
                    .look_up("hermes_cli.write_approval_commands:wa")
                    .await?,
                "write_approval_enabled",
                Args::new([subsystem.clone()]),
            )
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &subsystem, ' ', "").await?;
            shown_1.push_str(".write_approval = ");
            shown_1 += &shown(
                world,
                &if world.is_true(&on).await? {
                    text("on")
                } else {
                    text("off")
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.write_approval_commands:_fmt_pending_list`
fn fmt_pending_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        let records = world
            .call(
                &world
                    .look_up("hermes_cli.write_approval_commands:wa")
                    .await?,
                "list_pending",
                Args::new([subsystem.clone()]),
            )
            .await?;
        if !world.is_true(&records).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("No pending ");
                shown_1 += &shown(world, &subsystem, ' ', "").await?;
                shown_1.push_str(" writes.");
                Val::from(shown_1)
            });
        }
        let lines = list(vec![{
            let mut shown_2 = String::new();
            shown_2.push_str("Pending ");
            shown_2 += &shown(world, &subsystem, ' ', "").await?;
            shown_2.push_str(" writes (");
            shown_2 += &shown(
                world,
                &call(world, "builtins:len", Args::new([records.clone()])).await?,
                ' ',
                "",
            )
            .await?;
            shown_2.push_str("):");
            Val::from(shown_2)
        }]);
        let mut each_3 = Each::of(world, &records).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let r = thing_4;
            let origin = world
                .call(&r, "get", Args::new([text("origin"), text("foreground")]))
                .await?;
            let tag = if equal(world, &origin, &text("background_review")).await? {
                text(" [auto]")
            } else {
                text("")
            };
            world
                .call(
                    &lines,
                    "append",
                    Args::new([{
                        let mut shown_5 = String::new();
                        shown_5.push_str("  ");
                        shown_5 +=
                            &shown(world, &item(world, &r, &text("id")).await?, ' ', "").await?;
                        shown_5 += &shown(world, &tag, ' ', "").await?;
                        shown_5.push_str("  ");
                        shown_5 += &shown(
                            world,
                            &world
                                .call(&r, "get", Args::new([text("summary"), text("")]))
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_5)
                    }]),
                )
                .await?;
            if equal(
                world,
                &subsystem,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.write_approval_commands:wa")
                            .await?,
                        "MEMORY",
                    )
                    .await?,
            )
            .await?
            {
                world
                    .call(
                        &lines,
                        "extend",
                        Args::new([list({
                            let mut all_6 = Vec::new();
                            let mut each_7 = Each::of(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.write_approval_commands:_matched_entries",
                                    Args::new([item(world, &r, &text("payload")).await?]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_8) = each_7.next(world).await? {
                                let line = thing_8;
                                all_6.push({
                                    let mut shown_9 = String::new();
                                    shown_9.push_str("      ");
                                    shown_9 += &shown(world, &line, ' ', "").await?;
                                    Val::from(shown_9)
                                });
                            }
                            all_6
                        })]),
                    )
                    .await?;
            }
        }
        world.call(&lines, "append", Args::new([text("")])).await?;
        world
            .call(
                &lines,
                "append",
                Args::new([{
                    let mut shown_10 = String::new();
                    shown_10.push_str("Apply: /");
                    shown_10 += &shown(world, &subsystem, ' ', "").await?;
                    shown_10.push_str(" approve <id>   Reject: /");
                    shown_10 += &shown(world, &subsystem, ' ', "").await?;
                    shown_10.push_str(" reject <id>");
                    Val::from(shown_10)
                }]),
            )
            .await?;
        if equal(
            world,
            &subsystem,
            &world
                .get(
                    &world
                        .look_up("hermes_cli.write_approval_commands:wa")
                        .await?,
                    "SKILLS",
                )
                .await?,
        )
        .await?
        {
            world
                .call(
                    &lines,
                    "append",
                    Args::new([text("Review full diff: /skills diff <id>")]),
                )
                .await?;
        }
        world
            .call(&text("\n"), "join", Args::new([lines.clone()]))
            .await
    })
}

/// `hermes_cli.write_approval_commands:handle_pending_subcommand`
fn handle_pending_subcommand(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        let args_ = locals.take("args");
        let memory_store = locals.take("memory_store");
        let set_mode_fn = locals.take("set_mode_fn");
        if !world.is_true(&args_).await? {
            return op(
                world,
                Op::Add,
                &{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &call(
                            world,
                            "hermes_cli.write_approval_commands:_fmt_state",
                            Args::new([subsystem.clone()]),
                        )
                        .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("\n\n");
                    Val::from(shown_1)
                },
                &call(
                    world,
                    "hermes_cli.write_approval_commands:_fmt_pending_list",
                    Args::new([subsystem.clone()]),
                )
                .await?,
            )
            .await;
        }
        let [part_2, part_3] = unpack(
            world,
            &Val::tuple([
                world
                    .call(
                        &item(world, &args_, &Val::Int(0)).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                item(
                    world,
                    &args_,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
            ]),
        )
        .await?;
        let sub = part_2;
        let rest = part_3;
        if equal(world, &sub, &text("pending")).await? {
            return call(
                world,
                "hermes_cli.write_approval_commands:_fmt_pending_list",
                Args::new([subsystem.clone()]),
            )
            .await;
        }
        if contains(
            world,
            &set(world, vec![text("approve"), text("apply")]).await?,
            &sub,
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.write_approval_commands:_approve",
                Args::new([subsystem.clone(), rest.clone(), memory_store.clone()]),
            )
            .await;
        }
        if contains(
            world,
            &set(world, vec![text("reject"), text("deny"), text("drop")]).await?,
            &sub,
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.write_approval_commands:_reject",
                Args::new([subsystem.clone(), rest.clone()]),
            )
            .await;
        }
        if (equal(world, &sub, &text("diff")).await?)
            && (equal(
                world,
                &subsystem,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.write_approval_commands:wa")
                            .await?,
                        "SKILLS",
                    )
                    .await?,
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.write_approval_commands:_diff",
                Args::new([rest.clone()]),
            )
            .await;
        }
        if contains(
            world,
            &set(world, vec![text("approval"), text("mode")]).await?,
            &sub,
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.write_approval_commands:_set_approval",
                Args::new([subsystem.clone(), rest.clone(), set_mode_fn.clone()]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.write_approval_commands:_usage`
fn usage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("Usage: /");
            shown_1 += &shown(world, &subsystem, ' ', "").await?;
            shown_1.push_str(" approve|reject <id>  (or 'all')");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.write_approval_commands:_approve`
fn approve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        let rest = locals.take("rest");
        let memory_store = locals.take("memory_store");
        if !world.is_true(&rest).await? {
            return call(
                world,
                "hermes_cli.write_approval_commands:_usage",
                Args::new([subsystem.clone()]),
            )
            .await;
        }
        let target = item(world, &rest, &Val::Int(0)).await?;
        let records = world
            .call(
                &world
                    .look_up("hermes_cli.write_approval_commands:wa")
                    .await?,
                "list_pending",
                Args::new([subsystem.clone()]),
            )
            .await?;
        if !world.is_true(&records).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("No pending ");
                shown_1 += &shown(world, &subsystem, ' ', "").await?;
                shown_1.push_str(" writes.");
                Val::from(shown_1)
            });
        }
        let mut targets = Val::None;
        let mut rec = Val::None;
        if equal(
            world,
            &world.call(&target, "lower", Args::default()).await?,
            &text("all"),
        )
        .await?
        {
            targets = call(world, "builtins:list", Args::new([records.clone()])).await?;
        } else {
            rec = world
                .call(
                    &world
                        .look_up("hermes_cli.write_approval_commands:wa")
                        .await?,
                    "get_pending",
                    Args::new([subsystem.clone(), target.clone()]),
                )
                .await?;
            if !world.is_true(&rec).await? {
                return Ok({
                    let mut shown_2 = String::new();
                    shown_2.push_str("No pending ");
                    shown_2 += &shown(world, &subsystem, ' ', "").await?;
                    shown_2.push_str(" write with id '");
                    shown_2 += &shown(world, &target, ' ', "").await?;
                    shown_2.push_str("'.");
                    Val::from(shown_2)
                });
            }
            targets = list(vec![rec.clone()]);
        }
        let [part_3, part_4, part_5, part_6, part_7] = unpack(
            world,
            &Val::tuple([
                Val::Int(0),
                list(vec![]),
                list(vec![]),
                list(vec![]),
                list(vec![]),
            ]),
        )
        .await?;
        let mut applied = part_3;
        let failed = part_4;
        let overwritten = part_5;
        let patched = part_6;
        let removed = part_7;
        let mut each_8 = Each::of(world, &targets).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            rec = thing_9;
            let [part_10, part_11, part_12] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.write_approval_commands:_apply_one",
                    Args::new([subsystem.clone(), rec.clone(), memory_store.clone()]),
                )
                .await?,
            )
            .await?;
            let ok_ = part_10;
            let msg = part_11;
            let result = part_12;
            if world.is_true(&ok_).await? {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.write_approval_commands:wa")
                            .await?,
                        "discard_pending",
                        Args::new([subsystem.clone(), item(world, &rec, &text("id")).await?]),
                    )
                    .await?;
                applied = change(world, Op::Add, &applied, &Val::Int(1)).await?;
                world
                    .call(
                        &overwritten,
                        "extend",
                        Args::new([list({
                            let mut all_13 = Vec::new();
                            let mut each_14 = Each::of(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.write_approval_commands:_changed_entries",
                                    Args::new([result.clone(), text("replaced")]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_15) = each_14.next(world).await? {
                                let text_ = thing_15;
                                all_13.push({
                                    let mut shown_16 = String::new();
                                    shown_16.push_str("  ");
                                    shown_16 += &shown(
                                        world,
                                        &item(world, &rec, &text("id")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_16.push_str(": ");
                                    shown_16 += &shown(world, &text_, ' ', "").await?;
                                    Val::from(shown_16)
                                });
                            }
                            all_13
                        })]),
                    )
                    .await?;
                world
                    .call(
                        &patched,
                        "extend",
                        Args::new([list({
                            let mut all_17 = Vec::new();
                            let mut each_18 = Each::of(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.write_approval_commands:_changed_entries",
                                    Args::new([result.clone(), text("patched")]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_19) = each_18.next(world).await? {
                                let text_ = thing_19;
                                all_17.push({
                                    let mut shown_20 = String::new();
                                    shown_20.push_str("  ");
                                    shown_20 += &shown(
                                        world,
                                        &item(world, &rec, &text("id")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_20.push_str(": ");
                                    shown_20 += &shown(world, &text_, ' ', "").await?;
                                    Val::from(shown_20)
                                });
                            }
                            all_17
                        })]),
                    )
                    .await?;
                world
                    .call(
                        &removed,
                        "extend",
                        Args::new([list({
                            let mut all_21 = Vec::new();
                            let mut each_22 = Each::of(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.write_approval_commands:_changed_entries",
                                    Args::new([result.clone(), text("removed")]),
                                )
                                .await?,
                            )
                            .await?;
                            while let Some(thing_23) = each_22.next(world).await? {
                                let text_ = thing_23;
                                all_21.push({
                                    let mut shown_24 = String::new();
                                    shown_24.push_str("  ");
                                    shown_24 += &shown(
                                        world,
                                        &item(world, &rec, &text("id")).await?,
                                        ' ',
                                        "",
                                    )
                                    .await?;
                                    shown_24.push_str(": ");
                                    shown_24 += &shown(world, &text_, ' ', "").await?;
                                    Val::from(shown_24)
                                });
                            }
                            all_21
                        })]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &failed,
                        "append",
                        Args::new([{
                            let mut shown_25 = String::new();
                            shown_25 +=
                                &shown(world, &item(world, &rec, &text("id")).await?, ' ', "")
                                    .await?;
                            shown_25.push_str(": ");
                            shown_25 += &shown(world, &msg, ' ', "").await?;
                            Val::from(shown_25)
                        }]),
                    )
                    .await?;
            }
        }
        let out = list(vec![{
            let mut shown_26 = String::new();
            shown_26.push_str("Approved ");
            shown_26 += &shown(world, &applied, ' ', "").await?;
            shown_26.push_str(" ");
            shown_26 += &shown(world, &subsystem, ' ', "").await?;
            shown_26.push_str(" write(s).");
            Val::from(shown_26)
        }]);
        if world.is_true(&overwritten).await? {
            world
                .call(
                    &out,
                    "append",
                    Args::new([text(
                        "Overwrote entire entry (re-add anything you still need):",
                    )]),
                )
                .await?;
            world
                .call(&out, "extend", Args::new([overwritten.clone()]))
                .await?;
        }
        if world.is_true(&patched).await? {
            world
                .call(
                    &out,
                    "append",
                    Args::new([text("Patched entry (as it was before the edit):")]),
                )
                .await?;
            world
                .call(&out, "extend", Args::new([patched.clone()]))
                .await?;
        }
        if world.is_true(&removed).await? {
            world
                .call(
                    &out,
                    "append",
                    Args::new([text("Removed entry (re-add anything you still need):")]),
                )
                .await?;
            world
                .call(&out, "extend", Args::new([removed.clone()]))
                .await?;
        }
        if world.is_true(&failed).await? {
            world
                .call(&out, "append", Args::new([text("Failed:")]))
                .await?;
            world
                .call(
                    &out,
                    "extend",
                    Args::new([list({
                        let mut all_27 = Vec::new();
                        let mut each_28 = Each::of(world, &failed).await?;
                        while let Some(thing_29) = each_28.next(world).await? {
                            let f = thing_29;
                            all_27.push({
                                let mut shown_30 = String::new();
                                shown_30.push_str("  ");
                                shown_30 += &shown(world, &f, ' ', "").await?;
                                Val::from(shown_30)
                            });
                        }
                        all_27
                    })]),
                )
                .await?;
        }
        world
            .call(&text("\n"), "join", Args::new([out.clone()]))
            .await
    })
}

/// `hermes_cli.write_approval_commands:_changed_entries`
fn changed_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let kind = locals.take("kind");
        let mut single = world
            .call(
                &result,
                "get",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(world, &kind, ' ', "").await?;
                    shown_1.push_str("_entry");
                    Val::from(shown_1)
                }]),
            )
            .await?;
        if (equal(world, &kind, &text("patched")).await?) && single.is_none() {
            single = world
                .call(&result, "get", Args::new([text("patched_entry_before")]))
                .await?;
        }
        let batch = {
            let first_2 = world
                .call(
                    &result,
                    "get",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3 += &shown(world, &kind, ' ', "").await?;
                        shown_3.push_str("_entries");
                        Val::from(shown_3)
                    }]),
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        };
        op(
            world,
            Op::Add,
            &if world.is_true(&single).await? {
                list(vec![single.clone()])
            } else {
                list(vec![])
            },
            &list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:sorted",
                        Args::new([batch.clone()]).with("key", world.name("builtins:int")?),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let k = thing_6;
                    all_4.push(item(world, &batch, &k).await?);
                }
                all_4
            }),
        )
        .await
    })
}

/// `hermes_cli.write_approval_commands:_matched_entries`
fn matched_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let payload = locals.take("payload");
        let destructive_ops = world.look_up("tools.memory_tool:destructive_ops").await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&destructive_ops, "__call__", Args::new([payload.clone()]))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let op_ = thing_3;
                all_1.push(
                    if world
                        .is_true(
                            &world
                                .call(&op_, "get", Args::new([text("matched_entry")]))
                                .await?,
                        )
                        .await?
                    {
                        {
                            let mut shown_4 = String::new();
                            shown_4 +=
                                &shown(world, &item(world, &op_, &text("action")).await?, ' ', "")
                                    .await?;
                            shown_4.push_str("s entry: ");
                            shown_4 += &shown(
                                world,
                                &item(world, &op_, &text("matched_entry")).await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_4)
                        }
                    } else {
                        {
                            let mut shown_5 = String::new();
                            shown_5 +=
                                &shown(world, &item(world, &op_, &text("action")).await?, ' ', "")
                                    .await?;
                            shown_5.push_str(
                                ": unpinned legacy target — reject and recreate before approving",
                            );
                            Val::from(shown_5)
                        }
                    },
                );
            }
            all_1
        }))
    })
}

/// `hermes_cli.write_approval_commands:_apply_one`
fn apply_one(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        let rec = locals.take("rec");
        let memory_store = locals.take("memory_store");
        let payload = world
            .call(
                &rec,
                "get",
                Args::new([text("payload"), NewDict::default().done()]),
            )
            .await?;
        let mut done_1 = block(async {
            let mut result = Val::None;
            if equal(
                world,
                &subsystem,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.write_approval_commands:wa")
                            .await?,
                        "MEMORY",
                    )
                    .await?,
            )
            .await?
            {
                if memory_store.is_none() {
                    return Ok(Flow::Return(Val::tuple([
                        Val::Bool(false),
                        text("memory store unavailable"),
                        NewDict::default().done(),
                    ])));
                }
                let apply_memory_pending = world
                    .look_up("tools.memory_tool:apply_memory_pending")
                    .await?;
                result = world
                    .call(
                        &apply_memory_pending,
                        "__call__",
                        Args::new([payload.clone(), memory_store.clone()]),
                    )
                    .await?;
            } else {
                let apply_skill_pending = world
                    .look_up("tools.skill_manager_tool:apply_skill_pending")
                    .await?;
                result = call(
                    world,
                    "json:loads",
                    Args::new([world
                        .call(
                            &apply_skill_pending,
                            "__call__",
                            Args::new([payload.clone()]).with(
                                "origin",
                                world
                                    .call(
                                        &rec,
                                        "get",
                                        Args::new([text("origin"), text("foreground")]),
                                    )
                                    .await?,
                            ),
                        )
                        .await?]),
                )
                .await?;
            }
            return Ok(Flow::Return(Val::tuple([
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&result, "get", Args::new([text("success")]))
                        .await?]),
                )
                .await?,
                world
                    .call(&result, "get", Args::new([text("error"), text("")]))
                    .await?,
                result.clone(),
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        Val::Bool(false),
                        call(world, "builtins:str", Args::new([e.clone()])).await?,
                        NewDict::default().done(),
                    ])));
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

/// `hermes_cli.write_approval_commands:_reject`
fn reject(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        let rest = locals.take("rest");
        if !world.is_true(&rest).await? {
            return call(
                world,
                "hermes_cli.write_approval_commands:_usage",
                Args::new([subsystem.clone()]),
            )
            .await;
        }
        let target = item(world, &rest, &Val::Int(0)).await?;
        if equal(
            world,
            &world.call(&target, "lower", Args::default()).await?,
            &text("all"),
        )
        .await?
        {
            let n = call(
                world,
                "builtins:sum",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(
                                &world
                                    .look_up("hermes_cli.write_approval_commands:wa")
                                    .await?,
                                "list_pending",
                                Args::new([subsystem.clone()]),
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let rec = thing_3;
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &world
                                            .look_up("hermes_cli.write_approval_commands:wa")
                                            .await?,
                                        "discard_pending",
                                        Args::new([
                                            subsystem.clone(),
                                            item(world, &rec, &text("id")).await?,
                                        ]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_1.push(Val::Int(1));
                    }
                    all_1
                })]),
            )
            .await?;
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("Rejected ");
                shown_4 += &shown(world, &n, ' ', "").await?;
                shown_4.push_str(" pending ");
                shown_4 += &shown(world, &subsystem, ' ', "").await?;
                shown_4.push_str(" write(s).");
                Val::from(shown_4)
            });
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.write_approval_commands:wa")
                            .await?,
                        "discard_pending",
                        Args::new([subsystem.clone(), target.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok({
                let mut shown_5 = String::new();
                shown_5.push_str("Rejected pending ");
                shown_5 += &shown(world, &subsystem, ' ', "").await?;
                shown_5.push_str(" write '");
                shown_5 += &shown(world, &target, ' ', "").await?;
                shown_5.push_str("'.");
                Val::from(shown_5)
            });
        }
        Ok({
            let mut shown_6 = String::new();
            shown_6.push_str("No pending ");
            shown_6 += &shown(world, &subsystem, ' ', "").await?;
            shown_6.push_str(" write with id '");
            shown_6 += &shown(world, &target, ' ', "").await?;
            shown_6.push_str("'.");
            Val::from(shown_6)
        })
    })
}

/// `hermes_cli.write_approval_commands:_diff`
fn diff(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rest = locals.take("rest");
        if !world.is_true(&rest).await? {
            return Ok(text("Usage: /skills diff <id>"));
        }
        let rec = world
            .call(
                &world
                    .look_up("hermes_cli.write_approval_commands:wa")
                    .await?,
                "get_pending",
                Args::new([
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.write_approval_commands:wa")
                                .await?,
                            "SKILLS",
                        )
                        .await?,
                    item(world, &rest, &Val::Int(0)).await?,
                ]),
            )
            .await?;
        if !world.is_true(&rec).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("No pending skill write with id '");
                shown_1 += &shown(world, &item(world, &rest, &Val::Int(0)).await?, ' ', "").await?;
                shown_1.push_str("'.");
                Val::from(shown_1)
            });
        }
        op(
            world,
            Op::Add,
            &{
                let mut shown_2 = String::new();
                shown_2.push_str("# Pending skill write ");
                shown_2 += &shown(world, &item(world, &rec, &text("id")).await?, ' ', "").await?;
                shown_2.push_str(": ");
                shown_2 += &shown(
                    world,
                    &world
                        .call(&rec, "get", Args::new([text("summary"), text("")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str("\n\n");
                Val::from(shown_2)
            },
            &world
                .call(
                    &world
                        .look_up("hermes_cli.write_approval_commands:wa")
                        .await?,
                    "skill_pending_diff",
                    Args::new([rec.clone()]),
                )
                .await?,
        )
        .await
    })
}

/// `hermes_cli.write_approval_commands:_set_approval`
fn set_approval(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        let rest = locals.take("rest");
        let set_mode_fn = locals.take("set_mode_fn");
        if !world.is_true(&rest).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.write_approval_commands:_fmt_state",
                        Args::new([subsystem.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("\nSet with: /");
                shown_1 += &shown(world, &subsystem, ' ', "").await?;
                shown_1.push_str(" approval <on|off>");
                Val::from(shown_1)
            });
        }
        let arg = world
            .call(
                &world
                    .call(
                        &item(world, &rest, &Val::Int(0)).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let enabled = world
            .call(
                &world
                    .look_up("hermes_cli.write_approval_commands:_APPROVAL_VALUES")
                    .await?,
                "get",
                Args::new([arg.clone()]),
            )
            .await?;
        if enabled.is_none() {
            return Ok({
                let mut shown_2 = String::new();
                shown_2.push_str("Invalid value '");
                shown_2 += &shown(world, &arg, ' ', "").await?;
                shown_2.push_str("'. Use: on or off.");
                Val::from(shown_2)
            });
        }
        if set_mode_fn.is_none() {
            let val = if world.is_true(&enabled).await? {
                text("true")
            } else {
                text("false")
            };
            return Ok({
                let mut shown_3 = String::new();
                shown_3.push_str("To change the ");
                shown_3 += &shown(world, &subsystem, ' ', "").await?;
                shown_3.push_str(" approval gate, run:\n  hermes config set ");
                shown_3 += &shown(world, &subsystem, ' ', "").await?;
                shown_3.push_str(".write_approval ");
                shown_3 += &shown(world, &val, ' ', "").await?;
                Val::from(shown_3)
            });
        }
        let mut done_4 = block(async {
            if matches!(
                world
                    .call(&set_mode_fn, "__call__", Args::new([enabled.clone()]))
                    .await?,
                Val::Bool(false)
            ) {
                return Ok(Flow::Return({
                    let mut shown_5 = String::new();
                    shown_5 += &shown(world, &subsystem, ' ', "").await?;
                    shown_5.push_str(".write_approval was not changed.");
                    Val::from(shown_5)
                }));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_4 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_6.clone());
                done_4 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_7 = String::new();
                        shown_7.push_str("Failed to set ");
                        shown_7 += &shown(world, &subsystem, ' ', "").await?;
                        shown_7.push_str(".write_approval: ");
                        shown_7 += &shown(world, &e, ' ', "").await?;
                        Val::from(shown_7)
                    }));
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let mut shown_8 = String::new();
            shown_8 += &shown(world, &subsystem, ' ', "").await?;
            shown_8.push_str(".write_approval set to '");
            shown_8 += &shown(
                world,
                &if world.is_true(&enabled).await? {
                    text("on")
                } else {
                    text("off")
                },
                ' ',
                "",
            )
            .await?;
            shown_8.push_str("'.");
            Val::from(shown_8)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.write_approval_commands:_fmt_state", fmt_state),
    code!(
        "hermes_cli.write_approval_commands:_fmt_pending_list",
        fmt_pending_list
    ),
    code!(
        "hermes_cli.write_approval_commands:handle_pending_subcommand",
        handle_pending_subcommand
    ),
    code!("hermes_cli.write_approval_commands:_usage", usage),
    code!("hermes_cli.write_approval_commands:_approve", approve),
    code!(
        "hermes_cli.write_approval_commands:_changed_entries",
        changed_entries
    ),
    code!(
        "hermes_cli.write_approval_commands:_matched_entries",
        matched_entries
    ),
    code!("hermes_cli.write_approval_commands:_apply_one", apply_one),
    code!("hermes_cli.write_approval_commands:_reject", reject),
    code!("hermes_cli.write_approval_commands:_diff", diff),
    code!(
        "hermes_cli.write_approval_commands:_set_approval",
        set_approval
    ),
];
