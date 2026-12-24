//! `hermes_cli.plugin_identity` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.plugin_identity:is_skipped_plugin_dir`
fn is_skipped_plugin_dir(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let first_2 = {
                let first_3 = world
                    .call(&name, "startswith", Args::new([text("__")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    world
                        .call(&name, "endswith", Args::new([text("__")]))
                        .await?
                } else {
                    first_3
                }
            };
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = Val::Bool(
                        contains(
                            world,
                            &world
                                .look_up(
                                    "hermes_cli.plugin_identity:_FOREIGN_HARNESS_MANIFEST_DIRS",
                                )
                                .await?,
                            &name,
                        )
                        .await?,
                    );
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &name,
                                "startswith",
                                Args::new([world
                                    .look_up("hermes_cli.plugin_identity:_STAGING_PREFIXES")
                                    .await?]),
                            )
                            .await?
                    }
                }
            }
        })
    })
}

/// `hermes_cli.plugin_identity:tree_key`
fn tree_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prefix = locals.take("prefix");
        let dir_name = locals.take("dir_name");
        let manifest_name = locals.take("manifest_name");
        Ok(if world.is_true(&prefix).await? {
            {
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &prefix, ' ', "").await?;
                shown_1.push_str("/");
                shown_1 += &shown(world, &dir_name, ' ', "").await?;
                Val::from(shown_1)
            }
        } else {
            manifest_name.clone()
        })
    })
}

/// `hermes_cli.plugin_identity:plugin_identity`
fn plugin_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let name = locals.take("name");
        let legacy_plugin_keys = world
            .look_up("hermes_cli.left_core_migration:legacy_plugin_keys")
            .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &Val::tuple({
                        let mut all_4 = Vec::new();
                        all_4.push(key.clone());
                        all_4.push({
                            let first_5 = name.clone();
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                key.clone()
                            }
                        });
                        all_4.extend(
                            world
                                .items(
                                    &world
                                        .call(
                                            &legacy_plugin_keys,
                                            "__call__",
                                            Args::new([key.clone()]),
                                        )
                                        .await?,
                                )
                                .await?,
                        );
                        all_4
                    }),
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let n = thing_3;
                    if !(world.is_instance(&n, &world.name("builtins:str")?).await?
                        && world
                            .is_true(&world.call(&n, "strip", Args::default()).await?)
                            .await?)
                    {
                        continue;
                    }
                    all_1.push(n.clone());
                }
                all_1
            })]),
        )
        .await
    })
}

/// `hermes_cli.plugin_identity:manifest_identity`
fn manifest_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        call(
            world,
            "hermes_cli.plugin_identity:plugin_identity",
            Args::new([
                {
                    let first_1 = world.get(&manifest, "key").await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world.get(&manifest, "name").await?
                    }
                },
                world.get(&manifest, "name").await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.plugin_identity:keyed_identity`
fn keyed_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let name = locals.take("name");
        let keys = locals.take("keys");
        call(
            world,
            "hermes_cli.plugin_identity:plugin_identity",
            Args::new([
                key.clone(),
                if !world.is_true(&name).await?
                    || (equal(world, &name, &key).await?)
                    || (!contains(world, &keys, &name).await?)
                {
                    name.clone()
                } else {
                    key.clone()
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.plugin_identity:plugin_listed`
fn plugin_listed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let entries = locals.take("entries");
        Ok({
            let first_5 = Val::Bool(
                world
                    .is_instance(
                        &entries,
                        &Val::tuple([
                            world.name("builtins:list")?,
                            world.name("builtins:tuple")?,
                            world.name("builtins:set")?,
                            world.name("builtins:frozenset")?,
                        ]),
                    )
                    .await?,
            );
            if world.is_true(&first_5).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(world, &entries).await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let entry = thing_4;
                        if world
                            .is_instance(&entry, &world.name("builtins:str")?)
                            .await?
                            && (contains(world, &identity, &entry).await?)
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_5
            }
        })
    })
}

/// `hermes_cli.plugin_identity:_native_manifest_name`
fn native_manifest_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest_file = locals.take("manifest_file");
        let child = locals.take("child");
        let read_native_manifest = world
            .look_up("pm.plugin_declarations:read_native_manifest")
            .await?;
        let file_cache_version = world.look_up("utils:file_cache_version").await?;
        let mut signature = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            signature = world
                .call(
                    &file_cache_version,
                    "__call__",
                    Args::new([manifest_file.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("could not read plugin manifest: ");
                                shown_3 += &shown(world, &manifest_file, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        done_1?;
        let cached = world
            .call(
                &world
                    .look_up("hermes_cli.plugin_identity:_MANIFEST_NAMES")
                    .await?,
                "get",
                Args::new([manifest_file.clone()]),
            )
            .await?;
        if !cached.is_none()
            && (equal(
                world,
                &item(world, &cached, &Val::Int(0)).await?,
                &signature,
            )
            .await?)
        {
            return item(world, &cached, &Val::Int(1)).await;
        }
        let mut name = Val::None;
        let mut done_4 = block(async {
            name = call(
                world,
                "builtins:str",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &read_native_manifest,
                                "__call__",
                                Args::new([manifest_file.clone()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("name"), world.get(&child, "name").await?]),
                    )
                    .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_4 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:ValueError")?).await? {
                exc = Val::from(error_5.clone());
                done_4 = block(async {
                    if world
                        .is_instance(
                            &world.get(&exc, "__cause__").await?,
                            &world.name("builtins:OSError")?,
                        )
                        .await?
                    {
                        return Err(error_5.clone());
                    }
                    name = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_4?;
        if ordered(
            world,
            &call(
                world,
                "builtins:len",
                Args::new([world
                    .look_up("hermes_cli.plugin_identity:_MANIFEST_NAMES")
                    .await?]),
            )
            .await?,
            &world
                .look_up("hermes_cli.plugin_identity:_MANIFEST_NAMES_MAX")
                .await?,
            std::cmp::Ordering::is_ge,
        )
        .await?
        {
            world
                .call(
                    &world
                        .look_up("hermes_cli.plugin_identity:_MANIFEST_NAMES")
                        .await?,
                    "clear",
                    Args::default(),
                )
                .await?;
        }
        let new_6 = Val::tuple([signature.clone(), name.clone()]);
        put_item(
            world,
            &world
                .look_up("hermes_cli.plugin_identity:_MANIFEST_NAMES")
                .await?,
            &manifest_file,
            new_6,
        )
        .await?;
        Ok(name.clone())
    })
}

/// `hermes_cli.plugin_identity:_manifest_name`
fn manifest_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let child = locals.take("child");
        let native_manifest_file = world
            .look_up("pm.plugin_declarations:native_manifest_file")
            .await?;
        let manifest_file = world
            .call(
                &native_manifest_file,
                "__call__",
                Args::new([child.clone()]),
            )
            .await?;
        if !manifest_file.is_none() {
            return call(
                world,
                "hermes_cli.plugin_identity:_native_manifest_name",
                Args::new([manifest_file.clone(), child.clone()]),
            )
            .await;
        }
        let portable = op(world, Op::Div, &child, &text("plugin.json")).await?;
        let mut data = Val::None;
        let mut done_1 = block(async {
            if !(world
                .is_true(&world.call(&portable, "exists", Args::default()).await?)
                .await?
                || world
                    .is_true(&world.call(&portable, "is_symlink", Args::default()).await?)
                    .await?)
            {
                return Ok(Flow::Return(text("")));
            }
            data = call(
                world,
                "json:loads",
                Args::new([world
                    .call(
                        &portable,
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
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("could not read plugin manifest: ");
                                shown_3 += &shown(world, &portable, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let name = if world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&data, "get", Args::new([text("name")])).await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&name, &world.name("builtins:str")?)
                .await?
                && world.is_true(&name).await?
            {
                name.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.plugin_identity:_walk`
fn walk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let prefix = locals.take("prefix");
        let depth = locals.take("depth");
        let skip_names = locals.take("skip_names");
        let unreadable = locals.take("unreadable");
        let mut children = Val::None;
        let mut done_1 = block(async {
            children = call(
                world,
                "builtins:sorted",
                Args::new([world.call(&path, "iterdir", Args::default()).await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            } else if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    if world.is_true(&depth).await? {
                        if !unreadable.is_none() {
                            world
                                .call(&unreadable, "append", Args::new([path.clone()]))
                                .await?;
                        }
                        return Ok(Flow::Return(Val::None));
                    }
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("could not inspect plugin directory: ");
                                shown_3 += &shown(world, &path, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let mut name = Val::None;
        let mut each_4 = Each::of(world, &children).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let child = thing_5;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.plugin_identity:is_skipped_plugin_dir",
                        Args::new([world.get(&child, "name").await?]),
                    )
                    .await?,
                )
                .await?
                || ((equal(world, &depth, &Val::Int(0)).await?)
                    && (contains(world, &skip_names, &world.get(&child, "name").await?).await?))
            {
                continue;
            }
            let mut done_6 = block(async {
                if !(world
                    .is_true(
                        &call(
                            world,
                            "stat:S_ISDIR",
                            Args::new([world
                                .get(
                                    &world.call(&child, "stat", Args::default()).await?,
                                    "st_mode",
                                )
                                .await?]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    return Ok(Flow::Continue);
                }
                name = call(
                    world,
                    "hermes_cli.plugin_identity:_manifest_name",
                    Args::new([child.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:FileNotFoundError")?).await? {
                    done_6 = block(async {
                        return Ok(Flow::Continue);
                    })
                    .await;
                } else if takes(
                    world,
                    &error_7,
                    &Val::tuple([
                        world.name("builtins:OSError")?,
                        world.name("builtins:ValueError")?,
                    ]),
                )
                .await?
                {
                    done_6 = block(async {
                        if !unreadable.is_none() {
                            world
                                .call(&unreadable, "append", Args::new([child.clone()]))
                                .await?;
                        }
                        return Ok(Flow::Continue);
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Continue => continue,
                Flow::Next | Flow::Return(_) | Flow::Break => {}
            }
            if world.is_true(&name).await? {
                locals
                    .give(Val::tuple([
                        child.clone(),
                        call(
                            world,
                            "hermes_cli.plugin_identity:tree_key",
                            Args::new([
                                prefix.clone(),
                                world.get(&child, "name").await?,
                                name.clone(),
                            ]),
                        )
                        .await?,
                        name.clone(),
                    ]))
                    .await?;
            } else if (equal(world, &name, &text("")).await?)
                && (equal(world, &depth, &Val::Int(0)).await?)
            {
                drop({
                    let mut each_8 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.plugin_identity:_walk",
                            Args::new([
                                child.clone(),
                                call(
                                    world,
                                    "hermes_cli.plugin_identity:tree_key",
                                    Args::new([
                                        prefix.clone(),
                                        world.get(&child, "name").await?,
                                        world.get(&child, "name").await?,
                                    ]),
                                )
                                .await?,
                                op(world, Op::Add, &depth, &Val::Int(1)).await?,
                            ])
                            .with("unreadable", unreadable.clone()),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        locals.give(thing_9).await?;
                    }
                    Val::None
                });
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.plugin_identity:bundled_plugins_dir`
fn bundled_plugins_dir(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let project_root_str = world
            .look_up("hermes_cli._startup_fast:project_root_str")
            .await?;
        call(
            world,
            "hermes_cli.plugin_identity:Path",
            Args::new([{
                let first_1 = call(
                    world,
                    "os:getenv",
                    Args::new([text("HERMES_BUNDLED_PLUGINS")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    op(
                        world,
                        Op::Div,
                        &call(
                            world,
                            "hermes_cli.plugin_identity:Path",
                            Args::new([world
                                .call(&project_root_str, "__call__", Args::default())
                                .await?]),
                        )
                        .await?,
                        &text("plugins"),
                    )
                    .await?
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.plugin_identity:_bundled_dirs`
fn bundled_dirs(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let shared = world
            .call(
                &world
                    .look_up("hermes_cli.plugin_identity:_BUNDLED_WALK")
                    .await?,
                "get",
                Args::default(),
            )
            .await?;
        if !shared.is_none() && (contains(world, &shared, &text("dirs")).await?) {
            return item(world, &shared, &text("dirs")).await;
        }
        let mut dirs = Val::None;
        let mut done_1 = block(async {
            let found = call(
                world,
                "hermes_cli.plugin_identity:_walk",
                Args::new([call(
                    world,
                    "hermes_cli.plugin_identity:bundled_plugins_dir",
                    Args::default(),
                )
                .await?])
                .with(
                    "skip_names",
                    world
                        .look_up("hermes_cli.plugin_identity:BUNDLED_OWN_DISCOVERY")
                        .await?,
                ),
            )
            .await?;
            dirs = {
                let new_2 = NewDict::default();
                let mut each_3 = Each::of(world, &found).await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6, part_7] = unpack(world, &thing_4).await?;
                    let tree = part_5;
                    let key = part_6;
                    let _name = part_7;
                    new_2.put(key.clone(), world.get(&tree, "name").await?);
                }
                new_2.done()
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    dirs = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !shared.is_none() {
            put_item(world, &shared, &text("dirs"), dirs.clone()).await?;
        }
        Ok(dirs.clone())
    })
}

/// `hermes_cli.plugin_identity:_winners`
fn winners(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugins_dir = locals.take("plugins_dir");
        let unreadable = locals.take("unreadable");
        let winners = NewDict::default().done();
        let mut bundled = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.plugin_identity:_walk",
                Args::new([call(
                    world,
                    "hermes_cli.plugin_identity:Path",
                    Args::new([plugins_dir.clone()]),
                )
                .await?])
                .with("unreadable", unreadable.clone()),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4, part_5] = unpack(world, &thing_2).await?;
            let tree = part_3;
            let key = part_4;
            let name = part_5;
            if !contains(world, &key, &text("/")).await? {
                bundled = if bundled.is_none() {
                    call(
                        world,
                        "hermes_cli.plugin_identity:_bundled_dirs",
                        Args::default(),
                    )
                    .await?
                } else {
                    bundled.clone()
                };
                if (contains(world, &bundled, &key).await?)
                    && (!equal(
                        world,
                        &item(world, &bundled, &key).await?,
                        &world.get(&tree, "name").await?,
                    )
                    .await?)
                {
                    continue;
                }
            }
            put_item(
                world,
                &winners,
                &key,
                Val::tuple([tree.clone(), name.clone()]),
            )
            .await?;
        }
        Ok(winners.clone())
    })
}

/// `hermes_cli.plugin_identity:installed_trees`
fn installed_trees(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugins_dir = locals.take("plugins_dir");
        let unreadable = locals.take("unreadable");
        let winners = call(
            world,
            "hermes_cli.plugin_identity:_winners",
            Args::new([plugins_dir.clone(), unreadable.clone()]),
        )
        .await?;
        let mut keys = call(world, "builtins:set", Args::new([winners.clone()])).await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world.call(&winners, "items", Args::default()).await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let key = part_5;
                let [part_7, part_8] = unpack(world, &part_6).await?;
                let _tree = part_7;
                let name = part_8;
                if (!equal(world, &name, &key).await?) && (!contains(world, &keys, &name).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } {
            keys = change(
                world,
                Op::Or,
                &keys,
                &call(
                    world,
                    "builtins:set",
                    Args::new([call(
                        world,
                        "hermes_cli.plugin_identity:_bundled_dirs",
                        Args::default(),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?;
        }
        Ok({
            let new_9 = NewDict::default();
            let mut each_10 = Each::of(
                world,
                &world.call(&winners, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_12, part_13] = unpack(world, &thing_11).await?;
                let key = part_12;
                let [part_14, part_15] = unpack(world, &part_13).await?;
                let tree = part_14;
                let name = part_15;
                new_9.put(
                    tree.clone(),
                    call(
                        world,
                        "hermes_cli.plugin_identity:keyed_identity",
                        Args::new([key.clone(), name.clone(), keys.clone()]),
                    )
                    .await?,
                );
            }
            new_9.done()
        })
    })
}

/// `hermes_cli.plugin_identity:tree_identity`
fn tree_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let plugins_dir = locals.take("plugins_dir");
        let tree = locals.take("tree");
        let default = locals.take("default");
        let mut found = Val::None;
        let mut done_1 = block(async {
            found = world
                .call(
                    &call(
                        world,
                        "hermes_cli.plugin_identity:installed_trees",
                        Args::new([plugins_dir.clone()]),
                    )
                    .await?,
                    "get",
                    Args::new([call(
                        world,
                        "hermes_cli.plugin_identity:Path",
                        Args::new([tree.clone()]),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    found = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !found.is_none() {
            return Ok(found.clone());
        }
        op(
            world,
            Op::Or,
            &call(
                world,
                "hermes_cli.plugin_identity:plugin_identity",
                Args::new([world
                    .get(
                        &call(
                            world,
                            "hermes_cli.plugin_identity:Path",
                            Args::new([tree.clone()]),
                        )
                        .await?,
                        "name",
                    )
                    .await?]),
            )
            .await?,
            &if world.is_true(&default).await? {
                call(
                    world,
                    "hermes_cli.plugin_identity:plugin_identity",
                    Args::new([default.clone()]),
                )
                .await?
            } else {
                call(world, "builtins:frozenset", Args::default()).await?
            },
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.plugin_identity:is_skipped_plugin_dir",
        is_skipped_plugin_dir
    ),
    code!("hermes_cli.plugin_identity:tree_key", tree_key),
    code!(
        "hermes_cli.plugin_identity:plugin_identity",
        plugin_identity
    ),
    code!(
        "hermes_cli.plugin_identity:manifest_identity",
        manifest_identity
    ),
    code!("hermes_cli.plugin_identity:keyed_identity", keyed_identity),
    code!("hermes_cli.plugin_identity:plugin_listed", plugin_listed),
    code!(
        "hermes_cli.plugin_identity:_native_manifest_name",
        native_manifest_name
    ),
    code!("hermes_cli.plugin_identity:_manifest_name", manifest_name),
    code!("hermes_cli.plugin_identity:_walk", walk),
    code!(
        "hermes_cli.plugin_identity:bundled_plugins_dir",
        bundled_plugins_dir
    ),
    code!("hermes_cli.plugin_identity:_bundled_dirs", bundled_dirs),
    code!("hermes_cli.plugin_identity:_winners", winners),
    code!(
        "hermes_cli.plugin_identity:installed_trees",
        installed_trees
    ),
    code!("hermes_cli.plugin_identity:tree_identity", tree_identity),
];
