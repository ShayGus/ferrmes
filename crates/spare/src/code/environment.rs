//! `pm.environment` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.environment:_base_environment`
fn base_environment(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let source = if env.is_none() {
            world.look_up("os:environ").await?
        } else {
            env.clone()
        };
        let base = {
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&source, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(!(world
                    .is_true(
                        &world
                            .call(&key, "startswith", Args::new([text("PYTHON")]))
                            .await?,
                    )
                    .await?)
                    && (!equal(world, &key, &text("VIRTUAL_ENV")).await?)
                    && (!(world
                        .is_true(
                            &world
                                .call(&key, "startswith", Args::new([text("UV_")]))
                                .await?,
                        )
                        .await?)
                        || world
                            .is_true(
                                &call(
                                    world,
                                    "pm.environment:is_forwarded",
                                    Args::new([key.clone()]),
                                )
                                .await?,
                            )
                            .await?))
                {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        if env.is_none() {
            world
                .call(
                    &base,
                    "update",
                    Args::new([call(
                        world,
                        "pm.environment:bridged_index_settings",
                        Args::new([world.look_up("os:environ").await?]),
                    )
                    .await?]),
                )
                .await?;
        }
        Ok(base.clone())
    })
}

pub(super) static NAMES: Names = &[code!("pm.environment:_base_environment", base_environment)];
