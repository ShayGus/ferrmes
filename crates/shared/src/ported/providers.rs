//! `hermes_cli.providers` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.providers:_overlay_profiles`
fn overlay_profiles(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let list_providers = world.look_up("providers:list_providers").await?;
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(&list_providers, "__call__", Args::default())
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let prof = thing_3;
                if !(world
                    .is_true(&world.get(&prof, "provider_overlay").await?)
                    .await?)
                {
                    continue;
                }
                all_1.push(prof.clone());
            }
            all_1
        }))
    })
}

/// `hermes_cli.providers:_overlay_profile`
fn overlay_profile(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let profiles = locals.take("profiles");
        if !world.is_true(&name).await? {
            return Ok(Val::None);
        }
        Ok({
            let mut found_1 = None;
            let mut each_3 = Each::of(
                world,
                &if profiles.is_none() {
                    call(
                        world,
                        "hermes_cli.providers:_overlay_profiles",
                        Args::default(),
                    )
                    .await?
                } else {
                    profiles.clone()
                },
            )
            .await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let prof = thing_4;
                if !(contains(
                    world,
                    &Val::tuple({
                        let mut all_5 = Vec::new();
                        all_5.push(world.get(&prof, "name").await?);
                        all_5.push(world.get(&prof, "models_dev_id").await?);
                        all_5.extend(
                            world
                                .items(&world.get(&prof, "overlay_aliases").await?)
                                .await?,
                        );
                        all_5
                    }),
                    &name,
                )
                .await?)
                {
                    continue;
                }
                found_1 = Some(prof.clone());
                break 'search_2;
            }
            match found_1 {
                Some(found_1) => found_1,
                None => Val::None,
            }
        })
    })
}

/// `hermes_cli.providers:_profile_overlay_key`
fn profile_overlay_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let prof = locals.take("prof");
        Ok({
            let first_1 = world.get(&prof, "models_dev_id").await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.get(&prof, "name").await?
            }
        })
    })
}

/// `hermes_cli.providers:hermes_overlays`
fn hermes_overlays(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let merged = call(
            world,
            "builtins:dict",
            Args::new([world
                .look_up("hermes_cli.providers:HERMES_OVERLAYS")
                .await?]),
        )
        .await?;
        let mut each_1 = Each::of(
            world,
            &call(
                world,
                "hermes_cli.providers:_overlay_profiles",
                Args::default(),
            )
            .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let prof = thing_2;
            world
                .call(
                    &merged,
                    "setdefault",
                    Args::new([
                        call(
                            world,
                            "hermes_cli.providers:_profile_overlay_key",
                            Args::new([prof.clone()]),
                        )
                        .await?,
                        call(
                            world,
                            "hermes_cli.providers:HermesOverlay",
                            Args::default()
                                .all_named(&world.get(&prof, "provider_overlay").await?, world)
                                .await?,
                        )
                        .await?,
                    ]),
                )
                .await?;
        }
        Ok(merged.clone())
    })
}

/// `hermes_cli.providers:_is_static_canonical`
fn is_static_canonical(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let key = locals.take("key");
        if !(world
            .is_true(
                &world
                    .look_up("hermes_cli.providers:_STATIC_CANONICAL_IDS")
                    .await?,
            )
            .await?)
        {
            let mut builtin_provider_ids = Val::None;
            let mut done_1 = block(async {
                builtin_provider_ids = world
                    .look_up("hermes_cli.auth:BUILTIN_PROVIDER_IDS")
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_2) = &done_1 {
                let error_2 = error_2.clone();
                if takes(world, &error_2, &world.name("builtins:ImportError")?).await? {
                    done_1 = block(async {
                        return Ok(Flow::Return(Val::Bool(
                            (contains(
                                world,
                                &world
                                    .look_up("hermes_cli.providers:HERMES_OVERLAYS")
                                    .await?,
                                &key,
                            )
                            .await?)
                                || (contains(
                                    world,
                                    &world.look_up("hermes_cli.providers:_ALIAS_GROUPS").await?,
                                    &key,
                                )
                                .await?),
                        )));
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Return(value) => return Ok(value),
                Flow::Next | Flow::Break | Flow::Continue => {}
            }
            put_global(
                world,
                "hermes_cli.providers",
                "_STATIC_CANONICAL_IDS",
                op(
                    world,
                    Op::Or,
                    &op(
                        world,
                        Op::Or,
                        &builtin_provider_ids,
                        &call(
                            world,
                            "builtins:frozenset",
                            Args::new([world
                                .look_up("hermes_cli.providers:_ALIAS_GROUPS")
                                .await?]),
                        )
                        .await?,
                    )
                    .await?,
                    &call(
                        world,
                        "builtins:frozenset",
                        Args::new([world
                            .look_up("hermes_cli.providers:HERMES_OVERLAYS")
                            .await?]),
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
        }
        Ok(Val::Bool(
            contains(
                world,
                &world
                    .look_up("hermes_cli.providers:_STATIC_CANONICAL_IDS")
                    .await?,
                &key,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.providers:normalize_provider`
fn normalize_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let overlay_profiles = locals.take("overlay_profiles");
        let key = world
            .call(
                &world.call(&name, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        if contains(
            world,
            &world.look_up("hermes_cli.providers:ALIASES").await?,
            &key,
        )
        .await?
        {
            return item(
                world,
                &world.look_up("hermes_cli.providers:ALIASES").await?,
                &key,
            )
            .await;
        }
        let prof = if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.providers:_is_static_canonical",
                    Args::new([key.clone()]),
                )
                .await?,
            )
            .await?
        {
            Val::None
        } else {
            call(
                world,
                "hermes_cli.providers:_overlay_profile",
                Args::new([key.clone(), overlay_profiles.clone()]),
            )
            .await?
        };
        Ok(if !prof.is_none() {
            call(
                world,
                "hermes_cli.providers:_profile_overlay_key",
                Args::new([prof.clone()]),
            )
            .await?
        } else {
            key.clone()
        })
    })
}

/// `hermes_cli.providers:normalize_host_provider`
fn normalize_host_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let key = world
            .call(
                &world.call(&name, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(
            if contains(
                world,
                &world
                    .look_up("hermes_cli.providers:_HOST_IDENTITY_ALIAS_EXCEPTIONS")
                    .await?,
                &key,
            )
            .await?
            {
                key.clone()
            } else {
                call(
                    world,
                    "hermes_cli.providers:normalize_provider",
                    Args::new([key.clone()]),
                )
                .await?
            },
        )
    })
}

/// `hermes_cli.providers:overlay_profile_id`
fn overlay_profile_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canonical = locals.take("canonical");
        let key = world
            .call(
                &world.call(&canonical, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        let prof = if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.providers:_is_static_canonical",
                    Args::new([key.clone()]),
                )
                .await?,
            )
            .await?
        {
            Val::None
        } else {
            call(
                world,
                "hermes_cli.providers:_overlay_profile",
                Args::new([key.clone()]),
            )
            .await?
        };
        Ok(if !prof.is_none() {
            world.get(&prof, "name").await?
        } else {
            canonical.clone()
        })
    })
}

/// `hermes_cli.providers:_get_overlay`
fn get_overlay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canonical = locals.take("canonical");
        if contains(
            world,
            &world
                .look_up("hermes_cli.providers:HERMES_OVERLAYS")
                .await?,
            &canonical,
        )
        .await?
        {
            return Ok(Val::tuple([
                item(
                    world,
                    &world
                        .look_up("hermes_cli.providers:HERMES_OVERLAYS")
                        .await?,
                    &canonical,
                )
                .await?,
                world
                    .call(
                        &world
                            .look_up("hermes_cli.providers:_LABEL_OVERRIDES")
                            .await?,
                        "get",
                        Args::new([canonical.clone(), canonical.clone()]),
                    )
                    .await?,
            ]));
        }
        let prof = call(
            world,
            "hermes_cli.providers:_overlay_profile",
            Args::new([canonical.clone()]),
        )
        .await?;
        if prof.is_none()
            || (!equal(
                world,
                &call(
                    world,
                    "hermes_cli.providers:_profile_overlay_key",
                    Args::new([prof.clone()]),
                )
                .await?,
                &canonical,
            )
            .await?)
        {
            return Ok(Val::tuple([Val::None, canonical.clone()]));
        }
        Ok(Val::tuple([
            call(
                world,
                "hermes_cli.providers:HermesOverlay",
                Args::default()
                    .all_named(&world.get(&prof, "provider_overlay").await?, world)
                    .await?,
            )
            .await?,
            world
                .call(
                    &world
                        .look_up("hermes_cli.providers:_LABEL_OVERRIDES")
                        .await?,
                    "get",
                    Args::new([canonical.clone(), {
                        let first_1 = world.get(&prof, "display_name").await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            canonical.clone()
                        }
                    }]),
                )
                .await?,
        ]))
    })
}

/// `hermes_cli.providers:is_actual_route`
fn is_actual_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        Ok(Val::Bool(
            (equal(
                world,
                &call(
                    world,
                    "hermes_cli.providers:normalize_provider",
                    Args::new([{
                        let first_1 = provider.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                &text("actual"),
            )
            .await?)
                || (equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.providers:base_url_hostname",
                        Args::new([base_url.clone()]),
                    )
                    .await?,
                    &text("api.actual.inc"),
                )
                .await?),
        ))
    })
}

/// `hermes_cli.providers:_models_dev_info`
fn models_dev_info(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canonical = locals.take("canonical");
        let allow_network = locals.take("allow_network");
        let mut done_1 = block(async {
            let mdev_provider = world.look_up("agent.models_dev:get_provider_info").await?;
            return Ok(Flow::Return(if world.is_true(&allow_network).await? {
                world
                    .call(&mdev_provider, "__call__", Args::new([canonical.clone()]))
                    .await?
            } else {
                world
                    .call(
                        &mdev_provider,
                        "__call__",
                        Args::new([canonical.clone()]).with("allow_network", Val::Bool(false)),
                    )
                    .await?
            }));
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
        Ok(Val::None)
    })
}

/// `hermes_cli.providers:_overlay_pdef`
fn overlay_pdef(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canonical = locals.take("canonical");
        let ov = locals.take("ov");
        let name = locals.take("name");
        let env_vars = locals.take("env_vars");
        let base_url = locals.take("base_url");
        let doc = locals.take("doc");
        let source = locals.take("source");
        call(
            world,
            "hermes_cli.providers:ProviderDef",
            Args::default()
                .with("id", canonical.clone())
                .with("name", name.clone())
                .with("transport", world.get(&ov, "transport").await?)
                .with("api_key_env_vars", env_vars.clone())
                .with("base_url", base_url.clone())
                .with(
                    "base_url_env_var",
                    world.get(&ov, "base_url_env_var").await?,
                )
                .with("is_aggregator", world.get(&ov, "is_aggregator").await?)
                .with("auth_type", world.get(&ov, "auth_type").await?)
                .with("doc", doc.clone())
                .with("source", source.clone()),
        )
        .await
    })
}

/// `hermes_cli.providers:_plugin_alias_owner`
fn plugin_alias_owner(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let canonical = locals.take("canonical");
        if !world.is_true(&canonical).await?
            || world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.providers:_is_static_canonical",
                        Args::new([canonical.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(canonical.clone());
        }
        let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
        let list_providers = world.look_up("providers:list_providers").await?;
        let profiles = world
            .call(&list_providers, "__call__", Args::default())
            .await?;
        if {
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &profiles).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let prof = thing_4;
                if equal(world, &world.get(&prof, "name").await?, &canonical).await? {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        } || !({
            let mut found_5 = false;
            let mut each_7 = Each::of(world, &profiles).await?;
            'search_6: while let Some(thing_8) = each_7.next(world).await? {
                let prof = thing_8;
                if contains(world, &world.get(&prof, "aliases").await?, &canonical).await? {
                    found_5 = true;
                    break 'search_6;
                }
            }
            found_5
        }) {
            return Ok(canonical.clone());
        }
        let owner = world
            .call(
                &get_provider_profile,
                "__call__",
                Args::new([canonical.clone()]),
            )
            .await?;
        if owner.is_none()
            || (!contains(world, &world.get(&owner, "aliases").await?, &canonical).await?)
            || world
                .is_true(&world.get(&owner, "provider_overlay").await?)
                .await?
        {
            return Ok(canonical.clone());
        }
        world.get(&owner, "name").await
    })
}

/// `hermes_cli.providers:get_provider`
fn get_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let allow_network = locals.take("allow_network");
        let canonical = call(
            world,
            "hermes_cli.providers:_plugin_alias_owner",
            Args::new([call(
                world,
                "hermes_cli.providers:normalize_provider",
                Args::new([name.clone()]),
            )
            .await?]),
        )
        .await?;
        let provider_left_core = world
            .look_up("hermes_cli.left_core_migration:provider_left_core")
            .await?;
        if world
            .is_true(
                &world
                    .call(
                        &provider_left_core,
                        "__call__",
                        Args::new([canonical.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(Val::None);
        }
        let mdev_info = call(
            world,
            "hermes_cli.providers:_models_dev_info",
            Args::new([canonical.clone(), allow_network.clone()]),
        )
        .await?;
        let [part_1, part_2] = unpack(
            world,
            &call(
                world,
                "hermes_cli.providers:_get_overlay",
                Args::new([canonical.clone()]),
            )
            .await?,
        )
        .await?;
        let overlay = part_1;
        let overlay_label = part_2;
        if !mdev_info.is_none() {
            let mut ov = {
                let first_3 = overlay.clone();
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    call(world, "hermes_cli.providers:HermesOverlay", Args::default()).await?
                }
            };
            let mut env_vars = call(
                world,
                "builtins:list",
                Args::new([world.get(&mdev_info, "env").await?]),
            )
            .await?;
            let profile = call(
                world,
                "hermes_cli.providers:_plugin_profile_pdef",
                Args::new([canonical.clone()]),
            )
            .await?;
            if !profile.is_none()
                && (equal(world, &world.get(&profile, "id").await?, &canonical).await?)
            {
                env_vars = change(
                    world,
                    Op::Add,
                    &env_vars,
                    &list({
                        let mut all_4 = Vec::new();
                        let mut each_5 =
                            Each::of(world, &world.get(&profile, "api_key_env_vars").await?)
                                .await?;
                        while let Some(thing_6) = each_5.next(world).await? {
                            let ev_2 = thing_6;
                            if !(!contains(world, &env_vars, &ev_2).await?) {
                                continue;
                            }
                            all_4.push(ev_2.clone());
                        }
                        all_4
                    }),
                )
                .await?;
                if !(world
                    .is_true(&world.get(&ov, "base_url_env_var").await?)
                    .await?)
                {
                    ov = call(
                        world,
                        "hermes_cli.providers:replace",
                        Args::new([ov.clone()]).with(
                            "base_url_env_var",
                            world.get(&profile, "base_url_env_var").await?,
                        ),
                    )
                    .await?;
                }
            }
            let mut each_7 = Each::of(world, &world.get(&ov, "extra_env_vars").await?).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let ev = thing_8;
                if !contains(world, &env_vars, &ev).await? {
                    world
                        .call(&env_vars, "append", Args::new([ev.clone()]))
                        .await?;
                }
            }
            return call(
                world,
                "hermes_cli.providers:_overlay_pdef",
                Args::new([
                    canonical.clone(),
                    ov.clone(),
                    world.get(&mdev_info, "name").await?,
                    call(world, "builtins:tuple", Args::new([env_vars.clone()])).await?,
                    {
                        let first_9 = world.get(&ov, "base_url_override").await?;
                        if world.is_true(&first_9).await? {
                            first_9
                        } else {
                            world.get(&mdev_info, "api").await?
                        }
                    },
                    world.get(&mdev_info, "doc").await?,
                    text("models.dev"),
                ]),
            )
            .await;
        }
        if !overlay.is_none() {
            return call(
                world,
                "hermes_cli.providers:_overlay_pdef",
                Args::new([
                    canonical.clone(),
                    overlay.clone(),
                    overlay_label.clone(),
                    world.get(&overlay, "extra_env_vars").await?,
                    world.get(&overlay, "base_url_override").await?,
                    text(""),
                    text("hermes"),
                ]),
            )
            .await;
        }
        let pdef = call(
            world,
            "hermes_cli.providers:_plugin_profile_pdef",
            Args::new([canonical.clone()]),
        )
        .await?;
        if pdef.is_none()
            || !(world.is_true(&world.get(&pdef, "base_url").await?).await?
                || ((equal(
                    world,
                    &world.get(&pdef, "auth_type").await?,
                    &text("api_key"),
                )
                .await?)
                    && world
                        .is_true(&world.get(&pdef, "api_key_env_vars").await?)
                        .await?
                    && world
                        .is_true(&world.get(&pdef, "base_url_env_var").await?)
                        .await?))
        {
            return Ok(Val::None);
        }
        Ok(pdef.clone())
    })
}

/// `hermes_cli.providers:_plugin_profile_pdef`
fn plugin_profile_pdef(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let mut prof = Val::None;
        let mut done_1 = block(async {
            let profile = world.look_up("providers:get_provider_profile").await?;
            prof = world
                .call(&profile, "__call__", Args::new([name.clone()]))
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
        if prof.is_none() {
            return Ok(Val::None);
        }
        let env_vars = call(
            world,
            "builtins:tuple",
            Args::new([{
                let first_3 = world.get(&prof, "env_vars").await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    Val::tuple([])
                }
            }]),
        )
        .await?;
        let url_vars = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &env_vars).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let v = thing_6;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &v,
                                    "endswith",
                                    Args::new([Val::tuple([text("_BASE_URL"), text("_URL")])]),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_4.push(v.clone());
                }
                all_4
            })]),
        )
        .await?;
        let key_vars = call(
            world,
            "builtins:tuple",
            Args::new([list({
                let mut all_7 = Vec::new();
                let mut each_8 = Each::of(world, &env_vars).await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let v = thing_9;
                    if !(!contains(world, &url_vars, &v).await?) {
                        continue;
                    }
                    all_7.push(v.clone());
                }
                all_7
            })]),
        )
        .await?;
        let api_mode_to_transport = {
            let new_10 = NewDict::default();
            let mut each_11 = Each::of(
                world,
                &world
                    .call(
                        &world
                            .look_up("hermes_cli.providers:TRANSPORT_TO_API_MODE")
                            .await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_12) = each_11.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_12).await?;
                let k = part_13;
                let v = part_14;
                new_10.put(v.clone(), k.clone());
            }
            new_10.done()
        };
        let mode = world
            .call(
                &{
                    let first_15 = world.get(&prof, "api_mode").await?;
                    if world.is_true(&first_15).await? {
                        first_15
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        call(
            world,
            "hermes_cli.providers:ProviderDef",
            Args::default()
                .with("id", world.get(&prof, "name").await?)
                .with("name", {
                    let first_17 = world.get(&prof, "display_name").await?;
                    if world.is_true(&first_17).await? {
                        first_17
                    } else {
                        {
                            let first_16 = world.get(&prof, "name").await?;
                            if world.is_true(&first_16).await? {
                                first_16
                            } else {
                                name.clone()
                            }
                        }
                    }
                })
                .with(
                    "transport",
                    world
                        .call(
                            &api_mode_to_transport,
                            "get",
                            Args::new([mode.clone(), {
                                let first_18 = mode.clone();
                                if world.is_true(&first_18).await? {
                                    first_18
                                } else {
                                    text("openai_chat")
                                }
                            }]),
                        )
                        .await?,
                )
                .with("api_key_env_vars", key_vars.clone())
                .with(
                    "base_url",
                    world
                        .call(
                            &{
                                let first_19 = world.get(&prof, "base_url").await?;
                                if world.is_true(&first_19).await? {
                                    first_19
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                )
                .with(
                    "base_url_env_var",
                    call(
                        world,
                        "builtins:next",
                        Args::new([
                            call(world, "builtins:iter", Args::new([url_vars.clone()])).await?,
                            text(""),
                        ]),
                    )
                    .await?,
                )
                .with("auth_type", {
                    let first_20 = world.get(&prof, "auth_type").await?;
                    if world.is_true(&first_20).await? {
                        first_20
                    } else {
                        text("api_key")
                    }
                })
                .with("source", text("plugin-profile")),
        )
        .await
    })
}

/// `hermes_cli.providers:get_label`
fn get_label(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider_id = locals.take("provider_id");
        let canonical = call(
            world,
            "hermes_cli.providers:normalize_provider",
            Args::new([provider_id.clone()]),
        )
        .await?;
        if contains(
            world,
            &world
                .look_up("hermes_cli.providers:_LABEL_OVERRIDES")
                .await?,
            &canonical,
        )
        .await?
        {
            return item(
                world,
                &world
                    .look_up("hermes_cli.providers:_LABEL_OVERRIDES")
                    .await?,
                &canonical,
            )
            .await;
        }
        let pdef = call(
            world,
            "hermes_cli.providers:get_provider",
            Args::new([canonical.clone()]),
        )
        .await?;
        Ok(if world.is_true(&pdef).await? {
            world.get(&pdef, "name").await?
        } else {
            canonical.clone()
        })
    })
}

/// `hermes_cli.providers:is_aggregator`
fn is_aggregator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let provider_norm = call(
            world,
            "hermes_cli.providers:normalize_provider",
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
        if world
            .is_true(
                &world
                    .call(&provider_norm, "startswith", Args::new([text("custom:")]))
                    .await?,
            )
            .await?
        {
            return Ok(Val::Bool(true));
        }
        let pdef = call(
            world,
            "hermes_cli.providers:get_provider",
            Args::new([provider_norm.clone()]),
        )
        .await?;
        Ok(if world.is_true(&pdef).await? {
            world.get(&pdef, "is_aggregator").await?
        } else {
            Val::Bool(false)
        })
    })
}

/// `hermes_cli.providers:is_routing_aggregator`
fn is_routing_aggregator(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let provider_norm = call(
            world,
            "hermes_cli.providers:normalize_provider",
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
        if contains(
            world,
            &world
                .look_up("hermes_cli.providers:_FLAT_NAMESPACE_RESELLERS")
                .await?,
            &provider_norm,
        )
        .await?
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.providers:is_aggregator",
            Args::new([provider_norm.clone()]),
        )
        .await
    })
}

/// `hermes_cli.providers:is_official_openai_host`
fn is_official_openai_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        call(
            world,
            "hermes_cli.providers:base_url_host_matches",
            Args::new([base_url.clone(), text("api.openai.com")]),
        )
        .await
    })
}

/// `hermes_cli.providers:host_mandated_api_mode`
fn host_mandated_api_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        if !world.is_true(&base_url).await? {
            return Ok(Val::None);
        }
        let url_lower = world
            .call(
                &world
                    .call(&base_url, "rstrip", Args::new([text("/")]))
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let hostname = call(
            world,
            "hermes_cli.providers:base_url_hostname",
            Args::new([base_url.clone()]),
        )
        .await?;
        if equal(world, &hostname, &text("api.actual.inc")).await? {
            return Ok(text("chat_completions"));
        }
        if (equal(world, &hostname, &text("api.kimi.com")).await?)
            && (contains(world, &url_lower, &text("/coding")).await?)
        {
            return Ok(text("anthropic_messages"));
        }
        if (equal(world, &hostname, &text("api.anthropic.com")).await?)
            || world
                .is_true(
                    &world
                        .call(&url_lower, "endswith", Args::new([text("/anthropic")]))
                        .await?,
                )
                .await?
        {
            return Ok(text("anthropic_messages"));
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.providers:is_official_openai_host",
                    Args::new([base_url.clone()]),
                )
                .await?,
            )
            .await?
            || (contains(
                world,
                &world
                    .look_up("hermes_cli.providers:_RESPONSES_NATIVE_HOSTS")
                    .await?,
                &hostname,
            )
            .await?)
        {
            return Ok(text("codex_responses"));
        }
        if world
            .is_true(
                &world
                    .call(
                        &hostname,
                        "startswith",
                        Args::new([text("bedrock-runtime.")]),
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.providers:base_url_host_matches",
                        Args::new([base_url.clone(), text("amazonaws.com")]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(text("bedrock_converse"));
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.providers:nous_api_mode`
fn nous_api_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let model = locals.take("model");
        if world
            .is_true(
                &world
                    .call(
                        &world
                            .call(
                                &world
                                    .call(
                                        &call(
                                            world,
                                            "builtins:str",
                                            Args::new([{
                                                let first_1 = model.clone();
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
                        "startswith",
                        Args::new([text("anthropic/")]),
                    )
                    .await?,
            )
            .await?
        {
            return Ok(
                if equal(
                    world,
                    &call(
                        world,
                        "hermes_cli.providers:_nous_anthropic_wire",
                        Args::default(),
                    )
                    .await?,
                    &text("native"),
                )
                .await?
                {
                    text("anthropic_messages")
                } else {
                    text("chat_completions")
                },
            );
        }
        Ok(text("chat_completions"))
    })
}

/// `hermes_cli.providers:_nous_anthropic_wire`
fn nous_anthropic_wire(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut value = Val::None;
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            value = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_2 = world
                                        .call(
                                            &{
                                                let first_3 = world
                                                    .call(
                                                        &world
                                                            .call(
                                                                &load_config_readonly,
                                                                "__call__",
                                                                Args::default(),
                                                            )
                                                            .await?,
                                                        "get",
                                                        Args::new([text("nous")]),
                                                    )
                                                    .await?;
                                                if world.is_true(&first_3).await? {
                                                    first_3
                                                } else {
                                                    NewDict::default().done()
                                                }
                                            },
                                            "get",
                                            Args::new([text("anthropic_wire")]),
                                        )
                                        .await?;
                                    if world.is_true(&first_2).await? {
                                        first_2
                                    } else {
                                        text("chat")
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
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("chat")));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if contains(world, &Val::tuple([text("native"), text("auto")]), &value).await? {
                value.clone()
            } else {
                text("chat")
            },
        )
    })
}

/// `hermes_cli.providers:determine_api_mode`
fn determine_api_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let model = locals.take("model");
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.providers:is_actual_route",
                    Args::new([provider.clone(), base_url.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok(text("chat_completions"));
        }
        let mandated = call(
            world,
            "hermes_cli.providers:host_mandated_api_mode",
            Args::new([base_url.clone()]),
        )
        .await?;
        if !mandated.is_none() {
            return Ok(mandated.clone());
        }
        if contains(
            world,
            &set(
                world,
                vec![text("nous"), text("nous-portal"), text("nousresearch")],
            )
            .await?,
            &world
                .call(
                    &world
                        .call(
                            &{
                                let first_1 = provider.clone();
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
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.providers:nous_api_mode",
                Args::new([model.clone()]),
            )
            .await;
        }
        let pdef = call(
            world,
            "hermes_cli.providers:get_provider",
            Args::new([provider.clone()]),
        )
        .await?;
        if !pdef.is_none() {
            if contains(
                world,
                &world
                    .look_up("hermes_cli.providers:TRANSPORT_TO_API_MODE")
                    .await?,
                &world.get(&pdef, "transport").await?,
            )
            .await?
            {
                return item(
                    world,
                    &world
                        .look_up("hermes_cli.providers:TRANSPORT_TO_API_MODE")
                        .await?,
                    &world.get(&pdef, "transport").await?,
                )
                .await;
            }
            let registered_api_modes = world
                .look_up("agent.transports:registered_api_modes")
                .await?;
            return Ok(
                if contains(
                    world,
                    &world
                        .call(&registered_api_modes, "__call__", Args::default())
                        .await?,
                    &world.get(&pdef, "transport").await?,
                )
                .await?
                {
                    world.get(&pdef, "transport").await?
                } else {
                    text("chat_completions")
                },
            );
        }
        if equal(world, &provider, &text("bedrock")).await? {
            return Ok(text("bedrock_converse"));
        }
        Ok(text("chat_completions"))
    })
}

/// `hermes_cli.providers:_user_pdef`
fn user_pdef(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pid = locals.take("pid");
        let name = locals.take("name");
        let base_url = locals.take("base_url");
        let key_env = locals.take("key_env");
        let transport = locals.take("transport");
        call(
            world,
            "hermes_cli.providers:ProviderDef",
            Args::default()
                .with("id", pid.clone())
                .with("name", name.clone())
                .with("transport", transport.clone())
                .with(
                    "api_key_env_vars",
                    if world.is_true(&key_env).await? {
                        Val::tuple([key_env.clone()])
                    } else {
                        Val::tuple([])
                    },
                )
                .with("base_url", base_url.clone())
                .with("is_aggregator", Val::Bool(false))
                .with("auth_type", text("api_key"))
                .with("source", text("user-config")),
        )
        .await
    })
}

/// `hermes_cli.providers:resolve_user_provider`
fn resolve_user_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut name = locals.take("name");
        let user_config = locals.take("user_config");
        if !(world
            .is_instance(&user_config, &world.name("builtins:dict")?)
            .await?)
            || !world.is_true(&user_config).await?
        {
            return Ok(Val::None);
        }
        if !contains(world, &user_config, &name).await? {
            let wanted = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = name.clone();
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
            name = {
                let mut found_2 = None;
                let mut each_4 = Each::of(world, &user_config).await?;
                'search_3: while let Some(thing_5) = each_4.next(world).await? {
                    let k = thing_5;
                    if !(world.is_instance(&k, &world.name("builtins:str")?).await?
                        && (equal(
                            world,
                            &world
                                .call(
                                    &world.call(&k, "strip", Args::default()).await?,
                                    "lower",
                                    Args::default(),
                                )
                                .await?,
                            &wanted,
                        )
                        .await?))
                    {
                        continue;
                    }
                    found_2 = Some(k.clone());
                    break 'search_3;
                }
                match found_2 {
                    Some(found_2) => found_2,
                    None => name.clone(),
                }
            };
        }
        let entry = world
            .call(&user_config, "get", Args::new([name.clone()]))
            .await?;
        if !(world
            .is_instance(&entry, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let base_url = {
            let first_8 = world
                .call(&entry, "get", Args::new([text("api"), text("")]))
                .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                {
                    let first_7 = world
                        .call(&entry, "get", Args::new([text("url"), text("")]))
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        {
                            let first_6 = world
                                .call(&entry, "get", Args::new([text("base_url"), text("")]))
                                .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        }
                    }
                }
            }
        };
        if !world.is_true(&base_url).await? {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.providers:_user_pdef",
            Args::new([
                name.clone(),
                {
                    let first_9 = world
                        .call(&entry, "get", Args::new([text("name"), text("")]))
                        .await?;
                    if world.is_true(&first_9).await? {
                        first_9
                    } else {
                        name.clone()
                    }
                },
                base_url.clone(),
                {
                    let first_11 = world
                        .call(&entry, "get", Args::new([text("key_env")]))
                        .await?;
                    if world.is_true(&first_11).await? {
                        first_11
                    } else {
                        {
                            let first_10 = world
                                .call(&entry, "get", Args::new([text("api_key_env")]))
                                .await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                text("")
                            }
                        }
                    }
                },
                {
                    let first_12 = world
                        .call(
                            &entry,
                            "get",
                            Args::new([text("transport"), text("openai_chat")]),
                        )
                        .await?;
                    if world.is_true(&first_12).await? {
                        first_12
                    } else {
                        text("openai_chat")
                    }
                },
            ]),
        )
        .await
    })
}

/// `hermes_cli.providers:custom_provider_slug`
fn custom_provider_slug(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display_name = locals.take("display_name");
        let provider_key = locals.take("provider_key");
        let identity = {
            let first_2 = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_3 = provider_key.clone();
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
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = display_name.clone();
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
                    .await?
            }
        };
        let normalized = world
            .call(
                &world.call(&identity, "lower", Args::default()).await?,
                "replace",
                Args::new([text(" "), text("-")]),
            )
            .await?;
        Ok(
            if world
                .is_true(
                    &world
                        .call(&normalized, "startswith", Args::new([text("custom:")]))
                        .await?,
                )
                .await?
            {
                normalized.clone()
            } else {
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str("custom:");
                    shown_4 += &shown(world, &normalized, ' ', "").await?;
                    Val::from(shown_4)
                }
            },
        )
    })
}

/// `hermes_cli.providers:custom_provider_aliases`
fn custom_provider_aliases(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let display_name = locals.take("display_name");
        let provider_key = locals.take("provider_key");
        let aliases = call(world, "builtins:set", Args::default()).await?;
        let mut suffix = Val::None;
        let mut each_1 = Each::of(
            world,
            &Val::tuple([display_name.clone(), provider_key.clone()]),
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let value = thing_2;
            let raw = world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = value.clone();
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
                .await?;
            if !world.is_true(&raw).await? {
                continue;
            }
            let normalized = world
                .call(&raw, "replace", Args::new([text(" "), text("-")]))
                .await?;
            world
                .call(
                    &aliases,
                    "update",
                    Args::new([set(
                        world,
                        vec![
                            raw.clone(),
                            normalized.clone(),
                            call(
                                world,
                                "hermes_cli.providers:custom_provider_slug",
                                Args::new([normalized.clone()]),
                            )
                            .await?,
                        ],
                    )
                    .await?]),
                )
                .await?;
            if world
                .is_true(
                    &world
                        .call(&normalized, "startswith", Args::new([text("custom:")]))
                        .await?,
                )
                .await?
            {
                suffix = item(
                    world,
                    &world
                        .call(&normalized, "split", Args::new([text(":"), Val::Int(1)]))
                        .await?,
                    &Val::Int(1),
                )
                .await?;
                if world.is_true(&suffix).await? {
                    world
                        .call(
                            &aliases,
                            "update",
                            Args::new([set(
                                world,
                                vec![suffix.clone(), {
                                    let mut shown_4 = String::new();
                                    shown_4.push_str("custom:");
                                    shown_4 += &shown(world, &normalized, ' ', "").await?;
                                    Val::from(shown_4)
                                }],
                            )
                            .await?]),
                        )
                        .await?;
                }
            }
        }
        call(world, "builtins:frozenset", Args::new([aliases.clone()])).await
    })
}

/// `hermes_cli.providers:resolve_custom_provider`
fn resolve_custom_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let custom_providers = locals.take("custom_providers");
        let requested = world
            .call(
                &world
                    .call(
                        &{
                            let first_1 = name.clone();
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
        if !world.is_true(&requested).await?
            || !world.is_true(&custom_providers).await?
            || !(world
                .is_instance(&custom_providers, &world.name("builtins:list")?)
                .await?)
        {
            return Ok(Val::None);
        }
        let mut first_valid = Val::None;
        let mut each_2 = Each::of(world, &custom_providers).await?;
        while let Some(thing_3) = each_2.next(world).await? {
            let entry = thing_3;
            if !(world
                .is_instance(&entry, &world.name("builtins:dict")?)
                .await?)
            {
                continue;
            }
            let display_name = world
                .call(
                    &{
                        let first_4 = world.call(&entry, "get", Args::new([text("name")])).await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            let api_url = world
                .call(
                    &{
                        let first_7 = world
                            .call(&entry, "get", Args::new([text("base_url"), text("")]))
                            .await?;
                        if world.is_true(&first_7).await? {
                            first_7
                        } else {
                            {
                                let first_6 = world
                                    .call(&entry, "get", Args::new([text("url"), text("")]))
                                    .await?;
                                if world.is_true(&first_6).await? {
                                    first_6
                                } else {
                                    {
                                        let first_5 = world
                                            .call(&entry, "get", Args::new([text("api"), text("")]))
                                            .await?;
                                        if world.is_true(&first_5).await? {
                                            first_5
                                        } else {
                                            text("")
                                        }
                                    }
                                }
                            }
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            if !world.is_true(&display_name).await? || !world.is_true(&api_url).await? {
                continue;
            }
            let provider_key = world
                .call(
                    &{
                        let first_8 = world
                            .call(&entry, "get", Args::new([text("provider_key")]))
                            .await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            text("")
                        }
                    },
                    "strip",
                    Args::default(),
                )
                .await?;
            let pdef = call(
                world,
                "hermes_cli.providers:_user_pdef",
                Args::new([
                    call(
                        world,
                        "hermes_cli.providers:custom_provider_slug",
                        Args::new([display_name.clone(), provider_key.clone()]),
                    )
                    .await?,
                    display_name.clone(),
                    api_url.clone(),
                    world
                        .call(
                            &{
                                let first_9 = world
                                    .call(&entry, "get", Args::new([text("key_env")]))
                                    .await?;
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    text("")
                                }
                            },
                            "strip",
                            Args::default(),
                        )
                        .await?,
                ]),
            )
            .await?;
            if first_valid.is_none() {
                first_valid = pdef.clone();
            }
            if contains(
                world,
                &call(
                    world,
                    "hermes_cli.providers:custom_provider_aliases",
                    Args::new([display_name.clone(), provider_key.clone()]),
                )
                .await?,
                &requested,
            )
            .await?
            {
                return Ok(pdef.clone());
            }
        }
        if (equal(world, &requested, &text("custom")).await?) && world.is_true(&first_valid).await?
        {
            return Ok(first_valid.clone());
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.providers:_lossy_alias_registry_pdef`
fn lossy_alias_registry_pdef(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let canonical = locals.take("canonical");
        let mut done_1 = block(async {
            let auth_provider_registry = world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?;
            let pcfg = world
                .call(&auth_provider_registry, "get", Args::new([raw.clone()]))
                .await?;
            if pcfg.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let overlays = call(
                world,
                "hermes_cli.providers:_overlay_profiles",
                Args::default(),
            )
            .await?;
            let rows = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(&auth_provider_registry, "items", Args::default())
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let [part_5, part_6] = unpack(world, &thing_4).await?;
                    let rid = part_5;
                    let row = part_6;
                    if !(equal(
                        world,
                        &call(
                            world,
                            "hermes_cli.providers:normalize_provider",
                            Args::new([rid.clone(), overlays.clone()]),
                        )
                        .await?,
                        &canonical,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_2.push(row.clone());
                }
                all_2
            });
            if {
                let mut found_7 = true;
                let mut each_9 = Each::of(world, &rows).await?;
                'search_8: while let Some(thing_10) = each_9.next(world).await? {
                    let row = thing_10;
                    if !(is_same(&row, &pcfg)) {
                        found_7 = false;
                        break 'search_8;
                    }
                }
                found_7
            } && (!call(
                world,
                "hermes_cli.providers:_overlay_profile",
                Args::new([canonical.clone(), overlays.clone()]),
            )
            .await?
            .is_none())
            {
                return Ok(Flow::Return(Val::None));
            }
            if ordered(
                world,
                &call(world, "builtins:len", Args::new([rows.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?
            {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.providers:ProviderDef",
                        Args::default()
                            .with("id", world.get(&pcfg, "id").await?)
                            .with("name", world.get(&pcfg, "name").await?)
                            .with("transport", text("openai_chat"))
                            .with(
                                "api_key_env_vars",
                                call(
                                    world,
                                    "builtins:tuple",
                                    Args::new([{
                                        let first_11 = world.get(&pcfg, "api_key_env_vars").await?;
                                        if world.is_true(&first_11).await? {
                                            first_11
                                        } else {
                                            Val::tuple([])
                                        }
                                    }]),
                                )
                                .await?,
                            )
                            .with("base_url", {
                                let first_12 = world.get(&pcfg, "inference_base_url").await?;
                                if world.is_true(&first_12).await? {
                                    first_12
                                } else {
                                    text("")
                                }
                            })
                            .with("source", text("hermes-auth-registry")),
                    )
                    .await?,
                ));
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_13) = &done_1 {
            let error_13 = error_13.clone();
            if takes(world, &error_13, &world.name("builtins:Exception")?).await? {
                done_1 = block(async { Ok(Flow::Next) }).await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.providers:_has_staged_local_models`
fn has_staged_local_models(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let staged_model_ids = world
                .look_up("hermes_cli.local_runtime.bootstrap:staged_model_ids")
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(&staged_model_ids, "__call__", Args::default())
                        .await?]),
                )
                .await?,
            ));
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `hermes_cli.providers:_llamacpp_pdef`
fn llamacpp_pdef(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut endpoint = Val::None;
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            let resolve_llamacpp_endpoint = world
                .look_up("hermes_cli.local_runtime.endpoint:resolve_llamacpp_endpoint")
                .await?;
            endpoint = world
                .call(
                    &resolve_llamacpp_endpoint,
                    "__call__",
                    Args::default()
                        .with(
                            "config",
                            world
                                .call(&load_config_readonly, "__call__", Args::default())
                                .await?,
                        )
                        .with("wait_for_boot_s", Val::Int(0)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    endpoint = Val::None;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !world.is_true(&endpoint).await?
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.providers:_has_staged_local_models",
                        Args::default(),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "hermes_cli.providers:ProviderDef",
            Args::default()
                .with(
                    "id",
                    world
                        .look_up("hermes_cli.providers:LLAMACPP_PROVIDER_ID")
                        .await?,
                )
                .with("name", text("Local"))
                .with("transport", text("openai_chat"))
                .with("api_key_env_vars", Val::tuple([]))
                .with(
                    "base_url",
                    world
                        .call(
                            &{
                                let first_3 = endpoint.clone();
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("base_url"), text("")]),
                        )
                        .await?,
                )
                .with("source", text("local-runtime")),
        )
        .await
    })
}

/// `hermes_cli.providers:resolve_provider_full`
fn resolve_provider_full(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let user_providers = locals.take("user_providers");
        let custom_providers = locals.take("custom_providers");
        let canonical = call(
            world,
            "hermes_cli.providers:normalize_provider",
            Args::new([name.clone()]),
        )
        .await?;
        let raw = world
            .call(
                &world.call(&name, "strip", Args::default()).await?,
                "lower",
                Args::default(),
            )
            .await?;
        let mut user_pdef = Val::None;
        if world.is_true(&user_providers).await? {
            user_pdef = call(
                world,
                "hermes_cli.providers:resolve_user_provider",
                Args::new([raw.clone(), user_providers.clone()]),
            )
            .await?;
            if !user_pdef.is_none() {
                return Ok(user_pdef.clone());
            }
        }
        let mut pdef = Val::None;
        if !equal(world, &canonical, &raw).await? {
            pdef = call(
                world,
                "hermes_cli.providers:_lossy_alias_registry_pdef",
                Args::new([raw.clone(), canonical.clone()]),
            )
            .await?;
            if !pdef.is_none() {
                return Ok(pdef.clone());
            }
        }
        pdef = call(
            world,
            "hermes_cli.providers:get_provider",
            Args::new([canonical.clone()]),
        )
        .await?;
        if !pdef.is_none() {
            if (equal(
                world,
                &world.get(&pdef, "source").await?,
                &text("plugin-profile"),
            )
            .await?)
                && world.is_true(&user_providers).await?
            {
                user_pdef = call(
                    world,
                    "hermes_cli.providers:resolve_user_provider",
                    Args::new([world.get(&pdef, "id").await?, user_providers.clone()]),
                )
                .await?;
                if !user_pdef.is_none() {
                    return Ok(user_pdef.clone());
                }
            }
            return Ok(pdef.clone());
        }
        if world.is_true(&user_providers).await? {
            let mut each_1 = Each::of(world, &Val::tuple([canonical.clone(), raw.clone()])).await?;
            while let Some(thing_2) = each_1.next(world).await? {
                let candidate = thing_2;
                user_pdef = call(
                    world,
                    "hermes_cli.providers:resolve_user_provider",
                    Args::new([candidate.clone(), user_providers.clone()]),
                )
                .await?;
                if !user_pdef.is_none() {
                    return Ok(user_pdef.clone());
                }
            }
        }
        let custom_pdef = call(
            world,
            "hermes_cli.providers:resolve_custom_provider",
            Args::new([name.clone(), custom_providers.clone()]),
        )
        .await?;
        if !custom_pdef.is_none() {
            return Ok(custom_pdef.clone());
        }
        if contains(
            world,
            &world
                .look_up("hermes_cli.providers:LLAMACPP_ALIASES")
                .await?,
            &raw,
        )
        .await?
        {
            pdef = call(
                world,
                "hermes_cli.providers:_llamacpp_pdef",
                Args::default(),
            )
            .await?;
            if !pdef.is_none() {
                return Ok(pdef.clone());
            }
        }
        let mut done_3 = block(async {
            let mdev_info = call(
                world,
                "hermes_cli.providers:_models_dev_info",
                Args::new([canonical.clone()]),
            )
            .await?;
            if !mdev_info.is_none() {
                return Ok(Flow::Return(
                    call(
                        world,
                        "hermes_cli.providers:ProviderDef",
                        Args::default()
                            .with("id", canonical.clone())
                            .with("name", world.get(&mdev_info, "name").await?)
                            .with("transport", text("openai_chat"))
                            .with("api_key_env_vars", world.get(&mdev_info, "env").await?)
                            .with("base_url", world.get(&mdev_info, "api").await?)
                            .with("source", text("models.dev")),
                    )
                    .await?,
                ));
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
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        pdef = call(
            world,
            "hermes_cli.providers:_plugin_profile_pdef",
            Args::new([canonical.clone()]),
        )
        .await?;
        Ok(
            if !pdef.is_none()
                && (!equal(world, &world.get(&pdef, "id").await?, &text("custom")).await?)
            {
                pdef.clone()
            } else {
                Val::None
            },
        )
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.providers:_overlay_profiles", overlay_profiles),
    code!("hermes_cli.providers:_overlay_profile", overlay_profile),
    code!(
        "hermes_cli.providers:_profile_overlay_key",
        profile_overlay_key
    ),
    code!("hermes_cli.providers:hermes_overlays", hermes_overlays),
    code!(
        "hermes_cli.providers:_is_static_canonical",
        is_static_canonical
    ),
    code!(
        "hermes_cli.providers:normalize_provider",
        normalize_provider
    ),
    code!(
        "hermes_cli.providers:normalize_host_provider",
        normalize_host_provider
    ),
    code!(
        "hermes_cli.providers:overlay_profile_id",
        overlay_profile_id
    ),
    code!("hermes_cli.providers:_get_overlay", get_overlay),
    code!("hermes_cli.providers:is_actual_route", is_actual_route),
    code!("hermes_cli.providers:_models_dev_info", models_dev_info),
    code!("hermes_cli.providers:_overlay_pdef", overlay_pdef),
    code!(
        "hermes_cli.providers:_plugin_alias_owner",
        plugin_alias_owner
    ),
    code!("hermes_cli.providers:get_provider", get_provider),
    code!(
        "hermes_cli.providers:_plugin_profile_pdef",
        plugin_profile_pdef
    ),
    code!("hermes_cli.providers:get_label", get_label),
    code!("hermes_cli.providers:is_aggregator", is_aggregator),
    code!(
        "hermes_cli.providers:is_routing_aggregator",
        is_routing_aggregator
    ),
    code!(
        "hermes_cli.providers:is_official_openai_host",
        is_official_openai_host
    ),
    code!(
        "hermes_cli.providers:host_mandated_api_mode",
        host_mandated_api_mode
    ),
    code!("hermes_cli.providers:nous_api_mode", nous_api_mode),
    code!(
        "hermes_cli.providers:_nous_anthropic_wire",
        nous_anthropic_wire
    ),
    code!(
        "hermes_cli.providers:determine_api_mode",
        determine_api_mode
    ),
    code!("hermes_cli.providers:_user_pdef", user_pdef),
    code!(
        "hermes_cli.providers:resolve_user_provider",
        resolve_user_provider
    ),
    code!(
        "hermes_cli.providers:custom_provider_slug",
        custom_provider_slug
    ),
    code!(
        "hermes_cli.providers:custom_provider_aliases",
        custom_provider_aliases
    ),
    code!(
        "hermes_cli.providers:resolve_custom_provider",
        resolve_custom_provider
    ),
    code!(
        "hermes_cli.providers:_lossy_alias_registry_pdef",
        lossy_alias_registry_pdef
    ),
    code!(
        "hermes_cli.providers:_has_staged_local_models",
        has_staged_local_models
    ),
    code!("hermes_cli.providers:_llamacpp_pdef", llamacpp_pdef),
    code!(
        "hermes_cli.providers:resolve_provider_full",
        resolve_provider_full
    ),
];
