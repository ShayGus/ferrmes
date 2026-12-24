//! `cron.scheduler_authority` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_authority:_pause_identity`
fn pause_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let paused = locals.take("paused");
        Ok(if world.is_true(&paused).await? {
            {
                let new_1 = NewDict::default();
                new_1.put(
                    text("paused_at"),
                    world
                        .call(&paused, "get", Args::new([text("paused_at")]))
                        .await?,
                );
                new_1.put(
                    text("reason"),
                    world
                        .call(&paused, "get", Args::new([text("paused_reason")]))
                        .await?,
                );
                new_1.done()
            }
        } else {
            Val::Bool(true)
        })
    })
}

/// `cron.scheduler_authority:_lift_pause`
fn lift_pause(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_id = locals.take("job_id");
        let pause = locals.take("pause");
        let get_job = world.look_up("cron.jobs:get_job").await?;
        let resume_job = world.look_up("cron.jobs:resume_job").await?;
        let job = if world
            .is_instance(&pause, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&get_job, "__call__", Args::new([job_id.clone()]))
                .await?
        } else {
            Val::None
        };
        if !job.is_none()
            && (equal(
                world,
                &world.call(&job, "get", Args::new([text("state")])).await?,
                &text("paused"),
            )
            .await?)
            && (equal(
                world,
                &Val::tuple([
                    world
                        .call(&job, "get", Args::new([text("paused_at")]))
                        .await?,
                    world
                        .call(&job, "get", Args::new([text("paused_reason")]))
                        .await?,
                ]),
                &Val::tuple([
                    item(world, &pause, &text("paused_at")).await?,
                    item(world, &pause, &text("reason")).await?,
                ]),
            )
            .await?)
        {
            let mut done_1 = block(async {
                world
                    .call(&resume_job, "__call__", Args::new([job_id.clone()]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                    done_1 = block(async { Ok(Flow::Next) }).await;
                }
            }
            done_1?;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_authority:_retire_deleted_job`
fn retire_deleted_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let params = locals.take("params");
        let journal = locals.take("journal");
        let recover_receipted_execution = world
            .look_up("cron.executions:recover_receipted_execution")
            .await?;
        let get_job = world.look_up("cron.jobs:get_job").await?;
        if (!contains(
            world,
            &set(world, vec![text("missing"), text("terminal")]).await?,
            &item(world, &state, &text("status")).await?,
        )
        .await?)
            || (!world
                .call(
                    &get_job,
                    "__call__",
                    Args::new([item(world, &params, &text("job_id")).await?]),
                )
                .await?
                .is_none())
        {
            return Ok(Val::Bool(false));
        }
        if equal(
            world,
            &item(world, &state, &text("status")).await?,
            &text("terminal"),
        )
        .await?
        {
            world
                .call(
                    &recover_receipted_execution,
                    "__call__",
                    Args::new([
                        item(world, &params, &text("request_id")).await?,
                        item(world, &params, &text("job_id")).await?,
                    ])
                    .with("success", Val::Bool(false))
                    .with(
                        "error",
                        text("Cron job removed before its result was recovered"),
                    ),
                )
                .await?;
        }
        world
            .call(
                &journal,
                "unlink",
                Args::default().with("missing_ok", Val::Bool(true)),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.scheduler_authority:_pause_identity", pause_identity),
    code!("cron.scheduler_authority:_lift_pause", lift_pause),
    code!(
        "cron.scheduler_authority:_retire_deleted_job",
        retire_deleted_job
    ),
];
