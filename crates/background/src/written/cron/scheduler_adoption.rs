//! `cron.scheduler_adoption` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_adoption:_is_contention`
fn is_contention(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("cron.scheduler_adoption:_CONTENTION_CODES")
                    .await?,
                &op(
                    world,
                    Op::And,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([exc.clone(), text("sqlite_errorcode"), Val::Int(0)]),
                    )
                    .await?,
                    &Val::Int(255),
                )
                .await?,
            )
            .await?,
        ))
    })
}

/// `cron.scheduler_adoption:adopt_with_retry`
fn adopt_with_retry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let execution_id = locals.take("execution_id");
        let handoff_adoption_grace_seconds = world
            .look_up("cron.executions:HANDOFF_ADOPTION_GRACE_SECONDS")
            .await?;
        let adopt_claimed_execution = world
            .look_up("cron.executions:adopt_claimed_execution")
            .await?;
        let budget_ends = op(
            world,
            Op::Add,
            &call(world, "time:monotonic", Args::default()).await?,
            &handoff_adoption_grace_seconds,
        )
        .await?;
        let mut attempt = Val::Int(0);
        let mut exc = Val::None;
        let mut step = Val::None;
        let mut pause = Val::None;
        loop {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    world
                        .call(
                            &adopt_claimed_execution,
                            "__call__",
                            Args::new([execution_id.clone()]),
                        )
                        .await?,
                ));
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(
                    world,
                    &error_2,
                    &world.look_up("sqlite3:OperationalError").await?,
                )
                .await?
                {
                    exc = Val::from(error_2.clone());
                    done_1 = block(async {
if !(world.is_true(&call(world, "cron.scheduler_adoption:_is_contention", Args::new([exc.clone()])).await?).await?) {
return Err(error_2.clone());
}
step = call(world, "builtins:min", Args::new([op(world, Op::Mul, &Val::Float(0.25), &op(world, Op::Pow, &Val::Int(2), &attempt).await?).await?, world.look_up("cron.scheduler_adoption:_MAX_BACKOFF_SECONDS").await?])).await?;
pause = call(world, "random:uniform", Args::new([op(world, Op::Div, &step, &Val::Int(2)).await?, step.clone()])).await?;
if ordered(world, &op(world, Op::Add, &call(world, "time:monotonic", Args::default()).await?, &pause).await?, &budget_ends, std::cmp::Ordering::is_ge).await? {
return Err(error_2.clone());
}
if equal(world, &attempt, &Val::Int(0)).await? {
world.call(&world.look_up("cron.scheduler_adoption:logger").await?, "warning", Args::new([text("Cron external worker: adopting execution %s hit SQLite contention (%s); retrying for up to %.0fs"), execution_id.clone(), exc.clone(), handoff_adoption_grace_seconds.clone()])).await?;
}
attempt = change(world, Op::Add, &attempt, &Val::Int(1)).await?;
call(world, "time:sleep", Args::new([pause.clone()])).await?;
Ok(Flow::Next)
}).await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => {}
                Flow::Continue => continue,
            }
        }
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.scheduler_adoption:_is_contention", is_contention),
    code!("cron.scheduler_adoption:adopt_with_retry", adopt_with_retry),
];
