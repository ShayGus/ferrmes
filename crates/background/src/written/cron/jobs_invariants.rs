//! `cron.jobs_invariants` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_invariants:_validate_job_mode_invariants`
fn validate_job_mode_invariants(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let monitor_script = locals.take("monitor_script");
        let monitor_url = locals.take("monitor_url");
        let no_agent = locals.take("no_agent");
        let script = locals.take("script");
        if world.is_true(&monitor_script).await? && world.is_true(&monitor_url).await? {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("monitor_script and monitor_url are mutually exclusive — a job can only have one monitor source.")])).await?).await);
        }
        if (world.is_true(&monitor_script).await? || world.is_true(&monitor_url).await?)
            && world.is_true(&no_agent).await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("monitor_script/monitor_url cannot be combined with no_agent=True — the whole point of a monitor job is to suppress or wake the AGENT based on source changes. Use a plain no_agent script job instead.")])).await?).await);
        }
        if world.is_true(&no_agent).await? && !world.is_true(&script).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([world
                        .look_up("cron.jobs_invariants:NO_AGENT_WITHOUT_SCRIPT_ERROR")
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&script).await?
            && world
                .is_true(
                    &call(
                        world,
                        "cron.jobs_invariants:_script_is_command_line",
                        Args::new([script.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([world
                        .call(
                            &world
                                .look_up("cron.jobs_invariants:SCRIPT_IS_COMMAND_LINE_ERROR")
                                .await?,
                            "format",
                            Args::default()
                                .with(
                                    "scripts_dir",
                                    op(
                                        world,
                                        Op::Add,
                                        &call(
                                            world,
                                            "cron.jobs_invariants:display_hermes_home",
                                            Args::default(),
                                        )
                                        .await?,
                                        &text("/scripts/"),
                                    )
                                    .await?,
                                )
                                .with("script", script.clone()),
                        )
                        .await?]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `cron.jobs_invariants:_script_is_command_line`
fn script_is_command_line(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let script = locals.take("script");
        if !({
            let mut found_1 = false;
            let mut each_3 =
                Each::of(world, &world.call(&script, "strip", Args::default()).await?).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let ch = thing_4;
                if world
                    .is_true(&world.call(&ch, "isspace", Args::default()).await?)
                    .await?
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Ok(Val::Bool(false));
        }
        let resolve_script_path = world
            .look_up("cron.lifecycle_guard:_resolve_script_path")
            .await?;
        let path = world
            .call(
                &resolve_script_path,
                "__call__",
                Args::new([script.clone()]),
            )
            .await?;
        Ok(Val::Bool(
            path.is_none()
                || !(world
                    .is_true(&world.call(&path, "is_file", Args::default()).await?)
                    .await?),
        ))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.jobs_invariants:_validate_job_mode_invariants",
        validate_job_mode_invariants
    ),
    code!(
        "cron.jobs_invariants:_script_is_command_line",
        script_is_command_line
    ),
];
