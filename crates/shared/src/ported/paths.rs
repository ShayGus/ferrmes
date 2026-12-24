//! `pm.paths` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `pm.paths:repo_root`
fn repo_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .get(
                &world
                    .call(
                        &call(
                            world,
                            "pm.paths:Path",
                            Args::new([world.look_up("pm.paths:__file__").await?]),
                        )
                        .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
                "parent.parent",
            )
            .await
    })
}

/// `pm.paths:install_root`
fn install_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = call(
            world,
            "os:environ.get",
            Args::new([text("HERMES_INSTALL_ROOT")]),
        )
        .await?;
        Ok(if world.is_true(&env).await? {
            call(world, "pm.paths:Path", Args::new([env.clone()])).await?
        } else {
            call(world, "pm.paths:repo_root", Args::default()).await?
        })
    })
}

/// `pm.paths:install_stamp_path`
fn install_stamp_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let mut root = call(world, "pm.paths:Path", Args::new([project_root.clone()])).await?;
        if equal(
            world,
            &world.call(&root, "resolve", Args::default()).await?,
            &call(world, "pm.paths:repo_root", Args::default()).await?,
        )
        .await?
        {
            root = call(world, "pm.paths:install_root", Args::default()).await?;
        }
        op(world, Op::Div, &root, &text("install-stamp.json")).await
    })
}

/// `pm.paths:lockfile_path`
fn lockfile_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &world
                .get(
                    &world
                        .call(
                            &call(
                                world,
                                "pm.paths:Path",
                                Args::new([world.look_up("pm.paths:__file__").await?]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    "parent",
                )
                .await?,
            &text("lock.json"),
        )
        .await
    })
}

/// `pm.paths:store_root`
fn store_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolve = world.look_up("pm.environments:store_root").await?;
        world
            .call(
                &resolve,
                "__call__",
                Args::new([call(world, "pm.paths:repo_root", Args::default()).await?]),
            )
            .await
    })
}

/// `pm.paths:partials_root`
fn partials_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        op(
            world,
            Op::Div,
            &op(
                world,
                Op::Div,
                &world
                    .call(&get_default_hermes_root, "__call__", Args::default())
                    .await?,
                &text("cache"),
            )
            .await?,
            &text("partials"),
        )
        .await
    })
}

/// `pm.paths:facts_path`
fn facts_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &call(world, "pm.paths:store_root", Args::default()).await?,
            &text("facts.json"),
        )
        .await
    })
}

/// `pm.paths:writable_store_root`
fn writable_store_root(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if !(world
            .is_true(
                &world
                    .call(
                        &op(
                            world,
                            Op::Div,
                            &world
                                .get(
                                    &call(world, "pm.paths:store_root", Args::default()).await?,
                                    "parent",
                                )
                                .await?,
                            &text("manifest.json"),
                        )
                        .await?,
                        "is_file",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            return call(world, "pm.paths:store_root", Args::default()).await;
        }
        let get_default_hermes_root = world
            .look_up("hermes_constants:get_default_hermes_root")
            .await?;
        op(
            world,
            Op::Div,
            &world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?,
            &text("tools"),
        )
        .await
    })
}

/// `pm.paths:runtime_facts_path`
fn runtime_facts_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolve = world.look_up("pm.environments:runtime_facts_path").await?;
        world
            .call(
                &resolve,
                "__call__",
                Args::new([call(world, "pm.paths:repo_root", Args::default()).await?]),
            )
            .await
    })
}

pub(super) static NAMES: Names = &[
    code!("pm.paths:repo_root", repo_root),
    code!("pm.paths:install_root", install_root),
    code!("pm.paths:install_stamp_path", install_stamp_path),
    code!("pm.paths:lockfile_path", lockfile_path),
    code!("pm.paths:store_root", store_root),
    code!("pm.paths:partials_root", partials_root),
    code!("pm.paths:facts_path", facts_path),
    code!("pm.paths:writable_store_root", writable_store_root),
    code!("pm.paths:runtime_facts_path", runtime_facts_path),
];
