//! `hermes_cli.kanban_swarm` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_swarm:SwarmCreated.as_dict`
fn swarm_created_as_dict(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "hermes_cli.kanban_swarm:asdict",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `hermes_cli.kanban_swarm:_require_text`
fn require_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let field_name = locals.take("field_name");
        let text_ = world
            .call(
                &{
                    let first_1 = value.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&text_).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(world, &field_name, ' ', "").await?;
                        shown_2.push_str(" is required");
                        Val::from(shown_2)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(text_.clone())
    })
}

/// `hermes_cli.kanban_swarm:_swarm_context`
fn swarm_context(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root_id = locals.take("root_id");
        let goal = locals.take("goal");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("\n\n## Swarm protocol\n- Swarm root / shared blackboard: `");
            shown_1 += &shown(world, &root_id, ' ', "").await?;
            shown_1.push_str("`.\n- Read sibling/parent handoffs from Kanban context before working.\n- Put machine-readable facts in completion metadata.\n- Put cross-worker notes on the root task using structured comments.\n- Goal: ");
            shown_1 += &shown(
                world,
                &world.call(&goal, "strip", Args::default()).await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("\n");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.kanban_swarm:_activate_root_inline`
fn activate_root_inline(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let root_id = locals.take("root_id");
        let summary = locals.take("summary");
        let metadata = locals.take("metadata");
        let cur = world.call(&conn, "execute", Args::new([text("\n        UPDATE tasks\n           SET status       = 'done',\n               completed_at = ?,\n               claim_lock   = NULL,\n               claim_expires= NULL,\n               worker_pid   = NULL\n         WHERE id = ?\n           AND status = 'blocked'\n        "), Val::tuple([call(world, "builtins:int", Args::new([call(world, "time:time", Args::default()).await?])).await?, root_id.clone()])])).await?;
        if !equal(world, &world.get(&cur, "rowcount").await?, &Val::Int(1)).await? {
            return Ok(Val::Bool(false));
        }
        let run_id = world
            .call(
                &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                "_synthesize_ended_run",
                Args::new([conn.clone(), root_id.clone()])
                    .with("outcome", text("completed"))
                    .with("summary", summary.clone())
                    .with("metadata", metadata.clone()),
            )
            .await?;
        world
            .call(
                &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                "_append_event",
                Args::new([conn.clone(), root_id.clone(), text("completed"), {
                    let new_1 = NewDict::default();
                    new_1.put(text("result_len"), Val::Int(0));
                    new_1.put(text("summary"), {
                        let first_2 = item(
                            world,
                            &summary,
                            &slice(world, Val::None, Val::Int(400), Val::None).await?,
                        )
                        .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            Val::None
                        }
                    });
                    new_1.done()
                }])
                .with("run_id", run_id.clone()),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.kanban_swarm:create_swarm`
fn create_swarm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let goal = locals.take("goal");
        let workers = locals.take("workers");
        let verifier_assignee = locals.take("verifier_assignee");
        let synthesizer_assignee = locals.take("synthesizer_assignee");
        let root_title = locals.take("root_title");
        let verifier_title = locals.take("verifier_title");
        let synthesizer_title = locals.take("synthesizer_title");
        let tenant = locals.take("tenant");
        let created_by = locals.take("created_by");
        let workspace_kind = locals.take("workspace_kind");
        let workspace_path = locals.take("workspace_path");
        let priority = locals.take("priority");
        let idempotency_key = locals.take("idempotency_key");
        let activation_summary =
            text("Swarm topology planned; root remains the shared blackboard.");
        let mut activated = Val::Bool(false);
        let mut created = Val::None;
        let mut root = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                "write_txn",
                Args::new([conn.clone()]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            created = call(
                world,
                "hermes_cli.kanban_swarm:_create_swarm_uncommitted",
                Args::new([conn.clone()])
                    .with("goal", goal.clone())
                    .with("workers", workers.clone())
                    .with("verifier_assignee", verifier_assignee.clone())
                    .with("synthesizer_assignee", synthesizer_assignee.clone())
                    .with("root_title", root_title.clone())
                    .with("verifier_title", verifier_title.clone())
                    .with("synthesizer_title", synthesizer_title.clone())
                    .with("tenant", tenant.clone())
                    .with("created_by", created_by.clone())
                    .with("workspace_kind", workspace_kind.clone())
                    .with("workspace_path", workspace_path.clone())
                    .with("priority", priority.clone())
                    .with("idempotency_key", idempotency_key.clone()),
            )
            .await?;
            root = world
                .call(
                    &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                    "get_task",
                    Args::new([conn.clone(), world.get(&created, "root_id").await?]),
                )
                .await?;
            if !root.is_none()
                && (equal(world, &world.get(&root, "status").await?, &text("blocked")).await?)
            {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_swarm:_activate_root_inline",
                            Args::new([conn.clone(), world.get(&created, "root_id").await?])
                                .with("summary", activation_summary.clone())
                                .with("metadata", {
                                    let new_3 = NewDict::default();
                                    new_3.put(text("kind"), text("kanban_swarm_v1"));
                                    new_3.put(
                                        text("goal"),
                                        world.call(&goal, "strip", Args::default()).await?,
                                    );
                                    new_3.put(
                                        text("worker_count"),
                                        call(
                                            world,
                                            "builtins:len",
                                            Args::new([world.get(&created, "worker_ids").await?]),
                                        )
                                        .await?,
                                    );
                                    new_3.done()
                                }),
                        )
                        .await?,
                    )
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:RuntimeError",
                            Args::new([text("could not activate the completed swarm topology")]),
                        )
                        .await?,
                    )
                    .await);
                }
                activated = Val::Bool(true);
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&activated).await? {
            world
                .call(
                    &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                    "recompute_ready",
                    Args::new([conn.clone()]),
                )
                .await?;
            root = world
                .call(
                    &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                    "get_task",
                    Args::new([conn.clone(), world.get(&created, "root_id").await?]),
                )
                .await?;
            let run = world
                .call(
                    &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                    "latest_run",
                    Args::new([conn.clone(), world.get(&created, "root_id").await?]),
                )
                .await?;
            world
                .call(
                    &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                    "_fire_kanban_lifecycle_hook",
                    Args::new([
                        text("kanban_task_completed"),
                        world.get(&created, "root_id").await?,
                    ])
                    .with(
                        "board",
                        world
                            .call(
                                &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                                "get_current_board",
                                Args::default(),
                            )
                            .await?,
                    )
                    .with(
                        "assignee",
                        if world.is_true(&root).await? {
                            world.get(&root, "assignee").await?
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "run_id",
                        if world.is_true(&run).await? {
                            world.get(&run, "id").await?
                        } else {
                            Val::None
                        },
                    )
                    .with("summary", activation_summary.clone()),
                )
                .await?;
        }
        Ok(created.clone())
    })
}

/// `hermes_cli.kanban_swarm:_create_swarm_uncommitted`
fn create_swarm_uncommitted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let mut goal = locals.take("goal");
        let workers = locals.take("workers");
        let mut verifier_assignee = locals.take("verifier_assignee");
        let mut synthesizer_assignee = locals.take("synthesizer_assignee");
        let root_title = locals.take("root_title");
        let verifier_title = locals.take("verifier_title");
        let synthesizer_title = locals.take("synthesizer_title");
        let tenant = locals.take("tenant");
        let created_by = locals.take("created_by");
        let workspace_kind = locals.take("workspace_kind");
        let workspace_path = locals.take("workspace_path");
        let priority = locals.take("priority");
        let idempotency_key = locals.take("idempotency_key");
        goal = call(
            world,
            "hermes_cli.kanban_swarm:_require_text",
            Args::new([goal.clone(), text("goal")]),
        )
        .await?;
        verifier_assignee = call(
            world,
            "hermes_cli.kanban_swarm:_require_text",
            Args::new([verifier_assignee.clone(), text("verifier_assignee")]),
        )
        .await?;
        synthesizer_assignee = call(
            world,
            "hermes_cli.kanban_swarm:_require_text",
            Args::new([synthesizer_assignee.clone(), text("synthesizer_assignee")]),
        )
        .await?;
        let worker_specs = call(world, "builtins:list", Args::new([workers.clone()])).await?;
        if !world.is_true(&worker_specs).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("at least one worker is required")]),
                )
                .await?,
            )
            .await);
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:enumerate",
                Args::new([worker_specs.clone()]).with("start", Val::Int(1)),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let i = part_3;
            let spec = part_4;
            call(
                world,
                "hermes_cli.kanban_swarm:_require_text",
                Args::new([world.get(&spec, "profile").await?, {
                    let mut shown_5 = String::new();
                    shown_5.push_str("workers[");
                    shown_5 += &shown(world, &i, ' ', "").await?;
                    shown_5.push_str("].profile");
                    Val::from(shown_5)
                }]),
            )
            .await?;
            call(
                world,
                "hermes_cli.kanban_swarm:_require_text",
                Args::new([world.get(&spec, "title").await?, {
                    let mut shown_6 = String::new();
                    shown_6.push_str("workers[");
                    shown_6 += &shown(world, &i, ' ', "").await?;
                    shown_6.push_str("].title");
                    Val::from(shown_6)
                }]),
            )
            .await?;
        }
        let common = call(
            world,
            "builtins:dict",
            Args::default()
                .with("created_by", created_by.clone())
                .with("tenant", tenant.clone())
                .with("workspace_kind", workspace_kind.clone())
                .with("workspace_path", workspace_path.clone()),
        )
        .await?;
        let root = world.call(&world.look_up("hermes_cli.kanban_swarm:kb").await?, "create_task", Args::new([conn.clone()]).with("title", { let first_8 = root_title.clone();
if world.is_true(&first_8).await? { first_8 } else { { let mut shown_7 = String::new();
shown_7.push_str("Swarm: ");
shown_7 += &shown(world, &item(world, &item(world, &world.call(&goal, "splitlines", Args::default()).await?, &Val::Int(0)).await?, &slice(world, Val::None, Val::Int(80), Val::None).await?).await?, ' ', "").await?;
Val::from(shown_7) } } }).with("body", { let mut shown_9 = String::new();
shown_9.push_str("Kanban Swarm v1 planning/root card. This card is completed immediately so parallel workers can start while it remains the shared blackboard and audit anchor.\n\nGoal:\n");
shown_9 += &shown(world, &goal, ' ', "").await?;
Val::from(shown_9) }).with("assignee", created_by.clone()).with("priority", priority.clone()).with("idempotency_key", idempotency_key.clone()).with("initial_status", text("blocked")).all_named(&common, world).await?).await?;
        let existing = world
            .call(
                &call(
                    world,
                    "hermes_cli.kanban_swarm:latest_blackboard",
                    Args::new([conn.clone(), root.clone()]),
                )
                .await?,
                "get",
                Args::new([text("topology")]),
            )
            .await?;
        let mut worker_ids = Val::None;
        if world
            .is_instance(&existing, &world.name("builtins:dict")?)
            .await?
        {
            worker_ids = list({
                let mut all_10 = Vec::new();
                let mut each_11 = Each::of(
                    world,
                    &world
                        .call(
                            &existing,
                            "get",
                            Args::new([text("worker_ids"), list(vec![])]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_12) = each_11.next(world).await? {
                    let x = thing_12;
                    if !world.is_true(&x).await? {
                        continue;
                    }
                    all_10.push(call(world, "builtins:str", Args::new([x.clone()])).await?);
                }
                all_10
            });
            let verifier_id = world
                .call(&existing, "get", Args::new([text("verifier_id")]))
                .await?;
            let synthesizer_id = world
                .call(&existing, "get", Args::new([text("synthesizer_id")]))
                .await?;
            if world.is_true(&worker_ids).await?
                && world.is_true(&verifier_id).await?
                && world.is_true(&synthesizer_id).await?
            {
                return call(
                    world,
                    "hermes_cli.kanban_swarm:SwarmCreated",
                    Args::new([
                        root.clone(),
                        worker_ids.clone(),
                        call(world, "builtins:str", Args::new([verifier_id.clone()])).await?,
                        call(world, "builtins:str", Args::new([synthesizer_id.clone()])).await?,
                    ]),
                )
                .await;
            }
        }
        let context_suffix = call(
            world,
            "hermes_cli.kanban_swarm:_swarm_context",
            Args::new([root.clone(), goal.clone()]),
        )
        .await?;
        worker_ids = list({
            let mut all_13 = Vec::new();
            let mut each_14 = Each::of(world, &worker_specs).await?;
            while let Some(thing_15) = each_14.next(world).await? {
                let spec_2 = thing_15;
                all_13.push(
                    world
                        .call(
                            &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                            "create_task",
                            Args::new([conn.clone()])
                                .with("title", world.get(&spec_2, "title").await?)
                                .with(
                                    "body",
                                    op(
                                        world,
                                        Op::Add,
                                        &{
                                            let first_16 = world.get(&spec_2, "body").await?;
                                            if world.is_true(&first_16).await? {
                                                first_16
                                            } else {
                                                text("")
                                            }
                                        },
                                        &context_suffix,
                                    )
                                    .await?,
                                )
                                .with("assignee", world.get(&spec_2, "profile").await?)
                                .with("parents", list(vec![root.clone()]))
                                .with("priority", {
                                    let first_17 = world.get(&spec_2, "priority").await?;
                                    if world.is_true(&first_17).await? {
                                        first_17
                                    } else {
                                        priority.clone()
                                    }
                                })
                                .with("skills", {
                                    let first_18 = world.get(&spec_2, "skills").await?;
                                    if world.is_true(&first_18).await? {
                                        first_18
                                    } else {
                                        Val::None
                                    }
                                })
                                .with(
                                    "max_runtime_seconds",
                                    world.get(&spec_2, "max_runtime_seconds").await?,
                                )
                                .all_named(&common, world)
                                .await?,
                        )
                        .await?,
                );
            }
            all_13
        });
        let verifier = world.call(&world.look_up("hermes_cli.kanban_swarm:kb").await?, "create_task", Args::new([conn.clone()]).with("title", verifier_title.clone()).with("body", op(world, Op::Add, &text("Review every worker handoff and blackboard update. Gate the swarm: complete only with metadata {\"gate\": \"pass\"} when evidence is sufficient; otherwise block with exact missing work."), &context_suffix).await?).with("assignee", verifier_assignee.clone()).with("parents", worker_ids.clone()).with("priority", priority.clone()).with("skills", list(vec![text("requesting-code-review")])).all_named(&common, world).await?).await?;
        let synthesizer = world.call(&world.look_up("hermes_cli.kanban_swarm:kb").await?, "create_task", Args::new([conn.clone()]).with("title", synthesizer_title.clone()).with("body", op(world, Op::Add, &text("Synthesize the verified worker outputs into the final deliverable. Do not start until the verifier has passed the gate."), &context_suffix).await?).with("assignee", synthesizer_assignee.clone()).with("parents", list(vec![verifier.clone()])).with("priority", priority.clone()).with("skills", list(vec![text("humanizer")])).all_named(&common, world).await?).await?;
        let created = call(
            world,
            "hermes_cli.kanban_swarm:SwarmCreated",
            Args::new([
                root.clone(),
                worker_ids.clone(),
                verifier.clone(),
                synthesizer.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "hermes_cli.kanban_swarm:post_blackboard_update",
            Args::new([conn.clone(), root.clone()])
                .with("author", created_by.clone())
                .with("key", text("topology"))
                .with(
                    "value",
                    op(
                        world,
                        Op::Or,
                        &world.call(&created, "as_dict", Args::default()).await?,
                        &{
                            let new_19 = NewDict::default();
                            new_19.put(text("goal"), goal.clone());
                            new_19.done()
                        },
                    )
                    .await?,
                ),
        )
        .await?;
        Ok(created.clone())
    })
}

/// `hermes_cli.kanban_swarm:post_blackboard_update`
fn post_blackboard_update(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let root_id = locals.take("root_id");
        let mut author = locals.take("author");
        let mut key = locals.take("key");
        let value = locals.take("value");
        call(
            world,
            "hermes_cli.kanban_swarm:_require_text",
            Args::new([root_id.clone(), text("root_id")]),
        )
        .await?;
        author = call(
            world,
            "hermes_cli.kanban_swarm:_require_text",
            Args::new([author.clone(), text("author")]),
        )
        .await?;
        key = call(
            world,
            "hermes_cli.kanban_swarm:_require_text",
            Args::new([key.clone(), text("key")]),
        )
        .await?;
        let payload = call(
            world,
            "json:dumps",
            Args::new([{
                let new_1 = NewDict::default();
                new_1.put(text("key"), key.clone());
                new_1.put(text("value"), value.clone());
                new_1.done()
            }])
            .with("ensure_ascii", Val::Bool(false))
            .with("sort_keys", Val::Bool(true)),
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                "add_comment",
                Args::new([conn.clone(), root_id.clone()])
                    .with("author", author.clone())
                    .with(
                        "body",
                        op(
                            world,
                            Op::Add,
                            &world
                                .look_up("hermes_cli.kanban_swarm:BLACKBOARD_PREFIX")
                                .await?,
                            &payload,
                        )
                        .await?,
                    ),
            )
            .await
    })
}

/// `hermes_cli.kanban_swarm:latest_blackboard`
fn latest_blackboard(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let conn = locals.take("conn");
        let root_id = locals.take("root_id");
        let merged = NewDict::default().done();
        let authors = NewDict::default().done();
        let mut payload = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &world.look_up("hermes_cli.kanban_swarm:kb").await?,
                    "list_comments",
                    Args::new([conn.clone(), root_id.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let comment = thing_2;
            let body = {
                let first_3 = world.get(&comment, "body").await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            };
            if !(world
                .is_true(
                    &world
                        .call(
                            &body,
                            "startswith",
                            Args::new([world
                                .look_up("hermes_cli.kanban_swarm:BLACKBOARD_PREFIX")
                                .await?]),
                        )
                        .await?,
                )
                .await?)
            {
                continue;
            }
            let mut done_4 = block(async {
                payload = call(
                    world,
                    "json:loads",
                    Args::new([item(
                        world,
                        &body,
                        &slice(
                            world,
                            call(
                                world,
                                "builtins:len",
                                Args::new([world
                                    .look_up("hermes_cli.kanban_swarm:BLACKBOARD_PREFIX")
                                    .await?]),
                            )
                            .await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_5) = &done_4 {
                let error_5 = error_5.clone();
                if takes(
                    world,
                    &error_5,
                    &world.look_up("json:JSONDecodeError").await?,
                )
                .await?
                {
                    done_4 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_4? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
            let key = world
                .call(&payload, "get", Args::new([text("key")]))
                .await?;
            if !(world
                .is_instance(&key, &world.name("builtins:str")?)
                .await?)
                || !world.is_true(&key).await?
            {
                continue;
            }
            put_item(
                world,
                &merged,
                &key,
                world
                    .call(&payload, "get", Args::new([text("value")]))
                    .await?,
            )
            .await?;
            put_item(world, &authors, &key, world.get(&comment, "author").await?).await?;
        }
        if world.is_true(&authors).await? {
            put_item(world, &merged, &text("_authors"), authors.clone()).await?;
        }
        Ok(merged.clone())
    })
}

/// `hermes_cli.kanban_swarm:parse_worker_arg`
fn parse_worker_arg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let parts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&raw, "split", Args::new([text(":"), Val::Int(2)]))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                all_1.push(world.call(&p, "strip", Args::default()).await?);
            }
            all_1
        });
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "worker must be profile:title or profile:title:skill,skill",
                    )]),
                )
                .await?,
            )
            .await);
        }
        let skills = if (equal(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(3),
        )
        .await?)
            && world
                .is_true(&item(world, &parts, &Val::Int(2)).await?)
                .await?
        {
            list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &item(world, &parts, &Val::Int(2)).await?,
                            "split",
                            Args::new([text(",")]),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let s = thing_6;
                    if !(world
                        .is_true(&world.call(&s, "strip", Args::default()).await?)
                        .await?)
                    {
                        continue;
                    }
                    all_4.push(world.call(&s, "strip", Args::default()).await?);
                }
                all_4
            })
        } else {
            list(vec![])
        };
        call(
            world,
            "hermes_cli.kanban_swarm:SwarmWorkerSpec",
            Args::default()
                .with("profile", item(world, &parts, &Val::Int(0)).await?)
                .with("title", item(world, &parts, &Val::Int(1)).await?)
                .with("body", item(world, &parts, &Val::Int(1)).await?)
                .with("skills", skills.clone()),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.kanban_swarm:SwarmCreated.as_dict",
        swarm_created_as_dict
    ),
    code!("hermes_cli.kanban_swarm:_require_text", require_text),
    code!("hermes_cli.kanban_swarm:_swarm_context", swarm_context),
    code!(
        "hermes_cli.kanban_swarm:_activate_root_inline",
        activate_root_inline
    ),
    code!("hermes_cli.kanban_swarm:create_swarm", create_swarm),
    code!(
        "hermes_cli.kanban_swarm:_create_swarm_uncommitted",
        create_swarm_uncommitted
    ),
    code!(
        "hermes_cli.kanban_swarm:post_blackboard_update",
        post_blackboard_update
    ),
    code!(
        "hermes_cli.kanban_swarm:latest_blackboard",
        latest_blackboard
    ),
    code!("hermes_cli.kanban_swarm:parse_worker_arg", parse_worker_arg),
];
