//! `gateway.session_readiness` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `gateway.session_readiness:readiness`
fn readiness(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let actor = locals.take("actor");
        let params = locals.shared("params");
        let runtime = locals.shared("runtime");
        if (!contains(
            world,
            &world.get(&actor, "capabilities").await?,
            &text("session:create"),
        )
        .await?)
            || (!equal(
                world,
                &world.get(&actor, "profile_id").await?,
                &world.get(&authority.get(), "profile_id").await?,
            )
            .await?)
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_readiness:AuthorityRefusal",
                    Args::new([text("permission_denied")]),
                )
                .await?,
            )
            .await);
        }
        let allowed = if world.is_true(&runtime.get()).await? {
            set(world, vec![text("profile"), text("provider")]).await?
        } else {
            set(world, vec![text("profile")]).await?
        };
        if !(world
            .is_instance(&params.get(), &world.name("builtins:dict")?)
            .await?)
            || world
                .is_true(
                    &op(
                        world,
                        Op::Sub,
                        &call(world, "builtins:set", Args::new([params.get()])).await?,
                        &allowed,
                    )
                    .await?,
                )
                .await?
            || {
                let mut found_1 = false;
                let mut each_3 = Each::of(
                    world,
                    &world.call(&params.get(), "values", Args::default()).await?,
                )
                .await?;
                'search_2: while let Some(thing_4) = each_3.next(world).await? {
                    let value = thing_4;
                    if (!(world
                        .is_instance(&value, &world.name("builtins:str")?)
                        .await?))
                    {
                        found_1 = true;
                        break 'search_2;
                    }
                }
                found_1
            }
        {
            return Err(raised(
                world,
                &call(
                    world,
                    "gateway.session_readiness:AuthorityRefusal",
                    Args::new([text("invalid_params")]),
                )
                .await?,
            )
            .await);
        }
        if world
            .is_true(
                &world
                    .call(&params.get(), "get", Args::new([text("profile")]))
                    .await?,
            )
            .await?
        {
            let httpexception = world.look_up("fastapi:HTTPException").await?;
            let resolve_profile_dir = world
                .look_up("hermes_cli.web_server_profiles:_resolve_profile_dir")
                .await?;
            let mut home = Val::None;
            let mut done_5 = block(async {
                home = world
                    .call(
                        &world
                            .call(
                                &resolve_profile_dir,
                                "__call__",
                                Args::new([item(world, &params.get(), &text("profile")).await?]),
                            )
                            .await?,
                        "resolve",
                        Args::default(),
                    )
                    .await?;
                Ok(Flow::Next)
            })
            .await;
            if let Err(error_6) = &done_5 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &httpexception).await? {
                    done_5 = block(async {
                        return Err(raised_from(
                            world,
                            &call(
                                world,
                                "gateway.session_readiness:AuthorityRefusal",
                                Args::new([text("profile_mismatch")]),
                            )
                            .await?,
                            &Val::None,
                        )
                        .await);
                    })
                    .await;
                }
            }
            match done_5? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !equal(
                world,
                &home,
                &call(
                    world,
                    "gateway.session_readiness:Path",
                    Args::new([world.get(&authority.get(), "profile_id").await?]),
                )
                .await?,
            )
            .await?
            {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "gateway.session_readiness:AuthorityRefusal",
                        Args::new([text("profile_mismatch")]),
                    )
                    .await?,
                )
                .await);
            }
        }
        let probe = world.closure(
            "gateway.session_readiness:readiness.<locals>.probe",
            &[],
            readiness_probe,
            vec![],
            &[
                ("authority", &authority),
                ("params", &params),
                ("runtime", &runtime),
            ],
        );
        world
            .wait(call(world, "asyncio:to_thread", Args::new([probe.clone()])).await?)
            .await
    })
}

/// `gateway.session_readiness:readiness.<locals>.probe`
fn readiness_probe(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let authority = locals.shared("authority");
        let params = locals.shared("params");
        let runtime = locals.shared("runtime");
        let profile_runtime_scope = world.look_up("gateway.run:_profile_runtime_scope").await?;
        let has_any_provider_configured = world
            .look_up("hermes_cli.main:_has_any_provider_configured")
            .await?;
        let check_runtime_readiness = world
            .look_up("hermes_cli.runtime_readiness:check_runtime_readiness")
            .await?;
        let scope_1 = world
            .call(
                &profile_runtime_scope,
                "__call__",
                Args::new([call(
                    world,
                    "gateway.session_readiness:Path",
                    Args::new([world.get(&authority.get(), "profile_id").await?]),
                )
                .await?]),
            )
            .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let mut done_3 = block(async {
                if world.is_true(&runtime.get()).await? {
                    return Ok(Flow::Return(
                        world
                            .call(
                                &check_runtime_readiness,
                                "__call__",
                                Args::new([{
                                    let first_4 = world
                                        .call(&params.get(), "get", Args::new([text("provider")]))
                                        .await?;
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        Val::None
                                    }
                                }])
                                .with("strict_profile_scope", Val::Bool(true)),
                            )
                            .await?,
                    ));
                }
                return Ok(Flow::Return({
                    let new_5 = NewDict::default();
                    new_5.put(
                        text("provider_configured"),
                        call(
                            world,
                            "builtins:bool",
                            Args::new([world
                                .call(
                                    &has_any_provider_configured,
                                    "__call__",
                                    Args::default().with("strict_profile_scope", Val::Bool(true)),
                                )
                                .await?]),
                        )
                        .await?,
                    );
                    new_5.done()
                }));
            })
            .await;
            if let Err(error_6) = &done_3 {
                let error_6 = error_6.clone();
                if takes(world, &error_6, &world.name("builtins:Exception")?).await? {
                    let exc = Val::from(error_6.clone());
                    done_3 = block(async {
                        world
                            .call(
                                &world.look_up("gateway.session_readiness:logger").await?,
                                "debug",
                                Args::new([text("readiness probe failed")])
                                    .with("exc_info", error_6.clone()),
                            )
                            .await?;
                        if world.is_true(&runtime.get()).await? {
                            let readiness_failure = world
                                .look_up("hermes_cli.runtime_readiness:readiness_failure")
                                .await?;
                            return Ok(Flow::Return(
                                world
                                    .call(&readiness_failure, "__call__", Args::new([exc.clone()]))
                                    .await?,
                            ));
                        }
                        return Ok(Flow::Return({
                            let new_7 = NewDict::default();
                            new_7.put(text("ok"), Val::Bool(false));
                            new_7.put(
                                text("error"),
                                call(world, "builtins:str", Args::new([exc.clone()])).await?,
                            );
                            new_7.done()
                        }));
                    })
                    .await;
                }
            }
            match done_3? {
                Flow::Next => {}
                flow @ Flow::Return(_) => return Ok(flow),
                flow => return Ok(flow),
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

pub(super) static NAMES: Names = &[code!("gateway.session_readiness:readiness", readiness)];
