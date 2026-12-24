//! `hermes_cli.runtime_readiness` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.runtime_readiness:missing_credentials_suffix`
fn missing_credentials_suffix(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let get_provider_profile = world.look_up("providers:get_provider_profile").await?;
        let name = world
            .call(
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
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
                        "strip",
                        Args::default(),
                    )
                    .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let profile = if world.is_true(&name).await? {
            world
                .call(&get_provider_profile, "__call__", Args::new([name.clone()]))
                .await?
        } else {
            Val::None
        };
        if profile.is_none() {
            return Ok(text(""));
        }
        let mut hint = Val::None;
        let mut done_2 = block(async {
            hint = world
                .call(&profile, "missing_credentials_hint", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
if !contains(world, &world.look_up("hermes_cli.runtime_readiness:_HINT_FAILURES_LOGGED").await?, &name).await? {
world.call(&world.look_up("hermes_cli.runtime_readiness:_HINT_FAILURES_LOGGED").await?, "add", Args::new([name.clone()])).await?;
world.call(&world.look_up("hermes_cli.runtime_readiness:logger").await?, "warning", Args::new([text("%s missing_credentials_hint failed; showing the error without it"), name.clone()]).with("exc_info", error_3.clone())).await?;
}
return Ok(Flow::Return(text("")));
}).await;
            }
        }
        match done_2? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if world
                .is_instance(&hint, &world.name("builtins:str")?)
                .await?
                && world
                    .is_true(&world.call(&hint, "strip", Args::default()).await?)
                    .await?
            {
                {
                    let mut shown_4 = String::new();
                    shown_4.push_str(" ");
                    shown_4 += &shown(
                        world,
                        &world.call(&hint, "strip", Args::default()).await?,
                        ' ',
                        "",
                    )
                    .await?;
                    Val::from(shown_4)
                }
            } else {
                text("")
            },
        )
    })
}

/// `hermes_cli.runtime_readiness:readiness_failure`
fn readiness_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let exc = locals.take("exc");
        let localruntimeunavailableerror = world
            .look_up("hermes_cli.runtime_provider_custom:LocalRuntimeUnavailableError")
            .await?;
        let code_ = if world
            .is_instance(&exc, &localruntimeunavailableerror)
            .await?
        {
            {
                let new_1 = NewDict::default();
                new_1.put(text("error_code"), world.get(&exc, "error_code").await?);
                new_1.done()
            }
        } else {
            NewDict::default().done()
        };
        Ok({
            let new_2 = NewDict::default();
            new_2.put(text("ok"), Val::Bool(false));
            new_2.put(
                text("error"),
                call(world, "builtins:str", Args::new([exc.clone()])).await?,
            );
            new_2.all(&code_, world).await?;
            new_2.done()
        })
    })
}

/// `hermes_cli.runtime_readiness:runtime_has_credentials`
fn runtime_has_credentials(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime = locals.take("runtime");
        let has_usable_secret = world.look_up("hermes_cli.auth:has_usable_secret").await?;
        let api_key = world
            .call(&runtime, "get", Args::new([text("api_key")]))
            .await?;
        if world
            .is_true(&call(world, "builtins:callable", Args::new([api_key.clone()])).await?)
            .await?
            || world
                .is_true(
                    &world
                        .call(&runtime, "get", Args::new([text("command")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        let text_ = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = api_key.clone();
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
        Ok({
            let first_2 = Val::Bool(
                contains(
                    world,
                    &set(world, vec![text("aws-sdk"), text("no-key-required")]).await?,
                    &text_,
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                world
                    .call(&has_usable_secret, "__call__", Args::new([text_.clone()]))
                    .await?
            }
        })
    })
}

/// `hermes_cli.runtime_readiness:check_runtime_readiness`
fn check_runtime_readiness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let requested = locals.take("requested");
        let strict_profile_scope = locals.take("strict_profile_scope");
        let resolve = locals.take("resolve");
        let load_config = world.look_up("hermes_cli.config:load_config").await?;
        let has_any_provider_configured = world
            .look_up("hermes_cli.main:_has_any_provider_configured")
            .await?;
        let resolve_runtime_provider = world
            .look_up("hermes_cli.runtime_provider:resolve_runtime_provider")
            .await?;
        let resolve_runtime_with_fallback = world
            .look_up("hermes_cli.runtime_provider:resolve_runtime_with_fallback")
            .await?;
        let config = world
            .call(&load_config, "__call__", Args::default())
            .await?;
        let cfg_model = world
            .call(&config, "get", Args::new([text("model")]))
            .await?;
        let mut configured_model = Val::None;
        if world
            .is_instance(&cfg_model, &world.name("builtins:dict")?)
            .await?
        {
            configured_model = {
                let first_1 = call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = world
                            .call(&cfg_model, "get", Args::new([text("default")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            {
                                let first_2 = world
                                    .call(&cfg_model, "get", Args::new([text("model")]))
                                    .await?;
                                if world.is_true(&first_2).await? {
                                    first_2
                                } else {
                                    text("")
                                }
                            }
                        }
                    }]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            };
        } else {
            configured_model = if world
                .is_instance(&cfg_model, &world.name("builtins:str")?)
                .await?
                && world.is_true(&cfg_model).await?
            {
                cfg_model.clone()
            } else {
                Val::None
            };
        }
        let model = Shared::of(Val::None);
        let mut runtime = Val::None;
        if !resolve.is_none() {
            let [part_4, part_5] = unpack(
                world,
                &world.call(&resolve, "__call__", Args::default()).await?,
            )
            .await?;
            model.set(part_4);
            runtime = part_5;
        } else if world.is_true(&requested).await? {
            model.set(configured_model.clone());
            runtime = world
                .call(
                    &resolve_runtime_provider,
                    "__call__",
                    Args::default()
                        .with("requested", requested.clone())
                        .with("target_model", configured_model.clone()),
                )
                .await?;
        } else {
            let [part_6, part_7] = unpack(
                world,
                &world
                    .call(
                        &resolve_runtime_with_fallback,
                        "__call__",
                        Args::new([config.clone()]).with("target_model", configured_model.clone()),
                    )
                    .await?,
            )
            .await?;
            runtime = part_6;
            let entry = part_7;
            model.set({
                let first_9 = world
                    .call(
                        &{
                            let first_10 = entry.clone();
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("model")]),
                    )
                    .await?;
                if world.is_true(&first_9).await? {
                    first_9
                } else {
                    {
                        let first_8 = configured_model.clone();
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            world
                                .call(&runtime, "get", Args::new([text("model")]))
                                .await?
                        }
                    }
                }
            });
        }
        let configured = call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &has_any_provider_configured,
                    "__call__",
                    Args::default().with("strict_profile_scope", strict_profile_scope.clone()),
                )
                .await?]),
        )
        .await?;
        let provider = {
            let first_11 = world
                .call(&runtime, "get", Args::new([text("provider")]))
                .await?;
            if world.is_true(&first_11).await? {
                first_11
            } else {
                text("provider")
            }
        };
        let source = call(
            world,
            "builtins:str",
            Args::new([{
                let first_12 = world
                    .call(&runtime, "get", Args::new([text("source")]))
                    .await?;
                if world.is_true(&first_12).await? {
                    first_12
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        let pinned = {
            let first_14 = requested.clone();
            if world.is_true(&first_14).await? {
                first_14
            } else {
                if world
                    .is_instance(&cfg_model, &world.name("builtins:dict")?)
                    .await?
                {
                    world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_13 = world
                                        .call(&cfg_model, "get", Args::new([text("provider")]))
                                        .await?;
                                    if world.is_true(&first_13).await? {
                                        first_13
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
                }
            }
        };
        let blamed = Shared::of({
            let first_15 = pinned.clone();
            if world.is_true(&first_15).await? {
                first_15
            } else {
                provider.clone()
            }
        });
        let fail = world.closure(
            "hermes_cli.runtime_readiness:check_runtime_readiness.<locals>.fail",
            &[],
            check_runtime_readiness_fail,
            vec![
                Param {
                    name: "error",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "src",
                    kind: "",
                    default: None,
                },
            ],
            &[("blamed", &blamed), ("model", &model)],
        );
        if !world.is_true(&configured).await?
            && (equal(world, &provider, &text("bedrock")).await?)
            && (contains(
                world,
                &set(world, vec![text("iam-role"), text("aws-sdk-default-chain")]).await?,
                &source,
            )
            .await?)
        {
            return world
                .call(
                    &fail,
                    "__call__",
                    Args::new([text("No Hermes provider is configured."), source.clone()]),
                )
                .await;
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "hermes_cli.runtime_readiness:runtime_has_credentials",
                    Args::new([runtime.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return world
                .call(
                    &fail,
                    "__call__",
                    Args::new([
                        {
                            let mut shown_16 = String::new();
                            shown_16.push_str("No usable credentials found for ");
                            shown_16 += &shown(world, &blamed.get(), ' ', "").await?;
                            shown_16.push_str(".");
                            shown_16 += &shown(
                                world,
                                &call(
                                    world,
                                    "hermes_cli.runtime_readiness:missing_credentials_suffix",
                                    Args::new([blamed.get()]),
                                )
                                .await?,
                                ' ',
                                "",
                            )
                            .await?;
                            Val::from(shown_16)
                        },
                        world
                            .call(&runtime, "get", Args::new([text("source")]))
                            .await?,
                    ]),
                )
                .await;
        }
        let route_is_welcome_host = world
            .look_up("hermes_cli.anon_auth:route_is_welcome_host")
            .await?;
        Ok({
            let new_17 = NewDict::default();
            new_17.put(text("ok"), Val::Bool(true));
            new_17.put(
                text("provider"),
                world
                    .call(&runtime, "get", Args::new([text("provider")]))
                    .await?,
            );
            new_17.put(text("model"), model.get());
            new_17.put(
                text("source"),
                world
                    .call(&runtime, "get", Args::new([text("source")]))
                    .await?,
            );
            new_17.put(text("free_tier_route"), {
                let first_18 = Val::Bool(equal(world, &provider, &text("nous")).await?);
                if world.is_true(&first_18).await? {
                    world
                        .call(
                            &route_is_welcome_host,
                            "__call__",
                            Args::new([world
                                .call(&runtime, "get", Args::new([text("base_url")]))
                                .await?]),
                        )
                        .await?
                } else {
                    first_18
                }
            });
            new_17.done()
        })
    })
}

/// `hermes_cli.runtime_readiness:check_runtime_readiness.<locals>.fail`
fn check_runtime_readiness_fail(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let error = locals.take("error");
        let src = locals.take("src");
        let blamed = locals.shared("blamed");
        let model = locals.shared("model");
        Ok({
            let new_1 = NewDict::default();
            new_1.put(text("ok"), Val::Bool(false));
            new_1.put(text("provider"), blamed.get());
            new_1.put(text("model"), model.get());
            new_1.put(text("source"), src.clone());
            new_1.put(text("error"), error.clone());
            new_1.done()
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "hermes_cli.runtime_readiness:missing_credentials_suffix",
        missing_credentials_suffix
    ),
    code!(
        "hermes_cli.runtime_readiness:readiness_failure",
        readiness_failure
    ),
    code!(
        "hermes_cli.runtime_readiness:runtime_has_credentials",
        runtime_has_credentials
    ),
    code!(
        "hermes_cli.runtime_readiness:check_runtime_readiness",
        check_runtime_readiness
    ),
    code!(
        "hermes_cli.runtime_readiness:check_runtime_readiness.<locals>.fail",
        check_runtime_readiness_fail
    ),
];
