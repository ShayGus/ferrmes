//! `queue` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `queue:Queue.__init__`
fn queue_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let maxsize = locals.take("maxsize");
        world.set(&this, "maxsize", maxsize.clone()).await?;
        world
            .call(&this, "_init", Args::new([maxsize.clone()]))
            .await?;
        world
            .set(
                &this,
                "mutex",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "not_empty",
                call(
                    world,
                    "threading:Condition",
                    Args::new([world.get(&this, "mutex").await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "not_full",
                call(
                    world,
                    "threading:Condition",
                    Args::new([world.get(&this, "mutex").await?]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "all_tasks_done",
                call(
                    world,
                    "threading:Condition",
                    Args::new([world.get(&this, "mutex").await?]),
                )
                .await?,
            )
            .await?;
        world.set(&this, "unfinished_tasks", Val::Int(0)).await?;
        world.set(&this, "is_shutdown", Val::Bool(false)).await?;
        Ok(Val::None)
    })
}

/// `queue:Queue.task_done`
fn queue_task_done(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "all_tasks_done").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let unfinished = op(
                world,
                Op::Sub,
                &world.get(&this, "unfinished_tasks").await?,
                &Val::Int(1),
            )
            .await?;
            if ordered(world, &unfinished, &Val::Int(0), std::cmp::Ordering::is_le).await? {
                if ordered(world, &unfinished, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("task_done() called too many times")]),
                        )
                        .await?,
                    )
                    .await);
                }
                world
                    .call(
                        &world.get(&this, "all_tasks_done").await?,
                        "notify_all",
                        Args::default(),
                    )
                    .await?;
            }
            world
                .set(&this, "unfinished_tasks", unfinished.clone())
                .await?;
            Ok(Flow::Next)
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

/// `queue:Queue.join`
fn queue_join(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "all_tasks_done").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            while world
                .is_true(&world.get(&this, "unfinished_tasks").await?)
                .await?
            {
                world
                    .call(
                        &world.get(&this, "all_tasks_done").await?,
                        "wait",
                        Args::default(),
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
        Ok(Val::None)
    })
}

/// `queue:Queue.qsize`
fn queue_qsize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "mutex").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world.call(&this, "_qsize", Args::default()).await?,
            ));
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

/// `queue:Queue.empty`
fn queue_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "mutex").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(&world.call(&this, "_qsize", Args::default()).await?)
                    .await?),
            )));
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

/// `queue:Queue.full`
fn queue_full(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "mutex").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool('compare: {
                let side_5 = Val::Int(0);
                let side_3 = world.get(&this, "maxsize").await?;
                if !(ordered(world, &side_5, &side_3, std::cmp::Ordering::is_lt).await?) {
                    break 'compare false;
                }
                let side_4 = world.call(&this, "_qsize", Args::default()).await?;
                if !(ordered(world, &side_3, &side_4, std::cmp::Ordering::is_le).await?) {
                    break 'compare false;
                }
                true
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

/// `queue:Queue.put`
fn queue_put(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        let block_ = locals.take("block");
        let timeout = locals.take("timeout");
        let scope_1 = world.get(&this, "not_full").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&world.get(&this, "is_shutdown").await?)
                .await?
            {
                return Err(raised(world, &world.look_up("queue:ShutDown").await?).await);
            }
            if ordered(
                world,
                &world.get(&this, "maxsize").await?,
                &Val::Int(0),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                if !world.is_true(&block_).await? {
                    if ordered(
                        world,
                        &world.call(&this, "_qsize", Args::default()).await?,
                        &world.get(&this, "maxsize").await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        return Err(raised(world, &world.look_up("queue:Full").await?).await);
                    }
                } else if timeout.is_none() {
                    while ordered(
                        world,
                        &world.call(&this, "_qsize", Args::default()).await?,
                        &world.get(&this, "maxsize").await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        world
                            .call(
                                &world.get(&this, "not_full").await?,
                                "wait",
                                Args::default(),
                            )
                            .await?;
                        if world
                            .is_true(&world.get(&this, "is_shutdown").await?)
                            .await?
                        {
                            return Err(
                                raised(world, &world.look_up("queue:ShutDown").await?).await
                            );
                        }
                    }
                } else if ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([text("'timeout' must be a non-negative number")]),
                        )
                        .await?,
                    )
                    .await);
                } else {
                    let endtime = op(
                        world,
                        Op::Add,
                        &call(world, "queue:time", Args::default()).await?,
                        &timeout,
                    )
                    .await?;
                    while ordered(
                        world,
                        &world.call(&this, "_qsize", Args::default()).await?,
                        &world.get(&this, "maxsize").await?,
                        std::cmp::Ordering::is_ge,
                    )
                    .await?
                    {
                        let remaining = op(
                            world,
                            Op::Sub,
                            &endtime,
                            &call(world, "queue:time", Args::default()).await?,
                        )
                        .await?;
                        if ordered(
                            world,
                            &remaining,
                            &Val::Float(0.0),
                            std::cmp::Ordering::is_le,
                        )
                        .await?
                        {
                            return Err(raised(world, &world.look_up("queue:Full").await?).await);
                        }
                        world
                            .call(
                                &world.get(&this, "not_full").await?,
                                "wait",
                                Args::new([remaining.clone()]),
                            )
                            .await?;
                        if world
                            .is_true(&world.get(&this, "is_shutdown").await?)
                            .await?
                        {
                            return Err(
                                raised(world, &world.look_up("queue:ShutDown").await?).await
                            );
                        }
                    }
                }
            }
            world
                .call(&this, "_put", Args::new([item_.clone()]))
                .await?;
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "unfinished_tasks").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "unfinished_tasks", new).await?;
            world
                .call(
                    &world.get(&this, "not_empty").await?,
                    "notify",
                    Args::default(),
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
        Ok(Val::None)
    })
}

/// `queue:Queue.get`
fn queue_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let block_ = locals.take("block");
        let timeout = locals.take("timeout");
        let scope_1 = world.get(&this, "not_empty").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&world.get(&this, "is_shutdown").await?)
                .await?
                && !(world
                    .is_true(&world.call(&this, "_qsize", Args::default()).await?)
                    .await?)
            {
                return Err(raised(world, &world.look_up("queue:ShutDown").await?).await);
            }
            if !world.is_true(&block_).await? {
                if !(world
                    .is_true(&world.call(&this, "_qsize", Args::default()).await?)
                    .await?)
                {
                    return Err(raised(world, &world.look_up("queue:Empty").await?).await);
                }
            } else if timeout.is_none() {
                while !(world
                    .is_true(&world.call(&this, "_qsize", Args::default()).await?)
                    .await?)
                {
                    world
                        .call(
                            &world.get(&this, "not_empty").await?,
                            "wait",
                            Args::default(),
                        )
                        .await?;
                    if world
                        .is_true(&world.get(&this, "is_shutdown").await?)
                        .await?
                        && !(world
                            .is_true(&world.call(&this, "_qsize", Args::default()).await?)
                            .await?)
                    {
                        return Err(raised(world, &world.look_up("queue:ShutDown").await?).await);
                    }
                }
            } else if ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_lt).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:ValueError",
                        Args::new([text("'timeout' must be a non-negative number")]),
                    )
                    .await?,
                )
                .await);
            } else {
                let endtime = op(
                    world,
                    Op::Add,
                    &call(world, "queue:time", Args::default()).await?,
                    &timeout,
                )
                .await?;
                while !(world
                    .is_true(&world.call(&this, "_qsize", Args::default()).await?)
                    .await?)
                {
                    let remaining = op(
                        world,
                        Op::Sub,
                        &endtime,
                        &call(world, "queue:time", Args::default()).await?,
                    )
                    .await?;
                    if ordered(
                        world,
                        &remaining,
                        &Val::Float(0.0),
                        std::cmp::Ordering::is_le,
                    )
                    .await?
                    {
                        return Err(raised(world, &world.look_up("queue:Empty").await?).await);
                    }
                    world
                        .call(
                            &world.get(&this, "not_empty").await?,
                            "wait",
                            Args::new([remaining.clone()]),
                        )
                        .await?;
                    if world
                        .is_true(&world.get(&this, "is_shutdown").await?)
                        .await?
                        && !(world
                            .is_true(&world.call(&this, "_qsize", Args::default()).await?)
                            .await?)
                    {
                        return Err(raised(world, &world.look_up("queue:ShutDown").await?).await);
                    }
                }
            }
            let item_ = world.call(&this, "_get", Args::default()).await?;
            world
                .call(
                    &world.get(&this, "not_full").await?,
                    "notify",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return(item_.clone()));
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

/// `queue:Queue.put_nowait`
fn queue_put_nowait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        world
            .call(
                &this,
                "put",
                Args::new([item_.clone()]).with("block", Val::Bool(false)),
            )
            .await
    })
}

/// `queue:Queue.get_nowait`
fn queue_get_nowait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "get",
                Args::default().with("block", Val::Bool(false)),
            )
            .await
    })
}

/// `queue:Queue.shutdown`
fn queue_shutdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let immediate = locals.take("immediate");
        let scope_1 = world.get(&this, "mutex").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "is_shutdown", Val::Bool(true)).await?;
            if world.is_true(&immediate).await? {
                while world
                    .is_true(&world.call(&this, "_qsize", Args::default()).await?)
                    .await?
                {
                    world.call(&this, "_get", Args::default()).await?;
                    if ordered(
                        world,
                        &world.get(&this, "unfinished_tasks").await?,
                        &Val::Int(0),
                        std::cmp::Ordering::is_gt,
                    )
                    .await?
                    {
                        let own_3 = this.clone();
                        let new = change(
                            world,
                            Op::Sub,
                            &world.get(&own_3, "unfinished_tasks").await?,
                            &Val::Int(1),
                        )
                        .await?;
                        world.set(&own_3, "unfinished_tasks", new).await?;
                    }
                }
                world
                    .call(
                        &world.get(&this, "all_tasks_done").await?,
                        "notify_all",
                        Args::default(),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&this, "not_empty").await?,
                    "notify_all",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "not_full").await?,
                    "notify_all",
                    Args::default(),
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
        Ok(Val::None)
    })
}

/// `queue:Queue._init`
fn queue_init_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "queue",
                call(world, "queue:deque", Args::default()).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `queue:Queue._qsize`
fn queue_qsize_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "queue").await?]),
        )
        .await
    })
}

/// `queue:Queue._put`
fn queue_put_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        world
            .call(
                &world.get(&this, "queue").await?,
                "append",
                Args::new([item_.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `queue:Queue._get`
fn queue_get_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &world.get(&this, "queue").await?,
                "popleft",
                Args::default(),
            )
            .await
    })
}

/// `queue:PriorityQueue._init`
fn priority_queue_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "queue", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `queue:PriorityQueue._qsize`
fn priority_queue_qsize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "queue").await?]),
        )
        .await
    })
}

/// `queue:PriorityQueue._put`
fn priority_queue_put(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        call(
            world,
            "queue:heappush",
            Args::new([world.get(&this, "queue").await?, item_.clone()]),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `queue:PriorityQueue._get`
fn priority_queue_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "queue:heappop",
            Args::new([world.get(&this, "queue").await?]),
        )
        .await
    })
}

/// `queue:LifoQueue._init`
fn lifo_queue_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world.set(&this, "queue", list(vec![])).await?;
        Ok(Val::None)
    })
}

/// `queue:LifoQueue._qsize`
fn lifo_queue_qsize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "queue").await?]),
        )
        .await
    })
}

/// `queue:LifoQueue._put`
fn lifo_queue_put(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        world
            .call(
                &world.get(&this, "queue").await?,
                "append",
                Args::new([item_.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `queue:LifoQueue._get`
fn lifo_queue_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&world.get(&this, "queue").await?, "pop", Args::default())
            .await
    })
}

/// `queue:_PySimpleQueue.__init__`
fn py_simple_queue_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_queue",
                call(world, "queue:deque", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_count",
                call(world, "threading:Semaphore", Args::new([Val::Int(0)])).await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `queue:_PySimpleQueue.put`
fn py_simple_queue_put(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        world
            .call(
                &world.get(&this, "_queue").await?,
                "append",
                Args::new([item_.clone()]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "_count").await?,
                "release",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `queue:_PySimpleQueue.get`
fn py_simple_queue_get(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let block_ = locals.take("block");
        let timeout = locals.take("timeout");
        if !timeout.is_none()
            && (ordered(world, &timeout, &Val::Int(0), std::cmp::Ordering::is_lt).await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("'timeout' must be a non-negative number")]),
                )
                .await?,
            )
            .await);
        }
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_count").await?,
                        "acquire",
                        Args::new([block_.clone(), timeout.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Err(raised(world, &world.look_up("queue:Empty").await?).await);
        }
        world
            .call(
                &world.get(&this, "_queue").await?,
                "popleft",
                Args::default(),
            )
            .await
    })
}

/// `queue:_PySimpleQueue.put_nowait`
fn py_simple_queue_put_nowait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let item_ = locals.take("item");
        world
            .call(
                &this,
                "put",
                Args::new([item_.clone()]).with("block", Val::Bool(false)),
            )
            .await
    })
}

/// `queue:_PySimpleQueue.get_nowait`
fn py_simple_queue_get_nowait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "get",
                Args::default().with("block", Val::Bool(false)),
            )
            .await
    })
}

/// `queue:_PySimpleQueue.empty`
fn py_simple_queue_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_queue").await?]),
                )
                .await?,
                &Val::Int(0),
            )
            .await?,
        ))
    })
}

/// `queue:_PySimpleQueue.qsize`
fn py_simple_queue_qsize(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:len",
            Args::new([world.get(&this, "_queue").await?]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("queue:Queue.__init__", queue_init),
    code!("queue:Queue.task_done", queue_task_done),
    code!("queue:Queue.join", queue_join),
    code!("queue:Queue.qsize", queue_qsize),
    code!("queue:Queue.empty", queue_empty),
    code!("queue:Queue.full", queue_full),
    code!("queue:Queue.put", queue_put),
    code!("queue:Queue.get", queue_get),
    code!("queue:Queue.put_nowait", queue_put_nowait),
    code!("queue:Queue.get_nowait", queue_get_nowait),
    code!("queue:Queue.shutdown", queue_shutdown),
    code!("queue:Queue._init", queue_init_2),
    code!("queue:Queue._qsize", queue_qsize_2),
    code!("queue:Queue._put", queue_put_2),
    code!("queue:Queue._get", queue_get_2),
    code!("queue:PriorityQueue._init", priority_queue_init),
    code!("queue:PriorityQueue._qsize", priority_queue_qsize),
    code!("queue:PriorityQueue._put", priority_queue_put),
    code!("queue:PriorityQueue._get", priority_queue_get),
    code!("queue:LifoQueue._init", lifo_queue_init),
    code!("queue:LifoQueue._qsize", lifo_queue_qsize),
    code!("queue:LifoQueue._put", lifo_queue_put),
    code!("queue:LifoQueue._get", lifo_queue_get),
    code!("queue:_PySimpleQueue.__init__", py_simple_queue_init),
    code!("queue:_PySimpleQueue.put", py_simple_queue_put),
    code!("queue:_PySimpleQueue.get", py_simple_queue_get),
    code!(
        "queue:_PySimpleQueue.put_nowait",
        py_simple_queue_put_nowait
    ),
    code!(
        "queue:_PySimpleQueue.get_nowait",
        py_simple_queue_get_nowait
    ),
    code!("queue:_PySimpleQueue.empty", py_simple_queue_empty),
    code!("queue:_PySimpleQueue.qsize", py_simple_queue_qsize),
];
