//! `hermes_cli.anon_auth` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.anon_auth:_anon_err`
fn anon_err(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message = locals.take("message");
        let code_ = locals.take("code");
        let retry_after = locals.take("retry_after");
        call(
            world,
            "hermes_cli.anon_auth:AuthError",
            Args::new([message.clone()])
                .with("code", code_.clone())
                .with("retry_after", retry_after.clone())
                .with(
                    "retryable",
                    Val::Bool(
                        !contains(
                            world,
                            &world
                                .look_up("hermes_cli.anon_auth:ANON_TERMINAL_CODES")
                                .await?,
                            &code_,
                        )
                        .await?,
                    ),
                ),
        )
        .await
    })
}

/// `hermes_cli.anon_auth:friendly_wait`
fn friendly_wait(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let seconds = locals.take("seconds");
        let mut s = Val::None;
        let mut done_1 = block(async {
            s = call(
                world,
                "builtins:max",
                Args::new([
                    Val::Float(0.0),
                    call(
                        world,
                        "builtins:float",
                        Args::new([{
                            let first_2 = seconds.clone();
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                Val::Int(0)
                            }
                        }]),
                    )
                    .await?,
                ]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(
                world,
                &error_3,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    s = Val::Float(0.0);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if ordered(world, &s, &Val::Int(15), std::cmp::Ordering::is_le).await? {
            return Ok(text("a few seconds"));
        }
        if ordered(world, &s, &Val::Int(90), std::cmp::Ordering::is_lt).await? {
            return Ok(text("about a minute"));
        }
        if ordered(world, &s, &Val::Int(3600), std::cmp::Ordering::is_lt).await? {
            return Ok({
                let mut shown_4 = String::new();
                shown_4.push_str("about ");
                shown_4 += &shown(
                    world,
                    &call(
                        world,
                        "builtins:round",
                        Args::new([op(world, Op::Div, &s, &Val::Int(60)).await?]),
                    )
                    .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_4.push_str(" minutes");
                Val::from(shown_4)
            });
        }
        let hours = call(
            world,
            "builtins:round",
            Args::new([op(world, Op::Div, &s, &Val::Int(3600)).await?]),
        )
        .await?;
        Ok(
            if ordered(world, &hours, &Val::Int(1), std::cmp::Ordering::is_le).await? {
                text("about an hour")
            } else {
                {
                    let mut shown_5 = String::new();
                    shown_5.push_str("about ");
                    shown_5 += &shown(world, &hours, ' ', "").await?;
                    shown_5.push_str(" hours");
                    Val::from(shown_5)
                }
            },
        )
    })
}

/// `hermes_cli.anon_auth:anon_failure_copy`
fn anon_failure_copy(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let code_ = locals.take("code");
        let retry_after = locals.take("retry_after");
        let template = {
            let first_1 = world
                .call(
                    &world
                        .look_up("hermes_cli.anon_auth:ANON_FAILURE_COPY")
                        .await?,
                    "get",
                    Args::new([code_.clone()]),
                )
                .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                item(
                    world,
                    &world
                        .look_up("hermes_cli.anon_auth:ANON_FAILURE_COPY")
                        .await?,
                    &world
                        .look_up("hermes_cli.anon_auth:ANON_SERVER_ERROR")
                        .await?,
                )
                .await?
            }
        };
        world
            .call(
                &template,
                "format",
                Args::default().with(
                    "wait",
                    call(
                        world,
                        "hermes_cli.anon_auth:friendly_wait",
                        Args::new([if world.is_true(&retry_after).await? {
                            retry_after.clone()
                        } else {
                            Val::Int(60)
                        }]),
                    )
                    .await?,
                ),
            )
            .await
    })
}

/// `hermes_cli.anon_auth:guest_allowed`
fn guest_allowed(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut nous_cfg = Val::None;
        let mut done_1 = block(async {
            let load_config_readonly = world
                .look_up("hermes_cli.config:load_config_readonly")
                .await?;
            nous_cfg = world
                .call(
                    &world
                        .call(&load_config_readonly, "__call__", Args::default())
                        .await?,
                    "get",
                    Args::new([text("nous")]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.anon_auth:logger").await?,
                            "debug",
                            Args::new([text(
                                "guest: config unreadable, treating nous.guest as false",
                            )])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        if !(world
            .is_instance(&nous_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &nous_cfg,
                    "get",
                    Args::new([text("guest"), Val::Bool(true)]),
                )
                .await?]),
        )
        .await
    })
}

/// `hermes_cli.anon_auth:is_guest_state`
fn is_guest_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        Ok({
            let first_1 = Val::Bool(
                world
                    .is_instance(&state, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(&state, "get", Args::new([text("auth_method")]))
                            .await?,
                        &world
                            .look_up("hermes_cli.anon_auth:ANON_AUTH_METHOD")
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.anon_auth:current_nous_state`
fn current_nous_state(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_auth_store = world.look_up("hermes_cli.auth:_load_auth_store").await?;
        let load_provider_state = world
            .look_up("hermes_cli.auth:_load_provider_state")
            .await?;
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                world
                    .call(
                        &load_provider_state,
                        "__call__",
                        Args::new([
                            world
                                .call(&load_auth_store, "__call__", Args::default())
                                .await?,
                            text("nous"),
                        ]),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("hermes_cli.anon_auth:logger").await?,
                            "debug",
                            Args::new([text("guest: auth store unreadable: %s"), exc.clone()]),
                        )
                        .await?;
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

/// `hermes_cli.anon_auth:has_guest`
fn has_guest(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.anon_auth:is_guest_state",
            Args::new([call(
                world,
                "hermes_cli.anon_auth:current_nous_state",
                Args::default(),
            )
            .await?]),
        )
        .await
    })
}

/// `hermes_cli.anon_auth:on_local_desktop_backend`
fn on_local_desktop_backend(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let serves_local_desktop_now = world
            .look_up("hermes_cli.process_identity:serves_local_desktop_now")
            .await?;
        world
            .call(&serves_local_desktop_now, "__call__", Args::default())
            .await
    })
}

/// `hermes_cli.anon_auth:free_inference_active`
fn free_inference_active(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut state = locals.take("state");
        state = if state.is_none() {
            call(
                world,
                "hermes_cli.anon_auth:current_nous_state",
                Args::default(),
            )
            .await?
        } else {
            state.clone()
        };
        Ok({
            let first_2 = call(
                world,
                "hermes_cli.anon_auth:is_guest_state",
                Args::new([state.clone()]),
            )
            .await?;
            if world.is_true(&first_2).await? {
                {
                    let first_1 = Val::Bool(matches!(
                        world
                            .call(
                                &state,
                                "get",
                                Args::new([world
                                    .look_up("hermes_cli.anon_auth:WELCOME_CLAIM_FLAG")
                                    .await?])
                            )
                            .await?,
                        Val::Bool(true)
                    ));
                    if world.is_true(&first_1).await? {
                        call(world, "hermes_cli.anon_auth:guest_allowed", Args::default()).await?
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

/// `hermes_cli.anon_auth:trial_model`
fn trial_model(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        Ok(
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.anon_auth:free_inference_active",
                        Args::default(),
                    )
                    .await?,
                )
                .await?
            {
                world.look_up("hermes_cli.anon_auth:GUEST_MODEL").await?
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.anon_auth:has_free_tier_account`
fn has_free_tier_account(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.anon_auth:free_inference_active",
            Args::default(),
        )
        .await
    })
}

/// `hermes_cli.anon_auth:free_tier_route`
fn free_tier_route(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let resolve_provider = world.look_up("hermes_cli.auth:resolve_provider").await?;
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.anon_auth:has_free_tier_account",
                Args::default(),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(&resolve_provider, "__call__", Args::new([text("auto")]))
                            .await?,
                        &text("nous"),
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.anon_auth:welcome_hosts`
fn welcome_hosts(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = {
            let first_1 = call(
                world,
                "os:environ.get",
                Args::new([world
                    .look_up("hermes_cli.anon_auth:EXTRA_WELCOME_HOSTS_ENV")
                    .await?]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        };
        let extra = set(world, {
            let mut all_2 = Vec::new();
            let mut each_3 = Each::of(
                world,
                &world.call(&raw, "split", Args::new([text(",")])).await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                let part = thing_4;
                if !(world
                    .is_true(&world.call(&part, "strip", Args::default()).await?)
                    .await?)
                {
                    continue;
                }
                all_2.push(
                    world
                        .call(
                            &world.call(&part, "strip", Args::default()).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                );
            }
            all_2
        })
        .await?;
        Ok(if world.is_true(&extra).await? {
            op(
                world,
                Op::Or,
                &world.look_up("hermes_cli.anon_auth:WELCOME_HOSTS").await?,
                &call(world, "builtins:frozenset", Args::new([extra.clone()])).await?,
            )
            .await?
        } else {
            world.look_up("hermes_cli.anon_auth:WELCOME_HOSTS").await?
        })
    })
}

/// `hermes_cli.anon_auth:pin_model_for_route`
fn pin_model_for_route(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let base_url = locals.take("base_url");
        let model = locals.take("model");
        if (equal(world, &provider, &text("nous")).await?)
            && world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.anon_auth:route_is_welcome_host",
                        Args::new([base_url.clone()]),
                    )
                    .await?,
                )
                .await?
        {
            if world.is_true(&model).await?
                && (!equal(
                    world,
                    &model,
                    &world.look_up("hermes_cli.anon_auth:GUEST_MODEL").await?,
                )
                .await?)
            {
                world
                    .call(
                        &world.look_up("hermes_cli.anon_auth:logger").await?,
                        "info",
                        Args::new([
                            text("Nous free tier: using %s instead of configured model %s"),
                            world.look_up("hermes_cli.anon_auth:GUEST_MODEL").await?,
                            model.clone(),
                        ]),
                    )
                    .await?;
            }
            return world.look_up("hermes_cli.anon_auth:GUEST_MODEL").await;
        }
        Ok(model.clone())
    })
}

/// `hermes_cli.anon_auth:route_is_welcome_host`
fn route_is_welcome_host(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let base_url = locals.take("base_url");
        let urlparse = world.look_up("urllib.parse:urlparse").await?;
        let mut host = Val::None;
        let mut done_1 = block(async {
            host = world
                .call(
                    &{
                        let first_2 = world
                            .get(
                                &world
                                    .call(
                                        &urlparse,
                                        "__call__",
                                        Args::new([call(
                                            world,
                                            "builtins:str",
                                            Args::new([{
                                                let first_3 = base_url.clone();
                                                if world.is_true(&first_3).await? {
                                                    first_3
                                                } else {
                                                    text("")
                                                }
                                            }]),
                                        )
                                        .await?]),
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
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:ValueError")?).await? {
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
        Ok(Val::Bool(
            contains(
                world,
                &call(world, "hermes_cli.anon_auth:welcome_hosts", Args::default()).await?,
                &host,
            )
            .await?,
        ))
    })
}

/// `hermes_cli.anon_auth:anon_secret`
fn anon_secret(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "os:environ.get",
                        Args::new([world
                            .look_up("hermes_cli.anon_auth:ANON_SECRET_ENV")
                            .await?]),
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
            .await
    })
}

/// `hermes_cli.anon_auth:_anon_headers`
fn anon_headers(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let user_agent = world
            .look_up("hermes_cli.anon_challenge:user_agent")
            .await?;
        let headers = {
            let new_1 = NewDict::default();
            new_1.put(text("content-type"), text("application/json"));
            new_1.put(
                text("user-agent"),
                world.call(&user_agent, "__call__", Args::default()).await?,
            );
            new_1.done()
        };
        let mut secret = Val::None;
        if world
            .is_true(&{
                secret = call(world, "hermes_cli.anon_auth:anon_secret", Args::default()).await?;
                secret.clone()
            })
            .await?
        {
            let new_2 = secret.clone();
            put_item(
                world,
                &headers,
                &world
                    .look_up("hermes_cli.anon_auth:ANON_SECRET_HEADER")
                    .await?,
                new_2,
            )
            .await?;
        }
        Ok(headers.clone())
    })
}

/// `hermes_cli.anon_auth:_raise_for_anon_status`
fn raise_for_anon_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let response = locals.take("response");
        let action = locals.take("action");
        let overrides = locals.take("overrides");
        let mut payload = Val::None;
        let mut done_1 = block(async {
            payload = world.call(&response, "json", Args::default()).await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:ValueError")?).await? {
                done_1 = block(async {
                    payload = NewDict::default().done();
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        if !(world
            .is_instance(&payload, &world.name("builtins:dict")?)
            .await?)
        {
            payload = NewDict::default().done();
        }
        let mut error = call(
            world,
            "builtins:str",
            Args::new([{
                let first_3 = world
                    .call(&payload, "get", Args::new([text("error")]))
                    .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let status = world.get(&response, "status_code").await?;
        if contains(world, &Val::tuple([Val::Int(200), Val::Int(201)]), &status).await? {
            return Ok(payload.clone());
        }
        if world
            .is_true(
                &world
                    .call(&error, "startswith", Args::new([text("pow_")]))
                    .await?,
            )
            .await?
        {
            error = text("pow_");
        }
        if world.is_true(&overrides).await? {
            let build = {
                let first_4 = world
                    .call(
                        &overrides,
                        "get",
                        Args::new([Val::tuple([status.clone(), error.clone()])]),
                    )
                    .await?;
                if world.is_true(&first_4).await? {
                    first_4
                } else {
                    world
                        .call(
                            &overrides,
                            "get",
                            Args::new([Val::tuple([status.clone(), Val::None])]),
                        )
                        .await?
                }
            };
            if world.is_true(&build).await? {
                return Err(raised(
                    world,
                    &world
                        .call(&build, "__call__", Args::new([payload.clone()]))
                        .await?,
                )
                .await);
            }
        }
        let [part_7, part_8] = unpack(world, &{
            let first_6 = world
                .call(
                    &world.look_up("hermes_cli.anon_auth:_NAS_REFUSALS").await?,
                    "get",
                    Args::new([Val::tuple([status.clone(), error.clone()])]),
                )
                .await?;
            if world.is_true(&first_6).await? {
                first_6
            } else {
                {
                    let first_5 = world
                        .call(
                            &world.look_up("hermes_cli.anon_auth:_NAS_REFUSALS").await?,
                            "get",
                            Args::new([Val::tuple([status.clone(), Val::None])]),
                        )
                        .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        if equal(world, &error, &text("pow_")).await? {
                            Val::tuple([
                                world.look_up("hermes_cli.anon_auth:AuthError").await?,
                                world
                                    .look_up("hermes_cli.anon_auth:ANON_POW_REQUIRED")
                                    .await?,
                            ])
                        } else {
                            Val::tuple([
                                world.look_up("hermes_cli.anon_auth:AuthError").await?,
                                world
                                    .look_up("hermes_cli.anon_auth:ANON_SERVER_ERROR")
                                    .await?,
                            ])
                        }
                    }
                }
            }
        })
        .await?;
        let cls = part_7;
        let code_ = part_8;
        if equal(
            world,
            &code_,
            &world
                .look_up("hermes_cli.anon_auth:ANON_SERVER_ERROR")
                .await?,
        )
        .await?
        {
            world
                .call(
                    &world.look_up("hermes_cli.anon_auth:logger").await?,
                    "info",
                    Args::new([
                        text("Nous free tier %s failed (%s%s)"),
                        action.clone(),
                        status.clone(),
                        if world.is_true(&error).await? {
                            {
                                let mut shown_9 = String::new();
                                shown_9.push_str(": ");
                                shown_9 += &shown(world, &error, ' ', "").await?;
                                Val::from(shown_9)
                            }
                        } else {
                            text("")
                        },
                    ]),
                )
                .await?;
        }
        let retry_after = call(
            world,
            "hermes_cli.anon_auth:parse_retry_after_seconds",
            Args::new([world.get(&response, "headers").await?]),
        )
        .await?;
        return Err(raised(
            world,
            &world
                .call(
                    &cls,
                    "__call__",
                    Args::new([call(
                        world,
                        "hermes_cli.anon_auth:anon_failure_copy",
                        Args::new([code_.clone()]).with("retry_after", retry_after.clone()),
                    )
                    .await?])
                    .with("code", code_.clone())
                    .with("retry_after", retry_after.clone())
                    .with(
                        "retryable",
                        Val::Bool(
                            !contains(
                                world,
                                &world
                                    .look_up("hermes_cli.anon_auth:ANON_TERMINAL_CODES")
                                    .await?,
                                &code_,
                            )
                            .await?,
                        ),
                    ),
                )
                .await?,
        )
        .await);
    })
}

/// `hermes_cli.anon_auth:is_connectors_only`
fn is_connectors_only(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let token = locals.take("token");
        let scope_values = world.look_up("hermes_cli.auth_nous:_scope_values").await?;
        let claims = call(
            world,
            "hermes_cli.anon_auth:_decode_jwt_claims",
            Args::new([token.clone()]),
        )
        .await?;
        let scopes = op(
            world,
            Op::Or,
            &world
                .call(
                    &scope_values,
                    "__call__",
                    Args::new([world
                        .call(&claims, "get", Args::new([text("scope")]))
                        .await?]),
                )
                .await?,
            &world
                .call(
                    &scope_values,
                    "__call__",
                    Args::new([world.call(&claims, "get", Args::new([text("scp")])).await?]),
                )
                .await?,
        )
        .await?;
        Ok({
            let first_1 = call(world, "builtins:bool", Args::new([scopes.clone()])).await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !contains(
                        world,
                        &scopes,
                        &world
                            .look_up("hermes_cli.anon_auth:NOUS_INFERENCE_INVOKE_SCOPE")
                            .await?,
                    )
                    .await?,
                )
            } else {
                first_1
            }
        })
    })
}

/// `hermes_cli.anon_auth:held_connectors_token`
fn held_connectors_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let skew_seconds = locals.take("skew_seconds");
        let is_expiring = world.look_up("hermes_cli.auth:_is_expiring").await?;
        if !(world
            .is_instance(&state, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::None);
        }
        let slots = Val::tuple([
            state.clone(),
            if world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.anon_auth:is_guest_state",
                        Args::new([state.clone()]),
                    )
                    .await?,
                )
                .await?
            {
                world
                    .call(&state, "get", Args::new([text("connectors_token")]))
                    .await?
            } else {
                Val::None
            },
        ]);
        let held = list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(world, &slots).await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let s = thing_3;
                if !(world.is_instance(&s, &world.name("builtins:dict")?).await?
                    && world
                        .is_instance(
                            &world
                                .call(&s, "get", Args::new([text("access_token")]))
                                .await?,
                            &world.name("builtins:str")?,
                        )
                        .await?
                    && world
                        .is_true(&item(world, &s, &text("access_token")).await?)
                        .await?)
                {
                    continue;
                }
                all_1.push(Val::tuple([
                    item(world, &s, &text("access_token")).await?,
                    world
                        .call(&s, "get", Args::new([text("expires_at")]))
                        .await?,
                ]));
            }
            all_1
        });
        let live = {
            let mut found_4 = None;
            let mut each_6 = Each::of(world, &held).await?;
            'search_5: while let Some(thing_7) = each_6.next(world).await? {
                let [part_8, part_9] = unpack(world, &thing_7).await?;
                let token = part_8;
                let exp = part_9;
                if !(!(world
                    .is_true(
                        &world
                            .call(
                                &is_expiring,
                                "__call__",
                                Args::new([exp.clone(), {
                                    let first_10 = skew_seconds.clone();
                                    if world.is_true(&first_10).await? {
                                        first_10
                                    } else {
                                        Val::Int(0)
                                    }
                                }]),
                            )
                            .await?,
                    )
                    .await?))
                {
                    continue;
                }
                found_4 = Some(token.clone());
                break 'search_5;
            }
            match found_4 {
                Some(found_4) => found_4,
                None => Val::None,
            }
        };
        Ok({
            let first_11 = live.clone();
            if world.is_true(&first_11).await? {
                first_11
            } else {
                if world.is_true(&held).await? && skew_seconds.is_none() {
                    item(
                        world,
                        &item(world, &held, &Val::Int(0)).await?,
                        &Val::Int(0),
                    )
                    .await?
                } else {
                    Val::None
                }
            }
        })
    })
}

/// `hermes_cli.anon_auth:exchange_anon_jwt`
fn exchange_anon_jwt(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let client = locals.take("client");
        let portal_base_url = locals.shared("portal_base_url");
        let anon_token = locals.shared("anon_token");
        let auth_state = locals.shared("auth_state");
        let purpose = locals.take("purpose");
        let anon_challenge = Shared::of(world.look_up("hermes_cli.anon_challenge").await?);
        let response = world
            .call(
                &client,
                "post",
                Args::new([{
                    let mut shown_1 = String::new();
                    shown_1 += &shown(
                        world,
                        &world
                            .call(&portal_base_url.get(), "rstrip", Args::new([text("/")]))
                            .await?,
                        ' ',
                        "",
                    )
                    .await?;
                    shown_1.push_str("/api/anonymous/token");
                    Val::from(shown_1)
                }])
                .with(
                    "headers",
                    call(world, "hermes_cli.anon_auth:_anon_headers", Args::default()).await?,
                )
                .with("json", {
                    let new_2 = NewDict::default();
                    new_2.put(text("token"), anon_token.get());
                    new_2.put(
                        text("client"),
                        world
                            .call(&anon_challenge.get(), "client_info", Args::default())
                            .await?,
                    );
                    new_2.put(text("purpose"), purpose.clone());
                    new_2.done()
                }),
            )
            .await?;
        let challenge = world.closure(
            "hermes_cli.anon_auth:exchange_anon_jwt.<locals>.challenge",
            &[],
            exchange_anon_jwt_challenge,
            vec![Param {
                name: "body",
                kind: "",
                default: None,
            }],
            &[
                ("anon_challenge", &anon_challenge),
                ("anon_token", &anon_token),
                ("auth_state", &auth_state),
                ("portal_base_url", &portal_base_url),
            ],
        );
        let signin = world.closure(
            "hermes_cli.anon_auth:exchange_anon_jwt.<locals>.signin",
            &[],
            exchange_anon_jwt_signin,
            vec![Param {
                name: "body",
                kind: "",
                default: None,
            }],
            &[("anon_challenge", &anon_challenge)],
        );
        let proof_of_work = world.closure(
            "hermes_cli.anon_auth:exchange_anon_jwt.<locals>.proof_of_work",
            &[],
            exchange_anon_jwt_proof_of_work,
            vec![Param {
                name: "_body",
                kind: "",
                default: None,
            }],
            &[],
        );
        let payload = call(
            world,
            "hermes_cli.anon_auth:_raise_for_anon_status",
            Args::new([response.clone()])
                .with("action", text("token exchange"))
                .with("overrides", {
                    let new_3 = NewDict::default();
                    new_3.put(
                        Val::tuple([Val::Int(428), text("challenge_required")]),
                        challenge.clone(),
                    );
                    new_3.put(
                        Val::tuple([Val::Int(428), text("pow_")]),
                        proof_of_work.clone(),
                    );
                    new_3.put(Val::tuple([Val::Int(428), Val::None]), signin.clone());
                    new_3.put(
                        Val::tuple([Val::Int(403), text("signin_required")]),
                        signin.clone(),
                    );
                    new_3.put(
                        Val::tuple([Val::Int(403), text("access_denied")]),
                        signin.clone(),
                    );
                    new_3.done()
                }),
        )
        .await?;
        if !(world
            .is_instance(
                &world
                    .call(&payload, "get", Args::new([text("access_token")]))
                    .await?,
                &world.name("builtins:str")?,
            )
            .await?)
            || !(world
                .is_true(&item(world, &payload, &text("access_token")).await?)
                .await?)
        {
            world
                .call(
                    &world.look_up("hermes_cli.anon_auth:logger").await?,
                    "info",
                    Args::new([text("Nous free tier token exchange returned no token")]),
                )
                .await?;
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.anon_auth:_anon_err",
                    Args::new([
                        item(
                            world,
                            &world
                                .look_up("hermes_cli.anon_auth:ANON_FAILURE_COPY")
                                .await?,
                            &world
                                .look_up("hermes_cli.anon_auth:ANON_SERVER_ERROR")
                                .await?,
                        )
                        .await?,
                        world
                            .look_up("hermes_cli.anon_auth:ANON_SERVER_ERROR")
                            .await?,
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
                    "hermes_cli.anon_auth:is_connectors_only",
                    Args::new([item(world, &payload, &text("access_token")).await?]),
                )
                .await?,
            )
            .await?)
        {
            world
                .call(
                    &anon_challenge.get(),
                    "note_optional_challenges",
                    Args::new([payload.clone(), portal_base_url.get()]),
                )
                .await?;
        }
        Ok(payload.clone())
    })
}

/// `hermes_cli.anon_auth:exchange_anon_jwt.<locals>.challenge`
fn exchange_anon_jwt_challenge(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let anon_challenge = locals.shared("anon_challenge");
        let anon_token = locals.shared("anon_token");
        let auth_state = locals.shared("auth_state");
        let portal_base_url = locals.shared("portal_base_url");
        world
            .call(
                &anon_challenge.get(),
                "challenge_error",
                Args::new([body.clone()])
                    .with("portal_base_url", portal_base_url.get())
                    .with("anon_token", anon_token.get())
                    .with("auth_state", auth_state.get()),
            )
            .await
    })
}

/// `hermes_cli.anon_auth:exchange_anon_jwt.<locals>.signin`
fn exchange_anon_jwt_signin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let body = locals.take("body");
        let anon_challenge = locals.shared("anon_challenge");
        world
            .call(
                &anon_challenge.get(),
                "signin_required_error",
                Args::new([world
                    .call(&body, "get", Args::new([text("message")]))
                    .await?]),
            )
            .await
    })
}

/// `hermes_cli.anon_auth:exchange_anon_jwt.<locals>.proof_of_work`
fn exchange_anon_jwt_proof_of_work(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        call(
            world,
            "hermes_cli.anon_auth:_anon_err",
            Args::new([
                item(
                    world,
                    &world
                        .look_up("hermes_cli.anon_auth:ANON_FAILURE_COPY")
                        .await?,
                    &world
                        .look_up("hermes_cli.anon_auth:ANON_POW_REQUIRED")
                        .await?,
                )
                .await?,
                world
                    .look_up("hermes_cli.anon_auth:ANON_POW_REQUIRED")
                    .await?,
            ]),
        )
        .await
    })
}

/// `hermes_cli.anon_auth:apply_exchange_to_state`
fn apply_exchange_to_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let exchanged = locals.take("exchanged");
        let nous_jwt_deadline = world
            .look_up("hermes_cli.auth_nous:_nous_jwt_deadline")
            .await?;
        let validate_nous_inference_url_from_network = world
            .look_up("hermes_cli.auth_nous:_validate_nous_inference_url_from_network")
            .await?;
        let access_token = item(world, &exchanged, &text("access_token")).await?;
        let claims = call(
            world,
            "hermes_cli.anon_auth:_decode_jwt_claims",
            Args::new([access_token.clone()]),
        )
        .await?;
        let now = world
            .call(
                &world.look_up("hermes_cli.anon_auth:datetime").await?,
                "now",
                Args::new([world.look_up("hermes_cli.anon_auth:UTC").await?]),
            )
            .await?;
        let deadline = world
            .call(
                &nous_jwt_deadline,
                "__call__",
                Args::new([
                    claims.clone(),
                    world.call(&now, "isoformat", Args::default()).await?,
                ]),
            )
            .await?;
        let mut expires_at = Val::None;
        if !deadline.is_none() {
            expires_at = world
                .call(
                    &world.look_up("hermes_cli.anon_auth:datetime").await?,
                    "fromtimestamp",
                    Args::new([deadline.clone()])
                        .with("tz", world.look_up("hermes_cli.anon_auth:UTC").await?),
                )
                .await?;
        } else {
            expires_at = op(
                world,
                Op::Add,
                &now,
                &call(
                    world,
                    "hermes_cli.anon_auth:timedelta",
                    Args::default().with(
                        "seconds",
                        call(
                            world,
                            "builtins:int",
                            Args::new([{
                                let first_1 = world
                                    .call(&exchanged, "get", Args::new([text("expires_in")]))
                                    .await?;
                                if world.is_true(&first_1).await? {
                                    first_1
                                } else {
                                    Val::Int(900)
                                }
                            }]),
                        )
                        .await?,
                    ),
                )
                .await?,
            )
            .await?;
        }
        if world
            .is_true(
                &call(
                    world,
                    "hermes_cli.anon_auth:is_connectors_only",
                    Args::new([access_token.clone()]),
                )
                .await?,
            )
            .await?
        {
            put_item(world, &state, &text("connectors_token"), {
                let new_2 = NewDict::default();
                new_2.put(text("access_token"), access_token.clone());
                new_2.put(
                    text("expires_at"),
                    world
                        .call(&expires_at, "isoformat", Args::default())
                        .await?,
                );
                new_2.done()
            })
            .await?;
            return Ok(Val::None);
        }
        let inference_url = {
            let first_3 = world
                .call(
                    &validate_nous_inference_url_from_network,
                    "__call__",
                    Args::new([world
                        .call(&exchanged, "get", Args::new([text("inference_base_url")]))
                        .await?]),
                )
                .await?;
            if world.is_true(&first_3).await? {
                first_3
            } else {
                world
                    .look_up("hermes_cli.anon_auth:DEFAULT_NOUS_WELCOME_URL")
                    .await?
            }
        };
        let mut scope = {
            let first_5 = world
                .call(&claims, "get", Args::new([text("scope")]))
                .await?;
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let first_4 = world.call(&claims, "get", Args::new([text("scp")])).await?;
                    if world.is_true(&first_4).await? {
                        first_4
                    } else {
                        world
                            .call(&state, "get", Args::new([text("scope")]))
                            .await?
                    }
                }
            }
        };
        if world
            .is_instance(
                &scope,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            scope = world
                .call(
                    &text(" "),
                    "join",
                    Args::new([list({
                        let mut all_6 = Vec::new();
                        let mut each_7 = Each::of(world, &scope).await?;
                        while let Some(thing_8) = each_7.next(world).await? {
                            let s = thing_8;
                            all_6.push(call(world, "builtins:str", Args::new([s.clone()])).await?);
                        }
                        all_6
                    })]),
                )
                .await?;
        }
        world
            .call(
                &state,
                "update",
                Args::default()
                    .with("access_token", access_token.clone())
                    .with("token_type", text("Bearer"))
                    .with("scope", scope.clone())
                    .with(
                        "obtained_at",
                        world.call(&now, "isoformat", Args::default()).await?,
                    )
                    .with(
                        "expires_at",
                        world
                            .call(&expires_at, "isoformat", Args::default())
                            .await?,
                    )
                    .with(
                        "expires_in",
                        call(
                            world,
                            "builtins:max",
                            Args::new([
                                Val::Int(0),
                                call(
                                    world,
                                    "builtins:int",
                                    Args::new([world
                                        .call(
                                            &op(world, Op::Sub, &expires_at, &now).await?,
                                            "total_seconds",
                                            Args::default(),
                                        )
                                        .await?]),
                                )
                                .await?,
                            ]),
                        )
                        .await?,
                    )
                    .with(
                        "account_tier",
                        call(
                            world,
                            "builtins:str",
                            Args::new([{
                                let first_9 = world
                                    .call(&claims, "get", Args::new([text("account_tier")]))
                                    .await?;
                                if world.is_true(&first_9).await? {
                                    first_9
                                } else {
                                    world
                                        .look_up("hermes_cli.anon_auth:ANON_ACCOUNT_TIER")
                                        .await?
                                }
                            }]),
                        )
                        .await?,
                    ),
            )
            .await?;
        put_item(
            world,
            &state,
            &text("inference_base_url"),
            inference_url.clone(),
        )
        .await?;
        let mut each_10 = Each::of(world, &Val::tuple([text("user_id"), text("org_id")])).await?;
        while let Some(thing_11) = each_10.next(world).await? {
            let key = thing_11;
            if world
                .is_true(
                    &world
                        .call(&exchanged, "get", Args::new([key.clone()]))
                        .await?,
                )
                .await?
            {
                put_item(world, &state, &key, item(world, &exchanged, &key).await?).await?;
            }
        }
        world
            .call(&state, "pop", Args::new([text("refresh_token"), Val::None]))
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.anon_auth:MintFailure.remaining`
fn mint_failure_remaining(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok(
            if !(world.is_true(&world.get(&this, "retryable").await?).await?) {
                Val::Float(0.0)
            } else {
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Float(0.0),
                        call(
                            world,
                            "builtins:round",
                            Args::new([
                                op(
                                    world,
                                    Op::Sub,
                                    &world.get(&this, "not_before").await?,
                                    &call(world, "time:monotonic", Args::default()).await?,
                                )
                                .await?,
                                Val::Int(3),
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?
            },
        )
    })
}

/// `hermes_cli.anon_auth:MintFailure.as_payload`
fn mint_failure_as_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("error_code"), world.get(&this, "code").await?);
            new_1.put(text("error"), world.get(&this, "message").await?);
            new_1.put(text("retryable"), world.get(&this, "retryable").await?);
            new_1.put(
                text("retry_after"),
                if world.is_true(&world.get(&this, "retryable").await?).await? {
                    call(
                        world,
                        "math:ceil",
                        Args::new([world.call(&this, "remaining", Args::default()).await?]),
                    )
                    .await?
                } else {
                    Val::Int(0)
                },
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.anon_auth:refresh_guest_state`
fn refresh_guest_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = locals.take("state");
        let client = locals.take("client");
        let purpose = locals.take("purpose");
        let portal_base_url = locals.take("portal_base_url");
        if (equal(world, &purpose, &text("inference")).await?)
            && !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.anon_auth:free_inference_active",
                        Args::new([state.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.anon_auth:AuthError",
                    Args::new([text("Hermes is not logged into Nous Portal.")])
                        .with("provider", text("nous"))
                        .with("code", text("nous_auth_missing")),
                )
                .await?,
            )
            .await);
        }
        let anon_token = world
            .call(&state, "get", Args::new([text("anon_token")]))
            .await?;
        if !(world
            .is_instance(&anon_token, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&anon_token).await?
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "hermes_cli.anon_auth:AnonCredentialDead",
                    Args::new([item(
                        world,
                        &world
                            .look_up("hermes_cli.anon_auth:ANON_FAILURE_COPY")
                            .await?,
                        &world
                            .look_up("hermes_cli.anon_auth:ANON_CREDENTIAL_DEAD")
                            .await?,
                    )
                    .await?])
                    .with(
                        "code",
                        world
                            .look_up("hermes_cli.anon_auth:ANON_CREDENTIAL_DEAD")
                            .await?,
                    ),
                )
                .await?,
            )
            .await);
        }
        let nous_portal_base_url = world
            .look_up("hermes_cli.auth:_nous_portal_base_url")
            .await?;
        let exchanged = call(
            world,
            "hermes_cli.anon_auth:exchange_anon_jwt",
            Args::new([
                client.clone(),
                {
                    let first_1 = portal_base_url.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(
                                &nous_portal_base_url,
                                "__call__",
                                Args::new([state.clone()]),
                            )
                            .await?
                    }
                },
                anon_token.clone(),
            ])
            .with("auth_state", state.clone())
            .with("purpose", purpose.clone()),
        )
        .await?;
        call(
            world,
            "hermes_cli.anon_auth:apply_exchange_to_state",
            Args::new([state.clone(), exchanged.clone()]),
        )
        .await?;
        item(world, &exchanged, &text("access_token")).await
    })
}

/// `hermes_cli.anon_auth:guest_notice_pending`
fn guest_notice_pending(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let state = call(
            world,
            "hermes_cli.anon_auth:current_nous_state",
            Args::default(),
        )
        .await?;
        Ok({
            let first_1 = call(
                world,
                "hermes_cli.anon_auth:free_inference_active",
                Args::new([state.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                Val::Bool(
                    !(world
                        .is_true(
                            &call(
                                world,
                                "builtins:bool",
                                Args::new([world
                                    .call(
                                        &state,
                                        "get",
                                        Args::new([world
                                            .look_up("hermes_cli.anon_auth:GUEST_NOTICE_FLAG")
                                            .await?]),
                                    )
                                    .await?]),
                            )
                            .await?,
                        )
                        .await?),
                )
            } else {
                first_1
            }
        })
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.anon_auth:_anon_err", anon_err),
    code!("hermes_cli.anon_auth:friendly_wait", friendly_wait),
    code!("hermes_cli.anon_auth:anon_failure_copy", anon_failure_copy),
    code!("hermes_cli.anon_auth:guest_allowed", guest_allowed),
    code!("hermes_cli.anon_auth:is_guest_state", is_guest_state),
    code!(
        "hermes_cli.anon_auth:current_nous_state",
        current_nous_state
    ),
    code!("hermes_cli.anon_auth:has_guest", has_guest),
    code!(
        "hermes_cli.anon_auth:on_local_desktop_backend",
        on_local_desktop_backend
    ),
    code!(
        "hermes_cli.anon_auth:free_inference_active",
        free_inference_active
    ),
    code!("hermes_cli.anon_auth:trial_model", trial_model),
    code!(
        "hermes_cli.anon_auth:has_free_tier_account",
        has_free_tier_account
    ),
    code!("hermes_cli.anon_auth:free_tier_route", free_tier_route),
    code!("hermes_cli.anon_auth:welcome_hosts", welcome_hosts),
    code!(
        "hermes_cli.anon_auth:pin_model_for_route",
        pin_model_for_route
    ),
    code!(
        "hermes_cli.anon_auth:route_is_welcome_host",
        route_is_welcome_host
    ),
    code!("hermes_cli.anon_auth:anon_secret", anon_secret),
    code!("hermes_cli.anon_auth:_anon_headers", anon_headers),
    code!(
        "hermes_cli.anon_auth:_raise_for_anon_status",
        raise_for_anon_status
    ),
    code!(
        "hermes_cli.anon_auth:is_connectors_only",
        is_connectors_only
    ),
    code!(
        "hermes_cli.anon_auth:held_connectors_token",
        held_connectors_token
    ),
    code!("hermes_cli.anon_auth:exchange_anon_jwt", exchange_anon_jwt),
    code!(
        "hermes_cli.anon_auth:apply_exchange_to_state",
        apply_exchange_to_state
    ),
    code!(
        "hermes_cli.anon_auth:MintFailure.remaining",
        mint_failure_remaining
    ),
    code!(
        "hermes_cli.anon_auth:MintFailure.as_payload",
        mint_failure_as_payload
    ),
    code!(
        "hermes_cli.anon_auth:refresh_guest_state",
        refresh_guest_state
    ),
    code!(
        "hermes_cli.anon_auth:guest_notice_pending",
        guest_notice_pending
    ),
];
