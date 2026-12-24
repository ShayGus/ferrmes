//! `hermes_cli.config_backups` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_backups:_file_size`
fn file_size(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .get(
                        &world.call(&path, "stat", Args::default()).await?,
                        "st_size",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(0)));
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

/// `hermes_cli.config_backups:_sweep_legacy_siblings`
fn sweep_legacy_siblings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = locals.take("config_path");
        let root = locals.take("root");
        let secure_file = world.look_up("hermes_cli.config:_secure_file").await?;
        let mut old = Val::None;
        let mut exc = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.config_backups:_LEGACY_SIBLING_GLOBS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let pattern = thing_2;
            let mut each_3 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&config_path, "parent").await?,
                        "glob",
                        Args::new([pattern.clone()]),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                old = thing_4;
                if !(world
                    .is_true(&world.call(&old, "is_file", Args::default()).await?)
                    .await?)
                    || world
                        .is_true(&world.call(&old, "is_symlink", Args::default()).await?)
                        .await?
                {
                    continue;
                }
                let mut done_5 = block(async {
                    world
                        .call(
                            &old,
                            "replace",
                            Args::new([
                                op(world, Op::Div, &root, &world.get(&old, "name").await?).await?
                            ]),
                        )
                        .await?;
                    world
                        .call(
                            &secure_file,
                            "__call__",
                            Args::new([
                                op(world, Op::Div, &root, &world.get(&old, "name").await?).await?
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:OSError")?).await? {
                        exc = Val::from(error_6.clone());
                        done_5 = block(async {
                            world
                                .call(
                                    &world.look_up("hermes_cli.config_backups:logger").await?,
                                    "debug",
                                    Args::new([
                                        text("Could not move legacy backup %s: %s"),
                                        old.clone(),
                                        exc.clone(),
                                    ]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.config_backups:_file_size", file_size),
    code!(
        "hermes_cli.config_backups:_sweep_legacy_siblings",
        sweep_legacy_siblings
    ),
];
