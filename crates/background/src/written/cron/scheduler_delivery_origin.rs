//! `cron.scheduler_delivery_origin` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_delivery_origin:stamp_origin_discriminators`
fn stamp_origin_discriminators(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let route_metadata = locals.take("route_metadata");
        let media_metadata = locals.take("media_metadata");
        let discriminators = Val::tuple([
            Val::tuple([
                text("scope_id"),
                if world
                    .is_true(&world.get(&t, "origin_target").await?)
                    .await?
                {
                    world
                        .call(
                            &world.get(&t, "origin").await?,
                            "get",
                            Args::new([text("scope_id")]),
                        )
                        .await?
                } else {
                    Val::None
                },
            ]),
            Val::tuple([
                text("user_id"),
                if world.is_true(&world.get(&t, "is_relay").await?).await? {
                    world.get(&t, "origin_user_id").await?
                } else {
                    Val::None
                },
            ]),
        ]);
        let mut each_1 = Each::of(world, &discriminators).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let value = part_4;
            if world.is_true(&value).await? {
                world
                    .call(
                        &route_metadata,
                        "setdefault",
                        Args::new([
                            key.clone(),
                            call(world, "builtins:str", Args::new([value.clone()])).await?,
                        ]),
                    )
                    .await?;
                world
                    .call(
                        &media_metadata,
                        "setdefault",
                        Args::new([
                            key.clone(),
                            call(world, "builtins:str", Args::new([value.clone()])).await?,
                        ]),
                    )
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!(
    "cron.scheduler_delivery_origin:stamp_origin_discriminators",
    stamp_origin_discriminators
)];
