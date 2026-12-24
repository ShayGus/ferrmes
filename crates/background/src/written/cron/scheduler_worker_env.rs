//! `cron.scheduler_worker_env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_worker_env:anchor_pythonpath`
fn anchor_pythonpath(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let worker_env = locals.take("worker_env");
        let entries = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &worker_env,
                                "pop",
                                Args::new([text("PYTHONPATH"), text("")]),
                            )
                            .await?,
                        "split",
                        Args::new([world.look_up("os:pathsep").await?]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let e = thing_3;
                if !world.is_true(&e).await? {
                    continue;
                }
                all_1.push(call(world, "posixpath:abspath", Args::new([e.clone()])).await?);
            }
            all_1
        });
        if world.is_true(&entries).await? {
            put_item(
                world,
                &worker_env,
                &text("PYTHONPATH"),
                call(world, "os:pathsep.join", Args::new([entries.clone()])).await?,
            )
            .await?;
        }
        Ok(worker_env.clone())
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.scheduler_worker_env:anchor_pythonpath",
    anchor_pythonpath
)];
