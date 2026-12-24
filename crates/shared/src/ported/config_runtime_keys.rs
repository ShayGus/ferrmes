//! `hermes_cli.config_runtime_keys` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_runtime_keys:_covered`
fn covered(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let paths = locals.take("paths");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &paths).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let path = thing_4;
                if ((equal(world, &key, &path).await?)
                    || world
                        .is_true(
                            &world
                                .call(
                                    &key,
                                    "startswith",
                                    Args::new([op(world, Op::Add, &path, &text(".")).await?]),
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

/// `hermes_cli.config_runtime_keys:_in_default_config`
fn in_default_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = locals.take("path");
        let default_config = world.look_up("hermes_cli.config:DEFAULT_CONFIG").await?;
        let mut node = default_config.clone();
        let mut each_1 = Each::of(
            world,
            &world.call(&path, "split", Args::new([text(".")])).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let segment = thing_2;
            if !(world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?)
                || (!contains(world, &node, &segment).await?)
            {
                return Ok(Val::Bool(false));
            }
            node = item(world, &node, &segment).await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.config_runtime_keys:_selected_memory_provider_manifest`
fn selected_memory_provider_manifest(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg_get = world.look_up("hermes_cli.config:cfg_get").await?;
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let parse_manifest_file = world
            .look_up("hermes_cli.plugins_manifest:parse_manifest_file")
            .await?;
        let name = world
            .call(
                &cfg_get,
                "__call__",
                Args::new([
                    world
                        .call(&load_config, "__call__", Args::default())
                        .await?,
                    text("memory"),
                    text("provider"),
                ]),
            )
            .await?;
        if !(world
            .is_instance(&name, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&name, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::None);
        }
        let explicitly_disabled = world.look_up("plugins.memory:_explicitly_disabled").await?;
        let find_provider_dir = world.look_up("plugins.memory:find_provider_dir").await?;
        let provider_dir = world
            .call(
                &find_provider_dir,
                "__call__",
                Args::new([world.call(&name, "strip", Args::default()).await?]),
            )
            .await?;
        if provider_dir.is_none()
            || world
                .is_true(
                    &world
                        .call(
                            &explicitly_disabled,
                            "__call__",
                            Args::new([
                                world.call(&name, "strip", Args::default()).await?,
                                provider_dir.clone(),
                            ]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::None);
        }
        let manifest_file = {
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    op(world, Op::Div, &provider_dir, &text("plugin.yaml")).await?,
                    op(world, Op::Div, &provider_dir, &text("plugin.yml")).await?,
                ]),
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let f = thing_4;
                if !(world
                    .is_true(&world.call(&f, "exists", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                found_1 = Some(f.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        };
        Ok(if world.is_true(&manifest_file).await? {
            world
                .call(
                    &parse_manifest_file,
                    "__call__",
                    Args::new([
                        manifest_file.clone(),
                        provider_dir.clone(),
                        text("memory"),
                        text("memory"),
                    ]),
                )
                .await?
        } else {
            Val::None
        })
    })
}

/// `hermes_cli.config_runtime_keys:_active_manifests`
fn active_manifests(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_disabled_plugins = world
            .look_up("hermes_cli.plugins_discovery:_get_disabled_plugins")
            .await?;
        let get_enabled_plugins = world
            .look_up("hermes_cli.plugins_discovery:_get_enabled_plugins")
            .await?;
        let collect_directory_manifests = world
            .look_up("hermes_cli.plugins_discovery:collect_directory_manifests")
            .await?;
        let discover_entrypoint_manifests = world
            .look_up("hermes_cli.plugins_discovery:discover_entrypoint_manifests")
            .await?;
        let gate_manifest = world
            .look_up("hermes_cli.plugins_discovery:gate_manifest")
            .await?;
        let resolve_manifest_winners = world
            .look_up("hermes_cli.plugins_discovery:resolve_manifest_winners")
            .await?;
        let manifest_key = world
            .look_up("hermes_cli.plugins_manifest:manifest_key")
            .await?;
        let requires_hermes_error = world
            .look_up("hermes_cli.plugins_manifest:requires_hermes_error")
            .await?;
        let mut manifests = world
            .call(&collect_directory_manifests, "__call__", Args::default())
            .await?;
        let directory_keys = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &manifests).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let m = thing_3;
                all_1.push(
                    world
                        .call(&manifest_key, "__call__", Args::new([m.clone()]))
                        .await?,
                );
            }
            all_1
        })
        .await?;
        manifests = change(
            world,
            Op::Add,
            &manifests,
            &list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(
                    world,
                    &world
                        .call(&discover_entrypoint_manifests, "__call__", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let m = thing_6;
                    if !(!contains(
                        world,
                        &directory_keys,
                        &world
                            .call(&manifest_key, "__call__", Args::new([m.clone()]))
                            .await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_4.push(m.clone());
                }
                all_4
            }),
        )
        .await?;
        let [part_7, part_8] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&get_disabled_plugins, "__call__", Args::default())
                    .await?,
                world
                    .call(&get_enabled_plugins, "__call__", Args::default())
                    .await?,
            ]),
        )
        .await?;
        let disabled = part_7;
        let enabled = part_8;
        let winners = world
            .call(
                &resolve_manifest_winners,
                "__call__",
                Args::new([manifests.clone()]),
            )
            .await?;
        let mut each_9 = Each::of(
            world,
            &world.call(&winners, "values", Args::default()).await?,
        )
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let manifest = thing_10;
            let verdict = world
                .call(
                    &gate_manifest,
                    "__call__",
                    Args::new([
                        manifest.clone(),
                        disabled.clone(),
                        enabled.clone(),
                        call(world, "builtins:frozenset", Args::new([winners.clone()])).await?,
                    ]),
                )
                .await?;
            if ((!equal(
                world,
                &world.get(&verdict, "action").await?,
                &text("placeholder"),
            )
            .await?)
                || world
                    .is_true(&world.get(&verdict, "enabled").await?)
                    .await?)
                && (world
                    .call(
                        &requires_hermes_error,
                        "__call__",
                        Args::new([manifest.clone()]),
                    )
                    .await?
                    .is_none())
            {
                locals.give(manifest.clone()).await?;
            }
        }
        let memory = call(
            world,
            "hermes_cli.config_runtime_keys:_selected_memory_provider_manifest",
            Args::default(),
        )
        .await?;
        if !memory.is_none() {
            locals.give(memory.clone()).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_runtime_keys:plugin_declared_config_keys`
fn plugin_declared_config_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = call(world, "builtins:set", Args::default()).await?;
        let mut path = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_runtime_keys:_active_manifests",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let manifest = thing_2;
            let mut each_3 = Each::of(world, &world.get(&manifest, "config_keys").await?).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                path = thing_4;
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config_runtime_keys:_in_default_config",
                            Args::new([path.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world.call(&world.look_up("hermes_cli.config_runtime_keys:logger").await?, "debug", Args::new([text("config_keys: ignoring %s from plugin %s (a DEFAULT_CONFIG key)"), path.clone(), world.get(&manifest, "name").await?])).await?;
                } else {
                    world.call(&keys, "add", Args::new([path.clone()])).await?;
                }
            }
        }
        call(world, "builtins:frozenset", Args::new([keys.clone()])).await
    })
}

/// `hermes_cli.config_runtime_keys:is_runtime_read_key`
fn is_runtime_read_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let is_preset_field_path = world
            .look_up("hermes_cli.moa_config:is_preset_field_path")
            .await?;
        let selection_config_keys = world
            .look_up("tools.tool_backend_helpers:selection_config_keys")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &is_preset_field_path,
                        "__call__",
                        Args::new([parts.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let dotted = world
            .call(&text("."), "join", Args::new([parts.clone()]))
            .await?;
        if (contains(
            world,
            &world
                .call(&selection_config_keys, "__call__", Args::default())
                .await?,
            &dotted,
        )
        .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_runtime_keys:_covered",
                        Args::new([
                            dotted.clone(),
                            world
                                .look_up("hermes_cli.config_runtime_keys:CORE_RUNTIME_KEYS")
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "hermes_cli.config_runtime_keys:_covered",
            Args::new([
                dotted.clone(),
                call(
                    world,
                    "hermes_cli.config_runtime_keys:plugin_declared_config_keys",
                    Args::default(),
                )
                .await?,
            ]),
        )
        .await
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.config_runtime_keys:_covered", covered),
    code!(
        "hermes_cli.config_runtime_keys:_in_default_config",
        in_default_config
    ),
    code!(
        "hermes_cli.config_runtime_keys:_selected_memory_provider_manifest",
        selected_memory_provider_manifest
    ),
    code!(
        "hermes_cli.config_runtime_keys:_active_manifests",
        active_manifests
    ),
    code!(
        "hermes_cli.config_runtime_keys:plugin_declared_config_keys",
        plugin_declared_config_keys
    ),
    code!(
        "hermes_cli.config_runtime_keys:is_runtime_read_key",
        is_runtime_read_key
    ),
];
