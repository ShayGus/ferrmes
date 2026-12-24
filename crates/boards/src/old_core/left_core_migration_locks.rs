//! `hermes_cli.left_core_migration.locks` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.left_core_migration.locks:installs_held`
fn installs_held(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.left_core_migration.locks:_installs_held")
                    .await?,
                "set",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.left_core_migration.locks:_installs_held")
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

/// `hermes_cli.left_core_migration.locks:gateway_start_lock_budget`
fn gateway_start_lock_budget(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let time = world.look_up("time").await?;
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.left_core_migration.locks:_lock_deadline")
                    .await?,
                "set",
                Args::new([op(
                    world,
                    Op::Add,
                    &world.call(&time, "monotonic", Args::default()).await?,
                    &world
                        .look_up("hermes_cli.left_core_migration.locks:_GATEWAY_START_LOCK_WAIT")
                        .await?,
                )
                .await?]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.left_core_migration.locks:_lock_deadline")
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

/// `hermes_cli.left_core_migration.locks:startup_lock_wait`
fn startup_lock_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let gateway_start = locals.take("gateway_start");
        let time = world.look_up("time").await?;
        if !world.is_true(&gateway_start).await? {
            return world
                .look_up("hermes_cli.left_core_migration.locks:_STARTUP_LOCK_WAIT")
                .await;
        }
        let deadline = world
            .call(
                &world
                    .look_up("hermes_cli.left_core_migration.locks:_lock_deadline")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        Ok(if deadline.is_none() {
            world
                .look_up("hermes_cli.left_core_migration.locks:_GATEWAY_START_LOCK_WAIT")
                .await?
        } else {
            call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    op(
                        world,
                        Op::Sub,
                        &deadline,
                        &world.call(&time, "monotonic", Args::default()).await?,
                    )
                    .await?,
                ]),
            )
            .await?
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.left_core_migration.locks:installs_held",
        installs_held
    ),
    code!(
        "hermes_cli.left_core_migration.locks:gateway_start_lock_budget",
        gateway_start_lock_budget
    ),
    code!(
        "hermes_cli.left_core_migration.locks:startup_lock_wait",
        startup_lock_wait
    ),
];
