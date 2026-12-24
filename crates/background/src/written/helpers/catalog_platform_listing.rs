//! `hermes_cli.catalog_platform_listing` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.catalog_platform_listing:_mtime_ns`
fn mtime_ns(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_mtime_ns",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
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

/// `hermes_cli.catalog_platform_listing:platform_list_signature`
fn platform_list_signature(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let platform_manifest_stamp = world
            .look_up("hermes_cli.config:platform_manifest_stamp")
            .await?;
        let parts = Val::tuple([
            call(
                world,
                "hermes_cli.catalog_platform_listing:_mtime_ns",
                Args::new([op(world, Op::Div, &home, &text("gateway_state.json")).await?]),
            )
            .await?,
            call(
                world,
                "hermes_cli.catalog_platform_listing:_mtime_ns",
                Args::new([op(world, Op::Div, &home, &text("config.yaml")).await?]),
            )
            .await?,
            world
                .call(
                    &platform_manifest_stamp,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?,
        ]);
        item(
            world,
            &world
                .call(
                    &call(
                        world,
                        "hashlib:sha256",
                        Args::new([world
                            .call(
                                &call(world, "builtins:repr", Args::new([parts.clone()])).await?,
                                "encode",
                                Args::default(),
                            )
                            .await?]),
                    )
                    .await?,
                    "hexdigest",
                    Args::default(),
                )
                .await?,
            &slice(world, Val::None, Val::Int(16), Val::None).await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.catalog_platform_listing:_mtime_ns", mtime_ns),
    code!(
        "hermes_cli.catalog_platform_listing:platform_list_signature",
        platform_list_signature
    ),
];
