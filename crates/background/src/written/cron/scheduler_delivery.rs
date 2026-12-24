//! `cron.scheduler_delivery` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `cron.scheduler_delivery:_resolve_cron_surface_mode`
fn resolve_cron_surface_mode(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pconfig = locals.take("pconfig");
        let logical_platform_name = locals.take("logical_platform_name");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let extra = {
                let first_3 = call(
                    world,
                    "builtins:getattr",
                    Args::new([pconfig.clone(), text("extra"), Val::None]),
                )
                .await?;
                if world.is_true(&first_3).await? {
                    first_3
                } else {
                    NewDict::default().done()
                }
            };
            let sub = world
                .call(
                    &extra,
                    "get",
                    Args::new([world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_4 = logical_platform_name.clone();
                                    if world.is_true(&first_4).await? {
                                        first_4
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?]),
                )
                .await?;
            let mut raw = if world
                .is_instance(&sub, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&sub, "get", Args::new([text("cron_continuable_surface")]))
                    .await?
            } else {
                Val::None
            };
            if raw.is_none() {
                raw = world
                    .call(&extra, "get", Args::new([text("cron_continuable_surface")]))
                    .await?;
            }
            if !raw.is_none()
                && (equal(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([raw.clone()])).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &text("in_channel"),
                )
                .await?)
            {
                return Ok(Flow::Return(text("in_channel")));
            }
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(text("thread"))
    })
}

/// `cron.scheduler_delivery:_fresh_thread_overrides_origin_topic`
fn fresh_thread_overrides_origin_topic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let pconfig = locals.take("pconfig");
        let extra = {
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([pconfig.clone(), text("extra"), Val::None]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let raw = if world
            .is_instance(&extra, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(
                    &extra,
                    "get",
                    Args::new([text("cron_fresh_thread_per_run"), Val::Bool(false)]),
                )
                .await?
        } else {
            Val::Bool(false)
        };
        if world
            .is_instance(&raw, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(raw.clone());
        }
        world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("cron_fresh_thread_per_run must be true or false, got %r; keeping the origin topic"), raw.clone()])).await?;
        Ok(Val::Bool(false))
    })
}

/// `cron.scheduler_delivery:_origin_thread_is`
fn origin_thread_is(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let thread_id = locals.take("thread_id");
        let origin_thread = world
            .call(
                &{
                    let first_1 = call(
                        world,
                        "cron.scheduler_delivery:_resolve_origin",
                        Args::new([job.clone()]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        NewDict::default().done()
                    }
                },
                "get",
                Args::new([text("thread_id")]),
            )
            .await?;
        Ok(Val::Bool(
            !origin_thread.is_none()
                && (equal(
                    world,
                    &call(world, "builtins:str", Args::new([origin_thread.clone()])).await?,
                    &call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                )
                .await?),
        ))
    })
}

/// `cron.scheduler_delivery:_resolve_origin`
fn resolve_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let origin = world.call(&job, "get", Args::new([text("origin")])).await?;
        if world
            .is_instance(&origin, &world.name("builtins:dict")?)
            .await?
            && world
                .is_true(
                    &world
                        .call(&origin, "get", Args::new([text("platform")]))
                        .await?,
                )
                .await?
            && world
                .is_true(
                    &world
                        .call(&origin, "get", Args::new([text("chat_id")]))
                        .await?,
                )
                .await?
        {
            if contains(
                world,
                &world
                    .look_up("cron.scheduler_delivery:_NON_PUSH_ORIGIN_PLATFORMS")
                    .await?,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &origin, &text("platform")).await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?
            {
                return Ok(Val::None);
            }
            return Ok(origin.clone());
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_cron_mirror_delivery_enabled`
fn cron_mirror_delivery_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let mut cfg = locals.take("cfg");
        let per_job = world
            .call(&job, "get", Args::new([text("attach_to_session")]))
            .await?;
        if world
            .is_instance(&per_job, &world.name("builtins:bool")?)
            .await?
        {
            return Ok(per_job.clone());
        }
        let mut done_1 = block(async {
            if cfg.is_none() {
                cfg = {
                    let first_2 = world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_sched").await?,
                            "load_config",
                            Args::default(),
                        )
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        NewDict::default().done()
                    }
                };
            }
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:bool",
                    Args::new([world
                        .call(
                            &{
                                let first_3 = world
                                    .call(
                                        &cfg,
                                        "get",
                                        Args::new([text("cron"), NewDict::default().done()]),
                                    )
                                    .await?;
                                if world.is_true(&first_3).await? {
                                    first_3
                                } else {
                                    NewDict::default().done()
                                }
                            },
                            "get",
                            Args::new([text("mirror_delivery"), Val::Bool(false)]),
                        )
                        .await?]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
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
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_target_matches_origin`
fn target_matches_origin(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let origin = locals.take("origin");
        let platform_name = locals.take("platform_name");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        if !world.is_true(&origin).await?
            || (!equal(
                world,
                &world
                    .call(
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&origin, "get", Args::new([text("platform"), text("")]))
                                .await?]),
                        )
                        .await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
                &world
                    .call(
                        &call(world, "builtins:str", Args::new([platform_name.clone()])).await?,
                        "lower",
                        Args::default(),
                    )
                    .await?,
            )
            .await?)
            || (!equal(
                world,
                &call(
                    world,
                    "builtins:str",
                    Args::new([world
                        .call(&origin, "get", Args::new([text("chat_id"), text("")]))
                        .await?]),
                )
                .await?,
                &call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let origin_thread = world
            .call(&origin, "get", Args::new([text("thread_id")]))
            .await?;
        Ok(Val::Bool(
            origin_thread.is_none()
                || (equal(
                    world,
                    &call(world, "builtins:str", Args::new([origin_thread.clone()])).await?,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = thread_id.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                )
                .await?),
        ))
    })
}

/// `cron.scheduler_delivery:_target_mirror_eligible`
fn target_mirror_eligible(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let target = locals.take("target");
        let global_mirror = locals.take("global_mirror");
        let mut origin_match = locals.take("origin_match");
        if origin_match.is_none() {
            let origin = {
                let first_1 = call(
                    world,
                    "cron.scheduler_delivery:_resolve_origin",
                    Args::new([job.clone()]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            };
            origin_match = call(
                world,
                "cron.scheduler_delivery:_target_matches_origin",
                Args::new([
                    origin.clone(),
                    world
                        .call(&target, "get", Args::new([text("platform"), text("")]))
                        .await?,
                    world
                        .call(&target, "get", Args::new([text("chat_id"), text("")]))
                        .await?,
                    world
                        .call(&target, "get", Args::new([text("thread_id")]))
                        .await?,
                ]),
            )
            .await?;
        }
        if world.is_true(&origin_match).await? {
            return Ok(Val::Bool(true));
        }
        let resolved_from = world
            .call(&target, "get", Args::new([text("_resolved_from")]))
            .await?;
        if contains(
            world,
            &Val::tuple([text("origin_fallback"), text("home")]),
            &resolved_from,
        )
        .await?
        {
            let per_job = world
                .call(&job, "get", Args::new([text("attach_to_session")]))
                .await?;
            return Ok(
                if world
                    .is_instance(&per_job, &world.name("builtins:bool")?)
                    .await?
                {
                    per_job.clone()
                } else {
                    call(world, "builtins:bool", Args::new([global_mirror.clone()])).await?
                },
            );
        }
        if equal(world, &resolved_from, &text("explicit")).await? {
            return Ok(Val::Bool(matches!(
                world
                    .call(&job, "get", Args::new([text("attach_to_session")]))
                    .await?,
                Val::Bool(true)
            )));
        }
        Ok(Val::Bool(false))
    })
}

/// `cron.scheduler_delivery:_inchannel_seed_allowed`
fn inchannel_seed_allowed(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let is_dm = locals.take("is_dm");
        let user_id = locals.take("user_id");
        call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = is_dm.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    user_id.clone()
                }
            }]),
        )
        .await
    })
}

/// `cron.scheduler_delivery:_redact_cron_payload`
fn redact_cron_payload(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let what = locals.take("what");
        if !world.is_true(&text_).await? {
            return Ok(text_.clone());
        }
        let mut done_1 = block(async {
            let redact_sensitive_text = world.look_up("agent.redact:redact_sensitive_text").await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &redact_sensitive_text,
                        "__call__",
                        Args::new([text_.clone()]).with("force", Val::Bool(true)),
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "warning",
                            Args::new([
                                text("Failed to redact secrets from cron %s: %s"),
                                what.clone(),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(text("[REDACTED - redaction failed]")));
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

/// `cron.scheduler_delivery:_cron_display_name`
fn cron_display_name(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        call(
            world,
            "cron.scheduler_delivery:_redact_cron_payload",
            Args::new([
                {
                    let first_1 = world.call(&job, "get", Args::new([text("name")])).await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        world
                            .call(&job, "get", Args::new([text("id"), text("cron")]))
                            .await?
                    }
                },
                text("job name"),
            ]),
        )
        .await
    })
}

/// `cron.scheduler_delivery:_cron_mirror_message`
fn cron_mirror_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let text_ = locals.take("text");
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("[Cron delivery: ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "cron.scheduler_delivery:_cron_display_name",
                    Args::new([job.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            shown_1.push_str("]\n");
            shown_1 += &shown(world, &text_, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `cron.scheduler_delivery:_maybe_mirror_cron_delivery`
fn maybe_mirror_cron_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let platform_name = locals.take("platform_name");
        let chat_id = locals.take("chat_id");
        let mirror_text = locals.take("mirror_text");
        let thread_id = locals.take("thread_id");
        let user_id = locals.take("user_id");
        let enabled = locals.take("enabled");
        if !world.is_true(&enabled).await? {
            return Ok(Val::None);
        }
        let text_ = world
            .call(
                &{
                    let first_1 = mirror_text.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&text_).await? {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
let mirror_to_session = world.look_up("gateway.mirror:mirror_to_session").await?;
let ok_ = world.call(&mirror_to_session, "__call__", Args::new([platform_name.clone(), call(world, "builtins:str", Args::new([chat_id.clone()])).await?, call(world, "cron.scheduler_delivery:_cron_mirror_message", Args::new([job.clone(), text_.clone()])).await?]).with("source_label", text("cron")).with("thread_id", thread_id.clone()).with("user_id", user_id.clone()).with("role", text("user"))).await?;
if world.is_true(&ok_).await? {
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "info", Args::new([text("Job '%s': mirrored delivery into %s:%s session transcript"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?, platform_name.clone(), chat_id.clone()])).await?;
}
else {
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "debug", Args::new([text("Job '%s': delivery mirror skipped for %s:%s (no matching gateway session — cold start)"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?, platform_name.clone(), chat_id.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "debug",
                            Args::new([
                                text("Job '%s': delivery mirror failed for %s:%s: %s"),
                                world
                                    .call(&job, "get", Args::new([text("id"), text("?")]))
                                    .await?,
                                platform_name.clone(),
                                chat_id.clone(),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_open_continuable_cron_thread`
fn open_continuable_cron_thread(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let adapter = locals.take("adapter");
        let chat_id = locals.take("chat_id");
        let loop_ = locals.take("loop");
        let create_thread = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("create_handoff_thread"), Val::None]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([create_thread.clone()]),
                )
                .await?,
            )
            .await?)
            || loop_.is_none()
        {
            return Ok(Val::None);
        }
        let thread_name = {
            let mut shown_1 = String::new();
            shown_1.push_str("Hermes — ");
            shown_1 += &shown(
                world,
                &call(
                    world,
                    "cron.scheduler_delivery:_cron_display_name",
                    Args::new([job.clone()]),
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_1)
        };
        let mut done_2 = block(async {
            let safe_schedule_threadsafe = world
                .look_up("agent.async_utils:safe_schedule_threadsafe")
                .await?;
            let coro = world
                .call(
                    &create_thread,
                    "__call__",
                    Args::new([
                        call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                        thread_name.clone(),
                    ]),
                )
                .await?;
            let future = world
                .call(
                    &safe_schedule_threadsafe,
                    "__call__",
                    Args::new([coro.clone(), loop_.clone()]),
                )
                .await?;
            if future.is_none() {
                return Ok(Flow::Return(Val::None));
            }
            let new_thread_id = world
                .call(
                    &future,
                    "result",
                    Args::default().with("timeout", Val::Int(30)),
                )
                .await?;
            return Ok(Flow::Return(if world.is_true(&new_thread_id).await? {
                call(world, "builtins:str", Args::new([new_thread_id.clone()])).await?
            } else {
                Val::None
            }));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_2 = block(async {
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "debug", Args::new([text("Job '%s': create_handoff_thread failed on %s — falling back to DM-session mirror: %s"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?, call(world, "builtins:getattr", Args::new([adapter.clone(), text("name"), text("?")])).await?, e.clone()])).await?;
return Ok(Flow::Return(Val::None));
}).await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_seed_cron_session`
fn seed_cron_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let adapter = locals.take("adapter");
        let platform_name = locals.take("platform_name");
        let chat_id = locals.take("chat_id");
        let text_ = locals.take("text");
        let thread_id = locals.take("thread_id");
        let chat_type = locals.take("chat_type");
        let user_id = locals.take("user_id");
        let user_name = locals.take("user_name");
        let chat_name = locals.take("chat_name");
        let scope_id = locals.take("scope_id");
        let discord_keys_on_thread = locals.take("discord_keys_on_thread");
        let platform = world.look_up("gateway.config:Platform").await?;
        let sessionsource = world.look_up("gateway.session:SessionSource").await?;
        let mirror_to_session = world.look_up("gateway.mirror:mirror_to_session").await?;
        let mut seeded_session_id = Val::None;
        let session_store = call(
            world,
            "builtins:getattr",
            Args::new([adapter.clone(), text("_session_store"), Val::None]),
        )
        .await?;
        if !session_store.is_none() {
            let mut platform_enum = Val::None;
            let mut done_1 = block(async {
                platform_enum = world
                    .call(
                        &platform,
                        "__call__",
                        Args::new([world.call(&platform_name, "lower", Args::default()).await?]),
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
                        world.name("builtins:ValueError")?,
                        world.name("builtins:KeyError")?,
                    ]),
                )
                .await?
                {
                    done_1 = block(async {
                        platform_enum = Val::None;
                        Ok(Flow::Next)
                    })
                    .await;
                }
            }
            match done_1? {
                Flow::Next => {}
                Flow::Return(value) => return Ok(value),
                Flow::Break | Flow::Continue => {}
            }
            if !platform_enum.is_none() {
                let seed_chat_id = if world.is_true(&discord_keys_on_thread).await?
                    && (equal(
                        world,
                        &platform_enum,
                        &world.get(&platform, "DISCORD").await?,
                    )
                    .await?)
                {
                    call(world, "builtins:str", Args::new([thread_id.clone()])).await?
                } else {
                    call(world, "builtins:str", Args::new([chat_id.clone()])).await?
                };
                let dest_source = world
                    .call(
                        &sessionsource,
                        "__call__",
                        Args::default()
                            .with("platform", platform_enum.clone())
                            .with("chat_id", seed_chat_id.clone())
                            .with("chat_name", chat_name.clone())
                            .with("chat_type", chat_type.clone())
                            .with("user_id", user_id.clone())
                            .with("user_name", user_name.clone())
                            .with("thread_id", thread_id.clone())
                            .with(
                                "scope_id",
                                if world.is_true(&scope_id).await? {
                                    call(world, "builtins:str", Args::new([scope_id.clone()]))
                                        .await?
                                } else {
                                    Val::None
                                },
                            ),
                    )
                    .await?;
                let entry = world
                    .call(
                        &session_store,
                        "get_or_create_session",
                        Args::new([dest_source.clone()]),
                    )
                    .await?;
                seeded_session_id = call(
                    world,
                    "builtins:getattr",
                    Args::new([entry.clone(), text("session_id"), Val::None]),
                )
                .await?;
            }
        }
        world
            .call(
                &mirror_to_session,
                "__call__",
                Args::new([
                    platform_name.clone(),
                    call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                    call(
                        world,
                        "cron.scheduler_delivery:_cron_mirror_message",
                        Args::new([job.clone(), text_.clone()]),
                    )
                    .await?,
                ])
                .with("source_label", text("cron"))
                .with("thread_id", thread_id.clone())
                .with("user_id", user_id.clone())
                .with("role", text("user"))
                .with("session_id", seeded_session_id.clone()),
            )
            .await
    })
}

/// `cron.scheduler_delivery:_seed_cron_thread_session`
fn seed_cron_thread_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let adapter = locals.take("adapter");
        let platform_name = locals.take("platform_name");
        let chat_id = locals.take("chat_id");
        let thread_id = locals.take("thread_id");
        let mirror_text = locals.take("mirror_text");
        let chat_name = locals.take("chat_name");
        let is_dm = locals.take("is_dm");
        let scope_id = locals.take("scope_id");
        let text_ = world
            .call(
                &{
                    let first_1 = mirror_text.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&text_).await? {
            return Ok(Val::None);
        }
        let mut done_2 = block(async {
let ok_ = call(world, "cron.scheduler_delivery:_seed_cron_session", Args::new([job.clone(), adapter.clone(), platform_name.clone(), chat_id.clone(), text_.clone()]).with("thread_id", call(world, "builtins:str", Args::new([thread_id.clone()])).await?).with("chat_type", if world.is_true(&is_dm).await? { text("dm") } else { world.call(&world.look_up("cron.scheduler_delivery:_THREAD_REPLY_CHAT_TYPE").await?, "get", Args::new([world.call(&platform_name, "lower", Args::default()).await?, text("thread")])).await? }).with("user_id", text("system:cron")).with("user_name", text("Cron")).with("chat_name", chat_name.clone()).with("scope_id", scope_id.clone()).with("discord_keys_on_thread", Val::Bool(true))).await?;
if world.is_true(&ok_).await? {
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "info", Args::new([text("Job '%s': opened continuable thread %s on %s:%s and seeded the brief"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?, thread_id.clone(), platform_name.clone(), chat_id.clone()])).await?;
}
else {
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': thread seed did NOT land on %s:%s thread=%s — an in-thread reply will not see this brief"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?, platform_name.clone(), chat_id.clone(), thread_id.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "warning",
                            Args::new([
                                text(
                                    "Job '%s': seeding cron thread session failed for %s:%s:%s: %s",
                                ),
                                world
                                    .call(&job, "get", Args::new([text("id"), text("?")]))
                                    .await?,
                                platform_name.clone(),
                                chat_id.clone(),
                                thread_id.clone(),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_seed_cron_channel_session`
fn seed_cron_channel_session(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let adapter = locals.take("adapter");
        let platform_name = locals.take("platform_name");
        let chat_id = locals.take("chat_id");
        let mirror_text = locals.take("mirror_text");
        let is_dm = locals.take("is_dm");
        let user_id = locals.take("user_id");
        let chat_name = locals.take("chat_name");
        let scope_id = locals.take("scope_id");
        let text_ = world
            .call(
                &{
                    let first_1 = mirror_text.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        if !world.is_true(&text_).await? {
            return Ok(Val::Bool(false));
        }
        let mut done_2 = block(async {
            let chat_type = if world.is_true(&is_dm).await? {
                text("dm")
            } else {
                text("group")
            };
            let ok_ = call(
                world,
                "cron.scheduler_delivery:_seed_cron_session",
                Args::new([
                    job.clone(),
                    adapter.clone(),
                    platform_name.clone(),
                    chat_id.clone(),
                    text_.clone(),
                ])
                .with("thread_id", Val::None)
                .with("chat_type", chat_type.clone())
                .with(
                    "user_id",
                    if world.is_true(&user_id).await? {
                        call(world, "builtins:str", Args::new([user_id.clone()])).await?
                    } else {
                        Val::None
                    },
                )
                .with("chat_name", chat_name.clone())
                .with("scope_id", scope_id.clone()),
            )
            .await?;
            if world.is_true(&ok_).await? {
                world
                    .call(
                        &world.look_up("cron.scheduler_delivery:logger").await?,
                        "info",
                        Args::new([
                            text(
                                "Job '%s': seeded flat in_channel session on %s:%s (chat_type=%s)",
                            ),
                            world
                                .call(&job, "get", Args::new([text("id"), text("?")]))
                                .await?,
                            platform_name.clone(),
                            chat_id.clone(),
                            chat_type.clone(),
                        ]),
                    )
                    .await?;
            }
            return Ok(Flow::Return(
                call(world, "builtins:bool", Args::new([ok_.clone()])).await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_3.clone());
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "warning",
                            Args::new([
                                text("Job '%s': seeding in_channel session failed for %s:%s: %s"),
                                world
                                    .call(&job, "get", Args::new([text("id"), text("?")]))
                                    .await?,
                                platform_name.clone(),
                                chat_id.clone(),
                                e.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::Bool(false)));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_registry_entry`
fn registry_entry(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let discover_plugins = world.look_up("hermes_cli.plugins:discover_plugins").await?;
            world
                .call(&discover_plugins, "__call__", Args::default())
                .await?;
            let platform_registry = world
                .look_up("gateway.platform_registry:platform_registry")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &platform_registry,
                        "get",
                        Args::new([world.call(&platform_name, "lower", Args::default()).await?]),
                    )
                    .await?,
            ));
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

/// `cron.scheduler_delivery:_plugin_cron_env_var`
fn plugin_cron_env_var(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        Ok({
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([
                    call(
                        world,
                        "cron.scheduler_delivery:_registry_entry",
                        Args::new([platform_name.clone()]),
                    )
                    .await?,
                    text("cron_deliver_env_var"),
                    Val::None,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("")
            }
        })
    })
}

/// `cron.scheduler_delivery:_is_known_delivery_platform`
fn is_known_delivery_platform(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let name = world.call(&platform_name, "lower", Args::default()).await?;
        Ok({
            let first_2 = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("cron.scheduler_delivery:_KNOWN_DELIVERY_PLATFORMS")
                        .await?,
                    &name,
                )
                .await?,
            );
            if world.is_true(&first_2).await? {
                first_2
            } else {
                {
                    let first_1 = call(
                        world,
                        "builtins:bool",
                        Args::new([call(
                            world,
                            "cron.scheduler_delivery:_resolve_home_env_var",
                            Args::new([name.clone()]),
                        )
                        .await?]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::Bool(
                            equal(
                                world,
                                &call(
                                    world,
                                    "builtins:getattr",
                                    Args::new([
                                        call(
                                            world,
                                            "cron.scheduler_delivery:_registry_entry",
                                            Args::new([platform_name.clone()]),
                                        )
                                        .await?,
                                        text("source"),
                                        Val::None,
                                    ]),
                                )
                                .await?,
                                &text("plugin"),
                            )
                            .await?,
                        )
                    }
                }
            }
        })
    })
}

/// `cron.scheduler_delivery:resolve_cron_destination`
fn resolve_cron_destination(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let deliver_value = locals.take("deliver_value");
        let from_broadcast = locals.take("from_broadcast");
        let skipped = locals.take("skipped");
        let target = call(
            world,
            "cron.scheduler_delivery:_resolve_single_delivery_target",
            Args::new([job.clone(), deliver_value.clone()])
                .with("from_broadcast", from_broadcast.clone())
                .with("skipped", skipped.clone()),
        )
        .await?;
        let platform_name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([if world.is_true(&target).await? {
                        item(world, &target, &text("platform")).await?
                    } else {
                        item(
                            world,
                            &world
                                .call(&deliver_value, "split", Args::new([text(":"), Val::Int(1)]))
                                .await?,
                            &Val::Int(0),
                        )
                        .await?
                    }]),
                )
                .await?,
                "strip",
                Args::default(),
            )
            .await?;
        if !(world
            .is_true(
                &world
                    .call(
                        &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                        "moved_platform_hint",
                        Args::new([platform_name.clone()]),
                    )
                    .await?,
            )
            .await?)
            || (world.is_true(&target).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("cron.scheduler_delivery:_preflight").await?,
                                "shared_route_serves",
                                Args::new([target.clone()]),
                            )
                            .await?,
                    )
                    .await?)
        {
            return Ok(Val::tuple([target.clone(), Val::None]));
        }
        if (!contains(world, &deliver_value, &text(":")).await?)
            && (contains(
                world,
                &world
                    .call(
                        &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                        "_unloaded_home_platforms",
                        Args::default(),
                    )
                    .await?,
                &world.call(&platform_name, "lower", Args::default()).await?,
            )
            .await?)
        {
            return Ok(Val::tuple([
                Val::None,
                world
                    .call(
                        &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                        "_unloaded_home_error",
                        Args::new([world.call(&platform_name, "lower", Args::default()).await?]),
                    )
                    .await?,
            ]));
        }
        Ok(Val::tuple([
            Val::None,
            call(
                world,
                "cron.scheduler_delivery:unknown_platform_error",
                Args::new([platform_name.clone()]),
            )
            .await?,
        ]))
    })
}

/// `cron.scheduler_delivery:_resolve_home_env_var`
fn resolve_home_env_var(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let name = world.call(&platform_name, "lower", Args::default()).await?;
        let env_var = call(
            world,
            "cron.scheduler_delivery:_plugin_cron_env_var",
            Args::new([name.clone()]),
        )
        .await?;
        if world.is_true(&env_var).await?
            || !(world
                .is_true(
                    &world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                            "moved_platform_hint",
                            Args::new([name.clone()]),
                        )
                        .await?,
                )
                .await?)
        {
            return Ok(env_var.clone());
        }
        let platform_home_env_var = world
            .look_up("hermes_cli.left_core_migration:platform_home_env_var")
            .await?;
        Ok({
            let first_1 = call(
                world,
                "builtins:getattr",
                Args::new([
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                            "_primary_registration",
                            Args::new([name.clone()]),
                        )
                        .await?,
                    text("cron_deliver_env_var"),
                    Val::None,
                ]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                world
                    .call(
                        &platform_home_env_var,
                        "__call__",
                        Args::new([name.clone()]),
                    )
                    .await?
            }
        })
    })
}

/// `cron.scheduler_delivery:_get_config_home_channel`
fn get_config_home_channel(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let mut done_1 = block(async {
            let load_gateway_config = world.look_up("gateway.config:load_gateway_config").await?;
            let platform = world.look_up("gateway.config:Platform").await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &world
                            .call(&load_gateway_config, "__call__", Args::default())
                            .await?,
                        "get_home_channel",
                        Args::new([world
                            .call(
                                &platform,
                                "__call__",
                                Args::new([world
                                    .call(&platform_name, "lower", Args::default())
                                    .await?]),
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
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "debug",
                            Args::new([
                                text("config home_channel lookup failed for platform %r"),
                                platform_name.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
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

/// `cron.scheduler_delivery:_home_env_lookup`
fn home_env_lookup(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let env_var = locals.take("env_var");
        let suffix = locals.take("suffix");
        let strip = locals.shared("strip");
        let get_secret = Shared::of(Val::None);
        let mut done_1 = block(async {
            get_secret.set(world.look_up("agent.secret_scope:get_secret").await?);
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    get_secret.set(Val::None);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let read = world.closure(
            "cron.scheduler_delivery:_home_env_lookup.<locals>.read",
            &[],
            home_env_lookup_read,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[("get_secret", &get_secret), ("strip", &strip)],
        );
        let mut value = world
            .call(
                &read,
                "__call__",
                Args::new([op(world, Op::Add, &env_var, &suffix).await?]),
            )
            .await?;
        let legacy = world
            .call(
                &world
                    .look_up("cron.scheduler_delivery:_LEGACY_HOME_TARGET_ENV_VARS")
                    .await?,
                "get",
                Args::new([env_var.clone()]),
            )
            .await?;
        if !world.is_true(&value).await? && world.is_true(&legacy).await? {
            value = world
                .call(
                    &read,
                    "__call__",
                    Args::new([op(world, Op::Add, &legacy, &suffix).await?]),
                )
                .await?;
        }
        Ok(value.clone())
    })
}

/// `cron.scheduler_delivery:_home_env_lookup.<locals>.read`
fn home_env_lookup_read(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let get_secret = locals.shared("get_secret");
        let strip = locals.shared("strip");
        let value = if !get_secret.get().is_none() {
            {
                let first_1 = world
                    .call(
                        &get_secret.get(),
                        "__call__",
                        Args::new([name.clone(), text("")]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }
        } else {
            call(world, "os:getenv", Args::new([name.clone(), text("")])).await?
        };
        Ok(if world.is_true(&strip.get()).await? {
            world.call(&value, "strip", Args::default()).await?
        } else {
            value.clone()
        })
    })
}

/// `cron.scheduler_delivery:_env_home_target_chat_id`
fn env_home_target_chat_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let env_var = call(
            world,
            "cron.scheduler_delivery:_resolve_home_env_var",
            Args::new([platform_name.clone()]),
        )
        .await?;
        Ok(if world.is_true(&env_var).await? {
            call(
                world,
                "cron.scheduler_delivery:_home_env_lookup",
                Args::new([env_var.clone()]),
            )
            .await?
        } else {
            text("")
        })
    })
}

/// `cron.scheduler_delivery:_get_home_target_chat_id`
fn get_home_target_chat_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let value = call(
            world,
            "cron.scheduler_delivery:_env_home_target_chat_id",
            Args::new([platform_name.clone()]),
        )
        .await?;
        if world.is_true(&value).await? {
            return Ok(value.clone());
        }
        let home = call(
            world,
            "cron.scheduler_delivery:_get_config_home_channel",
            Args::new([platform_name.clone()]),
        )
        .await?;
        if home.is_none()
            && world
                .is_true(
                    &world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                            "moved_platform_hint",
                            Args::new([platform_name.clone()]),
                        )
                        .await?,
                )
                .await?
        {
            return call(
                world,
                "builtins:str",
                Args::new([{
                    let first_1 = world
                        .call(
                            &world
                                .call(
                                    &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                                    "_saved_home_channel",
                                    Args::new([platform_name.clone()]),
                                )
                                .await?,
                            "get",
                            Args::new([text("chat_id")]),
                        )
                        .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                }]),
            )
            .await;
        }
        Ok(
            if !home.is_none() && world.is_true(&world.get(&home, "chat_id").await?).await? {
                call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&home, "chat_id").await?]),
                )
                .await?
            } else {
                text("")
            },
        )
    })
}

/// `cron.scheduler_delivery:_get_home_target_thread_id`
fn get_home_target_thread_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        if equal(
            world,
            &world.call(&platform_name, "lower", Args::default()).await?,
            &text("telegram"),
        )
        .await?
        {
            let cron_thread = call(
                world,
                "cron.scheduler_delivery:_home_env_lookup",
                Args::new([text("TELEGRAM_CRON_THREAD_ID")]).with("strip", Val::Bool(true)),
            )
            .await?;
            if world.is_true(&cron_thread).await? {
                return Ok(cron_thread.clone());
            }
        }
        let env_var = call(
            world,
            "cron.scheduler_delivery:_resolve_home_env_var",
            Args::new([platform_name.clone()]),
        )
        .await?;
        let value = if world.is_true(&env_var).await? {
            call(
                world,
                "cron.scheduler_delivery:_home_env_lookup",
                Args::new([env_var.clone(), text("_THREAD_ID")]).with("strip", Val::Bool(true)),
            )
            .await?
        } else {
            text("")
        };
        if world.is_true(&value).await? {
            return Ok(value.clone());
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "cron.scheduler_delivery:_env_home_target_chat_id",
                    Args::new([platform_name.clone()]),
                )
                .await?,
            )
            .await?)
        {
            let home = call(
                world,
                "cron.scheduler_delivery:_get_config_home_channel",
                Args::new([platform_name.clone()]),
            )
            .await?;
            if home.is_none()
                && world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                                "moved_platform_hint",
                                Args::new([platform_name.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok({
                    let first_1 = call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_2 = world
                                .call(
                                    &world
                                        .call(
                                            &world
                                                .look_up("cron.scheduler_delivery:_unloaded")
                                                .await?,
                                            "_saved_home_channel",
                                            Args::new([platform_name.clone()]),
                                        )
                                        .await?,
                                    "get",
                                    Args::new([text("thread_id")]),
                                )
                                .await?;
                            if world.is_true(&first_2).await? {
                                first_2
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                });
            }
            if !home.is_none() && world.is_true(&world.get(&home, "thread_id").await?).await? {
                return call(
                    world,
                    "builtins:str",
                    Args::new([world.get(&home, "thread_id").await?]),
                )
                .await;
            }
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_home_target_order`
fn home_target_order(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let named = locals.take("named");
        op(
            world,
            Op::Add,
            &list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(
                    world,
                    &world
                        .look_up("cron.scheduler_delivery:_HOME_TARGET_PRIORITY")
                        .await?,
                )
                .await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let n = thing_3;
                    if !(contains(world, &named, &n).await?) {
                        continue;
                    }
                    all_1.push(n.clone());
                }
                all_1
            }),
            &list({
                let mut all_4 = Vec::new();
                let mut each_5 = Each::of(world, &named).await?;
                while let Some(thing_6) = each_5.next(world).await? {
                    let n = thing_6;
                    if !(!contains(
                        world,
                        &world
                            .look_up("cron.scheduler_delivery:_HOME_TARGET_PRIORITY")
                            .await?,
                        &n,
                    )
                    .await?)
                    {
                        continue;
                    }
                    all_4.push(n.clone());
                }
                all_4
            }),
        )
        .await
    })
}

/// `cron.scheduler_delivery:_iter_home_target_platforms`
fn iter_home_target_platforms(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let scope_1 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            let discover_plugins = world.look_up("hermes_cli.plugins:discover_plugins").await?;
            world
                .call(&discover_plugins, "__call__", Args::default())
                .await?;
            let platform_registry = world
                .look_up("gateway.platform_registry:platform_registry")
                .await?;
            drop({
                let mut each_3 = Each::of(
                    world,
                    &call(
                        world,
                        "cron.scheduler_delivery:_home_target_order",
                        Args::new([list({
                            let mut all_5 = Vec::new();
                            let mut each_6 = Each::of(
                                world,
                                &world
                                    .call(&platform_registry, "plugin_entries", Args::default())
                                    .await?,
                            )
                            .await?;
                            while let Some(thing_7) = each_6.next(world).await? {
                                let e = thing_7;
                                if !(world
                                    .is_true(&world.get(&e, "cron_deliver_env_var").await?)
                                    .await?)
                                {
                                    continue;
                                }
                                all_5.push(world.get(&e, "name").await?);
                            }
                            all_5
                        })]),
                    )
                    .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    locals.give(thing_4).await?;
                }
                Val::None
            });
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

/// `cron.scheduler_delivery:_relay_fronted_delivery_platforms`
fn relay_fronted_delivery_platforms(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let connected = locals.take("connected");
        if !contains(world, &connected, &text("relay")).await? {
            return call(world, "builtins:set", Args::default()).await;
        }
        let mut done_1 = block(async {
            let relay_fronted_platforms = world
                .look_up("gateway.relay:relay_fronted_platforms")
                .await?;
            return Ok(Flow::Return(
                world
                    .call(&relay_fronted_platforms, "__call__", Args::default())
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "debug",
                            Args::new([text("relay fronted-platform lookup failed")])
                                .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(
                        call(world, "builtins:set", Args::default()).await?,
                    ));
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

/// `cron.scheduler_delivery:_origin_thread_is_stale`
fn origin_thread_is_stale(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let origin = locals.take("origin");
        if (!equal(
            world,
            &world
                .call(
                    &call(
                        world,
                        "builtins:str",
                        Args::new([{
                            let first_1 = world
                                .call(&origin, "get", Args::new([text("platform")]))
                                .await?;
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                text("")
                            }
                        }]),
                    )
                    .await?,
                    "lower",
                    Args::default(),
                )
                .await?,
            &text("slack"),
        )
        .await?)
            || !(world
                .is_true(
                    &world
                        .call(&origin, "get", Args::new([text("thread_id")]))
                        .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        let home_chat = call(
            world,
            "cron.scheduler_delivery:_get_home_target_chat_id",
            Args::new([text("slack")]),
        )
        .await?;
        Ok({
            let first_2 = call(world, "builtins:bool", Args::new([home_chat.clone()])).await?;
            if world.is_true(&first_2).await? {
                Val::Bool(
                    equal(
                        world,
                        &call(
                            world,
                            "builtins:str",
                            Args::new([world
                                .call(&origin, "get", Args::new([text("chat_id")]))
                                .await?]),
                        )
                        .await?,
                        &call(world, "builtins:str", Args::new([home_chat.clone()])).await?,
                    )
                    .await?,
                )
            } else {
                first_2
            }
        })
    })
}

/// `cron.scheduler_delivery:_origin_delivery_thread`
fn origin_delivery_thread(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let origin = locals.take("origin");
        if world
            .is_true(
                &call(
                    world,
                    "cron.scheduler_delivery:_origin_thread_is_stale",
                    Args::new([origin.clone()]),
                )
                .await?,
            )
            .await?
        {
            return Ok({
                let first_1 = call(
                    world,
                    "cron.scheduler_delivery:_get_home_target_thread_id",
                    Args::new([text("slack")]),
                )
                .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    Val::None
                }
            });
        }
        world
            .call(&origin, "get", Args::new([text("thread_id")]))
            .await
    })
}

/// `cron.scheduler_delivery:_home_target`
fn home_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform_name = locals.take("platform_name");
        let chat_id = locals.take("chat_id");
        let resolved_from = locals.take("resolved_from");
        let target = {
            let new_1 = NewDict::default();
            new_1.put(text("platform"), platform_name.clone());
            new_1.put(text("chat_id"), chat_id.clone());
            new_1.put(
                text("thread_id"),
                call(
                    world,
                    "cron.scheduler_delivery:_get_home_target_thread_id",
                    Args::new([platform_name.clone()]),
                )
                .await?,
            );
            new_1.done()
        };
        if world.is_true(&resolved_from).await? {
            put_item(
                world,
                &target,
                &text("_resolved_from"),
                resolved_from.clone(),
            )
            .await?;
        }
        Ok(target.clone())
    })
}

/// `cron.scheduler_delivery:_resolve_single_delivery_target`
fn resolve_single_delivery_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let deliver_value = locals.take("deliver_value");
        let from_broadcast = locals.take("from_broadcast");
        let skipped = locals.shared("skipped");
        let origin = call(
            world,
            "cron.scheduler_delivery:_resolve_origin",
            Args::new([job.get()]),
        )
        .await?;
        if equal(world, &deliver_value, &text("local")).await? {
            return Ok(Val::None);
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.look_up("cron.scheduler_delivery:_inbox").await?,
                        "is_inbox_token",
                        Args::new([deliver_value.clone()]),
                    )
                    .await?,
            )
            .await?
        {
            return world.call(&world.look_up("cron.scheduler_delivery:_inbox").await?, "target_for", Args::new([job.get(), world.closure("cron.scheduler_delivery:_resolve_single_delivery_target.<locals>.<lambda>", &[], resolve_single_delivery_target_lambda, vec![], &[("job", &job), ("skipped", &skipped)])])).await;
        }
        let room_address = call(
            world,
            "cron.scheduler_delivery:parse_room_deliver_token",
            Args::new([deliver_value.clone()]),
        )
        .await?;
        if !room_address.is_none() {
            return call(
                world,
                "cron.scheduler_delivery:resolve_room_target",
                Args::new([job.get(), room_address.clone()]),
            )
            .await;
        }
        let bot_chat_profile = call(
            world,
            "cron.scheduler_delivery:parse_bot_chat_deliver_token",
            Args::new([deliver_value.clone()]),
        )
        .await?;
        if !bot_chat_profile.is_none() {
            return call(
                world,
                "cron.scheduler_delivery:_resolve_bot_chat_target",
                Args::new([job.get(), bot_chat_profile.clone()]),
            )
            .await;
        }
        let mut platform_name = Val::None;
        let mut chat_id = Val::None;
        if equal(world, &deliver_value, &text("origin")).await? {
            if world.is_true(&origin).await? {
                return Ok({
                    let new_1 = NewDict::default();
                    new_1.put(
                        text("platform"),
                        item(world, &origin, &text("platform")).await?,
                    );
                    new_1.put(
                        text("chat_id"),
                        call(
                            world,
                            "builtins:str",
                            Args::new([item(world, &origin, &text("chat_id")).await?]),
                        )
                        .await?,
                    );
                    new_1.put(
                        text("thread_id"),
                        call(
                            world,
                            "cron.scheduler_delivery:_origin_delivery_thread",
                            Args::new([origin.clone()]),
                        )
                        .await?,
                    );
                    new_1.put(text("_resolved_from"), text("origin"));
                    new_1.done()
                });
            }
            let deliverable = call(
                world,
                "builtins:list",
                Args::new([call(
                    world,
                    "cron.scheduler_delivery:_iter_home_target_platforms",
                    Args::default(),
                )
                .await?]),
            )
            .await?;
            let unloaded = list({
                let mut all_2 = Vec::new();
                let mut each_3 = Each::of(
                    world,
                    &world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                            "_unloaded_home_platforms",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_4) = each_3.next(world).await? {
                    let n = thing_4;
                    if !(!contains(world, &deliverable, &n).await?) {
                        continue;
                    }
                    all_2.push(n.clone());
                }
                all_2
            });
            let mut each_5 = Each::of(
                world,
                &call(
                    world,
                    "cron.scheduler_delivery:_home_target_order",
                    Args::new([op(world, Op::Add, &deliverable, &unloaded).await?]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_6) = each_5.next(world).await? {
                platform_name = thing_6;
                if contains(world, &unloaded, &platform_name).await? {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                            "_note_unloaded_homes",
                            Args::new([list(vec![platform_name.clone()]), skipped.get()]),
                        )
                        .await?;
                    continue;
                }
                chat_id = call(
                    world,
                    "cron.scheduler_delivery:_get_home_target_chat_id",
                    Args::new([platform_name.clone()]),
                )
                .await?;
                if world.is_true(&chat_id).await? {
                    world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "info", Args::new([text("Job '%s' has deliver=origin but no origin; falling back to %s home channel"), world.call(&job.get(), "get", Args::new([text("name"), world.call(&job.get(), "get", Args::new([text("id"), text("?")])).await?])).await?, platform_name.clone()])).await?;
                    return call(
                        world,
                        "cron.scheduler_delivery:_home_target",
                        Args::new([
                            platform_name.clone(),
                            chat_id.clone(),
                            text("origin_fallback"),
                        ]),
                    )
                    .await;
                }
            }
            return Ok(Val::None);
        }
        if contains(world, &deliver_value, &text(":")).await? {
            let [part_7, part_8] = unpack(
                world,
                &world
                    .call(&deliver_value, "split", Args::new([text(":"), Val::Int(1)]))
                    .await?,
            )
            .await?;
            platform_name = part_7;
            let rest = part_8;
            let platform_key = world.call(&platform_name, "lower", Args::default()).await?;
            let prepare_send_message_platforms = world
                .look_up("gateway.outbound.send:prepare_send_message_platforms")
                .await?;
            let resolve_send_target = world
                .look_up("gateway.outbound.send:resolve_send_target")
                .await?;
            world
                .call(&prepare_send_message_platforms, "__call__", Args::default())
                .await?;
            let [part_9, part_10, part_11] = unpack(
                world,
                &world
                    .call(
                        &resolve_send_target,
                        "__call__",
                        Args::new([platform_key.clone(), rest.clone()])
                            .with("pass_unresolved_references", Val::Bool(true)),
                    )
                    .await?,
            )
            .await?;
            chat_id = part_9;
            let mut thread_id = part_10;
            let mut resolution_error = part_11;
            if world.is_true(&resolution_error).await?
                && world
                    .is_true(
                        &world
                            .call(
                                &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                                "moved_platform_hint",
                                Args::new([platform_key.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                let [part_12, part_13, part_14] = unpack(
                    world,
                    &world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                            "_moved_platform_ref",
                            Args::new([platform_key.clone(), rest.clone()]),
                        )
                        .await?,
                )
                .await?;
                chat_id = part_12;
                thread_id = part_13;
                resolution_error = part_14;
            }
            if world.is_true(&resolution_error).await? {
                world
                    .call(
                        &world.look_up("cron.scheduler_delivery:logger").await?,
                        "warning",
                        Args::new([
                            text("Invalid cron delivery target '%s': %s"),
                            deliver_value.clone(),
                            resolution_error.clone(),
                        ]),
                    )
                    .await?;
                if !skipped.get().is_none() {
                    world
                        .call(
                            &skipped.get(),
                            "append",
                            Args::new([{
                                let mut shown_15 = String::new();
                                shown_15.push_str("delivery target '");
                                shown_15 += &shown(world, &deliver_value, ' ', "").await?;
                                shown_15.push_str("' skipped: ");
                                shown_15 += &shown(world, &resolution_error, ' ', "").await?;
                                Val::from(shown_15)
                            }]),
                        )
                        .await?;
                }
                return Ok(Val::None);
            }
            if thread_id.is_none()
                && (contains(
                    world,
                    &Val::tuple([text("telegram"), text("slack")]),
                    &platform_key,
                )
                .await?)
                && world.is_true(&origin).await?
                && (equal(
                    world,
                    &world
                        .call(
                            &call(
                                world,
                                "builtins:str",
                                Args::new([{
                                    let first_16 = world
                                        .call(&origin, "get", Args::new([text("platform")]))
                                        .await?;
                                    if world.is_true(&first_16).await? {
                                        first_16
                                    } else {
                                        text("")
                                    }
                                }]),
                            )
                            .await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    &platform_key,
                )
                .await?)
                && (equal(
                    world,
                    &call(
                        world,
                        "builtins:str",
                        Args::new([world
                            .call(&origin, "get", Args::new([text("chat_id")]))
                            .await?]),
                    )
                    .await?,
                    &call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                )
                .await?)
                && world
                    .is_true(
                        &world
                            .call(&origin, "get", Args::new([text("thread_id")]))
                            .await?,
                    )
                    .await?
                && !(world
                    .is_true(
                        &call(
                            world,
                            "cron.scheduler_delivery:_origin_thread_is_stale",
                            Args::new([origin.clone()]),
                        )
                        .await?,
                    )
                    .await?)
            {
                thread_id = world
                    .call(&origin, "get", Args::new([text("thread_id")]))
                    .await?;
            }
            return Ok({
                let new_17 = NewDict::default();
                new_17.put(text("platform"), platform_name.clone());
                new_17.put(text("chat_id"), chat_id.clone());
                new_17.put(text("thread_id"), thread_id.clone());
                new_17.put(text("_resolved_from"), text("explicit"));
                new_17.done()
            });
        }
        platform_name = deliver_value.clone();
        let home_provenance = if world.is_true(&from_broadcast).await? {
            Val::None
        } else {
            text("home")
        };
        if world.is_true(&origin).await?
            && (equal(
                world,
                &world
                    .call(&origin, "get", Args::new([text("platform")]))
                    .await?,
                &platform_name,
            )
            .await?)
        {
            chat_id = call(
                world,
                "cron.scheduler_delivery:_get_home_target_chat_id",
                Args::new([platform_name.clone()]),
            )
            .await?;
            if world.is_true(&chat_id).await? {
                return call(
                    world,
                    "cron.scheduler_delivery:_home_target",
                    Args::new([
                        platform_name.clone(),
                        chat_id.clone(),
                        home_provenance.clone(),
                    ]),
                )
                .await;
            }
            return Ok({
                let new_18 = NewDict::default();
                new_18.put(text("platform"), platform_name.clone());
                new_18.put(
                    text("chat_id"),
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &origin, &text("chat_id")).await?]),
                    )
                    .await?,
                );
                new_18.put(
                    text("thread_id"),
                    world
                        .call(&origin, "get", Args::new([text("thread_id")]))
                        .await?,
                );
                new_18.done()
            });
        }
        if !(world
            .is_true(
                &call(
                    world,
                    "cron.scheduler_delivery:_is_known_delivery_platform",
                    Args::new([platform_name.clone()]),
                )
                .await?,
            )
            .await?)
        {
            let mut saved = Val::None;
            if world
                .is_true(&{
                    saved = list({
                        let mut all_19 = Vec::new();
                        let mut each_20 = Each::of(
                            world,
                            &world
                                .call(
                                    &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                                    "_unloaded_home_platforms",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?;
                        while let Some(thing_21) = each_20.next(world).await? {
                            let n = thing_21;
                            if !(equal(
                                world,
                                &n,
                                &world.call(&platform_name, "lower", Args::default()).await?,
                            )
                            .await?)
                            {
                                continue;
                            }
                            all_19.push(n.clone());
                        }
                        all_19
                    });
                    saved.clone()
                })
                .await?
            {
                world
                    .call(
                        &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                        "_note_unloaded_homes",
                        Args::new([saved.clone(), skipped.get()]),
                    )
                    .await?;
            } else {
                let mut hint = Val::None;
                if world
                    .is_true(&{
                        hint = world
                            .call(
                                &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                                "moved_platform_hint",
                                Args::new([platform_name.clone()]),
                            )
                            .await?;
                        hint.clone()
                    })
                    .await?
                    && !skipped.get().is_none()
                {
                    world
                        .call(
                            &skipped.get(),
                            "append",
                            Args::new([{
                                let mut shown_22 = String::new();
                                shown_22.push_str("delivery target '");
                                shown_22 += &shown(world, &deliver_value, ' ', "").await?;
                                shown_22.push_str("' skipped: no loaded plugin provides it");
                                shown_22 += &shown(world, &hint, ' ', "").await?;
                                Val::from(shown_22)
                            }]),
                        )
                        .await?;
                }
            }
            return Ok(Val::None);
        }
        chat_id = call(
            world,
            "cron.scheduler_delivery:_get_home_target_chat_id",
            Args::new([platform_name.clone()]),
        )
        .await?;
        Ok(if world.is_true(&chat_id).await? {
            call(
                world,
                "cron.scheduler_delivery:_home_target",
                Args::new([
                    platform_name.clone(),
                    chat_id.clone(),
                    home_provenance.clone(),
                ]),
            )
            .await?
        } else {
            Val::None
        })
    })
}

/// `cron.scheduler_delivery:_resolve_single_delivery_target.<locals>.<lambda>`
fn resolve_single_delivery_target_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.shared("job");
        let skipped = locals.shared("skipped");
        Ok(call(
            world,
            "cron.scheduler_delivery:_resolve_single_delivery_target",
            Args::new([job.get(), text("origin")]).with("skipped", skipped.get()),
        )
        .await?)
    })
}

/// `cron.scheduler_delivery:_get_standalone_send_timeout`
fn get_standalone_send_timeout(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let cfg = world
                .call(
                    &world.look_up("cron.scheduler_delivery:_sched").await?,
                    "load_config",
                    Args::default(),
                )
                .await?;
            let value = call(
                world,
                "builtins:int",
                Args::new([world
                    .call(
                        &world
                            .call(
                                &cfg,
                                "get",
                                Args::new([text("cron"), NewDict::default().done()]),
                            )
                            .await?,
                        "get",
                        Args::new([text("standalone_send_timeout_seconds"), Val::Int(60)]),
                    )
                    .await?]),
            )
            .await?;
            return Ok(Flow::Return(
                if ordered(world, &value, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                    value.clone()
                } else {
                    Val::Int(60)
                },
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Int(60)));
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

/// `cron.scheduler_delivery:bot_chat_message`
fn bot_chat_message(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let mut content = locals.take("content");
        content = call(
            world,
            "cron.scheduler_delivery:_redact_cron_payload",
            Args::new([content.clone(), text("bot-chat payload")]),
        )
        .await?;
        let job_name = call(
            world,
            "cron.scheduler_delivery:_redact_cron_payload",
            Args::new([
                world
                    .call(
                        &job,
                        "get",
                        Args::new([
                            text("name"),
                            world
                                .call(&job, "get", Args::new([text("id"), text("?")]))
                                .await?,
                        ]),
                    )
                    .await?,
                text("job name"),
            ]),
        )
        .await?;
        Ok({
            let mut shown_1 = String::new();
            shown_1.push_str("[Cronjob \"");
            shown_1 += &shown(world, &job_name, ' ', "").await?;
            shown_1.push_str("\" output — scheduled job, not the user. Review it, act on anything that needs action, and summarize for the chat.]\n\n");
            shown_1 += &shown(world, &content, ' ', "").await?;
            Val::from(shown_1)
        })
    })
}

/// `cron.scheduler_delivery:_deliver_to_bot_chat`
fn deliver_to_bot_chat(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let content = locals.take("content");
        let profile = locals.take("profile");
        let for_failure = locals.take("for_failure");
        let hashlib = world.look_up("hashlib").await?;
        let json = world.look_up("json").await?;
        let uuid = world.look_up("uuid").await?;
        let get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
        let get_profile_dir = world.look_up("hermes_cli.profiles:get_profile_dir").await?;
        let deliver_to_live_owner = world
            .look_up("bots.live_delivery:deliver_to_live_owner")
            .await?;
        let find_canonical_live_owner = world
            .look_up("bots.live_delivery:find_canonical_live_owner")
            .await?;
        let read_delivery_result = world
            .look_up("bots.live_delivery:read_delivery_result")
            .await?;
        let deferrable_failure = world
            .look_up("cron.bot_chat_legacy:deferrable_failure")
            .await?;
        let park = world.look_up("cron.bot_chat_legacy:park").await?;
        let job_id = world
            .call(&job, "get", Args::new([text("id"), text("?")]))
            .await?;
        let profile_label = {
            let first_1 = profile.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                text("(own)")
            }
        };
        let message = call(
            world,
            "cron.scheduler_delivery:bot_chat_message",
            Args::new([job.clone(), content.clone()]),
        )
        .await?;
        let mut exc = Val::None;
        let mut done_2 = block(async {
let source_home = world.call(&world.call(&get_hermes_home, "__call__", Args::default()).await?, "resolve", Args::default()).await?;
let home = world.call(&if world.is_true(&profile).await? { world.call(&get_profile_dir, "__call__", Args::new([profile.clone()])).await? } else { source_home.clone() }, "resolve", Args::default()).await?;
let warning_notifications_enabled = world.look_up("gateway.warning_notifications:warning_notifications_enabled").await?;
let load_user_config_effective = world.look_up("hermes_cli.config_effective:load_user_config_effective").await?;
let suppress_notification = { let first_3 = for_failure.clone();
if world.is_true(&first_3).await? { Val::Bool(!(world.is_true(&world.call(&warning_notifications_enabled, "__call__", Args::new([world.look_up("cron.scheduler_delivery:BOT_CHAT_POLICY_PLATFORM").await?, world.call(&load_user_config_effective, "__call__", Args::new([op(world, Op::Div, &home, &text("config.yaml")).await?])).await?])).await?).await?)) } else { first_3 } };
let mut run_id = world.call(&job, "get", Args::new([text("execution_id")])).await?;
if !world.is_true(&run_id).await? {
run_id = world.call(&job, "setdefault", Args::new([text("_bot_chat_run_id"), world.get(&world.call(&uuid, "uuid4", Args::default()).await?, "hex").await?])).await?;
}
let key = world.call(&world.call(&hashlib, "sha256", Args::new([world.call(&world.call(&json, "dumps", Args::new([list(vec![call(world, "builtins:str", Args::new([source_home.clone()])).await?, job_id.clone(), call(world, "builtins:str", Args::new([run_id.clone()])).await?, call(world, "builtins:str", Args::new([home.clone()])).await?])]).with("ensure_ascii", Val::Bool(false)).with("separators", Val::tuple([text(","), text(":")]))).await?, "encode", Args::new([text("utf-8")])).await?])).await?, "hexdigest", Args::default()).await?;
let mut receipt = world.call(&read_delivery_result, "__call__", Args::new([home.clone(), key.clone()])).await?;
let target = { let mut shown_4 = String::new();
shown_4.push_str("bot-chat:");
shown_4 += &shown(world, &profile_label, ' ', "").await?;
Val::from(shown_4) };
if receipt.is_none() && world.is_true(&suppress_notification).await? {
let new_6 = { let new_5 = NewDict::default();
new_5.put(text("status"), text("suppressed"));
new_5.put(text("delivery_id"), key.clone());
new_5.done() };
put_item(world, &world.call(&job, "setdefault", Args::new([text("_bot_chat_delivery_receipts"), NewDict::default().done()])).await?, &target, new_6).await?;
put_item(world, &job, &text("_notification_all_targets_suppressed"), Val::Bool(true)).await?;
return Ok(Flow::Return(Val::None));
}
if receipt.is_none() {
let mut owner = Val::None;
let mut done_7 = block(async {
owner = world.call(&find_canonical_live_owner, "__call__", Args::new([home.clone()])).await?;
Ok(Flow::Next)
}).await;
if let Err(error_8) = &done_7 {
let error_8 = error_8.clone();
if takes(world, &error_8, &world.name("builtins:ValueError")?).await? {
done_7 = block(async {
return Ok(Flow::Return(world.call(&park, "__call__", Args::new([job.clone(), key.clone(), content.clone(), home.clone(), target.clone()]).with("for_failure", for_failure.clone()).with("why", text("target profile not running"))).await?));
}).await;
}
}
match done_7? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if owner.is_none() {
return Ok(Flow::Return({ let mut shown_9 = String::new();
shown_9.push_str("bot-chat delivery to profile '");
shown_9 += &shown(world, &profile_label, ' ', "").await?;
shown_9.push_str("' unverified: no canonical Bot Chat");
Val::from(shown_9) }));
}
let mut done_10 = block(async {
receipt = world.call(&deliver_to_live_owner, "__call__", Args::new([home.clone(), owner.clone(), message.clone()]).with("delivery_id", key.clone()).all_named(&if world.is_true(&for_failure).await? { { let new_11 = NewDict::default();
new_11.put(text("notification_category"), text("diagnostic"));
new_11.done() } } else { NewDict::default().done() }, world).await?).await?;
Ok(Flow::Next)
}).await;
if let Err(error_12) = &done_10 {
let error_12 = error_12.clone();
if takes(world, &error_12, &world.name("builtins:Exception")?).await? {
exc = Val::from(error_12.clone());
done_10 = block(async {
let mut why = Val::None;
if { why = world.call(&deferrable_failure, "__call__", Args::new([exc.clone()])).await?; why.clone() }.is_none() {
return Err(error_12.clone());
}
return Ok(Flow::Return(world.call(&park, "__call__", Args::new([job.clone(), key.clone(), content.clone(), home.clone(), target.clone()]).with("for_failure", for_failure.clone()).with("why", why.clone())).await?));
}).await;
}
}
match done_10? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
}
if (!equal(world, &item(world, &receipt, &text("message")).await?, &message).await?) || (!equal(world, &world.call(&receipt, "get", Args::new([text("notification_category"), text("result")])).await?, &if world.is_true(&for_failure).await? { text("diagnostic") } else { text("result") }).await?) {
return Err(raised(world, &call(world, "builtins:ValueError", Args::new([text("delivery id already belongs to a different payload")])).await?).await);
}
let status = item(world, &receipt, &text("status")).await?;
let receipts = world.call(&job, "setdefault", Args::new([text("_bot_chat_delivery_receipts"), NewDict::default().done()])).await?;
put_item(world, &receipts, &target, { let new_13 = NewDict::default();
new_13.put(text("status"), status.clone());
new_13.put(text("delivery_id"), key.clone());
new_13.done() }).await?;
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "info", Args::new([text("Job '%s': Bot Chat %s receipt=%s status=%s"), job_id.clone(), profile_label.clone(), key.clone(), status.clone()])).await?;
if equal(world, &status, &text("settled")).await? {
return Ok(Flow::Return(Val::None));
}
let detail = if contains(world, &Val::tuple([text("queued"), text("claimed")]), &status).await? { text("completion unverified; do not resend") } else { { let first_15 = world.call(&receipt, "get", Args::new([text("error")])).await?;
if world.is_true(&first_15).await? { first_15 } else { { let first_14 = world.call(&receipt, "get", Args::new([text("reason")])).await?;
if world.is_true(&first_14).await? { first_14 } else { text("not completed") } } } } };
return Ok(Flow::Return({ let mut shown_16 = String::new();
shown_16 += &shown(world, &target, ' ', "").await?;
shown_16.push_str(" ");
shown_16 += &shown(world, &status, ' ', "").await?;
shown_16.push_str(" (receipt ");
shown_16 += &shown(world, &key, ' ', "").await?;
shown_16.push_str("): ");
shown_16 += &shown(world, &detail, ' ', "").await?;
Val::from(shown_16) }));
}).await;
        if let Err(error_17) = &done_2 {
            let error_17 = error_17.clone();
            if takes(world, &error_17, &world.name("builtins:Exception")?).await? {
                exc = Val::from(error_17.clone());
                done_2 = block(async {
                    return Ok(Flow::Return({
                        let mut shown_18 = String::new();
                        shown_18.push_str("bot-chat delivery to profile '");
                        shown_18 += &shown(world, &profile_label, ' ', "").await?;
                        shown_18.push_str("' unverified: ");
                        shown_18 += &shown(world, &exc, ' ', "").await?;
                        Val::from(shown_18)
                    }));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_normalize_deliver_value`
fn normalize_deliver_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let deliver = locals.take("deliver");
        if deliver.is_none() || (equal(world, &deliver, &text("")).await?) {
            return Ok(text("local"));
        }
        if world
            .is_instance(
                &deliver,
                &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
            )
            .await?
        {
            let parts = list({
                let mut all_1 = Vec::new();
                let mut each_2 = Each::of(world, &deliver).await?;
                while let Some(thing_3) = each_2.next(world).await? {
                    let p = thing_3;
                    if !(world
                        .is_true(
                            &world
                                .call(
                                    &call(world, "builtins:str", Args::new([p.clone()])).await?,
                                    "strip",
                                    Args::default(),
                                )
                                .await?,
                        )
                        .await?)
                    {
                        continue;
                    }
                    all_1.push(
                        world
                            .call(
                                &call(world, "builtins:str", Args::new([p.clone()])).await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    );
                }
                all_1
            });
            return Ok(if world.is_true(&parts).await? {
                world
                    .call(&text(","), "join", Args::new([parts.clone()]))
                    .await?
            } else {
                text("local")
            });
        }
        call(world, "builtins:str", Args::new([deliver.clone()])).await
    })
}

/// `cron.scheduler_delivery:parse_bot_chat_deliver_token`
fn parse_bot_chat_deliver_token(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        let raw = world
            .call(
                &{
                    let first_1 = part.clone();
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        text("")
                    }
                },
                "strip",
                Args::default(),
            )
            .await?;
        let lowered = world.call(&raw, "lower", Args::default()).await?;
        if equal(
            world,
            &lowered,
            &world
                .look_up("cron.scheduler_delivery:BOT_CHAT_PLATFORM")
                .await?,
        )
        .await?
        {
            return Ok(text(""));
        }
        let prefix = op(
            world,
            Op::Add,
            &world
                .look_up("cron.scheduler_delivery:BOT_CHAT_PLATFORM")
                .await?,
            &text(":"),
        )
        .await?;
        if world
            .is_true(
                &world
                    .call(&lowered, "startswith", Args::new([prefix.clone()]))
                    .await?,
            )
            .await?
        {
            return world
                .call(
                    &item(
                        world,
                        &raw,
                        &slice(
                            world,
                            call(world, "builtins:len", Args::new([prefix.clone()])).await?,
                            Val::None,
                            Val::None,
                        )
                        .await?,
                    )
                    .await?,
                    "strip",
                    Args::default(),
                )
                .await;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_resolve_bot_chat_target`
fn resolve_bot_chat_target(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let profile_arg = locals.take("profile_arg");
        if !world.is_true(&profile_arg).await? {
            return Ok({
                let new_1 = NewDict::default();
                new_1.put(
                    text("platform"),
                    world
                        .look_up("cron.scheduler_delivery:BOT_CHAT_PLATFORM")
                        .await?,
                );
                new_1.put(text("chat_id"), text(""));
                new_1.put(text("thread_id"), Val::None);
                new_1.done()
            });
        }
        let mut done_2 = block(async {
let normalize_profile_name = world.look_up("hermes_cli.profiles:normalize_profile_name").await?;
let profile_exists = world.look_up("hermes_cli.profiles:profile_exists").await?;
let canon = world.call(&normalize_profile_name, "__call__", Args::new([profile_arg.clone()])).await?;
if !(world.is_true(&world.call(&profile_exists, "__call__", Args::new([canon.clone()])).await?).await?) {
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': bot-chat delivery profile '%s' not found on this machine — skipping target"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?, profile_arg.clone()])).await?;
return Ok(Flow::Return(Val::None));
}
return Ok(Flow::Return({ let new_3 = NewDict::default();
new_3.put(text("platform"), world.look_up("cron.scheduler_delivery:BOT_CHAT_PLATFORM").await?);
new_3.put(text("chat_id"), canon.clone());
new_3.put(text("thread_id"), Val::None);
new_3.done() }));
}).await;
        if let Err(error_4) = &done_2 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_2 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "warning",
                            Args::new([
                                text("Job '%s': failed to resolve bot-chat profile '%s'"),
                                world
                                    .call(&job, "get", Args::new([text("id"), text("?")]))
                                    .await?,
                                profile_arg.clone(),
                            ])
                            .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_expand_routing_tokens`
fn expand_routing_tokens(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let part = locals.take("part");
        if !contains(
            world,
            &world
                .look_up("cron.scheduler_delivery:_ROUTING_TOKENS")
                .await?,
            &world.call(&part, "lower", Args::default()).await?,
        )
        .await?
        {
            return Ok(list(vec![part.clone()]));
        }
        Ok(list({
            let mut all_1 = Vec::new();
            let mut each_2 = Each::of(
                world,
                &call(
                    world,
                    "cron.scheduler_delivery:_iter_home_target_platforms",
                    Args::default(),
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let p = thing_3;
                if !(world
                    .is_true(
                        &call(
                            world,
                            "cron.scheduler_delivery:_get_home_target_chat_id",
                            Args::new([p.clone()]),
                        )
                        .await?,
                    )
                    .await?)
                {
                    continue;
                }
                all_1.push(p.clone());
            }
            all_1
        }))
    })
}

/// `cron.scheduler_delivery:_delivery_lane_value`
fn delivery_lane_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let for_failure = locals.take("for_failure");
        if world.is_true(&for_failure).await? {
            let failure_deliver = world
                .call(&job, "get", Args::new([text("failure_deliver")]))
                .await?;
            if !failure_deliver.is_none()
                && world
                    .is_true(
                        &world
                            .call(
                                &call(world, "builtins:str", Args::new([failure_deliver.clone()]))
                                    .await?,
                                "strip",
                                Args::default(),
                            )
                            .await?,
                    )
                    .await?
            {
                return Ok(failure_deliver.clone());
            }
        }
        world
            .call(&job, "get", Args::new([text("deliver"), text("local")]))
            .await
    })
}

/// `cron.scheduler_delivery:_snapshot_delivery_job`
fn snapshot_delivery_job(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let snapshot = {
            let new_1 = NewDict::default();
            new_1.put(
                text("id"),
                call(
                    world,
                    "builtins:str",
                    Args::new([item(world, &job, &text("id")).await?]),
                )
                .await?,
            );
            new_1.put(
                text("name"),
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world.call(&job, "get", Args::new([text("name")])).await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            item(world, &job, &text("id")).await?
                        }
                    }]),
                )
                .await?,
            );
            new_1.done()
        };
        if contains(world, &job, &text("deliver")).await? {
            let deliver = item(world, &job, &text("deliver")).await?;
            put_item(
                world,
                &snapshot,
                &text("deliver"),
                if world
                    .is_instance(
                        &deliver,
                        &Val::tuple([world.name("builtins:list")?, world.name("builtins:tuple")?]),
                    )
                    .await?
                {
                    call(world, "builtins:list", Args::new([deliver.clone()])).await?
                } else {
                    deliver.clone()
                },
            )
            .await?;
        }
        if contains(world, &job, &text("origin")).await? {
            let origin = item(world, &job, &text("origin")).await?;
            put_item(
                world,
                &snapshot,
                &text("origin"),
                if world
                    .is_instance(
                        &origin,
                        &world.look_up("cron.scheduler_delivery:Mapping").await?,
                    )
                    .await?
                {
                    call(world, "builtins:dict", Args::new([origin.clone()])).await?
                } else {
                    origin.clone()
                },
            )
            .await?;
        }
        Ok(snapshot.clone())
    })
}

/// `cron.scheduler_delivery:_resolve_delivery_targets`
fn resolve_delivery_targets(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let for_failure = locals.take("for_failure");
        let skipped = locals.take("skipped");
        let deliver = call(
            world,
            "cron.scheduler_delivery:_normalize_deliver_value",
            Args::new([call(
                world,
                "cron.scheduler_delivery:_delivery_lane_value",
                Args::new([job.clone()]).with("for_failure", for_failure.clone()),
            )
            .await?]),
        )
        .await?;
        if equal(world, &deliver, &text("local")).await? {
            return Ok(list(vec![]));
        }
        let seen = NewDict::default().done();
        let targets = list(vec![]);
        let mut part = Val::None;
        let mut target = Val::None;
        let mut error = Val::None;
        let mut key = Val::None;
        let mut kept = Val::None;
        let mut each_1 = Each::of(
            world,
            &world
                .call(&deliver, "split", Args::new([text(",")]))
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let mut raw = thing_2;
            raw = world.call(&raw, "strip", Args::default()).await?;
            if !world.is_true(&raw).await? {
                continue;
            }
            let from_broadcast = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("cron.scheduler_delivery:_ROUTING_TOKENS")
                        .await?,
                    &world.call(&raw, "lower", Args::default()).await?,
                )
                .await?,
            );
            if world.is_true(&from_broadcast).await? {
                world
                    .call(
                        &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                        "_note_unloaded_homes",
                        Args::new([
                            world
                                .call(
                                    &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                                    "_unloaded_home_platforms",
                                    Args::default(),
                                )
                                .await?,
                            skipped.clone(),
                        ]),
                    )
                    .await?;
            }
            let mut each_3 = Each::of(
                world,
                &call(
                    world,
                    "cron.scheduler_delivery:_expand_routing_tokens",
                    Args::new([raw.clone()]),
                )
                .await?,
            )
            .await?;
            while let Some(thing_4) = each_3.next(world).await? {
                part = thing_4;
                let [part_5, part_6] = unpack(
                    world,
                    &call(
                        world,
                        "cron.scheduler_delivery:resolve_cron_destination",
                        Args::new([job.clone(), part.clone()])
                            .with("from_broadcast", from_broadcast.clone())
                            .with("skipped", skipped.clone()),
                    )
                    .await?,
                )
                .await?;
                target = part_5;
                error = part_6;
                if world.is_true(&error).await?
                    && !skipped.is_none()
                    && (!contains(world, &skipped, &error).await?)
                {
                    world
                        .call(&skipped, "append", Args::new([error.clone()]))
                        .await?;
                }
                if !world.is_true(&target).await? {
                    continue;
                }
                key = Val::tuple([
                    world
                        .call(
                            &item(world, &target, &text("platform")).await?,
                            "lower",
                            Args::default(),
                        )
                        .await?,
                    call(
                        world,
                        "builtins:str",
                        Args::new([item(world, &target, &text("chat_id")).await?]),
                    )
                    .await?,
                    world
                        .call(&target, "get", Args::new([text("thread_id")]))
                        .await?,
                ]);
                kept = world.call(&seen, "get", Args::new([key.clone()])).await?;
                if kept.is_none() {
                    put_item(world, &seen, &key, target.clone()).await?;
                    world
                        .call(&targets, "append", Args::new([target.clone()]))
                        .await?;
                } else if ordered(
                    world,
                    &world
                        .call(
                            &world
                                .look_up("cron.scheduler_delivery:_MIRROR_PROVENANCE_RANK")
                                .await?,
                            "get",
                            Args::new([
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_7 = world
                                            .call(
                                                &target,
                                                "get",
                                                Args::new([text("_resolved_from")]),
                                            )
                                            .await?;
                                        if world.is_true(&first_7).await? {
                                            first_7
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    &world
                        .call(
                            &world
                                .look_up("cron.scheduler_delivery:_MIRROR_PROVENANCE_RANK")
                                .await?,
                            "get",
                            Args::new([
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_8 = world
                                            .call(&kept, "get", Args::new([text("_resolved_from")]))
                                            .await?;
                                        if world.is_true(&first_8).await? {
                                            first_8
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                Val::Int(0),
                            ]),
                        )
                        .await?,
                    std::cmp::Ordering::is_gt,
                )
                .await?
                {
                    put_item(
                        world,
                        &kept,
                        &text("_resolved_from"),
                        world
                            .call(&target, "get", Args::new([text("_resolved_from")]))
                            .await?,
                    )
                    .await?;
                }
            }
        }
        Ok(targets.clone())
    })
}

/// `cron.scheduler_delivery:_origin_unresolved`
fn origin_unresolved(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let for_failure = locals.take("for_failure");
        let skipped = list(vec![]);
        Ok(Val::Bool(
            (equal(
                world,
                &call(
                    world,
                    "cron.scheduler_delivery:_normalize_deliver_value",
                    Args::new([call(
                        world,
                        "cron.scheduler_delivery:_delivery_lane_value",
                        Args::new([job.clone()]).with("for_failure", for_failure.clone()),
                    )
                    .await?]),
                )
                .await?,
                &text("origin"),
            )
            .await?)
                && !(world
                    .is_true(
                        &call(
                            world,
                            "cron.scheduler_delivery:_resolve_delivery_targets",
                            Args::new([job.clone()])
                                .with("for_failure", for_failure.clone())
                                .with("skipped", skipped.clone()),
                        )
                        .await?,
                    )
                    .await?)
                && !world.is_true(&skipped).await?,
        ))
    })
}

/// `cron.scheduler_delivery:_result_field`
fn result_field(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let send_result = locals.take("send_result");
        let key = locals.take("key");
        let default = locals.take("default");
        if world
            .is_instance(&send_result, &world.name("builtins:dict")?)
            .await?
        {
            return world
                .call(
                    &send_result,
                    "get",
                    Args::new([key.clone(), default.clone()]),
                )
                .await;
        }
        call(
            world,
            "builtins:getattr",
            Args::new([send_result.clone(), key.clone(), default.clone()]),
        )
        .await
    })
}

/// `cron.scheduler_delivery:_confirm_adapter_delivery`
fn confirm_adapter_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let send_result = locals.take("send_result");
        let job_id = locals.take("job_id");
        let unverified = locals.take("unverified");
        if send_result.is_none() {
            return Ok(Val::Bool(false));
        }
        let mut has_success = Val::None;
        if world
            .is_instance(&send_result, &world.name("builtins:dict")?)
            .await?
        {
            has_success = Val::Bool(contains(world, &send_result, &text("success")).await?);
        } else {
            has_success = call(
                world,
                "builtins:hasattr",
                Args::new([send_result.clone(), text("success")]),
            )
            .await?;
        }
        if !world.is_true(&has_success).await?
            || !(world
                .is_true(
                    &call(
                        world,
                        "builtins:bool",
                        Args::new([call(
                            world,
                            "cron.scheduler_delivery:_result_field",
                            Args::new([send_result.clone(), text("success")]),
                        )
                        .await?]),
                    )
                    .await?,
                )
                .await?)
        {
            return Ok(Val::Bool(false));
        }
        if matches!(
            call(
                world,
                "cron.scheduler_delivery:_result_field",
                Args::new([send_result.clone(), text("delivered")])
            )
            .await?,
            Val::Bool(false)
        ) {
            return Ok(Val::Bool(false));
        }
        if (call(
            world,
            "cron.scheduler_delivery:_result_field",
            Args::new([send_result.clone(), text("message_id")]),
        )
        .await?
        .is_none())
            && !(world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler_delivery:_result_field",
                        Args::new([send_result.clone(), text("raw_response")]),
                    )
                    .await?,
                )
                .await?)
        {
            world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': live adapter reported success with no delivery evidence (no message_id, no raw_response) — treating as delivered but UNVERIFIED"), job_id.clone()])).await?;
            if !unverified.is_none() {
                world
                    .call(&unverified, "append", Args::new([Val::Bool(true)]))
                    .await?;
            }
        }
        Ok(Val::Bool(true))
    })
}

/// `cron.scheduler_delivery:_is_channel_dm_topic`
fn is_channel_dm_topic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime_adapter = locals.take("runtime_adapter");
        let chat_id = locals.take("chat_id");
        let loop_ = locals.take("loop");
        let job_id = locals.take("job_id");
        let get_chat_info = call(
            world,
            "builtins:getattr",
            Args::new([
                call(world, "builtins:type", Args::new([runtime_adapter.clone()])).await?,
                text("get_chat_info"),
                Val::None,
            ]),
        )
        .await?;
        if !(world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([get_chat_info.clone()]),
                )
                .await?,
            )
            .await?)
        {
            return Ok(Val::Bool(false));
        }
        let mut info = Val::None;
        let mut done_1 = block(async {
            let safe_schedule_threadsafe = world
                .look_up("agent.async_utils:safe_schedule_threadsafe")
                .await?;
            let coro = world
                .call(
                    &get_chat_info,
                    "__call__",
                    Args::new([
                        runtime_adapter.clone(),
                        call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                    ]),
                )
                .await?;
            let future = world
                .call(
                    &safe_schedule_threadsafe,
                    "__call__",
                    Args::new([coro.clone(), loop_.clone()]),
                )
                .await?;
            if future.is_none() {
                return Ok(Flow::Return(Val::Bool(false)));
            }
            info = world
                .call(
                    &future,
                    "result",
                    Args::default().with("timeout", Val::Int(10)),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "debug", Args::new([text("Job '%s': get_chat_info probe failed for chat=%s — defaulting to message_thread_id routing"), job_id.clone(), chat_id.clone()]).with("exc_info", error_2.clone())).await?;
return Ok(Flow::Return(Val::Bool(false)));
}).await;
            }
        }
        match done_1? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let is_channel = {
            let first_4 = Val::Bool(
                world
                    .is_instance(&info, &world.name("builtins:dict")?)
                    .await?,
            );
            if world.is_true(&first_4).await? {
                Val::Bool(
                    equal(
                        world,
                        &world
                            .call(
                                &call(
                                    world,
                                    "builtins:str",
                                    Args::new([{
                                        let first_3 = world
                                            .call(&info, "get", Args::new([text("type")]))
                                            .await?;
                                        if world.is_true(&first_3).await? {
                                            first_3
                                        } else {
                                            text("")
                                        }
                                    }]),
                                )
                                .await?,
                                "lower",
                                Args::default(),
                            )
                            .await?,
                        &text("channel"),
                    )
                    .await?,
                )
            } else {
                first_4
            }
        };
        if world.is_true(&is_channel).await? {
            world
                .call(
                    &world.look_up("cron.scheduler_delivery:logger").await?,
                    "info",
                    Args::new([
                        text(
                            "Job '%s': chat=%s is a channel — routing via direct_messages_topic_id",
                        ),
                        job_id.clone(),
                        chat_id.clone(),
                    ]),
                )
                .await?;
        }
        Ok(is_channel.clone())
    })
}

/// `cron.scheduler_delivery:_cron_delivery_notify_enabled`
fn cron_delivery_notify_enabled(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let cfg = locals.take("cfg");
        let mut done_1 = block(async {
            let cron_cfg = world
                .call(
                    &{
                        let first_2 = cfg.clone();
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("cron")]),
                )
                .await?;
            let delivery_cfg = if world
                .is_instance(&cron_cfg, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&cron_cfg, "get", Args::new([text("delivery")]))
                    .await?
            } else {
                Val::None
            };
            return Ok(Flow::Return(Val::Bool(
                !(world
                    .is_instance(&delivery_cfg, &world.name("builtins:dict")?)
                    .await?)
                    || (!matches!(
                        world
                            .call(
                                &delivery_cfg,
                                "get",
                                Args::new([text("notify"), Val::Bool(true)])
                            )
                            .await?,
                        Val::Bool(false)
                    )),
            )));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(Val::Bool(true)));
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

/// `cron.scheduler_delivery:_record_delivery_verification`
fn record_delivery_verification(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let unverified_targets = locals.take("unverified_targets");
        let new_value = {
            let first_1 = call(
                world,
                "builtins:list",
                Args::new([unverified_targets.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                Val::None
            }
        };
        let queued = {
            let first_2 = {
                let new_3 = NewDict::default();
                let mut each_4 = Each::of(
                    world,
                    &world
                        .call(
                            &world
                                .call(
                                    &job,
                                    "get",
                                    Args::new([
                                        text("_bot_chat_delivery_receipts"),
                                        NewDict::default().done(),
                                    ]),
                                )
                                .await?,
                            "items",
                            Args::default(),
                        )
                        .await?,
                )
                .await?;
                while let Some(thing_5) = each_4.next(world).await? {
                    let [part_6, part_7] = unpack(world, &thing_5).await?;
                    let target = part_6;
                    let receipt = part_7;
                    if !(contains(
                        world,
                        &Val::tuple([text("queued"), text("claimed")]),
                        &item(world, &receipt, &text("status")).await?,
                    )
                    .await?)
                    {
                        continue;
                    }
                    new_3.put(target.clone(), receipt.clone());
                }
                new_3.done()
            };
            if world.is_true(&first_2).await? {
                first_2
            } else {
                Val::None
            }
        };
        let reached_none = {
            let first_8 = world
                .call(
                    &job,
                    "pop",
                    Args::new([text("_delivery_reached_none"), Val::None]),
                )
                .await?;
            if world.is_true(&first_8).await? {
                first_8
            } else {
                Val::None
            }
        };
        let values = {
            let new_9 = NewDict::default();
            let mut each_10 = Each::of(
                world,
                &world
                    .call(
                        &{
                            let new_12 = NewDict::default();
                            new_12.put(text("last_delivery_unverified"), new_value.clone());
                            new_12.put(text("last_delivery_queued"), queued.clone());
                            new_12.put(text("last_delivery_reached_none"), reached_none.clone());
                            new_12.put(
                                text("last_delivery_reached_none_execution_id"),
                                if world.is_true(&reached_none).await? {
                                    world
                                        .call(&job, "get", Args::new([text("execution_id")]))
                                        .await?
                                } else {
                                    Val::None
                                },
                            );
                            new_12.done()
                        },
                        "items",
                        Args::default(),
                    )
                    .await?,
            )
            .await?;
            while let Some(thing_11) = each_10.next(world).await? {
                let [part_13, part_14] = unpack(world, &thing_11).await?;
                let key = part_13;
                let value = part_14;
                if !(!equal(
                    world,
                    &{
                        let first_15 = world.call(&job, "get", Args::new([key.clone()])).await?;
                        if world.is_true(&first_15).await? {
                            first_15
                        } else {
                            Val::None
                        }
                    },
                    &value,
                )
                .await?)
                {
                    continue;
                }
                new_9.put(key.clone(), value.clone());
            }
            new_9.done()
        };
        if !world.is_true(&values).await? {
            return Ok(Val::None);
        }
        world
            .call(&job, "update", Args::new([values.clone()]))
            .await?;
        let mut done_16 = block(async {
            let update_job = world.look_up("cron.jobs:update_job").await?;
            world
                .call(
                    &update_job,
                    "__call__",
                    Args::new([item(world, &job, &text("id")).await?, values.clone()]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_17) = &done_16 {
            let error_17 = error_17.clone();
            if takes(world, &error_17, &world.name("builtins:Exception")?).await? {
                let exc = Val::from(error_17.clone());
                done_16 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "debug",
                            Args::new([
                                text("Job '%s': could not record delivery verification: %s"),
                                world.call(&job, "get", Args::new([text("id")])).await?,
                                exc.clone(),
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
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_TargetDelivery.is_relay`
fn target_delivery_is_relay(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        Ok({
            let first_1 = Val::Bool(!world.get(&this, "transport").await?.is_none());
            if world.is_true(&first_1).await? {
                world.get(&this, "transport.is_relay").await?
            } else {
                first_1
            }
        })
    })
}

/// `cron.scheduler_delivery:_TargetDelivery.where`
fn target_delivery_where(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let base = {
            let mut shown_1 = String::new();
            shown_1 += &shown(world, &world.get(&this, "platform_name").await?, ' ', "").await?;
            shown_1.push_str(":");
            shown_1 += &shown(world, &world.get(&this, "chat_id").await?, ' ', "").await?;
            Val::from(shown_1)
        };
        Ok(
            if world.is_true(&world.get(&this, "thread_id").await?).await? {
                {
                    let mut shown_2 = String::new();
                    shown_2 += &shown(world, &base, ' ', "").await?;
                    shown_2.push_str(":");
                    shown_2 +=
                        &shown(world, &world.get(&this, "thread_id").await?, ' ', "").await?;
                    Val::from(shown_2)
                }
            } else {
                base.clone()
            },
        )
    })
}

/// `cron.scheduler_delivery:_note_target_error`
fn note_target_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let msg = locals.take("msg");
        let errors = locals.take("errors");
        world
            .call(
                &world.look_up("cron.scheduler_delivery:logger").await?,
                "warning",
                Args::new([
                    text("Job '%s': %s"),
                    item(world, &job, &text("id")).await?,
                    msg.clone(),
                ]),
            )
            .await?;
        world
            .call(&errors, "append", Args::new([msg.clone()]))
            .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_warn_live_lane_failure`
fn warn_live_lane_failure(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let msg = locals.take("msg");
        let is_relay = locals.take("is_relay");
        if world.is_true(&is_relay).await? {
            world
                .call(
                    &world.look_up("cron.scheduler_delivery:logger").await?,
                    "warning",
                    Args::new([
                        text("Job '%s': %s"),
                        item(world, &job, &text("id")).await?,
                        msg.clone(),
                    ]),
                )
                .await?;
        } else {
            world
                .call(
                    &world.look_up("cron.scheduler_delivery:logger").await?,
                    "warning",
                    Args::new([
                        text("Job '%s': %s, falling back to standalone"),
                        item(world, &job, &text("id")).await?,
                        msg.clone(),
                    ]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_resolve_target_transport`
fn resolve_target_transport(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let platform = locals.take("platform");
        let platform_name = locals.take("platform_name");
        let target = locals.take("target");
        let adapters = locals.take("adapters");
        let config = locals.take("config");
        let deliverytransport = world.look_up("gateway.delivery:DeliveryTransport").await?;
        let resolve_delivery_transport = world
            .look_up("gateway.delivery:resolve_delivery_transport")
            .await?;
        let mut target_adapters = adapters.clone();
        let mut transport = Val::None;
        let mut platformconfig = Val::None;
        if world
            .is_instance(
                &adapters,
                &world
                    .get(
                        &world.look_up("cron.scheduler_delivery:_preflight").await?,
                        "SharedRouteAdapters",
                    )
                    .await?,
            )
            .await?
            && world
                .is_true(
                    &world
                        .call(&adapters, "owns", Args::new([platform.clone()]))
                        .await?,
                )
                .await?
        {
            let own = world
                .call(&adapters, "get", Args::new([platform.clone()]))
                .await?;
            target_adapters = if !own.is_none() {
                {
                    let new_1 = NewDict::default();
                    new_1.put(platform.clone(), own.clone());
                    new_1.done()
                }
            } else {
                NewDict::default().done()
            };
        } else if world
            .is_instance(
                &adapters,
                &world
                    .get(
                        &world.look_up("cron.scheduler_delivery:_preflight").await?,
                        "SharedRouteAdapters",
                    )
                    .await?,
            )
            .await?
        {
            let shared = world
                .call(
                    &adapters,
                    "get",
                    Args::new([platform.clone(), target.clone()]),
                )
                .await?;
            target_adapters = if !shared.is_none() {
                {
                    let new_2 = NewDict::default();
                    new_2.put(platform.clone(), shared.clone());
                    new_2.done()
                }
            } else {
                world
                    .call(&adapters, "relay_adapters", Args::default())
                    .await?
            };
            if !shared.is_none() {
                let replace = world.look_up("dataclasses:replace").await?;
                platformconfig = world.look_up("gateway.config:PlatformConfig").await?;
                let own = world
                    .call(
                        &world.get(&config, "platforms").await?,
                        "get",
                        Args::new([platform.clone()]),
                    )
                    .await?;
                transport = world
                    .call(
                        &deliverytransport,
                        "__call__",
                        Args::new([
                            shared.clone(),
                            if !own.is_none() {
                                world
                                    .call(
                                        &replace,
                                        "__call__",
                                        Args::new([own.clone()]).with("enabled", Val::Bool(true)),
                                    )
                                    .await?
                            } else {
                                world
                                    .call(
                                        &platformconfig,
                                        "__call__",
                                        Args::default().with("enabled", Val::Bool(true)),
                                    )
                                    .await?
                            },
                            platform.clone(),
                        ]),
                    )
                    .await?;
            }
        }
        if transport.is_none() {
            transport = world
                .call(
                    &resolve_delivery_transport,
                    "__call__",
                    Args::new([platform.clone(), config.clone(), target_adapters.clone()]),
                )
                .await?;
        }
        let mut pconfig = Val::None;
        let mut runtime_adapter = Val::None;
        if !transport.is_none() {
            pconfig = world.get(&transport, "config").await?;
            runtime_adapter = world.get(&transport, "adapter").await?;
        } else {
            let relay_fronted_platforms = world
                .look_up("gateway.relay:relay_fronted_platforms")
                .await?;
            if contains(
                world,
                &world
                    .call(&relay_fronted_platforms, "__call__", Args::default())
                    .await?,
                &platform_name,
            )
            .await?
            {
                return Ok(Val::tuple([Val::None, {
                    let mut shown_3 = String::new();
                    shown_3.push_str("platform '");
                    shown_3 += &shown(world, &platform_name, ' ', "").await?;
                    shown_3.push_str("' is relay-fronted and has no live gateway transport; start the gateway (its ticker owns relay-fronted delivery and will fire the job on schedule)");
                    Val::from(shown_3)
                }]));
            }
            pconfig = world
                .call(
                    &world.get(&config, "platforms").await?,
                    "get",
                    Args::new([platform.clone()]),
                )
                .await?;
            runtime_adapter = Val::None;
        }
        if !transport.is_none()
            && (world
                .is_true(&world.get(&transport, "is_relay").await?)
                .await?
                || pconfig.is_none())
        {
            if pconfig.is_none() {
                platformconfig = world.look_up("gateway.config:PlatformConfig").await?;
                pconfig = world
                    .call(
                        &platformconfig,
                        "__call__",
                        Args::default().with("enabled", Val::Bool(true)),
                    )
                    .await?;
            }
        } else if !world.is_true(&pconfig).await?
            || !(world
                .is_true(&world.get(&pconfig, "enabled").await?)
                .await?)
        {
            return Ok(Val::tuple([Val::None, {
                let mut shown_4 = String::new();
                shown_4.push_str("platform '");
                shown_4 += &shown(world, &platform_name, ' ', "").await?;
                shown_4.push_str("' not configured/enabled");
                shown_4 += &shown(
                    world,
                    &world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_unloaded").await?,
                            "moved_platform_hint",
                            Args::new([platform_name.clone()]),
                        )
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                Val::from(shown_4)
            }]));
        }
        Ok(Val::tuple([
            Val::tuple([
                transport.clone(),
                pconfig.clone(),
                runtime_adapter.clone(),
                target_adapters.clone(),
            ]),
            Val::None,
        ]))
    })
}

/// `cron.scheduler_delivery:_inchannel_surface_supported`
fn inchannel_surface_supported(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime_adapter = locals.take("runtime_adapter");
        let platform_name = locals.take("platform_name");
        let per_platform_check = call(
            world,
            "builtins:getattr",
            Args::new([
                runtime_adapter.clone(),
                text("supports_inchannel_continuable_for_platform"),
                Val::None,
            ]),
        )
        .await?;
        if world
            .is_true(
                &call(
                    world,
                    "builtins:callable",
                    Args::new([per_platform_check.clone()]),
                )
                .await?,
            )
            .await?
        {
            let mut done_1 = block(async {
                return Ok(Flow::Return(
                    call(
                        world,
                        "builtins:bool",
                        Args::new([world
                            .call(
                                &per_platform_check,
                                "__call__",
                                Args::new([platform_name.clone()]),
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
        }
        call(
            world,
            "builtins:bool",
            Args::new([call(
                world,
                "builtins:getattr",
                Args::new([
                    runtime_adapter.clone(),
                    text("supports_inchannel_continuable"),
                    Val::Bool(false),
                ]),
            )
            .await?]),
        )
        .await
    })
}

/// `cron.scheduler_delivery:_named_dm_topic`
fn named_dm_topic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let platform = world.look_up("gateway.config:Platform").await?;
        let looks_like_int = world.look_up("gateway.delivery:_looks_like_int").await?;
        let looks_like_telegram_private_chat_id = world
            .look_up("gateway.delivery:looks_like_telegram_private_chat_id")
            .await?;
        if (equal(
            world,
            &world.get(&t, "platform").await?,
            &world.get(&platform, "TELEGRAM").await?,
        )
        .await?)
            && (!world.get(&t, "thread_id").await?.is_none())
            && world
                .is_true(
                    &world
                        .call(
                            &looks_like_telegram_private_chat_id,
                            "__call__",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&t, "chat_id").await?]),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?
            && !(world
                .is_true(
                    &world
                        .call(
                            &looks_like_int,
                            "__call__",
                            Args::new([call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&t, "thread_id").await?]),
                            )
                            .await?]),
                        )
                        .await?,
                )
                .await?)
        {
            return call(
                world,
                "builtins:str",
                Args::new([world.get(&t, "thread_id").await?]),
            )
            .await;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_live_route_metadata`
fn live_route_metadata(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let platform = world.look_up("gateway.config:Platform").await?;
        let looks_like_int = world.look_up("gateway.delivery:_looks_like_int").await?;
        let looks_like_telegram_private_chat_id = world
            .look_up("gateway.delivery:looks_like_telegram_private_chat_id")
            .await?;
        let job = world.get(&t, "job").await?;
        let thread_id = world.get(&t, "thread_id").await?;
        let is_ambiguous_telegram_topic = {
            let first_3 = Val::Bool(
                equal(
                    world,
                    &world.get(&t, "platform").await?,
                    &world.get(&platform, "TELEGRAM").await?,
                )
                .await?,
            );
            if world.is_true(&first_3).await? {
                {
                    let first_2 = Val::Bool(!thread_id.is_none());
                    if world.is_true(&first_2).await? {
                        {
                            let first_1 = world
                                .call(
                                    &looks_like_telegram_private_chat_id,
                                    "__call__",
                                    Args::new([call(
                                        world,
                                        "builtins:str",
                                        Args::new([world.get(&t, "chat_id").await?]),
                                    )
                                    .await?]),
                                )
                                .await?;
                            if world.is_true(&first_1).await? {
                                world
                                    .call(
                                        &looks_like_int,
                                        "__call__",
                                        Args::new([call(
                                            world,
                                            "builtins:str",
                                            Args::new([thread_id.clone()]),
                                        )
                                        .await?]),
                                    )
                                    .await?
                            } else {
                                first_1
                            }
                        }
                    } else {
                        first_2
                    }
                }
            } else {
                first_3
            }
        };
        let mut route_thread_id = Val::None;
        let mut route_metadata = Val::None;
        let mut media_metadata = Val::None;
        if world.is_true(&is_ambiguous_telegram_topic).await?
            && world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler_delivery:_is_channel_dm_topic",
                        Args::new([
                            world.get(&t, "runtime_adapter").await?,
                            world.get(&t, "chat_id").await?,
                            world.get(&t, "loop").await?,
                            item(world, &job, &text("id")).await?,
                        ]),
                    )
                    .await?,
                )
                .await?
        {
            route_thread_id = Val::None;
            route_metadata = {
                let new_4 = NewDict::default();
                new_4.put(
                    text("direct_messages_topic_id"),
                    call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                );
                new_4.put(text("job_id"), item(world, &job, &text("id")).await?);
                new_4.put(text("notify"), world.get(&t, "notify_delivery").await?);
                new_4.done()
            };
            media_metadata = {
                let new_5 = NewDict::default();
                new_5.put(
                    text("direct_messages_topic_id"),
                    call(world, "builtins:str", Args::new([thread_id.clone()])).await?,
                );
                new_5.put(text("notify"), world.get(&t, "notify_delivery").await?);
                new_5.done()
            };
        } else {
            route_thread_id = if !thread_id.is_none() {
                call(world, "builtins:str", Args::new([thread_id.clone()])).await?
            } else {
                Val::None
            };
            route_metadata = {
                let new_6 = NewDict::default();
                new_6.put(text("job_id"), item(world, &job, &text("id")).await?);
                new_6.put(text("notify"), world.get(&t, "notify_delivery").await?);
                new_6.done()
            };
            if world.is_true(&route_thread_id).await?
                && (call(
                    world,
                    "cron.scheduler_delivery:_named_dm_topic",
                    Args::new([t.clone()]),
                )
                .await?
                .is_none())
            {
                put_item(
                    world,
                    &route_metadata,
                    &text("thread_id"),
                    route_thread_id.clone(),
                )
                .await?;
            }
            media_metadata = {
                let new_7 = NewDict::default();
                new_7.put(text("notify"), world.get(&t, "notify_delivery").await?);
                new_7.done()
            };
            if world.is_true(&thread_id).await? {
                put_item(
                    world,
                    &media_metadata,
                    &text("thread_id"),
                    thread_id.clone(),
                )
                .await?;
            }
        }
        world
            .call(
                &world.look_up("cron.scheduler_delivery:_origin").await?,
                "stamp_origin_discriminators",
                Args::new([t.clone(), route_metadata.clone(), media_metadata.clone()]),
            )
            .await?;
        if world.is_true(&world.get(&t, "is_relay").await?).await?
            && world
                .is_true(&world.get(&t, "shared_routes").await?)
                .await?
        {
            let get_active_profile_name = world
                .look_up("hermes_cli.profiles:get_active_profile_name")
                .await?;
            let value_8 = world
                .call(&get_active_profile_name, "__call__", Args::default())
                .await?;
            put_item(world, &route_metadata, &text("profile"), value_8.clone()).await?;
            put_item(world, &media_metadata, &text("profile"), value_8.clone()).await?;
        }
        world
            .call(
                &route_metadata,
                "update",
                Args::new([
                    if world
                        .is_true(&world.get(&t, "run_session_id").await?)
                        .await?
                    {
                        {
                            let new_9 = NewDict::default();
                            new_9.put(text("session_id"), world.get(&t, "run_session_id").await?);
                            new_9.done()
                        }
                    } else {
                        NewDict::default().done()
                    },
                ]),
            )
            .await?;
        Ok(Val::tuple([
            route_thread_id.clone(),
            route_metadata.clone(),
            media_metadata.clone(),
        ]))
    })
}

/// `cron.scheduler_delivery:_live_send_text`
fn live_send_text(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.shared("t");
        let text_to_send = locals.shared("text_to_send");
        let route_thread_id = locals.take("route_thread_id");
        let route_metadata = locals.shared("route_metadata");
        let target_errors = locals.take("target_errors");
        let delivery_errors = locals.take("delivery_errors");
        let unverified_targets = locals.take("unverified_targets");
        let safe_schedule_threadsafe = world
            .look_up("agent.async_utils:safe_schedule_threadsafe")
            .await?;
        let deliveryrouter = world.look_up("gateway.delivery:DeliveryRouter").await?;
        let deliverytarget = world.look_up("gateway.delivery:DeliveryTarget").await?;
        let partialdeliveryerror = world
            .look_up("gateway.delivery:PartialDeliveryError")
            .await?;
        let job = world.get(&t.get(), "job").await?;
        let router = Shared::of(
            world
                .call(
                    &deliveryrouter,
                    "__call__",
                    Args::new([
                        world.get(&t.get(), "config").await?,
                        world.get(&t.get(), "target_adapters").await?,
                    ]),
                )
                .await?,
        );
        let route_target = Shared::of(
            world
                .call(
                    &deliverytarget,
                    "__call__",
                    Args::default()
                        .with("platform", world.get(&t.get(), "platform").await?)
                        .with(
                            "chat_id",
                            call(
                                world,
                                "builtins:str",
                                Args::new([world.get(&t.get(), "chat_id").await?]),
                            )
                            .await?,
                        )
                        .with("thread_id", route_thread_id.clone())
                        .with("is_explicit", Val::Bool(true)),
                )
                .await?,
        );
        let dispatch_lock = Shared::of(call(world, "threading:Lock", Args::default()).await?);
        let dispatch = Shared::of({
            let new_1 = NewDict::default();
            new_1.put(text("started"), Val::Bool(false));
            new_1.put(text("abandoned"), Val::Bool(false));
            new_1.done()
        });
        let cv = world.look_up("contextvars").await?;
        let ft = world.look_up("functools").await?;
        let record_ids = Shared::of(
            world
                .call(
                    &ft,
                    "partial",
                    Args::new([
                        world
                            .get(
                                &world.call(&cv, "copy_context", Args::default()).await?,
                                "run",
                            )
                            .await?,
                        world
                            .look_up("cron.scheduler_delivery:record_cron_delivery")
                            .await?,
                        world.get(&t.get(), "platform_name").await?,
                        world.get(&t.get(), "chat_id").await?,
                        text_to_send.get(),
                    ]),
                )
                .await?,
        );
        let send_once = world.closure(
            "cron.scheduler_delivery:_live_send_text.<locals>._send_once",
            &["async"],
            live_send_text_send_once,
            vec![],
            &[
                ("dispatch", &dispatch),
                ("dispatch_lock", &dispatch_lock),
                ("record_ids", &record_ids),
                ("route_metadata", &route_metadata),
                ("route_target", &route_target),
                ("router", &router),
                ("t", &t),
                ("text_to_send", &text_to_send),
            ],
        );
        let future = world
            .call(
                &safe_schedule_threadsafe,
                "__call__",
                Args::new([
                    world.call(&send_once, "__call__", Args::default()).await?,
                    world.get(&t.get(), "loop").await?,
                ]),
            )
            .await?;
        if future.is_none() {
            world
                .call(
                    &target_errors,
                    "append",
                    Args::new([text("live adapter event loop scheduling failed")]),
                )
                .await?;
            return Ok(Val::tuple([Val::Bool(false), Val::Bool(false), Val::None]));
        }
        let mut send_result = Val::None;
        let mut msg = Val::None;
        let mut done_2 = block(async {
            send_result = world
                .call(
                    &future,
                    "result",
                    Args::default().with(
                        "timeout",
                        world
                            .look_up("cron.scheduler_delivery:_LIVE_SEND_CONFIRM_TIMEOUT_SECS")
                            .await?,
                    ),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_2 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:TimeoutError")?).await? {
                done_2 = block(async {
let scope_4 = dispatch_lock.get();
enter(world, &scope_4).await?;
let done_5 = block(async {
let new_6 = Val::Bool(!(world.is_true(&item(world, &dispatch.get(), &text("started")).await?).await?));
put_item(world, &dispatch.get(), &text("abandoned"), new_6).await?;
Ok(Flow::Next)
}).await;
match leave(world, &scope_4, done_5).await? {
Flow::Next => {}
flow @ Flow::Return(_) => return Ok(flow),
flow => return Ok(flow),
}
if world.is_true(&item(world, &dispatch.get(), &text("abandoned")).await?).await? {
world.call(&future, "cancel", Args::default()).await?;
msg = { let mut shown_7 = String::new();
shown_7.push_str("live adapter send to ");
shown_7 += &shown(world, &world.get(&t.get(), "where").await?, ' ', "").await?;
shown_7.push_str(" timed out before the coroutine was dispatched");
Val::from(shown_7) };
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': %s, falling back to standalone"), item(world, &job, &text("id")).await?, msg.clone()])).await?;
world.call(&target_errors, "append", Args::new([msg.clone()])).await?;
return Ok(Flow::Return(Val::tuple([Val::Bool(false), Val::Bool(false), Val::None])));
}
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': live adapter send to %s:%s timed out after 60s; already dispatched (in flight), assuming delivered (skipping standalone fallback to avoid duplicate)"), item(world, &job, &text("id")).await?, world.get(&t.get(), "platform_name").await?, world.get(&t.get(), "chat_id").await?])).await?;
return Ok(Flow::Return(Val::tuple([Val::Bool(true), Val::Bool(true), Val::None])));
}).await;
            } else if takes(world, &error_3, &partialdeliveryerror).await? {
                let ex = Val::from(error_3.clone());
                done_2 = block(async {
                    let raw = {
                        let first_8 = call(
                            world,
                            "builtins:getattr",
                            Args::new([
                                world.get(&ex, "result").await?,
                                text("raw_response"),
                                Val::None,
                            ]),
                        )
                        .await?;
                        if world.is_true(&first_8).await? {
                            first_8
                        } else {
                            NewDict::default().done()
                        }
                    };
                    call(
                        world,
                        "cron.scheduler_delivery:_note_target_error",
                        Args::new([
                            job.clone(),
                            {
                                let mut shown_9 = String::new();
                                shown_9.push_str("live adapter send to ");
                                shown_9 +=
                                    &shown(world, &world.get(&t.get(), "where").await?, ' ', "")
                                        .await?;
                                shown_9.push_str(" delivered ");
                                shown_9 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &raw,
                                            "get",
                                            Args::new([text("delivered_chunks"), text("?")]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_9.push_str(" of ");
                                shown_9 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &raw,
                                            "get",
                                            Args::new([text("total_chunks"), text("?")]),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                shown_9.push_str(" chunks, then failed: ");
                                shown_9 += &shown(world, &ex, ' ', "").await?;
                                Val::from(shown_9)
                            },
                            delivery_errors.clone(),
                        ]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::tuple([
                        Val::Bool(true),
                        Val::Bool(false),
                        Val::None,
                    ])));
                })
                .await;
            } else if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                let ex = Val::from(error_3.clone());
                done_2 = block(async {
                    let new_10 = call(world, "builtins:str", Args::new([ex.clone()])).await?;
                    world.set(&t.get(), "live_error", new_10).await?;
                    let new_11 = call(
                        world,
                        "builtins:getattr",
                        Args::new([ex.clone(), text("send_retryable"), Val::None]),
                    )
                    .await?;
                    world.set(&t.get(), "live_retryable", new_11).await?;
                    world
                        .call(
                            &target_errors,
                            "append",
                            Args::new([{
                                let mut shown_12 = String::new();
                                shown_12.push_str("live adapter send failed: ");
                                shown_12 += &shown(world, &ex, ' ', "").await?;
                                Val::from(shown_12)
                            }]),
                        )
                        .await?;
                    return Err(error_3.clone());
                })
                .await;
            }
        }
        match done_2? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let send_raw_response = call(
            world,
            "cron.scheduler_delivery:_result_field",
            Args::new([send_result.clone(), text("raw_response")]),
        )
        .await?;
        let delivered_message_id = call(
            world,
            "cron.scheduler_delivery:_result_field",
            Args::new([send_result.clone(), text("message_id")]),
        )
        .await?;
        let evidence_gap = list(vec![]);
        let send_success = call(
            world,
            "cron.scheduler_delivery:_confirm_adapter_delivery",
            Args::new([
                send_result.clone(),
                item(world, &job, &text("id")).await?,
                evidence_gap.clone(),
            ]),
        )
        .await?;
        if world.is_true(&send_success).await? && world.is_true(&evidence_gap).await? {
            world
                .call(
                    &unverified_targets,
                    "append",
                    Args::new([world.get(&t.get(), "where").await?]),
                )
                .await?;
        }
        if !world.is_true(&send_success).await? {
            let mut err = Val::None;
            let mut shape = Val::None;
            if send_result.is_none() {
                let [part_13, part_14] = unpack(
                    world,
                    &Val::tuple([text("no response from adapter"), text("None")]),
                )
                .await?;
                err = part_13;
                shape = part_14;
            } else if world
                .is_instance(&send_result, &world.name("builtins:dict")?)
                .await?
            {
                err = {
                    let first_16 = world
                        .call(&send_result, "get", Args::new([text("error")]))
                        .await?;
                    if world.is_true(&first_16).await? {
                        first_16
                    } else {
                        {
                            let first_15 = world
                                .call(&send_result, "get", Args::new([text("filtered")]))
                                .await?;
                            if world.is_true(&first_15).await? {
                                first_15
                            } else {
                                text("unknown")
                            }
                        }
                    }
                };
                shape = text("dict");
            } else {
                let [part_17, part_18] = unpack(
                    world,
                    &Val::tuple([
                        call(
                            world,
                            "builtins:getattr",
                            Args::new([send_result.clone(), text("error"), Val::None]),
                        )
                        .await?,
                        world
                            .get(
                                &call(world, "builtins:type", Args::new([send_result.clone()]))
                                    .await?,
                                "__name__",
                            )
                            .await?,
                    ]),
                )
                .await?;
                err = part_17;
                shape = part_18;
            }
            msg = {
                let mut shown_19 = String::new();
                shown_19.push_str("live adapter send to ");
                shown_19 += &shown(world, &world.get(&t.get(), "where").await?, ' ', "").await?;
                shown_19.push_str(" returned unconfirmed result (");
                shown_19 += &shown(world, &shape, ' ', "").await?;
                shown_19.push_str(", error=");
                shown_19 += &shown(world, &err, ' ', "").await?;
                shown_19.push_str(")");
                Val::from(shown_19)
            };
            let new_20 = if world.is_true(&err).await? {
                call(world, "builtins:str", Args::new([err.clone()])).await?
            } else {
                Val::None
            };
            world.set(&t.get(), "live_error", new_20).await?;
            if world
                .is_instance(&send_result, &world.name("builtins:dict")?)
                .await?
            {
                let new_21 = world
                    .call(&send_result, "get", Args::new([text("retryable")]))
                    .await?;
                world.set(&t.get(), "live_retryable", new_21).await?;
            } else {
                let new_22 = call(
                    world,
                    "builtins:getattr",
                    Args::new([send_result.clone(), text("retryable"), Val::None]),
                )
                .await?;
                world.set(&t.get(), "live_retryable", new_22).await?;
            }
            call(
                world,
                "cron.scheduler_delivery:_warn_live_lane_failure",
                Args::new([
                    job.clone(),
                    msg.clone(),
                    world.get(&t.get(), "is_relay").await?,
                ]),
            )
            .await?;
            world
                .call(&target_errors, "append", Args::new([msg.clone()]))
                .await?;
            return Ok(Val::tuple([Val::Bool(false), Val::Bool(false), Val::None]));
        }
        if world.is_true(&send_raw_response).await?
            && world
                .is_true(&world.get(&t.get(), "thread_id").await?)
                .await?
            && world
                .is_true(
                    &world
                        .call(
                            &send_raw_response,
                            "get",
                            Args::new([text("thread_fallback")]),
                        )
                        .await?,
                )
                .await?
        {
            let requested_thread_id = {
                let first_23 = world
                    .call(
                        &send_raw_response,
                        "get",
                        Args::new([text("requested_thread_id")]),
                    )
                    .await?;
                if world.is_true(&first_23).await? {
                    first_23
                } else {
                    world.get(&t.get(), "thread_id").await?
                }
            };
            call(
                world,
                "cron.scheduler_delivery:_note_target_error",
                Args::new([
                    job.clone(),
                    {
                        let mut shown_24 = String::new();
                        shown_24.push_str("configured thread_id ");
                        shown_24 += &shown(world, &requested_thread_id, ' ', "").await?;
                        shown_24.push_str(" for ");
                        shown_24 +=
                            &shown(world, &world.get(&t.get(), "where").await?, ' ', "").await?;
                        shown_24.push_str(" was not found; delivered without thread_id");
                        Val::from(shown_24)
                    },
                    delivery_errors.clone(),
                ]),
            )
            .await?;
        }
        Ok(Val::tuple([
            Val::Bool(true),
            Val::Bool(false),
            delivered_message_id.clone(),
        ]))
    })
}

/// `cron.scheduler_delivery:_live_send_text.<locals>._send_once`
fn live_send_text_send_once(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let dispatch = locals.shared("dispatch");
        let dispatch_lock = locals.shared("dispatch_lock");
        let record_ids = locals.shared("record_ids");
        let route_metadata = locals.shared("route_metadata");
        let route_target = locals.shared("route_target");
        let router = locals.shared("router");
        let t = locals.shared("t");
        let text_to_send = locals.shared("text_to_send");
        let scope_1 = dispatch_lock.get();
        enter(world, &scope_1).await?;
        let done_2 = block(async {
            if world
                .is_true(&item(world, &dispatch.get(), &text("abandoned")).await?)
                .await?
            {
                return Ok(Flow::Return(Val::None));
            }
            let new_3 = Val::Bool(true);
            put_item(world, &dispatch.get(), &text("started"), new_3).await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_1, done_2).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        world
            .wait(
                call(
                    world,
                    "cron.scheduler_delivery:recording_cron_delivery",
                    Args::new([
                        world
                            .call(
                                &router.get(),
                                "_deliver_to_platform",
                                Args::new([
                                    route_target.get(),
                                    text_to_send.get(),
                                    route_metadata.get(),
                                ])
                                .with("transport", world.get(&t.get(), "transport").await?),
                            )
                            .await?,
                        record_ids.get(),
                    ]),
                )
                .await?,
            )
            .await
    })
}

/// `cron.scheduler_delivery:_resolve_named_dm_topic`
fn resolve_named_dm_topic(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let topic_name = locals.take("topic_name");
        let metadata = locals.take("metadata");
        let delivery_errors = locals.take("delivery_errors");
        let n_media = locals.take("n_media");
        let refresh = locals.take("refresh");
        let safe_schedule_threadsafe = world
            .look_up("agent.async_utils:safe_schedule_threadsafe")
            .await?;
        let ensure_named_dm_topic = world
            .look_up("gateway.delivery:_ensure_named_dm_topic")
            .await?;
        let future = world
            .call(
                &safe_schedule_threadsafe,
                "__call__",
                Args::new([
                    world
                        .call(
                            &ensure_named_dm_topic,
                            "__call__",
                            Args::new([
                                world.get(&t, "runtime_adapter").await?,
                                call(
                                    world,
                                    "builtins:str",
                                    Args::new([world.get(&t, "chat_id").await?]),
                                )
                                .await?,
                                topic_name.clone(),
                            ])
                            .with("refresh", refresh.clone()),
                        )
                        .await?,
                    world.get(&t, "loop").await?,
                ]),
            )
            .await?;
        let mut done_1 = block(async {
            if future.is_none() {
                return Err(raised(
                    world,
                    &call(
                        world,
                        "builtins:RuntimeError",
                        Args::new([text("gateway loop unavailable")]),
                    )
                    .await?,
                )
                .await);
            }
            world
                .set(
                    &t,
                    "thread_id",
                    world
                        .call(
                            &future,
                            "result",
                            Args::default().with("timeout", Val::Int(30)),
                        )
                        .await?,
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_2.clone());
                done_1 = block(async {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "warning",
                            Args::new([
                                text("Job '%s': named DM topic %r unresolved"),
                                item(world, &world.get(&t, "job").await?, &text("id")).await?,
                                topic_name.clone(),
                            ])
                            .with("exc_info", error_2.clone()),
                        )
                        .await?;
                    if world.is_true(&n_media).await? {
                        world
                            .call(
                                &delivery_errors,
                                "append",
                                Args::new([{
                                    let mut shown_3 = String::new();
                                    shown_3 += &shown(world, &n_media, ' ', "").await?;
                                    shown_3.push_str(" media attachment(s) not delivered to ");
                                    shown_3 +=
                                        &shown(world, &world.get(&t, "where").await?, ' ', "")
                                            .await?;
                                    shown_3.push_str(": ");
                                    shown_3 += &shown(world, &e, ' ', "").await?;
                                    Val::from(shown_3)
                                }]),
                            )
                            .await?;
                    }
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
        world
            .call(
                &metadata,
                "update",
                Args::default()
                    .with("thread_id", world.get(&t, "thread_id").await?)
                    .with("telegram_dm_topic_created_for_send", Val::Bool(true)),
            )
            .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.scheduler_delivery:_live_send_media`
fn live_send_media(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let media_metadata = locals.take("media_metadata");
        let media_files = locals.take("media_files");
        let delivery_errors = locals.take("delivery_errors");
        let unverified_targets = locals.take("unverified_targets");
        let topic_name = locals.take("topic_name");
        let routed_media_metadata = call(
            world,
            "builtins:dict",
            Args::new([{
                let first_1 = media_metadata.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            }]),
        )
        .await?;
        if world.is_true(&world.get(&t, "is_relay").await?).await? {
            put_item(
                world,
                &routed_media_metadata,
                &text("_relay_logical_platform"),
                world.get(&t, "platform.value").await?,
            )
            .await?;
            let logical_home = world
                .call(
                    &world.get(&t, "config").await?,
                    "get_home_channel",
                    Args::new([world.get(&t, "platform").await?]),
                )
                .await?;
            if !logical_home.is_none()
                && (equal(
                    world,
                    &world.get(&logical_home, "chat_id").await?,
                    &world.get(&t, "chat_id").await?,
                )
                .await?)
            {
                if world
                    .is_true(&world.get(&logical_home, "user_id").await?)
                    .await?
                {
                    put_item(
                        world,
                        &routed_media_metadata,
                        &text("user_id"),
                        world.get(&logical_home, "user_id").await?,
                    )
                    .await?;
                }
                if world
                    .is_true(&world.get(&logical_home, "scope_id").await?)
                    .await?
                {
                    put_item(
                        world,
                        &routed_media_metadata,
                        &text("scope_id"),
                        world.get(&logical_home, "scope_id").await?,
                    )
                    .await?;
                }
            }
        }
        let mut media_errors = call(
            world,
            "cron.scheduler_delivery:_send_media_via_adapter",
            Args::new([
                world.get(&t, "runtime_adapter").await?,
                world.get(&t, "chat_id").await?,
                media_files.clone(),
                {
                    let first_2 = routed_media_metadata.clone();
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        Val::None
                    }
                },
                world.get(&t, "loop").await?,
                world.get(&t, "job").await?,
            ])
            .with("platform", world.get(&t, "platform").await?)
            .with("force_document", world.get(&t, "force_document").await?),
        )
        .await?;
        if world.is_true(&topic_name).await?
            && (equal(
                world,
                &call(world, "builtins:len", Args::new([media_files.clone()])).await?,
                &call(
                    world,
                    "builtins:sum",
                    Args::new([list({
                        let mut all_3 = Vec::new();
                        let mut each_4 = Each::of(world, &media_errors).await?;
                        while let Some(thing_5) = each_4.next(world).await? {
                            let e = thing_5;
                            all_3.push(Val::Bool(
                                contains(
                                    world,
                                    &world.call(&e, "lower", Args::default()).await?,
                                    &text("thread not found"),
                                )
                                .await?,
                            ));
                        }
                        all_3
                    })]),
                )
                .await?,
            )
            .await?)
            && world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler_delivery:_resolve_named_dm_topic",
                        Args::new([
                            t.clone(),
                            topic_name.clone(),
                            routed_media_metadata.clone(),
                            delivery_errors.clone(),
                            call(world, "builtins:len", Args::new([media_files.clone()])).await?,
                        ])
                        .with("refresh", Val::Bool(true)),
                    )
                    .await?,
                )
                .await?
        {
            media_errors = call(
                world,
                "cron.scheduler_delivery:_send_media_via_adapter",
                Args::new([
                    world.get(&t, "runtime_adapter").await?,
                    world.get(&t, "chat_id").await?,
                    media_files.clone(),
                    routed_media_metadata.clone(),
                    world.get(&t, "loop").await?,
                    world.get(&t, "job").await?,
                ])
                .with("platform", world.get(&t, "platform").await?)
                .with("force_document", world.get(&t, "force_document").await?),
            )
            .await?;
        }
        if world
            .is_true(
                &world
                    .call(
                        &world.get(&t, "job").await?,
                        "pop",
                        Args::new([text("_media_ack_lost"), Val::Bool(false)]),
                    )
                    .await?,
            )
            .await?
            && (!contains(world, &unverified_targets, &world.get(&t, "where").await?).await?)
        {
            world
                .call(
                    &unverified_targets,
                    "append",
                    Args::new([world.get(&t, "where").await?]),
                )
                .await?;
        }
        let mut each_6 = Each::of(world, &media_errors).await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let me = thing_7;
            world
                .call(
                    &delivery_errors,
                    "append",
                    Args::new([{
                        let mut shown_8 = String::new();
                        shown_8 += &shown(world, &me, ' ', "").await?;
                        shown_8.push_str(" (target ");
                        shown_8 += &shown(world, &world.get(&t, "where").await?, ' ', "").await?;
                        shown_8.push_str(")");
                        Val::from(shown_8)
                    }]),
                )
                .await?;
        }
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_seed_live_delivery_sessions`
fn seed_live_delivery_sessions(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let delivered_message_id = locals.take("delivered_message_id");
        let job = world.get(&t, "job").await?;
        let origin = world.get(&t, "origin").await?;
        let seed_kwargs = call(
            world,
            "builtins:dict",
            Args::default()
                .with(
                    "chat_name",
                    world
                        .call(&origin, "get", Args::new([text("chat_name")]))
                        .await?,
                )
                .with("is_dm", world.get(&t, "is_dm_target").await?)
                .with(
                    "scope_id",
                    world
                        .call(&origin, "get", Args::new([text("scope_id")]))
                        .await?,
                ),
        )
        .await?;
        let mut thread_seeded = Val::Bool(false);
        let mut inchannel_seeded = Val::Bool(false);
        if world
            .is_true(&world.get(&t, "opened_thread_id").await?)
            .await?
        {
            call(
                world,
                "cron.scheduler_delivery:_seed_cron_thread_session",
                Args::new([
                    job.clone(),
                    world.get(&t, "runtime_adapter").await?,
                    world.get(&t, "platform_name").await?,
                    world.get(&t, "chat_id").await?,
                    world.get(&t, "opened_thread_id").await?,
                    world.get(&t, "mirror_text").await?,
                ])
                .all_named(&seed_kwargs, world)
                .await?,
            )
            .await?;
            thread_seeded = Val::Bool(true);
        }
        if world
            .is_true(&world.get(&t, "in_channel_surface").await?)
            .await?
            && world
                .is_true(&world.get(&t, "inchannel_continuable").await?)
                .await?
            && !world.is_true(&thread_seeded).await?
        {
            inchannel_seeded = call(
                world,
                "cron.scheduler_delivery:_seed_cron_channel_session",
                Args::new([
                    job.clone(),
                    world.get(&t, "runtime_adapter").await?,
                    world.get(&t, "platform_name").await?,
                    world.get(&t, "chat_id").await?,
                    world.get(&t, "mirror_text").await?,
                ])
                .with("user_id", world.get(&t, "origin_user_id").await?)
                .all_named(&seed_kwargs, world)
                .await?,
            )
            .await?;
            if !world.is_true(&inchannel_seeded).await? {
                world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': in_channel seed did NOT land on %s:%s — a plain reply will not see this brief"), item(world, &job, &text("id")).await?, world.get(&t, "platform_name").await?, world.get(&t, "chat_id").await?])).await?;
            }
            if world.is_true(&delivered_message_id).await? {
                call(
                    world,
                    "cron.scheduler_delivery:_seed_cron_thread_session",
                    Args::new([
                        job.clone(),
                        world.get(&t, "runtime_adapter").await?,
                        world.get(&t, "platform_name").await?,
                        world.get(&t, "chat_id").await?,
                        call(
                            world,
                            "builtins:str",
                            Args::new([delivered_message_id.clone()]),
                        )
                        .await?,
                        world.get(&t, "mirror_text").await?,
                    ])
                    .all_named(&seed_kwargs, world)
                    .await?,
                )
                .await?;
            }
        } else if world
            .is_true(&world.get(&t, "in_channel_surface").await?)
            .await?
            && !(world
                .is_true(&world.get(&t, "inchannel_continuable").await?)
                .await?)
        {
            world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': in_channel delivery to %s:%s is not a continuable target (origin=%s:%s thread=%s; not the origin conversation, and not a mirror-eligible fallback/opted-in target the seed can key) — seed skipped; the plain mirror below may still apply"), item(world, &job, &text("id")).await?, world.get(&t, "platform_name").await?, world.get(&t, "chat_id").await?, world.call(&origin, "get", Args::new([text("platform")])).await?, world.call(&origin, "get", Args::new([text("chat_id")])).await?, world.call(&origin, "get", Args::new([text("thread_id")])).await?])).await?;
        }
        call(
            world,
            "cron.scheduler_delivery:_maybe_mirror_cron_delivery",
            Args::new([
                job.clone(),
                world.get(&t, "platform_name").await?,
                world.get(&t, "chat_id").await?,
                world.get(&t, "mirror_text").await?,
            ])
            .with("thread_id", world.get(&t, "thread_id").await?)
            .with("user_id", world.get(&t, "origin_user_id").await?)
            .with("enabled", {
                let first_2 = world.get(&t, "mirror_this_target").await?;
                if world.is_true(&first_2).await? {
                    {
                        let first_1 = Val::Bool(!world.is_true(&thread_seeded).await?);
                        if world.is_true(&first_1).await? {
                            Val::Bool(!world.is_true(&inchannel_seeded).await?)
                        } else {
                            first_1
                        }
                    }
                } else {
                    first_2
                }
            }),
        )
        .await?;
        Ok(Val::None)
    })
}

/// `cron.scheduler_delivery:_deliver_via_live_adapter`
fn deliver_via_live_adapter(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let cleaned_text = locals.take("cleaned_text");
        let media_files = locals.take("media_files");
        let target_errors = locals.take("target_errors");
        let delivery_errors = locals.take("delivery_errors");
        let unverified_targets = locals.take("unverified_targets");
        let job = world.get(&t, "job").await?;
        let [part_1, part_2, part_3] = unpack(
            world,
            &call(
                world,
                "cron.scheduler_delivery:_live_route_metadata",
                Args::new([t.clone()]),
            )
            .await?,
        )
        .await?;
        let route_thread_id = part_1;
        let route_metadata = part_2;
        let media_metadata = part_3;
        let mut delivered = Val::Bool(false);
        let mut done_4 = block(async {
let text_to_send = world.call(&cleaned_text, "strip", Args::default()).await?;
let [part_5, part_6, part_7] = unpack(world, &Val::tuple([Val::Bool(true), Val::Bool(false), Val::None])).await?;
let mut adapter_ok = part_5;
let mut timed_out = part_6;
let mut delivered_message_id = part_7;
if !world.is_true(&text_to_send).await? && !world.is_true(&media_files).await? {
call(world, "cron.scheduler_delivery:_note_target_error", Args::new([job.clone(), { let mut shown_8 = String::new();
shown_8.push_str("live adapter send skipped (empty text and no media) for ");
shown_8 += &shown(world, &world.get(&t, "where").await?, ' ', "").await?;
Val::from(shown_8) }, target_errors.clone()])).await?;
adapter_ok = Val::Bool(false);
} else if world.is_true(&text_to_send).await? {
let [part_9, part_10, part_11] = unpack(world, &call(world, "cron.scheduler_delivery:_live_send_text", Args::new([t.clone(), text_to_send.clone(), route_thread_id.clone(), route_metadata.clone()]).with("target_errors", target_errors.clone()).with("delivery_errors", delivery_errors.clone()).with("unverified_targets", unverified_targets.clone())).await?).await?;
adapter_ok = part_9;
timed_out = part_10;
delivered_message_id = part_11;
}
let mut topic_name = Val::None;
if (!{ topic_name = call(world, "cron.scheduler_delivery:_named_dm_topic", Args::new([t.clone()])).await?; topic_name.clone() }.is_none()) && world.is_true(&adapter_ok).await? && !world.is_true(&timed_out).await? {
adapter_ok = { let first_12 = call(world, "cron.scheduler_delivery:_resolve_named_dm_topic", Args::new([t.clone(), topic_name.clone(), media_metadata.clone(), delivery_errors.clone(), call(world, "builtins:len", Args::new([media_files.clone()])).await?]).with("refresh", Val::Bool(false))).await?;
if world.is_true(&first_12).await? { first_12 } else { call(world, "builtins:bool", Args::new([text_to_send.clone()])).await? } };
}
if world.is_true(&adapter_ok).await? && !world.is_true(&timed_out).await? && world.is_true(&media_files).await? {
call(world, "cron.scheduler_delivery:_live_send_media", Args::new([t.clone(), media_metadata.clone(), media_files.clone(), delivery_errors.clone(), unverified_targets.clone(), topic_name.clone()])).await?;
} else if world.is_true(&timed_out).await? && world.is_true(&media_files).await? {
call(world, "cron.scheduler_delivery:_note_target_error", Args::new([job.clone(), { let mut shown_13 = String::new();
shown_13 += &shown(world, &call(world, "builtins:len", Args::new([media_files.clone()])).await?, ' ', "").await?;
shown_13.push_str(" media attachment(s) not delivered to ");
shown_13 += &shown(world, &world.get(&t, "where").await?, ' ', "").await?;
shown_13.push_str(" (live adapter confirmation timed out)");
Val::from(shown_13) }, delivery_errors.clone()])).await?;
}
if world.is_true(&adapter_ok).await? {
world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "info", Args::new([text("Job '%s': delivered to %s:%s via live adapter thread=%s message_id=%s"), item(world, &job, &text("id")).await?, world.get(&t, "platform_name").await?, world.get(&t, "chat_id").await?, if !route_thread_id.is_none() { route_thread_id.clone() } else { text("-") }, if !delivered_message_id.is_none() { delivered_message_id.clone() } else { text("-") }])).await?;
delivered = Val::Bool(true);
call(world, "cron.scheduler_delivery:_seed_live_delivery_sessions", Args::new([t.clone(), delivered_message_id.clone()])).await?;
}
Ok(Flow::Next)
}).await;
        if let Err(error_14) = &done_4 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_14.clone());
                done_4 = block(async {
                    let err_msg = {
                        let mut shown_15 = String::new();
                        shown_15.push_str("live adapter delivery to ");
                        shown_15 += &shown(world, &world.get(&t, "where").await?, ' ', "").await?;
                        shown_15.push_str(" failed: ");
                        shown_15 += &shown(world, &e, ' ', "").await?;
                        Val::from(shown_15)
                    };
                    if !({
                        let mut found_16 = false;
                        let mut each_18 = Each::of(world, &target_errors).await?;
                        'search_17: while let Some(thing_19) = each_18.next(world).await? {
                            let err = thing_19;
                            if contains(world, &err, &err_msg).await? {
                                found_16 = true;
                                break 'search_17;
                            }
                        }
                        found_16
                    }) {
                        world
                            .call(&target_errors, "append", Args::new([err_msg.clone()]))
                            .await?;
                    }
                    call(
                        world,
                        "cron.scheduler_delivery:_warn_live_lane_failure",
                        Args::new([
                            job.clone(),
                            err_msg.clone(),
                            world.get(&t, "is_relay").await?,
                        ]),
                    )
                    .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_4? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        Ok(delivered.clone())
    })
}

/// `cron.scheduler_delivery:_deliver_standalone`
fn deliver_standalone(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let t = locals.take("t");
        let content = locals.take("content");
        let media_files = locals.take("media_files");
        let target_errors = locals.take("target_errors");
        let delivery_errors = locals.take("delivery_errors");
        let job = world.get(&t, "job").await?;
        if world.is_true(&world.get(&t, "is_relay").await?).await? {
            if !world.is_true(&target_errors).await? {
                world
                    .call(
                        &target_errors,
                        "append",
                        Args::new([{
                            let mut shown_1 = String::new();
                            shown_1.push_str("relay delivery to ");
                            shown_1 +=
                                &shown(world, &world.get(&t, "where").await?, ' ', "").await?;
                            shown_1.push_str(" failed");
                            Val::from(shown_1)
                        }]),
                    )
                    .await?;
            }
            world
                .call(
                    &delivery_errors,
                    "extend",
                    Args::new([target_errors.clone()]),
                )
                .await?;
            return Ok(Val::None);
        }
        let [part_2, part_3] = unpack(
            world,
            &call(
                world,
                "cron.scheduler_delivery:_standalone_send",
                Args::new([t.clone(), content.clone(), media_files.clone()]),
            )
            .await?,
        )
        .await?;
        let result = part_2;
        let mut err = part_3;
        let mut partial = Val::Bool(false);
        if err.is_none()
            && world.is_true(&result).await?
            && world
                .is_true(
                    &world
                        .call(&result, "get", Args::new([text("error")]))
                        .await?,
                )
                .await?
        {
            err = {
                let mut shown_4 = String::new();
                shown_4.push_str("delivery error: ");
                shown_4 +=
                    &shown(world, &item(world, &result, &text("error")).await?, ' ', "").await?;
                shown_4.push_str(" (target ");
                shown_4 += &shown(world, &world.get(&t, "where").await?, ' ', "").await?;
                shown_4.push_str(")");
                Val::from(shown_4)
            };
            world
                .call(
                    &world.look_up("cron.scheduler_delivery:logger").await?,
                    "error",
                    Args::new([
                        text("Job '%s': %s"),
                        item(world, &job, &text("id")).await?,
                        err.clone(),
                    ]),
                )
                .await?;
            let none = world.look_up("gateway.platforms._shared:NONE").await?;
            let partial_2 = world.look_up("gateway.platforms._shared:PARTIAL").await?;
            let delivery_state = world
                .look_up("gateway.platforms._shared:delivery_state")
                .await?;
            let state = world
                .call(&delivery_state, "__call__", Args::new([result.clone()]))
                .await?;
            world
                .set(&t, "standalone_in_flight", {
                    let first_5 = world.get(&t, "standalone_in_flight").await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        Val::Bool(!equal(world, &state, &none).await?)
                    }
                })
                .await?;
            partial = Val::Bool(equal(world, &state, &partial_2).await?);
        }
        if !err.is_none() {
            world
                .call(&target_errors, "append", Args::new([err.clone()]))
                .await?;
            world
                .call(
                    &delivery_errors,
                    "extend",
                    Args::new([target_errors.clone()]),
                )
                .await?;
            call(
                world,
                "cron.scheduler_delivery:record_cron_delivery",
                Args::new([
                    world.get(&t, "platform_name").await?,
                    world.get(&t, "chat_id").await?,
                    world.call(&content, "strip", Args::default()).await?,
                    {
                        let first_6 = result.clone();
                        if world.is_true(&first_6).await? {
                            first_6
                        } else {
                            NewDict::default().done()
                        }
                    },
                ]),
            )
            .await?;
            if world
                .is_true(&world.get(&t, "standalone_in_flight").await?)
                .await?
            {
                world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': NOT queueing %s for post-reconnect redelivery — the standalone send may have delivered the payload; a replay could duplicate it"), item(world, &job, &text("id")).await?, world.get(&t, "where").await?])).await?;
            } else {
                return call(
                    world,
                    "cron.scheduler_delivery:_queue_for_live_reconnect",
                    Args::new([
                        t.clone(),
                        content.clone(),
                        media_files.clone(),
                        delivery_errors.clone(),
                    ]),
                )
                .await;
            }
            return Ok({
                let first_8 = partial.clone();
                if world.is_true(&first_8).await? {
                    first_8
                } else {
                    {
                        let first_7 = world.get(&t, "standalone_in_flight").await?;
                        if world.is_true(&first_7).await? {
                            Val::Bool(
                                result.is_none()
                                    || (equal(
                                        world,
                                        &world
                                            .call(&result, "get", Args::new([text("delivery")]))
                                            .await?,
                                        &text("uncertain"),
                                    )
                                    .await?),
                            )
                        } else {
                            first_7
                        }
                    }
                }
            });
        }
        let mut each_9 = Each::of(world, &{
            let first_11 = if world
                .is_instance(&result, &world.name("builtins:dict")?)
                .await?
            {
                world
                    .call(&result, "get", Args::new([text("warnings")]))
                    .await?
            } else {
                Val::None
            };
            if world.is_true(&first_11).await? {
                first_11
            } else {
                list(vec![])
            }
        })
        .await?;
        while let Some(thing_10) = each_9.next(world).await? {
            let w = thing_10;
            let msg = {
                let mut shown_12 = String::new();
                shown_12.push_str("delivery warning: ");
                shown_12 += &shown(world, &w, ' ', "").await?;
                shown_12.push_str(" (target ");
                shown_12 += &shown(world, &world.get(&t, "where").await?, ' ', "").await?;
                shown_12.push_str(")");
                Val::from(shown_12)
            };
            world
                .call(
                    &world.look_up("cron.scheduler_delivery:logger").await?,
                    "error",
                    Args::new([
                        text("Job '%s': %s"),
                        item(world, &job, &text("id")).await?,
                        msg.clone(),
                    ]),
                )
                .await?;
            world
                .call(&delivery_errors, "append", Args::new([msg.clone()]))
                .await?;
        }
        world
            .call(
                &world.look_up("cron.scheduler_delivery:logger").await?,
                "info",
                Args::new([
                    text("Job '%s': delivered to %s:%s"),
                    item(world, &job, &text("id")).await?,
                    world.get(&t, "platform_name").await?,
                    world.get(&t, "chat_id").await?,
                ]),
            )
            .await?;
        call(
            world,
            "cron.scheduler_delivery:record_cron_delivery",
            Args::new([
                world.get(&t, "platform_name").await?,
                world.get(&t, "chat_id").await?,
                world.call(&content, "strip", Args::default()).await?,
                result.clone(),
            ]),
        )
        .await?;
        call(
            world,
            "cron.scheduler_delivery:_maybe_mirror_cron_delivery",
            Args::new([
                job.clone(),
                world.get(&t, "platform_name").await?,
                world.get(&t, "chat_id").await?,
                world.get(&t, "mirror_text").await?,
            ])
            .with("thread_id", world.get(&t, "thread_id").await?)
            .with("user_id", world.get(&t, "origin_user_id").await?)
            .with("enabled", world.get(&t, "mirror_this_target").await?),
        )
        .await?;
        Ok(Val::Bool(true))
    })
}

/// `cron.scheduler_delivery:_prepare_target_delivery`
fn prepare_target_delivery(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let target = locals.take("target");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let config = locals.take("config");
        let notify_delivery = locals.take("notify_delivery");
        let mirror_enabled = locals.take("mirror_enabled");
        let mirror_text = locals.take("mirror_text");
        let delivery_errors = locals.take("delivery_errors");
        let platform = world.look_up("gateway.config:Platform").await?;
        let platform_name = item(world, &target, &text("platform")).await?;
        let chat_id = item(world, &target, &text("chat_id")).await?;
        let mut thread_id = world
            .call(&target, "get", Args::new([text("thread_id")]))
            .await?;
        let origin = {
            let first_1 = call(
                world,
                "cron.scheduler_delivery:_resolve_origin",
                Args::new([job.clone()]),
            )
            .await?;
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let origin_thread = world
            .call(&origin, "get", Args::new([text("thread_id")]))
            .await?;
        if world.is_true(&origin_thread).await? && !world.is_true(&thread_id).await? {
            world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "warning", Args::new([text("Job '%s': origin has thread_id=%s but delivery target lost it (deliver=%s, target=%s)"), item(world, &job, &text("id")).await?, origin_thread.clone(), world.call(&job, "get", Args::new([text("deliver"), text("local")])).await?, target.clone()])).await?;
        } else if world.is_true(&thread_id).await? {
            world
                .call(
                    &world.look_up("cron.scheduler_delivery:logger").await?,
                    "debug",
                    Args::new([
                        text("Job '%s': delivering to %s:%s thread_id=%s"),
                        item(world, &job, &text("id")).await?,
                        platform_name.clone(),
                        chat_id.clone(),
                        thread_id.clone(),
                    ]),
                )
                .await?;
        }
        let origin_target = call(
            world,
            "cron.scheduler_delivery:_target_matches_origin",
            Args::new([
                origin.clone(),
                platform_name.clone(),
                chat_id.clone(),
                thread_id.clone(),
            ]),
        )
        .await?;
        let mirror_this_target = {
            let first_2 = mirror_enabled.clone();
            if world.is_true(&first_2).await? {
                call(
                    world,
                    "cron.scheduler_delivery:_target_mirror_eligible",
                    Args::new([job.clone(), target.clone()])
                        .with("global_mirror", mirror_enabled.clone())
                        .with("origin_match", origin_target.clone()),
                )
                .await?
            } else {
                first_2
            }
        };
        let origin_user_id = if world.is_true(&origin_target).await? {
            world
                .call(&origin, "get", Args::new([text("user_id")]))
                .await?
        } else {
            Val::None
        };
        let origin_chat_type = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = world
                            .call(&origin, "get", Args::new([text("chat_type")]))
                            .await?;
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let is_dm_target = {
            let first_5 = Val::Bool(equal(world, &origin_chat_type, &text("dm")).await?);
            if world.is_true(&first_5).await? {
                first_5
            } else {
                {
                    let first_4 = Val::Bool(!world.is_true(&origin_chat_type).await?);
                    if world.is_true(&first_4).await? {
                        world
                            .call(
                                &call(world, "builtins:str", Args::new([chat_id.clone()])).await?,
                                "startswith",
                                Args::new([text("D")]),
                            )
                            .await?
                    } else {
                        first_4
                    }
                }
            }
        };
        let inchannel_continuable = {
            let first_7 = origin_target.clone();
            if world.is_true(&first_7).await? {
                first_7
            } else {
                {
                    let first_6 = mirror_this_target.clone();
                    if world.is_true(&first_6).await? {
                        call(
                            world,
                            "cron.scheduler_delivery:_inchannel_seed_allowed",
                            Args::default()
                                .with("is_dm", is_dm_target.clone())
                                .with("user_id", origin_user_id.clone()),
                        )
                        .await?
                    } else {
                        first_6
                    }
                }
            }
        };
        let mut platform_2 = Val::None;
        let mut done_8 = block(async {
            platform_2 = world
                .call(
                    &platform,
                    "__call__",
                    Args::new([world.call(&platform_name, "lower", Args::default()).await?]),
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
                    world.name("builtins:ValueError")?,
                    world.name("builtins:KeyError")?,
                ]),
            )
            .await?
            {
                done_8 = block(async {
                    let unknown_platform_error = world
                        .look_up("gateway.outbound.targets:unknown_platform_error")
                        .await?;
                    call(
                        world,
                        "cron.scheduler_delivery:_note_target_error",
                        Args::new([
                            job.clone(),
                            world
                                .call(
                                    &unknown_platform_error,
                                    "__call__",
                                    Args::new([platform_name.clone()]),
                                )
                                .await?,
                            delivery_errors.clone(),
                        ]),
                    )
                    .await?;
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_8? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_10, part_11] = unpack(
            world,
            &call(
                world,
                "cron.scheduler_delivery:_resolve_target_transport",
                Args::new([
                    job.clone(),
                    platform_2.clone(),
                    platform_name.clone(),
                    target.clone(),
                    adapters.clone(),
                    config.clone(),
                ]),
            )
            .await?,
        )
        .await?;
        let resolved = part_10;
        let resolve_err = part_11;
        if resolved.is_none() {
            call(
                world,
                "cron.scheduler_delivery:_note_target_error",
                Args::new([job.clone(), resolve_err.clone(), delivery_errors.clone()]),
            )
            .await?;
            return Ok(Val::None);
        }
        let [part_12, part_13, part_14, part_15] = unpack(world, &resolved).await?;
        let transport = part_12;
        let pconfig = part_13;
        let runtime_adapter = part_14;
        let target_adapters = part_15;
        let live_adapter_ready = {
            let first_17 = Val::Bool(!runtime_adapter.is_none());
            if world.is_true(&first_17).await? {
                {
                    let first_16 = Val::Bool(!loop_.is_none());
                    if world.is_true(&first_16).await? {
                        world.call(&call(world, "builtins:getattr", Args::new([loop_.clone(), text("is_running"), world.closure("cron.scheduler_delivery:_prepare_target_delivery.<locals>.<lambda>", &[], prepare_target_delivery_lambda, vec![], &[])])).await?, "__call__", Args::default()).await?
                    } else {
                        first_16
                    }
                }
            } else {
                first_17
            }
        };
        let mut in_channel_surface = Val::Bool(
            equal(
                world,
                &call(
                    world,
                    "cron.scheduler_delivery:_resolve_cron_surface_mode",
                    Args::new([pconfig.clone(), platform_name.clone()]),
                )
                .await?,
                &text("in_channel"),
            )
            .await?,
        );
        if world.is_true(&in_channel_surface).await?
            && !runtime_adapter.is_none()
            && !(world
                .is_true(
                    &call(
                        world,
                        "cron.scheduler_delivery:_inchannel_surface_supported",
                        Args::new([runtime_adapter.clone(), platform_name.clone()]),
                    )
                    .await?,
                )
                .await?)
        {
            world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "debug", Args::new([text("Job '%s': cron_continuable_surface=in_channel not supported on %s, using thread"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?, platform_name.clone()])).await?;
            in_channel_surface = Val::Bool(false);
        }
        if world.is_true(&in_channel_surface).await?
            && world.is_true(&inchannel_continuable).await?
            && world.is_true(&live_adapter_ready).await?
        {
            thread_id = Val::None;
        }
        let mut opened_thread_id = Val::None;
        if world.is_true(&mirror_this_target).await?
            && !world.is_true(&in_channel_surface).await?
            && !runtime_adapter.is_none()
            && !loop_.is_none()
            && (!world.is_true(&thread_id).await?
                || (world.is_true(&origin_target).await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.scheduler_delivery:_origin_thread_is",
                                Args::new([job.clone(), thread_id.clone()]),
                            )
                            .await?,
                        )
                        .await?
                    && world
                        .is_true(
                            &call(
                                world,
                                "cron.scheduler_delivery:_fresh_thread_overrides_origin_topic",
                                Args::new([pconfig.clone()]),
                            )
                            .await?,
                        )
                        .await?))
        {
            opened_thread_id = {
                let first_18 = call(
                    world,
                    "cron.scheduler_delivery:_open_continuable_cron_thread",
                    Args::new([
                        job.clone(),
                        runtime_adapter.clone(),
                        chat_id.clone(),
                        loop_.clone(),
                    ]),
                )
                .await?;
                if world.is_true(&first_18).await? {
                    first_18
                } else {
                    Val::None
                }
            };
            if world.is_true(&opened_thread_id).await? {
                thread_id = opened_thread_id.clone();
            }
        }
        call(
            world,
            "cron.scheduler_delivery:_TargetDelivery",
            Args::default()
                .with("job", job.clone())
                .with("platform", platform_2.clone())
                .with("platform_name", platform_name.clone())
                .with("chat_id", chat_id.clone())
                .with("thread_id", thread_id.clone())
                .with("transport", transport.clone())
                .with("pconfig", pconfig.clone())
                .with("runtime_adapter", runtime_adapter.clone())
                .with("target_adapters", target_adapters.clone())
                .with("config", config.clone())
                .with("loop", loop_.clone())
                .with("notify_delivery", notify_delivery.clone())
                .with(
                    "shared_routes",
                    Val::Bool(
                        world
                            .is_instance(
                                &adapters,
                                &world
                                    .get(
                                        &world
                                            .look_up("cron.scheduler_delivery:_preflight")
                                            .await?,
                                        "SharedRouteAdapters",
                                    )
                                    .await?,
                            )
                            .await?,
                    ),
                )
                .with("origin", origin.clone())
                .with("origin_target", origin_target.clone())
                .with("origin_user_id", origin_user_id.clone())
                .with("is_dm_target", is_dm_target.clone())
                .with("mirror_text", mirror_text.clone())
                .with("mirror_this_target", mirror_this_target.clone())
                .with("in_channel_surface", in_channel_surface.clone())
                .with("inchannel_continuable", inchannel_continuable.clone())
                .with("opened_thread_id", opened_thread_id.clone())
                .with("live_adapter_ready", live_adapter_ready.clone()),
        )
        .await
    })
}

/// `cron.scheduler_delivery:_prepare_target_delivery.<locals>.<lambda>`
fn prepare_target_delivery_lambda(_: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move { Ok(Val::Bool(false)) })
}

/// `cron.scheduler_delivery:_unresolved_delivery_outcome`
fn unresolved_delivery_outcome(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let for_failure = locals.take("for_failure");
        let skipped = locals.take("skipped");
        let deliver_value = call(
            world,
            "cron.scheduler_delivery:_normalize_deliver_value",
            Args::new([call(
                world,
                "cron.scheduler_delivery:_delivery_lane_value",
                Args::new([job.clone()]).with("for_failure", for_failure.clone()),
            )
            .await?]),
        )
        .await?;
        if equal(world, &deliver_value, &text("local")).await? {
            return Ok(Val::None);
        }
        if (equal(world, &deliver_value, &text("origin")).await?)
            && !world.is_true(&skipped).await?
        {
            world.call(&world.look_up("cron.scheduler_delivery:logger").await?, "info", Args::new([text("Job '%s': deliver=origin but no origin or home channels — skipping delivery (output saved in last_output)"), world.call(&job, "get", Args::new([text("name"), world.call(&job, "get", Args::new([text("id"), text("?")])).await?])).await?])).await?;
            return Ok(Val::None);
        }
        let msg = world
            .call(
                &text("; "),
                "join",
                Args::new([list({
                    let mut all_1 = Vec::new();
                    all_1.push({
                        let mut shown_2 = String::new();
                        shown_2.push_str("no delivery target resolved for deliver=");
                        shown_2 += &shown(world, &deliver_value, ' ', "").await?;
                        Val::from(shown_2)
                    });
                    all_1.extend(world.items(&skipped).await?);
                    all_1
                })]),
            )
            .await?;
        world
            .call(
                &world.look_up("cron.scheduler_delivery:logger").await?,
                "warning",
                Args::new([
                    text("Job '%s': %s"),
                    item(world, &job, &text("id")).await?,
                    msg.clone(),
                ]),
            )
            .await?;
        Ok(msg.clone())
    })
}

/// `cron.scheduler_delivery:_should_wrap_cron_response`
fn should_wrap_cron_response(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let user_cfg = locals.take("user_cfg");
        if world
            .is_instance(
                &world
                    .call(&job, "get", Args::new([text("wrap_response")]))
                    .await?,
                &world.name("builtins:bool")?,
            )
            .await?
        {
            return item(world, &job, &text("wrap_response")).await;
        }
        let cron_cfg = if world
            .is_instance(&user_cfg, &world.name("builtins:dict")?)
            .await?
        {
            world
                .call(&user_cfg, "get", Args::new([text("cron")]))
                .await?
        } else {
            Val::None
        };
        if !(world
            .is_instance(&cron_cfg, &world.name("builtins:dict")?)
            .await?)
        {
            return Ok(Val::Bool(true));
        }
        call(
            world,
            "builtins:bool",
            Args::new([world
                .call(
                    &cron_cfg,
                    "get",
                    Args::new([text("wrap_response"), Val::Bool(true)]),
                )
                .await?]),
        )
        .await
    })
}

/// `cron.scheduler_delivery:_deliver_result`
fn deliver_result(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let job = locals.take("job");
        let content = locals.take("content");
        let adapters = locals.take("adapters");
        let loop_ = locals.take("loop");
        let for_failure = locals.take("for_failure");
        world
            .call(
                &job,
                "pop",
                Args::new([text("_bot_chat_delivery_receipts"), Val::None]),
            )
            .await?;
        world
            .call(
                &job,
                "pop",
                Args::new([text("_notification_all_targets_suppressed"), Val::None]),
            )
            .await?;
        let skipped = list(vec![]);
        let targets = call(
            world,
            "cron.scheduler_delivery:_resolve_delivery_targets",
            Args::new([job.clone()])
                .with("for_failure", for_failure.clone())
                .with("skipped", skipped.clone()),
        )
        .await?;
        if !world.is_true(&targets).await? {
            let mut outcome = Val::None;
            put_item(
                world,
                &job,
                &text("_delivery_reached_none"),
                Val::Bool(
                    !{
                        outcome = call(
                            world,
                            "cron.scheduler_delivery:_unresolved_delivery_outcome",
                            Args::new([job.clone(), for_failure.clone(), skipped.clone()]),
                        )
                        .await?;
                        outcome.clone()
                    }
                    .is_none(),
                ),
            )
            .await?;
            call(
                world,
                "cron.scheduler_delivery:_record_delivery_verification",
                Args::new([job.clone(), list(vec![])]),
            )
            .await?;
            return Ok(outcome.clone());
        }
        let external_execution = call(
            world,
            "os:environ.get",
            Args::new([text("_HERMES_CRON_EXTERNAL_WORKER"), text("")]),
        )
        .await?;
        let mut error = Val::None;
        if world.is_true(&external_execution).await?
            && adapters.is_none()
            && (equal(
                world,
                &external_execution,
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world
                            .call(&job, "get", Args::new([text("execution_id")]))
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("")
                        }
                    }]),
                )
                .await?,
            )
            .await?)
            && {
                let mut found_3 = false;
                let mut each_5 = Each::of(world, &targets).await?;
                'search_4: while let Some(thing_6) = each_5.next(world).await? {
                    let target_2 = thing_6;
                    if !contains(
                        world,
                        &Val::tuple([
                            world
                                .look_up("cron.scheduler_delivery:BOT_CHAT_PLATFORM")
                                .await?,
                            world
                                .look_up("cron.scheduler_delivery:ROOM_PLATFORM")
                                .await?,
                            world
                                .get(
                                    &world.look_up("cron.scheduler_delivery:_inbox").await?,
                                    "INBOX_PLATFORM",
                                )
                                .await?,
                        ]),
                        &item(world, &target_2, &text("platform")).await?,
                    )
                    .await?
                    {
                        found_3 = true;
                        break 'search_4;
                    }
                }
                found_3
            }
        {
            let enqueue_worker_delivery = world
                .look_up("cron.delivery_queue:enqueue_worker_delivery")
                .await?;
            let get_status = world.look_up("cron.delivery_queue:get_status").await?;
            call(
                world,
                "cron.scheduler_delivery:_record_delivery_verification",
                Args::new([job.clone(), list(vec![])]),
            )
            .await?;
            error = world
                .call(
                    &enqueue_worker_delivery,
                    "__call__",
                    Args::new([external_execution.clone(), job.clone(), content.clone()])
                        .with("for_failure", for_failure.clone())
                        .with(
                            "target_count",
                            call(world, "builtins:len", Args::new([targets.clone()])).await?,
                        ),
                )
                .await?;
            let delivery_status = world
                .call(
                    &get_status,
                    "__call__",
                    Args::new([external_execution.clone()]),
                )
                .await?;
            if world.is_true(&delivery_status).await?
                && (equal(
                    world,
                    &item(world, &delivery_status, &text("status")).await?,
                    &text("suppressed"),
                )
                .await?)
            {
                put_item(
                    world,
                    &job,
                    &text("_notification_all_targets_suppressed"),
                    Val::Bool(true),
                )
                .await?;
            }
            let get_job = world.look_up("cron.jobs:get_job").await?;
            let refreshed = {
                let first_1 = world
                    .call(
                        &get_job,
                        "__call__",
                        Args::new([item(world, &job, &text("id")).await?]),
                    )
                    .await?;
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    NewDict::default().done()
                }
            };
            put_item(
                world,
                &job,
                &text("last_delivery_queued"),
                world
                    .call(&refreshed, "get", Args::new([text("last_delivery_queued")]))
                    .await?,
            )
            .await?;
            return Ok(error.clone());
        }
        let load_gateway_config = world.look_up("gateway.config:load_gateway_config").await?;
        let mut user_cfg = Val::None;
        let scope_7 = call(
            world,
            "contextlib:suppress",
            Args::new([world.name("builtins:Exception")?]),
        )
        .await?;
        enter(world, &scope_7).await?;
        let done_8 = block(async {
            user_cfg = world
                .call(
                    &world.look_up("cron.scheduler_delivery:_sched").await?,
                    "load_config",
                    Args::default(),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        match leave(world, &scope_7, done_8).await? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let wrap_response = call(
            world,
            "cron.scheduler_delivery:_should_wrap_cron_response",
            Args::new([job.clone(), user_cfg.clone()]),
        )
        .await?;
        let notify_delivery = call(
            world,
            "cron.scheduler_delivery:_cron_delivery_notify_enabled",
            Args::new([user_cfg.clone()]),
        )
        .await?;
        let unverified_targets = list(vec![]);
        let mut delivery_content = Val::None;
        if world.is_true(&wrap_response).await? {
            let task_name = world
                .call(
                    &job,
                    "get",
                    Args::new([text("name"), item(world, &job, &text("id")).await?]),
                )
                .await?;
            delivery_content = {
                let mut shown_9 = String::new();
                shown_9.push_str("Cronjob Response: ");
                shown_9 += &shown(world, &task_name, ' ', "").await?;
                shown_9.push_str("\n(job_id: ");
                shown_9 += &shown(
                    world,
                    &world
                        .call(&job, "get", Args::new([text("id"), text("")]))
                        .await?,
                    ' ',
                    "",
                )
                .await?;
                shown_9.push_str(")\n-------------\n\n");
                shown_9 += &shown(world, &content, ' ', "").await?;
                shown_9.push_str(
                    "\n\nTo stop or manage this job, send me a new message (e.g. \"stop reminder ",
                );
                shown_9 += &shown(world, &task_name, ' ', "").await?;
                shown_9.push_str("\").");
                Val::from(shown_9)
            };
        } else {
            delivery_content = content.clone();
        }
        let baseplatformadapter = world
            .look_up("gateway.platforms.base:BasePlatformAdapter")
            .await?;
        let apply_media_policy_env = world
            .look_up("gateway.media_policy:apply_media_policy_env")
            .await?;
        world
            .call(
                &apply_media_policy_env,
                "__call__",
                Args::new([user_cfg.clone()]),
            )
            .await?;
        let [part_10, part_11] = unpack(
            world,
            &world
                .call(
                    &baseplatformadapter,
                    "extract_media",
                    Args::new([delivery_content.clone()]),
                )
                .await?,
        )
        .await?;
        let mut media_files = part_10;
        let mut cleaned_delivery_content = part_11;
        cleaned_delivery_content = call(
            world,
            "cron.scheduler_delivery:_redact_cron_payload",
            Args::new([cleaned_delivery_content.clone(), text("delivery content")]),
        )
        .await?;
        let requested_media = call(world, "builtins:len", Args::new([media_files.clone()])).await?;
        media_files = world
            .call(
                &baseplatformadapter,
                "filter_media_delivery_paths",
                Args::new([media_files.clone()]),
            )
            .await?;
        let policy_dropped = op(
            world,
            Op::Sub,
            &requested_media,
            &call(world, "builtins:len", Args::new([media_files.clone()])).await?,
        )
        .await?;
        let policy_drop_errors = if ordered(
            world,
            &policy_dropped,
            &Val::Int(0),
            std::cmp::Ordering::is_gt,
        )
        .await?
        {
            list(vec![{
                let mut shown_12 = String::new();
                shown_12 += &shown(world, &policy_dropped, ' ', "").await?;
                shown_12.push_str(" media attachment(s) dropped by media path policy (missing file, denied prefix, or strict-mode miss); see gateway.strict / media_delivery_allow_dirs in config.yaml");
                Val::from(shown_12)
            }])
        } else {
            list(vec![])
        };
        let mut mirror_enabled = Val::None;
        let mut done_13 = block(async {
            mirror_enabled = call(
                world,
                "cron.scheduler_delivery:_cron_mirror_delivery_enabled",
                Args::new([job.clone(), user_cfg.clone()]),
            )
            .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_14) = &done_13 {
            let error_14 = error_14.clone();
            if takes(world, &error_14, &world.name("builtins:Exception")?).await? {
                done_13 = block(async {
                    mirror_enabled = Val::Bool(false);
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        match done_13? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let [part_15, part_16] = unpack(
            world,
            &world
                .call(
                    &baseplatformadapter,
                    "extract_media",
                    Args::new([content.clone()]),
                )
                .await?,
        )
        .await?;
        let _unused = part_15;
        let mut mirror_text = part_16;
        mirror_text = call(
            world,
            "cron.scheduler_delivery:_redact_cron_payload",
            Args::new([
                world
                    .call(
                        &{
                            let first_17 = mirror_text.clone();
                            if world.is_true(&first_17).await? {
                                first_17
                            } else {
                                text("")
                            }
                        },
                        "strip",
                        Args::default(),
                    )
                    .await?,
                text("mirror payload"),
            ]),
        )
        .await?;
        let mut config = Val::None;
        let mut done_18 = block(async {
            config = world
                .call(&load_gateway_config, "__call__", Args::default())
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_19) = &done_18 {
            let error_19 = error_19.clone();
            if takes(world, &error_19, &world.name("builtins:Exception")?).await? {
                let e = Val::from(error_19.clone());
                done_18 = block(async {
                    let msg = {
                        let mut shown_20 = String::new();
                        shown_20.push_str("failed to load gateway config: ");
                        shown_20 += &shown(world, &e, ' ', "").await?;
                        Val::from(shown_20)
                    };
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:logger").await?,
                            "error",
                            Args::new([
                                text("Job '%s': %s"),
                                item(world, &job, &text("id")).await?,
                                msg.clone(),
                            ]),
                        )
                        .await?;
                    return Ok(Flow::Return(msg.clone()));
                })
                .await;
            }
        }
        match done_18? {
            Flow::Next => {}
            Flow::Return(value) => return Ok(value),
            Flow::Break | Flow::Continue => {}
        }
        let mut each_21 = Each::of(world, &skipped).await?;
        while let Some(thing_22) = each_21.next(world).await? {
            error = thing_22;
            world
                .call(
                    &world.look_up("cron.scheduler_delivery:logger").await?,
                    "warning",
                    Args::new([
                        text("Job '%s': %s"),
                        item(world, &job, &text("id")).await?,
                        error.clone(),
                    ]),
                )
                .await?;
        }
        let delivery_errors = call(world, "builtins:list", Args::new([skipped.clone()])).await?;
        let mut reached = Val::Int(0);
        let mut suppressed_targets = Val::Int(0);
        let mut bot_chat_error = Val::None;
        let mut receipt = Val::None;
        let mut receipt_target = Val::None;
        let mut store_error = Val::None;
        let mut deliver_to_local_chat = Val::None;
        let mut get_hermes_home = Val::None;
        let mut local_error = Val::None;
        let mut each_23 = Each::of(world, &targets).await?;
        while let Some(thing_24) = each_23.next(world).await? {
            let target = thing_24;
            let warning_notifications_enabled = world
                .look_up("gateway.warning_notifications:warning_notifications_enabled")
                .await?;
            if world.is_true(&for_failure).await?
                && (!equal(
                    world,
                    &item(world, &target, &text("platform")).await?,
                    &world
                        .look_up("cron.scheduler_delivery:BOT_CHAT_PLATFORM")
                        .await?,
                )
                .await?)
                && !(world
                    .is_true(
                        &world
                            .call(
                                &warning_notifications_enabled,
                                "__call__",
                                Args::new([
                                    item(world, &target, &text("platform")).await?,
                                    user_cfg.clone(),
                                ]),
                            )
                            .await?,
                    )
                    .await?)
            {
                suppressed_targets =
                    change(world, Op::Add, &suppressed_targets, &Val::Int(1)).await?;
                continue;
            }
            if equal(
                world,
                &item(world, &target, &text("platform")).await?,
                &world
                    .look_up("cron.scheduler_delivery:BOT_CHAT_PLATFORM")
                    .await?,
            )
            .await?
            {
                bot_chat_error = call(
                    world,
                    "cron.scheduler_delivery:_deliver_to_bot_chat",
                    Args::new([
                        job.clone(),
                        content.clone(),
                        item(world, &target, &text("chat_id")).await?,
                    ])
                    .with("for_failure", for_failure.clone()),
                )
                .await?;
                suppressed_targets = change(
                    world,
                    Op::Add,
                    &suppressed_targets,
                    &world
                        .call(
                            &job,
                            "pop",
                            Args::new([
                                text("_notification_all_targets_suppressed"),
                                Val::Bool(false),
                            ]),
                        )
                        .await?,
                )
                .await?;
                receipt = Val::None;
                if world.is_true(&bot_chat_error).await? {
                    receipt_target = {
                        let mut shown_25 = String::new();
                        shown_25.push_str("bot-chat:");
                        shown_25 += &shown(
                            world,
                            &{
                                let first_26 = item(world, &target, &text("chat_id")).await?;
                                if world.is_true(&first_26).await? {
                                    first_26
                                } else {
                                    text("(own)")
                                }
                            },
                            ' ',
                            "",
                        )
                        .await?;
                        Val::from(shown_25)
                    };
                    receipt = world
                        .call(
                            &world
                                .call(
                                    &job,
                                    "get",
                                    Args::new([
                                        text("_bot_chat_delivery_receipts"),
                                        NewDict::default().done(),
                                    ]),
                                )
                                .await?,
                            "get",
                            Args::new([receipt_target.clone()]),
                        )
                        .await?;
                    if !world.is_true(&receipt).await?
                        || (!contains(
                            world,
                            &Val::tuple([text("queued"), text("claimed")]),
                            &item(world, &receipt, &text("status")).await?,
                        )
                        .await?)
                    {
                        world
                            .call(
                                &delivery_errors,
                                "append",
                                Args::new([bot_chat_error.clone()]),
                            )
                            .await?;
                    }
                    if world.is_true(&receipt).await?
                        && (equal(
                            world,
                            &item(world, &receipt, &text("status")).await?,
                            &text("ambiguous"),
                        )
                        .await?)
                    {
                        world
                            .call(
                                &unverified_targets,
                                "append",
                                Args::new([bot_chat_error.clone()]),
                            )
                            .await?;
                    }
                }
                reached = change(world, Op::Add, &reached, &{
                    let first_28 = Val::Bool(!world.is_true(&bot_chat_error).await?);
                    if world.is_true(&first_28).await? {
                        first_28
                    } else {
                        call(
                            world,
                            "builtins:bool",
                            Args::new([{
                                let first_27 = receipt.clone();
                                if world.is_true(&first_27).await? {
                                    Val::Bool(
                                        contains(
                                            world,
                                            &Val::tuple([
                                                text("queued"),
                                                text("claimed"),
                                                text("ambiguous"),
                                            ]),
                                            &item(world, &receipt, &text("status")).await?,
                                        )
                                        .await?,
                                    )
                                } else {
                                    first_27
                                }
                            }]),
                        )
                        .await?
                    }
                })
                .await?;
                continue;
            }
            if contains(
                world,
                &Val::tuple([
                    world
                        .look_up("cron.scheduler_delivery:ROOM_PLATFORM")
                        .await?,
                    world
                        .get(
                            &world.look_up("cron.scheduler_delivery:_inbox").await?,
                            "INBOX_PLATFORM",
                        )
                        .await?,
                ]),
                &item(world, &target, &text("platform")).await?,
            )
            .await?
            {
                store_error = if equal(
                    world,
                    &item(world, &target, &text("platform")).await?,
                    &world
                        .look_up("cron.scheduler_delivery:ROOM_PLATFORM")
                        .await?,
                )
                .await?
                {
                    call(
                        world,
                        "cron.scheduler_delivery:deliver_to_room",
                        Args::new([
                            job.clone(),
                            content.clone(),
                            item(world, &target, &text("chat_id")).await?,
                        ])
                        .with("for_failure", for_failure.clone()),
                    )
                    .await?
                } else {
                    world
                        .call(
                            &world.look_up("cron.scheduler_delivery:_inbox").await?,
                            "file_run",
                            Args::new([job.clone(), mirror_text.clone()]),
                        )
                        .await?
                };
                world
                    .call(
                        &delivery_errors,
                        "extend",
                        Args::new([if world.is_true(&store_error).await? {
                            list(vec![store_error.clone()])
                        } else {
                            list(vec![])
                        }]),
                    )
                    .await?;
                reached = change(
                    world,
                    Op::Add,
                    &reached,
                    &Val::Bool(!world.is_true(&store_error).await?),
                )
                .await?;
                continue;
            }
            if equal(
                world,
                &item(world, &target, &text("platform")).await?,
                &text("local"),
            )
            .await?
            {
                deliver_to_local_chat = world
                    .look_up("gateway.session_cron:deliver_to_local_chat")
                    .await?;
                get_hermes_home = world.look_up("hermes_constants:get_hermes_home").await?;
                local_error = world
                    .call(
                        &deliver_to_local_chat,
                        "__call__",
                        Args::new([
                            world
                                .call(&get_hermes_home, "__call__", Args::default())
                                .await?,
                            item(world, &target, &text("chat_id")).await?,
                            cleaned_delivery_content.clone(),
                        ])
                        .with("diagnostic", for_failure.clone()),
                    )
                    .await?;
                world
                    .call(
                        &delivery_errors,
                        "extend",
                        Args::new([if world.is_true(&local_error).await? {
                            list(vec![local_error.clone()])
                        } else {
                            list(vec![])
                        }]),
                    )
                    .await?;
                reached = change(
                    world,
                    Op::Add,
                    &reached,
                    &Val::Bool(!world.is_true(&local_error).await?),
                )
                .await?;
                continue;
            }
            let t = call(
                world,
                "cron.scheduler_delivery:_prepare_target_delivery",
                Args::new([job.clone(), target.clone()])
                    .with("adapters", adapters.clone())
                    .with("loop", loop_.clone())
                    .with("config", config.clone())
                    .with("notify_delivery", notify_delivery.clone())
                    .with("mirror_enabled", mirror_enabled.clone())
                    .with("mirror_text", mirror_text.clone())
                    .with("delivery_errors", delivery_errors.clone()),
            )
            .await?;
            if t.is_none() {
                continue;
            }
            world
                .set(
                    &t,
                    "force_document",
                    Val::Bool(contains(world, &content, &text("[[as_document]]")).await?),
                )
                .await?;
            world
                .set(
                    &t,
                    "run_session_id",
                    if world.is_true(&for_failure).await? {
                        Val::None
                    } else {
                        world
                            .call(&job, "get", Args::new([text("_run_session_id")]))
                            .await?
                    },
                )
                .await?;
            let target_errors = list(vec![]);
            let delivered = {
                let first_29 = world.get(&t, "live_adapter_ready").await?;
                if world.is_true(&first_29).await? {
                    call(
                        world,
                        "cron.scheduler_delivery:_deliver_via_live_adapter",
                        Args::new([
                            t.clone(),
                            cleaned_delivery_content.clone(),
                            media_files.clone(),
                        ])
                        .with("target_errors", target_errors.clone())
                        .with("delivery_errors", delivery_errors.clone())
                        .with("unverified_targets", unverified_targets.clone()),
                    )
                    .await?
                } else {
                    first_29
                }
            };
            reached = change(
                world,
                Op::Add,
                &reached,
                &call(
                    world,
                    "builtins:bool",
                    Args::new([{
                        let first_30 = delivered.clone();
                        if world.is_true(&first_30).await? {
                            first_30
                        } else {
                            call(
                                world,
                                "cron.scheduler_delivery:_deliver_standalone",
                                Args::new([
                                    t.clone(),
                                    cleaned_delivery_content.clone(),
                                    media_files.clone(),
                                    target_errors.clone(),
                                    delivery_errors.clone(),
                                ]),
                            )
                            .await?
                        }
                    }]),
                )
                .await?,
            )
            .await?;
        }
        if equal(
            world,
            &suppressed_targets,
            &call(world, "builtins:len", Args::new([targets.clone()])).await?,
        )
        .await?
        {
            put_item(
                world,
                &job,
                &text("_notification_all_targets_suppressed"),
                Val::Bool(true),
            )
            .await?;
        } else {
            world
                .call(
                    &delivery_errors,
                    "extend",
                    Args::new([policy_drop_errors.clone()]),
                )
                .await?;
        }
        put_item(world, &job, &text("_delivery_reached_none"), {
            let first_31 =
                call(world, "builtins:bool", Args::new([delivery_errors.clone()])).await?;
            if world.is_true(&first_31).await? {
                Val::Bool(!world.is_true(&reached).await?)
            } else {
                first_31
            }
        })
        .await?;
        call(
            world,
            "cron.scheduler_delivery:_record_delivery_verification",
            Args::new([job.clone(), unverified_targets.clone()]),
        )
        .await?;
        Ok(if world.is_true(&delivery_errors).await? {
            world
                .call(&text("; "), "join", Args::new([delivery_errors.clone()]))
                .await?
        } else {
            Val::None
        })
    })
}

pub(super) static NAMES: Names = &[
    code!(
        "cron.scheduler_delivery:_resolve_cron_surface_mode",
        resolve_cron_surface_mode
    ),
    code!(
        "cron.scheduler_delivery:_fresh_thread_overrides_origin_topic",
        fresh_thread_overrides_origin_topic
    ),
    code!(
        "cron.scheduler_delivery:_origin_thread_is",
        origin_thread_is
    ),
    code!("cron.scheduler_delivery:_resolve_origin", resolve_origin),
    code!(
        "cron.scheduler_delivery:_cron_mirror_delivery_enabled",
        cron_mirror_delivery_enabled
    ),
    code!(
        "cron.scheduler_delivery:_target_matches_origin",
        target_matches_origin
    ),
    code!(
        "cron.scheduler_delivery:_target_mirror_eligible",
        target_mirror_eligible
    ),
    code!(
        "cron.scheduler_delivery:_inchannel_seed_allowed",
        inchannel_seed_allowed
    ),
    code!(
        "cron.scheduler_delivery:_redact_cron_payload",
        redact_cron_payload
    ),
    code!(
        "cron.scheduler_delivery:_cron_display_name",
        cron_display_name
    ),
    code!(
        "cron.scheduler_delivery:_cron_mirror_message",
        cron_mirror_message
    ),
    code!(
        "cron.scheduler_delivery:_maybe_mirror_cron_delivery",
        maybe_mirror_cron_delivery
    ),
    code!(
        "cron.scheduler_delivery:_open_continuable_cron_thread",
        open_continuable_cron_thread
    ),
    code!(
        "cron.scheduler_delivery:_seed_cron_session",
        seed_cron_session
    ),
    code!(
        "cron.scheduler_delivery:_seed_cron_thread_session",
        seed_cron_thread_session
    ),
    code!(
        "cron.scheduler_delivery:_seed_cron_channel_session",
        seed_cron_channel_session
    ),
    code!("cron.scheduler_delivery:_registry_entry", registry_entry),
    code!(
        "cron.scheduler_delivery:_plugin_cron_env_var",
        plugin_cron_env_var
    ),
    code!(
        "cron.scheduler_delivery:_is_known_delivery_platform",
        is_known_delivery_platform
    ),
    code!(
        "cron.scheduler_delivery:resolve_cron_destination",
        resolve_cron_destination
    ),
    code!(
        "cron.scheduler_delivery:_resolve_home_env_var",
        resolve_home_env_var
    ),
    code!(
        "cron.scheduler_delivery:_get_config_home_channel",
        get_config_home_channel
    ),
    code!("cron.scheduler_delivery:_home_env_lookup", home_env_lookup),
    code!(
        "cron.scheduler_delivery:_env_home_target_chat_id",
        env_home_target_chat_id
    ),
    code!(
        "cron.scheduler_delivery:_get_home_target_chat_id",
        get_home_target_chat_id
    ),
    code!(
        "cron.scheduler_delivery:_get_home_target_thread_id",
        get_home_target_thread_id
    ),
    code!(
        "cron.scheduler_delivery:_home_target_order",
        home_target_order
    ),
    code!(
        "cron.scheduler_delivery:_iter_home_target_platforms",
        iter_home_target_platforms
    ),
    code!(
        "cron.scheduler_delivery:_relay_fronted_delivery_platforms",
        relay_fronted_delivery_platforms
    ),
    code!(
        "cron.scheduler_delivery:_origin_thread_is_stale",
        origin_thread_is_stale
    ),
    code!(
        "cron.scheduler_delivery:_origin_delivery_thread",
        origin_delivery_thread
    ),
    code!("cron.scheduler_delivery:_home_target", home_target),
    code!(
        "cron.scheduler_delivery:_resolve_single_delivery_target",
        resolve_single_delivery_target
    ),
    code!(
        "cron.scheduler_delivery:_get_standalone_send_timeout",
        get_standalone_send_timeout
    ),
    code!("cron.scheduler_delivery:bot_chat_message", bot_chat_message),
    code!(
        "cron.scheduler_delivery:_deliver_to_bot_chat",
        deliver_to_bot_chat
    ),
    code!(
        "cron.scheduler_delivery:_normalize_deliver_value",
        normalize_deliver_value
    ),
    code!(
        "cron.scheduler_delivery:parse_bot_chat_deliver_token",
        parse_bot_chat_deliver_token
    ),
    code!(
        "cron.scheduler_delivery:_resolve_bot_chat_target",
        resolve_bot_chat_target
    ),
    code!(
        "cron.scheduler_delivery:_expand_routing_tokens",
        expand_routing_tokens
    ),
    code!(
        "cron.scheduler_delivery:_delivery_lane_value",
        delivery_lane_value
    ),
    code!(
        "cron.scheduler_delivery:_snapshot_delivery_job",
        snapshot_delivery_job
    ),
    code!(
        "cron.scheduler_delivery:_resolve_delivery_targets",
        resolve_delivery_targets
    ),
    code!(
        "cron.scheduler_delivery:_origin_unresolved",
        origin_unresolved
    ),
    code!("cron.scheduler_delivery:_result_field", result_field),
    code!(
        "cron.scheduler_delivery:_confirm_adapter_delivery",
        confirm_adapter_delivery
    ),
    code!(
        "cron.scheduler_delivery:_is_channel_dm_topic",
        is_channel_dm_topic
    ),
    code!(
        "cron.scheduler_delivery:_cron_delivery_notify_enabled",
        cron_delivery_notify_enabled
    ),
    code!(
        "cron.scheduler_delivery:_record_delivery_verification",
        record_delivery_verification
    ),
    code!(
        "cron.scheduler_delivery:_TargetDelivery.is_relay",
        target_delivery_is_relay
    ),
    code!(
        "cron.scheduler_delivery:_TargetDelivery.where",
        target_delivery_where
    ),
    code!(
        "cron.scheduler_delivery:_note_target_error",
        note_target_error
    ),
    code!(
        "cron.scheduler_delivery:_warn_live_lane_failure",
        warn_live_lane_failure
    ),
    code!(
        "cron.scheduler_delivery:_resolve_target_transport",
        resolve_target_transport
    ),
    code!(
        "cron.scheduler_delivery:_inchannel_surface_supported",
        inchannel_surface_supported
    ),
    code!("cron.scheduler_delivery:_named_dm_topic", named_dm_topic),
    code!(
        "cron.scheduler_delivery:_live_route_metadata",
        live_route_metadata
    ),
    code!("cron.scheduler_delivery:_live_send_text", live_send_text),
    code!(
        "cron.scheduler_delivery:_resolve_named_dm_topic",
        resolve_named_dm_topic
    ),
    code!("cron.scheduler_delivery:_live_send_media", live_send_media),
    code!(
        "cron.scheduler_delivery:_seed_live_delivery_sessions",
        seed_live_delivery_sessions
    ),
    code!(
        "cron.scheduler_delivery:_deliver_via_live_adapter",
        deliver_via_live_adapter
    ),
    code!(
        "cron.scheduler_delivery:_deliver_standalone",
        deliver_standalone
    ),
    code!(
        "cron.scheduler_delivery:_prepare_target_delivery",
        prepare_target_delivery
    ),
    code!(
        "cron.scheduler_delivery:_unresolved_delivery_outcome",
        unresolved_delivery_outcome
    ),
    code!(
        "cron.scheduler_delivery:_should_wrap_cron_response",
        should_wrap_cron_response
    ),
    code!("cron.scheduler_delivery:_deliver_result", deliver_result),
];
