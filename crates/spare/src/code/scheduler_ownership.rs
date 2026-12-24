//! `cron.scheduler_ownership` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_ownership:register_ticked_homes`
fn register_ticked_homes(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let homes = locals.take("homes");
        let forget_stores = world.look_up("cron.store_health:forget_stores").await?;
        let store_key = world.look_up("cron.store_health:store_key").await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([NewDict::default().done(), NewDict::default().done()]),
        )
        .await?;
        let resolved = part_1;
        let stores = part_2;
        let mut each_3 = Each::of(world, &homes).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let home = thing_4;
            let path = call(
                world,
                "cron.scheduler_ownership:Path",
                Args::new([home.clone()]),
            )
            .await?;
            let key = call(
                world,
                "cron.scheduler_ownership:hermes_home_key",
                Args::new([path.clone()]),
            )
            .await?;
            put_item(world, &resolved, &key, path.clone()).await?;
            put_item(
                world,
                &stores,
                &key,
                world
                    .call(&store_key, "__call__", Args::new([path.clone()]))
                    .await?,
            )
            .await?;
        }
        let mut departed = Val::None;
        let mut departed_stores = Val::None;
        let scope_5 = world
            .look_up("cron.scheduler_ownership:_ticked_lock")
            .await?;
        enter(world, &scope_5).await?;
        let done_6 = block(async {
            departed = op(
                world,
                Op::Sub,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world
                        .look_up("cron.scheduler_ownership:_ticked_homes")
                        .await?]),
                )
                .await?,
                &call(world, "builtins:set", Args::new([resolved.clone()])).await?,
            )
            .await?;
            departed_stores = op(
                world,
                Op::Sub,
                &set(world, {
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(world, &departed).await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let k = thing_9;
                        if !(contains(
                            world,
                            &world
                                .look_up("cron.scheduler_ownership:_ticked_stores")
                                .await?,
                            &k,
                        )
                        .await?)
                        {
                            continue;
                        }
                        all_7.push(
                            item(
                                world,
                                &world
                                    .look_up("cron.scheduler_ownership:_ticked_stores")
                                    .await?,
                                &k,
                            )
                            .await?,
                        );
                    }
                    all_7
                })
                .await?,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.call(&stores, "values", Args::default()).await?]),
                )
                .await?,
            )
            .await?;
            world
                .call(
                    &world
                        .look_up("cron.scheduler_ownership:_ticked_homes")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("cron.scheduler_ownership:_ticked_homes")
                        .await?,
                    "update",
                    Args::new([resolved.clone()]),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("cron.scheduler_ownership:_ticked_stores")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world
                        .look_up("cron.scheduler_ownership:_ticked_stores")
                        .await?,
                    "update",
                    Args::new([stores.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&departed).await? {
            let discard_parallel_pools = world
                .look_up("cron.scheduler:discard_parallel_pools")
                .await?;
            world
                .call(
                    &discard_parallel_pools,
                    "__call__",
                    Args::new([departed.clone()]),
                )
                .await?;
            world
                .call(
                    &forget_stores,
                    "__call__",
                    Args::new([departed_stores.clone()]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_ownership:serves_profile`
fn serves_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let key = call(
            world,
            "cron.scheduler_ownership:hermes_home_key",
            Args::new([if !home.is_none() {
                home.clone()
            } else {
                call(
                    world,
                    "cron.scheduler_ownership:get_hermes_home",
                    Args::default(),
                )
                .await?
            }]),
        )
        .await?;
        let scope_1 = world
            .look_up("cron.scheduler_ownership:_ticked_lock")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("cron.scheduler_ownership:_ticked_homes")
                        .await?,
                    &key,
                )
                .await?,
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

/// `cron.scheduler_ownership:owns_cron_tick_for`
fn owns_cron_tick_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut done_1 = block(async {
            let gateway_status = world.look_up("gateway.status").await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &gateway_status,
                            "owns_gateway_runtime_lock",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "cron.scheduler_ownership:serves_profile",
            Args::new([home.clone()]),
        )
        .await
    })
}

/// `cron.scheduler_ownership:live_gateway_ticking`
fn live_gateway_ticking(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut record = Val::None;
        let mut done_1 = block(async {
            let gateway_status = world.look_up("gateway.status").await?;
            if world
                .is_true(
                    &world
                        .call(
                            &gateway_status,
                            "owns_gateway_runtime_lock",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            if !(world
                .is_true(
                    &world
                        .call(
                            &gateway_status,
                            "is_gateway_runtime_lock_active",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let holder_pid = world
                .call(
                    &gateway_status,
                    "get_running_pid",
                    Args::default().with("cleanup_stale", Val::Bool(false)),
                )
                .await?;
            record = world
                .call(&gateway_status, "read_runtime_status", Args::default())
                .await?;
            if holder_pid.is_none()
                || !(world
                    .is_instance(&record, &world.name("builtins:dict")?)
                    .await?)
                || (!equal(
                    world,
                    &world.call(&record, "get", Args::new([text("pid")])).await?,
                    &holder_pid,
                )
                .await?)
                || world
                    .is_true(
                        &world
                            .call(
                                &gateway_status,
                                "runtime_status_is_stale",
                                Args::new([record.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
                .is_true(
                    &call(
                        world,
                        "cron.scheduler_ownership:record_serves_profile",
                        Args::new([record.clone(), home.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                record.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `cron.scheduler_ownership:_claim_owner_is_dead`
fn claim_owner_is_dead(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let claim = locals.take("claim");
        let parts = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world
                            .call(&claim, "get", Args::new([text("adopted_by")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            {
                                let first_1 =
                                    world.call(&claim, "get", Args::new([text("by")])).await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }
                        }
                    }]),
                )
                .await?,
                "split",
                Args::new([text(":")]),
            )
            .await?;
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(2),
            std::cmp::Ordering::is_lt,
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &item(world, &parts, &Val::Int(1)).await?,
                            "isdigit",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut done_3 = block(async {
            let socket = world.look_up("socket").await?;
            if !equal(
                world,
                &item(world, &parts, &Val::Int(0)).await?,
                &world.call(&socket, "gethostname", Args::default()).await?,
            )
            .await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let pid_exists = world.look_up("gateway.status:_pid_exists").await?;
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_true(
                        &world
                            .call(
                                &pid_exists,
                                "__call__",
                                Args::new([call(
                                    world,
                                    "builtins:int",
                                    Args::new([item(world, &parts, &Val::Int(1)).await?]),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?),
            )));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_ownership:register_ticked_homes",
        register_ticked_homes
    ),
    code!("cron.scheduler_ownership:serves_profile", serves_profile),
    code!(
        "cron.scheduler_ownership:owns_cron_tick_for",
        owns_cron_tick_for
    ),
    code!(
        "cron.scheduler_ownership:live_gateway_ticking",
        live_gateway_ticking
    ),
    code!(
        "cron.scheduler_ownership:_claim_owner_is_dead",
        claim_owner_is_dead
    ),
];
