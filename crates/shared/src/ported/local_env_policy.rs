//! `terminal_backends.local_env_policy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `terminal_backends.local_env_policy:_secret_source_bootstrap_env`
fn secret_source_bootstrap_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let secrets_cfg = locals.take("secrets_cfg");
        call(
            world,
            "terminal_backends.local_env_policy:bootstrap_token_names",
            Args::new([{
                let first_1 = secrets_cfg.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_bootstrap_token_env_now`
fn bootstrap_token_env_now(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = world
            .look_up("terminal_backends.local_env_policy:_BOOTSTRAP_TOKEN_ENV_LOCK")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut raw = call(
                world,
                "terminal_backends.local_env_policy:read_raw_config_readonly",
                Args::default(),
            )
            .await?;
            let failed = Val::Bool(
                world
                    .is_instance(
                        &raw,
                        &world
                            .look_up("terminal_backends.local_env_policy:FailedConfigRead")
                            .await?,
                    )
                    .await?,
            );
            if world.is_true(&failed).await? {
                raw = call(
                    world,
                    "terminal_backends.local_env_policy:_raw_config_behind_effective",
                    Args::default(),
                )
                .await?;
            }
            let secrets_cfg = if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&raw, "get", Args::new([text("secrets")]))
                    .await?
            } else {
                Val::None
            };
            let mut names = call(
                world,
                "builtins:frozenset",
                Args::new([list({
                    let mut all_3 = Vec::new();
                    let mut each_4 = Each::of(
                        world,
                        &call(
                            world,
                            "terminal_backends.local_env_policy:_secret_source_bootstrap_env",
                            Args::new([secrets_cfg.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let name = thing_5;
                        all_3.push(world.call(&name, "upper", Args::default()).await?);
                    }
                    all_3
                })]),
            )
            .await?;
            let key = call(
                world,
                "terminal_backends.local_env_policy:hermes_home_key",
                Args::default(),
            )
            .await?;
            if world.is_true(&failed).await? {
                names = change(
                    world,
                    Op::Or,
                    &names,
                    &world
                        .call(
                            &world
                                .look_up(
                                    "terminal_backends.local_env_policy:_BOOTSTRAP_TOKEN_ENV_KNOWN",
                                )
                                .await?,
                            "get",
                            Args::new([
                                key.clone(),
                                call(world, "builtins:frozenset", Args::default()).await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            }
            let new_6 = names.clone();
            put_item(
                world,
                &world
                    .look_up("terminal_backends.local_env_policy:_BOOTSTRAP_TOKEN_ENV_KNOWN")
                    .await?,
                &key,
                new_6,
            )
            .await?;
            return Ok(Flow::Return(names.clone()));
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `terminal_backends.local_env_policy:_per_call_secret_env`
fn per_call_secret_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &call(
                    world,
                    "terminal_backends.local_env_policy:_registered_adapter_secret_env",
                    Args::default(),
                )
                .await?,
                &call(
                    world,
                    "terminal_backends.local_env_policy:_home_declared_key_env",
                    Args::default(),
                )
                .await?,
            )
            .await?,
            &call(
                world,
                "terminal_backends.local_env_policy:_bootstrap_token_env_now",
                Args::default(),
            )
            .await?,
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_left_core_env`
fn left_core_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let secrets_only = locals.take("secrets_only");
        let left_core = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE")
            .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &left_core).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let feature = thing_3;
                    let mut each_4 = Each::of(
                        world,
                        &op(
                            world,
                            Op::Add,
                            &world.get(&feature, "secret_env").await?,
                            &if world.is_true(&secrets_only).await? {
                                Val::tuple([])
                            } else {
                                world.get(&feature, "private_env").await?
                            },
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_5) = each_4.next(world).await? {
                        let name = thing_5;
                        all_1.push(name.clone());
                    }
                }
                all_1
            })]),
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_build_provider_env_blocklist`
fn build_provider_env_blocklist(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let blocked = op(
            world,
            Op::Or,
            &op(
                world,
                Op::Or,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world
                        .look_up(
                            "terminal_backends.local_env_policy:_STATIC_PROVIDER_ENV_BLOCKLIST",
                        )
                        .await?]),
                )
                .await?,
                &call(
                    world,
                    "terminal_backends.local_env_policy:_left_core_env",
                    Args::default().with("secrets_only", Val::Bool(false)),
                )
                .await?,
            )
            .await?,
            &call(
                world,
                "terminal_backends.local_env_policy:_secret_source_bootstrap_env",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let mut done_1 = block(async {
let provider_registry = world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?;
let mut each_2 = Each::of(world, &world.call(&provider_registry, "values", Args::default()).await?).await?;
while let Some(thing_3) = each_2.next(world).await? {
let pconfig = thing_3;
world.call(&blocked, "update", Args::new([world.get(&pconfig, "api_key_env_vars").await?])).await?;
if equal(world, &world.get(&pconfig, "auth_type").await?, &text("aws_sdk")).await? {
world.call(&blocked, "update", Args::new([world.look_up("terminal_backends.local_env_policy:_AWS_SDK_CREDENTIAL_ENV_VARS").await?])).await?;
}
if world.is_true(&world.get(&pconfig, "base_url_env_var").await?).await? {
world.call(&blocked, "add", Args::new([world.get(&pconfig, "base_url_env_var").await?])).await?;
}
}
Ok(Flow::Next)
}).await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut done_5 = block(async {
            let optional_env_vars = world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?;
            let mut each_6 = Each::of(
                world,
                &world
                    .call(&optional_env_vars, "items", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let name = part_8;
                let metadata = part_9;
                let category = world
                    .call(&metadata, "get", Args::new([text("category")]))
                    .await?;
                if (contains(
                    world,
                    &set(world, vec![text("tool"), text("messaging")]).await?,
                    &category,
                )
                .await?)
                    || ((equal(world, &category, &text("setting")).await?)
                        && world
                            .is_true(
                                &world
                                    .call(&metadata, "get", Args::new([text("password")]))
                                    .await?,
                            )
                            .await?)
                {
                    world
                        .call(&blocked, "add", Args::new([name.clone()]))
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_10) = &done_5 {
            let error_10 = error_10.clone();
            if takes(world, &error_10, &world.name("builtins:ImportError")?).await? {
                done_5 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(
                &blocked,
                "discard",
                Args::new([text("CLAUDE_CODE_OAUTH_TOKEN")]),
            )
            .await?;
        call(world, "builtins:frozenset", Args::new([blocked.clone()])).await
    })
}

/// `terminal_backends.local_env_policy:_build_adapter_secret_env`
fn build_adapter_secret_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let core_declared_env_names = world
            .look_up("hermes_cli.config:CORE_DECLARED_ENV_NAMES")
            .await?;
        let optional_env_vars = world.look_up("hermes_cli.config:OPTIONAL_ENV_VARS").await?;
        let platform_secret_env_suffixes = world
            .look_up("hermes_cli.config:PLATFORM_SECRET_ENV_SUFFIXES")
            .await?;
        let platform_manifest_secret_envs = world
            .look_up("hermes_cli.config:platform_manifest_secret_envs")
            .await?;
        let config_env_table_keys = world
            .look_up("hermes_cli.profile_channels:config_env_table_keys")
            .await?;
        let mut names = set(
            world,
            vec![
                text("MSGRAPH_CLIENT_SECRET"),
                text("MSGRAPH_WEBHOOK_CLIENT_STATE"),
                text("QQ_STT_API_KEY"),
                text("QQ_CLIENT_SECRET"),
                text("FEISHU_ENCRYPT_KEY"),
                text("FEISHU_VERIFICATION_TOKEN"),
                text("YUANBAO_APP_KEY"),
            ],
        )
        .await?;
        world
            .call(
                &names,
                "update",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(
                        world,
                        &world
                            .call(&optional_env_vars, "items", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let name = part_4;
                        let meta = part_5;
                        if !((contains(world, &core_declared_env_names, &name).await?)
                            && (equal(
                                world,
                                &world
                                    .call(&meta, "get", Args::new([text("category")]))
                                    .await?,
                                &text("messaging"),
                            )
                            .await?)
                            && world
                                .is_true(
                                    &world
                                        .call(&meta, "get", Args::new([text("password")]))
                                        .await?,
                                )
                                .await?)
                        {
                            continue;
                        }
                        all_1.push(world.call(&name, "upper", Args::default()).await?);
                    }
                    all_1
                })]),
            )
            .await?;
        names = change(
            world,
            Op::Or,
            &names,
            &world
                .call(
                    &platform_manifest_secret_envs,
                    "__call__",
                    Args::default()
                        .with("source", text("bundled"))
                        .with("strict", Val::Bool(true)),
                )
                .await?,
        )
        .await?;
        world
            .call(
                &names,
                "update",
                Args::new([list({
                    let mut all_6 = Vec::new();
                    let mut each_7 = Each::of(
                        world,
                        &world
                            .call(&config_env_table_keys, "__call__", Args::default())
                            .await?,
                    )
                    .await?;
                    while let Some(thing_8) = each_7.next(world).await? {
                        let n = thing_8;
                        if !(world
                            .is_true(
                                &world
                                    .call(
                                        &world.call(&n, "upper", Args::default()).await?,
                                        "endswith",
                                        Args::new([platform_secret_env_suffixes.clone()]),
                                    )
                                    .await?,
                            )
                            .await?)
                        {
                            continue;
                        }
                        all_6.push(world.call(&n, "upper", Args::default()).await?);
                    }
                    all_6
                })]),
            )
            .await?;
        let left_core = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE")
            .await?;
        world
            .call(
                &names,
                "update",
                Args::new([list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(world, &left_core).await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let feature = thing_11;
                        if !(world
                            .is_true(&world.get(&feature, "platform").await?)
                            .await?)
                        {
                            continue;
                        }
                        let mut each_12 =
                            Each::of(world, &world.get(&feature, "secret_env").await?).await?;
                        while let Some(thing_13) = each_12.next(world).await? {
                            let name = thing_13;
                            all_9.push(name.clone());
                        }
                    }
                    all_9
                })]),
            )
            .await?;
        call(world, "builtins:frozenset", Args::new([names.clone()])).await
    })
}

/// `terminal_backends.local_env_policy:_home_adapter_secret_env`
fn home_adapter_secret_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_manifest_secret_scan = world
            .look_up("hermes_cli.config:platform_manifest_secret_scan")
            .await?;
        let platform_manifest_stamp = world
            .look_up("hermes_cli.config:platform_manifest_stamp")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let home = world
            .call(&get_hermes_home, "__call__", Args::default())
            .await?;
        let [part_1, part_2] = unpack(
            world,
            &Val::tuple([
                world
                    .call(&hermes_home_key, "__call__", Args::new([home.clone()]))
                    .await?,
                world
                    .call(
                        &platform_manifest_stamp,
                        "__call__",
                        Args::new([home.clone()]),
                    )
                    .await?,
            ]),
        )
        .await?;
        let key = part_1;
        let stamp = part_2;
        let mut cached = world
            .call(
                &world
                    .look_up("terminal_backends.local_env_policy:_HOME_ADAPTER_SECRET_CACHE")
                    .await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if cached.is_none()
            || (item(world, &cached, &Val::Int(0)).await?.is_none())
            || (!equal(world, &item(world, &cached, &Val::Int(0)).await?, &stamp).await?)
        {
            let [part_3, part_4] = unpack(
                world,
                &world
                    .call(
                        &platform_manifest_secret_scan,
                        "__call__",
                        Args::new([home.clone()]),
                    )
                    .await?,
            )
            .await?;
            let mut names = part_3;
            let complete = part_4;
            names = change(
                world,
                Op::Sub,
                &names,
                &world
                    .look_up("terminal_backends.local_env_policy:_ADAPTER_SECRET_ENV")
                    .await?,
            )
            .await?;
            if !world.is_true(&complete).await? && !cached.is_none() {
                names = change(
                    world,
                    Op::Or,
                    &names,
                    &item(world, &cached, &Val::Int(1)).await?,
                )
                .await?;
            }
            cached = Val::tuple([
                if world.is_true(&complete).await? {
                    stamp.clone()
                } else {
                    Val::None
                },
                names.clone(),
            ]);
            let new_5 = cached.clone();
            put_item(
                world,
                &world
                    .look_up("terminal_backends.local_env_policy:_HOME_ADAPTER_SECRET_CACHE")
                    .await?,
                &key,
                new_5,
            )
            .await?;
        }
        item(world, &cached, &Val::Int(1)).await
    })
}

/// `terminal_backends.local_env_policy:_registry_adapter_secret_env`
fn registry_adapter_secret_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_registry = world
            .look_up("gateway.platform_registry:platform_registry")
            .await?;
        let platform_secret_env_suffixes = world
            .look_up("hermes_cli.config:PLATFORM_SECRET_ENV_SUFFIXES")
            .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .call(&platform_registry, "required_env_names", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let n = thing_3;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &world.call(&n, "upper", Args::default()).await?,
                                    "endswith",
                                    Args::new([platform_secret_env_suffixes.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(world.call(&n, "upper", Args::default()).await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_registered_adapter_secret_env`
fn registered_adapter_secret_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Or,
            &call(
                world,
                "terminal_backends.local_env_policy:_registry_adapter_secret_env",
                Args::default(),
            )
            .await?,
            &call(
                world,
                "terminal_backends.local_env_policy:_home_adapter_secret_env",
                Args::default(),
            )
            .await?,
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_home_declared_key_env`
fn home_declared_key_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let failedconfigread = world.look_up("hermes_cli.config:FailedConfigRead").await?;
        let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
        let read_raw_config_readonly = world
            .look_up("hermes_cli.config:read_raw_config_readonly")
            .await?;
        let load_newest_good_backup = world
            .look_up("hermes_cli.config_backups:load_newest_good_backup")
            .await?;
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let key = world
            .call(&hermes_home_key, "__call__", Args::default())
            .await?;
        let raw = world
            .call(&read_raw_config_readonly, "__call__", Args::default())
            .await?;
        let mut cached = world
            .call(
                &world
                    .look_up("terminal_backends.local_env_policy:_HOME_DECLARED_KEY_ENV_CACHE")
                    .await?,
                "get",
                Args::new([key.clone()]),
            )
            .await?;
        if cached.is_none() || (!is_same(&item(world, &cached, &Val::Int(0)).await?, &raw)) {
            let failed = Val::Bool(world.is_instance(&raw, &failedconfigread).await?);
            let source = if world.is_true(&failed).await? {
                {
                    let first_1 = world
                        .call(
                            &load_newest_good_backup,
                            "__call__",
                            Args::new([world
                                .call(&get_config_path, "__call__", Args::default())
                                .await?]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                }
            } else {
                raw.clone()
            };
            let pointers = call(
                world,
                "terminal_backends.local_env_policy:_config_declared_key_envs",
                Args::new([{
                    let new_2 = NewDict::default();
                    let mut each_3 =
                        Each::of(world, &world.call(&source, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_4) = each_3.next(world).await? {
                        let [part_5, part_6] = unpack(world, &thing_4).await?;
                        let k = part_5;
                        let v = part_6;
                        if !(!equal(world, &k, &text("mcp_servers")).await?) {
                            continue;
                        }
                        new_2.put(k.clone(), v.clone());
                    }
                    new_2.done()
                }]),
            )
            .await?;
            let mut names = call(
                world,
                "builtins:frozenset",
                Args::new([list({
                    let mut all_7 = Vec::new();
                    let mut each_8 = Each::of(
                        world,
                        &op(
                            world,
                            Op::Or,
                            &pointers,
                            &call(
                                world,
                                "terminal_backends.local_env_policy:_config_credential_env_refs",
                                Args::new([source.clone()]),
                            )
                            .await?,
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_9) = each_8.next(world).await? {
                        let n = thing_9;
                        all_7.push(world.call(&n, "upper", Args::default()).await?);
                    }
                    all_7
                })]),
            )
            .await?;
            let mut templates = call(
                world,
                "builtins:frozenset",
                Args::new([list({
                    let mut all_10 = Vec::new();
                    let mut each_11 = Each::of(world, &pointers).await?;
                    while let Some(thing_12) = each_11.next(world).await? {
                        let p = thing_12;
                        if !(contains(world, &p, &text("${")).await?) {
                            continue;
                        }
                        all_10.push(p.clone());
                    }
                    all_10
                })]),
            )
            .await?;
            if world.is_true(&failed).await? && !cached.is_none() {
                let [part_13, part_14] = unpack(
                    world,
                    &Val::tuple([
                        op(
                            world,
                            Op::Or,
                            &names,
                            &item(world, &cached, &Val::Int(1)).await?,
                        )
                        .await?,
                        op(
                            world,
                            Op::Or,
                            &templates,
                            &item(world, &cached, &Val::Int(2)).await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
                names = part_13;
                templates = part_14;
            }
            let value_15 = Val::tuple([
                if world.is_true(&failed).await? {
                    Val::None
                } else {
                    raw.clone()
                },
                names.clone(),
                templates.clone(),
            ]);
            cached = value_15.clone();
            let new_16 = value_15.clone();
            put_item(
                world,
                &world
                    .look_up("terminal_backends.local_env_policy:_HOME_DECLARED_KEY_ENV_CACHE")
                    .await?,
                &key,
                new_16,
            )
            .await?;
        }
        op(
            world,
            Op::Or,
            &item(world, &cached, &Val::Int(1)).await?,
            &call(
                world,
                "terminal_backends.local_env_policy:_expanded_key_env_pointers",
                Args::new([item(world, &cached, &Val::Int(2)).await?]),
            )
            .await?,
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_expanded_key_env_pointers`
fn expanded_key_env_pointers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let templates = locals.take("templates");
        if !world.is_true(&templates).await? {
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        let expand_env_vars = world.look_up("hermes_cli.config:_expand_env_vars").await?;
        let expanded = world
            .iterator(&list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &templates).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let t = thing_3;
                    all_1.push(
                        world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([world
                                        .call(&expand_env_vars, "__call__", Args::new([t.clone()]))
                                        .await?]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    );
                }
                all_1
            }))
            .await?;
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &expanded).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let n = thing_6;
                    if !(world.is_true(&n).await? && (!contains(world, &n, &text("${")).await?)) {
                        continue;
                    }
                    all_4.push(world.call(&n, "upper", Args::default()).await?);
                }
                all_4
            })]),
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_is_provider_env_blocklisted`
fn is_provider_env_blocklisted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut registered = locals.take("_registered");
        let upper = world.call(&name, "upper", Args::default()).await?;
        if (contains(
            world,
            &world
                .look_up("terminal_backends.local_env_policy:_HERMES_PROVIDER_ENV_BLOCKLIST")
                .await?,
            &name,
        )
        .await?)
            || (contains(
                world,
                &world
                    .look_up("terminal_backends.local_env_policy:_HERMES_PROVIDER_ENV_BLOCKLIST")
                    .await?,
                &upper,
            )
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        if registered.is_none() {
            registered = call(
                world,
                "terminal_backends.local_env_policy:_per_call_secret_env",
                Args::default(),
            )
            .await?;
        }
        if contains(world, &registered, &upper).await? {
            return Ok(Val::Bool(true));
        }
        let base = world
            .call(
                &world
                    .look_up("terminal_backends.local_env_policy:_NUMBERED_SIBLING_RE")
                    .await?,
                "sub",
                Args::new([text(""), upper.clone()]),
            )
            .await?;
        Ok({
            let first_1 = Val::Bool(!equal(world, &base, &upper).await?);
            if world.is_true(&first_1).await? {
                Val::Bool(
                    (contains(
                        world,
                        &world
                            .look_up(
                                "terminal_backends.local_env_policy:_HERMES_PROVIDER_ENV_BLOCKLIST",
                            )
                            .await?,
                        &base,
                    )
                    .await?)
                        || (contains(world, &registered, &base).await?),
                )
            } else {
                first_1
            }
        })
    })
}

/// `terminal_backends.local_env_policy:_matches_terminal_first_party_prefix`
fn matches_terminal_first_party_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        world
            .call(
                &world.call(&name, "upper", Args::default()).await?,
                "startswith",
                Args::new([world
                    .look_up(
                        "terminal_backends.local_env_policy:_TERMINAL_FIRST_PARTY_ENV_PREFIXES",
                    )
                    .await?]),
            )
            .await
    })
}

/// `terminal_backends.local_env_policy:_buzz_terminal_context_active`
fn buzz_terminal_context_active(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("BUZZ_MANAGED_AGENT")]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            let get_session_env = world
                .look_up("gateway.session_context:get_session_env")
                .await?;
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &world
                                        .call(
                                            &get_session_env,
                                            "__call__",
                                            Args::new([text("HERMES_SESSION_PLATFORM"), text("")]),
                                        )
                                        .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &text("buzz"),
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

/// `terminal_backends.local_env_policy:_is_terminal_first_party_env`
fn is_terminal_first_party_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let first_1 = call(
                world,
                "terminal_backends.local_env_policy:_matches_terminal_first_party_prefix",
                Args::new([name.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "terminal_backends.local_env_policy:_buzz_terminal_context_active",
                    Args::default(),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `terminal_backends.local_env_policy:carry_gateway_profile_pin`
fn carry_gateway_profile_pin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        if world
            .is_true(
                &world
                    .call(&env, "get", Args::new([text("HERMES_SUPERVISED_CHILD")]))
                    .await?,
            )
            .await?
            || (contains(
                world,
                &set(
                    world,
                    vec![text("1"), text("true"), text("yes"), text("on")],
                )
                .await?,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([world
                                        .call(
                                            &env,
                                            "get",
                                            Args::new([
                                                text("HERMES_GATEWAY_EXTERNAL_SUPERVISOR"),
                                                text(""),
                                            ]),
                                        )
                                        .await?]),
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
        {
            let new_1 = text("1");
            put_item(
                world,
                &env,
                &world
                    .look_up("terminal_backends.local_env_policy:GATEWAY_PROFILE_PIN_ENV")
                    .await?,
                new_1,
            )
            .await?;
        }
        Ok(env.clone())
    })
}

/// `terminal_backends.local_env_policy:strip_supervised_process_identity`
fn strip_supervised_process_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        call(
            world,
            "terminal_backends.local_env_policy:carry_gateway_profile_pin",
            Args::new([env.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(world, &list({ let mut all_3 = Vec::new();
let mut each_4 = Each::of(world, &env).await?;
while let Some(thing_5) = each_4.next(world).await? {
let k = thing_5;
if !(contains(world, &world.look_up("terminal_backends.local_env_policy:_SUPERVISED_PROCESS_IDENTITY_FOLDED").await?, &world.call(&k, "upper", Args::default()).await?).await?) { continue; }
all_3.push(k.clone());
}
all_3 })).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            remove_item(world, &env, &key).await?;
        }
        Ok(env.clone())
    })
}

/// `terminal_backends.local_env_policy:_is_hermes_internal_secret`
fn is_hermes_internal_secret(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let upper = world.call(&key, "upper", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(
                        &upper,
                        "startswith",
                        Args::new([world
                            .look_up("terminal_backends.local_env_policy:BRIDGED_ENV_MARKER_PREFIX")
                            .await?]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        if world
            .is_true(
                &world
                    .call(&upper, "startswith", Args::new([text("AUXILIARY_")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(
                            &upper,
                            "endswith",
                            Args::new([Val::tuple([text("_API_KEY"), text("_BASE_URL")])]),
                        )
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        if (contains(
            world,
            &set(
                world,
                vec![
                    text("HERMES_MODEL_API_KEY"),
                    text("HERMES_DELEGATION_API_KEY"),
                ],
            )
            .await?,
            &upper,
        )
        .await?)
            || (world
                .is_true(
                    &world
                        .call(
                            &upper,
                            "startswith",
                            Args::new([Val::tuple([
                                text("HERMES_CUSTOM_"),
                                text("HERMES_PROVIDER_"),
                            ])]),
                        )
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &world
                            .call(&upper, "endswith", Args::new([text("_API_KEY")]))
                            .await?,
                    )
                    .await?)
        {
            return Ok(Val::Bool(true));
        }
        Ok({
            let first_1 = world
                .call(&upper, "startswith", Args::new([text("GATEWAY_RELAY_")]))
                .await?;
            if world.is_true(&first_1).await? {
                world
                    .call(
                        &upper,
                        "endswith",
                        Args::new([Val::tuple([text("_SECRET"), text("_KEY"), text("_TOKEN")])]),
                    )
                    .await?
            } else {
                first_1
            }
        })
    })
}

/// `terminal_backends.local_env_policy:_snake_field`
fn snake_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        call(
            world,
            "re:sub",
            Args::new([
                text("(?<=[a-z0-9])(?=[A-Z])"),
                text("_"),
                call(world, "builtins:str", Args::new([key.clone()])).await?,
            ]),
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_config_declared_key_envs`
fn config_declared_key_envs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        if world
            .is_instance(&node, &world.name("builtins:list")?)
            .await?
        {
            return world.call(&call(world, "builtins:set", Args::default()).await?, "union", Args::default().all(&world.iterator(&list({ let mut all_1 = Vec::new();
let mut each_2 = Each::of(world, &node).await?;
while let Some(thing_3) = each_2.next(world).await? {
let item_ = thing_3;
all_1.push(call(world, "terminal_backends.local_env_policy:_config_declared_key_envs", Args::new([item_.clone()])).await?);
}
all_1 })).await?, world).await?).await;
        }
        if !(world
            .is_instance(&node, &world.name("builtins:dict")?)
            .await?)
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let names = set(world, { let mut all_4 = Vec::new();
let mut each_5 = Each::of(world, &world.call(&node, "items", Args::default()).await?).await?;
while let Some(thing_6) = each_5.next(world).await? {
let [part_7, part_8] = unpack(world, &thing_6).await?;
let k = part_7;
let v = part_8;
if !(world.is_instance(&v, &world.name("builtins:str")?).await? && world.is_true(&world.call(&world.look_up("terminal_backends.local_env_policy:_CONFIG_KEY_ENV_FIELD_RE").await?, "search", Args::new([call(world, "terminal_backends.local_env_policy:_snake_field", Args::new([k.clone()])).await?])).await?).await?) { continue; }
all_4.push(world.call(&call(world, "builtins:str", Args::new([v.clone()])).await?, "strip", Args::default()).await?);
}
all_4 }).await?;
        world.call(&names, "discard", Args::new([text("")])).await?;
        world.call(&names, "union", Args::default().all(&world.iterator(&list({ let mut all_9 = Vec::new();
let mut each_10 = Each::of(world, &world.call(&node, "values", Args::default()).await?).await?;
while let Some(thing_11) = each_10.next(world).await? {
let value = thing_11;
all_9.push(call(world, "terminal_backends.local_env_policy:_config_declared_key_envs", Args::new([value.clone()])).await?);
}
all_9 })).await?, world).await?).await
    })
}

/// `terminal_backends.local_env_policy:_config_credential_env_refs`
fn config_credential_env_refs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let node = locals.take("node");
        let env_ref_re = Shared::of(world.look_up("hermes_cli.config:_ENV_REF_RE").await?);
        let env_ref_var_name =
            Shared::of(world.look_up("hermes_cli.config:_env_ref_var_name").await?);
        let ref_name = Shared::of(world.closure(
            "terminal_backends.local_env_policy:_config_credential_env_refs.<locals>.ref_name",
            &[],
            config_credential_env_refs_ref_name,
            vec![Param {
                name: "value",
                kind: "",
                default: None,
            }],
            &[
                ("_ENV_REF_RE", &env_ref_re),
                ("_env_ref_var_name", &env_ref_var_name),
            ],
        ));
        let walk = Shared::of(Val::None);
        walk.set(world.closure(
            "terminal_backends.local_env_policy:_config_credential_env_refs.<locals>.walk",
            &[],
            config_credential_env_refs_walk,
            vec![Param {
                name: "item",
                kind: "",
                default: None,
            }],
            &[("ref_name", &ref_name), ("walk", &walk)],
        ));
        if !(world
            .is_instance(&node, &world.name("builtins:dict")?)
            .await?)
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let mut names = world
            .call(
                &walk.get(),
                "__call__",
                Args::new([{
                    let new_1 = NewDict::default();
                    let mut each_2 =
                        Each::of(world, &world.call(&node, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let [part_4, part_5] = unpack(world, &thing_3).await?;
                        let k = part_4;
                        let v = part_5;
                        if !(!equal(world, &k, &text("mcp_servers")).await?) {
                            continue;
                        }
                        new_1.put(k.clone(), v.clone());
                    }
                    new_1.done()
                }]),
            )
            .await?;
        let servers = world
            .call(&node, "get", Args::new([text("mcp_servers")]))
            .await?;
        let mut each_6 = Each::of(
            world,
            &if world
                .is_instance(&servers, &world.name("builtins:dict")?)
                .await?
            {
                world.call(&servers, "values", Args::default()).await?
            } else {
                Val::tuple([])
            },
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let server = thing_7;
            let headers = if world
                .is_instance(&server, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&server, "get", Args::new([text("headers")]))
                    .await?
            } else {
                Val::None
            };
            if world
                .is_instance(&headers, &world.name("builtins:dict")?)
                .await?
            {
                names = change(
                    world,
                    Op::Or,
                    &names,
                    &world
                        .call(
                            &call(world, "builtins:set", Args::default()).await?,
                            "union",
                            Args::default()
                                .all(
                                    &world
                                        .iterator(&list({
                                            let mut all_8 = Vec::new();
                                            let mut each_9 = Each::of(
                                                world,
                                                &world
                                                    .call(&headers, "values", Args::default())
                                                    .await?,
                                            )
                                            .await?;
                                            while let Some(thing_10) = each_9.next(world).await? {
                                                let v = thing_10;
                                                if !(world
                                                    .is_instance(&v, &world.name("builtins:str")?)
                                                    .await?)
                                                {
                                                    continue;
                                                }
                                                all_8.push(
                                                    world
                                                        .call(
                                                            &ref_name.get(),
                                                            "__call__",
                                                            Args::new([v.clone()]),
                                                        )
                                                        .await?,
                                                );
                                            }
                                            all_8
                                        }))
                                        .await?,
                                    world,
                                )
                                .await?,
                        )
                        .await?,
                )
                .await?;
            }
        }
        let model = world.call(&node, "get", Args::new([text("model")])).await?;
        if world
            .is_instance(&model, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(
                    &world.call(&model, "get", Args::new([text("api")])).await?,
                    &world.name("builtins:str")?,
                )
                .await?
        {
            names = change(
                world,
                Op::Or,
                &names,
                &world
                    .call(
                        &ref_name.get(),
                        "__call__",
                        Args::new([item(world, &model, &text("api")).await?]),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(names.clone())
    })
}

/// `terminal_backends.local_env_policy:_config_credential_env_refs.<locals>.ref_name`
fn config_credential_env_refs_ref_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let env_ref_re = locals.shared("_ENV_REF_RE");
        let env_ref_var_name = locals.shared("_env_ref_var_name");
        let mut name = Val::None;
        set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&env_ref_re.get(), "finditer", Args::new([value.clone()]))
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let ref_ = thing_3;
                if !(world
                    .is_true(&{
                        name = world
                            .call(
                                &env_ref_var_name.get(),
                                "__call__",
                                Args::new([world
                                    .call(&ref_, "group", Args::new([Val::Int(1)]))
                                    .await?]),
                            )
                            .await?;
                        name.clone()
                    })
                    .await?)
                {
                    continue;
                }
                all_1.push(name.clone());
            }
            all_1
        })
        .await
    })
}

/// `terminal_backends.local_env_policy:_config_credential_env_refs.<locals>.walk`
fn config_credential_env_refs_walk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let item_ = locals.take("item");
        let ref_name = locals.shared("ref_name");
        let walk = locals.shared("walk");
        if world
            .is_instance(&item_, &world.name("builtins:list")?)
            .await?
        {
            return world
                .call(
                    &call(world, "builtins:set", Args::default()).await?,
                    "union",
                    Args::default()
                        .all(
                            &world
                                .iterator(&list({
                                    let mut all_1 = Vec::new();
                                    let mut each_2 = Each::of(world, &item_).await?;
                                    while let Some(thing_3) = each_2.next(world).await? {
                                        let v = thing_3;
                                        all_1.push(
                                            world
                                                .call(
                                                    &walk.get(),
                                                    "__call__",
                                                    Args::new([v.clone()]),
                                                )
                                                .await?,
                                        );
                                    }
                                    all_1
                                }))
                                .await?,
                            world,
                        )
                        .await?,
                )
                .await;
        }
        if !(world
            .is_instance(&item_, &world.name("builtins:dict")?)
            .await?)
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let mut names = call(world, "builtins:set", Args::default()).await?;
        let mut each_4 =
            Each::of(world, &world.call(&item_, "items", Args::default()).await?).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let key = part_6;
            let value = part_7;
            if world.is_instance(&value, &world.name("builtins:str")?).await? && world.is_true(&world.call(&world.look_up("terminal_backends.local_env_policy:_CONFIG_CREDENTIAL_FIELD_RE").await?, "search", Args::new([call(world, "terminal_backends.local_env_policy:_snake_field", Args::new([key.clone()])).await?])).await?).await? {
names = change(world, Op::Or, &names, &world.call(&ref_name.get(), "__call__", Args::new([value.clone()])).await?).await?;
}
else {
names = change(world, Op::Or, &names, &world.call(&walk.get(), "__call__", Args::new([value.clone()])).await?).await?;
}
        }
        Ok(names.clone())
    })
}

/// `terminal_backends.local_env_policy:_raw_config_behind_effective`
fn raw_config_behind_effective(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let failedconfigread = world.look_up("hermes_cli.config:FailedConfigRead").await?;
        let get_config_path = world.look_up("hermes_cli.config:get_config_path").await?;
        let read_raw_config_readonly = world
            .look_up("hermes_cli.config:read_raw_config_readonly")
            .await?;
        let load_newest_good_backup = world
            .look_up("hermes_cli.config_backups:load_newest_good_backup")
            .await?;
        let raw = world
            .call(&read_raw_config_readonly, "__call__", Args::default())
            .await?;
        if !(world.is_instance(&raw, &failedconfigread).await?) {
            return Ok(raw.clone());
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return({
                let first_2 = world
                    .call(
                        &load_newest_good_backup,
                        "__call__",
                        Args::new([world
                            .call(&get_config_path, "__call__", Args::default())
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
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
        Ok(Val::None)
    })
}

/// `terminal_backends.local_env_policy:hermes_consumed_credentials`
fn hermes_consumed_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = locals.take("names");
        let active_profile_name = world
            .look_up("agent.secret_sources.registry:_active_profile_name")
            .await?;
        let profile_alias_target = world
            .look_up("agent.secret_sources.registry:_profile_alias_target")
            .await?;
        let read_credential_pool = world
            .look_up("hermes_cli.auth:read_credential_pool")
            .await?;
        let load_config_readonly = world
            .look_up("hermes_cli.config:load_config_readonly")
            .await?;
        let load_managed_config = world
            .look_up("hermes_cli.managed_scope:load_managed_config")
            .await?;
        let credential_env_keys = world
            .look_up("hermes_cli.profile_channels:credential_env_keys")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let adapter_keys = Shared::of(
            world
                .call(&credential_env_keys, "__call__", Args::default())
                .await?,
        );
        let registered = Shared::of(
            op(
                world,
                Op::Or,
                &call(
                    world,
                    "terminal_backends.local_env_policy:_registered_adapter_secret_env",
                    Args::default(),
                )
                .await?,
                &call(
                    world,
                    "terminal_backends.local_env_policy:_bootstrap_token_env_now",
                    Args::default(),
                )
                .await?,
            )
            .await?,
        );
        let pool_rows = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(&read_credential_pool, "__call__", Args::default())
                            .await?,
                        "values",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let entries = thing_3;
                if !(world
                    .is_instance(&entries, &world.name("builtins:list")?)
                    .await?)
                {
                    continue;
                }
                let mut each_4 = Each::of(world, &entries).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let entry = thing_5;
                    if !(world
                        .is_instance(&entry, &world.name("builtins:dict")?)
                        .await?
                        && world
                            .is_true(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:str",
                                            Args::new([world
                                                .call(&entry, "get", Args::new([text("source")]))
                                                .await?]),
                                        )
                                        .await?,
                                        "startswith",
                                        Args::new([text("env:")]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(
                                &item(
                                    world,
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([world
                                            .call(&entry, "get", Args::new([text("source")]))
                                            .await?]),
                                    )
                                    .await?,
                                    &slice(
                                        world,
                                        call(world, "builtins:len", Args::new([text("env:")]))
                                            .await?,
                                        Val::None,
                                        Val::None,
                                    )
                                    .await?,
                                )
                                .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    );
                }
            }
            all_1
        })
        .await?;
        let effective = {
            let new_6 = NewDict::default();
            let mut each_7 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .call(&load_config_readonly, "__call__", Args::default())
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let [part_9, part_10] = unpack(world, &thing_8).await?;
                let k = part_9;
                let v = part_10;
                if !(!equal(world, &k, &text("mcp_servers")).await?) {
                    continue;
                }
                new_6.put(k.clone(), v.clone());
            }
            new_6.done()
        };
        let declared = Shared::of(
            op(
                world,
                Op::Or,
                &op(
                    world,
                    Op::Or,
                    &op(
                        world,
                        Op::Or,
                        &pool_rows,
                        &call(
                            world,
                            "terminal_backends.local_env_policy:_config_declared_key_envs",
                            Args::new([effective.clone()]),
                        )
                        .await?,
                    )
                    .await?,
                    &call(
                        world,
                        "terminal_backends.local_env_policy:_config_credential_env_refs",
                        Args::new([call(
                            world,
                            "terminal_backends.local_env_policy:_raw_config_behind_effective",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?,
                &call(
                    world,
                    "terminal_backends.local_env_policy:_config_credential_env_refs",
                    Args::new([world
                        .call(&load_managed_config, "__call__", Args::default())
                        .await?]),
                )
                .await?,
            )
            .await?,
        );
        let profile = world
            .call(
                &active_profile_name,
                "__call__",
                Args::new([world
                    .call(&get_hermes_home, "__call__", Args::default())
                    .await?]),
            )
            .await?;
        let consumed = world.closure(
            "terminal_backends.local_env_policy:hermes_consumed_credentials.<locals>.consumed",
            &[],
            hermes_consumed_credentials_consumed,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[
                ("adapter_keys", &adapter_keys),
                ("declared", &declared),
                ("registered", &registered),
            ],
        );
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(world, &names).await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let name = thing_13;
                    if !(world
                        .is_true(
                            &world
                                .call(&consumed, "__call__", Args::new([name.clone()]))
                                .await?,
                        )
                        .await?
                        || world
                            .is_true(
                                &world
                                    .call(
                                        &consumed,
                                        "__call__",
                                        Args::new([{
                                            let first_14 = world
                                                .call(
                                                    &profile_alias_target,
                                                    "__call__",
                                                    Args::new([name.clone(), profile.clone()]),
                                                )
                                                .await?;
                                            if world.is_true(&first_14).await? {
                                                first_14
                                            } else {
                                                name.clone()
                                            }
                                        }]),
                                    )
                                    .await?,
                            )
                            .await?)
                    {
                        continue;
                    }
                    all_11.push(name.clone());
                }
                all_11
            })]),
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:hermes_consumed_credentials.<locals>.consumed`
fn hermes_consumed_credentials_consumed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let adapter_keys = locals.shared("adapter_keys");
        let declared = locals.shared("declared");
        let registered = locals.shared("registered");
        let upper = world.call(&name, "upper", Args::default()).await?;
        Ok({
            let first_7 = Val::Bool(contains(world, &declared.get(), &name).await?);
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_6 = call(
                        world,
                        "terminal_backends.local_env_policy:_is_always_strip",
                        Args::new([name.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_6).await? {
                        first_6
                    } else {
                        {
                            let first_5 = call(
                                world,
                                "terminal_backends.local_env_policy:_is_hermes_internal_secret",
                                Args::new([name.clone()]),
                            )
                            .await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                Val::Bool({
                                    let mut found_1 = false;
                                    let mut each_3 = Each::of(world, &Val::tuple([upper.clone(), world.call(&world.look_up("terminal_backends.local_env_policy:_NUMBERED_SIBLING_RE").await?, "sub", Args::new([text(""), upper.clone()])).await?])).await?;
                                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                                        let candidate = thing_4;
                                        if (world.is_true(&call(world, "terminal_backends.local_env_policy:_is_provider_env_blocklisted", Args::new([candidate.clone(), registered.get()])).await?).await? || (contains(world, &adapter_keys.get(), &candidate).await?)) {
found_1 = true;
break 'search_2;
}
                                    }
                                    found_1
                                })
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `terminal_backends.local_env_policy:_static_gate_env_prefixes`
fn static_gate_env_prefixes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut left_core = world
            .look_up("hermes_cli.left_core_migration:LEFT_CORE")
            .await?;
        let names = op(
            world,
            Op::Or,
            &call(
                world,
                "builtins:set",
                Args::new([world
                    .look_up("terminal_backends.local_env_policy:_EXTRA_GATE_ENV_PREFIXES")
                    .await?]),
            )
            .await?,
            &set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &left_core).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let feature = thing_3;
                    if !(world
                        .is_true(&world.get(&feature, "platform").await?)
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(world.get(&feature, "platform").await?);
                }
                all_1
            })
            .await?,
        )
        .await?;
        let mut done_4 = block(async {
            let platform = world.look_up("gateway.config:Platform").await?;
            world
                .call(
                    &names,
                    "update",
                    Args::new([list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(
                            world,
                            &world
                                .call(
                                    &world.get(&platform, "__members__").await?,
                                    "values",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let m = thing_7;
                            all_5.push(world.get(&m, "value").await?);
                        }
                        all_5
                    })]),
                )
                .await?;
            left_core = world
                .look_up("hermes_cli.left_core_migration:LEFT_CORE")
                .await?;
            world
                .call(
                    &names,
                    "update",
                    Args::new([list({
                        let mut all_8 = Vec::new();
                        let mut each_9 = Each::of(world, &left_core).await?;
                        while let Some(thing_10) = each_9.next(world).await? {
                            let f = thing_10;
                            if !(world.is_true(&world.get(&f, "platform").await?).await?) {
                                continue;
                            }
                            all_8.push(world.get(&f, "platform").await?);
                        }
                        all_8
                    })]),
                )
                .await?;
            let [part_11, part_12] = unpack(
                world,
                &world
                    .call(&platform, "_scan_bundled_plugin_platforms", Args::default())
                    .await?,
            )
            .await?;
            let bundled = part_11;
            let aliases = part_12;
            world
                .call(&names, "update", Args::new([bundled.clone()]))
                .await?;
            world
                .call(&names, "update", Args::new([aliases.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_4 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                done_4 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_14 = Vec::new();
                let mut each_15 = Each::of(world, &names).await?;
                while let Some(thing_16) = each_15.next(world).await? {
                    let n = thing_16;
                    if !world.is_true(&n).await? {
                        continue;
                    }
                    all_14.push(
                        world
                            .call(
                                &world
                                    .call(
                                        &call(world, "builtins:str", Args::new([n.clone()]))
                                            .await?,
                                        "upper",
                                        Args::default(),
                                    )
                                    .await?,
                                "replace",
                                Args::new([text("-"), text("_")]),
                            )
                            .await?,
                    );
                }
                all_14
            })]),
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_platform_gate_env_prefixes`
fn platform_gate_env_prefixes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let names = call(
            world,
            "builtins:set",
            Args::new([call(
                world,
                "terminal_backends.local_env_policy:_static_gate_env_prefixes",
                Args::default(),
            )
            .await?]),
        )
        .await?;
        let mut done_1 = block(async {
            let platform_registry = world
                .look_up("gateway.platform_registry:platform_registry")
                .await?;
            world
                .call(
                    &names,
                    "update",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &world
                                .call(&platform_registry, "registered_names", Args::default())
                                .await?,
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let n = thing_4;
                            if !world.is_true(&n).await? {
                                continue;
                            }
                            all_2.push(
                                world
                                    .call(
                                        &world
                                            .call(
                                                &call(
                                                    world,
                                                    "builtins:str",
                                                    Args::new([n.clone()]),
                                                )
                                                .await?,
                                                "upper",
                                                Args::default(),
                                            )
                                            .await?,
                                        "replace",
                                        Args::new([text("-"), text("_")]),
                                    )
                                    .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_5) = &done_1 {
            let error_5 = error_5.clone();
            if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        call(world, "builtins:frozenset", Args::new([names.clone()])).await
    })
}

/// `terminal_backends.local_env_policy:is_profile_gate_env`
fn is_profile_gate_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let prefixes = locals.take("_prefixes");
        let upper = world.call(&name, "upper", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(&upper, "startswith", Args::new([text("HERMES_")]))
                    .await?,
            )
            .await?
            || world
                .is_true(
                    &world
                        .call(&upper, "startswith", Args::new([text("_")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(false));
        }
        if !({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &world
                    .look_up("terminal_backends.local_env_policy:_PROFILE_GATE_ENV_MARKERS")
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let marker = thing_4;
                if (contains(world, &upper, &marker).await?) {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }) {
            return Ok(Val::Bool(false));
        }
        let prefixes_2 = if !prefixes.is_none() {
            prefixes.clone()
        } else {
            call(
                world,
                "terminal_backends.local_env_policy:_platform_gate_env_prefixes",
                Args::default(),
            )
            .await?
        };
        Ok(Val::Bool({
            let mut found_5 = false;
            let mut each_7 = Each::of(world, &prefixes_2).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let prefix = thing_8;
                if (world
                    .is_true(
                        &world
                            .call(
                                &upper,
                                "startswith",
                                Args::new([op(world, Op::Add, &prefix, &text("_")).await?]),
                            )
                            .await?,
                    )
                    .await?)
                {
                    found_5 = true;
                    break 'search_6;
                }
            }
            found_5
        }))
    })
}

/// `terminal_backends.local_env_policy:strip_profile_gate_env`
fn strip_profile_gate_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env = locals.take("env");
        let prefixes = call(
            world,
            "terminal_backends.local_env_policy:_platform_gate_env_prefixes",
            Args::default(),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &list({
                let mut all_3 = Vec::new();
                let mut each_4 = Each::of(world, &env).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let k = thing_5;
                    if !(world
                        .is_true(
                            &call(
                                world,
                                "terminal_backends.local_env_policy:is_profile_gate_env",
                                Args::new([k.clone(), prefixes.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_3.push(k.clone());
                }
                all_3
            }),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let key = thing_2;
            remove_item(world, &env, &key).await?;
        }
        Ok(env.clone())
    })
}

/// `terminal_backends.local_env_policy:_plugin_terminal_env_strip_keys`
fn plugin_terminal_env_strip_keys(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let plugin_strip_env_keys = world
                .look_up("agent.terminal_env_registry:plugin_strip_env_keys")
                .await?;
            return Ok(Flow::Return(
                op(
                    world,
                    Op::Or,
                    &world
                        .call(&plugin_strip_env_keys, "__call__", Args::default())
                        .await?,
                    &call(
                        world,
                        "terminal_backends.local_env_policy:_provider_profile_secret_env",
                        Args::default(),
                    )
                    .await?,
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(
                        call(
                            world,
                            "terminal_backends.local_env_policy:_provider_profile_secret_env",
                            Args::default(),
                        )
                        .await?,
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

/// `terminal_backends.local_env_policy:_plugin_terminal_env_strip_folded`
fn plugin_terminal_env_strip_folded(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "builtins:frozenset",
            Args::new([list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &call(
                        world,
                        "terminal_backends.local_env_policy:_plugin_terminal_env_strip_keys",
                        Args::default(),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let k = thing_3;
                    all_1.push(world.call(&k, "upper", Args::default()).await?);
                }
                all_1
            })]),
        )
        .await
    })
}

/// `terminal_backends.local_env_policy:_provider_profile_secret_env`
fn provider_profile_secret_env(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let providers_mod = call(world, "sys:modules.get", Args::new([text("providers")])).await?;
        if providers_mod.is_none() {
            return call(world, "builtins:frozenset", Args::default()).await;
        }
        let mut done_1 = block(async {
            let profiles = if world
                .is_true(&world.get(&providers_mod, "_discovered").await?)
                .await?
            {
                world
                    .call(&providers_mod, "list_providers", Args::default())
                    .await?
            } else {
                call(
                    world,
                    "builtins:list",
                    Args::new([world
                        .call(
                            &world.get(&providers_mod, "_REGISTRY").await?,
                            "values",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?
            };
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(world, &profiles).await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            let mut each_5 = Each::of(world, &{
                                let first_7 = call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([p.clone(), text("secret_env_vars"), Val::tuple([])]),
                                )
                                .await?;
                                if world.is_true(&first_7).await? {
                                    first_7
                                } else {
                                    Val::tuple([])
                                }
                            })
                            .await?;
                            while let Some(thing_6) = each_5.next(world).await? {
                                let name = thing_6;
                                if !world.is_true(&name).await? {
                                    continue;
                                }
                                all_2.push(
                                    call(world, "builtins:str", Args::new([name.clone()])).await?,
                                );
                            }
                        }
                        all_2
                    })]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_8) = &done_1 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("terminal_backends.local_env_policy:logger")
                                .await?,
                            "warning",
                            Args::new([text("Could not read provider-declared secret_env_vars")])
                                .with("exc_info", error_8.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(world, "builtins:frozenset", Args::default()).await?,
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

/// `terminal_backends.local_env_policy:_is_op_vault_auth`
fn is_op_vault_auth(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let upper = world.call(&key, "upper", Args::default()).await?;
        Ok({
            let first_1 = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("terminal_backends.local_env_policy:_OP_VAULT_AUTH_ENV")
                        .await?,
                    &upper,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(&upper, "startswith", Args::new([text("OP_SESSION_")]))
                    .await?
            }
        })
    })
}

/// `terminal_backends.local_env_policy:_is_always_strip`
fn is_always_strip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        Ok({
            let first_1 = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("terminal_backends.local_env_policy:_ALWAYS_STRIP_FOLDED")
                        .await?,
                    &world.call(&key, "upper", Args::default()).await?,
                )
                .await?,
            );
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "terminal_backends.local_env_policy:_is_op_vault_auth",
                    Args::new([key.clone()]),
                )
                .await?
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "terminal_backends.local_env_policy:_secret_source_bootstrap_env",
        secret_source_bootstrap_env
    ),
    code!(
        "terminal_backends.local_env_policy:_bootstrap_token_env_now",
        bootstrap_token_env_now
    ),
    code!(
        "terminal_backends.local_env_policy:_per_call_secret_env",
        per_call_secret_env
    ),
    code!(
        "terminal_backends.local_env_policy:_left_core_env",
        left_core_env
    ),
    code!(
        "terminal_backends.local_env_policy:_build_provider_env_blocklist",
        build_provider_env_blocklist
    ),
    code!(
        "terminal_backends.local_env_policy:_build_adapter_secret_env",
        build_adapter_secret_env
    ),
    code!(
        "terminal_backends.local_env_policy:_home_adapter_secret_env",
        home_adapter_secret_env
    ),
    code!(
        "terminal_backends.local_env_policy:_registry_adapter_secret_env",
        registry_adapter_secret_env
    ),
    code!(
        "terminal_backends.local_env_policy:_registered_adapter_secret_env",
        registered_adapter_secret_env
    ),
    code!(
        "terminal_backends.local_env_policy:_home_declared_key_env",
        home_declared_key_env
    ),
    code!(
        "terminal_backends.local_env_policy:_expanded_key_env_pointers",
        expanded_key_env_pointers
    ),
    code!(
        "terminal_backends.local_env_policy:_is_provider_env_blocklisted",
        is_provider_env_blocklisted
    ),
    code!(
        "terminal_backends.local_env_policy:_matches_terminal_first_party_prefix",
        matches_terminal_first_party_prefix
    ),
    code!(
        "terminal_backends.local_env_policy:_buzz_terminal_context_active",
        buzz_terminal_context_active
    ),
    code!(
        "terminal_backends.local_env_policy:_is_terminal_first_party_env",
        is_terminal_first_party_env
    ),
    code!(
        "terminal_backends.local_env_policy:carry_gateway_profile_pin",
        carry_gateway_profile_pin
    ),
    code!(
        "terminal_backends.local_env_policy:strip_supervised_process_identity",
        strip_supervised_process_identity
    ),
    code!(
        "terminal_backends.local_env_policy:_is_hermes_internal_secret",
        is_hermes_internal_secret
    ),
    code!(
        "terminal_backends.local_env_policy:_snake_field",
        snake_field
    ),
    code!(
        "terminal_backends.local_env_policy:_config_declared_key_envs",
        config_declared_key_envs
    ),
    code!(
        "terminal_backends.local_env_policy:_config_credential_env_refs",
        config_credential_env_refs
    ),
    code!(
        "terminal_backends.local_env_policy:_raw_config_behind_effective",
        raw_config_behind_effective
    ),
    code!(
        "terminal_backends.local_env_policy:hermes_consumed_credentials",
        hermes_consumed_credentials
    ),
    code!(
        "terminal_backends.local_env_policy:_static_gate_env_prefixes",
        static_gate_env_prefixes
    ),
    code!(
        "terminal_backends.local_env_policy:_platform_gate_env_prefixes",
        platform_gate_env_prefixes
    ),
    code!(
        "terminal_backends.local_env_policy:is_profile_gate_env",
        is_profile_gate_env
    ),
    code!(
        "terminal_backends.local_env_policy:strip_profile_gate_env",
        strip_profile_gate_env
    ),
    code!(
        "terminal_backends.local_env_policy:_plugin_terminal_env_strip_keys",
        plugin_terminal_env_strip_keys
    ),
    code!(
        "terminal_backends.local_env_policy:_plugin_terminal_env_strip_folded",
        plugin_terminal_env_strip_folded
    ),
    code!(
        "terminal_backends.local_env_policy:_provider_profile_secret_env",
        provider_profile_secret_env
    ),
    code!(
        "terminal_backends.local_env_policy:_is_op_vault_auth",
        is_op_vault_auth
    ),
    code!(
        "terminal_backends.local_env_policy:_is_always_strip",
        is_always_strip
    ),
];
