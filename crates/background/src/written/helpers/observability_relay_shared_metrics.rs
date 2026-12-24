//! `hermes_cli.observability.relay_shared_metrics` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.relay_shared_metrics:_text`
fn text_(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let key = locals.take("key");
        call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world.call(&event, "get", Args::new([key.clone()])).await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_session_pair`
fn session_pair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let key = locals.take("key");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_text",
                    Args::new([event.clone(), text("session_id")]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_text",
                    Args::new([event.clone(), key.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let session_id = part_1;
        let value = part_2;
        Ok(
            if world.is_true(&session_id).await? && world.is_true(&value).await? {
                Val::tuple([session_id.clone(), value.clone()])
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_retry_ordinal`
fn retry_ordinal(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let value = world
            .call(&event, "get", Args::new([text("retry_count")]))
            .await?;
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:int")?)
                .await?
                && !(world
                    .is_instance(&value, &world.name("builtins:bool")?)
                    .await?)
                && (ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            {
                value.clone()
            } else {
                Val::Int(0)
            },
        )
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_forget`
fn forget(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let index = locals.take("index");
        let key = locals.take("key");
        let owner = locals.take("owner");
        if is_same(
            &world.call(&index, "get", Args::new([key.clone()])).await?,
            &owner,
        ) {
            world
                .call(&index, "pop", Args::new([key.clone(), Val::None]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_task_parent_handle`
fn task_parent_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let task_id = locals.take("task_id");
        let active_turn = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                    .await?,
                "active_turn",
                Args::new([world.get(&session, "session_id").await?]),
            )
            .await?;
        if !active_turn.is_none()
            && (equal(
                world,
                &world.get(&active_turn, "lease.session_id").await?,
                &world.get(&session, "session_id").await?,
            )
            .await?)
            && (equal(world, &world.get(&active_turn, "task_id").await?, &task_id).await?)
            && (!world.get(&active_turn, "handle").await?.is_none())
        {
            return world.get(&active_turn, "handle").await;
        }
        world.get(&session, "relay_session.handle").await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_with_launch_entrypoint`
fn with_launch_entrypoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        if world
            .is_true(
                &world
                    .call(&event, "get", Args::new([text("entrypoint")]))
                    .await?,
            )
            .await?
            || world
                .is_true(
                    &world
                        .call(&event, "get", Args::new([text("parent_task_id")]))
                        .await?,
                )
                .await?
            || world
                .is_true(
                    &world
                        .call(&event, "get", Args::new([text("parent_session_id")]))
                        .await?,
                )
                .await?
            || (!equal(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "execution_surface",
                        Args::new([event.clone()]),
                    )
                    .await?,
                &text("cli"),
            )
            .await?)
        {
            return Ok(event.clone());
        }
        let is_single_query_session = world
            .look_up("agent.oneshot_footprint:is_single_query_session")
            .await?;
        if !(world
            .is_true(
                &world
                    .call(&is_single_query_session, "__call__", Args::default())
                    .await?,
            )
            .await?)
        {
            return Ok(event.clone());
        }
        let get_session_env = world
            .look_up("gateway.session_context:get_session_env")
            .await?;
        let source = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(
                                        &get_session_env,
                                        "__call__",
                                        Args::new([text("HERMES_SESSION_SOURCE"), text("")]),
                                    )
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let new_2 = NewDict::default();
            new_2.all(&event, world).await?;
            new_2.put(
                text("entrypoint"),
                if contains(
                    world,
                    &world
                        .look_up(
                            "hermes_cli.observability.relay_shared_metrics:_DISPATCHED_SOURCES",
                        )
                        .await?,
                    &source,
                )
                .await?
                {
                    text("background")
                } else {
                    text("one_shot")
                },
            );
            new_2.done()
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_elapsed_ms`
fn elapsed_ms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let started_ns = locals.take("started_ns");
        call(
            world,
            "builtins:max",
            Args::new([
                Val::Int(0),
                op(
                    world,
                    Op::Floor,
                    &op(
                        world,
                        Op::Sub,
                        &call(
                            world,
                            "hermes_cli.observability.relay_shared_metrics:monotonic_ns",
                            Args::default(),
                        )
                        .await?,
                        &started_ns,
                    )
                    .await?,
                    &Val::Int(1_000_000),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_scope_handle`
fn scope_handle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let task = locals.take("task");
        Ok(if !task.is_none() {
            world.get(&task, "handle").await?
        } else {
            world.get(&session, "relay_session.handle").await?
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_sole`
fn sole(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        let unique = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &items).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let item_ = thing_3;
                new_1.put(
                    call(world, "builtins:id", Args::new([item_.clone()])).await?,
                    item_.clone(),
                );
            }
            new_1.done()
        };
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([unique.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                call(
                    world,
                    "builtins:next",
                    Args::new([call(
                        world,
                        "builtins:iter",
                        Args::new([world.call(&unique, "values", Args::default()).await?]),
                    )
                    .await?]),
                )
                .await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_identities_compatible`
fn identities_compatible(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let candidate = locals.take("candidate");
        let observed = locals.take("observed");
        if !(world
            .is_true(&item(world, &observed, &Val::Int(2)).await?)
            .await?)
            || (!equal(
                world,
                &item(world, &candidate, &Val::Int(2)).await?,
                &item(world, &observed, &Val::Int(2)).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = true;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:zip",
                    Args::new([
                        item(
                            world,
                            &candidate,
                            &slice(world, Val::None, Val::Int(2), Val::None).await?,
                        )
                        .await?,
                        item(
                            world,
                            &observed,
                            &slice(world, Val::None, Val::Int(2), Val::None).await?,
                        )
                        .await?,
                    ])
                    .with("strict", Val::Bool(true)),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let left = part_5;
                let right = part_6;
                if !(!world.is_true(&left).await?
                    || !world.is_true(&right).await?
                    || (equal(world, &left, &right).await?))
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_compatible_tool_call_keys`
fn compatible_tool_call_keys(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let task_id = locals.take("task_id");
        let identity = locals.take("identity");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&session, "tool_calls").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !((equal(world, &item(world, &key, &Val::Int(0)).await?, &task_id).await?) && world.is_true(&call(world, "hermes_cli.observability.relay_shared_metrics:_identities_compatible", Args::new([item(world, &key, &slice(world, Val::Int(1), Val::None, Val::None).await?).await?, identity.clone()])).await?).await?) { continue; }
                all_1.push(key.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_MetricsSession.<lambda>:191`
fn metrics_session_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "hermes_cli.observability.relay_shared_metrics:deque",
            Args::default().with("maxlen", Val::Int(256)),
        )
        .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_absorb_peak`
fn absorb_peak(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let into = locals.take("into");
        let segment = locals.take("segment");
        if world.get(&segment, "peak_route").await?.is_none() {
            return Ok(Val::None);
        }
        world
            .set(&into, "limit_hit", {
                let first_1 = world.get(&into, "limit_hit").await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    world.get(&segment, "limit_hit").await?
                }
            })
            .await?;
        let fuller = {
            let first_2 = Val::Bool(!world.get(&segment, "peak_window").await?.is_none());
            if world.is_true(&first_2).await? {
                Val::Bool(
                    (world.get(&into, "peak_window").await?.is_none())
                        || (ordered(
                            world,
                            &op(
                                world,
                                Op::Div,
                                &world.get(&segment, "peak_tokens").await?,
                                &world.get(&segment, "peak_window").await?,
                            )
                            .await?,
                            &op(
                                world,
                                Op::Div,
                                &world.get(&into, "peak_tokens").await?,
                                &world.get(&into, "peak_window").await?,
                            )
                            .await?,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?),
                )
            } else {
                first_2
            }
        };
        if (world.get(&into, "peak_route").await?.is_none()) || world.is_true(&fuller).await? {
            let [part_3, part_4, part_5] = unpack(
                world,
                &Val::tuple([
                    world.get(&segment, "peak_route").await?,
                    world.get(&segment, "peak_tokens").await?,
                    world.get(&segment, "peak_window").await?,
                ]),
            )
            .await?;
            world.set(&into, "peak_route", part_3).await?;
            world.set(&into, "peak_tokens", part_4).await?;
            world.set(&into, "peak_window", part_5).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.__init__`
fn runtime_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let host = locals.take("host");
        let resolved_host = {
            let first_1 = host.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                            .await?,
                        "get_runtime",
                        Args::default(),
                    )
                    .await?
            }
        };
        if resolved_host.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([text("Hermes core Relay runtime is unavailable")]),
                )
                .await?,
            )
            .await);
        }
        world.set(&this, "host", resolved_host.clone()).await?;
        world
            .set(&this, "relay", world.get(&this, "host.relay").await?)
            .await?;
        world.set(&this, "_active", Val::Bool(true)).await?;
        world
            .set(&this, "_sessions", NewDict::default().done())
            .await?;
        world
            .set(&this, "_task_sessions", NewDict::default().done())
            .await?;
        world
            .set(&this, "_turn_sessions", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "_sessions_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world
            .set(&this, "_lineages", NewDict::default().done())
            .await?;
        world
            .set(&this, "_lineage_of", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "_lineage_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_cold_expected",
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:OrderedDict",
                    Args::default(),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_cold_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_task_creation_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_task_sessions_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_send_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_send_thread", Val::None).await?;
        world
            .set(
                &this,
                "_flush_lock",
                call(world, "threading:RLock", Args::default()).await?,
            )
            .await?;
        world.set(&this, "_flush_pending", Val::Bool(false)).await?;
        world.set(&this, "_flush_thread", Val::None).await?;
        world.set(&this, "_snapshot_checked_ns", Val::None).await?;
        world
            .set(&this, "_subscriber_name", {
                let mut shown_2 = String::new();
                shown_2 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:SUBSCRIBER_NAME")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_2.push_str(".");
                shown_2 +=
                    &shown(world, &world.get(&this, "host.runtime_id").await?, ' ', "").await?;
                Val::from(shown_2)
            })
            .await?;
        world.set(&this, "subscriber", call(world, "hermes_cli.observability.relay_shared_metrics:SharedMetricsSubscriber", Args::new([call(world, "hermes_cli.observability.relay_shared_metrics:SharedMetricsStore", Args::default()).await?, world.get(&call(world, "hermes_cli.observability.relay_shared_metrics:get_version_info", Args::default()).await?, "base_version").await?]).with("runtime_id", world.get(&this, "host.runtime_id").await?)).await?).await?;
        world
            .call(
                &world.get(&this, "relay.subscribers").await?,
                "register",
                Args::new([
                    world.get(&this, "_subscriber_name").await?,
                    world.get(&this, "subscriber").await?,
                ]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "host").await?,
                "retain_managed_execution",
                Args::new([world.get(&this, "_subscriber_name").await?]),
            )
            .await?;
        world.set(&this, "_registered", Val::Bool(true)).await?;
        world
            .set(
                &this,
                "task_ledger",
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:tasks_")
                            .await?,
                        "TaskLedger",
                        Args::new([world.get(&this, "host.profile_key").await?]),
                    )
                    .await?,
            )
            .await?;
        call(
            world,
            "atexit:register",
            Args::new([world.get(&this, "shutdown").await?]),
        )
        .await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:tasks_")
                    .await?,
                "start_ledger_recovery",
                Args::new([world.get(&this, "host.profile_key").await?]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.ensure_session`
fn runtime_ensure_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("session_id")]),
        )
        .await?;
        if !world.is_true(&session_id).await? {
            return Ok(Val::None);
        }
        let mut session = Val::None;
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !(world.is_true(&world.get(&this, "_active").await?).await?) {
                return Ok(Flow::Return(Val::None));
            }
            let relay_session = world
                .call(
                    &world.get(&this, "host").await?,
                    "ensure_session",
                    Args::new([event.clone()]),
                )
                .await?;
            if relay_session.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            session = world
                .call(
                    &world.get(&this, "_sessions").await?,
                    "get",
                    Args::new([session_id.clone()]),
                )
                .await?;
            if session.is_none() {
                session = call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_MetricsSession",
                    Args::default()
                        .with("session_id", session_id.clone())
                        .with("relay_session", relay_session.clone()),
                )
                .await?;
                let new_3 = session.clone();
                put_item(
                    world,
                    &world.get(&this, "_sessions").await?,
                    &session_id,
                    new_3,
                )
                .await?;
                world
                    .call(&this, "_share_spent", Args::new([session.clone()]))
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
        let scope_4 = world.get(&session, "lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            return Ok(Flow::Return(
                if world
                    .is_true(&world.get(&session, "closing").await?)
                    .await?
                {
                    Val::None
                } else {
                    session.clone()
                },
            ));
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_client_active`
fn runtime_record_client_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session = world
            .call(&this, "ensure_session", Args::new([event.clone()]))
            .await?;
        if !session.is_none() {
            world
                .call(&this, "_emit_client_active", Args::new([session.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._emit_client_active`
fn runtime_emit_client_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let scope_1 = world.get(&session, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if !(world.is_true(&world.get(&session, "closing").await?).await?) {
world.call(&this, "_mark", Args::new([session.clone(), Val::None, world.get(&world.look_up("hermes_cli.observability.relay_shared_metrics:contract").await?, "CLIENT_ACTIVE_MARK").await?, NewDict::default().done()])).await?;
world.call(&this, "_safe", Args::new([world.get(&this, "_emit_install_snapshot_if_due").await?, session.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._emit_install_snapshot_if_due`
fn runtime_emit_install_snapshot_if_due(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let now = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:monotonic_ns",
            Args::default(),
        )
        .await?;
        if (!world.get(&this, "_snapshot_checked_ns").await?.is_none())
            && (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &world.get(&this, "_snapshot_checked_ns").await?,
                )
                .await?,
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:_SNAPSHOT_RECHECK_NS")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .set(&this, "_snapshot_checked_ns", now.clone())
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "subscriber.store").await?,
                        "install_snapshot_due",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let off_default_settings = world
            .look_up(
                "hermes_cli.observability.shared_metrics_config_off_default:off_default_settings",
            )
            .await?;
        let collect_install_snapshot = world
            .look_up("hermes_cli.observability.shared_metrics_snapshot:collect_install_snapshot")
            .await?;
        let config = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_raw_config",
            Args::default(),
        )
        .await?;
        world
            .call(
                &this,
                "_mark",
                Args::new([
                    session.clone(),
                    Val::None,
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                                .await?,
                            "INSTALL_SNAPSHOT_MARK",
                        )
                        .await?,
                    world
                        .call(
                            &collect_install_snapshot,
                            "__call__",
                            Args::new([config.clone()]),
                        )
                        .await?,
                ]),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &off_default_settings,
                    "__call__",
                    Args::new([config.clone()]),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let row = thing_2;
            world
                .call(
                    &this,
                    "_mark",
                    Args::new([
                        session.clone(),
                        Val::None,
                        world
                            .get(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:contract",
                                    )
                                    .await?,
                                "CONFIG_OFF_DEFAULT_MARK",
                            )
                            .await?,
                        row.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._mark`
fn runtime_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.take("task");
        let name = locals.take("name");
        let data = locals.take("data");
        world
            .call(
                &this,
                "_run_scoped",
                Args::new([
                    session.clone(),
                    task.clone(),
                    world.get(&this, "relay.scope.event").await?,
                    name.clone(),
                ])
                .with(
                    "handle",
                    call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_scope_handle",
                        Args::new([session.clone(), task.clone()]),
                    )
                    .await?,
                )
                .with("data", data.clone())
                .with(
                    "metadata",
                    world
                        .call(&this, "_event_metadata", Args::default())
                        .await?,
                ),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.start_task`
fn runtime_start_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let task_key = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_session_pair",
            Args::new([event.clone(), text("task_id")]),
        )
        .await?;
        if task_key.is_none() {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(world, &task_key).await?;
        let _unused = part_1;
        let task_id = part_2;
        let scope_3 = world.get(&this, "_task_creation_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let owner = world
                .call(&this, "_task_session", Args::new([event.clone()]))
                .await?;
            let mut task = Val::None;
            if !owner.is_none() {
                let scope_5 = world.get(&owner, "lock").await?;
                enter(world, &scope_5).await?;
                let done_6 = block(async {
                    if world.is_true(&world.get(&owner, "closing").await?).await? {
                        return Ok(Flow::Return(Val::None));
                    }
                    task = world
                        .call(
                            &world.get(&owner, "tasks").await?,
                            "get",
                            Args::new([task_id.clone()]),
                        )
                        .await?;
                    if !task.is_none()
                        && !(world
                            .is_true(
                                &world
                                    .call(
                                        &this,
                                        "_admits",
                                        Args::new([owner.clone(), task.clone(), event.clone()]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        return Ok(Flow::Return(Val::None));
                    }
                    return Ok(Flow::Return(task.clone()));
                })
                .await;
                match leave(world, &scope_5, done_6).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            }
            let session = world
                .call(&this, "ensure_session", Args::new([event.clone()]))
                .await?;
            if session.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let scope_7 = world.get(&session, "lock").await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                let turn_id = call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_text",
                    Args::new([event.clone(), text("turn_id")]),
                )
                .await?;
                if world
                    .is_true(&world.get(&session, "closing").await?)
                    .await?
                    || (world.is_true(&turn_id).await?
                        && (contains(
                            world,
                            &world.get(&session, "retired_turn_ids").await?,
                            &turn_id,
                        )
                        .await?))
                    || (world
                        .get(&session, "relay_session.context")
                        .await?
                        .is_none())
                {
                    return Ok(Flow::Return(Val::None));
                }
                world
                    .call(&this, "_emit_client_active", Args::new([session.clone()]))
                    .await?;
                let task_context = world
                    .call(
                        &world.get(&session, "relay_session.context").await?,
                        "copy",
                        Args::default(),
                    )
                    .await?;
                let start_fields = world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "task_start_fields",
                        Args::new([call(
                            world,
                            "hermes_cli.observability.relay_shared_metrics:_with_launch_entrypoint",
                            Args::new([world
                                .call(&this, "_with_parent_surface", Args::new([event.clone()]))
                                .await?]),
                        )
                        .await?]),
                    )
                    .await?;
                let handle = world
                    .call(
                        &task_context,
                        "run",
                        Args::new([
                            world.get(&this, "_with_scope_stack").await?,
                            world.get(&this, "relay.scope.push").await?,
                            world
                                .look_up("hermes_cli.observability.relay_shared_metrics:TASK_SCOPE")
                                .await?,
                            world.get(&this, "relay.ScopeType.Function").await?,
                        ])
                        .with(
                            "handle",
                            call(
                                world,
                                "hermes_cli.observability.relay_shared_metrics:_task_parent_handle",
                                Args::new([session.clone(), task_id.clone()]),
                            )
                            .await?,
                        )
                        .with("input", start_fields.clone())
                        .with(
                            "metadata",
                            world
                                .call(&this, "_event_metadata", Args::default())
                                .await?,
                        ),
                    )
                    .await?;
                task = call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_TaskRun",
                    Args::default()
                        .with("task_id", task_id.clone())
                        .with("handle", handle.clone())
                        .with("context", task_context.clone())
                        .with(
                            "started_ns",
                            call(
                                world,
                                "hermes_cli.observability.relay_shared_metrics:monotonic_ns",
                                Args::default(),
                            )
                            .await?,
                        )
                        .with("start_fields", start_fields.clone())
                        .with(
                            "retired_turn_ids",
                            call(
                                world,
                                "builtins:frozenset",
                                Args::new([world.get(&session, "retired_turn_ids").await?]),
                            )
                            .await?,
                        ),
                )
                .await?;
                let new_9 = task.clone();
                put_item(world, &world.get(&session, "tasks").await?, &task_id, new_9).await?;
                world
                    .call(
                        &world.get(&this, "task_ledger").await?,
                        "opened",
                        Args::new([start_fields.clone()]),
                    )
                    .await?;
                let scope_10 = world.get(&this, "_task_sessions_lock").await?;
                enter(world, &scope_10).await?;
                let done_11 = block(async {
                    let new_12 = session.clone();
                    put_item(
                        world,
                        &world.get(&this, "_task_sessions").await?,
                        &task_key,
                        new_12,
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_10, done_11).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                world
                    .call(
                        &this,
                        "_remember_turn",
                        Args::new([session.clone(), task.clone(), event.clone()]),
                    )
                    .await?;
                return Ok(Flow::Return(task.clone()));
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._with_parent_surface`
fn runtime_with_parent_surface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let parent_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("parent_session_id")]),
        )
        .await?;
        if (!equal(
            world,
            &call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_text",
                Args::new([event.clone(), text("platform")]),
            )
            .await?,
            &text("subagent"),
        )
        .await?)
            || !world.is_true(&parent_id).await?
            || world
                .is_true(
                    &world
                        .call(&event, "get", Args::new([text("execution_surface")]))
                        .await?,
                )
                .await?
        {
            return Ok(event.clone());
        }
        let mut parent = Val::None;
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            parent = world
                .call(
                    &world.get(&this, "_sessions").await?,
                    "get",
                    Args::new([parent_id.clone()]),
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
        if parent.is_none() {
            return Ok(event.clone());
        }
        let fields = {
            let first_7 = world.get(&parent, "start_fields").await?;
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let mut found_3 = None;
                    let mut each_5 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:list",
                            Args::new([world
                                .call(
                                    &world.get(&parent, "tasks").await?,
                                    "values",
                                    Args::default(),
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .await?;
                    'search_4: while let Some(thing_6) = each_5.next(world).await? {
                        let t = thing_6;
                        found_3 = Some(world.get(&t, "start_fields").await?);
                        break 'search_4;
                    }
                    match found_3 {
                        Some(found_3) => found_3,
                        None => Val::None,
                    }
                }
            }
        };
        if !world.is_true(&fields).await?
            || (contains(
                world,
                &Val::tuple([Val::None, text("other"), text("unknown")]),
                &world
                    .call(&fields, "get", Args::new([text("execution_surface")]))
                    .await?,
            )
            .await?)
        {
            return Ok(event.clone());
        }
        let [part_8, part_9] = unpack(
            world,
            &Val::tuple([
                item(world, &fields, &text("execution_surface")).await?,
                world
                    .call(&fields, "get", Args::new([text("platform"), text("none")]))
                    .await?,
            ]),
        )
        .await?;
        let surface = part_8;
        let platform = part_9;
        Ok({
            let new_10 = NewDict::default();
            new_10.all(&event, world).await?;
            new_10.put(text("execution_surface"), surface.clone());
            new_10.put(
                text("platform"),
                if !equal(world, &platform, &text("none")).await? {
                    platform.clone()
                } else {
                    surface.clone()
                },
            );
            new_10.done()
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.start_user_turn`
fn runtime_start_user_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let task = world
            .call(&this, "start_task", Args::new([event.clone()]))
            .await?;
        if !task.is_none() {
            let new_1 = Val::Bool(true);
            world
                .set(&world.get(&task, "cost").await?, "user_turn", new_1)
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._run_in_task`
fn runtime_run_in_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let task = locals.take("task");
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &world
                    .call(&world.get(&task, "context").await?, "copy", Args::default())
                    .await?,
                "run",
                Args::new([
                    world.get(&this, "_with_scope_stack").await?,
                    callback.clone(),
                ])
                .all(&args_, world)
                .await?
                .all_named(&kwargs, world)
                .await?,
            )
            .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._with_scope_stack`
fn runtime_with_scope_stack(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &world.get(&this, "relay").await?,
                "get_scope_stack",
                Args::default(),
            )
            .await?;
        world
            .call(
                &callback,
                "__call__",
                Args::default()
                    .all(&args_, world)
                    .await?
                    .all_named(&kwargs, world)
                    .await?,
            )
            .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.start_model_call`
fn runtime_start_model_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let task_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("task_id")]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &this,
                    "_task_pair",
                    Args::new([event.clone()])
                        .with("start", Val::Bool(true))
                        .with("allow_task_id_fallback", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        let mut session = part_1;
        let task = part_2;
        if world.is_true(&task_id).await? && task.is_none() {
            return Ok(Val::None);
        }
        session = {
            let first_3 = session.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(&this, "ensure_session", Args::new([event.clone()]))
                    .await?
            }
        };
        if session.is_none() {
            return Ok(Val::None);
        }
        let request_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("api_request_id")]),
        )
        .await?;
        if !world.is_true(&request_id).await? {
            return Ok(Val::None);
        }
        let model_call_key = Val::tuple([task_id.clone(), request_id.clone()]);
        let fields = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                    .await?,
                "model_call_fields",
                Args::new([event.clone()]),
            )
            .await?;
        let scope_4 = world.get(&session, "lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            if world
                .is_true(&world.get(&session, "closing").await?)
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            if !task.is_none()
                && !(world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "_admits",
                                Args::new([session.clone(), task.clone(), event.clone()])
                                    .with("current", Val::Bool(true)),
                            )
                            .await?,
                    )
                    .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let existing = world
                .call(
                    &world.get(&session, "model_calls").await?,
                    "get",
                    Args::new([model_call_key.clone()]),
                )
                .await?;
            let route = world
                .call(
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:route_")
                        .await?,
                    "call_route",
                    Args::new([event.clone()]),
                )
                .await?;
            if !existing.is_none() {
                world
                    .call(
                        &this,
                        "_emit_attempt",
                        Args::new([
                            session.clone(),
                            task.clone(),
                            existing.clone(),
                            text("failed"),
                            world.get(&existing, "attempt_error").await?,
                        ]),
                    )
                    .await?;
                let [part_6, part_7, part_8] = unpack(
                    world,
                    &Val::tuple([fields.clone(), route.clone(), text("none")]),
                )
                .await?;
                world.set(&existing, "fields", part_6).await?;
                world.set(&existing, "route", part_7).await?;
                world.set(&existing, "attempt_error", part_8).await?;
                if !task.is_none() {
                    let own_9 = task.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_9, "retry_count").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_9, "retry_count", new).await?;
                }
                return Ok(Flow::Return(Val::None));
            }
            if !task.is_none() {
                world.set(&task, "model_route", fields.clone()).await?;
                world
                    .set(&task, "selected_route", {
                        let first_10 = world.get(&task, "selected_route").await?;
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            fields.clone()
                        }
                    })
                    .await?;
                world
                    .call(
                        &world.get(&task, "model_call_ids").await?,
                        "add",
                        Args::new([request_id.clone()]),
                    )
                    .await?;
                if ordered(
                    world,
                    &call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_retry_ordinal",
                        Args::new([event.clone()]),
                    )
                    .await?,
                    &Val::Int(0),
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    let own_11 = task.clone();
                    let new = change(
                        world,
                        Op::Add,
                        &world.get(&own_11, "retry_count").await?,
                        &Val::Int(1),
                    )
                    .await?;
                    world.set(&own_11, "retry_count", new).await?;
                }
            }
            let handle = world
                .call(
                    &this,
                    "_run_scoped",
                    Args::new([
                        session.clone(),
                        task.clone(),
                        world.get(&this, "relay.llm.call").await?,
                        world
                            .look_up(
                                "hermes_cli.observability.relay_shared_metrics:MODEL_CALL_SCOPE",
                            )
                            .await?,
                        world
                            .call(
                                &world.get(&this, "relay").await?,
                                "LLMRequest",
                                Args::new([NewDict::default().done(), NewDict::default().done()]),
                            )
                            .await?,
                    ])
                    .with(
                        "handle",
                        call(
                            world,
                            "hermes_cli.observability.relay_shared_metrics:_scope_handle",
                            Args::new([session.clone(), task.clone()]),
                        )
                        .await?,
                    )
                    .with(
                        "metadata",
                        world
                            .call(&this, "_event_metadata", Args::default())
                            .await?,
                    )
                    .with(
                        "model_name",
                        world
                            .get(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:contract",
                                    )
                                    .await?,
                                "MODEL_CALL_PROFILE_MODEL",
                            )
                            .await?,
                    ),
                )
                .await?;
            let new_12 = call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_ModelCall",
                Args::new([handle.clone(), task_id.clone(), fields.clone()])
                    .with("route", route.clone()),
            )
            .await?;
            put_item(
                world,
                &world.get(&session, "model_calls").await?,
                &model_call_key,
                new_12,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.update_model_call`
fn runtime_update_model_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let finish = locals.take("finish");
        let session = world
            .call(&this, "_any_session", Args::new([event.clone()]))
            .await?;
        if session.is_none() {
            return Ok(Val::None);
        }
        let scope_1 = world.get(&session, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if world.is_true(&world.get(&session, "closing").await?).await? {
return Ok(Flow::Return(Val::None));
}
let model_call_key = world.call(&this, "_existing_model_call_key", Args::new([session.clone(), event.clone()])).await?;
let model_call = if world.is_true(&model_call_key).await? { world.call(&world.get(&session, "model_calls").await?, "get", Args::new([model_call_key.clone()])).await? } else { Val::None };
if model_call.is_none() {
return Ok(Flow::Return(Val::None));
}
world.set(&model_call, "fields", world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:contract").await?, "model_call_fields", Args::new([event.clone()])).await?).await?;
world.set(&model_call, "route", world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:route_").await?, "call_route", Args::new([event.clone()])).await?).await?;
if world.is_true(&finish).await? {
let task = world.call(&world.get(&session, "tasks").await?, "get", Args::new([world.get(&model_call, "task_id").await?])).await?;
let own_3 = session.clone();
let new = change(world, Op::Add, &world.get(&own_3, "replies").await?, &{ let first_4 = Val::Bool(!task.is_none());
if world.is_true(&first_4).await? { world.get(&task, "cost.user_turn").await? } else { first_4 } }).await?;
world.set(&own_3, "replies", new).await?;
world.call(&world.get(&session, "model_state").await?, "observe_call", Args::new([world.get(&model_call, "fields").await?, world.call(&event, "get", Args::new([text("usage")])).await?, world.call(&event, "get", Args::new([text("context_length")])).await?])).await?;
world.call(&this, "_observe_turn_call", Args::new([session.clone(), world.call(&world.get(&session, "tasks").await?, "get", Args::new([world.get(&model_call, "task_id").await?])).await?, model_call.clone(), event.clone()])).await?;
world.set(&model_call, "ttft_bucket", world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:fields_").await?, "ttft_bucket", Args::new([event.clone()])).await?).await?;
world.call(&this, "_finish_model_call", Args::new([session.clone(), model_call_key.clone(), text("success")])).await?;
let tokens = world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:fields_").await?, "model_token_fields", Args::new([world.call(&event, "get", Args::new([text("usage")])).await?]).with("call_role", text("primary")).with("route_class", item(world, &world.get(&model_call, "route").await?, &text("route_class")).await?).all_named(&world.get(&model_call, "fields").await?, world).await?).await?;
if !tokens.is_none() {
world.call(&this, "_guarded", Args::new([text("Hermes shared-metrics token mark failed"), world.get(&this, "_mark").await?, session.clone(), world.call(&world.get(&session, "tasks").await?, "get", Args::new([world.get(&model_call, "task_id").await?])).await?, world.get(&world.look_up("hermes_cli.observability.relay_shared_metrics:contract").await?, "MODEL_TOKENS_MARK").await?, tokens.clone()])).await?;
}
}
else {
let value_5 = world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:route_").await?, "model_error_class", Args::new([event.clone()])).await?;
world.set(&model_call, "error_class", value_5.clone()).await?;
world.set(&model_call, "attempt_error", value_5.clone()).await?;
world.call(&world.get(&session, "model_state").await?, "observe_error", Args::new([world.get(&model_call, "fields").await?, world.get(&model_call, "error_class").await?])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.start_tool_call`
fn runtime_start_tool_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let task_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("task_id")]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &this,
                    "_task_pair",
                    Args::new([event.clone()])
                        .with("start", Val::Bool(true))
                        .with("allow_task_id_fallback", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        let session = part_1;
        let task = part_2;
        if session.is_none()
            || task.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_text",
                        Args::new([event.clone(), text("tool_call_id")]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:connectors_")
                            .await?,
                        "is_connector_batch",
                        Args::new([event.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let identity = world
            .call(&this, "_tool_call_identity", Args::new([event.clone()]))
            .await?;
        let scope_3 = world.get(&session, "lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            if !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_admits",
                            Args::new([session.clone(), task.clone(), event.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let key = Val::tuple({
                let mut all_5 = Vec::new();
                all_5.push(task_id.clone());
                all_5.extend(world.items(&identity).await?);
                all_5
            });
            if (contains(
                world,
                &world.get(&task, "completed_tool_call_ids").await?,
                &identity,
            )
            .await?)
                || (contains(world, &world.get(&session, "tool_calls").await?, &key).await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(
                    &world.get(&task, "tool_call_ids").await?,
                    "add",
                    Args::new([identity.clone()]),
                )
                .await?;
            let new_6 = world
                .call(
                    &this,
                    "_open_tool_call",
                    Args::new([task.clone(), event.clone()]),
                )
                .await?;
            put_item(
                world,
                &world.get(&session, "tool_calls").await?,
                &key,
                new_6,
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_approval`
fn runtime_record_approval(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(&this, "_approval_task", Args::new([event.clone()]))
                .await?,
        )
        .await?;
        let session = part_1;
        let task = part_2;
        if session.is_none() || task.is_none() {
            return Ok(Val::None);
        }
        let outcome = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                    .await?,
                "tool_approval_outcome",
                Args::new([event.clone()]),
            )
            .await?;
        let mut attribution = text("unattributed");
        let scope_3 = world.get(&session, "lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
if world.is_true(&world.get(&session, "closing").await?).await? || !(world.is_true(&world.call(&this, "_event_matches_task_turn", Args::new([task.clone(), event.clone()])).await?).await?) {
return Ok(Flow::Return(Val::None));
}
if world.is_true(&call(world, "hermes_cli.observability.relay_shared_metrics:_text", Args::new([event.clone(), text("tool_call_id")])).await?).await? {
let identity = world.call(&this, "_tool_call_identity", Args::new([event.clone()])).await?;
let mut tool_call = world.call(&world.get(&session, "tool_calls").await?, "get", Args::new([Val::tuple({ let mut all_5 = Vec::new();
all_5.push(world.get(&task, "task_id").await?);
all_5.extend(world.items(&identity).await?);
all_5 })])).await?;
if tool_call.is_none() {
let key = call(world, "hermes_cli.observability.relay_shared_metrics:_sole", Args::new([call(world, "hermes_cli.observability.relay_shared_metrics:_compatible_tool_call_keys", Args::new([session.clone(), world.get(&task, "task_id").await?, identity.clone()])).await?])).await?;
tool_call = if !key.is_none() { item(world, &world.get(&session, "tool_calls").await?, &key).await? } else { Val::None };
}
if !tool_call.is_none() {
world.set(&tool_call, "approval_outcome", outcome.clone()).await?;
attribution = text("tool_call");
}
}
world.call(&this, "_mark", Args::new([session.clone(), task.clone(), world.get(&world.look_up("hermes_cli.observability.relay_shared_metrics:contract").await?, "TOOL_APPROVAL_MARK").await?, { let new_6 = NewDict::default();
new_6.put(text("attribution"), attribution.clone());
new_6.put(text("outcome"), outcome.clone());
new_6.done() }])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_tool_call`
fn runtime_record_tool_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let task_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("task_id")]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &world
                .call(
                    &this,
                    "_task_pair",
                    Args::new([event.clone()]).with("allow_task_id_fallback", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        let session = part_1;
        let task = part_2;
        if session.is_none() || task.is_none() {
            return Ok(Val::None);
        }
        let scope_3 = world.get(&session, "lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
if !(world.is_true(&world.call(&this, "_admits", Args::new([session.clone(), task.clone(), event.clone()])).await?).await?) {
return Ok(Flow::Return(Val::None));
}
let mut tool_call = Val::None;
if world.is_true(&call(world, "hermes_cli.observability.relay_shared_metrics:_text", Args::new([event.clone(), text("tool_call_id")])).await?).await? {
let observed_identity = world.call(&this, "_tool_call_identity", Args::new([event.clone()])).await?;
if world.is_true(&world.call(&this, "_settle_connector_batch", Args::new([session.clone(), task.clone(), observed_identity.clone(), event.clone()])).await?).await? {
return Ok(Flow::Return(Val::None));
}
if contains(world, &world.get(&task, "completed_tool_call_ids").await?, &observed_identity).await? {
return Ok(Flow::Return(Val::None));
}
let mut identity = observed_identity.clone();
tool_call = world.call(&world.get(&session, "tool_calls").await?, "pop", Args::new([Val::tuple({ let mut all_5 = Vec::new();
all_5.push(task_id.clone());
all_5.extend(world.items(&identity).await?);
all_5 }), Val::None])).await?;
if tool_call.is_none() {
if { let mut found_6 = false;
let mut each_8 = Each::of(world, &world.get(&task, "completed_tool_call_ids").await?).await?;
'search_7: while let Some(thing_9) = each_8.next(world).await? {
let completed = thing_9;
if world.is_true(&call(world, "hermes_cli.observability.relay_shared_metrics:_identities_compatible", Args::new([completed.clone(), observed_identity.clone()])).await?).await? {
found_6 = true;
break 'search_7;
}
}
found_6 } {
return Ok(Flow::Return(Val::None));
}
let matching_keys = call(world, "hermes_cli.observability.relay_shared_metrics:_compatible_tool_call_keys", Args::new([session.clone(), task_id.clone(), observed_identity.clone()])).await?;
if ordered(world, &call(world, "builtins:len", Args::new([matching_keys.clone()])).await?, &Val::Int(1), std::cmp::Ordering::is_gt).await? {
return Ok(Flow::Return(Val::None));
}
if world.is_true(&matching_keys).await? {
identity = item(world, &item(world, &matching_keys, &Val::Int(0)).await?, &slice(world, Val::Int(1), Val::None, Val::None).await?).await?;
tool_call = world.call(&world.get(&session, "tool_calls").await?, "pop", Args::new([item(world, &matching_keys, &Val::Int(0)).await?])).await?;
}
}
world.call(&world.get(&task, "completed_tool_call_ids").await?, "update", Args::new([set(world, vec![identity.clone(), observed_identity.clone()]).await?])).await?;
world.call(&world.get(&task, "tool_call_ids").await?, "add", Args::new([identity.clone()])).await?;
}
else {
let own_10 = task.clone();
let new = change(world, Op::Add, &world.get(&own_10, "unidentified_tool_calls").await?, &Val::Int(1)).await?;
world.set(&own_10, "unidentified_tool_calls", new).await?;
}
if tool_call.is_none() {
tool_call = world.call(&this, "_open_tool_call", Args::new([task.clone(), event.clone()])).await?;
}
if world.is_true(&world.get(&task, "cost.user_turn").await?).await? {
world.call(&world.get(&session, "efficiency.tools.used").await?, "add", Args::new([world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:eff").await?, "toolset_metric_name", Args::new([world.call(&event, "get", Args::new([text("toolset")])).await?])).await?])).await?;
}
world.call(&this, "_finish_tool_call", Args::new([task.clone(), tool_call.clone(), event.clone()])).await?;
let chain = world.call(&world.get(&session, "connectors").await?, "observe", Args::new([event.clone()])).await?;
if !chain.is_none() {
world.call(&this, "_mark", Args::new([session.clone(), task.clone(), world.get(&world.look_up("hermes_cli.observability.relay_shared_metrics:contract").await?, "CONNECTOR_CHAIN_MARK").await?, chain.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._settle_connector_batch`
fn runtime_settle_connector_batch(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.take("task");
        let wrapper = locals.take("wrapper");
        let event = locals.take("event");
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:connectors_")
                            .await?,
                        "is_connector_batch",
                        Args::new([event.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let started = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&session, "tool_calls").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key_2 = thing_3;
                if !((equal(world, &item(world, &key_2, &Val::Int(0)).await?, &world.get(&task, "task_id").await?).await?) && world.is_true(&world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:connectors_").await?, "is_batch_entry", Args::new([item(world, &key_2, &slice(world, Val::Int(1), Val::None, Val::None).await?).await?, wrapper.clone()])).await?).await?) { continue; }
                all_1.push(key_2.clone());
            }
            all_1
        });
        if !world.is_true(&started).await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.observability.relay_shared_metrics:connectors_",
                                )
                                .await?,
                            "batch_entry_ran",
                            Args::new([
                                world.get(&task, "completed_tool_call_ids").await?,
                                wrapper.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut each_4 = Each::of(world, &started).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let key = thing_5;
            world
                .call(
                    &world.get(&task, "completed_tool_call_ids").await?,
                    "add",
                    Args::new([item(
                        world,
                        &key,
                        &slice(world, Val::Int(1), Val::None, Val::None).await?,
                    )
                    .await?]),
                )
                .await?;
            world
                .call(
                    &this,
                    "_finish_tool_call",
                    Args::new([
                        task.clone(),
                        world
                            .call(
                                &world.get(&session, "tool_calls").await?,
                                "pop",
                                Args::new([key.clone()]),
                            )
                            .await?,
                        event.clone(),
                    ]),
                )
                .await?;
        }
        world
            .call(
                &world.get(&task, "completed_tool_call_ids").await?,
                "add",
                Args::new([wrapper.clone()]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_skill_lifecycle`
fn runtime_record_skill_lifecycle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let mut mark = Val::None;
        let mut fields = Val::None;
        if equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.observability.relay_shared_metrics:_text",
                                Args::new([event.clone(), text("action")]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("loaded"),
        )
        .await?
        {
            let [part_1, part_2] = unpack(
                world,
                &Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                                .await?,
                            "SKILL_LOAD_MARK",
                        )
                        .await?,
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                                .await?,
                            "skill_load_fields",
                            Args::new([event.clone()]),
                        )
                        .await?,
                ]),
            )
            .await?;
            mark = part_1;
            fields = part_2;
        } else {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                                .await?,
                            "SKILL_LIFECYCLE_MARK",
                        )
                        .await?,
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                                .await?,
                            "skill_lifecycle_fields",
                            Args::new([event.clone()]),
                        )
                        .await?,
                ]),
            )
            .await?;
            mark = part_3;
            fields = part_4;
        }
        if fields.is_none() {
            return Ok(Val::None);
        }
        let [part_5, part_6] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_text",
                    Args::new([event.clone(), text("session_id")]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_text",
                    Args::new([event.clone(), text("task_id")]),
                )
                .await?,
            ]),
        )
        .await?;
        let session_id = part_5;
        let task_id = part_6;
        let [part_7, part_8] = unpack(
            world,
            &world
                .call(
                    &this,
                    "_task_pair",
                    Args::new([event.clone()]).with(
                        "allow_task_id_fallback",
                        Val::Bool(!world.is_true(&session_id).await?),
                    ),
                )
                .await?,
        )
        .await?;
        let session = part_7;
        let task = part_8;
        if session.is_none() {
            if !(world.is_true(&session_id).await? && world.is_true(&task_id).await?) {
                world
                    .call(
                        &this,
                        "_with_scope_stack",
                        Args::new([world.get(&this, "relay.scope.event").await?, mark.clone()])
                            .with("data", fields.clone())
                            .with(
                                "metadata",
                                world
                                    .call(&this, "_event_metadata", Args::default())
                                    .await?,
                            ),
                    )
                    .await?;
            }
            return Ok(Val::None);
        }
        if task.is_none() {
            return Ok(Val::None);
        }
        let scope_9 = world.get(&session, "lock").await?;
        enter(world, &scope_9).await?;
        let done_10 = block(async {
            if !(world
                .is_true(&world.get(&session, "closing").await?)
                .await?)
                && (is_same(
                    &world
                        .call(
                            &world.get(&session, "tasks").await?,
                            "get",
                            Args::new([world.get(&task, "task_id").await?]),
                        )
                        .await?,
                    &task,
                ))
                && world
                    .is_true(
                        &world
                            .call(
                                &this,
                                "_event_matches_task_turn",
                                Args::new([task.clone(), event.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                world
                    .call(
                        &this,
                        "_mark",
                        Args::new([session.clone(), task.clone(), mark.clone(), fields.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_9, done_10).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.finish_task`
fn runtime_finish_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session = world
            .call(&this, "_any_session", Args::new([event.clone()]))
            .await?;
        if session.is_none() {
            return Ok(Val::None);
        }
        let mut finished = Val::None;
        let mut retired = Val::None;
        let scope_1 = world.get(&session, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            finished = {
                let first_3 = Val::Bool(
                    !(world
                        .is_true(&world.get(&session, "closing").await?)
                        .await?),
                );
                if world.is_true(&first_3).await? {
                    world
                        .call(
                            &this,
                            "_finish_task",
                            Args::new([
                                session.clone(),
                                call(
                                    world,
                                    "hermes_cli.observability.relay_shared_metrics:_text",
                                    Args::new([event.clone(), text("task_id")]),
                                )
                                .await?,
                                event.clone(),
                            ]),
                        )
                        .await?
                } else {
                    first_3
                }
            };
            retired = {
                let first_5 = finished.clone();
                if world.is_true(&first_5).await? {
                    {
                        let first_4 = world.get(&session, "retiring").await?;
                        if world.is_true(&first_4).await? {
                            Val::Bool(!(world.is_true(&world.get(&session, "tasks").await?).await?))
                        } else {
                            first_4
                        }
                    }
                } else {
                    first_5
                }
            };
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&retired).await? {
            world
                .call(
                    &this,
                    "close_session",
                    Args::new([{
                        let new_6 = NewDict::default();
                        new_6.put(text("session_id"), world.get(&session, "session_id").await?);
                        new_6.done()
                    }]),
                )
                .await?;
        } else if world.is_true(&finished).await? {
            world
                .call(
                    &this,
                    "_schedule_flush_and_export",
                    Args::new([text("Hermes shared-metrics task flush failed")]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.close_session`
fn runtime_close_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let session = world
            .call(&this, "_session", Args::new([event.clone()]))
            .await?;
        if session.is_none() {
            world
                .call(
                    &this,
                    "_close_unseen_segment",
                    Args::new([call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_text",
                        Args::new([event.clone(), text("session_id")]),
                    )
                    .await?]),
                )
                .await?;
            return Ok(Val::None);
        }
        if !(world.is_true(&world.call(&this, "_abort_session", Args::new([session.clone(), { let new_1 = NewDict::default();
new_1.all(&event, world).await?;
new_1.all(&world.look_up("hermes_cli.observability.relay_shared_metrics:_ABORTED").await?, world).await?;
new_1.put(text("completed"), Val::Bool(false));
new_1.put(text("interrupted"), Val::Bool(false));
new_1.done() }])).await?).await?) {
return Ok(Val::None);
}
        world
            .call(&this, "_emit_session_summary", Args::new([session.clone()]))
            .await?;
        world
            .call(
                &this,
                "_schedule_flush_and_export",
                Args::new([{
                    let mut shown_2 = String::new();
                    shown_2.push_str("Hermes shared-metrics session ");
                    shown_2 +=
                        &shown(world, &world.get(&session, "session_id").await?, ' ', "").await?;
                    shown_2.push_str(" flush failed");
                    Val::from(shown_2)
                }]),
            )
            .await?;
        let scope_3 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_forget",
                Args::new([
                    world.get(&this, "_sessions").await?,
                    world.get(&session, "session_id").await?,
                    session.clone(),
                ]),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.shutdown`
fn runtime_shutdown(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.call(&this, "_owner_scope", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:enabled",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.get(&this, "task_ledger").await?,
                        "discard",
                        Args::default(),
                    )
                    .await?;
                if world
                    .is_true(&world.get(&this, "_registered").await?)
                    .await?
                {
                    world.call(&this, "deactivate", Args::default()).await?;
                }
                return Ok(Flow::Return(Val::None));
            }
            world
                .call(&this, "_close_and_export", Args::default())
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._close_and_export`
fn runtime_close_and_export(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut session_ids = Val::None;
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "_active", Val::Bool(false)).await?;
            session_ids = call(
                world,
                "builtins:list",
                Args::new([world.get(&this, "_sessions").await?]),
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
        let mut session_id = Val::None;
        let mut each_3 = Each::of(world, &session_ids).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            session_id = thing_4;
            world
                .call(
                    &this,
                    "_safe",
                    Args::new([world.get(&this, "close_session").await?, {
                        let new_5 = NewDict::default();
                        new_5.put(text("session_id"), session_id.clone());
                        new_5.done()
                    }]),
                )
                .await?;
        }
        let mut unseen = Val::None;
        let scope_6 = world.get(&this, "_lineage_lock").await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            unseen = call(
                world,
                "builtins:list",
                Args::new([world.get(&this, "_lineage_of").await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_8 = Each::of(world, &unseen).await?;
        while let Some(thing_9) = each_8.next(world).await? {
            session_id = thing_9;
            world
                .call(
                    &this,
                    "_safe",
                    Args::new([
                        world.get(&this, "_close_unseen_segment").await?,
                        session_id.clone(),
                    ]),
                )
                .await?;
        }
        if !(world
            .is_true(&world.get(&this, "_registered").await?)
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &this,
                "_flush_and_export",
                Args::new([text("Hermes shared-metrics shutdown flush failed")]),
            )
            .await?;
        world.call(&this, "_deregister", Args::default()).await?;
        world.call(&this, "_release", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._owner_scope`
fn runtime_owner_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let token = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:set_hermes_home_override",
            Args::new([world.get(&this, "host.profile_key").await?]),
        )
        .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            call(
                world,
                "hermes_cli.observability.relay_shared_metrics:reset_hermes_home_override",
                Args::new([token.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._deregister`
fn runtime_deregister(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &this,
                "_safe",
                Args::new([
                    world.get(&this, "relay.subscribers.deregister").await?,
                    world.get(&this, "_subscriber_name").await?,
                ]),
            )
            .await?;
        world
            .call(
                &world.get(&this, "host").await?,
                "release_managed_execution",
                Args::new([world.get(&this, "_subscriber_name").await?]),
            )
            .await?;
        world.set(&this, "_registered", Val::Bool(false)).await?;
        world
            .call(
                &world.get(&this, "subscriber").await?,
                "deactivate",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.deactivate`
fn runtime_deactivate(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "_active", Val::Bool(false)).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &world.get(&this, "subscriber").await?,
                "deactivate",
                Args::default(),
            )
            .await?;
        if world
            .is_true(&world.get(&this, "_registered").await?)
            .await?
        {
            world.call(&this, "_deregister", Args::default()).await?;
        }
        let mut sessions = Val::None;
        let scope_3 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            sessions = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&this, "_sessions").await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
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
        let mut each_5 = Each::of(world, &sessions).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let session = thing_6;
            world
                .call(
                    &this,
                    "_abort_session",
                    Args::new([session.clone(), {
                        let new_7 = NewDict::default();
                        new_7.put(text("session_id"), world.get(&session, "session_id").await?);
                        new_7
                            .all(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:_ABORTED",
                                    )
                                    .await?,
                                world,
                            )
                            .await?;
                        new_7.done()
                    }]),
                )
                .await?;
        }
        let scope_8 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
            world
                .call(
                    &world.get(&this, "_sessions").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let scope_10 = world.get(&this, "_task_sessions_lock").await?;
        enter(world, &scope_10).await?;
        let done_11 = block(async {
            world
                .call(
                    &world.get(&this, "_task_sessions").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_turn_sessions").await?,
                    "clear",
                    Args::default(),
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
        let scope_12 = world.get(&this, "_lineage_lock").await?;
        enter(world, &scope_12).await?;
        let done_13 = block(async {
            world
                .call(
                    &world.get(&this, "_lineages").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_lineage_of").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_12, done_13).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world.call(&this, "_release", Args::default()).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._release`
fn runtime_release(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(&this, "_join_send_thread", Args::default())
            .await?;
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            call(
                world,
                "atexit:unregister",
                Args::new([world.get(&this, "shutdown").await?]),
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._join_send_thread`
fn runtime_join_send_thread(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout = locals.take("timeout");
        let mut thread = Val::None;
        let scope_1 = world.get(&this, "_send_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            thread = world.get(&this, "_send_thread").await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !thread.is_none()
            && world
                .is_true(&world.call(&thread, "is_alive", Args::default()).await?)
                .await?
        {
            let mut done_3 = block(async {
                world
                    .call(&thread, "join", Args::new([timeout.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.observability.relay_shared_metrics:logger")
                                    .await?,
                                "debug",
                                Args::new([text("Shared-metrics send thread join failed")])
                                    .with("exc_info", error_4.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._session`
fn runtime_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let scope_1 = world.get(&this, "_sessions_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world.get(&this, "_sessions").await?,
                        "get",
                        Args::new([call(
                            world,
                            "hermes_cli.observability.relay_shared_metrics:_text",
                            Args::new([event.clone(), text("session_id")]),
                        )
                        .await?]),
                    )
                    .await?,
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._any_session`
fn runtime_any_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        Ok({
            let first_1 = world
                .call(
                    &this,
                    "_task_session",
                    Args::new([event.clone()]).with("allow_task_id_fallback", Val::Bool(true)),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&this, "_session", Args::new([event.clone()]))
                    .await?
            }
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._task_pair`
fn runtime_task_pair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let start = locals.take("start");
        let lookup = locals.take("lookup");
        let mut session = world
            .call(
                &this,
                "_task_session",
                Args::new([event.clone()]).all_named(&lookup, world).await?,
            )
            .await?;
        let mut task = if !session.is_none() {
            world
                .call(
                    &world.get(&session, "tasks").await?,
                    "get",
                    Args::new([call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_text",
                        Args::new([event.clone(), text("task_id")]),
                    )
                    .await?]),
                )
                .await?
        } else {
            Val::None
        };
        if task.is_none() && world.is_true(&start).await? {
            task = world
                .call(&this, "start_task", Args::new([event.clone()]))
                .await?;
            session = if !task.is_none() {
                world
                    .call(&this, "_task_session", Args::new([event.clone()]))
                    .await?
            } else {
                Val::None
            };
        }
        Ok(Val::tuple([session.clone(), task.clone()]))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._run_scoped`
fn runtime_run_scoped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.take("task");
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if !task.is_none() {
            return world
                .call(
                    &this,
                    "_run_in_task",
                    Args::new([task.clone(), callback.clone()])
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await;
        }
        world
            .call(
                &world.get(&this, "host").await?,
                "run_in_session",
                Args::new([
                    world.get(&session, "relay_session").await?,
                    callback.clone(),
                ])
                .all(&args_, world)
                .await?
                .all_named(&kwargs, world)
                .await?,
            )
            .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._schedule_flush_and_export`
fn runtime_schedule_flush_and_export(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failure_message = locals.take("failure_message");
        let spawn_context_thread = world
            .look_up("agent.memory_provider:spawn_context_thread")
            .await?;
        let scope_1 = world.get(&this, "_flush_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "_flush_pending", Val::Bool(true)).await?;
            if !world.get(&this, "_flush_thread").await?.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let thread = world
                .call(
                    &spawn_context_thread,
                    "__call__",
                    Args::new([world.get(&this, "_run_flush_worker").await?])
                        .with("name", text("hermes-shared-metrics-flush"))
                        .with("args", Val::tuple([failure_message.clone()])),
                )
                .await?;
            world.call(&thread, "start", Args::default()).await?;
            world.set(&this, "_flush_thread", thread.clone()).await?;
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._run_flush_worker`
fn runtime_run_flush_worker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failure_message = locals.take("failure_message");
        loop {
            let scope_1 = world.get(&this, "_flush_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                if !(world
                    .is_true(&world.get(&this, "_flush_pending").await?)
                    .await?)
                {
                    world.set(&this, "_flush_thread", Val::None).await?;
                    return Ok(Flow::Return(Val::None));
                }
                world.set(&this, "_flush_pending", Val::Bool(false)).await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => {}
                Flow::Continue => continue,
            }
            world
                .call(
                    &this,
                    "_flush_and_export",
                    Args::new([failure_message.clone()]),
                )
                .await?;
        }
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._flush_and_export`
fn runtime_flush_and_export(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let failure_message = locals.take("failure_message");
        let mut done_1 = block(async {
            world
                .call(
                    &world.get(&this, "relay.subscribers").await?,
                    "flush",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:logger")
                                .await?,
                            "warning",
                            Args::new([failure_message.clone()]).with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        } else if matches!(done_1, Ok(Flow::Next)) {
            done_1 = block(async {
                let scope_3 = world.call(&this, "_owner_scope", Args::default()).await?;
                enter(world, &scope_3).await?;
                let done_4 = block(async {
                    world.call(&this, "_export", Args::default()).await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_3, done_4).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                Ok(Flow::Next)
            })
            .await;
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._abort_session`
fn runtime_abort_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let base_event = locals.take("base_event");
        let scope_1 = world.get(&session, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&world.get(&session, "closing").await?)
                .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world.set(&session, "closing", Val::Bool(true)).await?;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&session, "tasks").await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let task_id = thing_4;
                world
                    .call(
                        &this,
                        "_finish_task",
                        Args::new([session.clone(), task_id.clone(), {
                            let new_5 = NewDict::default();
                            new_5.all(&base_event, world).await?;
                            new_5.put(text("task_id"), task_id.clone());
                            new_5.done()
                        }]),
                    )
                    .await?;
            }
            world
                .call(&this, "_pop_deferred", Args::new([session.clone()]))
                .await?;
            world
                .call(
                    &this,
                    "_end_pending_model_calls",
                    Args::new([session.clone(), base_event.clone()]),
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
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._task_session`
fn runtime_task_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let allow_task_id_fallback = locals.take("allow_task_id_fallback");
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_text",
                    Args::new([event.clone(), text("session_id")]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_text",
                    Args::new([event.clone(), text("task_id")]),
                )
                .await?,
            ]),
        )
        .await?;
        let session_id = part_1;
        let task_id = part_2;
        if !world.is_true(&task_id).await? {
            return Ok(Val::None);
        }
        let scope_3 = world.get(&this, "_task_sessions_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            let mut owner = world
                .call(
                    &world.get(&this, "_turn_sessions").await?,
                    "get",
                    Args::new([call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_session_pair",
                        Args::new([event.clone(), text("turn_id")]),
                    )
                    .await?]),
                )
                .await?;
            if owner.is_none() && world.is_true(&session_id).await? {
                owner = world
                    .call(
                        &world.get(&this, "_task_sessions").await?,
                        "get",
                        Args::new([Val::tuple([session_id.clone(), task_id.clone()])]),
                    )
                    .await?;
            }
            if !owner.is_none() || !world.is_true(&allow_task_id_fallback).await? {
                return Ok(Flow::Return(owner.clone()));
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_sole",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(
                            world,
                            &world
                                .call(
                                    &world.get(&this, "_task_sessions").await?,
                                    "items",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let [part_8, part_9] = unpack(world, &thing_7).await?;
                            let [part_10, part_11] = unpack(world, &part_8).await?;
                            let _unused = part_10;
                            let tid = part_11;
                            let session = part_9;
                            if !(equal(world, &tid, &task_id).await?) {
                                continue;
                            }
                            all_5.push(session.clone());
                        }
                        all_5
                    })]),
                )
                .await?,
            ));
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._remember_turn`
fn runtime_remember_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.take("task");
        let event = locals.take("event");
        let turn_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("turn_id")]),
        )
        .await?;
        if world.is_true(&turn_id).await? {
            world
                .call(
                    &world.get(&task, "turn_ids").await?,
                    "add",
                    Args::new([turn_id.clone()]),
                )
                .await?;
            let scope_1 = world.get(&this, "_task_sessions_lock").await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let new_3 = session.clone();
                put_item(
                    world,
                    &world.get(&this, "_turn_sessions").await?,
                    &Val::tuple([world.get(&session, "session_id").await?, turn_id.clone()]),
                    new_3,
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
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._tool_call_identity`
fn runtime_tool_call_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_text",
                Args::new([event.clone(), text("api_request_id")]),
            )
            .await?,
            call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_text",
                Args::new([event.clone(), text("turn_id")]),
            )
            .await?,
            call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_text",
                Args::new([event.clone(), text("tool_call_id")]),
            )
            .await?,
        ]))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._event_matches_task_turn`
fn runtime_event_matches_task_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let event = locals.take("event");
        let turn_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("turn_id")]),
        )
        .await?;
        if !world.is_true(&turn_id).await? {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_1 = Val::Bool(
                !contains(
                    world,
                    &world.get(&task, "retired_turn_ids").await?,
                    &turn_id,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world.is_true(&world.get(&task, "turn_ids").await?).await?)
                        || (contains(world, &world.get(&task, "turn_ids").await?, &turn_id)
                            .await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._admits`
fn runtime_admits(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.take("task");
        let event = locals.take("event");
        let current = locals.take("current");
        if world
            .is_true(&world.get(&session, "closing").await?)
            .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_event_matches_task_turn",
                            Args::new([task.clone(), event.clone()]),
                        )
                        .await?,
                )
                .await?)
            || (world.is_true(&current).await?
                && (!is_same(
                    &world
                        .call(
                            &world.get(&session, "tasks").await?,
                            "get",
                            Args::new([world.get(&task, "task_id").await?]),
                        )
                        .await?,
                    &task,
                )))
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &this,
                "_remember_turn",
                Args::new([session.clone(), task.clone(), event.clone()]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._approval_task`
fn runtime_approval_task(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let active = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                    .await?,
                "active_turn",
                Args::default(),
            )
            .await?;
        let mut session = Val::None;
        let mut task = Val::None;
        if !active.is_none() {
            let [part_2, part_3] = unpack(
                world,
                &world
                    .call(
                        &this,
                        "_task_pair",
                        Args::new([{
                            let new_1 = NewDict::default();
                            new_1.all(&event, world).await?;
                            new_1.put(
                                text("session_id"),
                                world.get(&active, "lease.session_id").await?,
                            );
                            new_1.put(text("task_id"), world.get(&active, "task_id").await?);
                            new_1.done()
                        }]),
                    )
                    .await?,
            )
            .await?;
            session = part_2;
            task = part_3;
            if !task.is_none() {
                return Ok(Val::tuple([session.clone(), task.clone()]));
            }
        }
        let [part_4, part_5] = unpack(
            world,
            &world
                .call(&this, "_task_pair", Args::new([event.clone()]))
                .await?,
        )
        .await?;
        session = part_4;
        task = part_5;
        if !task.is_none() {
            return Ok(Val::tuple([session.clone(), task.clone()]));
        }
        let turn_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("turn_id")]),
        )
        .await?;
        session = Val::None;
        if world.is_true(&turn_id).await? {
            let scope_6 = world.get(&this, "_task_sessions_lock").await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                session = call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_sole",
                    Args::new([list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(
                            world,
                            &world
                                .call(
                                    &world.get(&this, "_turn_sessions").await?,
                                    "items",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let [part_11, part_12] = unpack(world, &thing_10).await?;
                            let [part_13, part_14] = unpack(world, &part_11).await?;
                            let owner_id = part_13;
                            let candidate_turn_id = part_14;
                            let candidate = part_12;
                            if !((equal(world, &candidate_turn_id, &turn_id).await?)
                                && (is_same(
                                    &world
                                        .call(
                                            &world.get(&this, "_sessions").await?,
                                            "get",
                                            Args::new([owner_id.clone()]),
                                        )
                                        .await?,
                                    &candidate,
                                )))
                            {
                                continue;
                            }
                            all_8.push(candidate.clone());
                        }
                        all_8
                    })]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        if session.is_none() {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        task = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_sole",
            Args::new([list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&session, "tasks").await?,
                            "values",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let task_2 = thing_17;
                    if !(contains(world, &world.get(&task_2, "turn_ids").await?, &turn_id).await?) {
                        continue;
                    }
                    all_15.push(task_2.clone());
                }
                all_15
            })]),
        )
        .await?;
        Ok(if task.is_none() {
            Val::tuple([Val::None, Val::None])
        } else {
            Val::tuple([session.clone(), task.clone()])
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._open_tool_call`
fn runtime_open_tool_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let task = locals.take("task");
        let event = locals.take("event");
        let handle = world
            .call(
                &this,
                "_run_in_task",
                Args::new([
                    task.clone(),
                    world.get(&this, "relay.tools.call").await?,
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                                .await?,
                            "TOOL_CALL_SCOPE",
                        )
                        .await?,
                    NewDict::default().done(),
                ])
                .with("handle", world.get(&task, "handle").await?)
                .with(
                    "metadata",
                    world
                        .call(&this, "_event_metadata", Args::default())
                        .await?,
                ),
            )
            .await?;
        call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_ToolCall",
            Args::new([
                handle.clone(),
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "tool_category",
                        Args::new([event.clone()]),
                    )
                    .await?,
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "tool_metric_name",
                        Args::new([event.clone()]),
                    )
                    .await?,
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:monotonic_ns",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._finish_tool_call`
fn runtime_finish_tool_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.shared("self");
        let task = locals.shared("task");
        let tool_call = locals.shared("tool_call");
        let event = locals.take("event");
        let fields = Shared::of(
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                        .await?,
                    "tool_terminal_fields",
                    Args::new([event.clone()])
                        .with("category", world.get(&tool_call.get(), "category").await?)
                        .with(
                            "approval_outcome",
                            world.get(&tool_call.get(), "approval_outcome").await?,
                        )
                        .with(
                            "fallback_duration_ms",
                            call(
                                world,
                                "hermes_cli.observability.relay_shared_metrics:_elapsed_ms",
                                Args::new([world.get(&tool_call.get(), "started_ns").await?]),
                            )
                            .await?,
                        )
                        .with("tool_name", world.get(&tool_call.get(), "tool_name").await?),
                )
                .await?,
        );
        world.call(&this.get(), "_guarded", Args::new([text("Hermes shared-metrics tool call close failed"), world.closure("hermes_cli.observability.relay_shared_metrics:_Runtime._finish_tool_call.<locals>.<lambda>", &[], runtime_finish_tool_call_lambda, vec![], &[("fields", &fields), ("self", &this), ("task", &task), ("tool_call", &tool_call)])])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._finish_tool_call.<locals>.<lambda>`
fn runtime_finish_tool_call_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.shared("fields");
        let this = locals.shared("self");
        let task = locals.shared("task");
        let tool_call = locals.shared("tool_call");
        Ok(world
            .call(
                &this.get(),
                "_run_in_task",
                Args::new([
                    task.get(),
                    world.get(&this.get(), "relay.tools.call_end").await?,
                    world.get(&tool_call.get(), "handle").await?,
                    world
                        .call(
                            &world.get(&this.get(), "relay").await?,
                            "ToolExecutionResult",
                            Args::new([fields.get()]),
                        )
                        .await?,
                ])
                .with(
                    "metadata",
                    world
                        .call(&this.get(), "_event_metadata", Args::default())
                        .await?,
                ),
            )
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._end_pending_tool_calls`
fn runtime_end_pending_tool_calls(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.take("task");
        let event = locals.take("event");
        let mut _unused = Val::None;
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                        .await?,
                    "task_terminal_state",
                    Args::new([event.clone()]),
                )
                .await?,
        )
        .await?;
        let task_outcome = part_1;
        _unused = part_2;
        _unused = part_3;
        let status = world
            .call(
                &{
                    let new_4 = NewDict::default();
                    new_4.put(text("cancelled"), text("cancelled"));
                    new_4.put(text("timed_out"), text("timeout"));
                    new_4.done()
                },
                "get",
                Args::new([task_outcome.clone(), text("error")]),
            )
            .await?;
        let mut each_5 = Each::of(
            world,
            &list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &world.get(&session, "tool_calls").await?).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let key_2 = thing_9;
                    if !(equal(
                        world,
                        &item(world, &key_2, &Val::Int(0)).await?,
                        &world.get(&task, "task_id").await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_7.push(key_2.clone());
                }
                all_7
            }),
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let key = thing_6;
            world
                .call(
                    &this,
                    "_finish_tool_call",
                    Args::new([
                        task.clone(),
                        world
                            .call(
                                &world.get(&session, "tool_calls").await?,
                                "pop",
                                Args::new([key.clone()]),
                            )
                            .await?,
                        {
                            let new_10 = NewDict::default();
                            new_10.all(&event, world).await?;
                            new_10.put(text("status"), status.clone());
                            new_10.done()
                        },
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._finish_model_call`
fn runtime_finish_model_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let model_call_key = locals.take("model_call_key");
        let outcome = locals.take("outcome");
        let model_call = world
            .call(
                &world.get(&session, "model_calls").await?,
                "pop",
                Args::new([model_call_key.clone(), Val::None]),
            )
            .await?;
        if model_call.is_none() {
            return Ok(Val::None);
        }
        let mut error_class = world.get(&model_call, "error_class").await?;
        if (equal(world, &outcome, &text("failed")).await?)
            && (equal(world, &error_class, &text("none")).await?)
        {
            error_class = text("unknown");
        }
        let task = world
            .call(
                &world.get(&session, "tasks").await?,
                "get",
                Args::new([world.get(&model_call, "task_id").await?]),
            )
            .await?;
        world
            .call(
                &this,
                "_emit_attempt",
                Args::new([
                    session.clone(),
                    task.clone(),
                    model_call.clone(),
                    outcome.clone(),
                    if equal(world, &outcome, &text("failed")).await? {
                        world.get(&model_call, "attempt_error").await?
                    } else {
                        text("none")
                    },
                ]),
            )
            .await?;
        let fields = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                    .await?,
                "model_route_fields",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1
                        .all(&world.get(&model_call, "fields").await?, world)
                        .await?;
                    new_1.put(
                        text("route_class"),
                        world
                            .call(
                                &world.get(&model_call, "route").await?,
                                "get",
                                Args::new([text("route_class")]),
                            )
                            .await?,
                    );
                    new_1.done()
                }])
                .with("call_role", text("primary"))
                .with("outcome", outcome.clone())
                .with("error_class", error_class.clone())
                .with("ttft_bucket", world.get(&model_call, "ttft_bucket").await?),
            )
            .await?;
        world
            .call(
                &this,
                "_guarded",
                Args::new([
                    text("Hermes shared-metrics model call close failed"),
                    world.get(&this, "_run_scoped").await?,
                    session.clone(),
                    world
                        .call(
                            &world.get(&session, "tasks").await?,
                            "get",
                            Args::new([world.get(&model_call, "task_id").await?]),
                        )
                        .await?,
                    world.get(&this, "relay.llm.call_end").await?,
                    world.get(&model_call, "handle").await?,
                    fields.clone(),
                ])
                .with(
                    "metadata",
                    world
                        .call(&this, "_event_metadata", Args::default())
                        .await?,
                ),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._emit_attempt`
fn runtime_emit_attempt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.take("task");
        let call_ = locals.take("call");
        let outcome = locals.take("outcome");
        let error_class = locals.take("error_class");
        if !(world.is_true(&world.get(&call_, "route").await?).await?) {
            return Ok(Val::None);
        }
        let data = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:route_")
                    .await?,
                "attempt_fields",
                Args::new([world.get(&call_, "route").await?])
                    .with("call_role", text("primary"))
                    .with("outcome", outcome.clone())
                    .with("error_class", error_class.clone()),
            )
            .await?;
        world
            .call(
                &this,
                "_guarded",
                Args::new([
                    text("Hermes shared-metrics attempt mark failed"),
                    world.get(&this, "_mark").await?,
                    session.clone(),
                    task.clone(),
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:route_")
                                .await?,
                            "MODEL_ATTEMPT_MARK",
                        )
                        .await?,
                    data.clone(),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._end_pending_model_calls`
fn runtime_end_pending_model_calls(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let event = locals.take("event");
        let task_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("task_id")]),
        )
        .await?;
        let cancelled = Val::Bool(
            equal(
                world,
                &item(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                                .await?,
                            "task_terminal_state",
                            Args::new([event.clone()]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                &text("cancelled"),
            )
            .await?,
        );
        let pending = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&session, "model_calls").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let c = part_5;
                if !(!world.is_true(&task_id).await?
                    || (equal(world, &world.get(&c, "task_id").await?, &task_id).await?))
                {
                    continue;
                }
                all_1.push(k.clone());
            }
            all_1
        });
        let mut each_6 = Each::of(world, &pending).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let key = thing_7;
            world
                .call(
                    &this,
                    "_finish_model_call",
                    Args::new([
                        session.clone(),
                        key.clone(),
                        if world.is_true(&cancelled).await? {
                            text("cancelled")
                        } else {
                            text("failed")
                        },
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._existing_model_call_key`
fn runtime_existing_model_call_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let event = locals.take("event");
        let request_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("api_request_id")]),
        )
        .await?;
        if !world.is_true(&request_id).await? {
            return Ok(Val::None);
        }
        let key = Val::tuple([
            call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_text",
                Args::new([event.clone(), text("task_id")]),
            )
            .await?,
            request_id.clone(),
        ]);
        if (contains(world, &world.get(&session, "model_calls").await?, &key).await?)
            || world
                .is_true(&item(world, &key, &Val::Int(0)).await?)
                .await?
        {
            return Ok(
                if contains(world, &world.get(&session, "model_calls").await?, &key).await? {
                    key.clone()
                } else {
                    Val::None
                },
            );
        }
        let candidates = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &world.get(&session, "model_calls").await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let candidate = thing_3;
                if !(equal(
                    world,
                    &item(world, &candidate, &Val::Int(1)).await?,
                    &request_id,
                )
                .await?)
                {
                    continue;
                }
                all_1.push(candidate.clone());
            }
            all_1
        });
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([candidates.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(world, &candidates, &Val::Int(0)).await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._finish_task`
fn runtime_finish_task_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task_id = locals.take("task_id");
        let event = locals.take("event");
        let task = world
            .call(
                &world.get(&session, "tasks").await?,
                "get",
                Args::new([task_id.clone()]),
            )
            .await?;
        if task.is_none() {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &this,
                "_end_pending_tool_calls",
                Args::new([session.clone(), task.clone(), event.clone()]),
            )
            .await?;
        world
            .call(
                &this,
                "_end_pending_model_calls",
                Args::new([session.clone(), {
                    let new_1 = NewDict::default();
                    new_1.all(&event, world).await?;
                    new_1.put(text("task_id"), task_id.clone());
                    new_1.done()
                }]),
            )
            .await?;
        let fields = {
            let new_2 = NewDict::default();
            new_2
                .all(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                                .await?,
                            "task_terminal_fields",
                            Args::new([{
                                let new_3 = NewDict::default();
                                new_3
                                    .all(&world.get(&task, "start_fields").await?, world)
                                    .await?;
                                new_3.all(&event, world).await?;
                                new_3.done()
                            }])
                            .with(
                                "duration_ms",
                                call(
                                    world,
                                    "hermes_cli.observability.relay_shared_metrics:_elapsed_ms",
                                    Args::new([world.get(&task, "started_ns").await?]),
                                )
                                .await?,
                            )
                            .with(
                                "model_call_count",
                                call(
                                    world,
                                    "builtins:len",
                                    Args::new([world.get(&task, "model_call_ids").await?]),
                                )
                                .await?,
                            )
                            .with(
                                "tool_call_count",
                                op(
                                    world,
                                    Op::Add,
                                    &call(
                                        world,
                                        "builtins:len",
                                        Args::new([world.get(&task, "tool_call_ids").await?]),
                                    )
                                    .await?,
                                    &world.get(&task, "unidentified_tool_calls").await?,
                                )
                                .await?,
                            )
                            .with("retry_count", world.get(&task, "retry_count").await?),
                        )
                        .await?,
                    world,
                )
                .await?;
            new_2
                .all(&world.get(&task, "start_fields").await?, world)
                .await?;
            new_2.done()
        };
        if world
            .is_true(&world.get(&task, "cost.user_turn").await?)
            .await?
        {
            world
                .call(
                    &this,
                    "_count_session_turn",
                    Args::new([
                        session.clone(),
                        task.clone(),
                        item(world, &fields, &text("outcome")).await?,
                    ]),
                )
                .await?;
        }
        if !(world
            .is_true(&world.get(&session, "closing").await?)
            .await?)
        {
            world
                .call(
                    &this,
                    "_observe_model_turn",
                    Args::new([session.clone(), task.clone(), fields.clone()]),
                )
                .await?;
        }
        let done_4 = block(async {
if matches!(world.call(&this, "_pop_task_scope", Args::new([task.clone(), fields.clone()])).await?, Val::Bool(false)) {
world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:logger").await?, "debug", Args::new([text("Deferred shared-metrics task scope %s under a concurrent turn's scope"), task_id.clone()])).await?;
let new_5 = fields.clone();
put_item(world, &world.get(&session, "deferred_pops").await?, &call(world, "builtins:getattr", Args::new([world.get(&task, "handle").await?, text("uuid"), call(world, "builtins:id", Args::new([world.get(&task, "handle").await?])).await?])).await?, new_5).await?;
}
else {
world.call(&this, "_pop_deferred", Args::new([session.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        let end_6 = block(async {
            world
                .call(
                    &world.get(&session, "tasks").await?,
                    "pop",
                    Args::new([task_id.clone(), Val::None]),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "task_ledger").await?,
                    "closed",
                    Args::new([world.get(&task, "start_fields").await?]),
                )
                .await?;
            world
                .call(
                    &world.get(&session, "retired_turn_ids").await?,
                    "extend",
                    Args::new([world.get(&task, "turn_ids").await?]),
                )
                .await?;
            let scope_7 = world.get(&this, "_task_sessions_lock").await?;
            enter(world, &scope_7).await?;
            let done_8 = block(async {
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_forget",
                    Args::new([
                        world.get(&this, "_task_sessions").await?,
                        Val::tuple([world.get(&session, "session_id").await?, task_id.clone()]),
                        session.clone(),
                    ]),
                )
                .await?;
                let mut each_9 = Each::of(world, &world.get(&task, "turn_ids").await?).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let turn_id = thing_10;
                    call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_forget",
                        Args::new([
                            world.get(&this, "_turn_sessions").await?,
                            Val::tuple([world.get(&session, "session_id").await?, turn_id.clone()]),
                            session.clone(),
                        ]),
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_7, done_8).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await?;
        match end_6 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._pop_task_scope`
fn runtime_pop_task_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let task = locals.take("task");
        let fields = locals.take("fields");
        world
            .call(
                &this,
                "_guarded",
                Args::new([
                    text("Hermes shared-metrics task close failed"),
                    world.get(&this, "_run_in_task").await?,
                    task.clone(),
                    world
                        .get(
                            &world
                                .look_up(
                                    "hermes_cli.observability.relay_shared_metrics:relay_runtime",
                                )
                                .await?,
                            "pop_relay_scope_if_top",
                        )
                        .await?,
                    world.get(&this, "relay").await?,
                    world.get(&task, "handle").await?,
                ])
                .with("output", fields.clone())
                .with(
                    "metadata",
                    world
                        .call(&this, "_event_metadata", Args::default())
                        .await?,
                ),
            )
            .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._pop_deferred`
fn runtime_pop_deferred(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        while world
            .is_true(&world.get(&session, "deferred_pops").await?)
            .await?
        {
            let top = world.call(&world.get(&this, "host").await?, "run_in_session", Args::new([world.get(&session, "relay_session").await?, world.get(&world.look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime").await?, "_current_top").await?, world.get(&this, "relay").await?])).await?;
            let key = call(
                world,
                "builtins:getattr",
                Args::new([
                    top.clone(),
                    text("uuid"),
                    call(world, "builtins:id", Args::new([top.clone()])).await?,
                ]),
            )
            .await?;
            let fields = world
                .call(
                    &world.get(&session, "deferred_pops").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if fields.is_none() || !(world.is_true(&world.call(&world.get(&this, "host").await?, "run_in_session", Args::new([world.get(&session, "relay_session").await?, world.get(&world.look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime").await?, "pop_relay_scope_if_top").await?, world.get(&this, "relay").await?, top.clone()]).with("output", fields.clone()).with("metadata", world.call(&this, "_event_metadata", Args::default()).await?)).await?).await?) {
return Ok(Val::None);
}
            remove_item(world, &world.get(&session, "deferred_pops").await?, &key).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._count_session_turn`
fn runtime_count_session_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session = locals.take("session");
        let task = locals.take("task");
        let outcome = locals.take("outcome");
        if world.get(&session, "start_fields").await?.is_none() {
            world
                .set(
                    &session,
                    "start_fields",
                    call(
                        world,
                        "builtins:dict",
                        Args::new([world.get(&task, "start_fields").await?]),
                    )
                    .await?,
                )
                .await?;
            world
                .set(
                    &session,
                    "first_turn_ns",
                    world.get(&task, "started_ns").await?,
                )
                .await?;
        }
        let own_1 = session.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "turns").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "turns", new).await?;
        let own_2 = session.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_2, "failed_turns").await?,
            &Val::Bool(equal(world, &outcome, &text("failed")).await?),
        )
        .await?;
        world.set(&own_2, "failed_turns", new).await?;
        let own_3 = session.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_3, "api_calls").await?,
            &call(
                world,
                "builtins:len",
                Args::new([world.get(&task, "model_call_ids").await?]),
            )
            .await?,
        )
        .await?;
        world.set(&own_3, "api_calls", new).await?;
        let own_4 = session.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_4, "tool_call_total").await?,
            &op(
                world,
                Op::Add,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&task, "tool_call_ids").await?]),
                )
                .await?,
                &world.get(&task, "unidentified_tool_calls").await?,
            )
            .await?,
        )
        .await?;
        world.set(&own_4, "tool_call_total", new).await?;
        world.set(&session, "last_outcome", outcome.clone()).await?;
        world
            .set(
                &session,
                "last_turn_ns",
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:monotonic_ns",
                    Args::default(),
                )
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._observe_model_turn`
fn runtime_observe_model_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.shared("task");
        let fields = locals.take("fields");
        let route = {
            let first_1 = world.get(&task.get(), "model_route").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&session, "model_state.last_route").await?
            }
        };
        world
            .call(
                &world.get(&session, "model_state").await?,
                "observe_turn",
                Args::new([
                    item(world, &fields, &text("outcome")).await?,
                    route.clone(),
                    world.get(&session, "last_turn_ns").await?,
                ]),
            )
            .await?;
        if (!world.get(&task.get(), "selected_route").await?.is_none())
            && world
                .is_true(&world.get(&task.get(), "cost.user_turn").await?)
                .await?
        {
            world.call(&this, "_with_route_run", Args::new([world.get(&session, "session_id").await?, world.get(&session, "route_run").await?, world.closure("hermes_cli.observability.relay_shared_metrics:_Runtime._observe_model_turn.<locals>.<lambda>", &[], runtime_observe_model_turn_lambda, vec![Param { name: "run", kind: "", default: None }], &[("task", &task)])])).await?;
        }
        if (!world.get(&task.get(), "model_route").await?.is_none())
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.observability.relay_shared_metrics:engagement_",
                                )
                                .await?,
                            "engaged_turn",
                            Args::new([
                                world.get(&task.get(), "start_fields").await?,
                                world.get(&task.get(), "cost.user_turn").await?,
                            ]),
                        )
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &this,
                    "_guarded",
                    Args::new([
                        text("Hermes shared-metrics engagement mark failed"),
                        world.get(&this, "_mark").await?,
                        session.clone(),
                        Val::None,
                        world
                            .get(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:contract",
                                    )
                                    .await?,
                                "ENGAGEMENT_TURN_MARK",
                            )
                            .await?,
                        call(
                            world,
                            "builtins:dict",
                            Args::new([world.get(&task.get(), "model_route").await?]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        if (equal(
            world,
            &item(world, &fields, &text("end_reason")).await?,
            &text("user_cancelled"),
        )
        .await?)
            && !route.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:model_")
                                .await?,
                            "attended",
                            Args::new([world.get(&task.get(), "start_fields").await?]),
                        )
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &this,
                    "_guarded",
                    Args::new([
                        text("Hermes shared-metrics friction mark failed"),
                        world.get(&this, "_mark").await?,
                        session.clone(),
                        Val::None,
                        world
                            .get(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:contract",
                                    )
                                    .await?,
                                "MODEL_FRICTION_MARK",
                            )
                            .await?,
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.observability.relay_shared_metrics:model_")
                                    .await?,
                                "friction_fields",
                                Args::new([text("interrupt"), route.clone()]),
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        if world
            .is_true(&world.get(&task.get(), "cost.user_turn").await?)
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:model_")
                                .await?,
                            "attended",
                            Args::new([world.get(&task.get(), "start_fields").await?]),
                        )
                        .await?,
                )
                .await?
        {
            let rows = world
                .call(
                    &world.get(&session, "efficiency").await?,
                    "finish_turn",
                    Args::new([world.get(&task.get(), "cost").await?, fields.clone()])
                        .with("route", route.clone())
                        .with(
                            "model_calls",
                            call(
                                world,
                                "builtins:len",
                                Args::new([world.get(&task.get(), "model_call_ids").await?]),
                            )
                            .await?,
                        )
                        .with(
                            "tool_calls",
                            op(
                                world,
                                Op::Add,
                                &call(
                                    world,
                                    "builtins:len",
                                    Args::new([world.get(&task.get(), "tool_call_ids").await?]),
                                )
                                .await?,
                                &world.get(&task.get(), "unidentified_tool_calls").await?,
                            )
                            .await?,
                        ),
                )
                .await?;
            world
                .call(
                    &this,
                    "_emit_rows",
                    Args::new([session.clone(), rows.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._observe_model_turn.<locals>.<lambda>`
fn runtime_observe_model_turn_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run = locals.take("run");
        let task = locals.shared("task");
        Ok(world
            .call(
                &run,
                "observe",
                Args::new([world.get(&task.get(), "selected_route").await?]),
            )
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._emit_rows`
fn runtime_emit_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let rows = locals.take("rows");
        let mut each_1 = Each::of(world, &rows).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let mark = part_3;
            let data = part_4;
            if session.is_none() {
                world
                    .call(
                        &this,
                        "_guarded",
                        Args::new([
                            text("Hermes shared-metrics efficiency mark failed"),
                            world.get(&this, "record_process_mark").await?,
                            mark.clone(),
                            data.clone(),
                        ]),
                    )
                    .await?;
            } else {
                world
                    .call(
                        &this,
                        "_guarded",
                        Args::new([
                            text("Hermes shared-metrics efficiency mark failed"),
                            world.get(&this, "_mark").await?,
                            session.clone(),
                            Val::None,
                            mark.clone(),
                            data.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._observe_turn_call`
fn runtime_observe_turn_call(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let task = locals.take("task");
        let model_call = locals.take("model_call");
        let event = locals.take("event");
        if task.is_none()
            || !(world
                .is_true(&world.get(&task, "cost.user_turn").await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world.get(&model_call, "fields").await?,
                world
                    .call(&event, "get", Args::new([text("usage")]))
                    .await?,
            ]),
        )
        .await?;
        let route = part_1;
        let usage = part_2;
        world
            .call(
                &world.get(&task, "cost").await?,
                "add_call",
                Args::new([route.clone(), usage.clone()]),
            )
            .await?;
        let expected = world
            .call(
                &this,
                "_consume_cold",
                Args::new([world
                    .call(
                        &this,
                        "_cold_key",
                        Args::new([world.get(&session, "session_id").await?]),
                    )
                    .await?]),
            )
            .await?;
        let diverged_at = world
            .call(
                &world.get(&session, "efficiency").await?,
                "answer_prefix",
                Args::default(),
            )
            .await?;
        let cause = world
            .call(
                &world.get(&session, "efficiency").await?,
                "observe_cache",
                Args::new([
                    route.clone(),
                    usage.clone(),
                    world.get(&model_call, "started_ns").await?,
                    call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:monotonic_ns",
                        Args::default(),
                    )
                    .await?,
                ])
                .with("expected", expected.clone()),
            )
            .await?;
        if !cause.is_none() {
            world
                .call(
                    &this,
                    "_emit_rows",
                    Args::new([
                        session.clone(),
                        list(vec![
                            world
                                .call(
                                    &world
                                        .look_up(
                                            "hermes_cli.observability.relay_shared_metrics:eff",
                                        )
                                        .await?,
                                    "cache_break_row",
                                    Args::new([cause.clone(), route.clone(), diverged_at.clone()]),
                                )
                                .await?,
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._cold_key`
fn runtime_cold_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.observability.relay_shared_metrics:get_conversation_context",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                session_id.clone()
            }
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._announce_cold`
fn runtime_announce_cold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let scope_1 = world.get(&this, "_cold_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if contains(world, &world.get(&this, "_cold_expected").await?, &key).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let new_3 = Val::None;
            put_item(
                world,
                &world.get(&this, "_cold_expected").await?,
                &key,
                new_3,
            )
            .await?;
            while ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world.get(&this, "_cold_expected").await?]),
                )
                .await?,
                &Val::Int(256),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &world.get(&this, "_cold_expected").await?,
                        "popitem",
                        Args::default().with("last", Val::Bool(false)),
                    )
                    .await?;
            }
            return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._consume_cold`
fn runtime_consume_cold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let scope_1 = world.get(&this, "_cold_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                world
                    .call(
                        &world.get(&this, "_cold_expected").await?,
                        "pop",
                        Args::new([key.clone(), Val::Bool(false)]),
                    )
                    .await?
                    .is_none(),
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_known_cache_break`
fn runtime_record_known_cache_break(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let cause = locals.take("cause");
        let route = locals.take("route");
        let session_id = locals.take("session_id");
        if world
            .is_true(
                &world
                    .call(
                        &this,
                        "_announce_cold",
                        Args::new([world
                            .call(&this, "_cold_key", Args::new([session_id.clone()]))
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &this,
                    "_emit_rows",
                    Args::new([
                        Val::None,
                        list(vec![
                            world
                                .call(
                                    &world
                                        .look_up(
                                            "hermes_cli.observability.relay_shared_metrics:eff",
                                        )
                                        .await?,
                                    "cache_break_row",
                                    Args::new([cause.clone(), route.clone()]),
                                )
                                .await?,
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_request_prefix`
fn runtime_record_request_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let pieces = locals.take("pieces");
        let session = if world.is_true(&session_id).await? {
            world
                .call(
                    &this,
                    "_session",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("session_id"), session_id.clone());
                        new_1.done()
                    }]),
                )
                .await?
        } else {
            Val::None
        };
        if session.is_none() {
            return Ok(Val::None);
        }
        let scope_2 = world.get(&session, "lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            if !(world
                .is_true(&world.get(&session, "closing").await?)
                .await?)
            {
                let new_4 = pieces.clone();
                world
                    .set(
                        &world.get(&session, "efficiency").await?,
                        "prefix_in_flight",
                        new_4,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_session_tools`
fn runtime_record_session_tools(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let agent = locals.take("agent");
        let tools_for_api = locals.take("tools_for_api");
        let session = if world.is_true(&session_id).await? {
            world
                .call(
                    &this,
                    "_session",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("session_id"), session_id.clone());
                        new_1.done()
                    }]),
                )
                .await?
        } else {
            Val::None
        };
        if session.is_none() {
            return Ok(Val::None);
        }
        let key = Val::tuple([
            call(
                world,
                "builtins:id",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([agent.clone(), text("tools"), Val::None]),
                )
                .await?]),
            )
            .await?,
            call(world, "builtins:id", Args::new([tools_for_api.clone()])).await?,
            call(world, "builtins:len", Args::new([tools_for_api.clone()])).await?,
        ]);
        let scope_2 = world.get(&session, "lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            if world
                .is_true(&world.get(&session, "closing").await?)
                .await?
                || (equal(
                    world,
                    &world.get(&session, "efficiency.tools_key").await?,
                    &key,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let snapshot = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:eff")
                    .await?,
                "tool_snapshot",
                Args::new([agent.clone(), tools_for_api.clone()]),
            )
            .await?;
        let mut changed = Val::None;
        let scope_4 = world.get(&session, "lock").await?;
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            if world
                .is_true(&world.get(&session, "closing").await?)
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            let new_6 = key.clone();
            world
                .set(
                    &world.get(&session, "efficiency").await?,
                    "tools_key",
                    new_6,
                )
                .await?;
            changed = world
                .call(
                    &world.get(&session, "efficiency.tools").await?,
                    "observe",
                    Args::default().all(&snapshot, world).await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let route = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:model_")
                    .await?,
                "model_route",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("provider"), Val::None]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([agent.clone(), text("model"), Val::None]),
                    )
                    .await?,
                ]),
            )
            .await?;
        if world.is_true(&changed).await?
            && world
                .is_true(
                    &world
                        .call(
                            &this,
                            "_announce_cold",
                            Args::new([world
                                .call(&this, "_cold_key", Args::new([session_id.clone()]))
                                .await?]),
                        )
                        .await?,
                )
                .await?
        {
            world
                .call(
                    &this,
                    "_emit_rows",
                    Args::new([
                        session.clone(),
                        list(vec![
                            world
                                .call(
                                    &world
                                        .look_up(
                                            "hermes_cli.observability.relay_shared_metrics:eff",
                                        )
                                        .await?,
                                    "cache_break_row",
                                    Args::new([text("toolset_change"), route.clone()]),
                                )
                                .await?,
                        ]),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.rotate_segment`
fn runtime_rotate_segment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let old_id = locals.take("old_id");
        let new_id = locals.take("new_id");
        let old = world
            .call(
                &this,
                "_session",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("session_id"), old_id.clone());
                    new_1.done()
                }]),
            )
            .await?;
        let mut overflow = Val::None;
        let scope_2 = world.get(&this, "_lineage_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let mut key = world
                .call(
                    &world.get(&this, "_lineage_of").await?,
                    "get",
                    Args::new([old_id.clone()]),
                )
                .await?;
            if key.is_none() {
                if old.is_none() {
                    return Ok(Flow::Return(Val::None));
                }
                key = old_id.clone();
                let new_4 = call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_PeakLineage",
                    Args::default()
                        .with("open", set(world, vec![old_id.clone()]).await?)
                        .with("run", world.get(&old, "route_run").await?)
                        .with("spent", world.get(&old, "efficiency.spent").await?)
                        .with("connectors", world.get(&old, "connectors").await?),
                )
                .await?;
                put_item(world, &world.get(&this, "_lineages").await?, &key, new_4).await?;
                let new_5 = key.clone();
                put_item(
                    world,
                    &world.get(&this, "_lineage_of").await?,
                    &old_id,
                    new_5,
                )
                .await?;
            }
            world
                .call(
                    &world
                        .get(
                            &item(world, &world.get(&this, "_lineages").await?, &key).await?,
                            "open",
                        )
                        .await?,
                    "add",
                    Args::new([new_id.clone()]),
                )
                .await?;
            let new_6 = key.clone();
            put_item(
                world,
                &world.get(&this, "_lineage_of").await?,
                &new_id,
                new_6,
            )
            .await?;
            overflow = item(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world.get(&this, "_lineages").await?]),
                )
                .await?,
                &slice(
                    world,
                    Val::None,
                    negative(
                        world,
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:_MAX_LINEAGES")
                            .await?,
                    )
                    .await?,
                    Val::None,
                )
                .await?,
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let new = world
            .call(
                &this,
                "_session",
                Args::new([{
                    let new_7 = NewDict::default();
                    new_7.put(text("session_id"), new_id.clone());
                    new_7.done()
                }]),
            )
            .await?;
        if !new.is_none() {
            world
                .call(&this, "_share_spent", Args::new([new.clone()]))
                .await?;
        }
        if !old.is_none() {
            let mut idle = Val::None;
            let scope_8 = world.get(&old, "lock").await?;
            enter(world, &scope_8).await?;
            let done_9 = block(async {
                world
                    .set(
                        &old,
                        "retiring",
                        Val::Bool(!(world.is_true(&world.get(&old, "closing").await?).await?)),
                    )
                    .await?;
                idle = {
                    let first_10 = world.get(&old, "retiring").await?;
                    if world.is_true(&first_10).await? {
                        Val::Bool(!(world.is_true(&world.get(&old, "tasks").await?).await?))
                    } else {
                        first_10
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_8, done_9).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if world.is_true(&idle).await? {
                world
                    .call(
                        &this,
                        "close_session",
                        Args::new([{
                            let new_11 = NewDict::default();
                            new_11.put(text("session_id"), old_id.clone());
                            new_11.done()
                        }]),
                    )
                    .await?;
            }
        }
        let mut each_12 = Each::of(world, &overflow).await?;
        while let Some(thing_13) = each_12.next(world).await? {
            let stale = thing_13;
            world
                .call(&this, "_flush_lineage", Args::new([stale.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._lineage_spent`
fn runtime_lineage_spent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = world.get(&this, "_lineage_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let lineage = world
                .call(
                    &world.get(&this, "_lineages").await?,
                    "get",
                    Args::new([world
                        .call(
                            &world.get(&this, "_lineage_of").await?,
                            "get",
                            Args::new([session_id.clone(), text("")]),
                        )
                        .await?]),
                )
                .await?;
            return Ok(Flow::Return(if !lineage.is_none() {
                world.get(&lineage, "spent").await?
            } else {
                Val::None
            }));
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._share_spent`
fn runtime_share_spent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let spent = world
            .call(
                &this,
                "_lineage_spent",
                Args::new([world.get(&session, "session_id").await?]),
            )
            .await?;
        if !spent.is_none() {
            let new_1 = spent.clone();
            world
                .set(&world.get(&session, "efficiency").await?, "spent", new_1)
                .await?;
        }
        let scope_2 = world.get(&this, "_lineage_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            let lineage = world
                .call(
                    &world.get(&this, "_lineages").await?,
                    "get",
                    Args::new([world
                        .call(
                            &world.get(&this, "_lineage_of").await?,
                            "get",
                            Args::new([world.get(&session, "session_id").await?, text("")]),
                        )
                        .await?]),
                )
                .await?;
            if !lineage.is_none() && (!world.get(&lineage, "connectors").await?.is_none()) {
                world
                    .set(
                        &session,
                        "connectors",
                        world.get(&lineage, "connectors").await?,
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._with_route_run`
fn runtime_with_route_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let own = locals.take("own");
        let update = locals.take("update");
        let scope_1 = world.get(&this, "_lineage_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let lineage = world
                .call(
                    &world.get(&this, "_lineages").await?,
                    "get",
                    Args::new([world
                        .call(
                            &world.get(&this, "_lineage_of").await?,
                            "get",
                            Args::new([session_id.clone(), text("")]),
                        )
                        .await?]),
                )
                .await?;
            let run = if !lineage.is_none() {
                world.get(&lineage, "run").await?
            } else {
                own.clone()
            };
            return Ok(Flow::Return(if !run.is_none() {
                world
                    .call(&update, "__call__", Args::new([run.clone()]))
                    .await?
            } else {
                Val::None
            }));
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._close_segment`
fn runtime_close_segment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let state = locals.take("state");
        let tally = locals.take("tally");
        let tools = locals.take("tools");
        let mut lineage = Val::None;
        let scope_1 = world.get(&this, "_lineage_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let key = world
                .call(
                    &world.get(&this, "_lineage_of").await?,
                    "pop",
                    Args::new([session_id.clone(), Val::None]),
                )
                .await?;
            lineage = if !key.is_none() {
                world
                    .call(
                        &world.get(&this, "_lineages").await?,
                        "get",
                        Args::new([key.clone()]),
                    )
                    .await?
            } else {
                Val::None
            };
            if lineage.is_none() {
                return Ok(Flow::Return(Val::tuple([
                    state.clone(),
                    tally.clone(),
                    tools.clone(),
                ])));
            }
            world
                .call(
                    &world.get(&lineage, "open").await?,
                    "discard",
                    Args::new([session_id.clone()]),
                )
                .await?;
            if !state.is_none() && !tally.is_none() {
                call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_absorb_peak",
                    Args::new([world.get(&lineage, "peak").await?, state.clone()]),
                )
                .await?;
                world
                    .call(
                        &world.get(&lineage, "tally").await?,
                        "absorb",
                        Args::new([tally.clone()]),
                    )
                    .await?;
            }
            world
                .call(
                    &world.get(&lineage, "tools").await?,
                    "absorb",
                    Args::new([tools.clone()]),
                )
                .await?;
            if world.is_true(&world.get(&lineage, "open").await?).await? {
                return Ok(Flow::Return(Val::tuple([Val::None, Val::None, Val::None])));
            }
            remove_item(world, &world.get(&this, "_lineages").await?, &key).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            world.get(&lineage, "peak").await?,
            world.get(&lineage, "tally").await?,
            world.get(&lineage, "tools").await?,
        ]))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._close_unseen_segment`
fn runtime_close_unseen_segment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        if world.is_true(&session_id).await? {
            world.call(&this, "_emit_summary_rows", Args::new([Val::None]).all(&world.call(&this, "_close_segment", Args::new([session_id.clone(), Val::None, Val::None, world.call(&world.look_up("hermes_cli.observability.relay_shared_metrics:eff").await?, "ToolUsage", Args::default()).await?])).await?, world).await?).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._flush_lineage`
fn runtime_flush_lineage(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let key = locals.take("key");
        let mut lineage = Val::None;
        let scope_1 = world.get(&this, "_lineage_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            lineage = world
                .call(
                    &world.get(&this, "_lineages").await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
            let mut each_3 = Each::of(
                world,
                &if !lineage.is_none() {
                    world.get(&lineage, "open").await?
                } else {
                    Val::tuple([])
                },
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let segment = thing_4;
                world
                    .call(
                        &world.get(&this, "_lineage_of").await?,
                        "pop",
                        Args::new([segment.clone(), Val::None]),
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
        if !lineage.is_none() {
            world
                .call(
                    &this,
                    "_emit_summary_rows",
                    Args::new([
                        Val::None,
                        world.get(&lineage, "peak").await?,
                        world.get(&lineage, "tally").await?,
                        world.get(&lineage, "tools").await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._emit_summary_rows`
fn runtime_emit_summary_rows(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let peak = locals.take("peak");
        let tally = locals.take("tally");
        let tools = locals.take("tools");
        let extra = locals.take("extra");
        let marks = list({
            let mut all_1 = Vec::new();
            all_1.push(Val::tuple([
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "CONTEXT_PEAK_MARK",
                    )
                    .await?,
                if !peak.is_none() {
                    world
                        .call(&peak, "context_peak_fields", Args::default())
                        .await?
                } else {
                    Val::None
                },
            ]));
            all_1.push(Val::tuple([
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "SESSION_MARK",
                    )
                    .await?,
                if !tally.is_none() {
                    world.call(&tally, "fields", Args::default()).await?
                } else {
                    Val::None
                },
            ]));
            all_1.extend(
                world
                    .items(&if !tools.is_none() {
                        world.call(&tools, "rows", Args::default()).await?
                    } else {
                        Val::tuple([])
                    })
                    .await?,
            );
            all_1.extend(world.items(&extra).await?);
            all_1
        });
        world
            .call(
                &this,
                "_emit_rows",
                Args::new([
                    session.clone(),
                    list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &marks).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let [part_5, part_6] = unpack(world, &thing_4).await?;
                            let mark = part_5;
                            let data = part_6;
                            if !!data.is_none() {
                                continue;
                            }
                            all_2.push(Val::tuple([mark.clone(), data.clone()]));
                        }
                        all_2
                    }),
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._emit_session_summary`
fn runtime_emit_session_summary(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session = locals.take("session");
        let start = world.get(&session, "start_fields").await?;
        let counted = {
            let first_2 = call(
                world,
                "builtins:bool",
                Args::new([world.get(&session, "turns").await?]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(!start.is_none());
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            !equal(
                                world,
                                &world
                                    .call(&start, "get", Args::new([text("entrypoint")]))
                                    .await?,
                                &text("delegated"),
                            )
                            .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        };
        let tally = if world.is_true(&counted).await? {
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:engagement_")
                        .await?,
                    "SessionTally",
                    Args::new([
                        world.get(&session, "start_fields").await?,
                        world.get(&session, "turns").await?,
                        world.get(&session, "failed_turns").await?,
                        world.get(&session, "last_outcome").await?,
                        world.get(&session, "first_turn_ns").await?,
                        world.get(&session, "last_turn_ns").await?,
                        world.get(&session, "api_calls").await?,
                        world.get(&session, "tool_call_total").await?,
                        world.get(&session, "replies").await?,
                    ]),
                )
                .await?
        } else {
            Val::None
        };
        let tools = if world.is_true(&counted).await?
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:model_")
                                .await?,
                            "attended",
                            Args::new([start.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            world.get(&session, "efficiency.tools").await?
        } else {
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:eff")
                        .await?,
                    "ToolUsage",
                    Args::default(),
                )
                .await?
        };
        world
            .set(
                &tools,
                "surface",
                world
                    .call(
                        &{
                            let first_3 = start.clone();
                            if world.is_true(&first_3).await? {
                                first_3
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("execution_surface"), text("unknown")]),
                    )
                    .await?,
            )
            .await?;
        let merged = world
            .call(
                &this,
                "_close_segment",
                Args::new([
                    world.get(&session, "session_id").await?,
                    if world.is_true(&counted).await? {
                        world.get(&session, "model_state").await?
                    } else {
                        Val::None
                    },
                    tally.clone(),
                    tools.clone(),
                ]),
            )
            .await?;
        let abandoned = if world.is_true(&counted).await?
            && !(world
                .is_true(&world.get(&session, "retiring").await?)
                .await?)
        {
            world
                .call(
                    &world.get(&session, "model_state").await?,
                    "quick_abandon_route",
                    Args::new([call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:monotonic_ns",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?
        } else {
            Val::None
        };
        let friction = if !abandoned.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:model_")
                                .await?,
                            "attended",
                            Args::new([start.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            list(vec![Val::tuple([
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "MODEL_FRICTION_MARK",
                    )
                    .await?,
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:model_")
                            .await?,
                        "friction_fields",
                        Args::new([text("quick_abandon"), abandoned.clone()]),
                    )
                    .await?,
            ])])
        } else {
            list(vec![])
        };
        world
            .call(
                &this,
                "_emit_summary_rows",
                Args::new([session.clone()])
                    .all(&merged, world)
                    .await?
                    .all(&friction, world)
                    .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_switch_after`
fn runtime_record_switch_after(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let session = world
            .call(
                &this,
                "_session",
                Args::new([{
                    let new_1 = NewDict::default();
                    new_1.put(text("session_id"), session_id.clone());
                    new_1.done()
                }]),
            )
            .await?;
        let mut taken = Val::None;
        let scope_2 = if !session.is_none() {
            world.get(&session, "lock").await?
        } else {
            call(world, "contextlib:nullcontext", Args::default()).await?
        };
        enter(world, &scope_2).await?;
        let done_3 = block(async {
taken = world.call(&this, "_with_route_run", Args::new([session_id.clone(), if !session.is_none() { world.get(&session, "route_run").await? } else { Val::None }, world.closure("hermes_cli.observability.relay_shared_metrics:_Runtime.record_switch_after.<locals>.<lambda>", &[], runtime_record_switch_after_lambda, vec![Param { name: "run", kind: "", default: None }], &[])])).await?;
Ok(Flow::Next)
}).await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !taken.is_none() {
            world
                .call(
                    &this,
                    "record_process_mark",
                    Args::new([
                        world
                            .get(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:contract",
                                    )
                                    .await?,
                                "MODEL_SWITCH_AFTER_MARK",
                            )
                            .await?,
                        world
                            .call(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:engagement_",
                                    )
                                    .await?,
                                "switch_after_fields",
                                Args::default().all(&taken, world).await?,
                            )
                            .await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_switch_after.<locals>.<lambda>`
fn runtime_record_switch_after_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let run = locals.take("run");
        Ok(world.call(&run, "take", Args::default()).await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_friction`
fn runtime_record_friction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let signal = locals.take("signal");
        let session_id = locals.take("session_id");
        let fallback_route = locals.take("fallback_route");
        let turns = locals.take("turns");
        let session = if world.is_true(&session_id).await? {
            world
                .call(
                    &this,
                    "_session",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("session_id"), session_id.clone());
                        new_1.done()
                    }]),
                )
                .await?
        } else {
            Val::None
        };
        let [part_2, part_3] = unpack(world, &Val::tuple([Val::None, list(vec![])])).await?;
        let mut route = part_2;
        let mut wasted = part_3;
        let scope_4 = if !session.is_none() {
            world.get(&session, "lock").await?
        } else {
            call(world, "contextlib:nullcontext", Args::default()).await?
        };
        enter(world, &scope_4).await?;
        let done_5 = block(async {
            if !session.is_none() {
                route = world.get(&session, "model_state.last_route").await?;
            }
            if contains(
                world,
                &world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "WASTE_REASONS",
                    )
                    .await?,
                &signal,
            )
            .await?
            {
                let efficiency = if !session.is_none() {
                    world.get(&session, "efficiency").await?
                } else {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:eff")
                                .await?,
                            "SessionEfficiency",
                            Args::default(),
                        )
                        .await?
                };
                let mut spent = Val::None;
                if session.is_none()
                    && (!{
                        spent = world
                            .call(&this, "_lineage_spent", Args::new([session_id.clone()]))
                            .await?;
                        spent.clone()
                    }
                    .is_none())
                {
                    world.set(&efficiency, "spent", spent.clone()).await?;
                }
                wasted = world
                    .call(
                        &efficiency,
                        "discard_turns",
                        Args::new([signal.clone(), turns.clone(), {
                            let first_6 = route.clone();
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                fallback_route.clone()
                            }
                        }]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_4, done_5).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let data = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:model_")
                    .await?,
                "friction_fields",
                Args::new([signal.clone(), {
                    let first_7 = route.clone();
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        fallback_route.clone()
                    }
                }]),
            )
            .await?;
        if !data.is_none() {
            world
                .call(
                    &this,
                    "record_process_mark",
                    Args::new([
                        world
                            .get(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:contract",
                                    )
                                    .await?,
                                "MODEL_FRICTION_MARK",
                            )
                            .await?,
                        data.clone(),
                    ]),
                )
                .await?;
            world
                .call(&this, "_emit_rows", Args::new([Val::None, wasted.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_process_mark`
fn runtime_record_process_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mark = locals.take("mark");
        let data = locals.take("data");
        world
            .call(
                &this,
                "_with_scope_stack",
                Args::new([world.get(&this, "relay.scope.event").await?, mark.clone()])
                    .with("data", data.clone())
                    .with(
                        "metadata",
                        world
                            .call(&this, "_event_metadata", Args::default())
                            .await?,
                    ),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_process_marks_saved`
fn runtime_record_process_marks_saved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let marks = locals.take("marks");
        if !world.is_true(&marks).await? {
            return Ok(Val::Int(0));
        }
        let ticket = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        let metadata = {
            let new_1 = NewDict::default();
            new_1
                .all(
                    &world
                        .call(&this, "_event_metadata", Args::default())
                        .await?,
                    world,
                )
                .await?;
            new_1.put(
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "COMMIT_TICKET_KEY",
                    )
                    .await?,
                ticket.clone(),
            );
            new_1.done()
        };
        let scope_2 = world
            .call(
                &world.get(&this, "subscriber").await?,
                "awaiting",
                Args::new([
                    ticket.clone(),
                    call(world, "builtins:len", Args::new([marks.clone()])).await?,
                ]),
            )
            .await?;
        let entered_4 = enter(world, &scope_2).await?;
        let done_3 = block(async {
            let wait = entered_4;
            let mut each_5 = Each::of(world, &marks).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let [part_7, part_8] = unpack(world, &thing_6).await?;
                let mark = part_7;
                let data = part_8;
                world
                    .call(
                        &this,
                        "_with_scope_stack",
                        Args::new([world.get(&this, "relay.scope.event").await?, mark.clone()])
                            .with("data", data.clone())
                            .with("metadata", metadata.clone()),
                    )
                    .await?;
            }
            return Ok(Flow::Return(
                world
                    .call(
                        &wait,
                        "__call__",
                        Args::new([world
                            .look_up(
                                "hermes_cli.observability.relay_shared_metrics:_SAVED_WAIT_TIMEOUT",
                            )
                            .await?]),
                    )
                    .await?,
            ));
        })
        .await;
        match leave(world, &scope_2, done_3).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_task_reconciliation`
fn runtime_record_task_reconciliation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let identity = locals.take("identity");
        let counts = locals.take("counts");
        let subscriber = world.get(&this, "subscriber").await?;
        let scope_1 = world.get(&subscriber, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !(world
                .is_true(&world.get(&subscriber, "_active").await?)
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:tasks_")
                            .await?,
                        "apply_ledger_in_store",
                        Args::new([
                            world.get(&subscriber, "store").await?,
                            world.get(&subscriber, "_client_resource").await?,
                            identity.clone(),
                            counts.clone(),
                        ]),
                    )
                    .await?,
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

/// `hermes_cli.observability.relay_shared_metrics:_Runtime.record_auxiliary_tokens`
fn runtime_record_auxiliary_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let event = locals.take("event");
        let route = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:route_")
                    .await?,
                "call_route",
                Args::new([event.clone()]),
            )
            .await?;
        let attempt = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:route_")
                    .await?,
                "attempt_fields",
                Args::new([route.clone()])
                    .with("call_role", text("auxiliary"))
                    .with("outcome", {
                        let first_1 = call(
                            world,
                            "hermes_cli.observability.relay_shared_metrics:_text",
                            Args::new([event.clone(), text("outcome")]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            if world
                                .is_true(
                                    &world
                                        .call(&event, "get", Args::new([text("error")]))
                                        .await?,
                                )
                                .await?
                            {
                                text("failed")
                            } else {
                                text("success")
                            }
                        }
                    })
                    .with("error_class", {
                        let first_2 = call(
                            world,
                            "hermes_cli.observability.relay_shared_metrics:_text",
                            Args::new([event.clone(), text("error_class")]),
                        )
                        .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("none")
                        }
                    }),
            )
            .await?;
        world
            .call(
                &this,
                "_with_scope_stack",
                Args::new([
                    world.get(&this, "relay.scope.event").await?,
                    world
                        .get(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:route_")
                                .await?,
                            "MODEL_ATTEMPT_MARK",
                        )
                        .await?,
                ])
                .with("data", attempt.clone())
                .with(
                    "metadata",
                    world
                        .call(&this, "_event_metadata", Args::default())
                        .await?,
                ),
            )
            .await?;
        let tokens = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:fields_")
                    .await?,
                "model_token_fields",
                Args::new([world
                    .call(&event, "get", Args::new([text("usage")]))
                    .await?])
                .with("call_role", text("auxiliary"))
                .with(
                    "aux_task",
                    world
                        .call(&event, "get", Args::new([text("aux_task")]))
                        .await?,
                )
                .with("model", item(world, &route, &text("model")).await?)
                .with("provider", item(world, &route, &text("provider")).await?)
                .with(
                    "route_class",
                    item(world, &route, &text("route_class")).await?,
                ),
            )
            .await?;
        if !tokens.is_none() {
            world
                .call(
                    &this,
                    "_with_scope_stack",
                    Args::new([
                        world.get(&this, "relay.scope.event").await?,
                        world
                            .get(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.relay_shared_metrics:contract",
                                    )
                                    .await?,
                                "MODEL_TOKENS_MARK",
                            )
                            .await?,
                    ])
                    .with("data", tokens.clone())
                    .with(
                        "metadata",
                        world
                            .call(&this, "_event_metadata", Args::default())
                            .await?,
                    ),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._export`
fn runtime_export(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let exported = world
            .call(
                &this,
                "_safe",
                Args::new([world
                    .get(&this, "subscriber.store.create_and_export_package_if_due")
                    .await?]),
            )
            .await?;
        if !exported.is_none() {
            world
                .call(
                    &this,
                    "_safe",
                    Args::new([world.get(&this, "_send_exported_packages").await?]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._send_exported_packages`
fn runtime_send_exported_packages(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut resolved = Val::None;
        let mut done_1 = block(async {
            resolved = call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_resolved_send_config",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:logger")
                                .await?,
                            "debug",
                            Args::new([text("Unable to read shared-metrics send policy")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        world.call(&this, "_guarded", Args::new([text("Unable to record a shared-metrics consent transition"), world.look_up("hermes_cli.observability.relay_shared_metrics:_reconcile_store_consent").await?, world.get(&this, "subscriber.store").await?, world.get(&resolved, "send").await?])).await?;
        if !(world.is_true(&world.get(&resolved, "send").await?).await?) {
            return Ok(Val::None);
        }
        let scope_3 = world.get(&this, "_send_lock").await?;
        enter(world, &scope_3).await?;
        let done_4 = block(async {
            if (world.get(&this, "_send_thread").await?.is_none())
                || !(world
                    .is_true(
                        &world
                            .call(
                                &world.get(&this, "_send_thread").await?,
                                "is_alive",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
            {
                let spawn_context_thread = world
                    .look_up("agent.memory_provider:spawn_context_thread")
                    .await?;
                world
                    .set(
                        &this,
                        "_send_thread",
                        world
                            .call(
                                &spawn_context_thread,
                                "__call__",
                                Args::new([world.get(&this, "_run_send_pass").await?])
                                    .with("name", text("hermes-shared-metrics-send"))
                                    .with(
                                        "args",
                                        Val::tuple([world.get(&resolved, "endpoint").await?]),
                                    ),
                            )
                            .await?,
                    )
                    .await?;
                world
                    .call(
                        &world.get(&this, "_send_thread").await?,
                        "start",
                        Args::default(),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._run_send_pass`
fn runtime_run_send_pass(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let endpoint = locals.shared("endpoint");
        let sharedmetricssender = world
            .look_up("hermes_cli.observability.shared_metrics_sender:SharedMetricsSender")
            .await?;
        let still_consented = world.closure("hermes_cli.observability.relay_shared_metrics:_Runtime._run_send_pass.<locals>.still_consented", &[], runtime_run_send_pass_still_consented, vec![], &[("endpoint", &endpoint)]);
        let sender = world
            .call(
                &sharedmetricssender,
                "__call__",
                Args::new([world.get(&this, "subscriber.store").await?, endpoint.get()])
                    .with("consent_check", still_consented.clone())
                    .with(
                        "resource",
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.get(&this, "subscriber").await?,
                                text("_client_resource"),
                                Val::None,
                            ]),
                        )
                        .await?,
                    ),
            )
            .await?;
        world
            .call(
                &this,
                "_guarded",
                Args::new([
                    text("Shared-metrics send pass failed"),
                    world.get(&sender, "send_pending").await?,
                ]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._run_send_pass.<locals>.still_consented`
fn runtime_run_send_pass_still_consented(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let endpoint = locals.shared("endpoint");
        let resolved = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_resolved_send_config",
            Args::default(),
        )
        .await?;
        Ok({
            let first_1 = world.get(&resolved, "send").await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world.get(&resolved, "endpoint").await?,
                        &endpoint.get(),
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._event_metadata`
fn runtime_event_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "SCHEMA_KEY",
                    )
                    .await?,
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:contract")
                            .await?,
                        "SCHEMA_VERSION",
                    )
                    .await?,
            );
            new_1.put(
                world
                    .get(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                            .await?,
                        "RUNTIME_INSTANCE_KEY",
                    )
                    .await?,
                world.get(&this, "host.runtime_id").await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._guarded`
fn runtime_guarded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &callback,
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
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:logger")
                                .await?,
                            "warning",
                            Args::new([message.clone()]).with("exc_info", error_2.clone()),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_Runtime._safe`
fn runtime_safe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cls = locals.take("cls");
        let callback = locals.take("callback");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &cls,
                "_guarded",
                Args::new([
                    text("Hermes shared metrics operation failed"),
                    callback.clone(),
                ])
                .all(&args_, world)
                .await?
                .all_named(&kwargs, world)
                .await?,
            )
            .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_raw_config`
fn raw_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let read_raw_config_readonly = world
            .look_up("hermes_cli.config:read_raw_config_readonly")
            .await?;
        Ok({
            let first_1 = world
                .call(&read_raw_config_readonly, "__call__", Args::default())
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_resolved_send_config`
fn resolved_send_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolve_send_config = world
            .look_up("hermes_cli.observability.shared_metrics_send_config:resolve_send_config")
            .await?;
        world
            .call(
                &resolve_send_config,
                "__call__",
                Args::new([call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_raw_config",
                    Args::default(),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_reconcile_store_consent`
fn reconcile_store_consent(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let send_enabled = locals.take("send_enabled");
        let reconcile_send_consent = world
            .look_up("hermes_cli.observability.shared_metrics_sender:reconcile_send_consent")
            .await?;
        let write_txn = world.look_up("hermes_cli.sqlite_util:write_txn").await?;
        let scope_1 = world.call(&store, "_connection", Args::default()).await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let connection = entered_3;
            let scope_4 = world
                .call(&write_txn, "__call__", Args::new([connection.clone()]))
                .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                world
                    .call(
                        &reconcile_send_consent,
                        "__call__",
                        Args::new([connection.clone(), send_enabled.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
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

/// `hermes_cli.observability.relay_shared_metrics:enabled`
fn enabled(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile_key = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                    .await?,
                "current_profile_key",
                Args::default(),
            )
            .await?;
        let mut config = Val::None;
        let mut done_1 = block(async {
            config = call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_raw_config",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:logger")
                                .await?,
                            "debug",
                            Args::new([text("Unable to read Hermes shared-metrics policy")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    config = Val::None;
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
        let mut each_3 = Each::of(
            world,
            &Val::tuple([text("telemetry"), text("shared_metrics")]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let key = thing_4;
            config = if world
                .is_instance(&config, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&config, "get", Args::new([key.clone()])).await?
            } else {
                Val::None
            };
        }
        if world
            .is_instance(&config, &world.name("builtins:dict")?)
            .await?
            && matches!(
                world
                    .call(&config, "get", Args::new([text("enabled")]))
                    .await?,
                Val::Bool(true)
            )
        {
            return Ok(Val::Bool(true));
        }
        if !contains(
            world,
            &world
                .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIMES")
                .await?,
            &profile_key,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let scope_5 = world
            .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIME_LOCK")
            .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            let runtime = world
                .call(
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIMES")
                        .await?,
                    "pop",
                    Args::new([profile_key.clone(), Val::None]),
                )
                .await?;
            if world
                .is_instance(
                    &runtime,
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:_Runtime")
                        .await?,
                )
                .await?
            {
                world.call(&runtime, "deactivate", Args::default()).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_process_marks_admitted`
fn process_marks_admitted(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let turn = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                    .await?,
                "current_turn",
                Args::default(),
            )
            .await?;
        Ok({
            let first_1 = Val::Bool(turn.is_none());
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&turn, "relay_enabled").await?
            }
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_with_runtime_toolset`
fn with_runtime_toolset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let event = locals.take("event");
        let tool_name = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([event.clone(), text("tool_name")]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&event, "get", Args::new([text("toolset")]))
                    .await?,
            )
            .await?
            || !world.is_true(&tool_name).await?
        {
            return Ok(event.clone());
        }
        let mut toolset = Val::None;
        let mut done_1 = block(async {
            let get_toolset_for_tool = world.look_up("tools.schemas:get_toolset_for_tool").await?;
            toolset = world
                .call(
                    &get_toolset_for_tool,
                    "__call__",
                    Args::new([tool_name.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    toolset = Val::None;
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
        Ok({
            let new_3 = NewDict::default();
            new_3.all(&event, world).await?;
            new_3.put(text("toolset"), {
                let first_4 = toolset.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("other")
                }
            });
            new_3.done()
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_close_child_session`
fn close_child_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime = locals.take("runtime");
        let kwargs = locals.take("kwargs");
        let child_session_id = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_text",
            Args::new([kwargs.clone(), text("child_session_id")]),
        )
        .await?;
        if world.is_true(&child_session_id).await? {
            world
                .call(
                    &runtime,
                    "close_session",
                    Args::new([{
                        let new_1 = NewDict::default();
                        new_1.put(text("session_id"), child_session_id.clone());
                        new_1.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1597`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "record_client_active", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1598`
fn lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "start_user_turn", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1599`
fn lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "start_model_call", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1600`
fn lambda_4(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(
                &rt,
                "start_tool_call",
                Args::new([call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_with_runtime_toolset",
                    Args::new([kw.clone()]),
                )
                .await?]),
            )
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1601`
fn lambda_5(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(
                &rt,
                "record_tool_call",
                Args::new([call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_with_runtime_toolset",
                    Args::new([kw.clone()]),
                )
                .await?]),
            )
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1602`
fn lambda_6(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "record_approval", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1603`
fn lambda_7(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "record_skill_lifecycle", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1604`
fn lambda_8(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(
                &rt,
                "update_model_call",
                Args::new([kw.clone()]).with("finish", Val::Bool(true)),
            )
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1605`
fn lambda_9(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "record_auxiliary_tokens", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1606`
fn lambda_10(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(
                &rt,
                "update_model_call",
                Args::new([kw.clone()]).with("finish", Val::Bool(false)),
            )
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1607`
fn lambda_11(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "finish_task", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1609`
fn lambda_12(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "close_session", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:<lambda>:1610`
fn lambda_13(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rt = locals.take("rt");
        let kw = locals.take("kw");
        Ok(world
            .call(&rt, "close_session", Args::new([kw.clone()]))
            .await?)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_prepare_core_session`
fn prepare_core_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let host = locals.take("host");
        if (equal(
            world,
            &world.get(&host, "profile_key").await?,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                        .await?,
                    "current_profile_key",
                    Args::default(),
                )
                .await?,
        )
        .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:enabled",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "hermes_cli.observability.relay_shared_metrics:_get_runtime",
                Args::default()
                    .with("retry_failed", Val::Bool(true))
                    .with("host", host.clone()),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:close_session_run`
fn close_session_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:enabled",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let runtime = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIMES")
                    .await?,
                "get",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                            .await?,
                        "current_profile_key",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        if world
            .is_instance(
                &runtime,
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:_Runtime")
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &runtime,
                    "_safe",
                    Args::new([world.get(&runtime, "close_session").await?, {
                        let new_1 = NewDict::default();
                        new_1.put(text("session_id"), session_id.clone());
                        new_1.done()
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:record_process_mark`
fn record_process_mark(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mark = locals.take("mark");
        let data = locals.take("data");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:enabled",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_process_marks_admitted",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let runtime = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_get_runtime",
            Args::default().with("retry_failed", Val::Bool(true)),
        )
        .await?;
        if !runtime.is_none() {
            world
                .call(
                    &runtime,
                    "_safe",
                    Args::new([
                        world.get(&runtime, "record_process_mark").await?,
                        mark.clone(),
                        data.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:record_process_marks_saved`
fn record_process_marks_saved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let marks = locals.take("marks");
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:enabled",
                    Args::default(),
                )
                .await?,
            )
            .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:_process_marks_admitted",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
        {
            return call(world, "builtins:len", Args::new([marks.clone()])).await;
        }
        let runtime = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_get_runtime",
            Args::default().with("retry_failed", Val::Bool(true)),
        )
        .await?;
        Ok(if !runtime.is_none() {
            {
                let first_1 = world
                    .call(
                        &runtime,
                        "_safe",
                        Args::new([
                            world.get(&runtime, "record_process_marks_saved").await?,
                            marks.clone(),
                        ]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::Int(0)
                }
            }
        } else {
            Val::Int(0)
        })
    })
}

/// `hermes_cli.observability.relay_shared_metrics:record_session_friction`
fn record_session_friction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let signal = locals.take("signal");
        let session_id = locals.take("session_id");
        let fallback_route = locals.take("fallback_route");
        let turns = locals.take("turns");
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                            .await?,
                        "relay_instrumentation_enabled",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let runtime = call(
            world,
            "hermes_cli.observability.relay_shared_metrics:_get_runtime",
            Args::default().with("retry_failed", Val::Bool(true)),
        )
        .await?;
        if !runtime.is_none() {
            world
                .call(
                    &runtime,
                    "_safe",
                    Args::new([
                        world.get(&runtime, "record_friction").await?,
                        signal.clone(),
                        session_id.clone(),
                        fallback_route.clone(),
                        turns.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:record_model_switch_after`
fn record_model_switch_after(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let session_id = locals.take("session_id");
        if !world.is_true(&session_id).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.observability.relay_shared_metrics:enabled",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.observability.relay_shared_metrics:relay_runtime",
                                )
                                .await?,
                            "relay_instrumentation_enabled",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let runtime = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIMES")
                    .await?,
                "get",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                            .await?,
                        "current_profile_key",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
        if world
            .is_instance(
                &runtime,
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:_Runtime")
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &runtime,
                    "_safe",
                    Args::new([
                        world.get(&runtime, "record_switch_after").await?,
                        session_id.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.relay_shared_metrics:_get_runtime`
fn get_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let retry_failed = locals.take("retry_failed");
        let host = locals.take("host");
        let profile_key = world
            .call(
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:relay_runtime")
                    .await?,
                "current_profile_key",
                Args::default(),
            )
            .await?;
        let scope_1 = world
            .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIME_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut runtime = world
                .call(
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIMES")
                        .await?,
                    "get",
                    Args::new([profile_key.clone()]),
                )
                .await?;
            if world
                .is_instance(
                    &runtime,
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:_Runtime")
                        .await?,
                )
                .await?
            {
                if host.is_none() || (is_same(&world.get(&runtime, "host").await?, &host)) {
                    return Ok(Flow::Return(runtime.clone()));
                }
                world.call(&runtime, "deactivate", Args::default()).await?;
            } else if (is_same(
                &runtime,
                &world
                    .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIME_FAILED")
                    .await?,
            )) && !world.is_true(&retry_failed).await?
            {
                return Ok(Flow::Return(Val::None));
            }
            let mut done_3 = block(async {
                let value_4 = call(
                    world,
                    "hermes_cli.observability.relay_shared_metrics:_Runtime",
                    Args::default().with("host", host.clone()),
                )
                .await?;
                let new_5 = value_4.clone();
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIMES")
                        .await?,
                    &profile_key,
                    new_5,
                )
                .await?;
                runtime = value_4.clone();
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async {
                        world
                            .call(
                                &world
                                    .look_up("hermes_cli.observability.relay_shared_metrics:logger")
                                    .await?,
                                "warning",
                                Args::new([text("Hermes shared metrics initialization failed")])
                                    .with("exc_info", error_6.clone()),
                            )
                            .await?;
                        let new_7 = world
                            .look_up(
                                "hermes_cli.observability.relay_shared_metrics:_RUNTIME_FAILED",
                            )
                            .await?;
                        put_item(
                            world,
                            &world
                                .look_up("hermes_cli.observability.relay_shared_metrics:_RUNTIMES")
                                .await?,
                            &profile_key,
                            new_7,
                        )
                        .await?;
                        return Ok(Flow::Return(Val::None));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            return Ok(Flow::Return(runtime.clone()));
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

pub(super) static NAMES: Names = &[
    code!("hermes_cli.observability.relay_shared_metrics:_text", text_),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_session_pair",
        session_pair
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_retry_ordinal",
        retry_ordinal
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_forget",
        forget
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_task_parent_handle",
        task_parent_handle
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_with_launch_entrypoint",
        with_launch_entrypoint
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_elapsed_ms",
        elapsed_ms
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_scope_handle",
        scope_handle
    ),
    code!("hermes_cli.observability.relay_shared_metrics:_sole", sole),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_identities_compatible",
        identities_compatible
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_compatible_tool_call_keys",
        compatible_tool_call_keys
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_MetricsSession.<lambda>:191",
        metrics_session_lambda
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_absorb_peak",
        absorb_peak
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.__init__",
        runtime_init
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.ensure_session",
        runtime_ensure_session
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_client_active",
        runtime_record_client_active
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._emit_client_active",
        runtime_emit_client_active
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._emit_install_snapshot_if_due",
        runtime_emit_install_snapshot_if_due
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._mark",
        runtime_mark
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.start_task",
        runtime_start_task
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._with_parent_surface",
        runtime_with_parent_surface
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.start_user_turn",
        runtime_start_user_turn
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._run_in_task",
        runtime_run_in_task
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._with_scope_stack",
        runtime_with_scope_stack
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.start_model_call",
        runtime_start_model_call
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.update_model_call",
        runtime_update_model_call
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.start_tool_call",
        runtime_start_tool_call
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_approval",
        runtime_record_approval
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_tool_call",
        runtime_record_tool_call
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._settle_connector_batch",
        runtime_settle_connector_batch
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_skill_lifecycle",
        runtime_record_skill_lifecycle
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.finish_task",
        runtime_finish_task
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.close_session",
        runtime_close_session
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.shutdown",
        runtime_shutdown
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._close_and_export",
        runtime_close_and_export
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._owner_scope",
        runtime_owner_scope
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._deregister",
        runtime_deregister
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.deactivate",
        runtime_deactivate
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._release",
        runtime_release
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._join_send_thread",
        runtime_join_send_thread
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._session",
        runtime_session
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._any_session",
        runtime_any_session
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._task_pair",
        runtime_task_pair
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._run_scoped",
        runtime_run_scoped
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._schedule_flush_and_export",
        runtime_schedule_flush_and_export
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._run_flush_worker",
        runtime_run_flush_worker
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._flush_and_export",
        runtime_flush_and_export
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._abort_session",
        runtime_abort_session
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._task_session",
        runtime_task_session
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._remember_turn",
        runtime_remember_turn
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._tool_call_identity",
        runtime_tool_call_identity
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._event_matches_task_turn",
        runtime_event_matches_task_turn
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._admits",
        runtime_admits
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._approval_task",
        runtime_approval_task
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._open_tool_call",
        runtime_open_tool_call
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._finish_tool_call",
        runtime_finish_tool_call
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._end_pending_tool_calls",
        runtime_end_pending_tool_calls
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._finish_model_call",
        runtime_finish_model_call
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._emit_attempt",
        runtime_emit_attempt
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._end_pending_model_calls",
        runtime_end_pending_model_calls
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._existing_model_call_key",
        runtime_existing_model_call_key
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._finish_task",
        runtime_finish_task_2
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._pop_task_scope",
        runtime_pop_task_scope
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._pop_deferred",
        runtime_pop_deferred
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._count_session_turn",
        runtime_count_session_turn
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._observe_model_turn",
        runtime_observe_model_turn
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._emit_rows",
        runtime_emit_rows
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._observe_turn_call",
        runtime_observe_turn_call
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._cold_key",
        runtime_cold_key
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._announce_cold",
        runtime_announce_cold
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._consume_cold",
        runtime_consume_cold
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_known_cache_break",
        runtime_record_known_cache_break
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_request_prefix",
        runtime_record_request_prefix
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_session_tools",
        runtime_record_session_tools
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.rotate_segment",
        runtime_rotate_segment
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._lineage_spent",
        runtime_lineage_spent
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._share_spent",
        runtime_share_spent
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._with_route_run",
        runtime_with_route_run
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._close_segment",
        runtime_close_segment
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._close_unseen_segment",
        runtime_close_unseen_segment
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._flush_lineage",
        runtime_flush_lineage
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._emit_summary_rows",
        runtime_emit_summary_rows
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._emit_session_summary",
        runtime_emit_session_summary
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_switch_after",
        runtime_record_switch_after
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_friction",
        runtime_record_friction
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_process_mark",
        runtime_record_process_mark
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_process_marks_saved",
        runtime_record_process_marks_saved
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_task_reconciliation",
        runtime_record_task_reconciliation
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime.record_auxiliary_tokens",
        runtime_record_auxiliary_tokens
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._export",
        runtime_export
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._send_exported_packages",
        runtime_send_exported_packages
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._run_send_pass",
        runtime_run_send_pass
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._event_metadata",
        runtime_event_metadata
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._guarded",
        runtime_guarded
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_Runtime._safe",
        runtime_safe
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_raw_config",
        raw_config
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_resolved_send_config",
        resolved_send_config
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_reconcile_store_consent",
        reconcile_store_consent
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:enabled",
        enabled
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_process_marks_admitted",
        process_marks_admitted
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_with_runtime_toolset",
        with_runtime_toolset
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_close_child_session",
        close_child_session
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1597",
        lambda
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1598",
        lambda_2
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1599",
        lambda_3
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1600",
        lambda_4
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1601",
        lambda_5
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1602",
        lambda_6
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1603",
        lambda_7
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1604",
        lambda_8
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1605",
        lambda_9
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1606",
        lambda_10
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1607",
        lambda_11
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1609",
        lambda_12
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:<lambda>:1610",
        lambda_13
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_prepare_core_session",
        prepare_core_session
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:close_session_run",
        close_session_run
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:record_process_mark",
        record_process_mark
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:record_process_marks_saved",
        record_process_marks_saved
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:record_session_friction",
        record_session_friction
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:record_model_switch_after",
        record_model_switch_after
    ),
    code!(
        "hermes_cli.observability.relay_shared_metrics:_get_runtime",
        get_runtime
    ),
];
