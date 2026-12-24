//! `hermes_cli.gateway_ld_library_path` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_ld_library_path:is_appimage_mount_path`
fn is_appimage_mount_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        if !(world
            .is_true(
                &world
                    .call(&path, "startswith", Args::new([text("/")]))
                    .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &call(world, "posixpath:normpath", Args::new([path.clone()])).await?,
                    "partition",
                    Args::new([text("/.mount_")]),
                )
                .await?,
        )
        .await?;
        let parent = part_1;
        let _unused = part_2;
        let rest = part_3;
        if !world.is_true(&rest).await? || !world.is_true(&parent).await? {
            return Ok(Val::Bool(false));
        }
        let tmp_roots = set(world, vec![text("/tmp"), text("/var/tmp")]).await?;
        let tmpdir = call(
            world,
            "os:environ.get",
            Args::new([text("TMPDIR"), text("")]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&tmpdir, "startswith", Args::new([text("/")]))
                    .await?,
            )
            .await?
        {
            world
                .call(
                    &tmp_roots,
                    "add",
                    Args::new([
                        call(world, "posixpath:normpath", Args::new([tmpdir.clone()])).await?,
                    ]),
                )
                .await?;
        }
        Ok(Val::Bool(contains(world, &tmp_roots, &parent).await?))
    })
}

/// `hermes_cli.gateway_ld_library_path:_durable_components`
fn durable_components(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world.call(&raw, "split", Args::new([text(":")])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world.is_true(&p).await?
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.gateway_ld_library_path:is_appimage_mount_path",
                                Args::new([p.clone()]),
                            )
                            .await?,
                        )
                        .await?))
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.gateway_ld_library_path:durable_ld_library_path`
fn durable_ld_library_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_value = locals.take("env_value");
        let installed_value = locals.take("installed_value");
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.gateway_ld_library_path:_durable_components",
                Args::new([env_value.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.gateway_ld_library_path:_durable_components",
                    Args::new([world
                        .call(&installed_value, "__call__", Args::default())
                        .await?]),
                )
                .await?
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_ld_library_path:is_appimage_mount_path",
        is_appimage_mount_path
    ),
    code!(
        "hermes_cli.gateway_ld_library_path:_durable_components",
        durable_components
    ),
    code!(
        "hermes_cli.gateway_ld_library_path:durable_ld_library_path",
        durable_ld_library_path
    ),
];
