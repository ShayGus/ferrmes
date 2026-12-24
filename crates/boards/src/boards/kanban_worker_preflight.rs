//! `hermes_cli.kanban_worker_preflight` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.kanban_worker_preflight:task_model`
fn task_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let config = locals.take("config");
        let profile_route_identity = world
            .look_up("gateway.session_route_identity:profile_route_identity")
            .await?;
        let trial_model = world.look_up("hermes_cli.anon_auth:trial_model").await?;
        let get_fallback_chain = world
            .look_up("hermes_cli.fallback_config:get_fallback_chain")
            .await?;
        let get_default_model_for_provider = world
            .look_up("hermes_cli.models:get_default_model_for_provider")
            .await?;
        let get_named_custom_provider = world
            .look_up("hermes_cli.runtime_provider_custom:_get_named_custom_provider")
            .await?;
        if world
            .is_true(&world.get(&task, "model_override").await?)
            .await?
        {
            return Ok(Val::tuple([
                world.get(&task, "model_override").await?,
                Val::Bool(false),
            ]));
        }
        let block_ = world
            .call(&config, "get", Args::new([text("model")]))
            .await?;
        if world
            .is_instance(&block_, &world.name("builtins:str")?)
            .await?
            && world
                .is_true(&world.call(&block_, "strip", Args::default()).await?)
                .await?
        {
            return Ok(Val::tuple([
                world.call(&block_, "strip", Args::default()).await?,
                Val::Bool(false),
            ]));
        }
        let held = if world
            .is_instance(&block_, &world.name("builtins:dict")?)
            .await?
        {
            call(world, "builtins:dict", Args::new([block_.clone()])).await?
        } else {
            NewDict::default().done()
        };
        let mut model = {
            let first_1 = world
                .call(&held, "get", Args::new([text("default")]))
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world.call(&held, "get", Args::new([text("model")])).await?
            }
        };
        model = {
            let first_2 = if world
                .is_instance(&model, &world.name("builtins:str")?)
                .await?
            {
                world.call(&model, "strip", Args::default()).await?
            } else {
                text("")
            };
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(&trial_model, "__call__", Args::default())
                    .await?
            }
        };
        if world.is_true(&model).await? {
            return Ok(Val::tuple([model.clone(), Val::Bool(false)]));
        }
        let mut identity = world
            .call(
                &profile_route_identity,
                "__call__",
                Args::new([call(
                    world,
                    "builtins:dict",
                    Args::new([config.clone()]).with("model", held.clone()),
                )
                .await?]),
            )
            .await?;
        let entry = {
            let first_3 = if world
                .is_true(
                    &world
                        .call(&identity, "startswith", Args::new([text("custom:")]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &get_named_custom_provider,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_4 = world
                                    .call(&held, "get", Args::new([text("provider")]))
                                    .await?;
                                if world.is_true(&first_4).await? {
                                    first_4
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?])
                        .with("config", config.clone())
                        .with("resolve_credentials", Val::Bool(false)),
                    )
                    .await?
            } else {
                Val::None
            };
            if world.is_true(&first_3).await? {
                first_3
            } else {
                NewDict::default().done()
            }
        };
        if !world.is_true(&entry).await?
            && (!contains(
                world,
                &Val::tuple([text("auto"), text("custom"), text("openrouter")]),
                &identity,
            )
            .await?)
        {
            identity = call(
                world,
                "hermes_cli.kanban_worker_preflight:_turn_provider",
                Args::new([held.clone(), identity.clone()]),
            )
            .await?;
        }
        if world
            .is_true(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_5 = world
                                    .call(&entry, "get", Args::new([text("model")]))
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
            )
            .await?
        {
            return Ok(Val::tuple([
                world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &entry, &text("model")).await?]),
                        )
                        .await?,
                        "strip",
                        Args::default(),
                    )
                    .await?,
                Val::Bool(false),
            ]));
        }
        if equal(world, &identity, &text("auto")).await? {
            return Ok(Val::tuple([text(""), Val::Bool(false)]));
        }
        let base_url = call(
            world,
            "hermes_cli.kanban_worker_preflight:_route_base_url",
            Args::new([identity.clone(), held.clone(), entry.clone()]),
        )
        .await?;
        if world.is_true(&base_url).await?
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.kanban_worker_preflight:_self_hosted",
                        Args::new([base_url.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            return Ok(Val::tuple([text(""), Val::Bool(false)]));
        }
        model = if world.is_true(&entry).await? {
            text("")
        } else {
            world
                .call(
                    &get_default_model_for_provider,
                    "__call__",
                    Args::new([identity.clone()]),
                )
                .await?
        };
        Ok(Val::tuple([
            model.clone(),
            Val::Bool(
                !world.is_true(&model).await?
                    && !(world
                        .is_true(
                            &world
                                .call(&get_fallback_chain, "__call__", Args::new([config.clone()]))
                                .await?,
                        )
                        .await?),
            ),
        ]))
    })
}

/// `hermes_cli.kanban_worker_preflight:_turn_provider`
fn turn_provider(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let held = locals.take("held");
        let identity = locals.take("identity");
        let autherror = world.look_up("hermes_cli.auth:AuthError").await?;
        let resolve_provider = world.look_up("hermes_cli.auth:resolve_provider").await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &resolve_provider,
                        "__call__",
                        Args::new([call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_2 = world
                                    .call(&held, "get", Args::new([text("provider")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }]),
                        )
                        .await?]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &autherror).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(identity.clone()));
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

/// `hermes_cli.kanban_worker_preflight:_route_base_url`
fn route_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let held = locals.take("held");
        let entry = locals.take("entry");
        let get_secret_str = world.look_up("agent.secret_scope:get_secret_str").await?;
        let llamacpp_aliases = world
            .look_up("hermes_cli.local_runtime.endpoint:LLAMACPP_ALIASES")
            .await?;
        let base_url = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world
                            .call(&entry, "get", Args::new([text("base_url")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            {
                                let first_1 = world
                                    .call(&held, "get", Args::new([text("base_url")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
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
            .await?;
        if world.is_true(&entry).await? {
            return Ok(base_url.clone());
        }
        if !contains(
            world,
            &Val::tuple([text("custom"), text("openrouter")]),
            &identity,
        )
        .await?
        {
            return call(
                world,
                "hermes_cli.kanban_worker_preflight:_builtin_base_url",
                Args::new([identity.clone(), base_url.clone(), get_secret_str.clone()]),
            )
            .await;
        }
        if contains(
            world,
            &llamacpp_aliases,
            &world
                .call(
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_3 = world
                                        .call(&held, "get", Args::new([text("provider")]))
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
                        .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
        )
        .await?
        {
            return Ok(text("http://127.0.0.1"));
        }
        Ok({
            let first_5 = world
                .call(
                    &world
                        .call(
                            &get_secret_str,
                            "__call__",
                            Args::new([text("CUSTOM_BASE_URL")]),
                        )
                        .await?,
                    "strip",
                    Args::default(),
                )
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let first_4 = base_url.clone();
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        world
                            .call(
                                &world
                                    .call(
                                        &get_secret_str,
                                        "__call__",
                                        Args::new([text("OPENROUTER_BASE_URL")]),
                                    )
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?
                    }
                }
            }
        })
    })
}

/// `hermes_cli.kanban_worker_preflight:_builtin_base_url`
fn builtin_base_url(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let identity = locals.take("identity");
        let base_url = locals.take("base_url");
        let get_secret_str = locals.take("get_secret_str");
        let provider_registry = world.look_up("hermes_cli.auth:PROVIDER_REGISTRY").await?;
        let direct_api_base_urls = world
            .look_up("hermes_cli.runtime_provider_custom:_DIRECT_API_BASE_URLS")
            .await?;
        let pconfig = world
            .call(&provider_registry, "get", Args::new([identity.clone()]))
            .await?;
        let env_var = {
            let first_2 = call(
                world,
                "builtins:getattr",
                Args::new([pconfig.clone(), text("base_url_env_var"), text("")]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_worker_preflight:_RUNTIME_BASE_URL_ENV")
                                .await?,
                            "get",
                            Args::new([identity.clone()]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        if contains(world, &direct_api_base_urls, &identity).await? {
                            text("OPENAI_BASE_URL")
                        } else {
                            text("")
                        }
                    }
                }
            }
        };
        let urls = list({
            let mut all_3 = Vec::new();
            let mut each_4 = Each::of(
                world,
                &Val::tuple([
                    if world.is_true(&env_var).await? {
                        world
                            .call(
                                &world
                                    .call(&get_secret_str, "__call__", Args::new([env_var.clone()]))
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?
                    } else {
                        text("")
                    },
                    base_url.clone(),
                    call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_6 = call(
                                world,
                                "builtins:getattr",
                                Args::new([pconfig.clone(), text("inference_base_url"), text("")]),
                            )
                            .await?;
                            if world.is_true(&first_6).await? {
                                first_6
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                ]),
            )
            .await?;
            while let Some(thing_5) = each_4.next(world).await? {
                let url = thing_5;
                if !world.is_true(&url).await? {
                    continue;
                }
                all_3.push(url.clone());
            }
            all_3
        });
        Ok({
            let mut found_7 = None;
            let mut each_9 = Each::of(world, &urls).await?;
            'search_8: while let Some(thing_10) = each_9.next(world).await? {
                let url = thing_10;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "hermes_cli.kanban_worker_preflight:_self_hosted",
                            Args::new([url.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_7 = Some(url.clone());
                break 'search_8;
            }
            match found_7 {
                Some(found_7) => found_7,
                None => {
                    if world.is_true(&urls).await? {
                        item(world, &urls, &Val::Int(0)).await?
                    } else {
                        text("")
                    }
                }
            }
        })
    })
}

/// `hermes_cli.kanban_worker_preflight:_self_hosted`
fn self_hosted(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let ipaddress = world.look_up("ipaddress").await?;
        let is_local_endpoint = world
            .look_up("agent.model_metadata:is_local_endpoint")
            .await?;
        let non_public_host = world
            .look_up("hermes_cli.models_validate:_non_public_host")
            .await?;
        let base_url_hostname = world.look_up("utils:base_url_hostname").await?;
        let host = world
            .call(
                &base_url_hostname,
                "__call__",
                Args::new([base_url.clone()]),
            )
            .await?;
        let mut done_1 = block(async {
            world
                .call(&ipaddress, "ip_address", Args::new([host.clone()]))
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return({
                        let first_4 = world
                            .call(&non_public_host, "__call__", Args::new([host.clone()]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            {
                                let first_3 = world
                                    .call(
                                        &host,
                                        "endswith",
                                        Args::new([Val::tuple([
                                            text(".ts.net"),
                                            text(".home.arpa"),
                                        ])]),
                                    )
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    world
                                        .call(
                                            &is_local_endpoint,
                                            "__call__",
                                            Args::new([base_url.clone()]),
                                        )
                                        .await?
                                }
                            }
                        }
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
        world
            .call(
                &is_local_endpoint,
                "__call__",
                Args::new([base_url.clone()]),
            )
            .await
    })
}

/// `hermes_cli.kanban_worker_preflight:refuse_unresolved_model`
fn refuse_unresolved_model(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let task = locals.take("task");
        let board = locals.take("board");
        let path = world.look_up("pathlib:Path").await?;
        let dispatch = world.look_up("hermes_cli.kanban_db_dispatch").await?;
        let configbackendunavailable = world
            .look_up("hermes_cli.config_backend:ConfigBackendUnavailable")
            .await?;
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        let open_task_worker_log = world
            .look_up("hermes_cli.kanban_worker_log:open_task_worker_log")
            .await?;
        let normalize_profile_name = world
            .look_up("hermes_cli.profiles:normalize_profile_name")
            .await?;
        let resolve_profile_env = world
            .look_up("hermes_cli.profiles:resolve_profile_env")
            .await?;
        let profile = world
            .call(
                &normalize_profile_name,
                "__call__",
                Args::new([world.get(&task, "assignee").await?]),
            )
            .await?;
        let mut home = Val::None;
        let mut done_1 = block(async {
            home = world
                .call(
                    &resolve_profile_env,
                    "__call__",
                    Args::new([profile.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:FileNotFoundError")?).await? {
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
        let mut unresolved = Val::None;
        let mut done_3 = block(async {
            let scope_4 = world
                .call(
                    &dispatch,
                    "_worker_profile_scope",
                    Args::new([home.clone()]),
                )
                .await?;
            enter(world, &scope_4).await?;
            let done_5 = block(async {
                if world
                    .is_true(&world.get(&task, "model_override").await?)
                    .await?
                {
                    return Ok(Flow::Return(Val::None));
                }
                let [part_6, part_7] = unpack(
                    world,
                    &call(
                        world,
                        "hermes_cli.kanban_worker_preflight:task_model",
                        Args::new([
                            task.clone(),
                            world
                                .call(
                                    &load_user_config_effective,
                                    "__call__",
                                    Args::new([op(
                                        world,
                                        Op::Div,
                                        &world
                                            .call(&path, "__call__", Args::new([home.clone()]))
                                            .await?,
                                        &text("config.yaml"),
                                    )
                                    .await?])
                                    .with("fail_closed", Val::Bool(true)),
                                )
                                .await?,
                        ]),
                    )
                    .await?,
                )
                .await?;
                let _unused = part_6;
                unresolved = part_7;
                Ok(Flow::Next)
            })
            .await;
            match leave(world, &scope_4, done_5).await? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_8) = &done_3 {
            let error_8 = error_8.clone();
            if takes(world, &error_8, &configbackendunavailable).await? {
                let exc = Val::from(error_8.clone());
                done_3 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "hermes_cli.kanban_worker_preflight:ProfileConfigUnavailable",
                            Args::new([{
                                let mut shown_9 = String::new();
                                shown_9.push_str("config backend unavailable for profile ");
                                shown_9 += &shown(world, &profile, ' ', "").await?;
                                shown_9.push_str(": ");
                                shown_9 += &shown(world, &exc, ' ', "").await?;
                                Val::from(shown_9)
                            }]),
                        )
                        .await?,
                        &exc,
                    )
                    .await);
                })
                .await;
            } else if takes(world, &error_8, &world.name("builtins:Exception")?).await? {
                done_3 = block(async {
                    world
                        .call(
                            &world
                                .look_up("hermes_cli.kanban_worker_preflight:logger")
                                .await?,
                            "debug",
                            Args::new([
                                text("kanban model preflight for %s skipped"),
                                world.get(&task, "id").await?,
                            ])
                            .with("exc_info", error_8.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_3? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if !world.is_true(&unresolved).await? {
            return Ok(Val::None);
        }
        let unblock = {
            let mut shown_10 = String::new();
            shown_10.push_str("hermes kanban");
            shown_10 += &shown(
                world,
                &if world.is_true(&board).await? {
                    {
                        let mut shown_11 = String::new();
                        shown_11.push_str(" --board ");
                        shown_11 += &shown(world, &board, ' ', "").await?;
                        Val::from(shown_11)
                    }
                } else {
                    text("")
                },
                ' ',
                "",
            )
            .await?;
            shown_10.push_str(" unblock ");
            shown_10 += &shown(world, &world.get(&task, "id").await?, ' ', "").await?;
            Val::from(shown_10)
        };
        let message = {
            let mut shown_12 = String::new();
            shown_12 += &shown(
                world,
                &call(
                    world,
                    "hermes_cli.kanban_worker_preflight:missing_model_detail",
                    Args::new([profile.clone(), home.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_12.push_str("; then `");
            shown_12 += &shown(world, &unblock, ' ', "").await?;
            shown_12.push_str("` if it was blocked");
            Val::from(shown_12)
        };
        let scope_13 = world
            .call(
                &open_task_worker_log,
                "__call__",
                Args::new([task.clone(), board.clone()]),
            )
            .await?;
        let entered_15 = enter(world, &scope_13).await?;
        let done_14 = block(async {
            let log = entered_15;
            world
                .call(
                    &log,
                    "write",
                    Args::new([world
                        .call(
                            &{
                                let mut shown_16 = String::new();
                                shown_16.push_str("Kanban worker refused: ");
                                shown_16 += &shown(world, &message, ' ', "").await?;
                                shown_16.push_str("\n");
                                Val::from(shown_16)
                            },
                            "encode",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_13, done_14).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        return Err(raised(
            world,
            &call(world, "builtins:RuntimeError", Args::new([message.clone()])).await?,
        )
        .await);
    })
}

/// `hermes_cli.kanban_worker_preflight:missing_model_detail`
fn missing_model_detail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let profile = locals.take("profile");
        let home = locals.take("home");
        let profile_root_for_env_home = world
            .look_up("hermes_cli.profiles:profile_root_for_env_home")
            .await?;
        let path = world.look_up("pathlib:Path").await?;
        let root = world
            .call(
                &profile_root_for_env_home,
                "__call__",
                Args::new([
                    call(world, "builtins:str", Args::new([home.clone()])).await?,
                    world
                        .call(&path, "__call__", Args::new([home.clone()]))
                        .await?,
                ]),
            )
            .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("No model configured for profile ");
            shown_1 += &shown(world, &profile, ' ', "").await?;
            shown_1.push_str(
                "; pin one on this card with `hermes kanban set-model`, or run `hermes -p ",
            );
            shown_1 += &shown(world, &profile, ' ', "").await?;
            shown_1.push_str(" model` with HERMES_HOME=");
            shown_1 += &shown(world, &root, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.kanban_worker_preflight:task_model", task_model),
    code!(
        "hermes_cli.kanban_worker_preflight:_turn_provider",
        turn_provider
    ),
    code!(
        "hermes_cli.kanban_worker_preflight:_route_base_url",
        route_base_url
    ),
    code!(
        "hermes_cli.kanban_worker_preflight:_builtin_base_url",
        builtin_base_url
    ),
    code!(
        "hermes_cli.kanban_worker_preflight:_self_hosted",
        self_hosted
    ),
    code!(
        "hermes_cli.kanban_worker_preflight:refuse_unresolved_model",
        refuse_unresolved_model
    ),
    code!(
        "hermes_cli.kanban_worker_preflight:missing_model_detail",
        missing_model_detail
    ),
];
