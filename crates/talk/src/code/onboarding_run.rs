//! `hermes_cli.onboarding_run` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `hermes_cli.onboarding_run:_root_config`
fn root_config(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        op(
            world,
            Op::Div,
            &call(
                world,
                "hermes_cli.onboarding_run:get_default_hermes_root",
                Args::default(),
            )
            .await?,
            &text("config.yaml"),
        )
        .await
    })
}

/// `hermes_cli.onboarding_run:should_run`
fn should_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let assume_fresh = locals.take("assume_fresh");
        let value = call(
            world,
            "hermes_cli.onboarding_run:_explicit_run",
            Args::default(),
        )
        .await?;
        if !value.is_none() {
            return Ok(value.clone());
        }
        let probe = world.look_up("hermes_cli.install_state:probe").await?;
        Ok({
            let first_1 = assume_fresh.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .get(
                        &world.call(&probe, "__call__", Args::default()).await?,
                        "fresh",
                    )
                    .await?
            }
        })
    })
}

/// `hermes_cli.onboarding_run:_explicit_run`
fn explicit_run(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        let section = world
            .call(
                &world
                    .call(
                        &load_user_config_effective,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.onboarding_run:_root_config",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                "get",
                Args::new([text("onboarding")]),
            )
            .await?;
        let value = if world
            .is_instance(&section, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&section, "get", Args::new([text("run")]))
                .await?
        } else {
            Val::None
        };
        Ok(
            if world
                .is_instance(&value, &world.name("builtins:bool")?)
                .await?
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `hermes_cli.onboarding_run:latch_first_install`
fn latch_first_install(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let probe = world.look_up("hermes_cli.install_state:probe").await?;
        let reserve_trial = world
            .look_up("hermes_cli.install_state:reserve_trial")
            .await?;
        if (!call(
            world,
            "hermes_cli.onboarding_run:_explicit_run",
            Args::default(),
        )
        .await?
        .is_none())
            || !(world
                .is_true(
                    &world
                        .get(
                            &world.call(&probe, "__call__", Args::default()).await?,
                            "fresh",
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        call(
            world,
            "hermes_cli.onboarding_run:set_run",
            Args::new([Val::Bool(true)]),
        )
        .await?;
        world
            .call(&reserve_trial, "__call__", Args::default())
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.onboarding_run:_apply_onboarding_fields`
fn apply_onboarding_fields(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let config = locals.take("config");
        let value = locals.take("value");
        let mark_profile_offered = locals.take("mark_profile_offered");
        let mut step = locals.take("step");
        let restart = locals.take("restart");
        let sessionless = locals.take("sessionless");
        let profile_build_flag = world.look_up("agent.onboarding:PROFILE_BUILD_FLAG").await?;
        let config_mod = world.look_up("hermes_cli.config").await?;
        let section = world
            .call(
                &config_mod,
                "_ensure_dict",
                Args::new([config.clone(), text("onboarding")]),
            )
            .await?;
        if world.is_true(&value).await?
            && (world.is_true(&sessionless).await? || !step.is_none())
            && matches!(
                world
                    .call(&section, "get", Args::new([text("run")]))
                    .await?,
                Val::Bool(false)
            )
            && !world.is_true(&restart).await?
        {
            return Ok(Val::Bool(false));
        }
        if world.is_true(&sessionless).await?
            && world.is_true(&value).await?
            && step.is_none()
            && !world.is_true(&restart).await?
        {
            let saved_step = world
                .call(&section, "get", Args::new([text("step")]))
                .await?;
            step = if contains(
                world,
                &Val::tuple([text("preferences"), text("model")]),
                &saved_step,
            )
            .await?
            {
                saved_step.clone()
            } else {
                text("preferences")
            };
        }
        put_item(world, &section, &text("run"), value.clone()).await?;
        if !step.is_none() {
            put_item(world, &section, &text("step"), step.clone()).await?;
        }
        if world.is_true(&mark_profile_offered).await? {
            let new_1 = Val::Bool(true);
            put_item(
                world,
                &world
                    .call(
                        &config_mod,
                        "_ensure_dict",
                        Args::new([section.clone(), text("seen")]),
                    )
                    .await?,
                &profile_build_flag,
                new_1,
            )
            .await?;
        }
        Ok(Val::Bool(true))
    })
}

/// `hermes_cli.onboarding_run:set_run`
fn set_run(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let value = locals.take("value");
        let mark_profile_offered = locals.take("mark_profile_offered");
        let step = locals.take("step");
        let restart = locals.take("restart");
        let sessionless = locals.take("sessionless");
        if !step.is_none()
            && (!contains(
                world,
                &Val::tuple([text("preferences"), text("model")]),
                &step,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "builtins:ValueError",
                    Args::new([text("Unknown setup step")]),
                )
                .await?,
            )
            .await);
        }
        let config_mod = world.look_up("hermes_cli.config").await?;
        let read_config_doc = world
            .look_up("hermes_cli.config_backend:read_config_doc")
            .await?;
        let stamp_new_config = world
            .look_up("hermes_cli.config_version_stamp:stamp_new_config")
            .await?;
        let path = call(
            world,
            "hermes_cli.onboarding_run:_root_config",
            Args::default(),
        )
        .await?;
        let pinned_notices = list(vec![]);
        let scope_1 = world.get(&config_mod, "_CONFIG_LOCK").await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut created = Val::None;
            let mut config = Val::None;
            let mut done_3 = block(async {
                let raw = world
                    .call(&read_config_doc, "__call__", Args::new([path.clone()]))
                    .await?;
                created = Val::Bool(false);
                config = if world
                    .is_instance(&raw, &world.name("builtins:dict")?)
                    .await?
                {
                    call(world, "builtins:dict", Args::new([raw.clone()])).await?
                } else {
                    NewDict::default().done()
                };
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_4) = &done_3 {
                let error_4 = error_4.clone();
                if takes(world, &error_4, &world.name("builtins:FileNotFoundError")?).await? {
                    done_3 = block(async {
                        created = Val::Bool(true);
                        config = NewDict::default().done();
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            if !(world
                .is_true(
                    &call(
                        world,
                        "hermes_cli.onboarding_run:_apply_onboarding_fields",
                        Args::new([config.clone()])
                            .with("value", value.clone())
                            .with("mark_profile_offered", mark_profile_offered.clone())
                            .with("step", step.clone())
                            .with("restart", restart.clone())
                            .with("sessionless", sessionless.clone()),
                    )
                    .await?,
                )
                .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            if world.is_true(&created).await? {
                world
                    .call(
                        &stamp_new_config,
                        "__call__",
                        Args::new([world.get(&path, "parent").await?, config.clone()])
                            .with("pinned_out", pinned_notices.clone()),
                    )
                    .await?;
                let mut done_5 = block(async {
                    world
                        .call(
                            &config_mod,
                            "atomic_config_write",
                            Args::new([path.clone(), config.clone()])
                                .with("create_only", Val::Bool(true)),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
                if let Err(error_6) = &done_5 {
                    let error_6 = error_6.clone();
                    if takes(world, &error_6, &world.name("builtins:FileExistsError")?).await? {
                        done_5 = block(async {
                            world
                                .call(&pinned_notices, "clear", Args::default())
                                .await?;
                            config = world
                                .call(
                                    &config_mod,
                                    "read_user_config_raw",
                                    Args::new([path.clone()]),
                                )
                                .await?;
                            if !(world
                                .is_true(
                                    &call(
                                        world,
                                        "hermes_cli.onboarding_run:_apply_onboarding_fields",
                                        Args::new([config.clone()])
                                            .with("value", value.clone())
                                            .with(
                                                "mark_profile_offered",
                                                mark_profile_offered.clone(),
                                            )
                                            .with("step", step.clone())
                                            .with("restart", restart.clone())
                                            .with("sessionless", sessionless.clone()),
                                    )
                                    .await?,
                                )
                                .await?)
                            {
                                return Ok(Flow::Return(Val::None));
                            }
                            world
                                .call(
                                    &config_mod,
                                    "atomic_config_write",
                                    Args::new([path.clone(), config.clone()]),
                                )
                                .await?;
                            Ok(Flow::Next)
                        })
                        .await;
                    }
                }
                match done_5? {
                    Flow::Next => {}
                    flow @ Flow::Return(_) => return Ok(flow),
                    flow => return Ok(flow),
                }
            } else {
                world
                    .call(
                        &config_mod,
                        "atomic_config_write",
                        Args::new([path.clone(), config.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        if world.is_true(&pinned_notices).await? {
            let defer_startup_notice = world
                .look_up("hermes_cli.left_core_migration:defer_startup_notice")
                .await?;
            let mut each_7 = Each::of(world, &pinned_notices).await?;
            while let Some(thing_8) = each_7.next(world).await? {
                let note = thing_8;
                world
                    .call(
                        &defer_startup_notice,
                        "__call__",
                        Args::new([note.clone()]).with("home", world.get(&path, "parent").await?),
                    )
                    .await?;
            }
        }
        let onboarding_due = world.look_up("hermes_cli.onboarding_due").await?;
        world
            .call(&onboarding_due, "invalidate", Args::default())
            .await?;
        Ok(Val::None)
    })
}

/// `hermes_cli.onboarding_run:guide_progress`
fn guide_progress(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let load_user_config_effective = world
            .look_up("hermes_cli.config_effective:load_user_config_effective")
            .await?;
        let section = world
            .call(
                &world
                    .call(
                        &load_user_config_effective,
                        "__call__",
                        Args::new([call(
                            world,
                            "hermes_cli.onboarding_run:_root_config",
                            Args::default(),
                        )
                        .await?]),
                    )
                    .await?,
                "get",
                Args::new([text("onboarding")]),
            )
            .await?;
        let step = if world
            .is_instance(&section, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&section, "get", Args::new([text("step")]))
                .await?
        } else {
            Val::None
        };
        Ok({
            let new_1 = NewDict::default();
            new_1.put(
                text("step"),
                if contains(
                    world,
                    &Val::tuple([text("preferences"), text("model")]),
                    &step,
                )
                .await?
                {
                    step.clone()
                } else {
                    text("preferences")
                },
            );
            new_1.put(
                text("started"),
                Val::Bool(
                    contains(
                        world,
                        &Val::tuple([text("preferences"), text("model")]),
                        &step,
                    )
                    .await?,
                ),
            );
            new_1.done()
        })
    })
}

/// `hermes_cli.onboarding_run:retire_conversational_runs`
fn retire_conversational_runs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let db = locals.take("db");
        let persistence = locals.take("persistence");
        let end = world.look_up("session_rules.onboarding_flow:End").await?;
        let advance = world.look_up("agent.onboarding_record:advance").await?;
        let load = world.look_up("agent.onboarding_record:load").await?;
        let open_session_ids = world
            .look_up("agent.onboarding_record:open_session_ids")
            .await?;
        let run_tips = world.look_up("agent.onboarding_record:run_tips").await?;
        let retired = world
            .call(
                &open_session_ids,
                "__call__",
                Args::new([db.clone()]).with("persistence", persistence.clone()),
            )
            .await?;
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &run_tips,
                    "__call__",
                    Args::new([db.clone()]).with("persistence", persistence.clone()),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let session_id = thing_2;
            let record = world
                .call(
                    &load,
                    "__call__",
                    Args::new([db.clone(), session_id.clone()])
                        .with("persistence", persistence.clone()),
                )
                .await?;
            if record.is_none()
                || world
                    .is_true(
                        &world
                            .call(&record, "get", Args::new([text("sessionless")]))
                            .await?,
                    )
                    .await?
            {
                continue;
            }
            world
                .call(
                    &advance,
                    "__call__",
                    Args::new([
                        db.clone(),
                        session_id.clone(),
                        world
                            .call(
                                &end,
                                "__call__",
                                Args::new([text("replaced")]).with("sessionless", Val::Bool(true)),
                            )
                            .await?,
                    ])
                    .with("persistence", persistence.clone()),
                )
                .await?;
        }
        Ok(retired.clone())
    })
}

pub(super) static NAMES: Names = &[
    code!("hermes_cli.onboarding_run:_root_config", root_config),
    code!("hermes_cli.onboarding_run:should_run", should_run),
    code!("hermes_cli.onboarding_run:_explicit_run", explicit_run),
    code!(
        "hermes_cli.onboarding_run:latch_first_install",
        latch_first_install
    ),
    code!(
        "hermes_cli.onboarding_run:_apply_onboarding_fields",
        apply_onboarding_fields
    ),
    code!("hermes_cli.onboarding_run:set_run", set_run),
    code!("hermes_cli.onboarding_run:guide_progress", guide_progress),
    code!(
        "hermes_cli.onboarding_run:retire_conversational_runs",
        retire_conversational_runs
    ),
];
