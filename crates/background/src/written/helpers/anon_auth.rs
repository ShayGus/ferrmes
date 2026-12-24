//! `hermes_cli.anon_auth` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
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
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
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
    code!(
        "hermes_cli.anon_auth:MintFailure.remaining",
        mint_failure_remaining
    ),
    code!(
        "hermes_cli.anon_auth:MintFailure.as_payload",
        mint_failure_as_payload
    ),
    code!(
        "hermes_cli.anon_auth:guest_notice_pending",
        guest_notice_pending
    ),
];
