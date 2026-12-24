//! `hermes_cli.gateway_lock_repair` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_lock_repair:may_repair_lock`
fn may_repair_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let owner = world.look_up("hermes_cli.gateway_service_owner").await?;
        let operation = world
            .call(
                &world.get(&owner, "_operation").await?,
                "get",
                Args::default(),
            )
            .await?;
        if operation.is_none() {
            return Ok(Val::Bool(true));
        }
        let accounts = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                operation.clone(),
                                text("unit_homes"),
                                NewDict::default().done(),
                            ]),
                        )
                        .await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let account = part_4;
                let _referent = part_5;
                all_1.push(account.clone());
            }
            all_1
        });
        if world
            .is_true(&call(world, "builtins:any", Args::new([accounts.clone()])).await?)
            .await?
            || world
                .is_true(
                    &call(
                        world,
                        "builtins:any",
                        Args::new([world
                            .call(
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        operation.clone(),
                                        text("foreign_homes"),
                                        NewDict::default().done(),
                                    ]),
                                )
                                .await?,
                                "values",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            world
                .call(
                    &owner,
                    "foreign_service_home_account",
                    Args::new([home.clone()]),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `hermes_cli.gateway_lock_repair:decided`
fn decided(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let mut repair = locals.take("repair");
        if repair.is_none() {
            repair = world
                .call(
                    &world
                        .look_up("hermes_cli.gateway_lock_repair:_HELD")
                        .await?,
                    "get",
                    Args::default(),
                )
                .await?;
        }
        Ok(if repair.is_none() {
            call(
                world,
                "hermes_cli.gateway_lock_repair:may_repair_lock",
                Args::new([home.clone()]),
            )
            .await?
        } else {
            repair.clone()
        })
    })
}

/// `hermes_cli.gateway_lock_repair:holding`
fn holding(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let repair = locals.take("repair");
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.gateway_lock_repair:_HELD")
                    .await?,
                "set",
                Args::new([repair.clone()]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(repair.clone()).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.gateway_lock_repair:_HELD")
                        .await?,
                    "reset",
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

/// `hermes_cli.gateway_lock_repair:lock_decision`
fn lock_decision(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let held = world
            .call(
                &world
                    .look_up("hermes_cli.gateway_lock_repair:_HELD")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if !held.is_none() {
            locals.give(held.clone()).await?;
            return Ok(Val::None);
        }
        let scope_1 = call(
            world,
            "hermes_cli.gateway_lock_repair:holding",
            Args::new([call(
                world,
                "hermes_cli.gateway_lock_repair:may_repair_lock",
                Args::new([home.clone()]),
            )
            .await?]),
        )
        .await?;
        let entered_3 = enter(world, &scope_1).await?;
        let done_2 = block(async {
            let repair = entered_3;
            locals.give(repair.clone()).await?;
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

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_lock_repair:may_repair_lock",
        may_repair_lock
    ),
    code!("hermes_cli.gateway_lock_repair:decided", decided),
    code!("hermes_cli.gateway_lock_repair:holding", holding),
    code!(
        "hermes_cli.gateway_lock_repair:lock_decision",
        lock_decision
    ),
];
