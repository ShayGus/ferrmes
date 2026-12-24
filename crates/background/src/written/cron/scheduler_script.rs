//! `cron.scheduler_script` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_script:_media_scaled_timeout`
fn media_scaled_timeout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base = locals.take("base");
        let media_files = locals.take("media_files");
        let media_upload_seconds = world
            .look_up("gateway.platforms.helpers:media_upload_seconds")
            .await?;
        let scaled_upload_deadline = world
            .look_up("gateway.platforms.helpers:scaled_upload_deadline")
            .await?;
        world
            .call(
                &scaled_upload_deadline,
                "__call__",
                Args::new([
                    base.clone(),
                    world
                        .call(
                            &media_upload_seconds,
                            "__call__",
                            Args::new([list({
                                let mut all_1 = Vec::new();
                                let mut each_2 = Each::of(world, &{
                                    let first_4 = media_files.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        Val::tuple([])
                                    }
                                })
                                .await?;
                                while let Some(thing_3) = each_2.next(world).await? {
                                    let [part_5, part_6] = unpack(world, &thing_3).await?;
                                    let path = part_5;
                                    let _voice = part_6;
                                    all_1.push(path.clone());
                                }
                                all_1
                            })]),
                        )
                        .await?,
                ]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.scheduler_script:_media_scaled_timeout",
    media_scaled_timeout
)];
