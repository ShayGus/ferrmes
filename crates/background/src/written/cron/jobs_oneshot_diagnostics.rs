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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.jobs_oneshot_diagnostics:write_wedged`
fn write_wedged(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let hermes_now = world.look_up("cron.jobs:_hermes_now").await?;
        if !world
            .call(&job, "get", Args::new([text("last_run_at")]))
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        let repeat = {
            let first_1 = world.call(&job, "get", Args::new([text("repeat")])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let claim = {
            let first_2 = world
                .call(&job, "get", Args::new([text("run_claim")]))
                .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                NewDict::default().done()
            }
        };
        let written = call(world, "cron.jobs_oneshot_diagnostics:_write", Args::new([job.clone(), { let mut shown_3 = String::new();
shown_3.push_str("# Cron job removed without producing output\n\n- job id: ");
shown_3 += &shown(world, &world.call(&job, "get", Args::new([text("id")])).await?, ' ', "").await?;
shown_3.push_str("\n- name: ");
shown_3 += &shown(world, &world.call(&job, "get", Args::new([text("name")])).await?, ' ', "").await?;
shown_3.push_str("\n- dispatch claimed: ");
shown_3 += &shown(world, &world.call(&repeat, "get", Args::new([text("completed"), text("?")])).await?, ' ', "").await?;
shown_3.push_str("/");
shown_3 += &shown(world, &world.call(&repeat, "get", Args::new([text("times"), text("?")])).await?, ' ', "").await?;
shown_3.push_str("\n- run claimed at: ");
shown_3 += &shown(world, &world.call(&claim, "get", Args::new([text("at"), text("unknown")])).await?, ' ', "").await?;
shown_3.push_str(" by ");
shown_3 += &shown(world, &world.call(&claim, "get", Args::new([text("by"), text("unknown")])).await?, ' ', "").await?;
shown_3.push_str("\n- removed at: ");
shown_3 += &shown(world, &world.call(&world.call(&hermes_now, "__call__", Args::default()).await?, "isoformat", Args::default()).await?, ' ', "").await?;
shown_3.push_str("\n\nThis one-shot job's dispatch was claimed, but the run never completed (`last_run_at` was never written) — the scheduler process was most likely killed or restarted mid-execution. The job has been removed to stop it re-firing; recreate it to run again.\n");
Val::from(shown_3) }, text("wedged-oneshot")])).await?;
        if world.is_true(&written).await? {
            world.call(&world.look_up("cron.jobs_oneshot_diagnostics:logger").await?, "warning", Args::new([text("Job '%s': removed without a completed run — diagnostic written to its output directory"), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?])).await?])).await?;
        }
        Ok(Val::None)
    })
}

/// `cron.jobs_oneshot_diagnostics:write_missed`
fn write_missed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let next_run = locals.take("next_run");
        let oneshot_grace_seconds = world.look_up("cron.jobs:ONESHOT_GRACE_SECONDS").await?;
        let hermes_now = world.look_up("cron.jobs:_hermes_now").await?;
        call(world, "cron.jobs_oneshot_diagnostics:_write", Args::new([job.clone(), { let mut shown_1 = String::new();
shown_1.push_str("# Cron job removed before firing (run time outside grace window)\n\n- job id: ");
shown_1 += &shown(world, &world.call(&job, "get", Args::new([text("id")])).await?, ' ', "").await?;
shown_1.push_str("\n- name: ");
shown_1 += &shown(world, &world.call(&job, "get", Args::new([text("name")])).await?, ' ', "").await?;
shown_1.push_str("\n- scheduled run time: ");
shown_1 += &shown(world, &next_run, ' ', "").await?;
shown_1.push_str("\n- grace window: ");
shown_1 += &shown(world, &oneshot_grace_seconds, ' ', "").await?;
shown_1.push_str("s\n- removed at: ");
shown_1 += &shown(world, &world.call(&world.call(&hermes_now, "__call__", Args::default()).await?, "isoformat", Args::default()).await?, ' ', "").await?;
shown_1.push_str("\n\nThis one-shot's run time is more than the grace window in the past (scheduler down past the window, host asleep, or jobs.json edited), which is outside the 'will never fire' contract enforced at create/update/resume time. The job was removed without running; recreate it (or use the Run button) to schedule it again.\n");
Val::from(shown_1) }, text("missed-oneshot")])).await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.jobs_oneshot_diagnostics:_write", write),
    code!("cron.jobs_oneshot_diagnostics:write_wedged", write_wedged),
    code!("cron.jobs_oneshot_diagnostics:write_missed", write_missed),
];
