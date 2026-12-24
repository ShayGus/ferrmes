//! `hermes_cli.auth` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.auth:is_actual_local_base_url`
fn is_actual_local_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let mut host = Val::None;
        let mut done_1 = block(async {
            host = world
                .call(
                    &world
                        .call(
                            &{
                                let first_2 = world
                                    .get(
                                        &call(
                                            world,
                                            "hermes_cli.auth:urlparse",
                                            Args::new([{
                                                let first_3 = base_url.clone();
                                                if world.is_true(&first_3).await? {
                                                    first_3
                                                } else {
                                                    text("")
                                                }
                                            }]),
                                        )
                                        .await?,
                                        "hostname",
                                    )
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            },
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    "rstrip",
                    Args::new([text(".")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::Bool(
            contains(
                world,
                &set(
                    world,
                    vec![
                        text("localhost"),
                        text("127.0.0.1"),
                        text("::1"),
                        text("0.0.0.0"),
                    ],
                )
                .await?,
                &host,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.auth:normalize_actual_base_url`
fn normalize_actual_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let url = world
            .call(
                &world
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
                    .await?,
                "rstrip",
                Args::new([text("/")]),
            )
            .await?;
        if !world.is_true(&url).await? {
            return world
                .look_up("hermes_cli.auth:DEFAULT_ACTUAL_BASE_URL")
                .await;
        }
        let mut host = Val::None;
        let mut path = Val::None;
        let mut done_2 = block(async {
            let parsed = call(world, "hermes_cli.auth:urlparse", Args::new([url.clone()])).await?;
            host = world
                .call(
                    &world
                        .call(
                            &{
                                let first_3 = world.get(&parsed, "hostname").await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            },
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    "rstrip",
                    Args::new([text(".")]),
                )
                .await?;
            path = world
                .call(
                    &world.get(&parsed, "path").await?,
                    "rstrip",
                    Args::new([text("/")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    return Ok(Flow::Return(url.clone()));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if (contains(world, &set(world, vec![text(""), text("/")]).await?, &path).await?)
            && ((equal(world, &host, &text("api.actual.inc")).await?)
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.auth:is_actual_local_base_url",
                            Args::new([url.clone()]),
                        )
                        .await?,
                    )
                    .await?)
        {
            return op(world, Op::Add, &url, &text("/v1")).await;
        }
        Ok(url.clone())
    })
}

/// `hermes_cli.auth:_api_key_provider`
fn api_key_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let id = locals.take("id");
        let name = locals.take("name");
        let inference_base_url = locals.take("inference_base_url");
        let api_key_env_vars = locals.take("api_key_env_vars");
        let base_url_env_var = locals.take("base_url_env_var");
        let auth_type = locals.take("auth_type");
        call(
            world,
            "hermes_cli.auth:ProviderConfig",
            Args::default()
                .with("id", id.clone())
                .with("name", name.clone())
                .with("auth_type", auth_type.clone())
                .with("inference_base_url", inference_base_url.clone())
                .with("api_key_env_vars", api_key_env_vars.clone())
                .with("base_url_env_var", base_url_env_var.clone()),
        )
        .await
    })
}

/// `hermes_cli.auth:get_anthropic_key`
fn get_anthropic_key(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let get_env_value_prefer_dotenv = world
            .look_up("hermes_cli.config:get_env_value_prefer_dotenv")
            .await?;
        let env_vars = world
            .get(
                &item(
                    world,
                    &world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?,
                    &text("anthropic"),
                )
                .await?,
                "api_key_env_vars",
            )
            .await?;
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &world
                    .iterator(&list({
                        let mut all_5 = Vec::new();
                        let mut each_6 = Each::of(world, &env_vars).await?;
                        while let Some(thing_7) = each_6.next(world).await? {
                            let var = thing_7;
                            all_5.push({
                                let first_8 = world
                                    .call(
                                        &get_env_value_prefer_dotenv,
                                        "__call__",
                                        Args::new([var.clone()]),
                                    )
                                    .await?;
                                if world.is_true(&first_8).await? {
                                    first_8
                                } else {
                                    text("")
                                }
                            });
                        }
                        all_5
                    }))
                    .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let v = thing_4;
                if !world.is_true(&v).await? {
                    continue;
                }
                found_1 = Some(v.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => text(""),
            }
        })
    })
}

/// `hermes_cli.auth:_is_placeholder_shape`
fn is_placeholder_shape(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let lowered = world.call(&value, "lower", Args::default()).await?;
        if world
            .is_true(
                &world
                    .call(&lowered, "startswith", Args::new([text("your_")]))
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&lowered, "endswith", Args::new([text("_here")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut tail = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.auth:_PLACEHOLDER_KEY_PREFIXES")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let prefix = thing_2;
            if world
                .is_true(
                    &world
                        .call(&lowered, "startswith", Args::new([prefix.clone()]))
                        .await?,
                )
                .await?
            {
                tail = item(
                    world,
                    &lowered,
                    &slice(
                        world,
                        call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                        Val::None,
                        Val::None,
                    )
                    .await?,
                )
                .await?;
                if world.is_true(&tail).await? && {
                    let mut found_3 = true;
                    let mut each_5 = Each::of(world, &tail).await?;
                    'search_4: while let Some(thing_6) = each_5.next(world).await? {
                        let c = thing_6;
                        if !(equal(world, &c, &text("x")).await?) {
                            found_3 = false;
                            break 'search_4;
                        }
                    }
                    found_3
                } {
                    return Ok(Val::Bool(true));
                }
            }
        }
        let stripped = world
            .call(
                &world
                    .call(
                        &world
                            .call(&lowered, "replace", Args::new([text(" "), text("")]))
                            .await?,
                        "replace",
                        Args::new([text("-"), text("")]),
                    )
                    .await?,
                "replace",
                Args::new([text("_"), text("")]),
            )
            .await?;
        Ok({
            let first_11 = call(world, "builtins:bool", Args::new([stripped.clone()])).await?;
            if world.is_true(&first_11).await? {
                Val::Bool({
                    let mut found_7 = true;
                    let mut each_9 = Each::of(world, &stripped).await?;
                    'search_8: while let Some(thing_10) = each_9.next(world).await? {
                        let c = thing_10;
                        if !(equal(world, &c, &text("x")).await?) {
                            found_7 = false;
                            break 'search_8;
                        }
                    }
                    found_7
                })
            } else {
                first_11
            }
        })
    })
}

/// `hermes_cli.auth:has_usable_secret`
fn has_usable_secret(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let min_length = locals.take("min_length");
        if !(world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let cleaned = world.call(&value, "strip", Args::default()).await?;
        Ok(Val::Bool(
            (ordered(
                world,
                &call(world, "builtins:len", Args::new([cleaned.clone()])).await?,
                &min_length,
                std::cmp::Ordering::is_ge,
            )
            .await?)
                && (!contains(
                    world,
                    &world
                        .look_up("hermes_cli.auth:_PLACEHOLDER_SECRET_VALUES")
                        .await?,
                    &world.call(&cleaned, "lower", Args::default()).await?,
                )
                .await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.auth:_is_placeholder_shape",
                            Args::new([cleaned.clone()]),
                        )
                        .await?,
                    )
                    .await?),
        ))
    })
}

/// `hermes_cli.auth:_matches_key_prefix`
fn matches_key_prefix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let val = locals.take("val");
        world
            .call(
                &val,
                "startswith",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.auth:KNOWN_PROVIDER_KEY_PREFIXES")
                            .await?,
                        "get",
                        Args::new([provider_id.clone(), Val::tuple([])]),
                    )
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.auth:looks_like_openrouter_key`
fn looks_like_openrouter_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        call(
            world,
            "hermes_cli.auth:_matches_key_prefix",
            Args::new([
                text("openrouter"),
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = value.clone();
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
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.auth:_usable_declared_secret`
fn usable_declared_secret(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let value = locals.take("value");
        let source = locals.take("source");
        let val = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = value.clone();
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
            .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:has_usable_secret",
                    Args::new([val.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let prefixes = world
            .call(
                &world
                    .look_up("hermes_cli.auth:KNOWN_PROVIDER_KEY_PREFIXES")
                    .await?,
                "get",
                Args::new([provider_id.clone()]),
            )
            .await?;
        if world.is_true(&prefixes).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:_matches_key_prefix",
                        Args::new([provider_id.clone(), val.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            world.call(&world.look_up("hermes_cli.auth:logger").await?, "warning", Args::new([text("Ignoring %s for provider %r: value does not match the expected key prefix (%s). Falling back to the next credential source. Fix or remove the malformed key to silence this warning."), source.clone(), provider_id.clone(), world.call(&text(" or "), "join", Args::new([prefixes.clone()])).await?])).await?;
            return Ok(Val::None);
        }
        Ok(val.clone())
    })
}

/// `hermes_cli.auth:_model_level_key_env`
fn model_level_key_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let mut model_cfg = Val::None;
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            model_cfg = world
                .call(
                    &{
                        let first_2 = world
                            .call(&load_config, "__call__", Args::default())
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("model")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(text(""));
        }
        if !equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = world
                                        .call(&model_cfg, "get", Args::new([text("provider")]))
                                        .await?;
                                    if world.is_true(&first_4).await? {
                                        first_4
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
                    "lower",
                    Args::default(),
                )
                .await?,
            &provider_id,
        )
        .await?
        {
            return Ok(text(""));
        }
        world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_6 = world
                            .call(&model_cfg, "get", Args::new([text("key_env")]))
                            .await?;
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            {
                                let first_5 = world
                                    .call(&model_cfg, "get", Args::new([text("api_key_env")]))
                                    .await?;
                                if world.is_true(&first_5).await? {
                                    first_5
                                } else {
                                    text("")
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

/// `hermes_cli.auth:_resolve_api_key_provider_secret`
fn resolve_api_key_provider_secret(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let pconfig = locals.take("pconfig");
        let profile = call(
            world,
            "hermes_cli.auth:_credential_profile",
            Args::new([provider_id.clone()]),
        )
        .await?;
        let owned = if world.is_true(&profile).await? {
            world
                .call(&profile, "resolve_api_key_secret", Args::default())
                .await?
        } else {
            Val::None
        };
        if !owned.is_none() {
            return Ok(owned.clone());
        }
        let get_env_value_prefer_dotenv = world
            .look_up("hermes_cli.config:get_env_value_prefer_dotenv")
            .await?;
        let key_env = call(
            world,
            "hermes_cli.auth:_model_level_key_env",
            Args::new([provider_id.clone()]),
        )
        .await?;
        let mut val = Val::None;
        if world.is_true(&key_env).await? {
            val = call(
                world,
                "hermes_cli.auth:_usable_declared_secret",
                Args::new([
                    provider_id.clone(),
                    world
                        .call(
                            &get_env_value_prefer_dotenv,
                            "__call__",
                            Args::new([key_env.clone()]),
                        )
                        .await?,
                    key_env.clone(),
                ]),
            )
            .await?;
            if world.is_true(&val).await? {
                return Ok(Val::tuple([val.clone(), key_env.clone()]));
            }
        }
        let mut each_1 = Each::of(world, &world.get(&pconfig, "api_key_env_vars").await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let env_var = thing_2;
            val = call(
                world,
                "hermes_cli.auth:_usable_declared_secret",
                Args::new([
                    provider_id.clone(),
                    world
                        .call(
                            &get_env_value_prefer_dotenv,
                            "__call__",
                            Args::new([env_var.clone()]),
                        )
                        .await?,
                    env_var.clone(),
                ]),
            )
            .await?;
            if world.is_true(&val).await? {
                return Ok(Val::tuple([val.clone(), env_var.clone()]));
            }
        }
        let pool_source = {
            let mut shown_3 = String::new();
            shown_3.push_str("credential_pool:");
            shown_3 += &shown(world, &provider_id, ' ', "").await?;
            Val::from(shown_3)
        };
        let mut done_4 = block(async {
            let load_pool = world.look_up("agent.credential_pool:load_pool").await?;
            let pool = world
                .call(&load_pool, "__call__", Args::new([provider_id.clone()]))
                .await?;
            if world.is_true(&pool).await?
                && world
                    .is_true(
                        &world
                            .call(&pool, "has_credentials", Args::default())
                            .await?,
                    )
                    .await?
            {
                let mut entry = world.call(&pool, "peek", Args::default()).await?;
                let candidates = if !entry.is_none() {
                    list(vec![entry.clone()])
                } else {
                    list(vec![])
                };
                let mut done_5 = block(async {
                    let mut each_6 =
                        Each::of(world, &world.call(&pool, "entries", Args::default()).await?)
                            .await?;
                    while let Some(thing_7) = each_6.next(world).await? {
                        let extra = thing_7;
                        if !extra.is_none() && {
                            let mut found_8 = true;
                            let mut each_10 = Each::of(world, &candidates).await?;
                            'search_9: while let Some(thing_11) = each_10.next(world).await? {
                                let c = thing_11;
                                if !(!is_same(&extra, &c)) {
                                    found_8 = false;
                                    break 'search_9;
                                }
                            }
                            found_8
                        } {
                            world
                                .call(&candidates, "append", Args::new([extra.clone()]))
                                .await?;
                        }
                    }
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_12) = &done_5 {
                    let error_12 = error_12.clone();
                    if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                        done_5 = block(async { Ok(Flow::Next) }).await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                let mut each_13 = Each::of(world, &candidates).await?;
                while let Some(thing_14) = each_13.next(world).await? {
                    entry = thing_14;
                    let key = {
                        let first_15 = call(
                            world,
                            "builtins:getattr",
                            Args::new([entry.clone(), text("access_token"), text("")]),
                        )
                        .await?;
                        if world.is_true(&first_15).await? {
                            first_15
                        } else {
                            call(
                                world,
                                "builtins:getattr",
                                Args::new([entry.clone(), text("runtime_api_key"), text("")]),
                            )
                            .await?
                        }
                    };
                    val = call(
                        world,
                        "hermes_cli.auth:_usable_declared_secret",
                        Args::new([provider_id.clone(), key.clone(), pool_source.clone()]),
                    )
                    .await?;
                    if world.is_true(&val).await? {
                        return Ok(Flow::Return(Val::tuple([val.clone(), pool_source.clone()])));
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_16) = &done_4 {
            let error_16 = error_16.clone();
            if takes(world, &error_16, &world.name("builtins:Exception")?).await? {
                done_4 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([text(""), text("")]))
    })
}

/// `hermes_cli.auth:is_rate_limited_auth_error`
fn is_rate_limited_auth_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&error, &world.look_up("hermes_cli.auth:AuthError").await?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(
                        !(world
                            .is_true(&world.get(&error, "relogin_required").await?)
                            .await?),
                    );
                    if world.is_true(&first_1).await? {
                        Val::Bool(
                            contains(
                                world,
                                &Val::tuple([
                                    world
                                        .look_up("hermes_cli.auth:CODEX_RATE_LIMITED_CODE")
                                        .await?,
                                    world
                                        .look_up("hermes_cli.auth:MODEL_RATE_LIMITED_CODE")
                                        .await?,
                                ]),
                                &world.get(&error, "code").await?,
                            )
                            .await?,
                        )
                    } else {
                        first_1
                    }
                }
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.auth:primary_failure_wording`
fn primary_failure_wording(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:is_rate_limited_auth_error",
                    Args::new([error.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::tuple([
                text("rate-limited (429)"),
                text("Primary provider quota exhausted"),
            ]));
        }
        Ok(Val::tuple([
            text("auth failed"),
            text("Primary auth failed"),
        ]))
    })
}

/// `hermes_cli.auth:format_auth_error`
fn format_auth_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let error = locals.take("error");
        if !(world
            .is_instance(&error, &world.look_up("hermes_cli.auth:AuthError").await?)
            .await?)
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:is_rate_limited_auth_error",
                        Args::new([error.clone()]),
                    )
                    .await?,
                )
                .await?
            || (contains(
                world,
                &world
                    .look_up("hermes_cli.auth:CLI_LOGIN_REFUSAL_CODES")
                    .await?,
                &world.get(&error, "code").await?,
            )
            .await?)
        {
            return call(world, "builtins:str", Args::new([error.clone()])).await;
        }
        if world
            .is_true(&world.get(&error, "relogin_required").await?)
            .await?
        {
            let profile_cli_selector = world
                .look_up("hermes_constants:profile_cli_selector")
                .await?;
            return Ok({
                let mut shown_1 = String::new();
                shown_1 += &shown(world, &error, ' ', "").await?;
                shown_1.push_str(" Run `hermes ");
                shown_1 += &shown(
                    world,
                    &world
                        .call(&profile_cli_selector, "__call__", Args::default())
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_1.push_str("model` to re-authenticate.");
                Val::from(shown_1)
            });
        }
        if contains(
            world,
            &world
                .look_up("hermes_cli.auth:_ENTITLEMENT_ERROR_CODES")
                .await?,
            &world.get(&error, "code").await?,
        )
        .await?
        {
            if equal(world, &world.get(&error, "provider").await?, &text("nous")).await? {
                return call(
                    world,
                    "hermes_cli.auth:_format_nous_entitlement_auth_error",
                    Args::new([error.clone()]),
                )
                .await;
            }
            let generic = world
                .call(
                    &world
                        .look_up("hermes_cli.auth:_GENERIC_ENTITLEMENT_MESSAGES")
                        .await?,
                    "get",
                    Args::new([world.get(&error, "code").await?]),
                )
                .await?;
            if world.is_true(&generic).await? {
                return Ok(generic.clone());
            }
        }
        if equal(
            world,
            &world.get(&error, "code").await?,
            &text("temporarily_unavailable"),
        )
        .await?
        {
            return Ok({
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &error, ' ', "").await?;
                shown_2.push_str(" Please retry in a few seconds.");
                Val::from(shown_2)
            });
        }
        call(world, "builtins:str", Args::new([error.clone()])).await
    })
}

/// `hermes_cli.auth:_nonempty_str`
fn nonempty_str(mut locals: Locals) -> BoxFuture<'static, Result> {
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
                    Args::new([world.call(&value, "strip", Args::default()).await?]),
                )
                .await?
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.auth:_auth_file_path`
fn auth_file_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let path = op(
            world,
            Op::Div,
            &call(world, "hermes_cli.auth:get_hermes_home", Args::default()).await?,
            &text("auth.json"),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("PYTEST_CURRENT_TEST")]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:_same_path",
                        Args::new([
                            path.clone(),
                            op(
                                world,
                                Op::Div,
                                &op(
                                    world,
                                    Op::Div,
                                    &world
                                        .call(
                                            &world.look_up("hermes_cli.auth:Path").await?,
                                            "home",
                                            Args::default(),
                                        )
                                        .await?,
                                    &text(".hermes"),
                                )
                                .await?,
                                &text("auth.json"),
                            )
                            .await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            return Err(raised(world, &call(world, "builtins:RuntimeError", Args::new([{ let mut shown_1 = String::new();
shown_1.push_str("Refusing to touch real user auth store during test run: ");
shown_1 += &shown(world, &path, ' ', "").await?;
shown_1.push_str(". Set HERMES_HOME to a tmp_path in your test fixture, or run via scripts/run_tests.sh for hermetic CI-parity env.");
Val::from(shown_1) }])).await?).await);
        }
        Ok(path.clone())
    })
}

/// `hermes_cli.auth:_global_auth_file_path`
fn global_auth_file_path(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut global_root = Val::None;
        let mut done_1 = block(async {
            let get_default_hermes_root = world
                .look_up("hermes_constants:get_default_hermes_root")
                .await?;
            global_root = world
                .call(&get_default_hermes_root, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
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
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:same_dir",
                        Args::new([
                            call(world, "hermes_cli.auth:get_hermes_home", Args::default()).await?,
                            global_root.clone(),
                        ]),
                    )
                    .await?,
                )
                .await?
            {
                Val::None
            } else {
                op(world, Op::Div, &global_root, &text("auth.json")).await?
            },
        )
    })
}

/// `hermes_cli.auth:_load_global_auth_store`
fn load_global_auth_store(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let global_path = call(
            world,
            "hermes_cli.auth:_global_auth_file_path",
            Args::default(),
        )
        .await?;
        if global_path.is_none()
            || !(world
                .is_true(&world.call(&global_path, "exists", Args::default()).await?)
                .await?)
        {
            put_global(
                world,
                "hermes_cli.auth",
                "_global_auth_store_cache",
                Val::None,
            )
            .await?;
            return Ok(NewDict::default().done());
        }
        let mut cache_key = Val::None;
        let mut done_1 = block(async {
            cache_key = Val::tuple([
                call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(
                            &global_path,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.auth:file_cache_version",
                    Args::new([global_path.clone()]),
                )
                .await?,
            ]);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    cache_key = Val::None;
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
        let cached = world
            .look_up("hermes_cli.auth:_global_auth_store_cache")
            .await?;
        if !cache_key.is_none()
            && !cached.is_none()
            && (equal(
                world,
                &item(
                    world,
                    &cached,
                    &slice(world, Val::None, Val::Int(2), Val::None).await?,
                )
                .await?,
                &cache_key,
            )
            .await?)
        {
            return item(world, &cached, &Val::Int(2)).await;
        }
        if world
            .is_true(
                &call(
                    world,
                    "os:environ.get",
                    Args::new([text("PYTEST_CURRENT_TEST")]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(&call(world, "os:environ.get", Args::new([text("HOME")])).await?)
                .await?
        {
            let real_root = op(
                world,
                Op::Div,
                &op(
                    world,
                    Op::Div,
                    &call(
                        world,
                        "hermes_cli.auth:Path",
                        Args::new([item(
                            world,
                            &world.look_up("os:environ").await?,
                            &text("HOME"),
                        )
                        .await?]),
                    )
                    .await?,
                    &text(".hermes"),
                )
                .await?,
                &text("auth.json"),
            )
            .await?;
            let mut done_3 = block(async {
                if equal(
                    world,
                    &call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "posixpath:abspath",
                            Args::new([global_path.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                    &call(
                        world,
                        "posixpath:normcase",
                        Args::new([call(
                            world,
                            "posixpath:abspath",
                            Args::new([real_root.clone()]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?
                {
                    put_global(
                        world,
                        "hermes_cli.auth",
                        "_global_auth_store_cache",
                        Val::None,
                    )
                    .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                    done_3 = block(async { Ok(Flow::Next) }).await;
                }
            }
            match done_3? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut store = Val::None;
        let mut done_5 = block(async {
            store = call(
                world,
                "hermes_cli.auth:_load_auth_store",
                Args::new([global_path.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_5 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_5 = block(async {
                    put_global(
                        world,
                        "hermes_cli.auth",
                        "_global_auth_store_cache",
                        Val::None,
                    )
                    .await?;
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_5? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !cache_key.is_none() {
            put_global(
                world,
                "hermes_cli.auth",
                "_global_auth_store_cache",
                Val::tuple({
                    let mut all_7 = Vec::new();
                    all_7.extend(world.items(&cache_key).await?);
                    all_7.push(store.clone());
                    all_7
                }),
            )
            .await?;
        }
        Ok(store.clone())
    })
}

/// `hermes_cli.auth:_same_path`
fn same_path(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                equal(
                    world,
                    &world
                        .call(
                            &left,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?,
                    &world
                        .call(
                            &right,
                            "resolve",
                            Args::default().with("strict", Val::Bool(false)),
                        )
                        .await?,
                )
                .await?,
            )));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(equal(world, &left, &right).await?)));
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

/// `hermes_cli.auth:_is_same_auth_store`
fn is_same_auth_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let left = locals.take("left");
        let right = locals.take("right");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:_same_path",
                    Args::new([left.clone(), right.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&left, "samefile", Args::new([right.clone()]))
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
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

/// `hermes_cli.auth:_auth_lock_holder_for`
fn auth_lock_holder_for(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target_path = locals.take("target_path");
        let scope_1 = world
            .look_up("hermes_cli.auth:_auth_target_lock_holders_guard")
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .look_up("hermes_cli.auth:_auth_target_lock_holders")
                            .await?,
                        "setdefault",
                        Args::new([
                            call(
                                world,
                                "hermes_cli.auth:_resolved_key",
                                Args::new([target_path.clone()]),
                            )
                            .await?,
                            call(world, "threading:local", Args::default()).await?,
                        ]),
                    )
                    .await?,
            ));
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

/// `hermes_cli.auth:_kernel_lock`
fn kernel_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_file = locals.take("lock_file");
        let acquire = locals.take("acquire");
        if world.is_true(&world.look_up("fcntl").await?).await? {
            call(
                world,
                "fcntl:flock",
                Args::new([
                    world.call(&lock_file, "fileno", Args::default()).await?,
                    if world.is_true(&acquire).await? {
                        op(
                            world,
                            Op::Or,
                            &world.look_up("fcntl:LOCK_EX").await?,
                            &world.look_up("fcntl:LOCK_NB").await?,
                        )
                        .await?
                    } else {
                        world.look_up("fcntl:LOCK_UN").await?
                    },
                ]),
            )
            .await?;
        } else {
            world
                .call(&lock_file, "seek", Args::new([Val::Int(0)]))
                .await?;
            world
                .call(
                    &world.look_up("hermes_cli.auth:msvcrt").await?,
                    "locking",
                    Args::new([
                        world.call(&lock_file, "fileno", Args::default()).await?,
                        if world.is_true(&acquire).await? {
                            world
                                .get(&world.look_up("hermes_cli.auth:msvcrt").await?, "LK_NBLCK")
                                .await?
                        } else {
                            world
                                .get(&world.look_up("hermes_cli.auth:msvcrt").await?, "LK_UNLCK")
                                .await?
                        },
                        Val::Int(1),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_is_lock_contention`
fn is_lock_contention(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        if world
            .is_instance(&exc, &world.name("builtins:BlockingIOError")?)
            .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("hermes_cli.auth:_LOCK_CONTENTION_ERRNOS")
                    .await?,
                &world.get(&exc, "errno").await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.auth:_lock_holder_hint`
fn lock_holder_hint(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_path = locals.take("lock_path");
        let mut pid = Val::None;
        let mut done_1 = block(async {
            let first_token = item(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &lock_path,
                                "read_text",
                                Args::default()
                                    .with("encoding", text("utf-8-sig"))
                                    .with("errors", text("replace")),
                            )
                            .await?,
                        "split",
                        Args::default(),
                    )
                    .await?,
                &Val::Int(0),
            )
            .await?;
            pid = call(world, "builtins:int", Args::new([first_token.clone()])).await?;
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
                    world.name("builtins:IndexError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(text("")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if (ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_le).await?)
            || (equal(
                world,
                &pid,
                &call(world, "os:getpid", Args::default()).await?,
            )
            .await?)
        {
            return Ok(text(""));
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:pid_exists_stdlib",
                    Args::new([pid.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(text(""));
        }
        Ok({
            let mut shown_3 = String::new();
            shown_3.push_str("another hermes process (pid ");
            shown_3 += &shown(world, &pid, ' ', "").await?;
            shown_3.push_str(") probably still holds it");
            Val::from(shown_3)
        })
    })
}

/// `hermes_cli.auth:_stamp_lock_holder_pid`
fn stamp_lock_holder_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_file = locals.take("lock_file");
        let mut done_1 = block(async {
            world
                .call(&lock_file, "truncate", Args::new([Val::Int(0)]))
                .await?;
            world
                .call(
                    &lock_file,
                    "write",
                    Args::new([{
                        let mut shown_2 = String::new();
                        shown_2 += &shown(
                            world,
                            &call(world, "os:getpid", Args::default()).await?,
                            ' ',
                            "",
                        )
                        .await?;
                        shown_2.push_str("\n");
                        Val::from(shown_2)
                    }]),
                )
                .await?;
            world.call(&lock_file, "flush", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.auth:_clear_stamped_lock_holder_pid`
fn clear_stamped_lock_holder_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_file = locals.take("lock_file");
        let mut done_1 = block(async {
            world
                .call(&lock_file, "truncate", Args::new([Val::Int(0)]))
                .await?;
            if world
                .is_true(&world.look_up("hermes_cli.auth:msvcrt").await?)
                .await?
            {
                world
                    .call(&lock_file, "write", Args::new([text(" ")]))
                    .await?;
            }
            world.call(&lock_file, "flush", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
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

/// `hermes_cli.auth:_file_lock`
fn file_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let lock_path = locals.take("lock_path");
        let holder = locals.take("holder");
        let timeout_seconds = locals.take("timeout_seconds");
        let timeout_message = locals.take("timeout_message");
        if ordered(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([holder.clone(), text("depth"), Val::Int(0)]),
            )
            .await?,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            let own_1 = holder.clone();
            let new = change(
                world,
                Op::Add,
                &world.get(&own_1, "depth").await?,
                &Val::Int(1),
            )
            .await?;
            world.set(&own_1, "depth", new).await?;
            let done_2 = block(async {
                locals.give(world.get(&holder, "lock_file").await?).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_3 = block(async {
                let own_4 = holder.clone();
                let new = change(
                    world,
                    Op::Sub,
                    &world.get(&own_4, "depth").await?,
                    &Val::Int(1),
                )
                .await?;
                world.set(&own_4, "depth", new).await?;
                Ok(Flow::Next)
            })
            .await?;
            match end_3 {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            match done_2? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.auth:mkdir_under_hermes_home",
            Args::new([world.get(&lock_path, "parent").await?]),
        )
        .await?;
        let scope_5 = call(world, "hermes_cli.auth:ExitStack", Args::default()).await?;
        let entered_7 = enter(world, &scope_5).await?;
        let done_6 = block(async {
            let stack = entered_7;
            let mut lock_file = Val::None;
            if (!world.look_up("fcntl").await?.is_none())
                || (!world.look_up("hermes_cli.auth:msvcrt").await?.is_none())
            {
                if world
                    .is_true(&world.look_up("hermes_cli.auth:msvcrt").await?)
                    .await?
                    && (!(world
                        .is_true(&world.call(&lock_path, "exists", Args::default()).await?)
                        .await?)
                        || (equal(
                            world,
                            &world
                                .get(
                                    &world.call(&lock_path, "stat", Args::default()).await?,
                                    "st_size",
                                )
                                .await?,
                            &Val::Int(0),
                        )
                        .await?))
                {
                    let mut done_8 = block(async {
                        world
                            .call(
                                &lock_path,
                                "write_text",
                                Args::new([text(" ")]).with("encoding", text("utf-8")),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_9) = &done_8 {
                        let error_9 = error_9.clone();
                        if takes(
                            world,
                            &error_9,
                            &Val::tuple([
                                world.name("builtins:OSError")?,
                                world.name("builtins:PermissionError")?,
                            ]),
                        )
                        .await?
                        {
                            done_8 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    match done_8? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                lock_file = world
                    .call(
                        &stack,
                        "enter_context",
                        Args::new([call(
                            world,
                            "hermes_cli.auth:open_lock_file",
                            Args::new([
                                lock_path.clone(),
                                if world
                                    .is_true(&world.look_up("hermes_cli.auth:msvcrt").await?)
                                    .await?
                                {
                                    text("r+")
                                } else {
                                    text("a+")
                                },
                            ]),
                        )
                        .await?]),
                    )
                    .await?;
                let deadline = op(
                    world,
                    Op::Add,
                    &call(world, "time:monotonic", Args::default()).await?,
                    &if ordered(
                        world,
                        &timeout_seconds,
                        &Val::Int(0),
                        std::cmp::Ordering::is_le,
                    )
                    .await?
                    {
                        Val::Float(0.0)
                    } else {
                        call(
                            world,
                            "builtins:max",
                            Args::new([Val::Float(1.0), timeout_seconds.clone()]),
                        )
                        .await?
                    },
                )
                .await?;
                let mut exc = Val::None;
                let mut hint = Val::None;
                loop {
                    let mut done_10 = block(async {
                        call(
                            world,
                            "hermes_cli.auth:_kernel_lock",
                            Args::new([lock_file.clone(), Val::Bool(true)]),
                        )
                        .await?;
                        return Ok(Flow::Break);
                    })
                    .await;
                    if let Err(error_11) = &done_10 {
                        let error_11 = error_11.clone();
                        if takes(
                            world,
                            &error_11,
                            &Val::tuple([
                                world.name("builtins:BlockingIOError")?,
                                world.name("builtins:OSError")?,
                                world.name("builtins:PermissionError")?,
                            ]),
                        )
                        .await?
                        {
                            exc = Val::from(error_11.clone());
                            done_10 = block(async {
                                if !(world
                                    .is_true(
                                        &call(
                                            world,
                                            "hermes_cli.auth:_is_lock_contention",
                                            Args::new([exc.clone()]),
                                        )
                                        .await?,
                                    )
                                    .await?)
                                {
                                    return Err(error_11.clone());
                                }
                                if ordered(
                                    world,
                                    &call(world, "time:monotonic", Args::default()).await?,
                                    &deadline,
                                    std::cmp::Ordering::is_ge,
                                )
                                .await?
                                {
                                    hint = call(
                                        world,
                                        "hermes_cli.auth:_lock_holder_hint",
                                        Args::new([lock_path.clone()]),
                                    )
                                    .await?;
                                    return Err(raised(
                                        world,
                                        &call(
                                            world,
                                            "builtins:TimeoutError",
                                            Args::new([if world.is_true(&hint).await? {
                                                {
                                                    let mut shown_12 = String::new();
                                                    shown_12 +=
                                                        &shown(world, &timeout_message, ' ', "")
                                                            .await?;
                                                    shown_12.push_str("; ");
                                                    shown_12 +=
                                                        &shown(world, &hint, ' ', "").await?;
                                                    Val::from(shown_12)
                                                }
                                            } else {
                                                timeout_message.clone()
                                            }]),
                                        )
                                        .await?,
                                    )
                                    .await);
                                }
                                call(world, "time:sleep", Args::new([Val::Float(0.05)])).await?;
                                Ok(Flow::Next)
                            })
                            .await;
                        }
                    }
                    match done_10? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        Flow::Break => break,
                        Flow::Continue => continue,
                    }
                }
            }
            let [part_13, part_14] =
                unpack(world, &Val::tuple([Val::Int(1), lock_file.clone()])).await?;
            world.set(&holder, "depth", part_13).await?;
            world.set(&holder, "lock_file", part_14).await?;
            let done_15 = block(async {
                if !lock_file.is_none() {
                    call(
                        world,
                        "hermes_cli.auth:_stamp_lock_holder_pid",
                        Args::new([lock_file.clone()]),
                    )
                    .await?;
                }
                locals.give(lock_file.clone()).await?;
                Ok(Flow::Next)
            })
            .await;
            let end_16 = block(async {
                let [part_17, part_18] =
                    unpack(world, &Val::tuple([Val::Int(0), Val::None])).await?;
                world.set(&holder, "depth", part_17).await?;
                world.set(&holder, "lock_file", part_18).await?;
                if !lock_file.is_none() {
                    call(
                        world,
                        "hermes_cli.auth:_clear_stamped_lock_holder_pid",
                        Args::new([lock_file.clone()]),
                    )
                    .await?;
                    let mut done_19 = block(async {
                        call(
                            world,
                            "hermes_cli.auth:_kernel_lock",
                            Args::new([lock_file.clone(), Val::Bool(false)]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    if let Err(error_20) = &done_19 {
                        let error_20 = error_20.clone();
                        if takes(world, &error_20, &world.name("builtins:OSError")?).await? {
                            done_19 = block(async { Ok(Flow::Next) }).await;
                        }
                    }
                    match done_19? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
                Ok(Flow::Next)
            })
            .await?;
            match end_16 {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            match done_15? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_5, done_6).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_auth_store_lock`
fn auth_store_lock(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout_seconds = locals.take("timeout_seconds");
        let target_path = locals.take("target_path");
        let auth_path = if !target_path.is_none() {
            target_path.clone()
        } else {
            call(world, "hermes_cli.auth:_auth_file_path", Args::default()).await?
        };
        let lock_path = call(
            world,
            "hermes_cli.auth:store_lock_path",
            Args::new([auth_path.clone()]),
        )
        .await?;
        let scope_1 = call(
            world,
            "hermes_cli.auth:_file_lock",
            Args::new([
                lock_path.clone(),
                call(
                    world,
                    "hermes_cli.auth:_auth_lock_holder_for",
                    Args::new([auth_path.clone()]),
                )
                .await?,
                timeout_seconds.clone(),
                {
                    let mut shown_3 = String::new();
                    shown_3.push_str("Timed out waiting for auth store lock (");
                    shown_3 += &shown(world, &lock_path, ' ', "").await?;
                    shown_3.push_str(")");
                    Val::from(shown_3)
                },
            ]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            locals.give(Val::None).await?;
            Ok(Flow::Next)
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

/// `hermes_cli.auth:_empty_auth_store`
fn empty_auth_store(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("version"),
                world.look_up("hermes_cli.auth:AUTH_STORE_VERSION").await?,
            );
            new_1.put(text("providers"), NewDict::default().done());
            new_1.done()
        })
    })
}

/// `hermes_cli.auth:_load_auth_store`
fn load_auth_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut auth_file = locals.take("auth_file");
        auth_file = {
            let first_1 = auth_file.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(world, "hermes_cli.auth:_auth_file_path", Args::default()).await?
            }
        };
        if !(world
            .is_true(&world.call(&auth_file, "exists", Args::default()).await?)
            .await?)
        {
            return call(world, "hermes_cli.auth:_empty_auth_store", Args::default()).await;
        }
        let mut raw = Val::None;
        let mut done_2 = block(async {
            raw = call(
                world,
                "json:loads",
                Args::new([call(
                    world,
                    "hermes_cli.auth:read_store_text",
                    Args::new([auth_file.clone()]),
                )
                .await?]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:OSError")?).await? {
                done_2 = block(async {
world.call(&world.look_up("hermes_cli.auth:logger").await?, "warning", Args::new([text("auth: could not read %s, leaving the store on disk untouched rather than degrading to an empty one"), auth_file.clone()]).with("exc_info", error_3.clone())).await?;
return Err(error_3.clone());
}).await;
            } else if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_3.clone());
                done_2 = block(async {
let corrupt_path = world.call(&auth_file, "with_suffix", Args::new([text(".json.corrupt")])).await?;
let mut preserved = Val::None;
let mut done_4 = block(async {
call(world, "shutil:copy2", Args::new([auth_file.clone(), corrupt_path.clone()])).await?;
preserved = Val::Bool(true);
Ok(Flow::Next)
}).await;
if let Err(error_5) = &done_4 {
let error_5 = error_5.clone();
if takes(world, &error_5, &world.name("builtins:Exception")?).await? {
done_4 = block(async {
preserved = Val::Bool(false);
world.call(&world.look_up("hermes_cli.auth:logger").await?, "debug", Args::new([text("auth: could not preserve a copy of the corrupt store at %s"), corrupt_path.clone()]).with("exc_info", error_5.clone())).await?;
Ok(Flow::Next)
}).await;
}
}
match done_4? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
world.call(&world.look_up("hermes_cli.auth:logger").await?, "warning", Args::new([text("auth: failed to parse %s (%s), starting with empty store. %s %s"), auth_file.clone(), exc.clone(), if world.is_true(&preserved).await? { text("Corrupt file preserved at") } else { text("A copy could NOT be preserved at") }, corrupt_path.clone()])).await?;
return Ok(Flow::Return(call(world, "hermes_cli.auth:_empty_auth_store", Args::default()).await?));
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?
            && (world
                .is_instance(
                    &world
                        .call(&raw, "get", Args::new([text("providers")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
                || world
                    .is_instance(
                        &world
                            .call(&raw, "get", Args::new([text("credential_pool")]))
                            .await?,
                        &world.name("builtins:dict")?,
                    )
                    .await?)
        {
            world
                .call(
                    &raw,
                    "setdefault",
                    Args::new([text("providers"), NewDict::default().done()]),
                )
                .await?;
            if world
                .is_instance(
                    &world
                        .call(&raw, "get", Args::new([text("providers")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
            {
                call(
                    world,
                    "hermes_cli.auth:_migrate_stale_nous_portal_url",
                    Args::new([item(world, &raw, &text("providers")).await?]),
                )
                .await?;
            }
            return Ok(raw.clone());
        }
        if world
            .is_instance(&raw, &world.name("builtins:dict")?)
            .await?
            && world
                .is_instance(
                    &world
                        .call(&raw, "get", Args::new([text("systems")]))
                        .await?,
                    &world.name("builtins:dict")?,
                )
                .await?
        {
            let systems = item(world, &raw, &text("systems")).await?;
            let providers = if contains(world, &systems, &text("nous_portal")).await? {
                {
                    let new_6 = NewDict::default();
                    new_6.put(
                        text("nous"),
                        item(world, &systems, &text("nous_portal")).await?,
                    );
                    new_6.done()
                }
            } else {
                NewDict::default().done()
            };
            return Ok({
                let new_7 = NewDict::default();
                new_7
                    .all(
                        &call(world, "hermes_cli.auth:_empty_auth_store", Args::default()).await?,
                        world,
                    )
                    .await?;
                new_7.put(text("providers"), providers.clone());
                new_7.put(
                    text("active_provider"),
                    if world.is_true(&providers).await? {
                        text("nous")
                    } else {
                        Val::None
                    },
                );
                new_7.done()
            });
        }
        call(world, "hermes_cli.auth:_empty_auth_store", Args::default()).await
    })
}

/// `hermes_cli.auth:_save_private_json`
fn save_private_json(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let data = locals.take("data");
        let fsync_dir = locals.take("fsync_dir");
        let dump_kwargs = locals.take("dump_kwargs");
        let mkdir_under_hermes_home = world
            .look_up("hermes_constants:mkdir_under_hermes_home")
            .await?;
        world
            .call(
                &mkdir_under_hermes_home,
                "__call__",
                Args::new([world.get(&target, "parent").await?]),
            )
            .await?;
        call(
            world,
            "hermes_cli.auth:secure_parent_dir",
            Args::new([target.clone()]),
        )
        .await?;
        call(
            world,
            "hermes_cli.auth:atomic_json_write",
            Args::new([target.clone(), data.clone()])
                .with("mode", Val::Int(384))
                .with("fsync_dir", fsync_dir.clone())
                .all_named(&dump_kwargs, world)
                .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_save_auth_store`
fn save_auth_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_store = locals.take("auth_store");
        let target_path = locals.take("target_path");
        let auth_file = if !target_path.is_none() {
            target_path.clone()
        } else {
            call(world, "hermes_cli.auth:_auth_file_path", Args::default()).await?
        };
        put_item(
            world,
            &auth_store,
            &text("version"),
            world.look_up("hermes_cli.auth:AUTH_STORE_VERSION").await?,
        )
        .await?;
        put_item(
            world,
            &auth_store,
            &text("updated_at"),
            world
                .call(
                    &world
                        .call(
                            &world.look_up("hermes_cli.auth:datetime").await?,
                            "now",
                            Args::new([world.look_up("hermes_cli.auth:UTC").await?]),
                        )
                        .await?,
                    "isoformat",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        call(
            world,
            "hermes_cli.auth:_save_private_json",
            Args::new([auth_file.clone(), auth_store.clone()]).with("fsync_dir", Val::Bool(true)),
        )
        .await?;
        if !target_path.is_none() {
            put_global(
                world,
                "hermes_cli.auth",
                "_global_auth_store_cache",
                Val::None,
            )
            .await?;
        }
        Ok(auth_file.clone())
    })
}

/// `hermes_cli.auth:_store_section`
fn store_section(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_store = locals.take("auth_store");
        let key = locals.take("key");
        let mut section = world
            .call(&auth_store, "get", Args::new([key.clone()]))
            .await?;
        if !(world
            .is_instance(&section, &world.name("builtins:dict")?)
            .await?)
        {
            let value_1 = NewDict::default().done();
            section = value_1.clone();
            put_item(world, &auth_store, &key, value_1.clone()).await?;
        }
        Ok(section.clone())
    })
}

/// `hermes_cli.auth:_provider_state_in`
fn provider_state_in(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let store = locals.take("store");
        let provider_id = locals.take("provider_id");
        let providers = if world.is_true(&store).await? {
            world
                .call(&store, "get", Args::new([text("providers")]))
                .await?
        } else {
            Val::None
        };
        let state = if world
            .is_instance(&providers, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&providers, "get", Args::new([provider_id.clone()]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&state, &world.name("builtins:dict")?)
                .await?
            {
                call(world, "builtins:dict", Args::new([state.clone()])).await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.auth:_load_provider_state_with_source`
fn load_provider_state_with_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_store = locals.take("auth_store");
        let provider_id = locals.take("provider_id");
        let state = call(
            world,
            "hermes_cli.auth:_provider_state_in",
            Args::new([auth_store.clone(), provider_id.clone()]),
        )
        .await?;
        if !state.is_none() {
            return Ok(Val::tuple([
                state.clone(),
                call(world, "hermes_cli.auth:_auth_file_path", Args::default()).await?,
            ]));
        }
        let global_state = call(
            world,
            "hermes_cli.auth:_provider_state_in",
            Args::new([
                call(
                    world,
                    "hermes_cli.auth:_load_global_auth_store",
                    Args::default(),
                )
                .await?,
                provider_id.clone(),
            ]),
        )
        .await?;
        Ok(if !global_state.is_none() {
            Val::tuple([
                global_state.clone(),
                call(
                    world,
                    "hermes_cli.auth:_global_auth_file_path",
                    Args::default(),
                )
                .await?,
            ])
        } else {
            Val::tuple([Val::None, Val::None])
        })
    })
}

/// `hermes_cli.auth:_load_provider_state`
fn load_provider_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_store = locals.take("auth_store");
        let provider_id = locals.take("provider_id");
        item(
            world,
            &call(
                world,
                "hermes_cli.auth:_load_provider_state_with_source",
                Args::new([auth_store.clone(), provider_id.clone()]),
            )
            .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `hermes_cli.auth:_provider_state_transaction`
fn provider_state_transaction(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let timeout_seconds = locals.take("timeout_seconds");
        let scope_1 = call(
            world,
            "hermes_cli.auth:_auth_store_lock",
            Args::new([timeout_seconds.clone()]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            let [part_3, part_4] = unpack(
                world,
                &call(
                    world,
                    "hermes_cli.auth:_load_provider_state_with_source",
                    Args::new([auth_store.clone(), provider_id.clone()]),
                )
                .await?,
            )
            .await?;
            let state = part_3;
            let source_path = part_4;
            if source_path.is_none()
                || world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.auth:_same_path",
                            Args::new([
                                source_path.clone(),
                                call(world, "hermes_cli.auth:_auth_file_path", Args::default())
                                    .await?,
                            ]),
                        )
                        .await?,
                    )
                    .await?
            {
                locals
                    .give(Val::tuple([
                        auth_store.clone(),
                        state.clone(),
                        source_path.clone(),
                    ]))
                    .await?;
                return Ok(Flow::Return(Val::None));
            }
            let scope_5 = call(
                world,
                "hermes_cli.auth:_auth_store_lock",
                Args::new([timeout_seconds.clone()]).with("target_path", source_path.clone()),
            )
            .await?;
            enter(world, &scope_5).await?;
            let done_6 = block(async {
                locals
                    .give(Val::tuple([
                        auth_store.clone(),
                        call(
                            world,
                            "hermes_cli.auth:_provider_state_in",
                            Args::new([
                                call(
                                    world,
                                    "hermes_cli.auth:_load_auth_store",
                                    Args::new([source_path.clone()]),
                                )
                                .await?,
                                provider_id.clone(),
                            ]),
                        )
                        .await?,
                        source_path.clone(),
                    ]))
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_5, done_6).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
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

/// `hermes_cli.auth:_store_provider_state`
fn store_provider_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_store = locals.take("auth_store");
        let provider_id = locals.take("provider_id");
        let state = locals.take("state");
        let set_active = locals.take("set_active");
        call(
            world,
            "hermes_cli.auth:note_store_write",
            Args::new([auth_store.clone(), provider_id.clone(), state.clone()]),
        )
        .await?;
        let new_1 = state.clone();
        put_item(
            world,
            &call(
                world,
                "hermes_cli.auth:_store_section",
                Args::new([auth_store.clone(), text("providers")]),
            )
            .await?,
            &provider_id,
            new_1,
        )
        .await?;
        if world.is_true(&set_active).await? {
            put_item(
                world,
                &auth_store,
                &text("active_provider"),
                provider_id.clone(),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_save_provider_state`
fn save_provider_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_store = locals.take("auth_store");
        let provider_id = locals.take("provider_id");
        let state = locals.take("state");
        call(
            world,
            "hermes_cli.auth:_store_provider_state",
            Args::new([auth_store.clone(), provider_id.clone(), state.clone()])
                .with("set_active", Val::Bool(true)),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_save_active_provider_state`
fn save_active_provider_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let state = locals.take("state");
        let scope_1 = call(world, "hermes_cli.auth:_auth_store_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            call(
                world,
                "hermes_cli.auth:_save_provider_state",
                Args::new([auth_store.clone(), provider_id.clone(), state.clone()]),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.auth:_save_auth_store",
                    Args::new([auth_store.clone()]),
                )
                .await?,
            ));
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

/// `hermes_cli.auth:_persist_provider_state_to_store`
fn persist_provider_state_to_store(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let state = locals.take("state");
        let target_path = locals.take("target_path");
        let set_active = locals.take("set_active");
        let scope_1 = call(
            world,
            "hermes_cli.auth:_auth_store_lock",
            Args::default().with("target_path", target_path.clone()),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store = call(
                world,
                "hermes_cli.auth:_load_auth_store",
                Args::new([target_path.clone()]),
            )
            .await?;
            call(
                world,
                "hermes_cli.auth:_store_provider_state",
                Args::new([
                    auth_store.clone(),
                    provider_id.clone(),
                    call(world, "builtins:dict", Args::new([state.clone()])).await?,
                ])
                .with("set_active", set_active.clone()),
            )
            .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "hermes_cli.auth:_save_auth_store",
                    Args::new([auth_store.clone()]).with("target_path", target_path.clone()),
                )
                .await?,
            ));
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

/// `hermes_cli.auth:_save_provider_state_to_source`
fn save_provider_state_to_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_store = locals.take("auth_store");
        let provider_id = locals.take("provider_id");
        let state = locals.take("state");
        let source_path = locals.take("source_path");
        if source_path.is_none()
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:_same_path",
                        Args::new([
                            source_path.clone(),
                            call(world, "hermes_cli.auth:_auth_file_path", Args::default()).await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            call(
                world,
                "hermes_cli.auth:_store_provider_state",
                Args::new([auth_store.clone(), provider_id.clone(), state.clone()])
                    .with("set_active", Val::Bool(false)),
            )
            .await?;
            call(
                world,
                "hermes_cli.auth:_save_auth_store",
                Args::new([auth_store.clone()]),
            )
            .await?;
        } else {
            call(
                world,
                "hermes_cli.auth:_persist_provider_state_to_store",
                Args::new([provider_id.clone(), state.clone(), source_path.clone()])
                    .with("set_active", Val::Bool(false)),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:mark_provider_active_if_unset`
fn mark_provider_active_if_unset(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let scope_1 = call(world, "hermes_cli.auth:_auth_store_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            if !(world
                .is_true(
                    &world
                        .call(
                            &{
                                let first_3 = world
                                    .call(&auth_store, "get", Args::new([text("active_provider")]))
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            {
                put_item(
                    world,
                    &auth_store,
                    &text("active_provider"),
                    provider_id.clone(),
                )
                .await?;
                call(
                    world,
                    "hermes_cli.auth:_save_auth_store",
                    Args::new([auth_store.clone()]),
                )
                .await?;
            }
            Ok(Flow::Next)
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

/// `hermes_cli.auth:is_known_auth_provider`
fn is_known_auth_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let normalized = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = provider_id.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(
            !call(
                world,
                "hermes_cli.auth:_registry_lookup",
                Args::new([normalized.clone()]),
            )
            .await?
            .is_none(),
        ))
    })
}

/// `hermes_cli.auth:get_auth_provider_display_name`
fn get_auth_provider_display_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let normalized = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = provider_id.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?,
            &normalized,
        )
        .await?
        {
            return world
                .get(
                    &item(
                        world,
                        &world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?,
                        &normalized,
                    )
                    .await?,
                    "name",
                )
                .await;
        }
        Ok(provider_id.clone())
    })
}

/// `hermes_cli.auth:is_runtime_provider_routable`
fn is_runtime_provider_routable(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let normalized = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = provider_id.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&normalized).await? {
            return Ok(Val::Bool(false));
        }
        if (contains(
            world,
            &set(
                world,
                vec![
                    text("auto"),
                    text("openrouter"),
                    text("custom"),
                    text("moa"),
                ],
            )
            .await?,
            &normalized,
        )
        .await?)
            || world
                .is_true(
                    &world
                        .call(&normalized, "startswith", Args::new([text("custom:")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut done_2 = block(async {
            call(
                world,
                "hermes_cli.auth:resolve_provider",
                Args::new([normalized.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &world.look_up("hermes_cli.auth:AuthError").await?,
            )
            .await?
            {
                done_2 = block(async {
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.auth:read_credential_pool`
fn read_credential_pool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let mut raw = Val::None;
        let pool = if world
            .is_instance(
                &{
                    raw = world
                        .call(
                            &call(world, "hermes_cli.auth:_load_auth_store", Args::default())
                                .await?,
                            "get",
                            Args::new([text("credential_pool")]),
                        )
                        .await?;
                    raw.clone()
                },
                &world.name("builtins:dict")?,
            )
            .await?
        {
            raw.clone()
        } else {
            NewDict::default().done()
        };
        let mut graw = Val::None;
        let global_pool = if world
            .is_instance(
                &{
                    graw = world
                        .call(
                            &call(
                                world,
                                "hermes_cli.auth:_load_global_auth_store",
                                Args::default(),
                            )
                            .await?,
                            "get",
                            Args::new([text("credential_pool")]),
                        )
                        .await?;
                    graw.clone()
                },
                &world.name("builtins:dict")?,
            )
            .await?
        {
            graw.clone()
        } else {
            NewDict::default().done()
        };
        if provider_id.is_none() {
            let merged = call(world, "builtins:dict", Args::new([pool.clone()])).await?;
            let mut each_1 = Each::of(
                world,
                &world.call(&global_pool, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let [part_3, part_4] = unpack(world, &thing_2).await?;
                let gp_key = part_3;
                let gp_entries = part_4;
                let existing = world
                    .call(&merged, "get", Args::new([gp_key.clone()]))
                    .await?;
                if !(world
                    .is_instance(&gp_entries, &world.name("builtins:list")?)
                    .await?
                    && world.is_true(&gp_entries).await?)
                {
                    continue;
                }
                if !(world
                    .is_instance(&existing, &world.name("builtins:list")?)
                    .await?
                    && world.is_true(&existing).await?)
                    && !(world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.auth:pool_is_per_profile",
                                Args::new([gp_key.clone()]),
                            )
                            .await?,
                        )
                        .await?)
                {
                    put_item(
                        world,
                        &merged,
                        &gp_key,
                        call(world, "builtins:list", Args::new([gp_entries.clone()])).await?,
                    )
                    .await?;
                }
            }
            return Ok(merged.clone());
        }
        let provider_entries = world
            .call(&pool, "get", Args::new([provider_id.clone()]))
            .await?;
        if world
            .is_instance(&provider_entries, &world.name("builtins:list")?)
            .await?
            && world.is_true(&provider_entries).await?
        {
            return call(
                world,
                "builtins:list",
                Args::new([provider_entries.clone()]),
            )
            .await;
        }
        let global_entries = if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:pool_is_per_profile",
                    Args::new([provider_id.clone()]),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(&global_pool, "get", Args::new([provider_id.clone()]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&global_entries, &world.name("builtins:list")?)
                .await?
            {
                call(world, "builtins:list", Args::new([global_entries.clone()])).await?
            } else {
                list(vec![])
            },
        )
    })
}

/// `hermes_cli.auth:_credential_token_pair`
fn credential_token_pair(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let row = locals.take("row");
        if !(world
            .is_instance(&row, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        Ok(Val::tuple([
            world
                .call(&row, "get", Args::new([text("access_token")]))
                .await?,
            world
                .call(&row, "get", Args::new([text("refresh_token")]))
                .await?,
        ]))
    })
}

/// `hermes_cli.auth:_token_pairs_by_id`
fn token_pairs_by_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rows = locals.take("rows");
        let tokenbases = world
            .look_up("agent.credential_pool_selection:TokenBases")
            .await?;
        let by_id = call(
            world,
            "hermes_cli.auth:_entry_ids",
            Args::new([rows.clone()]),
        )
        .await?;
        let mut fp = Val::None;
        world
            .call(
                &tokenbases,
                "__call__",
                Args::new([
                    {
                        let new_1 = NewDict::default();
                        let mut each_2 =
                            Each::of(world, &world.call(&by_id, "items", Args::default()).await?)
                                .await?;
                        while let Some(thing_3) = each_2.next(world).await? {
                            let [part_4, part_5] = unpack(world, &thing_3).await?;
                            let row_id = part_4;
                            let row = part_5;
                            new_1.put(
                                row_id.clone(),
                                call(
                                    world,
                                    "hermes_cli.auth:_credential_token_pair",
                                    Args::new([row.clone()]),
                                )
                                .await?,
                            );
                        }
                        new_1.done()
                    },
                    {
                        let new_6 = NewDict::default();
                        let mut each_7 =
                            Each::of(world, &world.call(&by_id, "items", Args::default()).await?)
                                .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let [part_9, part_10] = unpack(world, &thing_8).await?;
                            let row_id = part_9;
                            let row = part_10;
                            if !(world
                                .is_true(&{
                                    fp = world
                                        .call(&row, "get", Args::new([text("secret_fingerprint")]))
                                        .await?;
                                    fp.clone()
                                })
                                .await?)
                            {
                                continue;
                            }
                            new_6.put(row_id.clone(), fp.clone());
                        }
                        new_6.done()
                    },
                ]),
            )
            .await
    })
}

/// `hermes_cli.auth:_merge_pool_row_generation`
fn merge_pool_row_generation(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let disk_entry = locals.shared("disk_entry");
        let provider_id = locals.take("provider_id");
        let base_pair = locals.take("base_pair");
        let base_fingerprint = locals.take("base_fingerprint");
        let status_cleared = locals.take("status_cleared");
        let status_dead = world.look_up("agent.credential_pool:STATUS_DEAD").await?;
        let merge_disk = if world.is_true(&status_cleared).await? {
            Val::None
        } else {
            disk_entry.get()
        };
        let disk_pair = call(
            world,
            "hermes_cli.auth:_credential_token_pair",
            Args::new([disk_entry.get()]),
        )
        .await?;
        if disk_entry.get().is_none()
            || base_pair.is_none()
            || !(world
                .is_true(&call(world, "builtins:any", Args::new([disk_pair.clone()])).await?)
                .await?)
            || (equal(world, &disk_pair, &base_pair).await?)
        {
            return call(
                world,
                "hermes_cli.auth:_merge_disk_cooldown_state",
                Args::new([entry.clone(), merge_disk.clone(), provider_id.clone()])
                    .with("base_fingerprint", base_fingerprint.clone()),
            )
            .await;
        }
        let merged = Shared::of(call(world, "builtins:dict", Args::new([entry.clone()])).await?);
        let take_from_disk = world.closure(
            "hermes_cli.auth:_merge_pool_row_generation.<locals>._take_from_disk",
            &[],
            merge_pool_row_generation_take_from_disk,
            vec![Param {
                name: "fields",
                kind: "",
                default: None,
            }],
            &[("disk_entry", &disk_entry), ("merged", &merged)],
        );
        world
            .call(
                &take_from_disk,
                "__call__",
                Args::new([world
                    .look_up("hermes_cli.auth:_POOL_TOKEN_GENERATION_FIELDS")
                    .await?]),
            )
            .await?;
        if !world.is_true(&status_cleared).await?
            && (equal(
                world,
                &world
                    .call(&entry, "get", Args::new([text("last_status")]))
                    .await?,
                &status_dead,
            )
            .await?)
        {
            world
                .call(
                    &take_from_disk,
                    "__call__",
                    Args::new([Val::tuple({
                        let mut all_1 = Vec::new();
                        all_1.extend(
                            world
                                .items(&world.look_up("hermes_cli.auth:_POOL_STATUS_FIELDS").await?)
                                .await?,
                        );
                        all_1.push(text("failure_reason"));
                        all_1
                    })]),
                )
                .await?;
        }
        call(
            world,
            "hermes_cli.auth:_merge_disk_cooldown_state",
            Args::new([merged.get(), merge_disk.clone(), provider_id.clone()])
                .with("base_fingerprint", base_fingerprint.clone()),
        )
        .await
    })
}

/// `hermes_cli.auth:_merge_pool_row_generation.<locals>._take_from_disk`
fn merge_pool_row_generation_take_from_disk(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let fields = locals.take("fields");
        let disk_entry = locals.shared("disk_entry");
        let merged = locals.shared("merged");
        let mut each_1 = Each::of(world, &fields).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let name = thing_2;
            if contains(world, &disk_entry.get(), &name).await? {
                let new_3 = item(world, &disk_entry.get(), &name).await?;
                put_item(world, &merged.get(), &name, new_3).await?;
            } else {
                world
                    .call(&merged.get(), "pop", Args::new([name.clone(), Val::None]))
                    .await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_merge_disk_cooldown_state`
fn merge_disk_cooldown_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut entry = locals.take("entry");
        let disk_entry = locals.take("disk_entry");
        let provider_id = locals.take("provider_id");
        let base_fingerprint = locals.take("base_fingerprint");
        if !(world
            .is_instance(&disk_entry, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(entry.clone());
        }
        let mut done_1 = block(async {
            let pooledcredential = world
                .look_up("agent.credential_pool:PooledCredential")
                .await?;
            let status_dead = world.look_up("agent.credential_pool:STATUS_DEAD").await?;
            let status_exhausted = world
                .look_up("agent.credential_pool:STATUS_EXHAUSTED")
                .await?;
            let exhausted_until = world
                .look_up("agent.credential_pool:_exhausted_until")
                .await?;
            let parse_absolute_timestamp = world
                .look_up("agent.credential_pool:_parse_absolute_timestamp")
                .await?;
            let merge_row_model_cooldowns = world
                .look_up("agent.credential_pool_model_cooldowns:merge_row_model_cooldowns")
                .await?;
            let with_disk_status = world
                .look_up("agent.credential_pool_selection:with_disk_status")
                .await?;
            let cleared_ts = {
                let first_2 = world
                    .call(
                        &parse_absolute_timestamp,
                        "__call__",
                        Args::new([world
                            .call(&disk_entry, "get", Args::new([text("status_cleared_at")]))
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    Val::Float(0.0)
                }
            };
            if ordered(
                world,
                &cleared_ts,
                &{
                    let first_7 = world
                        .call(
                            &parse_absolute_timestamp,
                            "__call__",
                            Args::new([world
                                .call(&entry, "get", Args::new([text("status_cleared_at")]))
                                .await?]),
                        )
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        Val::Float(0.0)
                    }
                },
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                let reset_fields = Val::tuple([
                    text("model_cooldowns"),
                    text("model_cooldown_kinds"),
                    text("status_cleared_at"),
                ]);
                entry = {
                    let new_3 = NewDict::default();
                    new_3.all(&entry, world).await?;
                    new_3
                        .all(
                            &{
                                let new_4 = NewDict::default();
                                let mut each_5 = Each::of(world, &reset_fields).await?;
                                while let Some(thing_6) = each_5.next(world).await? {
                                    let f = thing_6;
                                    new_4.put(
                                        f.clone(),
                                        world
                                            .call(&disk_entry, "get", Args::new([f.clone()]))
                                            .await?,
                                    );
                                }
                                new_4.done()
                            },
                            world,
                        )
                        .await?;
                    new_3.done()
                };
            }
            let [part_8, part_9] = unpack(
                world,
                &world
                    .call(
                        &merge_row_model_cooldowns,
                        "__call__",
                        Args::new([entry.clone(), disk_entry.clone(), base_fingerprint.clone()]),
                    )
                    .await?,
            )
            .await?;
            let merged = part_8;
            let reauthed = part_9;
            let mem_ts = {
                let first_10 = world
                    .call(
                        &parse_absolute_timestamp,
                        "__call__",
                        Args::new([world
                            .call(&entry, "get", Args::new([text("last_status_at")]))
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    Val::Float(0.0)
                }
            };
            if (contains(
                world,
                &Val::tuple([status_dead.clone(), status_exhausted.clone()]),
                &world
                    .call(&entry, "get", Args::new([text("last_status")]))
                    .await?,
            )
            .await?)
                && (ordered(world, &cleared_ts, &mem_ts, std::cmp::Ordering::is_gt).await?)
            {
                return Ok(Flow::Return(
                    world
                        .call(
                            &with_disk_status,
                            "__call__",
                            Args::new([merged.clone(), disk_entry.clone()]),
                        )
                        .await?,
                ));
            }
            let disk_status = world
                .call(&disk_entry, "get", Args::new([text("last_status")]))
                .await?;
            if !contains(
                world,
                &Val::tuple([status_dead.clone(), status_exhausted.clone()]),
                &disk_status,
            )
            .await?
            {
                return Ok(Flow::Return(merged.clone()));
            }
            if world.is_true(&reauthed).await? {
                return Ok(Flow::Return(entry.clone()));
            }
            let disk_ts = {
                let first_11 = world
                    .call(
                        &parse_absolute_timestamp,
                        "__call__",
                        Args::new([world
                            .call(&disk_entry, "get", Args::new([text("last_status_at")]))
                            .await?]),
                    )
                    .await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    Val::Float(0.0)
                }
            };
            if ordered(world, &disk_ts, &mem_ts, std::cmp::Ordering::is_le).await? {
                return Ok(Flow::Return(merged.clone()));
            }
            if equal(world, &disk_status, &status_exhausted).await? {
                let until = world
                    .call(
                        &exhausted_until,
                        "__call__",
                        Args::new([world
                            .call(
                                &pooledcredential,
                                "from_dict",
                                Args::new([provider_id.clone(), disk_entry.clone()]),
                            )
                            .await?]),
                    )
                    .await?;
                if until.is_none()
                    || (ordered(
                        world,
                        &until,
                        &call(world, "time:time", Args::default()).await?,
                        std::cmp::Ordering::is_le,
                    )
                    .await?)
                {
                    return Ok(Flow::Return(merged.clone()));
                }
            }
            return Ok(Flow::Return(
                world
                    .call(
                        &with_disk_status,
                        "__call__",
                        Args::new([merged.clone(), disk_entry.clone()]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_12) = &done_1 {
            let error_12 = error_12.clone();
            if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(entry.clone()));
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

/// `hermes_cli.auth:_entry_ids`
fn entry_ids(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(world, &entries).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let e = thing_3;
                if !(world.is_instance(&e, &world.name("builtins:dict")?).await?
                    && world
                        .is_true(&world.call(&e, "get", Args::new([text("id")])).await?)
                        .await?)
                {
                    continue;
                }
                new_1.put(
                    world.call(&e, "get", Args::new([text("id")])).await?,
                    e.clone(),
                );
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.auth:write_credential_pool`
fn write_credential_pool(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let entries = locals.take("entries");
        let removed_ids = locals.take("removed_ids");
        let status_cleared_ids = locals.take("status_cleared_ids");
        let token_bases = locals.take("token_bases");
        let removed = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = removed_ids.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let rid = thing_3;
                if !world.is_true(&rid).await? {
                    continue;
                }
                all_1.push(rid.clone());
            }
            all_1
        })
        .await?;
        let bases = {
            let first_5 = token_bases.clone();
            if world.is_true(&first_5).await? {
                first_5
            } else {
                NewDict::default().done()
            }
        };
        let scope_6 = call(world, "hermes_cli.auth:_auth_store_lock", Args::default()).await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            let pool = call(
                world,
                "hermes_cli.auth:_store_section",
                Args::new([auth_store.clone(), text("credential_pool")]),
            )
            .await?;
            let sanitized = list({
                let mut all_8 = Vec::new();
                let mut each_9 = Each::of(world, &entries).await?;
                while let Some(thing_10) = each_9.next(world).await? {
                    let e = thing_10;
                    all_8.push(
                        if world.is_instance(&e, &world.name("builtins:dict")?).await? {
                            call(
                                world,
                                "hermes_cli.auth:sanitize_borrowed_credential_payload",
                                Args::new([e.clone(), provider_id.clone()]),
                            )
                            .await?
                        } else {
                            e.clone()
                        },
                    );
                }
                all_8
            });
            let mut existing_list = world
                .call(&pool, "get", Args::new([provider_id.clone()]))
                .await?;
            existing_list = if world
                .is_instance(&existing_list, &world.name("builtins:list")?)
                .await?
            {
                existing_list.clone()
            } else {
                list(vec![])
            };
            let existing_by_id = call(
                world,
                "hermes_cli.auth:_entry_ids",
                Args::new([existing_list.clone()]),
            )
            .await?;
            let new_ids = call(
                world,
                "builtins:set",
                Args::new([call(
                    world,
                    "hermes_cli.auth:_entry_ids",
                    Args::new([sanitized.clone()]),
                )
                .await?]),
            )
            .await?;
            let status_cleared = set(world, {
                let mut all_11 = Vec::new();
                let mut each_12 = Each::of(world, &{
                    let first_14 = status_cleared_ids.clone();
                    if world.is_true(&first_14).await? {
                        first_14
                    } else {
                        Val::tuple([])
                    }
                })
                .await?;
                while let Some(thing_13) = each_12.next(world).await? {
                    let cid = thing_13;
                    if !world.is_true(&cid).await? {
                        continue;
                    }
                    all_11.push(cid.clone());
                }
                all_11
            })
            .await?;
            let merged = list({
                let mut all_15 = Vec::new();
                let mut each_16 = Each::of(world, &sanitized).await?;
                while let Some(thing_17) = each_16.next(world).await? {
                    let e = thing_17;
                    all_15.push(
                        if world.is_instance(&e, &world.name("builtins:dict")?).await? {
                            call(
                                world,
                                "hermes_cli.auth:_merge_pool_row_generation",
                                Args::new([
                                    e.clone(),
                                    world
                                        .call(
                                            &existing_by_id,
                                            "get",
                                            Args::new([world
                                                .call(&e, "get", Args::new([text("id")]))
                                                .await?]),
                                        )
                                        .await?,
                                    provider_id.clone(),
                                ])
                                .with(
                                    "base_pair",
                                    world
                                        .call(
                                            &bases,
                                            "get",
                                            Args::new([world
                                                .call(&e, "get", Args::new([text("id")]))
                                                .await?]),
                                        )
                                        .await?,
                                )
                                .with(
                                    "base_fingerprint",
                                    world
                                        .call(
                                            &call(
                                                world,
                                                "builtins:getattr",
                                                Args::new([
                                                    bases.clone(),
                                                    text("fingerprints"),
                                                    NewDict::default().done(),
                                                ]),
                                            )
                                            .await?,
                                            "get",
                                            Args::new([world
                                                .call(&e, "get", Args::new([text("id")]))
                                                .await?]),
                                        )
                                        .await?,
                                )
                                .with(
                                    "status_cleared",
                                    Val::Bool(
                                        contains(
                                            world,
                                            &status_cleared,
                                            &world.call(&e, "get", Args::new([text("id")])).await?,
                                        )
                                        .await?,
                                    ),
                                ),
                            )
                            .await?
                        } else {
                            e.clone()
                        },
                    );
                }
                all_15
            });
            let mut each_18 = Each::of(world, &existing_list).await?;
            while let Some(thing_19) = each_18.next(world).await? {
                let disk_entry = thing_19;
                let disk_id = if world
                    .is_instance(&disk_entry, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(&disk_entry, "get", Args::new([text("id")]))
                        .await?
                } else {
                    Val::None
                };
                if world.is_true(&disk_id).await?
                    && (!contains(world, &new_ids, &disk_id).await?)
                    && (!contains(world, &removed, &disk_id).await?)
                {
                    world
                        .call(
                            &merged,
                            "append",
                            Args::new([call(
                                world,
                                "hermes_cli.auth:sanitize_borrowed_credential_payload",
                                Args::new([disk_entry.clone(), provider_id.clone()]),
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
            put_item(world, &pool, &provider_id, merged.clone()).await?;
            call(
                world,
                "hermes_cli.auth:_save_auth_store",
                Args::new([auth_store.clone()]),
            )
            .await?;
            return Ok(Flow::Return(merged.clone()));
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_suppressed_source_list`
fn suppressed_source_list(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let suppressed = locals.take("suppressed");
        let provider_id = locals.take("provider_id");
        let raw_sources = world
            .call(&suppressed, "get", Args::new([provider_id.clone()]))
            .await?;
        if world
            .is_instance(&raw_sources, &world.name("builtins:list")?)
            .await?
        {
            return Ok(raw_sources.clone());
        }
        if world
            .is_instance(&raw_sources, &world.name("builtins:dict")?)
            .await?
        {
            put_item(
                world,
                &suppressed,
                &provider_id,
                list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &raw_sources).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let name = thing_3;
                        all_1.push(call(world, "builtins:str", Args::new([name.clone()])).await?);
                    }
                    all_1
                }),
            )
            .await?;
            return item(world, &suppressed, &provider_id).await;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:suppress_credential_source`
fn suppress_credential_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let source = locals.take("source");
        let scope_1 = call(world, "hermes_cli.auth:_auth_store_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            let suppressed = call(
                world,
                "hermes_cli.auth:_store_section",
                Args::new([auth_store.clone(), text("suppressed_sources")]),
            )
            .await?;
            let mut provider_list = call(
                world,
                "hermes_cli.auth:_suppressed_source_list",
                Args::new([suppressed.clone(), provider_id.clone()]),
            )
            .await?;
            if provider_list.is_none() {
                let value_3 = list(vec![]);
                provider_list = value_3.clone();
                put_item(world, &suppressed, &provider_id, value_3.clone()).await?;
            }
            if !contains(world, &provider_list, &source).await? {
                world
                    .call(&provider_list, "append", Args::new([source.clone()]))
                    .await?;
            }
            call(
                world,
                "hermes_cli.auth:_save_auth_store",
                Args::new([auth_store.clone()]),
            )
            .await?;
            Ok(Flow::Next)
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

/// `hermes_cli.auth:is_source_suppressed`
fn is_source_suppressed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let source = locals.take("source");
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::Bool(
                contains(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.auth:_load_auth_store",
                                        Args::default(),
                                    )
                                    .await?,
                                    "get",
                                    Args::new([
                                        text("suppressed_sources"),
                                        NewDict::default().done(),
                                    ]),
                                )
                                .await?,
                            "get",
                            Args::new([provider_id.clone(), list(vec![])]),
                        )
                        .await?,
                    &source,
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

/// `hermes_cli.auth:suppressed_credential_sources`
fn suppressed_credential_sources(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let mut section = Val::None;
        let mut done_1 = block(async {
            section = world
                .call(
                    &call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?,
                    "get",
                    Args::new([text("suppressed_sources")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:OSError")?).await? {
                done_1 = block(async {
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
        let listed = if world
            .is_instance(&section, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&section, "get", Args::new([provider_id.clone()]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(
                    &listed,
                    &Val::tuple([world.name("builtins:list")?, world.name("builtins:dict")?]),
                )
                .await?
            {
                call(
                    world,
                    "builtins:frozenset",
                    Args::new([call(
                        world,
                        "builtins:map",
                        Args::new([world.name("builtins:str")?, listed.clone()]),
                    )
                    .await?]),
                )
                .await?
            } else {
                call(world, "builtins:frozenset", Args::default()).await?
            },
        )
    })
}

/// `hermes_cli.auth:unsuppress_credential_source`
fn unsuppress_credential_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let source = locals.take("source");
        let scope_1 = call(world, "hermes_cli.auth:_auth_store_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            let suppressed = world
                .call(&auth_store, "get", Args::new([text("suppressed_sources")]))
                .await?;
            if !(world
                .is_instance(&suppressed, &world.name("builtins:dict")?)
                .await?)
            {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let provider_list = call(
                world,
                "hermes_cli.auth:_suppressed_source_list",
                Args::new([suppressed.clone(), provider_id.clone()]),
            )
            .await?;
            if provider_list.is_none() || (!contains(world, &provider_list, &source).await?) {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            world
                .call(&provider_list, "remove", Args::new([source.clone()]))
                .await?;
            if !world.is_true(&provider_list).await? {
                world
                    .call(
                        &suppressed,
                        "pop",
                        Args::new([provider_id.clone(), Val::None]),
                    )
                    .await?;
            }
            if !world.is_true(&suppressed).await? {
                world
                    .call(
                        &auth_store,
                        "pop",
                        Args::new([text("suppressed_sources"), Val::None]),
                    )
                    .await?;
            }
            call(
                world,
                "hermes_cli.auth:_save_auth_store",
                Args::new([auth_store.clone()]),
            )
            .await?;
            return Ok(Flow::Return(Val::Bool(true)));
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

/// `hermes_cli.auth:get_provider_auth_state`
fn get_provider_auth_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        call(
            world,
            "hermes_cli.auth:_load_provider_state",
            Args::new([
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?,
                provider_id.clone(),
            ]),
        )
        .await
    })
}

/// `hermes_cli.auth:nous_token_has_billing_scope`
fn nous_token_has_billing_scope(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut state = Val::None;
        let mut done_1 = block(async {
            state = {
                let first_2 = call(
                    world,
                    "hermes_cli.auth:get_provider_auth_state",
                    Args::new([text("nous")]),
                )
                .await?;
                if world.is_true(&first_2).await? {
                    first_2
                } else {
                    NewDict::default().done()
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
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
        let scope = world
            .call(&state, "get", Args::new([text("scope")]))
            .await?;
        if !(world
            .is_instance(&scope, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            contains(
                world,
                &world.call(&scope, "split", Args::default()).await?,
                &world
                    .look_up("hermes_cli.auth:NOUS_BILLING_MANAGE_SCOPE")
                    .await?,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.auth:get_active_provider`
fn get_active_provider(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?,
                "get",
                Args::new([text("active_provider")]),
            )
            .await
    })
}

/// `hermes_cli.auth:_active_provider_is`
fn active_provider_is(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.take("normalized");
        let active = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = world
                                .call(
                                    &call(
                                        world,
                                        "hermes_cli.auth:_load_auth_store",
                                        Args::default(),
                                    )
                                    .await?,
                                    "get",
                                    Args::new([text("active_provider")]),
                                )
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok({
            let first_2 = call(world, "builtins:bool", Args::new([active.clone()])).await?;
            if world.is_true(&first_2).await? {
                Val::Bool(equal(world, &active, &normalized).await?)
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.auth:_slot_selects`
fn slot_selects(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let slot = locals.take("slot");
        let normalized = locals.take("normalized");
        Ok({
            let first_2 = Val::Bool(
                world
                    .is_instance(&slot, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_2).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &world
                                    .call(
                                        &{
                                            let first_1 = world
                                                .call(&slot, "get", Args::new([text("provider")]))
                                                .await?;
                                            if world.is_true(&first_1).await? {
                                                first_1
                                            } else {
                                                text("")
                                            }
                                        },
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &normalized,
                    )
                    .await?,
                )
            } else {
                first_2
            }
        })
    })
}

/// `hermes_cli.auth:_config_selects_provider`
fn config_selects_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.shared("normalized");
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let cfg = world
            .call(&load_config, "__call__", Args::default())
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:_slot_selects",
                    Args::new([
                        world.call(&cfg, "get", Args::new([text("model")])).await?,
                        normalized.get(),
                    ]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let aux_cfg = world
            .call(&cfg, "get", Args::new([text("auxiliary")]))
            .await?;
        if world
            .is_instance(&aux_cfg, &world.name("builtins:dict")?)
            .await?
            && {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &world.call(&aux_cfg, "values", Args::default()).await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let s = thing_4;
                    if (world
                        .is_true(
                            &call(
                                world,
                                "hermes_cli.auth:_slot_selects",
                                Args::new([s.clone(), normalized.get()]),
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
            }
        {
            return Ok(Val::Bool(true));
        }
        let moa_block_matches = world.closure(
            "hermes_cli.auth:_config_selects_provider.<locals>._moa_block_matches",
            &[],
            config_selects_provider_moa_block_matches,
            vec![Param {
                name: "block",
                kind: "",
                default: None,
            }],
            &[("normalized", &normalized)],
        );
        let moa_cfg = world.call(&cfg, "get", Args::new([text("moa")])).await?;
        if !(world
            .is_instance(&moa_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut presets = world
            .call(&moa_cfg, "get", Args::new([text("presets")]))
            .await?;
        presets = if world
            .is_instance(&presets, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&presets, "values", Args::default()).await?
        } else {
            Val::tuple([])
        };
        Ok({
            let first_9 = world
                .call(&moa_block_matches, "__call__", Args::new([moa_cfg.clone()]))
                .await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                Val::Bool({
                    let mut found_5 = false;
                    let mut each_7 = Each::of(world, &presets).await?;
                    'search_6: while let Some(thing_8) = each_7.next(world).await? {
                        let p = thing_8;
                        if (world
                            .is_true(
                                &world
                                    .call(&moa_block_matches, "__call__", Args::new([p.clone()]))
                                    .await?,
                            )
                            .await?)
                        {
                            found_5 = true;
                            break 'search_6;
                        }
                    }
                    found_5
                })
            }
        })
    })
}

/// `hermes_cli.auth:_config_selects_provider.<locals>._moa_block_matches`
fn config_selects_provider_moa_block_matches(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let block_ = locals.take("block");
        let normalized = locals.shared("normalized");
        Ok({
            let first_7 = Val::Bool(
                world
                    .is_instance(&block_, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_7).await? {
                {
                    let first_1 = Val::Bool({
                        let mut found_2 = false;
                        let mut each_4 = Each::of(world, &{
                            let first_6 = world
                                .call(&block_, "get", Args::new([text("reference_models")]))
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                list(vec![])
                            }
                        })
                        .await?;
                        'search_3: while let Some(thing_5) = each_4.next(world).await? {
                            let s = thing_5;
                            if (world
                                .is_true(
                                    &call(
                                        world,
                                        "hermes_cli.auth:_slot_selects",
                                        Args::new([s.clone(), normalized.get()]),
                                    )
                                    .await?,
                                )
                                .await?)
                            {
                                found_2 = true;
                                break 'search_3;
                            }
                        }
                        found_2
                    });
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        call(
                            world,
                            "hermes_cli.auth:_slot_selects",
                            Args::new([
                                world
                                    .call(&block_, "get", Args::new([text("aggregator")]))
                                    .await?,
                                normalized.get(),
                            ]),
                        )
                        .await?
                    }
                }
            } else {
                first_7
            }
        })
    })
}

/// `hermes_cli.auth:_explicit_pool_entry_present`
fn explicit_pool_entry_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.take("normalized");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.auth:read_credential_pool",
                    Args::new([normalized.clone()]),
                )
                .await?,
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let entry = thing_4;
                if (world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.auth:_pool_entry_is_explicit",
                            Args::new([entry.clone()]),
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

/// `hermes_cli.auth:_env_secret`
fn env_secret(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let get_env_value_prefer_dotenv = world
            .look_up("hermes_cli.config:get_env_value_prefer_dotenv")
            .await?;
        call(
            world,
            "hermes_cli.auth:has_usable_secret",
            Args::new([{
                let first_1 = world
                    .call(
                        &get_env_value_prefer_dotenv,
                        "__call__",
                        Args::new([name.clone()]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await
    })
}

/// `hermes_cli.auth:_explicit_env_credentials_present`
fn explicit_env_credentials_present(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.take("normalized");
        let mut pconfig = world
            .call(
                &world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?,
                "get",
                Args::new([normalized.clone()]),
            )
            .await?;
        if pconfig.is_none() {
            let get_provider = world.look_up("hermes_cli.providers:get_provider").await?;
            pconfig = world
                .call(&get_provider, "__call__", Args::new([normalized.clone()]))
                .await?;
            if !world.is_true(&pconfig).await? {
                return Ok(Val::Bool(false));
            }
        }
        if equal(
            world,
            &world.get(&pconfig, "auth_type").await?,
            &text("api_key"),
        )
        .await?
        {
            return Ok(Val::Bool({
                let mut found_1 = false;
                let mut each_3 =
                    Each::of(world, &world.get(&pconfig, "api_key_env_vars").await?).await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let v = thing_4;
                    if !(!contains(
                        world,
                        &world.look_up("hermes_cli.auth:_IMPLICIT_ENV_VARS").await?,
                        &v,
                    )
                    .await?)
                    {
                        continue;
                    }
                    if (world
                        .is_true(
                            &call(world, "hermes_cli.auth:_env_secret", Args::new([v.clone()]))
                                .await?,
                        )
                        .await?)
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }));
        }
        if equal(
            world,
            &world.get(&pconfig, "auth_type").await?,
            &text("aws_sdk"),
        )
        .await?
        {
            return Ok({
                let first_6 = call(
                    world,
                    "hermes_cli.auth:_env_secret",
                    Args::new([text("AWS_BEARER_TOKEN_BEDROCK")]),
                )
                .await?;
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    {
                        let first_5 = call(
                            world,
                            "hermes_cli.auth:_env_secret",
                            Args::new([text("AWS_ACCESS_KEY_ID")]),
                        )
                        .await?;
                        if world.is_true(&first_5).await? {
                            call(
                                world,
                                "hermes_cli.auth:_env_secret",
                                Args::new([text("AWS_SECRET_ACCESS_KEY")]),
                            )
                            .await?
                        } else {
                            first_5
                        }
                    }
                }
            });
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.auth:_pool_entry_is_explicit`
fn pool_entry_is_explicit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        if !(world
            .is_instance(&entry, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let source = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&entry, "get", Args::new([text("source")]))
                                    .await?;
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
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if world
            .is_true(
                &world
                    .call(&source, "startswith", Args::new([text("env:")]))
                    .await?,
            )
            .await?
        {
            let env_var = world
                .call(
                    &item(
                        world,
                        &world
                            .call(
                                &world
                                    .call(&entry, "get", Args::new([text("source"), text("")]))
                                    .await?,
                                "split",
                                Args::new([text(":"), Val::Int(1)]),
                            )
                            .await?,
                        &Val::Int(1),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            return call(
                world,
                "builtins:bool",
                Args::new([{
                    let first_2 = env_var.clone();
                    if world.is_true(&first_2).await? {
                        call(
                            world,
                            "hermes_cli.auth:_env_secret",
                            Args::new([env_var.clone()]),
                        )
                        .await?
                    } else {
                        first_2
                    }
                }]),
            )
            .await;
        }
        Ok({
            let first_4 = call(world, "builtins:bool", Args::new([source.clone()])).await?;
            if world.is_true(&first_4).await? {
                {
                    let first_3 = Val::Bool(
                        contains(
                            world,
                            &world
                                .look_up("hermes_cli.auth:_EXPLICIT_POOL_SOURCES")
                                .await?,
                            &source,
                        )
                        .await?,
                    );
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        world
                            .call(&source, "startswith", Args::new([text("manual:")]))
                            .await?
                    }
                }
            } else {
                first_4
            }
        })
    })
}

/// `hermes_cli.auth:_keyless_provider_has_explicit_config`
fn keyless_provider_has_explicit_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalized = locals.take("normalized");
        if contains(
            world,
            &world
                .look_up("hermes_cli.auth:_VERTEX_PROVIDER_IDS")
                .await?,
            &normalized,
        )
        .await?
        {
            let has_explicit_vertex_config = world
                .look_up("agent.vertex_adapter:has_explicit_vertex_config")
                .await?;
            return call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(&has_explicit_vertex_config, "__call__", Args::default())
                    .await?]),
            )
            .await;
        }
        if equal(world, &normalized, &text("bedrock")).await? {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let bedrock_cfg = world
                .call(
                    &world
                        .call(&load_config, "__call__", Args::default())
                        .await?,
                    "get",
                    Args::new([text("bedrock")]),
                )
                .await?;
            return Ok({
                let first_2 = Val::Bool(
                    world
                        .is_instance(&bedrock_cfg, &world.name("builtins:dict")?)
                        .await?,
                );
                if world.is_true(&first_2).await? {
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = world
                                            .call(&bedrock_cfg, "get", Args::new([text("region")]))
                                            .await?;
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
                    .await?
                } else {
                    first_2
                }
            });
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.auth:is_provider_explicitly_configured`
fn is_provider_explicitly_configured(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let normalized = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = provider_id.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let mut exc = Val::None;
        let mut each_2 = Each::of(
            world,
            &world
                .look_up("hermes_cli.auth:_EXPLICIT_CONFIG_CHECKS")
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let check = part_4;
            let best_effort = part_5;
            let mut done_6 = block(async {
                if world
                    .is_true(
                        &world
                            .call(&check, "__call__", Args::new([normalized.clone()]))
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::Bool(true)));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    exc = Val::from(error_7.clone());
                    done_6 = block(async {
                        if !world.is_true(&best_effort).await? {
                            return Err(error_7.clone());
                        }
                        world
                            .call(
                                &world.look_up("hermes_cli.auth:logger").await?,
                                "debug",
                                Args::new([
                                    text("explicit-config check %s failed for %s: %s"),
                                    world.get(&check, "__name__").await?,
                                    provider_id.clone(),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break => break,
                Flow::Continue => continue,
            }
        }
        Ok(Val::Bool(false))
    })
}

/// `hermes_cli.auth:clear_provider_auth`
fn clear_provider_auth(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let scope_1 = call(world, "hermes_cli.auth:_auth_store_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            let target = {
                let first_3 = provider_id.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    world
                        .call(&auth_store, "get", Args::new([text("active_provider")]))
                        .await?
                }
            };
            if !world.is_true(&target).await? {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            let mut cleared = Val::Bool(false);
            let mut each_4 = Each::of(
                world,
                &Val::tuple([text("providers"), text("credential_pool")]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let section = thing_5;
                let entries = call(
                    world,
                    "hermes_cli.auth:_store_section",
                    Args::new([auth_store.clone(), section.clone()]),
                )
                .await?;
                if contains(world, &entries, &target).await? {
                    remove_item(world, &entries, &target).await?;
                    cleared = Val::Bool(true);
                }
            }
            if equal(
                world,
                &world
                    .call(&auth_store, "get", Args::new([text("active_provider")]))
                    .await?,
                &target,
            )
            .await?
            {
                put_item(world, &auth_store, &text("active_provider"), Val::None).await?;
                cleared = Val::Bool(true);
            }
            if world.is_true(&cleared).await? {
                call(
                    world,
                    "hermes_cli.auth:_save_auth_store",
                    Args::new([auth_store.clone()]),
                )
                .await?;
            }
            return Ok(Flow::Return(cleared.clone()));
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

/// `hermes_cli.auth:deactivate_provider`
fn deactivate_provider(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(world, "hermes_cli.auth:_auth_store_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            put_item(world, &auth_store, &text("active_provider"), Val::None).await?;
            call(
                world,
                "hermes_cli.auth:_save_auth_store",
                Args::new([auth_store.clone()]),
            )
            .await?;
            Ok(Flow::Next)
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

/// `hermes_cli.auth:_refuse_env_adoption_if_config_corrupt`
fn refuse_env_adoption_if_config_corrupt(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut err = Val::None;
        let mut path = Val::None;
        let mut done_1 = block(async {
            let get_active_config_parse_failure = world
                .look_up("hermes_cli.config_read_errors:get_active_config_parse_failure")
                .await?;
            err = world
                .call(
                    &get_active_config_parse_failure,
                    "__call__",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&err).await? {
                return Ok(Flow::Return(Val::None));
            }
            path = call(world, "hermes_cli.auth:get_config_path", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.auth:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not probe config parse-failure state: %s"),
                                e.clone(),
                            ]),
                        )
                        .await?;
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
        return Err(raised(world, &call(world, "hermes_cli.auth:AuthError", Args::new([{ let mut shown_3 = String::new();
shown_3.push_str("config.yaml at ");
shown_3 += &shown(world, &path, ' ', "").await?;
shown_3.push_str(" is corrupt (");
shown_3 += &shown(world, &err, ' ', "").await?;
shown_3.push_str(") — refusing to auto-select an inference provider from environment keys. Fix the YAML (a backup was saved next to it) or run hermes setup.");
Val::from(shown_3) }]).with("code", text("corrupt_config"))).await?).await);
    })
}

/// `hermes_cli.auth:_plugin_aliases`
fn plugin_aliases(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let aliases = call(
            world,
            "builtins:dict",
            Args::new([world.look_up("hermes_cli.auth:_PROVIDER_ALIASES").await?]),
        )
        .await?;
        let mut done_1 = block(async {
            let lp = world.look_up("providers:list_providers").await?;
            let mut alias = Val::None;
            let mut each_2 =
                Each::of(world, &world.call(&lp, "__call__", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let pp = thing_3;
                let mut each_4 = Each::of(world, &world.get(&pp, "aliases").await?).await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    alias = thing_5;
                    world
                        .call(
                            &aliases,
                            "setdefault",
                            Args::new([alias.clone(), world.get(&pp, "name").await?]),
                        )
                        .await?;
                }
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_6) = &done_1 {
            let error_6 = error_6.clone();
            if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(aliases.clone())
    })
}

/// `hermes_cli.auth:_scoped_key_env_reader`
fn scoped_key_env_reader(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let scoped_key_env = world
                .look_up("agent.auxiliary_client:_scoped_key_env")
                .await?;
            return Ok(Flow::Return(scoped_key_env.clone()));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
world.call(&world.look_up("hermes_cli.auth:logger").await?, "warning", Args::new([text("agent.auxiliary_client unavailable (%s); provider auto-detection will read keys from the process environment only — under multiplex, secondary profiles may report 'No LLM provider'."), text("import failed")])).await?;
return Ok(Flow::Return(world.closure("hermes_cli.auth:_scoped_key_env_reader.<locals>.<lambda>", &[], scoped_key_env_reader_lambda, vec![Param { name: "name", kind: "", default: None }], &[])));
}).await;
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

/// `hermes_cli.auth:_scoped_key_env_reader.<locals>.<lambda>`
fn scoped_key_env_reader_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        Ok({
            let first_1 = call(world, "os:getenv", Args::new([name.clone()])).await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        })
    })
}

/// `hermes_cli.auth:_openrouter_auto_detected`
fn openrouter_auto_detected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scoped_key_env = locals.take("scoped_key_env");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:has_usable_secret",
                    Args::new([world
                        .call(
                            &scoped_key_env,
                            "__call__",
                            Args::new([text("OPENROUTER_API_KEY")]),
                        )
                        .await?]),
                )
                .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let legacy_key = world
            .call(
                &scoped_key_env,
                "__call__",
                Args::new([text("OPENAI_API_KEY")]),
            )
            .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:has_usable_secret",
                    Args::new([legacy_key.clone()]),
                )
                .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:looks_like_openrouter_key",
                        Args::new([legacy_key.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let mut done_1 = block(async {
            let load_pool = world.look_up("agent.credential_pool:load_pool").await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &world
                                .call(&load_pool, "__call__", Args::new([text("openrouter")]))
                                .await?,
                            "has_credentials",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.auth:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not check OpenRouter credential pool: %s"),
                                e.clone(),
                            ]),
                        )
                        .await?;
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

/// `hermes_cli.auth:_logged_in_oauth_active_provider`
fn logged_in_oauth_active_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let skip_free_tier = locals.take("skip_free_tier");
        let mut done_1 = block(async {
            let maybe = world
                .call(
                    &call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?,
                    "get",
                    Args::new([text("active_provider")]),
                )
                .await?;
            if equal(world, &maybe, &text("nous")).await? {
                let free_inference_active = world
                    .look_up("hermes_cli.anon_auth:free_inference_active")
                    .await?;
                let has_guest = world.look_up("hermes_cli.anon_auth:has_guest").await?;
                if world
                    .is_true(&world.call(&has_guest, "__call__", Args::default()).await?)
                    .await?
                    && (world.is_true(&skip_free_tier).await?
                        || !(world
                            .is_true(
                                &world
                                    .call(&free_inference_active, "__call__", Args::default())
                                    .await?,
                            )
                            .await?))
                {
                    return Ok(Flow::Return(Val::None));
                }
            }
            let mut st = Val::None;
            if world.is_true(&maybe).await?
                && (contains(
                    world,
                    &world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?,
                    &maybe,
                )
                .await?)
                && (world
                    .is_true(
                        &world
                            .call(
                                &{
                                    st = call(
                                        world,
                                        "hermes_cli.auth:get_auth_status",
                                        Args::new([maybe.clone()]),
                                    )
                                    .await?;
                                    st.clone()
                                },
                                "get",
                                Args::new([text("logged_in")]),
                            )
                            .await?,
                    )
                    .await?
                    || world
                        .is_true(
                            &world
                                .call(&st, "get", Args::new([text("needs_refresh")]))
                                .await?,
                        )
                        .await?)
            {
                return Ok(Flow::Return(maybe.clone()));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.auth:logger").await?,
                            "debug",
                            Args::new([
                                text("Could not pre-read active auth provider: %s"),
                                e.clone(),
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
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_config_model_provider`
fn config_model_provider(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let model_cfg = world
                .call(
                    &{
                        let first_2 = world
                            .call(&load_config, "__call__", Args::default())
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("model")]),
                )
                .await?;
            let mut provider = if world
                .is_instance(&model_cfg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&model_cfg, "get", Args::new([text("provider")]))
                    .await?
            } else {
                Val::None
            };
            provider = if world
                .is_instance(&provider, &world.name("builtins:str")?)
                .await?
            {
                world
                    .call(
                        &world.call(&provider, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?
            } else {
                text("")
            };
            provider = world
                .call(
                    &call(world, "hermes_cli.auth:_plugin_aliases", Args::default()).await?,
                    "get",
                    Args::new([provider.clone(), provider.clone()]),
                )
                .await?;
            if (equal(world, &provider, &text("custom")).await?)
                || world
                    .is_true(
                        &world
                            .call(&provider, "startswith", Args::new([text("custom:")]))
                            .await?,
                    )
                    .await?
            {
                return Ok(Flow::Return(Val::tuple([
                    model_cfg.clone(),
                    text("custom"),
                ])));
            }
            if (equal(world, &provider, &text("openrouter")).await?)
                || (contains(
                    world,
                    &world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?,
                    &provider,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::tuple([
                    model_cfg.clone(),
                    provider.clone(),
                ])));
            }
            if world.is_true(&provider).await? {
                let has_named_custom_provider = world
                    .look_up("hermes_cli.runtime_provider_custom:has_named_custom_provider")
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &has_named_custom_provider,
                                "__call__",
                                Args::new([provider.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::tuple([
                        model_cfg.clone(),
                        text("custom"),
                    ])));
                }
            }
            let base_url = if world
                .is_instance(&model_cfg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_3 = world
                                    .call(&model_cfg, "get", Args::new([text("base_url")]))
                                    .await?;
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
                    .await?
            } else {
                text("")
            };
            if world.is_true(&base_url).await? {
                let config_base_url_trustworthy_for_bare_custom = world
                    .look_up(
                        "hermes_cli.runtime_provider:_config_base_url_trustworthy_for_bare_custom",
                    )
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(
                                &config_base_url_trustworthy_for_bare_custom,
                                "__call__",
                                Args::new([base_url.clone(), provider.clone()]),
                            )
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(Val::tuple([
                        model_cfg.clone(),
                        text("custom"),
                    ])));
                }
            }
            return Ok(Flow::Return(Val::tuple([model_cfg.clone(), Val::None])));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_4.clone());
                done_1 = block(async {
world.call(&world.look_up("hermes_cli.auth:logger").await?, "debug", Args::new([text("Could not read config.yaml model.provider for auto-resolution: %s"), e.clone()])).await?;
return Ok(Flow::Return(Val::tuple([Val::None, Val::None])));
}).await;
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

/// `hermes_cli.auth:_credential_profile`
fn credential_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
        world
            .call(
                &get_provider_profile,
                "__call__",
                Args::new([provider_id.clone()]),
            )
            .await
    })
}

/// `hermes_cli.auth:_env_key_auto_detected`
fn env_key_auto_detected(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scoped_key_env = locals.take("scoped_key_env");
        let oauth_active = locals.take("oauth_active");
        let list_providers = world.look_up("providers:list_providers").await?;
        let ambient = set(world, {
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&list_providers, "__call__", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world
                    .is_true(&world.get(&p, "ambient_credentials").await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(world.get(&p, "name").await?);
            }
            all_1
        })
        .await?;
        let mut env_var = Val::None;
        let mut each_4 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.auth:_canonical_registry_rows",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let [part_6, part_7] = unpack(world, &thing_5).await?;
            let pid = part_6;
            let pconfig = part_7;
            if (!equal(
                world,
                &world.get(&pconfig, "auth_type").await?,
                &text("api_key"),
            )
            .await?)
                || (contains(
                    world,
                    &world
                        .look_up("hermes_cli.auth:_NO_AUTO_DETECT_PROVIDERS")
                        .await?,
                    &pid,
                )
                .await?)
                || (contains(world, &ambient, &pid).await?)
            {
                continue;
            }
            let mut each_8 =
                Each::of(world, &world.get(&pconfig, "api_key_env_vars").await?).await?;
            while let Some(thing_9) = each_8.next(world).await? {
                env_var = thing_9;
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.auth:has_usable_secret",
                            Args::new([world
                                .call(&scoped_key_env, "__call__", Args::new([env_var.clone()]))
                                .await?]),
                        )
                        .await?,
                    )
                    .await?
                {
                    if world.is_true(&oauth_active).await?
                        && (!equal(world, &oauth_active, &pid).await?)
                    {
                        world.call(&world.look_up("hermes_cli.auth:logger").await?, "warning", Args::new([text("Provider resolved to %r via %s, preempting your logged-in OAuth provider %r. If you meant to use the OAuth login, unset %s or set `model.provider` explicitly."), pid.clone(), env_var.clone(), oauth_active.clone(), env_var.clone()])).await?;
                    }
                    return Ok(pid.clone());
                }
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:resolve_provider`
fn resolve_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let requested = locals.take("requested");
        let explicit_api_key = locals.take("explicit_api_key");
        let explicit_base_url = locals.take("explicit_base_url");
        let skip_free_tier = locals.take("skip_free_tier");
        let mut normalized = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = requested.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("auto")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        normalized = world
            .call(
                &call(world, "hermes_cli.auth:_plugin_aliases", Args::default()).await?,
                "get",
                Args::new([normalized.clone(), normalized.clone()]),
            )
            .await?;
        if (contains(
            world,
            &Val::tuple([text("openrouter"), text("custom")]),
            &normalized,
        )
        .await?)
            || (!call(
                world,
                "hermes_cli.auth:_registry_lookup",
                Args::new([normalized.clone()]),
            )
            .await?
            .is_none())
        {
            return Ok(normalized.clone());
        }
        if !equal(world, &normalized, &text("auto")).await? {
            let unknown_provider_hint = world
                .look_up("hermes_cli.auth_error_copy:unknown_provider_hint")
                .await?;
            let hint = world
                .call(
                    &unknown_provider_hint,
                    "__call__",
                    Args::new([normalized.clone()]),
                )
                .await?;
            let tail = if world.is_true(&hint).await? {
                {
                    let mut shown_2 = String::new();
                    shown_2.push_str("\n\n");
                    shown_2 += &shown(world, &hint, ' ', "").await?;
                    Val::from(shown_2)
                }
            } else {
                text(
                    " Check 'hermes model' for available providers, or run 'hermes doctor' to diagnose config issues.",
                )
            };
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.auth:AuthError",
                    Args::new([op(
                        world,
                        Op::Add,
                        &{
                            let mut shown_3 = String::new();
                            shown_3.push_str("Unknown provider '");
                            shown_3 += &shown(world, &normalized, ' ', "").await?;
                            shown_3.push_str("'.");
                            Val::from(shown_3)
                        },
                        &tail,
                    )
                    .await?])
                    .with("code", text("invalid_provider")),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&explicit_api_key).await? || world.is_true(&explicit_base_url).await? {
            return Ok(text("openrouter"));
        }
        let [part_4, part_5] = unpack(
            world,
            &call(
                world,
                "hermes_cli.auth:_config_model_provider",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let model_cfg = part_4;
        let cfg_provider = part_5;
        if world.is_true(&cfg_provider).await? {
            return Ok(cfg_provider.clone());
        }
        let scoped_key_env = call(
            world,
            "hermes_cli.auth:_scoped_key_env_reader",
            Args::default(),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:_openrouter_auto_detected",
                    Args::new([scoped_key_env.clone()]),
                )
                .await?,
            )
            .await?
        {
            call(
                world,
                "hermes_cli.auth:_refuse_env_adoption_if_config_corrupt",
                Args::default(),
            )
            .await?;
            return Ok(text("openrouter"));
        }
        let oauth_active = call(
            world,
            "hermes_cli.auth:_logged_in_oauth_active_provider",
            Args::default().with("skip_free_tier", skip_free_tier.clone()),
        )
        .await?;
        let env_pid = call(
            world,
            "hermes_cli.auth:_env_key_auto_detected",
            Args::new([scoped_key_env.clone(), oauth_active.clone()]),
        )
        .await?;
        if world.is_true(&env_pid).await? {
            return Ok(env_pid.clone());
        }
        if world.is_true(&oauth_active).await? {
            if world
                .is_instance(&model_cfg, &world.name("builtins:dict")?)
                .await?
                && world.is_true(&model_cfg).await?
                && !(world
                    .is_true(
                        &world
                            .call(&model_cfg, "get", Args::new([text("provider")]))
                            .await?,
                    )
                    .await?)
            {
                world.call(&world.look_up("hermes_cli.auth:logger").await?, "warning", Args::new([text("Provider resolved to logged-in OAuth provider %r because config.yaml `model` has no `provider` key. If you meant a different provider, set `model.provider` explicitly."), oauth_active.clone()])).await?;
            }
            return Ok(oauth_active.clone());
        }
        if !world.is_true(&skip_free_tier).await? {
            let mut done_6 = block(async {
                let free_inference_active = world
                    .look_up("hermes_cli.anon_auth:free_inference_active")
                    .await?;
                if world
                    .is_true(
                        &world
                            .call(&free_inference_active, "__call__", Args::default())
                            .await?,
                    )
                    .await?
                {
                    return Ok(Flow::Return(text("nous")));
                }
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_7) = &done_6 {
                let error_7 = error_7.clone();
                if takes(world, &error_7, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_7.clone());
                    done_6 = block(async {
                        world
                            .call(
                                &world.look_up("hermes_cli.auth:logger").await?,
                                "debug",
                                Args::new([
                                    text("free tier check during provider resolution skipped: %s"),
                                    exc.clone(),
                                ]),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_6? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        let mut done_8 = block(async {
            let has_aws_credentials = world
                .look_up("agent.bedrock_adapter:has_aws_credentials")
                .await?;
            let on_local_desktop_backend = world
                .look_up("hermes_cli.anon_auth:on_local_desktop_backend")
                .await?;
            if world
                .is_true(
                    &world
                        .call(
                            &has_aws_credentials,
                            "__call__",
                            Args::default().with(
                                "instance_metadata",
                                Val::Bool(
                                    !(world
                                        .is_true(
                                            &world
                                                .call(
                                                    &on_local_desktop_backend,
                                                    "__call__",
                                                    Args::default(),
                                                )
                                                .await?,
                                        )
                                        .await?),
                                ),
                            ),
                        )
                        .await?,
                )
                .await?
            {
                return Ok(Flow::Return(text("bedrock")));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_9) = &done_8 {
            let error_9 = error_9.clone();
            if takes(world, &error_9, &world.name("builtins:ImportError")?).await? {
                done_8 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        return Err(raised(world, &call(world, "hermes_cli.auth:AuthError", Args::new([{ let first_11 = call(world, "hermes_cli.auth:no_provider_message_for_profile", Args::default()).await?;
if world.is_true(&first_11).await? { first_11 } else { { let mut shown_10 = String::new();
shown_10.push_str("Hermes is not connected to any AI provider yet. Run `hermes model` to pick one, type `/login` in chat, or add a key with `hermes auth add <provider>`. (Advanced: put an API key such as OPENROUTER_API_KEY in ");
shown_10 += &shown(world, &call(world, "hermes_cli.auth:display_hermes_home", Args::default()).await?, ' ', "").await?;
shown_10.push_str("/.env.)");
Val::from(shown_10) } } }]).with("code", text("no_provider_configured"))).await?).await);
    })
}

/// `hermes_cli.auth:_utc_now_z`
fn utc_now_z(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &world.look_up("hermes_cli.auth:datetime").await?,
                                "now",
                                Args::new([world.look_up("hermes_cli.auth:UTC").await?]),
                            )
                            .await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
                "replace",
                Args::new([text("+00:00"), text("Z")]),
            )
            .await
    })
}

/// `hermes_cli.auth:_parse_iso_timestamp`
fn parse_iso_timestamp(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut text_ = if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            world.call(&value, "strip", Args::default()).await?
        } else {
            text("")
        };
        if !world.is_true(&text_).await? {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(&text_, "endswith", Args::new([text("Z")]))
                    .await?,
            )
            .await?
        {
            text_ = op(
                world,
                Op::Add,
                &item(
                    world,
                    &text_,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
                &text("+00:00"),
            )
            .await?;
        }
        let mut parsed = Val::None;
        let mut done_1 = block(async {
            parsed = world
                .call(
                    &world.look_up("hermes_cli.auth:datetime").await?,
                    "fromisoformat",
                    Args::new([text_.clone()]),
                )
                .await?;
            Ok(Flow::Next)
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
        if world.get(&parsed, "tzinfo").await?.is_none() {
            parsed = world
                .call(
                    &parsed,
                    "replace",
                    Args::default().with("tzinfo", world.look_up("hermes_cli.auth:UTC").await?),
                )
                .await?;
        }
        world.call(&parsed, "timestamp", Args::default()).await
    })
}

/// `hermes_cli.auth:_is_expiring`
fn is_expiring(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expires_at_iso = locals.take("expires_at_iso");
        let skew_seconds = locals.take("skew_seconds");
        let expires_epoch = call(
            world,
            "hermes_cli.auth:_parse_iso_timestamp",
            Args::new([expires_at_iso.clone()]),
        )
        .await?;
        Ok(Val::Bool(
            expires_epoch.is_none()
                || (ordered(
                    world,
                    &expires_epoch,
                    &op(
                        world,
                        Op::Add,
                        &call(world, "time:time", Args::default()).await?,
                        &skew_seconds,
                    )
                    .await?,
                    std::cmp::Ordering::is_le,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.auth:_tls_state_from_verify`
fn tls_state_from_verify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let verify = locals.take("verify");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("insecure"),
                Val::Bool(matches!(verify.clone(), Val::Bool(false))),
            );
            new_1.put(
                text("ca_bundle"),
                if world
                    .is_instance(&verify, &world.name("builtins:str")?)
                    .await?
                {
                    verify.clone()
                } else {
                    Val::None
                },
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.auth:_last_auth_error_marker`
fn last_auth_error_marker(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let error = locals.take("error");
        let reason = locals.take("reason");
        let default_code = locals.take("default_code");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("provider"), provider.clone());
            new_1.put(
                text("message"),
                call(world, "builtins:str", Args::new([error.clone()])).await?,
            );
            new_1.put(text("reason"), reason.clone());
            new_1.put(text("relogin_required"), Val::Bool(true));
            new_1.put(
                text("code"),
                if default_code.is_none() {
                    world.get(&error, "code").await?
                } else {
                    {
                        let first_2 = world.get(&error, "code").await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            default_code.clone()
                        }
                    }
                },
            );
            new_1.put(
                text("at"),
                world
                    .call(
                        &world
                            .call(
                                &world.look_up("hermes_cli.auth:datetime").await?,
                                "now",
                                Args::new([world.look_up("hermes_cli.auth:UTC").await?]),
                            )
                            .await?,
                        "isoformat",
                        Args::default(),
                    )
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.auth:_quarantine_flat_oauth_state`
fn quarantine_flat_oauth_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let provider = locals.take("provider");
        let exc = locals.take("exc");
        let mut each_1 = Each::of(
            world,
            &world
                .look_up("hermes_cli.auth:_FLAT_OAUTH_TOKEN_KEYS")
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let k = thing_2;
            world
                .call(&state, "pop", Args::new([k.clone(), Val::None]))
                .await?;
        }
        put_item(
            world,
            &state,
            &text("last_auth_error"),
            call(
                world,
                "hermes_cli.auth:_last_auth_error_marker",
                Args::new([provider.clone(), exc.clone()])
                    .with("reason", text("runtime_refresh_failure"))
                    .with("default_code", text("refresh_failed")),
            )
            .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_coerce_ttl_seconds`
fn coerce_ttl_seconds(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let expires_in = locals.take("expires_in");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        call(world, "builtins:int", Args::new([expires_in.clone()])).await?,
                    ]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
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

/// `hermes_cli.auth:_optional_base_url`
fn optional_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let cleaned = if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            world
                .call(
                    &world.call(&value, "strip", Args::default()).await?,
                    "rstrip",
                    Args::new([text("/")]),
                )
                .await?
        } else {
            text("")
        };
        Ok({
            let first_1 = cleaned.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        })
    })
}

/// `hermes_cli.auth:resolve_nous_access_token`
fn resolve_nous_access_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout_seconds = locals.shared("timeout_seconds");
        let insecure = locals.shared("insecure");
        let ca_bundle = locals.shared("ca_bundle");
        let expected_portal_origin = locals.shared("expected_portal_origin");
        let refresh_skew_seconds = locals.shared("refresh_skew_seconds");
        let run_with_challenge = world
            .look_up("hermes_cli.anon_challenge:run_with_challenge")
            .await?;
        world
            .call(
                &run_with_challenge,
                "__call__",
                Args::new([world.closure(
                    "hermes_cli.auth:resolve_nous_access_token.<locals>.<lambda>",
                    &[],
                    resolve_nous_access_token_lambda,
                    vec![],
                    &[
                        ("ca_bundle", &ca_bundle),
                        ("expected_portal_origin", &expected_portal_origin),
                        ("insecure", &insecure),
                        ("refresh_skew_seconds", &refresh_skew_seconds),
                        ("timeout_seconds", &timeout_seconds),
                    ],
                )]),
            )
            .await
    })
}

/// `hermes_cli.auth:resolve_nous_access_token.<locals>.<lambda>`
fn resolve_nous_access_token_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let ca_bundle = locals.shared("ca_bundle");
        let expected_portal_origin = locals.shared("expected_portal_origin");
        let insecure = locals.shared("insecure");
        let refresh_skew_seconds = locals.shared("refresh_skew_seconds");
        let timeout_seconds = locals.shared("timeout_seconds");
        Ok(call(
            world,
            "hermes_cli.auth:_resolve_nous_access_token",
            Args::default()
                .with("timeout_seconds", timeout_seconds.get())
                .with("insecure", insecure.get())
                .with("ca_bundle", ca_bundle.get())
                .with("refresh_skew_seconds", refresh_skew_seconds.get())
                .with("expected_portal_origin", expected_portal_origin.get()),
        )
        .await?)
    })
}

/// `hermes_cli.auth:_resolve_nous_access_token`
fn resolve_nous_access_token_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let timeout_seconds = locals.take("timeout_seconds");
        let insecure = locals.take("insecure");
        let ca_bundle = locals.take("ca_bundle");
        let refresh_skew_seconds = locals.take("refresh_skew_seconds");
        let expected_portal_origin = locals.take("expected_portal_origin");
        let memoable = Shared::of(Val::Bool(
            expected_portal_origin.is_none()
                && !world.is_true(&insecure).await?
                && ca_bundle.is_none(),
        ));
        let cache_key =
            Shared::of(call(world, "hermes_cli.auth:hermes_home_key", Args::default()).await?);
        if world.is_true(&memoable.get()).await? {
            let mut cached = Val::None;
            let scope_1 = world
                .look_up("hermes_cli.auth:_RESOLVE_TOKEN_CACHE_LOCK")
                .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                cached = world
                    .call(
                        &world
                            .look_up("hermes_cli.auth:_RESOLVE_TOKEN_CACHE")
                            .await?,
                        "get",
                        Args::new([cache_key.get()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !cached.is_none()
                && (ordered(
                    world,
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "time:monotonic", Args::default()).await?,
                        &item(world, &cached, &Val::Int(0)).await?,
                    )
                    .await?,
                    &world
                        .look_up("hermes_cli.auth:_RESOLVE_TOKEN_CACHE_TTL_S")
                        .await?,
                    std::cmp::Ordering::is_lt,
                )
                .await?)
            {
                return item(world, &cached, &Val::Int(1)).await;
            }
        }
        let memo = world.closure(
            "hermes_cli.auth:_resolve_nous_access_token.<locals>._memo",
            &[],
            resolve_nous_access_token_memo,
            vec![Param {
                name: "token",
                kind: "",
                default: None,
            }],
            &[("cache_key", &cache_key), ("memoable", &memoable)],
        );
        let scope_3 = call(
            world,
            "hermes_cli.auth:_provider_state_transaction",
            Args::new([text("nous")]),
        )
        .await?;
        let entered_5 = enter(world, &scope_3).await?;
        let done_4 = block(async {
            let [part_6, part_7, part_8] = unpack(world, &entered_5).await?;
            let auth_store = Shared::of(part_6);
            let state = Shared::of(part_7);
            let state_source_path = Shared::of(part_8);
            if !world.is_true(&state.get()).await? {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "hermes_cli.auth:_nous_err",
                        Args::new([
                            text("Hermes is not logged into Nous Portal."),
                            text("nous_auth_missing"),
                        ])
                        .with("relogin", Val::Bool(true)),
                    )
                    .await?,
                )
                .await);
            }
            let persist = world.closure(
                "hermes_cli.auth:_resolve_nous_access_token.<locals>.<lambda>",
                &[],
                resolve_nous_access_token_lambda_2,
                vec![],
                &[
                    ("auth_store", &auth_store),
                    ("state", &state),
                    ("state_source_path", &state_source_path),
                ],
            );
            let lock_timeout = call(
                world,
                "builtins:max",
                Args::new([
                    op(world, Op::Add, &timeout_seconds, &Val::Float(5.0)).await?,
                    world
                        .look_up("hermes_cli.auth:AUTH_LOCK_TIMEOUT_SECONDS")
                        .await?,
                ]),
            )
            .await?;
            let scope_9 = call(
                world,
                "hermes_cli.auth:_nous_shared_store_lock",
                Args::default().with("timeout_seconds", lock_timeout.clone()),
            )
            .await?;
            enter(world, &scope_9).await?;
            let done_10 = block(async {
                let held_connectors_token = world
                    .look_up("hermes_cli.anon_auth:held_connectors_token")
                    .await?;
                let is_guest_state = world.look_up("hermes_cli.anon_auth:is_guest_state").await?;
                let refresh_guest_state = world
                    .look_up("hermes_cli.anon_auth:refresh_guest_state")
                    .await?;
                let guest = world
                    .call(&is_guest_state, "__call__", Args::new([state.get()]))
                    .await?;
                let merged_shared = {
                    let first_11 = Val::Bool(!world.is_true(&guest).await?);
                    if world.is_true(&first_11).await? {
                        call(
                            world,
                            "hermes_cli.auth:_merge_shared_nous_oauth_state",
                            Args::new([state.get()]),
                        )
                        .await?
                    } else {
                        first_11
                    }
                };
                let portal_base_url = call(
                    world,
                    "hermes_cli.auth:_nous_portal_base_url",
                    Args::new([state.get()]),
                )
                .await?;
                if !expected_portal_origin.is_none() {
                    let url_origin = world
                        .look_up("hermes_cli.urllib_security:url_origin")
                        .await?;
                    let stored = {
                        let first_12 = call(
                            world,
                            "hermes_cli.auth:_optional_base_url",
                            Args::new([world
                                .call(&state.get(), "get", Args::new([text("portal_base_url")]))
                                .await?]),
                        )
                        .await?;
                        if world.is_true(&first_12).await? {
                            first_12
                        } else {
                            portal_base_url.clone()
                        }
                    };
                    if !('compare: {
                        let side_15 = world
                            .call(&url_origin, "__call__", Args::new([stored.clone()]))
                            .await?;
                        let side_13 = world
                            .call(
                                &url_origin,
                                "__call__",
                                Args::new([portal_base_url.clone()]),
                            )
                            .await?;
                        if !(equal(world, &side_15, &side_13).await?) {
                            break 'compare false;
                        }
                        let side_14 = expected_portal_origin.clone();
                        if !(equal(world, &side_13, &side_14).await?) {
                            break 'compare false;
                        }
                        true
                    }) {
                        return Err(raised(
                            world,
                            &call(
                                world,
                                "hermes_cli.auth:_nous_err",
                                Args::new([
                                    text("Nous Portal sign-in changed."),
                                    text("nous_portal_mismatch"),
                                ])
                                .with("relogin", Val::Bool(true)),
                            )
                            .await?,
                        )
                        .await);
                    }
                }
                let verify = call(
                    world,
                    "hermes_cli.auth:_resolve_verify",
                    Args::default()
                        .with("insecure", insecure.clone())
                        .with("ca_bundle", ca_bundle.clone())
                        .with("auth_state", state.get()),
                )
                .await?;
                let mut access_token = Val::None;
                let mut client = Val::None;
                if world.is_true(&guest).await? {
                    if world
                        .is_true(&{
                            access_token = world
                                .call(
                                    &held_connectors_token,
                                    "__call__",
                                    Args::new([state.get()])
                                        .with("skew_seconds", refresh_skew_seconds.clone()),
                                )
                                .await?;
                            access_token.clone()
                        })
                        .await?
                    {
                        return Ok(Flow::Return(
                            world
                                .call(&memo, "__call__", Args::new([access_token.clone()]))
                                .await?,
                        ));
                    }
                    let mut minted = Val::None;
                    let scope_16 = call(
                        world,
                        "hermes_cli.auth:_nous_http_client",
                        Args::new([
                            {
                                let first_18 = timeout_seconds.clone();
                                if world.is_true(&first_18).await? {
                                    first_18
                                } else {
                                    Val::Float(15.0)
                                }
                            },
                            verify.clone(),
                        ]),
                    )
                    .await?;
                    let entered_19 = enter(world, &scope_16).await?;
                    let done_17 = block(async {
                        client = entered_19;
                        minted = world
                            .call(
                                &refresh_guest_state,
                                "__call__",
                                Args::new([state.get(), client.clone()])
                                    .with("purpose", text("connectors"))
                                    .with("portal_base_url", portal_base_url.clone()),
                            )
                            .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_16, done_17).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                    world.call(&persist, "__call__", Args::default()).await?;
                    call(
                        world,
                        "hermes_cli.auth:_write_shared_nous_state",
                        Args::new([state.get()]).with("renewal", Val::Bool(true)),
                    )
                    .await?;
                    return Ok(Flow::Return(
                        world
                            .call(&memo, "__call__", Args::new([minted.clone()]))
                            .await?,
                    ));
                }
                let client_id = call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_20 = world
                            .call(&state.get(), "get", Args::new([text("client_id")]))
                            .await?;
                        if world.is_true(&first_20).await? {
                            first_20
                        } else {
                            world
                                .look_up("hermes_cli.auth:DEFAULT_NOUS_CLIENT_ID")
                                .await?
                        }
                    }]),
                )
                .await?;
                access_token = world
                    .call(&state.get(), "get", Args::new([text("access_token")]))
                    .await?;
                let refresh_token = world
                    .call(&state.get(), "get", Args::new([text("refresh_token")]))
                    .await?;
                if !(world
                    .is_instance(&access_token, &world.name("builtins:str")?)
                    .await?)
                    || !world.is_true(&access_token).await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.auth:_nous_err",
                            Args::new([
                                text("No access token found for Nous Portal login."),
                                text("nous_auth_missing_access_token"),
                            ])
                            .with("relogin", Val::Bool(true)),
                        )
                        .await?,
                    )
                    .await);
                }
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.auth:_is_expiring",
                            Args::new([
                                world
                                    .call(&state.get(), "get", Args::new([text("expires_at")]))
                                    .await?,
                                refresh_skew_seconds.clone(),
                            ]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    if world.is_true(&merged_shared).await? {
                        world.call(&persist, "__call__", Args::default()).await?;
                    }
                    return Ok(Flow::Return(
                        world
                            .call(&memo, "__call__", Args::new([access_token.clone()]))
                            .await?,
                    ));
                }
                if !(world
                    .is_instance(&refresh_token, &world.name("builtins:str")?)
                    .await?)
                    || !world.is_true(&refresh_token).await?
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "hermes_cli.auth:_nous_err",
                            Args::new([
                                text("Session expired and no refresh token is available."),
                                text("nous_auth_missing_refresh_token"),
                            ])
                            .with("relogin", Val::Bool(true)),
                        )
                        .await?,
                    )
                    .await);
                }
                let mut refreshed = Val::None;
                let scope_21 = call(
                    world,
                    "hermes_cli.auth:_nous_http_client",
                    Args::new([
                        {
                            let first_23 = timeout_seconds.clone();
                            if world.is_true(&first_23).await? {
                                first_23
                            } else {
                                Val::Float(15.0)
                            }
                        },
                        verify.clone(),
                    ]),
                )
                .await?;
                let entered_24 = enter(world, &scope_21).await?;
                let done_22 = block(async {
                    client = entered_24;
                    refreshed = call(
                        world,
                        "hermes_cli.auth:_refresh_nous_or_quarantine",
                        Args::default()
                            .with("client", client.clone())
                            .with("auth_store", auth_store.get())
                            .with("state", state.get())
                            .with("portal_base_url", portal_base_url.clone())
                            .with("client_id", client_id.clone())
                            .with("refresh_token", refresh_token.clone())
                            .with("reason", text("managed_access_token_refresh_failure"))
                            .with("persist", persist.clone()),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
                match leave(world, &scope_21, done_22).await? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
                call(
                    world,
                    "hermes_cli.auth:_apply_nous_refreshed_tokens",
                    Args::new([state.get(), refreshed.clone(), refresh_token.clone()]),
                )
                .await?;
                let new_25 = portal_base_url.clone();
                put_item(world, &state.get(), &text("portal_base_url"), new_25).await?;
                let new_26 = client_id.clone();
                put_item(world, &state.get(), &text("client_id"), new_26).await?;
                let new_27 = call(
                    world,
                    "hermes_cli.auth:_tls_state_from_verify",
                    Args::new([verify.clone()]),
                )
                .await?;
                put_item(world, &state.get(), &text("tls"), new_27).await?;
                world.call(&persist, "__call__", Args::default()).await?;
                call(
                    world,
                    "hermes_cli.auth:_write_shared_nous_state",
                    Args::new([state.get()]).with("renewal", Val::Bool(true)),
                )
                .await?;
                return Ok(Flow::Return(
                    world
                        .call(
                            &memo,
                            "__call__",
                            Args::new([item(world, &state.get(), &text("access_token")).await?]),
                        )
                        .await?,
                ));
            })
            .await;
            match leave(world, &scope_9, done_10).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_3, done_4).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:_resolve_nous_access_token.<locals>._memo`
fn resolve_nous_access_token_memo(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let cache_key = locals.shared("cache_key");
        let memoable = locals.shared("memoable");
        if world.is_true(&memoable.get()).await? {
            let scope_1 = world
                .look_up("hermes_cli.auth:_RESOLVE_TOKEN_CACHE_LOCK")
                .await?;
            enter(world, &scope_1).await?;
            let done_2 = block(async {
                let new_3 = Val::tuple([
                    call(world, "time:monotonic", Args::default()).await?,
                    token.clone(),
                ]);
                put_item(
                    world,
                    &world
                        .look_up("hermes_cli.auth:_RESOLVE_TOKEN_CACHE")
                        .await?,
                    &cache_key.get(),
                    new_3,
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_1, done_2).await? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
        }
        Ok(token.clone())
    })
}

/// `hermes_cli.auth:_resolve_nous_access_token.<locals>.<lambda>`
fn resolve_nous_access_token_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_store = locals.shared("auth_store");
        let state = locals.shared("state");
        let state_source_path = locals.shared("state_source_path");
        Ok(call(
            world,
            "hermes_cli.auth:_save_provider_state_to_source",
            Args::new([
                auth_store.get(),
                text("nous"),
                state.get(),
                state_source_path.get(),
            ]),
        )
        .await?)
    })
}

/// `hermes_cli.auth:_auth_file_cache_key`
fn auth_file_cache_key(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let auth_file = call(world, "hermes_cli.auth:_auth_file_path", Args::default()).await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(Val::tuple([
                call(
                    world,
                    "hermes_cli.auth:_resolved_key",
                    Args::new([auth_file.clone()]),
                )
                .await?,
                call(
                    world,
                    "hermes_cli.auth:file_cache_version",
                    Args::new([auth_file.clone()]),
                )
                .await?,
            ])));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::tuple([
                        call(
                            world,
                            "hermes_cli.auth:_resolved_key",
                            Args::new([auth_file.clone()]),
                        )
                        .await?,
                        Val::None,
                    ])));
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

/// `hermes_cli.auth:invalidate_nous_auth_status_cache`
fn invalidate_nous_auth_status_cache(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        put_global(
            world,
            "hermes_cli.auth",
            "_nous_auth_status_cache",
            Val::None,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.auth:get_nous_auth_status`
fn get_nous_auth_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let now = call(world, "time:monotonic", Args::default()).await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.auth:_auth_file_cache_key",
                Args::default(),
            )
            .await?,
        )
        .await?;
        let auth_file_key = part_1;
        let mtime = part_2;
        let cached = world
            .look_up("hermes_cli.auth:_nous_auth_status_cache")
            .await?;
        if !cached.is_none()
            && (equal(
                world,
                &item(
                    world,
                    &cached,
                    &slice(world, Val::Int(1), Val::Int(3), Val::None).await?,
                )
                .await?,
                &Val::tuple([auth_file_key.clone(), mtime.clone()]),
            )
            .await?)
            && (ordered(
                world,
                &op(
                    world,
                    Op::Sub,
                    &now,
                    &item(world, &cached, &Val::Int(0)).await?,
                )
                .await?,
                &world
                    .look_up("hermes_cli.auth:_NOUS_AUTH_STATUS_CACHE_TTL")
                    .await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
        {
            return call(
                world,
                "builtins:dict",
                Args::new([item(world, &cached, &Val::Int(3)).await?]),
            )
            .await;
        }
        let status = call(
            world,
            "hermes_cli.auth:_compute_nous_auth_status",
            Args::default(),
        )
        .await?;
        put_global(
            world,
            "hermes_cli.auth",
            "_nous_auth_status_cache",
            Val::tuple([
                now.clone(),
                auth_file_key.clone(),
                mtime.clone(),
                call(world, "builtins:dict", Args::new([status.clone()])).await?,
            ]),
        )
        .await?;
        Ok(status.clone())
    })
}

/// `hermes_cli.auth:OAuthProviderFlow.resolve`
fn oauth_provider_flow_resolve(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let kwargs = locals.take("kwargs");
        world
            .call(
                &item(
                    world,
                    &world.look_up("hermes_cli.auth:__dict__").await?,
                    &world.get(&this, "resolve_fn").await?,
                )
                .await?,
                "__call__",
                Args::default().all_named(&kwargs, world).await?,
            )
            .await
    })
}

/// `hermes_cli.auth:OAuthProviderFlow.status`
fn oauth_provider_flow_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        world
            .call(
                &item(
                    world,
                    &world.look_up("hermes_cli.auth:__dict__").await?,
                    &world.get(&this, "status_fn").await?,
                )
                .await?,
                "__call__",
                Args::default(),
            )
            .await
    })
}

/// `hermes_cli.auth:OAuthProviderFlow.is_terminal_refresh_error`
fn oauth_provider_flow_is_terminal_refresh_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let exc = locals.take("exc");
        Ok({
            let first_3 = Val::Bool(
                world
                    .is_instance(&exc, &world.look_up("hermes_cli.auth:AuthError").await?)
                    .await?,
            );
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(
                        equal(
                            world,
                            &world.get(&exc, "provider").await?,
                            &world.get(&this, "provider_id").await?,
                        )
                        .await?,
                    );
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = Val::Bool(
                                contains(
                                    world,
                                    &world.get(&this, "terminal_refresh_codes").await?,
                                    &world.get(&exc, "code").await?,
                                )
                                .await?,
                            );
                            if world.is_true(&first_1).await? {
                                call(
                                    world,
                                    "builtins:bool",
                                    Args::new([world.get(&exc, "relogin_required").await?]),
                                )
                                .await?
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        })
    })
}

/// `hermes_cli.auth:_is_terminal_refresh_error`
fn is_terminal_refresh_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let provider = locals.take("provider");
        world
            .call(
                &item(
                    world,
                    &world
                        .look_up("hermes_cli.auth:OAUTH_PROVIDER_FLOWS")
                        .await?,
                    &provider,
                )
                .await?,
                "is_terminal_refresh_error",
                Args::new([exc.clone()]),
            )
            .await
    })
}

/// `hermes_cli.auth:_codex_pool_rate_limited_status`
fn codex_pool_rate_limited_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let rate_limit = call(
            world,
            "hermes_cli.auth:_codex_pool_rate_limit_status",
            Args::default(),
        )
        .await?;
        if !world.is_true(&rate_limit).await? {
            return Ok(Val::None);
        }
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("logged_in"), Val::Bool(true));
            new_1.put(
                text("auth_store"),
                call(
                    world,
                    "builtins:str",
                    Args::new([
                        call(world, "hermes_cli.auth:_auth_file_path", Args::default()).await?,
                    ]),
                )
                .await?,
            );
            new_1.put(
                text("last_refresh"),
                world
                    .call(&rate_limit, "get", Args::new([text("last_refresh")]))
                    .await?,
            );
            new_1.put(text("auth_mode"), text("chatgpt"));
            new_1.put(text("source"), {
                let mut shown_2 = String::new();
                shown_2.push_str("pool:");
                shown_2 += &shown(
                    world,
                    &{
                        let first_3 = world
                            .call(&rate_limit, "get", Args::new([text("label")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("unknown")
                        }
                    },
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_2)
            });
            new_1.put(text("rate_limited"), Val::Bool(true));
            new_1.put(
                text("error_code"),
                world
                    .look_up("hermes_cli.auth:CODEX_RATE_LIMITED_CODE")
                    .await?,
            );
            new_1.put(text("error"), {
                let first_4 = world
                    .call(&rate_limit, "get", Args::new([text("message")]))
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("Codex provider quota exhausted; retry after the usage limit resets.")
                }
            });
            new_1.put(
                text("reset_at"),
                world
                    .call(&rate_limit, "get", Args::new([text("reset_at")]))
                    .await?,
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.auth:get_codex_auth_status`
fn get_codex_auth_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let status = call(
            world,
            "hermes_cli.auth:_pool_first_oauth_status",
            Args::new([text("openai-codex")])
                .with(
                    "is_expiring",
                    world
                        .look_up("hermes_cli.auth:_codex_access_token_is_expiring")
                        .await?,
                )
                .with("auth_mode", text("chatgpt"))
                .with(
                    "resolve",
                    world.closure(
                        "hermes_cli.auth:get_codex_auth_status.<locals>.<lambda>",
                        &[],
                        get_codex_auth_status_lambda,
                        vec![],
                        &[],
                    ),
                )
                .with(
                    "on_pool_miss",
                    world
                        .look_up("hermes_cli.auth:_codex_pool_rate_limited_status")
                        .await?,
                ),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&status, "get", Args::new([text("source")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?,
                        "startswith",
                        Args::new([text("pool:")]),
                    )
                    .await?,
            )
            .await?
        {
            let codex_pool_route_base_url = world
                .look_up("hermes_cli.auth_codex:_codex_pool_route_base_url")
                .await?;
            put_item(
                world,
                &status,
                &text("base_url"),
                world
                    .call(
                        &codex_pool_route_base_url,
                        "__call__",
                        Args::new([world
                            .call(&status, "get", Args::new([text("base_url")]))
                            .await?]),
                    )
                    .await?,
            )
            .await?;
        }
        Ok(status.clone())
    })
}

/// `hermes_cli.auth:get_codex_auth_status.<locals>.<lambda>`
fn get_codex_auth_status_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "hermes_cli.auth:resolve_codex_runtime_credentials",
            Args::default().with("read_only", Val::Bool(true)),
        )
        .await?)
    })
}

/// `hermes_cli.auth:get_xai_oauth_auth_status`
fn get_xai_oauth_auth_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.auth:_pool_first_oauth_status",
            Args::new([text("xai-oauth")])
                .with(
                    "is_expiring",
                    world
                        .look_up("hermes_cli.auth:_xai_access_token_is_expiring")
                        .await?,
                )
                .with("auth_mode", text("oauth_device_code"))
                .with(
                    "resolve",
                    world.closure(
                        "hermes_cli.auth:get_xai_oauth_auth_status.<locals>.<lambda>",
                        &[],
                        get_xai_oauth_auth_status_lambda,
                        vec![],
                        &[],
                    ),
                ),
        )
        .await
    })
}

/// `hermes_cli.auth:get_xai_oauth_auth_status.<locals>.<lambda>`
fn get_xai_oauth_auth_status_lambda(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(call(
            world,
            "hermes_cli.auth:resolve_xai_oauth_runtime_credentials",
            Args::default().with("refresh_if_expiring", Val::Bool(false)),
        )
        .await?)
    })
}

/// `hermes_cli.auth:get_api_key_provider_status`
fn get_api_key_provider_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let mut pconfig = locals.take("pconfig");
        pconfig = {
            let first_1 = pconfig.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                call(
                    world,
                    "hermes_cli.auth:_registry_lookup",
                    Args::new([provider_id.clone()]),
                )
                .await?
            }
        };
        if !world.is_true(&pconfig).await?
            || (!equal(
                world,
                &world.get(&pconfig, "auth_type").await?,
                &text("api_key"),
            )
            .await?)
        {
            return Ok({
                let new_2 = NewDict::default();
                new_2.put(text("configured"), Val::Bool(false));
                new_2.done()
            });
        }
        let [part_3, part_4] = unpack(
            world,
            &call(
                world,
                "hermes_cli.auth:_resolve_api_key_provider_secret",
                Args::new([provider_id.clone(), pconfig.clone()]),
            )
            .await?,
        )
        .await?;
        let api_key = part_3;
        let key_source = part_4;
        let env_url = call(
            world,
            "hermes_cli.auth:provider_env_base_url",
            Args::new([pconfig.clone()]),
        )
        .await?;
        let mut base_url = Val::None;
        if contains(
            world,
            &set(
                world,
                vec![text("kimi-coding"), text("kimi-coding-cn"), text("actual")],
            )
            .await?,
            &provider_id,
        )
        .await?
        {
            let bundled_profile = world.look_up("providers:bundled_profile").await?;
            let profile = world
                .call(
                    &bundled_profile,
                    "__call__",
                    Args::new([provider_id.clone()]),
                )
                .await?;
            base_url = if world.is_true(&profile).await? {
                world
                    .call(
                        &profile,
                        "runtime_base_url",
                        Args::default()
                            .with("api_key", api_key.clone())
                            .with("default", world.get(&pconfig, "inference_base_url").await?)
                            .with("env_url", env_url.clone()),
                    )
                    .await?
            } else {
                Val::None
            };
            if base_url.is_none() {
                base_url = {
                    let first_5 = env_url.clone();
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        world.get(&pconfig, "inference_base_url").await?
                    }
                };
            }
        } else {
            base_url = {
                let first_6 = env_url.clone();
                if world.is_true(&first_6).await? {
                    first_6
                } else {
                    world.get(&pconfig, "inference_base_url").await?
                }
            };
        }
        let mut actual_local_noauth = Val::Bool(false);
        if equal(world, &provider_id, &text("actual")).await? {
            actual_local_noauth = {
                let first_7 = Val::Bool(!world.is_true(&api_key).await?);
                if world.is_true(&first_7).await? {
                    call(
                        world,
                        "hermes_cli.auth:is_actual_local_base_url",
                        Args::new([base_url.clone()]),
                    )
                    .await?
                } else {
                    first_7
                }
            };
        }
        let configured = {
            let first_8 = call(world, "builtins:bool", Args::new([api_key.clone()])).await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                actual_local_noauth.clone()
            }
        };
        Ok({
            let new_9 = NewDict::default();
            new_9.put(text("configured"), configured.clone());
            new_9.put(text("provider"), provider_id.clone());
            new_9.put(text("name"), world.get(&pconfig, "name").await?);
            new_9.put(text("key_source"), {
                let first_10 = key_source.clone();
                if world.is_true(&first_10).await? {
                    first_10
                } else {
                    if world.is_true(&actual_local_noauth).await? {
                        text("local-offline")
                    } else {
                        text("")
                    }
                }
            });
            new_9.put(text("base_url"), base_url.clone());
            new_9.put(text("logged_in"), configured.clone());
            new_9.done()
        })
    })
}

/// `hermes_cli.auth:_external_process_auth_evidence`
fn external_process_auth_evidence(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let resolved_command = locals.take("resolved_command");
        let base_url = locals.take("base_url");
        let mut evidence = call(
            world,
            "hermes_cli.auth:_credential_profile",
            Args::new([provider_id.clone()]),
        )
        .await?;
        evidence = if world.is_true(&evidence).await? {
            world
                .call(&evidence, "external_auth_evidence", Args::default())
                .await?
        } else {
            Val::None
        };
        if !evidence.is_none() {
            return Ok(evidence.clone());
        }
        Ok(if world.is_true(&resolved_command).await? {
            Val::tuple([Val::Bool(true), {
                let mut shown_1 = String::new();
                shown_1.push_str("command: ");
                shown_1 += &shown(world, &resolved_command, ' ', "").await?;
                Val::from(shown_1)
            }])
        } else {
            if world
                .is_true(
                    &world
                        .call(&base_url, "startswith", Args::new([text("acp+tcp://")]))
                        .await?,
                )
                .await?
            {
                Val::tuple([Val::Bool(true), {
                    let mut shown_2 = String::new();
                    shown_2.push_str("endpoint: ");
                    shown_2 += &shown(world, &base_url, ' ', "").await?;
                    Val::from(shown_2)
                }])
            } else {
                Val::tuple([Val::Bool(false), Val::None])
            }
        })
    })
}

/// `hermes_cli.auth:_external_process_spec`
fn external_process_spec(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pconfig = locals.take("pconfig");
        let base_url = {
            let first_1 = call(
                world,
                "hermes_cli.auth:provider_env_base_url",
                Args::new([pconfig.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&pconfig, "inference_base_url").await?
            }
        };
        let mut profile = Val::None;
        let mut done_2 = block(async {
            let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
            profile = world
                .call(
                    &get_provider_profile,
                    "__call__",
                    Args::new([world.get(&pconfig, "id").await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    profile = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let command_env_vars = call(
            world,
            "builtins:tuple",
            Args::new([{
                let first_4 = call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        profile.clone(),
                        text("process_command_env_vars"),
                        Val::tuple([]),
                    ]),
                )
                .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        let args_env_var = call(
            world,
            "builtins:str",
            Args::new([{
                let first_5 = call(
                    world,
                    "builtins:getattr",
                    Args::new([profile.clone(), text("process_args_env_var"), text("")]),
                )
                .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let external_process_command_and_path = world
            .look_up("hermes_cli.auth_external_process:external_process_command_and_path")
            .await?;
        let [part_6, part_7] = unpack(
            world,
            &world
                .call(
                    &external_process_command_and_path,
                    "__call__",
                    Args::new([profile.clone()]),
                )
                .await?,
        )
        .await?;
        let command = part_6;
        let resolved_command = part_7;
        let raw_args = if world.is_true(&args_env_var).await? {
            world
                .call(
                    &call(
                        world,
                        "os:getenv",
                        Args::new([args_env_var.clone(), text("")]),
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await?
        } else {
            text("")
        };
        let args_ = if world.is_true(&raw_args).await? {
            call(world, "shlex:split", Args::new([raw_args.clone()])).await?
        } else {
            call(
                world,
                "builtins:list",
                Args::new([{
                    let first_8 = call(
                        world,
                        "builtins:getattr",
                        Args::new([profile.clone(), text("process_args"), Val::tuple([])]),
                    )
                    .await?;
                    if world.is_true(&first_8).await? {
                        first_8
                    } else {
                        list(vec![])
                    }
                }]),
            )
            .await?
        };
        Ok(Val::tuple([
            command.clone(),
            args_.clone(),
            base_url.clone(),
            resolved_command.clone(),
            command_env_vars.clone(),
        ]))
    })
}

/// `hermes_cli.auth:get_external_process_provider_status`
fn get_external_process_provider_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let pconfig = call(
            world,
            "hermes_cli.auth:_registry_lookup",
            Args::new([provider_id.clone()]),
        )
        .await?;
        if !world.is_true(&pconfig).await?
            || (!equal(
                world,
                &world.get(&pconfig, "auth_type").await?,
                &text("external_process"),
            )
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("configured"), Val::Bool(false));
                new_1.done()
            });
        }
        let [part_2, part_3, part_4, part_5, part_6] = unpack(
            world,
            &call(
                world,
                "hermes_cli.auth:_external_process_spec",
                Args::new([pconfig.clone()]),
            )
            .await?,
        )
        .await?;
        let command = part_2;
        let args_ = part_3;
        let base_url = part_4;
        let resolved_command = part_5;
        let _unused = part_6;
        let available = call(
            world,
            "builtins:bool",
            Args::new([{
                let first_7 = resolved_command.clone();
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    world
                        .call(&base_url, "startswith", Args::new([text("acp+tcp://")]))
                        .await?
                }
            }]),
        )
        .await?;
        let [part_8, part_9] = unpack(
            world,
            &call(
                world,
                "hermes_cli.auth:_external_process_auth_evidence",
                Args::new([
                    provider_id.clone(),
                    resolved_command.clone(),
                    base_url.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let auth_verified = part_8;
        let auth_source = part_9;
        Ok({
            let new_10 = NewDict::default();
            new_10.put(text("configured"), available.clone());
            new_10.put(text("provider"), provider_id.clone());
            new_10.put(text("name"), world.get(&pconfig, "name").await?);
            new_10.put(text("command"), command.clone());
            new_10.put(text("args"), args_.clone());
            new_10.put(text("resolved_command"), resolved_command.clone());
            new_10.put(text("base_url"), base_url.clone());
            new_10.put(text("logged_in"), available.clone());
            new_10.put(text("auth_verified"), auth_verified.clone());
            new_10.put(text("auth_source"), auth_source.clone());
            new_10.done()
        })
    })
}

/// `hermes_cli.auth:_get_aws_sdk_auth_status`
fn get_aws_sdk_auth_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let target = locals.take("target");
        let mut done_1 = block(async {
            let has_aws_credentials = world
                .look_up("agent.bedrock_adapter:has_aws_credentials")
                .await?;
            return Ok(Flow::Return({
                let new_2 = NewDict::default();
                new_2.put(
                    text("logged_in"),
                    world
                        .call(&has_aws_credentials, "__call__", Args::default())
                        .await?,
                );
                new_2.put(text("provider"), target.clone());
                new_2.done()
            }));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:ImportError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let new_4 = NewDict::default();
                        new_4.put(text("logged_in"), Val::Bool(false));
                        new_4.put(text("provider"), target.clone());
                        new_4.put(text("error"), text("boto3 not installed"));
                        new_4.done()
                    }));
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

/// `hermes_cli.auth:get_auth_status`
fn get_auth_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let target = world
            .call(
                &world
                    .call(
                        &{
                            let first_2 = provider_id.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                {
                                    let first_1 = call(
                                        world,
                                        "hermes_cli.auth:get_active_provider",
                                        Args::default(),
                                    )
                                    .await?;
                                    if world.is_true(&first_1).await? {
                                        first_1
                                    } else {
                                        text("")
                                    }
                                }
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        if !world.is_true(&target).await? {
            return Ok({
                let new_3 = NewDict::default();
                new_3.put(text("logged_in"), Val::Bool(false));
                new_3.done()
            });
        }
        let status_fn_name = world
            .call(
                &world
                    .look_up("hermes_cli.auth:_BESPOKE_STATUS_FUNCTIONS")
                    .await?,
                "get",
                Args::new([target.clone()]),
            )
            .await?;
        if world.is_true(&status_fn_name).await? {
            return world
                .call(
                    &item(
                        world,
                        &world.look_up("hermes_cli.auth:__dict__").await?,
                        &status_fn_name,
                    )
                    .await?,
                    "__call__",
                    Args::default(),
                )
                .await;
        }
        let pconfig = call(
            world,
            "hermes_cli.auth:_registry_lookup",
            Args::new([target.clone()]),
        )
        .await?;
        if world.is_true(&pconfig).await?
            && (contains(
                world,
                &world
                    .look_up("hermes_cli.auth:_STATUS_BY_AUTH_TYPE")
                    .await?,
                &world.get(&pconfig, "auth_type").await?,
            )
            .await?)
        {
            return world
                .call(
                    &item(
                        world,
                        &world.look_up("hermes_cli.auth:__dict__").await?,
                        &item(
                            world,
                            &world
                                .look_up("hermes_cli.auth:_STATUS_BY_AUTH_TYPE")
                                .await?,
                            &world.get(&pconfig, "auth_type").await?,
                        )
                        .await?,
                    )
                    .await?,
                    "__call__",
                    Args::new([target.clone()]),
                )
                .await;
        }
        Ok({
            let new_4 = NewDict::default();
            new_4.put(text("logged_in"), Val::Bool(false));
            new_4.done()
        })
    })
}

/// `hermes_cli.auth:_get_azure_foundry_auth_status`
fn get_azure_foundry_auth_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let info = {
            let new_1 = NewDict::default();
            new_1.put(text("provider"), text("azure-foundry"));
            new_1.done()
        };
        let mut get_env_value_prefer_dotenv = Val::None;
        let mut cfg = Val::None;
        let mut done_2 = block(async {
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            get_env_value_prefer_dotenv = world
                .look_up("hermes_cli.config:get_env_value_prefer_dotenv")
                .await?;
            cfg = world
                .call(&load_config, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    cfg = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut model_cfg = if world
            .is_instance(&cfg, &world.name("builtins:dict")?)
            .await?
        {
            world.call(&cfg, "get", Args::new([text("model")])).await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            model_cfg = NewDict::default().done();
        }
        let auth_mode = {
            let first_4 = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_5 = world
                                        .call(&model_cfg, "get", Args::new([text("auth_mode")]))
                                        .await?;
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        text("api_key")
                                    }
                                }]),
                            )
                            .await?,
                            "strip",
                            Args::default(),
                        )
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                text("api_key")
            }
        };
        put_item(world, &info, &text("auth_mode"), auth_mode.clone()).await?;
        put_item(
            world,
            &info,
            &text("base_url"),
            world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 = world
                                .call(&model_cfg, "get", Args::new([text("base_url")]))
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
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
        )
        .await?;
        if equal(world, &auth_mode, &text("entra_id")).await? {
            let mut done_7 = block(async {
let entraidentityconfig = world.look_up("agent.azure_identity_adapter:EntraIdentityConfig").await?;
let scope_ai_azure_default = world.look_up("agent.azure_identity_adapter:SCOPE_AI_AZURE_DEFAULT").await?;
let has_azure_identity_installed = world.look_up("agent.azure_identity_adapter:has_azure_identity_installed").await?;
let installed = world.call(&has_azure_identity_installed, "__call__", Args::default()).await?;
let entra_cfg = if world.is_instance(&world.call(&model_cfg, "get", Args::new([text("entra")])).await?, &world.name("builtins:dict")?).await? { item(world, &model_cfg, &text("entra")).await? } else { NewDict::default().done() };
let identity_config = world.call(&entraidentityconfig, "from_dict", Args::new([entra_cfg.clone()]).with("default_scope", scope_ai_azure_default.clone())).await?;
world.call(&info, "update", Args::default().with("azure_identity_installed", installed.clone()).with("scope", world.get(&identity_config, "scope").await?).with("credential_probe", text("not_run")).with("credential_verified", Val::Bool(false)).with("logged_in", call(world, "builtins:bool", Args::new([installed.clone()])).await?).with("hint", if world.is_true(&installed).await? { text("azure-identity is installed; live credential validation is skipped here. Run `hermes doctor` to verify token acquisition.") } else { { let mut shown_8 = String::new();
shown_8.push_str("azure-identity not installed. From the Hermes environment, run: ");
shown_8 += &shown(world, &call(world, "hermes_cli.auth:install_hint", Args::new([text("azure-identity")])).await?, ' ', "").await?;
shown_8.push_str(". Then restart Hermes.");
Val::from(shown_8) } })).await?;
Ok(Flow::Next)
}).await;
            if let Err(error_9) = &done_7 {
                let error_9 = error_9.clone();
                if takes(world, &error_9, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_9.clone());
                    done_7 = block(async {
                        put_item(world, &info, &text("logged_in"), Val::Bool(false)).await?;
                        put_item(world, &info, &text("error"), {
                            let mut shown_10 = String::new();
                            shown_10.push_str("azure-identity check failed: ");
                            shown_10 += &shown(world, &exc, ' ', "").await?;
                            Val::from(shown_10)
                        })
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_7? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            return Ok(info.clone());
        }
        let mut api_key = Val::None;
        let mut done_11 = block(async {
            api_key = {
                let first_12 = world
                    .call(
                        &get_env_value_prefer_dotenv,
                        "__call__",
                        Args::new([text("AZURE_FOUNDRY_API_KEY")]),
                    )
                    .await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    text("")
                }
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_11 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                done_11 = block(async {
                    api_key = call(
                        world,
                        "os:getenv",
                        Args::new([text("AZURE_FOUNDRY_API_KEY"), text("")]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_11? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        put_item(
            world,
            &info,
            &text("logged_in"),
            call(
                world,
                "hermes_cli.auth:has_usable_secret",
                Args::new([api_key.clone()]),
            )
            .await?,
        )
        .await?;
        Ok(info.clone())
    })
}

/// `hermes_cli.auth:resolve_api_key_provider_credentials`
fn resolve_api_key_provider_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let pconfig = call(
            world,
            "hermes_cli.auth:_registry_lookup",
            Args::new([provider_id.clone()]),
        )
        .await?;
        if !world.is_true(&pconfig).await? {
            return call(
                world,
                "hermes_cli.auth:resolve_declared_api_key_provider",
                Args::new([provider_id.clone()]),
            )
            .await;
        }
        if !equal(
            world,
            &world.get(&pconfig, "auth_type").await?,
            &text("api_key"),
        )
        .await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.auth:AuthError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Provider '");
                        shown_1 += &shown(world, &provider_id, ' ', "").await?;
                        shown_1.push_str("' is not an API-key provider.");
                        Val::from(shown_1)
                    }])
                    .with("provider", provider_id.clone())
                    .with("code", text("invalid_provider")),
                )
                .await?,
            )
            .await);
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "hermes_cli.auth:_resolve_api_key_provider_secret",
                Args::new([provider_id.clone(), pconfig.clone()]),
            )
            .await?,
        )
        .await?;
        let mut api_key = part_2;
        let mut key_source = part_3;
        if !world.is_true(&api_key).await?
            && (equal(world, &provider_id, &text("lmstudio")).await?)
        {
            api_key = world
                .look_up("hermes_cli.auth:LMSTUDIO_NOAUTH_PLACEHOLDER")
                .await?;
            key_source = {
                let first_4 = key_source.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    text("default")
                }
            };
        }
        let env_url = call(
            world,
            "hermes_cli.auth:provider_env_base_url",
            Args::new([pconfig.clone()]),
        )
        .await?;
        let mut base_url = call(
            world,
            "hermes_cli.auth:resolve_provider_base_url",
            Args::new([
                provider_id.clone(),
                api_key.clone(),
                world.get(&pconfig, "inference_base_url").await?,
                env_url.clone(),
            ]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:_nonempty_str",
                    Args::new([base_url.clone()]),
                )
                .await?,
            )
            .await?)
        {
            base_url = world.get(&pconfig, "inference_base_url").await?;
        }
        if !world.is_true(&api_key).await?
            && (equal(world, &provider_id, &text("actual")).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:is_actual_local_base_url",
                        Args::new([base_url.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            api_key = world
                .look_up("hermes_cli.auth:ACTUAL_LOCAL_NOAUTH_PLACEHOLDER")
                .await?;
            key_source = {
                let first_5 = key_source.clone();
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    text("local-offline")
                }
            };
        }
        Ok({
            let new_6 = NewDict::default();
            new_6.put(text("provider"), provider_id.clone());
            new_6.put(text("api_key"), api_key.clone());
            new_6.put(
                text("base_url"),
                world
                    .call(&base_url, "rstrip", Args::new([text("/")]))
                    .await?,
            );
            new_6.put(text("source"), {
                let first_7 = key_source.clone();
                if world.is_true(&first_7).await? {
                    first_7
                } else {
                    text("default")
                }
            });
            new_6.done()
        })
    })
}

/// `hermes_cli.auth:resolve_external_process_provider_credentials`
fn resolve_external_process_provider_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let login = locals.take("login");
        let pconfig = call(
            world,
            "hermes_cli.auth:_registry_lookup",
            Args::new([provider_id.clone()]),
        )
        .await?;
        if !world.is_true(&pconfig).await?
            || (!equal(
                world,
                &world.get(&pconfig, "auth_type").await?,
                &text("external_process"),
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.auth:AuthError",
                    Args::new([{
                        let mut shown_1 = String::new();
                        shown_1.push_str("Provider '");
                        shown_1 += &shown(world, &provider_id, ' ', "").await?;
                        shown_1.push_str("' is not an external-process provider.");
                        Val::from(shown_1)
                    }])
                    .with("provider", provider_id.clone())
                    .with("code", text("invalid_provider")),
                )
                .await?,
            )
            .await);
        }
        let [part_2, part_3, part_4, part_5, part_6] = unpack(
            world,
            &call(
                world,
                "hermes_cli.auth:_external_process_spec",
                Args::new([pconfig.clone()]),
            )
            .await?,
        )
        .await?;
        let command = part_2;
        let args_ = part_3;
        let base_url = part_4;
        let resolved_command = part_5;
        let _unused = part_6;
        if !world.is_true(&resolved_command).await?
            && !(world
                .is_true(
                    &world
                        .call(&base_url, "startswith", Args::new([text("acp+tcp://")]))
                        .await?,
                )
                .await?)
        {
            let missing_command_message = world
                .look_up("hermes_cli.auth_external_process:missing_command_message")
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.auth:AuthError",
                    Args::new([world
                        .call(
                            &missing_command_message,
                            "__call__",
                            Args::new([
                                call(
                                    world,
                                    "hermes_cli.auth:_credential_profile",
                                    Args::new([provider_id.clone()]),
                                )
                                .await?,
                                provider_id.clone(),
                            ]),
                        )
                        .await?])
                    .with("provider", provider_id.clone())
                    .with("code", text("missing_external_process_cli")),
                )
                .await?,
            )
            .await);
        }
        let external_process_login = world
            .look_up("agent.credential_pool_plugin:external_process_login")
            .await?;
        let pooled = world
            .call(
                &external_process_login,
                "__call__",
                Args::new([provider_id.clone()]).with("mode", login.clone()),
            )
            .await?;
        Ok({
            let new_7 = NewDict::default();
            new_7.put(text("provider"), provider_id.clone());
            new_7.put(
                text("api_key"),
                if world.is_true(&pooled).await? {
                    world
                        .call(
                            &world.get(&pooled, "api_key").await?,
                            "strip",
                            Args::default(),
                        )
                        .await?
                } else {
                    {
                        let first_8 = world.get(&pconfig, "id").await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            provider_id.clone()
                        }
                    }
                },
            );
            new_7.put(
                text("base_url"),
                world
                    .call(&base_url, "rstrip", Args::new([text("/")]))
                    .await?,
            );
            new_7.put(text("command"), {
                let first_9 = resolved_command.clone();
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    command.clone()
                }
            });
            new_7.put(text("args"), args_.clone());
            new_7.put(
                text("source"),
                if world.is_true(&pooled).await? {
                    text("pool")
                } else {
                    text("process")
                },
            );
            new_7.put(
                text("credential_pool"),
                if world.is_true(&pooled).await? && (equal(world, &login, &text("select")).await?) {
                    world.get(&pooled, "pool").await?
                } else {
                    Val::None
                },
            );
            new_7.done()
        })
    })
}

/// `hermes_cli.auth:_update_config_for_provider`
fn update_config_for_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let inference_base_url = locals.take("inference_base_url");
        let default_model = locals.take("default_model");
        let clear_default = locals.take("clear_default");
        let config_path = call(world, "hermes_cli.auth:get_config_path", Args::default()).await?;
        world
            .call(
                &world.get(&config_path, "parent").await?,
                "mkdir",
                Args::default()
                    .with("parents", Val::Bool(true))
                    .with("exist_ok", Val::Bool(true)),
            )
            .await?;
        call(
            world,
            "hermes_cli.auth:require_writable_config",
            Args::new([config_path.clone()]),
        )
        .await?;
        let scope_1 = call(world, "hermes_cli.auth:_auth_store_lock", Args::default()).await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let auth_store =
                call(world, "hermes_cli.auth:_load_auth_store", Args::default()).await?;
            put_item(
                world,
                &auth_store,
                &text("active_provider"),
                provider_id.clone(),
            )
            .await?;
            call(
                world,
                "hermes_cli.auth:_save_auth_store",
                Args::new([auth_store.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let config = call(world, "hermes_cli.auth:read_raw_config", Args::default()).await?;
        let current_model = world
            .call(&config, "get", Args::new([text("model")]))
            .await?;
        let mut model_cfg = Val::None;
        if world
            .is_instance(&current_model, &world.name("builtins:dict")?)
            .await?
        {
            model_cfg = call(world, "builtins:dict", Args::new([current_model.clone()])).await?;
        } else {
            model_cfg = if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:_nonempty_str",
                        Args::new([current_model.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                {
                    let new_3 = NewDict::default();
                    new_3.put(
                        text("default"),
                        world.call(&current_model, "strip", Args::default()).await?,
                    );
                    new_3.done()
                }
            } else {
                NewDict::default().done()
            };
        }
        put_item(world, &model_cfg, &text("provider"), provider_id.clone()).await?;
        if world.is_true(&inference_base_url).await?
            && world
                .is_true(
                    &world
                        .call(&inference_base_url, "strip", Args::default())
                        .await?,
                )
                .await?
        {
            put_item(
                world,
                &model_cfg,
                &text("base_url"),
                world
                    .call(&inference_base_url, "rstrip", Args::new([text("/")]))
                    .await?,
            )
            .await?;
        } else {
            world
                .call(&model_cfg, "pop", Args::new([text("base_url"), Val::None]))
                .await?;
        }
        let clear_model_endpoint_credentials = world
            .look_up("hermes_cli.config:clear_model_endpoint_credentials")
            .await?;
        world
            .call(
                &clear_model_endpoint_credentials,
                "__call__",
                Args::new([model_cfg.clone()]),
            )
            .await?;
        if world.is_true(&default_model).await? {
            let cur_default = world
                .call(&model_cfg, "get", Args::new([text("default"), text("")]))
                .await?;
            if !world.is_true(&cur_default).await?
                || (contains(world, &cur_default, &text("/")).await?)
            {
                put_item(world, &model_cfg, &text("default"), default_model.clone()).await?;
            }
        } else if world.is_true(&clear_default).await? {
            world
                .call(&model_cfg, "pop", Args::new([text("default"), Val::None]))
                .await?;
        }
        put_item(world, &config, &text("model"), model_cfg.clone()).await?;
        call(
            world,
            "hermes_cli.auth:atomic_config_replace",
            Args::new([config_path.clone(), config.clone()]),
        )
        .await?;
        Ok(config_path.clone())
    })
}

/// `hermes_cli.auth:_get_config_provider`
fn get_config_provider(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut config = Val::None;
        let mut done_1 = block(async {
            config = call(world, "hermes_cli.auth:read_raw_config", Args::default()).await?;
            Ok(Flow::Next)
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
        let model = if world.is_true(&config).await? {
            world
                .call(&config, "get", Args::new([text("model")]))
                .await?
        } else {
            Val::None
        };
        let provider = if world
            .is_instance(&model, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&model, "get", Args::new([text("provider")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&provider, &world.name("builtins:str")?)
                .await?
            {
                {
                    let first_3 = world
                        .call(
                            &world.call(&provider, "strip", Args::default()).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_3).await? {
                        first_3
                    } else {
                        Val::None
                    }
                }
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.auth:_should_reset_config_provider_on_logout`
fn should_reset_config_provider_on_logout(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let normalized = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = provider_id.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(Val::Bool(
            (contains(
                world,
                &world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?,
                &normalized,
            )
            .await?)
                && (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.auth:_get_config_provider",
                        Args::default(),
                    )
                    .await?,
                    &normalized,
                )
                .await?),
        ))
    })
}

/// `hermes_cli.auth:_logout_default_provider_from_config`
fn logout_default_provider_from_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = call(
            world,
            "hermes_cli.auth:_get_config_provider",
            Args::default(),
        )
        .await?;
        let flow = world
            .call(
                &world
                    .look_up("hermes_cli.auth:OAUTH_PROVIDER_FLOWS")
                    .await?,
                "get",
                Args::new([{
                    let first_1 = provider.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await?;
        Ok(
            if world.is_true(&flow).await?
                && world
                    .is_true(&world.get(&flow, "logout_from_config").await?)
                    .await?
            {
                provider.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.auth:_reset_config_provider`
fn reset_config_provider(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config_path = call(world, "hermes_cli.auth:get_config_path", Args::default()).await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:config_exists",
                    Args::new([config_path.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(config_path.clone());
        }
        call(
            world,
            "hermes_cli.auth:require_readable_config_before_write",
            Args::new([config_path.clone()]),
        )
        .await?;
        let config = call(world, "hermes_cli.auth:read_raw_config", Args::default()).await?;
        if !world.is_true(&config).await? {
            return Ok(config_path.clone());
        }
        let model = world
            .call(&config, "get", Args::new([text("model")]))
            .await?;
        if world
            .is_instance(&model, &world.name("builtins:dict")?)
            .await?
        {
            put_item(world, &model, &text("provider"), text("auto")).await?;
            if contains(world, &model, &text("base_url")).await? {
                put_item(
                    world,
                    &model,
                    &text("base_url"),
                    world.look_up("hermes_cli.auth:OPENROUTER_BASE_URL").await?,
                )
                .await?;
            }
        }
        call(
            world,
            "hermes_cli.auth:atomic_config_replace",
            Args::new([config_path.clone(), config.clone()]),
        )
        .await?;
        Ok(config_path.clone())
    })
}

/// `hermes_cli.auth:login_command`
fn login_command(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(world, "builtins:print", Args::new([text("The 'hermes login' command has been removed.\nUse 'hermes auth' to manage credentials,\n'hermes model' to select a provider, or 'hermes setup' for full setup.")])).await?;
        return Err(raised(
            world,
            &call(world, "builtins:SystemExit", Args::new([Val::Int(0)])).await?,
        )
        .await);
    })
}

/// `hermes_cli.auth:get_minimax_oauth_auth_status`
fn get_minimax_oauth_auth_status(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = call(
            world,
            "hermes_cli.auth:get_provider_auth_state",
            Args::new([text("minimax-oauth")]),
        )
        .await?;
        if !world.is_true(&state).await?
            || !(world
                .is_true(
                    &world
                        .call(&state, "get", Args::new([text("access_token")]))
                        .await?,
                )
                .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(text("logged_in"), Val::Bool(false));
                new_1.put(text("provider"), text("minimax-oauth"));
                new_1.done()
            });
        }
        let mut token_valid = Val::None;
        let mut done_2 = block(async {
            token_valid = Val::Bool(
                ordered(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &world.look_up("hermes_cli.auth:datetime").await?,
                                    "fromisoformat",
                                    Args::new([world
                                        .call(
                                            &state,
                                            "get",
                                            Args::new([text("expires_at"), text("")]),
                                        )
                                        .await?]),
                                )
                                .await?,
                            "timestamp",
                            Args::default(),
                        )
                        .await?,
                    &call(world, "time:time", Args::default()).await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?,
            );
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    token_valid = Val::Bool(true);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok({
            let new_4 = NewDict::default();
            new_4.put(text("logged_in"), token_valid.clone());
            new_4.put(text("provider"), text("minimax-oauth"));
            new_4.put(
                text("region"),
                world
                    .call(&state, "get", Args::new([text("region"), text("global")]))
                    .await?,
            );
            new_4.put(
                text("expires_at"),
                world
                    .call(&state, "get", Args::new([text("expires_at")]))
                    .await?,
            );
            new_4.done()
        })
    })
}

/// `hermes_cli.auth:logout_command`
fn logout_command(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let args_ = locals.take("args");
        let provider_id = call(
            world,
            "builtins:getattr",
            Args::new([args_.clone(), text("provider"), Val::None]),
        )
        .await?;
        if world.is_true(&provider_id).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.auth:is_known_auth_provider",
                        Args::new([provider_id.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1.push_str("Unknown provider: ");
                    shown_1 += &shown(world, &provider_id, ' ', "").await?;
                    Val::from(shown_1)
                }]),
            )
            .await?;
            return Err(raised(
                world,
                &call(world, "builtins:SystemExit", Args::new([Val::Int(1)])).await?,
            )
            .await);
        }
        let target = {
            let first_3 = provider_id.clone();
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 = call(
                        world,
                        "hermes_cli.auth:get_active_provider",
                        Args::default(),
                    )
                    .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        call(
                            world,
                            "hermes_cli.auth:_logout_default_provider_from_config",
                            Args::default(),
                        )
                        .await?
                    }
                }
            }
        };
        if !world.is_true(&target).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("No provider is currently logged in.")]),
            )
            .await?;
            return Ok(Val::None);
        }
        if equal(world, &target, &text("nous")).await? {
            let free_tier_not_signed_in = world
                .look_up("hermes_cli.anon_auth:FREE_TIER_NOT_SIGNED_IN")
                .await?;
            let is_guest_state = world.look_up("hermes_cli.anon_auth:is_guest_state").await?;
            if world
                .is_true(
                    &world
                        .call(
                            &is_guest_state,
                            "__call__",
                            Args::new([call(
                                world,
                                "hermes_cli.auth:get_provider_auth_state",
                                Args::new([text("nous")]),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?
            {
                call(
                    world,
                    "builtins:print",
                    Args::new([free_tier_not_signed_in.clone()]),
                )
                .await?;
                return Ok(Val::None);
            }
        }
        let should_reset_config = call(
            world,
            "hermes_cli.auth:_should_reset_config_provider_on_logout",
            Args::new([target.clone()]),
        )
        .await?;
        let provider_name = call(
            world,
            "hermes_cli.auth:get_auth_provider_display_name",
            Args::new([target.clone()]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.auth:clear_provider_auth",
                    Args::new([target.clone()]),
                )
                .await?,
            )
            .await?
            || world.is_true(&should_reset_config).await?)
        {
            call(
                world,
                "builtins:print",
                Args::new([{
                    let mut shown_4 = String::new();
                    shown_4.push_str("No auth state found for ");
                    shown_4 += &shown(world, &provider_name, ' ', "").await?;
                    shown_4.push_str(".");
                    Val::from(shown_4)
                }]),
            )
            .await?;
            return Ok(Val::None);
        }
        if equal(world, &target, &text("nous")).await? {
            let clear_shared_nous_state = world
                .look_up("hermes_cli.auth_nous:_clear_shared_nous_state")
                .await?;
            world
                .call(
                    &clear_shared_nous_state,
                    "__call__",
                    Args::new([text("logout")]),
                )
                .await?;
        }
        if world.is_true(&should_reset_config).await? {
            call(
                world,
                "hermes_cli.auth:_reset_config_provider",
                Args::default(),
            )
            .await?;
        }
        call(
            world,
            "builtins:print",
            Args::new([{
                let mut shown_5 = String::new();
                shown_5.push_str("Logged out of ");
                shown_5 += &shown(world, &provider_name, ' ', "").await?;
                shown_5.push_str(".");
                Val::from(shown_5)
            }]),
        )
        .await?;
        if !world.is_true(&should_reset_config).await? {
            call(
                world,
                "builtins:print",
                Args::new([text("Model provider configuration was unchanged.")]),
            )
            .await?;
        } else if world
            .is_true(&call(world, "os:getenv", Args::new([text("OPENROUTER_API_KEY")])).await?)
            .await?
        {
            call(
                world,
                "builtins:print",
                Args::new([text("Hermes will use OpenRouter for inference.")]),
            )
            .await?;
        } else {
            call(
                world,
                "builtins:print",
                Args::new([text(
                    "Run `hermes model` or configure an API key to use Hermes.",
                )]),
            )
            .await?;
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.auth:is_actual_local_base_url",
        is_actual_local_base_url
    ),
    code!(
        "hermes_cli.auth:normalize_actual_base_url",
        normalize_actual_base_url
    ),
    code!("hermes_cli.auth:_api_key_provider", api_key_provider),
    code!("hermes_cli.auth:get_anthropic_key", get_anthropic_key),
    code!(
        "hermes_cli.auth:_is_placeholder_shape",
        is_placeholder_shape
    ),
    code!("hermes_cli.auth:has_usable_secret", has_usable_secret),
    code!("hermes_cli.auth:_matches_key_prefix", matches_key_prefix),
    code!(
        "hermes_cli.auth:looks_like_openrouter_key",
        looks_like_openrouter_key
    ),
    code!(
        "hermes_cli.auth:_usable_declared_secret",
        usable_declared_secret
    ),
    code!("hermes_cli.auth:_model_level_key_env", model_level_key_env),
    code!(
        "hermes_cli.auth:_resolve_api_key_provider_secret",
        resolve_api_key_provider_secret
    ),
    code!(
        "hermes_cli.auth:is_rate_limited_auth_error",
        is_rate_limited_auth_error
    ),
    code!(
        "hermes_cli.auth:primary_failure_wording",
        primary_failure_wording
    ),
    code!("hermes_cli.auth:format_auth_error", format_auth_error),
    code!("hermes_cli.auth:_nonempty_str", nonempty_str),
    code!("hermes_cli.auth:_auth_file_path", auth_file_path),
    code!(
        "hermes_cli.auth:_global_auth_file_path",
        global_auth_file_path
    ),
    code!(
        "hermes_cli.auth:_load_global_auth_store",
        load_global_auth_store
    ),
    code!("hermes_cli.auth:_same_path", same_path),
    code!("hermes_cli.auth:_is_same_auth_store", is_same_auth_store),
    code!(
        "hermes_cli.auth:_auth_lock_holder_for",
        auth_lock_holder_for
    ),
    code!("hermes_cli.auth:_kernel_lock", kernel_lock),
    code!("hermes_cli.auth:_is_lock_contention", is_lock_contention),
    code!("hermes_cli.auth:_lock_holder_hint", lock_holder_hint),
    code!(
        "hermes_cli.auth:_stamp_lock_holder_pid",
        stamp_lock_holder_pid
    ),
    code!(
        "hermes_cli.auth:_clear_stamped_lock_holder_pid",
        clear_stamped_lock_holder_pid
    ),
    code!("hermes_cli.auth:_file_lock", file_lock),
    code!("hermes_cli.auth:_auth_store_lock", auth_store_lock),
    code!("hermes_cli.auth:_empty_auth_store", empty_auth_store),
    code!("hermes_cli.auth:_load_auth_store", load_auth_store),
    code!("hermes_cli.auth:_save_private_json", save_private_json),
    code!("hermes_cli.auth:_save_auth_store", save_auth_store),
    code!("hermes_cli.auth:_store_section", store_section),
    code!("hermes_cli.auth:_provider_state_in", provider_state_in),
    code!(
        "hermes_cli.auth:_load_provider_state_with_source",
        load_provider_state_with_source
    ),
    code!("hermes_cli.auth:_load_provider_state", load_provider_state),
    code!(
        "hermes_cli.auth:_provider_state_transaction",
        provider_state_transaction
    ),
    code!(
        "hermes_cli.auth:_store_provider_state",
        store_provider_state
    ),
    code!("hermes_cli.auth:_save_provider_state", save_provider_state),
    code!(
        "hermes_cli.auth:_save_active_provider_state",
        save_active_provider_state
    ),
    code!(
        "hermes_cli.auth:_persist_provider_state_to_store",
        persist_provider_state_to_store
    ),
    code!(
        "hermes_cli.auth:_save_provider_state_to_source",
        save_provider_state_to_source
    ),
    code!(
        "hermes_cli.auth:mark_provider_active_if_unset",
        mark_provider_active_if_unset
    ),
    code!(
        "hermes_cli.auth:is_known_auth_provider",
        is_known_auth_provider
    ),
    code!(
        "hermes_cli.auth:get_auth_provider_display_name",
        get_auth_provider_display_name
    ),
    code!(
        "hermes_cli.auth:is_runtime_provider_routable",
        is_runtime_provider_routable
    ),
    code!("hermes_cli.auth:read_credential_pool", read_credential_pool),
    code!(
        "hermes_cli.auth:_credential_token_pair",
        credential_token_pair
    ),
    code!("hermes_cli.auth:_token_pairs_by_id", token_pairs_by_id),
    code!(
        "hermes_cli.auth:_merge_pool_row_generation",
        merge_pool_row_generation
    ),
    code!(
        "hermes_cli.auth:_merge_disk_cooldown_state",
        merge_disk_cooldown_state
    ),
    code!("hermes_cli.auth:_entry_ids", entry_ids),
    code!(
        "hermes_cli.auth:write_credential_pool",
        write_credential_pool
    ),
    code!(
        "hermes_cli.auth:_suppressed_source_list",
        suppressed_source_list
    ),
    code!(
        "hermes_cli.auth:suppress_credential_source",
        suppress_credential_source
    ),
    code!("hermes_cli.auth:is_source_suppressed", is_source_suppressed),
    code!(
        "hermes_cli.auth:suppressed_credential_sources",
        suppressed_credential_sources
    ),
    code!(
        "hermes_cli.auth:unsuppress_credential_source",
        unsuppress_credential_source
    ),
    code!(
        "hermes_cli.auth:get_provider_auth_state",
        get_provider_auth_state
    ),
    code!(
        "hermes_cli.auth:nous_token_has_billing_scope",
        nous_token_has_billing_scope
    ),
    code!("hermes_cli.auth:get_active_provider", get_active_provider),
    code!("hermes_cli.auth:_active_provider_is", active_provider_is),
    code!("hermes_cli.auth:_slot_selects", slot_selects),
    code!(
        "hermes_cli.auth:_config_selects_provider",
        config_selects_provider
    ),
    code!(
        "hermes_cli.auth:_explicit_pool_entry_present",
        explicit_pool_entry_present
    ),
    code!("hermes_cli.auth:_env_secret", env_secret),
    code!(
        "hermes_cli.auth:_explicit_env_credentials_present",
        explicit_env_credentials_present
    ),
    code!(
        "hermes_cli.auth:_pool_entry_is_explicit",
        pool_entry_is_explicit
    ),
    code!(
        "hermes_cli.auth:_keyless_provider_has_explicit_config",
        keyless_provider_has_explicit_config
    ),
    code!(
        "hermes_cli.auth:is_provider_explicitly_configured",
        is_provider_explicitly_configured
    ),
    code!("hermes_cli.auth:clear_provider_auth", clear_provider_auth),
    code!("hermes_cli.auth:deactivate_provider", deactivate_provider),
    code!(
        "hermes_cli.auth:_refuse_env_adoption_if_config_corrupt",
        refuse_env_adoption_if_config_corrupt
    ),
    code!("hermes_cli.auth:_plugin_aliases", plugin_aliases),
    code!(
        "hermes_cli.auth:_scoped_key_env_reader",
        scoped_key_env_reader
    ),
    code!(
        "hermes_cli.auth:_openrouter_auto_detected",
        openrouter_auto_detected
    ),
    code!(
        "hermes_cli.auth:_logged_in_oauth_active_provider",
        logged_in_oauth_active_provider
    ),
    code!(
        "hermes_cli.auth:_config_model_provider",
        config_model_provider
    ),
    code!("hermes_cli.auth:_credential_profile", credential_profile),
    code!(
        "hermes_cli.auth:_env_key_auto_detected",
        env_key_auto_detected
    ),
    code!("hermes_cli.auth:resolve_provider", resolve_provider),
    code!("hermes_cli.auth:_utc_now_z", utc_now_z),
    code!("hermes_cli.auth:_parse_iso_timestamp", parse_iso_timestamp),
    code!("hermes_cli.auth:_is_expiring", is_expiring),
    code!(
        "hermes_cli.auth:_tls_state_from_verify",
        tls_state_from_verify
    ),
    code!(
        "hermes_cli.auth:_last_auth_error_marker",
        last_auth_error_marker
    ),
    code!(
        "hermes_cli.auth:_quarantine_flat_oauth_state",
        quarantine_flat_oauth_state
    ),
    code!("hermes_cli.auth:_coerce_ttl_seconds", coerce_ttl_seconds),
    code!("hermes_cli.auth:_optional_base_url", optional_base_url),
    code!(
        "hermes_cli.auth:resolve_nous_access_token",
        resolve_nous_access_token
    ),
    code!(
        "hermes_cli.auth:_resolve_nous_access_token",
        resolve_nous_access_token_2
    ),
    code!("hermes_cli.auth:_auth_file_cache_key", auth_file_cache_key),
    code!(
        "hermes_cli.auth:invalidate_nous_auth_status_cache",
        invalidate_nous_auth_status_cache
    ),
    code!("hermes_cli.auth:get_nous_auth_status", get_nous_auth_status),
    code!(
        "hermes_cli.auth:OAuthProviderFlow.resolve",
        oauth_provider_flow_resolve
    ),
    code!(
        "hermes_cli.auth:OAuthProviderFlow.status",
        oauth_provider_flow_status
    ),
    code!(
        "hermes_cli.auth:OAuthProviderFlow.is_terminal_refresh_error",
        oauth_provider_flow_is_terminal_refresh_error
    ),
    code!(
        "hermes_cli.auth:_is_terminal_refresh_error",
        is_terminal_refresh_error
    ),
    code!(
        "hermes_cli.auth:_codex_pool_rate_limited_status",
        codex_pool_rate_limited_status
    ),
    code!(
        "hermes_cli.auth:get_codex_auth_status",
        get_codex_auth_status
    ),
    code!(
        "hermes_cli.auth:get_xai_oauth_auth_status",
        get_xai_oauth_auth_status
    ),
    code!(
        "hermes_cli.auth:get_api_key_provider_status",
        get_api_key_provider_status
    ),
    code!(
        "hermes_cli.auth:_external_process_auth_evidence",
        external_process_auth_evidence
    ),
    code!(
        "hermes_cli.auth:_external_process_spec",
        external_process_spec
    ),
    code!(
        "hermes_cli.auth:get_external_process_provider_status",
        get_external_process_provider_status
    ),
    code!(
        "hermes_cli.auth:_get_aws_sdk_auth_status",
        get_aws_sdk_auth_status
    ),
    code!("hermes_cli.auth:get_auth_status", get_auth_status),
    code!(
        "hermes_cli.auth:_get_azure_foundry_auth_status",
        get_azure_foundry_auth_status
    ),
    code!(
        "hermes_cli.auth:resolve_api_key_provider_credentials",
        resolve_api_key_provider_credentials
    ),
    code!(
        "hermes_cli.auth:resolve_external_process_provider_credentials",
        resolve_external_process_provider_credentials
    ),
    code!(
        "hermes_cli.auth:_update_config_for_provider",
        update_config_for_provider
    ),
    code!("hermes_cli.auth:_get_config_provider", get_config_provider),
    code!(
        "hermes_cli.auth:_should_reset_config_provider_on_logout",
        should_reset_config_provider_on_logout
    ),
    code!(
        "hermes_cli.auth:_logout_default_provider_from_config",
        logout_default_provider_from_config
    ),
    code!(
        "hermes_cli.auth:_reset_config_provider",
        reset_config_provider
    ),
    code!("hermes_cli.auth:login_command", login_command),
    code!(
        "hermes_cli.auth:get_minimax_oauth_auth_status",
        get_minimax_oauth_auth_status
    ),
    code!("hermes_cli.auth:logout_command", logout_command),
];
