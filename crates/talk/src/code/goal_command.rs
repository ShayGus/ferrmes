//! `hermes_cli.goal_command` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.goal_command:_status`
fn status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([world.call(&mgr, "status_line", Args::default()).await?]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_show`
fn show(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world.call(&mgr, "status_line", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("\n");
                shown_1 += &shown(
                    world,
                    &world.call(&mgr, "render_contract", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_pause`
fn pause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let render = locals.take("render");
        let state = world
            .call(
                &mgr,
                "pause",
                Args::default().with("reason", text("user-paused")),
            )
            .await?;
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([if world.is_true(&state).await? {
                world
                    .call(
                        &render,
                        "__call__",
                        Args::new([text("gateway.goal.paused"), text("⏸ Goal paused: {goal}")])
                            .with("goal", world.get(&state, "goal").await?),
                    )
                    .await?
            } else {
                world
                    .call(
                        &render,
                        "__call__",
                        Args::new([text("gateway.goal.no_goal_set"), text("No goal set.")]),
                    )
                    .await?
            }])
            .with(
                "clear_pending",
                if world.is_true(&state).await? {
                    text("pause")
                } else {
                    Val::None
                },
            ),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_resume`
fn resume(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let arg = locals.take("arg");
        let render = locals.take("render");
        let turns = if world.is_true(&arg).await? {
            call(world, "builtins:int", Args::new([arg.clone()])).await?
        } else {
            Val::None
        };
        if !turns.is_none()
            && !('compare: {
                let side_3 = Val::Int(1);
                let side_1 = turns.clone();
                if !(ordered(world, &side_3, &side_1, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                let side_2 = world
                    .look_up("hermes_cli.goal_command:_MAX_CONTINUE_TURNS")
                    .await?;
                if !(ordered(world, &side_1, &side_2, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
            })
        {
            return call(
                world,
                "hermes_cli.goal_command:GoalCommandResult",
                Args::new([world
                    .call(
                        &render,
                        "__call__",
                        Args::new([
                            text("gateway.goal.continue_range"),
                            text("/goal continue: N must be 1-{max} turns."),
                        ])
                        .with(
                            "max",
                            world
                                .look_up("hermes_cli.goal_command:_MAX_CONTINUE_TURNS")
                                .await?,
                        ),
                    )
                    .await?])
                .with("error", Val::Bool(true)),
            )
            .await;
        }
        let state = world
            .call(
                &mgr,
                "resume",
                Args::default().with("max_turns", turns.clone()),
            )
            .await?;
        if state.is_none() {
            return call(
                world,
                "hermes_cli.goal_command:GoalCommandResult",
                Args::new([world
                    .call(
                        &render,
                        "__call__",
                        Args::new([text("gateway.goal.no_resume"), text("No goal to resume.")]),
                    )
                    .await?]),
            )
            .await;
        }
        let resumed = world
            .call(
                &render,
                "__call__",
                Args::new([text("gateway.goal.resumed"), text("▶ Goal resumed: {goal}")])
                    .with("goal", world.get(&state, "goal").await?),
            )
            .await?;
        let budget = world
            .call(
                &render,
                "__call__",
                Args::new([
                    text("gateway.goal.round_budget"),
                    text("{turns} more turns before it pauses again."),
                ])
                .with(
                    "turns",
                    op(
                        world,
                        Op::Sub,
                        &world.get(&state, "max_turns").await?,
                        &world.get(&state, "turns_used").await?,
                    )
                    .await?,
                ),
            )
            .await?;
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &resumed, ' ', "").await?;
                shown_4.push_str("\n");
                shown_4 += &shown(world, &budget, ' ', "").await?;
                Val::from(shown_4)
            }])
            .with(
                "prompt",
                world
                    .call(&mgr, "next_continuation_prompt", Args::default())
                    .await?,
            ),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_clear`
fn clear(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let render = locals.take("render");
        let had = world.call(&mgr, "has_goal", Args::default()).await?;
        world.call(&mgr, "clear", Args::default()).await?;
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([if world.is_true(&had).await? {
                world
                    .call(
                        &render,
                        "__call__",
                        Args::new([text("gateway.goal_cleared"), text("✓ Goal cleared.")]),
                    )
                    .await?
            } else {
                world
                    .call(
                        &render,
                        "__call__",
                        Args::new([text("gateway.no_active_goal"), text("No active goal.")]),
                    )
                    .await?
            }])
            .with("clear_pending", text("clear")),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_unwait`
fn unwait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([
                if world
                    .is_true(&world.call(&mgr, "stop_waiting", Args::default()).await?)
                    .await?
                {
                    text("▶ Wait barrier cleared — goal loop resumes.")
                } else {
                    text("No wait barrier set.")
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_wait`
fn wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let arg = locals.take("arg");
        if !world.is_true(&arg).await? {
            return call(
                world,
                "hermes_cli.goal_command:GoalCommandResult",
                Args::new([text("Usage: /goal wait <pid> [reason]")])
                    .with("error", Val::Bool(true)),
            )
            .await;
        }
        let tokens = world
            .call(&arg, "split", Args::new([Val::None, Val::Int(1)]))
            .await?;
        let mut pid = Val::None;
        let mut done_1 = block(async {
            pid = call(
                world,
                "builtins:int",
                Args::new([item(world, &tokens, &Val::Int(0)).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.goal_command:GoalCommandResult",
                            Args::new([text("/goal wait: <pid> must be an integer process id.")])
                                .with("error", Val::Bool(true)),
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
        let reason = if ordered(
            world,
            &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
            &Val::Int(1),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            world
                .call(
                    &item(world, &tokens, &Val::Int(1)).await?,
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        world
            .call(
                &mgr,
                "wait_on",
                Args::new([pid.clone()]).with("reason", reason.clone()),
            )
            .await?;
        let suffix = if world.is_true(&reason).await? {
            {
                let mut shown_3 = String::new();
                shown_3.push_str(" (");
                shown_3 += &shown(world, &reason, ' ', "").await?;
                shown_3.push_str(")");
                Val::from(shown_3)
            }
        } else {
            text("")
        };
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([{
                let mut shown_4 = String::new();
                shown_4.push_str("⏳ Goal parked on pid ");
                shown_4 += &shown(world, &pid, ' ', "").await?;
                shown_4 += &shown(world, &suffix, ' ', "").await?;
                shown_4.push_str(". Loop pauses until it exits.");
                Val::from(shown_4)
            }]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_gate_add`
fn gate_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let mut arg = locals.take("arg");
        let freeze = list(vec![]);
        let mut match_ = Val::None;
        while world
            .is_true(&{
                match_ = world
                    .call(
                        &world
                            .look_up("hermes_cli.goal_command:_FREEZE_FLAG")
                            .await?,
                        "match",
                        Args::new([arg.clone()]),
                    )
                    .await?;
                match_.clone()
            })
            .await?
        {
            let quoted = if !world
                .call(&match_, "group", Args::new([Val::Int(1)]))
                .await?
                .is_none()
            {
                world
                    .call(&match_, "group", Args::new([Val::Int(1)]))
                    .await?
            } else {
                world
                    .call(&match_, "group", Args::new([Val::Int(2)]))
                    .await?
            };
            let values = if !quoted.is_none() {
                list(vec![quoted.clone()])
            } else {
                world
                    .call(
                        &world
                            .call(&match_, "group", Args::new([Val::Int(3)]))
                            .await?,
                        "split",
                        Args::new([text(",")]),
                    )
                    .await?
            };
            if !(world
                .is_true(&call(world, "builtins:all", Args::new([values.clone()])).await?)
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("--freeze needs a path")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .call(&freeze, "extend", Args::new([values.clone()]))
                .await?;
            arg = item(
                world,
                &arg,
                &slice(
                    world,
                    world.call(&match_, "end", Args::default()).await?,
                    Val::None,
                    Val::None,
                )
                .await?,
            )
            .await?;
        }
        let gate = if world.is_true(&freeze).await? {
            world
                .call(
                    &mgr,
                    "add_gate",
                    Args::new([arg.clone()]).with("freeze", freeze.clone()),
                )
                .await?
        } else {
            world
                .call(&mgr, "add_gate", Args::new([arg.clone()]))
                .await?
        };
        let frozen = if world.is_true(&freeze).await? {
            {
                let mut shown_1 = String::new();
                shown_1.push_str(" Frozen: ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([world.get(&gate, "frozen").await?]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" (any edit to them fails the gate).");
                Val::from(shown_1)
            }
        } else {
            text("")
        };
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([{
                let mut shown_2 = String::new();
                shown_2.push_str("⚿ Gate added: $ ");
                shown_2 += &shown(world, &world.get(&gate, "command").await?, ' ', "").await?;
                shown_2.push_str(" (");
                shown_2 += &shown(world, &world.get(&gate, "max_retries").await?, ' ', "").await?;
                shown_2.push_str(" retries, ");
                shown_2 +=
                    &shown(world, &world.get(&gate, "timeout_seconds").await?, ' ', "").await?;
                shown_2.push_str("s timeout). It must pass before the goal can complete.");
                shown_2 += &shown(world, &frozen, ' ', "").await?;
                Val::from(shown_2)
            }]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_gate_remove`
fn gate_remove(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let arg = locals.take("arg");
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("✓ Gate removed: $ ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(
                            &mgr,
                            "remove_gate",
                            Args::new([
                                call(world, "builtins:int", Args::new([arg.clone()])).await?
                            ]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_gate_clear`
fn gate_clear(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let count = world.call(&mgr, "clear_gates", Args::default()).await?;
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1.push_str("✓ Cleared ");
                shown_1 += &shown(world, &count, ' ', "").await?;
                shown_1.push_str(" gate");
                shown_1 += &shown(
                    world,
                    &if !equal(world, &count, &Val::Int(1)).await? {
                        text("s")
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(".");
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_subgoals`
fn subgoals(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let render = locals.take("render");
        if !(world
            .is_true(&world.call(&mgr, "has_goal", Args::default()).await?)
            .await?)
        {
            return call(
                world,
                "hermes_cli.goal_command:GoalCommandResult",
                Args::new([world
                    .call(
                        &render,
                        "__call__",
                        Args::new([
                            text("gateway.subgoal.no_goal"),
                            text("No active goal. Set one with /goal <text>."),
                        ]),
                    )
                    .await?]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([{
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world.call(&mgr, "status_line", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("\n");
                shown_1 += &shown(
                    world,
                    &world.call(&mgr, "render_subgoals", Args::default()).await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_1)
            }]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_subgoal_add`
fn subgoal_add(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let arg = locals.take("arg");
        let render = locals.take("render");
        if !world.is_true(&arg).await? {
            return call(world, "hermes_cli.goal_command:GoalCommandResult", Args::new([text("Usage: /goal add <criterion> (use /goal -- <text> for a goal that starts with 'add')")]).with("error", Val::Bool(true))).await;
        }
        let text_ = world
            .call(&mgr, "add_subgoal", Args::new([arg.clone()]))
            .await?;
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([world
                .call(
                    &render,
                    "__call__",
                    Args::new([
                        text("gateway.subgoal.added"),
                        text("✓ Added subgoal {index}: {text}"),
                    ])
                    .with(
                        "index",
                        call(
                            world,
                            "builtins:len",
                            Args::new([world.get(&mgr, "state.subgoals").await?]),
                        )
                        .await?,
                    )
                    .with("text", text_.clone()),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_subgoal_remove`
fn subgoal_remove(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let arg = locals.take("arg");
        let render = locals.take("render");
        if equal(
            world,
            &world.call(&arg, "lower", Args::default()).await?,
            &text("all"),
        )
        .await?
        {
            let count = world.call(&mgr, "clear_subgoals", Args::default()).await?;
            if !world.is_true(&count).await? {
                return call(
                    world,
                    "hermes_cli.goal_command:GoalCommandResult",
                    Args::new([world
                        .call(
                            &render,
                            "__call__",
                            Args::new([
                                text("gateway.subgoal.none_to_clear"),
                                text("No subgoals to clear."),
                            ]),
                        )
                        .await?]),
                )
                .await;
            }
            let key = if equal(world, &count, &Val::Int(1)).await? {
                text("gateway.subgoal.cleared_one")
            } else {
                text("gateway.subgoal.cleared_other")
            };
            return call(
                world,
                "hermes_cli.goal_command:GoalCommandResult",
                Args::new([world
                    .call(
                        &render,
                        "__call__",
                        Args::new([
                            key.clone(),
                            op(
                                world,
                                Op::Add,
                                &text("✓ Cleared {count} subgoal"),
                                &if equal(world, &count, &Val::Int(1)).await? {
                                    text(".")
                                } else {
                                    text("s.")
                                },
                            )
                            .await?,
                        ])
                        .with("count", count.clone()),
                    )
                    .await?]),
            )
            .await;
        }
        let mut index = Val::None;
        let mut done_1 = block(async {
            index = call(world, "builtins:int", Args::new([arg.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
return Ok(Flow::Return(call(world, "hermes_cli.goal_command:GoalCommandResult", Args::new([text("Usage: /goal remove <N|all> (N is the 1-based subgoal number from /goal subgoals; use /goal -- <text> for a goal that starts with 'remove')")]).with("error", Val::Bool(true))).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let removed = world
            .call(&mgr, "remove_subgoal", Args::new([index.clone()]))
            .await?;
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([world
                .call(
                    &render,
                    "__call__",
                    Args::new([
                        text("gateway.subgoal.removed"),
                        text("✓ Removed subgoal {index}: {text}"),
                    ])
                    .with("index", index.clone())
                    .with("text", removed.clone()),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.goal_command:_bare_control`
fn bare_control(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let verb = locals.take("verb");
        let rest = locals.take("rest");
        let render = locals.take("render");
        let result = world
            .call(
                &item(
                    world,
                    &world
                        .look_up("hermes_cli.goal_command:_EXACT_HANDLERS")
                        .await?,
                    &verb,
                )
                .await?,
                "__call__",
                Args::new([mgr.clone(), text(""), render.clone()]),
            )
            .await?;
        call(world, "hermes_cli.goal_command:replace", Args::new([result.clone()]).with("output", op(world, Op::Add, &world.get(&result, "output").await?, &{ let mut shown_1 = String::new();
shown_1.push_str("\n(ignored ");
shown_1 += &shown(world, &rest, 'r', "").await?;
shown_1.push_str(": a control command never sets goal text — use /goal -- <text> when the goal really starts with a control word.)");
Val::from(shown_1) }).await?)).await
    })
}

/// `hermes_cli.goal_command:_gate`
fn gate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let arg = locals.take("arg");
        let authorize_gate = locals.take("authorize_gate");
        if !world.is_true(&arg).await?
            || (equal(
                world,
                &world.call(&arg, "lower", Args::default()).await?,
                &text("list"),
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.goal_command:GoalCommandResult",
                Args::new([world.call(&mgr, "render_gates", Args::default()).await?]),
            )
            .await;
        }
        let tokens = world
            .call(&arg, "split", Args::new([Val::None, Val::Int(1)]))
            .await?;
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
                if ordered(
                    world,
                    &call(world, "builtins:len", Args::new([tokens.clone()])).await?,
                    &Val::Int(1),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    world
                        .call(
                            &item(world, &tokens, &Val::Int(1)).await?,
                            "strip",
                            Args::default(),
                        )
                        .await?
                } else {
                    text("")
                },
            ]),
        )
        .await?;
        let verb = part_1;
        let rest = part_2;
        let handler = world
            .call(
                &world
                    .look_up("hermes_cli.goal_command:_GATE_HANDLERS")
                    .await?,
                "get",
                Args::new([verb.clone()]),
            )
            .await?;
        if handler.is_none()
            || ((equal(world, &verb, &text("clear")).await?) && world.is_true(&rest).await?)
            || ((!equal(world, &verb, &text("clear")).await?) && !world.is_true(&rest).await?)
        {
            return call(world, "hermes_cli.goal_command:GoalCommandResult", Args::new([text("Usage: /goal gate [list | add [--freeze <path>] <command> | remove <N> | clear]")]).with("error", Val::Bool(true))).await;
        }
        let mut denial = Val::None;
        if (equal(world, &verb, &text("add")).await?)
            && world
                .is_true(&{
                    denial = world
                        .call(&authorize_gate, "__call__", Args::default())
                        .await?;
                    denial.clone()
                })
                .await?
        {
            return call(
                world,
                "hermes_cli.goal_command:GoalCommandResult",
                Args::new([denial.clone()]).with("error", Val::Bool(true)),
            )
            .await;
        }
        let mut done_3 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&handler, "__call__", Args::new([mgr.clone(), rest.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:RuntimeError")?,
                    world.name("builtins:ValueError")?,
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                let exc = Val::from(error_4.clone());
                done_3 = block(async {
                    let operation = if equal(world, &verb, &text("rm")).await? {
                        text("remove")
                    } else {
                        verb.clone()
                    };
                    return Ok(Flow::Return(
                        call(
                            world,
                            "hermes_cli.goal_command:GoalCommandResult",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str("/goal gate ");
                                shown_5 += &shown(world, &operation, ' ', "").await?;
                                shown_5.push_str(": ");
                                shown_5 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_5)
                            }])
                            .with("error", Val::Bool(true)),
                        )
                        .await?,
                    ));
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

/// `hermes_cli.goal_command:_set`
fn set_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mgr = locals.take("mgr");
        let arg = locals.take("arg");
        let drafting = locals.take("drafting");
        let last_user_message = locals.take("last_user_message");
        let render = locals.take("render");
        let progress = locals.take("progress");
        let mut contract = Val::None;
        let mut headline = Val::None;
        if world.is_true(&drafting).await? {
            if !world.is_true(&arg).await? {
                return call(
                    world,
                    "hermes_cli.goal_command:GoalCommandResult",
                    Args::new([text("Usage: /goal draft <objective in plain language>")])
                        .with("error", Val::Bool(true)),
                )
                .await;
            }
            if !progress.is_none() {
                world
                    .call(
                        &progress,
                        "__call__",
                        Args::new([text("Drafting completion contract…")]),
                    )
                    .await?;
            }
            let mut done_1 = block(async {
                contract = world
                    .call(
                        &world.look_up("hermes_cli.goal_command:goals").await?,
                        "draft_contract",
                        Args::new([arg.clone()]),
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
                        world
                            .call(
                                &world.look_up("hermes_cli.goal_command:logger").await?,
                                "debug",
                                Args::new([text("goal draft failed: %s"), exc.clone()]),
                            )
                            .await?;
                        contract = Val::None;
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
            headline = arg.clone();
        } else {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &world.look_up("hermes_cli.goal_command:goals").await?,
                        "parse_contract",
                        Args::new([arg.clone()]),
                    )
                    .await?,
            )
            .await?;
            headline = part_3;
            contract = part_4;
            contract = if !(world
                .is_true(&world.call(&contract, "is_empty", Args::default()).await?)
                .await?)
            {
                contract.clone()
            } else {
                Val::None
            };
        }
        let previous = if world
            .is_true(&world.call(&mgr, "has_goal", Args::default()).await?)
            .await?
        {
            world.get(&mgr, "state.goal").await?
        } else {
            text("")
        };
        let state = world
            .call(
                &mgr,
                "set",
                Args::new([{
                    let first_5 = headline.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        arg.clone()
                    }
                }])
                .with("contract", contract.clone()),
            )
            .await?;
        let mut output = world
            .call(
                &render,
                "__call__",
                Args::new([
                    text("gateway.goal.set"),
                    text("⊙ Goal set ({budget}-turn budget): {goal}"),
                ])
                .with("budget", world.get(&state, "max_turns").await?)
                .with("goal", world.get(&state, "goal").await?),
            )
            .await?;
        if world.is_true(&previous).await?
            && (!equal(world, &previous, &world.get(&state, "goal").await?).await?)
        {
            output = change(world, Op::Add, &output, &{
                let mut shown_6 = String::new();
                shown_6.push_str("\n(replaced the previous goal)\n  was: ");
                shown_6 += &shown(world, &previous, ' ', "").await?;
                Val::from(shown_6)
            })
            .await?;
        }
        if world
            .is_true(&world.call(&state, "has_contract", Args::default()).await?)
            .await?
        {
            let label = if world.is_true(&drafting).await? {
                text("Drafted completion contract:")
            } else {
                text("Completion contract:")
            };
            output = change(world, Op::Add, &output, &{
                let mut shown_7 = String::new();
                shown_7.push_str("\n");
                shown_7 += &shown(world, &label, ' ', "").await?;
                shown_7.push_str("\n");
                shown_7 += &shown(
                    world,
                    &world
                        .call(
                            &world.get(&state, "contract").await?,
                            "render_block",
                            Args::default(),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_7)
            })
            .await?;
        }
        if world.is_true(&drafting).await? {
            output = change(world, Op::Add, &output, &if world.is_true(&world.call(&state, "has_contract", Args::default()).await?).await? { text("\nTighten any field by re-setting the goal with inline lines (e.g. verify: <command>), then /goal resume. Use /goal show to review.") } else { text("\nCouldn't draft a contract (aux model unavailable) — running as a free-form goal. The per-turn judge still applies.") }).await?;
        } else {
            let against = if world
                .is_true(&world.call(&state, "has_contract", Args::default()).await?)
                .await?
            {
                text(" against the contract above")
            } else {
                text("")
            };
            output = change(world, Op::Add, &output, &{ let mut shown_8 = String::new();
shown_8.push_str("\nAfter each turn, a judge model checks if the goal is done");
shown_8 += &shown(world, &against, ' ', "").await?;
shown_8.push_str(". Hermes keeps working until it is, you pause/clear it, or the budget is exhausted. Use /goal status, /goal show, /goal pause, /goal resume, /goal clear.");
Val::from(shown_8) }).await?;
        }
        call(
            world,
            "hermes_cli.goal_command:GoalCommandResult",
            Args::new([
                output.clone(),
                world
                    .call(
                        &world.look_up("hermes_cli.goal_command:goals").await?,
                        "goal_kick_prompt",
                        Args::new([world.get(&state, "goal").await?, last_user_message.clone()]),
                    )
                    .await?,
            ])
            .with("kickoff", Val::Bool(true)),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.goal_command:_status", status),
    code!("hermes_cli.goal_command:_show", show),
    code!("hermes_cli.goal_command:_pause", pause),
    code!("hermes_cli.goal_command:_resume", resume),
    code!("hermes_cli.goal_command:_clear", clear),
    code!("hermes_cli.goal_command:_unwait", unwait),
    code!("hermes_cli.goal_command:_wait", wait),
    code!("hermes_cli.goal_command:_gate_add", gate_add),
    code!("hermes_cli.goal_command:_gate_remove", gate_remove),
    code!("hermes_cli.goal_command:_gate_clear", gate_clear),
    code!("hermes_cli.goal_command:_subgoals", subgoals),
    code!("hermes_cli.goal_command:_subgoal_add", subgoal_add),
    code!("hermes_cli.goal_command:_subgoal_remove", subgoal_remove),
    code!("hermes_cli.goal_command:_bare_control", bare_control),
    code!("hermes_cli.goal_command:_gate", gate),
    code!("hermes_cli.goal_command:_set", set_),
];
