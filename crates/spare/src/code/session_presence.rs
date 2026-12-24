//! `gateway.session_presence` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_presence:ClientPresence.__init__`
fn client_presence_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .set(
                &this,
                "_lock",
                call(world, "threading:Lock", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "connection_id",
                world
                    .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
                    .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_records",
                call(
                    world,
                    "gateway.session_presence:OrderedDict",
                    Args::default(),
                )
                .await?,
            )
            .await?;
        world.set(&this, "_client_seen", Val::None).await?;
        world.set(&this, "_client_report", Val::None).await?;
        world.set(&this, "_last_reported_at", Val::None).await?;
        world.set(&this, "_last_away_at", Val::None).await?;
        Ok(Val::None)
    })
}

/// `gateway.session_presence:ClientPresence.seen`
fn client_presence_seen(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile_id = locals.take("profile_id");
        let session_id = locals.take("session_id");
        let at = locals.take("at");
        let key = Val::tuple([profile_id.clone(), session_id.clone()]);
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if (!world.get(&this, "_last_away_at").await?.is_none())
                && (ordered(
                    world,
                    &at,
                    &world.get(&this, "_last_away_at").await?,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                world
                    .call(
                        &world.look_up("gateway.session_presence:_log").await?,
                        "debug",
                        Args::new([
                            text("client.activity stale seen ignored at=%.3f last_away=%.3f"),
                            at.clone(),
                            world.get(&this, "_last_away_at").await?,
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let record = world
                .call(
                    &world.get(&this, "_records").await?,
                    "get",
                    Args::new([key.clone()]),
                )
                .await?;
            if record.is_none()
                || (ordered(
                    world,
                    &at,
                    &world.get(&record, "last_input").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                world
                    .call(
                        &this,
                        "_keep",
                        Args::new([
                            key.clone(),
                            call(
                                world,
                                "gateway.session_presence:_Record",
                                Args::new([at.clone(), text("input")]),
                            )
                            .await?,
                        ]),
                    )
                    .await?;
            }
            if (world.get(&this, "_client_seen").await?.is_none())
                || (ordered(
                    world,
                    &at,
                    &world.get(&this, "_client_seen.last_input").await?,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                world
                    .set(
                        &this,
                        "_client_seen",
                        call(
                            world,
                            "gateway.session_presence:_Record",
                            Args::new([at.clone(), text("input")]),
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
        Ok(Val::None)
    })
}

/// `gateway.session_presence:ClientPresence.reported`
fn client_presence_reported(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_ids = locals.take("session_ids");
        let at = locals.take("at");
        let basis = locals.take("basis");
        let can_alert = locals.take("can_alert");
        let connection_active = locals.take("connection_active");
        let reported_at = locals.take("reported_at");
        let away = locals.take("away");
        if world.is_true(&away).await? {
            world
                .call(
                    &this,
                    "clear",
                    Args::default().with("reported_at", reported_at.clone()),
                )
                .await?;
            return Ok(Val::None);
        }
        let listed = call(world, "builtins:set", Args::new([session_ids.clone()])).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !reported_at.is_none()
                && (!world.get(&this, "_last_reported_at").await?.is_none())
                && (ordered(
                    world,
                    &reported_at,
                    &world.get(&this, "_last_reported_at").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                world
                    .call(
                        &world.look_up("gateway.session_presence:_log").await?,
                        "debug",
                        Args::new([
                            text("client.activity stale report ignored reported_at=%.3f last=%.3f"),
                            reported_at.clone(),
                            world.get(&this, "_last_reported_at").await?,
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            if !reported_at.is_none() {
                world
                    .set(&this, "_last_reported_at", reported_at.clone())
                    .await?;
            }
            let mut key = Val::None;
            let mut each_3 = Each::of(
                world,
                &list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &world.get(&this, "_records").await?).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let k = thing_7;
                        if !((is_same(
                            &item(world, &k, &Val::Int(0)).await?,
                            &world.look_up("gateway.session_presence:_REPORTED").await?,
                        )) && (!contains(
                            world,
                            &listed,
                            &item(world, &k, &Val::Int(1)).await?,
                        )
                        .await?))
                        {
                            continue;
                        }
                        all_5.push(k.clone());
                    }
                    all_5
                }),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                key = thing_4;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_presence:_is_stale",
                            Args::new([
                                item(world, &world.get(&this, "_records").await?, &key).await?,
                                reported_at.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    remove_item(world, &world.get(&this, "_records").await?, &key).await?;
                }
            }
            let mut each_8 = Each::of(world, &session_ids).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                let session_id = thing_9;
                key = Val::tuple([
                    world.look_up("gateway.session_presence:_REPORTED").await?,
                    session_id.clone(),
                ]);
                if !(world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_presence:_is_stale",
                            Args::new([
                                world
                                    .call(
                                        &world.get(&this, "_records").await?,
                                        "get",
                                        Args::new([key.clone()]),
                                    )
                                    .await?,
                                reported_at.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    world
                        .call(
                            &this,
                            "_keep",
                            Args::new([
                                key.clone(),
                                call(
                                    world,
                                    "gateway.session_presence:_Record",
                                    Args::new([at.clone(), basis.clone(), can_alert.clone()])
                                        .with("reported_at", reported_at.clone()),
                                )
                                .await?,
                            ]),
                        )
                        .await?;
                }
            }
            let action = world
                .call(
                    &this,
                    "_apply_client_report",
                    Args::new([
                        session_ids.clone(),
                        at.clone(),
                        basis.clone(),
                        can_alert.clone(),
                        connection_active.clone(),
                        reported_at.clone(),
                    ]),
                )
                .await?;
            world
                .call(
                    &world.look_up("gateway.session_presence:_log").await?,
                    "debug",
                    Args::new([
                        text("client.activity %s sessions=%d basis=%s can_alert=%s reported_at=%s"),
                        action.clone(),
                        call(world, "builtins:len", Args::new([session_ids.clone()])).await?,
                        basis.clone(),
                        can_alert.clone(),
                        reported_at.clone(),
                    ]),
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

/// `gateway.session_presence:ClientPresence.clear`
fn client_presence_clear(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let reported_at = locals.take("reported_at");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if reported_at.is_none() {
                world
                    .call(
                        &world.get(&this, "_records").await?,
                        "clear",
                        Args::default(),
                    )
                    .await?;
                world.set(&this, "_client_report", Val::None).await?;
                world.set(&this, "_client_seen", Val::None).await?;
                world.set(&this, "_last_reported_at", Val::None).await?;
                world.set(&this, "_last_away_at", Val::None).await?;
                world
                    .call(
                        &world.look_up("gateway.session_presence:_log").await?,
                        "debug",
                        Args::new([text("client.activity cleared (unbounded)")]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            if (!world.get(&this, "_last_reported_at").await?.is_none())
                && (ordered(
                    world,
                    &reported_at,
                    &world.get(&this, "_last_reported_at").await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                world
                    .call(
                        &world.look_up("gateway.session_presence:_log").await?,
                        "debug",
                        Args::new([
                            text("client.activity stale away ignored reported_at=%.3f last=%.3f"),
                            reported_at.clone(),
                            world.get(&this, "_last_reported_at").await?,
                        ]),
                    )
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            world
                .set(&this, "_last_reported_at", reported_at.clone())
                .await?;
            if (world.get(&this, "_last_away_at").await?.is_none())
                || (ordered(
                    world,
                    &reported_at,
                    &world.get(&this, "_last_away_at").await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?)
            {
                world
                    .set(&this, "_last_away_at", reported_at.clone())
                    .await?;
            }
            let mut each_3 = Each::of(
                world,
                &list({
                    let mut all_5 = Vec::new();
                    let mut each_6 = Each::of(world, &world.get(&this, "_records").await?).await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let k = thing_7;
                        if !((is_same(
                            &item(world, &k, &Val::Int(0)).await?,
                            &world.look_up("gateway.session_presence:_REPORTED").await?,
                        )) || (ordered(
                            world,
                            &world
                                .get(
                                    &item(world, &world.get(&this, "_records").await?, &k).await?,
                                    "last_input",
                                )
                                .await?,
                            &reported_at,
                            std::cmp::Ordering::is_le,
                        )
                        .await?))
                        {
                            continue;
                        }
                        all_5.push(k.clone());
                    }
                    all_5
                }),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let key = thing_4;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_presence:_is_stale",
                            Args::new([
                                item(world, &world.get(&this, "_records").await?, &key).await?,
                                reported_at.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    remove_item(world, &world.get(&this, "_records").await?, &key).await?;
                }
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_presence:_is_stale",
                        Args::new([
                            world.get(&this, "_client_report").await?,
                            reported_at.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                world.set(&this, "_client_report", Val::None).await?;
            }
            if (!world.get(&this, "_client_seen").await?.is_none())
                && (ordered(
                    world,
                    &world.get(&this, "_client_seen.last_input").await?,
                    &reported_at,
                    std::cmp::Ordering::is_le,
                )
                .await?)
            {
                world.set(&this, "_client_seen", Val::None).await?;
            }
            world
                .call(
                    &world.look_up("gateway.session_presence:_log").await?,
                    "debug",
                    Args::new([
                        text("client.activity cleared away reported_at=%.3f kept_seen=%s"),
                        reported_at.clone(),
                        Val::Bool(!world.get(&this, "_client_seen").await?.is_none()),
                    ]),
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

/// `gateway.session_presence:ClientPresence.forget_report`
fn client_presence_forget_report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let session_id = locals.take("session_id");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(
                    &world.get(&this, "_records").await?,
                    "pop",
                    Args::new([
                        Val::tuple([
                            world.look_up("gateway.session_presence:_REPORTED").await?,
                            session_id.clone(),
                        ]),
                        Val::None,
                    ]),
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

/// `gateway.session_presence:ClientPresence.read`
fn client_presence_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile_id = locals.take("profile_id");
        let session_id = locals.take("session_id");
        let now = locals.take("now");
        let reported = locals.take("reported");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let seen = world
                .call(
                    &world.get(&this, "_records").await?,
                    "get",
                    Args::new([Val::tuple([profile_id.clone(), session_id.clone()])]),
                )
                .await?;
            let report = if world.is_true(&reported).await? {
                world
                    .call(
                        &world.get(&this, "_records").await?,
                        "get",
                        Args::new([Val::tuple([
                            world.look_up("gateway.session_presence:_REPORTED").await?,
                            session_id.clone(),
                        ])]),
                    )
                    .await?
            } else {
                Val::None
            };
            return Ok(Flow::Return(
                call(
                    world,
                    "gateway.session_presence:_read_pair",
                    Args::new([seen.clone(), report.clone(), now.clone()]),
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

/// `gateway.session_presence:ClientPresence.read_client`
fn client_presence_read_client(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let now = locals.take("now");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "gateway.session_presence:_read_pair",
                    Args::new([
                        world.get(&this, "_client_seen").await?,
                        world.get(&this, "_client_report").await?,
                        now.clone(),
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

/// `gateway.session_presence:report`
fn report(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transport = locals.take("transport");
        let params = locals.take("params");
        let mut now = locals.take("now");
        let presence = call(
            world,
            "builtins:getattr",
            Args::new([transport.clone(), text("client_presence"), Val::None]),
        )
        .await?;
        if presence.is_none() {
            return Ok(Val::None);
        }
        let mut problem = Val::None;
        if world
            .is_true(&{
                problem = call(
                    world,
                    "gateway.session_presence:activity_problem",
                    Args::new([params.clone()]),
                )
                .await?;
                problem.clone()
            })
            .await?
        {
            world
                .call(
                    &world.look_up("gateway.session_presence:_log").await?,
                    "debug",
                    Args::new([text("client.activity refused: %s"), problem.clone()]),
                )
                .await?;
            return Ok(problem.clone());
        }
        if now.is_none() {
            now = world
                .call(
                    &world
                        .look_up("gateway.session_presence:_RECEIVED_AT")
                        .await?,
                    "get",
                    Args::default(),
                )
                .await?;
        }
        let receipt = if now.is_none() {
            call(world, "time:monotonic", Args::default()).await?
        } else {
            now.clone()
        };
        if world
            .is_true(
                &world
                    .call(&params, "get", Args::new([text("away"), Val::Bool(false)]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &presence,
                    "clear",
                    Args::default().with("reported_at", receipt.clone()),
                )
                .await?;
            return Ok(Val::None);
        }
        let raw_can_alert = world
            .call(&params, "get", Args::new([text("can_alert")]))
            .await?;
        let has_can_alert = Val::Bool(!raw_can_alert.is_none());
        let can_alert = if world.is_true(&has_can_alert).await? {
            raw_can_alert.clone()
        } else {
            Val::Bool(true)
        };
        let connection_active = if world.is_true(&has_can_alert).await? {
            raw_can_alert.clone()
        } else {
            Val::None
        };
        world
            .call(
                &presence,
                "reported",
                Args::new([
                    item(world, &params, &text("sessions")).await?,
                    op(
                        world,
                        Op::Sub,
                        &receipt,
                        &item(world, &params, &text("idle_seconds")).await?,
                    )
                    .await?,
                    item(world, &params, &text("basis")).await?,
                    can_alert.clone(),
                ])
                .with("connection_active", connection_active.clone())
                .with("reported_at", receipt.clone()),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_presence:_attached_elsewhere`
fn attached_elsewhere(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let transport = locals.take("transport");
        let session_id = locals.take("session_id");
        let all_authorities = world
            .look_up("gateway.session_authorities:all_authorities")
            .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &all_authorities,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([authority.clone(), text("runner"), Val::None]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let other = thing_4;
                if !(!is_same(&other, &authority)) {
                    continue;
                }
                if (world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_presence:_attached",
                            Args::new([other.clone(), transport.clone(), session_id.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `gateway.session_presence:detached`
fn detached(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let transport = locals.take("transport");
        let session_id = locals.take("session_id");
        let presence = call(
            world,
            "builtins:getattr",
            Args::new([transport.clone(), text("client_presence"), Val::None]),
        )
        .await?;
        if !presence.is_none()
            && !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_presence:_attached",
                        Args::new([authority.clone(), transport.clone(), session_id.clone()]),
                    )
                    .await?,
                )
                .await?
                || world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_presence:_attached_elsewhere",
                            Args::new([authority.clone(), transport.clone(), session_id.clone()]),
                        )
                        .await?,
                    )
                    .await?)
        {
            world
                .call(&presence, "forget_report", Args::new([session_id.clone()]))
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_presence:_connection_id`
fn connection_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let transport = locals.take("transport");
        let transport_id = locals.take("transport_id");
        let cid = call(
            world,
            "builtins:getattr",
            Args::new([transport.clone(), text("connection_id"), Val::None]),
        )
        .await?;
        if world
            .is_instance(&cid, &world.name("builtins:str")?)
            .await?
            && world.is_true(&cid).await?
        {
            return Ok(cid.clone());
        }
        let presence = call(
            world,
            "builtins:getattr",
            Args::new([transport.clone(), text("client_presence"), Val::None]),
        )
        .await?;
        let pcid = call(
            world,
            "builtins:getattr",
            Args::new([presence.clone(), text("connection_id"), Val::None]),
        )
        .await?;
        if world
            .is_instance(&pcid, &world.name("builtins:str")?)
            .await?
            && world.is_true(&pcid).await?
        {
            return Ok(pcid.clone());
        }
        if world
            .is_instance(&transport_id, &world.name("builtins:str")?)
            .await?
            && world.is_true(&transport_id).await?
        {
            return Ok(transport_id.clone());
        }
        let fallback = world
            .get(&call(world, "uuid:uuid4", Args::default()).await?, "hex")
            .await?;
        let mut done_1 = block(async {
            world
                .set(&transport, "connection_id", fallback.clone())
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
                    world.name("builtins:AttributeError")?,
                    world.name("builtins:TypeError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(fallback.clone())
    })
}

/// `gateway.session_presence:viewers`
fn viewers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        if world
            .is_true(
                &call(
                    world,
                    "gateway.session_presence:_is_retired",
                    Args::new([authority.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(list(vec![]));
        }
        let live = world
            .call(
                &world.get(&authority, "sessions").await?,
                "get",
                Args::new([session_id.clone()]),
            )
            .await?;
        if live.is_none() {
            return Ok(list(vec![]));
        }
        let now = call(world, "time:monotonic", Args::default()).await?;
        let entries = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&live, "subscribers").await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let actor = thing_2;
            let transport = world
                .call(
                    &world.get(&authority, "events").await?,
                    "get",
                    Args::new([world.get(&actor, "transport_id").await?]),
                )
                .await?;
            if transport.is_none()
                || world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_presence:_is_closed",
                            Args::new([transport.clone()]),
                        )
                        .await?,
                    )
                    .await?
            {
                continue;
            }
            let presence = call(
                world,
                "builtins:getattr",
                Args::new([transport.clone(), text("client_presence"), Val::None]),
            )
            .await?;
            let seen_here = if presence.is_none() {
                Val::None
            } else {
                world
                    .call(
                        &presence,
                        "read",
                        Args::new([
                            world.get(&authority, "profile_id").await?,
                            session_id.clone(),
                            now.clone(),
                        ])
                        .with(
                            "reported",
                            Val::Bool(
                                !(world
                                    .is_true(
                                        &call(
                                            world,
                                            "gateway.session_presence:_attached_elsewhere",
                                            Args::new([
                                                authority.clone(),
                                                transport.clone(),
                                                session_id.clone(),
                                            ]),
                                        )
                                        .await?,
                                    )
                                    .await?),
                            ),
                        ),
                    )
                    .await?
            };
            world
                .call(
                    &entries,
                    "append",
                    Args::new([call(
                        world,
                        "gateway.session_presence:_client_entry",
                        Args::new([transport.clone(), seen_here.clone()])
                            .with("transport_id", world.get(&actor, "transport_id").await?),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(entries.clone())
    })
}

/// `gateway.session_presence:active_clients`
fn active_clients(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let all_authorities = world
            .look_up("gateway.session_authorities:all_authorities")
            .await?;
        let authorities = {
            let first_1 = world
                .call(
                    &all_authorities,
                    "__call__",
                    Args::new([call(
                        world,
                        "builtins:getattr",
                        Args::new([authority.clone(), text("runner"), Val::None]),
                    )
                    .await?]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::tuple([authority.clone()])
            }
        };
        let now = call(world, "time:monotonic", Args::default()).await?;
        let seen_transports = call(world, "builtins:set", Args::default()).await?;
        let entries = list(vec![]);
        let mut transport_id = Val::None;
        let mut transport = Val::None;
        let mut tid = Val::None;
        let mut presence = Val::None;
        let mut seen_here = Val::None;
        let mut each_2 = Each::of(world, &authorities).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let auth = thing_3;
            if world
                .is_true(
                    &call(
                        world,
                        "gateway.session_presence:_is_retired",
                        Args::new([auth.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                continue;
            }
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &{
                                let first_8 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([auth.clone(), text("events"), Val::None]),
                                )
                                .await?;
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    NewDict::default().done()
                                }
                            },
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
                transport_id = part_6;
                transport = part_7;
                if transport.is_none()
                    || world
                        .is_true(
                            &call(
                                world,
                                "gateway.session_presence:_is_closed",
                                Args::new([transport.clone()]),
                            )
                            .await?,
                        )
                        .await?
                {
                    continue;
                }
                tid = call(world, "builtins:id", Args::new([transport.clone()])).await?;
                if contains(world, &seen_transports, &tid).await? {
                    continue;
                }
                world
                    .call(&seen_transports, "add", Args::new([tid.clone()]))
                    .await?;
                presence = call(
                    world,
                    "builtins:getattr",
                    Args::new([transport.clone(), text("client_presence"), Val::None]),
                )
                .await?;
                seen_here = if presence.is_none() {
                    Val::None
                } else {
                    world
                        .call(&presence, "read_client", Args::new([now.clone()]))
                        .await?
                };
                world
                    .call(
                        &entries,
                        "append",
                        Args::new([call(
                            world,
                            "gateway.session_presence:_client_entry",
                            Args::new([transport.clone(), seen_here.clone()])
                                .with("transport_id", transport_id.clone()),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        Ok(entries.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_presence:ClientPresence.__init__",
        client_presence_init
    ),
    code!(
        "gateway.session_presence:ClientPresence.seen",
        client_presence_seen
    ),
    code!(
        "gateway.session_presence:ClientPresence.reported",
        client_presence_reported
    ),
    code!(
        "gateway.session_presence:ClientPresence.clear",
        client_presence_clear
    ),
    code!(
        "gateway.session_presence:ClientPresence.forget_report",
        client_presence_forget_report
    ),
    code!(
        "gateway.session_presence:ClientPresence.read",
        client_presence_read
    ),
    code!(
        "gateway.session_presence:ClientPresence.read_client",
        client_presence_read_client
    ),
    code!("gateway.session_presence:report", report),
    code!(
        "gateway.session_presence:_attached_elsewhere",
        attached_elsewhere
    ),
    code!("gateway.session_presence:detached", detached),
    code!("gateway.session_presence:_connection_id", connection_id),
    code!("gateway.session_presence:viewers", viewers),
    code!("gateway.session_presence:active_clients", active_clients),
];
