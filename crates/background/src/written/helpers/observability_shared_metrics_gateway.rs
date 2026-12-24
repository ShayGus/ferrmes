//! `hermes_cli.observability.shared_metrics_gateway` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.observability.shared_metrics_gateway:_submit`
fn submit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            let scope_2 = world
                .look_up("hermes_cli.observability.shared_metrics_gateway:_executor_lock")
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                if world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_executor")
                    .await?
                    .is_none()
                {
                    put_global(
                        world,
                        "hermes_cli.observability.shared_metrics_gateway",
                        "_executor",
                        call(
                            world,
                            "hermes_cli.observability.shared_metrics_gateway:ThreadPoolExecutor",
                            Args::default()
                                .with("max_workers", Val::Int(1))
                                .with("thread_name_prefix", text("hermes-gateway-metrics")),
                        )
                        .await?,
                    )
                    .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_2, done_3).await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_gateway:_executor")
                            .await?,
                        "submit",
                        Args::new([
                            world
                                .get(
                                    &call(world, "contextvars:copy_context", Args::default())
                                        .await?,
                                    "run",
                                )
                                .await?,
                            world
                                .look_up("hermes_cli.observability.shared_metrics_gateway:_guarded")
                                .await?,
                            fn_.clone(),
                        ])
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.observability.shared_metrics_gateway:logger")
                                .await?,
                            "debug",
                            Args::new([text("Gateway shared metric not scheduled")])
                                .with("exc_info", error_4.clone()),
                        )
                        .await?;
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

/// `hermes_cli.observability.shared_metrics_gateway:_guarded`
fn guarded(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fn_ = locals.take("fn");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            world
                .call(
                    &fn_,
                    "__call__",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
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
                                .look_up("hermes_cli.observability.shared_metrics_gateway:logger")
                                .await?,
                            "debug",
                            Args::new([text("Gateway shared metric not recorded")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:drain`
fn drain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout = locals.take("timeout");
        let future = call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_submit",
            Args::new([world.closure(
                "hermes_cli.observability.shared_metrics_gateway:drain.<locals>.<lambda>",
                &[],
                drain_lambda,
                vec![],
                &[],
            )]),
        )
        .await?;
        if !future.is_none() {
            world
                .call(
                    &future,
                    "result",
                    Args::default().with("timeout", timeout.clone()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:drain.<locals>.<lambda>`
fn drain_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `hermes_cli.observability.shared_metrics_gateway:_emit`
fn emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mark_name = locals.take("mark_name");
        let build = locals.take("build");
        let raw = locals.take("raw");
        let contract = world
            .look_up("hermes_cli.observability.shared_metrics_contract")
            .await?;
        let emit = world
            .look_up("hermes_cli.observability.shared_metrics_events:_emit")
            .await?;
        world
            .call(
                &emit,
                "__call__",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([contract.clone(), mark_name.clone()]),
                    )
                    .await?,
                    build.clone(),
                ])
                .all_named(&raw, world)
                .await?,
            )
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_platform`
fn platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let adapter_platform = world
            .look_up("hermes_cli.observability.shared_metrics_contract:adapter_platform")
            .await?;
        world
            .call(
                &adapter_platform,
                "__call__",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([value.clone(), text("platform"), value.clone()]),
                )
                .await?]),
            )
            .await
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_status_code`
fn status_code(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let getattr_static = world.look_up("inspect:getattr_static").await?;
        let mut attr = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([
                exc.clone(),
                world
                    .call(
                        &getattr_static,
                        "__call__",
                        Args::new([exc.clone(), text("response"), Val::None]),
                    )
                    .await?,
            ]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let holder = thing_2;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([text("status_code"), text("status"), text("code")]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                attr = thing_4;
                value = world
                    .call(
                        &getattr_static,
                        "__call__",
                        Args::new([holder.clone(), attr.clone(), Val::None]),
                    )
                    .await?;
                if world
                    .is_instance(&value, &world.name("builtins:int")?)
                    .await?
                    && !(world
                        .is_instance(&value, &world.name("builtins:bool")?)
                        .await?)
                    && ('compare: {
                        let side_7 = Val::Int(100);
                        let side_5 = value.clone();
                        if !(ordered(world, &side_7, &side_5, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        let side_6 = Val::Int(599);
                        if !(ordered(world, &side_5, &side_6, std::cmp::Ordering::is_le).await?) {
                            break 'compare false;
                        }
                        true
                    })
                {
                    return Ok(value.clone());
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_code_class`
fn code_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        let text_ = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = code_.clone();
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
        if !world.is_true(&text_).await? {
            return Ok(Val::None);
        }
        Ok({
            let mut found_2 = None;
            let mut each_4 = Each::of(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_CODE_CLASSES")
                    .await?,
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let needles = part_6;
                let cls = part_7;
                if !({
                    let mut found_8 = false;
                    let mut each_10 = Each::of(world, &needles).await?;
                    'search_9: while let Some(thing_11) = each_10.next(world).await? {
                        let n = thing_11;
                        if contains(world, &text_, &n).await? {
                            found_8 = true;
                            break 'search_9;
                        }
                    }
                    found_8
                }) {
                    continue;
                }
                found_2 = Some(cls.clone());
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => text("other"),
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_exception_class`
fn exception_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if exc.is_none() {
            return Ok(text("other"));
        }
        let status = call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_status_code",
            Args::new([exc.clone()]),
        )
        .await?;
        if contains(world, &Val::tuple([Val::Int(401), Val::Int(403)]), &status).await? {
            return Ok(text("auth"));
        }
        if equal(world, &status, &Val::Int(429)).await? {
            return Ok(text("rate_limited"));
        }
        if world
            .is_instance(&exc, &world.name("builtins:ImportError")?)
            .await?
        {
            return Ok(text("config"));
        }
        if world
            .is_instance(
                &exc,
                &Val::tuple([
                    world.name("builtins:TimeoutError")?,
                    world.name("builtins:ConnectionError")?,
                ]),
            )
            .await?
        {
            return Ok(text("network"));
        }
        let names = world
            .call(
                &text(""),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &item(
                            world,
                            &world
                                .get(
                                    &call(world, "builtins:type", Args::new([exc.clone()])).await?,
                                    "__mro__",
                                )
                                .await?,
                            &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let cls = thing_3;
                        all_1.push(
                            world
                                .call(
                                    &world.get(&cls, "__name__").await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                        );
                    }
                    all_1
                })]),
            )
            .await?;
        Ok({
            let mut found_4 = None;
            let mut each_6 = Each::of(
                world,
                &item(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_CODE_CLASSES")
                        .await?,
                    &slice(world, Val::Int(1), Val::None, Val::None).await?,
                )
                .await?,
            )
            .await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let needles = part_8;
                let cls = part_9;
                if !({
                    let mut found_10 = false;
                    let mut each_12 = Each::of(world, &needles).await?;
                    'search_11: while let Some(thing_13) = each_12.next(world).await? {
                        let n = thing_13;
                        if contains(world, &names, &n).await? {
                            found_10 = true;
                            break 'search_11;
                        }
                    }
                    found_10
                }) {
                    continue;
                }
                found_4 = Some(cls.clone());
                break 'search_5;
            }
            match found_4 {
                Some(found_4) => found_4,
                None => text("other"),
            }
        })
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:connect_error_class`
fn connect_error_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let fatal_code = locals.take("fatal_code");
        if world.is_true(&fatal_code).await? {
            return Ok({
                let first_1 = call(
                    world,
                    "hermes_cli.observability.shared_metrics_gateway:_code_class",
                    Args::new([fatal_code.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("other")
                }
            });
        }
        call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_exception_class",
            Args::new([exc.clone()]),
        )
        .await
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:delivery_failure_class`
fn delivery_failure_class(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let exc = locals.take("exc");
        let mut status = Val::None;
        if !exc.is_none() {
            status = world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_STATUS_CLASSES")
                        .await?,
                    "get",
                    Args::new([{
                        let first_1 = call(
                            world,
                            "hermes_cli.observability.shared_metrics_gateway:_status_code",
                            Args::new([exc.clone()]),
                        )
                        .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            Val::Int(0)
                        }
                    }]),
                )
                .await?;
            if !status.is_none() {
                return Ok(status.clone());
            }
            let cls = call(
                world,
                "hermes_cli.observability.shared_metrics_gateway:_exception_class",
                Args::new([exc.clone()]),
            )
            .await?;
            return Ok(
                if contains(
                    world,
                    &set(
                        world,
                        vec![text("auth"), text("network"), text("rate_limited")],
                    )
                    .await?,
                    &cls,
                )
                .await?
                {
                    cls.clone()
                } else {
                    text("other")
                },
            );
        }
        let raw = call(
            world,
            "builtins:getattr",
            Args::new([result.clone(), text("raw_response"), Val::None]),
        )
        .await?;
        status = if world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &raw,
                    "get",
                    Args::new([
                        text("status_code"),
                        world.call(&raw, "get", Args::new([text("status")])).await?,
                    ]),
                )
                .await?
        } else {
            Val::None
        };
        if world
            .is_instance(&status, &world.name("builtins:int")?)
            .await?
            && (contains(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_STATUS_CLASSES")
                    .await?,
                &status,
            )
            .await?)
        {
            return item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_STATUS_CLASSES")
                    .await?,
                &status,
            )
            .await;
        }
        if !call(
            world,
            "builtins:getattr",
            Args::new([result.clone(), text("retry_after"), Val::None]),
        )
        .await?
        .is_none()
        {
            return Ok(text("rate_limited"));
        }
        let mut kind = call(
            world,
            "builtins:getattr",
            Args::new([result.clone(), text("error_kind"), Val::None]),
        )
        .await?;
        if kind.is_none() {
            let classify_send_error = world
                .look_up("gateway.platforms.base:classify_send_error")
                .await?;
            kind = world
                .call(
                    &classify_send_error,
                    "__call__",
                    Args::new([
                        Val::None,
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([result.clone(), text("error"), text("")]),
                                )
                                .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        if contains(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics_gateway:_SEND_KIND_CLASSES")
                .await?,
            &kind,
        )
        .await?
        {
            return item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_SEND_KIND_CLASSES")
                    .await?,
                &kind,
            )
            .await;
        }
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([result.clone(), text("retryable"), Val::Bool(false)]),
                    )
                    .await?,
                )
                .await?
            {
                text("network")
            } else {
                text("other")
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:platform_health_fields`
fn platform_health_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let event = locals.take("event");
        let error_class = locals.take("error_class");
        let contract = world
            .look_up("hermes_cli.observability.shared_metrics_contract")
            .await?;
        if !contains(
            world,
            &world.get(&contract, "PLATFORM_HEALTH_EVENTS").await?,
            &event,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let ok_ = Val::Bool(
            contains(
                world,
                &set(world, vec![text("connect_ok"), text("reconnect")]).await?,
                &event,
            )
            .await?,
        );
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("error_class"),
                if world.is_true(&ok_).await? {
                    text("none")
                } else {
                    if contains(
                        world,
                        &world.get(&contract, "PLATFORM_ERROR_CLASSES").await?,
                        &error_class,
                    )
                    .await?
                    {
                        error_class.clone()
                    } else {
                        text("other")
                    }
                },
            );
            new_1.put(text("event"), event.clone());
            new_1.put(
                text("platform"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_gateway:_platform",
                    Args::new([platform.clone()]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_record_health`
fn record_health(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let event = locals.take("event");
        let exc = locals.take("exc");
        let fatal_code = locals.take("fatal_code");
        let error_class = if contains(
            world,
            &set(world, vec![text("connect_ok"), text("reconnect")]).await?,
            &event,
        )
        .await?
        {
            text("none")
        } else {
            call(
                world,
                "hermes_cli.observability.shared_metrics_gateway:connect_error_class",
                Args::default()
                    .with("exc", exc.clone())
                    .with("fatal_code", fatal_code.clone()),
            )
            .await?
        };
        call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_emit",
            Args::new([
                text("PLATFORM_HEALTH_MARK"),
                world
                    .look_up(
                        "hermes_cli.observability.shared_metrics_gateway:platform_health_fields",
                    )
                    .await?,
            ])
            .with("platform", platform.clone())
            .with("event", event.clone())
            .with("error_class", error_class.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_in_home`
fn in_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let fn_ = locals.take("fn");
        let args_ = locals.take("args");
        let kwargs = locals.take("kwargs");
        if home.is_none() {
            world
                .call(
                    &fn_,
                    "__call__",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
            return Ok(Val::None);
        }
        let reset_hermes_home_override = world
            .look_up("hermes_constants:reset_hermes_home_override")
            .await?;
        let set_hermes_home_override = world
            .look_up("hermes_constants:set_hermes_home_override")
            .await?;
        let token = world
            .call(
                &set_hermes_home_override,
                "__call__",
                Args::new([call(world, "builtins:str", Args::new([home.clone()])).await?]),
            )
            .await?;
        let done_1 = block(async {
            world
                .call(
                    &fn_,
                    "__call__",
                    Args::default()
                        .all(&args_, world)
                        .await?
                        .all_named(&kwargs, world)
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        block(async {
            world
                .call(
                    &reset_hermes_home_override,
                    "__call__",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        done_1?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_record_connect`
fn record_connect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let event = locals.take("event");
        let exc = locals.take("exc");
        let fatal_code = locals.take("fatal_code");
        let terminal = locals.take("terminal");
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let enabled = world
            .look_up("hermes_cli.observability.relay_shared_metrics:enabled")
            .await?;
        let key = Val::tuple([
            call(
                world,
                "builtins:str",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?,
            call(
                world,
                "builtins:str",
                Args::new([call(
                    world,
                    "builtins:getattr",
                    Args::new([platform.clone(), text("value"), platform.clone()]),
                )
                .await?]),
            )
            .await?,
        ]);
        let day = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world
                                    .look_up(
                                        "hermes_cli.observability.shared_metrics_gateway:datetime",
                                    )
                                    .await?,
                                "now",
                                Args::new([world
                                    .look_up("hermes_cli.observability.shared_metrics_gateway:UTC")
                                    .await?]),
                            )
                            .await?,
                        "date",
                        Args::default(),
                    )
                    .await?,
                "isoformat",
                Args::default(),
            )
            .await?;
        let mut counted = Val::None;
        if (!equal(world, &event, &text("connect_failed")).await?)
            || world.is_true(&terminal).await?
        {
            counted = Val::Bool(equal(world, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_gateway:_failing_connects").await?, "pop", Args::new([key.clone(), Val::None])).await?, &day).await?);
        } else if !(world
            .is_true(&world.call(&enabled, "__call__", Args::default()).await?)
            .await?)
        {
            return Ok(Val::None);
        } else {
            counted = Val::Bool(equal(world, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_gateway:_failing_connects").await?, "get", Args::new([key.clone()])).await?, &day).await?);
            let new_1 = day.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_failing_connects")
                    .await?,
                &key,
                new_1,
            )
            .await?;
        }
        if !(world.is_true(&counted).await?
            && (equal(world, &event, &text("connect_failed")).await?))
        {
            call(
                world,
                "hermes_cli.observability.shared_metrics_gateway:_record_health",
                Args::new([platform.clone(), event.clone()])
                    .with("exc", exc.clone())
                    .with("fatal_code", fatal_code.clone()),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:record_platform_connect`
fn record_platform_connect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let platform = locals.take("platform");
        let is_reconnect = locals.take("is_reconnect");
        let ok_ = locals.take("ok");
        let exc = locals.take("exc");
        let event = if world.is_true(&ok_).await? {
            if world.is_true(&is_reconnect).await? {
                text("reconnect")
            } else {
                text("connect_ok")
            }
        } else {
            text("connect_failed")
        };
        let fatal_code = if world.is_true(&ok_).await? || !exc.is_none() {
            Val::None
        } else {
            call(
                world,
                "builtins:getattr",
                Args::new([adapter.clone(), text("fatal_error_code"), Val::None]),
            )
            .await?
        };
        let terminal = {
            let first_3 = Val::Bool(!world.is_true(&ok_).await?);
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(exc.is_none());
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 =
                                call(world, "builtins:bool", Args::new([fatal_code.clone()]))
                                    .await?;
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    !(world
                                        .is_true(
                                            &call(
                                                world,
                                                "builtins:getattr",
                                                Args::new([
                                                    adapter.clone(),
                                                    text("fatal_error_retryable"),
                                                    Val::Bool(true),
                                                ]),
                                            )
                                            .await?,
                                        )
                                        .await?),
                                )
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        };
        call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_submit",
            Args::new([
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_record_connect")
                    .await?,
                platform.clone(),
                event.clone(),
            ])
            .with("exc", exc.clone())
            .with("fatal_code", fatal_code.clone())
            .with("terminal", terminal.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:record_platform_disconnect`
fn record_platform_disconnect(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let hermes_home = locals.take("hermes_home");
        let fatal_code = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("fatal_error_code"), Val::None]),
        )
        .await?;
        if contains(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics_gateway:_USER_CHOSEN_FATAL_CODES")
                .await?,
            &fatal_code,
        )
        .await?
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_submit",
            Args::new([
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_in_home")
                    .await?,
                hermes_home.clone(),
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_record_health")
                    .await?,
                adapter.clone(),
                text("disconnect"),
            ])
            .with("fatal_code", fatal_code.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:delivery_fields`
fn delivery_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let failure_class = locals.take("failure_class");
        let contract = world
            .look_up("hermes_cli.observability.shared_metrics_contract")
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("failure_class"),
                if contains(
                    world,
                    &world.get(&contract, "DELIVERY_FAILURE_CLASSES").await?,
                    &failure_class,
                )
                .await?
                {
                    failure_class.clone()
                } else {
                    text("other")
                },
            );
            new_1.put(
                text("outcome"),
                if equal(world, &failure_class, &text("none")).await? {
                    text("sent")
                } else {
                    text("failed")
                },
            );
            new_1.put(
                text("platform"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_gateway:_platform",
                    Args::new([platform.clone()]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_record_delivery`
fn record_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let result = locals.take("result");
        let exc = locals.take("exc");
        let chat_id = locals.take("chat_id");
        let failure_class =
            if exc.is_none() && world.is_true(&world.get(&result, "success").await?).await? {
                text("none")
            } else {
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_gateway:delivery_failure_class",
                    Args::new([result.clone(), exc.clone()]),
                )
                .await?
            };
        call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_emit",
            Args::new([
                text("PLATFORM_DELIVERY_MARK"),
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:delivery_fields")
                    .await?,
            ])
            .with(
                "platform",
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_gateway:_source_platform",
                    Args::new([adapter.clone(), chat_id.clone()]),
                )
                .await?,
            )
            .with("failure_class", failure_class.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_source_platform`
fn source_platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let platform = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("platform"), Val::None]),
        )
        .await?;
        if (!contains(
            world,
            &world
                .look_up("hermes_cli.observability.shared_metrics_gateway:_FRONTING_PLATFORMS")
                .await?,
            &call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = call(
                        world,
                        "builtins:getattr",
                        Args::new([platform.clone(), text("value"), platform.clone()]),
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
        )
        .await?)
            || (contains(world, &Val::tuple([Val::None, text("")]), &chat_id).await?)
        {
            return Ok(adapter.clone());
        }
        let resolve = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("_metrics_platform"), Val::None]),
        )
        .await?;
        let mut done_2 = block(async {
            return Ok(Flow::Return({
                let first_3 = if world
                    .is_true(&call(world, "builtins:callable", Args::new([resolve.clone()])).await?)
                    .await?
                {
                    world
                        .call(
                            &resolve,
                            "__call__",
                            Args::new([
                                call(world, "builtins:str", Args::new([chat_id.clone()])).await?
                            ]),
                        )
                        .await?
                } else {
                    Val::None
                };
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    adapter.clone()
                }
            }));
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(adapter.clone()));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_clock_key`
fn clock_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let chat_id = locals.take("chat_id");
        let value = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = call(
                    world,
                    "builtins:getattr",
                    Args::new([platform.clone(), text("value"), platform.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        Ok(
            if world.is_true(&value).await?
                && (!contains(world, &Val::tuple([Val::None, text("")]), &chat_id).await?)
            {
                Val::tuple([
                    value.clone(),
                    call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                ])
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:start_reply_clock`
fn start_reply_clock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let internal = locals.take("internal");
        let key = if world.is_true(&internal).await? {
            Val::None
        } else {
            call(
                world,
                "hermes_cli.observability.shared_metrics_gateway:_clock_key",
                Args::new([
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([source.clone(), text("platform"), Val::None]),
                    )
                    .await?,
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([source.clone(), text("chat_id"), Val::None]),
                    )
                    .await?,
                ]),
            )
            .await?
        };
        if key.is_none() {
            return Ok(Val::None);
        }
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let home = call(
            world,
            "builtins:str",
            Args::new([world
                .call(&get_hermes_home, "__call__", Args::default())
                .await?]),
        )
        .await?;
        let scope_1 = world
            .look_up("hermes_cli.observability.shared_metrics_gateway:_reply_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_reply_clocks")
                        .await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
            let new_3 = Val::tuple([
                call(world, "time:monotonic", Args::default()).await?,
                home.clone(),
            ]);
            put_item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_reply_clocks")
                    .await?,
                &key,
                new_3,
            )
            .await?;
            while ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_reply_clocks")
                        .await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_REPLY_CLOCK_MAX")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_gateway:_reply_clocks",
                            )
                            .await?,
                        "popitem",
                        Args::default().with("last", Val::Bool(false)),
                    )
                    .await?;
            }
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_chat_homes")
                        .await?,
                    "pop",
                    Args::new([key.clone(), Val::None]),
                )
                .await?;
            let new_4 = home.clone();
            put_item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_chat_homes")
                    .await?,
                &key,
                new_4,
            )
            .await?;
            while ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_chat_homes")
                        .await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_REPLY_CLOCK_MAX")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &world
                            .look_up("hermes_cli.observability.shared_metrics_gateway:_chat_homes")
                            .await?,
                        "popitem",
                        Args::default().with("last", Val::Bool(false)),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_chat_home`
fn chat_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let key = call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_clock_key",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([adapter.clone(), text("platform"), Val::None]),
                )
                .await?,
                chat_id.clone(),
            ]),
        )
        .await?;
        if key.is_none() {
            return Ok(Val::None);
        }
        let scope_1 = world
            .look_up("hermes_cli.observability.shared_metrics_gateway:_reply_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
if contains(world, &world.look_up("hermes_cli.observability.shared_metrics_gateway:_chat_homes").await?, &key).await? {
return Ok(Flow::Return(item(world, &world.look_up("hermes_cli.observability.shared_metrics_gateway:_chat_homes").await?, &key).await?));
}
if contains(world, &world.look_up("hermes_cli.observability.shared_metrics_gateway:_FRONTING_PLATFORMS").await?, &item(world, &key, &Val::Int(0)).await?).await? {
let fronted = list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_gateway:_chat_homes").await?, "items", Args::default()).await?).await?;
while let Some(thing_5) = each_4.next(world).await? {
let [part_6, part_7] = unpack(world, &thing_5).await?;
let k = part_6;
let home = part_7;
if !(equal(world, &item(world, &k, &Val::Int(1)).await?, &item(world, &key, &Val::Int(1)).await?).await?) { continue; }
all_3.push(home.clone());
}
all_3 });
return Ok(Flow::Return(if equal(world, &call(world, "builtins:len", Args::new([fronted.clone()])).await?, &Val::Int(1)).await? { item(world, &fronted, &Val::Int(0)).await? } else { Val::None }));
}
Ok(Flow::Next)
}).await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:stop_reply_clock`
fn stop_reply_clock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let result = locals.take("result");
        let key = call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_clock_key",
            Args::new([
                call(
                    world,
                    "builtins:getattr",
                    Args::new([adapter.clone(), text("platform"), Val::None]),
                )
                .await?,
                chat_id.clone(),
            ]),
        )
        .await?;
        if key.is_none()
            || (!result.is_none()
                && (!matches!(
                    call(
                        world,
                        "builtins:getattr",
                        Args::new([result.clone(), text("success"), Val::Bool(false)])
                    )
                    .await?,
                    Val::Bool(true)
                )))
        {
            return Ok(Val::None);
        }
        let mut started = Val::None;
        let mut started_key = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.observability.shared_metrics_gateway:_reply_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let [part_3, part_4] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.observability.shared_metrics_gateway:_reply_clocks",
                                )
                                .await?,
                            "pop",
                            Args::new([key.clone(), Val::None]),
                        )
                        .await?,
                    key.clone(),
                ]),
            )
            .await?;
            started = part_3;
            started_key = part_4;
            if started.is_none()
                && (contains(
                    world,
                    &world
                        .look_up(
                            "hermes_cli.observability.shared_metrics_gateway:_FRONTING_PLATFORMS",
                        )
                        .await?,
                    &item(world, &key, &Val::Int(0)).await?,
                )
                .await?)
            {
                let fronted = list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(
                        world,
                        &world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_gateway:_reply_clocks",
                            )
                            .await?,
                    )
                    .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let k = thing_7;
                        if !(equal(
                            world,
                            &item(world, &k, &Val::Int(1)).await?,
                            &item(world, &key, &Val::Int(1)).await?,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_5.push(k.clone());
                    }
                    all_5
                });
                started_key = if equal(
                    world,
                    &call(world, "builtins:len", Args::new([fronted.clone()])).await?,
                    &Val::Int(1),
                )
                .await?
                {
                    item(world, &fronted, &Val::Int(0)).await?
                } else {
                    key.clone()
                };
                started = if equal(
                    world,
                    &call(world, "builtins:len", Args::new([fronted.clone()])).await?,
                    &Val::Int(1),
                )
                .await?
                {
                    world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.observability.shared_metrics_gateway:_reply_clocks",
                                )
                                .await?,
                            "pop",
                            Args::new([started_key.clone()]),
                        )
                        .await?
                } else {
                    Val::None
                };
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        if !started.is_none()
            && (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &item(world, &started, &Val::Int(0)).await?,
                )
                .await?,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_REPLY_CLOCK_MAX_AGE")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            let platform = if !contains(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_FRONTING_PLATFORMS")
                    .await?,
                &item(world, &started_key, &Val::Int(0)).await?,
            )
            .await?
            {
                item(world, &started_key, &Val::Int(0)).await?
            } else {
                Val::None
            };
            call(
                world,
                "hermes_cli.observability.shared_metrics_gateway:_submit",
                Args::new([
                    world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_in_home")
                        .await?,
                    item(world, &started, &Val::Int(1)).await?,
                    world
                        .look_up(
                            "hermes_cli.observability.shared_metrics_gateway:_emit_reply_latency",
                        )
                        .await?,
                    adapter.clone(),
                    chat_id.clone(),
                    platform.clone(),
                    op(
                        world,
                        Op::Sub,
                        &call(world, "time:monotonic", Args::default()).await?,
                        &item(world, &started, &Val::Int(0)).await?,
                    )
                    .await?,
                ]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_emit_reply_latency`
fn emit_reply_latency(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let platform = locals.take("platform");
        let seconds = locals.take("seconds");
        call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_emit",
            Args::new([
                text("REPLY_LATENCY_MARK"),
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:reply_latency_fields")
                    .await?,
            ])
            .with("platform", {
                let first_1 = platform.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_gateway:_source_platform",
                        Args::new([adapter.clone(), chat_id.clone()]),
                    )
                    .await?
                }
            })
            .with("seconds", seconds.clone()),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:reply_latency_fields`
fn reply_latency_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let seconds = locals.take("seconds");
        let bucket = world
            .look_up("hermes_cli.observability.shared_metrics_contract:_bucket")
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("first_response_bucket"), world.call(&bucket, "__call__", Args::new([call(world, "builtins:max", Args::new([Val::Float(0.0), seconds.clone()])).await?, world.look_up("hermes_cli.observability.shared_metrics_gateway:_REPLY_THRESHOLDS").await?, text("gte_60s")])).await?);
            new_1.put(
                text("platform"),
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_gateway:_platform",
                    Args::new([platform.clone()]),
                )
                .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:cron_delivery_kind`
fn cron_delivery_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        if !(world
            .is_instance(&job, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(text("other"));
        }
        let deliver = world
            .call(&job, "get", Args::new([text("deliver")]))
            .await?;
        let parts = if world
            .is_instance(
                &deliver,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            deliver.clone()
        } else {
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = deliver.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "split",
                    Args::new([text(",")]),
                )
                .await?
        };
        let kinds = op(
            world,
            Op::Sub,
            &set(world, {
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(world, &parts).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let p = thing_4;
                    all_2.push(
                        item(
                            world,
                            &world
                                .call(
                                    &world
                                        .call(
                                            &world
                                                .call(
                                                    &call(
                                                        world,
                                                        "builtins:str",
                                                        Args::new([p.clone()]),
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
                                    "split",
                                    Args::new([text(":"), Val::Int(1)]),
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?,
                    );
                }
                all_2
            })
            .await?,
            &set(world, vec![text("")]).await?,
        )
        .await?;
        if !world.is_true(&kinds).await?
            || (ordered(
                world,
                &kinds,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_LOCAL_DELIVERY")
                    .await?,
                std::cmp::Ordering::is_le,
            )
            .await?)
        {
            return Ok(text("local"));
        }
        if world
            .is_true(
                &op(
                    world,
                    Op::And,
                    &kinds,
                    &set(world, vec![text("none"), text("off")]).await?,
                )
                .await?,
            )
            .await?
        {
            return Ok(text("none"));
        }
        Ok(
            if equal(world, &kinds, &set(world, vec![text("webhook")]).await?).await? {
                text("webhook")
            } else {
                text("platform")
            },
        )
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:note_cron_execution`
fn note_cron_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let execution_id = if world
            .is_instance(&job, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&job, "get", Args::new([text("execution_id")]))
                .await?
        } else {
            Val::None
        };
        if !world.is_true(&execution_id).await? {
            return Ok(Val::None);
        }
        let scope_1 = world
            .look_up("hermes_cli.observability.shared_metrics_gateway:_cron_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let new_3 = call(
                world,
                "hermes_cli.observability.shared_metrics_gateway:cron_delivery_kind",
                Args::new([job.clone()]),
            )
            .await?;
            put_item(
                world,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_cron_delivery")
                    .await?,
                &call(world, "builtins:str", Args::new([execution_id.clone()])).await?,
                new_3,
            )
            .await?;
            while ordered(
                world,
                &call(
                    world,
                    "builtins:len",
                    Args::new([world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_cron_delivery")
                        .await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_CRON_NOTES_MAX")
                    .await?,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                world
                    .call(
                        &world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_gateway:_cron_delivery",
                            )
                            .await?,
                        "popitem",
                        Args::default().with("last", Val::Bool(false)),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:note_cron_skipped`
fn note_cron_skipped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let execution_id = if world
            .is_instance(&job, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&job, "get", Args::new([text("execution_id")]))
                .await?
        } else {
            Val::None
        };
        if world.is_true(&execution_id).await? {
            let scope_1 = world
                .look_up("hermes_cli.observability.shared_metrics_gateway:_cron_lock")
                .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                if ordered(
                    world,
                    &call(
                        world,
                        "builtins:len",
                        Args::new([world
                            .look_up(
                                "hermes_cli.observability.shared_metrics_gateway:_cron_skipped",
                            )
                            .await?]),
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_CRON_NOTES_MAX")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?
                {
                    world
                        .call(
                            &world
                                .look_up(
                                    "hermes_cli.observability.shared_metrics_gateway:_cron_skipped",
                                )
                                .await?,
                            "add",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([execution_id.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                }
                Ok(Flow::Next)
            })
            .await;
            leave(world, &scope_1, done_2).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:_iso_seconds`
fn iso_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let start = locals.take("start");
        let end = locals.take("end");
        let mut done_1 = block(async {
return Ok(Flow::Return(call(world, "builtins:max", Args::new([Val::Float(0.0), world.call(&op(world, Op::Sub, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_gateway:datetime").await?, "fromisoformat", Args::new([call(world, "builtins:str", Args::new([end.clone()])).await?])).await?, &world.call(&world.look_up("hermes_cli.observability.shared_metrics_gateway:datetime").await?, "fromisoformat", Args::new([call(world, "builtins:str", Args::new([start.clone()])).await?])).await?).await?, "total_seconds", Args::default()).await?])).await?));
}).await;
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
                    return Ok(Flow::Return(Val::Float(0.0)));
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

/// `hermes_cli.observability.shared_metrics_gateway:cron_run_fields`
fn cron_run_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let outcome = locals.take("outcome");
        let delivery_kind = locals.take("delivery_kind");
        let seconds = locals.take("seconds");
        let contract = world
            .look_up("hermes_cli.observability.shared_metrics_contract")
            .await?;
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("delivery_kind"),
                if contains(
                    world,
                    &world.get(&contract, "CRON_DELIVERY_KINDS").await?,
                    &delivery_kind,
                )
                .await?
                {
                    delivery_kind.clone()
                } else {
                    text("other")
                },
            );
            new_1.put(
                text("duration_bucket"),
                world
                    .call(
                        &contract,
                        "duration_bucket",
                        Args::new([call(
                            world,
                            "builtins:int",
                            Args::new([op(world, Op::Mul, &seconds, &Val::Int(1000)).await?]),
                        )
                        .await?]),
                    )
                    .await?,
            );
            new_1.put(
                text("outcome"),
                if contains(
                    world,
                    &world.get(&contract, "CRON_RUN_OUTCOMES").await?,
                    &outcome,
                )
                .await?
                {
                    outcome.clone()
                } else {
                    text("failed")
                },
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:record_cron_finish`
fn record_cron_finish(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let record = locals.take("record");
        let delivery_outcome = locals.take("delivery_outcome");
        if !(world
            .is_instance(&record, &world.name("builtins:dict")?)
            .await?)
            || !(world
                .is_true(&world.call(&record, "get", Args::new([text("id")])).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let execution_id = call(
            world,
            "builtins:str",
            Args::new([item(world, &record, &text("id")).await?]),
        )
        .await?;
        let mut delivery_kind = Val::None;
        let mut gated = Val::None;
        let scope_1 = world
            .look_up("hermes_cli.observability.shared_metrics_gateway:_cron_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            delivery_kind = world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_cron_delivery")
                        .await?,
                    "pop",
                    Args::new([execution_id.clone(), text("other")]),
                )
                .await?;
            gated = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_cron_skipped")
                        .await?,
                    &execution_id,
                )
                .await?,
            );
            world
                .call(
                    &world
                        .look_up("hermes_cli.observability.shared_metrics_gateway:_cron_skipped")
                        .await?,
                    "discard",
                    Args::new([execution_id.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        let started = world
            .call(&record, "get", Args::new([text("started_at")]))
            .await?;
        let success = Val::Bool(
            equal(
                world,
                &world
                    .call(&record, "get", Args::new([text("status")]))
                    .await?,
                &text("completed"),
            )
            .await?,
        );
        let mut outcome = Val::None;
        if equal(
            world,
            &world
                .call(&record, "get", Args::new([text("status")]))
                .await?,
            &text("cancelled"),
        )
        .await?
        {
            outcome = text("cancelled");
        } else if world.is_true(&gated).await?
            || (!world.is_true(&started).await?
                && !world.is_true(&success).await?
                && delivery_outcome.is_none())
        {
            outcome = text("skipped");
        } else {
            outcome = if world.is_true(&success).await? {
                text("success")
            } else {
                text("failed")
            };
        }
        call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_submit",
            Args::new([
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_emit")
                    .await?,
                text("CRON_RUN_MARK"),
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:cron_run_fields")
                    .await?,
            ])
            .with("outcome", outcome.clone())
            .with("delivery_kind", delivery_kind.clone())
            .with(
                "seconds",
                if world.is_true(&started).await? {
                    call(
                        world,
                        "hermes_cli.observability.shared_metrics_gateway:_iso_seconds",
                        Args::new([
                            started.clone(),
                            world
                                .call(&record, "get", Args::new([text("finished_at")]))
                                .await?,
                        ]),
                    )
                    .await?
                } else {
                    Val::Float(0.0)
                },
            ),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.observability.shared_metrics_gateway:record_cron_missed`
fn record_cron_missed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        call(
            world,
            "hermes_cli.observability.shared_metrics_gateway:_submit",
            Args::new([
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:_emit")
                    .await?,
                text("CRON_RUN_MARK"),
                world
                    .look_up("hermes_cli.observability.shared_metrics_gateway:cron_run_fields")
                    .await?,
            ])
            .with("outcome", text("missed"))
            .with(
                "delivery_kind",
                call(
                    world,
                    "hermes_cli.observability.shared_metrics_gateway:cron_delivery_kind",
                    Args::new([job.clone()]),
                )
                .await?,
            )
            .with("seconds", Val::Float(0.0)),
        )
        .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_submit",
        submit
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_guarded",
        guarded
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:drain",
        drain
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:drain.<locals>.<lambda>",
        drain_lambda
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_emit",
        emit
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_platform",
        platform
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_status_code",
        status_code
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_code_class",
        code_class
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_exception_class",
        exception_class
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:connect_error_class",
        connect_error_class
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:delivery_failure_class",
        delivery_failure_class
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:platform_health_fields",
        platform_health_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_record_health",
        record_health
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_in_home",
        in_home
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_record_connect",
        record_connect
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:record_platform_connect",
        record_platform_connect
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:record_platform_disconnect",
        record_platform_disconnect
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:delivery_fields",
        delivery_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_record_delivery",
        record_delivery
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_source_platform",
        source_platform
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_clock_key",
        clock_key
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:start_reply_clock",
        start_reply_clock
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_chat_home",
        chat_home
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:stop_reply_clock",
        stop_reply_clock
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_emit_reply_latency",
        emit_reply_latency
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:reply_latency_fields",
        reply_latency_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:cron_delivery_kind",
        cron_delivery_kind
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:note_cron_execution",
        note_cron_execution
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:note_cron_skipped",
        note_cron_skipped
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:_iso_seconds",
        iso_seconds
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:cron_run_fields",
        cron_run_fields
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:record_cron_finish",
        record_cron_finish
    ),
    code!(
        "hermes_cli.observability.shared_metrics_gateway:record_cron_missed",
        record_cron_missed
    ),
];
