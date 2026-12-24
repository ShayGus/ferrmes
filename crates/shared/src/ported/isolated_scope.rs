//! `hermes_cli.isolated_scope` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.isolated_scope:record_launch_scope`
fn record_launch_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let isolated = locals.take("isolated");
        let desktop_owned = locals.take("desktop_owned");
        put_global(
            world,
            "hermes_cli.isolated_scope",
            "_LAUNCH_PROFILE",
            Val::None,
        )
        .await?;
        if world.is_true(&isolated).await? && !world.is_true(&desktop_owned).await? {
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            let get_process_hermes_home = world
                .look_up("hermes_constants:get_process_hermes_home")
                .await?;
            let profile_name_for_home = world
                .look_up("hermes_constants:profile_name_for_home")
                .await?;
            let home = world
                .call(
                    &world
                        .call(&get_process_hermes_home, "__call__", Args::default())
                        .await?,
                    "resolve",
                    Args::default(),
                )
                .await?;
            if !equal(
                world,
                &home,
                &world
                    .call(
                        &world
                            .call(&get_default_hermes_root, "__call__", Args::default())
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            {
                put_global(
                    world,
                    "hermes_cli.isolated_scope",
                    "_LAUNCH_PROFILE",
                    world
                        .call(
                            &profile_name_for_home,
                            "__call__",
                            Args::new([home.clone()]),
                        )
                        .await?,
                )
                .await?;
            }
        }
        world
            .look_up("hermes_cli.isolated_scope:_LAUNCH_PROFILE")
            .await
    })
}

/// `hermes_cli.isolated_scope:isolated_launch_profile`
fn isolated_launch_profile(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .look_up("hermes_cli.isolated_scope:_LAUNCH_PROFILE")
            .await
    })
}

/// `hermes_cli.isolated_scope:scope_to_launch_profile`
fn scope_to_launch_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let items = locals.take("items");
        let name_of = locals.take("name_of");
        let scope = world
            .look_up("hermes_cli.isolated_scope:_LAUNCH_PROFILE")
            .await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &items).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let item_ = thing_3;
                if !(scope.is_none()
                    || (equal(
                        world,
                        &world
                            .call(&name_of, "__call__", Args::new([item_.clone()]))
                            .await?,
                        &scope,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(item_.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.isolated_scope:<lambda>:44`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let item_ = locals.take("item");
        Ok(item_.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.isolated_scope:record_launch_scope",
        record_launch_scope
    ),
    code!(
        "hermes_cli.isolated_scope:isolated_launch_profile",
        isolated_launch_profile
    ),
    code!(
        "hermes_cli.isolated_scope:scope_to_launch_profile",
        scope_to_launch_profile
    ),
    code!("hermes_cli.isolated_scope:<lambda>:44", lambda),
];
