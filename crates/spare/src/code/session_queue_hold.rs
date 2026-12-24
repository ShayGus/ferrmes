//! `gateway.session_queue_hold` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_queue_hold:next_queued`
fn next_queued(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pending = locals.take("pending");
        call(
            world,
            "builtins:min",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &pending).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let row = thing_3;
                    if !(equal(
                        world,
                        &item(world, &row, &text("status")).await?,
                        &text("queued"),
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_1.push(row.clone());
                }
                all_1
            })])
            .with(
                "key",
                world
                    .look_up("gateway.session_queue_hold:queue_order")
                    .await?,
            )
            .with("default", Val::None),
        )
        .await
    })
}

/// `gateway.session_queue_hold:queue_order`
fn queue_order(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        let queued = Val::Bool(
            equal(
                world,
                &item(world, &row, &text("status")).await?,
                &text("queued"),
            )
            .await?,
        );
        Ok(Val::tuple([
            queued.clone(),
            {
                let first_1 = queued.clone();
                if world.is_true(&first_1).await? {
                    Val::Bool(
                        !equal(
                            world,
                            &world.call(&row, "get", Args::new([text("intent")])).await?,
                            &text("redirect"),
                        )
                        .await?,
                    )
                } else {
                    first_1
                }
            },
            world
                .call(&row, "get", Args::new([text("seq"), Val::Int(0)]))
                .await?,
        ]))
    })
}

/// `gateway.session_queue_hold:hold`
fn hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let generation = locals.take("generation");
        let live = item(
            world,
            &world.get(&authority, "sessions").await?,
            &world.get(&ref_, "session_id").await?,
        )
        .await?;
        let queued = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&authority, "_pending_rows", Args::new([ref_.clone()]))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let row_2 = thing_3;
                if !((equal(
                    world,
                    &item(world, &row_2, &text("status")).await?,
                    &text("queued"),
                )
                .await?)
                    || ((equal(
                        world,
                        &item(world, &row_2, &text("status")).await?,
                        &text("started"),
                    )
                    .await?)
                        && (ordered(
                            world,
                            &{
                                let first_4 = item(world, &row_2, &text("generation")).await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    Val::Int(0)
                                }
                            },
                            &generation,
                            std::cmp::Ordering::is_gt,
                        )
                        .await?)))
                {
                    continue;
                }
                new_1.put(
                    item(world, &row_2, &text("admission_id")).await?,
                    item(world, &row_2, &text("request_id")).await?,
                );
            }
            new_1.done()
        };
        let transfers = world
            .call(
                &world.get(&authority, "steer_transfers").await?,
                "get",
                Args::new([world.get(&ref_, "session_id").await?]),
            )
            .await?;
        if world.is_true(&transfers).await?
            && (equal(
                world,
                &item(world, &transfers, &Val::Int(0)).await?,
                &generation,
            )
            .await?)
        {
            let authority_persistence = world
                .look_up("gateway.session_persistence:authority_persistence")
                .await?;
            let admissions = world
                .get(
                    &world
                        .call(
                            &authority_persistence,
                            "__call__",
                            Args::new([authority.clone()]),
                        )
                        .await?,
                    "admissions",
                )
                .await?;
            let mut each_5 = Each::of(world, &item(world, &transfers, &Val::Int(1)).await?).await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let admission_id = thing_6;
                let row = world
                    .call(
                        &admissions,
                        "get",
                        Args::default().with("admission_id", admission_id.clone()),
                    )
                    .await?;
                if !row.is_none() {
                    put_item(
                        world,
                        &queued,
                        &admission_id,
                        world.get(&row, "request_id").await?,
                    )
                    .await?;
                }
            }
        }
        if !world.is_true(&queued).await? {
            return Ok(queued.clone());
        }
        world
            .call(
                &world.get(&live, "held_requests").await?,
                "update",
                Args::new([world.call(&queued, "values", Args::default()).await?]),
            )
            .await?;
        let own_7 = live.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_7, "hold_stops").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_7, "hold_stops", new).await?;
        world
            .call(&authority, "_publish_pending", Args::new([ref_.clone()]))
            .await?;
        Ok(queued.clone())
    })
}

/// `gateway.session_queue_hold:store_hold`
fn store_hold(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let ref_ = locals.shared("ref");
        let queued = locals.shared("queued");
        let authority_persistence = world
            .look_up("gateway.session_persistence:authority_persistence")
            .await?;
        let tracked_write = world
            .look_up("gateway.session_runtime_workers:tracked_write")
            .await?;
        let store_failures = world
            .look_up("persistence.core.errors:STORE_FAILURES")
            .await?;
        let authorityrefusal = world
            .look_up("persistence.core.errors:AuthorityRefusal")
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                item(
                    world,
                    &world.get(&authority.get(), "sessions").await?,
                    &world.get(&ref_.get(), "session_id").await?,
                )
                .await?,
                world
                    .get(
                        &world
                            .call(
                                &authority_persistence,
                                "__call__",
                                Args::new([authority.get()]),
                            )
                            .await?,
                        "admissions",
                    )
                    .await?,
            ]),
        )
        .await?;
        let live = part_1;
        let admissions = Shared::of(part_2);
        let pending = Shared::of({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&live, "hold_successors").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let new = part_6;
                let [part_8, part_9] = unpack(world, &part_7).await?;
                let old = part_8;
                let principal = part_9;
                if !(contains(world, &world.get(&live, "held_requests").await?, &old).await?) {
                    continue;
                }
                new_3.put(new.clone(), principal.clone());
            }
            new_3.done()
        });
        let held = Shared::of(
            call(
                world,
                "builtins:frozenset",
                Args::new([world.get(&live, "held_requests").await?]),
            )
            .await?,
        );
        let write = world.closure(
            "gateway.session_queue_hold:store_hold.<locals>.write",
            &[],
            store_hold_write,
            vec![],
            &[
                ("admissions", &admissions),
                ("authority", &authority),
                ("held", &held),
                ("pending", &pending),
                ("queued", &queued),
                ("ref", &ref_),
            ],
        );
        let mut done_10 = block(async {
            world
                .wait(
                    world
                        .call(
                            &tracked_write,
                            "__call__",
                            Args::new([authority.get(), write.clone()])
                                .with("ordered", Val::Bool(true)),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_11) = &done_10 {
            let error_11 = error_11.clone();
            if takes(
                world,
                &error_11,
                &Val::tuple({
                    let mut all_12 = Vec::new();
                    all_12.push(authorityrefusal.clone());
                    all_12.extend(world.items(&store_failures).await?);
                    all_12
                }),
            )
            .await?
            {
                done_10 = block(async {
let logging = world.look_up("logging").await?;
world.call(&world.call(&logging, "getLogger", Args::new([text("gateway.session_queue_hold")])).await?, "warning", Args::new([text("Session %s: the Stop's queue hold was not stored; a restart releases it"), world.get(&ref_.get(), "session_id").await?]).with("exc_info", error_11.clone())).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_10? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_queue_hold:store_hold.<locals>.write`
fn store_hold_write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let admissions = locals.shared("admissions");
        let authority = locals.shared("authority");
        let held = locals.shared("held");
        let pending = locals.shared("pending");
        let queued = locals.shared("queued");
        let ref_ = locals.shared("ref");
        let committed = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&pending.get(), "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let new = part_4;
                let principal = part_5;
                if !(!world
                    .call(
                        &admissions.get(),
                        "find",
                        Args::default()
                            .with("principal_id", principal.clone())
                            .with("session_id", world.get(&ref_.get(), "session_id").await?)
                            .with("request_id", new.clone()),
                    )
                    .await?
                    .is_none())
                {
                    continue;
                }
                all_1.push(new.clone());
            }
            all_1
        })
        .await?;
        world
            .call(
                &admissions.get(),
                "hold_queue",
                Args::default()
                    .with("epoch", world.get(&authority.get(), "epoch").await?)
                    .with("session_id", world.get(&ref_.get(), "session_id").await?)
                    .with(
                        "request_ids",
                        op(world, Op::Or, &held.get(), &committed).await?,
                    ),
            )
            .await?;
        let moved = NewDict::default().done();
        let mut each_6 = Each::of(
            world,
            &world
                .call(
                    &{
                        let first_10 = queued.get();
                        if world.is_true(&first_10).await? {
                            first_10
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let admission_id = part_8;
            let request_id = part_9;
            let row = world
                .call(
                    &admissions.get(),
                    "get",
                    Args::default().with("admission_id", admission_id.clone()),
                )
                .await?;
            if !row.is_none()
                && (equal(world, &world.get(&row, "status").await?, &text("queued")).await?)
                && (!equal(
                    world,
                    &world.get(&row, "target_session_id").await?,
                    &world.get(&ref_.get(), "session_id").await?,
                )
                .await?)
            {
                world
                    .call(
                        &world
                            .call(
                                &moved,
                                "setdefault",
                                Args::new([
                                    world.get(&row, "target_session_id").await?,
                                    call(world, "builtins:set", Args::default()).await?,
                                ]),
                            )
                            .await?,
                        "add",
                        Args::new([request_id.clone()]),
                    )
                    .await?;
            }
        }
        let mut each_11 =
            Each::of(world, &world.call(&moved, "items", Args::default()).await?).await?;
        while let Some(thing_12) = each_11.next(world).await? {
            let [part_13, part_14] = unpack(world, &thing_12).await?;
            let target = part_13;
            let request_ids = part_14;
            world
                .call(
                    &admissions.get(),
                    "hold_queue",
                    Args::default()
                        .with("epoch", world.get(&authority.get(), "epoch").await?)
                        .with("session_id", target.clone())
                        .with("request_ids", request_ids.clone()),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_queue_hold:reserve`
fn reserve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let ref_ = locals.take("ref");
        let old_admission_id = locals.take("old_admission_id");
        let new_request_id = locals.take("new_request_id");
        let principal_id = locals.take("principal_id");
        let mut old_request_id = locals.take("old_request_id");
        let live = world
            .call(
                &world.get(&authority, "sessions").await?,
                "get",
                Args::new([world.get(&ref_, "session_id").await?]),
            )
            .await?;
        if live.is_none() {
            return Ok(Val::None);
        }
        if old_request_id.is_none() {
            old_request_id = {
                let mut found_1 = None;
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(&authority, "_pending_rows", Args::new([ref_.clone()]))
                        .await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let row = thing_4;
                    if !(equal(
                        world,
                        &item(world, &row, &text("admission_id")).await?,
                        &old_admission_id,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_1 = Some(item(world, &row, &text("request_id")).await?);
                    break 'search_2;
                }
                match found_1 {
                    Some(found_1) => found_1,
                    None => Val::None,
                }
            };
        }
        let new_5 = Val::tuple([old_request_id.clone(), principal_id.clone()]);
        put_item(
            world,
            &world.get(&live, "hold_successors").await?,
            &new_request_id,
            new_5,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_queue_hold:lift`
fn lift(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let live = locals.take("live");
        world
            .call(
                &world.get(&live, "held_requests").await?,
                "clear",
                Args::default(),
            )
            .await?;
        let own_1 = live.clone();
        let new = change(
            world,
            Op::Add,
            &world.get(&own_1, "hold_version").await?,
            &Val::Int(1),
        )
        .await?;
        world.set(&own_1, "hold_version", new).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_queue_hold:next_queued", next_queued),
    code!("gateway.session_queue_hold:queue_order", queue_order),
    code!("gateway.session_queue_hold:hold", hold),
    code!("gateway.session_queue_hold:store_hold", store_hold),
    code!("gateway.session_queue_hold:reserve", reserve),
    code!("gateway.session_queue_hold:lift", lift),
];
