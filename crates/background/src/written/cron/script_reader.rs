//! `cron.script_reader` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.script_reader:has_binary_magic`
fn has_binary_magic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if world
            .is_true(
                &world
                    .call(&data, "startswith", Args::new([Val::from(vec![35, 33])]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &data,
                "startswith",
                Args::new([world.look_up("cron.script_reader:BINARY_MAGICS").await?]),
            )
            .await
    })
}

/// `cron.script_reader:_cloud_parts`
fn cloud_parts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let parts = world
            .call(
                &call(world, "posixpath:normpath", Args::new([path.clone()])).await?,
                "split",
                Args::new([world.look_up("os:sep").await?]),
            )
            .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([parts.clone()])).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let i = part_5;
                let part = part_6;
                if !world.is_true(&i).await? {
                    continue;
                }
                if (equal(
                    world,
                    &item(world, &parts, &op(world, Op::Sub, &i, &Val::Int(1)).await?).await?,
                    &text("Library"),
                )
                .await?)
                    && (contains(
                        world,
                        &world
                            .look_up("cron.script_reader:CLOUD_PLACEHOLDER_MARKERS")
                            .await?,
                        &part,
                    )
                    .await?)
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `cron.script_reader:on_cloud_path`
fn on_cloud_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut resolved = Val::None;
        let mut done_1 = block(async {
            resolved = call(world, "posixpath:realpath", Args::new([path.clone()])).await?;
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
                    resolved = path.clone();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let first_3 = call(
                world,
                "cron.script_reader:_cloud_parts",
                Args::new([path.clone()]),
            )
            .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                call(
                    world,
                    "cron.script_reader:_cloud_parts",
                    Args::new([resolved.clone()]),
                )
                .await?
            }
        })
    })
}

/// `cron.script_reader:read_script`
fn read_script(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let byte_limit = locals.take("byte_limit");
        if world
            .is_true(
                &call(
                    world,
                    "cron.script_reader:on_cloud_path",
                    Args::new([path.clone()]),
                )
                .await?,
            )
            .await?
        {
            return op(
                world,
                Op::Add,
                &world.look_up("cron.script_reader:UNSAFE").await?,
                &world.look_up("cron.script_reader:REASON_CLOUD").await?,
            )
            .await;
        }
        let mut descriptor = Val::None;
        let mut done_1 = block(async {
            if world
                .is_true(&call(world, "posixpath:isdir", Args::new([path.clone()])).await?)
                .await?
            {
                return Ok(Flow::Return(
                    world.look_up("cron.script_reader:SKIP").await?,
                ));
            }
            descriptor = call(
                world,
                "os:open",
                Args::new([
                    path.clone(),
                    op(
                        world,
                        Op::Or,
                        &world.look_up("os:O_RDONLY").await?,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.look_up("os").await?,
                                text("O_NONBLOCK"),
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    )
                    .await?,
                ]),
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
                    return Ok(Flow::Return(
                        world.look_up("cron.script_reader:SKIP").await?,
                    ));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut data = Val::None;
        let mut done_3 = block(async {
            let metadata = call(world, "os:fstat", Args::new([descriptor.clone()])).await?;
            if !(world
                .is_true(
                    &call(
                        world,
                        "stat:S_ISREG",
                        Args::new([world.get(&metadata, "st_mode").await?]),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(
                    if world
                        .is_true(
                            &call(
                                world,
                                "stat:S_ISDIR",
                                Args::new([world.get(&metadata, "st_mode").await?]),
                            )
                            .await?,
                        )
                        .await?
                    {
                        world.look_up("cron.script_reader:SKIP").await?
                    } else {
                        op(
                            world,
                            Op::Add,
                            &world.look_up("cron.script_reader:UNSAFE").await?,
                            &world.look_up("cron.script_reader:REASON_SPECIAL").await?,
                        )
                        .await?
                    },
                ));
            }
            data = call(
                world,
                "os:read",
                Args::new([
                    descriptor.clone(),
                    world
                        .look_up("cron.script_reader:BINARY_SNIFF_BYTES")
                        .await?,
                ]),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "cron.script_reader:has_binary_magic",
                        Args::new([data.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(Flow::Return(
                    world.look_up("cron.script_reader:SKIP").await?,
                ));
            }
            if ordered(
                world,
                &world.get(&metadata, "st_size").await?,
                &byte_limit,
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Flow::Return(
                    op(
                        world,
                        Op::Add,
                        &world.look_up("cron.script_reader:UNSAFE").await?,
                        &world.look_up("cron.script_reader:REASON_SIZE").await?,
                    )
                    .await?,
                ));
            }
            while ordered(
                world,
                &call(world, "builtins:len", Args::new([data.clone()])).await?,
                &byte_limit,
                std::cmp::Ordering::is_le,
            )
            .await?
            {
                let chunk = call(
                    world,
                    "os:read",
                    Args::new([
                        descriptor.clone(),
                        op(
                            world,
                            Op::Sub,
                            &op(world, Op::Add, &byte_limit, &Val::Int(1)).await?,
                            &call(world, "builtins:len", Args::new([data.clone()])).await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
                if !world.is_true(&chunk).await? {
                    break;
                }
                data = change(world, Op::Add, &data, &chunk).await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        world.look_up("cron.script_reader:SKIP").await?,
                    ));
                })
                .await;
            }
        }
        let end_5 = block(async {
            call(world, "os:close", Args::new([descriptor.clone()])).await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_5 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_true(
                &call(
                    world,
                    "cron.script_reader:has_binary_magic",
                    Args::new([data.clone()]),
                )
                .await?,
            )
            .await?
        {
            return world.look_up("cron.script_reader:SKIP").await;
        }
        if ordered(
            world,
            &call(world, "builtins:len", Args::new([data.clone()])).await?,
            &byte_limit,
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            return op(
                world,
                Op::Add,
                &world.look_up("cron.script_reader:UNSAFE").await?,
                &world.look_up("cron.script_reader:REASON_SIZE").await?,
            )
            .await;
        }
        op(
            world,
            Op::Add,
            &world.look_up("cron.script_reader:TEXT").await?,
            &world
                .call(
                    &data,
                    "replace",
                    Args::new([Val::from(vec![0]), Val::from(Vec::new())]),
                )
                .await?,
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("cron.script_reader:has_binary_magic", has_binary_magic),
    code!("cron.script_reader:_cloud_parts", cloud_parts),
    code!("cron.script_reader:on_cloud_path", on_cloud_path),
    code!("cron.script_reader:read_script", read_script),
];
