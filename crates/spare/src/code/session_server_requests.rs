//! `gateway.session_server_requests` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_server_requests:waiting`
fn waiting(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let session_id = locals.take("session_id");
        let method = locals.take("method");
        let scope_1 = world
            .look_up("gateway.session_server_requests:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool({
                let mut found_3 = false;
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("gateway.session_server_requests:_open")
                                .await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let p = thing_6;
                    if ((equal(world, &world.get(&p, "session_id").await?, &session_id).await?)
                        && (is_same(&world.get(&p, "events").await?, &events))
                        && (equal(world, &world.get(&p, "method").await?, &method).await?))
                    {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            })));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_server_requests:open_requests`
fn open_requests(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let session_id = locals.take("session_id");
        let scope_1 = world
            .look_up("gateway.session_server_requests:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let waiting_now = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("gateway.session_server_requests:_open")
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let rid = part_6;
                    let p = part_7;
                    if !((equal(world, &world.get(&p, "session_id").await?, &session_id).await?)
                        && (is_same(&world.get(&p, "events").await?, &events))
                        && world.is_true(&world.get(&p, "replay").await?).await?)
                    {
                        continue;
                    }
                    all_3.push(Val::tuple([rid.clone(), p.clone()]));
                }
                all_3
            });
            return Ok(Flow::Return(list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &waiting_now).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let [part_11, part_12] = unpack(world, &thing_10).await?;
                    let rid = part_11;
                    let p = part_12;
                    all_8.push({
                        let new_13 = NewDict::default();
                        new_13.put(text("id"), rid.clone());
                        new_13.put(text("method"), world.get(&p, "method").await?);
                        new_13.put(
                            text("params"),
                            if world.is_true(&world.get(&p, "locked").await?).await? {
                                {
                                    let new_14 = NewDict::default();
                                    new_14.all(&world.get(&p, "params").await?, world).await?;
                                    new_14.put(
                                        text("answers"),
                                        call(
                                            world,
                                            "builtins:dict",
                                            Args::new([world.get(&p, "locked").await?]),
                                        )
                                        .await?,
                                    );
                                    new_14.done()
                                }
                            } else {
                                call(
                                    world,
                                    "builtins:dict",
                                    Args::new([world.get(&p, "params").await?]),
                                )
                                .await?
                            },
                        );
                        new_13.done()
                    });
                }
                all_8
            })));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `gateway.session_server_requests:withdraw`
fn withdraw(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let session_id = locals.take("session_id");
        let method = locals.take("method");
        let mut settled = Val::None;
        let scope_1 = world
            .look_up("gateway.session_server_requests:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            settled = list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(
                    world,
                    &call(
                        world,
                        "builtins:list",
                        Args::new([world
                            .call(
                                &world
                                    .look_up("gateway.session_server_requests:_open")
                                    .await?,
                                "items",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let rid = part_6;
                    let p = part_7;
                    if !((equal(world, &world.get(&p, "session_id").await?, &session_id).await?)
                        && (is_same(&world.get(&p, "events").await?, &events))
                        && (equal(world, &world.get(&p, "method").await?, &method).await?))
                    {
                        continue;
                    }
                    all_3.push(
                        world
                            .call(
                                &world
                                    .look_up("gateway.session_server_requests:_open")
                                    .await?,
                                "pop",
                                Args::new([rid.clone()]),
                            )
                            .await?,
                    );
                }
                all_3
            });
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_8 = Each::of(world, &settled).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            let pending = thing_9;
            world
                .call(&world.get(&pending, "event").await?, "set", Args::default())
                .await?;
        }
        call(world, "builtins:len", Args::new([settled.clone()])).await
    })
}

/// `gateway.session_server_requests:lock_answer`
fn lock_answer(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let request_id = locals.take("request_id");
        let question_id = locals.take("question_id");
        let answer = locals.take("answer");
        let session_ok = locals.take("session_ok");
        let mut pending = Val::None;
        let mut remaining = Val::None;
        let scope_1 = world
            .look_up("gateway.session_server_requests:_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            pending = world
                .call(
                    &world
                        .look_up("gateway.session_server_requests:_open")
                        .await?,
                    "get",
                    Args::new([request_id.clone()]),
                )
                .await?;
            if pending.is_none()
                || (world.get(&pending, "qids").await?.is_none())
                || !(world
                    .is_true(
                        &world
                            .call(
                                &session_ok,
                                "__call__",
                                Args::new([
                                    world.get(&pending, "session_id").await?,
                                    world.get(&pending, "events").await?,
                                ]),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            if !contains(world, &world.get(&pending, "qids").await?, &question_id).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([question_id.clone()]),
                    )
                    .await?,
                )
                .await);
            }
            let new_3 = answer.clone();
            put_item(
                world,
                &world.get(&pending, "locked").await?,
                &question_id,
                new_3,
            )
            .await?;
            remaining = list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &world.get(&pending, "qids").await?).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let qid = thing_6;
                    if !(!contains(world, &world.get(&pending, "locked").await?, &qid).await?) {
                        continue;
                    }
                    all_4.push(qid.clone());
                }
                all_4
            });
            if !world.is_true(&remaining).await? {
                world
                    .call(
                        &world
                            .look_up("gateway.session_server_requests:_open")
                            .await?,
                        "pop",
                        Args::new([request_id.clone(), Val::None]),
                    )
                    .await?;
                world
                    .set(
                        &pending,
                        "result",
                        call(
                            world,
                            "gateway.session_server_requests:settle_batch",
                            Args::new([world.get(&pending, "locked").await?])
                                .with("ended", text("submitted")),
                        )
                        .await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&remaining).await? {
            world
                .call(&world.get(&pending, "event").await?, "set", Args::default())
                .await?;
        }
        Ok(remaining.clone())
    })
}

/// `gateway.session_server_requests:_ask`
fn ask(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let events = locals.take("events");
        let session_id = locals.take("session_id");
        let method = locals.take("method");
        let params = locals.take("params");
        let cancelled = locals.take("cancelled");
        let timeout = locals.take("timeout");
        let qids = locals.take("qids");
        let replay = locals.take("replay");
        let target = locals.take("target");
        if target.is_none()
            && !(world
                .is_true(
                    &world
                        .call(
                            &world.get(&events, "fanout").await?,
                            "transports",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if !target.is_none()
            && world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([target.clone(), text("closed"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let request_id = {
            let mut shown_1 = String::new();
            shown_1.push_str("srq-");
            shown_1 += &shown(
                world,
                &item(
                    world,
                    &world
                        .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                        .await?,
                    &slice(world, Val::None, Val::Int(12), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let pending = call(
            world,
            "gateway.session_server_requests:_Pending",
            Args::new([
                session_id.clone(),
                qids.clone(),
                events.clone(),
                method.clone(),
                {
                    let new_2 = NewDict::default();
                    new_2.put(text("session_id"), session_id.clone());
                    new_2.all(&params, world).await?;
                    new_2.done()
                },
                replay.clone(),
                target.clone(),
            ]),
        )
        .await?;
        let scope_3 = world
            .look_up("gateway.session_server_requests:_lock")
            .await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let new_5 = pending.clone();
            put_item(
                world,
                &world
                    .look_up("gateway.session_server_requests:_open")
                    .await?,
                &request_id,
                new_5,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let frame = {
            let new_6 = NewDict::default();
            new_6.put(text("jsonrpc"), text("2.0"));
            new_6.put(text("id"), request_id.clone());
            new_6.put(text("method"), method.clone());
            new_6.put(text("params"), world.get(&pending, "params").await?);
            new_6.done()
        };
        if !target.is_none() {
            if matches!(
                world
                    .call(&target, "write", Args::new([frame.clone()]))
                    .await?,
                Val::Bool(false)
            ) {
                let scope_7 = world
                    .look_up("gateway.session_server_requests:_lock")
                    .await?;
                enter(world, &scope_7).await?;
                let done_8 = block(async {
                    world
                        .call(
                            &world
                                .look_up("gateway.session_server_requests:_open")
                                .await?,
                            "pop",
                            Args::new([request_id.clone(), Val::None]),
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
                return Ok(Val::None);
            }
        } else {
            let scope_9 = world
                .look_up("gateway.session_server_requests:_lock")
                .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                world
                    .set(
                        &pending,
                        "recipients",
                        call(
                            world,
                            "builtins:frozenset",
                            Args::new([world
                                .call(
                                    &world.get(&events, "fanout").await?,
                                    "transports",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            world
                .call(
                    &world.get(&events, "fanout").await?,
                    "write",
                    Args::new([frame.clone()]),
                )
                .await?;
        }
        let session_prompt_hooks = world.look_up("gateway.session_prompt_hooks").await?;
        let hooked = world
            .call(
                &session_prompt_hooks,
                "request_opened",
                Args::new([
                    events.clone(),
                    session_id.clone(),
                    request_id.clone(),
                    method.clone(),
                    world.get(&pending, "params").await?,
                    replay.clone(),
                ]),
            )
            .await?;
        let mut waited = Val::Float(0.0);
        let mut reason = text("timeout");
        let mut gone = Val::None;
        while !(world
            .is_true(
                &world
                    .call(
                        &world.get(&pending, "event").await?,
                        "wait",
                        Args::new([world
                            .look_up("gateway.session_server_requests:_POLL_S")
                            .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            waited = change(
                world,
                Op::Add,
                &waited,
                &world
                    .look_up("gateway.session_server_requests:_POLL_S")
                    .await?,
            )
            .await?;
            if world
                .is_true(&world.call(&cancelled, "__call__", Args::default()).await?)
                .await?
            {
                reason = text("interrupted");
                break;
            }
            if !timeout.is_none()
                && (ordered(world, &waited, &timeout, std::cmp::Ordering::is_ge).await?)
            {
                break;
            }
            if !target.is_none()
                && world
                    .is_true(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([target.clone(), text("closed"), Val::Bool(false)]),
                        )
                        .await?,
                    )
                    .await?
            {
                reason = text("interrupted");
                break;
            }
            if target.is_none()
                && world
                    .is_true(&world.get(&pending, "recipients").await?)
                    .await?
            {
                let scope_11 = world
                    .look_up("gateway.session_server_requests:_lock")
                    .await?;
                enter(world, &scope_11).await?;
                let done_12 = block(async {
                    gone = call(
                        world,
                        "gateway.session_server_requests:_all_declined",
                        Args::new([pending.clone()]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_11, done_12).await? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if world.is_true(&gone).await? {
                    reason = text("interrupted");
                    break;
                }
            }
        }
        let mut still_open = Val::None;
        let scope_13 = world
            .look_up("gateway.session_server_requests:_lock")
            .await?;
        enter(world, &scope_13).await?;
        let done_14 = block(async {
            still_open = Val::Bool(is_same(
                &world
                    .call(
                        &world
                            .look_up("gateway.session_server_requests:_open")
                            .await?,
                        "pop",
                        Args::new([request_id.clone(), Val::None]),
                    )
                    .await?,
                &pending,
            ));
            if world.is_true(&still_open).await? && (!world.get(&pending, "qids").await?.is_none())
            {
                world
                    .set(
                        &pending,
                        "result",
                        call(
                            world,
                            "gateway.session_server_requests:settle_batch",
                            Args::new([world.get(&pending, "locked").await?]).with(
                                "ended",
                                if equal(world, &reason, &text("interrupted")).await? {
                                    text("cancelled")
                                } else {
                                    text("timed_out")
                                },
                            ),
                        )
                        .await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_13, done_14).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&still_open).await? {
            let scope_15 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_15).await?;
            let done_16 = block(async {
                world
                    .call(
                        &events,
                        "publish",
                        Args::new([session_id.clone(), {
                            let new_17 = NewDict::default();
                            new_17.put(text("id"), request_id.clone());
                            new_17.put(text("method"), method.clone());
                            new_17.put(text("reason"), reason.clone());
                            new_17.done()
                        }])
                        .with("event_type", text("request.cancel")),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_15, done_16).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            world
                .call(
                    &session_prompt_hooks,
                    "request_settled",
                    Args::new([hooked.clone(), reason.clone()]),
                )
                .await?;
            return Ok(if !world.get(&pending, "qids").await?.is_none() {
                pending.clone()
            } else {
                Val::None
            });
        }
        let scope_18 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_18).await?;
        let done_19 = block(async {
            if target.is_none() {
                world
                    .call(
                        &events,
                        "publish",
                        Args::new([session_id.clone(), {
                            let new_20 = NewDict::default();
                            new_20.put(text("id"), request_id.clone());
                            new_20.put(text("method"), method.clone());
                            new_20.put(text("reason"), text("resolved"));
                            new_20.done()
                        }])
                        .with("event_type", text("request.cancel")),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_18, done_19).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &session_prompt_hooks,
                "request_settled",
                Args::new([hooked.clone(), text("resolved")]),
            )
            .await?;
        Ok(pending.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_server_requests:waiting", waiting),
    code!(
        "gateway.session_server_requests:open_requests",
        open_requests
    ),
    code!("gateway.session_server_requests:withdraw", withdraw),
    code!("gateway.session_server_requests:lock_answer", lock_answer),
    code!("gateway.session_server_requests:_ask", ask),
];
