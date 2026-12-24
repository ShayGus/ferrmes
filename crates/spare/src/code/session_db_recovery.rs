//! `gateway.session_db_recovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_db_recovery:RecoverableHandleCache.__init__`
fn recoverable_handle_cache_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let handles = locals.take("handles");
        let lock = locals.take("lock");
        let clock = locals.take("clock");
        let initial_retry_delay = locals.take("initial_retry_delay");
        let max_retry_delay = locals.take("max_retry_delay");
        world
            .set(
                &this,
                "handles",
                if !handles.is_none() {
                    handles.clone()
                } else {
                    NewDict::default().done()
                },
            )
            .await?;
        world
            .set(
                &this,
                "lock",
                if !lock.is_none() {
                    lock.clone()
                } else {
                    call(world, "threading:Lock", Args::default()).await?
                },
            )
            .await?;
        world.set(&this, "_clock", clock.clone()).await?;
        world
            .set(
                &this,
                "_initial_retry_delay",
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.0),
                        call(
                            world,
                            "builtins:float",
                            Args::new([initial_retry_delay.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        world
            .set(
                &this,
                "_max_retry_delay",
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        world.get(&this, "_initial_retry_delay").await?,
                        call(
                            world,
                            "builtins:float",
                            Args::new([max_retry_delay.clone()]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            )
            .await?;
        world
            .set(&this, "_unavailable", NewDict::default().done())
            .await?;
        world
            .set(
                &this,
                "_registry_backed",
                call(world, "builtins:set", Args::default()).await?,
            )
            .await?;
        world
            .set(
                &this,
                "_health_source",
                call(
                    world,
                    "gateway.session_db_recovery:_HealthSource",
                    Args::default(),
                )
                .await?,
            )
            .await?;
        world.set(&this, "_generation", Val::Int(0)).await?;
        world.set(&this, "_close_rejected", Val::None).await?;
        Ok(Val::None)
    })
}

/// `gateway.session_db_recovery:RecoverableHandleCache.last_error`
fn recoverable_handle_cache_last_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let path = locals.take("path");
        let target = world
            .call(
                &call(
                    world,
                    "gateway.session_db_recovery:Path",
                    Args::new([path.clone()]),
                )
                .await?,
                "resolve",
                Args::default(),
            )
            .await?;
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return({
                let mut found_3 = None;
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(
                            &world.get(&this, "_unavailable").await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let [part_7, part_8] = unpack(world, &thing_6).await?;
                    let key = part_7;
                    let u = part_8;
                    if !(equal(
                        world,
                        &world.call(&key, "resolve", Args::default()).await?,
                        &target,
                    )
                    .await?)
                    {
                        continue;
                    }
                    found_3 = Some(world.get(&u, "error").await?);
                    break 'search_4;
                }
                match found_3 {
                    Some(found_3) => found_3,
                    None => text(""),
                }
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

/// `gateway.session_db_recovery:RecoverableHandleCache.close_all`
fn recoverable_handle_cache_close_all(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let close = locals.take("close");
        let mut handles = Val::None;
        let mut paths = Val::None;
        let scope_1 = world.get(&this, "lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let own_3 = this.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_3, "_generation").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_3, "_generation", new).await?;
            world.set(&this, "_close_rejected", close.clone()).await?;
            handles = call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &world.get(&this, "handles").await?,
                        "values",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?;
            paths = op(
                world,
                Op::Or,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.get(&this, "handles").await?]),
                )
                .await?,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.get(&this, "_unavailable").await?]),
                )
                .await?,
            )
            .await?;
            world
                .call(
                    &world.get(&this, "handles").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_registry_backed").await?,
                    "clear",
                    Args::default(),
                )
                .await?;
            world
                .call(
                    &world.get(&this, "_unavailable").await?,
                    "clear",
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
        let mut each_4 = Each::of(world, &handles).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let handle = thing_5;
            let scope_6 = call(
                world,
                "contextlib:suppress",
                Args::new([world.name("builtins:Exception")?]),
            )
            .await?;
            enter(world, &scope_6).await?;
            let done_7 = block(async {
                world
                    .call(&close, "__call__", Args::new([handle.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_6, done_7).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        let scope_8 = world
            .look_up("gateway.session_db_recovery:_health_lock")
            .await?;
        enter(world, &scope_8).await?;
        let done_9 = block(async {
            let states = world
                .call(
                    &world
                        .look_up("gateway.session_db_recovery:_health_states")
                        .await?,
                    "get",
                    Args::new([
                        world.get(&this, "_health_source").await?,
                        NewDict::default().done(),
                    ]),
                )
                .await?;
            let mut each_10 = Each::of(world, &paths).await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let path = thing_11;
                world
                    .call(&states, "pop", Args::new([path.clone(), Val::None]))
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_8, done_9).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_db_recovery:RecoverableHandleCache.__init__",
        recoverable_handle_cache_init
    ),
    code!(
        "gateway.session_db_recovery:RecoverableHandleCache.last_error",
        recoverable_handle_cache_last_error
    ),
    code!(
        "gateway.session_db_recovery:RecoverableHandleCache.close_all",
        recoverable_handle_cache_close_all
    ),
];
