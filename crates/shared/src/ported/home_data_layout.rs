//! `hermes_cli.home_data_layout` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.home_data_layout:provider_plugin_snapshot_dir`
fn provider_plugin_snapshot_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let directory = locals.take("directory");
        let names = locals.take("names");
        let home = locals.take("home");
        let [part_1, part_2] = unpack(
            world,
            &world
                .look_up("hermes_cli.home_data_layout:PROVIDER_PLUGIN_SNAPSHOT_PARTS")
                .await?,
        )
        .await?;
        let parent = part_1;
        let leaf = part_2;
        if !contains(world, &names, &leaf).await? {
            return call(world, "builtins:set", Args::default()).await;
        }
        let mut done_3 = block(async {
            return Ok(Flow::Return(
                if equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hermes_cli.home_data_layout:Path",
                                Args::new([directory.clone()]),
                            )
                            .await?,
                            "resolve",
                            Args::default(),
                        )
                        .await?,
                    &op(
                        world,
                        Op::Div,
                        &world
                            .call(
                                &call(
                                    world,
                                    "hermes_cli.home_data_layout:Path",
                                    Args::new([home.clone()]),
                                )
                                .await?,
                                "resolve",
                                Args::default(),
                            )
                            .await?,
                        &parent,
                    )
                    .await?,
                )
                .await?
                {
                    set(world, vec![leaf.clone()]).await?
                } else {
                    call(world, "builtins:set", Args::default()).await?
                },
            ));
        })
        .await;
        if let Err(error_4) = &done_3 {
            let error_4 = error_4.clone();
            if takes(
                world,
                &error_4,
                &Val::tuple([
                    world.name("builtins:OSError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_3 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
                    ));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.home_data_layout:profile_root_entry`
fn profile_root_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        if (ordered(
            world,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(world, &parts, &Val::Int(0)).await?,
                &text("profiles"),
            )
            .await?)
        {
            return item(world, &parts, &Val::Int(2)).await;
        }
        Ok(if world.is_true(&parts).await? {
            item(world, &parts, &Val::Int(0)).await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.home_data_layout:is_proxy_token_path`
fn is_proxy_token_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let folded = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &parts).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let part = thing_3;
                    all_1.push(world.call(&part, "casefold", Args::default()).await?);
                }
                all_1
            })]),
        )
        .await?;
        let name = if (ordered(
            world,
            &call(world, "builtins:len", Args::new([folded.clone()])).await?,
            &Val::Int(3),
            std::cmp::Ordering::is_ge,
        )
        .await?)
            && (equal(
                world,
                &item(world, &folded, &Val::Int(0)).await?,
                &text("profiles"),
            )
            .await?)
        {
            item(world, &folded, &Val::Int(2)).await?
        } else {
            if world.is_true(&folded).await? {
                item(world, &folded, &Val::Int(0)).await?
            } else {
                text("")
            }
        };
        Ok({
            let first_6 = Val::Bool(
                equal(
                    world,
                    &name,
                    &world
                        .look_up("hermes_cli.home_data_layout:PROXY_TOKEN_FILE")
                        .await?,
                )
                .await?,
            );
            if world.is_true(&first_6).await? {
                first_6
            } else {
                {
                    let first_4 = world
                        .call(
                            &name,
                            "startswith",
                            Args::new([{
                                let mut shown_5 = String::new();
                                shown_5.push_str(".");
                                shown_5 += &shown(
                                    world,
                                    &world
                                        .look_up("hermes_cli.home_data_layout:PROXY_TOKEN_FILE")
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_5.push_str(".");
                                Val::from(shown_5)
                            }]),
                        )
                        .await?;
                    if world.is_true(&first_4).await? {
                        world
                            .call(&name, "endswith", Args::new([text(".tmp")]))
                            .await?
                    } else {
                        first_4
                    }
                }
            }
        })
    })
}

/// `hermes_cli.home_data_layout:_directory_identity`
fn directory_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let mut st = Val::None;
        let mut done_1 = block(async {
            st = world.call(&path, "stat", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:FileNotFoundError")?,
                    world.name("builtins:NotADirectoryError")?,
                ]),
            )
            .await?
            {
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
        Ok(Val::tuple([
            world.get(&st, "st_dev").await?,
            world.get(&st, "st_ino").await?,
        ]))
    })
}

/// `hermes_cli.home_data_layout:_home_relative_by_identity`
fn home_relative_by_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dest = locals.take("dest");
        let hermes_root = locals.take("hermes_root");
        let home = call(
            world,
            "hermes_cli.home_data_layout:_directory_identity",
            Args::new([hermes_root.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(world, &world.get(&dest, "parents").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let parent = thing_2;
            if !home.is_none()
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.home_data_layout:_directory_identity",
                        Args::new([parent.clone()]),
                    )
                    .await?,
                    &home,
                )
                .await?)
            {
                return world
                    .get(
                        &world
                            .call(&dest, "relative_to", Args::new([parent.clone()]))
                            .await?,
                        "parts",
                    )
                    .await;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.home_data_layout:is_proxy_token_under`
fn is_proxy_token_under(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let hermes_root = locals.take("hermes_root");
        let dest = op(
            world,
            Op::Div,
            &world
                .call(
                    &world.get(&target, "parent").await?,
                    "resolve",
                    Args::default(),
                )
                .await?,
            &world.get(&target, "name").await?,
        )
        .await?;
        let mut parts = Val::None;
        let mut done_1 = block(async {
            parts = world
                .get(
                    &world
                        .call(
                            &dest,
                            "relative_to",
                            Args::new([world
                                .call(&hermes_root, "resolve", Args::default())
                                .await?]),
                        )
                        .await?,
                    "parts",
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    parts = call(
                        world,
                        "hermes_cli.home_data_layout:_home_relative_by_identity",
                        Args::new([
                            dest.clone(),
                            world.call(&hermes_root, "resolve", Args::default()).await?,
                        ]),
                    )
                    .await?;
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
            let first_3 = Val::Bool(!parts.is_none());
            if world.is_true(&first_3).await? {
                call(
                    world,
                    "hermes_cli.home_data_layout:is_proxy_token_path",
                    Args::new([parts.clone()]),
                )
                .await?
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli.home_data_layout:external_lands_on_proxy_token`
fn external_lands_on_proxy_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let hermes_root = locals.take("hermes_root");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &set(
                    world,
                    vec![
                        hermes_root.clone(),
                        call(
                            world,
                            "hermes_cli.home_data_layout:get_default_hermes_root",
                            Args::default().with("home", hermes_root.clone()),
                        )
                        .await?,
                    ],
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let root = thing_4;
                if (world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.home_data_layout:is_proxy_token_under",
                            Args::new([target.clone(), root.clone()]),
                        )
                        .await?,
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

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.home_data_layout:provider_plugin_snapshot_dir",
        provider_plugin_snapshot_dir
    ),
    code!(
        "hermes_cli.home_data_layout:profile_root_entry",
        profile_root_entry
    ),
    code!(
        "hermes_cli.home_data_layout:is_proxy_token_path",
        is_proxy_token_path
    ),
    code!(
        "hermes_cli.home_data_layout:_directory_identity",
        directory_identity
    ),
    code!(
        "hermes_cli.home_data_layout:_home_relative_by_identity",
        home_relative_by_identity
    ),
    code!(
        "hermes_cli.home_data_layout:is_proxy_token_under",
        is_proxy_token_under
    ),
    code!(
        "hermes_cli.home_data_layout:external_lands_on_proxy_token",
        external_lands_on_proxy_token
    ),
];
