//! `hermes_cli.steward` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.steward:read_install_stamp`
fn read_install_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let install_stamp_path = world.look_up("pm.paths:install_stamp_path").await?;
        let mut data = Val::None;
        let mut done_1 = block(async {
            data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &install_stamp_path,
                                "__call__",
                                Args::new([project_root.clone()]),
                            )
                            .await?,
                        "read_text",
                        Args::default().with("encoding", text("utf-8-sig")),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&data, &world.name("builtins:dict")?)
                .await?
            {
                data.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.steward:is_bundled_payload`
fn is_bundled_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.steward:read_install_stamp",
                                Args::new([call(
                                    world,
                                    "hermes_cli.steward:Path",
                                    Args::new([project_root.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                            "get",
                            Args::new([text("payload")]),
                        )
                        .await?,
                    &text("bundled"),
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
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

/// `hermes_cli.steward:sealed_steward`
fn sealed_steward(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root = locals.take("project_root");
        let root = call(
            world,
            "hermes_cli.steward:Path",
            Args::new([project_root.clone()]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &op(world, Op::Div, &root, &text(".git")).await?,
                        "exists",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let distribution = world
            .call(
                &call(
                    world,
                    "hermes_cli.steward:read_install_stamp",
                    Args::new([root.clone()]),
                )
                .await?,
                "get",
                Args::new([text("distribution")]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&distribution, &world.name("builtins:str")?)
                .await?
                && world.is_true(&distribution).await?
            {
                distribution.clone()
            } else {
                text("unknown")
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.steward:read_install_stamp", read_install_stamp),
    code!("hermes_cli.steward:is_bundled_payload", is_bundled_payload),
    code!("hermes_cli.steward:sealed_steward", sealed_steward),
];
