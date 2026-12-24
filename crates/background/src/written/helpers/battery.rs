//! `agent.battery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.battery:BatteryStatus.charging`
fn battery_status_charging(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "builtins:bool",
            Args::new([world.get(&this, "plugged").await?]),
        )
        .await
    })
}

/// `agent.battery:_read_battery_uncached`
fn read_battery_uncached(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut batt = Val::None;
        let mut done_1 = block(async {
            let psutil = world.look_up("psutil").await?;
            batt = world
                .call(&psutil, "sensors_battery", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        world.look_up("agent.battery:UNAVAILABLE").await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if batt.is_none() {
            return world.look_up("agent.battery:UNAVAILABLE").await;
        }
        let mut percent = Val::None;
        let raw_percent = call(
            world,
            "builtins:getattr",
            Args::new([batt.clone(), text("percent"), Val::None]),
        )
        .await?;
        if !raw_percent.is_none() {
            let mut done_3 = block(async {
                percent = call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        call(
                            world,
                            "builtins:min",
                            Args::new([
                                Val::Int(100),
                                call(
                                    world,
                                    "builtins:round",
                                    Args::new([call(
                                        world,
                                        "builtins:float",
                                        Args::new([raw_percent.clone()]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(
                    world,
                    &error_4,
                    &Val::tuple([
                        world.name("builtins:TypeError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_3 = block(async {
                        percent = Val::None;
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
        let plugged = call(
            world,
            "builtins:getattr",
            Args::new([batt.clone(), text("power_plugged"), Val::None]),
        )
        .await?;
        call(
            world,
            "agent.battery:BatteryStatus",
            Args::default()
                .with("available", Val::Bool(true))
                .with("percent", percent.clone())
                .with(
                    "plugged",
                    if plugged.is_none() {
                        Val::None
                    } else {
                        call(world, "builtins:bool", Args::new([plugged.clone()])).await?
                    },
                ),
        )
        .await
    })
}

/// `agent.battery:read_battery`
fn read_battery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let use_cache = locals.take("use_cache");
        if world.is_true(&use_cache).await?
            && (!world.look_up("agent.battery:_cache").await?.is_none())
            && (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &item(
                        world,
                        &world.look_up("agent.battery:_cache").await?,
                        &Val::Int(0),
                    )
                    .await?,
                )
                .await?,
                &world.look_up("agent.battery:_CACHE_TTL_SECONDS").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return item(
                world,
                &world.look_up("agent.battery:_cache").await?,
                &Val::Int(1),
            )
            .await;
        }
        let status = call(
            world,
            "agent.battery:_read_battery_uncached",
            Args::default(),
        )
        .await?;
        put_global(
            world,
            "agent.battery",
            "_cache",
            Val::tuple([
                call(world, "time:monotonic", Args::default()).await?,
                status.clone(),
            ]),
        )
        .await?;
        Ok(status.clone())
    })
}

/// `agent.battery:clear_cache`
fn clear_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        put_global(world, "agent.battery", "_cache", Val::None).await?;
        Ok(Val::None)
    })
}

/// `agent.battery:battery_category`
fn battery_category(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let status = locals.take("status");
        if !(world
            .is_true(&world.get(&status, "available").await?)
            .await?)
            || (world.get(&status, "percent").await?.is_none())
        {
            return world.look_up("agent.battery:CATEGORY_DIM").await;
        }
        if world
            .is_true(&world.get(&status, "charging").await?)
            .await?
        {
            return world.look_up("agent.battery:CATEGORY_GOOD").await;
        }
        let mut each_1 = Each::of(
            world,
            &world.look_up("agent.battery:_LEVEL_CATEGORIES").await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let bound = part_3;
            let category = part_4;
            if ordered(
                world,
                &world.get(&status, "percent").await?,
                &bound,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                return Ok(category.clone());
            }
        }
        world.look_up("agent.battery:CATEGORY_GOOD").await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.battery:BatteryStatus.charging",
        battery_status_charging
    ),
    code!(
        "agent.battery:_read_battery_uncached",
        read_battery_uncached
    ),
    code!("agent.battery:read_battery", read_battery),
    code!("agent.battery:clear_cache", clear_cache),
    code!("agent.battery:battery_category", battery_category),
];
