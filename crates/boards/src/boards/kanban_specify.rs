//! `hermes_cli.kanban_specify` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_specify:_truncate`
fn truncate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let limit = locals.take("limit");
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([text_.clone()])).await?,
            &limit,
            std::cmp::Ordering::is_le,
        )
        .await?
        {
            return Ok(text_.clone());
        }
        op(
            world,
            Op::Add,
            &item(
                world,
                &text_,
                &slice(
                    world,
                    Val::None,
                    op(world, Op::Sub, &limit, &Val::Int(1)).await?,
                    Val::None,
                )
                .await?,
            )
            .await?,
            &text("…"),
        )
        .await
    })
}

/// `hermes_cli.kanban_specify:_extract_json_blob`
fn extract_json_blob(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let fence_re = locals.take("fence_re");
        if !world.is_true(&raw).await? {
            return Ok(Val::None);
        }
        let stripped = world
            .call(
                &fence_re,
                "sub",
                Args::new([text(""), world.call(&raw, "strip", Args::default()).await?]),
            )
            .await?;
        let first = world
            .call(&stripped, "find", Args::new([text("{")]))
            .await?;
        let last = world
            .call(&stripped, "rfind", Args::new([text("}")]))
            .await?;
        if (equal(world, &first, &Val::Int(-1)).await?)
            || (equal(world, &last, &Val::Int(-1)).await?)
            || (ordered(world, &last, &first, std::cmp::Ordering::is_le).await?)
        {
            return Ok(Val::None);
        }
        let mut val = Val::None;
        let mut done_1 = block(async {
            val = call(
                world,
                "json:loads",
                Args::new([item(
                    world,
                    &stripped,
                    &slice(
                        world,
                        first.clone(),
                        op(world, Op::Add, &last, &Val::Int(1)).await?,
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
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:ValueError")?,
                    world.look_up("json:JSONDecodeError").await?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&val, &world.name("builtins:dict")?)
                .await?
            {
                val.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.kanban_specify:_nonblank`
fn nonblank(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok(
            if world.is_instance(&v, &world.name("builtins:str")?).await?
                && world
                    .is_true(&world.call(&v, "strip", Args::default()).await?)
                    .await?
            {
                v.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.kanban_specify:_title_body`
fn title_body(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parsed = locals.take("parsed");
        let title = call(
            world,
            "hermes_cli.kanban_specify:_nonblank",
            Args::new([world
                .call(&parsed, "get", Args::new([text("title")]))
                .await?]),
        )
        .await?;
        Ok(Val::tuple([
            if world.is_true(&title).await? {
                world.call(&title, "strip", Args::default()).await?
            } else {
                Val::None
            },
            call(
                world,
                "hermes_cli.kanban_specify:_nonblank",
                Args::new([world
                    .call(&parsed, "get", Args::new([text("body")]))
                    .await?]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.kanban_specify:_profile_author`
fn profile_author(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default = locals.take("default");
        let current_profile_name = world
            .look_up("hermes_cli.profiles:current_profile_name")
            .await?;
        Ok({
            let first_2 = world
                .call(&current_profile_name, "__call__", Args::default())
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = call(world, "os:environ.get", Args::new([text("USER")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        default.clone()
                    }
                }
            }
        })
    })
}

/// `hermes_cli.kanban_specify:_load_triage_task`
fn load_triage_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let mut task = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_specify:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            task = world
                .call(
                    &world.look_up("hermes_cli.kanban_specify:kb").await?,
                    "get_task",
                    Args::new([conn.clone(), task_id.clone()]),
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
        if task.is_none() {
            return Ok(Val::tuple([Val::None, text("unknown task id")]));
        }
        if !equal(world, &world.get(&task, "status").await?, &text("triage")).await? {
            return Ok(Val::tuple([Val::None, {
                let mut shown_4 = String::new();
                shown_4.push_str("task is not in triage (status=");
                shown_4 += &shown(world, &world.get(&task, "status").await?, 'r', "").await?;
                shown_4.push_str(")");
                Val::from(shown_4)
            }]));
        }
        Ok(Val::tuple([task.clone(), text("")]))
    })
}

/// `hermes_cli.kanban_specify:_task_prompt_fields`
fn task_prompt_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("task_id"), world.get(&task, "id").await?);
            new_1.put(
                text("title"),
                call(
                    world,
                    "hermes_cli.kanban_specify:_truncate",
                    Args::new([
                        {
                            let first_2 = world.get(&task, "title").await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        },
                        Val::Int(400),
                    ]),
                )
                .await?,
            );
            new_1.put(
                text("body"),
                call(
                    world,
                    "hermes_cli.kanban_specify:_truncate",
                    Args::new([
                        {
                            let first_3 = world.get(&task, "body").await?;
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                text("(no body)")
                            }
                        },
                        Val::Int(4000),
                    ]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.kanban_specify:_call_aux`
fn call_aux(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verb = locals.take("verb");
        let task_id = locals.take("task_id");
        let aux_task = locals.take("aux_task");
        let system = locals.take("system");
        let user = locals.take("user");
        let max_tokens = locals.take("max_tokens");
        let timeout = locals.take("timeout");
        let log = locals.take("log");
        let mut call_llm = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            call_llm = world.look_up("agent.auxiliary_client:call_llm").await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &log,
                            "debug",
                            Args::new([
                                text("%s: auxiliary client import failed: %s"),
                                verb.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([
                        Val::None,
                        text("auxiliary client unavailable"),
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
        let get_affinity_scope = world
            .look_up("agent.portal_tags:get_affinity_scope")
            .await?;
        let reset_affinity_scope = world
            .look_up("agent.portal_tags:reset_affinity_scope")
            .await?;
        let set_affinity_scope = world
            .look_up("agent.portal_tags:set_affinity_scope")
            .await?;
        let affinity_token = if world
            .is_true(
                &world
                    .call(&get_affinity_scope, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            Val::None
        } else {
            world
                .call(
                    &set_affinity_scope,
                    "__call__",
                    Args::new([{
                        let mut shown_3 = String::new();
                        shown_3.push_str("kanban:");
                        shown_3 += &shown(world, &task_id, ' ', "").await?;
                        Val::from(shown_3)
                    }]),
                )
                .await?
        };
        let mut resp = Val::None;
        let mut done_4 = block(async {
            resp = world
                .call(
                    &call_llm,
                    "__call__",
                    Args::default()
                        .with("task", aux_task.clone())
                        .with(
                            "messages",
                            list(vec![
                                {
                                    let new_5 = NewDict::default();
                                    new_5.put(text("role"), text("system"));
                                    new_5.put(text("content"), system.clone());
                                    new_5.done()
                                },
                                {
                                    let new_6 = NewDict::default();
                                    new_6.put(text("role"), text("user"));
                                    new_6.put(text("content"), user.clone());
                                    new_6.done()
                                },
                            ]),
                        )
                        .with("temperature", Val::Float(0.3))
                        .with("max_tokens", max_tokens.clone())
                        .with("timeout", timeout.clone()),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_4 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_7.clone());
                done_4 = block(async {
                    let suffix = if equal(world, &verb, &text("specify")).await? {
                        text(" — skipping")
                    } else {
                        text("")
                    };
                    world
                        .call(
                            &log,
                            "info",
                            Args::new([
                                text("%s: API call failed for %s (%s)%s"),
                                verb.clone(),
                                task_id.clone(),
                                exc.clone(),
                                suffix.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::tuple([Val::None, {
                        let mut shown_8 = String::new();
                        shown_8.push_str("LLM error: ");
                        shown_8 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                                    "__name__",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_8)
                    }])));
                })
                .await;
            }
        }
        let end_9 = block(async {
            if !affinity_token.is_none() {
                world
                    .call(
                        &reset_affinity_scope,
                        "__call__",
                        Args::new([affinity_token.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_9 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_10 = block(async {
            return Ok(Flow::Return(Val::tuple([
                {
                    let first_11 = world
                        .get(
                            &item(world, &world.get(&resp, "choices").await?, &Val::Int(0)).await?,
                            "message.content",
                        )
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        text("")
                    }
                },
                text(""),
            ])));
        })
        .await;
        if let Err(error_12) = &done_10 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                done_10 = block(async {
                    return Ok(Flow::Return(Val::tuple([text(""), text("")])));
                })
                .await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.kanban_specify:specify_task`
fn specify_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task_id = locals.take("task_id");
        let author = locals.take("author");
        let timeout = locals.take("timeout");
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_specify:_load_triage_task",
                Args::new([task_id.clone()]),
            )
            .await?,
        )
        .await?;
        let task = part_1;
        let mut reason = part_2;
        if task.is_none() {
            return call(
                world,
                "hermes_cli.kanban_specify:SpecifyOutcome",
                Args::new([task_id.clone(), Val::Bool(false), reason.clone()]),
            )
            .await;
        }
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.kanban_specify:_call_aux",
                Args::new([text("specify"), task_id.clone()])
                    .with("aux_task", text("triage_specifier"))
                    .with(
                        "system",
                        world
                            .look_up("hermes_cli.kanban_specify:_SYSTEM_PROMPT")
                            .await?,
                    )
                    .with(
                        "user",
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.kanban_specify:_USER_TEMPLATE")
                                    .await?,
                                "format",
                                Args::default()
                                    .all_named(
                                        &call(
                                            world,
                                            "hermes_cli.kanban_specify:_task_prompt_fields",
                                            Args::new([task.clone()]),
                                        )
                                        .await?,
                                        world,
                                    )
                                    .await?,
                            )
                            .await?,
                    )
                    .with(
                        "max_tokens",
                        world
                            .look_up("hermes_cli.kanban_specify:HERMES_KANBAN_SPECIFY_MAX_TOKENS")
                            .await?,
                    )
                    .with("timeout", {
                        let first_3 = timeout.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            Val::Int(120)
                        }
                    }),
            )
            .await?,
        )
        .await?;
        let mut raw = part_4;
        reason = part_5;
        if raw.is_none() {
            return call(
                world,
                "hermes_cli.kanban_specify:SpecifyOutcome",
                Args::new([task_id.clone(), Val::Bool(false), reason.clone()]),
            )
            .await;
        }
        raw = world.call(&raw, "strip", Args::default()).await?;
        let parsed = call(
            world,
            "hermes_cli.kanban_specify:_extract_json_blob",
            Args::new([raw.clone()]),
        )
        .await?;
        let mut new_title = Val::None;
        let mut new_body = Val::None;
        if parsed.is_none() {
            if !world.is_true(&raw).await? {
                return call(
                    world,
                    "hermes_cli.kanban_specify:SpecifyOutcome",
                    Args::new([
                        task_id.clone(),
                        Val::Bool(false),
                        text("LLM returned an empty response"),
                    ]),
                )
                .await;
            }
            let [part_6, part_7] = unpack(world, &Val::tuple([Val::None, raw.clone()])).await?;
            new_title = part_6;
            new_body = part_7;
        } else {
            let [part_8, part_9] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_specify:_title_body",
                    Args::new([parsed.clone()]),
                )
                .await?,
            )
            .await?;
            new_title = part_8;
            new_body = part_9;
            if new_body.is_none() && new_title.is_none() {
                return call(
                    world,
                    "hermes_cli.kanban_specify:SpecifyOutcome",
                    Args::new([
                        task_id.clone(),
                        Val::Bool(false),
                        text("LLM response missing title and body"),
                    ]),
                )
                .await;
            }
        }
        let mut ok_ = Val::None;
        let scope_10 = world
            .call(
                &world.look_up("hermes_cli.kanban_specify:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_12 = enter(world, &scope_10).await?;
        let done_11 = block(async {
            let conn = entered_12;
            ok_ = world
                .call(
                    &world.look_up("hermes_cli.kanban_specify:kb").await?,
                    "specify_triage_task",
                    Args::new([conn.clone(), task_id.clone()])
                        .with("title", new_title.clone())
                        .with("body", new_body.clone())
                        .with("author", {
                            let first_13 = author.clone();
                            if world.is_true(&first_13).await? {
                                first_13
                            } else {
                                call(
                                    world,
                                    "hermes_cli.kanban_specify:_profile_author",
                                    Args::default(),
                                )
                                .await?
                            }
                        }),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_10, done_11).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&ok_).await? {
            return call(
                world,
                "hermes_cli.kanban_specify:SpecifyOutcome",
                Args::new([
                    task_id.clone(),
                    Val::Bool(false),
                    text("task moved out of triage before promotion"),
                ]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.kanban_specify:SpecifyOutcome",
            Args::new([task_id.clone(), Val::Bool(true), text("specified")])
                .with("new_title", new_title.clone()),
        )
        .await
    })
}

/// `hermes_cli.kanban_specify:list_triage_ids`
fn list_triage_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let tenant = locals.take("tenant");
        let mut tasks = Val::None;
        let scope_1 = world
            .call(
                &world.look_up("hermes_cli.kanban_specify:kbc").await?,
                "connect_closing",
                Args::default(),
            )
            .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let conn = entered_3;
            tasks = world
                .call(
                    &world.look_up("hermes_cli.kanban_specify:kb").await?,
                    "list_tasks",
                    Args::new([conn.clone()])
                        .with("status", text("triage"))
                        .with("tenant", tenant.clone())
                        .with("include_archived", Val::Bool(false)),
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
        Ok(list({
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(world, &tasks).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let t = thing_6;
                all_4.push(world.get(&t, "id").await?);
            }
            all_4
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_specify:_truncate", truncate),
    code!(
        "hermes_cli.kanban_specify:_extract_json_blob",
        extract_json_blob
    ),
    code!("hermes_cli.kanban_specify:_nonblank", nonblank),
    code!("hermes_cli.kanban_specify:_title_body", title_body),
    code!("hermes_cli.kanban_specify:_profile_author", profile_author),
    code!(
        "hermes_cli.kanban_specify:_load_triage_task",
        load_triage_task
    ),
    code!(
        "hermes_cli.kanban_specify:_task_prompt_fields",
        task_prompt_fields
    ),
    code!("hermes_cli.kanban_specify:_call_aux", call_aux),
    code!("hermes_cli.kanban_specify:specify_task", specify_task),
    code!("hermes_cli.kanban_specify:list_triage_ids", list_triage_ids),
];
