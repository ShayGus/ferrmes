//! `agent.stream_diag` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.stream_diag:stream_diag_init`
fn stream_diag_init(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("started_at"),
                call(world, "time:time", Args::default()).await?,
            );
            new_1.put(text("first_chunk_at"), Val::None);
            new_1.put(text("chunks"), Val::Int(0));
            new_1.put(text("bytes"), Val::Int(0));
            new_1.put(text("headers"), NewDict::default().done());
            new_1.put(text("http_status"), Val::None);
            new_1.put(text("serving_provider"), Val::None);
            new_1.put(text("finish_reason_seen"), Val::Bool(false));
            new_1.done()
        })
    })
}

/// `agent.stream_diag:stream_diag_capture_response`
fn stream_diag_capture_response(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let diag = locals.take("diag");
        let http_response = locals.take("http_response");
        if http_response.is_none()
            || !(world
                .is_instance(&diag, &world.name("builtins:dict")?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            put_item(
                world,
                &diag,
                &text("http_status"),
                call(
                    world,
                    "builtins:getattr",
                    Args::new([http_response.clone(), text("status_code"), Val::None]),
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_3 = block(async {
            let headers = {
                let first_4 = call(
                    world,
                    "builtins:getattr",
                    Args::new([http_response.clone(), text("headers"), Val::None]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    NewDict::default().done()
                }
            };
            let captured = NewDict::default().done();
            let mut val = Val::None;
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up("agent.stream_diag:STREAM_DIAG_HEADERS")
                    .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let name = thing_6;
                let mut done_7 = block(async {
                    if world
                        .is_true(&{
                            val = world
                                .call(&headers, "get", Args::new([name.clone()]))
                                .await?;
                            val.clone()
                        })
                        .await?
                    {
                        put_item(
                            world,
                            &captured,
                            &name,
                            item(
                                world,
                                &call(world, "builtins:str", Args::new([val.clone()])).await?,
                                &slice(world, Val::None, Val::Int(120), Val::None).await?,
                            )
                            .await?,
                        )
                        .await?;
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_8) = &done_7 {
                    let error_8 = error_8.clone();
                    if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                        done_7 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_7? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            put_item(world, &diag, &text("headers"), captured.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_3 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                done_3 = block(async { Ok(Flow::Next) }).await;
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

/// `agent.stream_diag:_best_effort`
fn best_effort(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let default = locals.shared("default");
        let wrap = world.closure(
            "agent.stream_diag:_best_effort.<locals>.wrap",
            &[],
            best_effort_wrap,
            vec![Param {
                name: "fn",
                kind: "",
                default: None,
            }],
            &[("default", &default)],
        );
        Ok(wrap.clone())
    })
}

/// `agent.stream_diag:_best_effort.<locals>.wrap`
fn best_effort_wrap(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.shared("fn");
        let default = locals.shared("default");
        let guarded = world
            .call(
                &call(world, "functools:wraps", Args::new([fn_.get()])).await?,
                "__call__",
                Args::new([world.closure(
                    "agent.stream_diag:_best_effort.<locals>.wrap.<locals>.guarded",
                    &[],
                    best_effort_wrap_guarded,
                    vec![
                        Param {
                            name: "args",
                            kind: "*",
                            default: None,
                        },
                        Param {
                            name: "kwargs",
                            kind: "**",
                            default: None,
                        },
                    ],
                    &[("default", &default), ("fn", &fn_)],
                )]),
            )
            .await?;
        Ok(guarded.clone())
    })
}

/// `agent.stream_diag:_best_effort.<locals>.wrap.<locals>.guarded`
fn best_effort_wrap_guarded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let default = locals.shared("default");
        let fn_ = locals.shared("fn");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &fn_.get(),
                        "__call__",
                        Args::default()
                            .all(&args_, world)
                            .await?
                            .all_named(&kwargs, world)
                            .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.stream_diag:logger").await?,
                            "debug",
                            Args::new([
                                text("timing diagnostic %s failed"),
                                world.get(&fn_.get(), "__name__").await?,
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(default.get()));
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

/// `agent.stream_diag:api_timing_start`
fn api_timing_start(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let value_1 = {
            let new_2 = NewDict::default();
            new_2.put(
                text("send"),
                call(world, "time:monotonic", Args::default()).await?,
            );
            new_2.done()
        };
        let timing = value_1.clone();
        world.set(&agent, "_api_timing", value_1.clone()).await?;
        Ok(timing.clone())
    })
}

/// `agent.stream_diag:_current_timing`
fn current_timing(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let timing = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), text("_api_timing"), Val::None]),
        )
        .await?;
        let by_agent = call(
            world,
            "builtins:getattr",
            Args::new([
                world.look_up("agent.stream_diag:_attempt_owner").await?,
                text("by_agent"),
                Val::None,
            ]),
        )
        .await?;
        let mut owned = Val::None;
        let mut done_1 = block(async {
            owned = if !by_agent.is_none() {
                world
                    .call(&by_agent, "get", Args::new([agent.clone()]))
                    .await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                done_1 = block(async {
                    owned = Val::None;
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
        if !owned.is_none() && (!is_same(&owned, &timing)) {
            return Ok(Val::None);
        }
        Ok(
            if world
                .is_instance(&timing, &world.name("builtins:dict")?)
                .await?
            {
                timing.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `agent.stream_diag:api_timed_open`
fn api_timed_open(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let open_fn = locals.take("open_fn");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let timing = call(
            world,
            "agent.stream_diag:api_timing_start",
            Args::new([agent.clone()]),
        )
        .await?;
        if world
            .is_instance(&timing, &world.name("builtins:dict")?)
            .await?
        {
            let by_agent = world
                .call(
                    &world
                        .get(
                            &world.look_up("agent.stream_diag:_attempt_owner").await?,
                            "__dict__",
                        )
                        .await?,
                    "setdefault",
                    Args::new([
                        text("by_agent"),
                        call(world, "weakref:WeakKeyDictionary", Args::default()).await?,
                    ]),
                )
                .await?;
            let scope_1 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:TypeError")?]),
            )
            .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                put_item(world, &by_agent, &agent, timing.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let opened = world
            .call(
                &open_fn,
                "__call__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await?;
        call(
            world,
            "agent.stream_diag:api_timing_mark",
            Args::new([timing.clone(), text("headers")]),
        )
        .await?;
        Ok(opened.clone())
    })
}

/// `agent.stream_diag:api_timing_mark`
fn api_timing_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let owner = locals.take("owner");
        let hop = locals.take("hop");
        let timing = if world
            .is_instance(&owner, &world.name("builtins:dict")?)
            .await?
        {
            owner.clone()
        } else {
            call(
                world,
                "agent.stream_diag:_current_timing",
                Args::new([owner.clone()]),
            )
            .await?
        };
        if world
            .is_instance(&timing, &world.name("builtins:dict")?)
            .await?
            && (!contains(world, &timing, &hop).await?)
        {
            put_item(
                world,
                &timing,
                &hop,
                call(world, "time:monotonic", Args::default()).await?,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.stream_diag:api_timing_field`
fn api_timing_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let timing = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), text("_api_timing"), Val::None]),
        )
        .await?;
        if !(world
            .is_instance(&timing, &world.name("builtins:dict")?)
            .await?)
            || (!contains(world, &timing, &text("send")).await?)
        {
            return Ok(text(""));
        }
        let send = item(world, &timing, &text("send")).await?;
        let field = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 =
                        Each::of(world, &world.look_up("agent.stream_diag:_API_HOPS").await?)
                            .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let name = part_4;
                        let hop = part_5;
                        if !(contains(world, &timing, &hop).await?) {
                            continue;
                        }
                        all_1.push({
                            let mut shown_6 = String::new();
                            shown_6.push_str(" ");
                            shown_6 += &shown(world, &name, ' ', "").await?;
                            shown_6.push_str("=");
                            shown_6 += &shown(
                                world,
                                &call(
                                    world,
                                    "builtins:max",
                                    Args::new([
                                        Val::Float(0.0),
                                        op(
                                            world,
                                            Op::Sub,
                                            &item(world, &timing, &hop).await?,
                                            &send,
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                                ' ',
                                ".2f",
                            )
                            .await?;
                            shown_6.push_str("s");
                            Val::from(shown_6)
                        });
                    }
                    all_1
                })]),
            )
            .await?;
        op(
            world,
            Op::Add,
            &field,
            &if contains(world, &timing, &text("first_kind")).await? {
                {
                    let mut shown_7 = String::new();
                    shown_7.push_str(" first=");
                    shown_7 += &shown(
                        world,
                        &item(world, &timing, &text("first_kind")).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_7)
                }
            } else {
                text("")
            },
        )
        .await
    })
}

/// `agent.stream_diag:bind_turn_trace`
fn bind_turn_trace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.shared("agent");
        let trace = world
            .call(
                &world.look_up("agent.stream_diag:TURN_TRACE").await?,
                "get",
                Args::default(),
            )
            .await?;
        if trace.is_none() {
            return Ok(Val::None);
        }
        if world.get(&trace, "owner").await?.is_none() {
            let mut done_1 = block(async {
                world
                    .set(
                        &trace,
                        "owner",
                        call(world, "weakref:ref", Args::new([agent.get()])).await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:TypeError")?).await? {
                    done_1 = block(async {
                        world
                            .set(
                                &trace,
                                "owner",
                                world.closure(
                                    "agent.stream_diag:bind_turn_trace.<locals>.<lambda>",
                                    &[],
                                    bind_turn_trace_lambda,
                                    vec![],
                                    &[("agent", &agent)],
                                ),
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
        Ok(
            if is_same(
                &world.call(&trace, "owner", Args::default()).await?,
                &agent.get(),
            ) {
                trace.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.stream_diag:bind_turn_trace.<locals>.<lambda>`
fn bind_turn_trace_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let agent = locals.shared("agent");
        Ok(agent.get())
    })
}

/// `agent.stream_diag:note_refusal`
fn note_refusal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let mut stop_reason = locals.take("stop_reason");
        let response = locals.take("response");
        if stop_reason.is_none() && !response.is_none() {
            let choices = {
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([response.clone(), text("choices"), Val::None]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    list(vec![Val::None])
                }
            };
            stop_reason = call(
                world,
                "builtins:getattr",
                Args::new([
                    item(world, &choices, &Val::Int(0)).await?,
                    text("finish_reason"),
                    Val::None,
                ]),
            )
            .await?;
        }
        if contains(
            world,
            &world.look_up("agent.stream_diag:_REFUSAL_STOPS").await?,
            &stop_reason,
        )
        .await?
        {
            call(
                world,
                "agent.stream_diag:note_first_output",
                Args::new([agent.clone(), text("refusal")]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `agent.stream_diag:note_first_output`
fn note_first_output(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let kind = locals.take("kind");
        let timing = call(
            world,
            "agent.stream_diag:_current_timing",
            Args::new([agent.clone()]),
        )
        .await?;
        if timing.is_none() {
            return Ok(Val::None);
        }
        if world.is_true(&timing).await?
            && (!contains(world, &timing, &text("first_delta")).await?)
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    call(world, "time:monotonic", Args::default()).await?,
                    kind.clone(),
                ]),
            )
            .await?;
            put_item(world, &timing, &text("first_delta"), part_1).await?;
            put_item(world, &timing, &text("first_kind"), part_2).await?;
        }
        let trace = call(
            world,
            "builtins:getattr",
            Args::new([agent.clone(), text("_api_turn_trace"), Val::None]),
        )
        .await?;
        if trace.is_none() || world.is_true(&world.get(&trace, "logged").await?).await? {
            return Ok(Val::None);
        }
        world.set(&trace, "logged", Val::Bool(true)).await?;
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                Val::tuple([text("http_send"), text("send")]),
                Val::tuple([text("headers"), text("headers")]),
                Val::tuple([text("first_chunk"), text("first_chunk")]),
                Val::tuple([text("first_delta"), text("first_delta")]),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let [part_5, part_6] = unpack(world, &thing_4).await?;
            let hop = part_5;
            let key = part_6;
            if contains(world, &timing, &key).await? {
                world
                    .call(
                        &world.get(&trace, "marks").await?,
                        "setdefault",
                        Args::new([hop.clone(), item(world, &timing, &key).await?]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &trace,
                "mark",
                Args::new([text("first_delta")]).with(
                    "first_output",
                    world
                        .call(
                            &timing,
                            "get",
                            Args::new([text("first_kind"), kind.clone()]),
                        )
                        .await?,
                ),
            )
            .await?;
        world
            .set(
                &trace,
                "session_id",
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_7 = call(
                            world,
                            "builtins:getattr",
                            Args::new([agent.clone(), text("session_id"), text("")]),
                        )
                        .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            world.get(&trace, "session_id").await?
                        }
                    }]),
                )
                .await?,
            )
            .await?;
        world
            .call(
                &world.look_up("agent.stream_diag:logger").await?,
                "info",
                Args::new([
                    text("Turn timing: %s"),
                    world.call(&trace, "line", Args::default()).await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `agent.stream_diag:flatten_exception_chain`
fn flatten_exception_chain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let seen = list(vec![]);
        let mut link = error.clone();
        while !link.is_none()
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([seen.clone()])).await?,
                &Val::Int(4),
                std::cmp::Ordering::is_lt,
            )
            .await?)
            && (!contains(world, &seen, &link).await?)
        {
            world
                .call(&seen, "append", Args::new([link.clone()]))
                .await?;
            let nxt = {
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([link.clone(), text("__cause__"), Val::None]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([link.clone(), text("__context__"), Val::None]),
                    )
                    .await?
                }
            };
            if nxt.is_none() || (is_same(&nxt, &link)) {
                break;
            }
            link = nxt.clone();
        }
        let render = world.closure(
            "agent.stream_diag:flatten_exception_chain.<locals>.render",
            &[],
            flatten_exception_chain_render,
            vec![Param {
                name: "e",
                kind: "",
                default: None,
            }],
            &[],
        );
        Ok(if world.is_true(&seen).await? {
            world
                .call(
                    &text(" <- "),
                    "join",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &seen).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let e = thing_4;
                            all_2.push(
                                world
                                    .call(&render, "__call__", Args::new([e.clone()]))
                                    .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?
        } else {
            world
                .get(
                    &call(world, "builtins:type", Args::new([error.clone()])).await?,
                    "__name__",
                )
                .await?
        })
    })
}

/// `agent.stream_diag:flatten_exception_chain.<locals>.render`
fn flatten_exception_chain_render(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let e = locals.take("e");
        let mut msg = world
            .call(
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([e.clone()])).await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "replace",
                Args::new([text("\n"), text(" ")]),
            )
            .await?;
        msg = if ordered(
            world,
            &call(world, "builtins:len", Args::new([msg.clone()])).await?,
            &Val::Int(140),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            op(
                world,
                Op::Add,
                &item(
                    world,
                    &msg,
                    &slice(world, Val::None, Val::Int(140), Val::None).await?,
                )
                .await?,
                &text("…"),
            )
            .await?
        } else {
            msg.clone()
        };
        Ok(if world.is_true(&msg).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(
                    world,
                    &world
                        .get(
                            &call(world, "builtins:type", Args::new([e.clone()])).await?,
                            "__name__",
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("(");
                shown_1 += &shown(world, &msg, ' ', "").await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            }
        } else {
            world
                .get(
                    &call(world, "builtins:type", Args::new([e.clone()])).await?,
                    "__name__",
                )
                .await?
        })
    })
}

/// `agent.stream_diag:_diag_fields`
fn diag_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let diag = locals.take("diag");
        let value_1 = Val::Int(0);
        let mut bytes = value_1.clone();
        let mut chunks = value_1.clone();
        let mut elapsed = Val::Float(0.0);
        let value_2 = text("-");
        let mut ttfb = value_2.clone();
        let mut headers_repr = value_2.clone();
        let mut http_status = value_2.clone();
        let mut serving_provider = value_2.clone();
        let mut finish_reason_seen = Val::Bool(false);
        if world
            .is_instance(&diag, &world.name("builtins:dict")?)
            .await?
        {
            let mut done_3 = block(async {
                let now = call(world, "time:time", Args::default()).await?;
                bytes = call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_4 = world.call(&diag, "get", Args::new([text("bytes")])).await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?;
                chunks = call(
                    world,
                    "builtins:int",
                    Args::new([{
                        let first_5 = world
                            .call(&diag, "get", Args::new([text("chunks")]))
                            .await?;
                        if world.is_true(&first_5).await? {
                            first_5
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?;
                let started = call(
                    world,
                    "builtins:float",
                    Args::new([{
                        let first_6 = world
                            .call(&diag, "get", Args::new([text("started_at")]))
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            now.clone()
                        }
                    }]),
                )
                .await?;
                elapsed = call(
                    world,
                    "builtins:max",
                    Args::new([Val::Float(0.0), op(world, Op::Sub, &now, &started).await?]),
                )
                .await?;
                let first = world
                    .call(&diag, "get", Args::new([text("first_chunk_at")]))
                    .await?;
                if !first.is_none() {
                    ttfb = {
                        let mut shown_7 = String::new();
                        shown_7 += &shown(
                            world,
                            &call(
                                world,
                                "builtins:max",
                                Args::new([
                                    Val::Float(0.0),
                                    op(
                                        world,
                                        Op::Sub,
                                        &call(world, "builtins:float", Args::new([first.clone()]))
                                            .await?,
                                        &started,
                                    )
                                    .await?,
                                ]),
                            )
                            .await?,
                            ' ',
                            ".2f",
                        )
                        .await?;
                        shown_7.push_str("s");
                        Val::from(shown_7)
                    };
                }
                let headers = {
                    let first_8 = world
                        .call(&diag, "get", Args::new([text("headers")]))
                        .await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        NewDict::default().done()
                    }
                };
                if world
                    .is_instance(&headers, &world.name("builtins:dict")?)
                    .await?
                    && world.is_true(&headers).await?
                {
                    headers_repr = world
                        .call(
                            &text(" "),
                            "join",
                            Args::new([list({
                                let mut all_9 = Vec::new();
                                let mut each_10 = Each::of(
                                    world,
                                    &world.call(&headers, "items", Args::default()).await?,
                                )
                                .await?;
                                while let Some(thing_11) = each_10.next(world).await? {
                                    let [part_12, part_13] = unpack(world, &thing_11).await?;
                                    let k = part_12;
                                    let v = part_13;
                                    all_9.push({
                                        let mut shown_14 = String::new();
                                        shown_14 += &shown(world, &k, ' ', "").await?;
                                        shown_14.push_str("=");
                                        shown_14 += &shown(world, &v, ' ', "").await?;
                                        Val::from(shown_14)
                                    });
                                }
                                all_9
                            })]),
                        )
                        .await?;
                }
                if !world
                    .call(&diag, "get", Args::new([text("http_status")]))
                    .await?
                    .is_none()
                {
                    http_status = call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(&diag, "get", Args::new([text("http_status")]))
                            .await?]),
                    )
                    .await?;
                }
                if world
                    .is_true(
                        &world
                            .call(&diag, "get", Args::new([text("serving_provider")]))
                            .await?,
                    )
                    .await?
                {
                    serving_provider = call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &diag, &text("serving_provider")).await?]),
                    )
                    .await?;
                }
                finish_reason_seen = call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&diag, "get", Args::new([text("finish_reason_seen")]))
                        .await?]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_15) = &done_3 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::tuple([
            http_status.clone(),
            bytes.clone(),
            chunks.clone(),
            elapsed.clone(),
            ttfb.clone(),
            serving_provider.clone(),
            finish_reason_seen.clone(),
            headers_repr.clone(),
        ]))
    })
}

/// `agent.stream_diag:log_stream_retry`
fn log_stream_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let kind = locals.take("kind");
        let error = locals.take("error");
        let attempt = locals.take("attempt");
        let max_attempts = locals.take("max_attempts");
        let mid_tool_call = locals.take("mid_tool_call");
        let diag = locals.take("diag");
        let mut done_1 = block(async {
let mut summary = Val::None;
let mut done_2 = block(async {
summary = world.call(&agent, "_summarize_api_error", Args::new([error.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_3) = &done_2 {
let error_3 = error_3.clone();
if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
done_2 = block(async {
summary = call(world, "builtins:str", Args::new([error.clone()])).await?;
Ok(Flow::Next)
}).await;
}
}
match done_2? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if world.is_true(&summary).await? && (ordered(world, &call(world, "builtins:len", Args::new([summary.clone()])).await?, &Val::Int(240), std::cmp::Ordering::is_gt).await?) {
summary = op(world, Op::Add, &item(world, &summary, &slice(world, Val::None, Val::Int(240), Val::None).await?).await?, &text("…")).await?;
}
let mut chain = Val::None;
let mut done_4 = block(async {
chain = call(world, "agent.stream_diag:flatten_exception_chain", Args::new([error.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
done_4 = block(async {
chain = world.get(&call(world, "builtins:type", Args::new([error.clone()])).await?, "__name__").await?;
Ok(Flow::Next)
}).await;
}
}
match done_4? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
world.call(&world.look_up("agent.stream_diag:logger").await?, "warning", Args::new([text("Stream %s on attempt %s/%s — retrying. subagent_id=%s depth=%s provider=%s base_url=%s error_type=%s error=%s chain=%s http_status=%s bytes=%d chunks=%d elapsed=%.2fs ttfb=%s serving_provider=%s finish_reason_seen=%s upstream=[%s]"), kind.clone(), attempt.clone(), max_attempts.clone(), { let first_6 = call(world, "builtins:getattr", Args::new([agent.clone(), text("_subagent_id"), Val::None])).await?;
if world.is_true(&first_6).await? { first_6 } else { text("-") } }, call(world, "builtins:getattr", Args::new([agent.clone(), text("_delegate_depth"), Val::Int(0)])).await?, { let first_7 = world.get(&agent, "provider").await?;
if world.is_true(&first_7).await? { first_7 } else { text("-") } }, { let first_8 = world.get(&agent, "base_url").await?;
if world.is_true(&first_8).await? { first_8 } else { text("-") } }, world.get(&call(world, "builtins:type", Args::new([error.clone()])).await?, "__name__").await?, summary.clone(), chain.clone()]).all(&call(world, "agent.stream_diag:_diag_fields", Args::new([diag.clone()])).await?, world).await?.with("extra", { let new_9 = NewDict::default();
new_9.put(text("mid_tool_call"), mid_tool_call.clone());
new_9.done() })).await?;
Ok(Flow::Next)
}).await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("agent.stream_diag:logger").await?,
                            "debug",
                            Args::new([text("stream-retry log emit failed")])
                                .with("exc_info", error_10.clone()),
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
        Ok(Val::None)
    })
}

/// `agent.stream_diag:emit_stream_drop`
fn emit_stream_drop(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let error = locals.take("error");
        let attempt = locals.take("attempt");
        let max_attempts = locals.take("max_attempts");
        let mid_tool_call = locals.take("mid_tool_call");
        let diag = locals.take("diag");
        let kind = if world.is_true(&mid_tool_call).await? {
            text("drop mid tool-call")
        } else {
            text("drop")
        };
        call(
            world,
            "agent.stream_diag:log_stream_retry",
            Args::new([agent.clone()])
                .with("kind", kind.clone())
                .with("error", error.clone())
                .with("attempt", attempt.clone())
                .with("max_attempts", max_attempts.clone())
                .with("mid_tool_call", mid_tool_call.clone())
                .with("diag", diag.clone()),
        )
        .await?;
        let provider = {
            let first_1 = world.get(&agent, "provider").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("provider")
            }
        };
        let mut suffix = text("");
        let mut done_2 = block(async {
            let started = if world
                .is_instance(&diag, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&diag, "get", Args::new([text("started_at")]))
                    .await?
            } else {
                Val::None
            };
            if !started.is_none() {
                suffix = {
                    let mut shown_3 = String::new();
                    shown_3.push_str(" after ");
                    shown_3 += &shown(
                        world,
                        &call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Float(0.0),
                                op(
                                    world,
                                    Op::Sub,
                                    &call(world, "time:time", Args::default()).await?,
                                    &call(world, "builtins:float", Args::new([started.clone()]))
                                        .await?,
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                        ' ',
                        ".1f",
                    )
                    .await?;
                    shown_3.push_str("s");
                    Val::from(shown_3)
                };
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_2 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_5 = block(async {
            world
                .call(
                    &agent,
                    "_buffer_diagnostic_status",
                    Args::new([{
                        let mut shown_6 = String::new();
                        shown_6.push_str("⚠️ ");
                        shown_6 += &shown(world, &provider, ' ', "").await?;
                        shown_6.push_str(" stream ");
                        shown_6 += &shown(world, &kind, ' ', "").await?;
                        shown_6.push_str(" (");
                        shown_6 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([error.clone()]))
                                        .await?,
                                    "__name__",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_6.push_str(")");
                        shown_6 += &shown(world, &suffix, ' ', "").await?;
                        shown_6.push_str(" — attempt ");
                        shown_6 += &shown(world, &attempt, ' ', "").await?;
                        shown_6.push_str("/");
                        shown_6 += &shown(world, &max_attempts, ' ', "").await?;
                        shown_6.push_str(" dropped, reconnecting");
                        Val::from(shown_6)
                    }]),
                )
                .await?;
            world
                .call(
                    &agent,
                    "_touch_activity",
                    Args::new([{
                        let mut shown_7 = String::new();
                        shown_7.push_str("stream retry ");
                        shown_7 += &shown(world, &attempt, ' ', "").await?;
                        shown_7.push_str("/");
                        shown_7 += &shown(world, &max_attempts, ' ', "").await?;
                        shown_7.push_str(" after ");
                        shown_7 += &shown(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([error.clone()]))
                                        .await?,
                                    "__name__",
                                )
                                .await?,
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_7)
                    }]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_5 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_5 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `agent.stream_diag:_failed_request`
fn failed_request(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let mut link = error.clone();
        let mut request = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(world, "builtins:range", Args::new([Val::Int(8)])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let _unused = thing_2;
            if link.is_none() {
                return Ok(Val::None);
            }
            let mut done_3 = block(async {
                request = call(
                    world,
                    "builtins:getattr",
                    Args::new([link.clone(), text("request"), Val::None]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:RuntimeError")?).await? {
                    done_3 = block(async {
                        request = Val::None;
                        Ok(Flow::Next)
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
            if !request.is_none() {
                return Ok(request.clone());
            }
            link = {
                let first_5 = world.get(&link, "__cause__").await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    world.get(&link, "__context__").await?
                }
            };
        }
        Ok(Val::None)
    })
}

/// `agent.stream_diag:_request_body_bytes`
fn request_body_bytes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request = locals.take("request");
        let content = call(
            world,
            "builtins:getattr",
            Args::new([request.clone(), text("content"), Val::None]),
        )
        .await?;
        if world
            .is_instance(&content, &world.name("builtins:str")?)
            .await?
        {
            return call(
                world,
                "builtins:len",
                Args::new([world
                    .call(&content, "encode", Args::new([text("utf-8")]))
                    .await?]),
            )
            .await;
        }
        if world
            .is_instance(
                &content,
                &Val::tuple([
                    world.name("builtins:bytes")?,
                    world.name("builtins:bytearray")?,
                    world.name("builtins:memoryview")?,
                ]),
            )
            .await?
        {
            return call(world, "builtins:len", Args::new([content.clone()])).await;
        }
        Ok(Val::None)
    })
}

/// `agent.stream_diag:connect_exhausted_notice`
fn connect_exhausted_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let attempts = locals.take("attempts");
        let base_url = locals.take("base_url");
        let urlparse = world.look_up("urllib.parse:urlparse").await?;
        let streamlifetimeexceeded = world
            .look_up("agent.stream_max_lifetime:StreamLifetimeExceeded")
            .await?;
        if world.is_instance(&error, &streamlifetimeexceeded).await? {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("❌ ");
                shown_1 += &shown(world, &error, ' ', "").await?;
                shown_1.push_str(" (");
                shown_1 += &shown(world, &attempts, ' ', "").await?;
                shown_1.push_str(" attempt");
                shown_1 += &shown(
                    world,
                    &if !equal(world, &attempts, &Val::Int(1)).await? {
                        text("s")
                    } else {
                        text("")
                    },
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(")");
                Val::from(shown_1)
            });
        }
        let request = call(
            world,
            "agent.stream_diag:_failed_request",
            Args::new([error.clone()]),
        )
        .await?;
        let host = {
            let first_2 = world
                .get(
                    &world
                        .call(
                            &urlparse,
                            "__call__",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([request.clone(), text("url"), Val::None]),
                                    )
                                    .await?;
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        {
                                            let first_3 = base_url.clone();
                                            if world.is_true(&first_3).await? {
                                                first_3
                                            } else {
                                                text("")
                                            }
                                        }
                                    }
                                }]),
                            )
                            .await?]),
                        )
                        .await?,
                    "hostname",
                )
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("the endpoint")
            }
        };
        let size = call(
            world,
            "agent.stream_diag:_request_body_bytes",
            Args::new([request.clone()]),
        )
        .await?;
        let mut line = {
            let mut shown_5 = String::new();
            shown_5.push_str("❌ Could not open a stream to ");
            shown_5 += &shown(world, &host, ' ', "").await?;
            shown_5.push_str(" after ");
            shown_5 += &shown(world, &attempts, ' ', "").await?;
            shown_5.push_str(" attempt");
            shown_5 += &shown(
                world,
                &if !equal(world, &attempts, &Val::Int(1)).await? {
                    text("s")
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            Val::from(shown_5)
        };
        if size.is_none() {
            return op(
                world,
                Op::Add,
                &line,
                &text("; the endpoint looks unreachable — try again in a moment."),
            )
            .await;
        }
        line = change(world, Op::Add, &line, &{
            let mut shown_6 = String::new();
            shown_6.push_str(" (request ");
            shown_6 += &shown(
                world,
                &call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(1),
                        call(
                            world,
                            "builtins:round",
                            Args::new([op(world, Op::Div, &size, &Val::Int(1024)).await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_6.push_str(" KB)");
            Val::from(shown_6)
        })
        .await?;
        if ordered(
            world,
            &size,
            &world
                .look_up("agent.stream_diag:LARGE_REQUEST_HINT_BYTES")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            return op(
                world,
                Op::Add,
                &line,
                &text("; the endpoint or a proxy in front of it may reject requests this large."),
            )
            .await;
        }
        op(
            world,
            Op::Add,
            &line,
            &text("; the endpoint looks unreachable — try again in a moment."),
        )
        .await
    })
}

/// `agent.stream_diag:buffer_connect_exhausted_notice`
fn buffer_connect_exhausted_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let agent = locals.take("agent");
        let error = locals.take("error");
        let attempts = locals.take("attempts");
        let base_url = locals.take("base_url");
        let text_ = call(
            world,
            "agent.stream_diag:connect_exhausted_notice",
            Args::new([error.clone()])
                .with("attempts", attempts.clone())
                .with("base_url", base_url.clone()),
        )
        .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &{
                let first_5 = call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("_retry_status_buffer"), Val::None]),
                )
                .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_4).await?;
                let _kind = part_6;
                let msg = part_7;
                if (equal(
                    world,
                    &call(world, "builtins:str", Args::new([msg.clone()])).await?,
                    &text_,
                )
                .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            return Ok(Val::None);
        }
        world
            .call(
                &agent,
                "_buffer_diagnostic_status",
                Args::new([text_.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.stream_diag:stream_diag_init", stream_diag_init),
    code!(
        "agent.stream_diag:stream_diag_capture_response",
        stream_diag_capture_response
    ),
    code!("agent.stream_diag:_best_effort", best_effort),
    code!("agent.stream_diag:api_timing_start", api_timing_start),
    code!("agent.stream_diag:_current_timing", current_timing),
    code!("agent.stream_diag:api_timed_open", api_timed_open),
    code!("agent.stream_diag:api_timing_mark", api_timing_mark),
    code!("agent.stream_diag:api_timing_field", api_timing_field),
    code!("agent.stream_diag:bind_turn_trace", bind_turn_trace),
    code!("agent.stream_diag:note_refusal", note_refusal),
    code!("agent.stream_diag:note_first_output", note_first_output),
    code!(
        "agent.stream_diag:flatten_exception_chain",
        flatten_exception_chain
    ),
    code!("agent.stream_diag:_diag_fields", diag_fields),
    code!("agent.stream_diag:log_stream_retry", log_stream_retry),
    code!("agent.stream_diag:emit_stream_drop", emit_stream_drop),
    code!("agent.stream_diag:_failed_request", failed_request),
    code!("agent.stream_diag:_request_body_bytes", request_body_bytes),
    code!(
        "agent.stream_diag:connect_exhausted_notice",
        connect_exhausted_notice
    ),
    code!(
        "agent.stream_diag:buffer_connect_exhausted_notice",
        buffer_connect_exhausted_notice
    ),
];
