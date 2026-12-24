//! `cron.execution_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.execution_identity:enter_cron_execution`
fn enter_cron_execution(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let execution_id = locals.take("execution_id");
        let record = locals.take("record");
        let snapshot_delivery_job = world
            .look_up("cron.scheduler_delivery:_snapshot_delivery_job")
            .await?;
        let current_profile_name = world
            .look_up("hermes_cli.profiles:current_profile_name")
            .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let execution = call(
            world,
            "cron.execution_identity:CronExecution",
            Args::default()
                .with(
                    "job_id",
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &job, &text("id")).await?]),
                    )
                    .await?,
                )
                .with(
                    "job_name",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 =
                                world.call(&job, "get", Args::new([text("name")])).await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                item(world, &job, &text("id")).await?
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "execution_id",
                    call(world, "builtins:str", Args::new([execution_id.clone()])).await?,
                )
                .with(
                    "source",
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = world
                                .call(&record, "get", Args::new([text("source")]))
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .with(
                    "scheduled_instant",
                    world
                        .call(&record, "get", Args::new([text("scheduled_instant")]))
                        .await?,
                )
                .with(
                    "started_at",
                    world
                        .call(&record, "get", Args::new([text("started_at")]))
                        .await?,
                )
                .with("profile", {
                    let first_3 = world
                        .call(
                            &current_profile_name,
                            "__call__",
                            Args::new([text("default")]),
                        )
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("default")
                    }
                }),
        )
        .await?;
        world
            .call(
                &world.look_up("cron.execution_identity:_CURRENT").await?,
                "set",
                Args::new([call(
                    world,
                    "cron.execution_identity:_BoundCronExecution",
                    Args::new([
                        execution.clone(),
                        world
                            .call(&snapshot_delivery_job, "__call__", Args::new([job.clone()]))
                            .await?,
                        world
                            .call(&hermes_home_key, "__call__", Args::default())
                            .await?,
                    ]),
                )
                .await?]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.execution_identity:enter_cron_execution",
    enter_cron_execution
)];
