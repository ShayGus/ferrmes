//! `cron.scheduler_worktree_maintenance` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_worktree_maintenance:claim_sweep_slot`
fn claim_sweep_slot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let wait_seconds = locals.take("wait_seconds");
        world
            .call(
                &world
                    .look_up("cron.scheduler_worktree_maintenance:_sweep_slot")
                    .await?,
                "acquire",
                Args::default().with(
                    "timeout",
                    if wait_seconds.is_none() {
                        world
                            .look_up("cron.scheduler_worktree_maintenance:SWEEP_WAIT_SECONDS")
                            .await?
                    } else {
                        wait_seconds.clone()
                    },
                ),
            )
            .await
    })
}

/// `cron.scheduler_worktree_maintenance:release_sweep_slot`
fn release_sweep_slot(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("cron.scheduler_worktree_maintenance:_sweep_slot")
                    .await?,
                "release",
                Args::default(),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler_worktree_maintenance:run_sweep`
fn run_sweep(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let discover = locals.take("discover");
        let interval_seconds = locals.take("interval_seconds");
        let wait_seconds = locals.take("wait_seconds");
        if !(world
            .is_true(
                &call(
                    world,
                    "cron.scheduler_worktree_maintenance:claim_sweep_slot",
                    Args::new([wait_seconds.clone()]),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(
                    &world
                        .look_up("cron.scheduler_worktree_maintenance:logger")
                        .await?,
                    "debug",
                    Args::new([text(
                        "Cron worktree maintenance skipped: another sweep is still running",
                    )]),
                )
                .await?;
            return Ok(Val::None);
        }
        let mut done_1 = block(async {
            let repos = call(
                world,
                "cron.scheduler_worktree_maintenance:claim_due_worktree_repos",
                Args::new([
                    {
                        let first_2 = world.call(&discover, "__call__", Args::default()).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            list(vec![])
                        }
                    },
                    interval_seconds.clone(),
                ]),
            )
            .await?;
            if !world.is_true(&repos).await? {
                return Ok(Flow::Return(Val::None));
            }
            let prune_stale_worktrees = world
                .look_up("hermes_cli.worktree_ops:_prune_stale_worktrees")
                .await?;
            let mut each_3 = Each::of(world, &repos).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let repo = thing_4;
                let mut done_5 = block(async {
                    world
                        .call(
                            &prune_stale_worktrees,
                            "__call__",
                            Args::new([repo.clone()]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                        done_5 = block(async {
                            world
                                .call(
                                    &world
                                        .look_up("cron.scheduler_worktree_maintenance:logger")
                                        .await?,
                                    "debug",
                                    Args::new([
                                        text("Cron worktree maintenance failed for %s"),
                                        repo.clone(),
                                    ])
                                    .with("exc_info", error_6.clone()),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_7) = &done_1 {
            let error_7 = error_7.clone();
            if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("cron.scheduler_worktree_maintenance:logger")
                                .await?,
                            "debug",
                            Args::new([text("Cron worktree maintenance skipped")])
                                .with("exc_info", error_7.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        let end_8 = block(async {
            call(
                world,
                "cron.scheduler_worktree_maintenance:release_sweep_slot",
                Args::default(),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_8 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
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
        "cron.scheduler_worktree_maintenance:claim_sweep_slot",
        claim_sweep_slot
    ),
    code!(
        "cron.scheduler_worktree_maintenance:release_sweep_slot",
        release_sweep_slot
    ),
    code!("cron.scheduler_worktree_maintenance:run_sweep", run_sweep),
];
