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

/// `hermes_cli.plugins_discovery:plugin_discovery_suppressed`
fn plugin_discovery_suppressed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .look_up("hermes_cli.plugins_discovery:_discovery_suppressed")
                    .await?,
                "get",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.plugins_discovery:_select_entry_point_group`
fn select_entry_point_group(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry_points = locals.take("entry_points");
        let group = locals.take("group");
        if world
            .is_true(
                &call(
                    world,
                    "builtins:hasattr",
                    Args::new([entry_points.clone(), text("select")]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &entry_points,
                        "select",
                        Args::default().with("group", group.clone()),
                    )
                    .await?]),
            )
            .await;
        }
        if world
            .is_instance(&entry_points, &world.name("builtins:dict")?)
            .await?
        {
            return call(
                world,
                "builtins:list",
                Args::new([world
                    .call(
                        &entry_points,
                        "get",
                        Args::new([group.clone(), list(vec![])]),
                    )
                    .await?]),
            )
            .await;
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &entry_points).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let ep = thing_3;
                if !(equal(world, &world.get(&ep, "group").await?, &group).await?) {
                    continue;
                }
                all_1.push(ep.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.plugins_discovery:discover_entrypoint_manifests`
fn discover_entrypoint_manifests(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifests = list(vec![]);
        let mut group_eps = Val::None;
        let mut capability_eps = Val::None;
        let mut exc = Val::None;
        let mut done_1 = block(async {
            let eps = call(world, "importlib.metadata:entry_points", Args::default()).await?;
            group_eps = call(
                world,
                "hermes_cli.plugins_discovery:_select_entry_point_group",
                Args::new([
                    eps.clone(),
                    world
                        .look_up("hermes_cli.plugins_discovery:ENTRY_POINTS_GROUP")
                        .await?,
                ]),
            )
            .await?;
            capability_eps = call(
                world,
                "hermes_cli.plugins_discovery:_select_entry_point_group",
                Args::new([
                    eps.clone(),
                    world
                        .look_up("hermes_cli.plugins_discovery:ENTRY_POINT_CAPABILITIES_GROUP")
                        .await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                            "debug",
                            Args::new([text("Entry-point scan failed: %s"), exc.clone()]),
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
        let mut declared = Val::None;
        let mut capabilities = Val::None;
        let mut dist = Val::None;
        let mut metadata = Val::None;
        let mut each_3 = Each::of(world, &group_eps).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let ep = thing_4;
            let mut done_5 = block(async {
declared = set(world, { let mut all_6 = Vec::new();
let mut each_7 = Each::of(world, &capability_eps).await?;
while let Some(thing_8) = each_7.next(world).await? {
let d = thing_8;
if !(equal(world, &world.get(&d, "value").await?, &world.get(&ep, "value").await?).await?) { continue; }
all_6.push(world.get(&d, "name").await?);
}
all_6 }).await?;
capabilities = list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &world.look_up("hermes_cli.plugins_discovery:VALID_CAPABILITY_IDS").await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let c = thing_11;
if !(contains(world, &declared, &{ let mut shown_12 = String::new();
shown_12 += &shown(world, &world.get(&ep, "name").await?, ' ', "").await?;
shown_12.push_str(".");
shown_12 += &shown(world, &c, ' ', "").await?;
Val::from(shown_12) }).await?) { continue; }
all_9.push(c.clone());
}
all_9 });
dist = call(world, "builtins:getattr", Args::new([ep.clone(), text("dist"), Val::None])).await?;
metadata = call(world, "builtins:getattr", Args::new([dist.clone(), text("metadata"), Val::None])).await?;
world.call(&manifests, "append", Args::new([call(world, "hermes_cli.plugins_discovery:PluginManifest", Args::default().with("name", world.get(&ep, "name").await?).with("version", call(world, "builtins:str", Args::new([{ let first_13 = call(world, "builtins:getattr", Args::new([dist.clone(), text("version"), text("")])).await?;
if world.is_true(&first_13).await? { first_13 } else { text("") } }])).await?).with("description", if !metadata.is_none() { call(world, "builtins:str", Args::new([{ let first_14 = world.call(&metadata, "get", Args::new([text("Summary"), text("")])).await?;
if world.is_true(&first_14).await? { first_14 } else { text("") } }])).await? } else { text("") }).with("source", text("entrypoint")).with("path", world.get(&ep, "value").await?).with("key", world.get(&ep, "name").await?).with("kind", call(world, "hermes_cli.plugins_discovery:_classify_entrypoint_value_kind", Args::new([world.get(&ep, "value").await?])).await?).with("capabilities", call(world, "hermes_cli.plugins_discovery:_parse_declared_capabilities", Args::new([capabilities.clone(), world.get(&ep, "name").await?])).await?)).await?])).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_15) = &done_5 {
                let error_15 = error_15.clone();
                if takes(world, &error_15, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_15.clone());
                    done_5 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                                "debug",
                                Args::new([
                                    text("Entry-point manifest for %r skipped: %s"),
                                    call(
                                        world,
                                        "builtins:getattr",
                                        Args::new([ep.clone(), text("name"), text("?")]),
                                    )
                                    .await?,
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
        Ok(manifests.clone())
    })
}

/// `hermes_cli.plugins_discovery:_classify_entrypoint_value_kind`
fn classify_entrypoint_value_kind(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut done_1 = block(async {
            let module_name = world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([value.clone()])).await?,
                                "split",
                                Args::new([text(":"), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(0),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            return Ok(Flow::Return({
                let first_2 = if world.is_true(&module_name).await? {
                    call(
                        world,
                        "hermes_cli.plugins_discovery:_detect_kind_from_source",
                        Args::new([call(
                            world,
                            "hermes_cli.plugins_discovery:_resolve_module_source",
                            Args::new([module_name.clone()]),
                        )
                        .await?]),
                    )
                    .await?
                } else {
                    Val::None
                };
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    text("standalone")
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("standalone")));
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

/// `hermes_cli.plugins_discovery:_get_enabled_plugins`
fn get_enabled_plugins(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let enabled = call(
                world,
                "hermes_cli.plugins_discovery:cfg_get",
                Args::new([
                    world
                        .call(&load_config, "__call__", Args::default())
                        .await?,
                    text("plugins"),
                    text("enabled"),
                ]),
            )
            .await?;
            return Ok(Flow::Return(
                if world
                    .is_instance(&enabled, &world.name("builtins:list")?)
                    .await?
                {
                    call(world, "builtins:set", Args::new([enabled.clone()])).await?
                } else {
                    Val::None
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `hermes_cli.plugins_discovery:plugin_tree_signature`
fn plugin_tree_signature(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_manifest_stamp = world
            .look_up("hermes_cli.config:platform_manifest_stamp")
            .await?;
        let enabled = call(
            world,
            "hermes_cli.plugins_discovery:_get_enabled_plugins",
            Args::default(),
        )
        .await?;
        Ok(Val::tuple([
            world
                .call(&platform_manifest_stamp, "__call__", Args::default())
                .await?,
            if enabled.is_none() {
                Val::None
            } else {
                call(world, "builtins:frozenset", Args::new([enabled.clone()])).await?
            },
            call(
                world,
                "builtins:frozenset",
                Args::new([call(
                    world,
                    "hermes_cli.plugins_discovery:_get_disabled_plugins",
                    Args::default(),
                )
                .await?]),
            )
            .await?,
        ]))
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

/// `hermes_cli.plugins_discovery:resolve_manifest_winners`
fn resolve_manifest_winners(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifests = locals.take("manifests");
        let winners = NewDict::default().done();
        let mut own_dir = Val::None;
        let mut bundled_dir = Val::None;
        let mut each_1 = Each::of(world, &manifests).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let manifest = thing_2;
            let key = call(
                world,
                "hermes_cli.plugins_discovery:manifest_key",
                Args::new([manifest.clone()]),
            )
            .await?;
            let shadowed = world
                .call(&winners, "get", Args::new([key.clone()]))
                .await?;
            if !shadowed.is_none()
                && (equal(
                    world,
                    &world.get(&shadowed, "source").await?,
                    &text("bundled"),
                )
                .await?)
                && (contains(
                    world,
                    &set(world, vec![text("user"), text("project")]).await?,
                    &world.get(&manifest, "source").await?,
                )
                .await?)
            {
                own_dir = if world.is_true(&world.get(&manifest, "path").await?).await? {
                    world
                        .get(
                            &call(
                                world,
                                "hermes_cli.plugins_discovery:Path",
                                Args::new([world.get(&manifest, "path").await?]),
                            )
                            .await?,
                            "name",
                        )
                        .await?
                } else {
                    text("")
                };
                bundled_dir = if world.is_true(&world.get(&shadowed, "path").await?).await? {
                    world
                        .get(
                            &call(
                                world,
                                "hermes_cli.plugins_discovery:Path",
                                Args::new([world.get(&shadowed, "path").await?]),
                            )
                            .await?,
                            "name",
                        )
                        .await?
                } else {
                    text("")
                };
                if world.is_true(&own_dir).await?
                    && world.is_true(&bundled_dir).await?
                    && (!equal(world, &own_dir, &bundled_dir).await?)
                {
                    world.call(&world.look_up("hermes_cli.plugins_discovery:logger").await?, "warning", Args::new([text("Ignoring %s plugin at %s: its manifest name '%s' is a bundled plugin's key but the directory is named '%s'; rename the directory to '%s' to override the bundled plugin"), world.get(&manifest, "source").await?, world.get(&manifest, "path").await?, key.clone(), own_dir.clone(), bundled_dir.clone()])).await?;
                    continue;
                }
                world
                    .call(
                        &world.look_up("hermes_cli.plugins_discovery:logger").await?,
                        "info",
                        Args::new([
                            text("Plugin '%s' at %s (%s) shadows the bundled copy at %s"),
                            key.clone(),
                            world.get(&manifest, "path").await?,
                            world.get(&manifest, "source").await?,
                            world.get(&shadowed, "path").await?,
                        ]),
                    )
                    .await?;
            }
            put_item(world, &winners, &key, manifest.clone()).await?;
        }
        Ok(winners.clone())
    })
}

/// `hermes_cli.plugins_discovery:shadowed_bundled_manifests`
fn shadowed_bundled_manifests(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifests = locals.take("manifests");
        let winners = locals.take("winners");
        let bundled = NewDict::default().done();
        let mut each_1 = Each::of(world, &manifests).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let manifest = thing_2;
            if equal(
                world,
                &world.get(&manifest, "source").await?,
                &text("bundled"),
            )
            .await?
            {
                world
                    .call(
                        &bundled,
                        "setdefault",
                        Args::new([
                            call(
                                world,
                                "hermes_cli.plugins_discovery:manifest_key",
                                Args::new([manifest.clone()]),
                            )
                            .await?,
                            manifest.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        let resolved = if winners.is_none() {
            call(
                world,
                "hermes_cli.plugins_discovery:resolve_manifest_winners",
                Args::new([manifests.clone()]),
            )
            .await?
        } else {
            winners.clone()
        };
        Ok({
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(
                world,
                &world.call(&resolved, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let key = part_6;
                let winner = part_7;
                if !((contains(
                    world,
                    &set(world, vec![text("user"), text("project")]).await?,
                    &world.get(&winner, "source").await?,
                )
                .await?)
                    && (contains(world, &bundled, &key).await?))
                {
                    continue;
                }
                new_3.put(
                    key.clone(),
                    Val::tuple([winner.clone(), item(world, &bundled, &key).await?]),
                );
            }
            new_3.done()
        })
    })
}

/// `hermes_cli.plugins_discovery:plugins_in_both_lists`
fn plugins_in_both_lists(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let winners = call(
            world,
            "hermes_cli.plugins_discovery:resolve_manifest_winners",
            Args::new([call(
                world,
                "hermes_cli.plugins_discovery:collect_directory_manifests",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "hermes_cli.plugins_discovery:_get_disabled_plugins",
                    Args::default(),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.plugins_discovery:_get_enabled_plugins",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await?;
        let disabled = part_1;
        let enabled = part_2;
        Ok(list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &world.call(&winners, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let key = part_6;
                let manifest = part_7;
                if !(equal(
                    world,
                    &world
                        .get(
                            &call(
                                world,
                                "hermes_cli.plugins_discovery:gate_manifest",
                                Args::new([
                                    manifest.clone(),
                                    disabled.clone(),
                                    enabled.clone(),
                                    call(world, "builtins:frozenset", Args::new([winners.clone()]))
                                        .await?,
                                ]),
                            )
                            .await?,
                            "error",
                        )
                        .await?,
                    &world
                        .look_up("hermes_cli.plugins_discovery:IN_BOTH_LISTS")
                        .await?,
                )
                .await?)
                {
                    continue;
                }
                all_3.push(key.clone());
            }
            all_3
        }))
    })
}

/// `hermes_cli.plugins_discovery:gate_manifest`
fn gate_manifest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifest = locals.take("manifest");
        let disabled = locals.take("disabled");
        let enabled = locals.take("enabled");
        let keys = locals.take("keys");
        let lookup_key = Shared::of(
            call(
                world,
                "hermes_cli.plugins_discovery:manifest_key",
                Args::new([manifest.clone()]),
            )
            .await?,
        );
        let names = call(
            world,
            "hermes_cli.plugins_discovery:keyed_identity",
            Args::new([
                lookup_key.get(),
                world.get(&manifest, "name").await?,
                keys.clone(),
            ]),
        )
        .await?;
        let placeholder = world.closure(
            "hermes_cli.plugins_discovery:gate_manifest.<locals>._placeholder",
            &[],
            gate_manifest_placeholder,
            vec![
                Param {
                    name: "error",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "level",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "message",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "args",
                    kind: "*",
                    default: None,
                },
                Param {
                    name: "enabled",
                    kind: "=",
                    default: Some(Val::Bool(false)),
                },
            ],
            &[("lookup_key", &lookup_key)],
        );
        let mut error = Val::None;
        if world
            .is_true(
                &op(
                    world,
                    Op::And,
                    &names,
                    &world
                        .look_up("hermes_cli.plugins_discovery:LEGACY_RELAY_PLUGIN_KEYS")
                        .await?,
                )
                .await?,
            )
            .await?
        {
            error = {
                let mut shown_1 = String::new();
                shown_1.push_str("removed — Relay lifecycle is owned by Hermes core; configure a standard user or system Relay plugins.toml, or use ");
                shown_1 += &shown(
                    world,
                    &world
                        .look_up("hermes_cli.plugins_discovery:RELAY_PLUGINS_CONFIG_ENV")
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str(" for an explicit user-file override");
                Val::from(shown_1)
            };
            return world
                .call(
                    &placeholder,
                    "__call__",
                    Args::new([
                        error.clone(),
                        world.look_up("logging:WARNING").await?,
                        text("Refusing to load removed Hermes Relay plugin '%s'; %s"),
                        error.clone(),
                    ]),
                )
                .await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.plugins_discovery:plugin_listed",
                    Args::new([names.clone(), disabled.clone()]),
                )
                .await?,
            )
            .await?
        {
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.plugins_discovery:plugin_listed",
                        Args::new([names.clone(), enabled.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return world.call(&placeholder, "__call__", Args::new([world.look_up("hermes_cli.plugins_discovery:IN_BOTH_LISTS").await?, world.look_up("logging:WARNING").await?, text("Plugin '%s' is listed in both plugins.enabled and plugins.disabled; the disable wins and it will not load — remove it from one of the two lists")])).await;
            }
            return world
                .call(
                    &placeholder,
                    "__call__",
                    Args::new([
                        text("disabled via config"),
                        world.look_up("logging:DEBUG").await?,
                        text("Skipping disabled plugin '%s'"),
                    ]),
                )
                .await;
        }
        if equal(
            world,
            &world.get(&manifest, "kind").await?,
            &text("exclusive"),
        )
        .await?
        {
            return world
                .call(
                    &placeholder,
                    "__call__",
                    Args::new([
                        text("exclusive plugin — activate via <category>.provider config"),
                        world.look_up("logging:DEBUG").await?,
                        text("Skipping '%s' (exclusive, handled by category discovery)"),
                    ]),
                )
                .await;
        }
        if equal(
            world,
            &world.get(&manifest, "kind").await?,
            &text("model-provider"),
        )
        .await?
        {
            return world
                .call(
                    &placeholder,
                    "__call__",
                    Args::new([
                        Val::None,
                        world.look_up("logging:DEBUG").await?,
                        text("Skipping '%s' (model-provider, handled by providers/ discovery)"),
                    ])
                    .with("enabled", Val::Bool(true)),
                )
                .await;
        }
        if equal(
            world,
            &world.get(&manifest, "source").await?,
            &text("bundled"),
        )
        .await?
        {
            if equal(
                world,
                &world.get(&manifest, "kind").await?,
                &text("backend"),
            )
            .await?
            {
                return call(
                    world,
                    "hermes_cli.plugins_discovery:ManifestGate",
                    Args::new([text("load_now")]),
                )
                .await;
            }
            if equal(
                world,
                &world.get(&manifest, "kind").await?,
                &text("platform"),
            )
            .await?
            {
                return call(
                    world,
                    "hermes_cli.plugins_discovery:ManifestGate",
                    Args::new([text("defer")]),
                )
                .await;
            }
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.plugins_discovery:plugin_listed",
                    Args::new([names.clone(), enabled.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return world
                .call(
                    &placeholder,
                    "__call__",
                    Args::new([
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("not enabled in config (run `hermes plugins enable ");
                            shown_2 += &shown(world, &lookup_key.get(), ' ', "").await?;
                            shown_2.push_str("` to activate)");
                            Val::from(shown_2)
                        },
                        world.look_up("logging:DEBUG").await?,
                        text("Skipping '%s' (not in plugins.enabled)"),
                    ]),
                )
                .await;
        }
        if !equal(
            world,
            &world.get(&manifest, "source").await?,
            &text("bundled"),
        )
        .await?
        {
            let installed_plugin_removal = world
                .look_up("hermes_cli.plugins_cmd_catalog:installed_plugin_removal")
                .await?;
            let removed = world
                .call(
                    &installed_plugin_removal,
                    "__call__",
                    Args::new([
                        world.get(&manifest, "name").await?,
                        world.get(&manifest, "path").await?,
                    ]),
                )
                .await?;
            if !removed.is_none() {
                error = {
                    let mut shown_3 = String::new();
                    shown_3.push_str("removed from the Hermes plugin catalog: ");
                    shown_3 += &shown(
                        world,
                        &{
                            let first_4 = world.get(&removed, "reason").await?;
                            if world.is_true(&first_4).await? {
                                first_4
                            } else {
                                text("no reason recorded")
                            }
                        },
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_3)
                };
                return world
                    .call(
                        &placeholder,
                        "__call__",
                        Args::new([
                            error.clone(),
                            world.look_up("logging:WARNING").await?,
                            text("Refusing to load plugin '%s' — %s; run `hermes plugins remove`"),
                            error.clone(),
                        ]),
                    )
                    .await;
            }
        }
        call(
            world,
            "hermes_cli.plugins_discovery:ManifestGate",
            Args::new([text("load")]),
        )
        .await
    })
}

/// `hermes_cli.plugins_discovery:gate_manifest.<locals>._placeholder`
fn gate_manifest_placeholder(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        let level = locals.take("level");
        let message = locals.take("message");
        let args_ = locals.take("args");
        let enabled = locals.take("enabled");
        let lookup_key = locals.shared("lookup_key");
        call(
            world,
            "hermes_cli.plugins_discovery:ManifestGate",
            Args::new([text("placeholder")])
                .with("enabled", enabled.clone())
                .with("error", error.clone())
                .with(
                    "log",
                    Val::tuple({
                        let mut all_1 = Vec::new();
                        all_1.push(level.clone());
                        all_1.push(message.clone());
                        all_1.push(lookup_key.get());
                        all_1.extend(world.items(&args_).await?);
                        all_1
                    }),
                ),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.plugins_discovery:suppress_plugin_discovery",
        suppress_plugin_discovery
    ),
    code!(
        "hermes_cli.plugins_discovery:plugin_discovery_suppressed",
        plugin_discovery_suppressed
    ),
    code!(
        "hermes_cli.plugins_discovery:_select_entry_point_group",
        select_entry_point_group
    ),
    code!(
        "hermes_cli.plugins_discovery:discover_entrypoint_manifests",
        discover_entrypoint_manifests
    ),
    code!(
        "hermes_cli.plugins_discovery:_classify_entrypoint_value_kind",
        classify_entrypoint_value_kind
    ),
    code!(
        "hermes_cli.plugins_discovery:_get_disabled_plugins",
        get_disabled_plugins
    ),
    code!(
        "hermes_cli.plugins_discovery:_get_enabled_plugins",
        get_enabled_plugins
    ),
    code!(
        "hermes_cli.plugins_discovery:plugin_tree_signature",
        plugin_tree_signature
    ),
    code!(
        "hermes_cli.plugins_discovery:scan_directory",
        scan_directory
    ),
    code!(
        "hermes_cli.plugins_discovery:collect_directory_manifests",
        collect_directory_manifests
    ),
    code!(
        "hermes_cli.plugins_discovery:resolve_manifest_winners",
        resolve_manifest_winners
    ),
    code!(
        "hermes_cli.plugins_discovery:shadowed_bundled_manifests",
        shadowed_bundled_manifests
    ),
    code!(
        "hermes_cli.plugins_discovery:plugins_in_both_lists",
        plugins_in_both_lists
    ),
    code!("hermes_cli.plugins_discovery:gate_manifest", gate_manifest),
];
