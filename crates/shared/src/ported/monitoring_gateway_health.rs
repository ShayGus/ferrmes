//! `agent.monitoring.gateway_health` of Hermes, written by `test-kit/port.py`.

use ferrmes_stdlib::{code, code::*};

/// `agent.monitoring.gateway_health:source_logger_for_export`
fn source_logger_for_export(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = call(
            world,
            "builtins:str",
            Args::new([{
                let first_1 = name.clone();
                if world.is_true(&first_1).await? {
                    first_1
                } else {
                    text("")
                }
            }]),
        )
        .await?;
        Ok(
            if (ordered(
                world,
                &call(world, "builtins:len", Args::new([value.clone()])).await?,
                &Val::Int(128),
                std::cmp::Ordering::is_le,
            )
            .await?)
                && world
                    .is_true(
                        &world
                            .call(
                                &world
                                    .look_up("agent.monitoring.gateway_health:_SOURCE_LOGGER_RE")
                                    .await?,
                                "fullmatch",
                                Args::new([value.clone()]),
                            )
                            .await?,
                    )
                    .await?
            {
                value.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.monitoring.gateway_health:_contains_any`
fn contains_any(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let needles = locals.shared("needles");
        Ok(world.closure(
            "agent.monitoring.gateway_health:_contains_any.<locals>.<lambda>",
            &[],
            contains_any_lambda,
            vec![Param {
                name: "text",
                kind: "",
                default: None,
            }],
            &[("needles", &needles)],
        ))
    })
}

/// `agent.monitoring.gateway_health:_contains_any.<locals>.<lambda>`
fn contains_any_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let text_ = locals.take("text");
        let needles = locals.shared("needles");
        Ok(Val::Bool({
            let mut found_1 = false;
            let mut each_3 = Each::of(world, &needles.get()).await?;
            'search_2: while let Some(thing_4) = each_3.next(world).await? {
                let needle = thing_4;
                if contains(world, &text_, &needle).await? {
                    found_1 = true;
                    break 'search_2;
                }
            }
            found_1
        }))
    })
}

/// `agent.monitoring.gateway_health:<lambda>:58`
fn lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let s = locals.take("s");
        Ok(Val::Bool(
            (contains(world, &s, &text("rate")).await?)
                && (contains(world, &s, &text("limit")).await?),
        ))
    })
}

/// `agent.monitoring.gateway_health:classify_gateway_error`
fn classify_gateway_error(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let s = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = raw.clone();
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
            .await?;
        Ok({
            let mut found_2 = None;
            let mut each_4 = Each::of(
                world,
                &world
                    .look_up("agent.monitoring.gateway_health:_GATEWAY_ERROR_RULES")
                    .await?,
            )
            .await?;
            'search_3: while let Some(thing_5) = each_4.next(world).await? {
                let [part_6, part_7] = unpack(world, &thing_5).await?;
                let match_ = part_6;
                let label = part_7;
                if !(world
                    .is_true(
                        &world
                            .call(&match_, "__call__", Args::new([s.clone()]))
                            .await?,
                    )
                    .await?)
                {
                    continue;
                }
                found_2 = Some(label.clone());
                break 'search_3;
            }
            match found_2 {
                Some(found_2) => found_2,
                None => text("unknown"),
            }
        })
    })
}

/// `agent.monitoring.gateway_health:classify_exit_reason`
fn classify_exit_reason(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let state = locals.take("state");
        let restart_requested = locals.take("restart_requested");
        if world.is_true(&restart_requested).await? {
            return Ok(text("restart_requested"));
        }
        let state_name = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = state.clone();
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
            .await?;
        if raw.is_none() && (!equal(world, &state_name, &text("startup_failed")).await?) {
            return Ok(Val::None);
        }
        let classified = call(
            world,
            "agent.monitoring.gateway_health:classify_gateway_error",
            Args::new([raw.clone()]),
        )
        .await?;
        if equal(world, &state_name, &text("startup_failed")).await? {
            return Ok(if !equal(world, &classified, &text("unknown")).await? {
                classified.clone()
            } else {
                text("startup_failed")
            });
        }
        let text_ = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = raw.clone();
                        if world.is_true(&first_2).await? {
                            first_2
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
        if (contains(world, &text_, &text("signal")).await?)
            || (contains(world, &text_, &text("sigterm")).await?)
            || (contains(world, &text_, &text("sigint")).await?)
        {
            return Ok(text("signal"));
        }
        if (equal(world, &state_name, &text("stopped")).await?) && {
            let mut found_3 = false;
            let mut each_5 = Each::of(world, &Val::tuple([text("shutdown"), text("stop")])).await?;
            'search_4: while let Some(thing_6) = each_5.next(world).await? {
                let word = thing_6;
                if contains(world, &text_, &word).await? {
                    found_3 = true;
                    break 'search_4;
                }
            }
            found_3
        } {
            return Ok(text("planned_stop"));
        }
        Ok(classified.clone())
    })
}

/// `agent.monitoring.gateway_health:_bounded_state`
fn bounded_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let allowed = locals.take("allowed");
        let state = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = raw.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("unknown")
                        }
                    }]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        Ok(if contains(world, &allowed, &state).await? {
            state.clone()
        } else {
            text("unknown")
        })
    })
}

/// `agent.monitoring.gateway_health:_optional_state`
fn optional_state(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let allowed = locals.take("allowed");
        Ok(if raw.is_none() {
            Val::None
        } else {
            call(
                world,
                "agent.monitoring.gateway_health:_bounded_state",
                Args::new([raw.clone()]).with("allowed", allowed.clone()),
            )
            .await?
        })
    })
}

/// `agent.monitoring.gateway_health:_safe_metric_value`
fn safe_metric_value(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let limit = locals.take("limit");
        call(
            world,
            "agent.monitoring.gateway_health:redact_bounded",
            Args::new([raw.clone()])
                .with("limit", limit.clone())
                .with("empty", text("unknown"))
                .with("unavailable", text("unknown")),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health:_safe_instance_id`
fn safe_instance_id(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let value = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_1 = raw.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            text("unknown")
                        }
                    }]),
                )
                .await?,
                "encode",
                Args::new([text("utf-8")]).with("errors", text("replace")),
            )
            .await?;
        Ok({
            let mut shown_2 = String::new();
            shown_2.push_str("sha256:");
            shown_2 += &shown(
                world,
                &item(
                    world,
                    &world
                        .call(
                            &call(world, "hashlib:sha256", Args::new([value.clone()])).await?,
                            "hexdigest",
                            Args::default(),
                        )
                        .await?,
                    &slice(world, Val::None, Val::Int(24), Val::None).await?,
                )
                .await?,
                ' ',
                "",
            )
            .await?;
            Val::from(shown_2)
        })
    })
}

/// `agent.monitoring.gateway_health:subsystem_for_logger`
fn subsystem_for_logger(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let logger_name = locals.take("logger_name");
        let parts = world
            .call(&logger_name, "split", Args::new([text(".")]))
            .await?;
        if equal(
            world,
            &item(
                world,
                &parts,
                &slice(world, Val::None, Val::Int(2), Val::None).await?,
            )
            .await?,
            &list(vec![text("gateway"), text("relay")]),
        )
        .await?
        {
            return Ok(text("platform.relay"));
        }
        if (equal(
            world,
            &item(
                world,
                &parts,
                &slice(world, Val::None, Val::Int(2), Val::None).await?,
            )
            .await?,
            &list(vec![text("gateway"), text("platforms")]),
        )
        .await?)
            && (ordered(
                world,
                &call(world, "builtins:len", Args::new([parts.clone()])).await?,
                &Val::Int(3),
                std::cmp::Ordering::is_ge,
            )
            .await?)
            && world
                .is_true(&item(world, &parts, &Val::Int(2)).await?)
                .await?
        {
            return Ok({
                let mut shown_1 = String::new();
                shown_1.push_str("platform.");
                shown_1 +=
                    &shown(world, &item(world, &parts, &Val::Int(2)).await?, ' ', "").await?;
                Val::from(shown_1)
            });
        }
        Ok(
            if world
                .is_true(
                    &world
                        .call(
                            &logger_name,
                            "startswith",
                            Args::new([text("gateway.platforms")]),
                        )
                        .await?,
                )
                .await?
            {
                text("platform")
            } else {
                text("gateway")
            },
        )
    })
}

/// `agent.monitoring.gateway_health:platform_for_subsystem`
fn platform_for_subsystem(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let subsystem = locals.take("subsystem");
        Ok(
            if world
                .is_true(
                    &world
                        .call(&subsystem, "startswith", Args::new([text("platform.")]))
                        .await?,
                )
                .await?
            {
                {
                    let first_1 = item(
                        world,
                        &world
                            .call(&subsystem, "split", Args::new([text("."), Val::Int(1)]))
                            .await?,
                        &Val::Int(1),
                    )
                    .await?;
                    if world.is_true(&first_1).await? {
                        first_1
                    } else {
                        Val::None
                    }
                }
            } else {
                Val::None
            },
        )
    })
}

/// `agent.monitoring.gateway_health:_coerce_pid`
fn coerce_pid(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        let mut pid = Val::None;
        let mut done_1 = block(async {
            pid = call(world, "builtins:int", Args::new([raw.clone()])).await?;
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
                    return Ok(Flow::Return(Val::None));
                })
                .await;
            }
        }
        match done_1? {
            Flow::Return(value) => return Ok(value),
            Flow::Next | Flow::Break | Flow::Continue => {}
        }
        Ok(
            if ordered(world, &pid, &Val::Int(0), std::cmp::Ordering::is_gt).await? {
                pid.clone()
            } else {
                Val::None
            },
        )
    })
}

/// `agent.monitoring.gateway_health:_gateway_status`
fn gateway_status(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let fallback = locals.take("fallback");
        let kwargs = locals.take("kwargs");
        let mut done_1 = block(async {
            let status = world.look_up("gateway.status").await?;
            return Ok(Flow::Return(
                world
                    .call(
                        &call(
                            world,
                            "builtins:getattr",
                            Args::new([status.clone(), name.clone()]),
                        )
                        .await?,
                        "__call__",
                        Args::default().all_named(&kwargs, world).await?,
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
                        world.call(&fallback, "__call__", Args::default()).await?,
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

/// `agent.monitoring.gateway_health:_parse_active_agents`
fn parse_active_agents(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.shared("raw");
        let fallback = world.closure(
            "agent.monitoring.gateway_health:_parse_active_agents.<locals>.fallback",
            &[],
            parse_active_agents_fallback,
            vec![],
            &[("raw", &raw)],
        );
        call(
            world,
            "agent.monitoring.gateway_health:_gateway_status",
            Args::new([text("parse_active_agents"), fallback.clone()]).with("raw", raw.get()),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health:_parse_active_agents.<locals>.fallback`
fn parse_active_agents_fallback(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.shared("raw");
        let mut done_1 = block(async {
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:max",
                    Args::new([
                        Val::Int(0),
                        call(world, "builtins:int", Args::new([raw.get()])).await?,
                    ]),
                )
                .await?,
            ));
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
                    return Ok(Flow::Return(Val::Int(0)));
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

/// `agent.monitoring.gateway_health:_dict_or_empty`
fn dict_or_empty(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let raw = locals.take("raw");
        Ok(
            if world
                .is_instance(&raw, &world.name("builtins:dict")?)
                .await?
            {
                raw.clone()
            } else {
                NewDict::default().done()
            },
        )
    })
}

/// `agent.monitoring.gateway_health:_platforms_of`
fn platforms_of(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let runtime = locals.take("runtime");
        call(
            world,
            "agent.monitoring.gateway_health:_dict_or_empty",
            Args::new([world
                .call(
                    &{
                        let first_1 = runtime.clone();
                        if world.is_true(&first_1).await? {
                            first_1
                        } else {
                            NewDict::default().done()
                        }
                    },
                    "get",
                    Args::new([text("platforms")]),
                )
                .await?]),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health:build_gateway_health_snapshot`
fn build_gateway_health_snapshot(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut runtime = locals.take("runtime");
        let gateway_running = locals.take("gateway_running");
        let profile = locals.take("profile");
        let install_id = locals.take("install_id");
        let version = locals.take("version");
        let supervision_mode = locals.take("supervision_mode");
        runtime = {
            let first_1 = runtime.clone();
            if world.is_true(&first_1).await? {
                first_1
            } else {
                NewDict::default().done()
            }
        };
        let gateway_state = call(
            world,
            "agent.monitoring.gateway_health:_bounded_state",
            Args::new([world
                .call(&runtime, "get", Args::new([text("gateway_state")]))
                .await?])
            .with(
                "allowed",
                world
                    .look_up("agent.monitoring.gateway_health:_KNOWN_GATEWAY_STATES")
                    .await?,
            ),
        )
        .await?;
        let active_agents = Shared::of(
            call(
                world,
                "agent.monitoring.gateway_health:_parse_active_agents",
                Args::new([world
                    .call(
                        &runtime,
                        "get",
                        Args::new([text("active_agents"), Val::Int(0)]),
                    )
                    .await?]),
            )
            .await?,
        );
        let running = Shared::of({
            let first_2 = gateway_running.clone();
            if world.is_true(&first_2).await? {
                Val::Bool(equal(world, &gateway_state, &text("running")).await?)
            } else {
                first_2
            }
        });
        let busy = call(world, "agent.monitoring.gateway_health:_gateway_status", Args::new([text("derive_gateway_busy"), world.closure("agent.monitoring.gateway_health:build_gateway_health_snapshot.<locals>.<lambda>", &[], build_gateway_health_snapshot_lambda, vec![], &[("active_agents", &active_agents), ("running", &running)])]).with("gateway_running", gateway_running.clone()).with("gateway_state", gateway_state.clone()).with("active_agents", active_agents.get())).await?;
        let drainable = call(world, "agent.monitoring.gateway_health:_gateway_status", Args::new([text("derive_gateway_drainable"), world.closure("agent.monitoring.gateway_health:build_gateway_health_snapshot.<locals>.<lambda>", &[], build_gateway_health_snapshot_lambda_2, vec![], &[("running", &running)])]).with("gateway_running", gateway_running.clone()).with("gateway_state", gateway_state.clone())).await?;
        let platforms = call(
            world,
            "agent.monitoring.gateway_health:_platforms_of",
            Args::new([runtime.clone()]),
        )
        .await?;
        let mode = world
            .call(
                &call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_3 = supervision_mode.clone();
                        if world.is_true(&first_3).await? {
                            first_3
                        } else {
                            text("unknown")
                        }
                    }]),
                )
                .await?,
                "lower",
                Args::default(),
            )
            .await?;
        let base = Shared::of({
            let new_4 = NewDict::default();
            new_4.put(
                text("service.instance.id"),
                call(
                    world,
                    "agent.monitoring.gateway_health:_safe_instance_id",
                    Args::new([install_id.clone()]),
                )
                .await?,
            );
            new_4.put(
                text("service.version"),
                call(
                    world,
                    "agent.monitoring.gateway_health:_safe_metric_value",
                    Args::new([version.clone()]).with("limit", Val::Int(64)),
                )
                .await?,
            );
            new_4.put(
                text("hermes.supervision_mode"),
                if contains(
                    world,
                    &world
                        .look_up("agent.monitoring.gateway_health:_SUPERVISION_MODES")
                        .await?,
                    &mode,
                )
                .await?
                {
                    mode.clone()
                } else {
                    text("unknown")
                },
            );
            new_4.done()
        });
        let metric = world.closure(
            "agent.monitoring.gateway_health:build_gateway_health_snapshot.<locals>.metric",
            &[],
            build_gateway_health_snapshot_metric,
            vec![
                Param {
                    name: "name",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "value",
                    kind: "",
                    default: None,
                },
                Param {
                    name: "extra",
                    kind: "**",
                    default: None,
                },
            ],
            &[("base", &base)],
        );
        let metrics = list(vec![
            world
                .call(
                    &metric,
                    "__call__",
                    Args::new([
                        text("hermes.gateway.up"),
                        call(
                            world,
                            "builtins:int",
                            Args::new([call(
                                world,
                                "builtins:bool",
                                Args::new([gateway_running.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            world
                .call(
                    &metric,
                    "__call__",
                    Args::new([text("hermes.gateway.active_agents"), active_agents.get()]),
                )
                .await?,
            world
                .call(
                    &metric,
                    "__call__",
                    Args::new([
                        text("hermes.gateway.busy"),
                        call(
                            world,
                            "builtins:int",
                            Args::new([
                                call(world, "builtins:bool", Args::new([busy.clone()])).await?
                            ]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            world
                .call(
                    &metric,
                    "__call__",
                    Args::new([
                        text("hermes.gateway.drainable"),
                        call(
                            world,
                            "builtins:int",
                            Args::new([call(
                                world,
                                "builtins:bool",
                                Args::new([drainable.clone()]),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            world
                .call(
                    &metric,
                    "__call__",
                    Args::new([
                        text("hermes.gateway.restart_requested"),
                        call(
                            world,
                            "builtins:int",
                            Args::new([call(
                                world,
                                "builtins:bool",
                                Args::new([world
                                    .call(&runtime, "get", Args::new([text("restart_requested")]))
                                    .await?]),
                            )
                            .await?]),
                        )
                        .await?,
                    ]),
                )
                .await?,
            world
                .call(
                    &metric,
                    "__call__",
                    Args::new([text("hermes.gateway.state"), Val::Int(1)])
                        .all_named(
                            &{
                                let new_5 = NewDict::default();
                                new_5.put(text("hermes.gateway.state"), gateway_state.clone());
                                new_5.done()
                            },
                            world,
                        )
                        .await?,
                )
                .await?,
        ]);
        let mut fatal_count = Val::Int(0);
        let events = list(vec![]);
        let mut each_6 = Each::of(
            world,
            &world.call(&platforms, "items", Args::default()).await?,
        )
        .await?;
        while let Some(thing_7) = each_6.next(world).await? {
            let [part_8, part_9] = unpack(world, &thing_7).await?;
            let platform = part_8;
            let mut pdata = part_9;
            pdata = call(
                world,
                "agent.monitoring.gateway_health:_dict_or_empty",
                Args::new([pdata.clone()]),
            )
            .await?;
            let state = call(
                world,
                "agent.monitoring.gateway_health:_bounded_state",
                Args::new([world
                    .call(&pdata, "get", Args::new([text("state")]))
                    .await?])
                .with(
                    "allowed",
                    world
                        .look_up("agent.monitoring.gateway_health:_KNOWN_PLATFORM_STATES")
                        .await?,
                ),
            )
            .await?;
            let error_code = call(
                world,
                "agent.monitoring.gateway_health:classify_gateway_error",
                Args::new([{
                    let first_10 = world
                        .call(&pdata, "get", Args::new([text("error_code")]))
                        .await?;
                    if world.is_true(&first_10).await? {
                        first_10
                    } else {
                        world
                            .call(&pdata, "get", Args::new([text("error_message")]))
                            .await?
                    }
                }]),
            )
            .await?;
            let is_degraded = Val::Bool(
                contains(
                    world,
                    &world
                        .look_up("agent.monitoring.gateway_health:_FATAL_PLATFORM_STATES")
                        .await?,
                    &state,
                )
                .await?,
            );
            fatal_count = change(world, Op::Add, &fatal_count, &is_degraded).await?;
            let pattrs = {
                let new_11 = NewDict::default();
                new_11.put(
                    text("hermes.platform"),
                    call(world, "builtins:str", Args::new([platform.clone()])).await?,
                );
                new_11.put(text("hermes.platform.state"), state.clone());
                new_11.done()
            };
            world.call(&metrics, "append", Args::new([world.call(&metric, "__call__", Args::new([text("hermes.platform.up"), call(world, "builtins:int", Args::new([Val::Bool(contains(world, &world.look_up("agent.monitoring.gateway_health:_RUNNING_PLATFORM_STATES").await?, &state).await?)])).await?]).all_named(&pattrs, world).await?).await?])).await?;
            world
                .call(
                    &metrics,
                    "append",
                    Args::new([world
                        .call(
                            &metric,
                            "__call__",
                            Args::new([
                                text("hermes.platform.degraded"),
                                call(world, "builtins:int", Args::new([is_degraded.clone()]))
                                    .await?,
                            ])
                            .all_named(&pattrs, world)
                            .await?
                            .all_named(
                                &{
                                    let new_12 = NewDict::default();
                                    new_12.put(text("hermes.error_code"), error_code.clone());
                                    new_12.done()
                                },
                                world,
                            )
                            .await?,
                        )
                        .await?]),
                )
                .await?;
            if world.is_true(&is_degraded).await? {
                world
                    .call(
                        &events,
                        "append",
                        Args::new([call(
                            world,
                            "agent.monitoring.gateway_health:GatewayDiagnosticEvent",
                            Args::default()
                                .with("name", text("platform.fatal"))
                                .with("subsystem", {
                                    let mut shown_13 = String::new();
                                    shown_13.push_str("platform.");
                                    shown_13 += &shown(world, &platform, ' ', "").await?;
                                    Val::from(shown_13)
                                })
                                .with(
                                    "platform",
                                    call(world, "builtins:str", Args::new([platform.clone()]))
                                        .await?,
                                )
                                .with("error_code", error_code.clone())
                                .with("error_class", error_code.clone())
                                .with("profile", profile.clone())
                                .with("version", version.clone())
                                .with(
                                    "severity",
                                    if equal(world, &state, &text("fatal")).await? {
                                        text("error")
                                    } else {
                                        text("warning")
                                    },
                                ),
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        world
            .call(
                &events,
                "insert",
                Args::new([
                    Val::Int(0),
                    call(
                        world,
                        "agent.monitoring.gateway_health:GatewayHealthEvent",
                        Args::default()
                            .with("name", text("gateway.health_snapshot"))
                            .with("gateway_state", gateway_state.clone())
                            .with("active_agents", active_agents.get())
                            .with("gateway_busy", busy.clone())
                            .with("gateway_drainable", drainable.clone())
                            .with(
                                "platform_count",
                                call(world, "builtins:len", Args::new([platforms.clone()])).await?,
                            )
                            .with("fatal_platform_count", fatal_count.clone())
                            .with("profile", profile.clone())
                            .with("install_id", install_id.clone())
                            .with("version", version.clone())
                            .with("supervision_mode", supervision_mode.clone())
                            .with(
                                "pid",
                                call(
                                    world,
                                    "agent.monitoring.gateway_health:_coerce_pid",
                                    Args::new([world
                                        .call(&runtime, "get", Args::new([text("pid")]))
                                        .await?]),
                                )
                                .await?,
                            ),
                    )
                    .await?,
                ]),
            )
            .await?;
        call(
            world,
            "agent.monitoring.gateway_health:GatewayHealthSnapshot",
            Args::default()
                .with("metrics", metrics.clone())
                .with("events", events.clone()),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health:build_gateway_health_snapshot.<locals>.<lambda>`
fn build_gateway_health_snapshot_lambda(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let active_agents = locals.shared("active_agents");
        let running = locals.shared("running");
        Ok(call(
            world,
            "builtins:bool",
            Args::new([{
                let first_1 = running.get();
                if world.is_true(&first_1).await? {
                    Val::Bool(
                        ordered(
                            world,
                            &call(
                                world,
                                "agent.monitoring.gateway_health:_parse_active_agents",
                                Args::new([active_agents.get()]),
                            )
                            .await?,
                            &Val::Int(0),
                            std::cmp::Ordering::is_gt,
                        )
                        .await?,
                    )
                } else {
                    first_1
                }
            }]),
        )
        .await?)
    })
}

/// `agent.monitoring.gateway_health:build_gateway_health_snapshot.<locals>.<lambda>`
fn build_gateway_health_snapshot_lambda_2(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let running = locals.shared("running");
        Ok(call(world, "builtins:bool", Args::new([running.get()])).await?)
    })
}

/// `agent.monitoring.gateway_health:build_gateway_health_snapshot.<locals>.metric`
fn build_gateway_health_snapshot_metric(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let value = locals.take("value");
        let extra = locals.take("extra");
        let base = locals.shared("base");
        let attrs = call(world, "builtins:dict", Args::new([base.get()])).await?;
        let mut each_1 =
            Each::of(world, &world.call(&extra, "items", Args::default()).await?).await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let key = part_3;
            let val = part_4;
            if !val.is_none() {
                put_item(
                    world,
                    &attrs,
                    &key,
                    call(
                        world,
                        "agent.monitoring.gateway_health:_safe_metric_value",
                        Args::new([val.clone()]),
                    )
                    .await?,
                )
                .await?;
            }
        }
        call(
            world,
            "agent.monitoring.gateway_health:GatewayMetric",
            Args::default()
                .with("name", name.clone())
                .with("value", value.clone())
                .with("attributes", attrs.clone()),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health:_safe_profile`
fn safe_profile(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_active_profile_name = world
                .look_up("hermes_cli.profiles:get_active_profile_name")
                .await?;
            return Ok(Flow::Return(
                call(
                    world,
                    "builtins:str",
                    Args::new([{
                        let first_2 = world
                            .call(&get_active_profile_name, "__call__", Args::default())
                            .await?;
                        if world.is_true(&first_2).await? {
                            first_2
                        } else {
                            text("default")
                        }
                    }]),
                )
                .await?,
            ));
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("default")));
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

/// `agent.monitoring.gateway_health:_safe_version`
fn safe_version(locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let mut done_1 = block(async {
            let get_version_info = world
                .look_up("hermes_cli.version_info:get_version_info")
                .await?;
            return Ok(Flow::Return(
                world
                    .get(
                        &world
                            .call(&get_version_info, "__call__", Args::default())
                            .await?,
                        "base_version",
                    )
                    .await?,
            ));
        })
        .await;
        if let Err(error_2) = &done_1 {
            let error_2 = error_2.clone();
            if takes(world, &error_2, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    return Ok(Flow::Return(text("unknown")));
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

/// `agent.monitoring.gateway_health:_lifecycle_events`
fn lifecycle_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let previous = locals.take("previous");
        let current = locals.shared("current");
        let profile = locals.shared("profile");
        let version = locals.shared("version");
        let old_state = Shared::of(
            call(
                world,
                "agent.monitoring.gateway_health:_optional_state",
                Args::new([world
                    .call(
                        &{
                            let first_1 = previous.clone();
                            if world.is_true(&first_1).await? {
                                first_1
                            } else {
                                NewDict::default().done()
                            }
                        },
                        "get",
                        Args::new([text("gateway_state")]),
                    )
                    .await?])
                .with(
                    "allowed",
                    world
                        .look_up("agent.monitoring.gateway_health:_KNOWN_GATEWAY_STATES")
                        .await?,
                ),
            )
            .await?,
        );
        let new_state = Shared::of(
            call(
                world,
                "agent.monitoring.gateway_health:_optional_state",
                Args::new([world
                    .call(&current.get(), "get", Args::new([text("gateway_state")]))
                    .await?])
                .with(
                    "allowed",
                    world
                        .look_up("agent.monitoring.gateway_health:_KNOWN_GATEWAY_STATES")
                        .await?,
                ),
            )
            .await?,
        );
        if (equal(world, &old_state.get(), &new_state.get()).await?)
            || !world.is_true(&new_state.get()).await?
        {
            return Ok(list(vec![]));
        }
        let restart_requested = Shared::of(
            call(
                world,
                "builtins:bool",
                Args::new([world
                    .call(
                        &current.get(),
                        "get",
                        Args::new([text("restart_requested")]),
                    )
                    .await?]),
            )
            .await?,
        );
        let health = world.closure(
            "agent.monitoring.gateway_health:_lifecycle_events.<locals>.health",
            &[],
            lifecycle_events_health,
            vec![Param {
                name: "name",
                kind: "",
                default: None,
            }],
            &[
                ("current", &current),
                ("new_state", &new_state),
                ("old_state", &old_state),
                ("profile", &profile),
                ("restart_requested", &restart_requested),
                ("version", &version),
            ],
        );
        let out = list(vec![
            world
                .call(&health, "__call__", Args::new([text("gateway.lifecycle")]))
                .await?,
        ]);
        if equal(world, &new_state.get(), &text("startup_failed")).await? {
            let error_class = call(
                world,
                "agent.monitoring.gateway_health:classify_gateway_error",
                Args::new([{
                    let first_2 = world
                        .call(&current.get(), "get", Args::new([text("exit_reason")]))
                        .await?;
                    if world.is_true(&first_2).await? {
                        first_2
                    } else {
                        text("startup_failed")
                    }
                }]),
            )
            .await?;
            world
                .call(
                    &out,
                    "append",
                    Args::new([call(
                        world,
                        "agent.monitoring.gateway_health:GatewayDiagnosticEvent",
                        Args::default()
                            .with("name", text("gateway.startup_failed"))
                            .with("subsystem", text("gateway"))
                            .with("error_class", error_class.clone())
                            .with("error_code", error_class.clone())
                            .with("profile", profile.get())
                            .with("version", version.get())
                            .with("severity", text("error")),
                    )
                    .await?]),
                )
                .await?;
        }
        if equal(world, &new_state.get(), &text("stopped")).await? {
            world
                .call(
                    &out,
                    "append",
                    Args::new([world
                        .call(&health, "__call__", Args::new([text("gateway.exit")]))
                        .await?]),
                )
                .await?;
        }
        Ok(out.clone())
    })
}

/// `agent.monitoring.gateway_health:_lifecycle_events.<locals>.health`
fn lifecycle_events_health(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let name = locals.take("name");
        let current = locals.shared("current");
        let new_state = locals.shared("new_state");
        let old_state = locals.shared("old_state");
        let profile = locals.shared("profile");
        let restart_requested = locals.shared("restart_requested");
        let version = locals.shared("version");
        call(
            world,
            "agent.monitoring.gateway_health:GatewayHealthEvent",
            Args::default()
                .with("name", name.clone())
                .with("gateway_state", new_state.get())
                .with("old_state", old_state.get())
                .with("new_state", new_state.get())
                .with(
                    "exit_reason",
                    call(
                        world,
                        "agent.monitoring.gateway_health:classify_exit_reason",
                        Args::new([world
                            .call(&current.get(), "get", Args::new([text("exit_reason")]))
                            .await?])
                        .with("state", new_state.get())
                        .with("restart_requested", restart_requested.get()),
                    )
                    .await?,
                )
                .with("restart_requested", restart_requested.get())
                .with(
                    "active_agents",
                    call(
                        world,
                        "agent.monitoring.gateway_health:_parse_active_agents",
                        Args::new([world
                            .call(
                                &current.get(),
                                "get",
                                Args::new([text("active_agents"), Val::Int(0)]),
                            )
                            .await?]),
                    )
                    .await?,
                )
                .with("profile", profile.get())
                .with("version", version.get())
                .with(
                    "pid",
                    call(
                        world,
                        "agent.monitoring.gateway_health:_coerce_pid",
                        Args::new([world
                            .call(&current.get(), "get", Args::new([text("pid")]))
                            .await?]),
                    )
                    .await?,
                ),
        )
        .await
    })
}

/// `agent.monitoring.gateway_health:_platform_events`
fn platform_events(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let previous = locals.take("previous");
        let current = locals.take("current");
        let profile = locals.take("profile");
        let version = locals.take("version");
        let old_platforms = call(
            world,
            "agent.monitoring.gateway_health:_platforms_of",
            Args::new([previous.clone()]),
        )
        .await?;
        let out = list(vec![]);
        let mut each_1 = Each::of(
            world,
            &world
                .call(
                    &call(
                        world,
                        "agent.monitoring.gateway_health:_platforms_of",
                        Args::new([current.clone()]),
                    )
                    .await?,
                    "items",
                    Args::default(),
                )
                .await?,
        )
        .await?;
        while let Some(thing_2) = each_1.next(world).await? {
            let [part_3, part_4] = unpack(world, &thing_2).await?;
            let platform = part_3;
            let mut pdata = part_4;
            pdata = call(
                world,
                "agent.monitoring.gateway_health:_dict_or_empty",
                Args::new([pdata.clone()]),
            )
            .await?;
            let prev = call(
                world,
                "agent.monitoring.gateway_health:_dict_or_empty",
                Args::new([world
                    .call(
                        &old_platforms,
                        "get",
                        Args::new([platform.clone(), NewDict::default().done()]),
                    )
                    .await?]),
            )
            .await?;
            let old_state = call(
                world,
                "agent.monitoring.gateway_health:_optional_state",
                Args::new([world.call(&prev, "get", Args::new([text("state")])).await?]).with(
                    "allowed",
                    world
                        .look_up("agent.monitoring.gateway_health:_KNOWN_PLATFORM_STATES")
                        .await?,
                ),
            )
            .await?;
            let new_state = call(
                world,
                "agent.monitoring.gateway_health:_optional_state",
                Args::new([world
                    .call(&pdata, "get", Args::new([text("state")]))
                    .await?])
                .with(
                    "allowed",
                    world
                        .look_up("agent.monitoring.gateway_health:_KNOWN_PLATFORM_STATES")
                        .await?,
                ),
            )
            .await?;
            if (equal(world, &old_state, &new_state).await?) || !world.is_true(&new_state).await? {
                continue;
            }
            let error_code = call(
                world,
                "agent.monitoring.gateway_health:classify_gateway_error",
                Args::new([{
                    let first_5 = world
                        .call(&pdata, "get", Args::new([text("error_code")]))
                        .await?;
                    if world.is_true(&first_5).await? {
                        first_5
                    } else {
                        world
                            .call(&pdata, "get", Args::new([text("error_message")]))
                            .await?
                    }
                }]),
            )
            .await?;
            let common = call(
                world,
                "builtins:dict",
                Args::default()
                    .with("subsystem", {
                        let mut shown_6 = String::new();
                        shown_6.push_str("platform.");
                        shown_6 += &shown(world, &platform, ' ', "").await?;
                        Val::from(shown_6)
                    })
                    .with(
                        "platform",
                        call(world, "builtins:str", Args::new([platform.clone()])).await?,
                    )
                    .with("error_code", error_code.clone())
                    .with("error_class", error_code.clone())
                    .with("profile", profile.clone())
                    .with("version", version.clone())
                    .with(
                        "severity",
                        if contains(
                            world,
                            &set(world, vec![text("fatal"), text("failed"), text("error")]).await?,
                            &new_state,
                        )
                        .await?
                        {
                            text("error")
                        } else {
                            text("warning")
                        },
                    ),
            )
            .await?;
            world
                .call(
                    &out,
                    "append",
                    Args::new([call(
                        world,
                        "agent.monitoring.gateway_health:GatewayDiagnosticEvent",
                        Args::default()
                            .with("name", text("platform.state_change"))
                            .with("old_state", old_state.clone())
                            .with("new_state", new_state.clone())
                            .all_named(&common, world)
                            .await?,
                    )
                    .await?]),
                )
                .await?;
            if contains(
                world,
                &world
                    .look_up("agent.monitoring.gateway_health:_FATAL_PLATFORM_STATES")
                    .await?,
                &new_state,
            )
            .await?
            {
                world
                    .call(
                        &out,
                        "append",
                        Args::new([call(
                            world,
                            "agent.monitoring.gateway_health:GatewayDiagnosticEvent",
                            Args::default()
                                .with("name", text("platform.fatal"))
                                .all_named(&common, world)
                                .await?,
                        )
                        .await?]),
                    )
                    .await?;
            }
        }
        Ok(out.clone())
    })
}

/// `agent.monitoring.gateway_health:emit_runtime_status_transition`
fn emit_runtime_status_transition(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let previous = locals.take("previous");
        let current = locals.take("current");
        let mut done_1 = block(async {
            let ctx = call(
                world,
                "builtins:dict",
                Args::default()
                    .with(
                        "profile",
                        call(
                            world,
                            "agent.monitoring.gateway_health:_safe_profile",
                            Args::default(),
                        )
                        .await?,
                    )
                    .with(
                        "version",
                        call(
                            world,
                            "agent.monitoring.gateway_health:_safe_version",
                            Args::default(),
                        )
                        .await?,
                    ),
            )
            .await?;
            let mut each_2 = Each::of(
                world,
                &op(
                    world,
                    Op::Add,
                    &call(
                        world,
                        "agent.monitoring.gateway_health:_lifecycle_events",
                        Args::new([previous.clone(), current.clone()])
                            .all_named(&ctx, world)
                            .await?,
                    )
                    .await?,
                    &call(
                        world,
                        "agent.monitoring.gateway_health:_platform_events",
                        Args::new([previous.clone(), current.clone()])
                            .all_named(&ctx, world)
                            .await?,
                    )
                    .await?,
                )
                .await?,
            )
            .await?;
            while let Some(thing_3) = each_2.next(world).await? {
                let ev = thing_3;
                world
                    .call(
                        &world
                            .look_up("agent.monitoring.gateway_health:emitter")
                            .await?,
                        "emit",
                        Args::new([ev.clone()]),
                    )
                    .await?;
            }
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_4) = &done_1 {
            let error_4 = error_4.clone();
            if takes(world, &error_4, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("agent.monitoring.gateway_health:logger")
                                .await?,
                            "debug",
                            Args::new([text("gateway runtime status transition emit failed")])
                                .with("exc_info", error_4.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
                })
                .await;
            }
        }
        done_1?;
        Ok(Val::None)
    })
}

/// `agent.monitoring.gateway_health:GatewayDiagnosticLogHandler.__init__`
fn gateway_diagnostic_log_handler_init(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let profile = locals.take("profile");
        let version = locals.take("version");
        world
            .call(
                &call(
                    world,
                    "builtins:super",
                    Args::new([
                        world.class_value(
                            "agent.monitoring.gateway_health:GatewayDiagnosticLogHandler",
                        ),
                        this.clone(),
                    ]),
                )
                .await?,
                "__init__",
                Args::default().with("level", world.look_up("logging:WARNING").await?),
            )
            .await?;
        world.set(&this, "profile", profile.clone()).await?;
        world.set(&this, "version", version.clone()).await?;
        Ok(Val::None)
    })
}

/// `agent.monitoring.gateway_health:GatewayDiagnosticLogHandler.emit`
fn gateway_diagnostic_log_handler_emit(mut locals: Locals) -> BoxFuture<'static, Result> {
    Box::pin(async move {
        let world = &locals.world();
        let this = locals.take("self");
        let record = locals.take("record");
        let mut done_1 = block(async {
            let name = call(
                world,
                "agent.monitoring.gateway_health:canonical_logger_name",
                Args::new([world.get(&record, "name").await?]),
            )
            .await?;
            if (ordered(
                world,
                &world.get(&record, "levelno").await?,
                &world.look_up("logging:WARNING").await?,
                std::cmp::Ordering::is_lt,
            )
            .await?)
                || !((equal(world, &name, &text("gateway")).await?)
                    || world
                        .is_true(
                            &world
                                .call(&name, "startswith", Args::new([text("gateway.")]))
                                .await?,
                        )
                        .await?)
            {
                return Ok(Flow::Return(Val::None));
            }
            let subsystem = call(
                world,
                "agent.monitoring.gateway_health:subsystem_for_logger",
                Args::new([name.clone()]),
            )
            .await?;
            let error_class = call(
                world,
                "agent.monitoring.gateway_health:classify_gateway_error",
                Args::new([world.call(&record, "getMessage", Args::default()).await?]),
            )
            .await?;
            world
                .call(
                    &world
                        .call(
                            &world
                                .look_up("agent.monitoring.gateway_health:emitter")
                                .await?,
                            "get_emitter",
                            Args::default(),
                        )
                        .await?,
                    "emit",
                    Args::new([call(
                        world,
                        "agent.monitoring.gateway_health:GatewayDiagnosticEvent",
                        Args::default()
                            .with("name", {
                                let mut shown_2 = String::new();
                                shown_2.push_str("gateway.log.");
                                shown_2 += &shown(
                                    world,
                                    &world
                                        .call(
                                            &world.get(&record, "levelname").await?,
                                            "lower",
                                            Args::default(),
                                        )
                                        .await?,
                                    ' ',
                                    "",
                                )
                                .await?;
                                Val::from(shown_2)
                            })
                            .with("subsystem", subsystem.clone())
                            .with(
                                "source_logger",
                                call(
                                    world,
                                    "agent.monitoring.gateway_health:source_logger_for_export",
                                    Args::new([name.clone()]),
                                )
                                .await?,
                            )
                            .with(
                                "platform",
                                call(
                                    world,
                                    "agent.monitoring.gateway_health:platform_for_subsystem",
                                    Args::new([subsystem.clone()]),
                                )
                                .await?,
                            )
                            .with("error_class", error_class.clone())
                            .with("error_code", error_class.clone())
                            .with("profile", world.get(&this, "profile").await?)
                            .with("version", world.get(&this, "version").await?)
                            .with(
                                "severity",
                                world
                                    .call(
                                        &world.get(&record, "levelname").await?,
                                        "lower",
                                        Args::default(),
                                    )
                                    .await?,
                            ),
                    )
                    .await?]),
                )
                .await?;
            Ok(Flow::Next)
        })
        .await;
        if let Err(error_3) = &done_1 {
            let error_3 = error_3.clone();
            if takes(world, &error_3, &world.name("builtins:Exception")?).await? {
                done_1 = block(async {
                    world
                        .call(
                            &world
                                .look_up("agent.monitoring.gateway_health:logger")
                                .await?,
                            "debug",
                            Args::new([text("gateway diagnostic emit failed")])
                                .with("exc_info", error_3.clone()),
                        )
                        .await?;
                    Ok(Flow::Next)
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
    code!(
        "agent.monitoring.gateway_health:source_logger_for_export",
        source_logger_for_export
    ),
    code!(
        "agent.monitoring.gateway_health:_contains_any",
        contains_any
    ),
    code!(
        "agent.monitoring.gateway_health:_contains_any.<locals>.<lambda>",
        contains_any_lambda
    ),
    code!("agent.monitoring.gateway_health:<lambda>:58", lambda),
    code!(
        "agent.monitoring.gateway_health:classify_gateway_error",
        classify_gateway_error
    ),
    code!(
        "agent.monitoring.gateway_health:classify_exit_reason",
        classify_exit_reason
    ),
    code!(
        "agent.monitoring.gateway_health:_bounded_state",
        bounded_state
    ),
    code!(
        "agent.monitoring.gateway_health:_optional_state",
        optional_state
    ),
    code!(
        "agent.monitoring.gateway_health:_safe_metric_value",
        safe_metric_value
    ),
    code!(
        "agent.monitoring.gateway_health:_safe_instance_id",
        safe_instance_id
    ),
    code!(
        "agent.monitoring.gateway_health:subsystem_for_logger",
        subsystem_for_logger
    ),
    code!(
        "agent.monitoring.gateway_health:platform_for_subsystem",
        platform_for_subsystem
    ),
    code!("agent.monitoring.gateway_health:_coerce_pid", coerce_pid),
    code!(
        "agent.monitoring.gateway_health:_gateway_status",
        gateway_status
    ),
    code!(
        "agent.monitoring.gateway_health:_parse_active_agents",
        parse_active_agents
    ),
    code!(
        "agent.monitoring.gateway_health:_parse_active_agents.<locals>.fallback",
        parse_active_agents_fallback
    ),
    code!(
        "agent.monitoring.gateway_health:_dict_or_empty",
        dict_or_empty
    ),
    code!(
        "agent.monitoring.gateway_health:_platforms_of",
        platforms_of
    ),
    code!(
        "agent.monitoring.gateway_health:build_gateway_health_snapshot",
        build_gateway_health_snapshot
    ),
    code!(
        "agent.monitoring.gateway_health:build_gateway_health_snapshot.<locals>.metric",
        build_gateway_health_snapshot_metric
    ),
    code!(
        "agent.monitoring.gateway_health:_safe_profile",
        safe_profile
    ),
    code!(
        "agent.monitoring.gateway_health:_safe_version",
        safe_version
    ),
    code!(
        "agent.monitoring.gateway_health:_lifecycle_events",
        lifecycle_events
    ),
    code!(
        "agent.monitoring.gateway_health:_lifecycle_events.<locals>.health",
        lifecycle_events_health
    ),
    code!(
        "agent.monitoring.gateway_health:_platform_events",
        platform_events
    ),
    code!(
        "agent.monitoring.gateway_health:emit_runtime_status_transition",
        emit_runtime_status_transition
    ),
    code!(
        "agent.monitoring.gateway_health:GatewayDiagnosticLogHandler.__init__",
        gateway_diagnostic_log_handler_init
    ),
    code!(
        "agent.monitoring.gateway_health:GatewayDiagnosticLogHandler.emit",
        gateway_diagnostic_log_handler_emit
    ),
];
