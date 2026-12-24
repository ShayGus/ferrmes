//! `cron.jobs_model_pin` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.jobs_model_pin:_main_model_pin`
fn main_model_pin(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let normalize_job_optional_text = world
            .look_up("cron.jobs:_normalize_job_optional_text")
            .await?;
        let configbackendunavailable = world
            .look_up("hermes_cli.config_backend:ConfigBackendUnavailable")
            .await?;
        let config_exists = world
            .look_up("hermes_cli.config_backend:config_exists")
            .await?;
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        let cfg_path = op(
            world,
            Op::Div,
            &call(
                world,
                "cron.jobs_model_pin:get_hermes_home",
                Args::default(),
            )
            .await?,
            &text("config.yaml"),
        )
        .await?;
        let mut cfg = Val::None;
        let mut done_1 = block(async {
            cfg = if world
                .is_true(
                    &world
                        .call(&config_exists, "__call__", Args::new([cfg_path.clone()]))
                        .await?,
                )
                .await?
            {
                world
                    .call(
                        &load_user_config_effective,
                        "__call__",
                        Args::new([cfg_path.clone()]),
                    )
                    .await?
            } else {
                NewDict::default().done()
            };
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &configbackendunavailable).await? {
                let exc = Val::from(error_2.clone());
                done_1 = block(async {
                    return Err(raised_from(
                        world,
                        &call(
                            world,
                            "builtins:ValueError",
                            Args::new([{
                                let mut shown_3 = String::new();
                                shown_3.push_str("cannot pin the job to the main model: ");
                                shown_3 +=
                                    &shown(world, &world.get(&exc, "code").await?, ' ', "").await?;
                                Val::from(shown_3)
                            }]),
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
        let model_cfg = {
            let first_4 = world.call(&cfg, "get", Args::new([text("model")])).await?;
            if world.is_true(&first_4).await? {
                first_4
            } else {
                NewDict::default().done()
            }
        };
        let mut model = if world
            .is_instance(&model_cfg, &world.name("builtins:dict")?)
            .await?
        {
            {
                let first_5 = world
                    .call(&model_cfg, "get", Args::new([text("default")]))
                    .await?;
                if world.is_true(&first_5).await? {
                    first_5
                } else {
                    world
                        .call(&model_cfg, "get", Args::new([text("model")]))
                        .await?
                }
            }
        } else {
            model_cfg.clone()
        };
        model = world
            .call(
                &normalize_job_optional_text,
                "__call__",
                Args::new([model.clone()]),
            )
            .await?;
        if !world.is_true(&model).await? {
            return Ok(Val::tuple([Val::None, Val::None]));
        }
        let mut provider = Val::None;
        let scope_6 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_6).await?;
        let done_7 = block(async {
            let resolve_runtime_provider = world
                .look_up("hermes_cli.runtime_provider:resolve_runtime_provider")
                .await?;
            let runtime = world
                .call(
                    &resolve_runtime_provider,
                    "__call__",
                    Args::default().with("requested", Val::None),
                )
                .await?;
            provider = world
                .call(
                    &normalize_job_optional_text,
                    "__call__",
                    Args::new([world
                        .call(&runtime, "get", Args::new([text("provider")]))
                        .await?]),
                )
                .await?;
            if world.is_true(&provider).await?
                && (equal(
                    world,
                    &world.call(&provider, "lower", Args::default()).await?,
                    &text("custom"),
                )
                .await?)
            {
                let requested = world
                    .call(
                        &normalize_job_optional_text,
                        "__call__",
                        Args::new([world
                            .call(&runtime, "get", Args::new([text("requested_provider")]))
                            .await?]),
                    )
                    .await?;
                let canonical_custom_identity = world
                    .look_up("hermes_cli.runtime_provider:canonical_custom_identity")
                    .await?;
                let get_named_custom_provider = world
                    .look_up("hermes_cli.runtime_provider_custom:_get_named_custom_provider")
                    .await?;
                if world.is_true(&requested).await?
                    && (!contains(
                        world,
                        &set(world, vec![text("custom"), text("auto")]).await?,
                        &world.call(&requested, "lower", Args::default()).await?,
                    )
                    .await?)
                    && (world
                        .call(
                            &get_named_custom_provider,
                            "__call__",
                            Args::new([requested.clone()]),
                        )
                        .await?
                        .is_none())
                {
                    provider = requested.clone();
                } else {
                    let scope_8 = call(
                        world,
                        "contextlib:suppress",
                        Args::new([world.name("builtins:Exception")?]),
                    )
                    .await?;
                    enter(world, &scope_8).await?;
                    let done_9 = block(async {
                        provider = {
                            let first_10 = world
                                .call(
                                    &canonical_custom_identity,
                                    "__call__",
                                    Args::default()
                                        .with(
                                            "base_url",
                                            call(
                                                world,
                                                "builtins:str",
                                                Args::new([{
                                                    let first_11 = world
                                                        .call(
                                                            &runtime,
                                                            "get",
                                                            Args::new([text("base_url")]),
                                                        )
                                                        .await?;
                                                    if world.is_true(&first_11).await? {
                                                        first_11
                                                    } else {
                                                        text("")
                                                    }
                                                }]),
                                            )
                                            .await?,
                                        )
                                        .with(
                                            "config_provider",
                                            call(
                                                world,
                                                "builtins:str",
                                                Args::new([{
                                                    let first_12 = requested.clone();
                                                    if world.is_true(&first_12).await? {
                                                        first_12
                                                    } else {
                                                        text("")
                                                    }
                                                }]),
                                            )
                                            .await?,
                                        )
                                        .with(
                                            "requested",
                                            call(
                                                world,
                                                "builtins:str",
                                                Args::new([{
                                                    let first_13 = requested.clone();
                                                    if world.is_true(&first_13).await? {
                                                        first_13
                                                    } else {
                                                        text("")
                                                    }
                                                }]),
                                            )
                                            .await?,
                                        ),
                                )
                                .await?;
                            if world.is_true(&first_10).await? {
                                first_10
                            } else {
                                provider.clone()
                            }
                        };
                        Ok(Flow::Next)
                    })
                    .await;
                    match leave(world, &scope_8, done_9).await? {
                        Flow::Next => {}
                        flow @ Flow::Return(_) => return Ok(flow),
                        flow => return Ok(flow),
                    }
                }
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_6, done_7).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::tuple([
            if world.is_true(&provider).await? {
                world.call(&provider, "lower", Args::default()).await?
            } else {
                Val::None
            },
            model.clone(),
        ]))
    })
}

pub(super) static NAMES: Names = &[code!("cron.jobs_model_pin:_main_model_pin", main_model_pin)];
