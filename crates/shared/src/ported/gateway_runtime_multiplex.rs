//! `hermes_cli.gateway_runtime_multiplex` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.gateway_runtime_multiplex:multiplexer_root_for`
fn multiplexer_root_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let named_profile_home = world.look_up("hermes_constants:named_profile_home").await?;
        if world
            .call(&named_profile_home, "__call__", Args::new([home.clone()]))
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        let root = world.get(&home, "parent.parent").await?;
        Ok(if !equal(world, &root, &home).await? {
            root.clone()
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.gateway_runtime_multiplex:implied_host_root`
fn implied_host_root(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let root = call(
            world,
            "hermes_cli.gateway_runtime_multiplex:multiplexer_root_for",
            Args::new([home.clone()]),
        )
        .await?;
        if root.is_none() {
            return Ok(Val::None);
        }
        let host_serves_named_profile = world
            .look_up("hermes_cli.gateway_multiplex_mode:host_serves_named_profile")
            .await?;
        Ok(
            if matches!(
                world
                    .call(
                        &host_serves_named_profile,
                        "__call__",
                        Args::new([root.clone(), home.clone()])
                    )
                    .await?,
                Val::Bool(false)
            ) {
                Val::None
            } else {
                root.clone()
            },
        )
    })
}

/// `hermes_cli.gateway_runtime_multiplex:multiplexer_serves_home`
fn multiplexer_serves_home(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let root = call(
            world,
            "hermes_cli.gateway_runtime_multiplex:multiplexer_root_for",
            Args::new([home.clone()]),
        )
        .await?;
        if root.is_none() {
            return Ok(Val::None);
        }
        let host_serves_named_profile = world
            .look_up("hermes_cli.gateway_multiplex_mode:host_serves_named_profile")
            .await?;
        let verdict = world
            .call(
                &host_serves_named_profile,
                "__call__",
                Args::new([root.clone(), home.clone()]),
            )
            .await?;
        if !verdict.is_none() {
            return Ok(if world.is_true(&verdict).await? {
                root.clone()
            } else {
                Val::None
            });
        }
        let read_runtime_status = world.look_up("gateway.status:read_runtime_status").await?;
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let served = world
            .call(
                &{
                    let first_1 = world
                        .call(
                            &read_runtime_status,
                            "__call__",
                            Args::new([
                                op(world, Op::Div, &root, &text("gateway_state.json")).await?
                            ]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("served_profiles")]),
            )
            .await?;
        if !(world
            .is_instance(&served, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let names = set(world, {
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(world, &served).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let p = thing_4;
                if !world.is_true(&p).await? {
                    continue;
                }
                all_2.push(
                    world
                        .call(
                            &normalize_profile_name,
                            "__call__",
                            Args::new([call(world, "builtins:str", Args::new([p.clone()])).await?]),
                        )
                        .await?,
                );
            }
            all_2
        })
        .await?;
        Ok(
            if contains(
                world,
                &names,
                &world
                    .call(
                        &normalize_profile_name,
                        "__call__",
                        Args::new([world.get(&home, "name").await?]),
                    )
                    .await?,
            )
            .await?
            {
                root.clone()
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.gateway_runtime_multiplex:multiplexer_root_for",
        multiplexer_root_for
    ),
    code!(
        "hermes_cli.gateway_runtime_multiplex:implied_host_root",
        implied_host_root
    ),
    code!(
        "hermes_cli.gateway_runtime_multiplex:multiplexer_serves_home",
        multiplexer_serves_home
    ),
];
