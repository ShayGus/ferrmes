//! `cron.scheduler_provider` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_provider:_profile_entry`
fn profile_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let entry = locals.take("entry");
        Ok(
            if world
                .is_instance(&entry, &world.name("builtins:tuple")?)
                .await?
            {
                entry.clone()
            } else {
                Val::tuple([Val::None, entry.clone()])
            },
        )
    })
}

/// `cron.scheduler_provider:CronScheduler.name`
fn cron_scheduler_name(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `cron.scheduler_provider:CronScheduler.is_available`
fn cron_scheduler_is_available(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(true)) })
}

/// `cron.scheduler_provider:CronScheduler.start`
fn cron_scheduler_start(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `cron.scheduler_provider:CronScheduler.stop`
fn cron_scheduler_stop(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `cron.scheduler_provider:CronScheduler.on_jobs_changed`
fn cron_scheduler_on_jobs_changed(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `cron.scheduler_provider:CronScheduler.register_job`
fn cron_scheduler_register_job(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `cron.scheduler_provider:CronScheduler.unregister_job`
fn cron_scheduler_unregister_job(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `cron.scheduler_provider:CronScheduler.verify_fire`
fn cron_scheduler_verify_fire(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `cron.scheduler_provider:CronScheduler.supports_force_fire`
fn cron_scheduler_supports_force_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        call(
            world,
            "cron.scheduler_provider:provider_supports_force_fire",
            Args::new([this.clone()]),
        )
        .await
    })
}

/// `cron.scheduler_provider:CronScheduler.reconcile`
fn cron_scheduler_reconcile(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::None) })
}

/// `cron.scheduler_provider:provider_supports_force_fire`
fn provider_supports_force_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        call(
            world,
            "cron.scheduler_provider:provider_fire_due_accepts",
            Args::new([provider.clone(), text("force")]),
        )
        .await
    })
}

/// `cron.scheduler_provider:provider_fire_due_accepts`
fn provider_fire_due_accepts(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let name = locals.take("name");
        let mut parameters = Val::None;
        let mut done_1 = block(async {
            parameters = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "inspect:signature",
                                Args::new([world.get(&provider, "fire_due").await?]),
                            )
                            .await?,
                            "parameters",
                        )
                        .await?,
                    "values",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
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
        Ok(Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &parameters).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if (is_same(
                    &world.get(&p, "kind").await?,
                    &world.look_up("inspect:Parameter.VAR_KEYWORD").await?,
                )) || ((equal(world, &world.get(&p, "name").await?, &name).await?)
                    && (contains(
                        world,
                        &Val::tuple([
                            world
                                .look_up("inspect:Parameter.POSITIONAL_OR_KEYWORD")
                                .await?,
                            world.look_up("inspect:Parameter.KEYWORD_ONLY").await?,
                        ]),
                        &world.get(&p, "kind").await?,
                    )
                    .await?))
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        }))
    })
}

/// `cron.scheduler_provider:provider_claim_fire_kwargs`
fn provider_claim_fire_kwargs(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let occurrence = locals.take("occurrence");
        if !(world
            .is_instance(&occurrence, &world.name("builtins:str")?)
            .await?)
            || !world.is_true(&occurrence).await?
        {
            return Ok(NewDict::default().done());
        }
        let mut parameters = Val::None;
        let mut done_1 = block(async {
            parameters = world
                .call(
                    &world
                        .get(
                            &call(
                                world,
                                "inspect:signature",
                                Args::new([world.get(&provider, "claim_fire").await?]),
                            )
                            .await?,
                            "parameters",
                        )
                        .await?,
                    "values",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(
                world,
                &error_2,
                &Val::tuple([
                    world.name("builtins:TypeError")?,
                    world.name("builtins:ValueError")?,
                ]),
            )
            .await?
            {
                done_1 = block(async {
                    return Ok(Flow::Return(NewDict::default().done()));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        let accepts = Val::Bool({
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &parameters).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let p = thing_6;
                if (is_same(
                    &world.get(&p, "kind").await?,
                    &world.look_up("inspect:Parameter.VAR_KEYWORD").await?,
                )) || ((equal(world, &world.get(&p, "name").await?, &text("occurrence"))
                    .await?)
                    && (!is_same(
                        &world.get(&p, "kind").await?,
                        &world.look_up("inspect:Parameter.POSITIONAL_ONLY").await?,
                    )))
                {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        });
        Ok(if world.is_true(&accepts).await? {
            {
                let new_7 = NewDict::default();
                new_7.put(text("occurrence"), occurrence.clone());
                new_7.done()
            }
        } else {
            NewDict::default().done()
        })
    })
}

/// `cron.scheduler_provider:provider_supports_split_fire`
fn provider_supports_split_fire(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let provider = locals.take("provider");
        let cls = Shared::of(call(world, "builtins:type", Args::new([provider.clone()])).await?);
        let overrides = world.closure(
            "cron.scheduler_provider:provider_supports_split_fire.<locals>.overrides",
            &[],
            provider_supports_split_fire_overrides,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[("cls", &cls)],
        );
        if world
            .is_true(
                &world
                    .call(&overrides, "__call__", Args::new([text("claim_fire")]))
                    .await?,
            )
            .await?
            || world
                .is_true(
                    &world
                        .call(&overrides, "__call__", Args::new([text("fire_claimed")]))
                        .await?,
                )
                .await?
        {
            return Ok(Val::Bool(true));
        }
        Ok(Val::Bool(
            !(world
                .is_true(
                    &world
                        .call(&overrides, "__call__", Args::new([text("fire_due")]))
                        .await?,
                )
                .await?),
        ))
    })
}

/// `cron.scheduler_provider:provider_supports_split_fire.<locals>.overrides`
fn provider_supports_split_fire_overrides(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let cls = locals.shared("cls");
        let impl_ = call(
            world,
            "builtins:getattr",
            Args::new([cls.get(), name.clone(), Val::None]),
        )
        .await?;
        Ok(Val::Bool(
            !impl_.is_none()
                && (!is_same(
                    &impl_,
                    &call(
                        world,
                        "builtins:getattr",
                        Args::new([
                            world
                                .look_up("cron.scheduler_provider:CronScheduler")
                                .await?,
                            name.clone(),
                        ]),
                    )
                    .await?,
                )),
        ))
    })
}

/// `cron.scheduler_provider:_misfire_grace_minutes`
fn misfire_grace_minutes(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let cfg_get = world.look_up("hermes_cli.config:cfg_get").await?;
            let load_config = world.look_up("hermes_cli.config:load_config").await?;
            let config = world
                .call(&load_config, "__call__", Args::default())
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:float",
                    Args::new([world
                        .call(
                            &cfg_get,
                            "__call__",
                            Args::new([
                                config.clone(),
                                text("cron"),
                                text("misfire_grace_minutes"),
                            ])
                            .with(
                                "default",
                                world
                                    .look_up(
                                        "cron.scheduler_provider:DEFAULT_MISFIRE_GRACE_MINUTES",
                                    )
                                    .await?,
                            ),
                        )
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
                    return Ok(Flow::Return(
                        call(
                            world,
                            "builtins:float",
                            Args::new([world
                                .look_up("cron.scheduler_provider:DEFAULT_MISFIRE_GRACE_MINUTES")
                                .await?]),
                        )
                        .await?,
                    ));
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

pub(super) static NAMES: Names = &[
    code!("cron.scheduler_provider:_profile_entry", profile_entry),
    code!(
        "cron.scheduler_provider:CronScheduler.name",
        cron_scheduler_name
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.is_available",
        cron_scheduler_is_available
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.start",
        cron_scheduler_start
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.stop",
        cron_scheduler_stop
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.on_jobs_changed",
        cron_scheduler_on_jobs_changed
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.register_job",
        cron_scheduler_register_job
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.unregister_job",
        cron_scheduler_unregister_job
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.verify_fire",
        cron_scheduler_verify_fire
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.supports_force_fire",
        cron_scheduler_supports_force_fire
    ),
    code!(
        "cron.scheduler_provider:CronScheduler.reconcile",
        cron_scheduler_reconcile
    ),
    code!(
        "cron.scheduler_provider:provider_supports_force_fire",
        provider_supports_force_fire
    ),
    code!(
        "cron.scheduler_provider:provider_fire_due_accepts",
        provider_fire_due_accepts
    ),
    code!(
        "cron.scheduler_provider:provider_claim_fire_kwargs",
        provider_claim_fire_kwargs
    ),
    code!(
        "cron.scheduler_provider:provider_supports_split_fire",
        provider_supports_split_fire
    ),
    code!(
        "cron.scheduler_provider:_misfire_grace_minutes",
        misfire_grace_minutes
    ),
];
