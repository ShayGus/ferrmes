//! `cron.jobs_oneshot_diagnostics` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_oneshot_diagnostics:_write`
fn write(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let text_ = locals.take("text");
        let what = locals.take("what");
        let save_job_output = world.look_up("cron.jobs:save_job_output").await?;
        let mut done_1 = block(async {
            world
                .call(
                    &save_job_output,
                    "__call__",
                    Args::new([
                        world
                            .call(&job, "get", Args::new([text("id"), text("")]))
                            .await?,
                        text_.clone(),
                    ]),
                )
                .await?;
            return Ok(Flow::Return(Val::Bool(true)));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("cron.jobs_oneshot_diagnostics:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("Failed to write %s diagnostic for job %r"),
                                what.clone(),
                                world.call(&job, "get", Args::new([text("id")])).await?,
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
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

pub(super) static NAMES: Names = &[code!("cron.jobs_oneshot_diagnostics:_write", write)];
