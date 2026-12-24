//! `agent.async_utils` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.async_utils:safe_schedule_threadsafe`
fn safe_schedule_threadsafe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let coro = locals.take("coro");
        let loop_ = locals.take("loop");
        let logger = locals.take("logger");
        let log_message = locals.take("log_message");
        let log_level = locals.take("log_level");
        let log = if !logger.is_none() {
            logger.clone()
        } else {
            world.look_up("agent.async_utils:_DEFAULT_LOGGER").await?
        };
        let mut done_1 = block(async {
            if loop_.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("loop is None")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "asyncio:run_coroutine_threadsafe",
                    Args::new([coro.clone(), loop_.clone()]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if world
                        .is_true(
                            &call(world, "asyncio:iscoroutine", Args::new([coro.clone()])).await?,
                        )
                        .await?
                    {
                        world.call(&coro, "close", Args::default()).await?;
                    }
                    world
                        .call(
                            &log,
                            "log",
                            Args::new([
                                log_level.clone(),
                                text("%s: %s"),
                                log_message.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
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
        Ok(Val::None)
    })
}

/// `agent.async_utils:consume_detached_task_result`
fn consume_detached_task_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let mut done_1 = block(async {
            world.call(&task, "exception", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.look_up("asyncio:CancelledError").await?,
                    world.name("builtins:Exception")?,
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
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "agent.async_utils:safe_schedule_threadsafe",
        safe_schedule_threadsafe
    ),
    code!(
        "agent.async_utils:consume_detached_task_result",
        consume_detached_task_result
    ),
];
