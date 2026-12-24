//! `hermes_cli.fallback_config` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.fallback_config:_normalized_base_url`
fn normalized_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        Ok(
            if world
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
            },
        )
    })
}

/// `hermes_cli.fallback_config:_normalize_provider_id`
fn normalize_provider_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mut normalize_provider = Val::None;
        let mut done_1 = block(async {
            normalize_provider = world
                .look_up("hermes_cli.providers:normalize_provider")
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("hermes_cli.fallback_config:logger").await?, "warning", Args::new([text("fallback provider alias collapse degraded to lowercase: could not import hermes_cli.providers.normalize_provider")]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(world.call(&value, "lower", Args::default()).await?));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .call(&normalize_provider, "__call__", Args::new([value.clone()]))
            .await
    })
}

/// `hermes_cli.fallback_config:pre_agent_fallback_notice`
fn pre_agent_fallback_notice(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let primary_provider = locals.take("primary_provider");
        let primary_model = locals.take("primary_model");
        let fallback_provider = locals.take("fallback_provider");
        let fallback_model = locals.take("fallback_model");
        let primary_desc = {
            let first_1 = world
                .call(
                    &text("/"),
                    "join",
                    Args::new([list({
                        let mut all_2 = Vec::new();
                        let mut each_3 = Each::of(
                            world,
                            &Val::tuple([primary_provider.clone(), primary_model.clone()]),
                        )
                        .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let p = thing_4;
                            if !world.is_true(&p).await? {
                                continue;
                            }
                            all_2.push(
                                world
                                    .call(
                                        &call(world, "builtins:str", Args::new([p.clone()]))
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                            );
                        }
                        all_2
                    })]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("primary")
            }
        };
        let fallback_desc = {
            let first_5 = world
                .call(
                    &text("/"),
                    "join",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(
                            world,
                            &Val::tuple([fallback_provider.clone(), fallback_model.clone()]),
                        )
                        .await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let p = thing_8;
                            if !world.is_true(&p).await? {
                                continue;
                            }
                            all_6.push(
                                world
                                    .call(
                                        &call(world, "builtins:str", Args::new([p.clone()]))
                                            .await?,
                                        "strip",
                                        Args::default(),
                                    )
                                    .await?,
                            );
                        }
                        all_6
                    })]),
                )
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                text("fallback")
            }
        };
        Ok({
            let mut shown_9 = String::new();
            shown_9.push_str("⚠️ Provider fallback: ");
            shown_9 += &shown(world, &primary_desc, ' ', "").await?;
            shown_9.push_str(" unavailable; using ");
            shown_9 += &shown(world, &fallback_desc, ' ', "").await?;
            shown_9.push_str(" for this response.");
            Val::from(shown_9)
        })
    })
}

/// `hermes_cli.fallback_config:_is_blank`
fn is_blank(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        Ok({
            let first_3 = Val::Bool(entry.is_none());
            if world.is_true(&first_3).await? {
                first_3
            } else {
                {
                    let first_2 =
                        Val::Bool(equal(world, &entry, &NewDict::default().done()).await?);
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        {
                            let first_1 = Val::Bool(
                                world
                                    .is_instance(&entry, &world.name("builtins:str")?)
                                    .await?,
                            );
                            if world.is_true(&first_1).await? {
                                Val::Bool(
                                    !(world
                                        .is_true(
                                            &world.call(&entry, "strip", Args::default()).await?,
                                        )
                                        .await?),
                                )
                            } else {
                                first_1
                            }
                        }
                    }
                }
            }
        })
    })
}

/// `hermes_cli.fallback_config:_fallback_candidates`
fn fallback_candidates(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let raw = locals.take("raw");
        if !(world
            .is_instance(&raw, &world.name("builtins:list")?)
            .await?)
        {
            return Ok(
                if world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.fallback_config:_is_blank",
                            Args::new([raw.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    list(vec![])
                } else {
                    list(vec![Val::tuple([key.clone(), raw.clone()])])
                },
            );
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(world, "builtins:enumerate", Args::new([raw.clone()])).await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let index = part_4;
                let entry = part_5;
                if !(!(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.fallback_config:_is_blank",
                            Args::new([entry.clone()]),
                        )
                        .await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_1.push(Val::tuple([
                    {
                        let mut shown_6 = String::new();
                        shown_6 += &shown(world, &key, ' ', "").await?;
                        shown_6.push_str("[");
                        shown_6 += &shown(world, &index, ' ', "").await?;
                        shown_6.push_str("]");
                        Val::from(shown_6)
                    },
                    entry.clone(),
                ]));
            }
            all_1
        }))
    })
}

/// `hermes_cli.fallback_config:_dropped_description`
fn dropped_description(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let where_ = locals.take("where");
        let entry = locals.take("entry");
        if !(world
            .is_instance(&entry, &world.name("builtins:dict")?)
            .await?)
        {
            let kind = if world
                .is_instance(&entry, &world.name("builtins:str")?)
                .await?
            {
                text("a string")
            } else {
                {
                    let mut shown_1 = String::new();
                    shown_1.push_str("a ");
                    shown_1 += &shown(
                        world,
                        &world
                            .get(
                                &call(world, "builtins:type", Args::new([entry.clone()])).await?,
                                "__name__",
                            )
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_1)
                }
            };
            return Ok({
                let mut shown_2 = String::new();
                shown_2 += &shown(world, &where_, ' ', "").await?;
                shown_2.push_str(": ");
                shown_2 += &shown(world, &kind, ' ', "").await?;
                shown_2.push_str(", not a {provider, model} mapping");
                Val::from(shown_2)
            });
        }
        let missing = list({
            let mut all_3 = Vec::new();
            let mut each_4 =
                Each::of(world, &Val::tuple([text("provider"), text("model")])).await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let key = thing_5;
                if !(!(world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_6 = world
                                            .call(&entry, "get", Args::new([key.clone()]))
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
                    .await?))
                {
                    continue;
                }
                all_3.push(key.clone());
            }
            all_3
        });
        if !world.is_true(&missing).await? {
            return Ok(Val::None);
        }
        Ok({
            let mut shown_7 = String::new();
            shown_7 += &shown(world, &where_, ' ', "").await?;
            shown_7.push_str(": missing ");
            shown_7 += &shown(
                world,
                &world
                    .call(
                        &text(" and "),
                        "join",
                        Args::new([list({
                            let mut all_8 = Vec::new();
                            let mut each_9 = Each::of(world, &missing).await?;
                            while let Some(thing_10) = each_9.next(world).await? {
                                let key = thing_10;
                                all_8.push(
                                    call(world, "builtins:repr", Args::new([key.clone()])).await?,
                                );
                            }
                            all_8
                        })]),
                    )
                    .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_7)
        })
    })
}

/// `hermes_cli.fallback_config:_warn_dropped_once`
fn warn_dropped_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dropped = locals.take("dropped");
        let hermes_home_key = world.look_up("hermes_constants:hermes_home_key").await?;
        let fingerprint = world
            .call(
                &call(
                    world,
                    "hashlib:sha256",
                    Args::new([world
                        .call(
                            &world
                                .call(
                                    &text("\n"),
                                    "join",
                                    Args::new([list({
                                        let mut all_1 = Vec::new();
                                        all_1.push(
                                            world
                                                .call(&hermes_home_key, "__call__", Args::default())
                                                .await?,
                                        );
                                        all_1.extend(world.items(&dropped).await?);
                                        all_1
                                    })]),
                                )
                                .await?,
                            "encode",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?,
                "hexdigest",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world
                .look_up("hermes_cli.fallback_config:_WARNED_DROPPED_FINGERPRINTS")
                .await?,
            &fingerprint,
        )
        .await?
        {
            return Ok(Val::None);
        }
        world
            .call(
                &world
                    .look_up("hermes_cli.fallback_config:_WARNED_DROPPED_FINGERPRINTS")
                    .await?,
                "add",
                Args::new([fingerprint.clone()]),
            )
            .await?;
        let noun = if equal(
            world,
            &call(world, "builtins:len", Args::new([dropped.clone()])).await?,
            &Val::Int(1),
        )
        .await?
        {
            text("entry")
        } else {
            text("entries")
        };
        world.call(&world.look_up("hermes_cli.fallback_config:logger").await?, "warning", Args::new([text("Ignoring %d unusable fallback %s declared in config: %s. Each entry must be a mapping with non-empty 'provider' and 'model' keys; a string entry must be a {provider, model} mapping."), call(world, "builtins:len", Args::new([dropped.clone()])).await?, noun.clone(), world.call(&text("; "), "join", Args::new([dropped.clone()])).await?])).await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.fallback_config:_iter_fallback_entries`
fn iter_fallback_entries(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        let raw = locals.take("raw");
        let entries = list(vec![]);
        let dropped = list(vec![]);
        let mut description = Val::None;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.fallback_config:_fallback_candidates",
                Args::new([key.clone(), raw.clone()]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let where_ = part_3;
            let entry = part_4;
            if !{
                description = call(
                    world,
                    "hermes_cli.fallback_config:_dropped_description",
                    Args::new([where_.clone(), entry.clone()]),
                )
                .await?;
                description.clone()
            }
            .is_none()
            {
                world
                    .call(&dropped, "append", Args::new([description.clone()]))
                    .await?;
                continue;
            }
            let provider = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_5 = world
                                .call(&entry, "get", Args::new([text("provider")]))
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
                .await?;
            let model = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 = world
                                .call(&entry, "get", Args::new([text("model")]))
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
                .await?;
            let normalized = {
                let new_7 = NewDict::default();
                new_7.all(&entry, world).await?;
                new_7.put(text("provider"), provider.clone());
                new_7.put(text("model"), model.clone());
                new_7.done()
            };
            let base_url = call(
                world,
                "hermes_cli.fallback_config:_normalized_base_url",
                Args::new([world
                    .call(&entry, "get", Args::new([text("base_url")]))
                    .await?]),
            )
            .await?;
            if world.is_true(&base_url).await? {
                put_item(world, &normalized, &text("base_url"), base_url.clone()).await?;
            }
            world
                .call(&entries, "append", Args::new([normalized.clone()]))
                .await?;
        }
        if world.is_true(&dropped).await? {
            call(
                world,
                "hermes_cli.fallback_config:_warn_dropped_once",
                Args::new([dropped.clone()]),
            )
            .await?;
        }
        Ok(entries.clone())
    })
}

/// `hermes_cli.fallback_config:_entry_identity`
fn entry_identity(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.fallback_config:_normalize_provider_id",
                Args::new([world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&entry, "get", Args::new([text("provider")]))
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
            .await?,
            world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_2 = world
                                        .call(&entry, "get", Args::new([text("model")]))
                                        .await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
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
            world
                .call(
                    &call(
                        world,
                        "hermes_cli.fallback_config:_normalized_base_url",
                        Args::new([world
                            .call(&entry, "get", Args::new([text("base_url")]))
                            .await?]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        ]))
    })
}

/// `hermes_cli.fallback_config:get_fallback_chain`
fn get_fallback_chain(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut config = locals.take("config");
        config = {
            let first_1 = config.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let chain = list(vec![]);
        let seen = call(world, "builtins:set", Args::default()).await?;
        let mut entry = Val::None;
        let mut identity = Val::None;
        let mut each_2 = Each::of(
            world,
            &Val::tuple([text("fallback_providers"), text("fallback_model")]),
        )
        .await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let key = thing_3;
            let mut each_4 = Each::of(
                world,
                &call(
                    world,
                    "hermes_cli.fallback_config:_iter_fallback_entries",
                    Args::new([
                        key.clone(),
                        world.call(&config, "get", Args::new([key.clone()])).await?,
                    ]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                entry = thing_5;
                identity = call(
                    world,
                    "hermes_cli.fallback_config:_entry_identity",
                    Args::new([entry.clone()]),
                )
                .await?;
                if !contains(world, &seen, &identity).await? {
                    world
                        .call(&seen, "add", Args::new([identity.clone()]))
                        .await?;
                    world
                        .call(&chain, "append", Args::new([entry.clone()]))
                        .await?;
                }
            }
        }
        Ok(chain.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.fallback_config:_normalized_base_url",
        normalized_base_url
    ),
    code!(
        "hermes_cli.fallback_config:_normalize_provider_id",
        normalize_provider_id
    ),
    code!(
        "hermes_cli.fallback_config:pre_agent_fallback_notice",
        pre_agent_fallback_notice
    ),
    code!("hermes_cli.fallback_config:_is_blank", is_blank),
    code!(
        "hermes_cli.fallback_config:_fallback_candidates",
        fallback_candidates
    ),
    code!(
        "hermes_cli.fallback_config:_dropped_description",
        dropped_description
    ),
    code!(
        "hermes_cli.fallback_config:_warn_dropped_once",
        warn_dropped_once
    ),
    code!(
        "hermes_cli.fallback_config:_iter_fallback_entries",
        iter_fallback_entries
    ),
    code!("hermes_cli.fallback_config:_entry_identity", entry_identity),
    code!(
        "hermes_cli.fallback_config:get_fallback_chain",
        get_fallback_chain
    ),
];
