//! `hermes_cli.plugins_discovery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.plugins_discovery:suppress_plugin_discovery`
fn suppress_plugin_discovery(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = world
            .call(
                &world
                    .look_up("hermes_cli.plugins_discovery:_discovery_suppressed")
                    .await?,
                "set",
                Args::new([Val::Bool(true)]),
            )
            .await?;
        let done_1 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("hermes_cli.plugins_discovery:_discovery_suppressed")
                        .await?,
                    "reset",
                    Args::new([token.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await?;
        match end_2 {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.plugins_discovery:_get_disabled_plugins`
fn get_disabled_plugins(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let disabled = call(
                world,
                "hermes_cli.plugins_discovery:cfg_get",
                Args::new([
                    world
                        .call(&load_config, "__call__", Args::default())
                        .await?,
                    text("plugins"),
                    text("disabled"),
                ])
                .with("default", list(vec![])),
            )
            .await?;
            return Ok(Flow::Return(
                if world
                    .is_instance(&disabled, &world.name("builtins:list")?)
                    .await?
                {
                    call(world, "builtins:set", Args::new([disabled.clone()])).await?
                } else {
                    call(world, "builtins:set", Args::default()).await?
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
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
        Ok(Val::None)
    })
}

/// `hermes_cli.plugins_discovery:scan_directory`
fn scan_directory(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let source = locals.take("source");
        let skip_names = locals.take("skip_names");
        let prefix = locals.take("prefix");
        let depth = locals.take("depth");
        let manifests = list(vec![]);
        if !(world
            .is_true(&world.call(&path, "is_dir", Args::default()).await?)
            .await?)
        {
            return Ok(manifests.clone());
        }
        let mut children = Val::None;
        let mut exc = Val::None;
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
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                            "warning",
                            Args::new([
                                text("Skipping unreadable plugin directory %s: %s"),
                                path.clone(),
                                exc.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(manifests.clone()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut manifest_file = Val::None;
        let mut portable_file = Val::None;
        let mut has_portable = Val::None;
        let mut manifest = Val::None;
        let mut sub_prefix = Val::None;
        let mut each_3 = Each::of(world, &children).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let child = thing_4;
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.plugins_discovery:is_skipped_plugin_dir",
                        Args::new([world.get(&child, "name").await?]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(
                        &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                        "debug",
                        Args::new([
                            text("Skipping %s (dunder or foreign-harness manifest dir)"),
                            child.clone(),
                        ]),
                    )
                    .await?;
                continue;
            }
            let mut done_5 = block(async {
                if !(world
                    .is_true(&world.call(&child, "is_dir", Args::default()).await?)
                    .await?)
                    || ((equal(world, &depth, &Val::Int(0)).await?)
                        && world.is_true(&skip_names).await?
                        && (contains(world, &skip_names, &world.get(&child, "name").await?)
                            .await?))
                {
                    return Ok(Flow::Continue);
                }
                manifest_file = {
                    let mut found_6 = None;
                    let mut each_8 = Each::of(
                        world,
                        &Val::tuple([
                            op(world, Op::Div, &child, &text("plugin.yaml")).await?,
                            op(world, Op::Div, &child, &text("plugin.yml")).await?,
                        ]),
                    )
                    .await?;
                    'search_7: while let Some(thing_9) = each_8.next(world).await? {
                        let f = thing_9;
                        if !(world
                            .is_true(&world.call(&f, "exists", Args::default()).await?)
                            .await?)
                        {
                            continue;
                        }
                        found_6 = Some(f.clone());
                        break 'search_7;
                    }
                    match found_6 {
                        Some(found_6) => found_6,
                        None => Val::None,
                    }
                };
                portable_file = op(world, Op::Div, &child, &text("plugin.json")).await?;
                has_portable = {
                    let first_10 = world
                        .call(&portable_file, "exists", Args::default())
                        .await?;
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        world
                            .call(&portable_file, "is_symlink", Args::default())
                            .await?
                    }
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_11) = &done_5 {
                let error_11 = error_11.clone();
                if takes(world, &error_11, &world.name("builtins:OSError")?).await? {
                    exc = Val::from(error_11.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                                "warning",
                                Args::new([
                                    text("Skipping unreadable plugin directory %s: %s"),
                                    child.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        return Ok(Flow::Continue);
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
            if !manifest_file.is_none() {
                manifest = call(
                    world,
                    "hermes_cli.plugins_discovery:parse_manifest_file",
                    Args::new([
                        manifest_file.clone(),
                        child.clone(),
                        source.clone(),
                        prefix.clone(),
                    ]),
                )
                .await?;
                if !manifest.is_none() {
                    world
                        .call(&manifests, "append", Args::new([manifest.clone()]))
                        .await?;
                }
            } else if world.is_true(&has_portable).await? {
                let mut done_12 = block(async {
                    world
                        .call(
                            &manifests,
                            "append",
                            Args::new([call(
                                world,
                                "hermes_cli.plugins_discovery:portable_plugin_manifest",
                                Args::new([child.clone(), source.clone(), prefix.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_13) = &done_12 {
                    let error_13 = error_13.clone();
                    if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                        exc = Val::from(error_13.clone());
                        done_12 = block(async {
                            world
                                .call(
                                    &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                                    "warning",
                                    Args::new([
                                        text("Failed to parse %s: %s"),
                                        portable_file.clone(),
                                        exc.clone(),
                                    ]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_12? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            } else if ordered(world, &depth, &Val::Int(1), std::cmp::Ordering::is_ge).await? {
                world
                    .call(
                        &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                        "debug",
                        Args::new([
                            text("Skipping %s (no plugin.yaml, depth cap reached)"),
                            child.clone(),
                        ]),
                    )
                    .await?;
            } else {
                sub_prefix = if world.is_true(&prefix).await? {
                    {
                        let mut shown_14 = String::new();
                        shown_14 += &shown(world, &prefix, ' ', "").await?;
                        shown_14.push_str("/");
                        shown_14 +=
                            &shown(world, &world.get(&child, "name").await?, ' ', "").await?;
                        Val::from(shown_14)
                    }
                } else {
                    world.get(&child, "name").await?
                };
                world
                    .call(
                        &manifests,
                        "extend",
                        Args::new([call(
                            world,
                            "hermes_cli.plugins_discovery:scan_directory",
                            Args::new([child.clone(), source.clone()])
                                .with("prefix", sub_prefix.clone())
                                .with("depth", op(world, Op::Add, &depth, &Val::Int(1)).await?),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        Ok(manifests.clone())
    })
}

/// `hermes_cli.plugins_discovery:collect_directory_manifests`
fn collect_directory_manifests(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user_home = locals.take("user_home");
        let origin = world.look_up("hermes_cli.plugins").await?;
        let manifests = Shared::of(list(vec![]));
        let scan = world.closure(
            "hermes_cli.plugins_discovery:collect_directory_manifests.<locals>._scan",
            &[],
            collect_directory_manifests_scan,
            vec![
                Param {
                    name: "label",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "directory",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "source",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "skip_names",
                    kind: "",
                    default: Some(Val::None),
                },
            ],
            &[("manifests", &manifests)],
        );
        let repo_plugins = world
            .call(&origin, "get_bundled_plugins_dir", Args::default())
            .await?;
        world
            .call(
                &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                "debug",
                Args::new([text("Scanning bundled plugins: %s"), repo_plugins.clone()]),
            )
            .await?;
        world
            .call(
                &scan,
                "__call__",
                Args::new([
                    text("bundled (top-level)"),
                    repo_plugins.clone(),
                    text("bundled"),
                    call(
                        world,
                        "builtins:set",
                        Args::new([world
                            .look_up("hermes_cli.plugins_discovery:BUNDLED_OWN_DISCOVERY")
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        let user_dir = op(
            world,
            Op::Div,
            &{
                let first_1 = user_home.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    call(
                        world,
                        "hermes_cli.plugins_discovery:get_hermes_home",
                        Args::default(),
                    )
                    .await?
                }
            },
            &text("plugins"),
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                "debug",
                Args::new([text("Scanning user plugins: %s"), user_dir.clone()]),
            )
            .await?;
        world
            .call(
                &scan,
                "__call__",
                Args::new([text("user"), user_dir.clone(), text("user")]),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &origin,
                        "_env_enabled",
                        Args::new([text("HERMES_ENABLE_PROJECT_PLUGINS")]),
                    )
                    .await?,
            )
            .await?
        {
            let project_dir = op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &world
                        .call(
                            &world.look_up("hermes_cli.plugins_discovery:Path").await?,
                            "cwd",
                            Args::default(),
                        )
                        .await?,
                    &text(".hermes"),
                )
                .await?,
                &text("plugins"),
            )
            .await?;
            world
                .call(
                    &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                    "debug",
                    Args::new([text("Scanning project plugins: %s"), project_dir.clone()]),
                )
                .await?;
            world
                .call(
                    &scan,
                    "__call__",
                    Args::new([text("project"), project_dir.clone(), text("project")]),
                )
                .await?;
        } else {
            world
                .call(
                    &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                    "debug",
                    Args::new([text(
                        "Project plugins disabled (set HERMES_ENABLE_PROJECT_PLUGINS=1 to enable)",
                    )]),
                )
                .await?;
        }
        Ok(manifests.get())
    })
}

/// `hermes_cli.plugins_discovery:collect_directory_manifests.<locals>._scan`
fn collect_directory_manifests_scan(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        let directory = locals.take("directory");
        let source = locals.take("source");
        let skip_names = locals.take("skip_names");
        let manifests = locals.shared("manifests");
        let found = call(
            world,
            "hermes_cli.plugins_discovery:scan_directory",
            Args::new([directory.clone(), source.clone()]).with("skip_names", skip_names.clone()),
        )
        .await?;
        world
            .call(
                &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                "debug",
                Args::new([
                    text("  %s: %d manifest(s)"),
                    label.clone(),
                    call(world, "builtins:len", Args::new([found.clone()])).await?,
                ]),
            )
            .await?;
        world
            .call(&manifests.get(), "extend", Args::new([found.clone()]))
            .await?;
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.plugins_discovery:suppress_plugin_discovery",
        suppress_plugin_discovery
    ),
    code!(
        "hermes_cli.plugins_discovery:_get_disabled_plugins",
        get_disabled_plugins
    ),
    code!(
        "hermes_cli.plugins_discovery:scan_directory",
        scan_directory
    ),
    code!(
        "hermes_cli.plugins_discovery:collect_directory_manifests",
        collect_directory_manifests
    ),
];
