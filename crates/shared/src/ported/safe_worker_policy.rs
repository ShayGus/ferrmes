//! `agent.safe_worker_policy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.safe_worker_policy:_bind_safe_worker_policy`
fn bind_safe_worker_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let safe_mode = locals.take("safe_mode");
        let ignore_user_config = locals.take("ignore_user_config");
        let config = locals.take("config");
        if (!is_same(
            &call(world, "builtins:type", Args::new([safe_mode.clone()])).await?,
            &world.name("builtins:bool")?,
        )) || (!is_same(
            &call(
                world,
                "builtins:type",
                Args::new([ignore_user_config.clone()]),
            )
            .await?,
            &world.name("builtins:bool")?,
        )) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([text("worker bypass policy fields must be booleans")]),
                )
                .await?,
            )
            .await);
        }
        if !(world.is_true(&safe_mode).await? || world.is_true(&ignore_user_config).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text(
                        "ordinary execution binds its config with _bind_worker_config",
                    )]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "agent.safe_worker_policy:_bind",
            Args::new([safe_mode.clone(), Val::Bool(true), config.clone()]),
        )
        .await
    })
}

/// `agent.safe_worker_policy:_bind_worker_config`
fn bind_worker_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        call(
            world,
            "agent.safe_worker_policy:_bind",
            Args::new([Val::Bool(false), Val::Bool(false), config.clone()]),
        )
        .await
    })
}

/// `agent.safe_worker_policy:_bind`
fn bind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let safe_mode = locals.take("safe_mode");
        let ignore_user_config = locals.take("ignore_user_config");
        let config = locals.take("config");
        if !is_same(
            &call(world, "builtins:type", Args::new([config.clone()])).await?,
            &world.name("builtins:dict")?,
        ) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:TypeError",
                    Args::new([text("worker config must be a JSON object")]),
                )
                .await?,
            )
            .await);
        }
        let serialized = call(
            world,
            "json:dumps",
            Args::new([config.clone()]).with("allow_nan", Val::Bool(false)),
        )
        .await?;
        let scope_1 = world.look_up("agent.safe_worker_policy:_bind_lock").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if !world
                .look_up("agent.safe_worker_policy:_policy")
                .await?
                .is_none()
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("worker policy is already bound")]),
                    )
                    .await?,
                )
                .await);
            }
            if world
                .is_true(
                    &world
                        .call(
                            &world
                                .look_up("agent.safe_worker_policy:_RUNTIME_IMPORTS")
                                .await?,
                            "intersection",
                            Args::new([world.look_up("sys:modules").await?]),
                        )
                        .await?,
                )
                .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("worker policy must bind before runtime imports")]),
                    )
                    .await?,
                )
                .await);
            }
            put_global(
                world,
                "agent.safe_worker_policy",
                "_policy",
                call(
                    world,
                    "agent.safe_worker_policy:_SafeWorkerPolicy",
                    Args::new([
                        call(world, "os:getpid", Args::default()).await?,
                        safe_mode.clone(),
                        ignore_user_config.clone(),
                        serialized.clone(),
                    ]),
                )
                .await?,
            )
            .await?;
            return Ok(Flow::Return(
                world.look_up("agent.safe_worker_policy:_policy").await?,
            ));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.safe_worker_policy:_bind_safe_worker_policy",
        bind_safe_worker_policy
    ),
    code!(
        "agent.safe_worker_policy:_bind_worker_config",
        bind_worker_config
    ),
    code!("agent.safe_worker_policy:_bind", bind),
];
