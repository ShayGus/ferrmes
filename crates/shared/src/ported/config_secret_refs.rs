//! `hermes_cli.config_secret_refs` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_secret_refs:_env_slug`
fn env_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &call(
                    world,
                    "re:sub",
                    Args::new([
                        text("[^A-Z0-9]+"),
                        text("_"),
                        world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = text_.clone();
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "upper",
                                Args::default(),
                            )
                            .await?,
                    ]),
                )
                .await?,
                "strip",
                Args::new([text("_")]),
            )
            .await
    })
}

/// `hermes_cli.config_secret_refs:model_api_key_env`
fn model_api_key_env(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(text("HERMES_MODEL_API_KEY")) })
}

/// `hermes_cli.config_secret_refs:aux_api_key_env`
fn aux_api_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut task = locals.take("task");
        if equal(world, &task, &text("delegation")).await? {
            return Ok(text("HERMES_DELEGATION_API_KEY"));
        }
        task = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = task.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let mut slug = call(
            world,
            "re:sub",
            Args::new([
                text("[^A-Z0-9_]+"),
                text("_"),
                world.call(&task, "upper", Args::default()).await?,
            ]),
        )
        .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.config_secret_refs:_PLAIN_AUX_TASK_RE")
                            .await?,
                        "fullmatch",
                        Args::new([task.clone()]),
                    )
                    .await?,
            )
            .await?)
        {
            slug = {
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &slug, ' ', "").await?;
                shown_2.push_str("_");
                shown_2 += &shown(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_secret_refs:_digest",
                        Args::new([task.clone()]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            };
        }
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("AUXILIARY_");
            shown_3 += &shown(world, &slug, ' ', "").await?;
            shown_3.push_str("_API_KEY");
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.config_secret_refs:_digest`
fn digest(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        world
            .call(
                &item(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "hashlib:sha256",
                                Args::new([world
                                    .call(&text_, "encode", Args::new([text("utf-8")]))
                                    .await?]),
                            )
                            .await?,
                            "hexdigest",
                            Args::default(),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(8), Val::None).await?,
                )
                .await?,
                "upper",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.config_secret_refs:_canonical_endpoint`
fn canonical_endpoint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let parsed = call(
            world,
            "urllib.parse:urlparse",
            Args::new([world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = base_url.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let scheme = world
            .call(
                &world.get(&parsed, "scheme").await?,
                "lower",
                Args::default(),
            )
            .await?;
        let port = {
            let first_3 = world.get(&parsed, "port").await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .call(
                        &{
                            let new_2 = NewDict::default();
                            new_2.put(text("http"), Val::Int(80));
                            new_2.put(text("https"), Val::Int(443));
                            new_2.done()
                        },
                        "get",
                        Args::new([scheme.clone(), text("")]),
                    )
                    .await?
            }
        };
        Ok({
            let mut shown_4 = String::new();
            shown_4 += &shown(world, &scheme, ' ', "").await?;
            shown_4.push_str("://");
            shown_4 += &shown(
                world,
                &world
                    .call(
                        &{
                            let first_5 = world.get(&parsed, "hostname").await?;
                            if world.is_true(&first_5).await? {
                                first_5
                            } else {
                                text("")
                            }
                        },
                        "lower",
                        Args::default(),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            shown_4.push_str(":");
            shown_4 += &shown(world, &port, ' ', "").await?;
            shown_4 += &shown(
                world,
                &world
                    .call(
                        &world.get(&parsed, "path").await?,
                        "rstrip",
                        Args::new([text("/")]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_4)
        })
    })
}

/// `hermes_cli.config_secret_refs:endpoint_identity`
fn endpoint_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let parsed = call(
            world,
            "urllib.parse:urlparse",
            Args::new([world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = base_url.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?]),
        )
        .await?;
        let mut identity = {
            let first_2 = world.get(&parsed, "hostname").await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                text("")
            }
        };
        if !world.is_true(&identity).await? {
            return Ok(text(""));
        }
        if world.is_true(&world.get(&parsed, "port").await?).await? {
            identity = {
                let mut shown_3 = String::new();
                shown_3 += &shown(world, &identity, ' ', "").await?;
                shown_3.push_str("_");
                shown_3 += &shown(world, &world.get(&parsed, "port").await?, ' ', "").await?;
                Val::from(shown_3)
            };
        }
        let path = world
            .call(
                &world.get(&parsed, "path").await?,
                "strip",
                Args::new([text("/")]),
            )
            .await?;
        if world.is_true(&path).await?
            && (!equal(
                world,
                &world.call(&path, "lower", Args::default()).await?,
                &text("v1"),
            )
            .await?)
        {
            identity = {
                let mut shown_4 = String::new();
                shown_4 += &shown(world, &identity, ' ', "").await?;
                shown_4.push_str("_");
                shown_4 += &shown(world, &path, ' ', "").await?;
                Val::from(shown_4)
            };
        }
        Ok({
            let mut shown_5 = String::new();
            shown_5 += &shown(world, &identity, ' ', "").await?;
            shown_5.push_str("_");
            shown_5 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.config_secret_refs:_digest",
                    Args::new([call(
                        world,
                        "hermes_cli.config_secret_refs:_canonical_endpoint",
                        Args::new([base_url.clone()]),
                    )
                    .await?]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_5)
        })
    })
}

/// `hermes_cli.config_secret_refs:endpoint_api_key_env`
fn endpoint_api_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let custom_endpoint_key_env = world
            .look_up("hermes_cli.config:custom_endpoint_key_env")
            .await?;
        let identity = call(
            world,
            "hermes_cli.config_secret_refs:endpoint_identity",
            Args::new([base_url.clone()]),
        )
        .await?;
        Ok(if world.is_true(&identity).await? {
            world
                .call(
                    &custom_endpoint_key_env,
                    "__call__",
                    Args::new([identity.clone()]),
                )
                .await?
        } else {
            call(
                world,
                "hermes_cli.config_secret_refs:model_api_key_env",
                Args::default(),
            )
            .await?
        })
    })
}

/// `hermes_cli.config_secret_refs:provider_name_key_env`
fn provider_name_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("HERMES_PROVIDER_");
            shown_1 += &shown(
                world,
                &{
                    let first_2 = call(
                        world,
                        "hermes_cli.config_secret_refs:_env_slug",
                        Args::new([name.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("CUSTOM")
                    }
                },
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("_");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.config_secret_refs:_digest",
                    Args::new([call(world, "builtins:str", Args::new([name.clone()])).await?]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("_API_KEY");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.config_secret_refs:_credential_blocks`
fn credential_blocks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let blocks = list(vec![
            world.call(&cfg, "get", Args::new([text("model")])).await?,
            world
                .call(&cfg, "get", Args::new([text("delegation")]))
                .await?,
        ]);
        let mut section = Val::None;
        let mut each_1 =
            Each::of(world, &Val::tuple([text("auxiliary"), text("providers")])).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            section = thing_2;
            let value = world
                .call(&cfg, "get", Args::new([section.clone()]))
                .await?;
            world
                .call(
                    &blocks,
                    "extend",
                    Args::new([
                        if world
                            .is_instance(&value, &world.name("builtins:dict")?)
                            .await?
                        {
                            world.call(&value, "values", Args::default()).await?
                        } else {
                            list(vec![])
                        },
                    ]),
                )
                .await?;
        }
        let mut each_3 = Each::of(
            world,
            &Val::tuple([
                text("custom_providers"),
                text("fallback_providers"),
                text("fallback_model"),
            ]),
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            section = thing_4;
            let rows = world
                .call(&cfg, "get", Args::new([section.clone()]))
                .await?;
            world
                .call(
                    &blocks,
                    "extend",
                    Args::new([
                        if world
                            .is_instance(&rows, &world.name("builtins:list")?)
                            .await?
                        {
                            rows.clone()
                        } else {
                            list(vec![rows.clone()])
                        },
                    ]),
                )
                .await?;
        }
        Ok(list({
            let mut all_5 = Vec::new();
            let mut each_6 = Each::of(world, &blocks).await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let b = thing_7;
                if !(world.is_instance(&b, &world.name("builtins:dict")?).await?) {
                    continue;
                }
                all_5.push(b.clone());
            }
            all_5
        }))
    })
}

/// `hermes_cli.config_secret_refs:env_reference_owners`
fn env_reference_owners(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let env_name = locals.take("env_name");
        let ref_ = {
            let mut shown_1 = String::new();
            shown_1.push_str("${");
            shown_1 += &shown(world, &env_name, ' ', "").await?;
            shown_1.push_str("}");
            Val::from(shown_1)
        };
        Ok(list({
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.config_secret_refs:_credential_blocks",
                    Args::new([cfg.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let b = thing_4;
                if !((equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_5 =
                                        world.call(&b, "get", Args::new([text("api_key")])).await?;
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    &ref_,
                )
                .await?)
                    || (contains(
                        world,
                        &Val::tuple([
                            world.call(&b, "get", Args::new([text("key_env")])).await?,
                            world
                                .call(&b, "get", Args::new([text("api_key_env")]))
                                .await?,
                        ]),
                        &env_name,
                    )
                    .await?))
                {
                    continue;
                }
                all_2.push(b.clone());
            }
            all_2
        }))
    })
}

/// `hermes_cli.config_secret_refs:env_still_referenced`
fn env_still_referenced(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let env_name = locals.take("env_name");
        let load_env = world.look_up("hermes_cli.config:load_env").await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_secret_refs:env_reference_owners",
                    Args::new([cfg.clone(), env_name.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let value = world
            .call(
                &world.call(&load_env, "__call__", Args::default()).await?,
                "get",
                Args::new([env_name.clone()]),
            )
            .await?;
        Ok({
            let first_6 = call(world, "builtins:bool", Args::new([value.clone()])).await?;
            if world.is_true(&first_6).await? {
                Val::Bool({
                    let mut found_1 = false;
                    let mut each_3 = Each::of(
                        world,
                        &call(
                            world,
                            "hermes_cli.config_secret_refs:_credential_blocks",
                            Args::new([cfg.clone()]),
                        )
                        .await?,
                    )
                    .await?;
                    'search_2: while let Some(thing_4) = each_3.next(world).await? {
                        let b = thing_4;
                        if (equal(
                            world,
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_5 = world
                                                .call(&b, "get", Args::new([text("api_key")]))
                                                .await?;
                                            if world.is_true(&first_5).await? {
                                                first_5
                                            } else {
                                                text("")
                                            }
                                        }]),
                                    )
                                    .await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            &value,
                        )
                        .await?)
                        {
                            found_1 = true;
                            break 'search_2;
                        }
                    }
                    found_1
                })
            } else {
                first_6
            }
        })
    })
}

/// `hermes_cli.config_secret_refs:_block_base_url`
fn block_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let block_ = locals.take("block");
        world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = world
                            .call(&block_, "get", Args::new([text("base_url")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            {
                                let first_2 =
                                    world.call(&block_, "get", Args::new([text("url")])).await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    {
                                        let first_1 = world
                                            .call(&block_, "get", Args::new([text("api")]))
                                            .await?;
                                        if world.is_true(&first_1).await? {
                                            first_1
                                        } else {
                                            text("")
                                        }
                                    }
                                }
                            }
                        }
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.config_secret_refs:other_endpoint_reads`
fn other_endpoint_reads(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_name = locals.take("env_name");
        let base_url = locals.take("base_url");
        let own_provider = locals.take("own_provider");
        let read_raw_config = world.look_up("hermes_cli.config:read_raw_config").await?;
        let raw = world
            .call(&read_raw_config, "__call__", Args::default())
            .await?;
        let providers = world
            .call(&raw, "get", Args::new([text("providers")]))
            .await?;
        let own = if !own_provider.is_none()
            && world
                .is_instance(&providers, &world.name("builtins:dict")?)
                .await?
        {
            world
                .call(&providers, "get", Args::new([own_provider.clone()]))
                .await?
        } else {
            Val::None
        };
        let mine = call(
            world,
            "hermes_cli.config_secret_refs:_canonical_endpoint",
            Args::new([base_url.clone()]),
        )
        .await?;
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.config_secret_refs:env_reference_owners",
                    Args::new([raw.clone(), env_name.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let b = thing_4;
                if ((!is_same(&b, &own))
                    && world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.config_secret_refs:_block_base_url",
                                Args::new([b.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    && (!equal(
                        world,
                        &call(
                            world,
                            "hermes_cli.config_secret_refs:_canonical_endpoint",
                            Args::new([call(
                                world,
                                "hermes_cli.config_secret_refs:_block_base_url",
                                Args::new([b.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                        &mine,
                    )
                    .await?))
                {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.config_secret_refs:_refuse_cross_endpoint_overwrite`
fn refuse_cross_endpoint_overwrite(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_name = locals.take("env_name");
        let value = locals.take("value");
        let base_url = locals.take("base_url");
        let own_provider = locals.take("own_provider");
        let load_env = world.look_up("hermes_cli.config:load_env").await?;
        let current = world
            .call(
                &world.call(&load_env, "__call__", Args::default()).await?,
                "get",
                Args::new([env_name.clone()]),
            )
            .await?;
        if !world.is_true(&current).await? || (equal(world, &current, &value).await?) {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_secret_refs:other_endpoint_reads",
                    Args::new([env_name.clone(), base_url.clone(), own_provider.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Err(raised(world, &call(world, "builtins:ValueError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("refusing to overwrite ");
shown_1 += &shown(world, &env_name, ' ', "").await?;
shown_1.push_str(": another endpoint in config.yaml reads it and it holds a different key");
Val::from(shown_1) }])).await?).await);
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_secret_refs:_endpoint_key_envs`
fn endpoint_key_envs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let base_url = locals.take("base_url");
        let wanted = call(
            world,
            "hermes_cli.config_secret_refs:_canonical_endpoint",
            Args::new([base_url.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_secret_refs:_credential_blocks",
                Args::new([cfg.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let block_ = thing_2;
            let name = call(
                world,
                "builtins:str",
                Args::new([{
                    let first_3 = world
                        .call(&block_, "get", Args::new([text("key_env")]))
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &name,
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
                        &call(
                            world,
                            "hermes_cli.config_secret_refs:_block_base_url",
                            Args::new([block_.clone()]),
                        )
                        .await?,
                    )
                    .await?
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_secret_refs:_canonical_endpoint",
                        Args::new([call(
                            world,
                            "hermes_cli.config_secret_refs:_block_base_url",
                            Args::new([block_.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    &wanted,
                )
                .await?)
            {
                locals
                    .give(Val::tuple([
                        name.clone(),
                        call(
                            world,
                            "hermes_cli.config_secret_refs:other_endpoint_reads",
                            Args::new([name.clone(), base_url.clone()]),
                        )
                        .await?,
                    ]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_secret_refs:known_endpoint_key_env`
fn known_endpoint_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let base_url = locals.take("base_url");
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.config_secret_refs:_endpoint_key_envs",
                    Args::new([cfg.clone(), base_url.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let [part_5, part_6] = unpack(world, &thing_4).await?;
                let name = part_5;
                let shared = part_6;
                if !!world.is_true(&shared).await? {
                    continue;
                }
                found_1 = Some(name.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text(""),
            }
        })
    })
}

/// `hermes_cli.config_secret_refs:shared_endpoint_key_envs`
fn shared_endpoint_key_envs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let base_url = locals.take("base_url");
        call(
            world,
            "builtins:list",
            Args::new([world
                .call(
                    &world.name("builtins:dict")?,
                    "fromkeys",
                    Args::new([list({
                        let mut all_1 = Vec::new();
                        let mut each_2 = Each::of(
                            world,
                            &call(
                                world,
                                "hermes_cli.config_secret_refs:_endpoint_key_envs",
                                Args::new([cfg.clone(), base_url.clone()]),
                            )
                            .await?,
                        )
                        .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let [part_4, part_5] = unpack(world, &thing_3).await?;
                            let name = part_4;
                            let shared = part_5;
                            if !world.is_true(&shared).await? {
                                continue;
                            }
                            all_1.push(name.clone());
                        }
                        all_1
                    })]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.config_secret_refs:repoint_endpoint_key_env`
fn repoint_endpoint_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let base_url = locals.take("base_url");
        let old_env = locals.take("old_env");
        let new_env = locals.take("new_env");
        let wanted = call(
            world,
            "hermes_cli.config_secret_refs:_canonical_endpoint",
            Args::new([base_url.clone()]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_secret_refs:_credential_blocks",
                Args::new([cfg.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let block_ = thing_2;
            if (equal(
                world,
                &world
                    .call(&block_, "get", Args::new([text("key_env")]))
                    .await?,
                &old_env,
            )
            .await?)
                && world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config_secret_refs:_block_base_url",
                            Args::new([block_.clone()]),
                        )
                        .await?,
                    )
                    .await?
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.config_secret_refs:_canonical_endpoint",
                        Args::new([call(
                            world,
                            "hermes_cli.config_secret_refs:_block_base_url",
                            Args::new([block_.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    &wanted,
                )
                .await?)
            {
                put_item(world, &block_, &text("key_env"), new_env.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_secret_refs:dashboard_endpoint_key_env`
fn dashboard_endpoint_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let endpoint_id = locals.take("endpoint_id");
        let current = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = world
                    .call(&entry, "get", Args::new([text("key_env")]))
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &current,
                        "startswith",
                        Args::new([Val::tuple([
                            text("HERMES_CUSTOM_"),
                            text("HERMES_PROVIDER_"),
                        ])]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(current.clone());
        }
        call(
            world,
            "hermes_cli.config_secret_refs:provider_name_key_env",
            Args::new([endpoint_id.clone()]),
        )
        .await
    })
}

/// `hermes_cli.config_secret_refs:is_env_reference`
fn is_env_reference(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .look_up("hermes_cli.config_secret_refs:_ENV_REF_ONLY_RE")
                                .await?,
                            "match",
                            Args::new([world.call(&value, "strip", Args::default()).await?]),
                        )
                        .await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.config_secret_refs:refs_supported`
fn refs_supported(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let supports_file_tooling = world
            .look_up("hermes_cli.config_backend:supports_file_tooling")
            .await?;
        world
            .call(&supports_file_tooling, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.config_secret_refs:store_secret`
fn store_secret(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_name = locals.take("env_name");
        let value = locals.take("value");
        let base_url = locals.take("base_url");
        let own_provider = locals.take("own_provider");
        let require_env_writable = world
            .look_up("hermes_cli.config:require_env_writable")
            .await?;
        let save_env_value = world.look_up("hermes_cli.config:save_env_value").await?;
        world
            .call(
                &require_env_writable,
                "__call__",
                Args::new([env_name.clone(), text("set")]),
            )
            .await?;
        if world.is_true(&base_url).await? {
            call(
                world,
                "hermes_cli.config_secret_refs:_refuse_cross_endpoint_overwrite",
                Args::new([
                    env_name.clone(),
                    value.clone(),
                    base_url.clone(),
                    own_provider.clone(),
                ]),
            )
            .await?;
        }
        world
            .call(
                &save_env_value,
                "__call__",
                Args::new([env_name.clone(), value.clone()]),
            )
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("${");
            shown_1 += &shown(world, &env_name, ' ', "").await?;
            shown_1.push_str("}");
            Val::from(shown_1)
        })
    })
}

/// `hermes_cli.config_secret_refs:secret_ref_for`
fn secret_ref_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_name = locals.take("env_name");
        let value = locals.take("value");
        let base_url = locals.take("base_url");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&value, "strip", Args::default()).await?)
                .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_secret_refs:is_env_reference",
                        Args::new([value.clone()]),
                    )
                    .await?,
                )
                .await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_secret_refs:refs_supported",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(value.clone());
        }
        call(
            world,
            "hermes_cli.config_secret_refs:store_secret",
            Args::new([
                env_name.clone(),
                world.call(&value, "strip", Args::default()).await?,
                base_url.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.config_secret_refs:secret_key_env_for`
fn secret_key_env_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_name = locals.take("env_name");
        let value = locals.take("value");
        let base_url = locals.take("base_url");
        Ok(
            if !equal(
                world,
                &call(
                    world,
                    "hermes_cli.config_secret_refs:secret_ref_for",
                    Args::new([env_name.clone(), value.clone(), base_url.clone()]),
                )
                .await?,
                &value,
            )
            .await?
            {
                env_name.clone()
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.config_secret_refs:_literal_path`
fn literal_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let user_config = locals.take("user_config");
        let greedy_literal_match = world
            .look_up("hermes_cli.config:_greedy_literal_match")
            .await?;
        let out = list(vec![]);
        let mut node = user_config.clone();
        let mut i = Val::Int(0);
        while ordered(
            world,
            &i,
            &call(world, "builtins:len", Args::new([parts.clone()])).await?,
            std::cmp::Ordering::is_lt,
        )
        .await?
        {
            let match_ = if world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &greedy_literal_match,
                        "__call__",
                        Args::new([
                            node.clone(),
                            item(
                                world,
                                &parts,
                                &slice(world, i.clone(), Val::None, Val::None).await?,
                            )
                            .await?,
                        ]),
                    )
                    .await?
            } else {
                Val::None
            };
            if match_.is_none() {
                world
                    .call(&out, "append", Args::new([item(world, &parts, &i).await?]))
                    .await?;
                node = if world
                    .is_instance(&node, &world.name("builtins:list")?)
                    .await?
                    && world
                        .is_true(
                            &world
                                .call(&item(world, &parts, &i).await?, "isdigit", Args::default())
                                .await?,
                        )
                        .await?
                    && (ordered(
                        world,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &parts, &i).await?]),
                        )
                        .await?,
                        &call(world, "builtins:len", Args::new([node.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    item(
                        world,
                        &node,
                        &call(
                            world,
                            "builtins:int",
                            Args::new([item(world, &parts, &i).await?]),
                        )
                        .await?,
                    )
                    .await?
                } else {
                    Val::None
                };
                i = change(world, Op::Add, &i, &Val::Int(1)).await?;
                continue;
            }
            let [part_1, part_2] = unpack(world, &match_).await?;
            let key = part_1;
            let consumed = part_2;
            world.call(&out, "append", Args::new([key.clone()])).await?;
            node = if world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?
            {
                item(world, &node, &key).await?
            } else {
                Val::None
            };
            i = change(world, Op::Add, &i, &consumed).await?;
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.config_secret_refs:_config_block`
fn config_block(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let parts = locals.take("parts");
        let user_config = locals.take("user_config");
        let mut node = user_config.clone();
        let mut each_1 = Each::of(
            world,
            &item(
                world,
                &parts,
                &slice(world, Val::None, Val::Int(-1), Val::None).await?,
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let part = thing_2;
            if world
                .is_instance(&node, &world.name("builtins:list")?)
                .await?
            {
                node = if world
                    .is_true(&world.call(&part, "isdigit", Args::default()).await?)
                    .await?
                    && (ordered(
                        world,
                        &call(world, "builtins:int", Args::new([part.clone()])).await?,
                        &call(world, "builtins:len", Args::new([node.clone()])).await?,
                        std::cmp::Ordering::is_lt,
                    )
                    .await?)
                {
                    item(
                        world,
                        &node,
                        &call(world, "builtins:int", Args::new([part.clone()])).await?,
                    )
                    .await?
                } else {
                    Val::None
                };
            } else {
                node = if world
                    .is_instance(&node, &world.name("builtins:dict")?)
                    .await?
                {
                    world.call(&node, "get", Args::new([part.clone()])).await?
                } else {
                    Val::None
                };
            }
        }
        Ok(
            if world
                .is_instance(&node, &world.name("builtins:dict")?)
                .await?
            {
                node.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `hermes_cli.config_secret_refs:_custom_provider_entry_key_env`
fn custom_provider_entry_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let index = locals.take("index");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.config_secret_refs:endpoint_identity",
                    Args::new([call(
                        world,
                        "hermes_cli.config_secret_refs:_block_base_url",
                        Args::new([entry.clone()]),
                    )
                    .await?]),
                )
                .await?,
            )
            .await?
        {
            return call(
                world,
                "hermes_cli.config_secret_refs:endpoint_api_key_env",
                Args::new([call(
                    world,
                    "hermes_cli.config_secret_refs:_block_base_url",
                    Args::new([entry.clone()]),
                )
                .await?]),
            )
            .await;
        }
        call(
            world,
            "hermes_cli.config_secret_refs:provider_name_key_env",
            Args::new([{
                let first_2 = world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 =
                                    world.call(&entry, "get", Args::new([text("name")])).await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    {
                        let mut shown_1 = String::new();
                        shown_1.push_str("custom_providers_");
                        shown_1 += &shown(world, &index, ' ', "").await?;
                        Val::from(shown_1)
                    }
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.config_secret_refs:config_path_api_key_env`
fn config_path_api_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut parts = locals.take("parts");
        let user_config = locals.take("user_config");
        if !world.is_true(&parts).await?
            || (!equal(
                world,
                &item(world, &parts, &Val::Int(-1)).await?,
                &text("api_key"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        parts = call(
            world,
            "hermes_cli.config_secret_refs:_literal_path",
            Args::new([parts.clone(), user_config.clone()]),
        )
        .await?;
        let head = item(
            world,
            &parts,
            &slice(world, Val::None, Val::Int(-1), Val::None).await?,
        )
        .await?;
        if equal(world, &head, &list(vec![text("model")])).await? {
            return call(
                world,
                "hermes_cli.config_secret_refs:model_api_key_env",
                Args::default(),
            )
            .await;
        }
        if equal(world, &head, &list(vec![text("delegation")])).await? {
            return call(
                world,
                "hermes_cli.config_secret_refs:aux_api_key_env",
                Args::new([text("delegation")]),
            )
            .await;
        }
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([head.clone()])).await?,
            &Val::Int(2),
        )
        .await?)
            && (equal(
                world,
                &item(world, &head, &Val::Int(0)).await?,
                &text("auxiliary"),
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.config_secret_refs:aux_api_key_env",
                Args::new([item(world, &head, &Val::Int(1)).await?]),
            )
            .await;
        }
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([head.clone()])).await?,
            &Val::Int(2),
        )
        .await?)
            && (equal(
                world,
                &item(world, &head, &Val::Int(0)).await?,
                &text("providers"),
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.config_secret_refs:provider_name_key_env",
                Args::new([item(world, &head, &Val::Int(1)).await?]),
            )
            .await;
        }
        if (equal(
            world,
            &call(world, "builtins:len", Args::new([head.clone()])).await?,
            &Val::Int(2),
        )
        .await?)
            && (equal(
                world,
                &item(world, &head, &Val::Int(0)).await?,
                &text("custom_providers"),
            )
            .await?)
        {
            return call(
                world,
                "hermes_cli.config_secret_refs:_custom_provider_entry_key_env",
                Args::new([
                    call(
                        world,
                        "hermes_cli.config_secret_refs:_config_block",
                        Args::new([parts.clone(), user_config.clone()]),
                    )
                    .await?,
                    item(world, &head, &Val::Int(1)).await?,
                ]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_secret_refs:config_set_secret_value`
fn config_set_secret_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let user_config = locals.take("user_config");
        let exit_invalid = world.look_up("hermes_cli.config:_exit_invalid").await?;
        let split_key_path = world.look_up("hermes_cli.config:_split_key_path").await?;
        let parts = call(
            world,
            "hermes_cli.config_secret_refs:_literal_path",
            Args::new([
                world
                    .call(&split_key_path, "__call__", Args::new([key.clone()]))
                    .await?,
                user_config.clone(),
            ]),
        )
        .await?;
        let env_name = call(
            world,
            "hermes_cli.config_secret_refs:config_path_api_key_env",
            Args::new([parts.clone(), user_config.clone()]),
        )
        .await?;
        if env_name.is_none() {
            return Ok(value.clone());
        }
        let mut stored = Val::None;
        let mut done_1 = block(async {
            stored = call(
                world,
                "hermes_cli.config_secret_refs:secret_ref_for",
                Args::new([
                    env_name.clone(),
                    value.clone(),
                    call(
                        world,
                        "hermes_cli.config_secret_refs:_block_base_url",
                        Args::new([call(
                            world,
                            "hermes_cli.config_secret_refs:_config_block",
                            Args::new([parts.clone(), user_config.clone()]),
                        )
                        .await?]),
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
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &exit_invalid,
                            "__call__",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("✗ ");
                                shown_3 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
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
        if !equal(world, &stored, &value).await? {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("  (secret saved to .env as ");
                    shown_4 += &shown(world, &env_name, ' ', "").await?;
                    shown_4.push_str("; config.yaml stores the reference ");
                    shown_4 += &shown(world, &stored, ' ', "").await?;
                    shown_4.push_str(")");
                    Val::from(shown_4)
                }]),
            )
            .await?;
        }
        Ok(stored.clone())
    })
}

/// `hermes_cli.config_secret_refs:masked_display_value`
fn masked_display_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let value = locals.take("value");
        let is_secret_config_key = world
            .look_up("hermes_cli.config:_is_secret_config_key")
            .await?;
        let maskable_secret_text = world
            .look_up("hermes_cli.config_secret_display:_maskable_secret_text")
            .await?;
        let redact_config_value = world
            .look_up("hermes_cli.config_secret_display:redact_config_value")
            .await?;
        let mut text_ = Val::None;
        if !(world
            .is_true(&{
                text_ = world
                    .call(
                        &maskable_secret_text,
                        "__call__",
                        Args::new([value.clone()]),
                    )
                    .await?;
                text_.clone()
            })
            .await?)
        {
            return world
                .call(&redact_config_value, "__call__", Args::new([value.clone()]))
                .await;
        }
        if world
            .is_true(
                &world
                    .call(&is_secret_config_key, "__call__", Args::new([key.clone()]))
                    .await?,
            )
            .await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.config_secret_refs:is_env_reference",
                        Args::new([text_.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            let mask_secret = world.look_up("agent.redact:mask_secret").await?;
            return world
                .call(&mask_secret, "__call__", Args::new([text_.clone()]))
                .await;
        }
        Ok(value.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.config_secret_refs:_env_slug", env_slug),
    code!(
        "hermes_cli.config_secret_refs:model_api_key_env",
        model_api_key_env
    ),
    code!(
        "hermes_cli.config_secret_refs:aux_api_key_env",
        aux_api_key_env
    ),
    code!("hermes_cli.config_secret_refs:_digest", digest),
    code!(
        "hermes_cli.config_secret_refs:_canonical_endpoint",
        canonical_endpoint
    ),
    code!(
        "hermes_cli.config_secret_refs:endpoint_identity",
        endpoint_identity
    ),
    code!(
        "hermes_cli.config_secret_refs:endpoint_api_key_env",
        endpoint_api_key_env
    ),
    code!(
        "hermes_cli.config_secret_refs:provider_name_key_env",
        provider_name_key_env
    ),
    code!(
        "hermes_cli.config_secret_refs:_credential_blocks",
        credential_blocks
    ),
    code!(
        "hermes_cli.config_secret_refs:env_reference_owners",
        env_reference_owners
    ),
    code!(
        "hermes_cli.config_secret_refs:env_still_referenced",
        env_still_referenced
    ),
    code!(
        "hermes_cli.config_secret_refs:_block_base_url",
        block_base_url
    ),
    code!(
        "hermes_cli.config_secret_refs:other_endpoint_reads",
        other_endpoint_reads
    ),
    code!(
        "hermes_cli.config_secret_refs:_refuse_cross_endpoint_overwrite",
        refuse_cross_endpoint_overwrite
    ),
    code!(
        "hermes_cli.config_secret_refs:_endpoint_key_envs",
        endpoint_key_envs
    ),
    code!(
        "hermes_cli.config_secret_refs:known_endpoint_key_env",
        known_endpoint_key_env
    ),
    code!(
        "hermes_cli.config_secret_refs:shared_endpoint_key_envs",
        shared_endpoint_key_envs
    ),
    code!(
        "hermes_cli.config_secret_refs:repoint_endpoint_key_env",
        repoint_endpoint_key_env
    ),
    code!(
        "hermes_cli.config_secret_refs:dashboard_endpoint_key_env",
        dashboard_endpoint_key_env
    ),
    code!(
        "hermes_cli.config_secret_refs:is_env_reference",
        is_env_reference
    ),
    code!(
        "hermes_cli.config_secret_refs:refs_supported",
        refs_supported
    ),
    code!("hermes_cli.config_secret_refs:store_secret", store_secret),
    code!(
        "hermes_cli.config_secret_refs:secret_ref_for",
        secret_ref_for
    ),
    code!(
        "hermes_cli.config_secret_refs:secret_key_env_for",
        secret_key_env_for
    ),
    code!("hermes_cli.config_secret_refs:_literal_path", literal_path),
    code!("hermes_cli.config_secret_refs:_config_block", config_block),
    code!(
        "hermes_cli.config_secret_refs:_custom_provider_entry_key_env",
        custom_provider_entry_key_env
    ),
    code!(
        "hermes_cli.config_secret_refs:config_path_api_key_env",
        config_path_api_key_env
    ),
    code!(
        "hermes_cli.config_secret_refs:config_set_secret_value",
        config_set_secret_value
    ),
    code!(
        "hermes_cli.config_secret_refs:masked_display_value",
        masked_display_value
    ),
];
