//! `gateway.session_policy` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_policy:session_pinned`
fn session_pinned(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let field = locals.take("field");
        let launched = locals.take("launched");
        let pins = world
            .call(
                &config,
                "get",
                Args::new([world.look_up("gateway.session_policy:SESSION_PINS").await?]),
            )
            .await?;
        Ok(
            if world
                .is_instance(&pins, &world.name("builtins:dict")?)
                .await?
                && world
                    .is_instance(
                        &world.call(&pins, "get", Args::new([field.clone()])).await?,
                        &world.name("builtins:bool")?,
                    )
                    .await?
            {
                item(world, &pins, &field).await?
            } else {
                launched.clone()
            },
        )
    })
}

/// `gateway.session_policy:profile_config`
fn profile_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let load_gateway_config = world.look_up("gateway.run:_load_gateway_config").await?;
        let authority_persistence = world
            .look_up("gateway.session_persistence:authority_persistence")
            .await?;
        call(
            world,
            "gateway.session_policy:present_sections",
            Args::new([world
                .call(
                    &load_gateway_config,
                    "__call__",
                    Args::new([op(
                        world,
                        Op::Div,
                        &world
                            .get(
                                &world
                                    .call(
                                        &authority_persistence,
                                        "__call__",
                                        Args::new([authority.clone()]),
                                    )
                                    .await?,
                                "scope.profile_dir",
                            )
                            .await?,
                        &text("config.yaml"),
                    )
                    .await?]),
                )
                .await?]),
        )
        .await
    })
}

/// `gateway.session_policy:secret_skip`
fn secret_skip(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let live = locals.take("live");
        if !live.is_none() {
            return world.get(&policy, "followed_sections").await;
        }
        Ok(
            if world
                .is_true(&world.get(&policy, "follows_profile").await?)
                .await?
            {
                world
                    .look_up("gateway.session_policy:FOLLOW_SECTIONS")
                    .await?
            } else {
                Val::tuple([])
            },
        )
    })
}

/// `gateway.session_policy:created_surface`
fn created_surface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let label = locals.take("label");
        if contains(
            world,
            &world
                .look_up("gateway.session_policy:_NOT_A_SURFACE")
                .await?,
            &label,
        )
        .await?
        {
            return Ok(Val::None);
        }
        Ok(
            if contains(
                world,
                &world
                    .look_up("gateway.session_policy:STORED_AS_LOCAL")
                    .await?,
                &label,
            )
            .await?
            {
                item(
                    world,
                    &world.look_up("gateway.session_policy:SURFACES").await?,
                    &label,
                )
                .await?
            } else {
                label.clone()
            },
        )
    })
}

/// `gateway.session_policy:LocalSessionPolicy.client_env_scope`
fn local_session_policy_client_env_scope(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let client_env_scope = world
            .look_up("agent.session_client_env:client_env_scope")
            .await?;
        let rules = if world.get(&this, "client_env_rules_json").await?.is_none() {
            Val::None
        } else {
            call(
                world,
                "json:loads",
                Args::new([world.get(&this, "client_env_rules_json").await?]),
            )
            .await?
        };
        world
            .call(
                &client_env_scope,
                "__call__",
                Args::new([world.call(&this, "client_env", Args::default()).await?])
                    .with(
                        "local",
                        Val::Bool(
                            !(world
                                .is_true(&world.get(&this, "client_env_remote").await?)
                                .await?),
                        ),
                    )
                    .with("rules", rules.clone()),
            )
            .await
    })
}

/// `gateway.session_policy:LocalSessionPolicy.config`
fn local_session_policy_config(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let authority = locals.take("authority");
        let secrets = locals.take("secrets");
        item(
            world,
            &world
                .call(
                    &this,
                    "effective",
                    Args::new([authority.clone()]).with("secrets", secrets.clone()),
                )
                .await?,
            &Val::Int(0),
        )
        .await
    })
}

/// `gateway.session_policy:profile_target`
fn profile_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let model = world
            .call(&config, "get", Args::new([text("model")]))
            .await?;
        if world
            .is_instance(&model, &world.name("builtins:dict")?)
            .await?
        {
            let provider = world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&model, "get", Args::new([text("provider")]))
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
                .await?;
            return Ok(Val::tuple([
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = world
                                    .call(&model, "get", Args::new([text("default")]))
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
                if equal(
                    world,
                    &world.call(&provider, "lower", Args::default()).await?,
                    &text("auto"),
                )
                .await?
                {
                    text("")
                } else {
                    provider.clone()
                },
            ]));
        }
        Ok(Val::tuple([
            if world
                .is_instance(&model, &world.name("builtins:str")?)
                .await?
            {
                world.call(&model, "strip", Args::default()).await?
            } else {
                text("")
            },
            text(""),
        ]))
    })
}

/// `gateway.session_policy:model_route`
fn model_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut block_ = locals.take("block");
        let normalize_route_base_url = world
            .look_up("hermes_cli.route_identity:normalize_route_base_url")
            .await?;
        block_ = if world
            .is_instance(&block_, &world.name("builtins:dict")?)
            .await?
        {
            block_.clone()
        } else {
            NewDict::default().done()
        };
        Ok(Val::tuple([
            world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = world
                                        .call(&block_, "get", Args::new([text("provider")]))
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
                .await?,
            world
                .call(
                    &normalize_route_base_url,
                    "__call__",
                    Args::new([world
                        .call(&block_, "get", Args::new([text("base_url")]))
                        .await?]),
                )
                .await?,
        ]))
    })
}

/// `gateway.session_policy:entry_serves`
fn entry_serves(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut block_ = locals.take("block");
        let config = locals.take("config");
        let normalize_route_base_url = world
            .look_up("hermes_cli.route_identity:normalize_route_base_url")
            .await?;
        block_ = if world
            .is_instance(&block_, &world.name("builtins:dict")?)
            .await?
        {
            block_.clone()
        } else {
            NewDict::default().done()
        };
        let url = world
            .call(
                &normalize_route_base_url,
                "__call__",
                Args::new([world
                    .call(&block_, "get", Args::new([text("base_url")]))
                    .await?]),
            )
            .await?;
        if !world.is_true(&url).await? {
            return Ok(Val::Bool(true));
        }
        let named_entry = world
            .look_up("gateway.session_route_identity:_named_entry")
            .await?;
        let provider = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(&block_, "get", Args::new([text("provider")]))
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
            .await?;
        let entries = if world.is_true(&provider).await? {
            list(vec![
                world
                    .call(
                        &named_entry,
                        "__call__",
                        Args::new([provider.clone(), config.clone()]),
                    )
                    .await?,
            ])
        } else {
            list(vec![])
        };
        let source = world
            .call(&block_, "get", Args::new([text("api_key_from")]))
            .await?;
        if world
            .is_instance(&source, &world.name("builtins:list")?)
            .await?
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([source.clone()])).await?,
                &Val::Int(1),
                std::cmp::Ordering::is_gt,
            )
            .await?)
        {
            let mut alias = config.clone();
            let mut each_2 = Each::of(
                world,
                &item(
                    world,
                    &source,
                    &slice(world, Val::None, Val::Int(-1), Val::None).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let part = thing_3;
                alias = if world
                    .is_instance(&alias, &world.name("builtins:dict")?)
                    .await?
                {
                    world.call(&alias, "get", Args::new([part.clone()])).await?
                } else {
                    Val::None
                };
            }
            world
                .call(&entries, "append", Args::new([alias.clone()]))
                .await?;
        }
        Ok(Val::Bool({
            let mut found_4 = true;
            let mut each_6 = Each::of(world, &entries).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let entry = thing_7;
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
                                        Args::new([{
                                            let first_8 = world
                                                .call(&entry, "get", Args::new([text("base_url")]))
                                                .await?;
                                            if world.is_true(&first_8).await? {
                                                first_8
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
                    continue;
                }
                if !(equal(
                    world,
                    &world
                        .call(
                            &normalize_route_base_url,
                            "__call__",
                            Args::new([world
                                .call(&entry, "get", Args::new([text("base_url")]))
                                .await?]),
                        )
                        .await?,
                    &url,
                )
                .await?)
                {
                    found_4 = false;
                    break 'search_5;
                }
            }
            found_4
        }))
    })
}

/// `gateway.session_policy:_held_pick`
fn held_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let frozen = locals.take("frozen");
        let live = locals.take("live");
        if !equal(
            world,
            &call(
                world,
                "gateway.session_policy:model_route",
                Args::new([frozen.clone()]),
            )
            .await?,
            &call(
                world,
                "gateway.session_policy:model_route",
                Args::new([live.clone()]),
            )
            .await?,
        )
        .await?
        {
            return Ok(frozen.clone());
        }
        Ok({
            let new_1 = NewDict::default();
            new_1
                .all(
                    &{
                        let new_2 = NewDict::default();
                        let mut each_3 =
                            Each::of(world, &world.call(&live, "items", Args::default()).await?)
                                .await?;
                        while let Some(thing_4) = each_3.next(world).await? {
                            let [part_5, part_6] = unpack(world, &thing_4).await?;
                            let k = part_5;
                            let v = part_6;
                            if !(!contains(
                                world,
                                &world
                                    .look_up("gateway.session_policy:SELECTION_KEYS")
                                    .await?,
                                &k,
                            )
                            .await?)
                            {
                                continue;
                            }
                            new_2.put(k.clone(), v.clone());
                        }
                        new_2.done()
                    },
                    world,
                )
                .await?;
            new_1
                .all(
                    &{
                        let new_7 = NewDict::default();
                        let mut each_8 = Each::of(
                            world,
                            &world
                                .look_up("gateway.session_policy:SELECTION_KEYS")
                                .await?,
                        )
                        .await?;
                        while let Some(thing_9) = each_8.next(world).await? {
                            let k = thing_9;
                            if !(contains(world, &frozen, &k).await?) {
                                continue;
                            }
                            new_7.put(k.clone(), item(world, &frozen, &k).await?);
                        }
                        new_7.done()
                    },
                    world,
                )
                .await?;
            new_1.done()
        })
    })
}

/// `gateway.session_policy:present_sections`
fn present_sections(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut config = locals.take("config");
        config = {
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&config, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !!value.is_none() {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        };
        if world
            .is_instance(
                &world
                    .call(&config, "get", Args::new([text("model")]))
                    .await?,
                &world.name("builtins:str")?,
            )
            .await?
        {
            put_item(
                world,
                &config,
                &text("model"),
                if world
                    .is_true(
                        &world
                            .call(
                                &item(world, &config, &text("model")).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
                {
                    {
                        let new_6 = NewDict::default();
                        new_6.put(text("default"), item(world, &config, &text("model")).await?);
                        new_6.done()
                    }
                } else {
                    NewDict::default().done()
                },
            )
            .await?;
        }
        Ok(config.clone())
    })
}

/// `gateway.session_policy:build_policy`
fn build_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.take("params");
        let mut config = locals.take("config");
        let private_secrets = locals.take("private_secrets");
        let profile_terminal = locals.take("profile_terminal");
        let workspace_posture = locals.take("workspace_posture");
        let client_local = locals.take("client_local");
        let inferred_provider = locals.take("inferred_provider");
        let resolve_agent_cwd = world.look_up("agent.runtime_cwd:resolve_agent_cwd").await?;
        let build_profile_terminal_scope = world
            .look_up("terminal_backends.terminal_scope:build_profile_terminal_scope")
            .await?;
        let default_terminal_scope = world
            .look_up("terminal_backends.terminal_scope:default_terminal_scope")
            .await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let source = world
            .call(&params, "get", Args::new([text("source"), text("cli")]))
            .await?;
        if equal(world, &source, &text("a2a")).await? {
            let build_forward_policy = world
                .look_up("gateway.session_a2a:build_forward_policy")
                .await?;
            return world
                .call(
                    &build_forward_policy,
                    "__call__",
                    Args::new([params.clone(), config.clone()])
                        .with("private_secrets", private_secrets.clone()),
                )
                .await;
        }
        let unknown = call(
            world,
            "builtins:sorted",
            Args::new([op(
                world,
                Op::Sub,
                &call(world, "builtins:set", Args::new([params.clone()])).await?,
                &world
                    .look_up("gateway.session_policy:CREATE_FIELDS")
                    .await?,
            )
            .await?]),
        )
        .await?;
        if world.is_true(&unknown).await?
            || !(world
                .is_instance(&source, &world.name("builtins:str")?)
                .await?)
            || (!contains(
                world,
                &world.look_up("gateway.session_policy:SURFACES").await?,
                &source,
            )
            .await?)
        {
            call(
                world,
                "gateway.session_policy:_refuse",
                Args::new([
                    if world.is_true(&unknown).await? {
                        {
                            let mut shown_1 = String::new();
                            shown_1.push_str("params.");
                            shown_1 +=
                                &shown(world, &item(world, &unknown, &Val::Int(0)).await?, ' ', "")
                                    .await?;
                            Val::from(shown_1)
                        }
                    } else {
                        text("source")
                    },
                    if world.is_true(&unknown).await? {
                        text("unknown create field")
                    } else {
                        {
                            let mut shown_2 = String::new();
                            shown_2.push_str("not a surface: ");
                            shown_2 += &shown(world, &source, 'r', "").await?;
                            Val::from(shown_2)
                        }
                    },
                ]),
            )
            .await?;
        }
        let bad_bypass = {
            let mut found_3 = None;
            let mut each_5 = Each::of(
                world,
                &world
                    .look_up("gateway.session_policy:BYPASS_FIELDS")
                    .await?,
            )
            .await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let name = thing_6;
                if !((contains(world, &params, &name).await?)
                    && (!is_same(
                        &call(
                            world,
                            "builtins:type",
                            Args::new([item(world, &params, &name).await?]),
                        )
                        .await?,
                        &world.name("builtins:bool")?,
                    )))
                {
                    continue;
                }
                found_3 = Some(name.clone());
                break 'search_4;
            }
            match found_3 {
                Some(found_3) => found_3,
                None => Val::None,
            }
        };
        if world.is_true(&bad_bypass).await? {
            call(
                world,
                "gateway.session_policy:_refuse",
                Args::new([bad_bypass.clone(), text("must be a boolean")]),
            )
            .await?;
        }
        let safe_mode = world
            .call(
                &params,
                "get",
                Args::new([text("safe_mode"), Val::Bool(false)]),
            )
            .await?;
        let ignore_user_config = {
            let first_7 = safe_mode.clone();
            if world.is_true(&first_7).await? {
                first_7
            } else {
                world
                    .call(
                        &params,
                        "get",
                        Args::new([text("ignore_user_config"), Val::Bool(false)]),
                    )
                    .await?
            }
        };
        if (contains(world, &params, &text("api_key")).await?)
            && (!(world
                .is_instance(
                    &item(world, &params, &text("api_key")).await?,
                    &world.name("builtins:str")?,
                )
                .await?)
                || !(world
                    .is_true(
                        &world
                            .call(
                                &item(world, &params, &text("api_key")).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?))
        {
            call(
                world,
                "gateway.session_policy:_refuse",
                Args::new([text("api_key"), text("must be a non-empty string")]),
            )
            .await?;
        }
        let model = world
            .call(&params, "get", Args::new([text("model")]))
            .await?;
        if (contains(world, &params, &text("model")).await?)
            && (!(world
                .is_instance(&model, &world.name("builtins:str")?)
                .await?)
                || !(world
                    .is_true(&world.call(&model, "strip", Args::default()).await?)
                    .await?))
        {
            call(
                world,
                "gateway.session_policy:_refuse",
                Args::new([text("model"), text("must be a non-empty string")]),
            )
            .await?;
        }
        let mut cwd_named = Val::Bool(contains(world, &params, &text("cwd")).await?);
        let mut cwd = if world.is_true(&cwd_named).await? {
            item(world, &params, &text("cwd")).await?
        } else {
            call(
                world,
                "builtins:str",
                Args::new([world
                    .call(&resolve_agent_cwd, "__call__", Args::default())
                    .await?]),
            )
            .await?
        };
        if matches!(
            world
                .call(&params, "get", Args::new([text("cwd_explicit")]))
                .await?,
            Val::Bool(false)
        ) && world.is_true(&cwd_named).await?
        {
            if !(world
                .is_instance(&cwd, &world.name("builtins:str")?)
                .await?)
                || !(world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_policy:_stored_cwd_is_absolute",
                            Args::new([cwd.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                call(
                    world,
                    "gateway.session_policy:_refuse",
                    Args::new([
                        text("cwd"),
                        text("must be an absolute path to an existing directory"),
                    ]),
                )
                .await?;
            }
            let mut profile_cwd = Val::None;
            if !{
                profile_cwd = call(
                    world,
                    "gateway.session_policy:_profile_workspace_cwd",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?;
                profile_cwd.clone()
            }
            .is_none()
            {
                cwd = profile_cwd.clone();
            } else if !(world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "gateway.session_policy:Path",
                                Args::new([cwd.clone()]),
                            )
                            .await?,
                            "is_absolute",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
                || !(world
                    .is_true(
                        &world
                            .call(
                                &call(
                                    world,
                                    "gateway.session_policy:Path",
                                    Args::new([cwd.clone()]),
                                )
                                .await?,
                                "is_dir",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?)
            {
                let [part_8, part_9] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&resolve_agent_cwd, "__call__", Args::default())
                                .await?]),
                        )
                        .await?,
                        Val::Bool(false),
                    ]),
                )
                .await?;
                cwd = part_8;
                cwd_named = part_9;
            }
        }
        if !(world
            .is_instance(&cwd, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "gateway.session_policy:Path",
                                Args::new([cwd.clone()]),
                            )
                            .await?,
                            "is_absolute",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
            || !(world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "gateway.session_policy:Path",
                                Args::new([cwd.clone()]),
                            )
                            .await?,
                            "is_dir",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            call(
                world,
                "gateway.session_policy:_refuse",
                Args::new([
                    text("cwd"),
                    text("must be an absolute path to an existing directory"),
                ]),
            )
            .await?;
        }
        let row_cwd = world
            .call(&params, "get", Args::new([text("row_cwd")]))
            .await?;
        if (contains(world, &params, &text("row_cwd")).await?)
            && (!(world
                .is_instance(&row_cwd, &world.name("builtins:str")?)
                .await?)
                || (world.is_true(&row_cwd).await?
                    && !(world
                        .is_true(
                            &world
                                .call(
                                    &call(
                                        world,
                                        "gateway.session_policy:Path",
                                        Args::new([row_cwd.clone()]),
                                    )
                                    .await?,
                                    "is_absolute",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)))
        {
            call(
                world,
                "gateway.session_policy:_refuse",
                Args::new([text("row_cwd"), text("must be an absolute path when set")]),
            )
            .await?;
        }
        let project_id = world
            .call(&params, "get", Args::new([text("project_id")]))
            .await?;
        if (contains(world, &params, &text("project_id")).await?)
            && !project_id.is_none()
            && ((!is_same(
                &call(world, "builtins:type", Args::new([project_id.clone()])).await?,
                &world.name("builtins:str")?,
            )) || !(world
                .is_true(&world.call(&project_id, "strip", Args::default()).await?)
                .await?)
                || (ordered(
                    world,
                    &call(world, "builtins:len", Args::new([project_id.clone()])).await?,
                    &Val::Int(256),
                    std::cmp::Ordering::is_gt,
                )
                .await?))
        {
            call(
                world,
                "gateway.session_policy:_refuse",
                Args::new([text("project_id"), text("must be a non-empty string")]),
            )
            .await?;
        }
        let validate_editor = world
            .look_up("gateway.session_local_editor:validate_editor")
            .await?;
        world
            .call(
                &validate_editor,
                "__call__",
                Args::new([
                    source.clone(),
                    world
                        .call(&params, "get", Args::new([text("editor")]))
                        .await?,
                ]),
            )
            .await?;
        if contains(world, &params, &text("client")).await? {
            let client_problem = world
                .look_up("gateway.session_client:client_problem")
                .await?;
            let mut problem = Val::None;
            if world
                .is_true(&{
                    problem = world
                        .call(
                            &client_problem,
                            "__call__",
                            Args::new([item(world, &params, &text("client")).await?]),
                        )
                        .await?;
                    problem.clone()
                })
                .await?
            {
                call(
                    world,
                    "gateway.session_policy:_refuse",
                    Args::new([text("client"), problem.clone()]),
                )
                .await?;
            }
        }
        call(
            world,
            "gateway.session_policy:launch_skills",
            Args::new([params.clone()]),
        )
        .await?;
        config = call(
            world,
            "gateway.session_policy:present_sections",
            Args::new([call(
                world,
                "json:loads",
                Args::new([call(world, "json:dumps", Args::new([config.clone()])).await?]),
            )
            .await?]),
        )
        .await?;
        let picked_route = op(
            world,
            Op::And,
            &set(
                world,
                vec![text("model"), text("provider"), text("base_url")],
            )
            .await?,
            &call(
                world,
                "builtins:set",
                Args::new([call(
                    world,
                    "gateway.session_policy:_without_auto_pick",
                    Args::new([params.clone()]),
                )
                .await?]),
            )
            .await?,
        )
        .await?;
        if matches!(
            world
                .call(&params, "get", Args::new([text("follow_profile_config")]))
                .await?,
            Val::Bool(true)
        ) && world.is_true(&picked_route).await?
        {
            let new_10 = call(
                world,
                "builtins:list",
                Args::new([call(
                    world,
                    "gateway.session_policy:profile_target",
                    Args::new([config.clone()]),
                )
                .await?]),
            )
            .await?;
            put_item(
                world,
                &world
                    .call(
                        &config,
                        "setdefault",
                        Args::new([text("model"), NewDict::default().done()]),
                    )
                    .await?,
                &text("selection_profile"),
                new_10,
            )
            .await?;
        }
        call(
            world,
            "gateway.session_policy:_apply_launch_overrides",
            Args::new([
                if world.is_true(&inferred_provider).await? {
                    call(
                        world,
                        "builtins:dict",
                        Args::new([params.clone()]).with("provider", inferred_provider.clone()),
                    )
                    .await?
                } else {
                    params.clone()
                },
                config.clone(),
            ]),
        )
        .await?;
        let named = {
            let first_13 = workspace_posture.clone();
            if world.is_true(&first_13).await? {
                {
                    let first_12 = Val::Bool(!equal(world, &source, &text("tool")).await?);
                    if world.is_true(&first_12).await? {
                        {
                            let first_11 = cwd_named.clone();
                            if world.is_true(&first_11).await? {
                                Val::Bool(!contains(world, &params, &text("toolsets")).await?)
                            } else {
                                first_11
                            }
                        }
                    } else {
                        first_12
                    }
                }
            } else {
                first_13
            }
        };
        let coding_posture = {
            let first_14 = named.clone();
            if world.is_true(&first_14).await? {
                call(
                    world,
                    "gateway.session_policy:_in_coding_workspace",
                    Args::new([config.clone(), source.clone(), cwd.clone()]),
                )
                .await?
            } else {
                first_14
            }
        };
        let enabled = call(
            world,
            "gateway.session_policy:_resolve_toolsets",
            Args::new([
                params.clone(),
                config.clone(),
                source.clone(),
                safe_mode.clone(),
                coding_posture.clone(),
            ])
            .with("bypass", ignore_user_config.clone()),
        )
        .await?;
        let terminal = if world.is_true(&profile_terminal).await? {
            world
                .call(
                    &build_profile_terminal_scope,
                    "__call__",
                    Args::new([world
                        .call(&get_hermes_home, "__call__", Args::default())
                        .await?]),
                )
                .await?
        } else {
            world
                .call(&default_terminal_scope, "__call__", Args::default())
                .await?
        };
        if matches!(
            world
                .call(&params, "get", Args::new([text("cwd_explicit")]))
                .await?,
            Val::Bool(true)
        ) || world
            .is_true(
                &call(
                    world,
                    "gateway.session_policy:terminal_uses_host_cwd",
                    Args::new([terminal.clone()]),
                )
                .await?,
            )
            .await?
        {
            put_item(world, &terminal, &text("TERMINAL_CWD"), cwd.clone()).await?;
        }
        let value_15 = Val::None;
        let mut client_env = value_15.clone();
        let mut rules = value_15.clone();
        if contains(world, &params, &text("client_env")).await? {
            let client_env_rules = world
                .look_up("agent.session_client_env:client_env_rules")
                .await?;
            let normalise_client_env = world
                .look_up("agent.session_client_env:normalise_client_env")
                .await?;
            rules = world
                .call(
                    &client_env_rules,
                    "__call__",
                    Args::new([config.clone()]).with("local", client_local.clone()),
                )
                .await?;
            let mut done_16 = block(async {
                client_env = call(
                    world,
                    "json:dumps",
                    Args::new([world
                        .call(
                            &normalise_client_env,
                            "__call__",
                            Args::new([
                                item(world, &params, &text("client_env")).await?,
                                rules.clone(),
                            ]),
                        )
                        .await?])
                    .with("sort_keys", Val::Bool(true)),
                )
                .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_17) = &done_16 {
                let error_17 = error_17.clone();
                if takes(world, &error_17, &world.name("builtins:ValueError")?).await? {
                    let exc = Val::from(error_17.clone());
                    done_16 = block(async {
                        call(
                            world,
                            "gateway.session_policy:_refuse",
                            Args::new([
                                text("client_env"),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            ]),
                        )
                        .await?;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_16? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            rules = call(
                world,
                "json:dumps",
                Args::new([rules.clone()]).with("sort_keys", Val::Bool(true)),
            )
            .await?;
        }
        let request = {
            let new_18 = NewDict::default();
            let mut each_19 =
                Each::of(world, &world.call(&params, "items", Args::default()).await?).await?;
            while let Some(thing_20) = each_19.next(world).await? {
                let [part_21, part_22] = unpack(world, &thing_20).await?;
                let k = part_21;
                let v = part_22;
                if !(!contains(
                    world,
                    &set(
                        world,
                        vec![text("request_id"), text("api_key"), text("client_env")],
                    )
                    .await?,
                    &k,
                )
                .await?)
                {
                    continue;
                }
                new_18.put(k.clone(), v.clone());
            }
            new_18.done()
        };
        world
            .call(
                &request,
                "setdefault",
                Args::new([text("source"), text("cli")]),
            )
            .await?;
        let private_editor_request = world
            .look_up("gateway.session_local_mcp:private_editor_request")
            .await?;
        world
            .call(
                &private_editor_request,
                "__call__",
                Args::new([request.clone(), private_secrets.clone()]),
            )
            .await?;
        call(
            world,
            "gateway.session_policy:_extract_config_secrets",
            Args::new([config.clone(), private_secrets.clone()]),
        )
        .await?;
        call(
            world,
            "gateway.session_policy:_extract_config_secrets",
            Args::new([
                terminal.clone(),
                private_secrets.clone(),
                Val::tuple([Val::None]),
            ]),
        )
        .await?;
        call(
            world,
            "gateway.session_policy:LocalSessionPolicy",
            Args::new([
                source.clone(),
                item(
                    world,
                    &world.look_up("gateway.session_policy:SURFACES").await?,
                    &source,
                )
                .await?,
                cwd.clone(),
                model.clone(),
                call(
                    world,
                    "builtins:tuple",
                    Args::new(
                        [call(world, "builtins:sorted", Args::new([enabled.clone()])).await?],
                    ),
                )
                .await?,
                call(world, "json:dumps", Args::new([config.clone()])).await?,
                call(
                    world,
                    "json:dumps",
                    Args::new([request.clone()]).with("sort_keys", Val::Bool(true)),
                )
                .await?,
                call(world, "json:dumps", Args::new([terminal.clone()])).await?,
            ])
            .with("safe_mode", safe_mode.clone())
            .with("ignore_user_config", ignore_user_config.clone())
            .with("coding_posture", coding_posture.clone())
            .with("client_env_json", client_env.clone())
            .with(
                "client_env_remote",
                Val::Bool(!client_env.is_none() && !world.is_true(&client_local).await?),
            )
            .with("client_env_rules_json", rules.clone()),
        )
        .await
    })
}

/// `gateway.session_policy:terminal_uses_host_cwd`
fn terminal_uses_host_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let terminal = locals.take("terminal");
        let backend = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_1 = world
                                    .call(&terminal, "get", Args::new([text("TERMINAL_ENV")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    text("local")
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
        let mounts = Val::Bool(
            contains(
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
                                    Args::new([{
                                        let first_2 = world
                                            .call(
                                                &terminal,
                                                "get",
                                                Args::new([text(
                                                    "TERMINAL_DOCKER_MOUNT_CWD_TO_WORKSPACE",
                                                )]),
                                            )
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
            )
            .await?,
        );
        Ok({
            let first_4 = Val::Bool(equal(world, &backend, &text("local")).await?);
            if world.is_true(&first_4).await? {
                first_4
            } else {
                {
                    let first_3 = Val::Bool(equal(world, &backend, &text("docker")).await?);
                    if world.is_true(&first_3).await? {
                        mounts.clone()
                    } else {
                        first_3
                    }
                }
            }
        })
    })
}

/// `gateway.session_policy:_profile_workspace_cwd`
fn profile_workspace_cwd(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let home = locals.take("home");
        let os = world.look_up("os").await?;
        let profile_name_for_home = world
            .look_up("hermes_constants:profile_name_for_home")
            .await?;
        if contains(
            world,
            &set(world, vec![Val::None, text("default")]).await?,
            &world
                .call(
                    &profile_name_for_home,
                    "__call__",
                    Args::new([home.clone()]),
                )
                .await?,
        )
        .await?
        {
            return Ok(Val::None);
        }
        let read_user_config_raw = world
            .look_up("hermes_cli.config:read_user_config_raw")
            .await?;
        let terminal = world
            .call(
                &world
                    .call(
                        &read_user_config_raw,
                        "__call__",
                        Args::new([op(
                            world,
                            Op::Div,
                            &call(
                                world,
                                "gateway.session_policy:Path",
                                Args::new([home.clone()]),
                            )
                            .await?,
                            &text("config.yaml"),
                        )
                        .await?]),
                    )
                    .await?,
                "get",
                Args::new([text("terminal")]),
            )
            .await?;
        let raw = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = world
                            .call(
                                &if world
                                    .is_instance(&terminal, &world.name("builtins:dict")?)
                                    .await?
                                {
                                    terminal.clone()
                                } else {
                                    NewDict::default().done()
                                },
                                "get",
                                Args::new([text("cwd")]),
                            )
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
            .await?;
        let configured = if !contains(
            world,
            &set(world, vec![text(""), text("."), text("auto"), text("cwd")]).await?,
            &raw,
        )
        .await?
        {
            world
                .call(
                    &world.get(&os, "path").await?,
                    "abspath",
                    Args::new([world
                        .call(
                            &world.get(&os, "path").await?,
                            "expanduser",
                            Args::new([raw.clone()]),
                        )
                        .await?]),
                )
                .await?
        } else {
            Val::None
        };
        Ok(
            if world.is_true(&configured).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world.get(&os, "path").await?,
                                "isdir",
                                Args::new([configured.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                configured.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `gateway.session_policy:_without_auto_pick`
fn without_auto_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.take("params");
        if world
            .is_instance(
                &world
                    .call(&params, "get", Args::new([text("provider")]))
                    .await?,
                &world.name("builtins:str")?,
            )
            .await?
            && (equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &item(world, &params, &text("provider")).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &text("auto"),
            )
            .await?)
        {
            return Ok({
                let new_1 = NewDict::default();
                let mut each_2 =
                    Each::of(world, &world.call(&params, "items", Args::default()).await?).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let [part_4, part_5] = unpack(world, &thing_3).await?;
                    let k = part_4;
                    let v = part_5;
                    if !(!equal(world, &k, &text("provider")).await?) {
                        continue;
                    }
                    new_1.put(k.clone(), v.clone());
                }
                new_1.done()
            });
        }
        Ok(params.clone())
    })
}

/// `gateway.session_policy:_keeps_profile_route`
fn keeps_profile_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let picked = locals.take("picked");
        let config = locals.take("config");
        let profile_route_identity = world
            .look_up("gateway.session_route_identity:profile_route_identity")
            .await?;
        let resolved_route = world
            .look_up("gateway.session_route_identity:resolved_route")
            .await?;
        let held_id = world
            .call(
                &profile_route_identity,
                "__call__",
                Args::new([config.clone()]),
            )
            .await?;
        if (equal(world, &held_id, &text("auto")).await?)
            || !(world
                .is_instance(&picked, &world.name("builtins:str")?)
                .await?)
            || !(world
                .is_true(&world.call(&picked, "strip", Args::default()).await?)
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        Ok(Val::Bool(
            equal(
                world,
                &item(
                    world,
                    &world
                        .call(
                            &resolved_route,
                            "__call__",
                            Args::new([
                                {
                                    let new_1 = NewDict::default();
                                    new_1.put(text("provider"), picked.clone());
                                    new_1.done()
                                },
                                config.clone(),
                            ]),
                        )
                        .await?,
                    &Val::Int(0),
                )
                .await?,
                &held_id,
            )
            .await?,
        ))
    })
}

/// `gateway.session_policy:_with_entry_pick`
fn with_entry_pick(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.take("params");
        let config = locals.take("config");
        let configured_entry_key = world
            .look_up("gateway.session_route_identity:configured_entry_key")
            .await?;
        let profile_route_identity = world
            .look_up("gateway.session_route_identity:profile_route_identity")
            .await?;
        let picked = world
            .call(&params, "get", Args::new([text("provider")]))
            .await?;
        if !(world
            .is_instance(&picked, &world.name("builtins:str")?)
            .await?)
        {
            return Ok(params.clone());
        }
        let identity = world
            .call(
                &profile_route_identity,
                "__call__",
                Args::new([config.clone()]),
            )
            .await?;
        if equal(
            world,
            &world
                .call(
                    &world.call(&picked, "strip", Args::default()).await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("custom"),
        )
        .await?
        {
            let route_key = world
                .look_up("hermes_cli.runtime_provider_custom:_route_key")
                .await?;
            let routed_custom_identity = world
                .look_up("hermes_cli.runtime_provider_custom:routed_custom_identity")
                .await?;
            let [part_2, part_3] = unpack(
                world,
                &Val::tuple([
                    world
                        .call(&params, "get", Args::new([text("base_url")]))
                        .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&params, "get", Args::new([text("model")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                ]),
            )
            .await?;
            let url = part_2;
            let model = part_3;
            let own_url = world
                .call(
                    &route_key,
                    "__call__",
                    Args::new([item(
                        world,
                        &call(
                            world,
                            "gateway.session_policy:model_route",
                            Args::new([world
                                .call(&config, "get", Args::new([text("model")]))
                                .await?]),
                        )
                        .await?,
                        &Val::Int(1),
                    )
                    .await?]),
                )
                .await?;
            if (equal(world, &identity, &text("custom")).await?)
                && world.is_true(&own_url).await?
                && world
                    .is_true(&if !url.is_none() {
                        Val::Bool(
                            equal(
                                world,
                                &world
                                    .call(&route_key, "__call__", Args::new([url.clone()]))
                                    .await?,
                                &own_url,
                            )
                            .await?,
                        )
                    } else {
                        Val::Bool(
                            (equal(
                                world,
                                &world
                                    .call(
                                        &world.call(&model, "strip", Args::default()).await?,
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                                &world
                                    .call(
                                        &item(
                                            world,
                                            &call(
                                                world,
                                                "gateway.session_policy:profile_target",
                                                Args::new([config.clone()]),
                                            )
                                            .await?,
                                            &Val::Int(0),
                                        )
                                        .await?,
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                            )
                            .await?)
                                || !(world
                                    .is_true(
                                        &world
                                            .call(
                                                &routed_custom_identity,
                                                "__call__",
                                                Args::new([
                                                    Val::None,
                                                    model.clone(),
                                                    config.clone(),
                                                ]),
                                            )
                                            .await?,
                                    )
                                    .await?),
                        )
                    })
                    .await?
            {
                return Ok(params.clone());
            }
            let held = if world
                .is_true(
                    &world
                        .call(&identity, "startswith", Args::new([text("custom:")]))
                        .await?,
                )
                .await?
            {
                identity.clone()
            } else {
                Val::None
            };
            let healed = {
                let first_4 = world
                    .call(
                        &routed_custom_identity,
                        "__call__",
                        Args::new([url.clone(), model.clone(), config.clone()])
                            .with("held", held.clone()),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    if world
                        .is_true(
                            &world
                                .call(&identity, "startswith", Args::new([text("custom:")]))
                                .await?,
                        )
                        .await?
                        && url.is_none()
                    {
                        identity.clone()
                    } else {
                        Val::None
                    }
                }
            };
            if world.is_true(&healed).await?
                && (!equal(world, &healed, &identity).await?)
                && url.is_none()
                && (contains(world, &params, &text("api_key")).await?)
            {
                call(world, "gateway.session_policy:_refuse", Args::new([text("api_key"), { let mut shown_5 = String::new();
shown_5 += &shown(world, &healed, ' ', "").await?;
shown_5.push_str(" was chosen by model; name it with --provider or --base-url to use a launch key");
Val::from(shown_5) }])).await?;
            }
            return Ok(if world.is_true(&healed).await? {
                {
                    let new_6 = NewDict::default();
                    new_6.all(&params, world).await?;
                    new_6.put(text("provider"), healed.clone());
                    new_6.done()
                }
            } else {
                params.clone()
            });
        }
        if (equal(world, &identity, &text("auto")).await?)
            || (!equal(
                world,
                &world
                    .call(
                        &world.call(&picked, "strip", Args::default()).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &{
                    let first_7 = world
                        .call(
                            &configured_entry_key,
                            "__call__",
                            Args::new([identity.clone(), config.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        Val::None
                    }
                },
            )
            .await?)
        {
            return Ok(params.clone());
        }
        Ok({
            let new_8 = NewDict::default();
            new_8.all(&params, world).await?;
            new_8.put(text("provider"), identity.clone());
            new_8.done()
        })
    })
}

/// `gateway.session_policy:_unnamed_extension_toolsets`
fn unnamed_extension_toolsets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let explicit = locals.take("explicit");
        let requested = locals.take("requested");
        let config = locals.take("config");
        if world
            .is_true(
                &op(
                    world,
                    Op::And,
                    &set(world, vec![text("all"), text("*")]).await?,
                    &call(world, "builtins:set", Args::new([explicit.clone()])).await?,
                )
                .await?,
            )
            .await?
        {
            return call(world, "builtins:set", Args::default()).await;
        }
        let get_plugin_toolset_keys = world
            .look_up("tools.toolsets:_get_plugin_toolset_keys")
            .await?;
        let enabled_mcp_server_names = world
            .look_up("tools.toolsets:enabled_mcp_server_names")
            .await?;
        let toolsets = world.look_up("tools.toolsets:TOOLSETS").await?;
        let resolve_toolset = world.look_up("tools.toolsets:resolve_toolset").await?;
        let configured = if world
            .is_instance(
                &world
                    .call(&config, "get", Args::new([text("mcp_servers")]))
                    .await?,
                &world.name("builtins:dict")?,
            )
            .await?
        {
            world
                .call(&config, "get", Args::new([text("mcp_servers")]))
                .await?
        } else {
            NewDict::default().done()
        };
        let named = op(
            world,
            Op::Or,
            &call(world, "builtins:set", Args::new([explicit.clone()])).await?,
            &set(world, {
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &explicit).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let n = thing_3;
                    if !(world
                        .is_true(
                            &world
                                .call(&n, "startswith", Args::new([text("mcp-")]))
                                .await?,
                        )
                        .await?
                        && (!contains(world, &configured, &n).await?))
                    {
                        continue;
                    }
                    all_1.push(
                        item(
                            world,
                            &n,
                            &slice(world, Val::Int(4), Val::None, Val::None).await?,
                        )
                        .await?,
                    );
                }
                all_1
            })
            .await?,
        )
        .await?;
        let plugin_keys = world
            .call(&get_plugin_toolset_keys, "__call__", Args::default())
            .await?;
        let covered = set(world, {
            let mut all_4 = Vec::new();
            let mut each_5 = Each::of(
                world,
                &op(
                    world,
                    Op::And,
                    &plugin_keys,
                    &call(world, "builtins:set", Args::new([toolsets.clone()])).await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                let k = thing_6;
                if !(ordered(
                    world,
                    &call(
                        world,
                        "builtins:set",
                        Args::new([world
                            .call(&resolve_toolset, "__call__", Args::new([k.clone()]))
                            .await?]),
                    )
                    .await?,
                    &requested,
                    std::cmp::Ordering::is_le,
                )
                .await?)
                {
                    continue;
                }
                all_4.push(k.clone());
            }
            all_4
        })
        .await?;
        op(
            world,
            Op::Sub,
            &op(
                world,
                Op::Sub,
                &op(
                    world,
                    Op::Or,
                    &plugin_keys,
                    &world
                        .call(
                            &enabled_mcp_server_names,
                            "__call__",
                            Args::new([config.clone()]),
                        )
                        .await?,
                )
                .await?,
                &named,
            )
            .await?,
            &covered,
        )
        .await
    })
}

/// `gateway.session_policy:_in_coding_workspace`
fn in_coding_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let source = locals.take("source");
        let cwd = locals.take("cwd");
        let in_focus_workspace = world
            .look_up("agent.coding_context:in_focus_workspace")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &in_focus_workspace,
                        "__call__",
                        Args::default()
                            .with(
                                "platform",
                                item(
                                    world,
                                    &world.look_up("gateway.session_policy:SURFACES").await?,
                                    &source,
                                )
                                .await?,
                            )
                            .with("cwd", cwd.clone())
                            .with("config", config.clone()),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("gateway.session_policy:logger").await?, "debug", Args::new([text("coding posture detection failed for %s; keeping the profile default"), cwd.clone()]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(Val::Bool(false)));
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

/// `gateway.session_policy:render_launch_skills`
fn render_launch_skills(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let params = locals.take("params");
        let session_id = locals.take("session_id");
        let skills = call(
            world,
            "gateway.session_policy:launch_skills",
            Args::new([params.clone()]),
        )
        .await?;
        if !world.is_true(&skills).await? {
            return Ok(Val::None);
        }
        let build_preloaded_skills_prompt = world
            .look_up("agent.skill_commands:build_preloaded_skills_prompt")
            .await?;
        let format_missing_skills = world
            .look_up("agent.skill_commands:format_missing_skills")
            .await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &world
                .call(
                    &build_preloaded_skills_prompt,
                    "__call__",
                    Args::new([skills.clone()]).with("task_id", session_id.clone()),
                )
                .await?,
        )
        .await?;
        let prompt = part_1;
        let loaded = part_2;
        let missing = part_3;
        if !world.is_true(&loaded).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:AuthorityRefusal",
                    Args::new([text("unknown_skill")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&missing).await? {
            let logging = world.look_up("logging").await?;
            world
                .call(
                    &world
                        .call(
                            &logging,
                            "getLogger",
                            Args::new([text("gateway.session_policy")]),
                        )
                        .await?,
                    "warning",
                    Args::new([
                        text("Skipping %s for session %s; continuing with: %s"),
                        world
                            .call(
                                &format_missing_skills,
                                "__call__",
                                Args::new([missing.clone()]),
                            )
                            .await?,
                        session_id.clone(),
                        world
                            .call(&text(", "), "join", Args::new([loaded.clone()]))
                            .await?,
                    ]),
                )
                .await?;
        }
        Ok({
            let first_4 = prompt.clone();
            if world.is_true(&first_4).await? {
                first_4
            } else {
                Val::None
            }
        })
    })
}

/// `gateway.session_policy:register_worker_hooks`
fn register_worker_hooks(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        if world
            .is_true(&world.get(&policy, "ignore_user_config").await?)
            .await?
        {
            return Ok(Val::None);
        }
        let kanban = {
            let first_1 = call(
                world,
                "json:loads",
                Args::new([{
                    let first_2 = world.get(&policy, "kanban_json").await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("null")
                    }
                }]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let accept = Val::Bool(
            matches!(
                world
                    .call(
                        &call(
                            world,
                            "json:loads",
                            Args::new([world.get(&policy, "request_json").await?])
                        )
                        .await?,
                        "get",
                        Args::new([text("accept_hooks")])
                    )
                    .await?,
                Val::Bool(true)
            ) || matches!(
                world
                    .call(&kanban, "get", Args::new([text("accept_hooks")]))
                    .await?,
                Val::Bool(true)
            ),
        );
        let register_outbound_webhooks = world
            .look_up("agent.outbound_webhooks:register_from_config")
            .await?;
        let register_from_config = world
            .look_up("agent.shell_hooks:register_from_config")
            .await?;
        let config = world.call(&policy, "config", Args::default()).await?;
        world
            .call(
                &register_from_config,
                "__call__",
                Args::new([config.clone()]).with("accept_hooks", accept.clone()),
            )
            .await?;
        world
            .call(
                &register_outbound_webhooks,
                "__call__",
                Args::new([config.clone()]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_policy:bind_launch_key`
fn bind_launch_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let mut policy = locals.take("policy");
        let mut api_key = locals.take("api_key");
        let mut config_secrets = locals.take("config_secrets");
        let owner_key = locals.take("owner_key");
        let client_request = locals.take("client_request");
        let replace = world.look_up("dataclasses:replace").await?;
        let hmac = world.look_up("hmac").await?;
        let private_key = world
            .look_up("gateway.session_local_mcp:PRIVATE_KEY")
            .await?;
        let bind_editor_mcp = world
            .look_up("gateway.session_local_mcp:bind_editor_mcp")
            .await?;
        config_secrets = call(
            world,
            "builtins:dict",
            Args::new([{
                let first_1 = config_secrets.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        policy = world
            .call(
                &bind_editor_mcp,
                "__call__",
                Args::new([
                    authority.clone(),
                    session_id.clone(),
                    policy.clone(),
                    world
                        .call(
                            &config_secrets,
                            "pop",
                            Args::new([private_key.clone(), Val::None]),
                        )
                        .await?,
                ]),
            )
            .await?;
        if api_key.is_none() && !world.is_true(&config_secrets).await? {
            return world
                .call(
                    &replace,
                    "__call__",
                    Args::new([policy.clone()])
                        .with("credential_ref", Val::None)
                        .with("config_secret_ref", Val::None),
                )
                .await;
        }
        let mut keys = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), text("_local_launch_keys"), Val::None]),
        )
        .await?;
        if keys.is_none() {
            let value_2 = NewDict::default().done();
            keys = value_2.clone();
            world
                .set(&authority, "_local_launch_keys", value_2.clone())
                .await?;
        }
        let ref_ = {
            let mut shown_3 = String::new();
            shown_3 += &shown(world, &world.get(&authority, "instance_id").await?, ' ', "").await?;
            shown_3.push_str(":");
            shown_3 += &shown(world, &world.get(&authority, "epoch").await?, ' ', "").await?;
            shown_3.push_str(":");
            shown_3 += &shown(world, &session_id, ' ', "").await?;
            Val::from(shown_3)
        };
        let old = world.call(&keys, "get", Args::new([ref_.clone()])).await?;
        let mut owners = call(
            world,
            "builtins:getattr",
            Args::new([
                authority.clone(),
                text("_local_owner_key_requests"),
                Val::None,
            ]),
        )
        .await?;
        if owners.is_none() {
            let value_4 = NewDict::default().done();
            owners = value_4.clone();
            world
                .set(&authority, "_local_owner_key_requests", value_4.clone())
                .await?;
        }
        if world.is_true(&owner_key).await?
            && !api_key.is_none()
            && !old.is_none()
            && (contains(world, &owners, &ref_).await?)
        {
            let same_create_retry = world
                .look_up("session_rules.local_create:same_create_retry")
                .await?;
            api_key = if world
                .is_true(
                    &world
                        .call(
                            &same_create_retry,
                            "__call__",
                            Args::new([
                                item(world, &owners, &ref_).await?,
                                world.get(&policy, "request_json").await?,
                                {
                                    let first_5 = client_request.clone();
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                            ]),
                        )
                        .await?,
                )
                .await?
            {
                old.clone()
            } else {
                api_key.clone()
            };
        }
        if !api_key.is_none()
            && !old.is_none()
            && !(world
                .is_true(
                    &world
                        .call(
                            &hmac,
                            "compare_digest",
                            Args::new([old.clone(), api_key.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        let mut configs = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), text("_local_config_secrets"), Val::None]),
        )
        .await?;
        if configs.is_none() {
            let value_6 = NewDict::default().done();
            configs = value_6.clone();
            world
                .set(&authority, "_local_config_secrets", value_6.clone())
                .await?;
        }
        let mut config_ref = ref_.clone();
        if world.is_true(&config_secrets).await?
            && (!call(
                world,
                "builtins:getattr",
                Args::new([authority.clone(), text("persistence"), Val::None]),
            )
            .await?
            .is_none())
        {
            let config_reference = world
                .look_up("gateway.session_policy_credentials:config_reference")
                .await?;
            config_ref = world
                .call(
                    &config_reference,
                    "__call__",
                    Args::new([
                        authority.clone(),
                        session_id.clone(),
                        policy.clone(),
                        config_secrets.clone(),
                    ]),
                )
                .await?;
        }
        if (contains(world, &configs, &config_ref).await?)
            && (!equal(
                world,
                &item(world, &configs, &config_ref).await?,
                &config_secrets,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        if world.is_true(&config_secrets).await? {
            put_item(
                world,
                &configs,
                &config_ref,
                call(world, "builtins:dict", Args::new([config_secrets.clone()])).await?,
            )
            .await?;
        }
        if !api_key.is_none() && old.is_none() && world.is_true(&owner_key).await? {
            put_item(world, &owners, &ref_, {
                let new_7 = NewDict::default();
                let mut each_8 = Each::of(
                    world,
                    &Val::tuple([
                        text("request_json"),
                        text("client_env_json"),
                        text("client_env_rules_json"),
                    ]),
                )
                .await?;
                while let Some(thing_9) = each_8.next(world).await? {
                    let k = thing_9;
                    new_7.put(
                        k.clone(),
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([policy.clone(), k.clone()]),
                        )
                        .await?,
                    );
                }
                new_7.done()
            })
            .await?;
        }
        if !api_key.is_none() {
            put_item(world, &keys, &ref_, api_key.clone()).await?;
        }
        let fingerprint_secret_value = world
            .look_up("agent.credential_persistence:fingerprint_secret_value")
            .await?;
        world
            .call(
                &replace,
                "__call__",
                Args::new([policy.clone()])
                    .with(
                        "credential_ref",
                        if !api_key.is_none() {
                            {
                                let mut shown_10 = String::new();
                                shown_10 += &shown(world, &ref_, ' ', "").await?;
                                shown_10.push_str("#");
                                shown_10 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &fingerprint_secret_value,
                                            "__call__",
                                            Args::new([api_key.clone()]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_10)
                            }
                        } else {
                            Val::None
                        },
                    )
                    .with(
                        "config_secret_ref",
                        if world.is_true(&config_secrets).await? {
                            config_ref.clone()
                        } else {
                            Val::None
                        },
                    ),
            )
            .await
    })
}

/// `gateway.session_policy:rebind_launch_key`
fn rebind_launch_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session = locals.take("session");
        let api_key = locals.take("api_key");
        let hmac = world.look_up("hmac").await?;
        let fingerprint_secret_value = world
            .look_up("agent.credential_persistence:fingerprint_secret_value")
            .await?;
        let platform = world.look_up("gateway.config:Platform").await?;
        if !(world
            .is_instance(&api_key, &world.name("builtins:str")?)
            .await?)
            || !(world
                .is_true(&world.call(&api_key, "strip", Args::default()).await?)
                .await?)
        {
            call(
                world,
                "gateway.session_policy:_refuse",
                Args::new([text("api_key"), text("must be a non-empty string")]),
            )
            .await?;
        }
        let source = world
            .get(
                &item(
                    world,
                    &world.get(&authority, "sessions").await?,
                    &world.get(&session, "session_id").await?,
                )
                .await?,
                "source",
            )
            .await?;
        if source.is_none()
            || (!equal(
                world,
                &world.get(&source, "platform").await?,
                &world.get(&platform, "LOCAL").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        let authority_persistence = world
            .look_up("gateway.session_persistence:authority_persistence")
            .await?;
        let ref_ = world
            .get(
                &call(
                    world,
                    "gateway.session_policy:restore_policy",
                    Args::new([world
                        .get(
                            &world
                                .call(
                                    &world
                                        .get(
                                            &world
                                                .call(
                                                    &authority_persistence,
                                                    "__call__",
                                                    Args::new([authority.clone()]),
                                                )
                                                .await?,
                                            "bindings",
                                        )
                                        .await?,
                                    "receipt",
                                    Args::new([world.get(&session, "session_id").await?]),
                                )
                                .await?,
                            "policy",
                        )
                        .await?]),
                )
                .await?,
                "credential_ref",
            )
            .await?;
        if ref_.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        let mut keys = call(
            world,
            "builtins:getattr",
            Args::new([authority.clone(), text("_local_launch_keys"), Val::None]),
        )
        .await?;
        if keys.is_none() {
            let value_1 = NewDict::default().done();
            keys = value_1.clone();
            world
                .set(&authority, "_local_launch_keys", value_1.clone())
                .await?;
        }
        let held = world
            .call(
                &keys,
                "get",
                Args::new([call(
                    world,
                    "gateway.session_policy:_key_slot",
                    Args::new([ref_.clone()]),
                )
                .await?]),
            )
            .await?;
        if !held.is_none() {
            if !(world
                .is_true(
                    &world
                        .call(
                            &hmac,
                            "compare_digest",
                            Args::new([held.clone(), api_key.clone()]),
                        )
                        .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:AuthorityRefusal",
                        Args::new([text("admission_conflict")]),
                    )
                    .await?,
                )
                .await);
            }
            return Ok(Val::None);
        }
        let mut _unused = Val::None;
        let [part_2, part_3, part_4] = unpack(
            world,
            &world
                .call(&ref_, "partition", Args::new([text("#")]))
                .await?,
        )
        .await?;
        _unused = part_2;
        _unused = part_3;
        let fingerprint = part_4;
        if !world.is_true(&fingerprint).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &hmac,
                            "compare_digest",
                            Args::new([fingerprint.clone(), {
                                let first_5 = world
                                    .call(
                                        &fingerprint_secret_value,
                                        "__call__",
                                        Args::new([api_key.clone()]),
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
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:AuthorityRefusal",
                    Args::new([text("admission_conflict")]),
                )
                .await?,
            )
            .await);
        }
        let new_6 = api_key.clone();
        put_item(
            world,
            &keys,
            &call(
                world,
                "gateway.session_policy:_key_slot",
                Args::new([ref_.clone()]),
            )
            .await?,
            new_6,
        )
        .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_policy:_secret_refs`
fn secret_refs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let retired = locals.take("retired");
        let platform = world.look_up("gateway.config:Platform").await?;
        let sources = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &world
                    .call(
                        &world.get(&authority, "sessions").await?,
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let sid = part_4;
                let live = part_5;
                if !(!contains(world, &retired, &sid).await?) {
                    continue;
                }
                all_1.push(world.get(&live, "source").await?);
            }
            all_1
        });
        let chats = set(world, {
            let mut all_6 = Vec::new();
            let mut each_7 = Each::of(world, &sources).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let source = thing_8;
                if !(!source.is_none()
                    && (equal(
                        world,
                        &world.get(&source, "platform").await?,
                        &world.get(&platform, "LOCAL").await?,
                    )
                    .await?))
                {
                    continue;
                }
                all_6.push(world.get(&source, "chat_id").await?);
            }
            all_6
        })
        .await?;
        world
            .call(
                &chats,
                "update",
                Args::new([list({
                    let mut all_9 = Vec::new();
                    let mut each_10 = Each::of(
                        world,
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([authority.clone(), text("retired_local"), Val::tuple([])]),
                        )
                        .await?,
                    )
                    .await?;
                    while let Some(thing_11) = each_10.next(world).await? {
                        let sid = thing_11;
                        if !(!contains(world, &retired, &sid).await?) {
                            continue;
                        }
                        all_9.push(sid.clone());
                    }
                    all_9
                })]),
            )
            .await?;
        let pending = call(
            world,
            "builtins:getattr",
            Args::new([
                authority.clone(),
                text("_pending_branch_policies"),
                NewDict::default().done(),
            ]),
        )
        .await?;
        if !world.is_true(&chats).await? && !world.is_true(&pending).await? {
            return call(world, "builtins:set", Args::default()).await;
        }
        let local_adapter_map = world
            .look_up("gateway.session_local_recovery:local_adapter_map")
            .await?;
        let policies = {
            let first_12 = call(
                world,
                "builtins:getattr",
                Args::new([
                    world
                        .call(
                            &world
                                .call(
                                    &local_adapter_map,
                                    "__call__",
                                    Args::new([authority.clone()]),
                                )
                                .await?,
                            "get",
                            Args::new([world.get(&platform, "LOCAL").await?]),
                        )
                        .await?,
                    text("policies"),
                    Val::None,
                ]),
            )
            .await?;
            if world.is_true(&first_12).await? {
                first_12
            } else {
                NewDict::default().done()
            }
        };
        let refs = call(world, "builtins:set", Args::default()).await?;
        let mut each_13 = Each::of(
            world,
            &call(
                world,
                "builtins:filter",
                Args::new([
                    Val::None,
                    Val::tuple({
                        let mut all_15 = Vec::new();
                        all_15.extend(
                            world
                                .items(
                                    &call(
                                        world,
                                        "builtins:map",
                                        Args::new([
                                            world.get(&policies, "get").await?,
                                            chats.clone(),
                                        ]),
                                    )
                                    .await?,
                                )
                                .await?,
                        );
                        all_15.extend(
                            world
                                .items(&world.call(&pending, "values", Args::default()).await?)
                                .await?,
                        );
                        all_15
                    }),
                ]),
            )
            .await?,
        )
        .await?;
        while let Some(thing_14) = each_13.next(world).await? {
            let policy = thing_14;
            world
                .call(
                    &refs,
                    "update",
                    Args::new([list({
                        let mut all_16 = Vec::new();
                        let mut each_17 = Each::of(
                            world,
                            &Val::tuple([
                                {
                                    let first_19 = world.get(&policy, "credential_ref").await?;
                                    if world.is_true(&first_19).await? {
                                        call(
                                            world,
                                            "gateway.session_policy:_key_slot",
                                            Args::new([world
                                                .get(&policy, "credential_ref")
                                                .await?]),
                                        )
                                        .await?
                                    } else {
                                        first_19
                                    }
                                },
                                world.get(&policy, "config_secret_ref").await?,
                            ]),
                        )
                        .await?;
                        while let Some(thing_18) = each_17.next(world).await? {
                            let ref_ = thing_18;
                            if !world.is_true(&ref_).await? {
                                continue;
                            }
                            all_16.push(ref_.clone());
                        }
                        all_16
                    })]),
                )
                .await?;
        }
        Ok(refs.clone())
    })
}

/// `gateway.session_policy:launch_key`
fn launch_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let policy = locals.take("policy");
        if world.get(&policy, "credential_ref").await?.is_none() {
            return Ok(Val::None);
        }
        let value = world
            .call(
                &call(
                    world,
                    "builtins:getattr",
                    Args::new([
                        authority.clone(),
                        text("_local_launch_keys"),
                        NewDict::default().done(),
                    ]),
                )
                .await?,
                "get",
                Args::new([call(
                    world,
                    "gateway.session_policy:_key_slot",
                    Args::new([world.get(&policy, "credential_ref").await?]),
                )
                .await?]),
            )
            .await?;
        if value.is_none() {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:AuthorityRefusal",
                    Args::new([text("launch_credentials_unavailable")]),
                )
                .await?,
            )
            .await);
        }
        Ok(value.clone())
    })
}

/// `gateway.session_policy:route_launch_key`
fn route_launch_key(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let policy = locals.take("policy");
        let config = locals.take("config");
        let bound = call(
            world,
            "gateway.session_policy:present_sections",
            Args::new([call(
                world,
                "json:loads",
                Args::new([world.get(&policy, "config_json").await?]),
            )
            .await?]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "gateway.session_policy:bound_route_holds",
                    Args::new([
                        world
                            .call(&bound, "get", Args::new([text("model")]))
                            .await?,
                        bound.clone(),
                        world
                            .call(&config, "get", Args::new([text("model")]))
                            .await?,
                        config.clone(),
                    ]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        call(
            world,
            "gateway.session_policy:launch_key",
            Args::new([authority.clone(), policy.clone()]),
        )
        .await
    })
}

/// `gateway.session_policy:_adopt_stored_policy`
fn adopt_stored_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(data.clone());
        }
        let unknown = call(
            world,
            "builtins:tuple",
            Args::new([call(
                world,
                "builtins:sorted",
                Args::new([op(
                    world,
                    Op::Sub,
                    &call(world, "builtins:set", Args::new([data.clone()])).await?,
                    &world
                        .look_up("gateway.session_policy:_POLICY_FIELDS")
                        .await?,
                )
                .await?]),
            )
            .await?]),
        )
        .await?;
        if !world.is_true(&unknown).await? {
            return Ok(data.clone());
        }
        if !contains(
            world,
            &world
                .look_up("gateway.session_policy:_ADOPTED_KEY_SETS")
                .await?,
            &unknown,
        )
        .await?
        {
            world
                .call(
                    &world
                        .look_up("gateway.session_policy:_ADOPTED_KEY_SETS")
                        .await?,
                    "add",
                    Args::new([unknown.clone()]),
                )
                .await?;
            world.call(&world.look_up("gateway.session_policy:logger").await?, "warning", Args::new([text("restore_policy: adopting a stored receipt whose keys this build dropped: %s"), world.call(&text(", "), "join", Args::new([unknown.clone()])).await?])).await?;
        }
        Ok({
            let new_1 = NewDict::default();
            let mut each_2 =
                Each::of(world, &world.call(&data, "items", Args::default()).await?).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let [part_4, part_5] = unpack(world, &thing_3).await?;
                let key = part_4;
                let value = part_5;
                if !(contains(
                    world,
                    &world
                        .look_up("gateway.session_policy:_POLICY_FIELDS")
                        .await?,
                    &key,
                )
                .await?)
                {
                    continue;
                }
                new_1.put(key.clone(), value.clone());
            }
            new_1.done()
        })
    })
}

/// `gateway.session_policy:_stored_policy`
fn stored_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        if !(world
            .is_instance(&data, &world.name("builtins:dict")?)
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:_policy_refused",
                    Args::new([text("policy"), text("the stored policy is not an object")]),
                )
                .await?,
            )
            .await);
        }
        let stored = call(
            world,
            "gateway.session_policy:_adopt_stored_policy",
            Args::new([data.clone()]),
        )
        .await?;
        let missing = call(
            world,
            "builtins:sorted",
            Args::new([op(
                world,
                Op::Sub,
                &world
                    .look_up("gateway.session_policy:_REQUIRED_POLICY_FIELDS")
                    .await?,
                &call(world, "builtins:set", Args::new([stored.clone()])).await?,
            )
            .await?]),
        )
        .await?;
        if world.is_true(&missing).await? {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:_policy_refused",
                    Args::new([
                        item(world, &missing, &Val::Int(0)).await?,
                        text("the stored policy has no value for this required field"),
                    ]),
                )
                .await?,
            )
            .await);
        }
        call(
            world,
            "gateway.session_policy:LocalSessionPolicy",
            Args::default().all_named(&stored, world).await?,
        )
        .await
    })
}

/// `gateway.session_policy:_check_stored_surface`
fn check_stored_surface(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let is_forward_policy = world
            .look_up("gateway.session_a2a:is_forward_policy")
            .await?;
        if !(world
            .is_instance(
                &world.get(&policy, "source").await?,
                &world.name("builtins:str")?,
            )
            .await?)
            || !(world
                .is_instance(
                    &world.get(&policy, "platform").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:_policy_refused",
                    Args::new([
                        text("source"),
                        text("the stored source/platform is not a pair of names"),
                    ]),
                )
                .await?,
            )
            .await);
        }
        let surfaces = {
            let new_1 = NewDict::default();
            new_1
                .all(
                    &world.look_up("gateway.session_policy:SURFACES").await?,
                    world,
                )
                .await?;
            new_1.put(text("cron"), text("cron"));
            new_1.put(text("kanban"), text("cli"));
            new_1.put(text("bot_room"), text("bot_room"));
            new_1.done()
        };
        let source_ok = {
            let first_5 = Val::Bool(
                (contains(world, &surfaces, &world.get(&policy, "source").await?).await?)
                    && (equal(
                        world,
                        &world.get(&policy, "platform").await?,
                        &item(world, &surfaces, &world.get(&policy, "source").await?).await?,
                    )
                    .await?),
            );
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::Bool(
                    (equal(world, &world.get(&policy, "source").await?, &text("local")).await?)
                        && (contains(
                            world,
                            &set(world, {
                                let mut all_2 = Vec::new();
                                let mut each_3 = Each::of(
                                    world,
                                    &world
                                        .look_up("gateway.session_policy:STORED_AS_LOCAL")
                                        .await?,
                                )
                                .await?;
                                while let Some(thing_4) = each_3.next(world).await? {
                                    let name = thing_4;
                                    all_2.push(
                                        item(
                                            world,
                                            &world
                                                .look_up("gateway.session_policy:SURFACES")
                                                .await?,
                                            &name,
                                        )
                                        .await?,
                                    );
                                }
                                all_2
                            })
                            .await?,
                            &world.get(&policy, "platform").await?,
                        )
                        .await?),
                )
            }
        };
        if !(world
            .is_true(
                &world
                    .call(&is_forward_policy, "__call__", Args::new([policy.clone()]))
                    .await?,
            )
            .await?)
            && !world.is_true(&source_ok).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_policy:_policy_refused",
                    Args::new([text("source"), {
                        let mut shown_6 = String::new();
                        shown_6.push_str("stored source/platform ");
                        shown_6 +=
                            &shown(world, &world.get(&policy, "source").await?, ' ', "").await?;
                        shown_6.push_str("/");
                        shown_6 +=
                            &shown(world, &world.get(&policy, "platform").await?, ' ', "").await?;
                        shown_6.push_str(" is not a known surface pair");
                        Val::from(shown_6)
                    }]),
                )
                .await?,
            )
            .await);
        }
        Ok(Val::None)
    })
}

/// `gateway.session_policy:restore_policy`
fn restore_policy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let data = locals.take("data");
        let mut exc = Val::None;
        let mut done_1 = block(async {
            let policy = call(
                world,
                "gateway.session_policy:_stored_policy",
                Args::new([data.clone()]),
            )
            .await?;
            call(
                world,
                "gateway.session_policy:_check_stored_surface",
                Args::new([policy.clone()]),
            )
            .await?;
            if !(world
                .is_instance(
                    &world.get(&policy, "cwd").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
                || !(world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_policy:_stored_cwd_is_absolute",
                            Args::new([world.get(&policy, "cwd").await?]),
                        )
                        .await?,
                    )
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("cwd"),
                            text("the stored working directory is missing or not absolute"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if (!contains(
                world,
                &Val::tuple([Val::None, text("")]),
                &world.get(&policy, "model").await?,
            )
            .await?)
                && (!(world
                    .is_instance(
                        &world.get(&policy, "model").await?,
                        &world.name("builtins:str")?,
                    )
                    .await?)
                    || !(world
                        .is_true(
                            &world
                                .call(
                                    &world.get(&policy, "model").await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?))
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([text("model"), text("the stored model is not a model name")]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_instance(
                    &world.get(&policy, "toolsets").await?,
                    &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
                )
                .await?)
                || {
                    let mut found_2 = false;
                    let mut each_4 =
                        Each::of(world, &world.get(&policy, "toolsets").await?).await?;
                    'search_3: while let Some(thing_5) = each_4.next(world).await? {
                        let name_2 = thing_5;
                        if (!(world
                            .is_instance(&name_2, &world.name("builtins:str")?)
                            .await?))
                        {
                            found_2 = true;
                            break 'search_3;
                        }
                    }
                    found_2
                }
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("toolsets"),
                            text("the stored toolsets are not a list of names"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&policy, "safe_mode").await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            )) || (!is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&policy, "ignore_user_config").await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            )) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            if !is_same(
                                &call(
                                    world,
                                    "builtins:type",
                                    Args::new([world.get(&policy, "safe_mode").await?]),
                                )
                                .await?,
                                &world.name("builtins:bool")?,
                            ) {
                                text("safe_mode")
                            } else {
                                text("ignore_user_config")
                            },
                            text("the stored flag is not a boolean"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_instance(
                    &world.get(&policy, "skills_prompt").await?,
                    &Val::tuple([
                        world.name("builtins:str")?,
                        call(world, "builtins:type", Args::new([Val::None])).await?,
                    ]),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("skills_prompt"),
                            text("the stored skills prompt is not a string"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&policy, "coding_posture").await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            ) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("coding_posture"),
                            text("the stored flag is not a boolean"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_policy:_valid_client_env",
                        Args::new([world.get(&policy, "client_env_json").await?]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("client_env_json"),
                            text("the stored client environment map is malformed"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !is_same(
                &call(
                    world,
                    "builtins:type",
                    Args::new([world.get(&policy, "client_env_remote").await?]),
                )
                .await?,
                &world.name("builtins:bool")?,
            ) {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("client_env_remote"),
                            text("the stored flag is not a boolean"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_policy:_valid_client_env",
                        Args::new([
                            world.get(&policy, "client_env_rules_json").await?,
                            world.name("builtins:list")?,
                        ]),
                    )
                    .await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("client_env_rules_json"),
                            text("the stored client environment rules are malformed"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if !(world
                .is_instance(
                    &world.get(&policy, "edit_approval_policy").await?,
                    &world.name("builtins:str")?,
                )
                .await?)
                || (!contains(
                    world,
                    &world
                        .look_up("gateway.session_policy:EDIT_APPROVAL_POLICIES")
                        .await?,
                    &world.get(&policy, "edit_approval_policy").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("edit_approval_policy"),
                            text("the stored edit approval policy is unknown"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if (!equal(
                world,
                &world.get(&policy, "edit_approval_policy").await?,
                &text("ask"),
            )
            .await?)
                && (!contains(
                    world,
                    &set(
                        world,
                        vec![
                            Val::tuple([text("acp"), text("acp")]),
                            Val::tuple([text("local"), text("acp")]),
                        ],
                    )
                    .await?,
                    &Val::tuple([
                        world.get(&policy, "source").await?,
                        world.get(&policy, "platform").await?,
                    ]),
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("edit_approval_policy"),
                            text("only an acp receipt may store a non-ask edit approval policy"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            if world
                .is_true(&world.get(&policy, "safe_mode").await?)
                .await?
                && !(world
                    .is_true(&world.get(&policy, "ignore_user_config").await?)
                    .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("safe_mode"),
                            text("safe mode requires ignore_user_config"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            let replace = world.look_up("dataclasses:replace").await?;
            let mut value = Val::None;
            let mut each_6 = Each::of(
                world,
                &Val::tuple([
                    text("config_json"),
                    text("request_json"),
                    text("terminal_json"),
                ]),
            )
            .await?;
            while let Some(thing_7) = each_6.next(world).await? {
                let name = thing_7;
                let mut done_8 = block(async {
                    value = call(
                        world,
                        "json:loads",
                        Args::new([call(
                            world,
                            "builtins:getattr",
                            Args::new([policy.clone(), name.clone()]),
                        )
                        .await?]),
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
                            world.name("builtins:TypeError")?,
                            world.name("builtins:ValueError")?,
                        ]),
                    )
                    .await?
                    {
                        exc = Val::from(error_9.clone());
                        done_8 = block(async {
                            return Err(raised_from(
                                world,
                                &call(
                                    world,
                                    "gateway.session_policy:_policy_refused",
                                    Args::new([
                                        name.clone(),
                                        text("the stored policy object is not valid JSON"),
                                    ]),
                                )
                                .await?,
                                &exc,
                            )
                            .await);
                        })
                        .await;
                    }
                }
                match done_8? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    Flow::Break => break,
                    Flow::Continue => continue,
                }
                if !(world
                    .is_instance(&value, &world.name("builtins:dict")?)
                    .await?)
                {
                    return Err(raised(
                        world,
                        &call(
                            world,
                            "gateway.session_policy:_policy_refused",
                            Args::new([
                                name.clone(),
                                text("the stored policy object is not a JSON object"),
                            ]),
                        )
                        .await?,
                    )
                    .await);
                }
            }
            let terminal = call(
                world,
                "json:loads",
                Args::new([world.get(&policy, "terminal_json").await?]),
            )
            .await?;
            if world
                .is_true(
                    &call(
                        world,
                        "gateway.session_policy:terminal_uses_host_cwd",
                        Args::new([terminal.clone()]),
                    )
                    .await?,
                )
                .await?
                && (!equal(
                    world,
                    &world
                        .call(&terminal, "get", Args::new([text("TERMINAL_CWD")]))
                        .await?,
                    &world.get(&policy, "cwd").await?,
                )
                .await?)
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_policy:_policy_refused",
                        Args::new([
                            text("terminal_json"),
                            text("TERMINAL_CWD does not match the stored cwd"),
                        ]),
                    )
                    .await?,
                )
                .await);
            }
            let source =
                if equal(world, &world.get(&policy, "source").await?, &text("local")).await? {
                    item(
                        world,
                        &world
                            .look_up("gateway.session_policy:_LABEL_FOR_PLATFORM")
                            .await?,
                        &world.get(&policy, "platform").await?,
                    )
                    .await?
                } else {
                    world.get(&policy, "source").await?
                };
            return Ok(Flow::Return(
                world
                    .call(
                        &replace,
                        "__call__",
                        Args::new([policy.clone()])
                            .with("source", source.clone())
                            .with(
                                "toolsets",
                                call(
                                    world,
                                    "builtins:tuple",
                                    Args::new([world.get(&policy, "toolsets").await?]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_10) = &done_1 {
            let error_10 = error_10.clone();
            if takes(
                world,
                &error_10,
                &world
                    .look_up("gateway.session_policy:AuthorityRefusal")
                    .await?,
            )
            .await?
            {
                done_1 = block(async {
                    return Err(error_10.clone());
                })
                .await;
            } else if takes(
                world,
                &error_10,
                &Val::tuple([
                    world.name("builtins:KeyError")?,
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                exc = Val::from(error_10.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "gateway.session_policy:AuthorityRefusal",
                            Args::new([text("storage_unavailable")]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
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

/// `gateway.session_policy:_valid_client_env`
fn valid_client_env(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let kind = locals.take("kind");
        if value.is_none() {
            return Ok(Val::Bool(true));
        }
        let mut env = Val::None;
        let mut done_1 = block(async {
            env = if world
                .is_instance(&value, &world.name("builtins:str")?)
                .await?
            {
                call(world, "json:loads", Args::new([value.clone()])).await?
            } else {
                Val::None
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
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
        Ok({
            let first_13 = Val::Bool(
                world
                    .is_instance(&env, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_13).await? {
                Val::Bool({
                    let mut found_3 = true;
                    let mut each_5 =
                        Each::of(world, &world.call(&env, "items", Args::default()).await?).await?;
                    'search_4: while let Some(thing_6) = each_5.next(world).await? {
                        let [part_7, part_8] = unpack(world, &thing_6).await?;
                        let k = part_7;
                        let v = part_8;
                        if !(world.is_instance(&k, &world.name("builtins:str")?).await?
                            && world.is_instance(&v, &kind).await?
                            && ((is_same(&kind, &world.name("builtins:str")?)) || {
                                let mut found_9 = true;
                                let mut each_11 = Each::of(world, &v).await?;
                                'search_10: while let Some(thing_12) = each_11.next(world).await? {
                                    let item_ = thing_12;
                                    if !(world
                                        .is_instance(&item_, &world.name("builtins:str")?)
                                        .await?)
                                    {
                                        found_9 = false;
                                        break 'search_10;
                                    }
                                }
                                found_9
                            }))
                        {
                            found_3 = false;
                            break 'search_4;
                        }
                    }
                    found_3
                })
            } else {
                first_13
            }
        })
    })
}

/// `gateway.session_policy:local_desktop_turn`
fn local_desktop_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let source = locals.take("source");
        let scope = locals.take("scope");
        let platform = world.look_up("gateway.config:Platform").await?;
        let mut policy = Val::None;
        if equal(
            world,
            &call(
                world,
                "builtins:getattr",
                Args::new([source.clone(), text("platform"), Val::None]),
            )
            .await?,
            &world.get(&platform, "LOCAL").await?,
        )
        .await?
        {
            policy = world
                .call(
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world
                                .call(&runner, "_adapter_for_source", Args::new([source.clone()]))
                                .await?,
                            text("policies"),
                            NewDict::default().done(),
                        ]),
                    )
                    .await?,
                    "get",
                    Args::new([world.get(&source, "chat_id").await?]),
                )
                .await?;
        }
        if policy.is_none()
            || (!equal(world, &world.get(&policy, "source").await?, &text("gui")).await?)
            || !({
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &Val::tuple([
                        world.get(&policy, "config_json").await?,
                        world.get(&policy, "request_json").await?,
                    ]),
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let raw = thing_4;
                    if matches!(
                        world
                            .call(
                                &call(world, "json:loads", Args::new([raw.clone()])).await?,
                                "get",
                                Args::new([world
                                    .look_up("gateway.session_policy:LOCAL_DESKTOP_CHAT")
                                    .await?])
                            )
                            .await?,
                        Val::Bool(true)
                    ) {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            })
        {
            return Ok(scope.clone());
        }
        call(
            world,
            "gateway.session_policy:_serving_local_desktop_within",
            Args::new([scope.clone()]),
        )
        .await
    })
}

/// `gateway.session_policy:policy_for_source`
fn policy_for_source(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runner = locals.take("runner");
        let source = locals.take("source");
        let localsessionadapter = world
            .look_up("gateway.session_local:LocalSessionAdapter")
            .await?;
        let platform = world.look_up("gateway.config:Platform").await?;
        if source.is_none()
            || (!equal(
                world,
                &world.get(&source, "platform").await?,
                &world.get(&platform, "LOCAL").await?,
            )
            .await?)
        {
            return Ok(Val::None);
        }
        let adapter = world
            .call(&runner, "_adapter_for_source", Args::new([source.clone()]))
            .await?;
        if world.is_instance(&adapter, &localsessionadapter).await?
            && world
                .is_true(
                    &world
                        .call(&adapter, "authorize_source", Args::new([source.clone()]))
                        .await?,
                )
                .await?
        {
            let policy = world
                .call(
                    &world.get(&adapter, "policies").await?,
                    "get",
                    Args::new([world.get(&source, "chat_id").await?]),
                )
                .await?;
            if policy.is_none() {
                return Err(raised(world, &call(world, "gateway.session_policy:AuthorityRefusal", Args::new([text("storage_unavailable")]).with("field", text("policy")).with("detail", text("the session has no restored policy (its receipt was refused or not yet recovered)"))).await?).await);
            }
            return Ok(policy.clone());
        }
        Ok(Val::None)
    })
}

/// `gateway.session_policy:workspace_ready`
fn workspace_ready(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let cwd = call(
            world,
            "gateway.session_policy:Path",
            Args::new([world.get(&policy, "cwd").await?]),
        )
        .await?;
        Ok({
            let first_1 = world.call(&cwd, "is_absolute", Args::default()).await?;
            if world.is_true(&first_1).await? {
                world.call(&cwd, "is_dir", Args::default()).await?
            } else {
                first_1
            }
        })
    })
}

/// `gateway.session_policy:recover_workspace`
fn recover_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.take("authority");
        let session_id = locals.take("session_id");
        let policy = locals.take("policy");
        if policy.is_none()
            || !world.is_true(&session_id).await?
            || world
                .is_true(
                    &call(
                        world,
                        "gateway.session_policy:workspace_ready",
                        Args::new([policy.clone()]),
                    )
                    .await?,
                )
                .await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &call(
                                world,
                                "gateway.session_policy:Path",
                                Args::new([world.get(&policy, "cwd").await?]),
                            )
                            .await?,
                            "is_absolute",
                            Args::default(),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let recorded_tree_for = world
            .look_up("hermes_cli.tui_worktree_resume:recorded_tree_for")
            .await?;
        let tree_rebuild_lock = world
            .look_up("hermes_cli.tui_worktree_resume:tree_rebuild_lock")
            .await?;
        let mut entry = Val::None;
        if {
            entry = world
                .call(
                    &recorded_tree_for,
                    "__call__",
                    Args::new([world.get(&policy, "cwd").await?]),
                )
                .await?;
            entry.clone()
        }
        .is_none()
        {
            return Ok(Val::None);
        }
        let mut path = Val::None;
        let mut done_1 = block(async {
            let scope_2 = world
                .call(
                    &tree_rebuild_lock,
                    "__call__",
                    Args::new([item(world, &entry, &text("path")).await?]),
                )
                .await?;
            enter(world, &scope_2).await?;
            let done_3 = block(async {
                path = if world
                    .is_true(
                        &call(
                            world,
                            "gateway.session_policy:workspace_ready",
                            Args::new([policy.clone()]),
                        )
                        .await?,
                    )
                    .await?
                {
                    world.get(&policy, "cwd").await?
                } else {
                    call(
                        world,
                        "gateway.session_policy:_rebuild_workspace",
                        Args::new([policy.clone(), session_id.clone()]),
                    )
                    .await?
                };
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
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:OSError")?).await? {
                let exc = Val::from(error_4.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("gateway.session_policy:logger").await?,
                            "warning",
                            Args::new([
                                text("worktree recovery of session %s not attempted: %s"),
                                session_id.clone(),
                                exc.clone(),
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
        if path.is_none()
            || !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_policy:workspace_ready",
                        Args::new([policy.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::None);
        }
        let live = if !authority.is_none() {
            world
                .call(
                    &world.get(&authority, "sessions").await?,
                    "get",
                    Args::new([session_id.clone()]),
                )
                .await?
        } else {
            Val::None
        };
        if !live.is_none() {
            let t = world.look_up("agent.i18n:t").await?;
            world
                .call(
                    &world.get(&live, "event_stream").await?,
                    "publish",
                    Args::new([session_id.clone(), {
                        let new_5 = NewDict::default();
                        new_5.put(
                            text("text"),
                            world
                                .call(
                                    &t,
                                    "__call__",
                                    Args::new([text("gateway.errors.workspace_recreated")])
                                        .with("path", path.clone()),
                                )
                                .await?,
                        );
                        new_5.put(text("level"), text("warn"));
                        new_5.put(text("kind"), text("ttl"));
                        new_5.put(text("ttl_ms"), Val::Int(15_000));
                        new_5.put(text("key"), text("workspace.recreated"));
                        new_5.put(text("id"), {
                            let mut shown_6 = String::new();
                            shown_6.push_str("workspace.recreated.");
                            shown_6 += &shown(world, &session_id, ' ', "").await?;
                            Val::from(shown_6)
                        });
                        new_5.done()
                    }])
                    .with("event_type", text("notification.show")),
                )
                .await?;
        }
        Ok(path.clone())
    })
}

/// `gateway.session_policy:_rebuild_workspace`
fn rebuild_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let session_id = locals.take("session_id");
        let recreate_tui_worktree = world
            .look_up("hermes_cli.tui_worktree_resume:recreate_tui_worktree")
            .await?;
        let terminal = call(
            world,
            "json:loads",
            Args::new([world.get(&policy, "terminal_json").await?]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "gateway.session_policy:terminal_uses_host_cwd",
                    Args::new([terminal.clone()]),
                )
                .await?,
            )
            .await?
            && (equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_1 = world
                                            .call(
                                                &terminal,
                                                "get",
                                                Args::new([text("TERMINAL_ENV")]),
                                            )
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
                    .await?,
                &text("docker"),
            )
            .await?)
        {
            let remove_workspace_containers = world
                .look_up("terminal_backends.docker:remove_workspace_containers")
                .await?;
            let workspace_key_for = world
                .look_up("tools.terminal_tool:workspace_key_for")
                .await?;
            world
                .call(
                    &remove_workspace_containers,
                    "__call__",
                    Args::new([world
                        .call(
                            &workspace_key_for,
                            "__call__",
                            Args::new([world.get(&policy, "cwd").await?]),
                        )
                        .await?]),
                )
                .await?;
        }
        let path = world
            .call(
                &recreate_tui_worktree,
                "__call__",
                Args::new([world.get(&policy, "cwd").await?, session_id.clone()]),
            )
            .await?;
        if !path.is_none() {
            world
                .call(
                    &world.look_up("gateway.session_policy:logger").await?,
                    "info",
                    Args::new([
                        text("recreated the removed worktree of session %s at %s"),
                        session_id.clone(),
                        path.clone(),
                    ]),
                )
                .await?;
        }
        Ok(path.clone())
    })
}

/// `gateway.session_policy:workspace_unavailable_result`
fn workspace_unavailable_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let t = world.look_up("agent.i18n:t").await?;
        let stamp_failure = world
            .look_up("agent.turn_failure_copy:stamp_failure")
            .await?;
        let text_ = world
            .call(
                &t,
                "__call__",
                Args::new([text("gateway.errors.workspace_unavailable")])
                    .with("path", world.get(&policy, "cwd").await?),
            )
            .await?;
        world
            .call(
                &stamp_failure,
                "__call__",
                Args::new([
                    {
                        let new_1 = NewDict::default();
                        new_1.put(text("final_response"), text_.clone());
                        new_1.put(text("messages"), list(vec![]));
                        new_1.put(text("api_calls"), Val::Int(0));
                        new_1.put(text("tools"), list(vec![]));
                        new_1.put(text("failed"), Val::Bool(true));
                        new_1.put(text("completed"), Val::Bool(false));
                        new_1.put(text("error"), text_.clone());
                        new_1.done()
                    },
                    text("workspace_unavailable"),
                    Val::Bool(false),
                ]),
            )
            .await
    })
}

/// `gateway.session_policy:refused_turn_result`
fn refused_turn_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let exc = locals.take("exc");
        let build_error_surface_from_result = world
            .look_up("agent.error_surface:build_error_surface_from_result")
            .await?;
        let launch_credentials_copy = world
            .look_up("agent.turn_failure_copy:launch_credentials_copy")
            .await?;
        let stamp_failure = world
            .look_up("agent.turn_failure_copy:stamp_failure")
            .await?;
        let mut result = Val::None;
        if equal(
            world,
            &world.get(&exc, "reason").await?,
            &text("workspace_unavailable"),
        )
        .await?
        {
            result = call(
                world,
                "gateway.session_policy:workspace_unavailable_result",
                Args::new([policy.clone()]),
            )
            .await?;
        } else if equal(
            world,
            &world.get(&exc, "reason").await?,
            &text("launch_credentials_unavailable"),
        )
        .await?
        {
            let text_ = world
                .call(
                    &launch_credentials_copy,
                    "__call__",
                    Args::new([exc.clone()]),
                )
                .await?;
            result = world
                .call(
                    &stamp_failure,
                    "__call__",
                    Args::new([
                        {
                            let new_1 = NewDict::default();
                            new_1.put(text("final_response"), text_.clone());
                            new_1.put(text("messages"), list(vec![]));
                            new_1.put(text("api_calls"), Val::Int(0));
                            new_1.put(text("tools"), list(vec![]));
                            new_1.put(text("failed"), Val::Bool(true));
                            new_1.put(text("completed"), Val::Bool(false));
                            new_1.put(text("error"), text_.clone());
                            new_1.done()
                        },
                        text("launch_credentials_unavailable"),
                        Val::Bool(false),
                    ]),
                )
                .await?;
        } else {
            return Ok(Val::None);
        }
        put_item(
            world,
            &result,
            &text("error_surface"),
            world
                .call(
                    &build_error_surface_from_result,
                    "__call__",
                    Args::new([result.clone()]),
                )
                .await?,
        )
        .await?;
        Ok(result.clone())
    })
}

/// `gateway.session_policy:bind_turn_workspace`
fn bind_turn_workspace(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let task_id = locals.take("task_id");
        if policy.is_none() || !world.is_true(&task_id).await? {
            return Ok(Val::None);
        }
        let terminal = call(
            world,
            "json:loads",
            Args::new([world.get(&policy, "terminal_json").await?]),
        )
        .await?;
        if (!equal(
            world,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_1 = world
                                        .call(&terminal, "get", Args::new([text("TERMINAL_ENV")]))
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
                .await?,
            &text("docker"),
        )
        .await?)
            || !(world
                .is_true(
                    &call(
                        world,
                        "gateway.session_policy:terminal_uses_host_cwd",
                        Args::new([terminal.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            call(
                world,
                "gateway.session_policy:unbind_turn_workspace",
                Args::new([task_id.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let register_task_env_overrides = world
            .look_up("tools.terminal_tool:register_task_env_overrides")
            .await?;
        let resolve_task_overrides = world
            .look_up("tools.terminal_tool:resolve_task_overrides")
            .await?;
        let workspace_key_for = world
            .look_up("tools.terminal_tool:workspace_key_for")
            .await?;
        let current = world
            .call(
                &resolve_task_overrides,
                "__call__",
                Args::new([task_id.clone()]),
            )
            .await?;
        if (equal(
            world,
            &world
                .call(&current, "get", Args::new([text("cwd")]))
                .await?,
            &world.get(&policy, "cwd").await?,
        )
        .await?)
            && (equal(
                world,
                &world
                    .call(&current, "get", Args::new([text("cwd_source")]))
                    .await?,
                &text("session"),
            )
            .await?)
        {
            return Ok(Val::None);
        }
        world
            .call(
                &register_task_env_overrides,
                "__call__",
                Args::new([task_id.clone(), {
                    let new_2 = NewDict::default();
                    new_2.all(&current, world).await?;
                    new_2.put(text("cwd"), world.get(&policy, "cwd").await?);
                    new_2.put(text("cwd_source"), text("session"));
                    new_2.put(
                        text("workspace_key"),
                        world
                            .call(
                                &workspace_key_for,
                                "__call__",
                                Args::new([world.get(&policy, "cwd").await?]),
                            )
                            .await?,
                    );
                    new_2.done()
                }]),
            )
            .await?;
        Ok(Val::None)
    })
}

/// `gateway.session_policy:turn_model`
fn turn_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let policy = locals.take("policy");
        let authority = locals.take("authority");
        let token = world
            .call(
                &world
                    .look_up("gateway.session_policy:_TURN_PROFILE")
                    .await?,
                "set",
                Args::new([Val::tuple([
                    policy.clone(),
                    world
                        .call(
                            &policy,
                            "read_profile",
                            Args::new([authority.clone()]).with("for_turn", Val::Bool(true)),
                        )
                        .await?,
                ])]),
            )
            .await?;
        let done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(&policy, "current_model", Args::new([authority.clone()]))
                    .await?,
            ));
        })
        .await;
        let end_2 = block(async {
            world
                .call(
                    &world
                        .look_up("gateway.session_policy:_TURN_PROFILE")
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

pub(super) static NAMES: Names = &[
    code!("gateway.session_policy:session_pinned", session_pinned),
    code!("gateway.session_policy:profile_config", profile_config),
    code!("gateway.session_policy:secret_skip", secret_skip),
    code!("gateway.session_policy:created_surface", created_surface),
    code!(
        "gateway.session_policy:LocalSessionPolicy.client_env_scope",
        local_session_policy_client_env_scope
    ),
    code!(
        "gateway.session_policy:LocalSessionPolicy.config",
        local_session_policy_config
    ),
    code!("gateway.session_policy:profile_target", profile_target),
    code!("gateway.session_policy:model_route", model_route),
    code!("gateway.session_policy:entry_serves", entry_serves),
    code!("gateway.session_policy:_held_pick", held_pick),
    code!("gateway.session_policy:present_sections", present_sections),
    code!("gateway.session_policy:build_policy", build_policy),
    code!(
        "gateway.session_policy:terminal_uses_host_cwd",
        terminal_uses_host_cwd
    ),
    code!(
        "gateway.session_policy:_profile_workspace_cwd",
        profile_workspace_cwd
    ),
    code!(
        "gateway.session_policy:_without_auto_pick",
        without_auto_pick
    ),
    code!(
        "gateway.session_policy:_keeps_profile_route",
        keeps_profile_route
    ),
    code!("gateway.session_policy:_with_entry_pick", with_entry_pick),
    code!(
        "gateway.session_policy:_unnamed_extension_toolsets",
        unnamed_extension_toolsets
    ),
    code!(
        "gateway.session_policy:_in_coding_workspace",
        in_coding_workspace
    ),
    code!(
        "gateway.session_policy:render_launch_skills",
        render_launch_skills
    ),
    code!(
        "gateway.session_policy:register_worker_hooks",
        register_worker_hooks
    ),
    code!("gateway.session_policy:bind_launch_key", bind_launch_key),
    code!(
        "gateway.session_policy:rebind_launch_key",
        rebind_launch_key
    ),
    code!("gateway.session_policy:_secret_refs", secret_refs),
    code!("gateway.session_policy:launch_key", launch_key),
    code!("gateway.session_policy:route_launch_key", route_launch_key),
    code!(
        "gateway.session_policy:_adopt_stored_policy",
        adopt_stored_policy
    ),
    code!("gateway.session_policy:_stored_policy", stored_policy),
    code!(
        "gateway.session_policy:_check_stored_surface",
        check_stored_surface
    ),
    code!("gateway.session_policy:restore_policy", restore_policy),
    code!("gateway.session_policy:_valid_client_env", valid_client_env),
    code!(
        "gateway.session_policy:local_desktop_turn",
        local_desktop_turn
    ),
    code!(
        "gateway.session_policy:policy_for_source",
        policy_for_source
    ),
    code!("gateway.session_policy:workspace_ready", workspace_ready),
    code!(
        "gateway.session_policy:recover_workspace",
        recover_workspace
    ),
    code!(
        "gateway.session_policy:_rebuild_workspace",
        rebuild_workspace
    ),
    code!(
        "gateway.session_policy:workspace_unavailable_result",
        workspace_unavailable_result
    ),
    code!(
        "gateway.session_policy:refused_turn_result",
        refused_turn_result
    ),
    code!(
        "gateway.session_policy:bind_turn_workspace",
        bind_turn_workspace
    ),
    code!("gateway.session_policy:turn_model", turn_model),
];
