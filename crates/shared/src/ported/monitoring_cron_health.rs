//! `agent.monitoring.cron_health` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.monitoring.cron_health:<lambda>:49`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            !world
                .call(
                    &world
                        .look_up("agent.monitoring.cron_health:_AUTH_RE")
                        .await?,
                    "search",
                    Args::new([s.clone()]),
                )
                .await?
                .is_none(),
        ))
    })
}

/// `agent.monitoring.cron_health:<lambda>:154`
fn lambda_2(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.monitoring.cron_health:get_ticker_heartbeat_age",
            Args::default(),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:155`
fn lambda_3(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.monitoring.cron_health:get_ticker_success_age",
            Args::default(),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:156`
fn lambda_4(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "agent.monitoring.cron_health:get_catch_up_occurrence_count",
            Args::default(),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:158`
fn lambda_5(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "builtins:len",
            Args::new([call(
                world,
                "agent.monitoring.cron_health:get_running_job_ids",
                Args::default(),
            )
            .await?]),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:161`
fn lambda_6(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "builtins:int",
            Args::new([Val::Bool(
                !(world
                    .is_true(
                        &call(
                            world,
                            "agent.monitoring.cron_health:degraded_records",
                            Args::default(),
                        )
                        .await?,
                    )
                    .await?),
            )]),
        )
        .await?)
    })
}

/// `agent.monitoring.cron_health:<lambda>:162`
fn lambda_7(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "builtins:sum",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "agent.monitoring.cron_health:degraded_records",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let r = thing_3;
                    all_1.push(world.get(&r, "skipped_runs").await?);
                }
                all_1
            })]),
        )
        .await?)
    })
}

pub(super) static NAMES: Names = &[
    code!("agent.monitoring.cron_health:<lambda>:49", lambda),
    code!("agent.monitoring.cron_health:<lambda>:154", lambda_2),
    code!("agent.monitoring.cron_health:<lambda>:155", lambda_3),
    code!("agent.monitoring.cron_health:<lambda>:156", lambda_4),
    code!("agent.monitoring.cron_health:<lambda>:158", lambda_5),
    code!("agent.monitoring.cron_health:<lambda>:161", lambda_6),
    code!("agent.monitoring.cron_health:<lambda>:162", lambda_7),
];
