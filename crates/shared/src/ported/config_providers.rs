//! `hermes_cli.config_providers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.config_providers:_canonical_api_mode`
fn canonical_api_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let api_mode = locals.take("api_mode");
        let cleaned = world.call(&api_mode, "strip", Args::default()).await?;
        world
            .call(
                &world
                    .look_up("hermes_cli.config_providers:_API_MODE_ALIASES")
                    .await?,
                "get",
                Args::new([
                    world.call(&cleaned, "lower", Args::default()).await?,
                    cleaned.clone(),
                ]),
            )
            .await
    })
}

/// `hermes_cli.config_providers:stringify_provider_map`
fn stringify_provider_map(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let providers = locals.take("providers");
        if !(world
            .is_instance(&providers, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let out = NewDict::default().done();
        let mut each_1 = Each::of(
            world,
            &world.call(&providers, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let stored = part_3;
            let value = part_4;
            let key = call(
                world,
                "hermes_cli.config_providers:coerce_provider_id",
                Args::new([stored.clone()]),
            )
            .await?;
            if world.is_true(&key).await? {
                put_item(world, &out, &key, value.clone()).await?;
            }
        }
        Ok(out.clone())
    })
}

/// `hermes_cli.config_providers:find_provider_entry`
fn find_provider_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let providers = locals.take("providers");
        let key = locals.take("key");
        if !(world
            .is_instance(&providers, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let want = call(
            world,
            "hermes_cli.config_providers:coerce_provider_id",
            Args::new([key.clone()]),
        )
        .await?;
        if !world.is_true(&want).await? {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let exact = world
            .call(&providers, "get", Args::new([want.clone()]))
            .await?;
        if world
            .is_instance(&exact, &world.name("builtins:dict")?)
            .await?
        {
            return Ok(Val::tuple([want.clone(), exact.clone()]));
        }
        let mut each_1 = Each::of(
            world,
            &world.call(&providers, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let stored = part_3;
            let entry = part_4;
            if (equal(
                world,
                &call(
                    world,
                    "hermes_cli.config_providers:coerce_provider_id",
                    Args::new([stored.clone()]),
                )
                .await?,
                &want,
            )
            .await?)
                && world
                    .is_instance(&entry, &world.name("builtins:dict")?)
                    .await?
            {
                return Ok(Val::tuple([stored.clone(), entry.clone()]));
            }
        }
        Ok(Val::tuple([Val::None, Val::None]))
    })
}

/// `hermes_cli.config_providers:_pick_provider_base_url`
fn pick_provider_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let provider_key = locals.take("provider_key");
        let mut parsed = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([text("base_url"), text("url"), text("api")]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let url_key = thing_2;
            let raw_url = world
                .call(&entry, "get", Args::new([url_key.clone()]))
                .await?;
            if !(world
                .is_instance(&raw_url, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&raw_url, "strip", Args::default()).await?)
                    .await?)
            {
                continue;
            }
            let candidate = world.call(&raw_url, "strip", Args::default()).await?;
            if world
                .is_true(
                    &call(
                        world,
                        "re:search",
                        Args::new([text("\\{[^}]+\\}"), candidate.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                return Ok(candidate.clone());
            }
            let mut done_3 = block(async {
                parsed = call(
                    world,
                    "hermes_cli.config_providers:urlparse",
                    Args::new([candidate.clone()]),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
                    done_3 = block(async {
                        parsed = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_3?;
            if world.is_true(&parsed).await?
                && world.is_true(&world.get(&parsed, "scheme").await?).await?
                && world.is_true(&world.get(&parsed, "netloc").await?).await?
            {
                return Ok(candidate.clone());
            }
            world.call(&world.look_up("hermes_cli.config_providers:logger").await?, "warning", Args::new([text("providers.%s: '%s' value '%s' is not a valid URL (no scheme or host) — skipped"), { let first_5 = provider_key.clone();
if world.is_true(&first_5).await? { first_5 } else { text("?") } }, url_key.clone(), candidate.clone()])).await?;
        }
        Ok(text(""))
    })
}

/// `hermes_cli.config_providers:_normalize_provider_models`
fn normalize_provider_models(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let models = locals.take("models");
        let mut discovered = Val::Bool(false);
        if world
            .is_instance(&models, &world.name("builtins:dict")?)
            .await?
            && world.is_true(&models).await?
        {
            let models_copy = call(world, "builtins:dict", Args::new([models.clone()])).await?;
            if matches!(
                world
                    .call(
                        &models_copy,
                        "pop",
                        Args::new([text("__discovered_model_catalog__"), Val::None])
                    )
                    .await?,
                Val::Bool(true)
            ) {
                discovered = Val::Bool(true);
            }
            world
                .call(
                    &models_copy,
                    "pop",
                    Args::new([text("__explicit_model_allowlist__"), Val::None]),
                )
                .await?;
            return Ok(Val::tuple([models_copy.clone(), discovered.clone()]));
        }
        if world
            .is_instance(&models, &world.name("builtins:list")?)
            .await?
            && world.is_true(&models).await?
        {
            let normalized_models = NewDict::default().done();
            let mut each_1 = Each::of(world, &models).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let item_ = thing_2;
                if world
                    .is_instance(&item_, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(&world.call(&item_, "strip", Args::default()).await?)
                        .await?
                {
                    let new_3 = NewDict::default().done();
                    put_item(
                        world,
                        &normalized_models,
                        &world.call(&item_, "strip", Args::default()).await?,
                        new_3,
                    )
                    .await?;
                    continue;
                }
                if !(world
                    .is_instance(&item_, &world.name("builtins:dict")?)
                    .await?)
                {
                    continue;
                }
                let mut model_id = world.call(&item_, "get", Args::new([text("id")])).await?;
                if !(world
                    .is_instance(&model_id, &world.name("builtins:str")?)
                    .await?)
                    || !(world
                        .is_true(&world.call(&model_id, "strip", Args::default()).await?)
                        .await?)
                {
                    model_id = world.call(&item_, "get", Args::new([text("name")])).await?;
                }
                if !(world
                    .is_instance(&model_id, &world.name("builtins:str")?)
                    .await?)
                    || !(world
                        .is_true(&world.call(&model_id, "strip", Args::default()).await?)
                        .await?)
                {
                    continue;
                }
                let new_9 = {
                    let new_4 = NewDict::default();
                    let mut each_5 =
                        Each::of(world, &world.call(&item_, "items", Args::default()).await?)
                            .await?;
                    while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8] = unpack(world, &thing_6).await?;
                        let k = part_7;
                        let v = part_8;
                        if !(!contains(
                            world,
                            &set(world, vec![text("id"), text("name")]).await?,
                            &k,
                        )
                        .await?)
                        {
                            continue;
                        }
                        new_4.put(k.clone(), v.clone());
                    }
                    new_4.done()
                };
                put_item(
                    world,
                    &normalized_models,
                    &world.call(&model_id, "strip", Args::default()).await?,
                    new_9,
                )
                .await?;
            }
            return Ok(Val::tuple([normalized_models.clone(), discovered.clone()]));
        }
        Ok(Val::tuple([NewDict::default().done(), discovered.clone()]))
    })
}

/// `hermes_cli.config_providers:_normalize_custom_provider_entry`
fn normalize_custom_provider_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.shared("entry");
        let mut provider_key = locals.take("provider_key");
        if !(world
            .is_instance(&entry.get(), &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        entry.set(call(world, "builtins:dict", Args::new([entry.get()])).await?);
        provider_key = call(
            world,
            "hermes_cli.config_providers:coerce_provider_id",
            Args::new([provider_key.clone()]),
        )
        .await?;
        if (contains(world, &entry.get(), &text("api_key_env")).await?)
            && (!contains(world, &entry.get(), &text("key_env")).await?)
        {
            let new_1 = item(world, &entry.get(), &text("api_key_env")).await?;
            put_item(world, &entry.get(), &text("key_env"), new_1).await?;
        }
        let mut each_2 = Each::of(
            world,
            &world
                .call(
                    &world
                        .look_up("hermes_cli.config_providers:_CAMEL_ALIASES")
                        .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let [part_4, part_5] = unpack(world, &thing_3).await?;
            let camel = part_4;
            let snake = part_5;
            if (contains(world, &entry.get(), &camel).await?)
                && (!contains(world, &entry.get(), &snake).await?)
            {
                call(world, "hermes_cli.config_providers:_warn_once_per_provider", Args::new([provider_key.clone(), { let mut shown_6 = String::new();
shown_6.push_str("camel:");
shown_6 += &shown(world, &camel, ' ', "").await?;
Val::from(shown_6) }, text("providers.%s: camelCase key '%s' auto-mapped to '%s' (use snake_case to avoid this warning)"), { let first_7 = provider_key.clone();
if world.is_true(&first_7).await? { first_7 } else { text("?") } }, camel.clone(), snake.clone()])).await?;
                let new_8 = item(world, &entry.get(), &camel).await?;
                put_item(world, &entry.get(), &snake, new_8).await?;
            }
        }
        let unknown_ = op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &call(
                    world,
                    "builtins:set",
                    Args::new([world.call(&entry.get(), "keys", Args::default()).await?]),
                )
                .await?,
                &world
                    .look_up("hermes_cli.config_providers:_KNOWN_PROVIDER_KEYS")
                    .await?,
            )
            .await?,
            &call(
                world,
                "builtins:set",
                Args::new([world
                    .call(
                        &world
                            .look_up("hermes_cli.config_providers:_CAMEL_ALIASES")
                            .await?,
                        "keys",
                        Args::default(),
                    )
                    .await?]),
            )
            .await?,
        )
        .await?;
        if world.is_true(&unknown_).await? {
            call(
                world,
                "hermes_cli.config_providers:_warn_once_per_provider",
                Args::new([
                    provider_key.clone(),
                    op(
                        world,
                        Op::Add,
                        &text("unknown:"),
                        &world
                            .call(
                                &text(","),
                                "join",
                                Args::new([call(
                                    world,
                                    "builtins:sorted",
                                    Args::new([unknown_.clone()]),
                                )
                                .await?]),
                            )
                            .await?,
                    )
                    .await?,
                    text("providers.%s: unknown config keys ignored: %s"),
                    {
                        let first_9 = provider_key.clone();
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            text("?")
                        }
                    },
                    world
                        .call(
                            &text(", "),
                            "join",
                            Args::new([call(
                                world,
                                "builtins:sorted",
                                Args::new([unknown_.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                ]),
            )
            .await?;
        }
        let base_url = call(
            world,
            "hermes_cli.config_providers:_pick_provider_base_url",
            Args::new([entry.get(), provider_key.clone()]),
        )
        .await?;
        let name = {
            let first_10 = call(
                world,
                "hermes_cli.config_providers:coerce_provider_id",
                Args::new([world
                    .call(&entry.get(), "get", Args::new([text("name")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&first_10).await? {
                first_10
            } else {
                provider_key.clone()
            }
        };
        if !world.is_true(&base_url).await? || !world.is_true(&name).await? {
            return Ok(Val::None);
        }
        let normalized = Shared::of({
            let new_11 = NewDict::default();
            new_11.put(text("name"), name.clone());
            new_11.put(text("base_url"), base_url.clone());
            new_11.done()
        });
        if world.is_true(&provider_key).await? {
            let new_12 = provider_key.clone();
            put_item(world, &normalized.get(), &text("provider_key"), new_12).await?;
        }
        let stripped = world.closure(
            "hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>._stripped",
            &[],
            normalize_custom_provider_entry_stripped,
            vec![Param {
                name: "keys",
                kind: "*",
                default: None,
            }],
            &[("entry", &entry)],
        );
        let put = world.closure(
            "hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>._put",
            &[],
            normalize_custom_provider_entry_put,
            vec![
                Param {
                    name: "field",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
            ],
            &[("normalized", &normalized)],
        );
        world
            .call(
                &put,
                "__call__",
                Args::new([
                    text("api_key"),
                    world
                        .call(&stripped, "__call__", Args::new([text("api_key")]))
                        .await?,
                ]),
            )
            .await?;
        world
            .call(
                &put,
                "__call__",
                Args::new([
                    text("key_cmd"),
                    world
                        .call(&stripped, "__call__", Args::new([text("key_cmd")]))
                        .await?,
                ]),
            )
            .await?;
        let key_env = world
            .call(
                &stripped,
                "__call__",
                Args::new([text("key_env"), text("api_key_env")]),
            )
            .await?;
        world
            .call(
                &put,
                "__call__",
                Args::new([text("key_env"), key_env.clone()]),
            )
            .await?;
        if world.is_true(&key_env).await?
            && world
                .is_true(
                    &world
                        .call(&entry.get(), "get", Args::new([text("api_key_env")]))
                        .await?,
                )
                .await?
            && !(world
                .is_true(
                    &world
                        .call(&entry.get(), "get", Args::new([text("key_env")]))
                        .await?,
                )
                .await?)
        {
            let new_13 = key_env.clone();
            put_item(world, &normalized.get(), &text("api_key_env"), new_13).await?;
        }
        let api_mode = world
            .call(
                &stripped,
                "__call__",
                Args::new([text("api_mode"), text("transport")]),
            )
            .await?;
        world
            .call(
                &put,
                "__call__",
                Args::new([
                    text("api_mode"),
                    if world.is_true(&api_mode).await? {
                        call(
                            world,
                            "hermes_cli.config_providers:_canonical_api_mode",
                            Args::new([api_mode.clone()]),
                        )
                        .await?
                    } else {
                        text("")
                    },
                ]),
            )
            .await?;
        world
            .call(
                &put,
                "__call__",
                Args::new([
                    text("model"),
                    world
                        .call(
                            &stripped,
                            "__call__",
                            Args::new([text("model"), text("default_model")]),
                        )
                        .await?,
                ]),
            )
            .await?;
        world
            .call(
                &put,
                "__call__",
                Args::new([
                    text("catalog_provider"),
                    world
                        .call(&stripped, "__call__", Args::new([text("catalog_provider")]))
                        .await?,
                ]),
            )
            .await?;
        let [part_14, part_15] = unpack(
            world,
            &call(
                world,
                "hermes_cli.config_providers:_normalize_provider_models",
                Args::new([world
                    .call(&entry.get(), "get", Args::new([text("models")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        let models_dict = part_14;
        let discovered = part_15;
        world
            .call(
                &put,
                "__call__",
                Args::new([text("models"), models_dict.clone()]),
            )
            .await?;
        if matches!(
            world
                .call(&entry.get(), "get", Args::new([text("models_discovered")]))
                .await?,
            Val::Bool(true)
        ) || world.is_true(&discovered).await?
        {
            let new_16 = Val::Bool(true);
            put_item(world, &normalized.get(), &text("models_discovered"), new_16).await?;
        }
        let capabilities = world
            .call(&entry.get(), "get", Args::new([text("capabilities")]))
            .await?;
        if world
            .is_instance(&capabilities, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &put,
                    "__call__",
                    Args::new([text("capabilities"), {
                        let new_17 = NewDict::default();
                        let mut each_18 = Each::of(
                            world,
                            &world.call(&capabilities, "items", Args::default()).await?,
                        )
                        .await?;
                        while let Some(thing_19) = each_18.next(world).await? {
                            let [part_20, part_21] = unpack(world, &thing_19).await?;
                            let key = part_20;
                            let value = part_21;
                            if !(world
                                .is_instance(&key, &world.name("builtins:str")?)
                                .await?
                                && world
                                    .is_instance(&value, &world.name("builtins:bool")?)
                                    .await?)
                            {
                                continue;
                            }
                            new_17.put(key.clone(), value.clone());
                        }
                        new_17.done()
                    }]),
                )
                .await?;
        }
        let mut each_22 = Each::of(world, &Val::tuple([Val::tuple([text("context_length"), world.closure("hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>.<lambda>", &[], normalize_custom_provider_entry_lambda, vec![Param { name: "v", kind: "", default: None }], &[])]), Val::tuple([text("rate_limit_delay"), world.closure("hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>.<lambda>", &[], normalize_custom_provider_entry_lambda_2, vec![Param { name: "v", kind: "", default: None }], &[])]), Val::tuple([text("discover_models"), world.closure("hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>.<lambda>", &[], normalize_custom_provider_entry_lambda_3, vec![Param { name: "v", kind: "", default: None }], &[])])])).await?;
        while let Some(thing_23) = each_22.next(world).await? {
            let [part_24, part_25] = unpack(world, &thing_23).await?;
            let field = part_24;
            let ok_ = part_25;
            if world
                .is_true(
                    &world
                        .call(
                            &ok_,
                            "__call__",
                            Args::new([world
                                .call(&entry.get(), "get", Args::new([field.clone()]))
                                .await?]),
                        )
                        .await?,
                )
                .await?
            {
                let new_26 = item(world, &entry.get(), &field).await?;
                put_item(world, &normalized.get(), &field, new_26).await?;
            }
        }
        if world
            .is_instance(
                &world
                    .call(&entry.get(), "get", Args::new([text("extra_body")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            let new_27 = call(
                world,
                "builtins:dict",
                Args::new([item(world, &entry.get(), &text("extra_body")).await?]),
            )
            .await?;
            put_item(world, &normalized.get(), &text("extra_body"), new_27).await?;
        }
        world
            .call(
                &put,
                "__call__",
                Args::new([
                    text("extra_headers"),
                    call(
                        world,
                        "hermes_cli.config_providers:normalize_extra_headers",
                        Args::new([world
                            .call(&entry.get(), "get", Args::new([text("extra_headers")]))
                            .await?]),
                    )
                    .await?,
                ]),
            )
            .await?;
        world
            .call(
                &put,
                "__call__",
                Args::new([
                    text("session_affinity_header"),
                    world
                        .call(
                            &stripped,
                            "__call__",
                            Args::new([text("session_affinity_header")]),
                        )
                        .await?,
                ]),
            )
            .await?;
        world
            .call(
                &put,
                "__call__",
                Args::new([
                    text("ssl_ca_cert"),
                    world
                        .call(&stripped, "__call__", Args::new([text("ssl_ca_cert")]))
                        .await?,
                ]),
            )
            .await?;
        let ssl_verify = world
            .call(&entry.get(), "get", Args::new([text("ssl_verify")]))
            .await?;
        if world
            .is_instance(&ssl_verify, &world.name("builtins:bool")?)
            .await?
        {
            let new_28 = ssl_verify.clone();
            put_item(world, &normalized.get(), &text("ssl_verify"), new_28).await?;
        } else if world
            .is_instance(&ssl_verify, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(&world.call(&ssl_verify, "strip", Args::default()).await?)
                .await?
        {
            let new_29 = world.call(&ssl_verify, "strip", Args::default()).await?;
            put_item(world, &normalized.get(), &text("ssl_verify"), new_29).await?;
        }
        Ok(normalized.get())
    })
}

/// `hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>._stripped`
fn normalize_custom_provider_entry_stripped(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let keys = locals.take("keys");
        let entry = locals.shared("entry");
        let mut val = Val::None;
        let mut each_1 = Each::of(world, &keys).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let k = thing_2;
            val = world
                .call(&entry.get(), "get", Args::new([k.clone()]))
                .await?;
            if world.is_true(&val).await? {
                break;
            }
        }
        Ok(
            if world
                .is_instance(&val, &world.name("builtins:str")?)
                .await?
            {
                world.call(&val, "strip", Args::default()).await?
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>._put`
fn normalize_custom_provider_entry_put(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let field = locals.take("field");
        let value = locals.take("value");
        let normalized = locals.shared("normalized");
        if world.is_true(&value).await? {
            let new_1 = value.clone();
            put_item(world, &normalized.get(), &field, new_1).await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>.<lambda>`
fn normalize_custom_provider_entry_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok({
            let first_1 = Val::Bool(world.is_instance(&v, &world.name("builtins:int")?).await?);
            if world.is_true(&first_1).await? {
                Val::Bool(ordered(world, &v, &Val::Int(0), std::cmp::Ordering::is_gt).await?)
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>.<lambda>`
fn normalize_custom_provider_entry_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(
                        &v,
                        &Val::tuple([world.name("builtins:int")?, world.name("builtins:float")?]),
                    )
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(ordered(world, &v, &Val::Int(0), std::cmp::Ordering::is_ge).await?)
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>.<lambda>`
fn normalize_custom_provider_entry_lambda_3(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let v = locals.take("v");
        Ok(Val::Bool(
            world
                .is_instance(
                    &v,
                    &Val::tuple([world.name("builtins:bool")?, world.name("builtins:str")?]),
                )
                .await?,
        ))
    })
}

/// `hermes_cli.config_providers:_custom_provider_entry_to_provider_config`
fn custom_provider_entry_to_provider_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let provider_key = locals.take("provider_key");
        let normalized = call(
            world,
            "hermes_cli.config_providers:_normalize_custom_provider_entry",
            Args::new([entry.clone()]).with("provider_key", provider_key.clone()),
        )
        .await?;
        if normalized.is_none() {
            return Ok(Val::None);
        }
        let provider_entry = {
            let new_1 = NewDict::default();
            new_1.put(
                text("api"),
                item(world, &normalized, &text("base_url")).await?,
            );
            new_1.done()
        };
        let mut each_2 = Each::of(
            world,
            &Val::tuple([
                text("name"),
                text("api_key"),
                text("key_env"),
                text("key_cmd"),
                text("models"),
                text("models_discovered"),
                text("context_length"),
                text("rate_limit_delay"),
                text("discover_models"),
                text("extra_body"),
                text("extra_headers"),
                text("session_affinity_header"),
                text("ssl_ca_cert"),
                text("ssl_verify"),
                text("catalog_provider"),
            ]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let field = thing_3;
            if contains(world, &normalized, &field).await? {
                put_item(
                    world,
                    &provider_entry,
                    &field,
                    item(world, &normalized, &field).await?,
                )
                .await?;
            }
        }
        if contains(world, &normalized, &text("model")).await? {
            put_item(
                world,
                &provider_entry,
                &text("default_model"),
                item(world, &normalized, &text("model")).await?,
            )
            .await?;
        }
        if contains(world, &normalized, &text("api_mode")).await? {
            put_item(
                world,
                &provider_entry,
                &text("transport"),
                item(world, &normalized, &text("api_mode")).await?,
            )
            .await?;
        }
        Ok(provider_entry.clone())
    })
}

/// `hermes_cli.config_providers:providers_dict_to_custom_providers`
fn providers_dict_to_custom_providers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let providers_dict = locals.take("providers_dict");
        if !(world
            .is_instance(&providers_dict, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(list(vec![]));
        }
        let custom_providers = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(&providers_dict, "items", Args::default())
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let entry = part_4;
            if world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config_providers:is_provider_enabled",
                            Args::new([entry.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                continue;
            }
            let normalized = call(
                world,
                "hermes_cli.config_providers:_normalize_custom_provider_entry",
                Args::new([entry.clone()]).with(
                    "provider_key",
                    call(
                        world,
                        "hermes_cli.config_providers:coerce_provider_id",
                        Args::new([key.clone()]),
                    )
                    .await?,
                ),
            )
            .await?;
            if !normalized.is_none() {
                world
                    .call(&custom_providers, "append", Args::new([normalized.clone()]))
                    .await?;
            }
        }
        Ok(custom_providers.clone())
    })
}

/// `hermes_cli.config_providers:get_compatible_custom_providers`
fn get_compatible_custom_providers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut config = locals.take("config");
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        if config.is_none() {
            config = world
                .call(&load_config, "__call__", Args::default())
                .await?;
        }
        let mut custom_providers = world
            .call(&config, "get", Args::new([text("custom_providers")]))
            .await?;
        if !custom_providers.is_none()
            && !(world
                .is_instance(&custom_providers, &world.name("builtins:list")?)
                .await?)
        {
            world.call(&world.look_up("hermes_cli.config_providers:logger").await?, "warning", Args::new([text("custom_providers is a %s, expected a list — skipping legacy entries; 'providers:' entries are still used. Move provider configs to the 'providers:' section."), world.get(&call(world, "builtins:type", Args::new([custom_providers.clone()])).await?, "__name__").await?])).await?;
            custom_providers = list(vec![]);
        }
        let mut candidates = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &{
                let first_4 = custom_providers.clone();
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    list(vec![])
                }
            })
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let e = thing_3;
                all_1.push(
                    call(
                        world,
                        "hermes_cli.config_providers:_normalize_custom_provider_entry",
                        Args::new([e.clone()]),
                    )
                    .await?,
                );
            }
            all_1
        });
        candidates = change(
            world,
            Op::Add,
            &candidates,
            &call(
                world,
                "hermes_cli.config_providers:providers_dict_to_custom_providers",
                Args::new([world
                    .call(&config, "get", Args::new([text("providers")]))
                    .await?]),
            )
            .await?,
        )
        .await?;
        let norm = world.closure(
            "hermes_cli.config_providers:get_compatible_custom_providers.<locals>._norm",
            &[],
            get_compatible_custom_providers_norm,
            vec![
                Param {
                    name: "entry",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "field",
                    kind: "",
                    default: None,
                },
            ],
            &[],
        );
        let compatible = list(vec![]);
        let seen_provider_keys = call(world, "builtins:set", Args::default()).await?;
        let seen_name_url_pairs = call(world, "builtins:set", Args::default()).await?;
        let mut each_5 = Each::of(world, &candidates).await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let entry = thing_6;
            if entry.is_none() {
                continue;
            }
            let provider_key = world
                .call(
                    &norm,
                    "__call__",
                    Args::new([entry.clone(), text("provider_key")]),
                )
                .await?;
            let name = world
                .call(&norm, "__call__", Args::new([entry.clone(), text("name")]))
                .await?;
            let base_url = world
                .call(
                    &world
                        .call(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "builtins:str",
                                        Args::new([{
                                            let first_7 = world
                                                .call(
                                                    &entry,
                                                    "get",
                                                    Args::new([text("base_url"), text("")]),
                                                )
                                                .await?;
                                            if world.is_true(&first_7).await? {
                                                first_7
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
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            let pair = Val::tuple([
                name.clone(),
                base_url.clone(),
                world
                    .call(&norm, "__call__", Args::new([entry.clone(), text("model")]))
                    .await?,
            ]);
            if world.is_true(&provider_key).await?
                && (contains(world, &seen_provider_keys, &provider_key).await?)
            {
                continue;
            }
            if world.is_true(&name).await?
                && world.is_true(&base_url).await?
                && (contains(world, &seen_name_url_pairs, &pair).await?)
            {
                continue;
            }
            world
                .call(&compatible, "append", Args::new([entry.clone()]))
                .await?;
            if world.is_true(&provider_key).await? {
                world
                    .call(
                        &seen_provider_keys,
                        "add",
                        Args::new([provider_key.clone()]),
                    )
                    .await?;
            }
            if world.is_true(&name).await? && world.is_true(&base_url).await? {
                world
                    .call(&seen_name_url_pairs, "add", Args::new([pair.clone()]))
                    .await?;
            }
        }
        Ok(compatible.clone())
    })
}

/// `hermes_cli.config_providers:get_compatible_custom_providers.<locals>._norm`
fn get_compatible_custom_providers_norm(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let field = locals.take("field");
        world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&entry, "get", Args::new([field.clone(), text("")]))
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
            .await
    })
}

/// `hermes_cli.config_providers:_entries_for_route`
fn entries_for_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let mut custom_providers = locals.take("custom_providers");
        let config = locals.take("config");
        let get_compatible_custom_providers = world
            .look_up("hermes_cli.config:get_compatible_custom_providers")
            .await?;
        if custom_providers.is_none() {
            let mut done_1 = block(async {
                custom_providers = world
                    .call(
                        &get_compatible_custom_providers,
                        "__call__",
                        Args::new([config.clone()]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        custom_providers = list(vec![]);
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            done_1?;
        }
        if !world.is_true(&base_url).await?
            || !(world
                .is_instance(&custom_providers, &world.name("builtins:list")?)
                .await?)
        {
            return Ok(Val::None);
        }
        let target_url = call(
            world,
            "hermes_cli.config_providers:normalize_route_base_url",
            Args::new([base_url.clone()]),
        )
        .await?;
        if !world.is_true(&target_url).await? {
            return Ok(Val::None);
        }
        let mut each_3 = Each::of(world, &custom_providers).await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let entry = thing_4;
            if !(world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let entry_url = call(
                world,
                "hermes_cli.config_providers:normalize_route_base_url",
                Args::new([world
                    .call(&entry, "get", Args::new([text("base_url")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&entry_url).await? && (equal(world, &entry_url, &target_url).await?) {
                locals.give(entry.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_providers:get_custom_provider_api_mode`
fn get_custom_provider_api_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let custom_providers = locals.take("custom_providers");
        let config = locals.take("config");
        let mut field = Val::None;
        let mut value = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_providers:_entries_for_route",
                Args::new([base_url.clone(), custom_providers.clone(), config.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let mut each_3 =
                Each::of(world, &Val::tuple([text("api_mode"), text("transport")])).await?;
            while let Some(thing_4) = each_3.next(world).await? {
                field = thing_4;
                value = world
                    .call(&entry, "get", Args::new([field.clone()]))
                    .await?;
                if world
                    .is_instance(&value, &world.name("builtins:str")?)
                    .await?
                    && world
                        .is_true(&world.call(&value, "strip", Args::default()).await?)
                        .await?
                {
                    return call(
                        world,
                        "hermes_cli.config_providers:_canonical_api_mode",
                        Args::new([value.clone()]),
                    )
                    .await;
                }
            }
        }
        Ok(text(""))
    })
}

/// `hermes_cli.config_providers:_route_model_cfg`
fn route_model_cfg(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let model = locals.take("model");
        let models = world
            .call(&entry, "get", Args::new([text("models")]))
            .await?;
        if !(world
            .is_instance(&models, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let model_cfg = world
            .call(&models, "get", Args::new([model.clone()]))
            .await?;
        Ok(
            if world
                .is_instance(&model_cfg, &world.name("builtins:dict")?)
                .await?
            {
                model_cfg.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.config_providers:_route_model_cfgs`
fn route_model_cfgs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let base_url = locals.take("base_url");
        let custom_providers = locals.take("custom_providers");
        let config = locals.take("config");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_providers:_entries_for_route",
                Args::new([base_url.clone(), custom_providers.clone(), config.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let model_cfg = call(
                world,
                "hermes_cli.config_providers:_route_model_cfg",
                Args::new([entry.clone(), model.clone()]),
            )
            .await?;
            if !model_cfg.is_none() {
                locals.give(model_cfg.clone()).await?;
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_providers:_coerce_ssl_verify`
fn coerce_ssl_verify(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        if value.is_none() {
            return Ok(Val::None);
        }
        if world
            .is_instance(&value, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(value.clone());
        }
        if world
            .is_instance(&value, &world.name("builtins:str")?)
            .await?
        {
            let lowered = world
                .call(
                    &world.call(&value, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?;
            return Ok(
                if contains(
                    world,
                    &world
                        .look_up("hermes_cli.config_providers:_FALSE_WORDS")
                        .await?,
                    &lowered,
                )
                .await?
                {
                    Val::Bool(false)
                } else {
                    if contains(
                        world,
                        &world
                            .look_up("hermes_cli.config_providers:_TRUE_WORDS")
                            .await?,
                        &lowered,
                    )
                    .await?
                    {
                        Val::Bool(true)
                    } else {
                        Val::None
                    }
                },
            );
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_providers:get_custom_provider_tls_settings`
fn get_custom_provider_tls_settings(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let custom_providers = locals.take("custom_providers");
        let config = locals.take("config");
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_providers:_entries_for_route",
                Args::new([base_url.clone(), custom_providers.clone(), config.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let out = NewDict::default().done();
            let ca = world
                .call(&entry, "get", Args::new([text("ssl_ca_cert")]))
                .await?;
            if world.is_instance(&ca, &world.name("builtins:str")?).await?
                && world
                    .is_true(&world.call(&ca, "strip", Args::default()).await?)
                    .await?
            {
                put_item(
                    world,
                    &out,
                    &text("ssl_ca_cert"),
                    world.call(&ca, "strip", Args::default()).await?,
                )
                .await?;
            }
            let verify = call(
                world,
                "hermes_cli.config_providers:_coerce_ssl_verify",
                Args::new([world
                    .call(&entry, "get", Args::new([text("ssl_verify")]))
                    .await?]),
            )
            .await?;
            if !verify.is_none() {
                put_item(world, &out, &text("ssl_verify"), verify.clone()).await?;
            }
            return Ok(out.clone());
        }
        Ok(NewDict::default().done())
    })
}

/// `hermes_cli.config_providers:apply_custom_provider_tls_to_client_kwargs`
fn apply_custom_provider_tls_to_client_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client_kwargs = locals.take("client_kwargs");
        let base_url = locals.take("base_url");
        let custom_providers = locals.take("custom_providers");
        let config = locals.take("config");
        let tls = call(
            world,
            "hermes_cli.config_providers:get_custom_provider_tls_settings",
            Args::new([base_url.clone(), custom_providers.clone(), config.clone()]),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&tls, "get", Args::new([text("ssl_ca_cert")]))
                    .await?,
            )
            .await?
        {
            put_item(
                world,
                &client_kwargs,
                &text("ssl_ca_cert"),
                item(world, &tls, &text("ssl_ca_cert")).await?,
            )
            .await?;
        }
        if contains(world, &tls, &text("ssl_verify")).await? {
            put_item(
                world,
                &client_kwargs,
                &text("ssl_verify"),
                item(world, &tls, &text("ssl_verify")).await?,
            )
            .await?;
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_providers:normalize_extra_headers`
fn normalize_extra_headers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let extra_headers = locals.take("extra_headers");
        if !(world
            .is_instance(&extra_headers, &world.name("builtins:dict")?)
            .await?)
            || !world.is_true(&extra_headers).await?
        {
            return Ok(NewDict::default().done());
        }
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world.call(&extra_headers, "items", Args::default()).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let k = part_4;
                let v = part_5;
                if !!v.is_none() {
                    continue;
                }
                new_1.put(
                    call(world, "builtins:str", Args::new([k.clone()])).await?,
                    call(world, "builtins:str", Args::new([v.clone()])).await?,
                );
            }
            new_1.done()
        })
    })
}

/// `hermes_cli.config_providers:_named_route_entry`
fn named_route_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entries = locals.take("entries");
        let provider_name = locals.take("provider_name");
        let custom_provider_aliases = world
            .look_up("hermes_cli.providers:custom_provider_aliases")
            .await?;
        let wanted = world
            .call(
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = provider_name.clone();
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
                    .await?,
                "replace",
                Args::new([text(" "), text("-")]),
            )
            .await?;
        if !world.is_true(&wanted).await? {
            return Ok(Val::None);
        }
        Ok({
            let mut found_2 = None;
            let mut each_4 = Each::of(world, &entries).await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let e = thing_5;
                if !(contains(
                    world,
                    &world
                        .call(
                            &custom_provider_aliases,
                            "__call__",
                            Args::new([
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_6 = world
                                            .call(&e, "get", Args::new([text("name")]))
                                            .await?;
                                        if world.is_true(&first_6).await? {
                                            first_6
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_7 = world
                                            .call(&e, "get", Args::new([text("provider_key")]))
                                            .await?;
                                        if world.is_true(&first_7).await? {
                                            first_7
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    &wanted,
                )
                .await?)
                {
                    continue;
                }
                found_2 = Some(e.clone());
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.config_providers:get_custom_provider_extra_headers`
fn get_custom_provider_extra_headers(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let custom_providers = locals.take("custom_providers");
        let config = locals.take("config");
        let mut provider_name = locals.take("provider_name");
        let entries = call(
            world,
            "builtins:list",
            Args::new([call(
                world,
                "hermes_cli.config_providers:_entries_for_route",
                Args::new([base_url.clone(), custom_providers.clone(), config.clone()]),
            )
            .await?]),
        )
        .await?;
        if equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = provider_name.clone();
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
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("custom"),
        )
        .await?
        {
            let bare_custom_key_owner = world
                .look_up("agent.custom_entry_pool:bare_custom_key_owner")
                .await?;
            let [part_1, part_2] = unpack(
                world,
                &world
                    .call(
                        &bare_custom_key_owner,
                        "__call__",
                        Args::new([base_url.clone(), config.clone()]),
                    )
                    .await?,
            )
            .await?;
            let decided = part_1;
            let keyed = part_2;
            if world.is_true(&decided).await? {
                return Ok(if world.is_true(&keyed).await? {
                    call(
                        world,
                        "hermes_cli.config_providers:normalize_extra_headers",
                        Args::new([world
                            .call(
                                &item(world, &keyed, &Val::Int(1)).await?,
                                "get",
                                Args::new([text("extra_headers")]),
                            )
                            .await?]),
                    )
                    .await?
                } else {
                    NewDict::default().done()
                });
            }
            provider_name = Val::None;
        }
        let owner = call(
            world,
            "hermes_cli.config_providers:_named_route_entry",
            Args::new([entries.clone(), provider_name.clone()]),
        )
        .await?;
        if !owner.is_none() {
            return call(
                world,
                "hermes_cli.config_providers:normalize_extra_headers",
                Args::new([world
                    .call(&owner, "get", Args::new([text("extra_headers")]))
                    .await?]),
            )
            .await;
        }
        let mut each_4 = Each::of(world, &entries).await?;
        while let Some(thing_5) = each_4.next(world).await? {
            let entry = thing_5;
            let headers = call(
                world,
                "hermes_cli.config_providers:normalize_extra_headers",
                Args::new([world
                    .call(&entry, "get", Args::new([text("extra_headers")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&headers).await? {
                return Ok(headers.clone());
            }
        }
        Ok(NewDict::default().done())
    })
}

/// `hermes_cli.config_providers:apply_custom_provider_extra_headers_to_client_kwargs`
fn apply_custom_provider_extra_headers_to_client_kwargs(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client_kwargs = locals.take("client_kwargs");
        let base_url = locals.take("base_url");
        let custom_providers = locals.take("custom_providers");
        let config = locals.take("config");
        let provider_name = locals.take("provider_name");
        let extra_headers = call(
            world,
            "hermes_cli.config_providers:get_custom_provider_extra_headers",
            Args::new([
                base_url.clone(),
                custom_providers.clone(),
                config.clone(),
                provider_name.clone(),
            ]),
        )
        .await?;
        if !world.is_true(&extra_headers).await? {
            return Ok(Val::None);
        }
        put_item(
            world,
            &client_kwargs,
            &text("default_headers"),
            call(
                world,
                "hermes_cli.config_providers:merge_headers_ci",
                Args::new([
                    world
                        .call(&client_kwargs, "get", Args::new([text("default_headers")]))
                        .await?,
                    extra_headers.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.config_providers:get_custom_provider_session_affinity_header`
fn get_custom_provider_session_affinity_header(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let custom_providers = locals.take("custom_providers");
        let mut config = locals.take("config");
        if custom_providers.is_none() && config.is_none() {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            config = world
                .call(&load_config_readonly, "__call__", Args::default())
                .await?;
        }
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_providers:_entries_for_route",
                Args::new([base_url.clone(), custom_providers.clone(), config.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let entry = thing_2;
            let header = world
                .call(&entry, "get", Args::new([text("session_affinity_header")]))
                .await?;
            if world
                .is_instance(&header, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&header, "strip", Args::default()).await?)
                    .await?
            {
                return world.call(&header, "strip", Args::default()).await;
            }
        }
        Ok(text(""))
    })
}

/// `hermes_cli.config_providers:get_custom_provider_context_length`
fn get_custom_provider_context_length(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let base_url = locals.take("base_url");
        let mut custom_providers = locals.take("custom_providers");
        let config = locals.take("config");
        let get_compatible_custom_providers = world
            .look_up("hermes_cli.config:get_compatible_custom_providers")
            .await?;
        let load_config_readonly = world
            .look_up("hermes_cli.config:load_config_readonly")
            .await?;
        if !world.is_true(&model).await? || !world.is_true(&base_url).await? {
            return Ok(Val::None);
        }
        if custom_providers.is_none() {
            let mut done_1 = block(async {
                custom_providers = world
                    .call(
                        &get_compatible_custom_providers,
                        "__call__",
                        Args::new([if config.is_none() {
                            world
                                .call(&load_config_readonly, "__call__", Args::default())
                                .await?
                        } else {
                            config.clone()
                        }]),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                    done_1 = block(async {
                        if config.is_none() {
                            return Ok(Flow::Return(Val::None));
                        }
                        let raw = world
                            .call(&config, "get", Args::new([text("custom_providers")]))
                            .await?;
                        custom_providers = if world
                            .is_instance(&raw, &world.name("builtins:list")?)
                            .await?
                        {
                            raw.clone()
                        } else {
                            list(vec![])
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let positive_int = world.closure(
            "hermes_cli.config_providers:get_custom_provider_context_length.<locals>._positive_int",
            &[],
            get_custom_provider_context_length_positive_int,
            vec![Param {
                name: "raw",
                kind: "",
                default: None,
            }],
            &[],
        );
        let mut ctx = Val::None;
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_providers:_route_model_cfgs",
                Args::new([
                    model.clone(),
                    base_url.clone(),
                    custom_providers.clone(),
                    config.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let model_cfg = thing_4;
            ctx = world
                .call(
                    &positive_int,
                    "__call__",
                    Args::new([world
                        .call(&model_cfg, "get", Args::new([text("context_length")]))
                        .await?]),
                )
                .await?;
            if !ctx.is_none() {
                return Ok(ctx.clone());
            }
        }
        let mut each_5 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_providers:_entries_for_route",
                Args::new([base_url.clone(), custom_providers.clone(), config.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_6) = each_5.next(world).await? {
            let entry = thing_6;
            ctx = world
                .call(
                    &positive_int,
                    "__call__",
                    Args::new([world
                        .call(&entry, "get", Args::new([text("context_length")]))
                        .await?]),
                )
                .await?;
            if !ctx.is_none() {
                return Ok(ctx.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_providers:get_custom_provider_context_length.<locals>._positive_int`
fn get_custom_provider_context_length_positive_int(
    mut locals: Locals,
) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut ctx = Val::None;
        let mut done_1 = block(async {
            ctx = call(world, "builtins:int", Args::new([raw.clone()])).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(world, &ctx, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                ctx.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.config_providers:get_custom_provider_model_capability`
fn get_custom_provider_model_capability(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        let base_url = locals.take("base_url");
        let capability = locals.take("capability");
        let mut custom_providers = locals.take("custom_providers");
        let mut config = locals.take("config");
        let get_compatible_custom_providers = world
            .look_up("hermes_cli.config:get_compatible_custom_providers")
            .await?;
        let load_config_readonly = world
            .look_up("hermes_cli.config:load_config_readonly")
            .await?;
        if !world.is_true(&model).await?
            || !world.is_true(&base_url).await?
            || !world.is_true(&capability).await?
        {
            return Ok(Val::None);
        }
        if custom_providers.is_none() {
            let mut done_1 = block(async {
                if config.is_none() {
                    config = world
                        .call(&load_config_readonly, "__call__", Args::default())
                        .await?;
                }
                custom_providers = world
                    .call(
                        &get_compatible_custom_providers,
                        "__call__",
                        Args::new([config.clone()]),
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
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
        }
        let mut each_3 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.config_providers:_route_model_cfgs",
                Args::new([
                    model.clone(),
                    base_url.clone(),
                    custom_providers.clone(),
                    config.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_4) = each_3.next(world).await? {
            let model_cfg = thing_4;
            let value = world
                .call(&model_cfg, "get", Args::new([capability.clone()]))
                .await?;
            if world
                .is_instance(&value, &world.name("builtins:bool")?)
                .await?
            {
                return Ok(value.clone());
            }
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.config_providers:is_provider_enabled`
fn is_provider_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_cfg = locals.take("provider_cfg");
        if !(world
            .is_instance(&provider_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        let flag = world
            .call(
                &provider_cfg,
                "get",
                Args::new([text("enabled"), Val::Bool(true)]),
            )
            .await?;
        if world
            .is_instance(&flag, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(flag.clone());
        }
        if world
            .is_instance(&flag, &world.name("builtins:str")?)
            .await?
        {
            return Ok(Val::Bool(
                !contains(
                    world,
                    &world
                        .look_up("hermes_cli.config_providers:_FALSE_WORDS")
                        .await?,
                    &world
                        .call(
                            &world.call(&flag, "strip", Args::default()).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                )
                .await?,
            ));
        }
        call(world, "builtins:bool", Args::new([flag.clone()])).await
    })
}

/// `hermes_cli.config_providers:_matches_declaration`
fn matches_declaration(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let entry = locals.take("entry");
        let fields = locals.take("fields");
        let expand_env_vars = world.look_up("hermes_cli.config:_expand_env_vars").await?;
        Ok(Val::Bool({
            let mut found_1 = true;
            let mut each_3 = Each::of(world, &fields).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let k = thing_4;
                if !(equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_5 = world
                                        .call(
                                            &expand_env_vars,
                                            "__call__",
                                            Args::new([world
                                                .call(&source, "get", Args::new([k.clone()]))
                                                .await?]),
                                        )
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
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_6 =
                                        world.call(&entry, "get", Args::new([k.clone()])).await?;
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
                .await?)
                {
                    found_1 = false;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `hermes_cli.config_providers:provider_declaration_source`
fn provider_declaration_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        let config = world.look_up("hermes_cli.config").await?;
        let managed_scope = world.look_up("hermes_cli.managed_scope").await?;
        let user_config_ignored = world
            .look_up("hermes_cli.config_backend:user_config_ignored")
            .await?;
        let configstore = world.look_up("hermes_cli.config_store:ConfigStore").await?;
        if !world
            .call(&config, "_worker_config_snapshot", Args::default())
            .await?
            .is_none()
        {
            return Ok(Val::None);
        }
        let user = if world
            .is_true(
                &world
                    .call(&user_config_ignored, "__call__", Args::default())
                    .await?,
            )
            .await?
        {
            NewDict::default().done()
        } else {
            world
                .call(
                    &world.call(&configstore, "active", Args::default()).await?,
                    "read",
                    Args::new([text("raw")])
                        .with("on_error", text("raise"))
                        .with("backup", Val::Bool(false)),
                )
                .await?
        };
        let raw = world
            .call(
                &managed_scope,
                "apply_managed_overlay",
                Args::new([user.clone()])
                    .with("strict", Val::Bool(true))
                    .with("expand", Val::Bool(false)),
            )
            .await?;
        let fields = Val::tuple([text("provider_key"), text("name"), text("base_url")]);
        let matches = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.config_providers:get_compatible_custom_providers",
                    Args::new([raw.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let source = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.config_providers:_matches_declaration",
                            Args::new([source.clone(), entry.clone(), fields.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(source.clone());
            }
            all_1
        });
        Ok(
            if equal(
                world,
                &call(world, "builtins:len", Args::new([matches.clone()])).await?,
                &Val::Int(1),
            )
            .await?
            {
                item(world, &matches, &Val::Int(0)).await?
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.config_providers:provider_declaration_current`
fn provider_declaration_current(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let source = locals.take("source");
        let entry = locals.take("entry");
        let inline = locals.take("inline");
        let binding_current = locals.take("binding_current");
        let env_ref_snapshot = world.look_up("hermes_cli.config:_env_ref_snapshot").await?;
        let env_snapshot_current = world
            .look_up("hermes_cli.config_env_refs:env_snapshot_current")
            .await?;
        let fields = list(vec![
            text("name"),
            text("base_url"),
            text("api_key"),
            text("key_cmd"),
        ]);
        if !world.is_true(&inline).await? {
            world
                .call(&fields, "append", Args::new([text("key_env")]))
                .await?;
        }
        let refs = world
            .call(
                &env_ref_snapshot,
                "__call__",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    let mut each_2 = Each::of(world, &fields).await?;
                    while let Some(thing_3) = each_2.next(world).await? {
                        let k = thing_3;
                        all_1.push(world.call(&source, "get", Args::new([k.clone()])).await?);
                    }
                    all_1
                })]),
            )
            .await?;
        if !({
            let mut found_4 = true;
            let mut each_6 =
                Each::of(world, &world.call(&refs, "items", Args::default()).await?).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let name = part_8;
                let value = part_9;
                if !(world.is_true(&value).await?
                    && world
                        .is_true(
                            &world
                                .call(
                                    &binding_current,
                                    "__call__",
                                    Args::new([name.clone(), value.clone()]),
                                )
                                .await?,
                        )
                        .await?)
                {
                    found_4 = false;
                    break 'search_5;
                }
            }
            found_4
        }) {
            return Ok(Val::Bool(false));
        }
        Ok({
            let first_10 = call(
                world,
                "hermes_cli.config_providers:_matches_declaration",
                Args::new([source.clone(), entry.clone(), fields.clone()]),
            )
            .await?;
            if world.is_true(&first_10).await? {
                world
                    .call(&env_snapshot_current, "__call__", Args::new([refs.clone()]))
                    .await?
            } else {
                first_10
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.config_providers:_canonical_api_mode",
        canonical_api_mode
    ),
    code!(
        "hermes_cli.config_providers:stringify_provider_map",
        stringify_provider_map
    ),
    code!(
        "hermes_cli.config_providers:find_provider_entry",
        find_provider_entry
    ),
    code!(
        "hermes_cli.config_providers:_pick_provider_base_url",
        pick_provider_base_url
    ),
    code!(
        "hermes_cli.config_providers:_normalize_provider_models",
        normalize_provider_models
    ),
    code!(
        "hermes_cli.config_providers:_normalize_custom_provider_entry",
        normalize_custom_provider_entry
    ),
    code!(
        "hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>._stripped",
        normalize_custom_provider_entry_stripped
    ),
    code!(
        "hermes_cli.config_providers:_normalize_custom_provider_entry.<locals>._put",
        normalize_custom_provider_entry_put
    ),
    code!(
        "hermes_cli.config_providers:_custom_provider_entry_to_provider_config",
        custom_provider_entry_to_provider_config
    ),
    code!(
        "hermes_cli.config_providers:providers_dict_to_custom_providers",
        providers_dict_to_custom_providers
    ),
    code!(
        "hermes_cli.config_providers:get_compatible_custom_providers",
        get_compatible_custom_providers
    ),
    code!(
        "hermes_cli.config_providers:get_compatible_custom_providers.<locals>._norm",
        get_compatible_custom_providers_norm
    ),
    code!(
        "hermes_cli.config_providers:_entries_for_route",
        entries_for_route
    ),
    code!(
        "hermes_cli.config_providers:get_custom_provider_api_mode",
        get_custom_provider_api_mode
    ),
    code!(
        "hermes_cli.config_providers:_route_model_cfg",
        route_model_cfg
    ),
    code!(
        "hermes_cli.config_providers:_route_model_cfgs",
        route_model_cfgs
    ),
    code!(
        "hermes_cli.config_providers:_coerce_ssl_verify",
        coerce_ssl_verify
    ),
    code!(
        "hermes_cli.config_providers:get_custom_provider_tls_settings",
        get_custom_provider_tls_settings
    ),
    code!(
        "hermes_cli.config_providers:apply_custom_provider_tls_to_client_kwargs",
        apply_custom_provider_tls_to_client_kwargs
    ),
    code!(
        "hermes_cli.config_providers:normalize_extra_headers",
        normalize_extra_headers
    ),
    code!(
        "hermes_cli.config_providers:_named_route_entry",
        named_route_entry
    ),
    code!(
        "hermes_cli.config_providers:get_custom_provider_extra_headers",
        get_custom_provider_extra_headers
    ),
    code!(
        "hermes_cli.config_providers:apply_custom_provider_extra_headers_to_client_kwargs",
        apply_custom_provider_extra_headers_to_client_kwargs
    ),
    code!(
        "hermes_cli.config_providers:get_custom_provider_session_affinity_header",
        get_custom_provider_session_affinity_header
    ),
    code!(
        "hermes_cli.config_providers:get_custom_provider_context_length",
        get_custom_provider_context_length
    ),
    code!(
        "hermes_cli.config_providers:get_custom_provider_context_length.<locals>._positive_int",
        get_custom_provider_context_length_positive_int
    ),
    code!(
        "hermes_cli.config_providers:get_custom_provider_model_capability",
        get_custom_provider_model_capability
    ),
    code!(
        "hermes_cli.config_providers:is_provider_enabled",
        is_provider_enabled
    ),
    code!(
        "hermes_cli.config_providers:_matches_declaration",
        matches_declaration
    ),
    code!(
        "hermes_cli.config_providers:provider_declaration_source",
        provider_declaration_source
    ),
    code!(
        "hermes_cli.config_providers:provider_declaration_current",
        provider_declaration_current
    ),
];
