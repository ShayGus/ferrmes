//! `persistence.sqlite._dashboard_procs` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `persistence.sqlite._dashboard_procs:_dashboard_subcommand_index`
fn dashboard_subcommand_index(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([argv.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let tok = part_6;
                if !(contains(world, &Val::tuple([text("serve"), text("dashboard")]), &tok).await?)
                {
                    continue;
                }
                found_1 = Some(i.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `persistence.sqlite._dashboard_procs:_is_ephemeral_port_zero_backend`
fn is_ephemeral_port_zero_backend(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let argv = locals.take("argv");
        if call(
            world,
            "persistence.sqlite._dashboard_procs:_dashboard_subcommand_index",
            Args::new([argv.clone()]),
        )
        .await?
        .is_none()
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([argv.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let tok = part_6;
                if ((equal(world, &tok, &text("--port")).await?)
                    && (ordered(
                        world,
                        &op(world, Op::Add, &i, &Val::Int(1)).await?,
                        &call(world, "builtins:len", Args::new([argv.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                    && (equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(
                                world,
                                &argv,
                                &op(world, Op::Add, &i, &Val::Int(1)).await?,
                            )
                            .await?]),
                        )
                        .await?,
                        &text("0"),
                    )
                    .await?))
                    || (world
                        .is_true(
                            &world
                                .call(&tok, "startswith", Args::new([text("--port=")]))
                                .await?,
                        )
                        .await?
                        && (equal(
                            world,
                            &world
                                .call(
                                    &item(
                                        world,
                                        &world
                                            .call(
                                                &tok,
                                                "split",
                                                Args::new([text("="), Val::Int(1)]),
                                            )
                                            .await?,
                                        &Val::Int(1),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            &text("0"),
                        )
                        .await?))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "persistence.sqlite._dashboard_procs:_dashboard_subcommand_index",
        dashboard_subcommand_index
    ),
    code!(
        "persistence.sqlite._dashboard_procs:_is_ephemeral_port_zero_backend",
        is_ephemeral_port_zero_backend
    ),
];
