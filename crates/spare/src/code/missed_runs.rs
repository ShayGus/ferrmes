//! `cron.missed_runs` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.missed_runs:job_catches_up`
fn job_catches_up(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let value = world
            .call(&job, "get", Args::new([text("catch_up")]))
            .await?;
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(value.clone());
        }
        if equal(
            world,
            &world
                .call(
                    &{
                        let first_1 = world
                            .call(&job, "get", Args::new([text("schedule")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("kind")]),
                )
                .await?,
            &text("once"),
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        let jobs_time = world.look_up("cron.jobs_time").await?;
        let cron_config_number = world.look_up("cron.jobs:_cron_config_number").await?;
        if !world
            .call(
                &jobs_time,
                "grace_seconds_override",
                Args::new([world
                    .call(&job, "get", Args::new([text("grace_minutes")]))
                    .await?]),
            )
            .await?
            .is_none()
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &cron_config_number,
                    "__call__",
                    Args::new([
                        text("catch_up_missed"),
                        Val::Bool(true),
                        world.closure(
                            "cron.missed_runs:job_catches_up.<locals>.<lambda>",
                            &[],
                            job_catches_up_lambda,
                            vec![Param {
                                name: "raw",
                                kind: "",
                                default: None,
                            }],
                            &[],
                        ),
                    ]),
                )
                .await?]),
        )
        .await
    })
}

/// `cron.missed_runs:job_catches_up.<locals>.<lambda>`
fn job_catches_up_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let raw = locals.take("raw");
        Ok(Val::Bool(!matches!(raw.clone(), Val::Bool(false))))
    })
}

pub(super) static NAMES: Names = &[code!("cron.missed_runs:job_catches_up", job_catches_up)];
