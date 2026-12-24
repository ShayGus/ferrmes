//! `terminal_backends.plugin_secret_env` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.plugin_secret_env:_manifest_secret_names`
fn manifest_secret_names(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let manifests = locals.take("manifests");
        let editor_schemas = locals.take("editor_schemas");
        let names = call(world, "builtins:set", Args::default()).await?;
        let mut schema = Val::None;
        let mut each_1 = Each::of(world, &manifests).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let manifest = thing_2;
            let mut each_3 = Each::of(
                world,
                &Val::tuple([
                    world.get(&manifest, "config_schema").await?,
                    world
                        .call(
                            &editor_schemas,
                            "get",
                            Args::new([
                                world.get(&manifest, "path").await?,
                                NewDict::default().done(),
                            ]),
                        )
                        .await?,
                ]),
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                schema = thing_4;
                world
                    .call(
                        &names,
                        "update",
                        Args::new([list({
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(
                                world,
                                &world.call(&schema, "items", Args::default()).await?,
                            )
                            .await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let [part_8, part_9] = unpack(world, &thing_7).await?;
                                let key = part_8;
                                let spec = part_9;
                                if !(equal(
                                    world,
                                    &call(
                                        world,
                                        "terminal_backends.plugin_secret_env:_field_type",
                                        Args::new([spec.clone()]),
                                    )
                                    .await?,
                                    &text("secret"),
                                )
                                .await?)
                                {
                                    continue;
                                }
                                all_5.push(
                                    call(
                                        world,
                                        "terminal_backends.plugin_secret_env:secret_env_name",
                                        Args::new([
                                            {
                                                let first_10 = world.get(&manifest, "key").await?;
                                                if world.is_true(&first_10).await? {
                                                    first_10
                                                } else {
                                                    world.get(&manifest, "name").await?
                                                }
                                            },
                                            key.clone(),
                                            spec.clone(),
                                        ]),
                                    )
                                    .await?,
                                );
                            }
                            all_5
                        })]),
                    )
                    .await?;
            }
            if !equal(
                world,
                &world.get(&manifest, "kind").await?,
                &text("platform"),
            )
            .await?
            {
                world.call(&names, "update", Args::new([list({ let mut all_11 = Vec::new();
let mut each_12 = Each::of(world, &call(world, "terminal_backends.plugin_secret_env:_platform_manifest_env_entries", Args::new([{ let new_14 = NewDict::default();
new_14.put(text("requires_env"), world.get(&manifest, "requires_env").await?);
new_14.done() }]).with("optional", Val::Bool(false))).await?).await?;
while let Some(thing_13) = each_12.next(world).await? {
let [part_15, part_16, part_17] = unpack(world, &thing_13).await?;
let name = part_15;
let _shaped = part_16;
let meta = part_17;
if !(world.is_true(&world.call(&meta, "get", Args::new([text("password")])).await?).await? || world.is_true(&world.call(&meta, "get", Args::new([text("secret")])).await?).await?) { continue; }
all_11.push(name.clone());
}
all_11 })])).await?;
            }
        }
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_18 = Vec::new();
                let mut each_19 = Each::of(world, &names).await?;
                while let Some(thing_20) = each_19.next(world).await? {
                    let name = thing_20;
                    all_18.push(world.call(&name, "upper", Args::default()).await?);
                }
                all_18
            })]),
        )
        .await
    })
}

/// `terminal_backends.plugin_secret_env:_manifest_stamp`
fn manifest_stamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let root = locals.take("root");
        let depth = locals.take("depth");
        let mut children = Val::None;
        let mut done_1 = block(async {
            let scope_2 = call(world, "os:scandir", Args::new([root.clone()])).await?;
            let entered_4 = enter(world, &scope_2).await?;
            let done_3 = block(async {
                let it = entered_4;
                children = call(
                    world,
                    "builtins:sorted",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &it).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let entry = thing_7;
                            if !(!(world
                                .is_true(
                                    &call(
                                        world,
                                        "terminal_backends.plugin_secret_env:is_skipped_plugin_dir",
                                        Args::new([world.get(&entry, "name").await?]),
                                    )
                                    .await?,
                                )
                                .await?)
                                && world
                                    .is_true(&world.call(&entry, "is_dir", Args::default()).await?)
                                    .await?)
                            {
                                continue;
                            }
                            all_5.push(world.get(&entry, "path").await?);
                        }
                        all_5
                    })]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_2, done_3).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([])));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let stamp = list(vec![]);
        let mut file_name = Val::None;
        let mut each_9 = Each::of(world, &children).await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let child = thing_10;
            let sigs = list(vec![]);
            let mut each_11 = Each::of(
                world,
                &world
                    .look_up("terminal_backends.plugin_secret_env:_MANIFEST_FILES")
                    .await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                file_name = thing_12;
                let mut done_13 = block(async {
                    world
                        .call(
                            &sigs,
                            "append",
                            Args::new([Val::tuple([
                                file_name.clone(),
                                call(
                                    world,
                                    "terminal_backends.plugin_secret_env:file_signature",
                                    Args::new([call(
                                        world,
                                        "os:stat",
                                        Args::new([call(
                                            world,
                                            "posixpath:join",
                                            Args::new([child.clone(), file_name.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?]),
                                )
                                .await?,
                            ])]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_14) = &done_13 {
                    let error_14 = error_14.clone();
                    if takes(world, &error_14, &world.name("builtins:OSError")?).await? {
                        done_13 = block(async {
                            return Ok(Flow::Continue);
                        })
                        .await;
                    }
                }
                match done_13? {
                    Flow::Next => {}
                    Flow::Return(value) => return Ok(value),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
            }
            if world.is_true(&sigs).await? {
                world
                    .call(
                        &stamp,
                        "append",
                        Args::new([Val::tuple([
                            child.clone(),
                            call(world, "builtins:tuple", Args::new([sigs.clone()])).await?,
                        ])]),
                    )
                    .await?;
            } else if equal(world, &depth, &Val::Int(0)).await? {
                world
                    .call(
                        &stamp,
                        "extend",
                        Args::new([call(
                            world,
                            "terminal_backends.plugin_secret_env:_manifest_stamp",
                            Args::new([child.clone(), Val::Int(1)]),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        call(world, "builtins:tuple", Args::new([stamp.clone()])).await
    })
}

/// `terminal_backends.plugin_secret_env:plugin_secret_env`
fn plugin_secret_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &call(
                    world,
                    "terminal_backends.plugin_secret_env:safe_worker_enabled",
                    Args::default(),
                )
                .await?,
            )
            .await?
        {
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        let home = call(
            world,
            "terminal_backends.plugin_secret_env:get_hermes_home",
            Args::default(),
        )
        .await?;
        let root = call(
            world,
            "builtins:str",
            Args::new([op(world, Op::Div, &home, &text("plugins")).await?]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                call(
                    world,
                    "terminal_backends.plugin_secret_env:hermes_home_key",
                    Args::new([home.clone()]),
                )
                .await?,
                call(
                    world,
                    "terminal_backends.plugin_secret_env:_manifest_stamp",
                    Args::new([root.clone()]),
                )
                .await?,
            ]),
        )
        .await?;
        let key = part_1;
        let stamp = part_2;
        let cached = world
            .call(
                &world
                    .look_up("terminal_backends.plugin_secret_env:_HOME_CACHE")
                    .await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if !cached.is_none()
            && (equal(world, &item(world, &cached, &Val::Int(0)).await?, &stamp).await?)
        {
            return item(world, &cached, &Val::Int(1)).await;
        }
        let manifests = call(
            world,
            "terminal_backends.plugin_secret_env:scan_directory",
            Args::new([
                call(
                    world,
                    "terminal_backends.plugin_secret_env:Path",
                    Args::new([root.clone()]),
                )
                .await?,
                text("user"),
            ]),
        )
        .await?;
        let editor_schemas = {
            let new_3 = NewDict::default();
            let mut each_4 = Each::of(world, &stamp).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let path = part_6;
                let sigs = part_7;
                if !(equal(
                    world,
                    &set(world, {
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(world, &sigs).await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let [part_11, part_12] = unpack(world, &thing_10).await?;
                            let name = part_11;
                            let _unused = part_12;
                            all_8.push(name.clone());
                        }
                        all_8
                    })
                    .await?,
                    &set(world, vec![text("plugin.yml"), text("plugin.json")]).await?,
                )
                .await?)
                {
                    continue;
                }
                new_3.put(
                    path.clone(),
                    call(
                        world,
                        "terminal_backends.plugin_secret_env:_manifest_config_schema",
                        Args::new([call(
                            world,
                            "terminal_backends.plugin_secret_env:Path",
                            Args::new([path.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                );
            }
            new_3.done()
        };
        let names = call(
            world,
            "terminal_backends.plugin_secret_env:_manifest_secret_names",
            Args::new([manifests.clone(), editor_schemas.clone()]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:all",
                    Args::new([world
                        .call(&editor_schemas, "values", Args::default())
                        .await?]),
                )
                .await?,
            )
            .await?
            && (equal(
                world,
                &set(world, {
                    let mut all_14 = Vec::new();
                    let mut each_15 = Each::of(world, &manifests).await?;
                    while let Some(thing_16) = each_15.next(world).await? {
                        let m = thing_16;
                        all_14.push(world.get(&m, "path").await?);
                    }
                    all_14
                })
                .await?,
                &set(world, {
                    let mut all_17 = Vec::new();
                    let mut each_18 = Each::of(world, &stamp).await?;
                    while let Some(thing_19) = each_18.next(world).await? {
                        let [part_20, part_21] = unpack(world, &thing_19).await?;
                        let directory = part_20;
                        let _unused = part_21;
                        all_17.push(directory.clone());
                    }
                    all_17
                })
                .await?,
            )
            .await?)
        {
            let new_13 = Val::tuple([stamp.clone(), names.clone()]);
            put_item(
                world,
                &world
                    .look_up("terminal_backends.plugin_secret_env:_HOME_CACHE")
                    .await?,
                &key,
                new_13,
            )
            .await?;
        }
        Ok(names.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "terminal_backends.plugin_secret_env:_manifest_secret_names",
        manifest_secret_names
    ),
    code!(
        "terminal_backends.plugin_secret_env:_manifest_stamp",
        manifest_stamp
    ),
    code!(
        "terminal_backends.plugin_secret_env:plugin_secret_env",
        plugin_secret_env
    ),
];
