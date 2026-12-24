//! `gateway.session_cli_turn` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_cli_turn:rebind_api_text`
fn rebind_api_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message_id = locals.take("message_id");
        let text_ = locals.take("text");
        let bound = call(
            world,
            "gateway.session_cli_turn:_executing",
            Args::new([message_id.clone()]),
        )
        .await?;
        if !bound.is_none() {
            world
                .call(
                    &world.look_up("gateway.session_cli_turn:_cli_turn").await?,
                    "set",
                    Args::new([Val::tuple([item(world, &bound, &Val::Int(0)).await?, {
                        let new_1 = NewDict::default();
                        new_1
                            .all(&item(world, &bound, &Val::Int(1)).await?, world)
                            .await?;
                        new_1.put(text("api_text"), text_.clone());
                        new_1.done()
                    }])]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `gateway.session_cli_turn:rebind_model_override`
fn rebind_model_override(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let message_id = locals.take("message_id");
        let override_ = locals.take("override");
        let bound = call(
            world,
            "gateway.session_cli_turn:_executing",
            Args::new([message_id.clone()]),
        )
        .await?;
        if bound.is_none() {
            return Ok(Val::Bool(false));
        }
        world
            .call(
                &world.look_up("gateway.session_cli_turn:_cli_turn").await?,
                "set",
                Args::new([Val::tuple([item(world, &bound, &Val::Int(0)).await?, {
                    let new_1 = NewDict::default();
                    new_1
                        .all(&item(world, &bound, &Val::Int(1)).await?, world)
                        .await?;
                    new_1.put(text("model_override"), override_.clone());
                    new_1.done()
                }])]),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `gateway.session_cli_turn:one_turn_runtime`
fn one_turn_runtime(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let override_ = locals.take("override");
        let model = locals.take("model");
        let runtime_kwargs = locals.take("runtime_kwargs");
        let config = locals.take("config");
        let get_compatible_custom_providers = world
            .look_up("hermes_cli.config:get_compatible_custom_providers")
            .await?;
        let switch_model = world
            .look_up("hermes_cli.model_switch:switch_model")
            .await?;
        let result = world
            .call(
                &switch_model,
                "__call__",
                Args::default()
                    .with("raw_input", item(world, &override_, &text("model")).await?)
                    .with("current_provider", {
                        let first_1 = world
                            .call(&runtime_kwargs, "get", Args::new([text("provider")]))
                            .await?;
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("")
                        }
                    })
                    .with("current_model", {
                        let first_2 = model.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    })
                    .with("current_base_url", {
                        let first_3 = world
                            .call(&runtime_kwargs, "get", Args::new([text("base_url")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    })
                    .with("current_api_key", {
                        let first_4 = world
                            .call(&runtime_kwargs, "get", Args::new([text("api_key")]))
                            .await?;
                        if world.is_true(&first_4).await? {
                            first_4
                        } else {
                            text("")
                        }
                    })
                    .with("is_global", Val::Bool(false))
                    .with(
                        "explicit_provider",
                        world
                            .call(&override_, "get", Args::new([text("provider"), text("")]))
                            .await?,
                    )
                    .with(
                        "user_providers",
                        world
                            .call(
                                &{
                                    let first_5 = config.clone();
                                    if world.is_true(&first_5).await? {
                                        first_5
                                    } else {
                                        NewDict::default().done()
                                    }
                                },
                                "get",
                                Args::new([text("providers")]),
                            )
                            .await?,
                    )
                    .with(
                        "custom_providers",
                        world
                            .call(
                                &get_compatible_custom_providers,
                                "__call__",
                                Args::new([{
                                    let first_6 = config.clone();
                                    if world.is_true(&first_6).await? {
                                        first_6
                                    } else {
                                        NewDict::default().done()
                                    }
                                }]),
                            )
                            .await?,
                    ),
            )
            .await?;
        if !(world.is_true(&world.get(&result, "success").await?).await?) {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:RuntimeError",
                    Args::new([{
                        let first_8 = world.get(&result, "error_message").await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            {
                                let mut shown_7 = String::new();
                                shown_7.push_str("model ");
                                shown_7 += &shown(
                                    world,
                                    &item(world, &override_, &text("model")).await?,
                                    'r',
                                    "",
                                )
                                .await?;
                                shown_7.push_str(" could not be resolved");
                                Val::from(shown_7)
                            }
                        }
                    }]),
                )
                .await?,
            )
            .await);
        }
        let runtime = call(world, "builtins:dict", Args::new([runtime_kwargs.clone()])).await?;
        let current_provider = {
            let first_9 = world
                .call(&runtime_kwargs, "get", Args::new([text("provider")]))
                .await?;
            if world.is_true(&first_9).await? {
                first_9
            } else {
                text("")
            }
        };
        let same_provider = Val::Bool(
            equal(
                world,
                &world
                    .call(
                        &world
                            .call(
                                &{
                                    let first_10 = world.get(&result, "target_provider").await?;
                                    if world.is_true(&first_10).await? {
                                        first_10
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
                &world
                    .call(
                        &world
                            .call(&current_provider, "strip", Args::default())
                            .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?,
        );
        if world.is_true(&same_provider).await?
            && !(world
                .is_true(&world.get(&result, "alias_endpoint_applied").await?)
                .await?)
        {
            let model_derived_api_mode = world
                .look_up("hermes_cli.model_switch:model_derived_api_mode")
                .await?;
            let normalize_opencode_base_url = world
                .look_up("hermes_cli.models:normalize_opencode_base_url")
                .await?;
            let opencode_provider_family = world
                .look_up("hermes_cli.models:opencode_provider_family")
                .await?;
            if (!world
                .call(
                    &model_derived_api_mode,
                    "__call__",
                    Args::new([
                        world.get(&result, "target_provider").await?,
                        world.get(&result, "new_model").await?,
                    ]),
                )
                .await?
                .is_none())
                && world
                    .is_true(&world.get(&result, "api_mode").await?)
                    .await?
            {
                put_item(
                    world,
                    &runtime,
                    &text("api_mode"),
                    world.get(&result, "api_mode").await?,
                )
                .await?;
            }
            let api_mode = {
                let first_11 = world
                    .call(&runtime, "get", Args::new([text("api_mode")]))
                    .await?;
                if world.is_true(&first_11).await? {
                    first_11
                } else {
                    Val::None
                }
            };
            put_item(world, &runtime, &text("api_mode"), api_mode.clone()).await?;
            if world
                .is_true(
                    &world
                        .call(&runtime, "get", Args::new([text("base_url")]))
                        .await?,
                )
                .await?
                && world
                    .is_true(
                        &world
                            .call(
                                &opencode_provider_family,
                                "__call__",
                                Args::new([world.get(&result, "target_provider").await?]),
                            )
                            .await?,
                    )
                    .await?
            {
                put_item(
                    world,
                    &runtime,
                    &text("base_url"),
                    world
                        .call(
                            &normalize_opencode_base_url,
                            "__call__",
                            Args::new([
                                world.get(&result, "target_provider").await?,
                                api_mode.clone(),
                                item(world, &runtime, &text("base_url")).await?,
                            ]),
                        )
                        .await?,
                )
                .await?;
            }
        } else {
            world
                .call(
                    &runtime,
                    "update",
                    Args::default()
                        .with("credential_pool", Val::None)
                        .with("command", Val::None)
                        .with("args", list(vec![]))
                        .with("api_key", world.get(&result, "api_key").await?)
                        .with("base_url", world.get(&result, "base_url").await?)
                        .with("api_mode", {
                            let first_12 = world.get(&result, "api_mode").await?;
                            if world.is_true(&first_12).await? {
                                first_12
                            } else {
                                Val::None
                            }
                        })
                        .with(
                            "request_overrides",
                            call(
                                world,
                                "builtins:dict",
                                Args::new([{
                                    let first_13 = world.get(&result, "request_overrides").await?;
                                    if world.is_true(&first_13).await? {
                                        first_13
                                    } else {
                                        NewDict::default().done()
                                    }
                                }]),
                            )
                            .await?,
                        )
                        .with(
                            "capabilities",
                            call(
                                world,
                                "builtins:dict",
                                Args::new([{
                                    let first_14 =
                                        world.get(&result, "runtime_capabilities").await?;
                                    if world.is_true(&first_14).await? {
                                        first_14
                                    } else {
                                        NewDict::default().done()
                                    }
                                }]),
                            )
                            .await?,
                        ),
                )
                .await?;
        }
        world
            .call(
                &runtime,
                "update",
                Args::default()
                    .with("provider", world.get(&result, "target_provider").await?)
                    .with(
                        "requested_provider",
                        world.get(&result, "target_provider").await?,
                    ),
            )
            .await?;
        Ok(Val::tuple([
            world.get(&result, "new_model").await?,
            runtime.clone(),
        ]))
    })
}

/// `gateway.session_cli_turn:take_cli_result_fields`
fn take_cli_result_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let result = locals.take("result");
        let aux_before = locals.take("aux_before");
        let session_db = locals.take("session_db");
        let session_id = locals.take("session_id");
        let persistence = locals.take("persistence");
        if !(world
            .is_instance(&result, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(NewDict::default().done());
        }
        let fields = {
            let new_1 = NewDict::default();
            let mut each_2 = Each::of(
                world,
                &world
                    .look_up("gateway.session_cli_turn:_RESULT_PASSTHROUGH")
                    .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let key = thing_3;
                if !(contains(world, &result, &key).await?) {
                    continue;
                }
                new_1.put(
                    key.clone(),
                    world.call(&result, "get", Args::new([key.clone()])).await?,
                );
            }
            new_1.done()
        };
        put_item(world, &fields, &text("final_response"), {
            let first_4 = world
                .call(&result, "get", Args::new([text("final_response")]))
                .await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                text("")
            }
        })
        .await?;
        let steer = world
            .call(
                &result,
                "pop",
                Args::new([text("pending_steer"), Val::None]),
            )
            .await?;
        put_item(world, &fields, &text("pending_steer"), {
            let first_5 = steer.clone();
            if world.is_true(&first_5).await? {
                first_5
            } else {
                Val::None
            }
        })
        .await?;
        if !aux_before.is_none() {
            let attach_auxiliary_usage = world
                .look_up("hermes_cli.oneshot:_attach_auxiliary_usage")
                .await?;
            let holder = {
                let new_6 = NewDict::default();
                new_6.put(text("session_id"), {
                    let first_7 = world
                        .call(&result, "get", Args::new([text("session_id")]))
                        .await?;
                    if world.is_true(&first_7).await? {
                        first_7
                    } else {
                        session_id.clone()
                    }
                });
                new_6.done()
            };
            world
                .call(
                    &attach_auxiliary_usage,
                    "__call__",
                    Args::new([holder.clone(), session_db.clone(), aux_before.clone()])
                        .with("fallback_session_id", session_id.clone())
                        .with("persistence", persistence.clone()),
                )
                .await?;
            put_item(world, &fields, &text("auxiliary_usage"), {
                let first_8 = world
                    .call(&holder, "get", Args::new([text("auxiliary_usage")]))
                    .await?;
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    NewDict::default().done()
                }
            })
            .await?;
        }
        Ok(fields.clone())
    })
}

/// `gateway.session_cli_turn:run_classic_cli_turn`
fn run_classic_cli_turn(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let turn = locals.take("turn");
        let run = locals.take("run");
        if !(world
            .is_true(
                &call(
                    world,
                    "gateway.session_cli_turn:classic_cli_turn",
                    Args::new([turn.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return world.call(&run, "__call__", Args::default()).await;
        }
        let finite_turn_required = world
            .look_up("gateway.session_finite:finite_turn_required")
            .await?;
        let value_1 = Val::None;
        let mut aux_before = value_1.clone();
        let mut cli_persistence = value_1.clone();
        if matches!(
            world
                .call(&finite_turn_required, "__call__", Args::default())
                .await?,
            Val::Bool(true)
        ) {
            let auxiliary_usage = world.look_up("hermes_cli.oneshot:_auxiliary_usage").await?;
            cli_persistence = call(
                world,
                "builtins:getattr",
                Args::new([
                    world.get(&turn, "_runner").await?,
                    text("persistence"),
                    Val::None,
                ]),
            )
            .await?;
            aux_before = world
                .call(
                    &auxiliary_usage,
                    "__call__",
                    Args::new([
                        cli_persistence.clone(),
                        world.get(&turn, "_ctx.session_id").await?,
                    ])
                    .with("persistence", cli_persistence.clone()),
                )
                .await?;
        }
        let result = world.call(&run, "__call__", Args::default()).await?;
        world
            .set(
                &turn,
                "_cli_result_fields",
                call(
                    world,
                    "gateway.session_cli_turn:take_cli_result_fields",
                    Args::new([result.clone()])
                        .with("aux_before", aux_before.clone())
                        .with("session_id", world.get(&turn, "_ctx.session_id").await?)
                        .with("persistence", cli_persistence.clone()),
                )
                .await?,
            )
            .await?;
        Ok(result.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("gateway.session_cli_turn:rebind_api_text", rebind_api_text),
    code!(
        "gateway.session_cli_turn:rebind_model_override",
        rebind_model_override
    ),
    code!(
        "gateway.session_cli_turn:one_turn_runtime",
        one_turn_runtime
    ),
    code!(
        "gateway.session_cli_turn:take_cli_result_fields",
        take_cli_result_fields
    ),
    code!(
        "gateway.session_cli_turn:run_classic_cli_turn",
        run_classic_cli_turn
    ),
];
