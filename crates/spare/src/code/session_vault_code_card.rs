//! `gateway.session_vault_code_card` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_vault_code_card:_CodeRequest.submit`
fn code_request_submit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let mut code_ = locals.take("code");
        code_ = world
            .call(
                &{
                    let first_1 = code_.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let scope_2 = world.get(&this, "_lock").await?;
        enter(world, &scope_2).await?;
        let done_3 = block(async {
            if world
                .is_true(
                    &world
                        .call(
                            &world.get(&this, "_event").await?,
                            "is_set",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
                || !world.is_true(&code_).await?
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world.set(&this, "_value", code_.clone()).await?;
            world
                .call(&world.get(&this, "_event").await?, "set", Args::default())
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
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

/// `gateway.session_vault_code_card:_CodeRequest.close`
fn code_request_close(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world
                .call(&world.get(&this, "_event").await?, "set", Args::default())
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

/// `gateway.session_vault_code_card:_CodeRequest.cancel`
fn code_request_cancel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            world.set(&this, "_value", text("")).await?;
            world
                .call(&world.get(&this, "_event").await?, "set", Args::default())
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

/// `gateway.session_vault_code_card:_CodeRequest.wait`
fn code_request_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let timeout_s = locals.take("timeout_s");
        let cancelled = locals.take("cancelled");
        let heartbeat = locals.take("heartbeat");
        let deadline = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &timeout_s,
        )
        .await?;
        while !(world
            .is_true(
                &world
                    .call(
                        &world.get(&this, "_event").await?,
                        "wait",
                        Args::new([call(
                            world,
                            "builtins:min",
                            Args::new([
                                Val::Float(1.0),
                                call(
                                    world,
                                    "builtins:max",
                                    Args::new([
                                        Val::Float(0.0),
                                        op(
                                            world,
                                            Op::Sub,
                                            &deadline,
                                            &call(world, "time:monotonic", Args::default()).await?,
                                        )
                                        .await?,
                                    ]),
                                )
                                .await?,
                            ]),
                        )
                        .await?]),
                    )
                    .await?,
            )
            .await?)
        {
            if world
                .is_true(&world.call(&cancelled, "__call__", Args::default()).await?)
                .await?
                || (ordered(
                    world,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &deadline,
                    std::cmp::Ordering::is_ge,
                )
                .await?)
            {
                break;
            }
            world.call(&heartbeat, "__call__", Args::default()).await?;
        }
        world.call(&this, "close", Args::default()).await?;
        let scope_1 = world.get(&this, "_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                if world
                    .is_true(&world.call(&cancelled, "__call__", Args::default()).await?)
                    .await?
                {
                    text("")
                } else {
                    world.get(&this, "_value").await?
                },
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

pub(super) static NAMES: Names = &[
    code!(
        "gateway.session_vault_code_card:_CodeRequest.submit",
        code_request_submit
    ),
    code!(
        "gateway.session_vault_code_card:_CodeRequest.close",
        code_request_close
    ),
    code!(
        "gateway.session_vault_code_card:_CodeRequest.cancel",
        code_request_cancel
    ),
    code!(
        "gateway.session_vault_code_card:_CodeRequest.wait",
        code_request_wait
    ),
];
