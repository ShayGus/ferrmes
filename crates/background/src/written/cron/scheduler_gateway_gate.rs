//! `cron.scheduler_gateway_gate` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_gateway_gate:_note_fire_refused`
fn note_fire_refused(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job_ids = locals.take("job_ids");
        let detail = locals.take("detail");
        let hermes_now = world.look_up("cron.jobs:_hermes_now").await?;
        let jobs_lock = world.look_up("cron.jobs:_jobs_lock").await?;
        let load_jobs = world.look_up("cron.jobs:load_jobs").await?;
        let save_jobs = world.look_up("cron.jobs:save_jobs").await?;
        let ids = call(world, "builtins:set", Args::new([job_ids.clone()])).await?;
        let scope_1 = world.call(&jobs_lock, "__call__", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let jobs = world.call(&load_jobs, "__call__", Args::default()).await?;
            let mut each_3 = Each::of(world, &jobs).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let job = thing_4;
                if !contains(world, &ids, &item(world, &job, &text("id")).await?).await? {
                    continue;
                }
                put_item(world, &job, &text("last_fire_error"), {
                    let new_5 = NewDict::default();
                    new_5.put(
                        text("at"),
                        world
                            .call(
                                &world.call(&hermes_now, "__call__", Args::default()).await?,
                                "isoformat",
                                Args::default(),
                            )
                            .await?,
                    );
                    new_5.put(
                        text("detail"),
                        item(
                            world,
                            &detail,
                            &slice(world, Val::None, Val::Int(500), Val::None).await?,
                        )
                        .await?,
                    );
                    new_5.done()
                })
                .await?;
                world
                    .call(&job, "pop", Args::new([text("pending_slot"), Val::None]))
                    .await?;
                if !world
                    .call(&job, "get", Args::new([text("run_claim")]))
                    .await?
                    .is_none()
                {
                    put_item(world, &job, &text("run_claim"), Val::None).await?;
                }
            }
            world
                .call(&save_jobs, "__call__", Args::new([jobs.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        leave(world, &scope_1, done_2).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.scheduler_gateway_gate:_note_fire_refused",
    note_fire_refused
)];
