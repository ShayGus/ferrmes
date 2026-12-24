//! `plugins.platforms.photon.sidecar_paths` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `plugins.platforms.photon.sidecar_paths:_is_in_sealed_bundle`
fn is_in_sealed_bundle(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let resolved = world.call(&path, "resolve", Args::default()).await?;
        let mut data = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple({
                let mut all_3 = Vec::new();
                all_3.push(resolved.clone());
                all_3.extend(world.items(&world.get(&resolved, "parents").await?).await?);
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let candidate = thing_2;
            if world
                .is_true(
                    &world
                        .call(
                            &op(world, Op::Div, &candidate, &text(".git")).await?,
                            "exists",
                            Args::default(),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Val::Bool(false));
            }
            let stamp = op(world, Op::Div, &candidate, &text("install-stamp.json")).await?;
            if world
                .is_true(&world.call(&stamp, "is_file", Args::default()).await?)
                .await?
            {
                let mut done_4 = block(async {
                    data = call(
                        world,
                        "json:loads",
                        Args::new([world
                            .call(
                                &stamp,
                                "read_text",
                                Args::default().with("encoding", text("utf-8-sig")),
                            )
                            .await?]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_5) = &done_4 {
                    let error_5 = error_5.clone();
                    if takes(
                        world,
                        &error_5,
                        &Val::tuple([
                            world.name("builtins:OSError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        done_4 = block(async {
                            return Ok(Flow::Return(Val::Bool(false)));
                        })
                        .await;
                    }
                }
                match done_4? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                return Ok({
                    let first_6 = Val::Bool(
                        world
                            .is_instance(&data, &world.name("builtins:dict")?)
                            .await?,
                    );
                    if world.is_true(&first_6).await? {
                        Val::Bool(
                            equal(
                                world,
                                &world
                                    .call(&data, "get", Args::new([text("payload")]))
                                    .await?,
                                &text("bundled"),
                            )
                            .await?,
                        )
                    } else {
                        first_6
                    }
                });
            }
        }
        Ok(Val::Bool(false))
    })
}

pub(super) static NAMES: Names = &[code!(
    "plugins.platforms.photon.sidecar_paths:_is_in_sealed_bundle",
    is_in_sealed_bundle
)];
